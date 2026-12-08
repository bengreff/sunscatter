//! A build's interior on the new networks (exterior-physics-audit.md gap 5;
//! network-solvers.md): the fluids of a `craft_model::Built` step through
//! `sim::net::fluid`, not the old `systems::plumbing` and
//! `systems::propulsion`. Status: skeleton.
//!
//! * **Islands.** The build's Fluids netlist splits into its islands
//!   (`Network::islands`); each is its own [`FluidNet`] (the unit of a
//!   piece: a split gives each piece the islands it holds). An island goes
//!   with the piece holding its first volume (its **home**); a split that
//!   cuts an island leaves it there whole, with the valves of the parts now
//!   elsewhere shut and their chambers out, as a stage's disconnect valves
//!   close (exact per-piece networks need the solver to carry a state onto
//!   a sub-network: brief-flight.md, Open).
//! * **Loading** ([`Interior::of`]): each compartment holds its `<name>_fill`
//!   of its liquid (a cryogen at its normal boiling point, a storable at
//!   [`STORABLE_K`], E), its ullage at the set point of the regulator that
//!   feeds it, else its `design_pressure`, else its rated burst over
//!   [`BURST_FACTOR`], else one atmosphere; the ullage gas is the pressurant
//!   upstream of that regulator (helium without one, E). Bottles are at
//!   their `pressure` and [`BOTTLE_K`]. Every commanded link starts shut,
//!   every chamber unlit.
//! * **Engines** (layer 1, D128): a chamber on an engine part is an engine,
//!   at its part's `mount` surface (the gimbal point), thrusting along the
//!   mount's outward normal. It gimbals when that surface is an articulated
//!   gimbal of non-zero range and the part carries actuators ([`gimbal`]):
//!   by the surface's range, at the slowest actuator's rate (its speed over
//!   the lever arm its stroke spans the range with); a fixed mount does not
//!   gimbal. `Ignite` opens the part's valves and lights its
//!   chamber; `Shutdown` shuts them; a compartment's liquid falling to
//!   [`RESIDUAL`] of its loading shuts every engine of its island (the
//!   depletion cutoff), located inside the step.
//! * **Mass** (F2, one truth): each compartment's liquid is a column of the
//!   tank's radius settled on the compartment's bottom, the compartments
//!   stacked along the tank's axis in the shape's volume order with the
//!   column centred on the tank (the domes as their equivalent cylinders,
//!   E); each ullage's gas a point above its liquid; a bottle's gas a point
//!   at its part's centre (components have no pose in a build).
//! * **Time:** each island has its own clock (its state's `t`), which moves
//!   only while it is busy (an engine lit or a commanded link open); a live
//!   tick steps it once over the tick's length from the tick's start (the
//!   lattice anchored there), so chunked equals single pass with the
//!   vessel's ticks.
//!
//! Not yet: heat (the network has none), the coast law for a quiet island,
//! slosh, pumps and turbines (the gas-generator cycle: NETWORKS), throttling,
//! the engines' readouts and stage estimate for the guidance, power and data.

use super::mass::{solid_cylinder, MassProps, Slug};
use crate::craft_model::build::{Built, BuiltPart};
use crate::craft_model::load::Library;
use crate::craft_model::network::{Element, Net, Network, Owner};
use crate::craft_model::param::{Params, Value};
use crate::craft_model::types::Domain;
use crate::math::PI;
use crate::net::fluid::{self, Env, Event, Fill, FluidNet, FluidState};
use crate::net::power::{self, PowerEnv, PowerState};
use crate::props::{self, Props};
use glam::{DMat3, DVec3};
use std::sync::Arc;

/// The liquid left in a compartment when its island's engines cut off, as
/// a share of its loading (E: a stage's unusable residual, 0.5 %).
pub const RESIDUAL: f64 = 0.005;
/// How far ahead [`Interior::couples`] solves a copy of a thruster island's
/// state with its thrusters open (s: the regulator has no lag, so the push
/// is the steady one at once).
pub const PROBE: f64 = 1e-3;
/// A storable liquid's loading temperature (K, E).
pub const STORABLE_K: f64 = 290.0;
/// A pressurant bottle's loading temperature (K, E: ambient).
pub const BOTTLE_K: f64 = 290.0;
/// A tank's burst pressure over its working pressure when it states only a
/// rated burst (E: NASA-STD-5001's ultimate factor).
pub const BURST_FACTOR: f64 = 1.4;
/// Below this normal boiling point a liquid is a cryogen, loaded at it (K).
const CRYOGEN_K: f64 = 273.15;
/// One atmosphere (Pa).
const ATM: f64 = 101_325.0;
/// From a pumped engine's valves opening and shafts spinning to its
/// chambers lighting (s, E: NETWORKS's stand-in start, propellant past the
/// pumps).
pub const LIGHT_DELAY: f64 = 0.1;

/// A build's interior: its fluid islands and engines.
pub struct Interior {
    pub name: String,
    pub islands: Vec<Arc<Island>>,
    pub engines: Vec<Engine>,
    /// Its cold-gas thrusters, each on its island (FOUNDATION-3: flown by
    /// the vessel's holds and translation through [`Interior::couples`]
    /// and [`Interior::fire`]).
    pub thrusters: Vec<Thruster>,
    /// Its crew cabin's scrubber (`net::scrubber`): the bed, its part and its
    /// fan's load on the power circuit (FOUNDATION-3).
    pub cabin: Option<Cabin>,
    /// Its power circuit (`net::power`, NETWORKS-3): the whole build's, a
    /// piece's state switching off what it does not hold.
    pub power: Option<Arc<power::Circuit>>,
}

/// One fluid island: its own netlist and solver, and where its contents sit.
pub struct Island {
    /// Its number in the whole build's Fluids network.
    pub id: u32,
    pub net: Network,
    pub fluid: FluidNet,
    /// The part holding its first volume: the piece with it keeps it.
    pub home: u32,
    /// Its state at loading.
    pub initial: FluidState,
    /// Per volume of `fluid` (its index): where its contents sit.
    pub places: Vec<Place>,
    /// The commanded links (valves, vents) and the part each belongs to.
    pub commanded: Vec<(usize, u32)>,
    /// Its valves that belong to no engine (an isolation valve): open and
    /// at rest they move nothing by themselves, so they do not keep the
    /// island busy.
    pub standing: Vec<usize>,
    /// The part of each chamber (by its index in `fluid`).
    pub chambers: Vec<u32>,
    /// The axis its liquids settle along (craft axes, unit, away from the
    /// outlets): the first compartment's.
    pub axis: DVec3,
    /// Each compartment's depletion level (volume, kg).
    pub watch: Vec<(usize, f64)>,
}

/// Where a volume's contents sit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// The part holding it.
    pub part: u32,
    pub at: Where,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Where {
    /// A compartment: its equivalent column's bottom, its unit axis (away
    /// from the outlet), the tank's radius, the column's height, and its
    /// liquid's table id.
    Column { base: DVec3, axis: DVec3, radius: f64, height: f64, liquid: Option<usize> },
    /// A point (a bottle's gas).
    Point(DVec3),
}

