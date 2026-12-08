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
        let j = separation_impulse(e, a, b);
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
