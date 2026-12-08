//! Fluids on the craft model's netlists (ruling 26; network-solvers.md
//! section 2). Status: skeleton (sim tests only; nothing flies on it yet).
//!
//! The netlist (`craft_model::network`, domain Fluids) gives the topology;
//! a [`Spec`] per element gives its sizes ([`specs_from_built`] reads them
//! from a built craft). Joined port pairs (`port.fluid`) are ideal: their nets
//! merge into one **hub**. A hub holding a volume's terminal is at that
//! volume's pressure (plus the liquid head at its outlet); any other hub is a
//! junction whose pressure is algebraic (Σṁ = 0); each chamber adds one node,
//! its chamber pressure.
//!
//! **Unknowns:** per volume the liquid's mass and internal energy (if it holds
//! a liquid), each gas species' mass in its ullage and the ullage's internal
//! energy; per line its mass flow (inertance); per junction its pressure; per
//! chamber Pc. **Step:** backward Euler from the step's start, Newton on the
//! kit (`net::kit`), halving on failure; then the conserved quantities are
//! written in flux form (old value plus h times the converged fluxes), so
//! what leaves one volume enters the next with the same bits (section 1.1).
//! **Lattice:** steps of [`TICK`] anchored at the state's epoch; a call
//! advances through whole lattice points, an order or an event cuts a step
//! without moving the lattice, so chunked equals single pass (rule 4).
//!
//! Not yet (each a stated gap, network-solvers.md section 2.1): heat transfer
//! (walls, the liquid-ullage interface, so no boil-off or condensation), the
//! layers of a stratified tank, slosh, pumps and turbines, check valves, the
//! regulator's poppet lag, relief events (its area is a smooth law).

use super::engine::{ChamberModel, Operating, Outputs, Supply};
use super::kit::{halving, root, Failure, Newton};
use crate::craft_model::build::Built;
use crate::craft_model::load::Library;
use crate::craft_model::network::{Element, Network, Owner};
use crate::craft_model::param::Value;
use crate::craft_model::types::Domain;
use crate::math::{pow, PI};
use crate::props::{self, mix, Fluid, Props};

/// The fluid network's lattice spacing: the vessel's live tick (s).
pub const TICK: f64 = 0.02;

/// Every element model the fluid solver knows: the contract with the craft
/// model's data (`data/craft_model/`, the fixture). A model not listed here
/// makes [`FluidNet::new`] fail and the contract test name it.
pub const MODELS: &[&str] = &[
    "volume",
    "tank_compartment",
    "gas_volume",
    "line",
    "valve",
    "orifice",
    "regulator",
    "relief",
    "vent",
    "cold_gas_thruster",
    "chamber",
    "pressure_tap",
    "port.fluid",
];

/// Pressure below which an orifice's law turns laminar (Pa), so Newton has a
/// slope at zero flow (guessed; spike 3).
const P_LAM: f64 = 1.0e3;
/// Wall roughness of drawn tubing (m, E).
const ROUGHNESS: f64 = 1.5e-6;
/// An open valve's discharge coefficient on its bore (E: a full-bore ball valve).
pub const CD_VALVE: f64 = 0.9;

/// One element's sizes and settings.
pub enum Spec {
    /// A tank compartment or a gas bottle: volume (m³), its liquid (a table
    /// name; `None` for a gas-only volume), the liquid column's cross-section
    /// for the head at the outlet (m²; 0 for none).
    Volume {
        volume: f64,
        liquid: Option<String>,
        area: f64,
    },
    /// A line: length and bore (m), and the drop from its first terminal to
    /// its second along the acceleration (m).
    Line {
        length: f64,
        diameter: f64,
        dz: f64,
    },
    /// A commanded valve: bore (m) and discharge coefficient; its position is
    /// in the state.
    Valve {
        diameter: f64,
        cd: f64,
    },
    Orifice {
        cda: f64,
    },
    /// A pressure regulator: set point and band (Pa) on its outlet, its full
    /// effective area (m²).
    Regulator {
        set: f64,
        band: f64,
        cda: f64,
    },
    /// A relief valve to ambient (one terminal) or to its second terminal:
    /// cracking and full-open pressures (Pa), full area (m²).
    Relief {
        crack: f64,
        full: f64,
        cda: f64,
    },
    /// A commanded vent (one terminal: to ambient).
    Vent {
        cda: f64,
    },
    /// An engine: its injector's effective areas and the model behind the
    /// engine boundary.
    Chamber {
        model: Box<dyn ChamberModel>,
        cda_ox: f64,
        cda_fuel: f64,
    },
    /// A sensor's tap: no flow.
    Tap,
    /// A joined port pair: ideal (its nets merge).
    Ideal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Port {
    Liquid,
    Gas,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Law {
    Line { area: f64, inertance: f64, length: f64, diameter: f64, dz: f64 },
    Valve { area: f64 },
    Orifice { cda: f64 },
    Regulator { set: f64, band: f64, cda: f64 },
    Relief { crack: f64, full: f64, cda: f64 },
    Vent { cda: f64 },
}

/// A link between two hubs (`AMBIENT` for overboard).
#[derive(Clone, Debug)]
struct Link {
    element: u32,
    law: Law,
    ends: [usize; 2],
    /// Its mass flow's unknown.
    var: Option<usize>,
}

const AMBIENT: usize = usize::MAX;

#[derive(Clone, Debug)]
struct Volume {
    element: u32,
    volume: f64,
    liquid: Option<usize>,
    area: f64,
    /// Its first unknown.
    var: usize,
}

struct Chamber {
    element: u32,
    model: Box<dyn ChamberModel>,
    cda: [f64; 2],
    /// The ox and fuel inlet hubs.
    inlets: [usize; 2],
    /// Its unknowns: Pc, then the ox and fuel injector flows.
    /// The propellants' reference enthalpies (J/kg): the combustion table's Δh = 0.
    h_ref: [f64; 2],
    var: usize,
}

#[derive(Clone, Copy, Debug, Default)]
struct Hub {
    volume: Option<(usize, Port)>,
    /// A junction's pressure unknown.
    var: Option<usize>,
    /// Where its fluid comes from (a volume's port), by topology.
    source: Option<(usize, Port)>,
}

/// The network: topology, sizes and models. Its state is a [`FluidState`].
pub struct FluidNet {
    props: &'static Props,
    /// The gas species every ullage carries (table ids, in table order).
    gases: Vec<usize>,
    hubs: Vec<Hub>,
    volumes: Vec<Volume>,
    links: Vec<Link>,
    chambers: Vec<Chamber>,
    n: usize,
    pub newton: Newton,
    /// Halvings allowed before a step fails.
    pub depth: u32,
}

/// A volume's warm start (the last converged closure).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Guess {
    pub p: f64,
    pub t_liquid: f64,
    pub t_gas: f64,
}

/// The network's state: everything a save holds.
#[derive(Clone, Debug, PartialEq)]
pub struct FluidState {
    /// Epoch (s) and the lattice's anchor.
    pub t: f64,
    pub anchor: f64,
    pub x: Vec<f64>,
    pub guess: Vec<Guess>,
    /// Each link's commanded position (0 shut, 1 open; valves and vents).
    pub position: Vec<f64>,
    /// Each chamber's ignition epoch, or `None` while unlit.
    pub lit: Vec<Option<f64>>,
    /// Mass each chamber has burned: (oxidizer, fuel) in kg; mass vented.
    pub burned: Vec<[f64; 2]>,
    pub vented: f64,
    pub steps: u64,
    pub iterations: u64,
}

/// The surroundings over a step (held): the acceleration along the tanks'
/// axis (m/s², pushing liquid towards the outlets) and the ambient pressure.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Env {
    pub accel: f64,
    pub p_ambient: f64,
}

