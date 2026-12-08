//! D129: the course of events is the same at every warp
//! (`docs/technical/warp-invariance.md`). A craft of parts with events (an
//! engine restart with its settling, a burn, a shutdown, a separation, the
//! lattices' eclipses, boil-off and venting, failure fates drawn from a
//! save's seed) is flown over a long span in one pass and in the game's
//! frames at 1×, 100×, 10⁴× and 10⁵×, and the whole fleet is compared bit
//! for bit (`Vessel: PartialEq`), with a hash of each vessel's saved form
//! and, on a difference, the first field that differs.
//!
//! The frames are the game's (`crates/game/src/state.rs` `advance`, `step`,
//! `rails_block`; `crates/game/src/fleet.rs`): 60 fps, the span asked for
//! ramped at most ×2 a frame, rails warp refused while any vessel is live
//! (capped at 4×), the 10 km bubble first, then each vessel in chunks of
//! 2,000 budget units by `advance_frame` (which stops where a vessel goes
//! live inside a frame), the clock held back at the slowest vessel, a
//! breakup split between frames, and the look-ahead extending the line.
//! The emulation is a copy of those rules, kept short; if the game's change,
//! change it here too.
//!
//! The divergences this audit found are reproduced by the `#[ignore]`d
//! tests at the end: each asserts the D129 property and fails today. Run
//! them with `cargo test -p sim --test warp_course -- --ignored`; the fix
//! un-ignores its test.

use sim::craft::command::ShipCommand;
use sim::craft::{craft_of, CraftId};
use sim::ephem::Ephemeris;
use sim::kepler::Elements;
use sim::sol;
use sim::systems::OrderKind;
use sim::time::Epoch;
use sim::vessel::{bubble, Controls, HoldMode, Phase, TargetState, Vessel, VesselId, VesselIds, TICK};
use sim::world::World;
use std::sync::Arc;

fn world() -> World {
    let path = format!("{}/../../{}", env!("CARGO_MANIFEST_DIR"), sol::EPHEMERIS_PATH);
    World::sol(Arc::new(Ephemeris::from_bytes(&std::fs::read(path).unwrap()).unwrap()))
}

fn t0() -> Epoch {
    sol::sol_epoch().add_seconds(2.0 * 86_400.0)
}

/// The game's frame: 60 fps.
const DT: f64 = 1.0 / 60.0;
/// Physics warp's top level (`game::state::WARP_LEVELS[MAX_PHYSICS_WARP]`).
const PHYSICS_WARP: f64 = 4.0;
/// `game::fleet::{CHUNK_UNITS, MAX_CHUNKS, GROWTH}`.
const CHUNK_UNITS: usize = 2_000;
const MAX_CHUNKS: usize = 256;
const GROWTH: f64 = 2.0;
/// `game::state::LOOKAHEAD_STEPS_PER_FRAME`, and about a low orbit ahead.
const LOOKAHEAD_STEPS: usize = 1_500;
const LOOKAHEAD: f64 = 6_000.0;

/// The game's fleet, each vessel's controls as set, its clock and the span
/// it moved last frame.
#[derive(Clone)]
struct Game {
    fleet: Vec<Vessel>,
    set: Vec<Controls>,
    /// The light delay of every vessel's settings (`Some`: through its helm,
    /// `Vessel::acting_controls`, as the game's `fleet_controls`; `None`:
    /// acted on as set, as aboard).
    delay: Option<f64>,
    /// `(a, b)`: vessel `a` holds on vessel `b`, its target state and stored
    /// path fed at the clock each frame (the game's `navball::feed_hold`).
    target_of: Option<(usize, usize)>,
    ids: VesselIds,
    clock: Epoch,
    last: f64,
    frames: usize,
    /// The vessels a bubble ever held (D082), and from when.
    members: Vec<(VesselId, Epoch)>,
    /// The warp stops taken (D128), in the order taken: as the game, each
    /// frame takes them after the advance (the vessel held the clock there).
    stops: Vec<(VesselId, Epoch, String)>,
}

impl Game {
    fn new(fleet: Vec<Vessel>, set: Vec<Controls>, ids: VesselIds) -> Self {
        let clock = fleet[0].time;
        Game {
            fleet,
            set,
            delay: None,
            target_of: None,
            ids,
            clock,
            last: 0.0,
            frames: 0,
            members: Vec::new(),
            stops: Vec::new(),
        }
    }

