//! A build of the craft model flies (brief-flight.md step 2,
//! `sim::craft::from_model`): CORE's two-part fixture (`model-small`), dry
//! and unpowered, falls through the air and coasts in orbit on today's
//! motion, aero, heating and contact; the same bits twice, frames equal one
//! jump, chunked coasts equal one pass; a split of it conserves momentum.

use glam::DVec3;
use sim::craft::{craft_of, from_model, Craft};
use sim::ephem::Ephemeris;
use sim::kepler::Elements;
use sim::sol;
use sim::time::Epoch;
use sim::vessel::{Controls, Phase, Vessel, VesselId, VesselIds};
use sim::world::World;
use std::sync::Arc;

fn world() -> World {
    let path = format!("{}/../../{}", env!("CARGO_MANIFEST_DIR"), sol::EPHEMERIS_PATH);
    World::sol(Arc::new(Ephemeris::from_bytes(&std::fs::read(path).unwrap()).unwrap()))
}

fn t0() -> Epoch {
    sol::sol_epoch().add_seconds(2.0 * 86_400.0)
}

fn small() -> Arc<Craft> {
    craft_of(&from_model::id("small"))
}

/// The fixture at rest relative to the ground `height` above the sea at
/// the equator (the air co-rotates), nose up.
fn dropped(w: &World, height: f64) -> Vessel {
    let earth = w.find("Earth").unwrap();
    let p = earth.physical.as_ref().unwrap();
    let t = t0();
    let up = p.rotation.to_inertial(sim::frame::Vec3::from_raw(DVec3::X), t).raw();
    let r = up * (p.radius_eq + height);
    let v = p.rotation.omega(t).raw().cross(r);
    let mut x = Vessel::coasting(w, VesselId(1), t, earth.node, r, v, &small());
    x.set_attitude(sim::vessel::Attitude { q: sim::vessel::quat_z_to(up), omega: DVec3::ZERO });
    x
}

fn bits(w: &World, v: &Vessel) -> (DVec3, DVec3, glam::DQuat, DVec3) {
    let (_, r, vel) = v.state(w);
    (r, vel, v.attitude.q, v.attitude.omega)
}

/// Dropped from 10 km it flies live through the air: after 30 s it has
/// fallen, and the air holds its fall far below free fall's 294 m/s.
/// Advanced in 1/60 s frames it is the same bits as in one jump, and twice
/// from the same start the same bits.
#[test]
fn a_build_falls_through_the_air_the_same_in_frames_and_one_jump() {
    let w = world();
    let end = t0().add_seconds(30.0);
    let mut jump = dropped(&w, 10_000.0);
    jump.advance(&w, end, &Controls::idle(), usize::MAX);
    assert!(matches!(jump.phase, Phase::Powered { .. }), "live in the air");
    assert!(jump.destruction().is_none() && jump.breakup().is_none());
    let earth = w.find("Earth").unwrap();
    let p = earth.physical.as_ref().unwrap();
    let (_, r, v) = jump.state(&w);
    let air = v - p.rotation.omega(end).raw().cross(r);
    let fall = -air.dot(r.normalize());
    let height = r.length() - p.radius_eq;
    println!(
        "after 30 s: {height:.0} m, falling at {fall:.1} m/s, {:.1} m/s across",
        (air + r.normalize() * fall).length()
    );
    assert!(height < 9_000.0 && fall > 20.0 && fall < 250.0, "{height} m, {fall} m/s");
    let mut frames = dropped(&w, 10_000.0);
    let mut t = t0();
    while t < end {
        t = t.add_seconds(1.0 / 60.0);
        if t > end {
            t = end;
        }
        frames.advance(&w, t, &Controls::idle(), usize::MAX);
    }
    assert_eq!(bits(&w, &frames), bits(&w, &jump), "frames against one jump");
    let mut again = dropped(&w, 10_000.0);
    again.advance(&w, end, &Controls::idle(), usize::MAX);
    assert_eq!(bits(&w, &again), bits(&w, &jump), "twice");
    assert_eq!(again.thermal().state, jump.thermal().state);
}

/// In a 400 km orbit it coasts: a stored trajectory, the same bits in ten
/// chunks as in one pass, its orbit's energy kept.
#[test]
fn a_build_coasts_in_orbit_chunked_as_in_one_pass() {
    let w = world();
    let earth = w.find("Earth").unwrap();
    let (r, v) =
        Elements { a: 6_778_137.0, e: 0.001, i: 0.9, raan: 1.0, argp: 0.5, mean_anomaly: 0.0 }.to_state(earth.gm);
    let start = || Vessel::coasting(&w, VesselId(1), t0(), earth.node, r, v, &small());
    let end = t0().add_seconds(3_000.0);
    let mut one = start();
    one.advance(&w, end, &Controls::idle(), usize::MAX);
    let mut chunked = start();
    for k in 1..=10 {
        chunked.advance(&w, t0().add_seconds(300.0 * f64::from(k)), &Controls::idle(), usize::MAX);
    }
    assert!(matches!(one.phase, Phase::Coasting { .. }), "a coast");
    assert_eq!(bits(&w, &chunked), bits(&w, &one));
    let energy = |r: DVec3, v: DVec3| 0.5 * v.length_squared() - earth.gm / r.length();
    let (_, r1, v1) = one.state(&w);
    let rel = (energy(r1, v1) - energy(r, v)).abs() / energy(r, v).abs();
    assert!(rel < 1e-3, "orbit energy moved by {rel:e} (Earth's field and the Moon and Sun perturb it)");
}

