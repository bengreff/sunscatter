//! Splitting a vessel (D032, D083; `docs/technical/parts.md`): a set of its
//! parts leaves as a new vessel, a full vessel with its own trajectory,
//! aerodynamics and heating.
//!
//! A split is a rigid-body event at the vessel's time, so it is as
//! deterministic as that time (a live tick's end, or wherever a caller
//! stopped the vessel): the stored trajectory stays the truth, a coasting
//! vessel's pieces start new coast segments at the split epoch, and chunked
//! equals single pass.
//!
//! * **Pieces** ([`SplitPlan`]): the connected groups of parts once the
//!   attachments crossing the split are cut, joined across the ties that
//!   hold (a loop's joints, a fairing's seam, until its releases fire:
//!   [`crate::craft::parts::components`]);
//!   a destroyed part ([`Breakup`]) is a piece of its own, a wreck. The
//!   vessel keeps the group holding its lowest control part (else the
//!   heaviest); the others become new vessels. Each piece's craft is a
//!   piece of the vessel's base craft (`base#parts`, [`crate::craft::registry`]),
//!   built once per process — the expensive step (its design), which a
//!   caller may run off its frame ([`SplitPlan::crafts`]).
//! * **Motion**: every piece keeps the body axes, attitude and angular
//!   velocity ω; its centre of mass sits where it was in the craft, moving
//!   at v + ω × r (r from the craft's centre of mass). Linear and angular
//!   momentum are conserved, since the pieces' mass properties sum to the
//!   craft's (each part's dry mass is its own shell; every tank is at the
//!   same fill).
//! * **State carried** ([`Vessel::piece`], every field of the vessel by
//!   name, no copy of the whole): the ship state item by item with its
//!   parts (`craft::partition`: its batteries, cells and buses with theirs),
//!   else propellant at the craft's fill; skin and interior temperatures
//!   (each new cell or node takes the temperature of the nearest one of its
//!   part); the parachutes with the part that carries them; the crew with
//!   the seats (the vessel's piece first). Copied to every piece: the time,
//!   attitude, ship clock, the systems lattice's epoch, debug mode, limbo
//!   placeholders, bubble state, launch and a wreck's destruction. The vessel keeps its id, attitude control (its
//!   lattice restarts) and helm; a new piece gets a new id, no control,
//!   and [`Controls::for_piece`](super::Controls::for_piece).
//!   Every piece starts live with no tick acceleration, rest or repoint,
//!   and the split's pieces are clear of each other.
//! * **Phase**: live stays live, a coast restarts as coasts from the split
//!   epoch, a landed or crashed vessel is woken into live ticks.

use super::{AttitudeControl, Destruction, Phase, Vessel, VesselId, VesselIds, VesselThermal};
use crate::chute::{CanopyState, ChuteState};
use crate::craft::assembly::JointKind;
use crate::craft::parts::components;
use crate::craft::{registry, Craft, CraftDesign, CraftId};
use crate::frame::NodeId;
use crate::thermal::ThermalState;
use crate::time::Epoch;
use crate::world::World;
use glam::DVec3;
use std::sync::Arc;

/// What breaks a vessel up, found at a live tick's end
/// ([`super::breakage`]): parts destroyed (each leaves as a wreck of its
/// own) and parts torn off their parent by a load (with what hangs from
/// them, intact). Indices into the vessel's parts.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Breakup {
    pub epoch: Epoch,
    pub destroyed: Vec<(u32, Destruction)>,
    /// Torn parts and the load (N) that tore them.
    pub torn: Vec<(u32, f64)>,
    /// Parts separated from their parents by command (a separation
    /// system fired: `crate::craft::command::ShipCommand::Separate`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub separated: Vec<u32>,
}

/// The pieces a split makes, the vessel's own first.
#[derive(Clone, Debug, PartialEq)]
pub struct SplitPlan {
    /// Each piece's parts (indices into the vessel's parts, ascending).
    pub pieces: Vec<Vec<u32>>,
    /// Each piece's craft (a piece of the vessel's base craft).
    pub ids: Vec<CraftId>,
    /// Why a piece is a wreck, if it is.
    pub destroyed: Vec<Option<Destruction>>,
}