    /// The controls each vessel acts on in a frame from the clock.
    fn acting(&mut self, w: &World) -> Vec<Controls> {
        if let Some((a, b)) = self.target_of {
            let (anchor, r, v) = self.fleet[b].state_at(w, self.clock);
            self.set[a].target = Some(TargetState { anchor, epoch: self.clock, r, v });
        }
        let (clock, delay) = (self.clock, self.delay);
        (self.fleet.iter_mut().zip(&self.set))
            .map(|(v, c)| match delay {
                Some(d) => {
                    *v.controls_mut() = *c;
                    v.acting_controls(clock, Some(d))
                }
                None => *c,
            })
            .collect()
    }

    /// `game::state::rails_block` for this fleet: refused while any vessel
    /// is live or produces thrust (no pad, no rails floor in orbit).
    fn rails_allowed(&self) -> bool {
        !self.fleet.iter().any(|v| matches!(v.phase, Phase::Powered { .. }) || v.engine_running())
    }

    /// One frame at `warp` towards at most `end` (`game::state::advance`).
    fn frame(&mut self, w: &World, warp: f64, end: Epoch) {
        let acting = self.acting(w);
        let warp = if self.rails_allowed() { warp } else { warp.min(PHYSICS_WARP) };
        let wanted = DT * warp;
        let span = if self.last > 0.0 { wanted.min(GROWTH * self.last) } else { wanted };
        let target = self.clock.add_seconds(span);
        let target = if target > end { end } else { target };
        // No craft passes an epoch where a craft near it may go live
        // (`bubble::frame_target`, the game's `step`).
        let target = bubble::frame_target(w, &self.fleet, target);
        // A target hold's target path through the frame (the game's
        // `feed_hold`, `Vessel::set_target_path`).
        if let Some((a, b)) = self.target_of {
            let path = self.fleet[b].path_as_target(w, target, usize::MAX);
            self.fleet[a].set_target_path(path);
        }
        let before = self.clock;
        let of = |i: usize| acting[i];
        bubble::advance(w, &mut self.fleet, &of, target);
        for v in &self.fleet {
            if v.in_bubble() && !self.members.iter().any(|m| m.0 == v.id()) {
                self.members.push((v.id(), v.time));
            }
        }
        let mut clock = target;
        for (v, c) in self.fleet.iter_mut().zip(&acting) {
            for _ in 0..MAX_CHUNKS {
                let was = v.time;
                let (reached, spent) = v.advance_frame(w, target, c, CHUNK_UNITS);
                let stopped = matches!(&v.phase, Phase::Coasting { trajectory } if trajectory.finished());
                let more =
                    target.seconds_since(reached) > TICK && matches!(v.phase, Phase::Coasting { .. }) && !stopped;
                if !(more && (reached > was || spent > 0)) {
                    break;
                }
            }
            let stopped = matches!(&v.phase, Phase::Coasting { trajectory } if trajectory.finished());
            if !stopped && v.time.seconds_since(target) < -TICK && v.time < clock {
                clock = v.time;
            }
        }
        self.clock = clock;
        self.last = clock.seconds_since(before);
        self.take_stops();
        self.split_all(w);
        for v in &mut self.fleet {
            v.extend_coast(w, clock.add_seconds(LOOKAHEAD), LOOKAHEAD_STEPS);
        }
        self.frames += 1;
    }

    /// Takes every vessel's warp stop (`game::state::advance` drops the warp
    /// there; the vessel advances on).
    fn take_stops(&mut self) {
        for v in &mut self.fleet {
            if let Some(s) = v.take_warp_stop() {
                self.stops.push((v.id(), s.at, s.why));
            }
        }
    }

    /// Applies every breakup waiting (the game builds it on a task and
    /// applies it in a later frame; the vessel waits at its epoch).
    fn split_all(&mut self, w: &World) {
        let mut k = 0;
        while k < self.fleet.len() {
            if let Some(plan) = self.fleet[k].plan_breakup() {
                let crafts = plan.crafts();
                let pieces = self.fleet[k].split(w, &plan, &crafts, &mut self.ids);
                let piece = self.set[k].for_piece();
                self.set.extend(pieces.iter().map(|_| piece));
                self.fleet.extend(pieces);
            } else {
                k += 1;
            }
        }
    }

    /// Frames at `warp` until the clock reaches `end`.
    fn fly(&mut self, w: &World, warp: f64, end: Epoch) {
        let mut still = 0;
        while self.clock < end {
            let before = self.clock;
            self.frame(w, warp, end);
            still = if self.clock == before { still + 1 } else { 0 };
            assert!(still < 1_000, "the clock stalled at {:?}", self.clock);
        }
    }

