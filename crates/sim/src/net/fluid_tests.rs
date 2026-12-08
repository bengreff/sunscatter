//! The fluid network's tests: a blowdown on the craft model's `small`
//! fixture (conservation, the same bits twice, chunked equals single pass),
//! the contract with the craft model's data, and a generic pressure-fed stage
//! burning from tank to thrust.

use super::engine::{Cea, CeaDesign};
use super::fluid::*;
use crate::craft_model::build::{build, Built};
use crate::craft_model::load::Library;
use crate::craft_model::network::{Draft, Network, Owner};
use crate::craft_model::param::Levels;
use crate::craft_model::small;
use crate::craft_model::types::{Domain, Role};
use crate::props::combustion::Model;
use crate::props::{fnv_f64, Props};

fn state_hash(s: &FluidState) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for x in s.x.iter().chain([s.t, s.vented].iter()) {
        fnv_f64(&mut h, *x);
    }
    for g in &s.guess {
        for x in [g.p, g.t_liquid, g.t_gas] {
            fnv_f64(&mut h, x);
        }
    }
    for b in &s.burned {
        fnv_f64(&mut h, b[0]);
        fnv_f64(&mut h, b[1]);
    }
    h
}

/// The fixture built, its fluid network and its initial state: LOX at 90 K
/// and RP-1 at 290 K at the craft file's fills, helium ullages at 0.5 MPa
/// (test values), both valves open, the engine lit.
fn fixture() -> (Built, FluidNet, FluidState) {
    let lib = small::library();
    let built = build(&small::rocket(), &lib, &Levels::Sandbox).unwrap_or_else(|e| panic!("{e:#?}"));
    let props = Props::standard();
    let specs = specs_from_built(&built, &lib, props).unwrap();
    let net = built.network(Domain::Fluids);
    let fnet = FluidNet::new(net, specs, props).unwrap();
    let tank = &built.parts[built.part("tank").unwrap() as usize];
    let fill = |name: &str, fluid: &str, t: f64| {
        let v = tank.shape.volumes[name];
        let frac = tank.values[&format!("{name}_fill")].num().unwrap();
        let rho = props.fluid(fluid).unwrap().liquid(t, 5e5).rho;
        Fill { liquid: frac * v * rho, t_liquid: t, p: 5e5, t_gas: t, gas: "helium".into() }
    };
    let (lo, up) = (fnet.volume(net, "tank/lower").unwrap(), fnet.volume(net, "tank/upper").unwrap());
    let mut fills = vec![None, None];
    fills[lo] = Some(fill("lower", "oxygen", 90.0));
    fills[up] = Some(fill("upper", "rp-1", 290.0));
    let mut s = fnet.initial(0.0, &fills).unwrap();
    for v in ["engine:ox_valve/valve", "engine:fuel_valve/valve"] {
        let l = fnet.link(net, v).unwrap();
        s.position[l] = 1.0;
    }
    let c = fnet.chamber(net, "engine/chamber").unwrap();
    fnet.ignite(&mut s, c);
    (built, fnet, s)
}

const ENV: Env = Env { accel: 10.0, p_ambient: 0.0 };

/// A blowdown of the fixture's tank through its valves into its lit engine:
/// helium is conserved to round-off (it never leaves the tanks), the
/// propellant the tanks lose is what the engine burned, and it burns.
#[test]
fn blowdown_on_the_small_fixture() {
    let (built, fnet, mut s) = fixture();
    let net = built.network(Domain::Fluids);
    let he0 = fnet.gas_total(&s, "helium");
    let (m0, _) = fnet.totals(&s);
    let (lo, up) = (fnet.volume(net, "tank/lower").unwrap(), fnet.volume(net, "tank/upper").unwrap());
    let p0 = fnet.contents(&s, lo).2;
    fnet.advance(&mut s, 4.0, ENV, &[]).unwrap();
    let he1 = fnet.gas_total(&s, "helium");
    let (m1, _) = fnet.totals(&s);
    let burned = s.burned[0][0] + s.burned[0][1];
    let (pc, out) = fnet.engines(&s, ENV)[0];
    let (lox, _, p_lox, t_lox, t_ull) = fnet.contents(&s, lo);
    let (rp1, _, p_rp1, ..) = fnet.contents(&s, up);
    println!(
        "fixture blowdown, 4 s: {} steps, {:.2} Newton iterations a step; Pc {:.3} MPa, thrust {:.1} kN, Isp {:.1} s; \
         LOX {lox:.1} kg at {t_lox:.2} K, ullage {:.4} MPa at {t_ull:.1} K; RP-1 {rp1:.1} kg, ullage {:.4} MPa; \
         helium drift {:.1e}; propellant: tanks lost {:.4} kg, engine burned {burned:.4} kg",
        s.steps,
        s.iterations as f64 / s.steps as f64,
        pc / 1e6,
        out.thrust / 1e3,
        out.isp,
        p_lox / 1e6,
        p_rp1 / 1e6,
        (he1 - he0) / he0,
        m0 - m1
    );
    assert_eq!(s.steps, 200);
    assert!(((he1 - he0) / he0).abs() < 1e-14, "helium {he0} → {he1}");
    assert!(((m0 - m1) - burned).abs() < 1e-9 * m0, "lost {} burned {burned}", m0 - m1);
    assert!(pc > 1e5 && out.thrust > 0.0 && p_lox < p0, "{pc} {}", out.thrust);
}

/// The same run twice gives the same bits; frame-sized chunks of the same
/// span give the same bits as one call (rule 4).
#[test]
fn same_bits_twice_and_chunked_equals_single() {
    let run = |chunks: &[f64]| {
        let (_, fnet, mut s) = fixture();
        for &t in chunks {
            fnet.advance(&mut s, t, ENV, &[]).unwrap();
        }
        state_hash(&s)
    };
    let one = run(&[1.0]);
    assert_eq!(one, run(&[1.0]));
    assert_eq!(one, run(&[0.0167, 0.0334, 0.25, 0.2501, 0.61, 0.99999, 1.0]));
}

