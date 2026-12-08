//! Separation by components (ruling 22, brief-flight.md step 3): a build's
//! joint with release components and a spring pusher parts at the speed
//! its stored energy gives the two pieces; a failed release holds the
//! joint; a joint without a release does not part.

use super::*;
use crate::craft::command::ShipCommand;
use crate::craft::from_model;
use crate::craft::handle::Owner;
use crate::craft::state::Lost;
use crate::craft::{craft_of, registry, Craft, CraftId};
use crate::craft_model::mount::Mount;
use crate::craft_model::param::Value;
use crate::craft_model::types::{Region, SlotSpec};
use crate::ephem::Ephemeris;
use crate::kepler::Elements;
use crate::sol;
use crate::vessel::split::separation_impulse;
use std::sync::Arc;

fn world() -> World {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(sol::EPHEMERIS_PATH);
    World::sol(Arc::new(Ephemeris::from_bytes(&std::fs::read(path).unwrap()).unwrap()))
}

fn t0() -> Epoch {
    sol::sol_epoch().add_seconds(2.0 * 86_400.0)
}

/// The joint's name in the bridged fixture.
const JOINT: &str = "tank|engine";

/// CORE's fixture with a separation slot on the tank's bottom face holding
/// two release bolts and a spring pusher storing `energy` (J), registered
/// under its own id so its pieces rebuild.
fn separable(energy: f64) -> Arc<Craft> {
    let (mut b, mut lib) = from_model::built("small").unwrap();
    let ty = lib.parts.get_mut(&b.parts[0].type_id).unwrap();
    assert!(matches!(b.parts[0].surfaces[b.joints[0].a.1 as usize].mount, Mount::Ring { .. }));
    ty.slots.push(SlotSpec {
        name: "separation".into(),
        fits: vec!["release.*".into(), "pusher.*".into()],
        region: Region::Face("bottom".into()),
        min: 0,
        max: 8,
    });
    let like = b.parts[0].components[0].clone();
    for (name, ty, e) in
        [("bolt_a", "release.bolt", None), ("bolt_b", "release.bolt", None), ("spring", "pusher.spring", Some(energy))]
    {
        let mut c = like.clone();
        (c.name, c.slot, c.type_id, c.mass) = (name.into(), "separation".into(), ty.into(), 1.0);
        c.values = e.map(|e| [("energy".to_string(), Value::Num(e))].into()).unwrap_or_default();
        b.parts[0].components.push(c);
    }
    let def = from_model::craft_def(&b, &lib).unwrap();
    let id = CraftId(format!("test-separable-{energy}"));
    registry::register(&id, def);
    craft_of(&id)
}

/// `craft` coasting in a 400 km orbit, nose along the velocity.
fn in_orbit(w: &World, craft: &Craft) -> Vessel {
    let earth = w.find("Earth").unwrap();
    let (r, v) =
        Elements { a: 6_778_137.0, e: 0.001, i: 0.9, raan: 1.0, argp: 0.5, mean_anomaly: 0.0 }.to_state(earth.gm);
    let mut x = Vessel::coasting(w, VesselId(1), t0(), earth.node, r, v, craft);
    x.set_attitude(Attitude { q: quat_z_to(v.normalize()), omega: DVec3::ZERO });
    x
}

/// The pusher's energy against the two pieces: the separation impulse
/// √(2Eμ) parts them at √(2E/μ) (a table, by hand).
#[test]
fn the_separation_impulse_gives_the_energy_to_the_two_masses() {
    let cases = [
        // (E J, m_a kg, m_b kg, Δv m/s)
        (100.0, 100.0, 100.0, 2.0),                         // μ = 50: √(200/50)
        (1_000.0, 1_000.0, 1e12, std::f64::consts::SQRT_2), // a wall: √(2000/1000)
        (0.0, 100.0, 100.0, 0.0),
        (100.0, 0.0, 100.0, 0.0),
    ];
    for (e, a, b, dv) in cases {
        let compliance = if a > 0.0 && b > 0.0 { 1.0 / a + 1.0 / b } else { f64::INFINITY };
        let j = separation_impulse(e, compliance);
        let mu = if a > 0.0 && b > 0.0 { a * b / (a + b) } else { 1.0 };
        assert!((j / mu - dv).abs() < 1e-9, "({e}, {a}, {b}): {} against {dv}", j / mu);
    }
}

