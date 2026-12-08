//! A stage starts in vacuum and free fall (NETWORKS-3; network-solvers.md
//! 17.8): the generic launcher (`small-launcher`, a build of the catalogue)
//! coasting in orbit separates its stages by its components, and its upper
//! stage lights its gas-generator engine at once, in free fall and vacuum,
//! and runs. Before the fix it failed at its first step ("fluid island 1:
//! the solver failed (Cap(...))"), as did the first stage lit in orbit: in
//! vacuum the turbine's exhaust duct sat at 0 Pa until its gas generator
//! lit, where a gas's flow law has no slope.

use sim::craft::command::ShipCommand;
use sim::craft::{craft_of, from_model};
use sim::ephem::Ephemeris;
use sim::kepler::Elements;
use sim::sol;
use sim::time::Epoch;
use sim::vessel::{Controls, Vessel, VesselId, VesselIds};
use sim::world::World;
use std::sync::Arc;

fn world() -> World {
    let path = format!("{}/../../{}", env!("CARGO_MANIFEST_DIR"), sol::EPHEMERIS_PATH);
    World::sol(Arc::new(Ephemeris::from_bytes(&std::fs::read(path).unwrap()).unwrap()))
}

fn t0() -> Epoch {
    sol::sol_epoch().add_seconds(2.0 * 86_400.0)
}

/// The launcher in a 400 km orbit (free fall, vacuum).
fn launcher(w: &World) -> Vessel {
    let earth = w.find("Earth").unwrap();
    let (r, v) =
        Elements { a: 6_778_137.0, e: 0.001, i: 0.9, raan: 1.0, argp: 0.5, mean_anomaly: 0.0 }.to_state(earth.gm);
    Vessel::coasting(w, VesselId(1), t0(), earth.node, r, v, &craft_of(&from_model::id("small-launcher")))
}

/// Runs `x` live for `secs` seconds in 1/60 s ticks at full throttle and
/// returns the speed it gained over a copy left coasting (m/s).
fn burn(w: &World, x: &mut Vessel, secs: f64) -> f64 {
    let full = Controls { throttle: 1.0, ..Controls::default() };
    let start = x.time;
    let mut coast = x.clone();
    coast.command(w, &ShipCommand::Shutdown("*".into())).unwrap();
    for k in 1..=(secs * 60.0).round() as usize {
        x.advance(w, start.add_seconds(k as f64 / 60.0), &full, usize::MAX);
    }
    coast.advance(w, x.time, &Controls::idle(), usize::MAX);
    (x.state(w).2 - coast.state(w).2).length()
}

fn alarms(x: &Vessel) -> Vec<String> {
    x.ship().unwrap().events.iter().filter(|e| e.alarm).map(|e| e.text.clone()).collect()
}

/// The upper stage separates in orbit and lights 1 s later: its engine
/// runs, its chamber near its design pressure, and the stage gains the
/// speed its thrust gives its mass.
#[test]
fn the_upper_stage_separates_in_free_fall_and_lights() {
    let w = world();
    let mut x = launcher(&w);
    x.command(&w, &ShipCommand::Separate("interstage|s2_thrust".into())).unwrap();
    let plan = x.plan_breakup().unwrap();
    let mut ids = VesselIds::default();
    ids.allocate();
    let other = x.split(&w, &plan, &plan.crafts(), &mut ids).remove(0);
    let mut upper = [x, other].into_iter().find(|v| v.ship_def().unwrap().part_named("s2_engine").is_some()).unwrap();
    // A second of coasting apart, then the engine's start.
    upper.advance(&w, upper.time.add_seconds(1.0), &Controls::idle(), usize::MAX);
    upper.command(&w, &ShipCommand::Ignite("s2_engine".into())).unwrap();
    let m0 = upper.mass();
    let dv = burn(&w, &mut upper, 3.0);
    let (i, s) = upper.interior().unwrap();
    let k = i.engines.iter().position(|e| e.id == "s2_engine").unwrap();
    let (pc, (thrust, mdot)) = (i.chamber_pressures(s)[k], i.per_engine(s, 0.0)[k]);
    println!(
        "upper stage: {m0:.0} kg, after 3 s Pc {:.3} MPa, {:.2} kN at {mdot:.3} kg/s (Isp {:.1} s), Δv {dv:.2} m/s; \
         alarms {:?}",
        pc / 1e6,
        thrust / 1e3,
        thrust / (mdot * 9.80665),
        alarms(&upper)
    );
    assert!(alarms(&upper).is_empty(), "{:?}", alarms(&upper));
    assert!(upper.engine_running(), "its engine runs");
    // Its own battery powers its loads (the first stage's are cut off with
    // the harness at the interstage): 3 s of the upper stage's ticks.
    let ps = s.power.as_ref().expect("a power circuit");
    println!(
        "upper stage power over 3 s: {:.1} J delivered, {:.1} J to the loads; unpowered {:?}",
        ps.delivered,
        ps.used,
        i.unpowered(s)
    );
    assert!(i.unpowered(s).is_empty() && ps.used > 3.0 * 100.0 && ps.used < 3.0 * 400.0, "{} J", ps.used);
    assert!(pc > 2e6 && thrust > 10e3, "Pc {pc} Pa, thrust {thrust} N");
    // About 2.9 s at full thrust (lit 0.1 s after the start's valves open).
    let want = thrust / m0 * 2.9;
    assert!((dv - want).abs() < 0.15 * want, "Δv {dv} m/s, about {want} m/s by thrust over mass");
}

/// The whole launcher lit in orbit: its first stage's five engines start
/// in vacuum and free fall and run.
#[test]
fn the_first_stage_lights_in_orbit() {
    let w = world();
    let mut x = launcher(&w);
    for k in 0..5 {
        x.command(&w, &ShipCommand::Ignite(format!("s1_engine_{k}"))).unwrap();
    }
    let dv = burn(&w, &mut x, 1.0);
    let (i, s) = x.interior().unwrap();
    let pcs = i.chamber_pressures(s);
    let lit: Vec<f64> =
        (0..5).map(|k| pcs[i.engines.iter().position(|e| e.id == format!("s1_engine_{k}")).unwrap()]).collect();
    println!("first stage in orbit, 1 s: Pc {lit:?} Pa, Δv {dv:.3} m/s; alarms {:?}", alarms(&x));
    assert!(alarms(&x).is_empty(), "{:?}", alarms(&x));
    assert!(lit.iter().all(|&p| p > 2e6), "{lit:?}");
}
