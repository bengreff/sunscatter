//! Builds of the catalogue fly from their pads to orbit under the generic
//! ascent guidance (D145; docs/technical/ascent-guidance.md): the generic
//! launcher from Omelek, and Falcon 1 Flight 4 as its designers built it
//! (D137) against its first-burn orbit (falcon1.md 10.1). Everything is
//! the build's own: its engines on the fluid network, its gimbals and
//! actuators, its stages by components, the attitude hold scheduled on its
//! own state. Long flights (minutes in a debug build): run by hand with
//! `cargo test -p sim --test launcher_flight -- --ignored <name>`, with
//! `SUNSCATTER_FLIGHT_CSV=<dir>` to write each flight's time series.

use sim::craft::state::OrderKind;
use sim::craft::{craft_of, from_model, CraftId};
use sim::ephem::Ephemeris;
use sim::kepler::Elements;
use sim::sol;
use sim::systems::ascent::{Phase as Ascent, Settings, Target};
use sim::time::Epoch;
use sim::vessel::{Controls, Vessel, VesselId};
use sim::world::World;
use std::sync::Arc;

const DEG: f64 = std::f64::consts::PI / 180.0;

fn world() -> World {
    let path = format!("{}/../../{}", env!("CARGO_MANIFEST_DIR"), sol::EPHEMERIS_PATH);
    World::sol(Arc::new(Ephemeris::from_bytes(&std::fs::read(path).unwrap()).unwrap()))
}

fn t0() -> Epoch {
    sol::sol_epoch().add_seconds(2.0 * 86_400.0)
}

/// Omelek's pad (geocentric, as the sim takes a site: physics-verification
/// V1).
const OMELEK: (f64, f64) = (9.048, 167.743);

/// One row of a flight's time series.
struct Row {
    t: f64,
    altitude: f64,
    height: f64,
    speed: f64,
    ground_speed: f64,
    gamma: f64,
    aoa: f64,
    q: f64,
    mach: f64,
    mass: f64,
    thrust: f64,
    /// Each engine of the whole craft's chamber pressure (Pa), by id.
    pc: Vec<f64>,
    phase: String,
}

/// The row of `x` at its time, `t` seconds after `go`: altitude above
/// Earth's equatorial radius (the orbit's convention) and height above the
/// surface below, speed relative to Earth (inertial) and to its
/// turning surface, the flight-path angle over the ground (deg), the angle
/// of attack (deg; zero out of the air), the dynamic pressure and Mach, the
/// mass, the thrust at the ambient pressure, each engine's chamber pressure
/// (the engines named in `engines`; zero when not lit or no longer aboard).
fn row(w: &World, x: &Vessel, go: Epoch, engines: &[String]) -> Row {
    let earth = w.find("Earth").unwrap();
    let body = earth.physical.as_ref().unwrap();
    let (anchor, r0, v0) = x.state(w);
    let rel = w.eph.relative(anchor, earth.node, x.time);
    let (r, v) = (r0 + rel.r, v0 + rel.v);
    let ground = v - body.rotation.omega(x.time).raw().cross(r);
    let snap = w.snapshot(x.time);
    let air = sim::vessel::air_at(w, &snap, anchor, r0, v0);
    let (q, mach, aoa) = air.as_ref().filter(|a| a.wind.length() > 1.0).map_or((0.0, 0.0, 0.0), |a| {
        let aoa = x.attitude.nose().dot(-a.wind.normalize()).clamp(-1.0, 1.0).acos() / DEG;
        (a.q(), a.wind.length() / a.speed_of_sound, aoa)
    });
    let p = sim::forces::ambient_pressure(w, &snap, anchor, r0);
    let (thrust, pc) = match x.interior() {
        Some((i, s)) => {
            let pcs = i.chamber_pressures(s);
            let pc =
                (engines.iter()).map(|id| i.engines.iter().position(|e| &e.id == id).map_or(0.0, |k| pcs[k])).collect();
            (i.output(s, p).thrust, pc)
        }
        None => (0.0, vec![0.0; engines.len()]),
    };
    Row {
        t: x.time.seconds_since(go),
        altitude: r.length() - body.radius_eq,
        height: sim::forces::altitude_above(w, &snap, anchor, earth.node, r0).0,
        speed: v.length(),
        ground_speed: ground.length(),
        gamma: (r.dot(ground) / (r.length() * ground.length().max(1e-9))).asin() / DEG,
        aoa,
        q,
        mach,
        mass: x.mass(),
        thrust,
        pc,
        phase: x.ascent().map_or("none".into(), |p| format!("{:?}", p.phase)),
    }
}

