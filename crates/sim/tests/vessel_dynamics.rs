//! Vessel dynamics against the shipped Solar System: orbit physics, anchor
//! invariance, warp invariance, chunked == single-pass, and landing.

use glam::DVec3;
use sim::chute::CanopyState;
use sim::ephem::Ephemeris;
use sim::frame::NodeId;
use sim::kepler::Elements;
use sim::sol;
use sim::time::Epoch;
use sim::vessel::{CoastStart, Controls, Destruction, EndKind, Phase, Segment, SegmentEnd, Vessel, VesselId};
use sim::world::World;
use std::sync::Arc;

fn world() -> World {
    let path = format!("{}/../../{}", env!("CARGO_MANIFEST_DIR"), sol::EPHEMERIS_PATH);
    World::sol(Arc::new(Ephemeris::from_bytes(&std::fs::read(path).unwrap()).unwrap()))
}

fn earth(w: &World) -> (NodeId, f64) {
    let s = w.find("Earth").unwrap();
    (s.node, s.gm)
}

fn t0() -> Epoch {
    sol::sol_epoch().add_seconds(3.0 * 86_400.0)
}

/// The generic launcher built from the catalogue (`small-launcher`,
/// D147); the parachute tests fly the catalogue's capsule, but for the two
/// that need a craft too heavy for its mains and a sensor switched off (the
/// old small rocket until the data network flies).
fn launcher() -> std::sync::Arc<sim::craft::Craft> {
    sim::craft::craft_of(&sim::craft::from_model::id("small-launcher"))
}

/// ISS-like orbit: 400 km circular, 51.6°.
fn leo(mu: f64) -> (DVec3, DVec3) {
    let deg = std::f64::consts::PI / 180.0;
    Elements { a: 6_778_137.0, e: 0.0005, i: 51.6 * deg, raan: 1.0, argp: 0.5, mean_anomaly: 0.0 }.to_state(mu)
}

fn coast(w: &World, anchor: NodeId, r: DVec3, v: DVec3, fixed_anchor: bool) -> Segment {
    Segment::new(
        w,
        t0(),
        CoastStart { anchor, r, v, drag: None, contact_height: 0.0, horizon: 1e9, fixed_anchor, proper_time: 0.0 },
    )
}

fn extend_to(w: &World, seg: &mut Segment, t: f64) {
    while seg.computed_until() < t && !seg.finished() {
        seg.extend(w, 64);
    }
}

#[test]
fn leo_period_and_j2_nodal_regression_match_theory() {
    let w = world();
    let (earth, mu) = earth(&w);
    let (r, v) = leo(mu);
    let mut seg = coast(&w, earth, r, v, false);
    let days = 3.0;
    extend_to(&w, &mut seg, days * 86_400.0);
    let el0 = Elements::from_state(r, v, mu);
    let (anchor, r1, v1) = seg.eval(days * 86_400.0).unwrap();
    assert_eq!(anchor, earth);
    let el1 = Elements::from_state(r1, v1, mu);
    // Analytic J2 nodal regression: dΩ/dt = −1.5 n J2 (R/p)² cos i.
    let e = sim::body::earth();
    let n = el0.mean_motion(mu);
    let p = el0.a * (1.0 - el0.e * el0.e);
    let rate = -1.5 * n * e.j2 * (e.radius_eq / p).powi(2) * el0.i.cos();
    let expected = rate * days * 86_400.0;
    let measured = sim::math::wrap_pi(el1.raan - el0.raan);
    println!("nodal regression over {days} d: measured {measured:.5} rad, J2 theory {expected:.5} rad");
    assert!((measured - expected).abs() < 0.02 * expected.abs(), "measured {measured}, expected {expected}");
    println!("steps for {days} days of LEO: {}", seg.samples.len());
}

