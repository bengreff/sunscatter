//! Limbo (`docs/technical/limbo.md`, D081): craft on rails under continuous
//! forces (thin-air drag, radiation pressure) evolve to the same
//! bits whatever the warp: one call, game frames at 1×, 1,000× and
//! 1,000,000× (the game's budgets and look-ahead), and across a save.

use glam::DVec3;
use sim::ephem::Ephemeris;
use sim::kepler::Elements;
use sim::save::SaveGame;
use sim::sol;
use sim::time::Epoch;
use sim::vessel::{Controls, HoldMode, Phase, Vessel, VesselId, VesselIds};
use sim::world::World;
use std::sync::Arc;

fn world() -> World {
    let path = format!("{}/../../{}", env!("CARGO_MANIFEST_DIR"), sol::EPHEMERIS_PATH);
    World::sol(Arc::new(Ephemeris::from_bytes(&std::fs::read(path).unwrap()).unwrap()))
}

fn t0() -> Epoch {
    sol::sol_epoch().add_seconds(3.0 * 86_400.0)
}

const RE: f64 = 6_378_137.0;
const DAY: f64 = 86_400.0;

/// The game's per-frame budgets (`crates/game/src/state.rs`).
const COAST_STEPS_PER_FRAME: usize = 1_200;
const LOOKAHEAD_STEPS_PER_FRAME: usize = 1_500;

/// The small rocket of parts (`sim::craft::small`) coasting on `el`
/// (Earth), every tank at `fill`.
fn ship(w: &World, el: Elements, fill: f64) -> Vessel {
    let earth = w.find("Earth").unwrap();
    let (r, v) = el.to_state(earth.gm);
    let mut s = Vessel::coasting(w, VesselId(1), t0(), earth.node, r, v, &sim::craft::small::rocket());
    s.set_fill(w, fill);
    assert!(matches!(s.phase, Phase::Coasting { .. }));
    s
}

fn circular(height: f64, i: f64) -> Elements {
    Elements { a: RE + height, e: 0.0005, i, raan: 1.0, argp: 0.5, mean_anomaly: 0.0 }
}

fn sas(hold: HoldMode) -> Controls {
    Controls { sas: true, hold, ..Controls::default() }
}

/// Flies `v` from its time to `end` in frames of `dt` as the game does:
/// each frame advances with the game's budget (the clock held back where
/// the vessel falls behind), then looks a low orbit ahead.
fn fly(w: &World, v: &mut Vessel, end: Epoch, dt: f64, controls: &Controls) {
    let mut clock = v.time;
    while clock < end {
        let target = clock.add_seconds(dt);
        let target = if target > end { end } else { target };
        clock = v.advance(w, target, controls, COAST_STEPS_PER_FRAME);
        v.extend_coast(w, clock.add_seconds(6_000.0), LOOKAHEAD_STEPS_PER_FRAME);
    }
}

/// Two vessels flown to the same time are the same bits: state, attitude,
/// mass, temperatures and (extended alike) the stored trajectory.
fn assert_same(w: &World, a: &mut Vessel, b: &mut Vessel, what: &str) {
    assert_eq!(a.time, b.time, "{what}: time");
    assert_eq!(a.state(w), b.state(w), "{what}: state");
    assert_eq!(a.attitude, b.attitude, "{what}: attitude");
    assert_eq!(a.mass(), b.mass(), "{what}: mass");
    assert_eq!(a.thermal(), b.thermal(), "{what}: temperatures");
    if let (Some(ta), Some(tb)) = (a.trajectory(), b.trajectory()) {
        let until = if ta.computed_until() > tb.computed_until() { ta.computed_until() } else { tb.computed_until() };
        a.extend_coast(w, until, usize::MAX);
        b.extend_coast(w, until, usize::MAX);
    }
    assert_eq!(a, b, "{what}: vessel");
}

/// Flies a copy of `start` over `span` in one call and in frames of each
/// `dt`, and checks they agree bit for bit. Returns the one-call vessel.
fn same_at_every_warp(w: &World, start: &Vessel, span: f64, frames: &[f64], controls: &Controls) -> Vessel {
    let end = start.time.add_seconds(span);
    let mut jump = start.clone();
    assert_eq!(jump.advance(w, end, controls, usize::MAX), end);
    for &dt in frames {
        let mut framed = start.clone();
        fly(w, &mut framed, end, dt, controls);
        assert_same(w, &mut framed, &mut jump.clone(), &format!("frames of {dt} s"));
    }
    jump
}

