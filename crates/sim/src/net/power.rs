//! DC power on the craft model's netlists (D133, ruling 27;
//! network-solvers.md section 3, 17.7, 17.10). Status: skeleton (sim tests;
//! a build's interior steps it each live tick).
//!
//! Modified nodal analysis on the Power netlist. Joined port pairs merge
//! nets into **hubs**; every element with one terminal returns through the
//! structure (a single-wire bus, the return at 0 V).
//! * **Battery** (a node): an EMF E(SOC) behind its internal resistance; its
//!   charge drawn Q (C) is a conserved state, Q₁ = Q₀ + h·I (flux form). Its
//!   protection opens when its terminal voltage falls to its cut-off (an
//!   event at its root; latched).
//! * **Load** (a node): a constant power P while on (I = P·V/(V² + V_r²), so
//!   Newton has a slope at 0 V), gated off smoothly below its cut-off (its
//!   under-voltage lockout); a load whose hub falls to its cut-off is
//!   switched off at the root inside the step (a brownout, latched until an
//!   order restores it: no chatter).
//! * **Wire** (a link): a resistance between two hubs. A **fuse** is a wire
//!   with a rating: its melting integral H grows as dH/dt = I² − I_r² above
//!   its rating, and it blows at H = I²t (an event at its root).
//! * **Solar array** (a node): a peak-power tracker delivering
//!   η·A·S·cos θ into its hub, its charge regulator (the charger) backing off
//!   as the hub reaches its set voltage (the batteries' full voltage): so a
//!   full battery takes no more, and the array carries the loads.
//! * **Converter** (a link, `in` to `out`): its output held at its set
//!   voltage behind a small resistance (a synchronous converter: linear
//!   through zero), up to its current limit; its input draws the output's
//!   power over its efficiency. It
//!   drops out when its input falls to its minimum (an event; latched).
//! * A hub no source reaches (a battery connected, a lit array, a running
//!   converter) through intact wires sits at 0 V; liveness follows the
//!   switches, so a split's cut harness or a blown fuse kills what it fed.
//!
//! **Unknowns:** each hub's voltage, each battery's charge. **Step:**
//! backward Euler from the step's start, Newton on the kit, halving on
//! failure. **Live** ([`PowerNet::advance`]): on a lattice of [`TICK`]
//! anchored at the state's epoch, so chunked equals single pass (rule 4).
//! **Quiet** ([`PowerNet::quiet`], D141, D142's coast tier): the same law on
//! steps the state sizes (each battery's charge moving at most
//! [`QUIET_SOC`] of its capacity, between [`TICK`] and [`QUIET_MAX`]), so a
//! coast of hours costs hundreds of steps and still meets every event at its
//! root. Energy is conserved per step: what the batteries and arrays deliver
//! is what the loads, wires and converters take (Tellegen's theorem at the
//! converged point).
//!
//! Not yet: battery heat into the thermal network (its I²R is read out:
//! [`PowerNet::battery_heat`]), a charge current limit on the battery
//! itself, the pad's umbilical, load priorities and shedding orders.

use super::kit::{halving, root, Failure, Newton};
use crate::craft_model::build::Built;
use crate::craft_model::load::Library;
use crate::craft_model::network::{Network, Owner};
use crate::craft_model::param::Value;
use crate::craft_model::types::Domain;
use crate::math::exp;
use glam::DVec3;

/// The power network's lattice spacing: the vessel's live tick (s).
pub const TICK: f64 = 0.02;

/// Every element model the power solver knows (the contract with the craft
/// model's data).
pub const MODELS: &[&str] = &["battery", "load", "wire", "fuse", "solar_array", "converter", "port.power"];

/// A cell's internal resistance (Ω, E: a 4-5 Ah lithium-ion cell's 20-30 mΩ).
pub const CELL_RESISTANCE: f64 = 0.025;
/// A harness's resistance per metre, out and back (Ω/m, E: two 20 AWG
/// copper conductors at 33 mΩ/m each).
pub const WIRE_OHM_PER_M: f64 = 0.066;
/// A load's cut-off as a share of the highest battery voltage on its island
/// (E, until a load states its own `min_voltage`).
pub const CUT_OFF_SHARE: f64 = 0.75;
/// A battery's protection cut-off as a share of its nominal voltage (E: a
/// lithium-ion cell's 2.9 V against its 3.6 V).
pub const BATTERY_CUT_OFF: f64 = 0.80;
/// A fuse's resistance (Ω, E: a blade fuse's few milliohms).
pub const FUSE_RESISTANCE: f64 = 0.005;
/// A fuse's melting integral over its rating squared (s, E: a fast fuse
/// blows in about 0.1 s at ten times its rating).
pub const FUSE_I2T: f64 = 10.0;
/// A converter's output resistance (Ω, E: its regulation's droop).
pub const CONVERTER_RESISTANCE: f64 = 0.01;
/// The quiet law's largest change of a battery's charge in one step (a
/// share of its capacity) and its longest step (s).
pub const QUIET_SOC: f64 = 0.001;
pub const QUIET_MAX: f64 = 600.0;
/// The load law's regularising voltage (V): I = P·V/(V² + V_r²).
const V_REG: f64 = 0.05;
/// The half-width of a load's under-voltage gate below its cut-off (V, E:
/// a lockout's hysteresis): fully on at its cut-off, off 2·V_GATE below.
const V_GATE: f64 = 0.25;