#[test]
fn anchor_choice_does_not_change_the_trajectory() {
    // Same physical initial state, integrated about Earth and about the
    // Earth–Moon barycenter (both keep offsets small), must agree closely.
    let w = world();
    let (earth, mu) = earth(&w);
    let emb = w.eph.find("EMB").unwrap();
    let (r, v) = leo(mu);
    let shift = w.eph.relative(earth, emb, t0());
    let mut about_earth = coast(&w, earth, r, v, true);
    let mut about_emb = coast(&w, emb, r + shift.r, v + shift.v, true);
    let span = 6.0 * 3600.0;
    extend_to(&w, &mut about_earth, span);
    extend_to(&w, &mut about_emb, span);
    for k in 1..=12 {
        let t = span * k as f64 / 12.0;
        let (_, ra, va) = about_earth.eval(t).unwrap();
        let (_, rb, vb) = about_emb.eval(t).unwrap();
        let back = w.eph.relative(emb, earth, t0().add_seconds(t));
        let dr = (ra - (rb + back.r)).length();
        let dv = (va - (vb + back.v)).length();
        assert!(dr < 0.05 && dv < 5e-5, "t={t}: dr={dr} m dv={dv} m/s");
    }
}

#[test]
fn barycentric_anchor_agrees_within_its_precision() {
    // Anchoring at the Solar System barycenter is physically identical but
    // costs precision (|r| ~ 1.5e11 m): the agreement is metres, not mm.
    let w = world();
    let (earth, mu) = earth(&w);
    let root = w.eph.root();
    let (r, v) = leo(mu);
    let shift = w.eph.relative(earth, root, t0());
    let mut local = coast(&w, earth, r, v, true);
    let mut bary = coast(&w, root, r + shift.r, v + shift.v, true);
    let span = 3.0 * 3600.0;
    extend_to(&w, &mut local, span);
    extend_to(&w, &mut bary, span);
    let (_, ra, _) = local.eval(span).unwrap();
    let (_, rb, _) = bary.eval(span).unwrap();
    let back = w.eph.relative(root, earth, t0().add_seconds(span));
    let dr = (ra - (rb + back.r)).length();
    println!("Earth-anchored vs barycentric after 3 h: {dr:.3} m");
    assert!(dr < 50.0, "{dr}");
}

#[test]
fn chunked_extension_is_bit_identical() {
    let w = world();
    let (earth, mu) = earth(&w);
    let (r, v) = leo(mu);
    let mut one = coast(&w, earth, r, v, false);
    one.extend(&w, 2000);
    let mut many = coast(&w, earth, r, v, false);
    for chunk in [1usize, 7, 100, 3, 1889] {
        many.extend(&w, chunk);
    }
    assert_eq!(one.samples, many.samples);
}

#[test]
fn pruning_passed_samples_does_not_change_evaluation() {
    let w = world();
    let (earth, mu) = earth(&w);
    let (r, v) = leo(mu);
    let mut full = coast(&w, earth, r, v, false);
    full.extend(&w, 500);
    let mut pruned = full.clone();
    let cut = full.computed_until() * 0.4;
    pruned.prune_before(cut);
    assert!(pruned.samples.len() < full.samples.len());
    for k in 0..=100 {
        let t = cut + (full.computed_until() - cut) * k as f64 / 100.0;
        assert_eq!(full.eval(t), pruned.eval(t), "t = {t}");
    }
}

#[test]
fn time_warp_does_not_change_the_state() {
    // Advancing a coasting vessel in many small frames or one huge jump must
    // give bit-identical states at the same time.
    let w = world();
    let (earth, mu) = earth(&w);
    let (r, v) = leo(mu);
    let craft = launcher();
    let mut slow = Vessel::coasting(&w, VesselId(1), t0(), earth, r, v, &craft);
    let mut fast = Vessel::coasting(&w, VesselId(1), t0(), earth, r, v, &craft);
    let controls = Controls::default();
    let end = t0().add_seconds(20_000.0);
    let mut t = t0();
    while t < end {
        t = t.add_seconds(1.0 / 60.0 * 4.0); // 4x warp at 60 fps
        slow.advance(&w, t.min_epoch(end), &controls, usize::MAX);
    }
    fast.advance(&w, end, &controls, usize::MAX);
    assert_eq!(slow.time, fast.time);
    assert_eq!(slow.state(&w), fast.state(&w));
}

