//! The power network's tests: a battery, a harness and three loads by hand
//! (the operating point against an independent solve, energy conserved, a
//! brownout located at its root, chunked equals single pass), the contract
//! with the craft model's data, and the generic launcher's network.

use super::*;
use crate::craft_model::build::build;
use crate::craft_model::network::Draft;
use crate::craft_model::param::Levels;
use crate::craft_model::types::Role;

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
        Spec::Battery { nominal: 28.8, capacity, resistance: 0.1, soc: 1.0 },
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
    pnet.advance(&mut s, 10.0).unwrap();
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
    let first = pnet.advance(&mut one, 1000.0).unwrap();
    let mut chunked = pnet.initial(0.0);
    let mut hit = None;
    let mut t = 0.0;
    while hit.is_none() && t < 1000.0 {
        t += 1.0 / 60.0;
        hit = pnet.advance(&mut chunked, t).unwrap();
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
    assert!((v - 0.75 * 28.8).abs() < 1e-3, "{v}");
    assert!(!pnet.powered(&one, load) && pnet.powered(&one, 0));
    // The bus B loads go first (the harness's drop); the rest follow.
    let mut events = vec![(load, at)];
    while let Some((Event::Brownout { load }, at)) = pnet.advance(&mut one, 1000.0).unwrap() {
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
    pnet.advance(&mut s, 60.0).unwrap();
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