impl SplitPlan {
    /// The pieces' craft with their designs, built through
    /// [`registry::craft_of`] (kept per id for the process), one thread per
    /// piece (each build is independent and deterministic): where a
    /// split's cost is.
    pub fn crafts(&self) -> Vec<Arc<Craft>> {
        std::thread::scope(|s| {
            let built: Vec<_> = (self.ids.iter())
                .map(|id| {
                    s.spawn(move || {
                        let craft = registry::craft_of(id);
                        craft.design();
                        craft
                    })
                })
                .collect();
            built.into_iter().map(|b| b.join().expect("a piece's craft")).collect()
        })
    }
}

/// The chute state of a piece without the parachutes: none left to open.
pub(super) const LOST_CHUTE: ChuteState =
    ChuteState { armed: false, drogue: CanopyState::Released, main: CanopyState::Released };

impl Vessel {
    /// The breakup found at the last live tick, waiting for [`Self::split`]
    /// (the vessel does not advance until then).
    pub fn breakup(&self) -> Option<&Breakup> {
        self.breakup.as_ref()
    }

    /// The pieces of separating the parts `leaving` (indices into the
    /// craft's parts) from the rest: every attachment across that boundary
    /// cut, each connected group a piece.
    pub fn plan_split(&self, leaving: &[u32]) -> SplitPlan {
        let parts = &self.craft.design().parts;
        let out = |i: usize| leaving.contains(&(i as u32));
        let cut: Vec<u32> = (0..parts.len())
            .filter(|&i| parts[i].parent.is_some_and(|up| out(i) != out(up as usize)))
            .map(|i| i as u32)
            .collect();
        let ties = self.held_ties(self.craft.design());
        let ties: Vec<(u32, u32)> = ties.into_iter().filter(|&(a, b)| out(a as usize) == out(b as usize)).collect();
        self.pieces_of(&cut, &[], &ties)
    }

    /// The pieces of detaching the parts `parts` (indices into the craft's
    /// parts) from their parents: each leaves with what hangs from it (a
    /// decoupler's separation).
    pub fn plan_detach(&self, parts: &[u32]) -> SplitPlan {
        self.pieces_of(parts, &[], &self.held_ties(self.craft.design()))
    }

    /// The pieces of the pending breakup, if any.
    pub fn plan_breakup(&self) -> Option<SplitPlan> {
        let b = self.breakup.as_ref()?;
        let mut torn: Vec<u32> = b.torn.iter().map(|t| t.0).collect();
        torn.extend(&b.separated);
        Some(self.pieces_of(&torn, &b.destroyed, &self.held_ties(self.craft.design())))
    }

    /// The pieces after cutting the parts in `cut` from their parents and
    /// destroying those in `destroyed`, joined across the `ties` that hold
    /// (pairs of part indices, [`Self::held_ties`]): the intact groups (the vessel's
    /// first: never the pad's mount while vehicle is left; its lowest
    /// control part's, else the heaviest), then each
    /// destroyed part alone. With no intact group left, the vessel keeps
    /// the first wreck.
    fn pieces_of(&self, cut: &[u32], destroyed: &[(u32, Destruction)], ties: &[(u32, u32)]) -> SplitPlan {
        let design = self.craft.design().clone();
        let parts = &design.parts;
        let removed: Vec<u32> = destroyed.iter().map(|d| d.0).collect();
        let mut intact = components(parts, cut, &removed, ties);
        let mass = |g: &[u32]| g.iter().map(|&p| parts[p as usize].dry_mass).sum::<f64>();
        let control = |g: &[u32]| g.iter().copied().find(|&p| parts[p as usize].control);
        // The pad's mount (ground, not vehicle) is never the vessel's piece
        // while a piece of vehicle is left, however heavy it is.
        let ground = |g: &[u32]| {
            let info = |p: u32| design.ship.as_ref()?.parts.iter().find(|x| x.part == parts[p as usize].id);
            g.iter().all(|&p| info(p).is_some_and(|x| x.ground))
        };
        let keep = (0..intact.len()).min_by(|&a, &b| {
            let (ca, cb) = (control(&intact[a]), control(&intact[b]));
            let by_ground = ground(&intact[a]).cmp(&ground(&intact[b]));
            by_ground.then_with(|| match (ca, cb) {
                (Some(x), Some(y)) => x.cmp(&y),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => mass(&intact[b]).total_cmp(&mass(&intact[a])).then(intact[a][0].cmp(&intact[b][0])),
            })
        });
        if let Some(k) = keep {
            intact.swap(0, k);
            intact[1..].sort_by_key(|g| g[0]);
        }
        let mut causes = vec![None; intact.len()];
        let mut wrecks: Vec<(u32, Destruction)> = destroyed.to_vec();
        wrecks.sort_by_key(|w| w.0);
        wrecks.dedup_by_key(|w| w.0);
        for (p, cause) in wrecks {
            intact.push(vec![p]);
            causes.push(Some(cause));
        }
        let ids = intact.iter().map(|g| self.piece_id(&design, g)).collect();
        SplitPlan { pieces: intact, ids, destroyed: causes }
    }