/// Fired in orbit, the releases let go and the spring parts the tank and
/// the engine at √(2E/μ) along the joint's normal, momentum and angular
/// momentum kept; ten seconds later the faces that were joined are that
/// speed times ten apart (nothing touched them).
#[test]
fn releases_and_a_pusher_part_the_pieces_at_the_energys_speed() {
    let w = world();
    let energy = 200.0;
    let mut x = in_orbit(&w, &separable(energy));
    let def = x.ship_def().unwrap();
    let joint = &def.joints[def.joint_named(JOINT).unwrap()];
    assert_eq!((joint.releases.len(), joint.energy), (2, energy));
    let normal = x.attitude.q * joint.normal;
    let (m0, p0) = (x.mass(), x.state(&w).2 * x.mass());
    x.command(&w, &ShipCommand::Separate(JOINT.into())).unwrap();
    let plan = x.plan_breakup().unwrap();
    let mut ids = VesselIds::default();
    ids.allocate();
    let mut engine = x.split(&w, &plan, &plan.crafts(), &mut ids).remove(0);
    let (ma, mb) = (x.mass(), engine.mass());
    assert!((ma + mb - m0).abs() < 1e-9 * m0);
    let p = x.state(&w).2 * ma + engine.state(&w).2 * mb;
    assert!((p - p0).length() < 1e-9 * p0.length(), "momentum moved by {:e}", (p - p0).length());
    let mu = ma * mb / (ma + mb);
    let want = (2.0 * energy / mu).sqrt();
    let rel = engine.state(&w).2 - x.state(&w).2;
    println!("tank {ma:.1} kg, engine {mb:.1} kg: parting at {:.4} m/s (want {want:.4})", rel.length());
    assert!((rel.dot(normal) - want).abs() < 1e-9 * want, "{} against {want}", rel.dot(normal));
    assert!((rel - normal * want).length() < 1e-9 * want, "along the normal");
    assert!(x.attitude.omega.length() < 1e-12 && engine.attitude.omega.length() < 1e-12, "no tip-off on the axis");
    // The joined faces: the tank's bottom and the engine's mount, both at
    // the joint's centre at the split.
    let face = |v: &Vessel, w: &World| v.state(w).1 + v.attitude.q * (joint.pos - v.mass_props().com);
    let end = t0().add_seconds(10.0);
    x.advance(&w, end, &Controls::idle(), usize::MAX);
    engine.advance(&w, end, &Controls::idle(), usize::MAX);
    let gap = (face(&engine, &w) - face(&x, &w)).dot(x.attitude.q * joint.normal);
    println!("the faces {gap:.4} m apart after 10 s");
    assert!((gap - 10.0 * want).abs() < 1e-3, "{gap} against {}", 10.0 * want);
}

/// One release out (lost to a failure, or without power): the joint holds
/// and nothing parts; the command says why.
#[test]
fn a_release_that_fails_holds_the_joint() {
    let w = world();
    let mut x = in_orbit(&w, &separable(200.0));
    let def = x.ship_def().unwrap();
    let j = def.joint_named(JOINT).unwrap();
    let n = def.joints[j].releases[1];
    let part = def.components[def.component_index(n).unwrap()].part;
    x.ship.as_mut().unwrap().lost.push(Lost { part, owner: Owner::Component(n), why: "test".into() });
    let e = x.command(&w, &ShipCommand::Separate(JOINT.into())).unwrap_err();
    assert!(e.contains("held") && e.contains("bolt_b"), "{e}");
    assert!(x.plan_breakup().is_none());
    assert!(x.ship.as_ref().unwrap().joints[j].intact);
}

/// A joint with no separation components is bolted: commanding it to
/// separate does nothing (separation is always done by components).
#[test]
fn a_joint_without_a_release_does_not_part() {
    let w = world();
    let mut x = in_orbit(&w, &craft_of(&from_model::id("small")));
    let e = x.command(&w, &ShipCommand::Separate(JOINT.into())).unwrap_err();
    assert!(e.contains("no separation system"), "{e}");
    assert!(x.plan_breakup().is_none());
}

/// PARTS's generic launcher with a release on each fairing half's base
/// (a slot on its `base` face: the catalogue's half has its release and
/// pushers on the seam only, and a bolted base cannot let go), registered
/// under its own id so its pieces rebuild.
fn launcher_with_base_releases() -> Arc<Craft> {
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
    let id = CraftId("test-launcher-base-releases".into());
    registry::register(&id, def);
    craft_of(&id)
}