/// A volume's initial contents.
#[derive(Clone, Debug, PartialEq)]
pub struct Fill {
    /// Liquid mass (kg) at temperature (K).
    pub liquid: f64,
    pub t_liquid: f64,
    /// Ullage pressure (Pa) and temperature (K), and its gas (a table name).
    pub p: f64,
    pub t_gas: f64,
    pub gas: String,
}

/// An event located inside a step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// A volume's liquid mass fell to the watched level.
    LiquidLow { volume: usize },
}

/// One volume's closure: its pressure and phases.
#[derive(Clone, Copy, Debug, Default)]
struct Closure {
    p: f64,
    t_l: f64,
    t_g: f64,
    v_l: f64,
    rho_l: f64,
    h_l: f64,
    m_g: f64,
    rho_g: f64,
    h_g: f64,
    /// Ullage mixture gas constant and γ (ideal, from the species' molar
    /// masses and their ideal γ, for the choked-flow cap).
    r_g: f64,
    gamma: f64,
}

/// What one hub carries downstream.
#[derive(Clone, Copy, Debug)]
struct Carried {
    port: Port,
    /// The source volume (its ullage's fractions for gas).
    volume: usize,
    rho: f64,
    h: f64,
}

/// Fluxes being summed: per unknown, per junction, overboard.
struct Acc {
    rate: Vec<f64>,
    balance: Vec<f64>,
    vent: f64,
}

/// The fluxes at one state.
struct Flows {
    closure: Vec<Closure>,
    hub_p: Vec<f64>,
    link: Vec<f64>,
    /// Each chamber's (ox, fuel) injector flows and its operating point.
    inj: Vec<[f64; 2]>,
    op: Vec<Operating>,
    /// Per volume: d/dt of each unknown (in its layout), from the fluxes.
    rate: Vec<f64>,
    /// Per junction hub: inflow minus outflow (kg/s).
    balance: Vec<f64>,
    /// Each orifice-like unknown's law residual (Pa), by unknown.
    law: Vec<f64>,
    vent: f64,
}

/// Ideal γ of the species a table holds (for the choked-flow cap only):
/// monatomic helium, diatomic nitrogen and oxygen near room temperature.
fn ideal_gamma(name: &str) -> f64 {
    match name {
        "helium" => 5.0 / 3.0,
        _ => 1.4,
    }
}

/// An orifice's residual in its flow ṁ (the flow is an unknown, so Newton
/// sees a polynomial, not a square root): ṁ·(|ṁ| + ṁ_lam) − 2ρA²·Δp, with
/// ṁ_lam = A·√(2ρ·P_LAM) (laminar near zero) plus a floor that keeps a slope
/// when the orifice is shut (A = 0 gives zero flow). A gas's Δp is clamped
/// at the drop that chokes it (the flow is then independent of downstream).
/// No division, so a vanishing area stays finite; the kit equilibrates rows.
fn orifice(m: f64, a: f64, rho: f64, dp: f64, gas: Option<(f64, f64, f64)>) -> f64 {
    let a = a.max(0.0);
    let den = 2.0 * rho * a * a;
    let m_lam = a * (2.0 * rho * P_LAM).sqrt() + 1e-9;
    let dp = match gas {
        Some((p_up, rt, gamma)) => {
            let k = pow(2.0 / (gamma + 1.0), (gamma + 1.0) / (2.0 * (gamma - 1.0)));
            let choked = a * p_up * (gamma / rt).sqrt() * k;
            // ṁ_c² = den·Δp_c.
            let dp_c = if den > 0.0 { choked * choked / den } else { 0.0 };
            dp.clamp(-dp_c, dp_c)
        }
        None => dp,
    };
    m * (m.abs() + m_lam) - den * dp
}

/// A one-way device's opening factor: 0 against the flow, 1 with it, a smooth
/// step of width P_LAM about zero.
fn one_way(dp: f64) -> f64 {
    0.5 * (1.0 + dp / (dp * dp + P_LAM * P_LAM).sqrt())
}

/// Hubs: nets merged through ideal links (joined port pairs), numbered by
/// their first net; and each net's hub.
fn merge_hubs(net: &Network, specs: &[Spec]) -> (Vec<Hub>, Vec<usize>) {
    let mut uf = crate::craft_model::network::UnionFind::new(net.nets.len());
    for (e, s) in net.elements.iter().zip(specs) {
        if let (Spec::Ideal, 2) = (s, e.terminals.len()) {
            uf.join(e.terminals[0].1 as usize, e.terminals[1].1 as usize);
        }
    }
    let mut hub_of = vec![usize::MAX; net.nets.len()];
    let mut root_hub = vec![usize::MAX; net.nets.len()];
    let mut hubs = Vec::new();
    for n in 0..net.nets.len() {
        let r = uf.find(n);
        if root_hub[r] == usize::MAX {
            root_hub[r] = hubs.len();
            hubs.push(Hub::default());
        }
        hub_of[n] = root_hub[r];
    }
    (hubs, hub_of)
}

/// Gives each hub without a volume a pressure unknown (from `n`), then each
/// hub its source by topology: from the volumes' ports through links, in
/// index order, breadth first; the first source to reach a hub owns it.
fn finish_hubs(hubs: &mut [Hub], links: &[Link], n: &mut usize) {
    for h in hubs.iter_mut() {
        if h.volume.is_none() {
            h.var = Some(*n);
            *n += 1;
        }
    }
    let mut queue: std::collections::VecDeque<usize> = std::collections::VecDeque::new();
    for (i, h) in hubs.iter_mut().enumerate() {
        if let Some(v) = h.volume {
            h.source = Some(v);
            queue.push_back(i);
        }
    }
    while let Some(i) = queue.pop_front() {
        let src = hubs[i].source;
        for l in links {
            for (a, b) in [(l.ends[0], l.ends[1]), (l.ends[1], l.ends[0])] {
                if a == i && b != AMBIENT && hubs[b].source.is_none() {
                    hubs[b].source = src;
                    queue.push_back(b);
                }
            }
        }
    }
}

