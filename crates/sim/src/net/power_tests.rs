//! The power network's tests: a battery, a harness and three loads by hand
//! (the operating point against an independent solve, energy conserved, a
//! brownout located at its root, chunked equals single pass), the contract
//! with the craft model's data, and the generic launcher's network.

use super::*;
use crate::craft_model::build::build;
use crate::craft_model::network::Draft;
use crate::craft_model::param::Levels;
use crate::craft_model::types::Role;

const DARK: PowerEnv = PowerEnv { sun: glam::DVec3::ZERO };

/// A battery (28.8 V nominal, 0.1 Ω) on hub A with a 60 W load; a 2 m
/// harness (0.132 Ω) to hub B with 100 W and 30 W loads. `capacity` in C.
fn bench(capacity: f64) -> (Network, PowerNet) {
    let mut d = Draft::new(Domain::Power);
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let c = |i| Owner::Component { part: 0, index: i };
    let bat = d.add("p:bat/battery".into(), c(0), "battery", Role::Node, &s(&["out"]));
    let l1 = d.add("p:fc/power".into(), c(1), "load", Role::Node, &s(&["in"]));
    let w = d.add("p:harness/power".into(), c(2), "wire", Role::Link, &s(&["a", "b"]));
    let l2 = d.add("q:ecu/power".into(), c(3), "load", Role::Node, &s(&["in"]));
    let l3 = d.add("q:imu/power".into(), c(4), "load", Role::Node, &s(&["in"]));
    let t = |d: &Draft, e, n| d.terminal(e, n).unwrap();
    for (a, b) in [
        (t(&d, bat, "out"), t(&d, l1, "in")),
        (t(&d, bat, "out"), t(&d, w, "a")),
        (t(&d, w, "b"), t(&d, l2, "in")),
        (t(&d, w, "b"), t(&d, l3, "in")),
    ] {
        d.join(a, b);
    }
    let net = d.finish();
    let specs = vec![
        Spec::Battery { nominal: 28.8, capacity, resistance: 0.1, soc: 1.0, cut_off: Some(0.0) },
        Spec::Load { power: 60.0, cut_off: None },
        Spec::Wire { resistance: 0.132 },
        Spec::Load { power: 100.0, cut_off: None },
        Spec::Load { power: 30.0, cut_off: None },
    ];
    let pnet = PowerNet::new(&net, specs).unwrap();
    (net, pnet)
}

/// The operating point at full charge against an independent fixed-point
/// solve of the same circuit; the energy the battery delivers is what the
/// loads and the harness take.
#[test]
fn a_battery_feeds_three_loads() {
    let (net, pnet) = bench(9.0 * 3600.0);
    let mut s = pnet.initial(0.0);
    pnet.advance(&mut s, 10.0, &DARK).unwrap();
    let (soc, v_a) = pnet.battery(&s, 0);
    let v_b = pnet.load_voltage(&s, pnet.load(&net, "q:ecu/power").unwrap());
    // By hand, with the load law I = P·V/(V² + V_r²): E = 28.8·ocv(SOC);
    // I_w = (V_A − V_B)/0.132 = I(130 W, V_B); (E − V_A)/0.1 = I(60 W, V_A)
    // + I_w. Fixed point from 30 V.
    let e = 28.8 * ocv(soc);
    let i = |p: f64, v: f64| p * v / (v * v + V_REG * V_REG);
    let (mut a, mut b) = (30.0f64, 30.0f64);
    for _ in 0..200 {
        let iw = i(130.0, b);
        a = e - 0.1 * (i(60.0, a) + iw);
        b = a - 0.132 * iw;
    }
    println!("battery: SOC {soc:.6}, E {e:.4} V, bus A {v_a:.4} V (by hand {a:.4}), bus B {v_b:.4} V (by hand {b:.4})");
    assert!((v_a - a).abs() < 1e-6 && (v_b - b).abs() < 1e-6, "{v_a} {a} {v_b} {b}");
    // Energy: delivered = used + the harness's I²R.
    let iw = (v_a - v_b) / 0.132;
    let wire = 10.0 * iw * iw * 0.132;
    println!("energy over 10 s: delivered {:.4} J, loads {:.4} J, harness {wire:.4} J", s.delivered, s.used);
    assert!((s.delivered - s.used - wire).abs() < 1e-3 * wire, "{} {} {wire}", s.delivered, s.used);
    // The loads took their 190 W for 10 s, less the law's regularisation
    // (P·V²/(V² + V_r²): 2.4e-6 under P at 32 V).
    assert!((s.used - 1900.0).abs() < 1e-5 * 1900.0, "{}", s.used);
    // The charge drawn is the current's integral (flux form): the energy
    // delivered over the end's terminal voltage, to the voltage's fall over
    // the 10 s (a few hundredths of a volt).
    let drawn = 9.0 * 3600.0 * (1.0 - soc);
    assert!((drawn - s.delivered / v_a).abs() < 1e-3 * drawn, "{drawn} {}", s.delivered / v_a);
}

