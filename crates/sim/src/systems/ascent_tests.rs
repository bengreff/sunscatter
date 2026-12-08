//! Ascent guidance (`systems::ascent`): the launch heading and the target
//! plane by hand, and the closed-loop steering flying a point-mass upper
//! stage to its target orbit, the same bits twice.

use super::*;
use crate::kepler::Elements;
use crate::systems::data::Knowledge;
use crate::systems::ship_os::EngineReading;

const MU: f64 = 3.986_004_418e14;
const RE: f64 = 6_378_137.0;
const DEG: f64 = math::PI / 180.0;

/// A unit at latitude `lat` and longitude `lon` (rad) about the Z pole.
fn at(lat: f64, lon: f64) -> DVec3 {
    DVec3::new(math::cos(lat) * math::cos(lon), math::cos(lat) * math::sin(lon), math::sin(lat))
}

/// The heading by hand: due east on the equator for an equatorial orbit;
/// due east where the latitude exceeds the inclination; due north for a
/// polar orbit on a still body; south of east when asked; the ground's
/// speed turns it away from east (the inertial heading's east part is the
/// larger).
#[test]
fn the_launch_heading_by_hand() {
    let r = |lat: f64| at(lat, 0.3) * RE;
    let v = 7_800.0;
    let spin = 7.292_115e-5;
    // (latitude, inclination, spin, south, heading) in degrees.
    let cases = [
        (0.0, 0.0, 0.0, false, 90.0),
        (28.6, 10.0, 0.0, false, 90.0),
        (28.6, 28.6, 0.0, false, 90.0),
        (0.0, 90.0, 0.0, false, 0.0),
        (0.0, 90.0, 0.0, true, 180.0),
        (9.0, 9.35, 0.0, false, 90.0 - math::acos(math::cos(9.35 * DEG) / math::cos(9.0 * DEG)) / DEG),
    ];
    for (lat, inc, w, south, want) in cases {
        let h = heading(r(lat * DEG), DVec3::Z, w, inc * DEG, v, south) / DEG;
        assert!((h - want).abs() < 1e-6, "({lat}, {inc}, {w}, {south}): {h} against {want}");
    }
    // The ground moves east: a 51.6° orbit from 28.6° heads further north
    // over the ground than its inertial heading.
    let inertial = heading(r(28.6 * DEG), DVec3::Z, 0.0, 51.6 * DEG, v, false);
    let ground = heading(r(28.6 * DEG), DVec3::Z, spin, 51.6 * DEG, v, false);
    assert!(ground < inertial && inertial < 90.0 * DEG, "{} < {}", ground / DEG, inertial / DEG);
    let s = math::cos(51.6 * DEG) / math::cos(28.6 * DEG);
    let want = math::atan2(v * s - spin * RE * math::cos(28.6 * DEG), v * math::sqrt_pos(1.0 - s * s));
    assert!((ground - want).abs() < 1e-12);
}

/// The plane through the craft of the target's inclination: it holds the
/// craft, its inclination is the target's, and of the two (north and south
/// of east) it is the one nearest the craft's own motion.
#[test]
fn the_target_plane_holds_the_craft_at_the_inclination() {
    for (lat, inc) in [(10.0, 30.0), (28.6, 51.6), (-20.0, 98.0), (0.0, 0.0), (40.0, 20.0)] {
        let r = at(lat * DEG, 1.1) * (RE + 200e3);
        let (_, north, east, _) = local(r, DVec3::Z);
        for heading in [north + east * 2.0, -north + east * 2.0] {
            let n = plane(r, heading * 7_000.0, DVec3::Z, inc * DEG);
            assert!(n.dot(r).abs() < 1e-6 * r.length(), "({lat}, {inc}): through the craft");
            let want = if inc >= lat.abs() { inc } else { lat.abs() };
            let got = math::acos(n.z.clamp(-1.0, 1.0)) / DEG;
            assert!((got - want).abs() < 1e-6, "({lat}, {inc}): inclination {got}");
            if inc > lat.abs() + 1.0 && inc < 90.0 {
                assert!(n.dot(r.cross(heading)) > 0.0, "({lat}, {inc}): the nearer of the two");
            }
        }
    }
}

/// A view with one engine reading `status` at `level`.
fn view(status: EngineStatus, level: f64) -> View {
    View {
        knowledge: Knowledge::perfect(),
        attitude: None,
        nav: None,
        engines: vec![Some(EngineReading { status, level, reason: None })],
    }
}

