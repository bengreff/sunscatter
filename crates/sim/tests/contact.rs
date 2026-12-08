//! Rigid-body ground contact scenarios (realism-1 §3e, D066): slopes the
//! craft holds or tips on, touchdowns it survives or not, and the rest
//! state (save/load, warp, frame rate). The craft is the small rocket of
//! parts with its legs out (`craft::small::legs_out`, D121): 13.6 t full,
//! 1.5 t empty, its feet 3.13 m out on its X and Y axes.
//!
//! Slopes are synthetic: the Moon's heightmap is replaced by a plane rising
//! to the north through the equator (no procedural detail).

use glam::{DMat3, DQuat, DVec3};
use sim::craft::{small, ContactKind, Craft};
use sim::ephem::Ephemeris;
use sim::frame::{NodeId, Vec3};
use sim::save::SaveGame;
use sim::sol;
use sim::terrain::Heightmap;
use sim::time::Epoch;
use sim::vessel::{Attitude, Controls, Destruction, Phase, Vessel, VesselId, VesselIds};
use sim::world::World;
use std::sync::Arc;

const DEG: f64 = std::f64::consts::PI / 180.0;

fn world() -> World {
    let path = format!("{}/../../{}", env!("CARGO_MANIFEST_DIR"), sol::EPHEMERIS_PATH);
    World::sol(Arc::new(Ephemeris::from_bytes(&std::fs::read(path).unwrap()).unwrap()))
}

fn t0() -> Epoch {
    sol::sol_epoch().add_seconds(5.0 * 86_400.0)
}

/// The Moon with a plane rising to the north at `deg` through the equator
/// (flat beyond ±30 km of height).
fn slope_world(deg: f64) -> World {
    let mut w = world();
    let moon = w.sources.iter_mut().find(|s| s.name == "Moon").unwrap().physical.as_mut().unwrap();
    let (width, height) = (2000usize, 1000usize);
    let tan = libm::tan(deg * DEG);
    let data: Vec<i16> = (0..width * height)
        .map(|k| {
            let lat = std::f64::consts::FRAC_PI_2 - ((k / width) as f64 + 0.5) * std::f64::consts::PI / height as f64;
            libm::round((tan * moon.radius_eq * lat).clamp(-30_000.0, 30_000.0)) as i16
        })
        .collect();
    moon.terrain = Some(Arc::new(Heightmap::from_vec(width, height, data)));
    moon.detail = None;
    w
}

/// Body → inertial rotation of `body` at `t`.
fn body_axes(w: &World, body: &str, t: Epoch) -> DMat3 {
    let rot = w.find(body).unwrap().physical.as_ref().unwrap().rotation;
    let col = |v: DVec3| rot.to_inertial(Vec3::from_raw(v), t).raw();
    DMat3::from_cols(col(DVec3::X), col(DVec3::Y), col(DVec3::Z))
}

/// Local east, north and up (body-fixed) at latitude/longitude (deg).
fn enu(lat: f64, lon: f64) -> (DVec3, DVec3, DVec3) {
    let (la, lo) = (lat * DEG, lon * DEG);
    let up = DVec3::new(libm::cos(la) * libm::cos(lo), libm::cos(la) * libm::sin(lo), libm::sin(la));
    let east = DVec3::Z.cross(up).normalize();
    (east, up.cross(east), up)
}

/// How to drop the craft.
struct Drop {
    body: &'static str,
    lat: f64,
    lon: f64,
    /// Ground slope rising to the north (deg), the craft aligned with it.
    slope: f64,
    /// Nose direction relative to the ground normal: `true` upside down.
    inverted: bool,
    /// Yaw of the feet (deg): 45 puts two feet downhill.
    yaw: f64,
    /// Gap between the lowest feet (or the nose, inverted) and the ground (m).
    gap: f64,
    /// Speed towards the ground (m/s).
    speed: f64,
    /// Speed along the ground, to the east (m/s).
    sideways: f64,
    /// Every tank's fill (a fraction of its capacity).
    fill: f64,
    debug: bool,
    /// The craft dropped.
    craft: fn() -> Arc<Craft>,
}