#[test]
fn a_year_of_drag_decay_and_systems_is_the_same_at_every_warp() {
    let w = world();
    // 350 km: the small rocket full (~14 t, held prograde, end on) loses
    // tens of km in a year (lower, boiling off its LOX, it would reach the
    // live boundary within the year). Its systems run on their lattice: its
    // body-mounted cells charge its battery when the Sun is on their side
    // and it carries the loads in eclipse; its LOX boils off.
    let s = ship(&w, circular(350_000.0, 0.9), 1.0);
    let controls = sas(HoldMode::Prograde);
    same_at_every_warp(&w, &s, 60.0, &[1.0 / 60.0], &controls);
    same_at_every_warp(&w, &s, 2.0 * DAY, &[1_000.0 / 60.0], &controls);
    let year = same_at_every_warp(&w, &s, 365.0 * DAY, &[1e6 / 60.0], &controls);
    let earth = w.find("Earth").unwrap();
    let (_, r, v) = year.state(&w);
    let a = Elements::from_state(r, v, earth.gm).a;
    let (charge, boiled) = (year.ship().unwrap().batteries[0].charge, s.propellant() - year.propellant());
    println!(
        "a year at 350 km: semi-major axis {:.1} km lower; battery {:.2} MJ; {boiled:.0} kg boiled off",
        (RE + 350_000.0 - a) / 1e3,
        charge / 1e6,
    );
    assert!(a < RE + 350_000.0 - 5_000.0, "{a}");
    // Every lattice point of the year was stepped; the LOX boiled off
    // (the tanks' own law, D119) and the cells kept the battery up.
    assert_eq!(year.systems.epoch, Some(year.time));
    assert!(boiled > 10.0, "{boiled} kg");
    assert!(charge > 0.0, "{charge} J");
}

/// The catalogue's capsule (`craft/capsule.ron`) coasting on `el` (Earth).
fn capsule(w: &World, el: Elements) -> Vessel {
    let earth = w.find("Earth").unwrap();
    let (r, v) = el.to_state(earth.gm);
    let craft = sim::craft::craft_of(&sim::craft::from_model::id("capsule"));
    let s = Vessel::coasting(w, VesselId(1), t0(), earth.node, r, v, &craft);
    assert!(matches!(s.phase, Phase::Coasting { .. }));
    s
}

/// A build's battery's state of charge (0 to 1).
fn soc(v: &Vessel) -> f64 {
    let (i, s) = v.interior().unwrap();
    let (c, p) = (i.power.as_ref().unwrap(), s.power.as_ref().unwrap());
    c.solver.battery(p, 0).0
}

/// A build's body-mounted cells on its power circuit (FOUNDATION-3): the
/// capsule held still with its +X cell panel facing the Sun keeps its
/// battery up through three hours at 400 km (0.5 m² at its efficiency in
/// sunlight outweighs its loads: computer 60 W, IMU 15, radio 15, the
/// scrubber's fan 40, distribution 3), stepped on the coast's lattice the
/// same at every warp; nose to the Sun its side panels see nothing and the
/// loads drain it.
#[test]
fn the_capsules_cells_charge_its_battery_on_the_lattice() {
    let w = world();
    let snap = w.snapshot(t0());
    let earth = w.find("Earth").unwrap().node;
    let to_sun = snap.relative_r(w.find("Sun").unwrap().node, earth).normalize();
    let held = |q: glam::DQuat| {
        let mut v = capsule(&w, circular(400_000.0, 0.9));
        v.set_attitude(sim::vessel::Attitude { q, omega: DVec3::ZERO });
        v
    };
    // Body +X onto body +Z (a quarter turn about Y), then +Z to the Sun.
    let x_to_z = glam::DQuat::from_xyzw(0.0, -std::f64::consts::FRAC_1_SQRT_2, 0.0, std::f64::consts::FRAC_1_SQRT_2);
    let face = held(sim::vessel::quat_z_to(to_sun) * x_to_z);
    let nose = held(sim::vessel::quat_z_to(to_sun));
    let lit = same_at_every_warp(&w, &face, 3.0 * 3_600.0, &[1_000.0 / 60.0], &Controls::default());
    let mut dark = nose.clone();
    dark.advance(&w, t0().add_seconds(3.0 * 3_600.0), &Controls::default(), usize::MAX);
    println!("three hours at 400 km: battery {:.4} facing the Sun, {:.4} nose to it", soc(&lit), soc(&dark));
    assert!(soc(&lit) > 0.8 && soc(&dark) < 0.5, "{} {}", soc(&lit), soc(&dark));
}

