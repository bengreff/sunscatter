//! The exterior-physics audit's reproductions
//! (`docs/technical/exterior-physics-audit.md`): each `#[ignore]`d test
//! fails today and names the audit's gap it shows; the fix un-ignores it.
//! The rest pin a measured fact the audit ranks on.

use glam::DVec3;
use sim::craft::command::ShipCommand;
use sim::craft::{craft_of, CraftId};
use sim::ephem::Ephemeris;
use sim::sol;
use sim::time::Epoch;
use sim::vessel::{Attitude, Controls, Phase, Vessel, VesselId, VesselIds};
use sim::world::World;
use std::sync::Arc;

fn world() -> World {
    let path = format!("{}/../../{}", env!("CARGO_MANIFEST_DIR"), sol::EPHEMERIS_PATH);
    World::sol(Arc::new(Ephemeris::from_bytes(&std::fs::read(path).unwrap()).unwrap()))
}

fn t0() -> Epoch {
    sol::sol_epoch().add_seconds(2.0 * 86_400.0)
}

/// The Falcon 9 without its pad, coasting at 75 km and 2 km/s just after
/// MECO, split at its stage separation: (upper stage, booster).
fn falcon9_staged(w: &World) -> (Vessel, Vessel) {
    let whole = sim::craft::registry::definition(&CraftId("falcon9-crew".into())).unwrap();
    let flying: Vec<u32> = whole.parts.iter().filter(|p| !p.name.starts_with("pad.")).map(|p| p.id).collect();
    let craft = craft_of(&CraftId::piece("falcon9-crew", &flying));
    let earth = w.find("Earth").unwrap();
    let up = DVec3::new(0.3, -0.5, 0.81).normalize();
    let east = DVec3::Z.cross(up).normalize();
    let r = up * (6_378_137.0 + 75_000.0);
    let vel = (east * 0.866 + up * 0.5) * 2_000.0;
    let mut v = Vessel::coasting(w, VesselId(1), t0(), earth.node, r, vel, &craft);
    v.set_attitude(Attitude { q: sim::vessel::quat_z_to(vel.normalize()), omega: DVec3::ZERO });
    v.command(w, &ShipCommand::Separate("stage separation".into())).unwrap();
    let plan = v.plan_breakup().unwrap();
    let mut ids = VesselIds::default();
    ids.allocate();
    let booster = v.split(w, &plan, &plan.crafts(), &mut ids).remove(0);
    (v, booster)
}

/// Gap E1 (audit, contact): pieces of one split that overlap at the split
/// (the second stage's bell inside the interstage) are exempt from contact
/// until they are clear, so a booster that closes on the second stage after
/// separation (a late shutdown, its tail-off: Falcon 1 Flight 3) passes
/// through it instead of hitting it. Here the booster closes at 3.5 m/s,
/// under the 8 m/s impact limit: it should touch and stay behind.
#[test]
#[ignore = "audit E1: split pieces pass through each other while parting (exterior-physics-audit.md)"]
fn a_booster_closing_after_separation_hits_the_upper_stage() {
    let w = world();
    let (upper, mut booster) = falcon9_staged(&w);
    let axis = upper.attitude.q * DVec3::Z;
    if let Phase::Powered { v, .. } = &mut booster.phase {
        *v += axis * 4.0;
    }
    let closing = (booster.state(&w).2 - upper.state(&w).2).dot(axis);
    assert!(closing > 3.0, "closing at {closing} m/s");
    let mut fleet = vec![upper, booster];
    let idle = |_: usize| Controls::idle();
    let start = fleet[0].time;
    for k in 1..=100 {
        let target = start.add_seconds(0.1 * f64::from(k));
        sim::vessel::bubble::advance(&w, &mut fleet, &idle, target);
        for x in fleet.iter_mut() {
            x.advance(&w, target, &Controls::idle(), usize::MAX);
        }
    }
    let ahead = (fleet[1].state(&w).1 - fleet[0].state(&w).1).dot(axis);
    println!("the booster's centre of mass {ahead:.1} m along the upper stage's axis after 10 s");
    assert!(ahead < 0.0, "the booster passed through the upper stage: {ahead:.1} m ahead of it");
}

/// Gap W2 (audit, launch site): Omelek (Kwajalein Atoll, 9.048° N,
/// 167.743° E), Falcon 1's pad, against the committed maps: the island is
/// about 300 m across, under the water mask's ~2 km resolution. Prints the
/// surface height there (the sea is solid at its level, D037).
#[test]
fn omelek_on_todays_terrain() {
    let w = world();
    let earth = w.find("Earth").unwrap().physical.as_ref().unwrap();
    let deg = std::f64::consts::PI / 180.0;
    let (lat, lon) = (9.048 * deg, 167.743 * deg);
    let h = earth.surface_height_latlon(lat, lon);
    let (c, s) = (sim::math::cos, sim::math::sin);
    let dir = DVec3::new(c(lat) * c(lon), c(lat) * s(lon), s(lat));
    let land = earth.terrain_height(dir);
    println!("Omelek: solid surface {h:.2} m, terrain {land:.2} m, sea {:?}", earth.sea_level);
    assert!(h.is_finite());
}