impl Default for Drop {
    fn default() -> Self {
        Drop {
            body: "Moon",
            lat: 0.0,
            lon: 20.0,
            slope: 0.0,
            inverted: false,
            yaw: 0.0,
            gap: 0.02,
            speed: 0.0,
            sideways: 0.0,
            fill: 1.0,
            debug: false,
            craft,
        }
    }
}

/// The ground normal of a plane rising to the north at `slope` (deg).
fn normal(d: &Drop) -> DVec3 {
    let (_, north, up) = enu(d.lat, d.lon);
    (up - north * libm::tan(d.slope * DEG)).normalize()
}

/// The craft every scenario drops.
fn craft() -> Arc<Craft> {
    small::legs_out()
}

/// The catalogue's lander (`craft/lander.ron`: the upper stage on four
/// `leg.landing` legs) with its legs swung out on their hinges
/// (`from_model::legs`, deployed as a configuration).
fn lander() -> Arc<Craft> {
    let id = sim::craft::from_model::id("lander");
    let def = sim::craft::registry::definition(&id).unwrap();
    let legs: Vec<u32> = def.parts.iter().filter(|p| p.name.starts_with("leg_")).map(|p| p.id).collect();
    assert_eq!(legs.len(), 4);
    sim::craft::craft_of(&id.with_deployed(&legs))
}

/// The lowest contact point along body Z (m): the feet.
fn feet_z(ship: &Vessel) -> f64 {
    ship.craft.contacts.iter().map(|c| c.pos.z).fold(f64::MAX, f64::min)
}

fn drop(w: &World, d: &Drop) -> Vessel {
    let src = w.find(d.body).unwrap();
    let p = src.physical.as_ref().unwrap();
    let mut ship = Vessel::coasting(w, VesselId(1), t0(), src.node, DVec3::X * 1e9, DVec3::ZERO, &(d.craft)());
    ship.set_fill(w, d.fill);
    let props = ship.mass_props();
    // Craft axes (body-fixed frame of the body): z along the normal, the
    // feet diagonal between +X and +Y downhill for yaw 45°.
    let n = normal(d);
    let (_, north, _) = enu(d.lat, d.lon);
    let down_hill = (-north - n * (-north).dot(n)).normalize();
    let e2 = n.cross(down_hill);
    let (c, s) = (libm::cos((d.yaw - 45.0) * DEG), libm::sin((d.yaw - 45.0) * DEG));
    let diag = down_hill * c + e2 * s;
    let side = n.cross(diag);
    let (x, y) = ((diag - side) * std::f64::consts::FRAC_1_SQRT_2, (diag + side) * std::f64::consts::FRAC_1_SQRT_2);
    let (x, y, z) = if d.inverted { (x, -y, -n) } else { (x, y, n) };
    let att_fixed = DQuat::from_mat3(&DMat3::from_cols(x, y, z)).normalize();
    // Height of the centre of mass above the ground along the normal.
    let reach = if d.inverted {
        (d.craft)().surface.positions.iter().map(|q| q.z).fold(f64::MIN, f64::max) - props.com.z
    } else {
        props.com.z - feet_z(&ship)
    };
    let ground = p.ground_point(d.lat * DEG, d.lon * DEG, 0.0).raw();
    let fixed = ground + n * (reach + d.gap);
    let b2i = body_axes(w, d.body, t0());
    let omega = p.rotation.omega(t0()).raw();
    let r = b2i * fixed;
    let (east, _, _) = enu(d.lat, d.lon);
    let v = omega.cross(r) - b2i * n * d.speed + b2i * (east - n * east.dot(n)).normalize() * d.sideways;
    let mut ship = Vessel::coasting(w, VesselId(1), t0(), src.node, r, v, &(d.craft)());
    ship.set_fill(w, d.fill);
    ship.set_debug(w, d.debug);
    ship.set_attitude(Attitude { q: (DQuat::from_mat3(&b2i) * att_fixed).normalize(), omega });
    ship
}

/// Whether the vessel is done moving: at rest, or broken up by its parts'
/// loads (D103: a craft of parts' hard impact, waiting for its split).
fn still(ship: &Vessel) -> bool {
    matches!(ship.phase, Phase::Landed { .. } | Phase::Crashed { .. }) || ship.breakup().is_some()
}