/// A non-finite state ends the segment (it used to retry the step forever).
#[test]
fn nan_initial_state_ends_the_segment_instead_of_hanging() {
    let w = world();
    let (earth, mu) = earth(&w);
    let (r, v) = leo(mu);
    let mut seg = coast(&w, earth, DVec3::new(f64::NAN, r.y, r.z), v, false);
    seg.extend(&w, 10);
    assert_eq!(seg.end, Some(SegmentEnd { t: 0.0, kind: EndKind::Failed }));
    // A vessel in that state stops at its time; advancing returns.
    let mut vessel = Vessel::coasting(&w, VesselId(1), t0(), earth, DVec3::new(f64::NAN, r.y, r.z), v, &launcher());
    assert_eq!(vessel.advance(&w, t0().add_seconds(60.0), &Controls::default(), usize::MAX), t0());
}

trait MinEpoch {
    fn min_epoch(self, other: Epoch) -> Epoch;
}
impl MinEpoch for Epoch {
    fn min_epoch(self, other: Epoch) -> Epoch {
        if self < other {
            self
        } else {
            other
        }
    }
}

/// A small rocket `height` m above Cape Canaveral falling at `down` m/s
/// relative to the ground, its tanks filled alike to make `mass` (kg; at
/// its loading if `None`).
fn above_the_cape(w: &World, height: f64, down: f64, mass: Option<f64>) -> Vessel {
    let (earth, _) = earth(w);
    let e = sim::body::earth();
    let t = t0();
    let deg = std::f64::consts::PI / 180.0;
    let fixed = e.surface_point(28.6 * deg, -80.6 * deg, height);
    let r = e.rotation.to_inertial(fixed, t).raw();
    let v = e.rotation.omega(t).raw().cross(r) - r.normalize() * down;
    let mut vessel = Vessel::coasting(w, VesselId(1), t, earth, r, v, &sim::craft::small::rocket());
    if let Some(m) = mass {
        vessel.set_fill(w, 1.0);
        let full = vessel.mass();
        vessel.set_fill(w, 0.0);
        let empty = vessel.mass();
        vessel.set_fill(w, (m - empty) / (full - empty));
        assert!((vessel.mass() - m).abs() < 1.0, "{} kg", vessel.mass());
    }
    // In the atmosphere it is flown live from the start.
    assert!(matches!(vessel.phase, Phase::Powered { .. }), "{:?}", vessel.phase);
    vessel
}

/// The catalogue's crewed capsule (`craft/capsule.ron`: two drogues and
/// three reefed mains from its `parachute.canopy` components) `height` m
/// above Cape Canaveral falling at `down` m/s relative to the ground.
fn capsule_above_the_cape(w: &World, height: f64, down: f64) -> Vessel {
    let (earth, _) = earth(w);
    let e = sim::body::earth();
    let t = t0();
    let deg = std::f64::consts::PI / 180.0;
    let fixed = e.surface_point(28.6 * deg, -80.6 * deg, height);
    let r = e.rotation.to_inertial(fixed, t).raw();
    let v = e.rotation.omega(t).raw().cross(r) - r.normalize() * down;
    let craft = sim::craft::craft_of(&sim::craft::from_model::id("capsule"));
    let vessel = Vessel::coasting(w, VesselId(1), t, earth, r, v, &craft);
    assert!(matches!(vessel.phase, Phase::Powered { .. }), "{:?}", vessel.phase);
    vessel
}

/// Whether the vessel was destroyed: crashed whole, or broken up by its
/// parts' loads (D103), waiting for its split.
fn wrecked(vessel: &Vessel) -> bool {
    matches!(vessel.phase, Phase::Crashed { .. })
        || vessel.breakup().is_some_and(|b| !b.destroyed.is_empty() || !b.torn.is_empty())
}

/// Speed relative to the ground (m/s).
fn ground_speed(w: &World, vessel: &Vessel) -> f64 {
    let (_, r, v) = vessel.state(w);
    (v - sim::body::earth().rotation.omega(vessel.time).raw().cross(r)).length()
}

