//! DC power on the craft model's netlists (D133, ruling 27;
//! network-solvers.md section 3). Status: skeleton (sim tests only).
//!
//! Modified nodal analysis on the Power netlist. Joined port pairs merge
//! nets into **hubs**; every element with one terminal returns through the
//! structure (a single-wire bus, the return at 0 V).
//! * **Battery** (a node): an EMF E(SOC) behind its internal resistance; its
//!   charge drawn Q (C) is a conserved state, Q₁ = Q₀ + h·I (flux form).
//! * **Load** (a node): a constant power P while on (I = P·V/(V² + V_r²), so
//!   Newton has a slope at 0 V); a load whose hub falls below its cut-off is
//!   switched off at the root inside the step (a brownout, latched until an
//!   order restores it: no chatter).
//! * **Wire** (a link): a resistance between two hubs.
//! * A hub with no battery on its island has no source: it sits at 0 V.
//!
//! **Unknowns:** each hub's voltage, each battery's charge. **Step:**
//! backward Euler from the step's start, Newton on the kit, halving on
//! failure, on a lattice of [`TICK`] anchored at the state's epoch, so
//! chunked equals single pass (rule 4). Energy is conserved per step: what
//! the batteries deliver at their terminals is what the loads and wires take
//! (Tellegen's theorem at the converged point).
//!
//! Not yet: solar arrays, converters, fuses, battery heat into the thermal
//! network, charge (a charger), a battery's own cut-off.

use super::kit::{halving, root, Failure, Newton};
use crate::craft_model::build::Built;
use crate::craft_model::load::Library;
use crate::craft_model::network::{Network, Owner};
use crate::craft_model::param::Value;
use crate::craft_model::types::Domain;
use crate::math::exp;

/// The power network's lattice spacing: the vessel's live tick (s).
pub const TICK: f64 = 0.02;

/// Every element model the power solver knows (the contract with the craft
/// model's data).
pub const MODELS: &[&str] = &["battery", "load", "wire", "port.power"];

/// A cell's internal resistance (Ω, E: a 4-5 Ah lithium-ion cell's 20-30 mΩ).
pub const CELL_RESISTANCE: f64 = 0.025;
/// A harness's resistance per metre, out and back (Ω/m, E: two 20 AWG
/// copper conductors at 33 mΩ/m each).
pub const WIRE_OHM_PER_M: f64 = 0.066;
/// A load's cut-off as a share of the highest battery voltage on its island
/// (E, until a load states its own `min_voltage`).
pub const CUT_OFF_SHARE: f64 = 0.75;
/// The load law's regularising voltage (V): I = P·V/(V² + V_r²).
const V_REG: f64 = 0.05;

/// A lithium-ion cell's open-circuit voltage over its nominal, against its
/// state of charge (E: a generic curve through 0.833 empty, 1.0 at half and
/// 1.153 full, with a knee below 5 %; smooth, and on below zero).
pub fn ocv(soc: f64) -> f64 {
    0.833 + 0.348 * soc - 0.028 * soc * soc - 0.3 * exp(-soc / 0.02)
}

/// One element's sizes.
#[derive(Clone, Debug, PartialEq)]
pub enum Spec {
    /// A battery: nominal voltage (V), capacity (C), internal resistance (Ω),
    /// and its state of charge at loading.
    Battery { nominal: f64, capacity: f64, resistance: f64, soc: f64 },
    /// A load: its power (W) while on, and its cut-off (V; `None`: the
    /// island's share, [`CUT_OFF_SHARE`]).
    Load { power: f64, cut_off: Option<f64> },
    /// A wire: its resistance (Ω).
    Wire { resistance: f64 },
    /// A joined port pair: its nets merge.
    Ideal,
}

struct Battery {
    element: u32,
    hub: usize,
    nominal: f64,
    capacity: f64,
    resistance: f64,
    soc: f64,
    /// Its charge's unknown.
    var: usize,
}

struct Load {
    element: u32,
    hub: usize,
    power: f64,
    cut_off: f64,
}

struct Wire {
    ends: [usize; 2],
    resistance: f64,
}

/// The network. Its state is a [`PowerState`].
pub struct PowerNet {
    /// Each hub's voltage unknown, or `None` for a hub with no source.
    hubs: Vec<Option<usize>>,
    /// Each hub's island's highest battery voltage (V): where Newton starts,
    /// on the physical branch (a constant-power load also balances at a
    /// near-zero voltage and a huge current).
    nominal: Vec<f64>,
    batteries: Vec<Battery>,
    loads: Vec<Load>,
    wires: Vec<Wire>,
    n: usize,
    pub newton: Newton,
    pub depth: u32,
}