/// What a point-mass upper stage flown by the program reaches.
#[derive(Debug, PartialEq)]
struct Flown {
    phase: Phase,
    t: f64,
    r: DVec3,
    v: DVec3,
    mass: f64,
}

/// A point-mass upper stage (150 kN, 340 s, 12 t, 1.5 t of it dry) at 80 km
/// and 2.5 km/s climbing at 20°, 30 m/s out of the target's plane, flown
/// by the program's guided phase to `target` in 20 ms ticks (the thrust
/// along its hold at once; a cut engine stops in the next tick).
fn fly_upper_stage(target: Target) -> Flown {
    fly_settings(Settings::new(target))
}

/// [`fly_upper_stage`] with the program's `settings`.
fn fly_settings(settings: Settings) -> Flown {
    let target = settings.target;
    let (thrust, ve, dry) = (150e3, 340.0 * 9.806_65, 1_500.0);
    let r0 = at(10.0 * DEG, 0.2) * (RE + 80e3);
    let n = plane(r0, at(0.0, 1.0), DVec3::Z, target.inclination);
    let horizontal = n.cross(r0.normalize());
    let (mut r, mut v) = (r0, (horizontal * math::cos(20.0 * DEG) + r0.normalize() * math::sin(20.0 * DEG)) * 2_500.0);
    v += n * 30.0;
    let mut mass = 12_000.0;
    let t0 = Epoch::new(100_000_000, 0.0);
    let mut p = Program::new(settings, crate::frame::NodeId(3), false, t0, Controls::default());
    p.phase = Phase::Guided;
    let dt = 0.02;
    let (mut status, mut level) = (EngineStatus::Running, 1.0);
    for k in 0..40_000 {
        let t = t0.add_seconds(dt * k as f64);
        let view = view(status, level);
        let x = Inputs {
            t,
            view: &view,
            rel: Some((r, v)),
            mu: MU,
            radius: RE,
            pole: DVec3::Z,
            spin: DVec3::Z * 7.292_115e-5,
            held: false,
            stages_left: false,
            jettison: false,
            heating: 0.0,
            settling: false,
            accel: thrust / mass,
            ve,
            tail: 0.0,
            level,
            level_min: 0.4,
            dt,
        };
        let c = step(&x, &mut p);
        if p.phase.ended() {
            return Flown { phase: p.phase, t: dt * k as f64, r, v, mass };
        }
        // The engine follows the last tick's command (a tick late).
        let f = if status == EngineStatus::Running && mass > dry { thrust * level } else { 0.0 };
        let dir = c.hold.unwrap_or(v.normalize());
        // Semi-implicit Euler at 20 ms: the guidance closes the loop on
        // whatever the integrator gives.
        let g = -r * (MU / r.length().powi(3));
        v += (g + dir * (f / mass)) * dt;
        r += v * dt;
        mass -= f / ve * dt;
        match c.throttle {
            Some(u) if u > 0.0 && mass > dry => level = u.max(0.4),
            _ => (status, level) = (EngineStatus::Off, 0.0),
        }
    }
    panic!("not done in 800 s: {:?}", p.phase);
}

/// The closed-loop steering flies the upper stage to a 200 × 250 km orbit
/// at 30° and a 250 × 400 km orbit at 51.6°: within 1 km of the perigee and
/// apogee and 0.01° of the inclination, the out-of-plane 30 m/s taken out,
/// with propellant left; the same bits twice.
#[test]
fn closed_loop_steering_reaches_the_target_orbit() {
    for target in [
        Target { perigee: 200e3, apogee: 250e3, inclination: 30.0 * DEG },
        Target { perigee: 250e3, apogee: 400e3, inclination: 51.6 * DEG },
    ] {
        let f = fly_upper_stage(target);
        assert_eq!(f.phase, Phase::Done);
        let e = Elements::from_state(f.r, f.v, MU);
        let (hp, ha) = (e.a * (1.0 - e.e) - RE, e.a * (1.0 + e.e) - RE);
        let inc = math::acos(f.r.cross(f.v).normalize().z) / DEG;
        println!(
            "{:.0} × {:.0} km at {:.2}°: cut off at {:.1} s, {:.3} × {:.3} km at {inc:.4}°, {:.0} kg",
            target.perigee / 1e3,
            target.apogee / 1e3,
            target.inclination / DEG,
            f.t,
            hp / 1e3,
            ha / 1e3,
            f.mass
        );
        assert!((hp - target.perigee).abs() < 1e3 && (ha - target.apogee).abs() < 1e3, "{hp} × {ha}");
        assert!((inc - target.inclination / DEG).abs() < 0.01, "{inc}°");
        assert!(f.mass > 1_500.0, "propellant left");
        assert_eq!(fly_upper_stage(target), f, "the same bits twice");
    }
}