/// The impact that destroyed the vessel, or a part of it.
fn impact(ship: &Vessel) -> Option<Destruction> {
    let destroyed = ship.breakup().into_iter().flat_map(|b| b.destroyed.iter().map(|d| d.1));
    ship.destruction().into_iter().chain(destroyed).find(|d| matches!(d, Destruction::Impact { .. }))
}

/// Advances at 60 fps for `seconds` (stopping early once still if
/// `until_still`).
fn fly(w: &World, ship: &mut Vessel, seconds: f64, controls: &Controls, until_still: bool) {
    let start = ship.time;
    for k in 1..=(seconds * 60.0) as usize {
        ship.advance(w, start.add_seconds(k as f64 / 60.0), controls, usize::MAX);
        if until_still && still(ship) {
            return;
        }
    }
}

/// Angle (deg) between the craft's nose and `dir` (body-fixed).
fn tilt_from(w: &World, ship: &Vessel, body: &str, dir: DVec3) -> f64 {
    let b2i = body_axes(w, body, ship.time);
    let nose = b2i.transpose() * ship.attitude.nose();
    libm::acos(nose.dot(dir).clamp(-1.0, 1.0)) / DEG
}

/// Body-fixed position of the centre of mass.
fn fixed_of(w: &World, ship: &Vessel, body: &str) -> DVec3 {
    let (_, r, _) = ship.state(w);
    body_axes(w, body, ship.time).transpose() * r
}

#[test]
fn a_two_degree_slope_holds() {
    let w = slope_world(2.0);
    let d = Drop { slope: 2.0, ..Drop::default() };
    let mut ship = drop(&w, &d);
    let start = fixed_of(&w, &ship, "Moon");
    fly(&w, &mut ship, 30.0, &Controls::default(), true);
    let Phase::Landed { fixed, att_fixed, .. } = ship.phase else { panic!("not at rest: {:?}", ship.phase) };
    let n = normal(&d);
    // Settled on its feet (a few cm) without sliding, tilted with the slope.
    let moved = fixed.raw() - start;
    // The regularised friction creeps at ~stick_speed·tan 2°/μ ≈ 2 mm/s
    // while the gear bounces and settles.
    assert!((moved - n * moved.dot(n)).length() < 0.08, "slid {} m", moved.length());
    assert!(moved.dot(n) < 0.0 && moved.dot(n) > -0.1, "sank {} m", -moved.dot(n));
    let nose = att_fixed * DVec3::Z;
    let (_, _, up) = enu(d.lat, d.lon);
    // The downhill feet carry more of the tall craft's weight and sink ~1 cm
    // more over the 6.4 m between feet: ~0.1° more.
    assert!((libm::acos(nose.dot(up)) / DEG - 2.0).abs() < 0.15, "{}°", libm::acos(nose.dot(up)) / DEG);
    assert!(tilt_from(&w, &ship, "Moon", n) < 0.15);
}

/// Worst tilt from the slope normal (deg) over `seconds`, and the vessel.
fn tilt_on_slope(deg: f64, d: &Drop, seconds: usize) -> (f64, Vessel) {
    let w = slope_world(deg);
    let d = Drop { slope: deg, ..*d };
    let mut ship = drop(&w, &d);
    let mut worst: f64 = 0.0;
    for _ in 0..seconds {
        fly(&w, &mut ship, 1.0, &Controls::default(), false);
        worst = worst.max(tilt_from(&w, &ship, "Moon", normal(&d)));
    }
    (worst, ship)
}