/// The contract with the craft model's data (PARTS writes it): every fluid
/// element model in the fixture and in `data/craft_model/` is one the solver
/// knows, or one reserved for a solver still to come (listed here, so a new
/// name is a conversation, not a silent gap).
#[test]
fn every_fluid_model_is_known() {
    const RESERVED: &[&str] = &["pump", "turbine", "gas_generator", "check_valve", "injector", "jacket"];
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
            if e.domain == Domain::Fluids
                && !MODELS.contains(&e.model.as_str())
                && !RESERVED.contains(&e.model.as_str())
            {
                unknown.push(format!("{where_}: {owner}/{}: `{}`", e.name, e.model));
            }
        }
    }
    assert!(unknown.is_empty(), "fluid models the solvers do not know: {unknown:#?}");
}

/// A generic pressure-fed stage drafted by hand (test values, E; not any real
/// vehicle's numbers): a helium bottle through a regulator and two orifices
/// into the LOX and RP-1 ullages; each tank through a line and a valve into
/// the engine. LOX 2,700 kg and RP-1 1,150 kg.
fn stage() -> (Network, FluidNet, FluidState, [usize; 2]) {
    stage_with(2700.0, 1150.0)
}

/// The same stage with the given LOX and RP-1 loads (kg).
fn stage_with(lox_kg: f64, rp1_kg: f64) -> (Network, FluidNet, FluidState, [usize; 2]) {
    let props = Props::standard();
    let mut d = Draft::new(Domain::Fluids);
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let p = Owner::Part(0);
    let c = |i| Owner::Component { part: 0, index: i };
    let bottle = d.add("stage/bottle".into(), p, "volume", Role::Node, &s(&["outlet"]));
    let reg = d.add("stage:reg/regulator".into(), c(0), "regulator", Role::Link, &s(&["in", "out"]));
    let o1 = d.add("stage:o1/orifice".into(), c(1), "orifice", Role::Link, &s(&["in", "out"]));
    let o2 = d.add("stage:o2/orifice".into(), c(2), "orifice", Role::Link, &s(&["in", "out"]));
    let lox = d.add("stage/lox".into(), p, "volume", Role::Node, &s(&["outlet", "pressurant"]));
    let rp1 = d.add("stage/rp1".into(), p, "volume", Role::Node, &s(&["outlet", "pressurant"]));
    let lline = d.add("stage:lox_line/line".into(), c(3), "line", Role::Link, &s(&["a", "b"]));
    let fline = d.add("stage:rp1_line/line".into(), c(4), "line", Role::Link, &s(&["a", "b"]));
    let lval = d.add("engine:lox_valve/valve".into(), c(5), "valve", Role::Link, &s(&["in", "out"]));
    let fval = d.add("engine:rp1_valve/valve".into(), c(6), "valve", Role::Link, &s(&["in", "out"]));
    let ch = d.add("engine/chamber".into(), Owner::Part(1), "chamber", Role::Node, &s(&["ox_in", "fuel_in"]));
    let t = |d: &Draft, e, n| d.terminal(e, n).unwrap();
    for (a, b) in [
        (t(&d, bottle, "outlet"), t(&d, reg, "in")),
        (t(&d, reg, "out"), t(&d, o1, "in")),
        (t(&d, reg, "out"), t(&d, o2, "in")),
        (t(&d, o1, "out"), t(&d, lox, "pressurant")),
        (t(&d, o2, "out"), t(&d, rp1, "pressurant")),
        (t(&d, lox, "outlet"), t(&d, lline, "a")),
        (t(&d, rp1, "outlet"), t(&d, fline, "a")),
        (t(&d, lline, "b"), t(&d, lval, "in")),
        (t(&d, fline, "b"), t(&d, fval, "in")),
        (t(&d, lval, "out"), t(&d, ch, "ox_in")),
        (t(&d, fval, "out"), t(&d, ch, "fuel_in")),
    ] {
        d.join(a, b);
    }
    let net = d.finish();
    let table = props.combustion("oxygen", "rp-1").unwrap().clone();
    let cea = Cea::new(
        CeaDesign {
            throat_radius: 0.075,
            exit_radius: 0.075 * 50f64.sqrt(),
            nozzle_length: 1.0,
            eta_cstar: 0.93,
            model: Model::Equilibrium,
            start: vec![(0.0, 0.5), (0.1, 1.0)],
        },
        table,
    );
    let (cda_ox, cda_fuel) = size_injector(&cea, 9.5, 2.3, props);
    let area = 0.25 * crate::math::PI * 1.6 * 1.6;
    let specs = vec![
        Spec::Volume { volume: 0.25, liquid: None, area: 0.0 },
        Spec::Regulator { set: 1.25e6, band: 2e4, cda: 6e-5 },
        Spec::Orifice { cda: 2e-3 },
        Spec::Orifice { cda: 2e-3 },
        Spec::Volume { volume: 2.5, liquid: Some("oxygen".into()), area },
        Spec::Volume { volume: 1.5, liquid: Some("rp-1".into()), area },
        Spec::Line { length: 3.0, diameter: 0.07, dz: 2.0, open: [false; 2] },
        Spec::Line { length: 5.0, diameter: 0.05, dz: 4.0, open: [false; 2] },
        Spec::Valve { diameter: 0.07, cd: CD_VALVE, stroke: 0.3 },
        Spec::Valve { diameter: 0.05, cd: CD_VALVE, stroke: 0.3 },
        Spec::Chamber { model: Box::new(cea), cda_ox, cda_fuel, design: None },
    ];
    let fnet = FluidNet::new(&net, specs, props).unwrap();
    let fills = vec![
        Some(Fill { liquid: 0.0, t_liquid: 290.0, p: 30e6, t_gas: 290.0, gas: "helium".into() }),
        Some(Fill { liquid: lox_kg, t_liquid: 90.0, p: 1.2e6, t_gas: 90.0, gas: "helium".into() }),
        Some(Fill { liquid: rp1_kg, t_liquid: 290.0, p: 1.2e6, t_gas: 290.0, gas: "helium".into() }),
    ];
    let mut st = fnet.initial(0.0, &fills).unwrap();
    for v in ["engine:lox_valve/valve", "engine:rp1_valve/valve"] {
        let l = fnet.link(&net, v).unwrap();
        st.position[l] = 1.0;
    }
    let c = fnet.chamber(&net, "engine/chamber").unwrap();
    fnet.ignite(&mut st, c);
    let tanks = [fnet.volume(&net, "stage/lox").unwrap(), fnet.volume(&net, "stage/rp1").unwrap()];
    (net, fnet, st, tanks)
}