    /// The ties (a loop's joints, `JointDef::tie`) that hold now, as pairs
    /// of part indices of `design`: a split's pieces join across them.
    fn held_ties(&self, design: &CraftDesign) -> Vec<(u32, u32)> {
        let Some((def, state)) = self.ship_parts() else { return Vec::new() };
        let index = |id: u32| design.parts.iter().position(|p| p.id == id).map(|i| i as u32);
        (def.joints.iter().zip(&state.joints))
            .filter(|(d, s)| d.tie && s.intact)
            .filter_map(|(d, _)| Some((index(d.parent)?, index(d.child)?)))
            .collect()
    }

    /// The craft id of the piece made of `parts` (indices into the parts),
    /// with those of its parts whose mechanisms are deployed.
    fn piece_id(&self, design: &CraftDesign, parts: &[u32]) -> CraftId {
        let ids: Vec<u32> = parts.iter().map(|&p| design.parts[p as usize].id).collect();
        let deployed: Vec<u32> = self.deployed_parts().into_iter().filter(|p| ids.contains(p)).collect();
        CraftId::piece(self.craft.id.base(), &ids).with_deployed(&deployed)
    }

    /// Splits the vessel by `plan` with the pieces' `crafts` (in the plan's
    /// order, [`SplitPlan::crafts`]): the vessel becomes the first piece and
    /// the others are returned as new vessels, with ids from `ids`. Clears a
    /// pending breakup. Each piece's fields follow [`Self::piece`]'s rules;
    /// its motion is set here.
    pub fn split(
        &mut self,
        world: &World,
        plan: &SplitPlan,
        crafts: &[Arc<Craft>],
        ids: &mut VesselIds,
    ) -> Vec<Vessel> {
        assert_eq!(plan.pieces.len(), crafts.len(), "one craft per piece");
        // Each piece's tanks from where the coast's law has them now (D119).
        self.law_to_now();
        let pending = self.breakup.take();
        // One piece of another craft: the same parts, mechanisms moved.
        let reconfigure = plan.pieces.len() == 1 && crafts[0].id != self.craft.id;
        if plan.pieces.len() < 2 && !reconfigure {
            return Vec::new();
        }
        if matches!(self.phase, Phase::Landed { .. } | Phase::Crashed { .. }) {
            self.wake(world);
        }
        let coasting = matches!(self.phase, Phase::Coasting { .. });
        if coasting {
            self.thermal_to_now(world);
        }
        let (anchor, r, v) = self.state(world);
        let old = self.craft.design().clone();
        let props = self.mass_props();
        let (q, omega) = (self.attitude.q, self.attitude.omega);
        // A split disarms the pad's armed release: the launch did not
        // happen (its stage is next again in every piece).
        if let Some(state) = self.ship.as_mut().filter(|s| s.clamped) {
            let text = "Clamps: release disarmed by the separation; clamps held".to_string();
            crate::systems::ship_os::commit::disarm(state, self.time, text, true);
        }
        // The ties that let go (their releases fired, now or earlier): each
        // pushes if this split parts its two sides.
        let untied: Vec<usize> = self.ship_parts().map_or_else(Vec::new, |(def, state)| {
            (def.joints.iter().zip(&state.joints))
                .enumerate()
                .filter(|(_, (d, s))| d.tie && !s.intact)
                .map(|x| x.0)
                .collect()
        });
        let cut = Cut { old: &old, at: (anchor, r, v) };
        let mut crew = self.crew;
        let mut pieces: Vec<Vessel> = Vec::new();
        for (k, craft) in crafts.iter().enumerate() {
            // Ground (the pad's mount left behind when the clamps release)
            // stays with the ground: it is not a vessel.
            let ground = craft.ship.as_ref().is_some_and(|s| !s.parts.is_empty() && s.parts.iter().all(|p| p.ground));
            if k > 0 && ground {
                continue;
            }
            let seats: u32 = craft.design().parts.iter().map(|p| p.crew).sum();
            let aboard = crew.min(seats);
            crew -= aboard;
            let id = (k > 0).then(|| ids.allocate());
            let mut piece = self.piece(&cut, craft, id, aboard);
            // A reconfiguration moves parts about the centre of mass, which
            // stays; the angular momentum stays with the new inertia.
            let offset = if reconfigure { DVec3::ZERO } else { q * (piece.mass_props().com - props.com) };
            if reconfigure {
                let rot = glam::DMat3::from_quat(q);
                let world = |i: glam::DMat3| rot * i * rot.transpose();
                let spin = world(props.inertia) * omega;
                piece.attitude.omega = world(piece.mass_props().inertia).inverse() * spin;
            }
            piece.phase = Phase::Powered { anchor, r: r + offset, v: v + omega.cross(offset) };
            if let Some(cause) = plan.destroyed[k] {
                piece.destroy(cause);
            }
            pieces.push(piece);
        }
        if !reconfigure {
            let separated = pending.map_or_else(Vec::new, |b| b.separated);
            push_apart(&mut pieces, &old, &separated, &untied, q);
            // Pieces of one split overlap where they parted (an engine in
            // the interstage it leaves): no contact between them until clear.
            let all: Vec<VesselId> = pieces.iter().map(|p| p.id).collect();
            for p in &mut pieces {
                p.clear_of = all.iter().copied().filter(|&x| x != p.id).collect();
            }
        }
        if coasting {
            for p in &mut pieces {
                let Phase::Powered { anchor, r, v } = p.phase else { continue };
                p.start_coast_from(world, (anchor, r, v));
            }
        }
        let rest = pieces.split_off(1);
        *self = pieces.pop().expect("the vessel's piece");
        rest
    }