/// `v` as a contact body about `origin` (a position on `v`'s anchor).
fn body<'a>(w: &World, v: &Vessel, hull: &'a crate::proximity::Hull, origin: DVec3) -> crate::proximity::Body<'a> {
    let (_, r, vel) = v.state(w);
    let m = v.mass_props();
    crate::proximity::Body {
        hull,
        r: r - origin,
        v: vel,
        q: v.attitude.q,
        omega: v.attitude.omega,
        com: m.com,
        mass: m.mass,
        inertia: m.inertia,
    }
}

/// Loop joints as ties (exterior-physics-audit.md gap 6): the fairing's
/// seam closes a loop (each half stands on the adapter), so the bridge
/// flies it as a tie that holds the halves together until its release
/// fires. Firing the seam alone parts nothing (the bases hold); firing the
/// bases alone lets the fairing go whole; firing both parts the halves by
/// the seam's springs (four of 100 J), their energy shared between the
/// parting and the halves' spin (the push is off each half's centre of
/// mass: physics-verification.md S1), and each half, whose
/// solids start around the payload, clears the stage within seconds and
/// never touches it again.
#[test]
fn a_fairings_seam_holds_the_halves_until_its_release_fires() {
    let w = world();
    let craft = launcher_with_base_releases();
    let def = craft.ship.clone().unwrap();
    let seam = def.joint_named("fairing_a|fairing_b").expect("the seam is flown");
    let tie = &def.joints[seam];
    assert!(tie.tie && tie.releases.len() == 1, "{tie:?}");
    assert_eq!(tie.energy, 400.0, "two springs of 100 J on each half");
    for base in ["adapter|fairing_a", "adapter|fairing_b"] {
        let j = &def.joints[def.joint_named(base).unwrap()];
        assert!(!j.tie && j.releases.len() == 1 && j.energy == 0.0, "{j:?}");
    }
    let mut ids = VesselIds::default();
    ids.allocate();
    // The bases alone: the fairing leaves whole, held at its seam.
    let mut x = in_orbit(&w, &craft);
    for base in ["adapter|fairing_a", "adapter|fairing_b"] {
        x.command(&w, &ShipCommand::Separate(base.into())).unwrap();
    }
    let plan = x.plan_breakup().unwrap();
    let names = |v: &Vessel| v.craft.design().parts.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
    let fairing = x.split(&w, &plan, &plan.crafts(), &mut ids);
    assert_eq!(fairing.len(), 1);
    assert_eq!(names(&fairing[0]), ["fairing_a", "fairing_b"]);
    // The seam first: nothing parts while the bases hold, then the bases
    // let the halves go apart.
    let mut x = in_orbit(&w, &craft);
    let (m0, p0) = (x.mass(), x.state(&w).2 * x.mass());
    x.command(&w, &ShipCommand::Separate("fairing_a|fairing_b".into())).unwrap();
    let plan = x.plan_breakup().unwrap();
    assert_eq!(plan.pieces.len(), 1, "the bases hold the halves");
    assert!(x.split(&w, &plan, &plan.crafts(), &mut ids).is_empty());
    assert!(!x.ship.as_ref().unwrap().joints[seam].intact);
    for base in ["adapter|fairing_a", "adapter|fairing_b"] {
        x.command(&w, &ShipCommand::Separate(base.into())).unwrap();
    }
    let plan = x.plan_breakup().unwrap();
    let mut halves = x.split(&w, &plan, &plan.crafts(), &mut ids);
    assert_eq!(halves.len(), 2);
    assert_eq!((names(&halves[0]), names(&halves[1])), (vec!["fairing_a".to_string()], vec!["fairing_b".to_string()]));
    let p = x.state(&w).2 * x.mass() + halves.iter().map(|h| h.state(&w).2 * h.mass()).sum::<DVec3>();
    assert!((p - p0).length() < 1e-9 * p0.length(), "momentum moved by {:e}", (p - p0).length());
    assert!((x.mass() + halves[0].mass() + halves[1].mass() - m0).abs() < 1e-9 * m0);
    let (ma, mb) = (halves[0].mass(), halves[1].mass());
    // The seam pushes off each half's centre of mass: the 400 J go into the
    // parting and the halves' spin together (tip-off).
    let compliance: f64 =
        halves.iter().map(|h| crate::vessel::split::push_compliance(&h.mass_props(), tie.pos, tie.normal)).sum();
    let want = crate::vessel::split::separation_impulse(400.0, compliance) * (1.0 / ma + 1.0 / mb);
    assert!(want < (2.0 * 400.0 * (ma + mb) / (ma * mb)).sqrt(), "slower than with no spin");
    let normal = x.attitude.q * tie.normal;
    let rel = halves[1].state(&w).2 - halves[0].state(&w).2;
    println!("halves {ma:.1} and {mb:.1} kg parting at {:.4} m/s (want {want:.4})", rel.dot(normal));
    assert!((rel.dot(normal) - want).abs() < 1e-9 * want && (rel - normal * want).length() < 1e-9 * want);
    assert!((x.state(&w).2 * x.mass() - p0 * (x.mass() / m0)).length() < 1e-6, "the stage is not pushed");
    // Each half against the stage, every 0.1 s for 10 s: touching at the
    // split (its solids are around the payload), clear within 2 s, and
    // never touching again.
    let hulls: Vec<_> = std::iter::once(&x).chain(&halves).map(|v| crate::proximity::hull_of(&v.craft.id)).collect();
    let mut clear = [None, None];
    for k in 0..=100 {
        let t = t0().add_seconds(0.1 * f64::from(k));
        x.advance(&w, t, &Controls::idle(), usize::MAX);
        for h in halves.iter_mut() {
            h.advance(&w, t, &Controls::idle(), usize::MAX);
        }
        let origin = x.state(&w).1;
        let stage = body(&w, &x, &hulls[0], origin);
        for (i, h) in halves.iter().enumerate() {
            assert_eq!(h.state(&w).0, x.state(&w).0, "one anchor");
            let touching = !crate::proximity::contact::touches(&stage, &body(&w, h, &hulls[i + 1], origin)).is_empty();
            match clear[i] {
                None if !touching => clear[i] = Some(0.1 * f64::from(k)),
                Some(at) => assert!(
                    !touching,
                    "half {i} touches the stage again at {:.1} s (clear at {at:.1} s)",
                    0.1 * f64::from(k)
                ),
                None => {}
            }
        }
    }
    println!("the halves clear the stage at {clear:?} s");
    assert!(clear.iter().all(|c| c.is_some_and(|t| t > 0.0 && t <= 2.0)), "{clear:?}");
}