/// The reference enthalpy (J/kg) of fluid `f` at the combustion table's
/// reactant temperature `t`: the liquid at its saturation pressure, at least
/// one atmosphere.
fn h_ref(props: &Props, f: usize, t: f64) -> f64 {
    let fl = &props.fluids[f];
    let p = fl.sat(t).p.max(101_325.0);
    let l = fl.liquid(t, p);
    l.u + p / l.rho
}

impl FluidNet {
    /// Builds the solver's network from a Fluids netlist and one spec per
    /// element (in element order).
    pub fn new(net: &Network, specs: Vec<Spec>, props: &'static Props) -> Result<FluidNet, String> {
        if net.domain != Domain::Fluids || specs.len() != net.elements.len() {
            return Err("a Fluids network and one spec per element".into());
        }
        let gases: Vec<usize> = (0..props.fluids.len()).filter(|&i| props.fluids[i].has_gas()).collect();
        let (mut hubs, hub_of) = merge_hubs(net, &specs);
        let hub = |e: &Element, k: usize| hub_of[e.terminals[k].1 as usize];
        let mut n = 0;
        let (mut volumes, mut links, mut chambers) = (Vec::new(), Vec::new(), Vec::new());
        let mut specs = specs;
        for (ei, (e, s)) in net.elements.iter().zip(specs.drain(..)).enumerate() {
            let ei = ei as u32;
            let two = || -> Result<[usize; 2], String> {
                match e.terminals.len() {
                    2 => Ok([hub(e, 0), hub(e, 1)]),
                    1 => Ok([hub(e, 0), AMBIENT]),
                    _ => Err(format!("{}: a link needs one or two terminals", e.name)),
                }
            };
            match s {
                Spec::Volume { volume, liquid, area } => {
                    let liquid = match liquid {
                        Some(l) => Some(props.fluid_id(&l).ok_or_else(|| format!("{}: no table for {l}", e.name))?),
                        None => None,
                    };
                    let v = volumes.len();
                    for (k, (term, _)) in e.terminals.iter().enumerate() {
                        let port = if term == "outlet" && liquid.is_some() { Port::Liquid } else { Port::Gas };
                        let h = &mut hubs[hub(e, k)];
                        match h.volume {
                            Some((w, _)) if w != v => {
                                return Err(format!("{}: two volumes on one net (join them with a line)", e.name))
                            }
                            Some((_, Port::Liquid)) => {}
                            _ => h.volume = Some((v, port)),
                        }
                    }
                    let size = if liquid.is_some() { 2 } else { 0 } + gases.len() + 1;
                    volumes.push(Volume { element: ei, volume, liquid, area, var: n });
                    n += size;
                }
                Spec::Line { length, diameter, dz } => {
                    let area = 0.25 * PI * diameter * diameter;
                    let law = Law::Line { area, inertance: length / area, length, diameter, dz };
                    links.push(Link { element: ei, law, ends: two()?, var: Some(n) });
                    n += 1;
                }
                Spec::Valve { diameter, cd } => {
                    let law = Law::Valve { area: cd * 0.25 * PI * diameter * diameter };
                    links.push(Link { element: ei, law, ends: two()?, var: Some(n) });
                    n += 1;
                }
                Spec::Orifice { cda } => {
                    links.push(Link { element: ei, law: Law::Orifice { cda }, ends: two()?, var: Some(n) });
                    n += 1;
                }
                Spec::Regulator { set, band, cda } => {
                    links.push(Link {
                        element: ei,
                        law: Law::Regulator { set, band, cda },
                        ends: two()?,
                        var: Some(n),
                    });
                    n += 1;
                }
                Spec::Relief { crack, full, cda } => {
                    links.push(Link { element: ei, law: Law::Relief { crack, full, cda }, ends: two()?, var: Some(n) });
                    n += 1;
                }
                Spec::Vent { cda } => {
                    links.push(Link { element: ei, law: Law::Vent { cda }, ends: two()?, var: Some(n) });
                    n += 1;
                }
                Spec::Chamber { model, cda_ox, cda_fuel } => {
                    let term = |name: &str, k: usize| {
                        e.terminals
                            .iter()
                            .position(|t| t.0 == name)
                            .unwrap_or(k)
                            .min(e.terminals.len().saturating_sub(1))
                    };
                    if e.terminals.len() != 2 {
                        return Err(format!("{}: a chamber needs ox_in and fuel_in", e.name));
                    }
                    let inlets = [hub(e, term("ox_in", 0)), hub(e, term("fuel_in", 1))];
                    let (ox, fu) = model.propellants();
                    let fid = |s: &str| props.fluid_id(s).ok_or_else(|| format!("{}: no table for {s}", e.name));
                    let fluids = [fid(ox)?, fid(fu)?];
                    let table = props.combustion(ox, fu).ok_or_else(|| format!("{}: no combustion table", e.name))?;
                    let h_ref = [
                        h_ref(props, fluids[0], table.header.ox_ref_t),
                        h_ref(props, fluids[1], table.header.fuel_ref_t),
                    ];
                    chambers.push(Chamber { element: ei, model, cda: [cda_ox, cda_fuel], inlets, h_ref, var: n });
                    n += 3;
                }
                Spec::Tap | Spec::Ideal => {}
            }
        }
        finish_hubs(&mut hubs, &links, &mut n);
        Ok(FluidNet { props, gases, hubs, volumes, links, chambers, n, newton: Newton::default(), depth: 4 })
    }

    pub fn unknowns(&self) -> usize {
        self.n
    }

    /// Each unknown's name (element and quantity), for diagnostics.
    pub fn unknown_names(&self, net: &Network) -> Vec<String> {
        let mut out = vec![String::new(); self.n];
        let name = |e: u32| net.elements[e as usize].name.clone();
        for v in &self.volumes {
            if v.liquid.is_some() {
                out[v.var] = format!("{} liquid mass", name(v.element));
                out[v.var + 1] = format!("{} liquid energy", name(v.element));
            }
            let o = self.gas_slot(v);
            for (k, &g) in self.gases.iter().enumerate() {
                out[o + k] = format!("{} {} mass", name(v.element), self.props.fluids[g].name);
            }
            out[o + self.gases.len()] = format!("{} gas energy", name(v.element));
        }
        for l in &self.links {
            if let Some(i) = l.var {
                out[i] = format!("{} flow", name(l.element));
            }
        }
        for c in &self.chambers {
            out[c.var] = format!("{} Pc", name(c.element));
            out[c.var + 1] = format!("{} ox injector flow", name(c.element));
            out[c.var + 2] = format!("{} fuel injector flow", name(c.element));
        }
        for (hi, h) in self.hubs.iter().enumerate() {
            if let Some(i) = h.var {
                out[i] = format!("junction {hi} pressure");
            }
        }
        out
    }