    /// The piece of this vessel made of `craft`'s parts, before its motion
    /// ([`Self::split`] sets the phase at its centre of mass, and a
    /// reconfiguration's spin): every field by its own rule, named one by
    /// one, so a new field has no rule until it is given one (the
    /// destructuring and the literal are exhaustive; no copy of the whole).
    /// `id`: a new piece's id (`None`: the piece that stays the vessel);
    /// `crew`: the people its seats take.
    fn piece(&self, cut: &Cut, craft: &Arc<Craft>, id: Option<VesselId>, crew: u32) -> Vessel {
        let Vessel {
            id: vessel_id,
            craft: _, // the piece's own
            phase: _, // set by the split (live at the piece's centre of mass)
            time,     // the split's epoch, in every piece
            attitude, // the body axes and ω, in every piece
            chute,    // with the parts that carry the parachutes
            crew: _,  // by seats, the vessel's piece first (`crew`)
            debug,
            tick_accel: _, // a new live start
            control,
            rest_ticks: _,
            destroyed, // a wreck's pieces are wrecks (and the plan's, by its cause)
            rest_mode: _,
            checked, // bookkeeping: a piece flies live, its landing is its own
            clock,
            thermal,
            limbo,
            repoint: _,     // a coast restarts from the split anyway
            systems,        // the lattice's epoch
            breakup: _,     // this split applies it
            target_path: _, // fed each frame
            bubble,
            ship,
            clear_of,
            helm,
            launch,
            nodes,    // the vessel's, as its plan
            program,  // ended: its engines were the whole's; the kept piece's next node is scheduled anew
            software, // each piece's computers run the same software (the ascent the vessel's piece's)
        } = self;
        let own = id.is_none();
        let design = craft.design();
        let params = craft.params();
        // Each item goes with its part (`craft::partition`); its propellant
        // is its tanks' and bottles' (F2).
        let ship = match (ship, &craft.ship, cut.old.ship.as_deref()) {
            (Some(state), Some(def), Some(whole)) => {
                let parts: Vec<u32> = design.parts.iter().map(|p| p.id).collect();
                Some(state.partition(&parts, whole, def, own))
            }
            _ => None,
        };
        let mut th = VesselThermal::uniform(design.cells.len(), design.nodes(), 0.0, thermal.epoch);
        th.state = carry_temperatures(cut.old, &thermal.state, design);
        let mut piece = Vessel {
            id: id.unwrap_or(*vessel_id),
            craft: params,
            phase: Phase::Powered { anchor: cut.at.0, r: cut.at.1, v: cut.at.2 },
            time: *time,
            attitude: *attitude,
            chute: if design.parts.iter().any(|p| p.chute) { *chute } else { LOST_CHUTE },
            crew,
            debug: *debug,
            // The vessel keeps its attitude control (its coast's lattice
            // restarts); a new piece starts without.
            tick_accel: None,
            control: if own { AttitudeControl { base: None, ..*control } } else { Default::default() },
            rest_ticks: 0,
            destroyed: *destroyed,
            rest_mode: None,
            checked: *checked,
            clock: *clock,
            thermal: th,
            limbo: *limbo,
            repoint: false,
            systems: systems.clone(),
            breakup: None,
            target_path: Default::default(),
            bubble: *bubble,
            ship,
            // A split's pieces are set clear of each other by the split; a
            // reconfiguration keeps the vessel's.
            clear_of: clear_of.clone(),
            helm: if own { helm.clone() } else { helm.for_piece() },
            launch: *launch,
            nodes: if own { nodes.clone() } else { Vec::new() },
            program: None,
            // The ascent guidance flies the vessel's piece only.
            software: crate::systems::ship_os::Software {
                ascent: if own { software.ascent.clone() } else { None },
                ..software.clone()
            },
        };
        if own {
            piece.reschedule(program.as_ref());
        }
        piece
    }
}

