//! VERIFY (brief-verify.md): gravity and orbits against independent known
//! answers (`docs/technical/physics-verification.md`):
//! * two bodies: the coasts' integrator (DOP853 at `coast_tolerance`) over
//!   a thousand orbits against Kepler's solution, solved here;
//! * J2: the nodal regression and apsidal advance against the first-order
//!   secular rates (Kozai 1959; Vallado, *Fundamentals of Astrodynamics*,
//!   4th ed., eqs. 9-41 and 9-42) from the orbit-averaged elements;
//! * the Moon and the Sun: an uncontrolled geostationary satellite's
//!   inclination over a year in the shipped Solar System against the
//!   orbit-averaged third-body torque from the same ephemeris (and the
//!   published 0.75-0.95°/year, Soop, *Handbook of Geostationary Orbits*).

use glam::DVec3;
use sim::ephem::Ephemeris;
use sim::gravity::Field;
use sim::integrate::{hermite5, Dop853, StepSample, Tolerance};
use sim::sol;
use sim::vessel::{coast_tolerance, tick_tolerance, CoastStart, Segment};
use sim::world::World;
use std::sync::Arc;

const DEG: f64 = std::f64::consts::PI / 180.0;
const DAY: f64 = 86_400.0;
/// Earth's GM (m³/s², DE440) and the J2 and radius of `earth/body.ron`.
const MU: f64 = 3.986_004_418e14;
const J2: f64 = 1.082_626_68e-3;
const RE: f64 = 6_378_137.0;

fn world() -> World {
    let path = format!("{}/../../{}", env!("CARGO_MANIFEST_DIR"), sol::EPHEMERIS_PATH);
    World::sol(Arc::new(Ephemeris::from_bytes(&std::fs::read(path).unwrap()).unwrap()))
}

/// Writes rows to `$VERIFY_CSV/<name>.csv` when that directory is set (a
/// hand run for the owner's plots; CI writes nothing).
fn write_csv(name: &str, header: &str, rows: &[Vec<f64>]) {
    let Ok(dir) = std::env::var("VERIFY_CSV") else { return };
    let mut text = format!("{header}\n");
    for r in rows {
        text += &r.iter().map(|v| format!("{v}")).collect::<Vec<_>>().join(",");
        text += "\n";
    }
    std::fs::write(format!("{dir}/{name}.csv"), text).unwrap();
}

/// Classical elements (a, e, i, Ω, ω, M) of a state, computed here (not by
/// `sim::kepler`), about the pole +Z.
fn elements(r: DVec3, v: DVec3, mu: f64) -> [f64; 6] {
    let h = r.cross(v);
    let n = DVec3::Z.cross(h);
    let e_vec = v.cross(h) / mu - r / r.length();
    let e = e_vec.length();
    let a = 1.0 / (2.0 / r.length() - v.length_squared() / mu);
    let i = libm::acos(h.z / h.length());
    let raan = libm::atan2(n.y, n.x);
    let argp = libm::atan2(e_vec.dot(h.cross(n) / h.length()), e_vec.dot(n));
    let nu = libm::atan2(r.dot(h.cross(e_vec) / h.length()) / e, r.dot(e_vec) / e);
    let big_e = 2.0 * libm::atan(libm::sqrt((1.0 - e) / (1.0 + e)) * libm::tan(nu / 2.0));
    [a, e, i, raan, argp, big_e - e * libm::sin(big_e)]
}

/// The state at mean anomaly `m` of an orbit in the XY plane with its
/// periapsis on +X: Kepler's equation by Newton's method, here.
fn kepler_state(a: f64, e: f64, m: f64, mu: f64) -> (DVec3, DVec3) {
    let mut big_e = m;
    for _ in 0..50 {
        big_e -= (big_e - e * libm::sin(big_e) - m) / (1.0 - e * libm::cos(big_e));
    }
    let (s, c) = (libm::sin(big_e), libm::cos(big_e));
    let b = a * libm::sqrt(1.0 - e * e);
    let rdot = libm::sqrt(mu / a) / (1.0 - e * c);
    (DVec3::new(a * (c - e), b * s, 0.0), DVec3::new(-s * rdot, libm::sqrt(1.0 - e * e) * c * rdot, 0.0))
}