/// A C1 step: 0 below −1, 1 above 1, smooth between (3x² − 2x³ on [0, 1]).
fn gate(y: f64) -> f64 {
    let x = (0.5 * (y + 1.0)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}
/// The width of an array regulator's back-off about its set voltage (V).
const V_SOLAR: f64 = 0.05;
/// The width of a converter's current limit, a share of the limit.
const I_SMOOTH: f64 = 0.05;
/// A bus's voltage when an array alone sets it and no battery says (V, E: the
/// common 28 V bus).
const BUS_V: f64 = 28.0;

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
    /// its state of charge at loading, and its protection's cut-off (V;
    /// `None`: [`BATTERY_CUT_OFF`] of nominal).
    Battery { nominal: f64, capacity: f64, resistance: f64, soc: f64, cut_off: Option<f64> },
    /// A load: its power (W) while on, and its cut-off (V; `None`: the
    /// island's share, [`CUT_OFF_SHARE`]).
    Load { power: f64, cut_off: Option<f64> },
    /// A wire: its resistance (Ω).
    Wire { resistance: f64 },
    /// A fuse: its resistance (Ω), rating (A) and melting integral (A²·s).
    Fuse { resistance: f64, rating: f64, i2t: f64 },
    /// A solar array: area (m²), efficiency, its cells' outward normal (unit,
    /// craft axes), and its regulator's set voltage (V; `None`: its island's
    /// batteries full).
    Solar { area: f64, efficiency: f64, normal: DVec3, v_set: Option<f64> },
    /// A converter: output voltage (V), efficiency, current limit (A) and
    /// minimum input voltage (V).
    Converter { v_out: f64, efficiency: f64, i_max: f64, v_in_min: f64 },
    /// A joined port pair: its nets merge.
    Ideal,
}

/// The surroundings over a step: the sunlight (W/m², along the light, craft
/// axes; zero in shadow), held.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PowerEnv {
    pub sun: DVec3,
}

struct Battery {
    element: u32,
    hub: usize,
    nominal: f64,
    capacity: f64,
    resistance: f64,
    soc: f64,
    cut_off: f64,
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
    element: u32,
    ends: [usize; 2],
    resistance: f64,
    /// A fuse's rating (A) and melting integral (A²·s).
    fuse: Option<(f64, f64)>,
}

struct Solar {
    element: u32,
    hub: usize,
    area: f64,
    efficiency: f64,
    normal: DVec3,
    v_set: f64,
}

struct Converter {
    element: u32,
    ends: [usize; 2],
    v_out: f64,
    efficiency: f64,
    i_max: f64,
    v_in_min: f64,
}

/// The network. Its state is a [`PowerState`].
pub struct PowerNet {
    /// Each hub's voltage unknown.
    hubs: Vec<usize>,
    /// Each hub's island's highest battery voltage (V): where Newton starts,
    /// on the physical branch (a constant-power load also balances at a
    /// near-zero voltage and a huge current).
    nominal: Vec<f64>,
    batteries: Vec<Battery>,
    loads: Vec<Load>,
    wires: Vec<Wire>,
    solars: Vec<Solar>,
    converters: Vec<Converter>,
    /// Each element's part (its owner's), for a split's cut.
    parts: Vec<u32>,
    n: usize,
    pub newton: Newton,
    pub depth: u32,
}

/// The network's state: everything a save holds.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PowerState {
    pub t: f64,
    pub anchor: f64,
    /// Hub voltages, then each battery's charge drawn (C).
    pub x: Vec<f64>,
    /// Each element (netlist order) switched on: a load on and not browned
    /// out, a battery connected, a wire or fuse intact, a converter running.
    pub on: Vec<bool>,
    /// Each element held by this piece (false: a split left it elsewhere,
    /// and it is off here).
    pub held: Vec<bool>,
    /// Each fuse's melting integral (A²·s), by wire.
    pub heat: Vec<f64>,
    /// Energy the batteries (at their terminals) and arrays delivered, the
    /// loads took, and the wires and converters lost (J).
    pub delivered: f64,
    pub used: f64,
    pub lost: f64,
    pub steps: u64,
    pub iterations: u64,
}