/// An engine: a chamber on an engine part.
#[derive(Clone, Debug, PartialEq)]
pub struct Engine {
    /// Its part's id (what a command's selector names).
    pub id: String,
    pub part: u32,
    /// Its island (an index into `Interior::islands`) and chamber there.
    pub island: usize,
    pub chamber: usize,
    /// Every chamber it lights (its own and its gas generator's), its
    /// valves (links of its island) and its turbopumps' shafts.
    pub chambers: Vec<usize>,
    pub valves: Vec<usize>,
    pub shafts: Vec<usize>,
    /// Its gimbal point and thrust direction (craft axes), gimbal range
    /// (rad) and the rate its actuators turn it (rad/s; zero without a
    /// gimbal).
    pub pos: DVec3,
    pub dir: DVec3,
    pub gimbal: f64,
    pub rate: f64,
}

/// A cold-gas thruster: its island (an index into `Interior::islands`), its
/// link there, and its part (index and id, what a command names).
#[derive(Clone, Debug, PartialEq)]
pub struct Thruster {
    pub island: usize,
    pub link: usize,
    pub part: u32,
    pub id: String,
}

/// A crew cabin's life support on the interior: its scrubber, the part
/// holding it and the element of its fan's load (by name on the power
/// circuit).
#[derive(Clone, Debug, PartialEq)]
pub struct Cabin {
    pub scrubber: crate::net::scrubber::Scrubber,
    pub part: u32,
    pub fan: String,
}

/// A thruster's push at full duty from a state ([`Interior::couples`]):
/// where it acts and its force (craft axes, N), zero when nothing feeds it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Couple {
    pub at: DVec3,
    pub force: DVec3,
}

/// The engines' summed output at a state: what the vessel flies.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Thrust {
    /// Thrust (N) and propellant flow (kg/s), summed.
    pub thrust: f64,
    pub mdot: f64,
    /// The thrust-weighted gimbal point and unit direction (craft axes).
    pub pos: DVec3,
    pub dir: DVec3,
    /// The smallest gimbal range of the engines giving thrust (rad).
    pub gimbal: f64,
}

/// Where an interior's contents sit ([`Interior::contents`]): the liquids
/// as slugs and the gases as point masses (craft axes), with the part of
/// each.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Contents {
    pub slugs: Vec<Slug>,
    pub points: Vec<(DVec3, f64)>,
    pub slug_parts: Vec<u32>,
    pub point_parts: Vec<u32>,
}

/// The interior's state: each island's (aligned with `Interior::islands`);
/// a save holds it (`ShipState::interior`).
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct InteriorState {
    pub islands: Vec<FluidState>,
    /// The pilot's throttle at the last step: closing it (open to 0) shuts
    /// every engine down (D114).
    pub throttle: f64,
    /// Engines starting: (part id, the island clock's epoch its chambers
    /// light at).
    pub starting: Vec<(u32, f64)>,
    /// The sequence armed the clamps' release: the launch commit lets them
    /// go at full thrust (the vessel's).
    pub release_armed: bool,
    /// Its power circuit's state (none before a circuit, or in an older save:
    /// then from loading at its next step).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power: Option<PowerState>,
    /// Its cabin's air as the scrubber sees it (none without a cabin, or in
    /// an older save: then clean air at its next step).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cabin: Option<crate::net::scrubber::CabinAir>,
    /// The contents last asked of this state ([`Interior::contents`]; not
    /// saved, never compared).
    #[serde(skip)]
    pub cache: ContentsCache,
}

/// The contents an interior state last gave ([`Interior::contents`]): they
/// change only when its islands' states do, and a coasting vessel asks for
/// them every frame (its mass properties), where their closures cost about
/// 0.28 ms on the generic launcher, 40 times the old craft's whole coast
/// frame (measured, FOUNDATION-2). Keyed on the bits of every island's state
/// vector and warm starts, the closures' only inputs, so a hit gives the
/// bits a recomputation would. A state is made with its interior
/// (`initial`, `carry`, `merge`), so the cache never meets another one.
#[derive(Debug, Default)]
pub struct ContentsCache(std::sync::Mutex<Option<(ContentsKey, Contents)>>);

/// Each island's state vector and warm starts, as bits.
type ContentsKey = Vec<(Vec<u64>, Vec<[u64; 3]>)>;

impl ContentsCache {
    fn lock(&self) -> std::sync::MutexGuard<'_, Option<(ContentsKey, Contents)>> {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The key of the islands' states `s`: their state vectors' and warm
    /// starts' bits.
    fn key(s: &[FluidState]) -> ContentsKey {
        let guess = |g: &fluid::Guess| [g.p.to_bits(), g.t_liquid.to_bits(), g.t_gas.to_bits()];
        s.iter().map(|st| (st.x.iter().map(|v| v.to_bits()).collect(), st.guess.iter().map(guess).collect())).collect()
    }

    /// Whether `key` is the key of `s`, without building it.
    fn matches(key: &ContentsKey, s: &[FluidState]) -> bool {
        let guess = |g: &fluid::Guess| [g.p.to_bits(), g.t_liquid.to_bits(), g.t_gas.to_bits()];
        key.len() == s.len()
            && key.iter().zip(s).all(|((x, g), st)| {
                x.len() == st.x.len()
                    && g.len() == st.guess.len()
                    && x.iter().zip(&st.x).all(|(a, b)| *a == b.to_bits())
                    && g.iter().zip(&st.guess).all(|(a, b)| *a == guess(b))
            })
    }
}

impl Clone for ContentsCache {
    fn clone(&self) -> Self {
        Self(std::sync::Mutex::new(self.lock().clone()))
    }
}

/// A cache: every two are equal (a state's value is its fields').
impl PartialEq for ContentsCache {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl InteriorState {
    /// Whether a chamber is lit.
    pub fn lit(&self) -> bool {
        self.islands.iter().any(|s| s.lit.iter().any(Option::is_some))
    }

    /// Whether anything runs: a chamber lit or a commanded link open (only
    /// valves and vents have a position).
    pub fn busy(&self) -> bool {
        self.lit() || self.islands.iter().any(|s| s.position.iter().any(|&p| p > 0.0))
    }
}

impl std::fmt::Debug for Interior {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let ids: Vec<u32> = self.islands.iter().map(|i| i.id).collect();
        let engines: Vec<&str> = self.engines.iter().map(|e| e.id.as_str()).collect();
        write!(f, "Interior {{ {:?}, islands {ids:?}, engines {engines:?} }}", self.name)
    }
}

/// Two interiors are equal when they are the same build's same islands and
/// engines (the solvers are built from them deterministically).
impl PartialEq for Interior {
    fn eq(&self, other: &Self) -> bool {
        let ids = |i: &Interior| i.islands.iter().map(|x| x.id).collect::<Vec<_>>();
        self.name == other.name && ids(self) == ids(other) && self.engines == other.engines
    }
}

fn text(values: &Params, key: &str) -> Option<String> {
    values.get(key).and_then(Value::text).map(str::to_string)
}

