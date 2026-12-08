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
    ground_speed: f64,
    gamma: f64,
    mass: f64,
    thrust: f64,
    pc: f64,
    q: f64,
}

/// The row of `x` now, `t` seconds after `t0`: altitude above Earth's
/// equatorial radius, speed relative to Earth (inertial) and to its turning
/// surface, the flight-path angle over the ground (deg), mass, thrust, the
/// first engine's chamber pressure and the dynamic pressure (zero above the
/// air).
fn row(w: &World, x: &Vessel, t0: Epoch) -> Row {
    let earth = w.find("Earth").unwrap();
    let (anchor, r, v) = x.state(w);
    let rel = w.eph.relative(anchor, earth.node, x.time);
    let (r, v) = (r + rel.r, v + rel.v);
    let body = earth.physical.as_ref().unwrap();
    let ground = v - body.rotation.omega(x.time).raw().cross(r);
    let (i, s) = x.interior().unwrap();
    let pc = i.chamber_pressures(s).first().copied().unwrap_or(0.0);
    let (anchor, r0, v0) = x.state(w);
    let q = sim::vessel::air_at(w, &w.snapshot(x.time), anchor, r0, v0).map_or(0.0, |a| a.q());
    Row {
        t: x.time.seconds_since(t0),
        altitude: r.length() - earth.physical.as_ref().unwrap().radius_eq,
        speed: v.length(),
        ground_speed: ground.length(),
        gamma: (r.dot(ground) / (r.length() * ground.length().max(1e-9))).asin().to_degrees(),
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
    let mut text = String::from(
        "t_s,altitude_m,speed_m_s,ground_speed_m_s,flight_path_deg,mass_kg,thrust_n,chamber_pressure_pa,q_pa\n",
    );
    for r in rows {
        text += &format!(
            "{:.3},{:.3},{:.4},{:.4},{:.5},{:.4},{:.2},{:.1},{:.3}\n",
            r.t, r.altitude, r.speed, r.ground_speed, r.gamma, r.mass, r.thrust, r.pc, r.q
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

/// The generic launcher's upper stage on its own, made pressure-fed by its
/// designer's choices (a test variant, not catalogue data; each value E):
/// the catalogue's pressure-fed 30 kN engine (`engine-30kN-pf`, Pc 1 MPa),
/// the upper-stage tank rated 1.8 MPa with each compartment's regulator set
/// at 1.45 MPa from one 0.5 m³ helium bottle at 30 MPa, its feed lines
/// rated to match; the adapter and the 150 kg mass simulator on top, the
/// fairing gone (in orbit). Registered under its own id.
fn pressure_fed_upper_stage() -> sim::craft::CraftId {
    upper_stage(None)
}

/// [`pressure_fed_upper_stage`] with its engine gimballing `gimbal` degrees
/// (`Some`): a TVC range the catalogue's engine type does not have yet
/// (PARTS's item 2), added to the type here as a geometry parameter (E).
fn upper_stage(gimbal: Option<f64>) -> sim::craft::CraftId {
    use sim::craft_model::design::Design;
    use sim::craft_model::file::CraftFile;
    use sim::craft_model::load::{parse, Library};
    use sim::craft_model::param::{ParamSpec, Value};
    let id =
        sim::craft::CraftId(format!("test-upper-stage-pf{}", gimbal.map_or(String::new(), |g| format!("-tvc{g}"))));
    let dir = from_model::data_dir();
    let mut lib = Library::load(&dir).unwrap();
    let here = std::path::Path::new("interior_flight.rs");
    for text in [TANK_PF, THRUST_PF] {
        let d: Design = parse(here, text).unwrap_or_else(|e| panic!("{e}"));
        lib.designs.insert(d.id.clone(), d);
    }
    let mut craft = UPPER_STAGE_PF.to_string();
    if let Some(g) = gimbal {
        let spec: ParamSpec = parse(here, GIMBAL_PARAM).unwrap_or_else(|e| panic!("{e}"));
        lib.parts.get_mut("engine.liquid_pressure_fed").unwrap().params.push(spec);
        let mut e = lib.designs["engine-30kN-pf"].clone();
        e.id = "engine-30kN-pf-tvc".into();
        e.geometry.insert("gimbal_range".into(), Value::Num(g));
        lib.designs.insert(e.id.clone(), e);
        craft = craft.replace("\"engine-30kN-pf\"", "\"engine-30kN-pf-tvc\"");
    }
    let file: CraftFile = parse(here, &craft).unwrap_or_else(|e| panic!("{e}"));
    let b = sim::craft_model::build::build(&file, &lib, &sim::craft_model::param::Levels::Sandbox)
        .unwrap_or_else(|e| panic!("{e:#?}"));
    if let Err(e) = sim::craft::interior::Interior::of(&b, &lib) {
        panic!("its interior does not assemble: {e}");
    }
    let def = from_model::craft_def(&b, &lib).unwrap_or_else(|e| panic!("{e:#?}"));
    sim::craft::registry::register(&id, def);
    id
}

const GIMBAL_PARAM: &str = r#"(name: "gimbal_range", class: Geometry, kind: Number(unit: "deg", min: Fixed(0.0), max: Fixed(15.0)), default: 0.0)"#;

const TANK_PF: &str = r#"(
    id: "tank-1.6m-cb-2m-pf",
    of: "tank.common_bulkhead",
    geometry: {
        "diameter": 1.6, "barrel_length": 2.0, "dome_ratio": 0.75, "bulkhead_station": 0.86,
        "material": "al-2219", "design_pressure": 1.8e6, "safety_factor": 1.4, "min_gauge": 0.0012,
        "design_load": 1.0e5, "stabilising_pressure": 1.5e5, "lower_fluid": "LOX", "upper_fluid": "RP-1",
    },
    production: (
        fills: {
            "feed_line": [(name: "rp1_line", pick: Sized(of: "line.tube", params: {"diameter": 0.04, "length": 2.0, "pressure": 1.8e6}))],
            "pressurant": [(name: "he_1", pick: Sized(of: "bottle.pressurant", params: {
                "volume": 0.5, "pressure": 3.0e7, "safety_factor": 1.5, "construction": "overwrapped",
                "shell": "cfrp", "liner": "al-6061", "liner_thickness": 0.001, "gas": "He",
            }))],
            "regulators": [
                (name: "reg_1", pick: Sized(of: "regulator.gas", params: {"set_pressure": 1.45e6, "inlet_pressure": 3.0e7, "cda": 3.0e-5, "mass": 1.4})),
                (name: "reg_2", pick: Sized(of: "regulator.gas", params: {"set_pressure": 1.45e6, "inlet_pressure": 3.0e7, "cda": 3.0e-5, "mass": 1.4})),
            ],
        },
        routes: [
            ("upper.outlet", "rp1_line:line.a"),
            ("he_1:bottle.port", "reg_1:regulator.in"),
            ("reg_1:regulator.out", "lower.pressurant"),
            ("he_1:bottle.port", "reg_2:regulator.in"),
            ("reg_2:regulator.out", "upper.pressurant"),
        ],
    ),
)"#;

const THRUST_PF: &str = r#"(
    id: "thrust-1.6m-1e-pf",
    of: "shell.thrust_structure",
    geometry: {
        "bottom_diameter": 1.6, "top_diameter": 1.6, "length": 0.4, "material": "al-7075",
        "design_load": 3.5e5, "safety_factor": 1.4, "min_gauge": 0.0012,
        "engine_count": 1, "centre_engines": 1, "engine_mount_diameter": 0.4,
        "oxidizer": "LOX", "fuel": "RP-1",
    },
    production: (
        fills: {
            "ox_feed": [(name: "lox_feed", pick: Sized(of: "line.tube", params: {"diameter": 0.05, "length": 0.5, "pressure": 1.8e6}))],
            "fuel_feed": [(name: "rp1_feed", pick: Sized(of: "line.tube", params: {"diameter": 0.04, "length": 0.5, "pressure": 1.8e6}))],
        },
    ),
)"#;

const UPPER_STAGE_PF: &str = r#"(
    name: "Generic upper stage, pressure-fed (test variant)",
    parts: [
        (id: "s2_thrust", design: "thrust-1.6m-1e-pf"),
        (id: "s2_engine", design: "engine-30kN-pf"),
        (id: "s2_tank", design: "tank-1.6m-cb-2m-pf", operational: {"lower_fill": 0.97, "upper_fill": 0.97}),
        (id: "adapter", design: "adapter-1.6m-937"),
        (id: "payload", design: "mass-sim-150kg"),
    ],
    joints: [
        (a: ("s2_thrust", "engine.0"), b: ("s2_engine", "mount")),
        (a: ("s2_thrust", "top"), b: ("s2_tank", "bottom")),
        (a: ("s2_tank", "top"), b: ("adapter", "bottom")),
        (a: ("adapter", "top"), b: ("payload", "bottom")),
    ],
)"#;

#[test]
fn the_pressure_fed_upper_stage_burns_from_a_parking_orbit() {
    let w = world();
    let mut x = parked(&w, &craft_of(&pressure_fed_upper_stage()));
    let ignite = t0().add_seconds(10.123);
    let cut = ignite.add_seconds(60.0);
    x.order_at(ignite, OrderKind::Command(ShipCommand::Ignite("s2_engine".into()))).unwrap();
    x.order_at(cut, OrderKind::Command(ShipCommand::Shutdown("s2_engine".into()))).unwrap();
    x.advance(&w, ignite, &Controls::idle(), usize::MAX);
    let m0 = x.mass();
    let he = |x: &Vessel| {
        let (i, s) = x.interior().unwrap();
        (i.islands.iter().zip(&s.islands)).map(|(i, s)| i.fluid.gas_total(s, "helium")).sum::<f64>()
    };
    let he0 = he(&x);
    let (dv, model, impulse, rows) = fly_burn(&w, &mut x, ignite, cut.add_seconds(1.0), 5);
    write_csv("upper_stage_pf_orbit_burn", &rows);
    let m1 = x.mass();
    let rocket = impulse / (m0 - m1) * (m0 / m1).ln();
    let (_, s) = x.interior().unwrap();
    let burned: f64 = s.islands.iter().flat_map(|s| &s.burned).map(|b| b[0] + b[1]).sum();
    let peak = rows.iter().map(|r| r.thrust).fold(0.0, f64::max);
    println!(
        "pressure-fed upper stage, 60 s from 400 km: mass {m0:.2} → {m1:.2} kg (burned {burned:.3} kg), peak thrust \
         {:.2} kN, Pc {:.3} MPa at the end; Δv flown {dv:.5} m/s, rocket equation tick by tick {model:.5}, with \
         the mean Isp {rocket:.5} (mean Isp {:.2} s); helium {he0:.4} → {:.4} kg; events {:?}",
        peak / 1e3,
        rows.last().map_or(0.0, |r| r.pc) / 1e6,
        impulse / (m0 - m1) / 9.80665,
        he(&x),
        x.ship_events().iter().map(|e| e.text.as_str()).collect::<Vec<_>>()
    );
    assert!(dv > 100.0, "it burned: {dv} m/s");
    assert!((dv - model).abs() < 1e-5 * dv, "{dv} against {model}");
    assert!((dv - rocket).abs() < 1e-4 * dv, "{dv} against {rocket}");
    assert!(((m0 - m1) - burned).abs() < 1e-9 * m0, "lost {} burned {burned}", m0 - m1);
    assert!(((he(&x) - he0) / he0).abs() < 1e-12, "helium only moves");
}

/// The same stage burned to depletion from its parking orbit: the
/// compartment that runs out first cuts the engine off at 0.5 % of its
/// loading (inside a tick). Long (about 23,000 ticks): run with
/// `cargo test -p sim --test interior_flight -- --ignored depletion`.
#[test]
#[ignore]
fn the_pressure_fed_upper_stage_burns_to_depletion() {
    let w = world();
    let mut x = parked(&w, &craft_of(&pressure_fed_upper_stage()));
    let ignite = t0().add_seconds(10.123);
    x.order_at(ignite, OrderKind::Command(ShipCommand::Ignite("s2_engine".into()))).unwrap();
    x.advance(&w, ignite, &Controls::idle(), usize::MAX);
    let m0 = x.mass();
    let (dv, model, impulse, rows) = fly_burn(&w, &mut x, ignite, ignite.add_seconds(900.0), 50);
    write_csv("upper_stage_pf_depletion", &rows);
    let m1 = x.mass();
    let rocket = impulse / (m0 - m1) * (m0 / m1).ln();
    let (i, s) = x.interior().unwrap();
    let left: Vec<String> = (i.islands.iter().zip(&s.islands))
        .flat_map(|(i, s)| {
            (0..i.places.len()).map(move |v| {
                let (liquid, gases, p, ..) = i.fluid.contents(s, v);
                format!("{liquid:.1} kg liquid, {:.2} kg gas at {:.3} MPa", gases.iter().sum::<f64>(), p / 1e6)
            })
        })
        .collect();
    println!(
        "pressure-fed upper stage to depletion: {:.1} s; mass {m0:.2} → {m1:.2} kg; Δv flown {dv:.4} m/s, rocket equation \
         tick by tick {model:.4}, with the mean Isp {rocket:.4} (mean Isp {:.2} s); left: {left:?}; events {:?}",
        x.time.seconds_since(ignite),
        impulse / (m0 - m1) / 9.80665,
        x.ship_events().iter().map(|e| e.text.as_str()).collect::<Vec<_>>()
    );
    assert!(x.ship_events().iter().any(|e| e.text.contains("depleted")), "it cut off at depletion");
    assert!((dv - model).abs() < 1e-5 * dv, "the rocket equation tick by tick: {dv} against {model}");
    assert!((dv - rocket).abs() < 1e-3 * dv, "with the mean Isp (it varies a little): {dv} against {rocket}");
}

/// The pressure-fed upper stage, its engine on a 5° gimbal, flies to a
/// 200 × 250 km orbit at 30° under the generic ascent guidance (D145) from a
/// suborbital state, as a first stage would leave it (100 km, 3.0 km/s at
/// 15° above the horizontal, in the target's plane): started in flight the
/// program presses its stage (the build's sequence ignites the engine), then
/// steers it by linear-tangent guidance and cuts it off on the target's
/// energy. Long (about 20,000 ticks): `cargo test -p sim --test
/// interior_flight -- --ignored guidance`.
#[test]
#[ignore]
fn the_pressure_fed_upper_stage_flies_to_orbit_under_the_guidance() {
    use sim::systems::ascent::{Phase as Ascent, Settings, Target};
    let w = world();
    let craft = craft_of(&upper_stage(Some(5.0)));
    let earth = w.find("Earth").unwrap();
    let body = earth.physical.as_ref().unwrap();
    let pole = body.rotation.pole(t0());
    let deg = std::f64::consts::PI / 180.0;
    let (inc, gamma, speed) = (30.0 * deg, 15.0 * deg, 3_000.0);
    let x_hat = pole.any_orthonormal_vector();
    let y_hat = pole.cross(x_hat) * inc.cos() + pole * inc.sin();
    let r = x_hat * (body.radius_eq + 100e3);
    let v = (y_hat * gamma.cos() + x_hat * gamma.sin()) * speed;
    let mut x = Vessel::coasting(&w, VesselId(1), t0(), earth.node, r, v, &craft);
    x.set_attitude(Attitude { q: sim::vessel::quat_z_to(v.normalize()), omega: DVec3::ZERO });
    let target = Target { perigee: 200e3, apogee: 250e3, inclination: inc };
    let pilot = Controls { throttle: 1.0, sas: true, ..Default::default() };
    x.start_ascent(&w, Settings::new(target), &pilot).unwrap();
    let mut rows = vec![row(&w, &x, t0())];
    let mut t = t0();
    let end = t0().add_seconds(900.0);
    while t < end && !x.ascent().is_some_and(|p| p.phase.ended()) {
        t = t.add_seconds(0.5);
        x.advance(&w, t, &pilot, usize::MAX);
        rows.push(row(&w, &x, t0()));
    }
    write_csv("upper_stage_pf_guided", &rows);
    let (anchor, r1, v1) = x.state(&w);
    let k = w.eph.relative(anchor, earth.node, x.time);
    let (r1, v1) = (r1 + k.r, v1 + k.v);
    let e = Elements::from_state(r1, v1, earth.gm);
    let (hp, ha) = (e.a * (1.0 - e.e) - body.radius_eq, e.a * (1.0 + e.e) - body.radius_eq);
    let got = sim::math::acos(r1.cross(v1).normalize().dot(pole)) / deg;
    let phase = x.ascent().unwrap().phase;
    println!(
        "guided upper stage: {phase:?} at {:.1} s: {:.3} × {:.3} km at {got:.4}° (target 200 × 250 at 30); mass {:.1} kg; \
         events {:#?}",
        x.time.seconds_since(t0()),
        hp / 1e3,
        ha / 1e3,
        x.mass(),
        x.ship_events().iter().map(|e| format!("{:.2}: {}", e.at.seconds_since(t0()), e.text)).collect::<Vec<_>>()
    );
    assert_eq!(phase, Ascent::Done);
    assert!((hp - target.perigee).abs() < 2e3 && (ha - target.apogee).abs() < 5e3, "{hp} × {ha}");
    assert!((got - 30.0).abs() < 0.05, "{got}");
}

/// Flies `v` to `until` applying its breakups as the game does; returns how
/// many pieces left it.
fn fly_split(w: &World, v: &mut Vessel, until: Epoch, controls: &Controls, ids: &mut sim::vessel::VesselIds) -> usize {
    let mut pieces = 0;
    loop {
        v.advance(w, until, controls, usize::MAX);
        match v.plan_breakup() {
            Some(plan) => pieces += v.split(w, &plan, &plan.crafts(), ids).len(),
            None => return pieces,
        }
    }
}

/// The generic launcher on its pad at Omelek, its engines on a `gimbal`°
/// gimbal: a TVC range the catalogue's engine types do not have yet (PARTS's
/// item 2), added to the gas-generator type and its two designs here (E);
/// otherwise the catalogue's, unchanged. Registered under its own id.
fn launcher_on_pad(gimbal: f64) -> sim::craft::CraftId {
    use sim::craft_model::load::{load_craft, parse, Library};
    use sim::craft_model::param::{ParamSpec, Value};
    let id = sim::craft::CraftId(format!("test-launcher-tvc{gimbal}"));
    let dir = from_model::data_dir();
    let mut lib = Library::load(&dir).unwrap();
    let here = std::path::Path::new("interior_flight.rs");
    let spec: ParamSpec = parse(here, GIMBAL_PARAM).unwrap_or_else(|e| panic!("{e}"));
    lib.parts.get_mut("engine.liquid_gas_generator").unwrap().params.push(spec);
    for d in ["engine-90kN", "engine-35kN-vac"] {
        lib.designs.get_mut(d).unwrap().geometry.insert("gimbal_range".into(), Value::Num(gimbal));
    }
    let file = load_craft(&dir.join("craft/small-launcher.ron")).unwrap();
    let b = sim::craft_model::build::build(&file, &lib, &sim::craft_model::param::Levels::Sandbox)
        .unwrap_or_else(|e| panic!("{e:#?}"));
    let def = from_model::craft_def(&b, &lib).unwrap_or_else(|e| panic!("{e:#?}"));
    let def = from_model::with_pad(&b, def, "s1_thrust", "bottom").unwrap();
    sim::craft::registry::register(&id, def);
    id
}

/// The generic launcher (the catalogue's, a 5° gimbal added) from its pad at Omelek
/// to a 200 × 250 km orbit at 10° under the generic guidance: its two
/// presses at +1 s (the first stage's five engines, the clamps' release),
/// the vertical rise, the pitch-over and gravity turn, the first stage to
/// depletion, the staging presses (separation, the upper engine), linear-
/// tangent steering and the cutoff. Waits on the first stage's gas-
/// generator cycle in `net::fluid` (NETWORKS): until then its interior does
/// not assemble. `cargo test -p sim --test interior_flight -- --ignored launcher`.
#[test]
#[ignore]
fn the_generic_launcher_flies_from_its_pad_to_orbit() {
    use sim::systems::ascent::{Settings, Target};
    let w = world();
    let craft = craft_of(&launcher_on_pad(5.0));
    let def = craft.ship.clone().unwrap();
    assert!(def.interior.is_some(), "its interior does not assemble yet");
    let mut x = Vessel::landed_at(&w, VesselId(1), "Earth", 9.048, 167.743, t0(), &craft);
    let deg = std::f64::consts::PI / 180.0;
    let target = Target { perigee: 200e3, apogee: 250e3, inclination: 10.0 * deg };
    let pilot = Controls { throttle: 1.0, sas: true, ..Default::default() };
    x.start_ascent(&w, Settings::new(target), &pilot).unwrap();
    let go = t0().add_seconds(1.0);
    for _ in 0..2 {
        x.order_at(go, OrderKind::Stage).unwrap();
    }
    let mut ids = sim::vessel::VesselIds::default();
    ids.allocate();
    let (mut rows, mut pieces, mut t) = (Vec::new(), 0, t0());
    let end = go.add_seconds(900.0);
    while t < end && !x.ascent().is_some_and(|p| p.phase.ended()) {
        t = t.add_seconds(0.5);
        pieces += fly_split(&w, &mut x, t, &pilot, &mut ids);
        if x.interior().is_some() {
            rows.push(row(&w, &x, go));
            if rows.len() % 20 == 0 {
                let r = rows.last().unwrap();
                eprintln!(
                    "{:.1} s: {:?}, {:.0} m, {:.0} m/s at {:.2}°, {:.0} kg, {:.1} kN, Pc {:.2} MPa, q {:.0} Pa",
                    r.t,
                    x.ascent().map(|p| p.phase),
                    r.altitude,
                    r.speed,
                    r.gamma,
                    r.mass,
                    r.thrust / 1e3,
                    r.pc / 1e6,
                    r.q
                );
            }
        }
    }
    write_csv("generic_launcher_ascent", &rows);
    let earth = w.find("Earth").unwrap();
    let body = earth.physical.as_ref().unwrap();
    let (anchor, r1, v1) = x.state(&w);
    let k = w.eph.relative(anchor, earth.node, x.time);
    let (r1, v1) = (r1 + k.r, v1 + k.v);
    let e = Elements::from_state(r1, v1, earth.gm);
    let (hp, ha) = (e.a * (1.0 - e.e) - body.radius_eq, e.a * (1.0 + e.e) - body.radius_eq);
    let inc = sim::math::acos(r1.cross(v1).normalize().dot(body.rotation.pole(x.time))) / deg;
    println!(
        "generic launcher: {:?} at {:.1} s: {:.3} × {:.3} km at {inc:.4}°; {pieces} pieces left it; events {:#?}",
        x.ascent().map(|p| p.phase),
        x.time.seconds_since(go),
        hp / 1e3,
        ha / 1e3,
        x.ship_events().iter().map(|e| format!("{:.2}: {}", e.at.seconds_since(go), e.text)).collect::<Vec<_>>()
    );
    assert_eq!(x.ascent().unwrap().phase, sim::systems::ascent::Phase::Done);
    assert!((hp - target.perigee).abs() < 2e3 && (ha - target.apogee).abs() < 5e3, "{hp} × {ha}");
}