/// A small battery (0.1 Ah) browns out: each load's cut-off (75 % of
/// 28.8 V) is met at a root inside a step, the load switches off, and one
/// call and frame-sized chunks meet the first brownout at the same epoch
/// with the same bits.
#[test]
fn a_small_battery_browns_out() {
    let (_, pnet) = bench(360.0);
    let mut one = pnet.initial(0.0);
    let first = pnet.advance(&mut one, 1000.0, &DARK).unwrap();
    let mut chunked = pnet.initial(0.0);
    let mut hit = None;
    let mut t = 0.0;
    while hit.is_none() && t < 1000.0 {
        t += 1.0 / 60.0;
        hit = pnet.advance(&mut chunked, t, &DARK).unwrap();
    }
    let Some((Event::Brownout { load }, at)) = first else { panic!("{first:?}") };
    assert_eq!(first, hit);
    assert_eq!(one, chunked);
    let v = pnet.load_voltage(&one, load);
    let (soc, _) = pnet.battery(&one, 0);
    println!(
        "brownout of load {load} at {at:.6} s ({} steps, {:.2} iterations a step), its hub {v:.6} V, SOC {soc:.4}; \
         delivered {:.1} J",
        one.steps,
        one.iterations as f64 / one.steps as f64,
        one.delivered
    );
    assert!((v - 0.75 * 28.8).abs() < 5e-3, "{v}");
    assert!(!pnet.powered(&one, load) && pnet.powered(&one, 0));
    // The bus B loads go first (the harness's drop); the rest follow.
    let mut events = vec![(load, at)];
    while let Some((Event::Brownout { load }, at)) = pnet.advance(&mut one, 1000.0, &DARK).unwrap() {
        events.push((load, at));
    }
    println!("brownouts: {events:?}");
    assert_eq!(events.len(), 3);
}

/// The contract with the craft model's data: every Power element model in
/// the fixture and `data/craft_model/` is one the solver knows.
#[test]
fn every_power_model_is_known() {
    use crate::craft_model::load::Library;
    use crate::craft_model::small;
    let mut libs = vec![("fixture", small::library())];
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/craft_model");
    if data.is_dir() {
        libs.push(("data/craft_model", Library::load(&data).unwrap_or_else(|e| panic!("{e}"))));
    }
    let mut unknown = Vec::new();
    for (where_, lib) in &libs {
        let parts = lib.parts.values().flat_map(|p| p.elements.iter().map(move |e| (&p.id, e)));
        let comps = lib.components.values().flat_map(|c| c.elements.iter().map(move |e| (&c.id, e)));
        for (owner, e) in parts.chain(comps) {
            if e.domain == Domain::Power && !MODELS.contains(&e.model.as_str()) {
                unknown.push(format!("{where_}: {owner}/{}: `{}`", e.name, e.model));
            }
        }
    }
    assert!(unknown.is_empty(), "power models the solver does not know: {unknown:#?}");
}

/// The generic launcher's Power network: every load fed, at its battery's
/// voltage less nothing (no harness in the catalogue yet), for a minute.
#[test]
fn the_generic_launchers_power_network() {
    use crate::craft_model::catalogue;
    let lib = catalogue::library();
    let built = build(&catalogue::craft("small-launcher"), &lib, &Levels::Sandbox).unwrap_or_else(|e| panic!("{e:#?}"));
    let net = built.network(Domain::Power);
    let pnet = PowerNet::new(net, specs_from_built(&built, &lib).unwrap_or_else(|e| panic!("{e}"))).unwrap();
    let mut s = pnet.initial(0.0);
    pnet.advance(&mut s, 60.0, &DARK).unwrap();
    let powered = (0..pnet.loads()).filter(|&k| pnet.powered(&s, k)).count();
    println!(
        "generic launcher power: {} elements, {} unknowns, {} loads ({powered} powered), {:.1} J delivered in 60 s",
        net.elements.len(),
        pnet.unknowns(),
        pnet.loads(),
        s.delivered
    );
    for k in 0..pnet.loads() {
        let name = &net.elements[pnet.loads[k].element as usize].name;
        println!("  {name}: {:.3} V, {}", pnet.load_voltage(&s, k), if pnet.powered(&s, k) { "on" } else { "off" });
    }
    assert!(pnet.loads() > 0);
}