fn num(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::num)
}

/// The part an element belongs to (a joint's: its first side's).
fn owner_part(b: &Built, o: Owner) -> u32 {
    match o {
        Owner::Part(p) | Owner::Component { part: p, .. } => p,
        Owner::Joint(j) => b.joints[j as usize].a.0,
    }
}

/// An element's own parameters (its part's or its component's).
fn values_of(b: &Built, o: Owner) -> &Params {
    match o {
        Owner::Part(p) => &b.parts[p as usize].values,
        Owner::Component { part, index } => &b.parts[part as usize].components[index as usize].values,
        Owner::Joint(j) => &b.parts[b.joints[j as usize].a.0 as usize].values,
    }
}

/// The netlist of `elems` (indices into `net`, ascending): their nets in
/// the whole's order, each net's terminals in the whole's order.
fn sub_network(net: &Network, elems: &[usize]) -> Network {
    let mut local = vec![u32::MAX; net.elements.len()];
    for (k, &i) in elems.iter().enumerate() {
        local[i] = k as u32;
    }
    let mut used: Vec<u32> = elems.iter().flat_map(|&i| net.elements[i].terminals.iter().map(|t| t.1)).collect();
    used.sort_unstable();
    used.dedup();
    let mut map = vec![u32::MAX; net.nets.len()];
    for (k, &n) in used.iter().enumerate() {
        map[n as usize] = k as u32;
    }
    let nets = (used.iter())
        .map(|&n| Net {
            terminals: (net.nets[n as usize].terminals.iter())
                .filter(|(e, _)| local[*e as usize] != u32::MAX)
                .map(|&(e, t)| (local[e as usize], t))
                .collect(),
        })
        .collect();
    let elements = (elems.iter())
        .map(|&i| {
            let e = &net.elements[i];
            let terminals = e.terminals.iter().map(|(name, n)| (name.clone(), map[*n as usize])).collect();
            Element { terminals, ..e.clone() }
        })
        .collect();
    Network { domain: net.domain, elements, nets }
}

/// A part's centre (craft axes): the middle of its primitives' extent along
/// its axis, on its axis.
fn centre(b: &Built, p: u32) -> DVec3 {
    let bp = &b.parts[p as usize];
    let length = num(bp.value("length")).unwrap_or(0.0);
    bp.pose.point(DVec3::Z * (0.5 * length))
}

/// The liquid's loading temperature (K): a cryogen at its normal boiling
/// point, a storable at [`STORABLE_K`].
fn loading_k(fl: &props::Fluid) -> f64 {
    let nbp = fl.t_sat(ATM);
    if nbp < CRYOGEN_K {
        nbp
    } else {
        STORABLE_K
    }
}

impl Interior {
    /// The interior of build `b` on its library, or why its networks do not
    /// assemble (an element the solvers do not run yet, a loading that does
    /// not fit).
    pub fn of(b: &Built, lib: &Library) -> Result<Interior, String> {
        let props = Props::standard();
        let net = b.network(Domain::Fluids);
        let mut specs: Vec<Option<fluid::Spec>> =
            fluid::specs_from_built(b, lib, props)?.into_iter().map(Some).collect();
        let island_of = net.islands();
        let count = island_of.iter().map(|&k| k as usize + 1).max().unwrap_or(0);
        let mut groups: Vec<Vec<usize>> = vec![Vec::new(); count];
        for (i, e) in net.elements.iter().enumerate() {
            if let Some(t) = e.terminals.first() {
                groups[island_of[t.1 as usize] as usize].push(i);
            }
        }
        let power = power::Circuit::of(b, lib)?.map(Arc::new);
        let cabin = cabin_of(b);
        let mut interior = Interior {
            name: b.name.clone(),
            islands: Vec::new(),
            engines: Vec::new(),
            thrusters: Vec::new(),
            cabin,
            power,
        };
        for (id, elems) in groups.into_iter().enumerate() {
            if elems.is_empty() {
                continue;
            }
            let sub = sub_network(net, &elems);
            let own: Vec<fluid::Spec> = elems.iter().map(|&i| specs[i].take().expect("one spec each")).collect();
            let fnet = FluidNet::new(&sub, own, props).map_err(|e| format!("fluid island {id}: {e}"))?;
            let island = island(b, lib, props, id as u32, sub, fnet, interior.islands.len(), &mut interior)?;
            interior.islands.push(Arc::new(island));
        }
        Ok(interior)
    }

    /// The interior of the piece holding parts `kept` (build part ids): the
    /// islands whose home it holds and its engines on them; `None` if it
    /// holds no island.
    pub fn subset(&self, kept: &[u32]) -> Option<Interior> {
        let islands: Vec<Arc<Island>> = self.islands.iter().filter(|i| kept.contains(&i.home)).cloned().collect();
        if islands.is_empty() {
            return None;
        }
        let engines = (self.engines.iter())
            .filter(|e| kept.contains(&e.part))
            .filter_map(|e| {
                let id = self.islands[e.island].id;
                let k = islands.iter().position(|i| i.id == id)?;
                Some(Engine { island: k, ..e.clone() })
            })
            .collect();
        let thrusters = (self.thrusters.iter())
            .filter(|t| kept.contains(&t.part))
            .filter_map(|t| {
                let id = self.islands[t.island].id;
                Some(Thruster { island: islands.iter().position(|i| i.id == id)?, ..t.clone() })
            })
            .collect();
        let cabin = self.cabin.clone().filter(|c| kept.contains(&c.part));
        Some(Interior { name: self.name.clone(), islands, engines, thrusters, cabin, power: self.power.clone() })
    }

    /// The state at loading.
    pub fn initial(&self) -> InteriorState {
        let islands = self.islands.iter().map(|i| i.initial.clone()).collect();
        InteriorState {
            islands,
            throttle: 0.0,
            starting: Vec::new(),
            release_armed: false,
            power: self.power.as_ref().map(|c| c.solver.initial(0.0)),
            cabin: self.cabin.as_ref().map(|_| Default::default()),
            cache: ContentsCache::default(),
        }
    }

    /// The state of this piece (holding parts `kept`) from the state `s` of
    /// `whole`: each island as the whole had it; in one a split cut, the
    /// valves of parts now elsewhere shut and their chambers out.
    pub fn carry(&self, whole: &Interior, s: &InteriorState, kept: &[u32]) -> InteriorState {
        let islands = (self.islands.iter())
            .map(|isl| {
                let k = whole.islands.iter().position(|w| w.id == isl.id).expect("a piece's island is the whole's");
                let mut st = s.islands[k].clone();
                for &(l, p) in &isl.commanded {
                    if !kept.contains(&p) {
                        st.position[l] = 0.0;
                    }
                }
                for (c, p) in isl.chambers.iter().enumerate() {
                    if !kept.contains(p) {
                        st.lit[c] = None;
                    }
                }
                st
            })
            .collect();
        let starting = s.starting.iter().copied().filter(|(p, _)| kept.contains(p)).collect();
        let power = (self.power.as_ref()).zip(s.power.as_ref()).map(|(c, p)| c.solver.carry(p, kept));
        InteriorState {
            islands,
            throttle: s.throttle,
            starting,
            release_armed: false,
            power,
            cabin: self.cabin.as_ref().and(s.cabin),
            cache: ContentsCache::default(),
        }
    }