    fn gas_slot(&self, v: &Volume) -> usize {
        v.var + if v.liquid.is_some() { 2 } else { 0 }
    }

    /// The index of the element named `name`'s link (for orders), if any.
    pub fn link(&self, net: &Network, name: &str) -> Option<usize> {
        let e = net.element(name)?;
        self.links.iter().position(|l| l.element == e)
    }

    /// The index of the volume of element `name`.
    pub fn volume(&self, net: &Network, name: &str) -> Option<usize> {
        let e = net.element(name)?;
        self.volumes.iter().position(|v| v.element == e)
    }

    pub fn chamber(&self, net: &Network, name: &str) -> Option<usize> {
        let e = net.element(name)?;
        self.chambers.iter().position(|c| c.element == e)
    }

    /// The initial state: each volume's contents (`None`: empty), every
    /// commanded link shut, every chamber unlit, at epoch `t`.
    pub fn initial(&self, t: f64, fills: &[Option<Fill>]) -> Result<FluidState, String> {
        let mut x = vec![0.0; self.n];
        let mut guess = vec![Guess::default(); self.volumes.len()];
        for (vi, v) in self.volumes.iter().enumerate() {
            let Some(f) = fills.get(vi).cloned().flatten() else {
                guess[vi] = Guess { p: 0.0, t_liquid: 290.0, t_gas: 290.0 };
                continue;
            };
            let mut v_l = 0.0;
            if let Some(l) = v.liquid {
                let fl = &self.props.fluids[l];
                let liq = fl.liquid(f.t_liquid, f.p);
                v_l = f.liquid / liq.rho;
                x[v.var] = f.liquid;
                x[v.var + 1] = f.liquid * liq.u;
            }
            let v_g = v.volume - v_l;
            if v_g <= 0.0 {
                return Err(format!("volume {vi}: the liquid fills it"));
            }
            let gid = self.props.fluid_id(&f.gas).ok_or_else(|| format!("no table for {}", f.gas))?;
            let k = self.gases.iter().position(|&g| g == gid).ok_or_else(|| format!("{} is not a gas", f.gas))?;
            let fg = &self.props.fluids[gid];
            // ρ at (p, T) by Newton on p(T, ρ) from the ideal gas.
            let r_spec = 8.314_462_618 / fg.molar_mass;
            let mut rho = f.p / (r_spec * f.t_gas);
            for _ in 0..props::FLASH_ITERS {
                let g = fg.gas(f.t_gas, rho);
                rho -= (g.p - f.p) / g.dp_drho;
            }
            let o = self.gas_slot(v);
            x[o + k] = rho * v_g;
            x[o + self.gases.len()] = rho * v_g * fg.gas(f.t_gas, rho).u;
            guess[vi] = Guess { p: f.p, t_liquid: f.t_liquid, t_gas: f.t_gas };
        }
        let mut s = FluidState {
            t,
            anchor: t,
            x,
            guess,
            position: vec![0.0; self.links.len()],
            lit: vec![None; self.chambers.len()],
            burned: vec![[0.0; 2]; self.chambers.len()],
            vented: 0.0,
            steps: 0,
            iterations: 0,
        };
        // Junction pressures start at the lowest pressure of the volumes one
        // link away (a manifold after a regulator sits at its tanks'); flows
        // at rest.
        let fl = self.flows(&s.x, &s, Env::default(), true);
        for (hi, h) in self.hubs.iter().enumerate() {
            let Some(var) = h.var else { continue };
            let mut p = f64::INFINITY;
            for l in &self.links {
                for (a, b) in [(l.ends[0], l.ends[1]), (l.ends[1], l.ends[0])] {
                    if a == hi && b != AMBIENT {
                        if let Some((v, _)) = self.hubs[b].volume {
                            p = p.min(fl.closure[v].p);
                        }
                    }
                }
            }
            s.x[var] = if p.is_finite() { p } else { h.source.map(|(v, _)| fl.closure[v].p).unwrap_or(0.0) };
        }
        for c in &self.chambers {
            s.x[c.var] = 0.0;
        }
        Ok(s)
    }

    /// One volume's closure from its unknowns: the liquid at the shared
    /// pressure, the ullage in what the liquid leaves (fixed iteration counts,
    /// warm started from `g`; `cold` runs the full counts).
    fn closure(&self, v: &Volume, x: &[f64], g: Guess, cold: bool) -> Closure {
        let (outer, inner) = if cold { (6, props::FLASH_ITERS) } else { (6, 8) };
        let o = self.gas_slot(v);
        let ng = self.gases.len();
        let m_g: f64 = (0..ng).map(|k| x[o + k]).fold(0.0, |a, b| a + b);
        let u_g = x[o + ng];
        let mut c = Closure { p: g.p, t_l: g.t_liquid, t_g: g.t_gas, m_g, ..Closure::default() };
        let (m_l, u_l) = if v.liquid.is_some() { (x[v.var], x[v.var + 1]) } else { (0.0, 0.0) };
        for _ in 0..outer {
            if let (Some(l), true) = (v.liquid, m_l > 0.0) {
                let fl = &self.props.fluids[l];
                c.t_l = fl.liquid_t(c.p, u_l / m_l, c.t_l, inner);
                let liq = fl.liquid(c.t_l, c.p);
                c.rho_l = liq.rho;
                c.v_l = m_l / liq.rho;
            }
            let v_g = (v.volume - c.v_l).max(1e-6 * v.volume);
            if m_g > 0.0 {
                let species: Vec<(&Fluid, f64)> =
                    (0..ng).map(|k| (&self.props.fluids[self.gases[k]], x[o + k] / v_g)).collect();
                let (t, p, _) = mix(&species, u_g / v_g, c.t_g, inner);
                c.t_g = t;
                c.p = p;
            } else {
                c.p = 0.0;
            }
        }
        let v_g = (v.volume - c.v_l).max(1e-6 * v.volume);
        if let Some(l) = v.liquid {
            let liq = self.props.fluids[l].liquid(c.t_l, c.p);
            c.rho_l = liq.rho;
            c.h_l = liq.u + c.p / liq.rho;
        }
        if m_g > 0.0 {
            c.rho_g = m_g / v_g;
            c.h_g = (u_g + c.p * v_g) / m_g;
            let (mut r, mut cp) = (0.0, 0.0);
            for k in 0..ng {
                let f = &self.props.fluids[self.gases[k]];
                let (y, rs) = (x[o + k] / m_g, 8.314_462_618 / f.molar_mass);
                let gam = ideal_gamma(&f.name);
                r += y * rs;
                cp += y * gam * rs / (gam - 1.0);
            }
            c.r_g = r;
            c.gamma = cp / (cp - r);
        }
        c
    }