/// Height above the ground (m).
fn height(w: &World, vessel: &Vessel) -> f64 {
    let (anchor, r, _) = vessel.state(w);
    let earth = w.find("Earth").unwrap().node;
    sim::forces::altitude_above(w, &w.snapshot(vessel.time), anchor, earth, r).0
}

/// The parachutes' drag force now (N): q·Cd·A of the open canopies.
fn chute_load(w: &World, vessel: &Vessel) -> f64 {
    let (anchor, r, v) = vessel.state(w);
    let snap = w.snapshot(vessel.time);
    let air = sim::vessel::air_at(w, &snap, anchor, r, v).unwrap();
    0.5 * air.rho * air.wind.length_squared() * vessel.chute.cd_area(&vessel.craft.chute)
}

#[test]
fn a_full_craft_tears_its_mains_and_crashes_but_lands_in_debug_mode() {
    let w = world();
    let controls = Controls { chute: true, sas: true, ..Default::default() };
    // At its full ~13 t the drogues hold, but the mains, sized for 5 t,
    // break as they open towards full (D079); the craft hits at its
    // drogue-less hull speed.
    let mut vessel = above_the_cape(&w, 8_000.0, 0.0, None);
    let mut debug = vessel.clone();
    let t = vessel.time;
    let mut clock = t;
    let mut main_failed = false;
    for _ in 0..20_000 {
        clock = clock.add_seconds(0.1);
        vessel.advance(&w, clock, &controls, usize::MAX);
        main_failed |= vessel.chute.main == CanopyState::Failed;
        assert_ne!(vessel.chute.drogue, CanopyState::Failed);
        if !matches!(vessel.phase, Phase::Powered { .. }) || wrecked(&vessel) {
            break;
        }
    }
    assert!(main_failed);
    assert!(wrecked(&vessel), "expected a crash, got {:?}", vessel.phase);
    let speed = match (&vessel.phase, vessel.breakup()) {
        (Phase::Crashed { cause: Destruction::Impact { speed, .. }, .. }, _) => *speed,
        (_, Some(b)) => (b.destroyed.iter())
            .find_map(|(_, d)| if let Destruction::Impact { speed, .. } = d { Some(*speed) } else { None })
            .expect("an impact"),
        other => panic!("expected a crash, got {other:?}"),
    };
    assert!(speed > 30.0, "{speed} m/s");
    // Debug mode: unbreakable canopies and infinite impact tolerance; it
    // reaches the ground at its terminal speed under the full main,
    // √(2mg / ρ·CdA) ≈ 14 m/s.
    debug.set_debug(&w, true);
    let terminal =
        (2.0 * debug.mass() * 9.80 / (1.225 * (debug.craft.cd_area + debug.craft.chute.main.cd_area))).sqrt();
    let mut touchdown = 0.0;
    for _ in 0..20_000 {
        debug.advance(&w, debug.time.add_seconds(0.1), &controls, usize::MAX);
        if height(&w, &debug) < 20.0 || !matches!(debug.phase, Phase::Powered { .. }) {
            break;
        }
        touchdown = ground_speed(&w, &debug);
    }
    assert!((touchdown / terminal - 1.0).abs() < 0.05, "{touchdown} vs {terminal} m/s");
    debug.advance(&w, t.add_seconds(3_600.0), &controls, usize::MAX);
    assert!(matches!(debug.phase, Phase::Landed { .. }), "{:?}", debug.phase);
}