    /// The state of `whole` from two pieces' (a merge): each island from the
    /// piece that has it, the first's if both do.
    pub fn merge(whole: &Interior, parts: &[(&Interior, &InteriorState)]) -> InteriorState {
        let islands = (whole.islands.iter())
            .map(|w| {
                (parts.iter())
                    .find_map(|(i, s)| i.islands.iter().position(|x| x.id == w.id).map(|k| s.islands[k].clone()))
                    .unwrap_or_else(|| w.initial.clone())
            })
            .collect();
        let throttle = parts.first().map_or(0.0, |(_, s)| s.throttle);
        let starting = parts.iter().flat_map(|(_, s)| s.starting.iter().copied()).collect();
        let states: Vec<&PowerState> = parts.iter().filter_map(|(_, s)| s.power.as_ref()).collect();
        let power = whole.power.as_ref().map(|c| c.solver.merge(&states));
        let cabin = whole.cabin.as_ref().and(parts.iter().find_map(|(_, s)| s.cabin));
        let cache = ContentsCache::default();
        InteriorState { islands, throttle, starting, release_armed: false, power, cabin, cache }
    }

    /// Whether island `k` is busy in `s`: a chamber lit, or a commanded
    /// link open other than a standing valve at rest (an engine's valve, a
    /// vent, a thruster firing, a valve still stroking): it then steps;
    /// otherwise it holds. An isolation valve left open with everything
    /// downstream shut moves nothing (FOUNDATION-3: an open RCS isolation
    /// valve must not keep a coasting vessel live).
    /// With `thrusters` false, its thrusters firing do not count (the
    /// vessel's own question, [`Self::busy`]).
    fn island_busy(&self, k: usize, s: &InteriorState, thrusters: bool) -> bool {
        let (isl, st) = (&self.islands[k], &s.islands[k]);
        let thruster = |l: usize| self.thrusters.iter().any(|t| t.island == k && t.link == l);
        let moving =
            |l: usize| (!isl.standing.contains(&l) || st.stroke[l] != st.position[l]) && (thrusters || !thruster(l));
        st.lit.iter().any(Option::is_some) || isl.commanded.iter().any(|&(l, _)| st.position[l] > 0.0 && moving(l))
    }

    /// Whether any island is busy, its thrusters aside (the vessel then flies
    /// live ticks; thrusters fire only inside a tick, for its holds, and are
    /// shut at its end, so a hold never keeps a vessel live by itself).
    pub fn busy(&self, s: &InteriorState) -> bool {
        (0..self.islands.len()).any(|k| self.island_busy(k, s, false))
    }

    /// A quiet interval of `dt` (a coast): the power circuit on its quiet law
    /// in sunlight `env` (the fluids hold: no coast law yet). For the
    /// vessel's coast lattice. Returns what happened, for the ship's log.
    pub fn coast(&self, s: &mut InteriorState, dt: f64, env: &PowerEnv) -> Vec<(String, bool)> {
        let mut log = Vec::new();
        if let Some(c) = &self.power {
            let ps = s.power.get_or_insert_with(|| c.solver.initial(0.0));
            c.step(ps, dt, env, true, &mut log);
        }
        self.scrub(s, dt);
        log
    }

    /// The cabin's air over `dt` (`net::scrubber`): its bed takes CO₂ while
    /// its fan's load is powered (the power circuit as it now stands).
    fn scrub(&self, s: &mut InteriorState, dt: f64) {
        let Some(cabin) = &self.cabin else { return };
        let fan = match (&self.power, &s.power) {
            (Some(c), Some(ps)) => c.solver.load(&c.net, &cabin.fan).is_some_and(|k| c.solver.powered(ps, k)),
            _ => false,
        };
        let air = s.cabin.get_or_insert_with(Default::default);
        *air = cabin.scrubber.step(air, fan, dt);
    }

    /// Whether a load on one of `parts` (build part ids) is powered now:
    /// D083's "powered" for a build, read at its control parts (none
    /// without a power circuit).
    pub fn powers(&self, s: &InteriorState, parts: &[u32]) -> bool {
        let (Some(c), Some(ps)) = (&self.power, &s.power) else { return false };
        (0..c.solver.loads())
            .any(|k| parts.contains(&c.solver.part_of(c.solver.load_element(k))) && c.solver.powered(ps, k))
    }

    /// The parts with a load switched on and unpowered (D083's powered and
    /// dead, from the solved circuit).
    pub fn unpowered(&self, s: &InteriorState) -> Vec<u32> {
        (self.power.as_ref()).zip(s.power.as_ref()).map(|(c, p)| c.unpowered(p)).unwrap_or_default()
    }

    /// Whether every engine started has been lit at least `settle` s (none
    /// still starting) and one is lit.
    pub fn settled(&self, s: &InteriorState, settle: f64) -> bool {
        let lit: Vec<f64> = (self.engines.iter())
            .filter_map(|e| {
                let st = &s.islands[e.island];
                st.lit[e.chamber].map(|t0| st.t - t0)
            })
            .collect();
        s.starting.is_empty() && !lit.is_empty() && lit.iter().all(|&t| t >= settle)
    }

    /// Whether an engine is lit.
    pub fn lit(&self, s: &InteriorState) -> bool {
        self.engines.iter().any(|e| s.islands[e.island].lit[e.chamber].is_some())
    }

    /// Each engine's thrust (N, at least zero: a nozzle never pulls; flow
    /// separation is not modelled) and propellant flow (kg/s) at the state,
    /// at ambient pressure `p`.
    pub fn per_engine(&self, s: &InteriorState, p: f64) -> Vec<(f64, f64)> {
        let env = Env { accel: 0.0, p_ambient: p };
        let outs: Vec<Option<Vec<(f64, crate::net::engine::Outputs)>>> = (self.islands.iter().zip(&s.islands))
            .map(|(i, st)| st.lit.iter().any(Option::is_some).then(|| i.fluid.engines(st, env)))
            .collect();
        (self.engines.iter())
            .map(|e| {
                let Some(o) = outs[e.island].as_ref().and_then(|o| o.get(e.chamber)) else { return (0.0, 0.0) };
                let thrust = o.1.thrust.max(0.0);
                let mdot = if o.1.isp > 0.0 { o.1.thrust / (o.1.isp * crate::net::engine::G0) } else { 0.0 };
                (thrust, mdot.max(0.0))
            })
            .collect()
    }

    /// Each engine's chamber pressure (Pa) at the state (zero while unlit).
    pub fn chamber_pressures(&self, s: &InteriorState) -> Vec<f64> {
        let env = Env { accel: 0.0, p_ambient: 0.0 };
        (self.engines.iter())
            .map(|e| {
                let st = &s.islands[e.island];
                if st.lit[e.chamber].is_none() {
                    return 0.0;
                }
                self.islands[e.island].fluid.engines(st, env).get(e.chamber).map_or(0.0, |o| o.0)
            })
            .collect()
    }