    /// Each hub's pressure: its volume's (plus the liquid head at an
    /// outlet), or its junction unknown.
    fn hub_pressures(&self, x: &[f64], closure: &[Closure], env: Env) -> Vec<f64> {
        self.hubs
            .iter()
            .map(|h| match (h.volume, h.var) {
                (Some((v, Port::Liquid)), _) => {
                    let (c, vol) = (&closure[v], &self.volumes[v]);
                    let head = if vol.area > 0.0 { c.rho_l * env.accel * c.v_l / vol.area } else { 0.0 };
                    c.p + head
                }
                (Some((v, Port::Gas)), _) => closure[v].p,
                (None, Some(var)) => x[var],
                _ => 0.0,
            })
            .collect()
    }

    /// What hub `h` carries: its source volume's liquid or ullage; a gas at a
    /// junction scaled to the junction's pressure (isothermal, ideal).
    fn carried(&self, h: usize, closure: &[Closure], hub_p: &[f64]) -> Option<Carried> {
        if h == AMBIENT {
            return None;
        }
        let (v, port) = self.hubs[h].source?;
        let c = &closure[v];
        Some(match port {
            Port::Liquid => Carried { port, volume: v, rho: c.rho_l, h: c.h_l },
            Port::Gas => {
                let k = if c.p > 0.0 && self.hubs[h].volume.is_none() { hub_p[h].max(0.0) / c.p } else { 1.0 };
                Carried { port, volume: v, rho: c.rho_g * k, h: c.h_g }
            }
        })
    }

    /// Moves `m` kg/s carrying `what` out of hub `from` into hub `to`: into
    /// the volumes' rates, the junctions' balances, or overboard.
    #[allow(clippy::too_many_arguments)]
    fn transfer(&self, acc: &mut Acc, x: &[f64], closure: &[Closure], from: usize, to: usize, m: f64, what: &Carried) {
        let ng = self.gases.len();
        for (h, sign) in [(from, -1.0), (to, 1.0)] {
            if h == AMBIENT {
                if sign > 0.0 {
                    acc.vent += m;
                }
                continue;
            }
            let Some((v, _)) = self.hubs[h].volume else {
                acc.balance[h] += sign * m;
                continue;
            };
            let vol = &self.volumes[v];
            match (what.port, vol.liquid) {
                (Port::Liquid, Some(_)) => {
                    acc.rate[vol.var] += sign * m;
                    acc.rate[vol.var + 1] += sign * m * what.h;
                }
                (Port::Gas, _) => {
                    let (so, mg) = (self.gas_slot(&self.volumes[what.volume]), closure[what.volume].m_g);
                    let o = self.gas_slot(vol);
                    for k in 0..ng {
                        let y = if mg > 0.0 { x[so + k] / mg } else { 0.0 };
                        acc.rate[o + k] += sign * m * y;
                    }
                    acc.rate[o + ng] += sign * m * what.h;
                }
                (Port::Liquid, None) => {}
            }
        }
    }

    /// Every flux at the state `x` (the step's guesses and positions from `s`).
    fn flows(&self, x: &[f64], s: &FluidState, env: Env, cold: bool) -> Flows {
        let closure: Vec<Closure> =
            self.volumes.iter().zip(&s.guess).map(|(v, g)| self.closure(v, x, *g, cold)).collect();
        let hub_p = self.hub_pressures(x, &closure, env);
        let p_at = |h: usize| if h == AMBIENT { env.p_ambient } else { hub_p[h] };
        let mut acc = Acc { rate: vec![0.0; self.n], balance: vec![0.0; self.hubs.len()], vent: 0.0 };
        let mut link = vec![0.0; self.links.len()];
        let mut law = vec![0.0; self.n];
        for (li, l) in self.links.iter().enumerate() {
            let [a, b] = l.ends;
            let (pa, pb) = (p_at(a), p_at(b));
            let var = l.var.expect("every link has a flow");
            let m = x[var];
            link[li] = m;
            let (ca, cb) = (self.carried(a, &closure, &hub_p), self.carried(b, &closure, &hub_p));
            let Some(up) = (if m >= 0.0 { ca.or(cb) } else { cb.or(ca) }) else {
                law[var] = m;
                continue;
            };
            let gas = match up.port {
                Port::Gas => {
                    let c = &closure[up.volume];
                    let t_up = if c.t_g > 0.0 { c.t_g } else { 290.0 };
                    Some((pa.max(pb), c.r_g * t_up, c.gamma))
                }
                Port::Liquid => None,
            };
            let dp = pa - pb;
            let area = match l.law {
                Law::Line { .. } => None,
                Law::Valve { area } => Some(area * s.position[li]),
                Law::Vent { cda } => Some(cda * s.position[li]),
                Law::Orifice { cda } => Some(cda),
                Law::Regulator { set, band, cda } => {
                    let open = 1.0 - 1.0 / (crate::math::exp(2.0 * (set - pb) / band) + 1.0);
                    Some(cda * open * one_way(dp))
                }
                Law::Relief { crack, full, cda } => {
                    let s = ((pa - crack) / (full - crack)).clamp(0.0, 1.0);
                    Some(cda * s * s * (3.0 - 2.0 * s) * one_way(dp))
                }
            };
            // A shut valve or vent passes nothing: m = 0 exactly. Its area is
            // its commanded position's, held over the step, so this is not a
            // switch inside Newton; the polynomial law there would converge
            // only linearly (it halves m each iteration from the open flow).
            let shut = matches!(l.law, Law::Valve { .. } | Law::Vent { .. }) && area == Some(0.0);
            if shut {
                law[var] = m;
            } else if let Some(area) = area {
                law[var] = orifice(m, area, up.rho, dp, gas);
            }
            self.transfer(&mut acc, x, &closure, a, b, m, &up);
        }
        let mut inj = vec![[0.0; 2]; self.chambers.len()];
        let mut op = vec![Operating::default(); self.chambers.len()];
        for (ci, c) in self.chambers.iter().enumerate() {
            let pc = x[c.var];
            let mut sup = [Supply::default(); 2];
            for k in 0..2 {
                let h = c.inlets[k];
                let var = c.var + 1 + k;
                let m = x[var];
                let Some(up) = self.carried(h, &closure, &hub_p) else {
                    law[var] = m;
                    continue;
                };
                // Smooth through zero (no clip), so Newton keeps a slope; a
                // converged backflow would show as negative burned mass.
                law[var] = orifice(m, c.cda[k], up.rho, hub_p[h] - pc, None);
                inj[ci][k] = m;
                sup[k] = Supply { mdot: m, dh: up.h - c.h_ref[k] };
                self.transfer(&mut acc, x, &closure, h, AMBIENT, m, &up);
            }
            acc.vent -= inj[ci][0] + inj[ci][1];
            let t_lit = s.lit[ci].map(|t0| s.t - t0).unwrap_or(0.0);
            op[ci] = Operating { pc, ox: sup[0], fuel: sup[1], p_ambient: env.p_ambient, t_lit };
        }
        Flows { closure, hub_p, link, law, inj, op, rate: acc.rate, balance: acc.balance, vent: acc.vent }
    }