/// The capsule's descent on its own parachutes (D146: its `parachute.canopy`
/// components flown by the descent model): from 7.3 km at 110 m/s the
/// drogues open under their design q, then the reefed mains at their
/// height, each peak load under the cluster's breaking load, and it lands
/// at about the terminal speed √(2mg/ρ·CdA) of its full mains.
#[test]
fn the_capsule_descends_under_its_drogues_then_reefed_mains() {
    let w = world();
    let mut vessel = capsule_above_the_cape(&w, 7_300.0, 110.0);
    let controls = Controls { chute: true, sas: true, ..Default::default() };
    let weight = vessel.mass() * 9.80;
    let c = vessel.craft.chute.clone();
    let (d, m) = (c.drogue.clone().expect("drogues"), c.main.clone());
    let terminal = (2.0 * vessel.mass() * 9.80 / (1.225 * (vessel.craft.cd_area + m.cd_area))).sqrt();
    let (mut drogue_peak, mut main_peak, mut drogue_q, mut main_q, mut last) = (0.0f64, 0.0f64, None, None, 0.0);
    for _ in 0..200_000 {
        vessel.advance(&w, vessel.time.add_seconds(0.02), &controls, usize::MAX);
        if !matches!(vessel.phase, Phase::Powered { .. }) {
            break;
        }
        if last == 0.0 && height(&w, &vessel) < 50.0 {
            last = ground_speed(&w, &vessel);
        }
        let load = chute_load(&w, &vessel);
        let q = || {
            let (anchor, r, v) = vessel.state(&w);
            let air = sim::vessel::air_at(&w, &w.snapshot(vessel.time), anchor, r, v).unwrap();
            0.5 * air.rho * air.wind.length_squared()
        };
        match (vessel.chute.drogue, vessel.chute.main) {
            (CanopyState::Open { age, .. }, _) => {
                drogue_peak = drogue_peak.max(load);
                if age < 0.03 {
                    drogue_q = Some(q());
                }
            }
            (_, CanopyState::Open { age, .. }) => {
                main_peak = main_peak.max(load);
                if age < 0.03 {
                    main_q = Some(q());
                }
            }
            _ => {}
        }
    }
    println!(
        "capsule {:.0} kg: drogues (CdA {:.1} m², break {:.0} kN) at q {:.0} Pa, peak {:.1} kN ({:.2} g); \
         mains (CdA {:.0} m², break {:.0} kN) at q {:.0} Pa, peak {:.1} kN ({:.2} g); \
         {last:.2} m/s at 50 m for {terminal:.2} m/s; {:?}",
        vessel.mass(),
        d.cd_area,
        d.max_load / 1e3,
        drogue_q.unwrap_or(f64::NAN),
        drogue_peak / 1e3,
        drogue_peak / weight,
        m.cd_area,
        m.max_load / 1e3,
        main_q.unwrap_or(f64::NAN),
        main_peak / 1e3,
        main_peak / weight,
        vessel.phase
    );
    assert!(matches!(vessel.phase, Phase::Landed { .. }), "{:?}", vessel.phase);
    assert!(drogue_q.unwrap() < d.deploy_max_q && main_q.unwrap() < m.deploy_max_q);
    assert!(main_q.unwrap() < drogue_q.unwrap(), "the drogues decelerated it");
    assert!(drogue_peak > 0.8 * weight && drogue_peak < d.max_load, "{drogue_peak}");
    assert!(main_peak > weight && main_peak < m.max_load, "{main_peak}");
    assert!((last / terminal - 1.0).abs() < 0.1, "{last} against {terminal} m/s");
}

/// Overload is physical at the drogues (D079): the capsule's, fired far
/// above their design q, tear. Its mains then open at their height and hold:
/// the 170 kg fixture's blunt hull alone slows it to about 50 m/s there
/// (q ≈ 1.1 kPa, under their 1.5 kPa design), and it lands intact. (Mains
/// torn behind a torn drogue need a craft heavy for its mains: the old small
/// rocket's `a_full_craft_tears_its_mains…` until a capsule fixture of a
/// real capsule's mass exists; called early by a second press here they
/// hold too, as it sheds its speed while they fill.)
#[test]
fn a_drogue_fired_far_above_its_design_q_tears() {
    let w = world();
    // 350 m/s at 10 km (q ≈ 25 kPa, three times the drogues' 8 kPa).
    let mut vessel = capsule_above_the_cape(&w, 10_000.0, 350.0);
    let controls = Controls { chute: true, sas: true, ..Default::default() };
    vessel.advance(&w, vessel.time.add_seconds(1.0), &controls, usize::MAX);
    assert_eq!(vessel.chute.drogue, CanopyState::Failed);
    let mut opened = None;
    while matches!(vessel.phase, Phase::Powered { .. }) {
        vessel.advance(&w, vessel.time.add_seconds(0.5), &controls, usize::MAX);
        if opened.is_none() && matches!(vessel.chute.main, CanopyState::Open { .. }) {
            opened = Some((height(&w, &vessel), ground_speed(&w, &vessel)));
        }
        assert_ne!(vessel.chute.main, CanopyState::Failed);
    }
    let (h, v) = opened.expect("the mains opened");
    println!("mains at {h:.0} m and {v:.1} m/s; {:?}", vessel.phase);
    assert!(h < 3_000.0 && v < 60.0, "{h} m, {v} m/s");
    assert!(matches!(vessel.phase, Phase::Landed { .. }) && !wrecked(&vessel), "{:?}", vessel.phase);
}

