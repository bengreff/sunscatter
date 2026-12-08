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
    /// Each tank compartment's liquid (kg) when the first stage's engines
    /// went quiet (its burnout), by volume name.
    burnout: Vec<(String, f64)>,
    rows: Vec<Row>,
    /// The vessel's parts at the end.
    kept: Vec<String>,
}

/// The liquid (kg) in each tank compartment of `x`'s interior, by volume
/// name (`<part>/<compartment>`).
fn liquids(x: &Vessel) -> Vec<(String, f64)> {
    let Some((i, s)) = x.interior() else { return Vec::new() };
    let mut out = Vec::new();
    for (k, isl) in i.islands.iter().enumerate() {
        for e in &isl.net.elements {
            for c in ["lower", "upper"] {
                let name = format!("{}/{c}", e.name.split('/').next().unwrap_or(""));
                if e.name != name || out.iter().any(|(n, _)| n == &name) {
                    continue;
                }
                if let Some(v) = isl.fluid.volume(&isl.net, &name) {
                    out.push((name, isl.fluid.contents(&s.islands[k], v).0));
                }
            }
        }
    }
    out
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
    let mut burnout = Vec::new();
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
        if burnout.is_empty() && r.phase == "Staging" {
            burnout = liquids(&x);
        }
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
    let rows: Vec<Row> = rows;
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
        burnout,
        rows,
        kept: x.craft.design().parts.iter().map(|p| p.name.clone()).collect(),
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

/// **Fails today (its fairing and adapter overheat, then it tumbles):**
/// the generic launcher (the catalogue's: five 90 kN gas-generator engines
/// on 5° gimbals under hydraulic actuators, a 35 kN vacuum engine above;
/// loaded as its craft file loads it) from its pad at Omelek to a 200 ×
/// 250 km orbit at 10°: the presses at +1 s, the vertical rise, the
/// pitch-over (11° at +10 s) and gravity turn, the first stage to
/// depletion, staging by components, linear-tangent steering.
/// Measured (FLIGHT-5, 2026-12-08, at 9ce725b with the regen jacket and
/// VERIFY-2's M1, A1, A3, T1): max-q 61.1 kPa at +58.0 s; the fairing's
/// halves past 620 K at +83.7 s; the adapter (the flight computer and the
/// payload on it) past 750 K at +99.4 s; staging at +104.5 s with no flight
/// computer aboard: the stage left tumbles (α 174° at +123.5 s) and falls
/// back. `cargo test -p sim --release --test launcher_flight -- --ignored
/// generic`.
#[test]
#[ignore]
fn the_generic_launcher_flies_from_omelek_to_orbit() {
    let target = Target { perigee: 200e3, apogee: 250e3, inclination: 10.0 * DEG };
    let craft = from_model::pad_id("small-launcher", "s1_thrust", "bottom");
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

/// **Fails today (its fairing and then its adapter overheat):** Falcon 1
/// Flight 4 (the catalogue's build, D137, loaded as its craft file loads
/// it: the designers' fills for the engines' design mixture ratio) from its
/// pad at Omelek under the generic guidance to Flight 4's first-burn orbit,
/// 330 × 685 km at 9.0° inserted at perigee (falcon1.md 10.1). Its
/// settings: a pitch-over of 3.5° at +12 s, 4 s between stage presses (the
/// real timeline's separation 5 s after MECO and ignition 3 s after it, as
/// one wait). The fairing is the build's clamshell: the sequence's
/// jettison after the upper stage's ignition, pressed by the guidance once
/// the free-molecular heating falls under 1,135 W/m²
/// (`falcon_1_jettisons_its_fairing_when_the_air_no_longer_heats_it`).
/// Measured (FLIGHT-5, 2026-12-08, at 9ce725b with the regen jacket and
/// VERIFY-2's M1, A1, A3, T1; release build, about 6 min): Mach 1 +53.5 s,
/// max-q 38.9 kPa at +67.0 s, the fairing's halves (0.6 mm CFRP faces, a
/// sharp ogive, no TPS) past their 620 K at +114.7 s near Mach 5, MECO
/// (RP-1 depleted, 598 kg of LOX left) +145.7 s, separation +149.7 s,
/// ignition +153.7 s, the adapter (7075, the flight computer and the
/// payload on it) past its 750 K at +157.9 s, so RatSat falls away; the bare
/// upper stage flies on to 330.00 × 683.44 km at 8.9999° (SECO +469.5 s).
/// The comparison: [`falcon_1_against_flight_4`]. `cargo test -p sim
/// --release --test launcher_flight -- --ignored falcon_1_flies`.
#[test]
#[ignore]
fn falcon_1_flies_to_its_first_burn_orbit() {
    let target = Target { perigee: 330e3, apogee: 685e3, inclination: 9.0 * DEG };
    let settings = Settings { stage_wait: 4.0, pitch_time: 12.0, pitch_angle: 3.5 * DEG, ..Settings::new(target) };
    let craft = from_model::pad_id("falcon1-flight4", "s1_thrust", "bottom");
    let f = fly_to_orbit(&craft, OMELEK, settings, "falcon1_flight4_to_orbit", 900.0);
    report("Falcon 1 Flight 4", &f);
    falcon_1_against_flight_4(&f);
    assert!(f.worst_aoa.0 < 3.0, "α {}° at +{} s", f.worst_aoa.0, f.worst_aoa.1);
    assert!((f.perigee - 330.5e3).abs() < 15e3, "perigee {}", f.perigee);
    assert!((f.inclination - 8.99).abs() < 0.15, "inclination {}", f.inclination);
    assert_eq!(f.phase, Ascent::Done, "the upper stage ran dry short of the target");
    assert!(f.apogee > 620e3 && f.apogee < 715e3, "apogee {}", f.apogee);
    assert!(f.kept.iter().any(|p| p == "payload"), "RatSat stays on the stage (falcon1.md 7.3): {:?}", f.kept);
}

/// Falcon 1's pitch-over (its only say with the target, D145) flown at
/// several angles side by side (threads), each printed with its fate: when
/// the fairing left and how, the cutoff, the orbit. For choosing the
/// setting `falcon_1_flies_to_its_first_burn_orbit` flies; `FALCON_1_PITCH`
/// lists the angles (deg, comma-separated; default 2.5,3.0,3.5).
#[test]
#[ignore]
fn falcon_1_pitch_overs() {
    let angles: Vec<f64> = std::env::var("FALCON_1_PITCH")
        .unwrap_or_else(|_| "2.5,3.0,3.5".into())
        .split(',')
        .map(|a| a.trim().parse().unwrap())
        .collect();
    let target = Target { perigee: 330e3, apogee: 685e3, inclination: 9.0 * DEG };
    let craft = from_model::pad_id("falcon1-flight4", "s1_thrust", "bottom");
    let flown: Vec<(f64, Flown)> = std::thread::scope(|scope| {
        let runs: Vec<_> = (angles.iter())
            .map(|&a| {
                let craft = &craft;
                scope.spawn(move || {
                    let settings =
                        Settings { stage_wait: 4.0, pitch_time: 12.0, pitch_angle: a * DEG, ..Settings::new(target) };
                    (a, fly_to_orbit(craft, OMELEK, settings, &format!("falcon1_pitch_{a}"), 900.0))
                })
            })
            .collect();
        runs.into_iter().map(|r| r.join().unwrap()).collect()
    });
    for (a, f) in &flown {
        let fairing: Vec<&String> = f
            .events
            .iter()
            .filter(|e| e.contains("jettison") || e.contains("destroyed") || e.contains("Overheat"))
            .collect();
        println!(
            "pitch {a}°: {:?} at +{:.1} s, {:.1} × {:.1} km at {:.3}°, max-q {:.1} kPa at +{:.1} s, fairing {fairing:?}",
            f.phase,
            f.t,
            f.perigee / 1e3,
            f.apogee / 1e3,
            f.inclination,
            f.max_q.0 / 1e3,
            f.max_q.1
        );
    }
}

/// Falcon 1 with its fairing's design changed by `geometry` (the
/// designers' choices of `f1-fairing`, e.g. its face material), on its pad,
/// registered as `test-falcon1-<name>`.
fn falcon_1_with_fairing(name: &str, geometry: &[(&str, sim::craft_model::param::Value)]) -> CraftId {
    use sim::craft_model::load::{load_craft, Library};
    let dir = from_model::data_dir();
    let mut lib = Library::load(&dir).unwrap();
    let design = lib.designs.get_mut("f1-fairing").unwrap();
    for (k, v) in geometry {
        design.geometry.insert((*k).into(), v.clone());
    }
    let file = load_craft(&dir.join("craft/falcon1-flight4.ron")).unwrap();
    let b = sim::craft_model::build::build(&file, &lib, &sim::craft_model::param::Levels::Sandbox)
        .unwrap_or_else(|e| panic!("{e:#?}"));
    let half = b.part("fairing_a").unwrap();
    println!("{name}: a fairing half {:.1} kg", b.dry_mass(half));
    let def = from_model::craft_def(&b, &lib).unwrap_or_else(|e| panic!("{e:#?}"));
    let def = from_model::with_pad(&b, def, "s1_thrust", "bottom").unwrap();
    let id = CraftId(format!("test-falcon1-{name}"));
    sim::craft::registry::register(&id, def);
    id
}

/// Falcon 1 as designed (its fairing's CFRP sandwich at the designers'
/// 0.6 mm faces) and with thicker faces (the designers' gauge, the
/// type's one free choice of construction: its faces' family is the
/// composites, D131), up to the published fairing's mass (145 kg, P: C3's
/// free parameter is the fairing's areal density, falcon1.md 10), flown
/// side by side (threads) with the settings of
/// `falcon_1_flies_to_its_first_burn_orbit`; each printed with its fate
/// and its comparison with Flight 4.
#[test]
#[ignore]
fn falcon_1_fairings() {
    use sim::craft_model::param::Value;
    let target = Target { perigee: 330e3, apogee: 685e3, inclination: 9.0 * DEG };
    let settings = Settings { stage_wait: 4.0, pitch_time: 12.0, pitch_angle: 3.5 * DEG, ..Settings::new(target) };
    let faces = |t: f64| [("face_thickness", Value::Num(t))];
    let crafts = [
        ("cfrp-0.6mm", from_model::pad_id("falcon1-flight4", "s1_thrust", "bottom")),
        ("cfrp-1.5mm", falcon_1_with_fairing("cfrp-1.5mm", &faces(0.0015))),
        ("cfrp-2.6mm", falcon_1_with_fairing("cfrp-2.6mm", &faces(0.0026))),
    ];
    let flown: Vec<(&str, Flown)> = std::thread::scope(|scope| {
        let runs: Vec<_> = (crafts.iter())
            .map(|(name, craft)| {
                scope.spawn(move || {
                    (*name, fly_to_orbit(craft, OMELEK, settings, &format!("falcon1_fairing_{name}"), 900.0))
                })
            })
            .collect();
        runs.into_iter().map(|r| r.join().unwrap()).collect()
    });
    for (name, f) in &flown {
        println!("\n## {name}");
        report(name, f);
        falcon_1_against_flight_4(f);
    }
}

/// Falcon 1's flight against Flight 4's published timeline and orbit
/// (falcon1.md 8.2, 8.3 and the pass bands of 10.1), printed as a table:
/// close, not exact (the interview's section G).
fn falcon_1_against_flight_4(f: &Flown) {
    let event = |text: &str, nth: usize| -> Option<f64> {
        let mut hits = f.events.iter().filter(|e| e.contains(text));
        hits.nth(nth).and_then(|e| e.split(':').next()?.trim().parse().ok())
    };
    let row_at = |t: f64| f.rows.iter().find(|r| r.t >= t - 1e-9);
    let first = |p: &dyn Fn(&Row) -> bool| f.rows.iter().find(|r| p(r)).map(|r| r.t);
    let lifted = f.rows.iter().find(|r| r.phase == "Rise");
    let (mass, tw) = lifted.map_or((0.0, 0.0), |r| (r.mass, r.thrust / (r.mass * 9.80665)));
    let meco = event("depleted", 0);
    let jettison = event("jettison", 0);
    let seco = first(&|r| r.phase == "TailOff" || r.phase == "Done").or(Some(f.t));
    let fmt = |x: Option<f64>| x.map_or("none".to_string(), |x| format!("{x:.1}"));
    let lines = [
        ("Liftoff mass (kg)", format!("{mass:.0}"), "27,743 ± 1 %"),
        ("Liftoff thrust-to-weight", format!("{tw:.3}"), "1.275 ± 0.03"),
        ("Mach 1 (s)", fmt(first(&|r| r.mach >= 1.0)), "54 ± 4"),
        ("Max-q (s)", format!("{:.1} ({:.1} kPa)", f.max_q.1, f.max_q.0 / 1e3), "68 ± 5"),
        ("MECO (s)", fmt(meco), "157 ± 3"),
        ("Separation (s)", fmt(event("separation", 0)), "MECO + 5"),
        ("Kestrel ignition (s)", fmt(event("ignition", 1)), "separation + 3"),
        ("100 km (s)", fmt(first(&|r| r.height >= 100e3)), "168 ± 6"),
        (
            "Fairing jettison (s, km)",
            format!("{} at {}", fmt(jettison), fmt(jettison.and_then(row_at).map(|r| r.height / 1e3))),
            "195 ± 3 at 125-140 km",
        ),
        ("SECO (s)", fmt(seco), "571 ± 10"),
        ("Perigee (km)", format!("{:.2}", f.perigee / 1e3), "330.5 ± 15"),
        ("Apogee (km)", format!("{:.2}", f.apogee / 1e3), "650-685 ± 30"),
        ("Inclination (°)", format!("{:.4}", f.inclination), "8.99 ± 0.15"),
    ];
    println!("| Check | Flown | Flight 4 (pass band) |\n|---|---|---|");
    for (what, flown, band) in lines {
        println!("| {what} | {flown} | {band} |");
    }
    println!("first stage's tanks at its burnout (kg): {:?}", f.burnout);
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

/// The ascent guidance as a ship-computer program (D126, the player's and
/// the player's agent's way; the game's PROGRAMS tab and MCP's
/// `configure_program`, `set_switch` and `press` call these): its settings
/// set on the pad (checked, all or none), its switch to `auto` starts it at
/// the next live tick with them, waiting on the pad for the launch; `off`
/// ends it, and a press starts a new one.
#[test]
fn falcon_1_starts_its_ascent_guidance_by_its_switch() {
    use sim::systems::ship_os::program::Setting;
    use sim::systems::ship_os::Switch;
    let w = world();
    let craft = craft_of(&from_model::pad_id("falcon1-flight4", "s1_thrust", "bottom"));
    let mut x = Vessel::landed_at(&w, VesselId(1), "Earth", OMELEK.0, OMELEK.1, t0(), &craft);
    let settings = [
        Setting::Perigee(330e3),
        Setting::Apogee(685e3),
        Setting::Inclination(9.0 * DEG),
        Setting::PitchTime(12.0),
        Setting::PitchAngle(3.5 * DEG),
        Setting::StageWait(4.0),
    ];
    assert!(x.configure("ascent", &[Setting::Perigee(400e3), Setting::Apogee(300e3)]).is_err(), "apogee under perigee");
    assert!(x.configure("ascent", &[Setting::ArmHeight(3e3)]).is_err(), "not its setting");
    x.configure("ascent", &settings).unwrap();
    let want = Settings {
        stage_wait: 4.0,
        pitch_time: 12.0,
        pitch_angle: 3.5 * DEG,
        ..Settings::new(Target { perigee: 330e3, apogee: 685e3, inclination: 9.0 * DEG })
    };
    let pilot = Controls { throttle: 1.0, sas: true, ..Default::default() };
    x.advance(&w, t0().add_seconds(1.0), &pilot, usize::MAX);
    assert!(x.ascent().is_none(), "on a press by default: not started");
    x.set_switch("ascent", Switch::Auto).unwrap();
    x.advance(&w, t0().add_seconds(2.0), &pilot, usize::MAX);
    let p = x.ascent().expect("started by its switch");
    assert_eq!((p.phase, p.settings), (Ascent::Pad, want));
    assert!(x.press("ascent").is_err(), "it waits for the launch");
    x.set_switch("ascent", Switch::Off).unwrap();
    assert_eq!(x.ascent().unwrap().phase, Ascent::Manual);
    x.set_switch("ascent", Switch::Press).unwrap();
    x.press("ascent").unwrap();
    x.advance(&w, t0().add_seconds(3.0), &pilot, usize::MAX);
    assert_eq!(x.ascent().unwrap().phase, Ascent::Pad, "a press starts a new one");
    println!("{:#?}", x.ship_events().iter().map(|e| e.text.clone()).collect::<Vec<_>>());
}

/// The fairing's jettison in flight, decided by the craft's software from
/// its own state (D128 layer 2) and done by its components: Falcon 1 as
/// built, staged above the air (its interstage's release and springs), its
/// upper stage climbing from 100 km at 3.4 km/s, 25° above the horizon,
/// in Flight 4's plane. The guidance, started in flight, presses the
/// Kestrel's ignition, steers, and presses the jettison once the
/// free-molecular heating ½ρv³ falls under 1,135 W/m² (at about 111 km,
/// derived from US76): the seam's release fires, its springs swing the
/// halves off their hinges, and the stage flies on without them.
#[test]
#[ignore]
fn falcon_1_jettisons_its_fairing_when_the_air_no_longer_heats_it() {
    use sim::craft::command::ShipCommand;
    let w = world();
    let craft = craft_of(&from_model::id("falcon1-flight4"));
    let earth = w.find("Earth").unwrap();
    let body = earth.physical.as_ref().unwrap();
    let pole = body.rotation.pole(t0());
    // 100 km above Omelek's latitude, heading east.
    let lat = OMELEK.0 * DEG;
    let up = pole.any_orthonormal_vector() * sim::math::cos(lat) + pole * sim::math::sin(lat);
    let east = pole.cross(up).normalize();
    let r = up * (body.radius_eq + 100e3);
    let v = (east * sim::math::cos(25.0 * DEG) + up * sim::math::sin(25.0 * DEG)) * 3_400.0;
    let mut x = Vessel::coasting(&w, VesselId(1), t0(), earth.node, r, v, &craft);
    x.set_attitude(sim::vessel::Attitude { q: sim::vessel::quat_z_to(v.normalize()), omega: glam::DVec3::ZERO });
    x.order_at(t0().add_seconds(1.0), OrderKind::Command(ShipCommand::Separate("interstage|s2_thrust".into())))
        .unwrap();
    let mut ids = sim::vessel::VesselIds::default();
    ids.allocate();
    let pilot = Controls { throttle: 1.0, sas: true, ..Default::default() };
    let target = Target { perigee: 330e3, apogee: 685e3, inclination: 9.0 * DEG };
    let settings = Settings { stage_wait: 2.0, ..Settings::new(target) };
    let mut jettison = None;
    let mut heating = Vec::new();
    for k in 1..=80 {
        let t = t0().add_seconds(0.5 * f64::from(k));
        loop {
            x.advance(&w, t, &pilot, usize::MAX);
            match x.plan_breakup() {
                Some(plan) => {
                    let names: Vec<_> = plan.ids.iter().map(|i| i.0.clone()).collect();
                    let left = x.split(&w, &plan, &plan.crafts(), &mut ids);
                    println!("split at +{:.2} s: {names:?}, {} left", x.time.seconds_since(t0()), left.len());
                    if names.iter().any(|n| n.ends_with("#8") || n.ends_with("#9")) {
                        jettison.get_or_insert((x.time.seconds_since(t0()), heating.last().copied()));
                    }
                }
                None => break,
            }
        }
        if k == 4 {
            x.start_ascent(&w, settings, &pilot).unwrap();
        }
        let (anchor, r0, v0) = x.state(&w);
        let air = sim::vessel::air_at(&w, &w.snapshot(x.time), anchor, r0, v0);
        let q_fm = air.map_or(0.0, |a| 0.5 * a.rho * a.wind.length().powi(3));
        let h = sim::forces::altitude_above(&w, &w.snapshot(x.time), anchor, earth.node, r0).0;
        heating.push((x.time.seconds_since(t0()), h, q_fm));
    }
    let events: Vec<String> =
        x.ship_events().iter().map(|e| format!("{:.2}: {}", e.at.seconds_since(t0()), e.text)).collect();
    println!("{events:#?}");
    let (at, before) = jettison.expect("the fairing left");
    let (_, h, q) = before.unwrap();
    println!("jettisoned at +{at:.2} s; the last sample before it: {:.1} km, ½ρv³ {q:.0} W/m²", h / 1e3);
    assert!(events.iter().any(|e| e.contains("jettison fairing_a|fairing_b")), "pressed by the guidance");
    assert!(q < 1_135.0 * 1.5 && h > 105e3, "jettisoned once the heating fell: {q} W/m² at {h} m");
    let earlier = heating.iter().filter(|s| s.0 < at - 1.0).map(|s| s.2).fold(0.0, f64::max);
    assert!(earlier > 1_135.0, "the heating was above the line before: {earlier}");
    let parts: Vec<String> = x.craft.design().parts.iter().map(|p| p.name.clone()).collect();
    assert!(!parts.iter().any(|p| p.starts_with("fairing")) && parts.contains(&"payload".to_string()), "{parts:?}");
    assert!(x.interior().is_some_and(|(i, s)| i.lit(s)), "the Kestrel burns on");
}