/// Writes rows as CSV to `$SUNSCATTER_FLIGHT_CSV/<name>.csv` when that
/// directory is set (a hand run for the plots; CI writes nothing).
fn write_csv(name: &str, engines: &[String], rows: &[Row]) {
    let Ok(dir) = std::env::var("SUNSCATTER_FLIGHT_CSV") else { return };
    let mut text = String::from(
        "t_s,altitude_m,height_m,speed_m_s,ground_speed_m_s,flight_path_deg,aoa_deg,q_pa,mach,mass_kg,thrust_n",
    );
    for e in engines {
        text += &format!(",pc_{e}_pa");
    }
    text += ",phase\n";
    for r in rows {
        text += &format!(
            "{:.2},{:.2},{:.2},{:.3},{:.3},{:.4},{:.4},{:.2},{:.4},{:.3},{:.1}",
            r.t, r.altitude, r.height, r.speed, r.ground_speed, r.gamma, r.aoa, r.q, r.mach, r.mass, r.thrust
        );
        for pc in &r.pc {
            text += &format!(",{pc:.0}");
        }
        text += &format!(",{}\n", r.phase);
    }
    let path = std::path::Path::new(&dir).join(format!("{name}.csv"));
    std::fs::write(&path, text).unwrap();
    println!("wrote {}", path.display());
}

/// What a flight to orbit ended with.
struct Flown {
    phase: Ascent,
    /// Seconds from the presses to the end.
    t: f64,
    /// Perigee and apogee above the equatorial radius (m), inclination (deg).
    perigee: f64,
    apogee: f64,
    inclination: f64,
    mass: f64,
    /// The largest angle of attack (deg) above `q_floor` and when (s), the
    /// largest dynamic pressure (Pa) and when.
    worst_aoa: (f64, f64),
    max_q: (f64, f64),
    pieces: usize,
    events: Vec<String>,
}

/// Flies the build `craft` from its pad at `site` (geocentric latitude and
/// longitude, deg) to `target` under the generic guidance with `settings`:
/// the two presses at +1 s (the first stage's ignition, the clamps'
/// release armed for the launch commit), then the program alone; the
/// pieces that leave it are split off as the game does. Rows every 0.5 s.
fn fly_to_orbit(craft: &CraftId, site: (f64, f64), settings: Settings, csv: &str, limit: f64) -> Flown {
    let w = world();
    let craft = craft_of(craft);
    let def = craft.ship.clone().unwrap();
    let interior = def.interior.as_ref().expect("its interior assembles");
    let engines: Vec<String> = interior.engines.iter().map(|e| e.id.clone()).collect();
    let mut x = Vessel::landed_at(&w, VesselId(1), "Earth", site.0, site.1, t0(), &craft);
    let pilot = Controls { throttle: 1.0, sas: true, ..Default::default() };
    x.start_ascent(&w, settings, &pilot).unwrap();
    let go = t0().add_seconds(1.0);
    for _ in 0..2 {
        x.order_at(go, OrderKind::Stage).unwrap();
    }
    let mut ids = sim::vessel::VesselIds::default();
    ids.allocate();
    let (mut rows, mut pieces, mut t) = (Vec::new(), 0, t0());
    let (mut worst_aoa, mut max_q) = ((0.0f64, 0.0), (0.0f64, 0.0));
    let end = go.add_seconds(limit);
    while t < end && !x.ascent().is_some_and(|p| p.phase.ended()) {
        t = t.add_seconds(0.5);
        loop {
            x.advance(&w, t, &pilot, usize::MAX);
            match x.plan_breakup() {
                Some(plan) => {
                    eprintln!(
                        "split at +{:.2} s into {:?}, destroyed {:?}",
                        x.time.seconds_since(go),
                        plan.ids,
                        plan.destroyed
                    );
                    pieces += x.split(&w, &plan, &plan.crafts(), &mut ids).len();
                    eprintln!("the vessel is now {:?}, {:.1} kg", x.craft.id, x.mass());
                }
                None => break,
            }
        }
        let r = row(&w, &x, go, &engines);
        if r.q > 1_000.0 && r.aoa > worst_aoa.0 {
            worst_aoa = (r.aoa, r.t);
        }
        if r.q > max_q.0 {
            max_q = (r.q, r.t);
        }
        if rows.len() % 40 == 0 {
            eprintln!(
                "{:.1} s {}: {:.0} m up, {:.0} m/s, γ {:.2}°, α {:.2}°, q {:.0} Pa, {:.0} kg, {:.1} kN",
                r.t,
                r.phase,
                r.height,
                r.speed,
                r.gamma,
                r.aoa,
                r.q,
                r.mass,
                r.thrust / 1e3
            );
        }
        rows.push(r);
        if x.time > go.add_seconds(10.0) && matches!(x.phase, sim::vessel::Phase::Landed { .. }) {
            eprintln!("back on the ground at +{:.1} s", x.time.seconds_since(go));
            break;
        }
    }
    write_csv(csv, &engines, &rows);
    let earth = w.find("Earth").unwrap();
    let body = earth.physical.as_ref().unwrap();
    let (anchor, r1, v1) = x.state(&w);
    let k = w.eph.relative(anchor, earth.node, x.time);
    let (r1, v1) = (r1 + k.r, v1 + k.v);
    let e = Elements::from_state(r1, v1, earth.gm);
    let events =
        x.ship_events().iter().map(|e| format!("{:.2}: {}", e.at.seconds_since(go), e.text)).collect::<Vec<_>>();
    Flown {
        phase: x.ascent().map_or(Ascent::Manual, |p| p.phase),
        t: x.time.seconds_since(go),
        perigee: e.a * (1.0 - e.e) - body.radius_eq,
        apogee: e.a * (1.0 + e.e) - body.radius_eq,
        inclination: sim::math::acos(r1.cross(v1).normalize().dot(body.rotation.pole(x.time))) / DEG,
        mass: x.mass(),
        worst_aoa,
        max_q,
        pieces,
        events,
    }
}

