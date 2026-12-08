use super::*;

#[test]
fn rails_floor_blocks_low_orbits_on_earth_and_low_passes_over_the_moon() {
    let sim = SimState::new();
    let w = &sim.world;
    let t = sim.clock;
    let earth = w.find("Earth").unwrap().node;
    let moon = w.find("Moon").unwrap().node;
    let re = w.find("Earth").unwrap().physical.as_ref().unwrap().radius_eq;
    let rm = w.find("Moon").unwrap().physical.as_ref().unwrap().radius_eq;
    // (anchor, distance from its centre along x, blocked by)
    let cases = [
        (earth, re + 120_000.0, Some(earth)),
        (earth, re + 200_000.0, None),
        (moon, rm + 10_000.0, Some(moon)),
        (moon, rm + 15_000.0, None),
    ];
    for (anchor, d, expected) in cases {
        let got = below_rails_floor(w, t, anchor, DVec3::X * d).map(|b| b.0);
        assert_eq!(got, expected, "{d}");
    }
}

#[test]
fn throttle_keys_ramp_and_clamp() {
    // (start, up, down, fine, dt, expected)
    let cases = [
        (0.0, true, false, false, 0.5, 0.3),
        (0.0, true, false, true, 1.0, 0.05),
        (0.5, false, true, false, 0.5, 0.2),
        (0.5, true, true, false, 1.0, 0.5),
        (0.95, true, false, false, 1.0, 1.0),
        (0.02, false, true, true, 1.0, 0.0),
    ];
    for (t, up, down, fine, dt, want) in cases {
        let got = throttle_after(t, up, down, fine, dt);
        assert!((got - want).abs() < 1e-12, "{t} {up} {down} {fine} {dt}: {got}");
    }
}

#[test]
fn lookahead_takes_turns_and_skips_the_active_vessel() {
    assert_eq!(lookahead_turn(0, 1, 0), None);
    assert_eq!(lookahead_turn(0, 3, 0), Some(1));
    assert_eq!(lookahead_turn(2, 3, 0), Some(2));
    assert_eq!(lookahead_turn(3, 3, 0), Some(1), "wraps past the active vessel");
    assert_eq!(lookahead_turn(5, 3, 2), Some(0));
}

/// D081: rails warp is refused while any craft is live, with the
/// reason; craft in limbo (perturbed coasts: thin-air drag, light, a
/// low-thrust burn under way) never refuse it.
#[test]
fn only_live_craft_refuse_rails_warp_and_limbo_craft_do_not() {
    let mut sim = SimState::new();
    let w = sim.world.clone();
    let earth = w.find("Earth").unwrap();
    let re = earth.physical.as_ref().unwrap().radius_eq;
    let circular = |h: f64| {
        let r = re + h;
        (DVec3::new(r, 0.0, 0.0), DVec3::new(0.0, (earth.gm / r).sqrt(), 0.0))
    };
    let craft = |sim: &mut SimState, h: f64| {
        let (r, v) = circular(h);
        let id = sim.vessel_ids.allocate();
        Vessel::coasting(&w, id, sim.clock, earth.node, r, v, sim::craft::small::rocket_ref())
    };
    // On the pad, nothing else flying: allowed.
    assert_eq!(sim.rails_block(), None);
    // Limbo: drag decay at 300 km. (A low-thrust burn on rails went with
    // the made-up craft's open-loop law, D121; it returns with D029.)
    let decaying = craft(&mut sim, 300_000.0);
    sim.fleet.push(decaying);
    assert_eq!(sim.rails_block(), None, "limbo craft do not refuse rails warp");
    // A craft in the air (live below the boundary, 100 km): refused, named.
    let entering = craft(&mut sim, 100_000.0);
    let id = entering.id();
    assert!(matches!(entering.phase, Phase::Powered { .. }));
    sim.fleet.push(entering);
    assert_eq!(sim.rails_block(), Some(RailsBlock::OtherLive(id)));
    // The active vessel's own reasons come first: its engines lit.
    sim.fleet[0].next_stage(&w).expect("the ignition");
    assert_eq!(sim.rails_block(), Some(RailsBlock::Thrust));
    sim.active = sim.fleet.len() - 1;
    assert_eq!(sim.rails_block(), Some(RailsBlock::Live));
}