/// What every piece of one split starts from ([`Vessel::piece`]).
struct Cut<'a> {
    /// The craft split.
    old: &'a CraftDesign,
    /// Its state (anchor, position, velocity) at the split.
    at: (NodeId, DVec3, DVec3),
}

/// Each separation system that fired (the joints of the `separated` parts,
/// indices into the craft `old`'s parts, and the `untied` ties, indices
/// into its joints, whose sides this split parts) pushes the pieces apart
/// at the joint's centre along its normal, equal and opposite (momentum exact):
/// the joint's fixed impulse (the old catalog's) plus its pushers' stored
/// energy given to the two pieces as they are now ([`separation_impulse`]
/// with the pieces' inverse effective mass at the push, [`push_compliance`]).
/// A push off a piece's centre of mass also turns it (tip-off): each piece
/// takes the angular impulse of the push about its own centre of mass, so
/// the angular momentum of the whole is kept, and the stored energy is
/// shared between the parting and the spin, so the kinetic energy grows by
/// exactly that energy (physics-verification.md S1: the push from the
/// reduced mass alone gave a fairing's halves 470 J from 400 J).
fn push_apart(pieces: &mut [Vessel], old: &CraftDesign, separated: &[u32], untied: &[usize], q: glam::DQuat) {
    let Some(ship) = &old.ship else { return };
    let holder =
        |pieces: &[Vessel], id: u32| pieces.iter().position(|p| p.craft.design().parts.iter().any(|x| x.id == id));
    let cut = (separated.iter())
        .filter_map(|&c| ship.joints.iter().find(|j| j.child == old.parts[c as usize].id && !j.tie))
        .chain(untied.iter().filter_map(|&j| ship.joints.get(j)));
    // The hinge (with no releases of its own: the tie's release frees it)
    // that let go in this split of the part `side` (a part id), if any.
    let hinge_of = |side: u32| {
        (ship.joints.iter()).find(|h| {
            let free = h.hinge.is_some() && h.releases.is_empty() && h.child == side;
            free && separated.iter().any(|&c| old.parts[c as usize].id == side)
        })
    };
    for joint in cut {
        let JointKind::Separation { impulse, .. } = joint.kind else { continue };
        let (Some(a), Some(b)) = (holder(pieces, joint.parent), holder(pieces, joint.child)) else { continue };
        if a == b {
            continue;
        }
        // A tie between two halves on hinges: its pushers swing them open.
        if let (true, Some(ha), Some(hb)) = (joint.tie, hinge_of(joint.parent), hinge_of(joint.child)) {
            let base = (holder(pieces, ha.parent), holder(pieces, hb.parent));
            if let (Some(s), Some(s2)) = base {
                if s == s2 && s != a && s != b {
                    hinged_push(pieces, joint, [(a, ha, -1.0), (b, hb, 1.0)], s, q);
                    continue;
                }
            }
        }
        let compliance: f64 =
            [a, b].iter().map(|&k| push_compliance(&pieces[k].mass_props(), joint.pos, joint.normal)).sum();
        let total = impulse + separation_impulse(joint.energy, compliance);
        let push = joint.normal * total;
        for (k, sign) in [(a, -1.0), (b, 1.0)] {
            let props = pieces[k].mass_props();
            let m = props.mass;
            if let Phase::Powered { v, .. } = &mut pieces[k].phase {
                *v += q * push * (sign / m);
            }
            // Body axes: a piece keeps the craft's (split's module doc).
            let turn = props.inertia.inverse() * ((joint.pos - props.com).cross(push * sign));
            if turn.is_finite() {
                pieces[k].attitude.omega += q * turn;
            }
            pieces[k].jolt(q * push * (sign / m));
        }
    }
}