/// An event located inside a step (each index by its kind).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// A load's hub fell to its cut-off: the load is off.
    Brownout { load: usize },
    /// A battery's terminal fell to its cut-off: its protection opened.
    BatteryCutOff { battery: usize },
    /// A fuse's melting integral reached its I²t: it blew.
    FuseBlown { wire: usize },
    /// A converter's input fell to its minimum: it dropped out.
    ConverterOff { converter: usize },
}

/// Each hub's island's highest battery voltage (V), along wires and
/// through converters (their output at their set voltage); each array's
/// regulator set voltage where its design states none (two back-off widths
/// under its island's batteries' full voltage, so a battery it charges
/// stops just under full), its hub at least that.
fn nominals(
    count: usize,
    batteries: &[Battery],
    wires: &[Wire],
    converters: &[Converter],
    solars: &mut [Solar],
) -> Vec<f64> {
    let mut nominal = vec![0.0f64; count];
    for b in batteries {
        nominal[b.hub] = nominal[b.hub].max(b.nominal);
    }
    for c in converters {
        nominal[c.ends[1]] = nominal[c.ends[1]].max(c.v_out);
    }
    loop {
        let mut grew = false;
        for w in wires {
            let m = nominal[w.ends[0]].max(nominal[w.ends[1]]);
            for h in w.ends {
                if nominal[h] < m {
                    nominal[h] = m;
                    grew = true;
                }
            }
        }
        if !grew {
            break;
        }
    }
    for sa in solars.iter_mut() {
        if sa.v_set.is_nan() {
            sa.v_set = if nominal[sa.hub] > 0.0 { nominal[sa.hub] * ocv(1.0) - 2.0 * V_SOLAR } else { BUS_V };
        }
        nominal[sa.hub] = nominal[sa.hub].max(sa.v_set);
    }
    nominal
}

/// The smooth positive part (width `w`).
fn spos(x: f64, w: f64) -> f64 {
    0.5 * (x + (x * x + w * w).sqrt())
}