/// The network's state: everything a save holds.
#[derive(Clone, Debug, PartialEq)]
pub struct PowerState {
    pub t: f64,
    pub anchor: f64,
    /// Hub voltages, then each battery's charge drawn (C).
    pub x: Vec<f64>,
    /// Each load: switched on, and not browned out.
    pub on: Vec<bool>,
    /// Energy the batteries delivered at their terminals, and the loads took (J).
    pub delivered: f64,
    pub used: f64,
    pub steps: u64,
    pub iterations: u64,
}

/// An event located inside a step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// A load's hub fell to its cut-off: the load is off.
    Brownout { load: usize },
}

impl PowerNet {
    /// Builds the solver's network from a Power netlist and one spec per element.
    pub fn new(net: &Network, specs: Vec<Spec>) -> Result<PowerNet, String> {
        if net.domain != Domain::Power || specs.len() != net.elements.len() {
            return Err("a Power network and one spec per element".into());
        }
        let mut uf = crate::craft_model::network::UnionFind::new(net.nets.len());
        for (e, s) in net.elements.iter().zip(&specs) {
            if let (Spec::Ideal, 2) = (s, e.terminals.len()) {
                uf.join(e.terminals[0].1 as usize, e.terminals[1].1 as usize);
            }
        }
        let mut hub_of = vec![usize::MAX; net.nets.len()];
        let mut first = vec![usize::MAX; net.nets.len()];
        let mut count = 0;
        for k in 0..net.nets.len() {
            let r = uf.find(k);
            if first[r] == usize::MAX {
                first[r] = count;
                count += 1;
            }
            hub_of[k] = first[r];
        }
        let hub = |e: &crate::craft_model::network::Element, k: usize| hub_of[e.terminals[k].1 as usize];
        let (mut batteries, mut loads, mut wires) = (Vec::new(), Vec::new(), Vec::new());
        for (ei, (e, s)) in net.elements.iter().zip(specs).enumerate() {
            let ei = ei as u32;
            match s {
                Spec::Battery { nominal, capacity, resistance, soc } => {
                    batteries.push(Battery { element: ei, hub: hub(e, 0), nominal, capacity, resistance, soc, var: 0 })
                }
                Spec::Load { power, cut_off } => {
                    loads.push(Load { element: ei, hub: hub(e, 0), power, cut_off: cut_off.unwrap_or(f64::NAN) })
                }
                Spec::Wire { resistance } if e.terminals.len() == 2 => {
                    wires.push(Wire { ends: [hub(e, 0), hub(e, 1)], resistance: resistance.max(1e-6) })
                }
                Spec::Wire { .. } | Spec::Ideal => {}
            }
        }
        // A hub's voltage is an unknown when a battery reaches it through wires.
        let mut live = vec![false; count];
        let mut queue: Vec<usize> = batteries.iter().map(|b| b.hub).collect();
        let mut nominal = vec![0.0f64; count];
        for b in &batteries {
            nominal[b.hub] = nominal[b.hub].max(b.nominal);
        }
        while let Some(h) = queue.pop() {
            if live[h] {
                continue;
            }
            live[h] = true;
            for w in &wires {
                for (a, b) in [(w.ends[0], w.ends[1]), (w.ends[1], w.ends[0])] {
                    if a == h && !live[b] {
                        nominal[b] = nominal[b].max(nominal[a]);
                        queue.push(b);
                    }
                }
            }
        }
        let mut n = 0;
        let mut hubs = vec![None; count];
        for (h, slot) in hubs.iter_mut().enumerate() {
            if live[h] {
                *slot = Some(n);
                n += 1;
            }
        }
        for b in batteries.iter_mut() {
            b.var = n;
            n += 1;
        }
        // An island's cut-off: the share of its highest battery voltage
        // (propagated along the wires above, so one sweep suffices here).
        for l in loads.iter_mut() {
            if l.cut_off.is_nan() {
                l.cut_off = CUT_OFF_SHARE * nominal[l.hub];
            }
        }
        Ok(PowerNet { hubs, nominal, batteries, loads, wires, n, newton: Newton::default(), depth: 4 })
    }

    pub fn unknowns(&self) -> usize {
        self.n
    }

