//! VERIFY (brief-verify.md): Earth's rotation, the launch site and ground
//! contact, each against an independent known answer
//! (`docs/technical/physics-verification.md`). The craft is the catalogue's
//! generic launcher (`model-small-launcher`), on its pad at Omelek.

use glam::{DMat3, DVec3};
use sim::craft::{craft_of, from_model, Craft};
use sim::ephem::Ephemeris;
use sim::frame::Vec3;
use sim::sol;
use sim::time::Epoch;
use sim::vessel::{Controls, Phase, Vessel, VesselId, VesselIds};
use sim::world::World;
use std::sync::Arc;

const DEG: f64 = std::f64::consts::PI / 180.0;
/// Omelek (Kwajalein), Falcon 1's pad: geodetic (falcon1.md, answer 78).
const OMELEK: (f64, f64) = (9.048, 167.743);
/// WGS84 (NIMA TR8350.2): semi-major axis, first eccentricity squared,
/// and the angular velocity of the IERS reference frame (rad/s).
const WGS84_A: f64 = 6_378_137.0;
const WGS84_E2: f64 = 6.694_379_990_14e-3;
const WGS84_OMEGA: f64 = 7.292_115e-5;

fn world() -> World {
    let path = format!("{}/../../{}", env!("CARGO_MANIFEST_DIR"), sol::EPHEMERIS_PATH);
    World::sol(Arc::new(Ephemeris::from_bytes(&std::fs::read(path).unwrap()).unwrap()))
}

fn t0() -> Epoch {
    sol::sol_epoch().add_seconds(2.0 * 86_400.0)
}

fn on_pad() -> Arc<Craft> {
    craft_of(&from_model::pad_id("small-launcher", "s1_thrust", "bottom"))
}

/// Earth's body → inertial rotation at `t`.
fn body_axes(w: &World, t: Epoch) -> DMat3 {
    let rot = w.find("Earth").unwrap().physical.as_ref().unwrap().rotation;
    let col = |v: DVec3| rot.to_inertial(Vec3::from_raw(v), t).raw();
    DMat3::from_cols(col(DVec3::X), col(DVec3::Y), col(DVec3::Z))
}

/// Body-fixed position of the centre of mass.
fn fixed_of(w: &World, x: &Vessel) -> DVec3 {
    let (_, r, _) = x.state(w);
    body_axes(w, x.time).transpose() * r
}

/// Geodetic latitude (rad) and height above the WGS84 ellipsoid (m) of a
/// body-fixed point: Bowring's iteration to convergence (independent of
/// `sim::body`).
fn geodetic(p: DVec3) -> (f64, f64) {
    let rho = (p.x * p.x + p.y * p.y).sqrt();
    let mut lat = libm::atan2(p.z, rho * (1.0 - WGS84_E2));
    let mut h = 0.0;
    for _ in 0..20 {
        let n = WGS84_A / (1.0 - WGS84_E2 * libm::sin(lat).powi(2)).sqrt();
        h = rho / libm::cos(lat) - n;
        lat = libm::atan2(p.z, rho * (1.0 - WGS84_E2 * n / (n + h)));
    }
    (lat, h)
}

/// Writes `rows` under `header` to `$VERIFY_CSV/<name>.csv` when that
/// directory is set (a hand run for the owner's plots; CI writes nothing).
fn write_csv(name: &str, header: &str, rows: &[Vec<f64>]) {
    let Ok(dir) = std::env::var("VERIFY_CSV") else { return };
    let mut text = format!("{header}\n");
    for r in rows {
        text += &r.iter().map(|v| format!("{v}")).collect::<Vec<_>>().join(",");
        text += "\n";
    }
    std::fs::write(format!("{dir}/{name}.csv"), text).unwrap();
}