/// The capsule from 3 km on its own parachutes lands intact (its three
/// 15 m mains on the 170 kg fixture: 2.5 m/s at sea level, under the
/// impact limit's 8 m/s).
#[test]
fn a_light_craft_lands_intact_under_its_parachute() {
    let w = world();
    let controls = Controls { chute: true, sas: true, ..Default::default() };
    let mut vessel = capsule_above_the_cape(&w, 3_000.0, 0.0);
    let terminal =
        (2.0 * vessel.mass() * 9.80 / (1.225 * (vessel.craft.cd_area + vessel.craft.chute.main.cd_area))).sqrt();
    println!("the capsule's terminal speed under its mains: {terminal:.2} m/s");
    assert!(terminal > 2.0 && terminal < 8.0, "{terminal} m/s");
    vessel.advance(&w, vessel.time.add_seconds(1_800.0), &controls, usize::MAX);
    assert!(matches!(vessel.phase, Phase::Landed { .. }), "{:?}", vessel.phase);
}

/// The ship computer's deploy (`ship_os::chutes`, D126): with no altitude
/// reading (its GPS receiver switched off) the main does not open by
/// height and the pilot's second press opens it; switched to arm by
/// itself, the chutes arm below their drogue height as the craft descends.
#[test]
fn without_an_altitude_the_main_waits_for_a_press_and_auto_arms_below_its_height() {
    use sim::craft::command::ShipCommand;
    let w = world();
    let main_height = sim::craft::small::rocket().spec.chute.main_height;
    let mut blind = above_the_cape(&w, 4_000.0, 60.0, Some(5_000.0));
    blind.command(&w, &ShipCommand::Power("gps".into(), false)).unwrap();
    let controls = Controls { chute: true, sas: true, ..Default::default() };
    while height(&w, &blind) > main_height - 1_000.0 {
        blind.advance(&w, blind.time.add_seconds(0.02), &controls, usize::MAX);
        assert!(matches!(blind.phase, Phase::Powered { .. }));
    }
    assert!(matches!(blind.chute.drogue, CanopyState::Open { .. }), "{:?}", blind.chute);
    assert_eq!(blind.chute.main, CanopyState::Stowed, "no altitude: the main waits");
    blind.command(&w, &ShipCommand::ArmChutes).unwrap();
    blind.advance(&w, blind.time.add_seconds(0.02), &controls, usize::MAX);
    assert!(matches!(blind.chute.main, CanopyState::Open { .. }), "the press opens it: {:?}", blind.chute);

    let mut auto = above_the_cape(&w, 7_000.0, 110.0, Some(5_000.0));
    auto.craft.chute.drogue_height = Some(5_000.0);
    auto.set_chute_switch(sim::systems::ship_os::Switch::Auto);
    let hands_off = Controls { sas: true, ..Default::default() };
    while !auto.chute.armed {
        let h = height(&w, &auto);
        assert!(h > 4_990.0, "armed late: {h} m");
        auto.advance(&w, auto.time.add_seconds(0.02), &hands_off, usize::MAX);
    }
    assert!(height(&w, &auto) <= 5_000.0);
}