#[test]
fn a_steep_slope_tips_the_craft_over() {
    // Empty tanks, two feet downhill: it tips once the centre of mass is
    // beyond the downhill edge of the feet (feet 3.13 m out on the axes, so
    // the edge is 3.13/√2 = 2.21 m from the axis), at atan(2.21 m / ~4 m) ≈
    // 29°; it would slide at atan(0.8) ≈ 39°. So a 24° slope holds and 34°
    // tips it over. Debug mode, so falling over does not destroy it.
    let d = Drop { yaw: 45.0, fill: 0.0, debug: true, ..Drop::default() };
    let ship = drop(&world(), &d);
    let edge = 3.1276 * std::f64::consts::FRAC_1_SQRT_2;
    let tip = libm::atan(edge / (ship.mass_props().com.z - feet_z(&ship))) / DEG;
    assert!(tip > 27.0 && tip < 31.0, "tip angle {tip}°");
    let (worst, ship) = tilt_on_slope(34.0, &d, 20);
    assert!(worst > 60.0, "34°: tilted at most {worst}° from the slope normal ({:?})", ship.phase);
    let (worst, ship) = tilt_on_slope(24.0, &d, 20);
    assert!(worst < 2.0 && matches!(ship.phase, Phase::Landed { .. }), "24°: {worst}°, {:?}", ship.phase);
    let (worst, ship) = tilt_on_slope(2.0, &d, 20);
    assert!(worst < 0.5 && matches!(ship.phase, Phase::Landed { .. }), "2°: {worst}°, {:?}", ship.phase);
}

#[test]
fn three_metres_per_second_on_the_gear_survives() {
    // Earth, over the (solid, flat) Atlantic: the hardest gravity.
    let w = world();
    let d = Drop { body: "Earth", lat: 0.0, lon: -25.0, speed: 3.0, gap: 0.05, ..Drop::default() };
    let mut ship = drop(&w, &d);
    fly(&w, &mut ship, 30.0, &Controls::default(), true);
    assert!(matches!(ship.phase, Phase::Landed { .. }), "{:?}", ship.phase);
    assert!(tilt_from(&w, &ship, "Earth", normal(&d)) < 0.1);
}

#[test]
fn twelve_metres_per_second_on_the_hull_destroys_the_craft() {
    let w = slope_world(0.0);
    let d = Drop { inverted: true, speed: 12.0, gap: 0.01, ..Drop::default() };
    let mut ship = drop(&w, &d);
    // Destroyed at the impact: a craft of parts breaks up there (D103; the
    // pieces are the game's split), within a few frames of the touch.
    let start = ship.time;
    fly(&w, &mut ship, 60.0, &Controls::default(), true);
    let Some(Destruction::Impact { speed, point }) = impact(&ship) else { panic!("{:?}", ship.phase) };
    assert_eq!(ship.craft.contacts[point as usize].kind, ContactKind::Hull);
    assert!((speed - 12.0).abs() < 0.1, "{speed} m/s");
    assert!(ship.time.seconds_since(start) < 10.0 / 60.0, "destroyed at the impact");
    // Debug mode: infinite impact tolerance.
    let mut debug = drop(&w, &Drop { debug: true, ..d });
    fly(&w, &mut debug, 2.0, &Controls::default(), true);
    assert!(impact(&debug).is_none());
    // On the gear at 12 m/s the feet bottom out still too fast.
    let mut gear = drop(&w, &Drop { inverted: false, ..d });
    fly(&w, &mut gear, 60.0, &Controls::default(), true);
    let Some(Destruction::Impact { point, speed }) = impact(&gear) else { panic!("{:?}", gear.phase) };
    println!("gear at 12 m/s: point {point} ({:?}) at {speed} m/s", gear.craft.contacts[point as usize].kind);
}

/// Lands on the 2° slope, saving and loading every `save_every` frames.
fn land_with_saves(w: &World, save_every: Option<usize>) -> Vessel {
    let mut ship = drop(w, &Drop { slope: 2.0, speed: 1.0, ..Drop::default() });
    let start = ship.time;
    for k in 1..=(20.0 * 60.0) as usize {
        ship.advance(w, start.add_seconds(k as f64 / 60.0), &Controls::default(), usize::MAX);
        if save_every.is_some_and(|n| k % n == 0) {
            let mut ids = VesselIds::default();
            ids.allocate();
            let text = SaveGame::capture(w, ship.time, std::slice::from_ref(&ship), ids, 0).to_ron();
            ship = SaveGame::from_ron(&text).unwrap().vessels.remove(0);
        }
    }
    ship
}

#[test]
fn the_resting_pose_is_identical_after_save_and_load() {
    let w = slope_world(2.0);
    let plain = land_with_saves(&w, None);
    assert!(matches!(plain.phase, Phase::Landed { .. }));
    // Saved and loaded every 7 frames while bouncing, settling and resting.
    assert_eq!(land_with_saves(&w, Some(7)), plain);
}