    /// The initial state: each battery at its loading's state of charge,
    /// every load on, at epoch `t`.
    pub fn initial(&self, t: f64) -> PowerState {
        let mut x = vec![0.0; self.n];
        for (h, v) in self.hubs.iter().enumerate() {
            if let Some(v) = *v {
                x[v] = self.nominal[h];
            }
        }
        for b in &self.batteries {
            x[b.var] = (1.0 - b.soc) * b.capacity;
            if let Some(v) = self.hubs[b.hub] {
                x[v] = b.nominal * ocv(b.soc);
            }
        }
        PowerState {
            t,
            anchor: t,
            x,
            on: vec![true; self.loads.len()],
            delivered: 0.0,
            used: 0.0,
            steps: 0,
            iterations: 0,
        }
    }

    fn volt(&self, x: &[f64], h: usize) -> f64 {
        self.hubs[h].map(|v| x[v]).unwrap_or(0.0)
    }

    /// A battery's terminal current (A) at the state: (E(SOC) − V)/R.
    fn battery_current(&self, b: &Battery, x: &[f64]) -> f64 {
        let soc = 1.0 - x[b.var] / b.capacity;
        (b.nominal * ocv(soc) - self.volt(x, b.hub)) / b.resistance
    }

    fn load_current(&self, l: &Load, x: &[f64], on: bool) -> f64 {
        if !on {
            return 0.0;
        }
        let v = self.volt(x, l.hub);
        l.power * v / (v * v + V_REG * V_REG)
    }

    fn residual(&self, x0: &[f64], x1: &[f64], s: &PowerState, h: f64, r: &mut [f64]) {
        let mut kcl = vec![0.0; self.hubs.len()];
        for b in &self.batteries {
            let i = self.battery_current(b, x1);
            kcl[b.hub] += i;
            r[b.var] = x1[b.var] - x0[b.var] - h * i;
        }
        for (k, l) in self.loads.iter().enumerate() {
            kcl[l.hub] -= self.load_current(l, x1, s.on[k]);
        }
        for w in &self.wires {
            let i = (self.volt(x1, w.ends[0]) - self.volt(x1, w.ends[1])) / w.resistance;
            kcl[w.ends[0]] -= i;
            kcl[w.ends[1]] += i;
        }
        for (h, v) in self.hubs.iter().enumerate() {
            if let Some(v) = *v {
                r[v] = kcl[h];
            }
        }
    }

    fn try_step(&self, s: &PowerState, h: f64) -> Result<PowerState, Failure> {
        let x0 = s.x.clone();
        let mut scale = vec![1.0; self.n];
        for b in &self.batteries {
            scale[b.var] = b.capacity;
            if let Some(v) = self.hubs[b.hub] {
                scale[v] = b.nominal;
            }
        }
        for v in self.hubs.iter().flatten() {
            scale[*v] = scale[*v].max(1.0);
        }
        let solved = self.newton.solve(&x0, &scale, |x1, r| self.residual(&x0, x1, s, h, r))?;
        let mut out = s.clone();
        out.x = solved.x;
        // Flux form: each battery's charge from its converged current.
        let mut delivered = 0.0;
        for b in &self.batteries {
            let i = self.battery_current(b, &out.x);
            out.x[b.var] = x0[b.var] + h * i;
            delivered += self.volt(&out.x, b.hub) * i;
        }
        let used: f64 = self
            .loads
            .iter()
            .enumerate()
            .map(|(k, l)| self.volt(&out.x, l.hub) * self.load_current(l, &out.x, s.on[k]))
            .sum();
        out.delivered += h * delivered;
        out.used += h * used;
        out.t = s.t + h;
        out.steps += 1;
        out.iterations += solved.iterations as u64;
        Ok(out)
    }

    fn step(&self, s: &PowerState, h: f64) -> Result<PowerState, Failure> {
        let mut last = Failure::Cap(0.0);
        let mut f = |hh: f64, st: &PowerState| match self.try_step(st, hh) {
            Ok(n) => Some(n),
            Err(e) => {
                last = e;
                None
            }
        };
        match halving(h, s, self.depth, &mut f) {
            Some((n, _)) => Ok(n),
            None => Err(last),
        }
    }