fn report(name: &str, f: &Flown) {
    println!(
        "{name}: {:?} at +{:.1} s: {:.3} × {:.3} km at {:.4}°, {:.1} kg; largest α above 1 kPa {:.2}° at +{:.1} s; \
         max-q {:.0} Pa at +{:.1} s; {} pieces left it; events {:#?}",
        f.phase,
        f.t,
        f.perigee / 1e3,
        f.apogee / 1e3,
        f.inclination,
        f.mass,
        f.worst_aoa.0,
        f.worst_aoa.1,
        f.max_q.0,
        f.max_q.1,
        f.pieces,
        f.events
    );
}

/// **Fails today (short of orbit by about 1 km/s):** the generic launcher
/// (the catalogue's: five 90 kN gas-generator engines on 5° gimbals under
/// hydraulic actuators, a 35 kN vacuum engine above; loaded for its
/// engines' mixture ratio, [`loaded_for_its_engines`]) from its pad at
/// Omelek to a 200 × 250 km orbit at 10°: the presses at +1 s (its five
/// engines, the clamps' release at the launch commit), the vertical rise,
/// the pitch-over (its settings: 11° at +10 s, for a first stage of
/// thrust-to-weight 2 that burns 95 s) and gravity turn through max-q on
/// the scheduled hold, the first stage to depletion, the staging presses
/// (the interstage's release and springs, the upper engine's start),
/// linear-tangent steering and the cutoff on the target's energy.
/// Measured (FLIGHT-4, 2026-12-08, release build, about 8 min): Mach 1 at
/// +35.5 s, max-q 59.3 kPa at +51.5 s, the angle of attack under 0.3° above
/// 1 kPa after the pitch-over (8.1° at +15 s in it); the fairing's halves
/// overheat (620 K, their faces' destruction) at +82.7 s and fall away;
/// RP-1 depleted at +95.8 s at 47.8 km, 2,448 m/s, γ 41.6°; separation
/// +97.8 s, the upper engine lit at +99.8 s, steering from +99.9 s; its
/// RP-1 depleted at +486.5 s at 202 km and 6,793 m/s, about 1 km/s short:
/// −2,301 × 206 km at 9.97°. The stage's Δv is short with its first stage
/// loaded down to its engines' fuel-rich mixture ratio (3.4 t less LOX)
/// and the supersonic drag VERIFY's finding A1 puts 5-6 times too high.
/// `cargo test -p sim --release --test launcher_flight -- --ignored generic`.
#[test]
#[ignore]
fn the_generic_launcher_flies_from_omelek_to_orbit() {
    let target = Target { perigee: 200e3, apogee: 250e3, inclination: 10.0 * DEG };
    let (craft, fills) = loaded_for_its_engines("small-launcher", ("s1_thrust", "bottom"));
    println!("loaded for its engines (lower, upper fills): {fills:?}");
    let settings = Settings { pitch_time: 10.0, pitch_angle: 11.0 * DEG, ..Settings::new(target) };
    let f = fly_to_orbit(&craft, OMELEK, settings, "generic_launcher_to_orbit", 900.0);
    report("generic launcher", &f);
    assert_eq!(f.phase, Ascent::Done);
    assert!((f.perigee - target.perigee).abs() < 2e3 && (f.apogee - target.apogee).abs() < 5e3);
    assert!((f.inclination - 10.0).abs() < 0.1);
}