/// Its bolted joint cut in orbit (a detach), the tank and the engine fly
/// as two vessels, each a piece of the build rebuilt from its id, with the
/// momentum and the mass of the whole.
#[test]
fn a_build_splits_into_pieces_of_itself() {
    let w = world();
    let earth = w.find("Earth").unwrap();
    let (r, v) =
        Elements { a: 6_778_137.0, e: 0.001, i: 0.9, raan: 1.0, argp: 0.5, mean_anomaly: 0.0 }.to_state(earth.gm);
    let mut x = Vessel::coasting(&w, VesselId(1), t0(), earth.node, r, v, &small());
    x.advance(&w, t0().add_seconds(10.0), &Controls::idle(), usize::MAX);
    let (m0, p0) = (x.mass(), x.state(&w).2 * x.mass());
    let plan = x.plan_detach(&[1]);
    assert_eq!(plan.pieces, vec![vec![0], vec![1]]);
    let mut ids = VesselIds::default();
    ids.allocate();
    let engine = x.split(&w, &plan, &plan.crafts(), &mut ids).remove(0);
    assert_eq!((x.craft.id.0.as_str(), engine.craft.id.0.as_str()), ("model-small#0", "model-small#1"));
    let m = x.mass() + engine.mass();
    assert!((m - m0).abs() < 1e-9 * m0);
    let p = x.state(&w).2 * x.mass() + engine.state(&w).2 * engine.mass();
    assert!((p - p0).length() < 1e-9 * p0.length(), "momentum moved by {:e}", (p - p0).length());
}

/// PARTS's generic two-stage launcher (`data/craft_model/craft/small-launcher.ron`)
/// bridges and flies: its interstage and payload adapter are separation
/// systems (a release and springs each), its fairing's seam closes a loop
/// and flies as a tie with its release and springs (audit gap 6); dropped
/// from 10 km it falls live through the air, intact.
#[test]
fn the_generic_launcher_bridges_and_falls_through_the_air() {
    let w = world();
    let craft = craft_of(&from_model::id("small-launcher"));
    let def = craft.ship.as_ref().unwrap();
    let separable: Vec<&str> = (def.joints.iter())
        .filter(|j| matches!(j.kind, sim::craft::assembly::JointKind::Separation { .. }))
        .map(|j| j.name.as_str())
        .collect();
    println!("{} parts, {:.0} kg dry; separation systems {separable:?}", craft.parts.len(), craft.mass.dry().mass);
    assert_eq!(separable, ["interstage|s2_thrust", "adapter|payload", "fairing_a|fairing_b"]);
    assert_eq!(
        def.joints.iter().filter(|j| j.tie).map(|j| j.name.as_str()).collect::<Vec<_>>(),
        ["fairing_a|fairing_b"]
    );
    assert!(def.joints.iter().all(|j| j.energy == 0.0 || !j.releases.is_empty()));
    let (b, _) = from_model::built("small-launcher").unwrap();
    assert_eq!(from_model::loops(&b).len(), 1, "the fairing's seam");
    let earth = w.find("Earth").unwrap();
    let p = earth.physical.as_ref().unwrap();
    let up = p.rotation.to_inertial(sim::frame::Vec3::from_raw(DVec3::X), t0()).raw();
    let r = up * (p.radius_eq + 10_000.0);
    let mut x = Vessel::coasting(&w, VesselId(1), t0(), earth.node, r, p.rotation.omega(t0()).raw().cross(r), &craft);
    x.set_attitude(sim::vessel::Attitude { q: sim::vessel::quat_z_to(up), omega: DVec3::ZERO });
    x.advance(&w, t0().add_seconds(20.0), &Controls::idle(), usize::MAX);
    assert!(matches!(x.phase, Phase::Powered { .. }));
    assert!(x.destruction().is_none() && x.breakup().is_none(), "{:?}", x.breakup());
}