    /// The whole fleet in one call each (every split applied at once), to
    /// `end`: the reference.
    fn one_pass(&mut self, w: &World, end: Epoch) {
        let mut k = 0;
        while k < self.fleet.len() {
            let c = self.set[k];
            self.fleet[k].advance(w, end, &c, usize::MAX);
            self.take_stops();
            if self.fleet[k].plan_breakup().is_some() {
                self.split_all(w);
                continue;
            }
            k += 1;
        }
        self.clock = end;
    }
}

/// FNV-1a over a vessel's saved form: RON prints each f64 in its shortest
/// form that reads back to the same bits, so equal bits give equal text.
fn hash(v: &Vessel) -> u64 {
    ron::ser::to_string(v)
        .expect("a vessel serialises")
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3))
}

/// The first field where `a` and `b` differ: the path of field names to
/// the first differing line of their pretty saved forms, and both lines.
fn first_difference(a: &Vessel, b: &Vessel) -> String {
    let pretty = |v: &Vessel| ron::ser::to_string_pretty(v, ron::ser::PrettyConfig::default()).expect("serialises");
    let (sa, sb) = (pretty(a), pretty(b));
    let mut path: Vec<(usize, String)> = Vec::new();
    for (la, lb) in sa.lines().zip(sb.lines()) {
        let indent = la.len() - la.trim_start().len();
        while path.last().is_some_and(|(i, _)| *i >= indent) {
            path.pop();
        }
        if la != lb {
            let names: Vec<&str> = path.iter().map(|(_, n)| n.as_str()).collect();
            return format!("{} :: {} | {}", names.join("."), la.trim(), lb.trim());
        }
        if let Some((name, _)) = la.trim().split_once(':') {
            if !name.contains(' ') && !name.contains('"') {
                path.push((indent, name.to_string()));
            }
        }
    }
    "the saved forms agree (a difference outside them)".into()
}

/// Asserts `framed` ends as `reference`: the same vessels, bit for bit
/// (each line extended alike first, as the stored line is the truth only
/// up to where it was computed).
fn assert_same_course(w: &World, framed: &mut Game, reference: &mut Game, what: &str) {
    let ids = |g: &Game| g.fleet.iter().map(|v| v.id()).collect::<Vec<_>>();
    assert_eq!(ids(framed), ids(reference), "{what}: the fleet");
    for (a, b) in framed.fleet.iter_mut().zip(reference.fleet.iter_mut()) {
        if let (Some(ta), Some(tb)) = (a.trajectory(), b.trajectory()) {
            let until =
                if ta.computed_until() > tb.computed_until() { ta.computed_until() } else { tb.computed_until() };
            a.extend_coast(w, until, usize::MAX);
            b.extend_coast(w, until, usize::MAX);
        }
        assert_eq!(a.time, b.time, "{what}: vessel {:?}'s time", a.id());
        if a != b {
            panic!("{what}: vessel {:?} differs; first: {}", a.id(), first_difference(a, b));
        }
        println!("{what}: vessel {:?} {:016x} ({} frames)", a.id(), hash(a), framed.frames);
    }
    // The warp stops (D128) at the same epochs: the reference's first one
    // per vessel among the frames' (a frame takes each, so later ones come
    // too).
    for stop in &reference.stops {
        assert!(framed.stops.contains(stop), "{what}: the warp stop {stop:?} not in {:?}", framed.stops);
    }
}

/// The Falcon 9's second stage with Crew Dragon (`falcon9-crew#0-11`) in a
/// 400 km orbit, its fates drawn from the save's `seed`.
fn upper_stage(w: &World, seed: u64) -> (Vessel, VesselIds) {
    let earth = w.find("Earth").unwrap();
    let el = Elements { a: 6_778_137.0, e: 0.0005, i: 0.9, raan: 1.0, argp: 0.5, mean_anomaly: 0.0 };
    let (r, v) = el.to_state(earth.gm);
    let craft = craft_of(&CraftId("falcon9-crew#0-11".into()));
    let mut s = Vessel::coasting(w, VesselId(1), t0(), earth.node, r, v, &craft);
    s.seed_fates(seed);
    assert!(matches!(s.phase, Phase::Coasting { .. }));
    let mut ids = VesselIds::default();
    ids.allocate();
    (s, ids)
}

/// The orders of the span (epochs off every lattice and frame): the MVac's
/// restart (its start sequence settles the propellant with the nitrogen
/// pods first), its shutdown 20 s later, Dragon's separation hours on.
fn orders(v: &mut Vessel) -> [Epoch; 3] {
    let ignite = t0().add_seconds(3_000.123);
    let cut = ignite.add_seconds(20.0);
    let separate = t0().add_seconds(20_000.5);
    v.order_at(ignite, OrderKind::Command(ShipCommand::Ignite("s2".into()))).unwrap();
    v.order_at(cut, OrderKind::Command(ShipCommand::Shutdown("s2".into()))).unwrap();
    v.order_at(separate, OrderKind::Command(ShipCommand::Separate("dragon separation".into()))).unwrap();
    [ignite, cut, separate]
}