/// Falcon 1 Flight 4 as its designers built it from the catalogue (D137)
/// stands on its pad as a vessel: its two engines on its interior (the
/// Merlin's island and the Kestrel's), each on its 5° gimbal at its
/// actuators' rate, its liftoff mass the build's (falcon1.md 10.2: 27,013 kg
/// derived against 27,743 kg published; the pad's mount stays on the
/// ground), and its stages the build's sequence.
#[test]
fn falcon_1_stands_on_its_pad_with_its_engines() {
    let w = world();
    let craft = craft_of(&from_model::pad_id("falcon1-flight4", "s1_thrust", "bottom"));
    let def = craft.ship.clone().unwrap();
    let interior = def.interior.as_ref().unwrap_or_else(|| panic!("its interior does not assemble"));
    let engines: Vec<(&str, f64, f64)> =
        interior.engines.iter().map(|e| (e.id.as_str(), e.gimbal / DEG, e.rate / DEG)).collect();
    println!("engines {engines:?}, {} islands", interior.islands.len());
    assert_eq!(engines.iter().map(|e| e.0).collect::<Vec<_>>(), ["s1_engine", "s2_engine"]);
    assert!(engines.iter().all(|e| (e.1 - 5.0).abs() < 1e-9 && e.2 > 9.0), "{engines:?}");
    let x = Vessel::landed_at(&w, VesselId(1), "Earth", OMELEK.0, OMELEK.1, t0(), &craft);
    let pad = sim::craft::from_model::PAD_MASS;
    println!("on the pad {:.1} kg, of it the vehicle {:.1} kg", x.mass(), x.mass() - pad);
    assert!((x.mass() - pad - 27_013.0).abs() < 300.0, "{}", x.mass() - pad);
    let stages: Vec<String> = def.sequence.iter().map(|s| format!("{}: {:?}", s.name, s.actions)).collect();
    println!("{stages:#?}");
    assert!(stages.len() >= 4, "{stages:#?}");
}

/// **Fails today (35 m/s short of the apogee):** Falcon 1 Flight 4 (the
/// catalogue's build, D137; loaded for its engines' mixture ratio,
/// [`loaded_for_its_engines`]) from its pad at Omelek under the generic
/// guidance to Flight 4's first-burn orbit, 330 × 685 km at 9.0° inserted
/// at perigee (falcon1.md 10.1). Its settings: a pitch-over of 3.5° at
/// +12 s (found by flying it: its first stage lifts at thrust-to-weight
/// 1.4 and burns 127 s), 4 s between stage presses (the real timeline's
/// separation 5 s after MECO and ignition 3 s after it, as one wait).
/// Measured (FLIGHT-4, 2026-12-08, release build, about 5 min), against the
/// pass bands: Mach 1 at +50.5 s (54 ± 4: pass), max-q 38.6 kPa at +63.0 s
/// (68 ± 5: pass), MECO (RP-1 depleted) +126.7 s (157 ± 3: fail, the
/// Merlin's fuel-rich mixture ratio on the network), separation +130.8 s,
/// ignition +134.8 s, 100 km at +149.0 s (168 ± 6: fail, follows the early
/// MECO), SECO (RP-1 depleted) +476.7 s (571 ± 10: fail), at cutoff
/// 7,772 m/s at 330 km: **329.99 × 555.64 km at 9.0005°** (perigee 330.5 ±
/// 15: pass; apogee 650-685 ± 30: fail, 35 m/s short; inclination 8.99 ±
/// 0.15: pass); the angle of attack 2.2° at most above 1 kPa, in the
/// pitch-over. `cargo test -p sim --release --test launcher_flight --
/// --ignored falcon_1_flies`.
#[test]
#[ignore]
fn falcon_1_flies_to_its_first_burn_orbit() {
    let target = Target { perigee: 330e3, apogee: 685e3, inclination: 9.0 * DEG };
    let settings = Settings { stage_wait: 4.0, pitch_time: 12.0, pitch_angle: 3.5 * DEG, ..Settings::new(target) };
    let (craft, fills) = loaded_for_its_engines("falcon1-flight4", ("s1_thrust", "bottom"));
    println!("loaded for its engines (lower, upper fills): {fills:?}");
    let f = fly_to_orbit(&craft, OMELEK, settings, "falcon1_flight4_to_orbit", 900.0);
    report("Falcon 1 Flight 4", &f);
    assert!(f.worst_aoa.0 < 3.0, "α {}° at +{} s", f.worst_aoa.0, f.worst_aoa.1);
    assert!((f.perigee - 330.5e3).abs() < 15e3, "perigee {}", f.perigee);
    assert!((f.inclination - 8.99).abs() < 0.15, "inclination {}", f.inclination);
    assert_eq!(f.phase, Ascent::Done, "the upper stage ran dry short of the target");
    assert!(f.apogee > 620e3 && f.apogee < 715e3, "apogee {}", f.apogee);
}

