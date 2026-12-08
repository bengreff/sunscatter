//! VERIFY (brief-verify.md): separation against the conservation laws
//! (`docs/technical/physics-verification.md`). A split by stored energy E
//! (springs) is an internal impulse: the total momentum and the angular
//! momentum about any point are unchanged, and the kinetic energy (the
//! pieces' motion and spin, in the system's centre-of-mass frame) grows by
//! exactly E.

use glam::DVec3;
use sim::craft::command::ShipCommand;
use sim::craft::{craft_of, from_model, Craft, CraftId};
use sim::ephem::Ephemeris;
use sim::kepler::Elements;
use sim::sol;
use sim::time::Epoch;
use sim::vessel::{Vessel, VesselId, VesselIds};
use sim::world::World;
use std::sync::Arc;

fn world() -> World {
    let path = format!("{}/../../{}", env!("CARGO_MANIFEST_DIR"), sol::EPHEMERIS_PATH);
    World::sol(Arc::new(Ephemeris::from_bytes(&std::fs::read(path).unwrap()).unwrap()))
}

fn t0() -> Epoch {
    sol::sol_epoch().add_seconds(2.0 * 86_400.0)
}

fn in_orbit(w: &World, craft: &Craft) -> Vessel {
    let earth = w.find("Earth").unwrap();
    let (r, v) =
        Elements { a: 6_778_137.0, e: 0.001, i: 0.9, raan: 1.0, argp: 0.5, mean_anomaly: 0.0 }.to_state(earth.gm);
    Vessel::coasting(w, VesselId(1), t0(), earth.node, r, v, craft)
}

/// Momentum, angular momentum about the pieces' common centre of mass, and
/// kinetic energy in its frame (motion and spin) of `pieces`.
fn totals(w: &World, pieces: &[&Vessel]) -> (DVec3, DVec3, f64) {
    let states: Vec<_> = pieces.iter().map(|x| (x.state(w), x.mass_props(), x.attitude)).collect();
    let m: f64 = states.iter().map(|s| s.1.mass).sum();
    let rc = states.iter().map(|s| s.0 .1 * s.1.mass).sum::<DVec3>() / m;
    let vc = states.iter().map(|s| s.0 .2 * s.1.mass).sum::<DVec3>() / m;
    let (mut p, mut l, mut e) = (DVec3::ZERO, DVec3::ZERO, 0.0);
    for ((_, r, v), props, att) in &states {
        let (dr, dv) = (*r - rc, *v - vc);
        p += *v * props.mass;
        let w_body = att.q.inverse() * att.omega;
        l += dr.cross(dv) * props.mass + att.q * (props.inertia * w_body);
        e += 0.5 * props.mass * dv.length_squared() + 0.5 * w_body.dot(props.inertia * w_body);
    }
    (p, l, e)
}

/// Fires `joints` on `x` and splits it; the pieces, `x` first.
fn fire(w: &World, mut x: Vessel, joints: &[&str]) -> Vec<Vessel> {
    for j in joints {
        x.command(w, &ShipCommand::Separate((*j).into())).unwrap();
    }
    let plan = x.plan_breakup().unwrap();
    let mut ids = VesselIds::default();
    ids.allocate();
    let rest = x.split(w, &plan, &plan.crafts(), &mut ids);
    std::iter::once(x).chain(rest).collect()
}

/// Checks a split's conservation: momentum and angular momentum unchanged
/// (to rounding of the orbital values), kinetic energy up by `energy`.
fn check(name: &str, w: &World, before: &Vessel, pieces: &[Vessel], energy: f64) -> f64 {
    let (p0, l0, e0) = totals(w, &[before]);
    let refs: Vec<&Vessel> = pieces.iter().collect();
    let (p1, l1, e1) = totals(w, &refs);
    let gained = e1 - e0;
    println!(
        "{name}: {} pieces; momentum moved {:.2e} N·s of {:.3e}, angular momentum {:.2e} N·m·s; kinetic energy +{gained:.4} J for {energy} J stored ({:+.3} %)",
        pieces.len(),
        (p1 - p0).length(),
        p0.length(),
        (l1 - l0).length(),
        (gained / energy - 1.0) * 100.0
    );
    assert!((p1 - p0).length() < 1e-9 * p0.length());
    // Rounding: the centre-of-mass frame differences of orbital positions.
    assert!((l1 - l0).length() < 1e-4);
    gained / energy - 1.0
}

/// The generic launcher's stage separation in orbit: the interstage's
/// release fires and its springs' 1,000 J push along the axis, through
/// both stages' centres of mass: momentum and angular momentum unchanged,
/// the kinetic energy up by exactly 1,000 J.
#[test]
fn staging_conserves_momentum_and_adds_exactly_the_springs_energy() {
    let w = world();
    let craft = craft_of(&from_model::id("small-launcher"));
    let x = in_orbit(&w, &craft);
    let energy = x.ship_def().unwrap().joints.iter().find(|j| j.name == "interstage|s2_thrust").unwrap().energy;
    let before = x.clone();
    let pieces = fire(&w, x, &["interstage|s2_thrust"]);
    let excess = check("staging", &w, &before, &pieces, energy);
    assert!(excess.abs() < 1e-6);
}