#[test]
fn sixty_fps_and_one_jump_land_identically() {
    let w = slope_world(2.0);
    let mut frames = drop(&w, &Drop { slope: 2.0, speed: 2.0, ..Drop::default() });
    let mut jump = frames.clone();
    let end = frames.time.add_seconds(20.0);
    fly(&w, &mut frames, 20.0, &Controls::default(), false);
    jump.advance(&w, end, &Controls::default(), usize::MAX);
    assert!(matches!(frames.phase, Phase::Landed { .. }));
    assert_eq!(frames, jump);
}

#[test]
fn landed_for_a_day_at_a_million_x_never_wakes() {
    let w = slope_world(2.0);
    let mut ship = drop(&w, &Drop { slope: 2.0, ..Drop::default() });
    let controls = Controls { sas: true, ..Controls::default() };
    fly(&w, &mut ship, 20.0, &controls, true);
    let Phase::Landed { body, fixed, att_fixed } = ship.phase.clone() else { panic!("{:?}", ship.phase) };
    let start = ship.time;
    let mut t = start;
    while t.seconds_since(start) < 86_400.0 {
        t = t.add_seconds(1e6 / 60.0);
        ship.advance(&w, t, &controls, usize::MAX);
        assert_eq!(ship.phase, Phase::Landed { body, fixed, att_fixed });
    }
    // Rotation input wakes it; it settles again where it was.
    let turn = Controls { rotate: DVec3::Z * 0.1, ..controls };
    ship.advance(&w, t.add_seconds(0.1), &turn, usize::MAX);
    assert!(matches!(ship.phase, Phase::Powered { .. }));
    let _: NodeId = body;
}

/// The four control cases the scenarios run in: SAS off and on, debug
/// mode off and on.
const CASES: [(bool, bool); 4] = [(false, false), (true, false), (false, true), (true, true)];

/// Flies at 60 fps for up to `seconds`, calling `each` after every frame;
/// stops once still.
fn fly_watching(w: &World, ship: &mut Vessel, seconds: f64, controls: &Controls, mut each: impl FnMut(&Vessel)) {
    let start = ship.time;
    for k in 1..=(seconds * 60.0) as usize {
        ship.advance(w, start.add_seconds(k as f64 / 60.0), controls, usize::MAX);
        each(ship);
        if still(ship) {
            return;
        }
    }
}

#[test]
fn a_drop_from_two_metres_bounces_then_settles() {
    // Moon, flat: 2.5 m/s at touchdown. The gear (ζ ≈ 0.3) throws the
    // craft back up (its centre of mass rises after the first contact),
    // then it settles upright and freezes.
    let w = slope_world(0.0);
    for (sas, debug) in CASES {
        let d = Drop { gap: 2.0, debug, ..Drop::default() };
        let mut ship = drop(&w, &d);
        let touch = fixed_of(&w, &ship, "Moon").length() - 2.0;
        let (mut lowest, mut rise) = (f64::INFINITY, 0.0f64);
        let controls = Controls { sas, ..Controls::default() };
        fly_watching(&w, &mut ship, 30.0, &controls, |s| {
            let h = fixed_of(&w, s, "Moon").length();
            if h < touch {
                lowest = lowest.min(h);
            }
            rise = rise.max(h - lowest);
        });
        assert!(rise > 0.05, "sas {sas} debug {debug}: rose {rise} m after the first contact");
        assert!(matches!(ship.phase, Phase::Landed { .. }), "sas {sas} debug {debug}: {:?}", ship.phase);
        assert!(tilt_from(&w, &ship, "Moon", normal(&d)) < 0.5, "sas {sas} debug {debug}");
    }
}

