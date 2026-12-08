//! A build flies under its own power on the new networks (exterior-physics-
//! audit.md gap 5; `sim::craft::interior`): its fluids step through
//! `sim::net` each live tick, its engine's thrust acts at its mount, its
//! mass is what its tanks hold. CORE's fixture (`model-small`) burns in a
//! 400 km orbit: its Δv against the rocket equation from its own masses,
//! mass conserved, the same bits twice, frames equal one jump.

use glam::DVec3;
use sim::craft::command::ShipCommand;
use sim::craft::state::OrderKind;
use sim::craft::{craft_of, from_model, Craft};
use sim::ephem::Ephemeris;
use sim::kepler::Elements;
use sim::sol;
use sim::time::Epoch;
use sim::vessel::{Attitude, Controls, Phase, Vessel, VesselId};
use sim::world::World;
use std::sync::Arc;

fn world() -> World {
    let path = format!("{}/../../{}", env!("CARGO_MANIFEST_DIR"), sol::EPHEMERIS_PATH);
    World::sol(Arc::new(Ephemeris::from_bytes(&std::fs::read(path).unwrap()).unwrap()))
}

fn t0() -> Epoch {
    sol::sol_epoch().add_seconds(2.0 * 86_400.0)
}

/// `craft` in a 400 km orbit, nose along its velocity.
fn parked(w: &World, craft: &Arc<Craft>) -> Vessel {
    let earth = w.find("Earth").unwrap();
    let (r, v) =
        Elements { a: 6_778_137.0, e: 0.001, i: 0.9, raan: 1.0, argp: 0.5, mean_anomaly: 0.0 }.to_state(earth.gm);
    let mut x = Vessel::coasting(w, VesselId(1), t0(), earth.node, r, v, craft);
    x.set_attitude(Attitude { q: sim::vessel::quat_z_to(v.normalize()), omega: DVec3::ZERO });
    x
}

/// One row of a flight's time series (for the owner's plots).
struct Row {
    t: f64,
    altitude: f64,
    speed: f64,
    gamma: f64,
    mass: f64,
    thrust: f64,
    pc: f64,
    q: f64,
}

/// The row of `x` now, `t` seconds after `t0`: altitude above Earth's
/// equatorial radius, inertial speed relative to Earth, flight-path angle
/// (deg), mass, thrust, the first engine's chamber pressure and the dynamic
/// pressure (zero above the air).
fn row(w: &World, x: &Vessel, t0: Epoch) -> Row {
    let earth = w.find("Earth").unwrap();
    let (anchor, r, v) = x.state(w);
    let rel = w.eph.relative(anchor, earth.node, x.time);
    let (r, v) = (r + rel.r, v + rel.v);
    let (i, s) = x.interior().unwrap();
    let pc = i.chamber_pressures(s).first().copied().unwrap_or(0.0);
    let (anchor, r0, v0) = x.state(w);
    let q = sim::vessel::air_at(w, &w.snapshot(x.time), anchor, r0, v0).map_or(0.0, |a| a.q());
    Row {
        t: x.time.seconds_since(t0),
        altitude: r.length() - earth.physical.as_ref().unwrap().radius_eq,
        speed: v.length(),
        gamma: (r.dot(v) / (r.length() * v.length())).asin().to_degrees(),
        mass: x.mass(),
        thrust: i.output(s, 0.0).thrust,
        pc,
        q,
    }
}

/// Writes rows as CSV to `$SUNSCATTER_FLIGHT_CSV/<name>.csv` when that
/// directory is set (a hand run for the plots; CI writes nothing).
fn write_csv(name: &str, rows: &[Row]) {
    let Ok(dir) = std::env::var("SUNSCATTER_FLIGHT_CSV") else { return };
    let mut text = String::from("t_s,altitude_m,speed_m_s,flight_path_deg,mass_kg,thrust_n,chamber_pressure_pa,q_pa\n");
    for r in rows {
        text += &format!(
            "{:.3},{:.3},{:.4},{:.5},{:.4},{:.2},{:.1},{:.3}\n",
            r.t, r.altitude, r.speed, r.gamma, r.mass, r.thrust, r.pc, r.q
        );
    }
    let path = std::path::Path::new(&dir).join(format!("{name}.csv"));
    std::fs::write(&path, text).unwrap();
    println!("wrote {}", path.display());
}

/// The engine's thrust (N) at the vessel's state, from its interior.
fn thrust(x: &Vessel) -> f64 {
    let def = x.ship_def().unwrap();
    def.interior.as_ref().unwrap().output(x.ship().unwrap().interior.as_ref().unwrap(), 0.0).thrust
}

/// The fixture, its engine lit at `ignite` and shut 20 s later (orders at
/// epochs off every lattice).
fn burning(w: &World) -> (Vessel, Epoch, Epoch) {
    let mut x = parked(w, &craft_of(&from_model::id("small")));
    let ignite = t0().add_seconds(10.123);
    let cut = ignite.add_seconds(20.0);
    x.order_at(ignite, OrderKind::Command(ShipCommand::Ignite("engine".into()))).unwrap();
    x.order_at(cut, OrderKind::Command(ShipCommand::Shutdown("engine".into()))).unwrap();
    (x, ignite, cut)
}

