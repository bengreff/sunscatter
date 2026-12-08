//! Design checks across parts at build time: what one part's laws cannot
//! see alone (part-laws 7). Today: a pressure-fed engine against the tanks
//! that feed it.

use super::build::BuiltPart;
use super::network::{Network, Owner};
use super::param::Value;
use super::types::Role;
use std::collections::BTreeSet;

/// The tank compartments (and the fixture's volumes) whose terminals reach
/// `element`'s `terminal` through links only (lines, valves, joined ports),
/// never through a node or a pump (which raises the pressure).
pub fn feeding_tanks(net: &Network, element: u32, terminal: &str) -> Vec<u32> {
    let e = &net.elements[element as usize];
    let Some(start) = e.terminals.iter().find(|t| t.0 == terminal).map(|t| t.1) else {
        return Vec::new();
    };
    let (mut seen, mut queue, mut found) = (BTreeSet::from([start]), vec![start], BTreeSet::new());
    while let Some(n) = queue.pop() {
        for &(el, _) in &net.nets[n as usize].terminals {
            let x = &net.elements[el as usize];
            if el == element || x.model == "pump" {
                continue;
            }
            match x.role {
                Role::Node if x.model == "tank_compartment" || x.model == "volume" => {
                    found.insert(el);
                }
                Role::Node => {}
                Role::Link => queue.extend(x.terminals.iter().map(|t| t.1).filter(|&t| seen.insert(t))),
            }
        }
    }
    found.into_iter().collect()
}

/// Each pressure-fed engine against the tanks that feed it: a tank's design
/// pressure must cover the chamber pressure plus the injector's drop,
/// Pc·(1 + Δ). The lines' and valves' losses come on top (the fluid
/// network's), so passing is necessary, not sufficient. An engine that
/// states no cycle and chamber pressure (the fixture's interim engine) is
/// not checked, and a warning says so; a pump-fed engine's tanks need only
/// feed its pumps.
pub fn feeds(parts: &[BuiltPart], fluids: &Network, errors: &mut Vec<String>, warnings: &mut Vec<String>) {
    for (i, e) in fluids.elements.iter().enumerate() {
        let (Owner::Part(p), "chamber") = (e.owner, e.model.as_str()) else {
            continue;
        };
        let part = &parts[p as usize];
        let num = |k: &str| part.value(k).and_then(Value::num);
        let (Some(cycle), Some(pc)) = (part.value("cycle").and_then(Value::text), num("chamber_pressure")) else {
            warnings.push(format!(
                "part {:?}: its engine states no cycle and chamber pressure, so its feed is not checked",
                part.id
            ));
            continue;
        };
        if cycle != "pressure_fed" {
            continue;
        }
        let drop = num("injector_drop").unwrap_or(0.0);
        let need = pc * (1.0 + drop);
        let tanks: BTreeSet<u32> =
            ["ox_in", "fuel_in"].iter().flat_map(|t| feeding_tanks(fluids, i as u32, t)).collect();
        if tanks.is_empty() {
            warnings.push(format!("part {:?}: no tank feeds its pressure-fed engine", part.id));
        }
        for t in tanks {
            let q = match fluids.elements[t as usize].owner {
                Owner::Part(q) | Owner::Component { part: q, .. } => q,
                Owner::Joint(_) => continue,
            };
            let tank = &parts[q as usize];
            match tank.value("design_pressure").and_then(Value::num) {
                Some(pt) if pt < need => errors.push(format!(
                    "part {:?}: its pressure-fed engine needs {:.2} MPa at its injector (Pc {:.2} MPa and a {:.0} % drop), \
                     above the {:.2} MPa design pressure of {:?}, which feeds it",
                    part.id,
                    need * 1e-6,
                    pc * 1e-6,
                    drop * 100.0,
                    pt * 1e-6,
                    tank.id
                )),
                Some(_) => {}
                None => warnings.push(format!(
                    "part {:?}: {:?} feeds its pressure-fed engine but states no design pressure",
                    part.id, tank.id
                )),
            }
        }
    }
}