/// The catalogue's lander on its own legs (FOUNDATION-3: a build's
/// `leg.landing` hinges deployed, its feet the contact points, their spring
/// the leg's derived stiffness, stroke and crush): dropped from 2 m on the
/// flat Moon at its loading (3.2 t: four times the 800 kg its legs are
/// designed for, so their crush cores carry its lunar weight with room;
/// `set_fill` does not reach a build's tanks yet), it lands on its four
/// feet, upright, and comes to rest.
#[test]
fn the_lander_stands_on_its_legs_after_a_drop() {
    let w = slope_world(0.0);
    let feet = lander().cells.contacts.iter().filter(|c| c.kind == ContactKind::Foot).count();
    assert_eq!(feet, 4, "a foot on each leg");
    for (sas, debug) in CASES {
        let d = Drop { gap: 2.0, debug, craft: lander, ..Drop::default() };
        let mut ship = drop(&w, &d);
        let controls = Controls { sas, ..Controls::default() };
        fly_watching(&w, &mut ship, 30.0, &controls, |_| {});
        let tilt = tilt_from(&w, &ship, "Moon", normal(&d));
        println!("lander, sas {sas} debug {debug}: {:?}, {tilt:.2}° from upright, {:.0} kg", ship.phase, ship.mass());
        assert!(matches!(ship.phase, Phase::Landed { .. }), "sas {sas} debug {debug}: {:?}", ship.phase);
        assert!(tilt < 0.5 && impact(&ship).is_none(), "sas {sas} debug {debug}: {tilt}°");
    }
}

#[test]
fn a_sideways_touchdown_slides_then_stops() {
    // Moon, flat: set down (2 cm above the ground) moving 0.8 m/s east
    // (below the ~1 m/s that would tip the tall craft over its feet; a
    // vertical touchdown speed would take μ times its speed at once, in
    // the impact's friction). Friction stops it within about v²/(2μg) ≈
    // 0.25 m, upright.
    let w = slope_world(0.0);
    for (sas, debug) in CASES {
        let d = Drop { sideways: 0.8, debug, ..Drop::default() };
        let mut ship = drop(&w, &d);
        let start = fixed_of(&w, &ship, "Moon");
        let controls = Controls { sas, ..Controls::default() };
        fly_watching(&w, &mut ship, 30.0, &controls, |_| {});
        let Phase::Landed { fixed, .. } = ship.phase else { panic!("sas {sas} debug {debug}: {:?}", ship.phase) };
        let n = normal(&d);
        let moved = fixed.raw() - start;
        let slid = (moved - n * moved.dot(n)).length();
        println!("sas {sas} debug {debug}: slid {slid:.3} m");
        // It would have gone 0.8 m/s × ~0.07 s of the gap before touching.
        assert!(slid > 0.1 && slid < 1.0, "sas {sas} debug {debug}: slid {slid} m");
        assert!(tilt_from(&w, &ship, "Moon", n) < 1.0, "sas {sas} debug {debug}");
        assert!(ship.destruction().is_none());
    }
}

#[test]
fn a_steep_slope_tips_it_over_and_it_comes_to_rest_lying_down() {
    // Moon, 35°, two feet downhill, full: past the tip angle (~32°). The
    // weight's moment about the downhill feet (13.6 t × 1.62 m/s² × ~0.3 m
    // ≈ 7 kN·m, growing as it leans) exceeds the attitude control's
    // ~2.6 kN·m about the diagonal, so SAS cannot stop it. It falls over
    // (the nose may hit hard enough to break it up, not in debug mode),
    // never frozen mid-fall: at rest lying down, or (its round hull's
    // friction, 0.5, is below tan 35°) sliding on down the slope, live.
    let w = slope_world(35.0);
    for (sas, debug) in CASES {
        let d = Drop { slope: 35.0, yaw: 45.0, debug, ..Drop::default() };
        let mut ship = drop(&w, &d);
        let controls = Controls { sas, ..Controls::default() };
        fly_watching(&w, &mut ship, 120.0, &controls, |_| {});
        let tilt = tilt_from(&w, &ship, "Moon", normal(&d));
        println!("sas {sas} debug {debug}: {tilt:.1}° from the slope normal, {:?}", impact(&ship));
        let (_, r, v) = ship.state(&w);
        let sliding = (v - w.find("Moon").unwrap().physical.as_ref().unwrap().rotation.omega(ship.time).raw().cross(r))
            .length()
            > 1.0;
        assert!(still(&ship) || sliding, "sas {sas} debug {debug}: {:?}", ship.phase);
        assert!(tilt > 60.0, "sas {sas} debug {debug}: {tilt}° from the slope normal");
        assert!(!debug || impact(&ship).is_none());
    }
}