fn controls() -> Controls {
    Controls { throttle: 1.0, sas: true, hold: HoldMode::Prograde, ..Controls::default() }
}

/// A save's seed whose fate for the MVac's restart is below (`fails`) or
/// far above the hazard of one start, `per_start` (D105 §6.3).
fn seed_for(launch: Epoch, owner: &str, mode: &str, per_start: f64, fails: bool) -> u64 {
    let hazard = sim::systems::failure::fates::per_event(per_start);
    (0u64..)
        .find(|&s| {
            let e = sim::systems::failure::fates::threshold(s, launch, owner, mode);
            if fails {
                e < 0.5 * hazard
            } else {
                e > 1.0
            }
        })
        .expect("a seed")
}

/// The owner and per-start rate of the MVac's restart mode.
fn restart_mode(v: &Vessel) -> (String, f64) {
    let def = v.ship_def().expect("a craft of parts");
    let modes = sim::systems::failure::modes(&def);
    let (owner, _, _, m) = modes.iter().find(|(_, _, _, m)| m.mode == "restart").expect("the MVac's restart mode");
    let sim::catalog::Hazard::PerStart(p) = m.hazard else { panic!("per start") };
    (def.owner_id(*owner).to_string(), p)
}

/// The MVac's ignitions left, if the vessel has it.
fn mvac_ignitions(v: &Vessel) -> Option<u32> {
    let def = v.ship_def()?;
    let i = def.engines.iter().position(|e| e.id == "s2.mvac")?;
    Some(v.ship()?.engines[i].ignitions)
}

fn events(g: &Game) -> Vec<String> {
    g.fleet
        .iter()
        .flat_map(|v| {
            v.ship_events().iter().map(move |e| format!("{:?} +{:.3} s {}", v.id(), e.at.seconds_since(t0()), e.text))
        })
        .collect()
}

/// Flies the upper stage with `seed` over `span` in one pass and at each
/// warp, and checks every run ends the same; at 1× over `span_1x` only.
fn same_course(seed: u64, span: f64, span_1x: f64, warps: &[f64]) -> Game {
    let w = world();
    let (mut v, ids) = upper_stage(&w, seed);
    orders(&mut v);
    let start = Game::new(vec![v], vec![controls()], ids);
    let mut reference = start.clone();
    let end = t0().add_seconds(span);
    reference.one_pass(&w, end);
    let mut short = start.clone();
    let end_1x = t0().add_seconds(span_1x);
    short.one_pass(&w, end_1x);
    let mut at_1x = start.clone();
    at_1x.fly(&w, 1.0, end_1x);
    assert_same_course(&w, &mut at_1x, &mut short, "1×");
    let mut stops = None;
    for &warp in warps {
        let mut framed = start.clone();
        framed.fly(&w, warp, end);
        assert_same_course(&w, &mut framed, &mut reference.clone(), &format!("{warp}×"));
        let at = stops.get_or_insert_with(|| framed.stops.clone());
        assert_eq!(&framed.stops, at, "{warp}×: the warp stops");
    }
    for s in stops.unwrap_or_default() {
        println!("warp stop: {s:?}");
    }
    for e in events(&reference) {
        println!("{e}");
    }
    reference
}

/// Two days of the upper stage with Dragon (its MVac restarted and shut
/// down, Dragon separated hours later, then both pieces coasting through
/// 30 eclipses with their lattices), fates on and no failure drawn: the
/// same fleet, bit for bit, in one pass and in frames at every warp.
#[test]
fn the_upper_stage_and_dragon_fly_the_same_course_at_every_warp() {
    let w = world();
    let (v, _) = upper_stage(&w, 0);
    let (owner, per_start) = restart_mode(&v);
    let seed = seed_for(v.time, &owner, "restart", per_start, false);
    let before = mvac_ignitions(&v);
    let g = same_course(seed, 2.0 * 86_400.0, 3_100.0, &[100.0, 1e4, 1e5]);
    assert_eq!(g.fleet.len(), 2, "Dragon separated from the stage");
    let after = g.fleet.iter().find_map(mvac_ignitions).expect("the stage");
    assert_eq!(Some(after), before.map(|n| n - 1), "the MVac restarted once");
}