fn unwrap(prev: f64, x: f64) -> f64 {
    let tau = std::f64::consts::TAU;
    x + tau * ((prev - x) / tau).round()
}

/// Least-squares slope of `y` against `t`.
fn slope(t: &[f64], y: &[f64]) -> f64 {
    let n = t.len() as f64;
    let (mt, my) = (t.iter().sum::<f64>() / n, y.iter().sum::<f64>() / n);
    let num: f64 = t.iter().zip(y).map(|(t, y)| (t - mt) * (y - my)).sum();
    let den: f64 = t.iter().map(|t| (t - mt) * (t - mt)).sum();
    num / den
}

/// Integrates a point mass from Kepler's periapsis of a 7,000 km, e = 0.1
/// orbit for `orbits` periods with the coasts' integrator at
/// `coast_tolerance` scaled by `scale`: the steps taken, the final distance
/// from Kepler's position, the largest relative energy and angular
/// momentum errors, and every 50th step's (orbits, distance, energy error).
fn two_body(orbits: f64, tol: Tolerance) -> (usize, f64, f64, f64, Vec<Vec<f64>>) {
    let (a, e) = (7.0e6, 0.1);
    let n = libm::sqrt(MU / (a * a * a));
    let period = std::f64::consts::TAU / n;
    let (r0, v0) = kepler_state(a, e, 0.0, MU);
    let gravity = |_t: f64, r: DVec3, _v: DVec3| -r * (MU / r.length().powi(3));
    let integ = Dop853::new(tol);
    let end = orbits * period;
    let mut st = integ.start(&gravity, 0.0, r0, v0, 60.0);
    let energy = |r: DVec3, v: DVec3| 0.5 * v.length_squared() - MU / r.length();
    let (e0, h0) = (energy(r0, v0), r0.cross(v0));
    let (mut steps, mut worst_e, mut worst_h, mut rows) = (0, 0.0f64, 0.0f64, Vec::new());
    let mut last = StepSample { t: 0.0, r: r0, v: v0, a: gravity(0.0, r0, v0) };
    while last.t < end {
        last = integ.step(&gravity, &mut st, end).unwrap();
        steps += 1;
        let de = energy(last.r, last.v) / e0 - 1.0;
        worst_e = worst_e.max(de.abs());
        worst_h = worst_h.max((last.r.cross(last.v) - h0).length() / h0.length());
        if steps % 50 == 0 {
            rows.push(vec![last.t / period, (last.r - kepler_state(a, e, n * last.t, MU).0).length(), de]);
        }
    }
    (steps, (last.r - kepler_state(a, e, n * end, MU).0).length(), worst_e, worst_h, rows)
}

/// A point mass alone, by the coasts' integrator (DOP853) from Kepler's
/// solution, at `coast_tolerance` (1 mm, 0.1 µm/s, 1e-12 per step since
/// VERIFY-2's T1) and at the former coast tolerance (`tick_tolerance`'s
/// 10 cm, 10 µm/s, 1e-10). A day of a 7,000 km, e = 0.1 orbit (15 orbits):
/// 0.22 m from Kepler's position (32.2 m before); the error falls in
/// proportion to the tolerance (an 8th-order method takes tol^(−1/8) more
/// steps: 76 % more for ×0.01). Over a thousand orbits (67.5 days) the
/// energy error grows secularly (no symplectic integrator) and the
/// along-track drift quadratically: 1.4 km now, 187 km before (finding T1,
/// the lead's ruling: near 1 km). Both runs go to `verify_two_body.csv`.
#[test]
fn two_body_coasts_follow_kepler_within_their_tolerance() {
    let (steps, day, e_day, h_day, _) = two_body(15.0, coast_tolerance());
    let (old_steps, day_old, _, _, _) = two_body(15.0, tick_tolerance());
    println!(
        "a day: {steps} steps, {day:.4} m from Kepler (the former tolerance: {old_steps} steps, {day_old:.3} m), energy {e_day:.2e}, |h| {h_day:.2e}"
    );
    assert!(day < 0.5 && e_day < 2e-9 && h_day < 2e-9);
    assert!(day_old / day > 50.0, "the error is the tolerance's: {day_old} vs {day}");
    let mut csv = Vec::new();
    let mut thousand = Vec::new();
    for (label, tol) in [(0.01, coast_tolerance()), (1.0, tick_tolerance())] {
        let (steps, err, worst_e, worst_h, rows) = two_body(1000.0, tol);
        println!(
            "1000 orbits at {} tolerance: {steps} steps ({:.1} per orbit), {:.3} km from Kepler, energy within {worst_e:.2e}, |h| within {worst_h:.2e}",
            if label == 1.0 { "the former" } else { "the coasts'" },
            steps as f64 / 1000.0,
            err / 1e3
        );
        csv.extend(rows.into_iter().map(|mut r| {
            r.insert(0, label);
            r
        }));
        thousand.push((steps, err));
    }
    println!("steps: +{:.0} % for the coasts' tolerance", (thousand[0].0 as f64 / thousand[1].0 as f64 - 1.0) * 100.0);
    assert!(thousand[0].1 < 2e3, "1000 orbits: {} m", thousand[0].1);
    write_csv("verify_two_body", "tolerance_scale_of_former,orbits,position_error_m,relative_energy_error", &csv);
}