/// D082: a craft held live in the bubble of a live controllable craft
/// names it as the reason rails warp is refused.
#[test]
fn a_craft_held_in_a_bubble_names_its_leader() {
    let mut sim = SimState::new();
    let w = sim.world.clone();
    let earth = w.find("Earth").unwrap();
    let r = earth.physical.as_ref().unwrap().radius_eq + 400_000.0;
    let (pos, vel) = (DVec3::new(r, 0.0, 0.0), DVec3::new(0.0, (earth.gm / r).sqrt(), 0.0));
    let craft = |sim: &mut SimState, along: f64| {
        let id = sim.vessel_ids.allocate();
        Vessel::coasting(&w, id, sim.clock, earth.node, pos + DVec3::Y * along, vel, sim::craft::small::rocket_ref())
    };
    let (ship, mut other) = (craft(&mut sim, 0.0), craft(&mut sim, 2_000.0));
    other.next_stage(&w).expect("the ignition");
    let other_id = other.id();
    sim.fleet = vec![ship, other];
    sim.active = 0;
    assert_eq!(sim.rails_block(), None, "both coasting");
    // The other craft burns (at its engines' least throttle): a bubble
    // forms around it and holds the active one live.
    let burn = |i: usize| Controls { sas: true, throttle: if i == 1 { 0.4 } else { 0.0 }, ..Default::default() };
    sim::vessel::bubble::advance(&w, &mut sim.fleet, &burn, sim.clock.add_seconds(0.1));
    assert!(sim.fleet[0].in_bubble() && matches!(sim.fleet[0].phase, Phase::Powered { .. }));
    assert_eq!(sim.rails_block(), Some(RailsBlock::Near(other_id)));
}

#[test]
fn the_startup_craft_is_the_wanted_one_else_the_first_available() {
    let both = ["falcon9-crew", "other"];
    // (wanted, available, expected)
    let cases: [(Option<&str>, &[&str], &str); 5] = [
        (None, &both, "falcon9-crew"),
        (Some("other"), &both, "other"),
        (Some("no-such-craft"), &both, "falcon9-crew"),
        (Some("other"), &[], FALLBACK_CRAFT),
        (None, &[], FALLBACK_CRAFT),
    ];
    for (wanted, available, want) in cases {
        assert_eq!(startup_craft(wanted, available), want, "{wanted:?} {available:?}");
    }
    assert_eq!(craft_choices(|id| id == "falcon9-crew"), [CRAFT_CHOICES[1]]);
    assert_eq!(craft_choices(|_| true).len(), CRAFT_CHOICES.len());
    // The game starts with the launcher built from the catalogue (D147).
    assert_eq!(CRAFT_CHOICES[0].0, LAUNCHER);
    assert!(craft_exists(LAUNCHER) && craft_exists("model-small-launcher") && craft_exists("falcon9-crew"));
    assert!(!craft_exists("no-such-craft") && !craft_exists("model-no-such-craft") && !craft_exists("model-"));
    assert!(sim::craft::registry::definition(&sim::craft::CraftId(LAUNCHER.into())).is_ok(), "the launcher builds");
    assert!(craft_exists(FALCON_1), "Falcon 1 is a choice");
    // The launch sites: the default pad, and Falcon 1's island.
    assert_eq!(site("kennedy"), Some((PAD_LAT, PAD_LON)));
    assert_eq!(site("omelek"), Some((9.048, 167.743)));
    assert_eq!(site("nowhere"), None);
}

