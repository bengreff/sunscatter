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
use super::turbo::{Drive, PumpMap, TurbineMap, TurbineState};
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
    "gas_generator",
    "pump",
    "turbine",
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
    /// its second along the acceleration (m). An `open` end (a duct's end
    /// joined to nothing) discharges overboard through the line's bore.
    Line {
        length: f64,
        diameter: f64,
        dz: f64,
        open: [bool; 2],
    },
    /// A commanded valve: bore (m), discharge coefficient, and the time its
    /// actuator takes to stroke from shut to open (s; 0 for at once). Its
    /// commanded position and its stroke are in the state.
    Valve {
        diameter: f64,
        cd: f64,
        stroke: f64,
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
    /// A cold-gas thruster (one terminal: its feed): a solenoid valve and an
    /// ideal nozzle of throat area `throat` (m²) and area ratio `eps`, at
    /// `at` pushing the craft along the unit `dir` (craft axes, from its
    /// component's place; `placed` false when the design gives none, then
    /// its part's origin and axis).
    Thruster {
        throat: f64,
        eps: f64,
        at: glam::DVec3,
        dir: glam::DVec3,
        placed: bool,
    },
    /// An engine or a gas generator: its injector's effective areas, the
    /// model behind the engine boundary, its design point. A chamber with an
    /// `out` terminal (a gas generator) sends its products there (to a
    /// turbine) instead of through a nozzle.
    Chamber {
        model: Box<dyn ChamberModel>,
        cda_ox: f64,
        cda_fuel: f64,
        design: Option<DesignPoint>,
    },
    /// A pump on a turbopump's shaft (`shaft`: the turbopump's part and
    /// component index, D146).
    Pump {
        shaft: (u32, u32),
        map: PumpMap,
    },
    /// A turbine on a turbopump's shaft: its design efficiency, power (W) and
    /// speed (rad/s), and the rotor's moment of inertia (kg·m²). Its exit
    /// nozzle is sized when the network is built, from the gas generator at
    /// its inlet (`turbo::TurbineMap::design`).
    Turbine {
        shaft: (u32, u32),
        eta: f64,
        power: f64,
        omega: f64,
        inertia: f64,
    },
    /// A sensor's tap: no flow.
    Tap,
    /// A joined port pair: ideal (its nets merge).
    Ideal,
}

/// A chamber's design point: chamber pressure (Pa), mixture ratio and total
/// flow (kg/s), as its design states them; its regenerative jacket there
/// (`net::jacket`): its drop (Pa; 0 for none), lumped into its fuel inlet,
/// the heat its coolant takes (W, Bartz) and its liner's hottest wall (K).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DesignPoint {
    pub pc: f64,
    pub of: f64,
    pub mdot: f64,
    pub jacket: f64,
    pub jacket_heat: f64,
    pub jacket_wall: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Port {
    Liquid,
    Gas,
    /// A gas generator's products (no volume holds them).
    Products,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Law {
    /// `vent`: one end overboard (an orifice of its bore, no inertance).
    Line {
        area: f64,
        inertance: f64,
        length: f64,
        diameter: f64,
        dz: f64,
        vent: bool,
    },
    Pump {
        shaft: usize,
        map: PumpMap,
    },
    /// `gg`: the chamber (a gas generator) at its inlet.
    Turbine {
        shaft: usize,
        map: TurbineMap,
        gg: usize,
    },
    Valve {
        area: f64,
        stroke: f64,
    },
    Orifice {
        cda: f64,
    },
    Regulator {
        set: f64,
        band: f64,
        cda: f64,
    },
    Relief {
        crack: f64,
        full: f64,
        cda: f64,
    },
    Vent {
        cda: f64,
    },
    /// `k`: its index among the thrusters (its place and nozzle there).
    Thruster {
        a_t: f64,
        k: usize,
    },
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
    /// The hub its products leave by (a gas generator's), if any.
    outlet: Option<usize>,
    design: Option<DesignPoint>,
    /// The propellants' reference enthalpies (J/kg): the combustion table's Δh = 0.
    h_ref: [f64; 2],
    /// Its unknowns: Pc, then the ox and fuel injector flows.
    var: usize,
}

/// A turbopump's shaft (D146: inside the component): its speed is an unknown.
#[derive(Clone, Debug)]
struct Shaft {
    key: (u32, u32),
    inertia: f64,
    omega_d: f64,
    var: usize,
}

/// Where a hub's fluid comes from, by topology.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Src {
    /// A volume's liquid or ullage.
    Volume(usize, Port),
    /// A gas generator's products, after the turbine link given (if any).
    Products(usize, Option<usize>),
}

#[derive(Clone, Copy, Debug, Default)]
struct Hub {
    volume: Option<(usize, Port)>,
    /// A junction's pressure unknown.
    var: Option<usize>,
    /// The chamber whose products leave by this hub (its pressure is Pc).
    chamber: Option<usize>,
    source: Option<Src>,
}

/// A cold-gas thruster's nozzle and place (craft axes).
#[derive(Clone, Copy, Debug, PartialEq)]
struct ThrusterInfo {
    link: usize,
    eps: f64,
    at: glam::DVec3,
    dir: glam::DVec3,
    placed: bool,
}

/// A cold-gas thruster's push at a state ([`FluidNet::pushes`]): what the
/// vessel adds to its forces and torques (FLIGHT's attitude holds).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Push {
    /// Its link (command it with [`FluidNet::fire`]) and its element in the
    /// network the solver was built from.
    pub link: usize,
    pub element: u32,
    /// Where it acts and the unit direction it pushes the craft along
    /// (craft axes; its component's place, else its part's origin and axis
    /// with `placed` false).
    pub at: glam::DVec3,
    pub dir: glam::DVec3,
    pub placed: bool,
    /// Its thrust (N, at least zero: flow separation is not modelled) and
    /// mass flow (kg/s) at the state.
    pub thrust: f64,
    pub mdot: f64,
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
    shafts: Vec<Shaft>,
    thrusters: Vec<ThrusterInfo>,
    n: usize,
    pub newton: Newton,
    /// Halvings allowed before a step fails.
    pub depth: u32,
}

/// A volume's warm start (the last converged closure).
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Guess {
    pub p: f64,
    pub t_liquid: f64,
    pub t_gas: f64,
}

/// The network's state: everything a save holds (a vessel's save carries
/// it, `craft::interior::InteriorState`).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FluidState {
    /// Epoch (s) and the lattice's anchor.
    pub t: f64,
    pub anchor: f64,
    pub x: Vec<f64>,
    pub guess: Vec<Guess>,
    /// Each link's commanded position (0 shut, 1 open; valves and vents).
    pub position: Vec<f64>,
    /// Each link's actual opening: a valve's moves toward its command at
    /// its actuator's rate (linear in time, so any split of a span gives the
    /// same stroke); a vent's follows its command at once. Set it with the
    /// command for an instant change (a line cut at a split).
    pub stroke: Vec<f64>,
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
    /// The source volume (its ullage's fractions for gas); a chamber for products.
    volume: usize,
    rho: f64,
    h: f64,
    /// A gas's R·T (J/kg) and γ, for the choked-flow cap.
    rt: f64,
    gamma: f64,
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
    /// Each shaft's net torque (N·m): turbines less pumps.
    torque: Vec<f64>,
    pre: Pre,
    /// Per hub: a junction that carries nothing.
    dry: Vec<bool>,
}