#[test]
fn sas_balances_the_craft_within_its_torque_authority() {
    // Moon, 30°, empty (tip angle ~29°): the overhang's moment (1.5 t ×
    // 1.62 m/s² × ~0.1 m ≈ 0.2 kN·m) is well within the ~2.6 kN·m
    // authority about the diagonal. With SAS the craft leans onto its
    // downhill feet and is held there, balanced and live (not at rest: two
    // feet do not hold it); without, it falls over.
    let w = slope_world(30.0);
    let d = Drop { slope: 30.0, yaw: 45.0, fill: 0.0, debug: true, ..Drop::default() };
    let mut held = drop(&w, &d);
    let sas = Controls { sas: true, ..Controls::default() };
    fly_watching(&w, &mut held, 25.0, &sas, |_| {});
    let before = tilt_from(&w, &held, "Moon", normal(&d));
    fly_watching(&w, &mut held, 5.0, &sas, |_| {});
    let tilt = tilt_from(&w, &held, "Moon", normal(&d));
    assert!(matches!(held.phase, Phase::Powered { .. }) && tilt > 2.0 && tilt < 25.0, "{tilt}° {:?}", held.phase);
    assert!((tilt - before).abs() < 0.5, "held: {before}° → {tilt}°");
    let mut free = drop(&w, &d);
    fly_watching(&w, &mut free, 120.0, &Controls::default(), |_| {});
    assert!(tilt_from(&w, &free, "Moon", normal(&d)) > 60.0);
}

#[test]
fn landed_with_throttle_lifts_off() {
    let w = world();
    let t = sol::sol_epoch().add_seconds(86_400.0);
    for (sas, debug) in CASES {
        let mut ship = Vessel::landed_at(&w, VesselId(1), "Earth", 28.6082, -80.6041, t, &craft());
        ship.set_debug(&w, debug);
        assert_eq!(ship.next_stage(&w).unwrap().0, "Ignition");
        let h0 = ship.state(&w).1.length();
        let controls = Controls { sas, throttle: 1.0, ..Controls::default() };
        let start = ship.time;
        for k in 1..=5 * 60 {
            ship.advance(&w, start.add_seconds(k as f64 / 60.0), &controls, usize::MAX);
        }
        // 400 kN on 13.6 t: ~20 m/s² up for the 4 s after the start.
        let climbed = ship.state(&w).1.length() - h0;
        assert!(climbed > 30.0, "sas {sas} debug {debug}: climbed {climbed} m");
        assert!(matches!(ship.phase, Phase::Powered { .. }));
    }
}

#[test]
fn the_rocket_stands_on_the_pad_at_spawn_and_after_save_and_load() {
    let w = world();
    let t = sol::sol_epoch().add_seconds(86_400.0);
    let ship = Vessel::landed_at(&w, VesselId(1), "Earth", 28.6082, -80.6041, t, &craft());
    let Phase::Landed { fixed, .. } = ship.phase else { panic!("{:?}", ship.phase) };
    let mut ids = VesselIds::default();
    ids.allocate();
    let text = SaveGame::capture(&w, t, std::slice::from_ref(&ship), ids, 0).to_ron();
    let mut loaded = SaveGame::from_ron(&text).unwrap().vessels.remove(0);
    assert_eq!(loaded, ship);
    // After the load its pose is checked again: it holds, so it stays.
    for (sas, debug) in CASES {
        let mut s = loaded.clone();
        s.set_debug(&w, debug);
        let controls = Controls { sas, ..Controls::default() };
        let start = s.time;
        for k in 1..=10 * 60 {
            s.advance(&w, start.add_seconds(k as f64 / 60.0), &controls, usize::MAX);
        }
        // A debug-mode change wakes it; it settles again on its feet.
        let Phase::Landed { fixed: now, .. } = s.phase else { panic!("sas {sas} debug {debug}: {:?}", s.phase) };
        assert!(
            (now.raw() - fixed.raw()).length() < 0.2,
            "sas {sas} debug {debug}: moved {}",
            (now.raw() - fixed.raw()).length()
        );
    }
    loaded.advance(&w, t.add_seconds(3600.0), &Controls::default(), usize::MAX);
    assert_eq!(loaded.phase, ship.phase);
}