/// A new flight puts a new vessel of the chosen craft on the pad, fuelled at
/// its loading; a reset puts back a new one of the active vessel's craft.
#[test]
fn a_new_flight_and_a_reset_bring_the_chosen_craft_to_the_pad() {
    let mut sim = SimState::new();
    let first = sim.ship().id();
    let rocket = crate::test_rocket::rocket();
    sim.new_flight(&rocket);
    assert_eq!(sim.ship().craft.id, rocket.id);
    assert!(sim.ship().id() != first && matches!(sim.ship().phase, Phase::Landed { .. }));
    let def = sim.ship().ship_def().unwrap();
    let tanks = &sim.ship().ship().unwrap().tanks;
    let loaded = def.tanks.iter().zip(tanks).all(|(d, s)| (s.liquid - d.capacity * d.load.fill).abs() < 1e-9);
    assert!(loaded, "every tank fuelled at its loading");
    assert_eq!(sim.ship().crew(), 1);
    let before = sim.ship().id();
    sim.reset();
    assert_eq!((sim.ship().craft.id.clone(), sim.fleet.len()), (rocket.id.clone(), 1));
    assert!(sim.ship().id() != before);
    // A craft that does not build gives the small rocket of parts.
    assert_eq!(craft_or_fallback("no-such-craft").id.0, FALLBACK_CRAFT);
}

/// Held on the pad with its engines lit (at their minimum with the throttle
/// closed) or the release armed, a craft is ticked in place every 20 ms:
/// rails warp is refused, for it and while another vessel is active.
#[test]
fn a_craft_held_live_on_the_pad_refuses_rails_warp() {
    let mut sim = SimState::with_craft(&craft_or_fallback("falcon9-crew"));
    let (a, f9) = (sim.active, sim.ship().id());
    assert!(sim.ship().clamped(), "the Falcon 9 starts on the pad's clamps");
    assert_eq!(sim.rails_block(), None, "on the pad, nothing lit: allowed");
    // Ignition with the throttle closed: the nine engines spool to their minimum.
    let s = &mut sim;
    s.fleet[a].next_stage(&s.world).expect("the ignition");
    assert_eq!(sim.controls().throttle, 0.0);
    assert!(held_live(sim.ship()));
    assert_eq!(sim.rails_block(), Some(RailsBlock::Held));
    sim.warp = WARP_LEVELS.len() - 1;
    assert_eq!(sim.effective_warp(), MAX_PHYSICS_WARP, "capped at physics warp");
    // Another vessel active (in orbit): the held one is named.
    let w = sim.world.clone();
    let earth = w.find("Earth").unwrap();
    let r = earth.physical.as_ref().unwrap().radius_eq + 400_000.0;
    let (pos, vel) = (DVec3::new(r, 0.0, 0.0), DVec3::new(0.0, (earth.gm / r).sqrt(), 0.0));
    let id = sim.vessel_ids.allocate();
    sim.fleet.push(Vessel::coasting(&w, id, sim.clock, earth.node, pos, vel, sim::craft::small::rocket_ref()));
    sim.active = sim.fleet.len() - 1;
    assert_eq!(sim.rails_block(), Some(RailsBlock::OtherHeld(f9)));
    // A craft of parts on the pad with nothing lit is not held live.
    let idle = SimState::with_craft(&craft_or_fallback("falcon9-crew"));
    assert!(idle.ship().clamped() && !held_live(idle.ship()));
}

/// D111: rails warp is refused once thrust is produced, not by where the
/// throttle sits (table): only with an engine lit (or settling) or the
/// pilot's RCS translation with RCS on.
#[test]
fn thrust_not_the_throttle_refuses_rails_warp() {
    use sim::systems::rcs::RcsMode;
    let small = SimState::new();
    let w = small.world.clone();
    let mut burning = small.ship().clone();
    burning.next_stage(&w).expect("the ignition");
    let f9 = SimState::with_craft(&craft_or_fallback("falcon9-crew"));
    let mut lit = f9.ship().clone();
    lit.next_stage(&w).expect("the ignition");
    let open = Controls { throttle: 1.0, ..Controls::default() };
    let rcs = RcsMode { on: true, ..RcsMode::default() };
    let translate = Controls { translate: DVec3::Z, ..Controls::default() };
    // (vessel, controls, produces thrust)
    let table = [
        (small.ship(), Controls::default(), false),
        (small.ship(), open, false),
        (&burning, open, true),
        (f9.ship(), open, false),
        (&lit, Controls::default(), true),
        (f9.ship(), translate, false),
        (f9.ship(), Controls { rcs, ..translate }, true),
    ];
    for (i, (v, c, want)) in table.into_iter().enumerate() {
        assert_eq!(produces_thrust(v, &c), want, "case {i}");
    }
    // The throttle open with nothing lit on the Falcon 9 on its pad: rails
    // warp is allowed.
    let mut f9 = f9;
    f9.controls_mut().throttle = 1.0;
    assert_eq!(f9.rails_block(), None);
}