/// The launcher's stage separation by its components: in orbit, the
/// interstage's release fires and its springs' 1,000 J part the second
/// stage from the first at √(2E/μ) by the two stages' masses.
#[test]
fn the_generic_launcher_stages_by_its_components() {
    let w = world();
    let earth = w.find("Earth").unwrap();
    let (r, v) =
        Elements { a: 6_778_137.0, e: 0.001, i: 0.9, raan: 1.0, argp: 0.5, mean_anomaly: 0.0 }.to_state(earth.gm);
    let mut x = Vessel::coasting(&w, VesselId(1), t0(), earth.node, r, v, &craft_of(&from_model::id("small-launcher")));
    let joint = "interstage|s2_thrust";
    let energy = x.ship_def().unwrap().joints.iter().find(|j| j.name == joint).unwrap().energy;
    x.command(&w, &sim::craft::command::ShipCommand::Separate(joint.into())).unwrap();
    let plan = x.plan_breakup().unwrap();
    let mut ids = VesselIds::default();
    ids.allocate();
    let other = x.split(&w, &plan, &plan.crafts(), &mut ids).remove(0);
    let (ma, mb) = (x.mass(), other.mass());
    let want = (2.0 * energy * (ma + mb) / (ma * mb)).sqrt();
    let got = (other.state(&w).2 - x.state(&w).2).length();
    println!("{ma:.0} kg and {mb:.0} kg part at {got:.4} m/s ({energy} J; want {want:.4})");
    assert!((got - want).abs() < 1e-9 * want);
}

/// The launcher on a launch mount at Omelek (audit gap 4; answer 78: a pad
/// entry from its coordinates on today's terrain, where the solid surface
/// is the sea's): it stands held by its clamps; released, the mount stays
/// with the ground, and the launcher, unpowered, drops onto its engines
/// without breaking.
#[test]
fn the_generic_launcher_stands_on_a_pad_at_omelek_until_its_clamps_release() {
    let w = world();
    let craft = craft_of(&from_model::pad_id("small-launcher", "s1_thrust", "bottom"));
    let mut x = Vessel::landed_at(&w, VesselId(1), "Earth", 9.048, 167.743, t0(), &craft);
    assert!(matches!(x.phase, Phase::Landed { .. }), "it stands on its pad");
    x.advance(&w, t0().add_seconds(5.0), &Controls::idle(), usize::MAX);
    assert!(matches!(x.phase, Phase::Landed { .. }) && x.destruction().is_none());
    x.command(&w, &sim::craft::command::ShipCommand::ReleaseClamps).unwrap();
    let plan = x.plan_breakup().unwrap();
    let pieces = x.split(&w, &plan, &plan.crafts(), &mut VesselIds::default());
    assert!(pieces.is_empty(), "the mount stays with the ground");
    assert!(x.ship_def().unwrap().parts.iter().all(|p| !p.ground));
    x.advance(&w, t0().add_seconds(15.0), &Controls::idle(), usize::MAX);
    assert!(x.destruction().is_none() && x.breakup().is_none(), "{:?} {:?}", x.destruction(), x.breakup());
    assert!(matches!(x.phase, Phase::Landed { .. }), "at rest on its engines");
}

/// A piece of a build runs its own stages: the launcher's upper stage alone
/// (a piece) skips the first stage's ignition and lights its own engine,
/// naming nothing it lacks; the whole launcher's stage bar (the program's
/// view) shows its ignitions (the interior's engines, named by part).
#[test]
fn a_piece_of_the_launcher_runs_its_own_stages() {
    let w = world();
    let earth = w.find("Earth").unwrap();
    let (r, v) =
        Elements { a: 6_778_137.0, e: 0.001, i: 0.9, raan: 1.0, argp: 0.5, mean_anomaly: 0.0 }.to_state(earth.gm);
    let upper = craft_of(&sim::craft::CraftId::piece("model-small-launcher", &[8, 9, 10, 11, 14]));
    let mut x = Vessel::coasting(&w, VesselId(1), t0(), earth.node, r, v, &upper);
    assert_eq!(x.next_stage(&w).unwrap().0, "ignition");
    let s = x.ship().unwrap();
    assert!(s.events.iter().all(|e| !e.alarm), "{:?}", s.events);
    let def = x.ship_def().unwrap();
    let engine = def.part_named("s2_engine").unwrap();
    assert_eq!(s.interior.as_ref().unwrap().starting.iter().map(|e| e.0).collect::<Vec<_>>(), [engine]);
    let k = s.sequence as usize - 1;
    assert_eq!(s.stages[k].actions, [sim::craft::command::ShipCommand::Ignite("s2_engine".into())]);
    // The whole: every stage in its view, the first lighting five engines.
    let whole = Vessel::coasting(&w, VesselId(2), t0(), earth.node, r, v, &craft_of(&from_model::id("small-launcher")));
    let (def, s) = (whole.ship_def().unwrap(), whole.ship().unwrap());
    let view = sim::craft::program::view(&def, &s.stages);
    assert_eq!(view.len(), s.stages.len());
    assert_eq!(view[0].actions.len(), 5);
}