/// The ground carries a craft on the pad at Earth's rotation: the body's
/// spin is WGS84's ω (the IAU 2015 W rate, 360.9856235°/day, with its pole
/// precession) and the pad's velocity is ω × r to rounding. The pad's
/// latitude is taken as geocentric (audit gap V1 in
/// physics-verification.md): the published geodetic 9.048° N lands at
/// geodetic 9.108°, 6.6 km north; the ground speed differs from WGS84's at
/// the published site by that offset only.
#[test]
fn the_ground_carries_the_pad_at_earths_rotation() {
    let w = world();
    let x = Vessel::landed_at(&w, VesselId(1), "Earth", OMELEK.0, OMELEK.1, t0(), &on_pad());
    let earth = w.find("Earth").unwrap().physical.as_ref().unwrap().clone();
    let omega = earth.rotation.omega(t0()).raw();
    let (_, r, v) = x.state(&w);
    let spin = omega.length();
    println!("|ω| {spin:.10e} rad/s, WGS84 {WGS84_OMEGA:.10e} ({:+.2e})", spin / WGS84_OMEGA - 1.0);
    assert!((spin / WGS84_OMEGA - 1.0).abs() < 1e-7);
    let err = (v - omega.cross(r)).length();
    println!("|v − ω × r| {err:.3e} m/s of {:.4} m/s", v.length());
    assert!(err < 1e-9 * v.length());
    let p = fixed_of(&w, &x);
    let (lat, h) = geodetic(p);
    let n = WGS84_A / (1.0 - WGS84_E2 * libm::sin(OMELEK.0 * DEG).powi(2)).sqrt();
    let published = WGS84_OMEGA * (n + h) * libm::cos(OMELEK.0 * DEG);
    let north = (lat / DEG - OMELEK.0) * DEG * WGS84_A;
    println!(
        "pad at geodetic {:.5}° (published {:.3}°: {:.2} km north), h {h:.2} m; ground speed {:.4} m/s, WGS84 at the published site {published:.4}",
        lat / DEG,
        OMELEK.0,
        north / 1e3,
        v.length()
    );
    assert!((v.length() - published).abs() < 0.1, "only the latitude offset");
}

/// Mechanical energy per kilogram relative to the rotating ground: the
/// motion relative to the ground (translation and rotation) plus the
/// effective potential (point-mass gravity and the centrifugal term).
fn energy(w: &World, x: &Vessel) -> f64 {
    let earth = w.find("Earth").unwrap();
    let omega = earth.physical.as_ref().unwrap().rotation.omega(x.time).raw();
    let (_, r, v) = x.state(w);
    let v_rel = v - omega.cross(r);
    let props = x.mass_props();
    let w_rel = x.attitude.omega - omega;
    let w_body = x.attitude.q.inverse() * w_rel;
    let spin = 0.5 * w_body.dot(props.inertia * w_body) / props.mass;
    0.5 * v_rel.length_squared() + spin - earth.gm / r.length() - 0.5 * omega.cross(r).length_squared()
}

/// The bare launcher (no pad) standing on its engines at Omelek, lifted
/// `height` metres and let go at rest relative to the ground.
fn lifted(w: &World, height: f64) -> Vessel {
    let craft = craft_of(&from_model::id("small-launcher"));
    let stand = Vessel::landed_at(w, VesselId(1), "Earth", OMELEK.0, OMELEK.1, t0(), &craft);
    let (anchor, r, _) = stand.state(w);
    let up = r.normalize();
    let r = r + up * height;
    let omega = w.find("Earth").unwrap().physical.as_ref().unwrap().rotation.omega(t0()).raw();
    let mut x = Vessel::coasting(w, VesselId(1), t0(), anchor, r, omega.cross(r), &craft);
    x.set_attitude(sim::vessel::Attitude { q: stand.attitude.q, omega });
    x
}

/// Dropped flat onto its engines from 5 cm, 0.5 m and 2 m, the launcher
/// never gains mechanical energy relative to the rotating ground (motion,
/// spin, point-mass gravity and the centrifugal potential): after the
/// first contact takes energy out, no later moment has more; it comes to
/// rest within 3 s, intact, and stays there (its height in Earth's
/// body-fixed frame moves under 0.1 mm from 3 s to 6 s). The 2 m drop's
/// height and energy over time go to `verify_drop_2m.csv`.
#[test]
fn a_drop_onto_the_engines_never_gains_energy() {
    let w = world();
    for height in [0.05, 0.5, 2.0] {
        let mut x = lifted(&w, height);
        let e0 = energy(&w, &x);
        // Heights in Earth's body-fixed frame: inertial positions turn with
        // the ground (ωt about the pole), which reads as a fall of
        // R·cos²φ·(1 − cos ωt), 0.6 m in 6 s, that is not there.
        let p0 = fixed_of(&w, &x);
        let start = x.time;
        let (mut touched, mut max_after, mut rest) = (false, f64::MIN, None);
        let mut rows = Vec::new();
        for k in 1..=(6 * 60) {
            x.advance(&w, start.add_seconds(k as f64 / 60.0), &Controls::idle(), usize::MAX);
            let e = energy(&w, &x);
            // The first contact: 5 % of the drop's energy gone (the air
            // takes far less on the way down).
            touched |= e < e0 - 0.05 * 9.78 * height;
            if touched {
                max_after = max_after.max(e);
            }
            if rest.is_none() && matches!(x.phase, Phase::Landed { .. }) {
                rest = Some(k as f64 / 60.0);
            }
            let h = (fixed_of(&w, &x) - p0).dot(p0.normalize()) + height;
            rows.push(vec![k as f64 / 60.0, h, e - e0]);
        }
        // At rest it stays put: no creep into the ground from 3 s to 6 s.
        let (h3, h6) = (rows[3 * 60 - 1][1], rows[6 * 60 - 1][1]);
        println!("drop {height} m: rests {h6:+.5} m from where it stood (3 s: {h3:+.5} m)");
        assert!((h6 - h3).abs() < 1e-4, "creeps: {h3} m at 3 s, {h6} m at 6 s");
        println!(
            "drop {height} m ({:.3} J/kg): the most after the first contact {:+.4} J/kg, at rest after {rest:?} s",
            9.78 * height,
            max_after - e0
        );
        assert!(max_after < e0, "energy created: {max_after} > {e0}");
        assert!(rest.is_some_and(|t| t < 3.0), "at rest: {rest:?}");
        assert!(x.destruction().is_none() && x.breakup().is_none());
        if height == 2.0 {
            write_csv("verify_drop_2m", "t_s,height_above_stand_m,energy_change_j_per_kg", &rows);
        }
    }
}