/// The generic launcher staged by its components above the air: after the
/// interstage's separation the upper stage, as the vessel's own piece,
/// keeps its engine on its interior and the build's sequence lights it.
#[test]
fn the_launchers_upper_stage_lights_after_separation() {
    use sim::craft::command::ShipCommand;
    use sim::kepler::Elements;
    let w = world();
    let craft = craft_of(&from_model::id("small-launcher"));
    let earth = w.find("Earth").unwrap();
    let (r, v) =
        Elements { a: 6_578_137.0, e: 0.001, i: 0.2, raan: 1.0, argp: 0.5, mean_anomaly: 0.0 }.to_state(earth.gm);
    let mut x = Vessel::coasting(&w, VesselId(1), t0(), earth.node, r, v, &craft);
    x.set_attitude(sim::vessel::Attitude { q: sim::vessel::quat_z_to(v.normalize()), omega: glam::DVec3::ZERO });
    let sep = t0().add_seconds(5.0);
    x.order_at(sep, sim::craft::state::OrderKind::Command(ShipCommand::Separate("interstage|s2_thrust".into())))
        .unwrap();
    let mut ids = sim::vessel::VesselIds::default();
    ids.allocate();
    let pilot = Controls::idle();
    loop {
        x.advance(&w, t0().add_seconds(8.0), &pilot, usize::MAX);
        match x.plan_breakup() {
            Some(plan) => {
                x.split(&w, &plan, &plan.crafts(), &mut ids);
            }
            None => break,
        }
    }
    let def = x.ship_def().unwrap();
    let control: Vec<&String> = x.craft.design().parts.iter().filter(|p| p.control).map(|p| &p.name).collect();
    assert_eq!(control, ["adapter"], "the flight computer's part stays with the vessel");
    let engines: Vec<String> =
        def.interior.as_ref().map_or(Vec::new(), |i| i.engines.iter().map(|e| e.id.clone()).collect());
    println!("the vessel now: {:?}, mass {:.1} kg, engines {engines:?}", x.craft.id, x.mass());
    assert_eq!(engines, ["s2_engine"]);
    x.order_at(t0().add_seconds(9.0), sim::craft::state::OrderKind::Stage).unwrap();
    x.advance(&w, t0().add_seconds(12.0), &pilot, usize::MAX);
    println!("{:#?}", x.ship_events().iter().map(|e| e.text.clone()).collect::<Vec<_>>());
    assert!(x.interior().is_some_and(|(i, s)| i.lit(s)), "the upper engine lit");
}

/// A tank's id and its (lower, upper) fills before and after.
type Fills = (String, [f64; 2], [f64; 2]);