    /// The engines' output at the state, at ambient pressure `p`: the
    /// summed thrust and flow, the thrust-weighted mount and direction, the
    /// smallest gimbal range of the engines giving thrust.
    pub fn output(&self, s: &InteriorState, p: f64) -> Thrust {
        let per = self.per_engine(s, p);
        let (mut thrust, mut mdot, mut pos, mut dir, mut gimbal) = (0.0, 0.0, DVec3::ZERO, DVec3::ZERO, f64::INFINITY);
        for (e, &(f, m)) in self.engines.iter().zip(&per) {
            if f > 0.0 {
                thrust += f;
                mdot += m;
                pos += e.pos * f;
                dir += e.dir * f;
                gimbal = gimbal.min(e.gimbal);
            }
        }
        let (pos, dir) =
            if thrust > 0.0 { (pos / thrust, dir.normalize_or(DVec3::Z)) } else { (DVec3::ZERO, DVec3::Z) };
        Thrust { thrust, mdot, pos, dir, gimbal: if gimbal.is_finite() { gimbal } else { 0.0 } }
    }

    /// The gimbals of the engines lit at the state: the slowest one's rate
    /// (rad/s) and the smallest rate over range (s⁻¹: how fast the thrust
    /// can sweep its range, the actuators' bandwidth); both infinite when
    /// no lit engine gimbals.
    pub fn gimbal_limits(&self, s: &InteriorState) -> (f64, f64) {
        (self.engines.iter())
            .filter(|e| e.gimbal > 0.0 && s.islands[e.island].lit[e.chamber].is_some())
            .fold((f64::INFINITY, f64::INFINITY), |(r, b), e| (r.min(e.rate), b.min(e.rate / e.gimbal)))
    }

    /// Each engine's thrust at its gimbal point on its part (body axes),
    /// along `dir` (the engines' realised direction, deflecting together)
    /// or its own: (part id, force, at), for the joints.
    pub fn pushes(&self, s: &InteriorState, p: f64, dir: Option<DVec3>) -> Vec<(u32, DVec3, DVec3)> {
        (self.engines.iter().zip(self.per_engine(s, p)))
            .filter(|(_, (f, _))| *f > 0.0)
            .map(|(e, (f, _))| (e.part, dir.unwrap_or(e.dir).normalize_or(DVec3::Z) * f, e.pos))
            .collect()
    }

    /// Each thruster's push if fired at full duty from the state `s` at
    /// ambient pressure `p` (aligned with `thrusters`): its feed as the state
    /// holds it, so a shut isolation valve or an empty bottle gives none.
    /// Found by firing every thruster of an island at once in a copy of its
    /// state and solving it [`PROBE`] seconds on (the solver's state, not a
    /// guess: a manifold dead-ended behind its locked-up regulator carries
    /// nothing until a thruster opens); several firing at once, each sees
    /// the manifold's droop under all of them.
    pub fn couples(&self, s: &InteriorState, p: f64) -> Vec<Couple> {
        let mut out = vec![Couple::default(); self.thrusters.len()];
        let env = Env { accel: 0.0, p_ambient: p };
        for (k, isl) in self.islands.iter().enumerate() {
            let mine: Vec<usize> = (0..self.thrusters.len()).filter(|&i| self.thrusters[i].island == k).collect();
            if mine.is_empty() {
                continue;
            }
            let mut all = s.islands[k].clone();
            for &i in &mine {
                isl.fluid.fire(&mut all, self.thrusters[i].link, 1.0);
            }
            let probe = all.t + PROBE;
            if isl.fluid.cut(&mut all, probe, env).is_err() {
                continue;
            }
            for push in isl.fluid.pushes(&all, env) {
                if let Some(&i) = mine.iter().find(|&&i| self.thrusters[i].link == push.link) {
                    out[i] = Couple { at: push.at, force: push.dir * push.thrust };
                }
            }
        }
        out
    }

    /// Fires each thruster at its duty (aligned with `thrusters`; 0 shut, 1
    /// open, between a pulsed valve's average).
    pub fn fire(&self, s: &mut InteriorState, duties: &[f64]) {
        for (t, &d) in self.thrusters.iter().zip(duties) {
            self.islands[t.island].fluid.fire(&mut s.islands[t.island], t.link, d);
        }
    }

    /// The reaction control's isolation (`ShipCommand::Rcs`): opens (`on`)
    /// or shuts the standing valves of every island with a thruster on a
    /// part whose id `selector` names (an id, a prefix ending in `*`);
    /// shutting also shuts its thrusters. Returns how many islands it named.
    pub fn rcs(&self, s: &mut InteriorState, selector: &str, on: bool) -> usize {
        let named = |id: &str| match selector.strip_suffix('*') {
            Some(prefix) => id.starts_with(prefix),
            None => id == selector,
        };
        let mut count = 0;
        for (k, isl) in self.islands.iter().enumerate() {
            let mine: Vec<&Thruster> = (self.thrusters.iter()).filter(|t| t.island == k && named(&t.id)).collect();
            if mine.is_empty() {
                continue;
            }
            count += 1;
            let st = &mut s.islands[k];
            for &l in &isl.standing {
                st.position[l] = if on { 1.0 } else { 0.0 };
            }
            if !on {
                for t in mine {
                    isl.fluid.fire(st, t.link, 0.0);
                }
            }
        }
        count
    }

    /// Steps every busy island over a tick of `dt` from its clock, under the
    /// proper acceleration `accel` (body axes) at ambient pressure `p`
    /// (held over the tick), the pilot's `throttle` over it. A compartment
    /// at its depletion level shuts its island's engines there (inside the
    /// step); a step the solver cannot take shuts the island down; the
    /// throttle closing shuts every engine at the tick's end (no throttling
    /// yet: an engine runs at its feed's flow). Returns what happened, for
    /// the ship's log (text, alarm).
    pub fn step(&self, s: &mut InteriorState, dt: f64, accel: DVec3, p: f64, throttle: f64) -> Vec<(String, bool)> {
        self.step_in(s, dt, (accel, p, throttle), &PowerEnv::default())
    }