/// The pressure-fed stage burns from tank to thrust for 20 s: helium moves
/// from the bottle to the ullages with its mass conserved to round-off; the
/// regulator holds the ullages near its set point; the engine's flow is what
/// the tanks lose.
#[test]
fn pressure_fed_stage_burns() {
    let (_, fnet, mut s, tanks) = stage();
    let he0 = fnet.gas_total(&s, "helium");
    let (m0, _) = fnet.totals(&s);
    fnet.advance(&mut s, 20.0, ENV, &[]).unwrap();
    let (m1, _) = fnet.totals(&s);
    let he1 = fnet.gas_total(&s, "helium");
    let (pc, out) = fnet.engines(&s, ENV)[0];
    let burned = s.burned[0][0] + s.burned[0][1];
    let (_, _, p_lox, ..) = fnet.contents(&s, tanks[0]);
    let (_, _, p_bottle, _, t_bottle) = fnet.contents(&s, 0);
    println!(
        "pressure-fed stage, 20 s: {:.2} Newton iterations a step; Pc {:.3} MPa, thrust {:.2} kN, Isp {:.1} s, O/F {:.3}; \
         LOX ullage {:.4} MPa; bottle {:.2} MPa at {t_bottle:.1} K; helium drift {:.1e}; tanks lost {:.3} kg, burned {burned:.3} kg",
        s.iterations as f64 / s.steps as f64,
        pc / 1e6,
        out.thrust / 1e3,
        out.isp,
        s.burned[0][0] / s.burned[0][1],
        p_lox / 1e6,
        p_bottle / 1e6,
        (he1 - he0) / he0,
        m0 - m1
    );
    assert!(((he1 - he0) / he0).abs() < 1e-14);
    assert!(((m0 - m1) - burned).abs() < 1e-9 * m0);
    assert!(p_lox > 1.0e6 && p_lox < 1.3e6, "{p_lox}");
    // The cross-machine check of a network scenario (network-solvers.md 1.3,
    // rule 8): CI runs it on macOS and Windows; backhouse ran the earlier
    // hash on Linux (this one, after the injector sizing at LOX's boiling
    // point and the valve strokes, not yet).
    let h = state_hash(&s);
    println!("pressure-fed stage hash {h:016x}");
    assert_eq!(format!("{h:016x}"), "3b8dbf7acb8c5188");
    assert!(out.isp > 300.0 && out.isp < 350.0 && pc > 0.5e6, "{} {pc}", out.isp);
}

/// A short load of the same stage burned to depletion, routinely: the
/// LOX-low event is located inside a step, one call and frame-sized chunks
/// meet it at the same epoch with the same bits (rule 4), mass is conserved,
/// and closing the valves and putting the chamber out stops the flow.
#[test]
fn a_short_stage_burns_to_depletion() {
    let watch = |t: &[usize; 2]| [(t[0], 20.0), (t[1], 10.0)];
    let (net, fnet, mut one, tanks) = stage_with(200.0, 90.0);
    let (m0, _) = fnet.totals(&one);
    let he0 = fnet.gas_total(&one, "helium");
    let hit = fnet.advance(&mut one, 100.0, ENV, &watch(&tanks)).unwrap();
    let (_, _, mut chunked, _) = stage_with(200.0, 90.0);
    let mut hit2 = None;
    let mut t = 0.0;
    while hit2.is_none() && t < 100.0 {
        t += 1.0 / 60.0;
        hit2 = fnet.advance(&mut chunked, t, ENV, &watch(&tanks)).unwrap();
    }
    let (Some((event, at)), Some((event2, at2))) = (hit, hit2) else { panic!("no depletion: {hit:?} {hit2:?}") };
    assert_eq!((event, at, state_hash(&one)), (event2, at2, state_hash(&chunked)));
    assert_eq!(event, Event::LiquidLow { volume: tanks[0] });
    let (lox, ..) = fnet.contents(&one, tanks[0]);
    let (m1, _) = fnet.totals(&one);
    let burned = one.burned[0][0] + one.burned[0][1];
    let he1 = fnet.gas_total(&one, "helium");
    println!(
        "short stage: LOX low at {at:.6} s after {} steps ({:.2} iterations a step), LOX {lox:.6} kg; lost {:.4} kg, \
         burned {burned:.4} kg; helium drift {:.1e}",
        one.steps,
        one.iterations as f64 / one.steps as f64,
        m0 - m1,
        (he1 - he0) / he0
    );
    assert!((lox - 20.0).abs() < 1e-6, "{lox}");
    assert!(((m0 - m1) - burned).abs() < 1e-9 * m0 && ((he1 - he0) / he0).abs() < 1e-14);
    // Shutdown at the event: the valves commanded shut stroke closed in
    // 0.3 s while the chamber burns the tail-off; then it is put out and the
    // flows stop.
    for v in ["engine:lox_valve/valve", "engine:rp1_valve/valve"] {
        one.position[fnet.link(&net, v).unwrap()] = 0.0;
    }
    let burned = one.burned[0];
    fnet.advance(&mut one, at + 0.3, ENV, &[]).unwrap();
    fnet.extinguish(&mut one, 0);
    fnet.advance(&mut one, at + 1.0, ENV, &[]).unwrap();
    let flows = fnet.link_flows(&one, ENV);
    let tail = one.burned[0][0] + one.burned[0][1] - burned[0] - burned[1];
    println!("shutdown: a tail-off of {tail:.3} kg; flows after {flows:?}");
    assert!(tail > 0.5 && tail < 5.0 && fnet.engines(&one, ENV)[0].1.thrust == 0.0, "{tail}");
    assert!(flows[5].abs() < 1e-9 && flows[6].abs() < 1e-9, "{flows:?}");
}