/// The bare launcher lying on the ground at Omelek, its long axis (body
/// Z) east-west, sliding along it at `speed` (m/s) relative to the ground.
fn sliding(w: &World, speed: f64) -> Vessel {
    let craft = craft_of(&from_model::id("small-launcher"));
    let earth = w.find("Earth").unwrap();
    let p = earth.physical.as_ref().unwrap();
    let (lat, lon) = (OMELEK.0 * DEG, OMELEK.1 * DEG);
    let ground = p.ground_point(lat, lon, 0.0).raw();
    let up = ground.normalize();
    let east = DVec3::Z.cross(up).normalize();
    let north = up.cross(east);
    let probe = Vessel::coasting(w, VesselId(1), t0(), earth.node, DVec3::X * 1e9, DVec3::ZERO, &craft);
    let com = probe.mass_props().com;
    // Body X up, Y north, Z west: lowest surface point along body X.
    let low = craft.surface.positions.iter().map(|q| q.x).fold(f64::MAX, f64::min);
    let fixed = ground + up * (com.x - low + 0.005);
    let b2i = body_axes(w, t0());
    let omega = p.rotation.omega(t0()).raw();
    let r = b2i * fixed;
    let v = omega.cross(r) + b2i * (-east) * speed;
    let att_fixed = glam::DQuat::from_mat3(&DMat3::from_cols(up, north, up.cross(north))).normalize();
    let mut x = Vessel::coasting(w, VesselId(1), t0(), earth.node, r, v, &craft);
    x.set_attitude(sim::vessel::Attitude { q: (glam::DQuat::from_mat3(&b2i) * att_fixed).normalize(), omega });
    // Debug mode (D064): lying on its side the stack's own weight on its
    // fairing tears a joint (103 kN at 0.16 s, measured since the fairing
    // has a surface again, M1); this test is about friction, not strength.
    x.set_debug(w, true);
    x
}