/// The angle between vessel `v`'s nose and its velocity about Earth (deg).
fn off_prograde(sim: &SimState, v: &Vessel) -> f64 {
    let (_, _, vel) = v.state(&sim.world);
    (v.attitude.q * DVec3::Z).angle_between(vel).to_degrees()
}

/// Frames of `dt` (s) for `span` seconds through the game's step, every
/// uncrewed vessel `delay` s from its operator.
fn fly_frames(sim: &mut SimState, span: f64, dt: f64, delay: f64) {
    let from = sim.clock;
    for k in 0..(span / dt).round() as usize {
        sim.step(from.add_seconds(dt * (k + 1) as f64), |_| Some(delay), None);
    }
}

/// A script's settings (`SetControls`, D112) make an inactive uncrewed
/// vessel turn to prograde and burn while the active vessel coasts, through
/// `SimState::step`: they reach it after its own light delay (D034), and
/// 0.1 s and 0.5 s frames give the same motion bit for bit.
#[test]
fn a_script_flies_an_inactive_probe_through_the_step() {
    bevy::tasks::ComputeTaskPool::get_or_init(bevy::tasks::TaskPool::default);
    let mut sim = SimState::new();
    sim.spawn_test_ships(2);
    sim.active = 1;
    assert_eq!((sim.fleet[1].crew() > 0, sim.fleet[2].crew()), (true, 0), "active crewed, probe uncrewed");
    let fuel = sim.fleet[2].propellant();
    let probe = sim.fleet[2].controls_mut();
    crate::commands::apply_controls(probe, Some(0.4), None, Some(sim::vessel::HoldMode::Prograde));
    fly_frames(&mut sim, 0.2, 0.1, 0.3);
    assert!(sim.fleet[2].controls_in_flight() > 0, "the setting is still on its way");
    fly_frames(&mut sim, 0.8, 0.1, 0.3);
    assert_eq!(sim.fleet[2].controls_in_flight(), 0, "the setting has arrived");
    // Its engines lit (at the throttle that arrived: their least, 40 %).
    let w = sim.world.clone();
    sim.fleet[2].next_stage(&w).expect("the ignition");
    // The same from here in 0.1 s and 0.5 s frames.
    let mut chunked = SimState::new();
    (chunked.fleet, chunked.active, chunked.clock) = (sim.fleet.clone(), sim.active, sim.clock);
    fly_frames(&mut sim, 60.0, 0.1, 0.3);
    fly_frames(&mut chunked, 60.0, 0.5, 0.3);
    assert_eq!(sim.clock, chunked.clock);
    for i in 0..sim.fleet.len() {
        assert_eq!(sim.fleet[i].state(&sim.world), chunked.fleet[i].state(&sim.world), "vessel {i}");
        assert_eq!(sim.fleet[i].attitude, chunked.fleet[i].attitude, "vessel {i}");
    }
    assert!(sim.fleet[2].propellant() < fuel - 1_000.0, "the probe burns");
    assert!(matches!(sim.fleet[1].phase, Phase::Coasting { .. }), "the active vessel coasts");
    let off = off_prograde(&sim, &sim.fleet[2]);
    assert!(off < 2.0, "the probe holds prograde: {off:.2} deg off");
    assert_eq!(sim.fleet[2].controls().throttle, 0.4, "its own controls, kept");
    assert_eq!(sim.controls().throttle, 0.0, "the active vessel's untouched");
}