/// The build `name` loaded for its engines' mixture ratio as they run on
/// the fluid network, on its pad at `pad` (part, surface): each island's
/// engines lit on the network for 3 s (no gravity losses: 20 m/s² along its
/// tanks, vacuum), the oxidizer and fuel each compartment gives measured
/// from +1 s to +3 s, and each tank's oxidizer (or, for an oxidizer-rich
/// engine, its fuel) fill lowered so both run out together, as a launch
/// team loads for the mixture ratio its engines show on the stand. An
/// operator's choice in the test (E), until the regen jacket balances the
/// gas-generator engines' mixture ratio (NETWORKS: they run fuel-rich, so a
/// stage loaded for the design's ratio burns out of fuel with its oxidizer
/// left). Returns the id registered and each tank's (id, fills before,
/// after).
fn loaded_for_its_engines(name: &str, pad: (&str, &str)) -> (CraftId, Vec<Fills>) {
    use sim::craft::interior::Interior;
    use sim::craft_model::load::{load_craft, Library};
    use sim::craft_model::param::{Levels, Value};
    let dir = from_model::data_dir();
    let lib = Library::load(&dir).unwrap();
    let mut file = load_craft(&dir.join(format!("craft/{name}.ron"))).unwrap();
    let b = sim::craft_model::build::build(&file, &lib, &Levels::Sandbox).unwrap_or_else(|e| panic!("{e:#?}"));
    let interior = Interior::of(&b, &lib).unwrap_or_else(|e| panic!("{e}"));
    let mut s = interior.initial();
    for e in &interior.engines {
        interior.command(&mut s, &e.id, true);
    }
    // Each tank compartment: (part, compartment, island, volume, fluid).
    let mut compartments = Vec::new();
    for (k, isl) in interior.islands.iter().enumerate() {
        for (p, bp) in b.parts.iter().enumerate() {
            for c in ["lower", "upper"] {
                let Some(Value::Text(fluid)) = bp.value(&format!("{c}_fluid")) else { continue };
                if let Some(v) = isl.fluid.volume(&isl.net, &format!("{}/{c}", bp.id)) {
                    compartments.push((p, c, k, v, fluid.clone()));
                }
            }
        }
    }
    let liquid = |s: &sim::craft::interior::InteriorState, k: usize, v: usize| {
        interior.islands[k].fluid.contents(&s.islands[k], v).0
    };
    let at = |s: &sim::craft::interior::InteriorState| -> Vec<f64> {
        compartments.iter().map(|&(_, _, k, v, _)| liquid(s, k, v)).collect()
    };
    let loaded = at(&s);
    let mut mark = Vec::new();
    for tick in 1..=150 {
        interior.step(&mut s, 0.02, glam::DVec3::Z * 20.0, 0.0, 1.0);
        if tick == 50 {
            mark = at(&s);
        }
    }
    let end = at(&s);
    let mut fills = Vec::new();
    for (p, bp) in b.parts.iter().enumerate() {
        let mine: Vec<usize> = (0..compartments.len()).filter(|&j| compartments[j].0 == p).collect();
        let ox = mine.iter().copied().find(|&j| compartments[j].4 == "LOX");
        let fuel = mine.iter().copied().find(|&j| compartments[j].4 != "LOX");
        let (Some(ox), Some(fuel)) = (ox, fuel) else { continue };
        let ratio = (mark[ox] - end[ox]) / (mark[fuel] - end[fuel]);
        if !(ratio.is_finite() && ratio > 0.0) {
            continue;
        }
        let r = file.parts.iter_mut().find(|r| r.id == bp.id).unwrap();
        let fill = |r: &sim::craft_model::file::PartRef, c: &str| {
            r.operational.get(&format!("{c}_fill")).and_then(Value::num).unwrap_or(0.0)
        };
        let before = [fill(r, "lower"), fill(r, "upper")];
        let (ox_c, fuel_c) = (compartments[ox].1, compartments[fuel].1);
        let want = ratio * loaded[fuel] / loaded[ox];
        if want < 1.0 {
            let f = fill(r, ox_c) * want;
            r.operational.insert(format!("{ox_c}_fill"), Value::Num(f));
        } else {
            let f = fill(r, fuel_c) / want;
            r.operational.insert(format!("{fuel_c}_fill"), Value::Num(f));
        }
        println!(
            "{}: the engines burn O/F {ratio:.4} from it; loaded {:.1} kg LOX, {:.1} kg fuel",
            bp.id, loaded[ox], loaded[fuel]
        );
        fills.push((bp.id.clone(), before, [fill(r, "lower"), fill(r, "upper")]));
    }
    let b = sim::craft_model::build::build(&file, &lib, &Levels::Sandbox).unwrap_or_else(|e| panic!("{e:#?}"));
    let def = from_model::craft_def(&b, &lib).unwrap_or_else(|e| panic!("{e:#?}"));
    let def = from_model::with_pad(&b, def, pad.0, pad.1).unwrap();
    let id = CraftId(format!("test-{name}-loaded"));
    sim::craft::registry::register(&id, def);
    (id, fills)
}