/// A tie's pushers swing its two sides open about their hinges (a
/// clamshell fairing's seam, its halves hinged at their base on the piece
/// `base`): `sides` are each side's piece, its hinge joint and the push's
/// sign on it (the tie's normal points from its parent to its child). Each
/// side turns about its hinge's axis by the push's moment about that axis
/// over its moment of inertia about the axis, so its points move as the
/// hinge lets them at the split: the hinge's own point at rest relative to
/// `base`, the far edge outward. The base takes the opposite linear and
/// angular momentum (both conserved), and the impulse is the one that gives
/// all three pieces exactly the pushers' energy (the gains are linear in
/// it, so the kinetic energy is quadratic: J = √(2E/c)). The hinge then
/// lets go at once: the swing to its range is not flown (E; a 30° swing
/// takes about 0.2 s on Falcon 1's halves, derived, while the halves fly
/// free from the split).
fn hinged_push(
    pieces: &mut [Vessel],
    tie: &crate::craft::ship::JointDef,
    sides: [(usize, &crate::craft::ship::JointDef, f64); 2],
    base: usize,
    q: glam::DQuat,
) {
    let (sp, sv) = (pieces[base].mass_props(), pieces[base].mass_props().mass);
    // Per unit impulse: each side's linear and angular velocity gained
    // (body axes), and the base's.
    let mut gains = Vec::new();
    let (mut p_base, mut l_base) = (DVec3::ZERO, DVec3::ZERO);
    for &(k, h, sign) in &sides {
        let Some(hinge) = h.hinge else { return };
        let props = pieces[k].mass_props();
        let d = props.com - hinge.point;
        let arm = (tie.pos - hinge.point).cross(tie.normal * sign).dot(hinge.axis);
        let about = hinge.axis.dot(props.inertia * hinge.axis) + props.mass * hinge.axis.cross(d).length_squared();
        if !(about > 0.0 && arm.is_finite()) {
            return;
        }
        let w = hinge.axis * (arm / about);
        let v = w.cross(d);
        p_base -= v * props.mass;
        l_base -= (props.com - sp.com).cross(v * props.mass) + props.inertia * w;
        gains.push((k, v, w, props));
    }
    let v_base = p_base / sv;
    let w_base = sp.inertia.inverse() * l_base;
    let w_base = if w_base.is_finite() { w_base } else { DVec3::ZERO };
    let c: f64 = gains.iter().map(|(_, v, w, p)| p.mass * v.length_squared() + w.dot(p.inertia * *w)).sum::<f64>()
        + sv * v_base.length_squared()
        + w_base.dot(sp.inertia * w_base);
    let j = separation_impulse(tie.energy, c);
    gains.push((base, v_base, w_base, sp));
    for (k, v, w, _) in gains {
        if let Phase::Powered { v: vel, .. } = &mut pieces[k].phase {
            *vel += q * (v * j);
        }
        pieces[k].attitude.omega += q * (w * j);
        pieces[k].jolt(q * (v * j));
    }
}