/// The currents at a state: per battery (out of it), wire (a to b), array
/// (into its hub), converter (out of its output; into its input).
struct Currents {
    battery: Vec<f64>,
    wire: Vec<f64>,
    solar: Vec<f64>,
    out: Vec<f64>,
    input: Vec<f64>,
    load: Vec<f64>,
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
        let (mut solars, mut converters) = (Vec::new(), Vec::new());
        for (ei, (e, s)) in net.elements.iter().zip(specs).enumerate() {
            let ei = ei as u32;
            let two = e.terminals.len() == 2;
            match s {
                Spec::Battery { nominal, capacity, resistance, soc, cut_off } => batteries.push(Battery {
                    element: ei,
                    hub: hub(e, 0),
                    nominal,
                    capacity,
                    resistance,
                    soc,
                    cut_off: cut_off.unwrap_or(BATTERY_CUT_OFF * nominal),
                    var: 0,
                }),
                Spec::Load { power, cut_off } => {
                    loads.push(Load { element: ei, hub: hub(e, 0), power, cut_off: cut_off.unwrap_or(f64::NAN) })
                }
                Spec::Wire { resistance } if two => wires.push(Wire {
                    element: ei,
                    ends: [hub(e, 0), hub(e, 1)],
                    resistance: resistance.max(1e-6),
                    fuse: None,
                }),
                Spec::Fuse { resistance, rating, i2t } if two => wires.push(Wire {
                    element: ei,
                    ends: [hub(e, 0), hub(e, 1)],
                    resistance: resistance.max(1e-6),
                    fuse: Some((rating, i2t)),
                }),
                Spec::Solar { area, efficiency, normal, v_set } => solars.push(Solar {
                    element: ei,
                    hub: hub(e, 0),
                    area,
                    efficiency,
                    normal: normal.normalize_or(DVec3::Z),
                    v_set: v_set.unwrap_or(f64::NAN),
                }),
                Spec::Converter { v_out, efficiency, i_max, v_in_min } if two => converters.push(Converter {
                    element: ei,
                    ends: [hub(e, 0), hub(e, 1)],
                    v_out,
                    efficiency,
                    i_max,
                    v_in_min,
                }),
                Spec::Wire { .. } | Spec::Fuse { .. } | Spec::Converter { .. } | Spec::Ideal => {}
            }
        }
        let nominal = nominals(count, &batteries, &wires, &converters, &mut solars);
        let hubs: Vec<usize> = (0..count).collect();
        let mut n = count;
        for b in batteries.iter_mut() {
            b.var = n;
            n += 1;
        }
        for l in loads.iter_mut() {
            if l.cut_off.is_nan() {
                l.cut_off = CUT_OFF_SHARE * nominal[l.hub];
            }
        }
        let parts = (net.elements.iter())
            .map(|e| match e.owner {
                Owner::Part(p) | Owner::Component { part: p, .. } => p,
                Owner::Joint(_) => u32::MAX,
            })
            .collect();
        Ok(PowerNet {
            hubs,
            nominal,
            batteries,
            loads,
            wires,
            solars,
            converters,
            parts,
            n,
            // A damped step from 5 % of a hub's nominal voltage: a current
            // limit or a load's lockout bends the laws within volts.
            newton: Newton { far: 0.05, ..Newton::default() },
            depth: 4,
        })
    }

    pub fn unknowns(&self) -> usize {
        self.n
    }

    /// The initial state: each battery at its loading's state of charge,
    /// every element on, at epoch `t`.
    pub fn initial(&self, t: f64) -> PowerState {
        let mut x = vec![0.0; self.n];
        for (h, &v) in self.hubs.iter().enumerate() {
            x[v] = self.nominal[h];
        }
        for b in &self.batteries {
            x[b.var] = (1.0 - b.soc) * b.capacity;
            x[self.hubs[b.hub]] = b.nominal * ocv(b.soc);
        }
        PowerState {
            t,
            anchor: t,
            x,
            on: vec![true; self.parts.len()],
            held: vec![true; self.parts.len()],
            heat: vec![0.0; self.wires.len()],
            delivered: 0.0,
            used: 0.0,
            lost: 0.0,
            steps: 0,
            iterations: 0,
        }
    }

    fn volt(&self, x: &[f64], h: usize) -> f64 {
        x[self.hubs[h]]
    }

    /// An array's available power (W) in the sunlight `env`.
    fn solar_power(&self, sa: &Solar, env: &PowerEnv) -> f64 {
        let flux = env.sun.length();
        if flux <= 0.0 {
            return 0.0;
        }
        sa.area * sa.efficiency * flux * (-sa.normal).dot(env.sun / flux).max(0.0)
    }

    /// Which hubs a source reaches through intact wires: a connected
    /// battery, a lit array, a running converter whose input is reached.
    fn live(&self, s: &PowerState, env: &PowerEnv) -> Vec<bool> {
        let mut live = vec![false; self.hubs.len()];
        for b in self.batteries.iter().filter(|b| s.on[b.element as usize]) {
            live[b.hub] = true;
        }
        for sa in self.solars.iter().filter(|sa| self.solar_power(sa, env) > 0.0) {
            live[sa.hub] = true;
        }
        loop {
            let mut grew = false;
            for w in self.wires.iter().filter(|w| s.on[w.element as usize]) {
                if live[w.ends[0]] != live[w.ends[1]] {
                    live[w.ends[0]] = true;
                    live[w.ends[1]] = true;
                    grew = true;
                }
            }
            for c in self.converters.iter().filter(|c| s.on[c.element as usize]) {
                if live[c.ends[0]] && !live[c.ends[1]] {
                    live[c.ends[1]] = true;
                    grew = true;
                }
            }
            if !grew {
                return live;
            }
        }
    }

    /// Every element's current at `x` (switches from `s`, liveness `live`).
    fn currents(&self, x: &[f64], s: &PowerState, env: &PowerEnv, live: &[bool]) -> Currents {
        let v = |h: usize| if live[h] { self.volt(x, h) } else { 0.0 };
        let on = |e: u32| s.on[e as usize];
        let battery = (self.batteries.iter())
            .map(|b| {
                if !on(b.element) {
                    return 0.0;
                }
                let soc = 1.0 - x[b.var] / b.capacity;
                (b.nominal * ocv(soc) - v(b.hub)) / b.resistance
            })
            .collect();
        let load = (self.loads.iter())
            .map(|l| {
                let u = v(l.hub);
                if on(l.element) {
                    // Its under-voltage lockout: fully on at its cut-off,
                    // closing over 2·V_GATE below it (C1), so a bus that
                    // cannot carry it settles under the cut-off, past the
                    // brownout's root, instead of collapsing to 0 V.
                    l.power * u / (u * u + V_REG * V_REG) * gate((u - l.cut_off) / V_GATE + 1.0)
                } else {
                    0.0
                }
            })
            .collect();
        let wire = (self.wires.iter())
            .map(|w| if on(w.element) { (v(w.ends[0]) - v(w.ends[1])) / w.resistance } else { 0.0 })
            .collect();
        let solar = (self.solars.iter())
            .map(|sa| {
                let u = v(sa.hub);
                let y = (sa.v_set - u) / V_SOLAR;
                let back_off = 0.5 * (1.0 + y / (y * y + 1.0).sqrt());
                self.solar_power(sa, env) * back_off * u / (u * u + V_REG * V_REG)
            })
            .collect();
        let (mut out, mut input) = (Vec::new(), Vec::new());
        for c in &self.converters {
            let (vi, vo) = (v(c.ends[0]), v(c.ends[1]));
            if !on(c.element) || !live[c.ends[0]] {
                out.push(0.0);
                input.push(0.0);
                continue;
            }
            // Its output a source of its set voltage behind its droop (a
            // synchronous converter: linear through zero, so Newton meets
            // it in a step), limited to its current smoothly.
            let mut i = (c.v_out - vo) / CONVERTER_RESISTANCE;
            if c.i_max.is_finite() {
                i -= spos(i - c.i_max, I_SMOOTH * c.i_max);
            }
            let p_in = vo * i / c.efficiency;
            out.push(i);
            input.push(p_in * vi / (vi * vi + V_REG * V_REG));
        }
        Currents { battery, wire, solar, out, input, load }
    }

    #[allow(clippy::too_many_arguments)]
    fn residual(&self, x0: &[f64], x1: &[f64], s: &PowerState, env: &PowerEnv, live: &[bool], h: f64, r: &mut [f64]) {
        let c = self.currents(x1, s, env, live);
        let mut kcl = vec![0.0; self.hubs.len()];
        for (b, i) in self.batteries.iter().zip(&c.battery) {
            kcl[b.hub] += i;
            r[b.var] = x1[b.var] - x0[b.var] - h * i;
        }
        for (l, i) in self.loads.iter().zip(&c.load) {
            kcl[l.hub] -= i;
        }
        for (w, i) in self.wires.iter().zip(&c.wire) {
            kcl[w.ends[0]] -= i;
            kcl[w.ends[1]] += i;
        }
        for (sa, i) in self.solars.iter().zip(&c.solar) {
            kcl[sa.hub] += i;
        }
        for (k, cv) in self.converters.iter().enumerate() {
            kcl[cv.ends[1]] += c.out[k];
            kcl[cv.ends[0]] -= c.input[k];
        }
        for (hh, &v) in self.hubs.iter().enumerate() {
            r[v] = if live[hh] { kcl[hh] } else { x1[v] };
        }
    }

    fn try_step(&self, s: &PowerState, h: f64, env: &PowerEnv) -> Result<PowerState, Failure> {
        let x0 = s.x.clone();
        let live = self.live(s, env);
        let mut scale = vec![1.0; self.n];
        for (hh, &v) in self.hubs.iter().enumerate() {
            scale[v] = self.nominal[hh].max(1.0);
        }
        for b in &self.batteries {
            scale[b.var] = b.capacity;
        }
        let solved = self.newton.solve(&x0, &scale, |x1, r| self.residual(&x0, x1, s, env, &live, h, r))?;
        let mut out = s.clone();
        out.x = solved.x;
        let c = self.currents(&out.x, s, env, &live);
        // Flux form: each battery's charge from its converged current.
        for (b, i) in self.batteries.iter().zip(&c.battery) {
            out.x[b.var] = x0[b.var] + h * i;
        }
        let v = |hh: usize| if live[hh] { self.volt(&out.x, hh) } else { 0.0 };
        let mut delivered = 0.0;
        for (b, i) in self.batteries.iter().zip(&c.battery) {
            delivered += v(b.hub) * i;
        }
        for (sa, i) in self.solars.iter().zip(&c.solar) {
            delivered += v(sa.hub) * i;
        }
        let used = self.loads.iter().zip(&c.load).map(|(l, i)| v(l.hub) * i).fold(0.0, |a, b| a + b);
        let mut lost = 0.0;
        for (k, (w, i)) in self.wires.iter().zip(&c.wire).enumerate() {
            lost += i * i * w.resistance;
            if let Some((rating, _)) = w.fuse {
                out.heat[k] = s.heat[k] + h * (i * i - rating * rating).max(0.0);
            }
        }
        for (k, cv) in self.converters.iter().enumerate() {
            lost += v(cv.ends[0]) * c.input[k] - v(cv.ends[1]) * c.out[k];
        }
        out.delivered += h * delivered;
        out.used += h * used;
        out.lost += h * lost;
        out.t = s.t + h;
        out.steps += 1;
        out.iterations += solved.iterations as u64;
        Ok(out)
    }

    fn step(&self, s: &PowerState, h: f64, env: &PowerEnv) -> Result<PowerState, Failure> {
        let mut last = Failure::Cap(0.0);
        let mut f = |hh: f64, st: &PowerState| match self.try_step(st, hh, env) {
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

    /// The first event inside the step from `a` to `b` (its share θ of the
    /// step and what it is): each threshold linear in θ on the step's
    /// interpolant.
    fn first_event(&self, a: &PowerState, b: &PowerState, env: &PowerEnv) -> Option<(f64, Event)> {
        let mut first: Option<(f64, Event)> = None;
        let mut take = |g0: f64, g1: f64, e: Event| {
            if g0 > 0.0 && g1 <= 0.0 {
                let th = root(g0, g1, 30, |th| g0 + th * (g1 - g0));
                if first.is_none_or(|(t, _)| th < t) {
                    first = Some((th, e));
                }
            }
        };
        let (la, lb) = (self.live(a, env), self.live(b, env));
        let v = |s: &PowerState, live: &[bool], h: usize| if live[h] { self.volt(&s.x, h) } else { 0.0 };
        for (k, l) in self.loads.iter().enumerate().filter(|(_, l)| a.on[l.element as usize]) {
            take(v(a, &la, l.hub) - l.cut_off, v(b, &lb, l.hub) - l.cut_off, Event::Brownout { load: k });
        }
        for (k, bt) in self.batteries.iter().enumerate().filter(|(_, bt)| a.on[bt.element as usize]) {
            let g = |s: &PowerState, live: &[bool]| v(s, live, bt.hub) - bt.cut_off;
            take(g(a, &la), g(b, &lb), Event::BatteryCutOff { battery: k });
        }
        for (k, w) in self.wires.iter().enumerate().filter(|(_, w)| a.on[w.element as usize]) {
            if let Some((_, i2t)) = w.fuse {
                take(i2t - a.heat[k], i2t - b.heat[k], Event::FuseBlown { wire: k });
            }
        }
        for (k, c) in self.converters.iter().enumerate().filter(|(_, c)| a.on[c.element as usize]) {
            let g = |s: &PowerState, live: &[bool]| v(s, live, c.ends[0]) - c.v_in_min;
            take(g(a, &la), g(b, &lb), Event::ConverterOff { converter: k });
        }
        first
    }

    /// The element an event switches off.
    fn element_of(&self, e: Event) -> u32 {
        match e {
            Event::Brownout { load } => self.loads[load].element,
            Event::BatteryCutOff { battery } => self.batteries[battery].element,
            Event::FuseBlown { wire } => self.wires[wire].element,
            Event::ConverterOff { converter } => self.converters[converter].element,
        }
    }

    /// The quiet law's step at the state (s): each battery's charge moving
    /// at most [`QUIET_SOC`] of its capacity at the most it could carry (every
    /// load switched on and every lit array's power through it, at its
    /// nominal voltage), between [`TICK`] and [`QUIET_MAX`]. From the
    /// switches and the sunlight only, never from an unconverged state.
    fn quiet_step(&self, s: &PowerState, env: &PowerEnv) -> f64 {
        let mut power: f64 = (self.loads.iter()).filter(|l| s.on[l.element as usize]).map(|l| l.power).sum();
        power += self.solars.iter().map(|sa| self.solar_power(sa, env)).sum::<f64>();
        let mut h = QUIET_MAX;
        for b in self.batteries.iter().filter(|b| s.on[b.element as usize]) {
            if power > 0.0 {
                h = h.min(QUIET_SOC * b.capacity * b.nominal / power);
            }
        }
        h.max(TICK)
    }

    /// Advances to the last lattice point at or before `t_end` (live: the
    /// [`TICK`] lattice from the anchor; `quiet`: the quiet law's steps from
    /// the state's epoch), stopping at the first event (its element is then
    /// off, the state at its root; the next call continues).
    fn run(
        &self,
        s: &mut PowerState,
        t_end: f64,
        env: &PowerEnv,
        quiet: bool,
    ) -> Result<Option<(Event, f64)>, Failure> {
        loop {
            let next = if quiet {
                s.anchor = s.t;
                s.t + self.quiet_step(s, env)
            } else {
                let k = ((s.t - s.anchor) / TICK).floor() + 1.0;
                let next = s.anchor + k * TICK;
                if next - s.t < 1e-9 * TICK {
                    next + TICK
                } else {
                    next
                }
            };
            if next > t_end + 1e-9 * TICK {
                return Ok(None);
            }
            let n = self.step(s, next - s.t, env)?;
            match self.first_event(s, &n, env) {
                Some((th, e)) => {
                    *s = self.step(s, th * (next - s.t), env)?;
                    s.on[self.element_of(e) as usize] = false;
                    return Ok(Some((e, s.t)));
                }
                None => *s = n,
            }
        }
    }

    /// Live ticks: advances on the [`TICK`] lattice to `t_end` (see `run`).
    pub fn advance(&self, s: &mut PowerState, t_end: f64, env: &PowerEnv) -> Result<Option<(Event, f64)>, Failure> {
        self.run(s, t_end, env, false)
    }

    /// The quiet law (a coast): advances on the steps the state sizes to the
    /// last one at or before `t_end`, meeting every event at its root.
    pub fn quiet(&self, s: &mut PowerState, t_end: f64, env: &PowerEnv) -> Result<Option<(Event, f64)>, Failure> {
        self.run(s, t_end, env, true)
    }

    /// Load `k`'s hub voltage (V; 0 where no source reaches: a dead hub's
    /// unknown is held at 0).
    pub fn load_voltage(&self, s: &PowerState, k: usize) -> f64 {
        self.volt(&s.x, self.loads[k].hub)
    }

    /// Whether load `k` is on and its hub above its cut-off.
    pub fn powered(&self, s: &PowerState, k: usize) -> bool {
        let l = &self.loads[k];
        s.on[l.element as usize] && self.load_voltage(s, k) > l.cut_off
    }

    /// Battery `b`'s state of charge and terminal voltage.
    pub fn battery(&self, s: &PowerState, b: usize) -> (f64, f64) {
        let bat = &self.batteries[b];
        (1.0 - s.x[bat.var] / bat.capacity, self.volt(&s.x, bat.hub))
    }

    /// Each battery's heat (W, its I²R) at the state: for the thermal network.
    pub fn battery_heat(&self, s: &PowerState, env: &PowerEnv) -> Vec<(u32, f64)> {
        let live = self.live(s, env);
        let c = self.currents(&s.x, s, env, &live);
        self.batteries.iter().zip(&c.battery).map(|(b, i)| (b.element, i * i * b.resistance)).collect()
    }

    /// Each array's delivered power (W) at the state.
    pub fn solar_delivered(&self, s: &PowerState, env: &PowerEnv) -> Vec<f64> {
        let live = self.live(s, env);
        let c = self.currents(&s.x, s, env, &live);
        self.solars.iter().zip(&c.solar).map(|(sa, i)| self.volt(&s.x, sa.hub) * i).collect()
    }

    /// The index of the load of element `name`.
    pub fn load(&self, net: &Network, name: &str) -> Option<usize> {
        let e = net.element(name)?;
        self.loads.iter().position(|l| l.element == e)
    }

    pub fn battery_index(&self, net: &Network, name: &str) -> Option<usize> {
        let e = net.element(name)?;
        self.batteries.iter().position(|b| b.element == e)
    }

    pub fn solar_index(&self, net: &Network, name: &str) -> Option<usize> {
        let e = net.element(name)?;
        self.solars.iter().position(|sa| sa.element == e)
    }

    pub fn wire_index(&self, net: &Network, name: &str) -> Option<usize> {
        let e = net.element(name)?;
        self.wires.iter().position(|w| w.element == e)
    }

    pub fn loads(&self) -> usize {
        self.loads.len()
    }

    /// Each load's element (netlist order of the loads).
    pub fn load_element(&self, k: usize) -> u32 {
        self.loads[k].element
    }

    /// Each element's part (its owner's; `u32::MAX` for a joint's).
    pub fn part_of(&self, element: u32) -> u32 {
        self.parts[element as usize]
    }

    /// The state of the piece holding parts `kept` from the whole's `s` (a
    /// split): every element of a part now elsewhere switched off (its
    /// harness cut at the joint), the rest as they were.
    pub fn carry(&self, s: &PowerState, kept: &[u32]) -> PowerState {
        let mut out = s.clone();
        for (e, p) in self.parts.iter().enumerate() {
            if *p != u32::MAX && !kept.contains(p) {
                out.on[e] = false;
                out.held[e] = false;
            }
        }
        out
    }

    /// The state of the whole from pieces' states (a merge, each from
    /// [`Self::carry`]): an element on where any piece has it on (each was
    /// on only in the piece holding its part), each battery's charge and
    /// each fuse's heat from the piece where it is on (else the first's); the
    /// clock the first's.
    pub fn merge(&self, pieces: &[&PowerState]) -> PowerState {
        let Some(first) = pieces.first() else { return self.initial(0.0) };
        let mut out = (*first).clone();
        for e in 0..out.on.len() {
            out.on[e] = pieces.iter().any(|s| s.on[e]);
            out.held[e] = pieces.iter().any(|s| s.held[e]);
        }
        for b in &self.batteries {
            if let Some(s) = pieces.iter().find(|s| s.on[b.element as usize]) {
                out.x[b.var] = s.x[b.var];
            }
        }
        for (k, w) in self.wires.iter().enumerate() {
            if let Some(s) = pieces.iter().find(|s| s.on[w.element as usize]) {
                out.heat[k] = s.heat[k];
            }
        }
        out
    }

    /// What an event means, for the ship's log (text, alarm), with the
    /// netlist's names.
    pub fn describe(&self, net: &Network, e: Event) -> (String, bool) {
        let name = &net.elements[self.element_of(e) as usize].name;
        match e {
            Event::Brownout { .. } => (format!("{name}: no power (its bus fell to its cut-off)"), true),
            Event::BatteryCutOff { .. } => (format!("{name}: battery protection opened (empty)"), true),
            Event::FuseBlown { .. } => (format!("{name}: fuse blown"), true),
            Event::ConverterOff { .. } => (format!("{name}: converter dropped out (input low)"), true),
        }
    }
}

/// A build's power circuit: its Power netlist and solver (what a vessel's
/// interior holds, `craft::interior`).
pub struct Circuit {
    pub net: Network,
    pub solver: PowerNet,
}

impl Circuit {
    /// The circuit of build `b`, or `None` when it has no Power elements.
    pub fn of(b: &Built, lib: &Library) -> Result<Option<Circuit>, String> {
        let net = b.network(Domain::Power);
        if net.elements.is_empty() {
            return Ok(None);
        }
        let solver = PowerNet::new(net, specs_from_built(b, lib)?).map_err(|e| format!("power: {e}"))?;
        Ok(Some(Circuit { net: net.clone(), solver }))
    }

    /// Steps the circuit over `dt` from its clock (`quiet`: the coast law),
    /// logging each event (text, alarm); a step the solver cannot take is
    /// logged and the clock held.
    pub fn step(&self, s: &mut PowerState, dt: f64, env: &PowerEnv, quiet: bool, log: &mut Vec<(String, bool)>) {
        if !quiet {
            s.anchor = s.t;
        }
        let t_end = s.t + dt;
        loop {
            let r = if quiet { self.solver.quiet(s, t_end, env) } else { self.solver.advance(s, t_end, env) };
            match r {
                Ok(Some((e, _))) => log.push(self.solver.describe(&self.net, e)),
                Ok(None) => break,
                Err(e) => {
                    log.push((format!("power: the solver failed ({e:?})"), true));
                    break;
                }
            }
        }
    }

    /// The parts of this piece with a load unpowered (browned out, or no
    /// source reaches it), in load order.
    pub fn unpowered(&self, s: &PowerState) -> Vec<u32> {
        let mut out: Vec<u32> = (0..self.solver.loads())
            .filter(|&k| s.held[self.solver.load_element(k) as usize] && !self.solver.powered(s, k))
            .map(|k| self.solver.part_of(self.solver.load_element(k)))
            .collect();
        out.dedup();
        out
    }
}

/// Reads each Power element's [`Spec`] from a built craft: a battery from its
/// cells (series, parallel, capacity, voltage; full at loading, E), a load
/// from its design's rated power (or its own `power`), a harness from its
/// length; a fuse from its `rating` (A), a solar array from its `area`,
/// `efficiency` and its component's place (the direction its cells face),
/// a converter from its `output_voltage`, `efficiency`, `max_current` and
/// `min_input` (each default labelled E).
pub fn specs_from_built(built: &Built, lib: &Library) -> Result<Vec<Spec>, String> {
    let net = built.network(Domain::Power);
    let mut out = Vec::new();
    for e in &net.elements {
        let (values, design, place) = match e.owner {
            Owner::Part(p) => (&built.parts[p as usize].values, Some(&built.parts[p as usize].design), None),
            Owner::Component { part, index } => {
                let bp = &built.parts[part as usize];
                let c = &bp.components[index as usize];
                let place = c.place.map(|f| bp.pose.dir(f.normal));
                (&c.values, c.design.as_ref(), place.or(Some(bp.pose.dir(DVec3::X))))
            }
            Owner::Joint(_) => (&built.parts[0].values, None, None),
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
                    cut_off: num("min_voltage"),
                }
            }
            "load" => Spec::Load {
                power: num("power").or(rated("power")).ok_or_else(|| format!("{}: no power", e.name))?,
                cut_off: num("min_voltage"),
            },
            "wire" => Spec::Wire { resistance: WIRE_OHM_PER_M * need("length")? },
            "fuse" => {
                let rating = need("rating")?;
                Spec::Fuse {
                    resistance: num("resistance").unwrap_or(FUSE_RESISTANCE),
                    rating,
                    i2t: num("i2t").unwrap_or(FUSE_I2T * rating * rating),
                }
            }
            "solar_array" => Spec::Solar {
                area: need("area")?,
                efficiency: num("efficiency").unwrap_or(0.28),
                normal: place.unwrap_or(DVec3::X),
                v_set: num("set_voltage"),
            },
            "converter" => Spec::Converter {
                v_out: need("output_voltage")?,
                efficiency: num("efficiency").unwrap_or(0.9),
                i_max: num("max_current").unwrap_or(f64::INFINITY),
                v_in_min: num("min_input").unwrap_or(0.0),
            },
            "port.power" => Spec::Ideal,
            other => return Err(format!("{}: model `{other}` is not one the power solver knows", e.name)),
        });
    }
    Ok(out)
}

#[cfg(test)]
#[path = "power_tests.rs"]
mod tests;
