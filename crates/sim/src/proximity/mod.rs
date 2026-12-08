//! Proximity (D082): the 10 km bubble of live physics around a live
//! controllable craft, and craft-to-craft contact.
//!
//! * [`rule`]: which craft fly live because they are near a leader (a
//!   pure rule, evaluated on the bubble's tick lattice).
//! * [`hull`]: a craft's collision hull: its primitives' exact solids and
//!   points sampled on its outer surface.
//! * [`contact`]: the contact forces between two craft for one substep,
//!   equal and opposite.
//!
//! The lockstep stepping of a bubble's members (one tick lattice, a
//! shared local frame, joint contact substeps) is in `sim::vessel::bubble`.
//! Design and numbers: `docs/technical/proximity.md`.

pub mod contact;
pub mod hull;
pub mod rule;

pub use contact::{
    near_points, pair_forces, pair_forces_near, pair_forces_parting, sphere_gap, Body, Near, PairForces, PairImpact,
};
pub use hull::Hull;
pub use rule::{members, BubbleRule, BubbleState, Candidate, BUBBLE};

use crate::craft::{registry, CraftId};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock};

/// The hull of craft `id` ([`registry::definition`]), built once per
/// process. Panics if the id cannot be resolved.
pub fn hull_of(id: &CraftId) -> Arc<Hull> {
    static HULLS: OnceLock<Mutex<BTreeMap<String, Arc<Hull>>>> = OnceLock::new();
    let cache = HULLS.get_or_init(Default::default);
    if let Some(h) = cache.lock().expect("hull cache").get(&id.0) {
        return h.clone();
    }
    let def = registry::definition(id).unwrap_or_else(|e| panic!("hull of {:?}: {e}", id.0));
    let hull = Arc::new(Hull::new(&def));
    cache.lock().expect("hull cache").entry(id.0.clone()).or_insert(hull).clone()
}

/// The part pairs (A's part, B's part; ascending) whose solids overlap
/// with both hulls in one frame: what two pieces of one split overlap where
/// they parted (they keep the craft's body axes, so the frame is shared).
/// A point of either hull inside the other's solid names its pair.
pub fn overlapping_parts(a: &Hull, b: &Hull) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    for p in &a.points {
        if let Some((_, _, j)) = b.penetration(p.pos) {
            out.push((a.part[p.primitive as usize], b.part[j as usize]));
        }
    }
    for p in &b.points {
        if let Some((_, _, j)) = a.penetration(p.pos) {
            out.push((a.part[j as usize], b.part[p.primitive as usize]));
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// [`overlapping_parts`] of the craft `a` and `b` (pieces of one craft),
/// computed once per pair for the process.
pub fn overlap_of(a: &CraftId, b: &CraftId) -> Arc<Vec<(u32, u32)>> {
    type Cache = Mutex<BTreeMap<(String, String), Arc<Vec<(u32, u32)>>>>;
    static PAIRS: OnceLock<Cache> = OnceLock::new();
    let cache = PAIRS.get_or_init(Default::default);
    let key = (a.0.clone(), b.0.clone());
    if let Some(x) = cache.lock().expect("overlap cache").get(&key) {
        return x.clone();
    }
    let pairs = Arc::new(overlapping_parts(&hull_of(a), &hull_of(b)));
    cache.lock().expect("overlap cache").entry(key).or_insert(pairs).clone()
}