/// The full stage burned to depletion (network-solvers.md 17.4: this stalled
/// at 34.24 s until a trace species' partial pressure went to zero with its
/// density). Long (85 s in a debug build): run with
/// `cargo test -p sim -- --ignored stage_burns_to_depletion`. With
/// `NET_CSV=<path>` it writes the burn's time series there every 0.5 s (t,
/// Pc, thrust, Isp, O/F, each tank's ullage pressure and liquid mass, the
/// bottle's pressure and temperature, Newton iterations a step).
#[test]
#[ignore]
fn stage_burns_to_depletion() {
    let (_, fnet, mut s, tanks) = stage();
    let (m0, _) = fnet.totals(&s);
    let he0 = fnet.gas_total(&s, "helium");
    let mut csv = String::from(
        "t_s,pc_mpa,thrust_kn,isp_s,of,lox_ullage_mpa,lox_kg,rp1_ullage_mpa,rp1_kg,bottle_mpa,bottle_k,newton_per_step\n",
    );
    let row = |s: &FluidState, its: f64, csv: &mut String| {
        let (pc, out) = fnet.engines(s, ENV)[0];
        let inj = fnet.injector_flows(s)[0];
        let (lox, _, p_lox, ..) = fnet.contents(s, tanks[0]);
        let (rp1, _, p_rp1, ..) = fnet.contents(s, tanks[1]);
        let (_, _, p_b, _, t_b) = fnet.contents(s, 0);
        csv.push_str(&format!(
            "{:.3},{:.5},{:.4},{:.2},{:.4},{:.5},{:.3},{:.5},{:.3},{:.4},{:.2},{its:.2}\n",
            s.t,
            pc / 1e6,
            out.thrust / 1e3,
            out.isp,
            inj[0] / inj[1].max(1e-12),
            p_lox / 1e6,
            lox,
            p_rp1 / 1e6,
            rp1,
            p_b / 1e6,
            t_b
        ));
    };
    row(&s, 0.0, &mut csv);
    let mut hit = None;
    let mut k = 0;
    while hit.is_none() && k < 2000 {
        k += 1;
        let (n0, i0) = (s.steps, s.iterations);
        hit = fnet.advance(&mut s, 0.5 * k as f64, ENV, &[(tanks[0], 20.0), (tanks[1], 10.0)]).unwrap_or_else(|e| {
            let (_, _, p_lox, ..) = fnet.contents(&s, tanks[0]);
            let (_, _, p_b, _, t_b) = fnet.contents(&s, 0);
            panic!("{e:?} after t {:.2} s: LOX ullage {p_lox:.0} Pa, bottle {p_b:.0} Pa at {t_b:.1} K", s.t)
        });
        let n = (s.steps - n0).max(1);
        row(&s, (s.iterations - i0) as f64 / n as f64, &mut csv);
    }
    if let Ok(path) = std::env::var("NET_CSV") {
        std::fs::write(&path, &csv).unwrap_or_else(|e| panic!("{path}: {e}"));
    }
    let (m1, _) = fnet.totals(&s);
    let he1 = fnet.gas_total(&s, "helium");
    let (pc, out) = fnet.engines(&s, ENV)[0];
    let (lox, ..) = fnet.contents(&s, tanks[0]);
    let (_, _, p_b, _, t_b) = fnet.contents(&s, 0);
    let (_, _, p_rp1, ..) = fnet.contents(&s, tanks[1]);
    println!(
        "depletion: {hit:?} after {} steps ({:.2} Newton iterations a step); LOX {lox:.3} kg; Pc {:.3} MPa, thrust {:.2} kN; \
         RP-1 ullage {:.3} MPa, bottle {:.2} MPa at {t_b:.1} K; helium drift {:.1e}; propellant lost {:.2} kg, burned {:.2} kg; \
         hash {:016x}",
        s.steps,
        s.iterations as f64 / s.steps as f64,
        pc / 1e6,
        out.thrust / 1e3,
        p_rp1 / 1e6,
        p_b / 1e6,
        (he1 - he0) / he0,
        m0 - m1,
        s.burned[0][0] + s.burned[0][1],
        state_hash(&s)
    );
    assert_eq!(hit.map(|h| h.0), Some(Event::LiquidLow { volume: tanks[1] }));
    assert!(((he1 - he0) / he0).abs() < 1e-13);
    assert!(((m0 - m1) - (s.burned[0][0] + s.burned[0][1])).abs() < 1e-9 * m0);
}

/// The elements `keep` of `net` as a network of their own (an island).
fn island_of(net: &Network, keep: &[usize]) -> Network {
    let mut d = Draft::new(Domain::Fluids);
    let mut at = vec![None; net.elements.len()];
    for &k in keep {
        let e = &net.elements[k];
        let names: Vec<String> = e.terminals.iter().map(|t| t.0.clone()).collect();
        at[k] = Some(d.add(e.name.clone(), e.owner, &e.model, e.role, &names));
    }
    for n in &net.nets {
        let flat: Vec<usize> = (n.terminals.iter())
            .filter_map(|&(e, t)| {
                at[e as usize].map(|k| d.terminal(k, &net.elements[e as usize].terminals[t as usize].0))
            })
            .flatten()
            .collect();
        for w in flat.windows(2) {
            d.join(w[0], w[1]);
        }
    }
    d.finish()
}

/// The generic launcher's fluid network and the specs of the island holding
/// part `part`'s elements.
fn launcher_island(part: &str) -> (Built, Network, FluidNet) {
    craft_island("small-launcher", |e| e.owner == Owner::Part(e_part(e)) && e.name.starts_with(&format!("{part}/")))
}