/// A point mass with Earth's J2 (`Field::j2`, the vessels' field model),
/// integrated by the coasts' integrator for 30 days on a 7,000 km,
/// e = 0.05, 40° orbit: the node regresses and the periapsis advances at
/// the first-order secular rates from the orbit-averaged elements,
/// dΩ/dt = −(3/2) n J2 (R/p)² cos i and dω/dt = (3/4) n J2 (R/p)² (5 cos² i − 1),
/// within 0.2 % (the theory's own error is of order J2, 1e-3).
/// The node's and periapsis's rates (rad/s) measured over 30 days of a
/// 7,000 km, e = 0.05, 40° orbit about a point mass with zonal `j2`, and the
/// first-order secular theory's from the first orbit's averaged elements;
/// the orbit-averaged node and periapsis by orbit with the theory's lines.
fn j2_rates(j2: f64, scale: f64) -> (f64, f64, f64, f64, Vec<Vec<f64>>) {
    let field = Field::j2(j2, RE);
    let dynamics =
        |_t: f64, r: DVec3, _v: DVec3| -r * (MU / r.length().powi(3)) + field.accel_in_field_frame(MU, r, 2).0;
    // The initial state: 7,000 km, e 0.05, i 40°, Ω 0.3, ω 1.0, M 0.
    let (pr, pv) = kepler_state(7.0e6, 0.05, 0.0, MU);
    let rot = glam::DMat3::from_rotation_z(0.3)
        * glam::DMat3::from_rotation_x(40.0 * DEG)
        * glam::DMat3::from_rotation_z(1.0);
    let (r0, v0) = (rot * pr, rot * pv);
    let mut tol = coast_tolerance();
    (tol.abs_r, tol.abs_v, tol.rel) = (tol.abs_r * scale, tol.abs_v * scale, tol.rel * scale);
    let integ = Dop853::new(tol);
    let end = 30.0 * DAY;
    let mut st = integ.start(&dynamics, 0.0, r0, v0, 60.0);
    let mut samples = vec![StepSample { t: 0.0, r: r0, v: v0, a: dynamics(0.0, r0, v0) }];
    while samples.last().unwrap().t < end {
        samples.push(integ.step(&dynamics, &mut st, end).unwrap());
    }
    // Dense samples every 10 s (the integrator's quintic Hermite output).
    let mut dense = Vec::new();
    let mut k = 0;
    let mut t = 0.0;
    while t <= end {
        while samples[k + 1].t < t {
            k += 1;
        }
        let (r, v) = hermite5(&samples[k], &samples[k + 1], t);
        dense.push((t, elements(r, v, MU)));
        t += 10.0;
    }
    // Orbit-averaged elements over each orbit (the first-order mean
    // elements), and their slopes.
    let period = std::f64::consts::TAU * libm::sqrt(7.0e6f64.powi(3) / MU);
    let per = (period / 10.0) as usize;
    let (mut ts, mut nodes, mut peris, mut means) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (mut node_prev, mut peri_prev) = (0.3, 1.0);
    for chunk in dense.chunks(per).filter(|c| c.len() == per) {
        let mut acc = [0.0; 6];
        for (_, el) in chunk {
            node_prev = unwrap(node_prev, el[3]);
            peri_prev = unwrap(peri_prev, el[4]);
            for (j, x) in [el[0], el[1], el[2], node_prev, peri_prev].iter().enumerate() {
                acc[j] += x / per as f64;
            }
        }
        ts.push(chunk[per / 2].0);
        nodes.push(acc[3]);
        peris.push(acc[4]);
        means.push(acc);
    }
    let m = means[0];
    let (a, e, i) = (m[0], m[1], m[2]);
    let n = libm::sqrt(MU / (a * a * a));
    let k2 = n * j2 * (RE / (a * (1.0 - e * e))).powi(2);
    let node_rate = -1.5 * k2 * libm::cos(i);
    let peri_rate = 0.75 * k2 * (5.0 * libm::cos(i).powi(2) - 1.0);
    let (node_got, peri_got) = (slope(&ts, &nodes), slope(&ts, &peris));
    let rows: Vec<Vec<f64>> = (ts.iter().zip(&nodes).zip(&peris))
        .map(|((t, nd), p)| {
            let dt = t - ts[0];
            vec![t / DAY, nd / DEG, (nodes[0] + node_rate * dt) / DEG, p / DEG, (peris[0] + peri_rate * dt) / DEG]
        })
        .collect();
    (node_got, node_rate, peri_got, peri_rate, rows)
}