    /// [`Self::step`] with the power circuit in the sunlight `env` (craft
    /// axes): the vessel's live tick.
    pub fn step_in(
        &self,
        s: &mut InteriorState,
        dt: f64,
        (accel, p, throttle): (DVec3, f64, f64),
        env: &PowerEnv,
    ) -> Vec<(String, bool)> {
        let mut log = Vec::new();
        for k in 0..self.islands.len() {
            if !self.island_busy(k, s, true) {
                continue;
            }
            let isl = &self.islands[k];
            let env = Env { accel: accel.dot(isl.axis), p_ambient: p };
            s.islands[k].anchor = s.islands[k].t;
            let t_end = s.islands[k].t + dt;
            // The starting engines' chambers light at their epochs, inside
            // the tick (the lattice stays the tick's).
            let failed = loop {
                let due = (s.starting.iter())
                    .filter(|(p, at)| *at <= t_end && self.engines.iter().any(|e| e.part == *p && e.island == k))
                    .map(|&(_, at)| at)
                    .fold(f64::INFINITY, f64::min);
                let to = if due.is_finite() { due } else { t_end };
                if let Err(e) = self.run_to(k, &mut s.islands[k], to, env, &mut log) {
                    break Some(e);
                }
                if !due.is_finite() {
                    break None;
                }
                let (lit, rest): (Vec<_>, Vec<_>) = s.starting.iter().partition(|(_, at)| *at <= due);
                s.starting = rest;
                for (part, _) in lit {
                    for e in self.engines.iter().filter(|e| e.part == part && e.island == k) {
                        for &c in &e.chambers {
                            isl.fluid.ignite(&mut s.islands[k], c);
                        }
                    }
                }
            };
            let st = &mut s.islands[k];
            if let Some(e) = failed {
                log.push((
                    format!("fluid island {}: the solver failed ({e:?}); its engines and valves shut", isl.id),
                    true,
                ));
                self.shut_island(k, st);
                for &(l, _) in &isl.commanded {
                    st.position[l] = 0.0;
                }
            }
        }
        // Power each tick, in the sunlight the vessel passes; then the
        // cabin's air.
        if let Some(c) = &self.power {
            let ps = s.power.get_or_insert_with(|| c.solver.initial(0.0));
            c.step(ps, dt, env, false, &mut log);
        }
        self.scrub(s, dt);
        if s.throttle > 0.0 && throttle <= 0.0 && s.lit() {
            log.push(("the throttle closed: engines shut down".to_string(), false));
            self.command(s, "*", false);
        }
        s.throttle = throttle;
        log
    }

    /// Steps island `k`'s state to its clock's `t` (the lattice from its
    /// anchor, then a cut), shutting its engines at a depletion event.
    fn run_to(
        &self,
        k: usize,
        st: &mut FluidState,
        t: f64,
        env: Env,
        log: &mut Vec<(String, bool)>,
    ) -> Result<(), crate::net::kit::Failure> {
        let isl = &self.islands[k];
        while let Some((Event::LiquidLow { volume }, _)) = isl.fluid.advance(st, t, env, &isl.watch)? {
            let name = isl.net.elements[isl.places_element(volume)].name.clone();
            log.push((format!("{name}: depleted, its engines cut off"), false));
            self.shut_island(k, st);
        }
        isl.fluid.cut(st, t, env)
    }

    /// Shuts every engine of island `k` (its valves and chambers).
    fn shut_island(&self, k: usize, st: &mut FluidState) {
        for e in self.engines.iter().filter(|e| e.island == k) {
            shut(e, st);
        }
    }

    /// The engines' layer-1 logic (D128) on a command: lights (`on`) or
    /// shuts the engines whose part id `selector` names (an id, or a prefix
    /// ending in `*`). Returns how many it named.
    pub fn command(&self, s: &mut InteriorState, selector: &str, on: bool) -> usize {
        let named = |id: &str| match selector.strip_suffix('*') {
            Some(prefix) => id.starts_with(prefix),
            None => id == selector,
        };
        let picked: Vec<&Engine> = self.engines.iter().filter(|e| named(&e.id)).collect();
        for e in &picked {
            let (isl, st) = (&self.islands[e.island], &mut s.islands[e.island]);
            let starting = s.starting.iter().any(|(p, _)| *p == e.part);
            if !on {
                shut(e, st);
                s.starting.retain(|(p, _)| *p != e.part);
            } else if st.lit[e.chamber].is_none() && !starting {
                // The start (E, NETWORKS's stand-in until the controller's
                // sequence): valves open; a pressure-fed engine lights at
                // once (its tanks push propellant at once); a pumped one
                // spins its turbopumps to their design speed (a start
                // cartridge's work) and lights [`LIGHT_DELAY`] later, once
                // propellant has passed the pumps.
                for &l in &e.valves {
                    st.position[l] = 1.0;
                }
                for &k in &e.shafts {
                    let design = isl.fluid.shaft_speed(st, k).1;
                    isl.fluid.spin(st, k, design);
                }
                if e.shafts.is_empty() {
                    for &c in &e.chambers {
                        isl.fluid.ignite(st, c);
                    }
                } else {
                    s.starting.push((e.part, st.t + LIGHT_DELAY));
                }
            }
        }
        picked.len()
    }

    /// Mass aboard (kg): every volume's liquid and gas.
    pub fn mass(&self, s: &InteriorState) -> f64 {
        (self.islands.iter().zip(&s.islands)).map(|(i, st)| i.fluid.totals(st).0).fold(0.0, |a, b| a + b)
    }

    /// Where the contents sit: each compartment's liquid as a slug, every
    /// gas as a point mass (craft axes), and the part of each, in volume
    /// order. Cached in the state ([`ContentsCache`]).
    pub fn contents(&self, s: &InteriorState) -> Contents {
        let mut cache = s.cache.lock();
        if let Some((key, c)) = cache.as_ref() {
            if ContentsCache::matches(key, &s.islands) {
                return c.clone();
            }
        }
        let c = self.contents_now(s);
        *cache = Some((ContentsCache::key(&s.islands), c.clone()));
        c
    }

    /// [`Self::contents`] computed: each volume's closure.
    fn contents_now(&self, s: &InteriorState) -> Contents {
        let props = Props::standard();
        let mut c = Contents::default();
        let Contents { slugs, points, slug_parts, point_parts } = &mut c;
        for (isl, st) in self.islands.iter().zip(&s.islands) {
            for (v, place) in isl.places.iter().enumerate() {
                let (liquid, gases, p, t_l, _) = isl.fluid.contents(st, v);
                let gas: f64 = gases.iter().fold(0.0, |a, b| a + b);
                match place.at {
                    Where::Column { base, axis, radius, height, liquid: id } => {
                        let mut h = 0.0;
                        if let (Some(id), true) = (id, liquid > 0.0) {
                            let rho = props.fluids[id].liquid(t_l, p).rho;
                            h = (liquid / (rho * PI * radius * radius)).min(height);
                            slugs.push(Slug { mass: liquid, base, axis, height: h, radius });
                            slug_parts.push(place.part);
                        }
                        points.push((base + axis * (0.5 * (h + height)), gas));
                        point_parts.push(place.part);
                    }
                    Where::Point(at) => {
                        points.push((at, liquid + gas));
                        point_parts.push(place.part);
                    }
                }
            }
        }
        c
    }

    /// The contents' mass properties by part (part id, mass properties),
    /// for the joints.
    pub fn by_part(&self, s: &InteriorState) -> Vec<(u32, MassProps)> {
        let Contents { slugs, points, slug_parts: sp, point_parts: pp } = self.contents(s);
        let mut out: Vec<(u32, MassProps)> = Vec::new();
        for (sl, &p) in slugs.iter().zip(&sp) {
            let com = sl.base + sl.axis * (0.5 * sl.height);
            out.push((
                p,
                MassProps { mass: sl.mass, com, inertia: solid_cylinder(sl.mass, sl.radius, sl.height, sl.axis) },
            ));
        }
        for (&(at, m), &p) in points.iter().zip(&pp) {
            if m > 0.0 {
                out.push((p, MassProps { mass: m, com: at, inertia: DMat3::ZERO }));
            }
        }
        out
    }
}