/// What the links read before they flow: each gas generator's gas (by
/// chamber) and each turbine's state (by link).
struct Pre {
    gas: Vec<Option<Drive>>,
    turbine: Vec<Option<TurbineState>>,
    /// Per hub: a junction its volume feeds by topology, cut off from every
    /// volume by shut valves, vents and thrusters (at the step's strokes).
    cut: Vec<bool>,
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
fn finish_hubs(hubs: &mut [Hub], links: &[Link], chambers: &[Chamber], n: &mut usize) {
    // A hub nothing flows through (a sensor's alone, a joined pair's spare
    // end) has no equation to hold a pressure: no unknown.
    let mut touched = vec![false; hubs.len()];
    for &e in links.iter().flat_map(|l| l.ends.iter()).chain(chambers.iter().flat_map(|c| c.inlets.iter())) {
        if e != AMBIENT {
            touched[e] = true;
        }
    }
    for (h, t) in hubs.iter_mut().zip(&touched) {
        if h.volume.is_none() && h.chamber.is_none() && *t {
            h.var = Some(*n);
            *n += 1;
        }
    }
    let mut queue: std::collections::VecDeque<usize> = std::collections::VecDeque::new();
    for (i, h) in hubs.iter_mut().enumerate() {
        if let Some((v, port)) = h.volume {
            h.source = Some(Src::Volume(v, port));
            queue.push_back(i);
        }
    }
    for (i, h) in hubs.iter_mut().enumerate() {
        if let (Some(c), None) = (h.chamber, h.source) {
            h.source = Some(Src::Products(c, None));
            queue.push_back(i);
        }
    }
    while let Some(i) = queue.pop_front() {
        let src = hubs[i].source;
        for (li, l) in links.iter().enumerate() {
            for (a, b) in [(l.ends[0], l.ends[1]), (l.ends[1], l.ends[0])] {
                if a == i && b != AMBIENT && hubs[b].source.is_none() {
                    // Products past a turbine are the turbine's outlet gas.
                    hubs[b].source = match (src, l.law) {
                        (Some(Src::Products(c, _)), Law::Turbine { .. }) => Some(Src::Products(c, Some(li))),
                        _ => src,
                    };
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

/// A chamber's or a gas generator's entry: its inlet hubs, its outlet (a gas
/// generator's products, which then set that hub's pressure), and its
/// propellants' reference enthalpies (the combustion table's Δh = 0).
#[allow(clippy::too_many_arguments)]
fn chamber(
    props: &Props,
    e: &Element,
    element: u32,
    hub_of: &[usize],
    hubs: &mut [Hub],
    index: usize,
    (model, cda, design): (Box<dyn ChamberModel>, [f64; 2], Option<DesignPoint>),
    var: usize,
) -> Result<Chamber, String> {
    let hub = |k: usize| hub_of[e.terminals[k].1 as usize];
    let term = |name: &str, k: usize| {
        e.terminals.iter().position(|t| t.0 == name).unwrap_or(k).min(e.terminals.len().saturating_sub(1))
    };
    let out = e.terminals.iter().position(|t| t.0 == "out");
    if e.terminals.len() != 2 + out.is_some() as usize {
        return Err(format!("{}: a chamber needs ox_in and fuel_in (and out, for a gas generator)", e.name));
    }
    let inlets = [hub(term("ox_in", 0)), hub(term("fuel_in", 1))];
    let outlet = out.map(hub);
    if let Some(o) = outlet {
        if hubs[o].volume.is_some() || hubs[o].chamber.is_some() {
            return Err(format!("{}: its products go to a volume or another chamber", e.name));
        }
        hubs[o].chamber = Some(index);
    }
    let (ox, fu) = model.propellants();
    let fid = |s: &str| props.fluid_id(s).ok_or_else(|| format!("{}: no table for {s}", e.name));
    let fluids = [fid(ox)?, fid(fu)?];
    let table = props.combustion(ox, fu).ok_or_else(|| format!("{}: no combustion table", e.name))?;
    let h_ref = [h_ref(props, fluids[0], table.header.ox_ref_t), h_ref(props, fluids[1], table.header.fuel_ref_t)];
    Ok(Chamber { element, model, cda, inlets, outlet, design, h_ref, var })
}

/// Gives each shaft its speed unknown; a pump's shaft needs a turbine.
fn finish_shafts(shafts: &mut [Shaft], n: &mut usize) -> Result<(), String> {
    for sh in shafts.iter_mut() {
        if sh.inertia <= 0.0 {
            return Err(format!("turbopump {:?}: a pump's shaft with no turbine", sh.key));
        }
        sh.var = *n;
        *n += 1;
    }
    Ok(())
}

/// Each turbine: its gas generator (the chamber whose products reach its
/// inlet), and its exit nozzle sized from that design point.
fn size_turbines(net: &Network, links: &mut [Link], chambers: &[Chamber]) -> Result<(), String> {
    for l in links.iter_mut() {
        let Law::Turbine { shaft, map, .. } = l.law else { continue };
        let name = &net.elements[l.element as usize].name;
        let gg = (chambers.iter().position(|c| c.outlet == Some(l.ends[0])))
            .ok_or_else(|| format!("{name}: no gas generator at its inlet"))?;
        let c = &chambers[gg];
        let d = c.design.ok_or_else(|| format!("{name}: its gas generator states no design point"))?;
        let gas = drive(&c.model.outputs(&design_op(d.pc, d.of, d.mdot)));
        let sized =
            TurbineMap::design(map.power_d, map.omega_d, map.eta_d, d.mdot, gas).map_err(|e| format!("{name}: {e}"))?;
        l.law = Law::Turbine { shaft, map: sized, gg };
    }
    Ok(())
}

/// Products never enter a volume (no species holds them).
fn check_products(net: &Network, hubs: &[Hub], links: &[Link]) -> Result<(), String> {
    for l in links {
        for (a, b) in [(l.ends[0], l.ends[1]), (l.ends[1], l.ends[0])] {
            if a != AMBIENT
                && b != AMBIENT
                && matches!(hubs[a].source, Some(Src::Products(..)))
                && hubs[b].volume.is_some()
            {
                let name = &net.elements[l.element as usize].name;
                return Err(format!("{name}: a gas generator's products into a volume (not modelled)"));
            }
        }
    }
    Ok(())
}

/// The index of the shaft keyed `key`, added (with no turbine yet) if new.
/// The law of an orifice-like spec (a valve, orifice, regulator, relief or
/// vent: a flow unknown on the orifice law with its own area).
fn orifice_law(s: &Spec) -> Law {
    match *s {
        Spec::Valve { diameter, cd, stroke } => Law::Valve { area: cd * 0.25 * PI * diameter * diameter, stroke },
        Spec::Orifice { cda } => Law::Orifice { cda },
        Spec::Regulator { set, band, cda } => Law::Regulator { set, band, cda },
        Spec::Relief { crack, full, cda } => Law::Relief { crack, full, cda },
        Spec::Vent { cda } => Law::Vent { cda },
        _ => unreachable!("not an orifice-like spec"),
    }
}

fn shaft_of(shafts: &mut Vec<Shaft>, key: (u32, u32)) -> usize {
    match shafts.iter().position(|s| s.key == key) {
        Some(k) => k,
        None => {
            shafts.push(Shaft { key, inertia: 0.0, omega_d: 0.0, var: usize::MAX });
            shafts.len() - 1
        }
    }
}

/// The gas a chamber's outputs hand a turbine, at its chamber pressure.
fn drive(out: &Outputs) -> Drive {
    Drive { t: out.exit_t, gamma: out.exit_gamma, r: 8.314_462_618 / out.exit_molar_mass, p: out.exit_p }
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
        let mut shafts: Vec<Shaft> = Vec::new();
        let mut thrusters = Vec::new();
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
                Spec::Line { length, diameter, dz, open } => {
                    let area = 0.25 * PI * diameter * diameter;
                    let vent = open[0] || open[1];
                    let law = Law::Line { area, inertance: length / area, length, diameter, dz, vent };
                    let mut ends = two()?;
                    // An open end is overboard, kept second.
                    match open {
                        [true, true] => continue,
                        [true, false] => ends = [ends[1], AMBIENT],
                        [false, true] => ends[1] = AMBIENT,
                        [false, false] => {}
                    }
                    links.push(Link { element: ei, law, ends, var: Some(n) });
                    n += 1;
                }
                Spec::Pump { shaft, map } => {
                    let k = shaft_of(&mut shafts, shaft);
                    links.push(Link { element: ei, law: Law::Pump { shaft: k, map }, ends: two()?, var: Some(n) });
                    n += 1;
                }
                Spec::Turbine { shaft, eta, power, omega, inertia } => {
                    let k = shaft_of(&mut shafts, shaft);
                    if shafts[k].inertia > 0.0 {
                        return Err(format!("{}: a second turbine on one shaft", e.name));
                    }
                    shafts[k].inertia = inertia;
                    shafts[k].omega_d = omega;
                    // Sized below, from the gas generator at its inlet.
                    let map = TurbineMap::rated(eta, omega, power);
                    let law = Law::Turbine { shaft: k, map, gg: usize::MAX };
                    links.push(Link { element: ei, law, ends: two()?, var: Some(n) });
                    n += 1;
                }
                Spec::Thruster { throat, eps, at, dir, placed } => {
                    let law = Law::Thruster { a_t: throat, k: thrusters.len() };
                    thrusters.push(ThrusterInfo { link: links.len(), eps, at, dir, placed });
                    links.push(Link { element: ei, law, ends: two()?, var: Some(n) });
                    n += 1;
                }
                Spec::Valve { .. }
                | Spec::Orifice { .. }
                | Spec::Regulator { .. }
                | Spec::Relief { .. }
                | Spec::Vent { .. } => {
                    links.push(Link { element: ei, law: orifice_law(&s), ends: two()?, var: Some(n) });
                    n += 1;
                }
                Spec::Chamber { model, cda_ox, cda_fuel, design } => {
                    let spec = (model, [cda_ox, cda_fuel], design);
                    let c = chamber(props, e, ei, &hub_of, &mut hubs, chambers.len(), spec, n)?;
                    chambers.push(c);
                    n += 3;
                }
                Spec::Tap | Spec::Ideal => {}
            }
        }
        finish_hubs(&mut hubs, &links, &chambers, &mut n);
        finish_shafts(&mut shafts, &mut n)?;
        size_turbines(net, &mut links, &chambers)?;
        check_products(net, &hubs, &links)?;
        Ok(FluidNet {
            props,
            gases,
            hubs,
            volumes,
            links,
            chambers,
            shafts,
            thrusters,
            n,
            newton: Newton::default(),
            depth: 4,
        })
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
            stroke: vec![0.0; self.links.len()],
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
            s.x[var] = match (p.is_finite(), h.source) {
                (true, _) => p,
                (false, Some(Src::Volume(v, _))) => fl.closure[v].p,
                _ => 0.0,
            };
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
                (Some((v, _)), _) => closure[v].p,
                (None, Some(var)) => x[var],
                (None, None) => h.chamber.map(|c| x[self.chambers[c].var]).unwrap_or(0.0),
            })
            .collect()
    }

    /// What hub `h` carries: its source volume's liquid or ullage (a gas at
    /// a junction scaled to the junction's pressure, isothermal, ideal); or a
    /// gas generator's products at the hub's pressure, at the turbine's
    /// outlet temperature past a turbine.
    fn carried(&self, h: usize, closure: &[Closure], hub_p: &[f64], pre: &Pre) -> Option<Carried> {
        if h == AMBIENT || pre.cut[h] {
            return None;
        }
        match self.hubs[h].source? {
            Src::Volume(v, port) => {
                let c = &closure[v];
                Some(match port {
                    Port::Gas => {
                        let k = if c.p > 0.0 && self.hubs[h].volume.is_none() { hub_p[h].max(0.0) / c.p } else { 1.0 };
                        let t_up = if c.t_g > 0.0 { c.t_g } else { 290.0 };
                        Carried { port, volume: v, rho: c.rho_g * k, h: c.h_g, rt: c.r_g * t_up, gamma: c.gamma }
                    }
                    _ => Carried { port, volume: v, rho: c.rho_l, h: c.h_l, rt: 0.0, gamma: 0.0 },
                })
            }
            Src::Products(c, after) => {
                let g = pre.gas.get(c).copied().flatten()?;
                let t = match after {
                    Some(li) => pre.turbine[li].map(|s| s.t_out).unwrap_or(g.t),
                    None => g.t,
                };
                let rt = g.r * t;
                Some(Carried {
                    port: Port::Products,
                    volume: c,
                    rho: hub_p[h].max(0.0) / rt,
                    h: g.cp() * t,
                    rt,
                    gamma: g.gamma,
                })
            }
        }
    }

    /// Moves `m` kg/s carrying `what` out of hub `from` into hub `to`: into
    /// the volumes' rates, the junctions' balances, or overboard.
    #[allow(clippy::too_many_arguments)]
    fn transfer(&self, acc: &mut Acc, x: &[f64], closure: &[Closure], from: usize, to: usize, m: f64, what: &Carried) {
        let ng = self.gases.len();
        for (h, sign) in [(from, -1.0), (to, 1.0)] {
            if h == AMBIENT {
                // Products overboard were counted as burned.
                if sign > 0.0 && what.port != Port::Products {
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
                (Port::Liquid, None) | (Port::Products, _) => {}
            }
        }
    }

    /// What the links read before they flow: the chambers' operating points
    /// (a turbine reads its gas generator's gas; their inlets carry liquid,
    /// never products), each lit gas generator's gas, each turbine's state
    /// and torque (added to its shaft's).
    fn pre(
        &self,
        x: &[f64],
        s: &FluidState,
        env: Env,
        closure: &[Closure],
        hub_p: &[f64],
        torque: &mut [f64],
    ) -> (Pre, Vec<Operating>) {
        let p_at = |h: usize| if h == AMBIENT { env.p_ambient } else { hub_p[h] };
        let mut pre =
            Pre { gas: vec![None; self.chambers.len()], turbine: vec![None; self.links.len()], cut: self.cut_off(s) };
        let mut op = vec![Operating::default(); self.chambers.len()];
        for (ci, c) in self.chambers.iter().enumerate() {
            let mut sup = [Supply::default(); 2];
            for k in 0..2 {
                if let Some(up) = self.carried(c.inlets[k], closure, hub_p, &pre) {
                    sup[k] = Supply { mdot: x[c.var + 1 + k], dh: up.h - c.h_ref[k] };
                }
            }
            let t_lit = s.lit[ci].map(|t0| s.t - t0).unwrap_or(0.0);
            op[ci] = Operating { pc: x[c.var], ox: sup[0], fuel: sup[1], p_ambient: env.p_ambient, t_lit };
        }
        // A lit gas generator's products drive its turbine; unlit, nothing does.
        for (ci, c) in self.chambers.iter().enumerate() {
            if c.outlet.is_some() && s.lit[ci].is_some() {
                pre.gas[ci] = Some(drive(&c.model.outputs(&op[ci])));
            }
        }
        for (li, l) in self.links.iter().enumerate() {
            if let (Law::Turbine { shaft, map, gg }, Some(var)) = (l.law, l.var) {
                let Some(gas) = pre.gas[gg] else { continue };
                let st = map.state(x[var], gas, x[self.shafts[shaft].var], p_at(l.ends[1]));
                torque[shaft] += st.torque;
                pre.turbine[li] = Some(st);
            }
        }
        (pre, op)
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
        let mut torque = vec![0.0; self.shafts.len()];
        let (pre, op) = self.pre(x, s, env, &closure, &hub_p, &mut torque);
        for (li, l) in self.links.iter().enumerate() {
            let [a, b] = l.ends;
            let (pa, pb) = (p_at(a), p_at(b));
            let var = l.var.expect("every link has a flow");
            let m = x[var];
            link[li] = m;
            let (ca, cb) = (self.carried(a, &closure, &hub_p, &pre), self.carried(b, &closure, &hub_p, &pre));
            let Some(up) = (if m >= 0.0 { ca.or(cb) } else { cb.or(ca) }) else {
                law[var] = m;
                continue;
            };
            match l.law {
                // A pump's rise and torque by its map at the shaft's speed.
                Law::Pump { shaft, map } => {
                    let w = x[self.shafts[shaft].var];
                    law[var] = pb - pa - map.rise(m, up.rho, w);
                    torque[shaft] -= map.torque(m, up.rho, w);
                    self.transfer(&mut acc, x, &closure, a, b, m, &up);
                    continue;
                }
                // A turbine passes its gas generator's flow.
                Law::Turbine { gg, .. } => {
                    let c = &self.chambers[gg];
                    law[var] = m - (x[c.var + 1] + x[c.var + 2]);
                    self.transfer(&mut acc, x, &closure, a, b, m, &up);
                    continue;
                }
                _ => {}
            }
            let gas = match up.port {
                Port::Gas | Port::Products => Some((pa.max(pb), up.rt, up.gamma)),
                Port::Liquid => None,
            };
            let dp = pa - pb;
            let area = match l.law {
                // A duct's open end: an orifice of its bore (E: Cd 1).
                Law::Line { area, vent: true, .. } => Some(area),
                Law::Line { .. } | Law::Pump { .. } | Law::Turbine { .. } => None,
                Law::Valve { area, .. } => Some(area * s.stroke[li]),
                Law::Vent { cda } => Some(cda * s.stroke[li]),
                Law::Thruster { a_t, .. } => Some(a_t * s.stroke[li]),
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
            // its stroke's at the step's end, fixed over the step, so this is
            // not a switch inside Newton; the polynomial law there would
            // converge only linearly (it halves m each iteration).
            let shut =
                matches!(l.law, Law::Valve { .. } | Law::Vent { .. } | Law::Thruster { .. }) && area == Some(0.0);
            if shut {
                law[var] = m;
            } else if let (Law::Regulator { set, .. }, true) = (l.law, self.dead_end(s, li)) {
                // A regulator whose outlet has no open path on: it locks up,
                // holding the outlet at its set point (or its inlet's, below).
                law[var] = pb - set.min(pa);
            } else if let Some(area) = area {
                law[var] = orifice(m, area, up.rho, dp, gas);
            }
            self.transfer(&mut acc, x, &closure, a, b, m, &up);
        }
        let mut inj = vec![[0.0; 2]; self.chambers.len()];
        for (ci, c) in self.chambers.iter().enumerate() {
            let pc = x[c.var];
            for k in 0..2 {
                let h = c.inlets[k];
                let var = c.var + 1 + k;
                let m = x[var];
                let Some(up) = self.carried(h, &closure, &hub_p, &pre) else {
                    law[var] = m;
                    continue;
                };
                // Smooth through zero (no clip), so Newton keeps a slope; a
                // converged backflow would show as negative burned mass.
                law[var] = orifice(m, c.cda[k], up.rho, hub_p[h] - pc, None);
                inj[ci][k] = m;
                self.transfer(&mut acc, x, &closure, h, AMBIENT, m, &up);
            }
            acc.vent -= inj[ci][0] + inj[ci][1];
        }
        // A junction carrying nothing (no source by topology, or an unlit gas
        // generator's) has no flow to balance: it sits at the ambient pressure.
        let dry = (0..self.hubs.len())
            .map(|h| self.hubs[h].var.is_some() && self.carried(h, &closure, &hub_p, &pre).is_none())
            .collect();
        Flows {
            closure,
            hub_p,
            link,
            law,
            inj,
            op,
            rate: acc.rate,
            balance: acc.balance,
            vent: acc.vent,
            torque,
            pre,
            dry,
        }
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
        for sh in &self.shafts {
            sc[sh.var] = x0[sh.var].abs().max(0.1 * sh.omega_d);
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
            let (Some(i), Law::Line { area, inertance, length, diameter, dz, vent: false }) = (l.var, l.law) else {
                continue;
            };
            let [a, b] = l.ends;
            let (pa, pb) = (f.hub_p[a], if b == AMBIENT { env.p_ambient } else { f.hub_p[b] });
            let m = x1[i];
            let src = if m >= 0.0 { a } else { b };
            let (rho, mu) = match (src != AMBIENT).then(|| self.hubs[src].source).flatten() {
                Some(Src::Volume(v, Port::Gas)) => (f.closure[v].rho_g.max(1e-6), 2e-5),
                Some(Src::Volume(v, _)) => {
                    let c = &f.closure[v];
                    let fl = &self.props.fluids[self.volumes[v].liquid.expect("liquid")];
                    (c.rho_l, fl.sat(c.t_l).mu_l)
                }
                // Hot products (E: about 3e-5 Pa·s).
                Some(Src::Products(c, after)) => {
                    let g = f.pre.gas[c].unwrap_or(Drive { t: 900.0, gamma: 1.1, r: 260.0, p: 0.0 });
                    let t = after.and_then(|k| f.pre.turbine[k]).map(|st| st.t_out).unwrap_or(g.t);
                    ((f.hub_p[src].max(0.0) / (g.r * t)).max(1e-6), 3e-5)
                }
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
            if let (Some(i), false) = (l.var, matches!(l.law, Law::Line { vent: false, .. })) {
                r[i] = f.law[i];
            }
        }
        // Each shaft: J·dω/dt = the turbine's torque less the pumps'.
        for (k, sh) in self.shafts.iter().enumerate() {
            let i = sh.var;
            r[i] = (x1[i] - x0[i]) - h * f.torque[k] / sh.inertia;
        }
        for c in &self.chambers {
            r[c.var + 1] = f.law[c.var + 1];
            r[c.var + 2] = f.law[c.var + 2];
        }
        for (hi, hb) in self.hubs.iter().enumerate() {
            if let Some(i) = hb.var {
                r[i] = match (f.pre.cut[hi], f.dry[hi]) {
                    (true, _) => x1[i] - x0[i],
                    (false, true) => x1[i] - env.p_ambient,
                    (false, false) => f.balance[hi],
                };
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
        let mut s_end = FluidState { t: s.t + h, ..s.clone() };
        // Each valve's stroke at the step's end (backward Euler: the laws
        // use it over the step).
        for (li, l) in self.links.iter().enumerate() {
            let (cmd, at) = (s.position[li], s.stroke[li]);
            s_end.stroke[li] = match l.law {
                Law::Valve { stroke, .. } if stroke > 0.0 => {
                    let most = h / stroke;
                    at + (cmd - at).clamp(-most, most)
                }
                _ => cmd,
            };
        }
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
    /// its two inlets' pressures. A gas generator's products start to fill
    /// the duct after its turbine, which sat at the ambient pressure while
    /// nothing flowed: in vacuum that is 0 Pa, where a gas's flow law has no
    /// slope (the choked flow and the density are both proportional to the
    /// pressure), so Newton would start on a singular column. That junction's
    /// first guess is the turbine's design pressure ratio times the guessed
    /// Pc (only a guess: the converged state does not depend on it).
    pub fn ignite(&self, s: &mut FluidState, c: usize) {
        s.lit[c] = Some(s.t);
        let f = self.flows(&s.x, s, Env::default(), false);
        let ch = &self.chambers[c];
        let pc = 0.5 * f.hub_p[ch.inlets[0]].min(f.hub_p[ch.inlets[1]]);
        s.x[ch.var] = pc;
        for l in &self.links {
            if let (Law::Turbine { map, gg, .. }, b) = (l.law, l.ends[1]) {
                if let (true, Some(var)) = (gg == c && b != AMBIENT, self.hubs.get(b).and_then(|h| h.var)) {
                    s.x[var] = s.x[var].max(map.ratio_d * pc);
                }
            }
        }
    }

    /// The shaft (a turbopump's, D146) that element `name` (a pump or a
    /// turbine) turns on.
    pub fn shaft(&self, net: &Network, name: &str) -> Option<usize> {
        let e = net.element(name)?;
        self.links.iter().find(|l| l.element == e).and_then(|l| match l.law {
            Law::Pump { shaft, .. } | Law::Turbine { shaft, .. } => Some(shaft),
            _ => None,
        })
    }

    /// Shaft `k`'s speed (rad/s) and its design speed.
    pub fn shaft_speed(&self, s: &FluidState, k: usize) -> (f64, f64) {
        (s.x[self.shafts[k].var], self.shafts[k].omega_d)
    }

    /// Sets shaft `k` spinning at `omega` (rad/s) now: a start (a spin-start
    /// turbine or a cartridge, E, until the start system is modelled).
    pub fn spin(&self, s: &mut FluidState, k: usize, omega: f64) {
        s.x[self.shafts[k].var] = omega;
    }

    /// The netlist element of chamber `c` (its part is the element's owner).
    pub fn chamber_element(&self, c: usize) -> u32 {
        self.chambers[c].element
    }

    /// Whether chamber `c` is a gas generator (its products go to a turbine).
    pub fn is_gas_generator(&self, c: usize) -> bool {
        self.chambers[c].outlet.is_some()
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

    /// Whether link `li`'s outlet (its second end) is a junction with no
    /// open path on it but `li` itself: every other link there a valve, vent
    /// or thruster shut at the state's stroke, and no chamber's injector
    /// drawing from it. Nothing can flow through it, and a junction has no
    /// volume, so its pressure is fixed by `li` alone (a regulator's lock-up:
    /// a thruster manifold while every thruster is shut). Read from the
    /// strokes at the step's end, fixed over the step: no switch inside
    /// Newton.
    fn dead_end(&self, s: &FluidState, li: usize) -> bool {
        let b = self.links[li].ends[1];
        if b == AMBIENT || self.hubs[b].var.is_none() || self.chambers.iter().any(|c| c.inlets.contains(&b)) {
            return false;
        }
        (self.links.iter().enumerate()).filter(|&(k, l)| k != li && l.ends.contains(&b)).all(|(k, l)| {
            matches!(l.law, Law::Valve { .. } | Law::Vent { .. } | Law::Thruster { .. }) && s.stroke[k] == 0.0
        })
    }

    /// Per hub: whether it is a junction cut off from every volume by shut
    /// links (valves, vents and thrusters at the state's stroke), though a
    /// volume feeds it by topology (a manifold behind a shut isolation
    /// valve, an injector's line behind a shut main valve). It carries
    /// nothing, so no flow enters or leaves it, and it holds its pressure
    /// over the step: a junction has no volume, so it holds no gas either
    /// way, and a gas at zero pressure (vented to vacuum) would leave its
    /// flow laws without a slope when it reconnects. Read from the strokes at
    /// the step's end, fixed over the step.
    fn cut_off(&self, s: &FluidState) -> Vec<bool> {
        let n = self.hubs.len();
        let mut reached: Vec<bool> = self.hubs.iter().map(|h| h.volume.is_some()).collect();
        let open = |k: usize, l: &Link| {
            !(matches!(l.law, Law::Valve { .. } | Law::Vent { .. } | Law::Thruster { .. }) && s.stroke[k] == 0.0)
        };
        loop {
            let mut grew = false;
            for (k, l) in self.links.iter().enumerate() {
                let [a, b] = l.ends;
                if a == AMBIENT || b == AMBIENT || !open(k, l) || reached[a] == reached[b] {
                    continue;
                }
                reached[a] = true;
                reached[b] = true;
                grew = true;
            }
            if !grew {
                break;
            }
        }
        (0..n)
            .map(|h| {
                let hb = &self.hubs[h];
                hb.var.is_some() && matches!(hb.source, Some(Src::Volume(..))) && !reached[h]
            })
            .collect()
    }

    /// The thrusters' links, in element order.
    pub fn thrusters(&self) -> Vec<usize> {
        self.thrusters.iter().map(|t| t.link).collect()
    }

    /// Commands thruster link `link` open for the share `duty` of the time
    /// (0 shut, 1 open; between, a pulsed valve's average, flown as that
    /// share of its throat: pulses shorter than the lattice are not
    /// resolved). A solenoid opens in milliseconds, so the opening follows
    /// at once.
    pub fn fire(&self, s: &mut FluidState, link: usize, duty: f64) {
        let d = duty.clamp(0.0, 1.0);
        s.position[link] = d;
        s.stroke[link] = d;
    }

    /// Each thruster's push at the state, in element order: its flow (the
    /// state's), its thrust ṁ·c*·(η·C_F − ε·p_a/p₀) with c* = √(RT₀)/Γ(γ),
    /// C_F the ideal nozzle's at its area ratio, η = [`THRUSTER_CF`] (the
    /// feed's gas: its pressure, temperature, R and γ at the thruster's
    /// inlet), and its place.
    pub fn pushes(&self, s: &FluidState, env: Env) -> Vec<Push> {
        let f = self.flows(&s.x, s, env, false);
        (self.thrusters.iter())
            .map(|t| {
                let l = &self.links[t.link];
                let a = l.ends[0];
                let m = f.link[t.link];
                let mut thrust = 0.0;
                if let (Some(c), true) = (self.carried(a, &f.closure, &f.hub_p, &f.pre), m > 0.0) {
                    let p0 = f.hub_p[a];
                    if c.rt > 0.0 && p0 > 0.0 {
                        let (_, cf) = super::engine::ideal_nozzle(c.gamma, t.eps);
                        let cstar = crate::math::sqrt_pos(c.rt) / super::engine::gamma_fn(c.gamma);
                        thrust = (m * cstar * (THRUSTER_CF * cf - t.eps * env.p_ambient / p0)).max(0.0);
                    }
                }
                Push { link: t.link, element: l.element, at: t.at, dir: t.dir, placed: t.placed, thrust, mdot: m }
            })
            .collect()
    }
}

/// The feed pressure a cold-gas thruster's rated thrust is at when its
/// design states none (Pa, E: a regulated cold-gas system's 0.5-2 MPa).
pub const THRUSTER_FEED: f64 = 1.0e6;
/// A cold-gas thruster's nozzle area ratio when its design states none (E:
/// small cold-gas nozzles run 25-100).
pub const THRUSTER_EPS: f64 = 50.0;
/// A cold-gas thruster's thrust coefficient over the ideal nozzle's (E: a
/// 15° cone's divergence factor 0.983 times a small nozzle's viscous loss,
/// about 0.97): nitrogen at 290 K then gives 71 s in vacuum, inside
/// Sutton's measured 65-73 s (ideal 80 s at room temperature).
pub const THRUSTER_CF: f64 = 0.95;

/// A valve's full stroke (s) by its kind (E, guessed: a pneumatic ball
/// valve's quarter turn, a butterfly's, a solenoid poppet's), until the
/// valve type states its actuator.
pub fn stroke_time(kind: &str) -> f64 {
    match kind {
        "ball" => 0.3,
        "butterfly" => 0.2,
        "poppet" => 0.05,
        _ => 0.1,
    }
}

/// A turbine's design efficiency when its turbopump states none (E: a
/// single-stage impulse gas-generator turbine; NASA SP-8110's range for low
/// velocity ratios is about 0.4-0.6).
pub const TURBINE_EFFICIENCY: f64 = 0.5;
/// A turbopump's rotor as a share of its mass, and its radius as a share of
/// its envelope's, for the shaft's inertia J = ½·m·r² (E, until the
/// turbopump's own geometry).
const ROTOR_MASS_SHARE: f64 = 0.3;
const ROTOR_RADIUS_SHARE: f64 = 0.5;
/// A pump's inlet pressure for its design density (E: a pressurised tank's).
const PUMP_INLET: f64 = 3.5e5;

/// The temperature a propellant is stored at for sizing (E): a cryogen (its
/// critical point below 200 K) at its normal boiling point, anything else at
/// 290 K.
pub fn storage_t(f: &Fluid) -> f64 {
    if f.t_crit < 200.0 {
        f.t_sat(101_325.0)
    } else {
        290.0
    }
}

/// The netlist nets that unjoined fluid ports end on: a port joined to
/// nothing is capped, so a duct ending there is closed, not open.
fn capped_nets(built: &Built, net: &Network) -> Vec<u32> {
    let mut out = Vec::new();
    for &(p, sf, k) in &built.open {
        let bp = &built.parts[p as usize];
        let port = &bp.surfaces[sf as usize].ports[k];
        let Some(Ok(t)) = port.terminal.as_deref().map(crate::craft_model::network::TermRef::parse) else { continue };
        let name = match &t.component {
            None => format!("{}/{}", bp.id, t.element),
            Some(c) => {
                let by_name = bp.components.iter().find(|x| &x.name == c);
                let in_slot: Vec<_> = bp.components.iter().filter(|x| &x.slot == c).collect();
                let comp = by_name.or(if in_slot.len() == 1 { Some(in_slot[0]) } else { None });
                let Some(comp) = comp else { continue };
                format!("{}:{}/{}", bp.id, comp.name, t.element)
            }
        };
        if let Some(n) = net.net_of(&name, &t.terminal) {
            out.push(n);
        }
    }
    out
}

/// One netlist element of a build, with its values: its component's (stated,
/// then derived) or its part's (stated, then what its shape derived).
struct Elem<'a> {
    e: &'a crate::craft_model::network::Element,
    bp: &'a crate::craft_model::build::BuiltPart,
    comp: Option<&'a crate::craft_model::build::BuiltComponent>,
    props: &'static Props,
}

impl Elem<'_> {
    fn value(&self, k: &str) -> Option<&Value> {
        match (self.e.owner, self.comp) {
            (Owner::Joint(_), _) => None,
            (_, Some(c)) => c.values.get(k).or_else(|| c.derived.get(k)),
            (_, None) => self.bp.value(k),
        }
    }

    fn num(&self, k: &str) -> Option<f64> {
        self.value(k).and_then(Value::num)
    }

    fn need(&self, k: &str) -> Result<f64, String> {
        self.num(k).ok_or_else(|| format!("{}: no `{k}`", self.e.name))
    }

    fn text(&self, k: &str) -> Option<String> {
        match self.value(k) {
            Some(Value::Text(t)) => Some(t.clone()),
            _ => None,
        }
    }

    /// A propellant's table name: the element's own, else its part's.
    fn fluid_of(&self, k: &str) -> Option<&'static str> {
        match self.value(k).or_else(|| self.bp.value(k)) {
            Some(Value::Text(t)) => props::table_name(t),
            _ => None,
        }
    }

    /// A cold-gas thruster: its throat from its rated `thrust` in vacuum at
    /// a [`THRUSTER_FEED`] plenum of a diatomic gas (γ 1.4) through an ideal
    /// nozzle of area ratio `expansion_ratio` ([`THRUSTER_EPS`] when the
    /// design states none, E); its place from its component's (craft axes).
    fn thruster(&self) -> Result<Spec, String> {
        let eps = self.num("expansion_ratio").unwrap_or(THRUSTER_EPS);
        let (_, cf) = super::engine::ideal_nozzle(1.4, eps);
        let throat = self.need("thrust")? / (THRUSTER_CF * cf * self.num("feed_pressure").unwrap_or(THRUSTER_FEED));
        let (at, dir, placed) = match self.comp.and_then(|c| c.place) {
            Some(f) => (self.bp.pose.point(f.pos), self.bp.pose.dir(f.normal).normalize_or(glam::DVec3::Z), true),
            None => (self.bp.pose.point(glam::DVec3::ZERO), self.bp.pose.dir(glam::DVec3::Z), false),
        };
        Ok(Spec::Thruster { throat, eps, at, dir, placed })
    }

    /// The element's name inside its owner (`lower`, `ox_pump`).
    fn local(&self) -> &str {
        self.e.name.rsplit('/').next().unwrap_or(&self.e.name)
    }

    fn volume(&self) -> Result<Spec, String> {
        let local = self.local();
        // A part's compartment from its shape; a component's (a bottle)
        // from its `volume` parameter.
        let volume = match self.e.owner {
            Owner::Part(_) => self.bp.shape.volumes.get(local).copied(),
            _ => self.num("volume"),
        }
        .ok_or_else(|| format!("{}: no volume", self.e.name))?;
        let fluid = if self.e.model == "gas_volume" {
            None
        } else {
            self.text(&format!("{local}_fluid")).or_else(|| self.text("fluid"))
        };
        let liquid = match fluid.as_deref().and_then(props::table_name) {
            Some(t) if self.props.fluid(t).is_some_and(Fluid::has_liquid) => Some(t.to_string()),
            _ => None,
        };
        let area = self.bp.value("diameter").and_then(Value::num).map(|d| 0.25 * PI * d * d).unwrap_or(0.0);
        Ok(Spec::Volume { volume, liquid, area })
    }

    /// A turbopump's pump (`ox_pump`, `fuel_pump`): its map from the design point.
    fn pump(&self) -> Result<Spec, String> {
        use super::turbo::PumpMap;
        let Owner::Component { part, index } = self.e.owner else {
            return Err(format!("{}: a pump is a turbopump's", self.e.name));
        };
        let local = self.local();
        let side = local.strip_suffix("_pump").unwrap_or(local);
        let rho = self.design_density(side)?;
        let map = PumpMap::design(
            self.need(&format!("{side}_flow"))?,
            self.need(&format!("{side}_rise"))?,
            rho,
            self.need("pump_efficiency")?,
            self.need("shaft_speed")?,
        );
        Ok(Spec::Pump { shaft: (part, index), map })
    }

    /// A pump side's liquid density at its design inlet (kg/m³).
    fn design_density(&self, side: &str) -> Result<f64, String> {
        let fluid = self
            .fluid_of(if side == "ox" { "oxidizer" } else { "fuel" })
            .and_then(|t| self.props.fluid(t))
            .ok_or_else(|| format!("{}: no table for its {side} propellant", self.e.name))?;
        Ok(fluid.liquid(self.need(&format!("{side}_inlet_k"))?, PUMP_INLET).rho)
    }

    /// A turbopump's turbine: its design power is its pumps' (the shaft's
    /// balance at design); its rotor's inertia from the turbopump's mass.
    fn turbine(&self) -> Result<Spec, String> {
        let (Owner::Component { part, index }, Some(c)) = (self.e.owner, self.comp) else {
            return Err(format!("{}: a turbine is a turbopump's", self.e.name));
        };
        let mut power = 0.0;
        for side in ["ox", "fuel"] {
            let (Ok(m), Ok(dp)) = (self.need(&format!("{side}_flow")), self.need(&format!("{side}_rise"))) else {
                continue;
            };
            power += m * dp / (self.design_density(side)? * self.need("pump_efficiency")?);
        }
        let r = ROTOR_RADIUS_SHARE * self.need("radius")?;
        let inertia = 0.5 * ROTOR_MASS_SHARE * c.mass * r * r;
        let eta = self.num("turbine_efficiency").unwrap_or(TURBINE_EFFICIENCY);
        Ok(Spec::Turbine { shaft: (part, index), eta, power, omega: self.need("shaft_speed")?, inertia })
    }

    /// An engine's chamber (the CEA placeholder) or a gas generator (the
    /// stand-in), its design point and its injector sized there.
    fn chamber(&self, lib: &Library) -> Result<Spec, String> {
        use super::engine::{Cea, CeaDesign, GasGenerator};
        let name = &self.e.name;
        let (Some(ox), Some(fu)) = (self.fluid_of("oxidizer"), self.fluid_of("fuel")) else {
            return Err(format!("{name}: no table names for its propellants"));
        };
        let design = lib.designs.get(&self.bp.design);
        let rated = |k: &str| design.and_then(|d| d.rated.get(k)).map(|r| r.value);
        let model: Box<dyn ChamberModel> = if self.e.model == "gas_generator" {
            let table = self
                .props
                .gas_generator(ox, fu)
                .ok_or_else(|| format!("{name}: no gas generator stand-in for {ox}/{fu}"))?;
            Box::new(GasGenerator { table: table.clone(), throat_radius: self.need("throat_radius")?, start: vec![] })
        } else {
            let table =
                self.props.combustion(ox, fu).ok_or_else(|| format!("{name}: no combustion table for {ox}/{fu}"))?;
            Box::new(Cea::new(
                CeaDesign {
                    throat_radius: self.need("throat_radius")?,
                    exit_radius: self.need("exit_radius")?,
                    nozzle_length: self.need("nozzle_length")?,
                    eta_cstar: rated("cstar_efficiency").unwrap_or(0.95), // E: typical, until the design says
                    model: crate::props::combustion::Model::Equilibrium,
                    start: vec![(0.0, 0.5), (0.1, 1.0)], // E: a stand-in start
                },
                table.clone(),
            ))
        };
        let of = self.num("mixture_ratio").or(rated("mixture_ratio")).unwrap_or(2.3); // E
        let drop = self.num("injector_drop").unwrap_or(0.2); // E: Sutton's 0.15-0.25
                                                             // The design point: the design's chamber pressure; or (an engine
                                                             // rated by thrust alone, the `small` fixture's) the flow that gives
                                                             // its rated thrust, from the boundary itself.
        let (pc, mdot) = match self.num("chamber_pressure") {
            Some(pc) => (pc, design_flow(model.as_ref(), pc, of)),
            None => {
                let (thrust, p_a) = match (rated("thrust_vac"), rated("thrust_sl")) {
                    (Some(f), _) => (f, 0.0),
                    (None, Some(f)) => (f, 101_325.0),
                    _ => return Err(format!("{name}: no chamber pressure and no rated thrust")),
                };
                let mdot = rated_flow(model.as_ref(), thrust, p_a, of);
                (design_pc(model.as_ref(), mdot, of), mdot)
            }
        };
        let (cda_ox, cda_fuel) = injector_areas(model.as_ref(), mdot, of, drop * pc, self.props);
        let (jacket, jacket_heat, jacket_wall) = match self.e.model == "chamber" {
            true => self.jacket(model.as_ref(), (pc, of), mdot / (1.0 + of), fu)?,
            false => (0.0, 0.0, 0.0),
        };
        let cda_fuel = match jacket > 0.0 {
            true => {
                let rho = self.props.fluid(fu).map(|f| f.liquid(storage_t(f), 1e6).rho).unwrap_or(1000.0);
                super::jacket::in_series(cda_fuel, super::jacket::equivalent_area(mdot / (1.0 + of), rho, jacket))
            }
            false => cda_fuel,
        };
        let design = DesignPoint { pc, of, mdot, jacket, jacket_heat, jacket_wall };
        Ok(Spec::Chamber { model, cda_ox, cda_fuel, design: Some(design) })
    }

    /// A regeneratively cooled engine's jacket at its design point
    /// (`net::jacket`): its drop (Pa) at its design fuel flow, the heat its
    /// coolant takes (W, Bartz on the table's gas) and its liner's hottest
    /// wall (K). Its contour from its geometry, cooled from the face to its
    /// `cooled_area_ratio`; its channels' `channel_height`, `land_fraction`
    /// and `liner_thickness`, its `liner_material`'s conductivity; the fuel
    /// at its storage temperature, its conductivity [`super::jacket::FUEL_K`]
    /// (E). Zeros for any other cooling.
    fn jacket(
        &self,
        model: &dyn ChamberModel,
        (pc, of): (f64, f64),
        m_fuel: f64,
        fuel: &str,
    ) -> Result<(f64, f64, f64), String> {
        use crate::craft_model::chamber::{Contour, Design, THROAT_ARC};
        if self.text("cooling").as_deref() != Some("regenerative") {
            return Ok((0.0, 0.0, 0.0));
        }
        let deg = |k: &str| self.need(k).map(f64::to_radians);
        let c = Contour::of(&Design {
            throat_radius: self.need("throat_radius")?,
            contraction_ratio: self.need("contraction_ratio")?,
            l_star: self.need("characteristic_length")?,
            convergent_angle: deg("convergent_angle")?,
            area_ratio: self.need("area_ratio")?,
            bell_fraction: self.need("bell_fraction")?,
            bell_entry: deg("bell_entry")?,
            bell_exit: deg("bell_exit")?,
        })?;
        let ch = super::jacket::Channels {
            height: self.need("channel_height")?,
            land: self.need("land_fraction")?,
            liner: self.num("liner_thickness").unwrap_or(0.0),
        };
        if ch.height <= 0.0 {
            return Ok((0.0, 0.0, 0.0));
        }
        let x_end = c.x_at_area_ratio(self.need("cooled_area_ratio")?);
        let (_, st) = super::jacket::stations_of(&c, x_end, &ch, self.num("channel_count"));
        let f = self.props.fluid(fuel).ok_or_else(|| format!("{}: no table for {fuel}", self.e.name))?;
        let t = storage_t(f);
        let liq = f.liquid(t, 1e6);
        let drop = super::jacket::drop(&st, m_fuel, liq.rho, f.sat(t).mu_l);
        let (ox, fu) = model.propellants();
        let Some(table) = self.props.combustion(ox, fu) else { return Ok((drop, 0.0, 0.0)) };
        let hot = super::jacket::Hot::of(table, pc, of);
        let cool = super::jacket::Coolant {
            mdot: m_fuel,
            t_in: t,
            cp: liq.du_dt,
            rho: liq.rho,
            mu: f.sat(t).mu_l,
            k: super::jacket::FUEL_K,
        };
        let k_liner = (self.text("liner_material"))
            .and_then(|m| crate::materials::materials().get(&m).ok().map(|m| m.conductivity))
            .unwrap_or(300.0);
        let r_t = self.need("throat_radius")?;
        let h =
            super::jacket::heat(&st, c.throat_x(), r_t, THROAT_ARC * r_t, ch.land, (ch.liner, k_liner), &hot, &cool);
        let wall = h.stations.iter().map(|s| s.t_hot).fold(0.0, f64::max);
        Ok((drop, h.total, wall))
    }
}

/// Reads each Fluids element's [`Spec`] from a built craft: tank volumes from
/// the shape builder; fluids, sizes and design points from the parameters
/// and what the laws derived (`BuiltPart::value`, a component's `derived`);
/// each default labelled E. Engines get the CEA placeholder
/// (`net::engine::Cea`), gas generators the published stand-in
/// (`net::engine::GasGenerator`). An injector is sized at its design point:
/// ṁ = Pc·A_t/(η_c*·c*) split by the mixture ratio, for its stated drop.
pub fn specs_from_built(built: &Built, lib: &Library, props: &'static Props) -> Result<Vec<Spec>, String> {
    let net = built.network(Domain::Fluids);
    let capped = capped_nets(built, net);
    let mut out = Vec::new();
    for e in &net.elements {
        let (part, comp) = match e.owner {
            Owner::Part(p) => (p, None),
            Owner::Component { part, index } => (part, Some(&built.parts[part as usize].components[index as usize])),
            Owner::Joint(_) => (0, None),
        };
        let x = Elem { e, bp: &built.parts[part as usize], comp, props };
        let spec = match e.model.as_str() {
            "volume" | "tank_compartment" | "gas_volume" => x.volume()?,
            "line" => {
                // An end joined to nothing (its net holds only this terminal)
                // is open overboard, unless it is an unjoined port's (capped).
                let open = [0, 1].map(|k| {
                    e.terminals
                        .get(k)
                        .is_some_and(|&(_, n)| net.nets[n as usize].terminals.len() == 1 && !capped.contains(&n))
                });
                Spec::Line { length: x.need("length")?, diameter: x.need("diameter")?, dz: 0.0, open }
            }
            "valve" => {
                let kind = x.text("kind").unwrap_or_default();
                Spec::Valve { diameter: x.need("diameter")?, cd: CD_VALVE, stroke: stroke_time(&kind) }
            }
            "orifice" => Spec::Orifice { cda: x.need("cda")? },
            "regulator" => Spec::Regulator { set: x.need("set_pressure")?, band: 2e4, cda: x.need("cda")? },
            "relief" => {
                let crack = x.need("crack_pressure")?;
                Spec::Relief { crack, full: 1.1 * crack, cda: x.need("cda")? }
            }
            "vent" => Spec::Vent { cda: x.need("cda")? },
            "cold_gas_thruster" => x.thruster()?,
            "pressure_tap" => Spec::Tap,
            "port.fluid" => Spec::Ideal,
            "pump" => x.pump()?,
            "turbine" => x.turbine()?,
            "chamber" | "gas_generator" => x.chamber(lib)?,
            other => return Err(format!("{}: model `{other}` is not one the fluid solver knows", e.name)),
        };
        out.push(spec);
    }
    Ok(out)
}

/// A chamber's operating point at Pc, mixture ratio and flow, long lit.
fn design_op(pc: f64, of: f64, mdot: f64) -> Operating {
    Operating {
        pc,
        ox: Supply { mdot: mdot * of / (1.0 + of), dh: 0.0 },
        fuel: Supply { mdot: mdot / (1.0 + of), dh: 0.0 },
        p_ambient: 0.0,
        t_lit: 1e3,
    }
}

/// The flow (kg/s) through `engine` at chamber pressure `pc` and mixture
/// ratio `of`: Pc·A_t/c*, the delivered c* (η_c* included) at that point.
pub fn design_flow(engine: &dyn ChamberModel, pc: f64, of: f64) -> f64 {
    pc * engine.throat_area() / engine.cstar(&design_op(pc, of, 1.0))
}

/// The chamber pressure (Pa) at flow `mdot` and mixture ratio `of`, made
/// consistent with c*(Pc) (fixed point, 8 steps).
pub fn design_pc(engine: &dyn ChamberModel, mdot: f64, of: f64) -> f64 {
    let mut pc = 1e6;
    for _ in 0..8 {
        pc = engine.cstar(&design_op(pc, of, mdot)) * mdot / engine.throat_area();
    }
    pc
}

/// The flow (kg/s) at which `engine` gives `thrust` (N) at ambient `p_a` and
/// mixture ratio `of`, with Pc consistent with the flow (fixed-point, 12
/// steps): a design rated by thrust gets its flow from the engine boundary.
pub fn rated_flow(engine: &dyn ChamberModel, thrust: f64, p_a: f64, of: f64) -> f64 {
    let mut mdot = thrust / 3000.0;
    for _ in 0..12 {
        let mut op = Operating { p_ambient: p_a, ..design_op(1e6, of, mdot) };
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

/// An injector's effective areas (ox, fuel; m²) passing `mdot` (kg/s) at
/// mixture ratio `of` with a drop of `dp` (Pa), each propellant at its
/// storage temperature ([`storage_t`]).
pub fn injector_areas(engine: &dyn ChamberModel, mdot: f64, of: f64, dp: f64, props: &Props) -> (f64, f64) {
    let (ox, fu) = engine.propellants();
    let rho = |name: &str| props.fluid(name).map(|f| f.liquid(storage_t(f), 1e6).rho).unwrap_or(1000.0);
    let (m_ox, m_fu) = (mdot * of / (1.0 + of), mdot / (1.0 + of));
    (m_ox / (2.0 * rho(ox) * dp).sqrt(), m_fu / (2.0 * rho(fu) * dp).sqrt())
}

/// An injector sized at a flow (kg/s) and mixture ratio for a drop of 20 %
/// of the chamber pressure there (E: Sutton and Biblarz's chugging margin,
/// 0.15-0.2).
pub fn size_injector(engine: &dyn ChamberModel, mdot: f64, of: f64, props: &Props) -> (f64, f64) {
    let pc = design_pc(engine, mdot, of);
    injector_areas(engine, mdot, of, 0.2 * pc, props)
}