/// Notifications off (D128, software-layers.md §5): the course's risk (the
/// stage's computer shed at +12.7 h, on the piece split off) stops
/// nothing, and the flight is the same bits as one pass.
#[test]
fn with_notifications_off_nothing_stops_warp() {
    let w = world();
    let (mut v, ids) = upper_stage(&w, 0);
    orders(&mut v);
    v.set_notify(false);
    let start = Game::new(vec![v], vec![controls()], ids);
    let end = t0().add_seconds(1.5 * 86_400.0);
    let mut reference = start.clone();
    reference.one_pass(&w, end);
    let mut framed = start.clone();
    framed.fly(&w, 1e5, end);
    assert_same_course(&w, &mut framed, &mut reference, "10⁵×, notifications off");
    assert!(framed.stops.is_empty() && reference.stops.is_empty(), "{:?}", framed.stops);
    assert!(framed.fleet.iter().all(|v| !v.notify()), "the piece keeps the craft's setting");
}

/// The same span with a seed whose fate makes the MVac's restart fail
/// uncontained (D105): the failure, its explosion and the breakup it causes
/// happen at the same tick, and the pieces fly on the same, at every warp.
#[test]
fn an_uncontained_restart_fails_the_same_at_every_warp() {
    let w = world();
    let (v, _) = upper_stage(&w, 0);
    let (owner, per_start) = restart_mode(&v);
    let seed = seed_for(v.time, &owner, "restart", per_start, true);
    let g = same_course(seed, 86_400.0, 3_100.0, &[1e4, 1e5]);
    let failed = events(&g).iter().any(|e| e.contains("uncontained failure"));
    assert!(failed, "the restart failed: {:#?}", events(&g));
}

// ---------------------------------------------------------------------
// The bare minimum (D128, software-layers.md §3): layer 1 alone, no ship
// software running (no SAS, no program), the craft set up and left.
// ---------------------------------------------------------------------

/// Crew Dragon as Demo-1 flew it, its seats empty: the craft's definition
/// with no crew, registered for the test.
fn uncrewed_dragon() -> CraftId {
    let base = CraftId("dragon-uncrewed".into());
    let mut def = sim::craft::load_definition(&sim::craft::default_craft_dir().join("falcon9-crew")).unwrap();
    def.parts.iter_mut().for_each(|p| p.crew = 0);
    def.spec.crew = 0;
    let ship = Arc::make_mut(def.ship.as_mut().expect("a craft of parts"));
    ship.seats.iter_mut().for_each(|s| s.item = 0);
    sim::craft::registry::register(&base, def);
    CraftId("dragon-uncrewed#0-7".into())
}

/// Dragon alone (`#0-7`: capsule, nose, heat shield, trunk and fins) in the
/// upper stage's 400 km orbit, set up (software-layers.md §3): not
/// rotating, its trunk's cells (body +X) on the Sun, or `ahead` 45° of it
/// along the ecliptic (the way the Sun moves, so the cells see it at 45° or
/// better for three months).
fn dragon_alone(w: &World, craft: &CraftId, ahead: bool) -> (Vessel, VesselIds) {
    let earth = w.find("Earth").unwrap();
    let sun = w.find("Sun").unwrap();
    let el = Elements { a: 6_778_137.0, e: 0.0005, i: 0.9, raan: 1.0, argp: 0.5, mean_anomaly: 0.0 };
    let (r, v) = el.to_state(earth.gm);
    let mut d = Vessel::coasting(w, VesselId(1), t0(), earth.node, r, v, &craft_of(craft));
    let k = w.snapshot(t0()).relative(sun.node, earth.node);
    let to_sun = k.r.normalize();
    let along = (k.v - to_sun * k.v.dot(to_sun)).normalize();
    let aim = if ahead { (to_sun + along).normalize() } else { to_sun };
    d.set_attitude(sim::vessel::Attitude {
        q: glam::DQuat::from_rotation_arc(glam::DVec3::X, aim),
        omega: glam::DVec3::ZERO,
    });
    assert!(matches!(d.phase, Phase::Coasting { .. }));
    let mut ids = VesselIds::default();
    ids.allocate();
    (d, ids)
}

/// Whether the vessel coasts torque-free (no SAS: layer 1 holds no
/// attitude, software-layers.md §3).
fn free(v: &Vessel) -> bool {
    v.segment().and_then(|s| s.limbo()).is_some_and(|l| l.pointing.rule() == sim::vessel::pointing::Rule::Free)
}

/// Dragon's batteries' charge as a share of their capacity, and the loads
/// without power.
fn dragon_power(v: &Vessel) -> (f64, usize) {
    let (def, s) = (v.ship_def().unwrap(), v.ship().unwrap());
    let (charge, capacity) =
        (def.batteries.iter().zip(&s.batteries)).fold((0.0, 0.0), |(c, k), (d, b)| (c + b.charge, k + d.item.capacity));
    (charge / capacity, s.unpowered.len())
}