fn e_part(e: &crate::craft_model::network::Element) -> u32 {
    match e.owner {
        Owner::Part(p) | Owner::Component { part: p, .. } => p,
        Owner::Joint(_) => u32::MAX,
    }
}

/// A catalogue craft's fluid network and the specs of the island holding
/// the first element `pick` chooses.
fn craft_island(
    craft: &str,
    pick: impl Fn(&crate::craft_model::network::Element) -> bool,
) -> (Built, Network, FluidNet) {
    use crate::craft_model::catalogue;
    let lib = catalogue::library();
    let built = build(&catalogue::craft(craft), &lib, &Levels::Sandbox).unwrap_or_else(|e| panic!("{e:#?}"));
    let props = Props::standard();
    let net = built.network(Domain::Fluids);
    let mut specs: Vec<Option<Spec>> = specs_from_built(&built, &lib, props).unwrap().into_iter().map(Some).collect();
    let islands = net.islands();
    let home = (net.elements.iter())
        .find(|e| pick(e) && !e.terminals.is_empty())
        .map(|e| islands[e.terminals[0].1 as usize])
        .unwrap();
    let keep: Vec<usize> = (0..net.elements.len())
        .filter(|&k| net.elements[k].terminals.first().is_some_and(|t| islands[t.1 as usize] == home))
        .collect();
    let sub = island_of(net, &keep);
    let own = keep.iter().map(|&k| specs[k].take().unwrap()).collect();
    let fnet = FluidNet::new(&sub, own, props).unwrap_or_else(|e| panic!("{e}"));
    (built, sub, fnet)
}

/// A build's loading for a test (E): each compartment filled to its
/// `<compartment>_fill` with its liquid at its storage temperature under
/// `ullage` Pa of helium; each bottle at its rated pressure at 290 K.
fn loading(built: &Built, net: &Network, fnet: &FluidNet, ullage: f64) -> Vec<Option<Fill>> {
    let props = Props::standard();
    let mut fills = Vec::new();
    for e in &net.elements {
        let Some(v) = fnet.volume(net, &e.name) else { continue };
        let local = e.name.rsplit('/').next().unwrap();
        let fill = match e.owner {
            Owner::Part(p) => {
                let bp = &built.parts[p as usize];
                let text = |k: &str| match bp.value(k) {
                    Some(crate::craft_model::param::Value::Text(t)) => crate::props::table_name(t),
                    _ => None,
                };
                let f = props.fluid(text(&format!("{local}_fluid")).unwrap()).unwrap();
                let t = storage_t(f);
                let frac = bp.value(&format!("{local}_fill")).and_then(|x| x.num()).unwrap_or(0.0);
                let kg = frac * bp.shape.volumes[local] * f.liquid(t, ullage).rho;
                Fill { liquid: kg, t_liquid: t, p: ullage, t_gas: t, gas: "helium".into() }
            }
            Owner::Component { part, index } => {
                let c = &built.parts[part as usize].components[index as usize];
                let p = c.values.get("pressure").and_then(|x| x.num()).unwrap();
                Fill { liquid: 0.0, t_liquid: 290.0, p, t_gas: 290.0, gas: "helium".into() }
            }
            Owner::Joint(_) => unreachable!(),
        };
        if fills.len() <= v {
            fills.resize(v + 1, None);
        }
        fills[v] = Some(fill);
    }
    fills
}

/// Starts every engine on `parts` (E: a stand-in sequence until the engine
/// controller's): its valves commanded open (they stroke at their actuators'
/// rates) and its turbopump's shaft spun to its design speed (a start
/// cartridge's work, not modelled) now; its chamber and gas generator lit
/// 0.1 s later, once propellant flows.
fn start(built: &Built, net: &Network, fnet: &FluidNet, s: &mut FluidState, parts: &[&str], env: Env) {
    let ids: Vec<u32> = parts.iter().map(|p| built.part(p).unwrap()).collect();
    let mine = |o: Owner| match o {
        Owner::Part(p) | Owner::Component { part: p, .. } => ids.contains(&p),
        Owner::Joint(_) => false,
    };
    for e in net.elements.iter().filter(|e| mine(e.owner)) {
        if e.model == "valve" {
            s.position[fnet.link(net, &e.name).unwrap()] = 1.0;
        }
        if e.model == "turbine" {
            let k = fnet.shaft(net, &e.name).unwrap();
            fnet.spin(s, k, fnet.shaft_speed(s, k).1);
        }
    }
    fnet.advance(s, s.t + 0.1, env, &[]).unwrap_or_else(|e| panic!("{e:?} at {} s, before ignition", s.t));
    for e in net.elements.iter().filter(|e| mine(e.owner)) {
        if let Some(c) = fnet.chamber(net, &e.name) {
            fnet.ignite(s, c);
        }
    }
}

/// PARTS's generic two-stage launcher (`data/craft_model/craft/small-launcher.ron`)
/// becomes one fluid network: every element read from the catalogue's
/// parameters and derived values, every hub with a pressure; its six
/// turbopumps are six shafts, its six gas generators drive their turbines.
#[test]
fn the_generic_launcher_assembles() {
    use crate::craft_model::catalogue;
    let lib = catalogue::library();
    let built = build(&catalogue::craft("small-launcher"), &lib, &Levels::Sandbox).unwrap_or_else(|e| panic!("{e:#?}"));
    let props = Props::standard();
    let specs = specs_from_built(&built, &lib, props).unwrap_or_else(|e| panic!("{e}"));
    let net = built.network(Domain::Fluids);
    let fnet = FluidNet::new(net, specs, props).unwrap_or_else(|e| panic!("{e}"));
    let count = |m: &str| net.elements.iter().filter(|e| e.model == m).count();
    let ggs = (0..12).filter(|&c| c < count("chamber") + count("gas_generator") && fnet.is_gas_generator(c)).count();
    println!(
        "generic launcher: {} fluid elements, {} unknowns; {} pumps, {} turbines, {ggs} gas generators, {} islands",
        net.elements.len(),
        fnet.unknowns(),
        count("pump"),
        count("turbine"),
        net.islands().iter().max().map_or(0, |m| m + 1),
    );
    assert_eq!((count("pump"), count("turbine"), ggs), (12, 6, 6));
}