/// A build's life support (FOUNDATION-3, `net::scrubber`): the capsule's
/// LiOH bed, its fan on the capsule's power, takes its three crew's CO₂ on the
/// coast's lattice, holding the cabin near its equilibrium (149 Pa, by
/// hand in `net::scrubber`'s test);
/// what it took is what they made less what the air holds; the bed is
/// spent after its five days and the CO₂ climbs.
#[test]
fn the_capsules_bed_scrubs_its_cabin_on_the_lattice() {
    let w = world();
    let mut v = capsule(&w, circular(400_000.0, 0.9));
    let controls = Controls::default();
    let air = |v: &Vessel| v.interior().unwrap().1.cabin.unwrap();
    let cabin = v.interior().unwrap().0.cabin.clone().unwrap();
    v.advance(&w, t0().add_seconds(DAY), &controls, usize::MAX);
    let a = air(&v);
    let made = 3.0 * 1.04;
    let p = cabin.scrubber.partial_pressure(&a, 295.0);
    println!(
        "a day: CO2 {:.4} kg ({p:.0} Pa at 295 K), the bed took {:.3} kg of {:.2}; it lasts {:.2} days more",
        a.co2,
        a.taken,
        cabin.scrubber.capacity,
        cabin.scrubber.left(&a) / DAY
    );
    assert!((p - 148.9).abs() < 2.0, "{p} Pa");
    assert!((a.taken + a.co2 - made).abs() < 1e-3 * made, "{} + {}", a.taken, a.co2);
    v.advance(&w, t0().add_seconds(6.0 * DAY), &controls, usize::MAX);
    let spent = air(&v);
    println!("six days: CO2 {:.2} kg, the bed took {:.3} kg", spent.co2, spent.taken);
    assert!((spent.taken - cabin.scrubber.capacity).abs() < 1e-9 && spent.co2 > 2.0, "{spent:?}");
}

#[test]
fn systems_continue_bit_for_bit_after_a_save_between_lattice_points() {
    let w = world();
    let mut s = ship(&w, circular(400_000.0, 0.9), 0.5);
    let controls = sas(HoldMode::Stability);
    let mid = t0().add_seconds(5_000.0 + 12.345);
    fly(&w, &mut s, mid, 1.0 / 60.0 * 600.0, &controls);
    assert!(s.systems.epoch.unwrap() < mid, "between lattice points");
    let mut ids = VesselIds::default();
    ids.allocate();
    let text = SaveGame::capture(&w, mid, std::slice::from_ref(&s), ids, 0).to_ron();
    let mut loaded = SaveGame::from_ron(&text).unwrap().vessels.remove(0);
    assert_eq!(loaded, s);
    let end = t0().add_seconds(2.0 * DAY);
    fly(&w, &mut s, end, 1e3 / 60.0, &controls);
    fly(&w, &mut loaded, end, 1e6 / 60.0, &controls);
    assert_same(&w, &mut loaded, &mut s, "after load");
}

#[test]
fn a_year_of_radiation_pressure_is_the_same_at_every_warp() {
    let w = world();
    // 20,000 km: no air; light, eclipses twice a year. Stability hold and
    // torque-free tumbling.
    let el = Elements { a: RE + 20_000_000.0, e: 0.01, i: 0.9, raan: 1.0, argp: 0.5, mean_anomaly: 0.0 };
    let s = ship(&w, el, 0.05);
    for controls in [sas(HoldMode::Stability), Controls::default()] {
        let mut spun = s.clone();
        spun.set_attitude(sim::vessel::Attitude { q: spun.attitude.q, omega: DVec3::new(0.01, 0.002, 0.03) });
        same_at_every_warp(&w, &spun, 60.0, &[1.0 / 60.0], &controls);
        same_at_every_warp(&w, &spun, 3.0 * DAY, &[1_000.0 / 60.0], &controls);
        same_at_every_warp(&w, &spun, 365.0 * DAY, &[1e6 / 60.0], &controls);
    }
}