/// Lying on its side, settled, and pushed along its long axis at 0.5 to
/// 6 m/s, the launcher slides to a stop in Coulomb's distance v²/(2μg)
/// (μ the hull's 0.5, g the local effective gravity with J2's radial
/// part) less the 2 ms contact substep's first-order bias v·dt/2, within
/// 0.1 % and 0.2 mm (the last millimetres are the stick regime below
/// 5 cm/s), and comes to rest.
#[test]
fn a_slide_stops_in_the_coulomb_distance() {
    let w = world();
    let earth = w.find("Earth").unwrap();
    // Settle first, then slide from the pose it rests in.
    let mut rest = sliding(&w, 0.0);
    let start = rest.time;
    for k in 1..=(10 * 60) {
        rest.advance(&w, start.add_seconds(k as f64 / 60.0), &Controls::idle(), usize::MAX);
        if matches!(rest.phase, Phase::Landed { .. }) {
            break;
        }
    }
    assert!(matches!(rest.phase, Phase::Landed { .. }));
    let (_, r_rest, _) = rest.state(&w);
    let up_i = r_rest.normalize();
    let east_i = DVec3::Z.cross(up_i).normalize();
    let east_f = body_axes(&w, rest.time).transpose() * east_i;
    let craft = craft_of(&from_model::id("small-launcher"));
    for speed in [0.5, 1.0, 3.0, 6.0] {
        let omega = earth.physical.as_ref().unwrap().rotation.omega(rest.time).raw();
        let mut x = Vessel::coasting(
            &w,
            VesselId(1),
            rest.time,
            earth.node,
            r_rest,
            omega.cross(r_rest) - east_i * speed,
            &craft,
        );
        x.set_attitude(sim::vessel::Attitude { q: rest.attitude.q, omega });
        let p0 = fixed_of(&w, &x);
        let start = x.time;
        let mut stopped = None;
        for k in 1..=(10 * 60) {
            x.advance(&w, start.add_seconds(k as f64 / 60.0), &Controls::idle(), usize::MAX);
            if stopped.is_none() && matches!(x.phase, Phase::Landed { .. }) {
                stopped = Some(k as f64 / 60.0);
            }
        }
        let p1 = fixed_of(&w, &x);
        let up = p0.normalize();
        let d = p1 - p0;
        let horizontal = -d.dot(east_f);
        let (_, r, _) = x.state(&w);
        let omega = earth.physical.as_ref().unwrap().rotation.omega(x.time).raw();
        let g = (-r * earth.gm / r.length().powi(3) + omega.cross(r).cross(omega)).length();
        // J2's radial pull at the site: (3/2) J2 GM R²/r⁴ (1 − 3 sin²φ).
        let (re, j2) = (WGS84_A, 1.082_626_68e-3);
        let sin_lat = r.normalize().dot(omega.normalize());
        let g = g + 1.5 * j2 * earth.gm * re * re / r.length().powi(4) * (1.0 - 3.0 * sin_lat * sin_lat);
        // Coulomb's distance, less the explicit substep's bias: velocity
        // first, then position (symplectic Euler) stops v·dt/2 short.
        let dt = 0.02 / sim::contact::SUBSTEPS as f64;
        let coulomb = speed * speed / (2.0 * 0.5 * g);
        let want = coulomb - speed * dt / 2.0;
        println!(
            "slide at {speed} m/s: {horizontal:.5} m; Coulomb {coulomb:.5} m ({:+.2} %), less v·dt/2 {want:.5} m ({:+.3} %); sank {:.4} m, at rest after {stopped:?} s",
            (horizontal / coulomb - 1.0) * 100.0,
            (horizontal / want - 1.0) * 100.0,
            -d.dot(up)
        );
        assert!((horizontal - want).abs() < 2e-4 + 1e-3 * want, "{horizontal} vs {want}");
        assert!(stopped.is_some() && x.destruction().is_none() && x.breakup().is_none());
    }
}

/// Held by its clamps on the pad at Omelek, then released and standing on
/// its engines, the launcher stays put for an hour each, advanced in
/// 1/60 s frames: landed throughout, its centre of mass fixed to the
/// ground within a micrometre, intact.
#[test]
fn the_launcher_stays_put_on_its_pad_for_an_hour() {
    let w = world();
    let mut x = Vessel::landed_at(&w, VesselId(1), "Earth", OMELEK.0, OMELEK.1, t0(), &on_pad());
    for released in [false, true] {
        if released {
            x.command(&w, &sim::craft::command::ShipCommand::ReleaseClamps).unwrap();
            let plan = x.plan_breakup().unwrap();
            assert!(x.split(&w, &plan, &plan.crafts(), &mut VesselIds::default()).is_empty());
            let start = x.time;
            for k in 1..=(10 * 60) {
                x.advance(&w, start.add_seconds(k as f64 / 60.0), &Controls::idle(), usize::MAX);
            }
        }
        assert!(matches!(x.phase, Phase::Landed { .. }));
        let p0 = fixed_of(&w, &x);
        let start = x.time;
        let mut worst: f64 = 0.0;
        for k in 1..=(3600 * 60) {
            x.advance(&w, start.add_seconds(k as f64 / 60.0), &Controls::idle(), usize::MAX);
            if k % 600 == 0 {
                worst = worst.max((fixed_of(&w, &x) - p0).length());
                assert!(matches!(x.phase, Phase::Landed { .. }), "left the ground at {} s", k / 60);
            }
        }
        println!("an hour {}: worst drift {worst:.2e} m", if released { "on its engines" } else { "on the pad" });
        assert!(worst < 1e-6);
        assert!(x.destruction().is_none() && x.breakup().is_none());
    }
}