/// The launcher's first stage burns: its tank, two helium bottles through
/// their regulators, the manifolds, and five gas-generator engines, each
/// started with its shaft at its design speed. Its engines settle at a
/// balance of turbine and pumps; the mass the tanks lose is what the
/// chambers and gas generators burned.
#[test]
fn the_launchers_first_stage_burns() {
    let (built, net, fnet) = launcher_island("s1_tank");
    let fills = loading(&built, &net, &fnet, 3.0e5);
    let mut s = fnet.initial(0.0, &fills).unwrap();
    let engines: Vec<String> = (0..5).map(|k| format!("s1_engine_{k}")).collect();
    let names: Vec<&str> = engines.iter().map(String::as_str).collect();
    let env = Env { accel: 15.0, p_ambient: 101_325.0 };
    let (m0, _) = fnet.totals(&s);
    let he0 = fnet.gas_total(&s, "helium");
    start(&built, &net, &fnet, &mut s, &names, env);
    fnet.advance(&mut s, 2.0, env, &[]).unwrap_or_else(|e| panic!("{e:?} at {} s", s.t));
    let (m1, _) = fnet.totals(&s);
    let burned: f64 = s.burned.iter().map(|b| b[0] + b[1]).sum();
    let outs = fnet.engines(&s, env);
    let mut thrust = 0.0;
    for (c, (pc, o)) in outs.iter().enumerate() {
        let what = net.elements[fnet.chamber_element(c) as usize].name.clone();
        let inj = fnet.injector_flows(&s)[c];
        println!(
            "{what}: Pc {:.3} MPa, thrust {:.2} kN, Isp {:.1} s, flow {:.3} kg/s at O/F {:.3}",
            pc / 1e6,
            o.thrust / 1e3,
            o.isp,
            inj[0] + inj[1],
            inj[0] / inj[1]
        );
        thrust += o.thrust;
    }
    for e in net.elements.iter().filter(|e| e.model == "turbine") {
        let (w, wd) = fnet.shaft_speed(&s, fnet.shaft(&net, &e.name).unwrap());
        println!("{}: {w:.1} rad/s (design {wd:.1})", e.name);
    }
    println!(
        "first stage, 2 s: thrust {:.1} kN at sea level, {:.2} Newton iterations a step; lost {:.4} kg, burned {burned:.4} kg; \
         helium drift {:.1e}",
        thrust / 1e3,
        s.iterations as f64 / s.steps as f64,
        m0 - m1,
        (fnet.gas_total(&s, "helium") - he0) / he0
    );
    assert!(((m0 - m1) - burned).abs() < 1e-9 * m0);
    assert!(thrust > 5.0 * 60e3 && thrust < 5.0 * 130e3, "{thrust}");
}

/// A pressure-fed upper stage from the catalogue, as a player would make it
/// from the generic launcher (test designs, E): the upper stage's engine
/// swapped for the pressure-fed `engine-30kN-pf` (1 MPa, ablative), its tank
/// redesigned for 1.8 MPa with its two regulators set at 1.3 MPa (the feed
/// check needs Pc·1.2 under the tank's design pressure), two 120 L bottles.
/// It assembles, starts and burns for 10 s in vacuum.
#[test]
fn a_pressure_fed_upper_stage_from_the_catalogue_burns() {
    use crate::craft_model::catalogue;
    use crate::craft_model::design::Pick;
    use crate::craft_model::param::Value;
    let mut lib = catalogue::library();
    let mut tank = lib.designs["tank-1.6m-cb-2m"].clone();
    tank.id = "tank-1.6m-cb-2m-pf".into();
    tank.geometry.insert("design_pressure".into(), Value::Num(1.8e6));
    let fills = &mut tank.production.fills;
    for f in fills.get_mut("regulators").unwrap() {
        if let Pick::Sized { params, .. } = &mut f.pick {
            params.insert("set_pressure".into(), Value::Num(1.3e6));
            params.insert("cda".into(), Value::Num(6.0e-5));
        }
    }
    let bottles = fills.get_mut("pressurant").unwrap();
    bottles[0].pick = Pick::Design("he-bottle-0.12".into());
    lib.designs.insert(tank.id.clone(), tank);
    let mut craft = catalogue::craft("small-launcher");
    for p in craft.parts.iter_mut() {
        match p.id.as_str() {
            "s2_engine" => p.design = "engine-30kN-pf".into(),
            "s2_tank" => p.design = "tank-1.6m-cb-2m-pf".into(),
            _ => {}
        }
    }
    let built = build(&craft, &lib, &Levels::Sandbox).unwrap_or_else(|e| panic!("{e:#?}"));
    let props = Props::standard();
    let net = built.network(Domain::Fluids);
    let mut specs: Vec<Option<Spec>> = specs_from_built(&built, &lib, props).unwrap().into_iter().map(Some).collect();
    let islands = net.islands();
    let s2 = built.part("s2_tank").unwrap();
    let home = (net.elements.iter())
        .find(|e| e.owner == Owner::Part(s2) && !e.terminals.is_empty())
        .map(|e| islands[e.terminals[0].1 as usize])
        .unwrap();
    let keep: Vec<usize> = (0..net.elements.len())
        .filter(|&k| net.elements[k].terminals.first().is_some_and(|t| islands[t.1 as usize] == home))
        .collect();
    let sub = island_of(net, &keep);
    let fnet = FluidNet::new(&sub, keep.iter().map(|&k| specs[k].take().unwrap()).collect(), props)
        .unwrap_or_else(|e| panic!("{e}"));
    let fills = loading(&built, &sub, &fnet, 1.3e6);
    let mut s = fnet.initial(0.0, &fills).unwrap();
    let env = Env { accel: 8.0, p_ambient: 0.0 };
    let (m0, _) = fnet.totals(&s);
    let he0 = fnet.gas_total(&s, "helium");
    start(&built, &sub, &fnet, &mut s, &["s2_engine"], env);
    fnet.advance(&mut s, 10.0, env, &[]).unwrap_or_else(|e| panic!("{e:?} at {} s", s.t));
    let (pc, out) = fnet.engines(&s, env)[0];
    let inj = fnet.injector_flows(&s)[0];
    let (m1, _) = fnet.totals(&s);
    let burned = s.burned[0][0] + s.burned[0][1];
    println!(
        "pressure-fed upper stage, 10 s: {} unknowns, {:.2} iterations a step; Pc {:.3} MPa, {:.2} kN, Isp {:.1} s, \
         {:.3} kg/s at O/F {:.3}; lost {:.4} kg, burned {burned:.4} kg; helium drift {:.1e}",
        fnet.unknowns(),
        s.iterations as f64 / s.steps as f64,
        pc / 1e6,
        out.thrust / 1e3,
        out.isp,
        inj[0] + inj[1],
        inj[0] / inj[1],
        m0 - m1,
        (fnet.gas_total(&s, "helium") - he0) / he0
    );
    assert!(((m0 - m1) - burned).abs() < 1e-9 * m0);
    assert!(pc > 0.7e6 && pc < 1.1e6 && out.thrust > 20e3 && out.thrust < 40e3, "{pc} {}", out.thrust);
}