/// A lofted insertion (`Settings::fpa`): to a 200 × 1,000 km orbit at 30°
/// entered 2° below the horizontal, diving toward its perigee (at true
/// anomaly −39.6°, about 83 km above it: `Target::insertion_at`), the
/// steering's terminal radial speed held: the orbit within 1 km of its
/// perigee and 2 km of its apogee, the flight-path angle at cutoff within
/// 0.05° of −2°, the insertion above the perigee. The insertion point by
/// hand: e = 800/(2·6,378.137 + 1,200) = 0.05733, ν = γ + asin(sin γ/e).
#[test]
fn a_lofted_insertion_dives_to_its_perigee() {
    let target = Target { perigee: 200e3, apogee: 1_000e3, inclination: 30.0 * DEG };
    let fpa = -2.0 * DEG;
    let (rp, ra) = target.radii(RE);
    let e = (ra - rp) / (ra + rp);
    let nu = fpa + math::asin(math::sin(fpa) / e);
    let (r_i, vr, vh) = target.insertion_at(MU, RE, fpa);
    let a = 0.5 * (rp + ra);
    assert!((r_i - a * (1.0 - e * e) / (1.0 + e * math::cos(nu))).abs() < 1e-6, "{r_i}");
    assert!((math::atan2(vr, vh) - fpa).abs() < 1e-12, "the angle at the insertion");
    assert!((vr * vr + vh * vh - target.speed_at(MU, RE, r_i).powi(2)).abs() < 1e-6, "on the orbit");
    assert_eq!(target.insertion_at(MU, RE, 0.0), (rp, 0.0, target.insertion(MU, RE).1));
    let f = fly_settings(Settings { fpa, ..Settings::new(target) });
    assert_eq!(f.phase, Phase::Done);
    let el = Elements::from_state(f.r, f.v, MU);
    let (hp, ha) = (el.a * (1.0 - el.e) - RE, el.a * (1.0 + el.e) - RE);
    let gamma = math::asin(f.r.normalize().dot(f.v.normalize())) / DEG;
    let height = f.r.length() - RE;
    println!(
        "lofted: cut off at {:.1} s at {:.3} km, γ {gamma:.4}° (insertion by hand {:.3} km at ν {:.2}°): {:.3} × {:.3} km",
        f.t,
        height / 1e3,
        (r_i - RE) / 1e3,
        nu / DEG,
        hp / 1e3,
        ha / 1e3
    );
    assert!((hp - target.perigee).abs() < 1e3 && (ha - target.apogee).abs() < 2e3, "{hp} × {ha}");
    assert!((gamma + 2.0).abs() < 0.05, "γ {gamma}°");
    assert!((height - (r_i - RE)).abs() < 5e3 && height > target.perigee + 50e3, "{height}");
}