#[test]
fn falling_without_parachute_crashes() {
    let w = world();
    let (earth, _) = earth(&w);
    let e = sim::body::earth();
    let t = t0();
    let deg = std::f64::consts::PI / 180.0;
    let fixed = e.surface_point(0.0, 10.0 * deg, 3_000.0);
    let r = e.rotation.to_inertial(fixed, t).raw();
    let v = e.rotation.omega(t).raw().cross(r);
    let mut vessel = Vessel::coasting(&w, VesselId(1), t, earth, r, v, &launcher());
    vessel.advance(&w, t.add_seconds(600.0), &Controls::default(), usize::MAX);
    assert!(wrecked(&vessel), "{:?}", vessel.phase);
}

/// Cross-platform determinism of vessel coasts: CI runs this on macOS
/// (ARM64) and Windows (x86-64). If it changes intentionally, update the hash.
#[test]
fn coast_segment_matches_golden_hash() {
    let w = world();
    let (earth, mu) = earth(&w);
    let (r, v) = leo(mu);
    let mut seg = Segment::new(
        &w,
        t0(),
        CoastStart {
            anchor: earth,
            r,
            v,
            drag: None,
            contact_height: 0.0,
            horizon: 1e9,
            fixed_anchor: false,
            proper_time: 0.0,
        },
    );
    seg.extend(&w, 2000);
    let mut bytes = Vec::new();
    for s in &seg.samples {
        bytes.extend_from_slice(&s.anchor.0.to_le_bytes());
        for x in [s.s.t, s.s.r.x, s.s.r.y, s.s.r.z, s.s.v.x, s.s.v.y, s.s.v.z] {
            bytes.extend_from_slice(&x.to_bits().to_le_bytes());
        }
    }
    let hash = sim::ephem::fnv1a64(&bytes);
    println!("coast golden hash: {hash:#018x}");
    assert_eq!(hash, COAST_GOLDEN, "coast output changed (or differs on this platform)");
}

/// The coasts' tolerance tightened ×0.01 on 2026-12-08 (VERIFY-2, T1): was
/// 0xb9c40c9ce55ddc57.
const COAST_GOLDEN: u64 = 0x1038856f702600df;

/// A powered vessel trails the clock by up to a tick; shown at the clock
/// (`state_at`), it lands within millimetres of where the next tick puts it,
/// so the ground no longer jumps by v·dt each frame while thrusting.
#[test]
fn powered_vessel_shown_at_the_clock_is_continuous() {
    let w = world();
    let mut ship = Vessel::landed_at(&w, VesselId(1), "Earth", 28.5, -80.6, t0(), &sim::craft::small::rocket());
    let full = Controls { throttle: 1.0, sas: true, ..Controls::default() };
    assert_eq!(ship.next_stage(&w).unwrap().0, "Ignition");
    let mut clock = t0();
    // 20 s of climb, advanced by uneven frames as the game does.
    for k in 0..1500 {
        clock = clock.add_seconds(if k % 3 == 0 { 0.007 } else { 0.0163 });
        ship.advance(&w, clock, &full, usize::MAX);
    }
    assert!(matches!(ship.phase, Phase::Powered { .. }));
    assert_eq!(ship.state_at(&w, ship.time), ship.state(&w));
    let mut worst = 0.0f64;
    let mut speed = 0.0f64;
    for _ in 0..200 {
        let next = ship.time.add_seconds(sim::vessel::TICK);
        let (anchor, shown, _) = ship.state_at(&w, next);
        ship.advance(&w, next, &full, usize::MAX);
        let (a2, actual, v) = ship.state(&w);
        assert_eq!((anchor, ship.time), (a2, next));
        worst = worst.max((shown - actual).length());
        speed = v.length();
    }
    // Showing the tick state instead would be off by v·TICK (metres).
    assert!(speed * sim::vessel::TICK > 1.0, "speed {speed}");
    assert!(worst < 1e-3, "worst gap {worst} m");
}

/// Landed vessels are shown at the clock too (the body turns under them).
#[test]
fn landed_vessel_state_at_follows_the_rotation() {
    let w = world();
    let ship = Vessel::landed_at(&w, VesselId(1), "Earth", 0.0, 0.0, t0(), &launcher());
    let (_, r0, v0) = ship.state(&w);
    let (_, r1, _) = ship.state_at(&w, t0().add_seconds(0.01));
    assert!(((r1 - r0) - v0 * 0.01).length() < 1e-4);
}