/// Each of the launcher's stages starts in vacuum and free fall (no
/// acceleration along its tanks, no ambient pressure): the start's valves
/// open with the shaft at speed, then the chambers light and run for 1 s.
/// Before NETWORKS-3 both failed: the upper stage's cold start took 14
/// Newton iterations (cap 12), and the first stage's ignition met a
/// singular column, the turbine's exhaust duct at 0 Pa (in vacuum) where a
/// gas's flow law has no slope.
#[test]
fn the_launchers_stages_start_in_vacuum_and_free_fall() {
    let env = Env { accel: 0.0, p_ambient: 0.0 };
    for (tank, engine, pc_min) in [("s2_tank", "s2_engine", 3.0e6), ("s1_tank", "s1_engine_0", 4.0e6)] {
        let (built, net, fnet) = launcher_island(tank);
        let fills = loading(&built, &net, &fnet, 3.0e5);
        let mut s = fnet.initial(0.0, &fills).unwrap();
        let (m0, _) = fnet.totals(&s);
        start(&built, &net, &fnet, &mut s, &[engine], env);
        let (steps, iters) = (s.steps, s.iterations);
        fnet.advance(&mut s, 1.0, env, &[]).unwrap_or_else(|e| panic!("{engine}: {e:?} at {} s", s.t));
        let c = fnet.chamber(&net, &format!("{engine}/chamber")).unwrap();
        let (pc, out) = fnet.engines(&s, env)[c];
        let burned: f64 = s.burned.iter().map(|b| b[0] + b[1]).sum();
        println!(
            "{engine} in vacuum and free fall: start {:.2} iterations a step, lit {:.2}; after 1 s Pc {:.3} MPa, \
             {:.2} kN, Isp {:.1} s",
            iters as f64 / steps as f64,
            (s.iterations - iters) as f64 / (s.steps - steps) as f64,
            pc / 1e6,
            out.thrust / 1e3,
            out.isp
        );
        assert!(pc > pc_min && out.thrust > 0.0, "{engine}: Pc {pc}");
        assert!(((m0 - fnet.totals(&s).0) - (burned + s.vented)).abs() < 1e-9 * m0);
    }
}

/// The thruster fixture's cold-gas system (`craft/upper-stage.ron`: a 20 L
/// nitrogen bottle at 30 MPa, a poppet isolation valve, a regulator at
/// 1 MPa, eight 10 N thrusters placed in the adapter's wall), its bottle at
/// 290 K.
fn rcs() -> (Built, Network, FluidNet, FluidState) {
    let (built, net, fnet) = craft_island("upper-stage", |e| e.name == "adapter:n2/bottle");
    let v = fnet.volume(&net, "adapter:n2/bottle").unwrap();
    let mut fills = vec![None; v + 1];
    fills[v] = Some(Fill { liquid: 0.0, t_liquid: 290.0, p: 3.0e7, t_gas: 290.0, gas: "nitrogen".into() });
    let s = fnet.initial(0.0, &fills).unwrap();
    (built, net, fnet, s)
}