impl Island {
    /// The netlist element of volume `v`.
    fn places_element(&self, v: usize) -> usize {
        (0..self.net.elements.len())
            .find(|&e| self.fluid.volume(&self.net, &self.net.elements[e].name) == Some(v))
            .unwrap_or(0)
    }
}

/// The merged state of `whole`'s interior from two pieces' (definition,
/// state) for a docking: `None` when the whole has none.
pub fn merged(
    whole: &Option<Arc<Interior>>,
    pieces: [(&Option<Arc<Interior>>, &Option<InteriorState>); 2],
) -> Option<InteriorState> {
    let w = whole.as_deref()?;
    let parts: Vec<(&Interior, &InteriorState)> =
        pieces.iter().filter_map(|(i, s)| i.as_deref().zip(s.as_ref())).collect();
    Some(Interior::merge(w, &parts))
}

/// Shuts engine `e` in its island's state: its valves shut, its chamber out.
fn shut(e: &Engine, st: &mut FluidState) {
    for &l in &e.valves {
        st.position[l] = 0.0;
    }
    for &c in &e.chambers {
        st.lit[c] = None;
    }
}

/// The element's terminal nets other than its outlet.
fn feed_nets(e: &Element) -> Vec<u32> {
    e.terminals.iter().filter(|t| t.0 != "outlet").map(|t| t.1).collect()
}

/// The regulator feeding volume element `e` of `sub` (an element with a
/// terminal on one of its non-outlet nets), if any.
fn regulator_of(sub: &Network, e: usize) -> Option<usize> {
    let nets = feed_nets(&sub.elements[e]);
    (0..sub.elements.len()).find(|&r| {
        sub.elements[r].model == "regulator" && sub.elements[r].terminals.iter().any(|t| nets.contains(&t.1))
    })
}

/// The pressurant gas (table name) upstream of regulator `r`: the gas of a
/// volume on its other terminal.
fn pressurant_of(b: &Built, sub: &Network, r: usize, fed: usize) -> Option<&'static str> {
    let reg = &sub.elements[r];
    let nets: Vec<u32> = reg.terminals.iter().map(|t| t.1).collect();
    (0..sub.elements.len())
        .filter(|&e| e != fed && matches!(sub.elements[e].model.as_str(), "gas_volume" | "volume"))
        .filter(|&e| sub.elements[e].terminals.iter().any(|t| nets.contains(&t.1)))
        .find_map(|e| text(values_of(b, sub.elements[e].owner), "gas").and_then(|g| props::table_name(&g)))
}

/// A compartment's equivalent column in part `bp` (see the module): its
/// bottom, unit axis, radius and height; `None` for a part without a
/// diameter and length.
fn column(bp: &BuiltPart, name: &str) -> Option<(DVec3, DVec3, f64, f64)> {
    let r = num(bp.value("diameter"))? / 2.0;
    let length = num(bp.value("length"))?;
    let area = PI * r * r;
    let total: f64 = bp.shape.volumes.values().fold(0.0, |a, v| a + v) / area;
    let mut z = 0.5 * (length - total);
    for (n, v) in &bp.shape.volumes {
        if n == name {
            return Some((bp.pose.point(DVec3::Z * z), bp.pose.dir(DVec3::Z).normalize(), r, v / area));
        }
        z += v / area;
    }
    None
}

/// Island `id` of build `b` (its netlist `sub` and solver `fnet`): its
/// loading, places, commanded links and chambers; its engines are added to
/// `interior` (as island `index`).
#[allow(clippy::too_many_arguments)]
fn island(
    b: &Built,
    lib: &Library,
    tables: &'static Props,
    id: u32,
    sub: Network,
    fnet: FluidNet,
    index: usize,
    interior: &mut Interior,
) -> Result<Island, String> {
    let n_volumes = (0..sub.elements.len()).filter(|&e| fnet.volume(&sub, &sub.elements[e].name).is_some()).count();
    let mut places = vec![Place { part: 0, at: Where::Point(DVec3::ZERO) }; n_volumes];
    let mut fills: Vec<Option<Fill>> = vec![None; n_volumes];
    let (mut commanded, mut chambers) = (Vec::new(), Vec::new());
    let mut axis = None;
    let mut home = None;
    for (k, e) in sub.elements.iter().enumerate() {
        let part = owner_part(b, e.owner);
        let bp = &b.parts[part as usize];
        let local = e.name.rsplit('/').next().unwrap_or(&e.name);
        if let Some(v) = fnet.volume(&sub, &e.name) {
            home.get_or_insert(part);
            let values = values_of(b, e.owner);
            let liquid = match e.model.as_str() {
                "gas_volume" => None,
                _ => text(values, &format!("{local}_fluid"))
                    .or_else(|| text(values, "fluid"))
                    .and_then(|f| props::table_name(&f))
                    .filter(|t| tables.fluid(t).is_some_and(props::Fluid::has_liquid)),
            };
            let at = match (e.owner, column(bp, local)) {
                (Owner::Part(_), Some((base, ax, radius, height))) => {
                    axis.get_or_insert(ax);
                    Where::Column { base, axis: ax, radius, height, liquid: liquid.and_then(|l| tables.fluid_id(l)) }
                }
                _ => Where::Point(centre(b, part)),
            };
            places[v] = Place { part, at };
            // The ullage's pressure and gas (see the module).
            let reg = regulator_of(&sub, k);
            let reg_values = reg.map(|r| values_of(b, sub.elements[r].owner));
            let design = lib.designs.get(&bp.design);
            let burst = design.and_then(|d| d.rated.get("burst_pressure")).map(|r| r.value / BURST_FACTOR);
            let p = match (e.model.as_str(), reg_values) {
                ("gas_volume", _) => num(values.get("pressure")).unwrap_or(ATM),
                (_, Some(rv)) => num(rv.get("set_pressure")).unwrap_or(ATM),
                _ => num(bp.value("design_pressure")).or(burst).unwrap_or(ATM),
            };
            let gas = match e.model.as_str() {
                "gas_volume" => text(values, "gas").and_then(|g| props::table_name(&g)),
                _ => reg.and_then(|r| pressurant_of(b, &sub, r, k)),
            }
            .unwrap_or("helium");
            let volume = match e.owner {
                Owner::Part(_) => bp.shape.volumes.get(local).copied(),
                _ => num(values.get("volume")),
            }
            .unwrap_or(0.0);
            fills[v] = Some(match liquid {
                Some(l) => {
                    let fl = tables.fluid(l).expect("a table");
                    let t = num(values.get(&format!("{local}_temperature"))).unwrap_or_else(|| loading_k(fl));
                    let fill = num(values.get(&format!("{local}_fill"))).unwrap_or(0.0);
                    let kg = fill * volume * fl.liquid(t, p).rho;
                    Fill { liquid: kg, t_liquid: t, p, t_gas: t, gas: gas.into() }
                }
                None => Fill { liquid: 0.0, t_liquid: BOTTLE_K, p, t_gas: BOTTLE_K, gas: gas.into() },
            });
        }
        if matches!(e.model.as_str(), "valve" | "vent" | "cold_gas_thruster") {
            if let Some(l) = fnet.link(&sub, &e.name) {
                commanded.push((l, part));
            }
        }
        if let Some(c) = fnet.chamber(&sub, &e.name) {
            chambers.push((c, part));
        }
    }
    let initial = fnet.initial(0.0, &fills).map_err(|e| format!("fluid island {id}: {e}"))?;
    let watch = (fills.iter().enumerate())
        .filter_map(|(v, f)| f.as_ref().filter(|f| f.liquid > 0.0).map(|f| (v, RESIDUAL * f.liquid)))
        .collect();
    chambers.sort_unstable();
    // Engines: a chamber on an engine part (an element of the part itself).
    for e in &sub.elements {
        let (Some(c), Owner::Part(p)) = (fnet.chamber(&sub, &e.name), e.owner) else { continue };
        let bp = &b.parts[p as usize];
        let own = |o: Owner| matches!(o, Owner::Part(q) | Owner::Component { part: q, .. } if q == p);
        let valves = (sub.elements.iter())
            .filter(|v| v.model == "valve" && own(v.owner))
            .filter_map(|v| fnet.link(&sub, &v.name))
            .collect();
        let chambers =
            sub.elements.iter().filter(|x| own(x.owner)).filter_map(|x| fnet.chamber(&sub, &x.name)).collect();
        let shafts = (sub.elements.iter())
            .filter(|x| x.model == "turbine" && own(x.owner))
            .filter_map(|x| fnet.shaft(&sub, &x.name))
            .collect();
        let mount = bp.surfaces.iter().find(|s| s.name == "mount");
        let (pos, dir) = match mount {
            Some(m) => (bp.pose.point(m.frame.pos), bp.pose.dir(m.frame.normal).normalize_or(DVec3::Z)),
            None => (centre(b, p), bp.pose.dir(DVec3::Z).normalize_or(DVec3::Z)),
        };
        let (gimbal, rate) = gimbal(bp, lib);
        interior.engines.push(Engine {
            id: bp.id.clone(),
            part: p,
            island: index,
            chamber: c,
            chambers,
            valves,
            shafts,
            pos,
            dir,
            gimbal,
            rate,
        });
    }
    let standing = standing_and_thrusters(b, &sub, &fnet, index, interior);
    Ok(Island {
        id,
        net: sub,
        fluid: fnet,
        home: home.unwrap_or(0),
        initial,
        places,
        commanded,
        standing,
        chambers: chambers.into_iter().map(|(_, p)| p).collect(),
        axis: axis.unwrap_or(DVec3::Z),
        watch,
    })
}