/// The launcher with a release at each fairing half's base (as
/// FLIGHT-2's separation test adds: the catalogue's half has its release
/// on the seam only).
fn launcher_with_base_releases() -> Arc<Craft> {
    use sim::craft_model::types::{Region, SlotSpec};
    let (mut b, mut lib) = from_model::built("small-launcher").unwrap();
    let half = b.part("fairing_a").unwrap() as usize;
    let ty = lib.parts.get_mut(&b.parts[half].type_id).unwrap();
    ty.slots.push(SlotSpec {
        name: "base_release".into(),
        fits: vec!["release.*".into()],
        region: Region::Face("base".into()),
        min: 0,
        max: 1,
    });
    let like = (b.parts[half].components.iter()).find(|c| c.type_id.starts_with("release.")).unwrap().clone();
    for id in ["fairing_a", "fairing_b"] {
        let p = b.part(id).unwrap() as usize;
        let mut c = like.clone();
        (c.name, c.slot) = ("base_bolts".into(), "base_release".into());
        b.parts[p].components.push(c);
    }
    let def = from_model::craft_def(&b, &lib).unwrap();
    let id = CraftId("verify-launcher-base-releases".into());
    sim::craft::registry::register(&id, def);
    craft_of(&id)
}

/// The fairing's halves part by the seam's springs (400 J), pushed at the
/// seam, off each half's centre of mass: momentum and angular momentum
/// unchanged, and the kinetic energy, the halves' spin included, up by
/// exactly 400 J.
#[test]
fn an_off_centre_push_adds_exactly_the_springs_energy() {
    let w = world();
    let craft = launcher_with_base_releases();
    let x = in_orbit(&w, &craft);
    let before = x.clone();
    let pieces = fire(&w, x, &["fairing_a|fairing_b", "adapter|fairing_a", "adapter|fairing_b"]);
    let excess = check("fairing halves", &w, &before, &pieces, 400.0);
    for p in &pieces[1..] {
        println!("  {}: spin {:.4} rad/s", p.craft.id.0, p.attitude.omega.length());
    }
    assert!(excess.abs() < 1e-6);
}

/// **Fails today (finding F2, physics-verification.md):** after staging in
/// orbit, the first stage is sent back at the second (closing at 3 m/s
/// along the axis, as a late tail-off's would: Falcon 1 Flight 3) and both
/// fly in the bubble for 10 s: they touch, the first stage stays behind,
/// and the kinetic energy of their motion relative to each other (and
/// their spin) never rises (beyond the tides' ~2 J over 10 s at 20 m apart,
/// derived). Measured: the first stage passes through and ends 20.6 m
/// ahead: neither piece is controllable (a build has no control part) and
/// both coast, so no bubble forms (D082: craft collide only near a live,
/// controllable leader; audit gap 15). E1's fix (only overlapping part
/// pairs exempt) never runs for a build's pieces.
#[test]
#[ignore]
fn a_recontact_after_staging_never_creates_energy() {
    use sim::vessel::{Controls, Phase};
    let w = world();
    let craft = craft_of(&from_model::id("small-launcher"));
    let mut pieces = fire(&w, in_orbit(&w, &craft), &["interstage|s2_thrust"]);
    let axis = pieces[0].attitude.q * DVec3::Z;
    let (upper, lower) = if (pieces[1].state(&w).1 - pieces[0].state(&w).1).dot(axis) < 0.0 { (0, 1) } else { (1, 0) };
    let parting = (pieces[upper].state(&w).2 - pieces[lower].state(&w).2).dot(axis);
    // The first stage again, its velocity turned back at the second.
    let (anchor, r, v) = pieces[lower].state(&w);
    let att = pieces[lower].attitude;
    let mut back = Vessel::coasting(
        &w,
        pieces[lower].id(),
        pieces[lower].time,
        anchor,
        r,
        v + axis * (parting + 3.0),
        &craft_of(&pieces[lower].craft.id),
    );
    back.set_attitude(att);
    pieces[lower] = back;
    let _ = matches!(pieces[lower].phase, Phase::Powered { .. });
    let closing = (pieces[lower].state(&w).2 - pieces[upper].state(&w).2).dot(axis);
    let refs: Vec<&Vessel> = pieces.iter().collect();
    let (p0, _, e0) = totals(&w, &refs);
    println!(
        "closing at {closing:.3} m/s; relative kinetic energy {e0:.3} J; controllable {:?}; live {:?}",
        pieces.iter().map(|p| p.controllable()).collect::<Vec<_>>(),
        pieces.iter().map(|p| matches!(p.phase, Phase::Powered { .. })).collect::<Vec<_>>()
    );
    let idle = |_: usize| Controls::idle();
    let start = pieces[0].time;
    let (mut worst, mut touched) = (f64::MIN, false);
    for k in 1..=500 {
        let target = start.add_seconds(0.02 * f64::from(k));
        sim::vessel::bubble::advance(&w, &mut pieces, &idle, target);
        for x in pieces.iter_mut() {
            x.advance(&w, target, &Controls::idle(), usize::MAX);
        }
        let refs: Vec<&Vessel> = pieces.iter().collect();
        let (_, _, e) = totals(&w, &refs);
        worst = worst.max(e - e0);
        let rel = (pieces[lower].state(&w).2 - pieces[upper].state(&w).2).dot(axis);
        touched |= rel < closing - 0.5;
    }
    let refs: Vec<&Vessel> = pieces.iter().collect();
    let (p1, _, e1) = totals(&w, &refs);
    let ahead = (pieces[lower].state(&w).1 - pieces[upper].state(&w).1).dot(axis);
    println!(
        "touched {touched}; after 10 s the first stage's CoM {ahead:.2} m along the axis from the second's; energy {:+.3} J (most {worst:+.4} J)",
        e1 - e0
    );
    let _ = (p0, p1);
    assert!(touched, "the stages passed through each other");
    assert!(worst < 1e-3 * e0);
}