/// The predicted path is current only for the vessel and clock it was
/// computed at; with nothing to predict it always is (finding 55).
#[test]
fn a_prediction_is_current_for_its_own_vessel_and_clock() {
    let sim = SimState::new();
    let (t, me, other) = (sim.clock, sim.ship().id(), VesselId(99));
    let later = t.add_seconds(0.7);
    let pred = |from| Prediction { from, ..Default::default() };
    // (computed from, vessel, clock, needed) → current
    let cases = [
        (Some((me, t)), me, t, true, true),
        (Some((me, t)), me, later, true, false),
        (Some((me, t)), other, t, true, false),
        (None, me, t, true, false),
        (None, me, t, false, true),
        (Some((me, t)), me, later, false, true),
    ];
    for (from, id, clock, needed, want) in cases {
        assert_eq!(pred(from).current(id, clock, needed), want, "{from:?} {id:?} {needed}");
    }
}

/// A risk's warp stop through the game's step (D128): Crew Dragon alone in
/// orbit, its life support switched off with four aboard (crew at risk:
/// the life support out) after its first lattice check (+60 s, which only
/// records the risks a vessel starts with: `Watch::primed`). The warp drops
/// at the next check, the clock held at the stop's epoch, and the stop is
/// counted with its vessel and why, for a run to end on
/// (`agent::session::reached`'s `warp_stop`) whatever the notification's
/// order.
#[test]
fn a_warp_stop_drops_the_warp_holds_the_clock_and_is_counted() {
    use sim::craft::command::ShipCommand;
    use sim::systems::OrderKind;
    bevy::tasks::ComputeTaskPool::get_or_init(bevy::tasks::TaskPool::default);
    let mut sim = SimState::new();
    let dragon = sim::craft::craft_of(&sim::craft::CraftId("falcon9-crew#0-7".into()));
    let id = sim.spawn_in_orbit(&dragon, 1)[0];
    let i = sim.index_of(id).unwrap();
    let primed = sim.clock.add_seconds(90.0);
    sim.step(primed, |_| None, None);
    assert_eq!((sim.warp_stops_taken, sim.clock), (0, primed), "nothing at the first check");
    let off = OrderKind::Command(ShipCommand::Power("dragon.eclss".into(), false));
    sim.fleet[i].order_at(sim.clock.add_seconds(1.0), off).unwrap();
    let from = sim.clock;
    sim.warp = 7;
    for k in 1..=10 {
        sim.step(from.add_seconds(60.0 * f64::from(k)), |_| None, None);
        if sim.warp_stops_taken > 0 {
            break;
        }
    }
    let (who, stop) = sim.last_warp_stop.clone().expect("a warp stop");
    println!("warp stop at +{:.0} s: {}", stop.at.seconds_since(from), stop.why);
    assert_eq!((sim.warp_stops_taken, who, sim.warp), (1, id, 0));
    assert!(stop.why.contains("the life support is out"), "{}", stop.why);
    assert_eq!(sim.clock, stop.at, "the clock held at the stop");
    assert!(stop.at.seconds_since(from) <= 60.0, "the next lattice check");
    assert_eq!(sim.warp_stops.len(), 1, "for the toast");
}

/// D143 (warp-invariance.md D6): the pilot's rotation input drops a rails
/// warp to 1x before the frame is sized; physics warp and no input keep
/// their level.
#[test]
fn rotation_input_drops_rails_warp_to_1x() {
    let turn = DVec3::new(0.0, 0.3, 0.0);
    // (level, rotate, level flown)
    let cases = [
        (0, turn, 0),
        (MAX_PHYSICS_WARP, turn, MAX_PHYSICS_WARP),
        (MAX_PHYSICS_WARP + 1, turn, 0),
        (WARP_LEVELS.len() - 1, -DVec3::X, 0),
        (WARP_LEVELS.len() - 1, DVec3::ZERO, WARP_LEVELS.len() - 1),
        (MAX_PHYSICS_WARP + 1, DVec3::ZERO, MAX_PHYSICS_WARP + 1),
    ];
    for (level, rotate, want) in cases {
        assert_eq!(warp_after_rotation(level, rotate), want, "level {level}, rotate {rotate}");
    }
}