/// The impulse (N·s) that turns the stored energy `energy` (J) into the
/// pieces' motion: √(2E/c), `c` the pieces' summed compliance at the push
/// ([`push_compliance`], 1/kg). An equal and opposite impulse J along the
/// push gives the pieces J²c/2 of kinetic energy (their parting and their
/// spin together), so this is exactly E; two bodies pushed through their
/// centres of mass part at √(2E/μ), μ the reduced mass. Zero without
/// energy or with no finite mass.
pub fn separation_impulse(energy: f64, compliance: f64) -> f64 {
    if energy <= 0.0 || !(compliance > 0.0 && compliance.is_finite()) {
        return 0.0;
    }
    (2.0 * energy / compliance).sqrt()
}

/// A body's compliance (1/kg) to an impulse along the unit `normal` at
/// `pos` (body axes): 1/m + (r × n)·I⁻¹(r × n), r from its centre of mass:
/// the velocity of the pushed point along the push per unit impulse.
/// Infinite for a body with no mass.
pub fn push_compliance(props: &crate::craft::MassProps, pos: DVec3, normal: DVec3) -> f64 {
    if props.mass <= 0.0 {
        return f64::INFINITY;
    }
    let arm = (pos - props.com).cross(normal);
    let turn = props.inertia.inverse() * arm;
    1.0 / props.mass + if turn.is_finite() { arm.dot(turn) } else { 0.0 }
}

/// The temperatures of design `to` (a piece) from `state` of design
/// `from` (the craft it came from): each cell and node takes the nearest
/// one of its own part (by part id), else the nearest of all.
pub fn carry_temperatures(from: &CraftDesign, state: &ThermalState, to: &CraftDesign) -> ThermalState {
    // The old cells and nodes of each part id.
    let by_id = |tags: &[u32]| {
        let mut map: std::collections::BTreeMap<u32, Vec<usize>> = Default::default();
        for (j, &p) in tags.iter().enumerate() {
            map.entry(from.parts[p as usize].id).or_default().push(j);
        }
        map
    };
    let (cells, nodes) = (by_id(&from.cell_part), by_id(&from.node_part));
    let nearest = |candidates: &mut dyn Iterator<Item = usize>, at: DVec3, pos: &dyn Fn(usize) -> DVec3| {
        candidates.fold(None, |best: Option<(f64, usize)>, j| {
            let d = (pos(j) - at).length_squared();
            if best.is_none_or(|(b, _)| d < b) {
                Some((d, j))
            } else {
                best
            }
        })
    };
    let pick = |own: Option<&Vec<usize>>, all: usize, at: DVec3, pos: &dyn Fn(usize) -> DVec3| {
        own.and_then(|c| nearest(&mut c.iter().copied(), at, pos))
            .or_else(|| nearest(&mut (0..all), at, pos))
            .expect("a craft has cells and a node")
            .1
    };
    let cell_at = |j: usize| from.cells[j].centroid;
    let skin = (0..to.cells.len())
        .map(|i| {
            let own = cells.get(&to.parts[to.cell_part[i] as usize].id);
            state.skin[pick(own, from.cells.len(), to.cells[i].centroid, &cell_at)]
        })
        .collect();
    let node_at = |j: usize| from.volume.nodes[j].centre;
    let nodes = (0..to.volume.nodes.len())
        .map(|i| {
            let own = nodes.get(&to.parts[to.node_part[i] as usize].id);
            state.nodes[pick(own, from.volume.nodes.len(), to.volume.nodes[i].centre, &node_at)]
        })
        .collect();
    ThermalState { skin, nodes }
}