/// Kinetic energy (motion and spin) of `pieces` in their common centre of
/// mass's frame, and their momentum and angular momentum about that centre.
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

/// The clamshell (owner, 2026-12-07: each half hinges at its base and
/// releases along its seam), on Falcon 1 as its designers built it: the
/// bridge flies each half's base as a hinge (the build's articulation: its
/// axis and 30° range) and the seam as a tie with its release and springs
/// (4 × 100 J), and the build's sequence jettisons the fairing after the
/// upper stage's ignition. Firing the seam's release frees both halves on
/// their hinges: they swing open on the springs' energy, each turning
/// about its own hinge (the hinge's point keeps the stage's velocity but
/// for the stage's recoil, the nose swings outward) and leaving it, with
/// the momentum and angular momentum of the whole unchanged and the
/// kinetic energy up by exactly the 400 J; both halves clear the stage
/// and never touch it again.
#[test]
fn a_clamshells_halves_swing_off_their_hinges_when_its_seam_fires() {
    let w = world();
    let craft = craft_of(&from_model::id("falcon1-flight4"));
    let def = craft.ship.clone().unwrap();
    let seam = def.joint_named("fairing_a|fairing_b").expect("the seam is flown");
    assert!(def.joints[seam].tie && def.joints[seam].releases.len() == 1 && def.joints[seam].energy == 400.0);
    for half in ["adapter|fairing_a", "adapter|fairing_b"] {
        let j = &def.joints[def.joint_named(half).unwrap()];
        let h = j.hinge.expect("a hinge");
        assert!(j.releases.is_empty() && (h.range - 30f64.to_radians()).abs() < 1e-12, "{j:?}");
    }
    let names: Vec<&str> = def.sequence.iter().map(|s| s.name.as_str()).collect();
    let ignite2 = names.iter().rposition(|n| *n == "ignition").unwrap();
    assert_eq!(names[ignite2 + 1], "jettison fairing_a|fairing_b", "{names:?}");
    let x = in_orbit(&w, &craft);
    let before = x.clone();
    let (p0, l0, e0) = totals(&w, &[&before]);
    let mut x = x;
    x.command(&w, &ShipCommand::Separate("fairing_a|fairing_b".into())).unwrap();
    let plan = x.plan_breakup().expect("the halves leave");
    let mut ids = VesselIds::default();
    ids.allocate();
    let mut halves = x.split(&w, &plan, &plan.crafts(), &mut ids);
    let names = |v: &Vessel| v.craft.design().parts.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
    assert_eq!(halves.len(), 2);
    assert_eq!((names(&halves[0]), names(&halves[1])), (vec!["fairing_a".to_string()], vec!["fairing_b".to_string()]));
    let (p1, l1, e1) = totals(&w, &[&x, &halves[0], &halves[1]]);
    println!(
        "momentum moved {:.2e} of {:.3e} N·s, angular momentum {:.2e} N·m·s, kinetic energy +{:.6} J",
        (p1 - p0).length(),
        p0.length(),
        (l1 - l0).length(),
        e1 - e0
    );
    assert!((p1 - p0).length() < 1e-9 * p0.length());
    assert!((l1 - l0).length() < 1e-4);
    assert!(((e1 - e0) - 400.0).abs() < 1e-6, "{}", e1 - e0);
    // Each half turns about its hinge's axis: its velocity at the hinge's
    // point is the stage's there (but for the stage's recoil), its nose
    // swings outward, away from the seam's plane.
    let q = x.attitude.q;
    let at = |v: &Vessel, p: DVec3| {
        let props = v.mass_props();
        v.state(&w).2 + v.attitude.omega.cross(q * (p - props.com))
    };
    for (half, joint) in halves.iter().zip(["adapter|fairing_a", "adapter|fairing_b"]) {
        let h = def.joints[def.joint_named(joint).unwrap()].hinge.unwrap();
        let spin = q.inverse() * (half.attitude.omega - x.attitude.omega);
        let nose = h.point + DVec3::Z * 3.4;
        let (slip, tip) = (at(half, h.point) - at(&x, h.point), at(half, nose) - at(&x, nose));
        let out = q * DVec3::new(0.0, h.point.y.signum(), 0.0);
        println!(
            "{}: {:.3} rad/s about its hinge ({:.2e} off its axis), nose {:.3} m/s outward, the hinge point {:.4} m/s",
            half.craft.id.0,
            spin.dot(h.axis),
            spin.cross(h.axis).length(),
            tip.dot(out),
            slip.length()
        );
        assert!(spin.dot(h.axis) > 0.5 && spin.cross(h.axis).length() < 1e-2 * spin.length(), "{spin:?}");
        assert!(tip.dot(out) > 1.0 && slip.length() < 0.02 * tip.length(), "{slip:?} {tip:?}");
    }
    // Each half against the stage every 0.1 s for 10 s: clear within 2 s,
    // never touching again.
    let hulls: Vec<_> = std::iter::once(&x).chain(&halves).map(|v| crate::proximity::hull_of(&v.craft.id)).collect();
    let mut clear = [None, None];
    for k in 0..=100 {
        let t = t0().add_seconds(0.1 * f64::from(k));
        x.advance(&w, t, &Controls::idle(), usize::MAX);
        for h in halves.iter_mut() {
            h.advance(&w, t, &Controls::idle(), usize::MAX);
        }
        let origin = x.state(&w).1;
        let stage = body(&w, &x, &hulls[0], origin);
        for (i, h) in halves.iter().enumerate() {
            let touching = !crate::proximity::contact::touches(&stage, &body(&w, h, &hulls[i + 1], origin)).is_empty();
            match clear[i] {
                None if !touching => clear[i] = Some(0.1 * f64::from(k)),
                Some(at) => assert!(
                    !touching,
                    "half {i} touches the stage again at {:.1} s (clear at {at:.1})",
                    0.1 * f64::from(k)
                ),
                None => {}
            }
        }
    }
    println!("the halves clear the stage at {clear:?} s");
    assert!(clear.iter().all(|c| c.is_some_and(|t| t <= 2.0)), "{clear:?}");
}