/// A point mass with Earth's J2 (`Field::j2`, the vessels' field model),
/// by the coasts' integrator for 30 days on a 7,000 km, e = 0.05, 40°
/// orbit: the node regresses and the periapsis advances at the first-order
/// secular rates from the orbit-averaged elements,
/// dΩ/dt = −(3/2) n J2 (R/p)² cos i and dω/dt = (3/4) n J2 (R/p)² (5 cos² i − 1),
/// within 0.3 % (measured +0.16 % and +0.23 %). The residual is the
/// first-order theory's own, of order J2: with J2 a tenth as large it falls
/// tenfold (+0.016 %, +0.025 %) once the integration error is out of the
/// way (the tolerance ×0.01); at the coasts' tolerance the periapsis of
/// this e = 0.05 orbit also drifts about 4e-4 °/day from the integrator
/// (the J2/10 case's +0.079 %). The node and periapsis by orbit go to
/// `verify_j2_secular.csv`.
#[test]
fn j2_turns_the_node_and_the_periapsis_at_the_secular_rates() {
    let mut residuals = Vec::new();
    for (j2, scale) in [(J2, 1.0), (J2 / 10.0, 1.0), (J2, 0.01), (J2 / 10.0, 0.01)] {
        let (node_got, node_rate, peri_got, peri_rate, rows) = j2_rates(j2, scale);
        print!("tol ×{scale}: ");
        let (dn, dp) = (node_got / node_rate - 1.0, peri_got / peri_rate - 1.0);
        println!(
            "J2 {j2:.4e}: node {:.6} °/day (theory {:.6}, {:+.4} %), periapsis {:.6} °/day (theory {:.6}, {:+.4} %)",
            node_got / DEG * DAY,
            node_rate / DEG * DAY,
            dn * 100.0,
            peri_got / DEG * DAY,
            peri_rate / DEG * DAY,
            dp * 100.0
        );
        if j2 == J2 {
            write_csv("verify_j2_secular", "day,node_deg,node_theory_deg,periapsis_deg,periapsis_theory_deg", &rows);
        }
        residuals.push((dn, dp));
    }
    // At the coasts' tolerance, both rates within 0.3 %.
    let (dn, dp) = residuals[0];
    assert!(dn.abs() < 3e-3 && dp.abs() < 3e-3);
    // The law, with the integration error far below (×0.01): the residual
    // falls with J2 (the theory's own truncation).
    let ((dn, dp), (dn10, dp10)) = (residuals[2], residuals[3]);
    assert!(dn10.abs() < dn.abs() / 4.0 && dp10.abs() < dp.abs() / 4.0, "of order J2: {residuals:?}");
}

/// The orbit-averaged rate of an orbit's unit normal `h` (circular, mean
/// motion `n`) under a distant mass `gm` at `s` (relative to the central
/// body): the averaged tidal torque over the orbit divided by its angular
/// momentum, −(3 GM / 2 n d³)(ŝ·h)(h × ŝ), the quadrupole term (the next
/// even term is (a/d)² of it: 1.2 % for the Moon at GEO).
fn third_body_rate(h: DVec3, n: f64, gm: f64, s: DVec3) -> DVec3 {
    let d = s.length();
    let u = s / d;
    -h.cross(u) * (1.5 * gm / (n * d * d * d) * u.dot(h))
}