/// An uncrewed Dragon on layer 1 alone coasts three months with nothing
/// stopping warp (D128: "enough to coast for months if everything is set
/// up"): its life support switched off (nobody aboard), its cells keep its
/// batteries charged through every eclipse, nothing is shed, and the
/// flight is the same bits in one pass, at 10⁵× and over a window at 1×.
#[test]
fn an_uncrewed_dragon_coasts_three_months_on_layer_1_with_nothing_stopping_warp() {
    let w = world();
    let (mut v, ids) = dragon_alone(&w, &uncrewed_dragon(), true);
    let off = OrderKind::Command(ShipCommand::Power("dragon.eclss".into(), false));
    v.order_at(t0().add_seconds(0.5), off).unwrap();
    let start = Game::new(vec![v], vec![Controls::default()], ids);
    let end_1x = t0().add_seconds(600.0);
    let (mut at_1x, mut short) = (start.clone(), start.clone());
    at_1x.fly(&w, 1.0, end_1x);
    short.one_pass(&w, end_1x);
    assert_same_course(&w, &mut at_1x, &mut short, "1×");
    let end = t0().add_seconds(90.0 * 86_400.0);
    let mut reference = start.clone();
    reference.one_pass(&w, end);
    let mut framed = start.clone();
    framed.fly(&w, 1e5, end);
    assert_same_course(&w, &mut framed, &mut reference, "10⁵×");
    for e in events(&reference) {
        println!("{e}");
    }
    let stops: Vec<_> = [&at_1x, &framed, &reference].iter().flat_map(|g| g.stops.clone()).collect();
    assert!(stops.is_empty(), "{stops:?}");
    let (charge, shed) = dragon_power(&framed.fleet[0]);
    println!("after 90 days: the batteries at {:.1} %, {shed} loads shed", 100.0 * charge);
    assert!(charge > 0.5 && shed == 0, "{charge} {shed}");
    assert!(free(&framed.fleet[0]), "torque-free");
}

/// Crew Dragon on layer 1 alone, four aboard: its life support holds the
/// cabin's air (CO₂ near 0.2 kPa by RESEARCH's η·Q·c) until its LiOH runs
/// low, and warp stops when the stock has a day left (crew at risk, the
/// built-in line, ~9 days in: 60 kg take 41.4 kg of CO₂, four crew make
/// 4.16 kg a day), then again as the CO₂ climbs past its limit once the
/// sorbent is spent: at the same epochs in one pass, at 10⁵×, and at 1×
/// over a window across the first.
#[test]
fn crew_dragon_on_layer_1_stops_warp_as_its_consumables_run_low() {
    let w = world();
    let (v, ids) = dragon_alone(&w, &CraftId("falcon9-crew#0-7".into()), false);
    let start = Game::new(vec![v], vec![Controls::default()], ids);
    let day = 86_400.0;
    let end = t0().add_seconds(10.5 * day);
    let mut reference = start.clone();
    reference.one_pass(&w, end);
    let mut framed = start.clone();
    framed.fly(&w, 1e5, end);
    assert_same_course(&w, &mut framed, &mut reference, "10⁵×");
    for s in &framed.stops {
        println!("warp stop at +{:.3} days: {}", s.1.seconds_since(t0()) / day, s.2);
    }
    let (id, at, why) = framed.stops.first().cloned().expect("a warp stop");
    assert!(why.contains("runs out within a day"), "{why}");
    let days = at.seconds_since(t0()) / day;
    assert!((days - 8.95).abs() < 0.1, "{days} days");
    assert!(framed.stops.iter().skip(1).any(|s| s.2.contains("CO₂ over its limit")), "{:?}", framed.stops);
    let co2 = |g: &Game| g.fleet[0].ship().unwrap().cabin.as_ref().unwrap().co2;
    let mut early = start.clone();
    early.one_pass(&w, t0().add_seconds(day));
    assert!((co2(&early) - 198.8).abs() < 2.0, "{} Pa a day in", co2(&early));
    // At 1×, ten minutes across the stop's epoch.
    let mut before = start.clone();
    before.one_pass(&w, at.add_seconds(-300.0));
    assert!(before.stops.is_empty(), "{:?}", before.stops);
    let (mut at_1x, mut short) = (before.clone(), before.clone());
    let after = at.add_seconds(300.0);
    at_1x.fly(&w, 1.0, after);
    short.one_pass(&w, after);
    assert_same_course(&w, &mut at_1x, &mut short, "1× across the stop");
    assert_eq!(at_1x.stops, vec![(id, at, why)], "1×: the stop at the same epoch");
    assert!(free(&framed.fleet[0]), "torque-free");
}