/// Cold-gas thrusters as fluid elements: the isolation valve opens with
/// every thruster shut (the regulator locks up on a dead-ended manifold);
/// the four forward thrusters fire, each about its rated 10 N at the
/// regulated 1 MPa (choked, thrust from the gas state), along +Z at their
/// places, so no torque about the axis; a roll couple gives a torque about
/// the axis and no net force; a half duty halves the flow; the nitrogen the
/// bottle loses is what the thrusters vented; the same bits twice and
/// chunked.
#[test]
fn cold_gas_thrusters_push_at_their_places() {
    let (_, net, fnet, mut s) = rcs();
    let env = Env { accel: 0.0, p_ambient: 0.0 };
    let n2 = |s: &FluidState| fnet.gas_total(s, "nitrogen");
    let m0 = n2(&s);
    let link = |name: &str| fnet.link(&net, &format!("adapter:{name}")).unwrap();
    assert_eq!(fnet.thrusters().len(), 8);
    s.position[link("rcs_iso/valve")] = 1.0;
    fnet.advance(&mut s, 0.5, env, &[]).unwrap_or_else(|e| panic!("idle: {e:?}"));
    assert!(fnet.pushes(&s, env).iter().all(|p| p.thrust == 0.0 && p.mdot == 0.0));
    let forward: Vec<usize> = (1..=4).map(|k| link(&format!("rcs_{k}/thruster"))).collect();
    for &l in &forward {
        fnet.fire(&mut s, l, 1.0);
    }
    let mut chunked = s.clone();
    fnet.advance(&mut s, 2.5, env, &[]).unwrap_or_else(|e| panic!("firing: {e:?}"));
    for k in 1..=40 {
        fnet.advance(&mut chunked, 0.5 + k as f64 * 0.05, env, &[]).unwrap();
    }
    assert_eq!(state_hash(&s), state_hash(&chunked));
    let pushes = fnet.pushes(&s, env);
    let (mut force, mut torque) = (glam::DVec3::ZERO, glam::DVec3::ZERO);
    for p in pushes.iter().filter(|p| p.thrust > 0.0) {
        assert!(p.placed && forward.contains(&p.link));
        println!(
            "{}: {:.3} N at {:.4} kg/s (Isp {:.1} s) at {:?} along {:?}",
            net.elements[p.element as usize].name,
            p.thrust,
            p.mdot,
            p.thrust / (p.mdot * 9.80665),
            p.at,
            p.dir
        );
        force += p.dir * p.thrust;
        torque += p.at.cross(p.dir * p.thrust);
    }
    let one = pushes.iter().find(|p| p.link == forward[0]).unwrap();
    let isp = one.thrust / (one.mdot * 9.80665);
    println!(
        "four forward thrusters, 2 s: {:.3} N in all, torque about the axis {:.2e} N·m; bottle {:.2} MPa; \
         vented {:.5} kg, lost {:.5} kg",
        force.length(),
        torque.z,
        fnet.contents(&s, fnet.volume(&net, "adapter:n2/bottle").unwrap()).2 / 1e6,
        s.vented,
        m0 - n2(&s)
    );
    assert!(one.thrust > 9.0 && one.thrust < 10.5 && isp > 65.0 && isp < 75.0, "{} N, {isp} s", one.thrust);
    assert!((force.normalize().z - 1.0).abs() < 1e-9 && torque.z.abs() < 1e-9 * force.length());
    assert!(((m0 - n2(&s)) - s.vented).abs() < 1e-12 * m0);
    // A roll couple: no net force, a torque about the axis.
    for &l in &forward {
        fnet.fire(&mut s, l, 0.0);
    }
    for k in [5, 6] {
        fnet.fire(&mut s, link(&format!("rcs_{k}/thruster")), 1.0);
    }
    fnet.advance(&mut s, 3.0, env, &[]).unwrap();
    let (mut force, mut torque) = (glam::DVec3::ZERO, glam::DVec3::ZERO);
    for p in fnet.pushes(&s, env) {
        force += p.dir * p.thrust;
        torque += p.at.cross(p.dir * p.thrust);
    }
    println!("roll couple: force {force:?} N, torque {torque:?} N·m");
    assert!(force.length() < 1e-9 && torque.z.abs() > 10.0, "{force:?} {torque:?}");
    // A half duty: half the flow.
    let full = fnet.pushes(&s, env)[4].mdot;
    fnet.fire(&mut s, link("rcs_5/thruster"), 0.5);
    fnet.fire(&mut s, link("rcs_6/thruster"), 0.5);
    fnet.advance(&mut s, 3.5, env, &[]).unwrap();
    let half = fnet.pushes(&s, env)[4].mdot;
    assert!((half / full - 0.5).abs() < 0.02, "{half} / {full}");
}

/// A thruster fired behind its shut isolation valve gives nothing, and the
/// step solves (its manifold is cut off from the bottle: no flow, its
/// pressure held); the valve opening then feeds it.
#[test]
fn a_thruster_behind_a_shut_valve_gives_nothing() {
    let (_, net, fnet, mut s) = rcs();
    let env = Env { accel: 0.0, p_ambient: 0.0 };
    let l = fnet.link(&net, "adapter:rcs_1/thruster").unwrap();
    fnet.fire(&mut s, l, 1.0);
    fnet.advance(&mut s, 0.5, env, &[]).unwrap_or_else(|e| panic!("{e:?}"));
    let p = fnet.pushes(&s, env)[0];
    assert_eq!((p.thrust, p.mdot, s.vented), (0.0, 0.0, 0.0));
    s.position[fnet.link(&net, "adapter:rcs_iso/valve").unwrap()] = 1.0;
    fnet.advance(&mut s, 1.0, env, &[]).unwrap_or_else(|e| panic!("{e:?}"));
    let p = fnet.pushes(&s, env)[0];
    assert!(p.thrust > 9.5 && p.thrust < 10.5, "{p:?}");
}

/// The launcher's regenerative jackets at their design points (net::jacket,
/// network-solvers.md 17.11): each engine's drop, the heat its coolant
/// takes and its liner's hottest wall against the liner's destruction
/// temperature (a design finding, not asserted: the catalogue's channels
/// are the designer's).
#[test]
fn the_launchers_jackets() {
    use crate::craft_model::catalogue;
    let lib = catalogue::library();
    let built = build(&catalogue::craft("small-launcher"), &lib, &Levels::Sandbox).unwrap_or_else(|e| panic!("{e:#?}"));
    let net = built.network(Domain::Fluids);
    let specs = specs_from_built(&built, &lib, Props::standard()).unwrap();
    let mut seen = 0;
    for (e, s) in net.elements.iter().zip(&specs) {
        if let (Spec::Chamber { design: Some(d), .. }, "chamber") = (s, e.model.as_str()) {
            let Owner::Part(p) = e.owner else { continue };
            let liner =
                built.parts[p as usize].value("liner_material").and_then(|v| v.text()).unwrap_or("").to_string();
            let melt = crate::materials::materials().get(&liner).map(|m| m.destruction_k).unwrap_or(0.0);
            println!(
                "{}: Pc {:.1} MPa; jacket drop {:.3} MPa, heat {:.2} MW, hottest wall {:.0} K ({liner} destroyed at {melt:.0} K)",
                e.name,
                d.pc / 1e6,
                d.jacket / 1e6,
                d.jacket_heat / 1e6,
                d.jacket_wall
            );
            assert!(d.jacket > 0.0 && d.jacket_heat > 0.0 && d.jacket_wall > 500.0);
            seen += 1;
        }
    }
    assert_eq!(seen, 6);
}