    /// Unknown scales for Newton's update test, from the step's start.
    fn scales(&self, x0: &[f64]) -> Vec<f64> {
        let mut sc = vec![1.0; self.n];
        for v in &self.volumes {
            let o = self.gas_slot(v);
            if v.liquid.is_some() {
                sc[v.var] = x0[v.var].abs().max(1e-3);
                sc[v.var + 1] = x0[v.var + 1].abs().max(1e3 * sc[v.var]);
            }
            let mg: f64 = (0..self.gases.len()).map(|k| x0[o + k]).fold(0.0, |a, b| a + b).max(1e-6);
            for k in 0..self.gases.len() {
                sc[o + k] = mg;
            }
            sc[o + self.gases.len()] = x0[o + self.gases.len()].abs().max(1e3 * mg);
        }
        for l in &self.links {
            if let Some(i) = l.var {
                sc[i] = x0[i].abs().max(1e-2);
            }
        }
        for c in &self.chambers {
            sc[c.var + 1] = x0[c.var + 1].abs().max(1e-2);
            sc[c.var + 2] = x0[c.var + 2].abs().max(1e-2);
        }
        for h in &self.hubs {
            if let Some(i) = h.var {
                sc[i] = x0[i].abs().max(1e4);
            }
        }
        for c in &self.chambers {
            sc[c.var] = x0[c.var].abs().max(1e5);
        }
        sc
    }

    /// The backward-Euler residual of a step of `h` from `x0` at `x1`.
    #[allow(clippy::too_many_arguments)]
    fn residual(&self, x0: &[f64], c0: &[Closure], x1: &[f64], s: &FluidState, h: f64, env: Env, r: &mut [f64]) {
        let f = self.flows(x1, s, env, false);
        // Conserved unknowns: x1 − x0 − h·rate (+ the work of the moving split).
        for i in 0..self.n {
            r[i] = x1[i] - x0[i] - h * f.rate[i];
        }
        for (vi, v) in self.volumes.iter().enumerate() {
            let (c1, c0) = (&f.closure[vi], &c0[vi]);
            let dv_l = c1.v_l - c0.v_l;
            let o = self.gas_slot(v);
            if v.liquid.is_some() {
                r[v.var + 1] += c1.p * dv_l;
            }
            r[o + self.gases.len()] -= c1.p * dv_l;
        }
        for (li, l) in self.links.iter().enumerate() {
            let (Some(i), Law::Line { area, inertance, length, diameter, dz }) = (l.var, l.law) else { continue };
            let [a, b] = l.ends;
            let (pa, pb) = (f.hub_p[a], if b == AMBIENT { env.p_ambient } else { f.hub_p[b] });
            let m = x1[i];
            let src = if m >= 0.0 { a } else { b };
            let (rho, mu) = match (src != AMBIENT).then(|| self.hubs[src].source).flatten() {
                Some((v, Port::Liquid)) => {
                    let c = &f.closure[v];
                    let fl = &self.props.fluids[self.volumes[v].liquid.expect("liquid")];
                    (c.rho_l, fl.sat(c.t_l).mu_l)
                }
                Some((v, Port::Gas)) => (f.closure[v].rho_g.max(1e-6), 2e-5),
                None => (1.0, 1e-3),
            };
            // Friction: the laminar drop plus Haaland's turbulent factor at an
            // effective Re = √(Re² + 3000²), smooth through transition (E).
            let re0 = m.abs() * diameter / (area * mu);
            let re = (re0 * re0 + 9.0e6).sqrt();
            let rr = ROUGHNESS / diameter / 3.7;
            let lg = crate::math::log10(pow(rr, 1.11) + 6.9 / re);
            let ft = 1.0 / (1.8 * lg * 1.8 * lg);
            let dp_f = ft * length / diameter * m * m.abs() / (2.0 * rho * area * area)
                + 32.0 * mu * length * m / (rho * area * diameter * diameter);
            r[i] = (m - x0[i]) - h / inertance * (pa - pb + rho * env.accel * dz - dp_f);
            let _ = li;
        }
        for l in &self.links {
            if let (Some(i), false) = (l.var, matches!(l.law, Law::Line { .. })) {
                r[i] = f.law[i];
            }
        }
        for c in &self.chambers {
            r[c.var + 1] = f.law[c.var + 1];
            r[c.var + 2] = f.law[c.var + 2];
        }
        for (hi, hb) in self.hubs.iter().enumerate() {
            if let Some(i) = hb.var {
                r[i] = f.balance[hi];
            }
        }
        for (ci, c) in self.chambers.iter().enumerate() {
            let i = c.var;
            r[i] = match s.lit[ci] {
                Some(_) => {
                    let op = &f.op[ci];
                    (x1[i] * c.model.throat_area() - c.model.cstar(op) * op.mdot()) / c.model.throat_area()
                }
                None => x1[i] - env.p_ambient,
            };
        }
    }

    /// One backward-Euler step of `h` from `s` (no halving, no events).
    fn try_step(&self, s: &FluidState, h: f64, env: Env) -> Result<(FluidState, usize), Failure> {
        let x0 = s.x.clone();
        let c0: Vec<Closure> =
            self.volumes.iter().zip(&s.guess).map(|(v, g)| self.closure(v, &x0, *g, false)).collect();
        let scale = self.scales(&x0);
        let s_end = FluidState { t: s.t + h, ..s.clone() };
        let solved = self.newton.solve(&x0, &scale, |x1, r| self.residual(&x0, &c0, x1, &s_end, h, env, r))?;
        // Flux form: conserved unknowns from the converged fluxes.
        let f = self.flows(&solved.x, &s_end, env, false);
        let mut x = solved.x.clone();
        for v in &self.volumes {
            let o = self.gas_slot(v);
            let ng = self.gases.len();
            let mut idx: Vec<usize> = (o..o + ng + 1).collect();
            if v.liquid.is_some() {
                idx.extend([v.var, v.var + 1]);
            }
            for i in idx {
                x[i] = x0[i] + h * f.rate[i];
            }
        }
        for (vi, v) in self.volumes.iter().enumerate() {
            let dv_l = f.closure[vi].v_l - c0[vi].v_l;
            let p = f.closure[vi].p;
            if v.liquid.is_some() {
                x[v.var + 1] -= p * dv_l;
            }
            x[self.gas_slot(v) + self.gases.len()] += p * dv_l;
        }
        let mut out = s_end;
        out.x = x;
        for (g, c) in out.guess.iter_mut().zip(&f.closure) {
            *g = Guess { p: c.p, t_liquid: c.t_l, t_gas: c.t_g };
        }
        for (b, m) in out.burned.iter_mut().zip(&f.inj) {
            b[0] += h * m[0];
            b[1] += h * m[1];
        }
        out.vented += h * f.vent;
        out.steps += 1;
        out.iterations += solved.iterations as u64;
        Ok((out, solved.iterations))
    }