/// The phases by their inputs: nothing on the pad; up at liftoff; the
/// pitch-over at its time along the heading; staging once quiet, a press
/// every wait while nothing burns; guided once an engine burns; short with
/// nothing left to stage.
#[test]
fn the_phases_follow_the_inputs() {
    let t0 = Epoch::new(100_000_000, 0.0);
    let target = Target { perigee: 200e3, apogee: 200e3, inclination: 30.0 * DEG };
    let mut p = Program::new(Settings::new(target), crate::frame::NodeId(3), true, t0, Controls::default());
    let r = at(28.6 * DEG, 0.0) * RE;
    let spin = DVec3::Z * 7.292_115e-5;
    let rest = spin.cross(r);
    let running = view(EngineStatus::Running, 1.0);
    let off = view(EngineStatus::Off, 0.0);
    let x = |t: f64, v: &'static str, vel: DVec3, held: bool, left: bool| (t, v, vel, held, left);
    let _ = x;
    let run = |t: f64, view: &View, vel: DVec3, held: bool, stages_left: bool, p: &mut Program| {
        let x = Inputs {
            t: t0.add_seconds(t),
            view,
            rel: Some((r, rest + vel)),
            mu: MU,
            radius: RE,
            pole: DVec3::Z,
            spin,
            held,
            stages_left,
            jettison: false,
            heating: 0.0,
            settling: false,
            accel: 15.0,
            ve: 3_000.0,
            tail: 0.0,
            level: 1.0,
            level_min: 0.4,
            dt: 0.02,
        };
        step(&x, p)
    };
    let up = r.normalize();
    assert_eq!(run(0.0, &running, DVec3::ZERO, true, true, &mut p), Commands::default(), "on the clamps");
    let c = run(1.0, &running, up * 5.0, false, true, &mut p);
    assert_eq!((p.phase, c.hold, c.throttle), (Phase::Rise, Some(up), Some(1.0)));
    let c = run(11.0, &running, up * 100.0, false, true, &mut p);
    assert_eq!(p.phase, Phase::PitchOver);
    let tilt = math::acos(c.hold.unwrap().dot(up)) / DEG;
    assert!((tilt - PITCH_ANGLE / DEG).abs() < 1e-9, "{tilt}");
    let east = local(r, DVec3::Z).2;
    assert!(c.hold.unwrap().dot(east) > 0.0, "towards the east");
    // The velocity turned as far: the gravity turn, along it.
    let lean = (up * math::cos(0.05) + east * math::sin(0.05)) * 200.0;
    let c = run(15.0, &running, lean, false, true, &mut p);
    assert_eq!(p.phase, Phase::Turn);
    let c2 = run(15.02, &running, lean, false, true, &mut p);
    assert!((c2.hold.unwrap() - lean.normalize()).length() < 1e-12 && c.throttle == Some(1.0));
    // Burnout: staging, a press once quiet for the wait, then every wait.
    let mut presses = Vec::new();
    for k in 0..=300 {
        let t = 150.0 + 0.02 * f64::from(k);
        if run(t, &off, lean, false, true, &mut p).stage {
            presses.push((t - 150.0) as f32);
        }
    }
    assert_eq!(p.phase, Phase::Staging);
    assert_eq!(presses, [2.0, 4.0, 6.0], "every {STAGE_WAIT} s while nothing burns");
    run(157.0, &running, lean, false, true, &mut p);
    assert_eq!(p.phase, Phase::Guided);
    let mut q = p.clone();
    // Its engines stop with nothing left to stage: short.
    for t in [200.0, 203.0, 206.0] {
        run(t, &off, lean, false, false, &mut q);
    }
    assert_eq!(q.phase, Phase::Short);
}

/// The jettison rule (a fairing's): while an engine burns, the next stage
/// is pressed only when it is a jettison and the free-molecular heating is
/// under the setting, at most once a stage wait; never while the heating is
/// over it, nor for a stage that is not a jettison; in the gravity turn as
/// in the guided phase.
#[test]
fn a_jettison_waits_for_the_heating_to_fall() {
    let t0 = Epoch::new(100_000_000, 0.0);
    let r = at(9.0 * DEG, 0.3) * (RE + 120e3);
    let v = DVec3::new(-r.y, r.x, 0.0).normalize() * 3_500.0 + r.normalize() * 1_500.0;
    let running = view(EngineStatus::Running, 1.0);
    let settings = Settings::new(Target { perigee: 330e3, apogee: 685e3, inclination: 9.0 * DEG });
    // (phase, jettison next, heating W/m², seconds since the last press, pressed)
    let cases = [
        (Phase::Guided, true, 5_000.0, None, false),
        (Phase::Guided, true, 1_135.0, None, false),
        (Phase::Guided, true, 1_134.9, None, true),
        (Phase::Guided, true, 200.0, Some(1.0), false),
        (Phase::Guided, true, 200.0, Some(2.0), true),
        (Phase::Guided, false, 0.0, None, false),
        (Phase::Turn, true, 900.0, None, true),
        (Phase::Turn, false, 900.0, None, false),
    ];
    for (phase, jettison, heating, since, want) in cases {
        let mut p = Program::new(settings, crate::frame::NodeId(3), false, t0, Controls::default());
        p.phase = phase;
        let t = t0.add_seconds(100.0);
        p.pressed = since.map(|s| t.add_seconds(-s));
        let x = Inputs {
            t,
            view: &running,
            rel: Some((r, v)),
            mu: MU,
            radius: RE,
            pole: DVec3::Z,
            spin: DVec3::Z * 7.292_115e-5,
            held: false,
            stages_left: true,
            jettison,
            heating,
            settling: false,
            accel: 8.0,
            ve: 3_100.0,
            tail: 0.0,
            level: 1.0,
            level_min: 1.0,
            dt: 0.02,
        };
        let c = step(&x, &mut p);
        assert_eq!(c.stage, want, "{phase:?}, jettison {jettison}, {heating} W/m², pressed {since:?} s ago");
        assert_eq!(p.phase, phase, "it keeps flying");
        if want {
            assert_eq!(p.pressed, Some(t));
        }
    }
}
