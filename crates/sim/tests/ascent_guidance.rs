//! Generic ascent guidance (D145, `sim::systems::ascent`) on a craft that
//! flies today with thrust: the Falcon 9 Crew of catalog parts, from
//! LC-39A, its launch the sequence's two presses (ignition, the release at
//! full thrust) and everything after it the program's: the pitch-over, the
//! gravity turn to the booster's burnout, the staging presses, and the
//! second stage's closed-loop steering to the target orbit. Nothing in the
//! program names the vehicle; its settings are the target and the
//! pitch-over.

use glam::DVec3;
use sim::craft::{craft_of, CraftId};
use sim::ephem::Ephemeris;
use sim::kepler::Elements;
use sim::sol;
use sim::systems::ascent::{Phase, Settings, Target};
use sim::systems::OrderKind;
use sim::time::Epoch;
use sim::vessel::{Controls, Vessel, VesselId, VesselIds};
use sim::world::World;
use std::sync::Arc;

fn world() -> World {
    let path = format!("{}/../../{}", env!("CARGO_MANIFEST_DIR"), sol::EPHEMERIS_PATH);
    World::sol(Arc::new(Ephemeris::from_bytes(&std::fs::read(path).unwrap()).unwrap()))
}

fn t0() -> Epoch {
    sol::sol_epoch().add_seconds(2.0 * 86_400.0)
}

/// Flies `v` to `until` applying its breakups as the game does; returns the
/// pieces that left it.
fn fly(w: &World, v: &mut Vessel, until: Epoch, controls: &Controls, ids: &mut VesselIds) -> Vec<Vessel> {
    let mut pieces = Vec::new();
    loop {
        v.advance(w, until, controls, usize::MAX);
        match v.plan_breakup() {
            Some(plan) => pieces.extend(v.split(w, &plan, &plan.crafts(), ids)),
            None => return pieces,
        }
    }
}

/// What a flight under the program ends with.
#[derive(Debug, PartialEq)]
struct Flown {
    phase: Phase,
    /// Seconds from the ignition press.
    t: f64,
    r: DVec3,
    v: DVec3,
    events: Vec<String>,
    pieces: usize,
}

/// The Falcon 9 Crew flown by the program with `settings` in frames of
/// `frame` seconds to 560 s after the ignition press (the cutoff is near
/// 520 s): its state relative to the Earth then.
fn launch(w: &World, settings: Settings, frame: f64) -> Flown {
    let craft = craft_of(&CraftId("falcon9-crew".into()));
    let mut v = Vessel::landed_at(w, VesselId(1), "Earth", 28.6084, -80.6043, t0(), &craft);
    let mut ids = VesselIds::default();
    ids.allocate();
    let pilot = Controls { throttle: 1.0, sas: true, ..Default::default() };
    v.start_ascent(w, settings, &pilot).unwrap();
    let go = t0().add_seconds(1.0);
    for _ in 0..2 {
        v.order_at(go, OrderKind::Stage).unwrap();
    }
    let (mut pieces, end) = (0, go.add_seconds(560.0));
    let mut t = t0();
    while t < end {
        t = t.add_seconds(frame);
        t = if t > end { end } else { t };
        pieces += fly(w, &mut v, t, &pilot, &mut ids).len();
    }
    let earth = w.find("Earth").unwrap();
    let (anchor, r, vel) = v.state(w);
    let k = w.eph.relative(anchor, earth.node, v.time);
    let events = v.ship_events().iter().map(|e| format!("{:.2}: {}", e.at.seconds_since(go), e.text)).collect();
    Flown { phase: v.ascent().unwrap().phase, t: v.time.seconds_since(go), r: r + k.r, v: vel + k.v, events, pieces }
}

/// To a 200 × 300 km orbit at 51.6° (the station's plane, north-east from
/// the Cape) with the default pitch-over (2° at 10 s): the program flies
/// the whole ascent and cuts the second stage off within 2 km of the
/// perigee and apogee and 0.05° of the inclination (measured 2026-12-07:
/// 198.76 × 300.77 km at 51.593°, cutoff at 519.2 s), with the booster
/// gone; the same bits in 10 s frames and in 7 s frames.
#[test]
fn generic_guidance_flies_the_falcon_9_to_its_target_orbit() {
    let w = world();
    let deg = std::f64::consts::PI / 180.0;
    let target = Target { perigee: 200e3, apogee: 300e3, inclination: 51.6 * deg };
    let f = launch(&w, Settings::new(target), 10.0);
    println!("{:#?}", f.events);
    let earth = w.find("Earth").unwrap();
    let re = earth.physical.as_ref().unwrap().radius_eq;
    let pole = earth.physical.as_ref().unwrap().rotation.pole(t0());
    let e = Elements::from_state(f.r, f.v, earth.gm);
    let (hp, ha) = (e.a * (1.0 - e.e) - re, e.a * (1.0 + e.e) - re);
    let inc = sim::math::acos(f.r.cross(f.v).normalize().dot(pole)) / deg;
    println!(
        "{:?} at {:.1} s: {:.2} × {:.2} km at {inc:.3}°, {} pieces left",
        f.phase,
        f.t,
        hp / 1e3,
        ha / 1e3,
        f.pieces
    );
    assert_eq!(f.phase, Phase::Done, "{:#?}", f.events);
    assert!((hp - target.perigee).abs() < 2e3 && (ha - target.apogee).abs() < 2e3, "{hp} × {ha}");
    assert!((inc - 51.6).abs() < 0.05, "{inc}°");
    assert!(f.pieces >= 1, "the booster left");
    assert_eq!(launch(&w, Settings::new(target), 7.0), f, "the same bits in other frames");
}