/// Frames of `v` towards `target` until it reaches it or holds at a warp
/// stop (the game's frame loop for one vessel).
fn frames_until(w: &World, v: &mut Vessel, target: Epoch) -> Epoch {
    let mut reached = v.time;
    for _ in 0..MAX_CHUNKS {
        reached = v.advance_frame(w, target, &Controls::default(), CHUNK_UNITS).0;
        if target.seconds_since(reached) <= TICK || v.warp_stop().is_some() {
            break;
        }
    }
    reached
}

/// A warp stop raised at a frame's last lattice point holds the vessel at
/// the stop's epoch, as one raised earlier in the frame does (D128: the
/// game drops the warp there), and the course on is the same bits as one
/// pass: Crew Dragon, four aboard, its life support switched off after its
/// first check (+60 s, which only records the risks it starts with), in a
/// frame that ends 30 s after the next check.
#[test]
fn a_warp_stop_at_a_frames_last_lattice_point_holds_the_vessel_there() {
    let w = world();
    let (mut framed, _) = dragon_alone(&w, &CraftId("falcon9-crew#0-7".into()), false);
    let primed = t0().add_seconds(90.0);
    assert_eq!(frames_until(&w, &mut framed, primed), primed);
    assert!(framed.warp_stop().is_none(), "nothing at the first check");
    let off = OrderKind::Command(ShipCommand::Power("dragon.eclss".into(), false));
    framed.order_at(t0().add_seconds(91.0), off).unwrap();
    let mut one = framed.clone();
    let reached = frames_until(&w, &mut framed, t0().add_seconds(150.0));
    let stop = framed.take_warp_stop().expect("a warp stop");
    let (at, held) = (stop.at.seconds_since(t0()), reached.seconds_since(t0()));
    println!("warp stop at +{at:.0} s, held at +{held:.0} s: {}", stop.why);
    assert!(stop.why.contains("the life support is out"), "{}", stop.why);
    assert_eq!(stop.at, t0().add_seconds(120.0), "at the next lattice check");
    assert_eq!(reached, stop.at, "held at the stop's epoch");
    let end = t0().add_seconds(600.0);
    assert_eq!(frames_until(&w, &mut framed, end), end);
    one.advance(&w, end, &Controls::default(), usize::MAX);
    assert_eq!(one.take_warp_stop(), Some(stop), "one pass: the same stop");
    if let (Some(ta), Some(tb)) = (framed.trajectory(), one.trajectory()) {
        let until = if ta.computed_until() > tb.computed_until() { ta.computed_until() } else { tb.computed_until() };
        framed.extend_coast(&w, until, usize::MAX);
        one.extend_coast(&w, until, usize::MAX);
    }
    assert_eq!(framed.time, one.time);
    assert!(framed == one, "the course differs: {}", first_difference(&framed, &one));
}

// ---------------------------------------------------------------------
// Divergences (warp-invariance.md, "Divergences found"): each test asserts
// D129 and fails today. Un-ignore with the fix.
// ---------------------------------------------------------------------

/// `craft::small`'s rocket coasting in a 400 km orbit at mean anomaly `m`.
fn small_at(w: &World, id: u64, m: f64) -> Vessel {
    let earth = w.find("Earth").unwrap();
    let el = Elements { a: 6_778_137.0, e: 0.0005, i: 0.9, raan: 1.0, argp: 0.5, mean_anomaly: m };
    let (r, v) = el.to_state(earth.gm);
    let s = Vessel::coasting(w, VesselId(id), t0(), earth.node, r, v, &sim::craft::small::rocket());
    assert!(matches!(s.phase, Phase::Coasting { .. }));
    s
}

/// The angle (degrees) between two attitudes.
fn angle(a: &Vessel, b: &Vessel) -> f64 {
    let d = (a.attitude.q.inverse() * b.attitude.q).normalize();
    2.0 * d.w.abs().min(1.0).acos().to_degrees()
}

fn two_runs(start: &Game, w: &World, span: f64) -> (Game, Game) {
    let end = t0().add_seconds(span);
    let mut at_1x = start.clone();
    at_1x.fly(w, 1.0, end);
    let mut fast = start.clone();
    fast.fly(w, 1e5, end);
    (at_1x, fast)
}