/// An uncontrolled geostationary satellite, equatorial at the start, coasts
/// a year in the shipped Solar System (DE440 Moon and Sun, Earth's GGM05C
/// field): its orbit's normal tilts at the rate the orbit-averaged lunar
/// and solar torques give (with J2's precession about the pole), integrated
/// here from the same ephemeris at 6-hour steps, within 3 % in size and 2°
/// in direction; and the year's inclination is within the published 0.75 to
/// 0.95° a year (Soop, Handbook of Geostationary Orbits, §3.4: the Moon's
/// share follows its node's 18.6-year cycle). The two curves go to
/// `verify_geo_inclination.csv`.
#[test]
fn the_moon_and_sun_tilt_a_geostationary_orbit_at_the_averaged_rate() {
    let w = world();
    let t0 = sol::sol_epoch().add_seconds(10.0 * DAY);
    let earth = w.find("Earth").unwrap();
    let (moon, sun) = (w.find("Moon").unwrap(), w.find("Sun").unwrap());
    let body = earth.physical.as_ref().unwrap();
    let pole = body.rotation.pole(t0);
    let spin = body.rotation.omega(t0).raw().length();
    let a = (earth.gm / (spin * spin)).cbrt();
    let n = libm::sqrt(earth.gm / (a * a * a));
    let x = DVec3::new(1.0, 0.0, 0.0).cross(pole).normalize();
    let y = pole.cross(x);
    let start = CoastStart {
        anchor: earth.node,
        r: x * a,
        v: y * (n * a),
        drag: None,
        contact_height: 0.0,
        horizon: 400.0 * DAY,
        fixed_anchor: true,
        proper_time: 0.0,
    };
    let mut seg = Segment::new(&w, t0, start);
    let year = 365.25 * DAY;
    while seg.computed_until() < year && !seg.finished() {
        seg.extend(&w, 256);
    }
    // The reference: the averaged equation, trapezoids of 6 h.
    let step = 0.25 * DAY;
    let j2_rate = -1.5 * n * J2 * (RE / a).powi(2);
    let rate = |h: DVec3, t: f64| {
        let e = t0.add_seconds(t);
        let mut d = DVec3::ZERO;
        for b in [moon, sun] {
            d += third_body_rate(h, n, b.gm, w.eph.relative(b.node, earth.node, e).r);
        }
        let p = body.rotation.pole(e);
        d + p.cross(h) * (j2_rate * h.dot(p))
    };
    let (mut h, mut t, mut rows) = (pole, 0.0, Vec::new());
    let tilt = |h: DVec3| pole.cross(h);
    while t < year - 1.0 {
        if (t / DAY).fract() < 1e-9 && ((t / DAY) as usize).is_multiple_of(5) {
            let (_, r, v) = seg.eval(t).unwrap();
            let hs = r.cross(v).normalize();
            rows.push(vec![t / DAY, tilt(hs).length().asin() / DEG, tilt(h).length().asin() / DEG]);
        }
        let k1 = rate(h, t);
        let k2 = rate(h + k1 * step, t + step);
        h = (h + (k1 + k2) * (0.5 * step)).normalize();
        t += step;
    }
    let (_, r, v) = seg.eval(year).unwrap();
    let (sim_tilt, ref_tilt) = (tilt(r.cross(v).normalize()), tilt(h));
    let (si, ri) = (sim_tilt.length().asin() / DEG, ref_tilt.length().asin() / DEG);
    let angle = sim_tilt.normalize().dot(ref_tilt.normalize()).clamp(-1.0, 1.0).acos() / DEG;
    println!("a year at GEO: inclination {si:.4}° (averaged theory {ri:.4}°, {:+.2} %), the tilt's directions {angle:.2}° apart", (si / ri - 1.0) * 100.0);
    write_csv("verify_geo_inclination", "day,inclination_sim_deg,inclination_theory_deg", &rows);
    assert!((si / ri - 1.0).abs() < 0.03);
    assert!(angle < 2.0);
    assert!((0.75..0.95).contains(&si));
}