/// An element by hand: name, model, terminals, part.
type Hand<'a> = (&'a str, &'a str, &'a [&'a str], u32);
/// A join by hand: two (element, terminal) pairs.
type Join<'a> = ((usize, &'a str), (usize, &'a str));

/// A netlist by hand: `elements` as (name, model, terminals, part), `joins`
/// as pairs of (element, terminal), each element its own component.
fn draft(elements: &[Hand], joins: &[Join]) -> Network {
    let mut d = Draft::new(Domain::Power);
    let ids: Vec<u32> = (elements.iter().enumerate())
        .map(|(k, (name, model, terms, part))| {
            let role = if terms.len() == 2 { Role::Link } else { Role::Node };
            let t: Vec<String> = terms.iter().map(|x| x.to_string()).collect();
            d.add(name.to_string(), Owner::Component { part: *part, index: k as u32 }, model, role, &t)
        })
        .collect();
    for ((a, ta), (b, tb)) in joins {
        let (x, y) = (d.terminal(ids[*a], ta).unwrap(), d.terminal(ids[*b], tb).unwrap());
        d.join(x, y);
    }
    d.finish()
}

/// A solar array charges its battery and carries the load in sunlight; its
/// regulator backs off as the battery fills, so the bus settles just under
/// the full voltage and the array gives only what the load takes; in
/// shadow the battery carries the load. Energy: what the battery and array
/// deliver is what the load and harness take.
#[test]
fn an_array_charges_its_battery_and_backs_off_when_full() {
    let net = draft(
        &[("bat", "battery", &["out"], 0), ("array", "solar_array", &["out"], 0), ("fc", "load", &["in"], 0)],
        &[((0, "out"), (1, "out")), ((0, "out"), (2, "in"))],
    );
    let specs = vec![
        Spec::Battery { nominal: 28.8, capacity: 5.0 * 3600.0, resistance: 0.1, soc: 0.9, cut_off: None },
        Spec::Solar { area: 0.5, efficiency: 0.28, normal: glam::DVec3::X, v_set: None },
        Spec::Load { power: 30.0, cut_off: None },
    ];
    let pnet = PowerNet::new(&net, specs).unwrap();
    // Sunlight along −X: onto the array's face.
    let sun = PowerEnv { sun: glam::DVec3::new(-1361.0, 0.0, 0.0) };
    let mut s = pnet.initial(0.0);
    pnet.advance(&mut s, 60.0, &sun).unwrap();
    let (soc1, v1) = pnet.battery(&s, 0);
    let p1 = pnet.solar_delivered(&s, &sun)[0];
    println!(
        "in sunlight, 60 s: SOC 0.9 → {soc1:.5}, bus {v1:.4} V, array {p1:.2} W (available {:.2} W)",
        0.5 * 0.28 * 1361.0
    );
    assert!(soc1 > 0.9 && p1 > 0.95 * 0.5 * 0.28 * 1361.0, "charging at nearly the array's full power");
    // To full: the regulator backs off.
    pnet.quiet(&mut s, 3600.0, &sun).unwrap();
    let (soc2, v2) = pnet.battery(&s, 0);
    let p2 = pnet.solar_delivered(&s, &sun)[0];
    println!("in sunlight, 1 h: SOC {soc2:.5}, bus {v2:.4} V (set {:.4} V), array {p2:.3} W", 28.8 * ocv(1.0) - 0.1);
    assert!(soc2 > 0.99 && soc2 < 1.0 && (p2 - 30.0).abs() < 0.1, "{soc2} {p2}");
    // Shadow: the battery carries the load.
    pnet.advance(&mut s, 3660.0, &DARK).unwrap();
    let (soc3, _) = pnet.battery(&s, 0);
    assert!(soc3 < soc2 && pnet.powered(&s, 0));
    println!("energy: delivered {:.2} J, loads {:.2} J, lost {:.4} J", s.delivered, s.used, s.lost);
    assert!((s.delivered - s.used - s.lost).abs() < 1e-6 * s.used, "{} {} {}", s.delivered, s.used, s.lost);
}

/// A converter holds its 5 V bus behind its droop and draws its output's
/// power over its efficiency; overloaded past its current limit its bus
/// sags and the load browns out at its cut-off.
#[test]
fn a_converter_holds_its_bus_to_its_limit() {
    let net = draft(
        &[("bat", "battery", &["out"], 0), ("dcdc", "converter", &["in", "out"], 0), ("cam", "load", &["in"], 0)],
        &[((0, "out"), (1, "in")), ((1, "out"), (2, "in"))],
    );
    let specs = |p: f64| {
        vec![
            Spec::Battery { nominal: 28.8, capacity: 9.0 * 3600.0, resistance: 0.1, soc: 1.0, cut_off: None },
            Spec::Converter { v_out: 5.0, efficiency: 0.85, i_max: 4.0, v_in_min: 20.0 },
            Spec::Load { power: p, cut_off: None },
        ]
    };
    let pnet = PowerNet::new(&net, specs(10.0)).unwrap();
    let mut s = pnet.initial(0.0);
    assert_eq!(pnet.advance(&mut s, 10.0, &DARK).unwrap(), None);
    let v = pnet.load_voltage(&s, 0);
    // 10 W at about 5 V: 2 A, a 0.02 V droop; the input 10/0.85 W.
    println!("converter: bus {v:.5} V; delivered {:.3} J, load {:.3} J, lost {:.3} J", s.delivered, s.used, s.lost);
    assert!((v - (5.0 - 0.01 * 10.0 / v)).abs() < 1e-3, "{v}");
    assert!((s.delivered / s.used - 1.0 / 0.85).abs() < 1e-3, "{}", s.delivered / s.used);
    // 30 W wants 6 A: past its 4 A limit, the bus sags to the cut-off.
    let pnet = PowerNet::new(&net, specs(30.0)).unwrap();
    let mut s = pnet.initial(0.0);
    let hit = pnet.advance(&mut s, 10.0, &DARK).unwrap();
    println!("overloaded: {hit:?}, bus {:.5} V at {} s, on {:?}", pnet.load_voltage(&s, 0), s.t, s.on);
    assert!(matches!(hit, Some((Event::Brownout { load: 0 }, _))), "{hit:?}");
}

/// A fuse on a short: a 5 A fuse feeding 600 W (about 21 A) blows when its
/// melting integral reaches its I²t (10 × 5² = 250 A²·s): at about
/// 250/(I² − 25) s, located at its root; what it fed is dead after.
#[test]
fn a_fuse_blows_on_an_overload() {
    let net = draft(
        &[("bat", "battery", &["out"], 0), ("f1", "fuse", &["a", "b"], 0), ("heater", "load", &["in"], 0)],
        &[((0, "out"), (1, "a")), ((1, "b"), (2, "in"))],
    );
    let specs = vec![
        Spec::Battery { nominal: 28.8, capacity: 9.0 * 3600.0, resistance: 0.1, soc: 1.0, cut_off: None },
        Spec::Fuse { resistance: FUSE_RESISTANCE, rating: 5.0, i2t: 250.0 },
        Spec::Load { power: 600.0, cut_off: None },
    ];
    let pnet = PowerNet::new(&net, specs).unwrap();
    let mut s = pnet.initial(0.0);
    pnet.advance(&mut s, TICK, &DARK).unwrap();
    let i = 600.0 / pnet.load_voltage(&s, 0);
    let want = 250.0 / (i * i - 25.0);
    let mut s = pnet.initial(0.0);
    let hit = pnet.advance(&mut s, 10.0, &DARK).unwrap();
    println!("fuse: {i:.3} A, blew {hit:?}, by hand at {want:.4} s");
    let Some((Event::FuseBlown { wire: 0 }, at)) = hit else { panic!("{hit:?}") };
    assert!((at - want).abs() < 0.01 * want, "{at} {want}");
    pnet.advance(&mut s, 11.0, &DARK).unwrap();
    assert!(!pnet.powered(&s, 0) && pnet.load_voltage(&s, 0) == 0.0);
}

/// A battery's protection opens at its cut-off (80 % of nominal) when
/// loads that never brown out drain it; its bus is then dead.
#[test]
fn a_battery_protection_opens_when_empty() {
    let net = draft(&[("bat", "battery", &["out"], 0), ("fc", "load", &["in"], 0)], &[((0, "out"), (1, "in"))]);
    let specs = vec![
        Spec::Battery { nominal: 28.8, capacity: 0.05 * 3600.0, resistance: 0.1, soc: 1.0, cut_off: None },
        Spec::Load { power: 50.0, cut_off: Some(1.0) },
    ];
    let pnet = PowerNet::new(&net, specs).unwrap();
    let mut s = pnet.initial(0.0);
    let hit = pnet.quiet(&mut s, 3600.0, &DARK).unwrap();
    let (soc, v) = pnet.battery(&s, 0);
    println!("protection: {hit:?}, SOC {soc:.4}, terminal {v:.4} V");
    assert!(matches!(hit, Some((Event::BatteryCutOff { battery: 0 }, _))) && (v - 0.8 * 28.8).abs() < 0.02, "{v}");
    pnet.quiet(&mut s, 3700.0, &DARK).unwrap();
    assert_eq!(pnet.load_voltage(&s, 0), 0.0);
}

/// The quiet law (a coast's): the same law on steps the state sizes. Over
/// the bench's ten minutes it takes about a hundred steps where live ticks
/// take 30,000, and lands within 3e-5 of the live charge (backward Euler's
/// first-order lag on longer steps); its brownout epoch within 0.05 s of
/// the live one; chunked equals one call, bit for bit.
#[test]
fn the_quiet_law_meets_the_live_one() {
    let (_, pnet) = bench(9.0 * 3600.0);
    let mut live = pnet.initial(0.0);
    pnet.advance(&mut live, 600.0, &DARK).unwrap();
    let mut quiet = pnet.initial(0.0);
    pnet.quiet(&mut quiet, 600.0, &DARK).unwrap();
    let quiet_steps = quiet.steps;
    assert!(quiet_steps < 200, "{quiet_steps}");
    // The quiet state stops at its last step at or before 600 s: finish
    // with live ticks to compare at the same epoch.
    pnet.advance(&mut quiet, 600.0, &DARK).unwrap();
    let (a, b) = (pnet.battery(&live, 0).0, pnet.battery(&quiet, 0).0);
    println!("600 s: live SOC {a:.8} ({} steps), quiet {b:.8} ({quiet_steps} quiet steps)", live.steps);
    assert!((a - b).abs() < 3e-5, "{a} {b} {}", quiet.steps);
    // Brownouts on a small battery.
    let (_, small) = bench(360.0);
    let mut l = small.initial(0.0);
    let hl = small.advance(&mut l, 1000.0, &DARK).unwrap().unwrap();
    let mut q = small.initial(0.0);
    let hq = small.quiet(&mut q, 1000.0, &DARK).unwrap().unwrap();
    println!("brownout: live {hl:?} ({} steps), quiet {hq:?} ({} steps)", l.steps, q.steps);
    assert_eq!(hl.0, hq.0);
    assert!((hl.1 - hq.1).abs() < 0.05 && q.steps < l.steps, "{hl:?} {hq:?}");
    // Chunked equals one call.
    let mut one = pnet.initial(0.0);
    let mut events = Vec::new();
    while let Some(e) = pnet.quiet(&mut one, 7200.0, &DARK).unwrap() {
        events.push(e);
    }
    let mut chunked = pnet.initial(0.0);
    let mut t = 0.0f64;
    let mut seen = Vec::new();
    while t < 7200.0 {
        t = (t + 37.0).min(7200.0);
        while let Some(e) = pnet.quiet(&mut chunked, t, &DARK).unwrap() {
            seen.push(e);
        }
    }
    println!("two hours quiet: {} steps, events {events:?}", one.steps);
    assert_eq!(events, seen);
    assert_eq!(one, chunked);
}

/// A split cuts the harness: the generic launcher's upper stage as a piece
/// (its parts kept) keeps its own battery's loads powered; the first
/// stage's are dead in it.
#[test]
fn a_split_cuts_the_launchers_harness() {
    use crate::craft_model::catalogue;
    let lib = catalogue::library();
    let built = build(&catalogue::craft("small-launcher"), &lib, &Levels::Sandbox).unwrap_or_else(|e| panic!("{e:#?}"));
    let net = built.network(Domain::Power);
    let pnet = PowerNet::new(net, specs_from_built(&built, &lib).unwrap()).unwrap();
    let kept: Vec<u32> =
        ["s2_thrust", "s2_engine", "s2_tank", "adapter", "payload"].iter().map(|p| built.part(p).unwrap()).collect();
    let whole = pnet.initial(0.0);
    let mut piece = pnet.carry(&whole, &kept);
    pnet.advance(&mut piece, 1.0, &DARK).unwrap();
    for k in 0..pnet.loads() {
        let part = pnet.part_of(pnet.load_element(k));
        assert_eq!(
            pnet.powered(&piece, k),
            kept.contains(&part),
            "{}",
            net.elements[pnet.load_element(k) as usize].name
        );
    }
    // Merged back: the whole's switches from the pieces.
    let rest: Vec<u32> = (0..built.parts.len() as u32).filter(|p| !kept.contains(p)).collect();
    let other = pnet.carry(&whole, &rest);
    let merged = pnet.merge(&[&piece, &other]);
    assert!(merged.on.iter().all(|&o| o));
}