/// Flies `x` live from `start` until its engines stop (the cutoff's tick
/// returns it to a coast) or `until`, tick by tick: the Δv it flew (summed
/// proper acceleration), the rocket equation's Δv from its own masses tick
/// by tick (each tick's thrust over the mass it burned, times the log of
/// its mass ratio), the total impulse, and the rows every `every` ticks.
fn fly_burn(w: &World, x: &mut Vessel, start: Epoch, until: Epoch, every: usize) -> (f64, f64, f64, Vec<Row>) {
    let (mut dv, mut model, mut impulse, mut k) = (0.0, 0.0, 0.0, 0);
    let mut rows = vec![row(w, x, start)];
    while x.time < until {
        k += 1;
        let (f, m) = (thrust(x), x.mass());
        let before = x.time;
        x.advance(w, start.add_seconds(0.02 * k as f64 + 1e-6), &Controls::idle(), usize::MAX);
        if !matches!(x.phase, Phase::Powered { .. }) {
            break;
        }
        let (h, m1) = (x.time.seconds_since(before), x.mass());
        dv += x.ship().unwrap().accel.length() * h;
        model += if m1 < m { f * h / (m - m1) * (m / m1).ln() } else { f / m * h };
        impulse += f * h;
        if k % every == 0 {
            rows.push(row(w, x, start));
        }
    }
    (dv, model, impulse, rows)
}

/// The generic launcher's upper stage, pressure-fed, burns 60 s from a
/// 400 km parking orbit on its own network (bottle, regulators, tanks,
/// lines, valves, chamber): the Δv it flies is its thrust over its mass
/// and the rocket equation's from its own masses; the mass it loses is
/// what its chamber burned; the helium only moves from the bottle to the
/// ullages.
/// The fixture's engine burns 20 s in orbit on its tank's blowdown. Tick by
/// tick, the proper acceleration the vessel flew (summed: the Δv) is its
/// engine's thrust over its mass at each tick's start; the Δv is the
/// rocket equation's from its own masses and the burn's mean Isp (total
/// impulse over propellant); the mass it lost is what the chamber burned.
/// It coasts again after the cutoff.
#[test]
fn a_build_burns_in_orbit_on_its_own_network() {
    let w = world();
    let (mut x, ignite, cut) = burning(&w);
    x.advance(&w, ignite, &Controls::idle(), usize::MAX);
    let m0 = x.mass();
    let (dv, model, impulse, rows) = fly_burn(&w, &mut x, ignite, cut.add_seconds(1.0), 5);
    assert!(x.time >= cut, "live until the cutoff");
    write_csv("fixture_orbit_burn", &rows);
    let m1 = x.mass();
    let isp_mean = impulse / (m0 - m1);
    let rocket = isp_mean * (m0 / m1).ln();
    let burned: f64 = x.ship().unwrap().interior.as_ref().unwrap().islands[0].burned.iter().map(|b| b[0] + b[1]).sum();
    println!(
        "fixture burn, 20 s in orbit: mass {m0:.3} → {m1:.3} kg (burned {burned:.4} kg); \
         Δv flown {dv:.6} m/s, rocket equation tick by tick {model:.6} m/s, with the mean Isp {rocket:.6} m/s \
         (mean Isp {:.2} s)",
        isp_mean / 9.80665
    );
    assert!(dv > 10.0, "it burned: {dv} m/s");
    assert!((dv - model).abs() < 1e-5 * dv, "the rocket equation tick by tick: {dv} against {model}");
    assert!((dv - rocket).abs() < 1e-4 * dv, "the rocket equation with the mean Isp: {dv} against {rocket}");
    assert!(((m0 - m1) - burned).abs() < 1e-9 * m0, "mass lost {} against burned {burned}", m0 - m1);
    x.advance(&w, cut.add_seconds(30.0), &Controls::idle(), usize::MAX);
    assert!(matches!(x.phase, Phase::Coasting { .. }), "it coasts after the cutoff: {:?}", x.phase);
    assert_eq!(x.mass(), m1, "a quiet interior holds its contents");
}

fn bits(w: &World, v: &Vessel) -> (DVec3, DVec3, glam::DQuat, f64, Vec<f64>) {
    let (_, r, vel) = v.state(w);
    let s = v.ship().unwrap().interior.as_ref().unwrap();
    (r, vel, v.attitude.q, v.mass(), s.islands[0].x.clone())
}

/// The same burn twice gives the same bits, and advanced in 1/60 s frames
/// the same bits as in one jump (rule 4).
#[test]
fn a_builds_burn_is_the_same_in_frames_and_one_jump() {
    let w = world();
    let end = t0().add_seconds(45.0);
    let mut jump = burning(&w).0;
    jump.advance(&w, end, &Controls::idle(), usize::MAX);
    let mut again = burning(&w).0;
    again.advance(&w, end, &Controls::idle(), usize::MAX);
    assert_eq!(bits(&w, &again), bits(&w, &jump), "twice");
    let mut frames = burning(&w).0;
    let mut t = t0();
    while t < end {
        t = t.add_seconds(1.0 / 60.0);
        if t > end {
            t = end;
        }
        frames.advance(&w, t, &Controls::idle(), usize::MAX);
    }
    assert_eq!(bits(&w, &frames), bits(&w, &jump), "frames against one jump");
}