/// D1: the TARGET hold on a vessel reads the target's stored path at each
/// control tick (`vessel::hold::TargetPath`, fed each frame through the
/// frame's end), so the holder turns the same way at every warp. Before the
/// fix it aimed at a state fed at each frame's clock and carried at
/// constant velocity (16.7 ms old at most at 1×, a whole 300 s frame at
/// 10⁵×): 102.2° apart after 300 s.
#[test]
fn d1_a_target_hold_on_a_vessel_is_the_same_at_every_warp() {
    let w = world();
    let (mut a, mut b) = (small_at(&w, 1, 0.0), small_at(&w, 2, 0.000_7));
    let hold = Controls { sas: true, hold: HoldMode::Target, ..Controls::default() };
    let sas = Controls { sas: true, ..Controls::default() };
    // Both already coasting on their own pointing (a coast restarts on its
    // first advance): a change of the target's course inside a frame
    // reaches the holder from the next frame's path (D1's open part).
    a.advance(&w, t0(), &hold, usize::MAX);
    b.advance(&w, t0(), &sas, usize::MAX);
    let mut start = Game::new(vec![a, b], vec![hold, sas], VesselIds::default());
    start.target_of = Some((0, 1));
    let (x, y) = two_runs(&start, &w, 300.0);
    let deg = angle(&x.fleet[0], &y.fleet[0]);
    println!("TARGET hold: 1× and 10⁵× attitudes {deg:.3}° apart after 300 s");
    assert_eq!(x.fleet[0].attitude, y.fleet[0].attitude, "{deg:.3}° apart");
}

/// D2: an uncrewed vessel's new setting (prograde instead of holding its
/// attitude), sent at t₀ with a 1.3 s light delay, reaches it at t₀ + 1.3 s
/// and acts from there at every warp: the advance stops at the arrival as
/// at an order's epoch (`vessel::helm`, `Helm::reached`). Before the fix
/// the vessel acted on it from the first frame start after the arrival
/// (`Helm::acting`, once per frame): 1.32 s at 1×, a whole 300 s frame at
/// 10⁵×, 109.5° apart after 300 s. The game's other delayed commands
/// (`game::commands::InFlight`: plans, holds, the sequence's edits) are
/// still applied at frame starts (warp-invariance.md D2).
#[test]
fn d2_an_uncrewed_setting_acts_at_its_arrival_at_every_warp() {
    let w = world();
    let mut v = small_at(&w, 1, 0.0);
    v.set_crew(0);
    let prograde = Controls { sas: true, hold: HoldMode::Prograde, ..Controls::default() };
    let mut start = Game::new(vec![v], vec![prograde], VesselIds::default());
    start.delay = Some(1.3);
    let (x, y) = two_runs(&start, &w, 300.0);
    let deg = angle(&x.fleet[0], &y.fleet[0]);
    println!("delayed setting: 1× and 10⁵× attitudes {deg:.3}° apart after 300 s");
    assert_eq!(x.fleet[0].attitude, y.fleet[0].attitude, "{deg:.3}° apart");
}

/// D3: a craft 2 km behind another that lights its engines at an order's
/// epoch joins its 10 km bubble (D082) at that epoch at every warp: each
/// frame is capped where a craft may go live near another
/// (`bubble::frame_target`), so no neighbour passes it before the rule is
/// judged there. Before the fix, at 10⁵× the neighbour was already advanced
/// to the end of the frame where the other went live and never joined
/// (0.152 m apart after 300 s, a coast against live ticks).
#[test]
fn d3_a_neighbour_joins_the_bubble_at_the_same_epoch_at_every_warp() {
    let w = world();
    let (mut a, b) = (small_at(&w, 1, 0.000_3), small_at(&w, 2, 0.0));
    a.order_at(t0().add_seconds(100.37), OrderKind::Stage).unwrap();
    let sas = Controls { sas: true, throttle: 1.0, ..Controls::default() };
    let mut ids = VesselIds::default();
    ids.allocate();
    ids.allocate();
    let start = Game::new(vec![a, b], vec![sas, sas], ids);
    let (x, y) = two_runs(&start, &w, 300.0);
    let (bx, by) = (&x.fleet[1], &y.fleet[1]);
    let d = (bx.state(&w).1 - by.state(&w).1).length();
    let joined = |g: &Game| {
        g.members.iter().map(|(id, t)| format!("{id:?} at +{:.3} s", t.seconds_since(t0()))).collect::<Vec<_>>()
    };
    println!(
        "bubble: the neighbour {d:.6} m apart at 1× and 10⁵× after 300 s; first seen in a bubble at a frame's end at 1×: {:?}; at 10⁵×: {:?}",
        joined(&x),
        joined(&y)
    );
    assert!(!x.members.is_empty() && !y.members.is_empty(), "a bubble formed at both warps");
    let (mut x, mut y) = (x, y);
    assert_same_course(&w, &mut x, &mut y, "1× against 10⁵×");
}