    /// A step of `h` with the halving rule.
    fn step(&self, s: &FluidState, h: f64, env: Env) -> Result<FluidState, Failure> {
        let mut last = Failure::Cap(0.0);
        let mut f = |hh: f64, st: &FluidState| match self.try_step(st, hh, env) {
            Ok((n, _)) => Some(n),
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
    /// the first watched event: `watch` lists (volume, liquid mass) levels.
    /// Returns the event and its epoch if one was met (the state is then at
    /// the event; the next call continues to the lattice point).
    pub fn advance(
        &self,
        s: &mut FluidState,
        t_end: f64,
        env: Env,
        watch: &[(usize, f64)],
    ) -> Result<Option<(Event, f64)>, Failure> {
        loop {
            let k = ((s.t - s.anchor) / TICK).floor() + 1.0;
            let mut next = s.anchor + k * TICK;
            // A cut left the state within round-off of a lattice point.
            if next - s.t < 1e-9 * TICK {
                next += TICK;
            }
            if next > t_end + 1e-9 * TICK {
                return Ok(None);
            }
            let n = self.step(s, next - s.t, env)?;
            // Events: a watched level crossed inside the step (liquid mass is
            // linear in θ on the step's interpolant).
            let mut first: Option<(f64, usize)> = None;
            for &(v, level) in watch {
                let i = self.volumes[v].var;
                let (g0, g1) = (s.x[i] - level, n.x[i] - level);
                if g0 > 0.0 && g1 <= 0.0 {
                    let th = root(g0, g1, 30, |th| g0 + th * (g1 - g0));
                    if first.is_none_or(|(t, _)| th < t) {
                        first = Some((th, v));
                    }
                }
            }
            match first {
                Some((th, v)) => {
                    let h = th * (next - s.t);
                    *s = self.step(s, h, env)?;
                    return Ok(Some((Event::LiquidLow { volume: v }, s.t)));
                }
                None => *s = n,
            }
        }
    }

    /// Steps to exactly `t` (lattice points, then a cut): for an order at `t`.
    pub fn cut(&self, s: &mut FluidState, t: f64, env: Env) -> Result<(), Failure> {
        self.advance(s, t, env, &[])?;
        if t - s.t > 1e-9 * TICK {
            *s = self.step(s, t - s.t, env)?;
        }
        Ok(())
    }

    /// Lights chamber `c` now. Newton's first guess for Pc: half the lower of
    /// its two inlets' pressures.
    pub fn ignite(&self, s: &mut FluidState, c: usize) {
        s.lit[c] = Some(s.t);
        let f = self.flows(&s.x, s, Env::default(), false);
        let ch = &self.chambers[c];
        s.x[ch.var] = 0.5 * f.hub_p[ch.inlets[0]].min(f.hub_p[ch.inlets[1]]);
    }

    /// Puts chamber `c` out now (a shutdown or a flame-out): its pressure
    /// follows the ambient's and it makes no thrust.
    pub fn extinguish(&self, s: &mut FluidState, c: usize) {
        s.lit[c] = None;
    }

    /// Each chamber's outputs at the state (thrust, Isp, plume), and its Pc.
    pub fn engines(&self, s: &FluidState, env: Env) -> Vec<(f64, Outputs)> {
        let f = self.flows(&s.x, s, env, false);
        self.chambers
            .iter()
            .enumerate()
            .map(|(ci, c)| {
                let out = if s.lit[ci].is_some() { c.model.outputs(&f.op[ci]) } else { Outputs::default() };
                (s.x[c.var], out)
            })
            .collect()
    }

    /// A volume's (liquid mass, gas mass per species, pressure, liquid T, gas T).
    pub fn contents(&self, s: &FluidState, v: usize) -> (f64, Vec<f64>, f64, f64, f64) {
        let vol = &self.volumes[v];
        let c = self.closure(vol, &s.x, s.guess[v], false);
        let o = self.gas_slot(vol);
        let liquid = if vol.liquid.is_some() { s.x[vol.var] } else { 0.0 };
        (liquid, (0..self.gases.len()).map(|k| s.x[o + k]).collect(), c.p, c.t_l, c.t_g)
    }

    /// Every volume's mass and energy (liquid and gas), summed in volume order.
    pub fn totals(&self, s: &FluidState) -> (f64, f64) {
        let (mut m, mut e) = (0.0, 0.0);
        for v in &self.volumes {
            let o = self.gas_slot(v);
            if v.liquid.is_some() {
                m += s.x[v.var];
                e += s.x[v.var + 1];
            }
            for k in 0..self.gases.len() {
                m += s.x[o + k];
            }
            e += s.x[o + self.gases.len()];
        }
        (m, e)
    }

    /// The total gas mass of species `name` in every volume.
    pub fn gas_total(&self, s: &FluidState, name: &str) -> f64 {
        let Some(id) = self.props.fluid_id(name) else { return 0.0 };
        let Some(k) = self.gases.iter().position(|&g| g == id) else { return 0.0 };
        self.volumes.iter().map(|v| s.x[self.gas_slot(v) + k]).fold(0.0, |a, b| a + b)
    }

    /// Each chamber's injector flows (oxidizer, fuel; kg/s) at the state.
    pub fn injector_flows(&self, s: &FluidState) -> Vec<[f64; 2]> {
        self.chambers.iter().map(|c| [s.x[c.var + 1], s.x[c.var + 2]]).collect()
    }

    /// The flows through each link (kg/s) at the state.
    pub fn link_flows(&self, s: &FluidState, env: Env) -> Vec<f64> {
        self.flows(&s.x, s, env, false).link
    }
}

/// A number from a built part's or component's parameters.
fn num(values: &crate::craft_model::param::Params, key: &str) -> Option<f64> {
    values.get(key).and_then(Value::num)
}

/// Reads each Fluids element's [`Spec`] from a built craft: tank volumes from
/// the shape builder, fluids and sizes from the parameters, an engine's
/// chamber from its geometry and rated values (each default labelled E).
/// Engines get the CEA placeholder (`net::engine::Cea`).
pub fn specs_from_built(built: &Built, lib: &Library, props: &'static Props) -> Result<Vec<Spec>, String> {
    use super::engine::{Cea, CeaDesign};
    let net = built.network(Domain::Fluids);
    let mut out = Vec::new();
    for e in &net.elements {
        let (part, values) = match e.owner {
            Owner::Part(p) => (p, &built.parts[p as usize].values),
            Owner::Component { part, index } => (part, &built.parts[part as usize].components[index as usize].values),
            Owner::Joint(_) => (0, &built.parts[0].values),
        };
        let bp = &built.parts[part as usize];
        let local = e.name.rsplit('/').next().unwrap_or(&e.name);
        let need = |k: &str| num(values, k).ok_or_else(|| format!("{}: no `{k}`", e.name));
        let spec = match e.model.as_str() {
            "volume" | "tank_compartment" | "gas_volume" => {
                // A part's compartment from its shape; a component's (a bottle)
                // from its `volume` parameter.
                let volume = match e.owner {
                    Owner::Part(_) => bp.shape.volumes.get(local).copied(),
                    _ => num(values, "volume"),
                }
                .ok_or_else(|| format!("{}: no volume", e.name))?;
                let text = |k: &str| match values.get(k) {
                    Some(Value::Text(t)) => Some(t.clone()),
                    _ => None,
                };
                let fluid = if e.model == "gas_volume" {
                    None
                } else {
                    text(&format!("{local}_fluid")).or_else(|| text("fluid"))
                };
                let liquid = match fluid.as_deref().and_then(props::table_name) {
                    Some(t) if props.fluid(t).is_some_and(Fluid::has_liquid) => Some(t.to_string()),
                    _ => None,
                };
                let area = num(&bp.values, "diameter").map(|d| 0.25 * PI * d * d).unwrap_or(0.0);
                Spec::Volume { volume, liquid, area }
            }
            "line" => Spec::Line { length: need("length")?, diameter: need("diameter")?, dz: 0.0 },
            "valve" => Spec::Valve { diameter: need("diameter")?, cd: CD_VALVE },
            "orifice" => Spec::Orifice { cda: need("cda")? },
            "regulator" => Spec::Regulator { set: need("set_pressure")?, band: 2e4, cda: need("cda")? },
            "relief" => {
                Spec::Relief { crack: need("crack_pressure")?, full: 1.1 * need("crack_pressure")?, cda: need("cda")? }
            }
            "vent" => Spec::Vent { cda: need("cda")? },
            // A cold-gas thruster: a commanded choked nozzle to ambient, its
            // throat from the rated thrust at a 1 MPa plenum and C_F 1.5 (E,
            // until the thruster's design gives its feed pressure).
            "cold_gas_thruster" => Spec::Vent { cda: need("thrust")? / (1.5 * 1.0e6) },
            "pressure_tap" => Spec::Tap,
            "port.fluid" => Spec::Ideal,
            "chamber" => {
                let text = |k: &str| match values.get(k) {
                    Some(Value::Text(t)) => props::table_name(t),
                    _ => None,
                };
                let (ox, fu) = (text("oxidizer"), text("fuel"));
                let table = match (ox, fu) {
                    (Some(o), Some(f)) => props.combustion(o, f),
                    _ => None,
                }
                .ok_or_else(|| format!("{}: no combustion table for its propellants", e.name))?;
                let design = lib.designs.get(&bp.design);
                let rated = |k: &str| design.and_then(|d| d.rated.get(k)).map(|r| r.value);
                let eta = rated("cstar_efficiency").unwrap_or(0.95); // E: typical, until the design says
                let cea = Cea::new(
                    CeaDesign {
                        throat_radius: need("throat_radius")?,
                        exit_radius: need("exit_radius")?,
                        nozzle_length: need("nozzle_length")?,
                        eta_cstar: eta,
                        model: crate::props::combustion::Model::Equilibrium,
                        start: vec![(0.0, 0.5), (0.1, 1.0)], // E: a stand-in start
                    },
                    table.clone(),
                );
                let of = num(values, "mixture_ratio").or(rated("mixture_ratio")).unwrap_or(2.3); // E
                                                                                                 // The rated thrust is the designer's target (vacuum or sea
                                                                                                 // level); the flow that gives it comes from the boundary.
                let (thrust, p_a) = match (rated("thrust_vac"), rated("thrust_sl")) {
                    (Some(f), _) => (f, 0.0),
                    (None, Some(f)) => (f, 101_325.0),
                    _ => return Err(format!("{}: no rated thrust", e.name)),
                };
                let mdot = rated_flow(&cea, thrust, p_a, of);
                let (cda_ox, cda_fuel) = size_injector(&cea, mdot, of, props);
                Spec::Chamber { model: Box::new(cea), cda_ox, cda_fuel }
            }
            other => return Err(format!("{}: model `{other}` is not one the fluid solver knows", e.name)),
        };
        out.push(spec);
    }
    Ok(out)
}

/// The flow (kg/s) at which `engine` gives `thrust` (N) at ambient `p_a` and
/// mixture ratio `of`, with Pc consistent with the flow (fixed-point, 12
/// steps): a design rated by thrust gets its flow from the engine boundary.
pub fn rated_flow(engine: &dyn ChamberModel, thrust: f64, p_a: f64, of: f64) -> f64 {
    let mut mdot = thrust / 3000.0;
    for _ in 0..12 {
        let mut op = Operating {
            pc: 1e6,
            ox: Supply { mdot: mdot * of / (1.0 + of), dh: 0.0 },
            fuel: Supply { mdot: mdot / (1.0 + of), dh: 0.0 },
            p_ambient: p_a,
            t_lit: 1e3,
        };
        for _ in 0..4 {
            op.pc = engine.cstar(&op) * mdot / engine.throat_area();
        }
        let f = engine.outputs(&op).thrust;
        if f > 0.0 {
            mdot *= thrust / f;
        }
    }
    mdot
}

/// An injector's effective areas (ox, fuel; m²) sized at a rated flow (kg/s)
/// and mixture ratio for a pressure drop of 20 % of the chamber pressure there
/// (E: Sutton & Biblarz's chugging margin, 0.15-0.2), with LOX at 90 K and the
/// fuel at 290 K.
pub fn size_injector(engine: &dyn ChamberModel, mdot: f64, of: f64, props: &Props) -> (f64, f64) {
    let probe = Operating {
        pc: 1e6,
        ox: Supply { mdot: mdot * of / (1.0 + of), dh: 0.0 },
        fuel: Supply { mdot: mdot / (1.0 + of), dh: 0.0 },
        p_ambient: 0.0,
        t_lit: 1e3,
    };
    let mut pc = 1e6;
    for _ in 0..8 {
        pc = engine.cstar(&Operating { pc, ..probe }) * mdot / engine.throat_area();
    }
    let dp = 0.2 * pc;
    let (ox, fu) = engine.propellants();
    let rho = |name: &str, t: f64| props.fluid(name).map(|f| f.liquid(t, pc).rho).unwrap_or(1000.0);
    (probe.ox.mdot / (2.0 * rho(ox, 90.0) * dp).sqrt(), probe.fuel.mdot / (2.0 * rho(fu, 290.0) * dp).sqrt())
}