/// A build's crew cabin with life support ([`Cabin`]): the first
/// `life_support.sorbent` in a part holding a `cabin` volume; its bed takes
/// its crew's CO₂ for its days (crew × days × `co2_rate`, the type's law
/// read back), for the crew it was sized for (E: the crew aboard until a
/// mission says who flies), in the cabin's air volume.
fn cabin_of(b: &Built) -> Option<Cabin> {
    b.parts.iter().enumerate().find_map(|(p, bp)| {
        let volume = *bp.shape.volumes.get("cabin")?;
        let bed = bp.components.iter().find(|c| c.type_id == "life_support.sorbent")?;
        let n = |k: &str| bed.values.get(k).and_then(Value::num);
        let (crew, days, rate) = (n("crew")?, n("days")?, n("co2_rate")?);
        let scrubber = crate::net::scrubber::Scrubber::new(crew * days * rate, crew, rate / 86_400.0, volume);
        Some(Cabin { scrubber, part: p as u32, fan: format!("{}:{}/fan", bp.id, bed.name) })
    })
}

/// The standing valves of island `index` of build `b` (netlist `sub`,
/// solver `fnet`): its valves that belong to none of `interior`'s engines;
/// its thrusters are added to `interior`.
fn standing_and_thrusters(
    b: &Built,
    sub: &Network,
    fnet: &FluidNet,
    index: usize,
    interior: &mut Interior,
) -> Vec<usize> {
    for e in sub.elements.iter().filter(|e| e.model == "cold_gas_thruster") {
        if let Some(link) = fnet.link(sub, &e.name) {
            let part = owner_part(b, e.owner);
            let id = b.parts[part as usize].id.clone();
            interior.thrusters.push(Thruster { island: index, link, part, id });
        }
    }
    let engine_valves: Vec<usize> =
        (interior.engines.iter()).filter(|e| e.island == index).flat_map(|e| e.valves.iter().copied()).collect();
    (sub.elements.iter())
        .filter(|v| v.model == "valve")
        .filter_map(|v| fnet.link(sub, &v.name))
        .filter(|l| !engine_valves.contains(l))
        .collect()
}

/// A hydraulic actuator's rated speed when its type states none (m/s, E:
/// a TVC servo-actuator's no-load rate, 0.1-0.25 m/s; with a small engine's
/// 5 cm stroke over ±5° it turns the gimbal about 20°/s, the Merlins' rate).
pub const ACTUATOR_SPEED: f64 = 0.1;

/// An engine part's gimbal: its range (rad) and the rate its actuators turn
/// it (rad/s), or (0, 0) when it cannot gimbal. The range is its `mount`
/// surface's when that surface is an articulated gimbal (a fixed mount has
/// none); the rate is the slowest of its actuators' (components of the
/// `actuator` family): each one's `speed` (m/s; [`ACTUATOR_SPEED`] when it
/// states none) over the lever arm its `stroke` spans the whole range with,
/// stroke / (2·sin range) (derived). A gimbal with no actuator does not
/// turn.
pub fn gimbal(bp: &BuiltPart, lib: &Library) -> (f64, f64) {
    use crate::craft_model::mount::{Motion, Mount};
    let range = (bp.surfaces.iter())
        .filter(|s| s.name == "mount")
        .find_map(|s| match s.mount {
            Mount::Articulated { motion: Motion::Gimbal, range, .. } => Some(range * PI / 180.0),
            _ => None,
        })
        .unwrap_or(0.0);
    if range <= 0.0 {
        return (0.0, 0.0);
    }
    let rate = (bp.components.iter())
        .filter(|c| lib.components.get(&c.type_id).is_some_and(|t| t.family == "actuator"))
        .filter_map(|c| {
            let value = |k: &str| num(c.values.get(k).or_else(|| c.derived.get(k)));
            let stroke = value("stroke")?;
            let speed = value("speed").unwrap_or(ACTUATOR_SPEED);
            (stroke > 0.0).then(|| speed * 2.0 * crate::math::sin(range) / stroke)
        })
        .fold(f64::INFINITY, f64::min);
    if rate.is_finite() {
        (range, rate)
    } else {
        (0.0, 0.0)
    }
}

#[cfg(test)]
#[path = "interior_tests.rs"]
mod tests;