    /// Advances to the last lattice point at or before `t_end`, stopping at
    /// the first brownout (the load is then off, the state at its root; the
    /// next call continues to the lattice point).
    pub fn advance(&self, s: &mut PowerState, t_end: f64) -> Result<Option<(Event, f64)>, Failure> {
        loop {
            let k = ((s.t - s.anchor) / TICK).floor() + 1.0;
            let mut next = s.anchor + k * TICK;
            if next - s.t < 1e-9 * TICK {
                next += TICK;
            }
            if next > t_end + 1e-9 * TICK {
                return Ok(None);
            }
            let n = self.step(s, next - s.t)?;
            // Brownouts: a load's hub crossing its cut-off inside the step
            // (the voltage linear in θ on the step's interpolant).
            let mut first: Option<(f64, usize)> = None;
            for (k, l) in self.loads.iter().enumerate() {
                if !s.on[k] {
                    continue;
                }
                let (g0, g1) = (self.volt(&s.x, l.hub) - l.cut_off, self.volt(&n.x, l.hub) - l.cut_off);
                if g0 > 0.0 && g1 <= 0.0 {
                    let th = root(g0, g1, 30, |th| g0 + th * (g1 - g0));
                    if first.is_none_or(|(t, _)| th < t) {
                        first = Some((th, k));
                    }
                }
            }
            match first {
                Some((th, k)) => {
                    *s = self.step(s, th * (next - s.t))?;
                    s.on[k] = false;
                    return Ok(Some((Event::Brownout { load: k }, s.t)));
                }
                None => *s = n,
            }
        }
    }

    /// Hub voltages (V) by hub, and whether each load is powered.
    pub fn load_voltage(&self, s: &PowerState, k: usize) -> f64 {
        self.volt(&s.x, self.loads[k].hub)
    }

    /// Whether load `k` is on and its hub above its cut-off.
    pub fn powered(&self, s: &PowerState, k: usize) -> bool {
        s.on[k] && self.load_voltage(s, k) > self.loads[k].cut_off
    }

    /// Battery `b`'s state of charge and terminal voltage.
    pub fn battery(&self, s: &PowerState, b: usize) -> (f64, f64) {
        let bat = &self.batteries[b];
        (1.0 - s.x[bat.var] / bat.capacity, self.volt(&s.x, bat.hub))
    }

    /// The index of the load (or battery) of element `name`.
    pub fn load(&self, net: &Network, name: &str) -> Option<usize> {
        let e = net.element(name)?;
        self.loads.iter().position(|l| l.element == e)
    }

    pub fn battery_index(&self, net: &Network, name: &str) -> Option<usize> {
        let e = net.element(name)?;
        self.batteries.iter().position(|b| b.element == e)
    }

    pub fn loads(&self) -> usize {
        self.loads.len()
    }
}

/// Reads each Power element's [`Spec`] from a built craft: a battery from its
/// cells (series, parallel, capacity, voltage; full at loading, E), a load
/// from its design's rated power (or its own `power`), a harness from its
/// length.
pub fn specs_from_built(built: &Built, lib: &Library) -> Result<Vec<Spec>, String> {
    let net = built.network(Domain::Power);
    let mut out = Vec::new();
    for e in &net.elements {
        let (values, design) = match e.owner {
            Owner::Part(p) => (&built.parts[p as usize].values, Some(&built.parts[p as usize].design)),
            Owner::Component { part, index } => {
                let c = &built.parts[part as usize].components[index as usize];
                (&c.values, c.design.as_ref())
            }
            Owner::Joint(_) => (&built.parts[0].values, None),
        };
        let num = |k: &str| values.get(k).and_then(Value::num);
        let need = |k: &str| num(k).ok_or_else(|| format!("{}: no `{k}`", e.name));
        let rated = |k: &str| design.and_then(|d| lib.designs.get(d)).and_then(|d| d.rated.get(k)).map(|r| r.value);
        out.push(match e.model.as_str() {
            "battery" => {
                let (series, parallel) = (need("series")?, need("parallel")?);
                Spec::Battery {
                    nominal: series * need("cell_voltage")?,
                    capacity: parallel * need("cell_capacity")? * 3600.0,
                    resistance: series * CELL_RESISTANCE / parallel,
                    soc: 1.0,
                }
            }
            "load" => Spec::Load {
                power: num("power").or(rated("power")).ok_or_else(|| format!("{}: no power", e.name))?,
                cut_off: num("min_voltage"),
            },
            "wire" => Spec::Wire { resistance: WIRE_OHM_PER_M * need("length")? },
            "port.power" => Spec::Ideal,
            other => return Err(format!("{}: model `{other}` is not one the power solver knows", e.name)),
        });
    }
    Ok(out)
}

#[cfg(test)]
#[path = "power_tests.rs"]
mod tests;
