//! The programs' rows: the planned burns by switch and step, the
//! parachutes by switch, state and altitude reading, an installed program,
//! the one rule for a switch and a press, and the Falcon 9's programs.

use super::*;
use sim::systems::ship_os::power_guard::PowerGuard;

fn t0() -> Epoch {
    Epoch::new(100_000_000, 0.0)
}

fn slot(switch: Switch, pressed: bool) -> Slot {
    Slot { switch, pressed }
}

fn burn(step: Step, wake_in: f64) -> Option<Burn> {
    Some(Burn { number: 1, step, wake_in })
}

/// By switch: AUTO waits and flies by itself, ON PRESS waits for a press
/// (and says so once pressed), OFF does not fly it; flying, its step.
#[test]
fn the_planned_burns_by_switch_and_step() {
    // (switch, pressed, burn, now, tone, press offered)
    #[rustfmt::skip]
    let table = [
        (Switch::Auto, false, None, "no burn planned", Tone::Dim, false),
        (Switch::Auto, false, burn(Step::Wait, 90.0), "burn 1 wakes in 1m 30s", Tone::Normal, false),
        (Switch::Press, false, burn(Step::Wait, 90.0), "burn 1 wakes in 1m 30s: waits for a press", Tone::Warn, true),
        (Switch::Press, false, burn(Step::Wait, -12.0), "burn 1 was due 12s ago: waits for a press", Tone::Warn, true),
        (Switch::Press, true, burn(Step::Wait, 90.0), "pressed: flies burn 1 when it wakes (wakes in 1m 30s)", Tone::Good, false),
        (Switch::Off, false, burn(Step::Wait, 90.0), "off: burn 1 is not flown (wakes in 1m 30s); fly it by hand", Tone::Dim, false),
        (Switch::Auto, false, burn(Step::Settle, -3.0), "burn 1: settling the propellant", Tone::Good, false),
        (Switch::Press, false, burn(Step::Burn, -9.0), "burn 1: burning", Tone::Good, false),
        (Switch::Press, false, burn(Step::Done, -99.0), "burn 1: on target", Tone::Good, false),
        (Switch::Auto, false, burn(Step::Short, -99.0), "burn 1: ended short", Tone::Warn, false),
    ];
    for (switch, pressed, b, now, tone, offered) in table {
        let r = maneuver(slot(switch, pressed), b);
        assert_eq!((r.name.as_str(), r.switch), ("maneuver", switch));
        assert_eq!((r.now.as_str(), r.tone), (now, tone), "{switch:?} {pressed} {b:?}");
        assert_eq!(r.press.is_ok(), offered, "{switch:?} {pressed} {b:?}: {:?}", r.press);
    }
    assert_eq!(maneuver(slot(Switch::Press, false), burn(Step::Wait, 9.0)).press, Ok("fly burn 1".into()));
    // Ended: nothing waits for a press (it said "it is flying a burn").
    assert_eq!(maneuver(slot(Switch::Press, false), burn(Step::Done, -9.0)).press, Err("no burn waiting".into()));
}

/// Crew Dragon's parachutes (drogues armed below 5.5 km, mains at 1.8 km).
fn dragon() -> ChuteSpec {
    crate::state::craft_or_fallback("falcon9-crew").spec.chute.clone()
}

fn chutes(switch: Switch, armed: bool, main: CanopyState, called: bool, blind: bool) -> Chutes {
    let state = ChuteState { armed, main, ..ChuteState::default() };
    Chutes {
        spec: dragon(),
        deploy: chutes::Chutes { switch, main_called: called, ..Default::default() },
        state,
        blind,
    }
}

/// Stowed by switch (AUTO blind cannot arm by itself), armed by what opens
/// the mains (their height, a second press switched off or blind, a press
/// already called), open; a press arms, then calls the main, then has
/// nothing left.
#[test]
fn the_parachutes_by_switch_state_and_altitude() {
    let spec = dragon();
    let (main, arm) = (
        distance(spec.main_height),
        distance(chutes::arm_height(&spec, &Default::default()).expect("Dragon's drogues")),
    );
    let (stowed, open) = (CanopyState::Stowed, CanopyState::Open { age: 30.0, diameter: 10.0 });
    let (arm_it, call) = (Some("arm the drogues"), Some("open the mains once the drogues let them"));
    // (switch, armed, main, called, blind, now, tone, press)
    #[rustfmt::skip]
    let table = [
        (Switch::Auto, false, stowed, false, false, format!("stowed: arms by itself below {arm} while descending"), Tone::Normal, arm_it),
        (Switch::Auto, false, stowed, false, true, "stowed: no altitude reading, so it cannot arm by itself: press to arm".into(), Tone::Warn, arm_it),
        (Switch::Press, false, stowed, false, false, "stowed: arms on a press".into(), Tone::Normal, arm_it),
        (Switch::Off, false, stowed, false, false, "stowed: nothing opens by itself; each press opens the next canopy".into(), Tone::Dim, arm_it),
        (Switch::Press, true, stowed, false, false, format!("armed: the mains open below {main}"), Tone::Good, call),
        (Switch::Press, true, stowed, false, true, "armed: no altitude reading, so the mains open on a second press".into(), Tone::Warn, call),
        (Switch::Off, true, stowed, false, false, "armed: the mains open on a second press".into(), Tone::Warn, call),
        (Switch::Off, true, stowed, true, false, "armed: the mains open once the drogues let them".into(), Tone::Good, None),
        (Switch::Auto, true, open, false, false, "mains open".into(), Tone::Good, None),
        (Switch::Auto, true, CanopyState::Failed, false, false, "mains torn".into(), Tone::Alert, None),
    ];
    for (switch, armed, m, called, blind, now, tone, press) in table {
        let r = parachutes(&chutes(switch, armed, m, called, blind));
        assert_eq!((r.name.as_str(), r.switch), ("chutes", switch));
        assert_eq!((r.now.as_str(), r.tone), (now.as_str(), tone), "{switch:?} {armed} {m:?} {called} {blind}");
        assert_eq!(r.press.as_deref().ok(), press, "{switch:?} {armed} {m:?} {called}");
    }
    let r = parachutes(&chutes(Switch::Press, false, stowed, false, false));
    assert_eq!(
        r.does,
        format!(
            "AUTO arms the drogues below {arm} while descending; the mains open below {main} by the altitude reading, \
             or on a second press"
        )
    );
}

/// A load manager every minute: its loads and lines, the next run, a
/// press only ON PRESS, nothing without a computer.
#[test]
fn an_installed_program_by_switch_and_computer() {
    let guard = PowerGuard { loads: vec!["s2.gps#1".into()], low: 0.2, high: 0.5, shed: false };
    let p = |switch, pressed, shed| Installed {
        name: "power".into(),
        slot: slot(switch, pressed),
        schedule: Schedule::Every { from: t0(), period: 60.0 },
        last: Some(t0().add_seconds(60.0)),
        program: Builtin::PowerGuard(PowerGuard { shed, ..guard.clone() }),
    };
    let now = t0().add_seconds(75.0);
    // (switch, pressed, shed, computing, now, tone, press offered)
    #[rustfmt::skip]
    let table = [
        (Switch::Auto, false, false, true, "loads on; next run in 45s", Tone::Normal, false),
        (Switch::Auto, false, true, true, "1 off until 50 %; next run in 45s", Tone::Warn, false),
        (Switch::Press, false, false, true, "loads on; waits for a press", Tone::Normal, true),
        (Switch::Press, true, false, true, "loads on; pressed: runs at its next epoch (next run in 45s)", Tone::Good, false),
        (Switch::Off, false, false, true, "loads on; off", Tone::Dim, false),
        (Switch::Auto, false, false, false, "loads on; no working flight computer: it misses its epochs", Tone::Alert, false),
    ];
    for (switch, pressed, shed, computing, want, tone, offered) in table {
        let r = installed(&p(switch, pressed, shed), now, computing, &[]);
        assert_eq!((r.name.as_str(), r.title.as_str()), ("power", "Load manager"));
        assert_eq!((r.now.as_str(), r.tone), (want, tone), "{switch:?} {pressed} {shed} {computing}");
        assert_eq!(r.press.is_ok(), offered, "{switch:?} {pressed}");
    }
    let r = installed(&p(Switch::Auto, false, false), now, true, &[]);
    assert_eq!(
        r.does,
        "switches s2.gps#1 off below 20 % of the charge it reads in the batteries, on again at 50 %, every 1m 00s"
    );
}

/// A switch for a program aboard becomes the command; an unknown one is
/// refused naming those aboard; a press only where the row offers one.
#[test]
fn one_rule_for_a_switch_and_a_press() {
    let v = VesselId(4);
    let rows = vec![
        maneuver(slot(Switch::Press, false), burn(Step::Wait, 30.0)),
        parachutes(&chutes(Switch::Press, true, CanopyState::Open { age: 1.0, diameter: 1.0 }, false, false)),
    ];
    assert_eq!(
        set_switch(&rows, v, "chutes", Switch::Auto),
        Ok(GameCommand::SetSwitch { vessel: v, program: "chutes".into(), switch: Switch::Auto })
    );
    assert_eq!(press(&rows, v, "maneuver"), Ok(GameCommand::Press { vessel: v, program: "maneuver".into() }));
    assert_eq!(press(&rows, v, "chutes"), Err("Parachutes: nothing to press (nothing left to open)".into()));
    assert_eq!(
        set_switch(&rows, v, "warp", Switch::Off),
        Err("no program `warp` aboard (it has maneuver, chutes)".into())
    );
    for (s, label, name) in SWITCHES {
        assert_eq!((super::label(s), super::name(s), by_name(name)), (label, name, Some(s)));
    }
    assert_eq!(by_name("on"), None);
}

/// The Falcon 9 on the pad: the planned burns by themselves with nothing
/// planned, the parachutes on a press (`ship_os`'s defaults), no installed
/// program.
#[test]
fn the_falcon_9s_programs() {
    let sim = crate::state::SimState::with_craft(&crate::state::craft_or_fallback("falcon9-crew"));
    let x = Inputs::of(sim.ship(), sim.clock).expect("a craft of parts");
    let rows = rows(&x);
    let names: Vec<(&str, Switch)> = rows.iter().map(|r| (r.name.as_str(), r.switch)).collect();
    assert_eq!(names, [("maneuver", Switch::Auto), ("chutes", Switch::Press), ("ascent", Switch::Press)]);
    assert_eq!(rows[0].now, "no burn planned");
    assert_eq!(rows[1].now, "stowed: arms on a press");
}

/// The config menus: Dragon's parachutes by their two heights (the craft's
/// until the pilot sets them), a chute without drogues by one, a load
/// manager by its loads, lines and period; the planned burns have none.
#[test]
fn each_programs_settings() {
    let row = |r: &Row| -> Vec<(&str, &str, String)> {
        r.settings.iter().map(|p| (p.key, p.label, p.value.text())).collect()
    };
    let dragon = chutes(Switch::Press, false, CanopyState::Stowed, false, false);
    assert_eq!(
        row(&parachutes(&dragon)),
        [(ARM_HEIGHT, "DROGUES ARM BELOW", distance(5_500.0)), (MAIN_HEIGHT, "MAINS OPEN BELOW", distance(1_800.0))]
    );
    let set = chutes::Chutes { arm_height: Some(7_000.0), main_height: Some(2_500.0), ..dragon.deploy };
    let r = parachutes(&Chutes { deploy: set, ..dragon.clone() });
    assert_eq!(row(&r)[0].2, distance(7_000.0), "the pilot's");
    assert!(r.does.contains(&distance(7_000.0)) && r.does.contains(&distance(2_500.0)), "{}", r.does);
    let lone = Chutes { spec: ChuteSpec { drogue: None, ..dragon.spec.clone() }, ..dragon.clone() };
    assert_eq!(row(&parachutes(&lone)), [(MAIN_HEIGHT, "OPEN BELOW", distance(1_800.0))]);
    let blind = Chutes { spec: ChuteSpec { drogue_height: None, ..dragon.spec.clone() }, ..dragon };
    assert_eq!(row(&parachutes(&blind))[0].2, "none set", "no arming height: it never arms by itself");

    let guard = PowerGuard { loads: vec!["a".into(), "b".into()], low: 0.25, high: 0.6, shed: false };
    let p = Installed {
        name: "power".into(),
        slot: Slot::auto(),
        schedule: Schedule::Every { from: t0(), period: 600.0 },
        last: None,
        program: Builtin::PowerGuard(guard),
    };
    let offered = ["a".to_string(), "b".into(), "c".into()];
    let r = installed(&p, t0(), true, &offered);
    assert_eq!(
        row(&r),
        [
            (LOADS, "LOADS", "a, b".to_string()),
            (OFF_BELOW, "OFF BELOW", "25 %".into()),
            (ON_AT, "ON AGAIN AT", "60 %".into()),
            (PERIOD, "EVERY", "600 s".into()),
        ]
    );
    assert_eq!(r.settings[0].value, Value::Loads { chosen: vec!["a".into(), "b".into()], offered: offered.to_vec() });
    let woken = Installed { schedule: Schedule::At(t0()), ..p };
    assert_eq!(installed(&woken, t0(), true, &offered).settings.len(), 3, "a wake epoch has no period");
    let burns = burn_settings(&Default::default());
    assert_eq!(
        burns.iter().map(|p| (p.key, p.label, p.value.text())).collect::<Vec<_>>(),
        [
            (ALIGN, "ALIGNED WITHIN", "2.01°".to_string()),
            (ALIGN_RATE, "TURNING UNDER", "0.52°/s".into()),
            (SETTLE, "SETTLES FOR", "20 s".into()),
            (SETTLE_WAIT, "IGNITES ANYWAY AFTER", "60 s".into()),
            (STEER_HOLD, "HOLDS ITS AIM FOR THE LAST", "2 s".into()),
        ]
    );
}

/// One edit of a setting: its key and value.
type Change = (String, Input);
/// A program, its changes, and the settings sent or the refusal.
type Case = (&'static str, Vec<Change>, Result<Vec<Setting>, &'static str>);

/// The config menu's one rule (the tab's and MCP's): a program's settings
/// by their keys, checked as the computer will check them, refused with
/// why; the Falcon 9 with a load manager installed.
#[test]
fn one_rule_for_the_settings() {
    let mut sim = crate::state::SimState::with_craft(&crate::state::craft_or_fallback("falcon9-crew"));
    let guard = PowerGuard { loads: vec!["dragon.docking".into()], low: 0.3, high: 0.8, shed: false };
    let clock = sim.clock;
    sim.fleet[sim.active].install(Installed {
        name: "power".into(),
        slot: Slot::auto(),
        schedule: Schedule::Every { from: clock, period: 60.0 },
        last: None,
        program: Builtin::PowerGuard(guard),
    });
    let x = Inputs::of(sim.ship(), sim.clock).expect("a craft of parts");
    assert!(x.switchable.iter().any(|l| l == "dragon.docking"));
    let n = Input::Number;
    let list = |l: &[&str]| Input::List(l.iter().map(|s| s.to_string()).collect());
    let c = |k: &str, v: Input| (k.to_string(), v);
    // (program, changes, the settings sent or the refusal)
    #[rustfmt::skip]
    let table: Vec<Case> = vec![
        ("chutes", vec![c(ARM_HEIGHT, n(6_000.0)), c(MAIN_HEIGHT, n(2_000.0))], Ok(vec![Setting::ArmHeight(6_000.0), Setting::MainHeight(2_000.0)])),
        ("chutes", vec![c(MAIN_HEIGHT, n(-5.0))], Err("Parachutes: a height above the ground is 0 m or more, not -5")),
        ("chutes", vec![c(OFF_BELOW, n(0.3))], Err("Parachutes has no setting `off_below` (it has arm_height_m, main_height_m)")),
        ("chutes", vec![c(MAIN_HEIGHT, list(&[]))], Err("`main_height_m` is a number")),
        ("chutes", vec![], Err("Parachutes: no setting given (it has arm_height_m, main_height_m)")),
        ("maneuver", vec![c(PERIOD, n(1.0))], Err("Planned burns has no setting `period_s` (it has align_deg, align_rate_deg_s, settle_s, settle_wait_s, steer_hold_s)")),
        ("maneuver", vec![c(ALIGN, n(3.0)), c(SETTLE, n(10.0))], Ok(vec![Setting::Align(3f64.to_radians()), Setting::SettleLead(10.0)])),
        ("maneuver", vec![c(ALIGN, n(0.0))], Err("Planned burns: an alignment is more than 0° and at most 90°, not 0 rad")),
        ("maneuver", vec![c(STEER_HOLD, n(-1.0))], Err("Planned burns: a time is 0 s or more, not -1")),
        ("power", vec![c(OFF_BELOW, n(0.5)), c(ON_AT, n(0.9))], Ok(vec![Setting::Low(0.5), Setting::High(0.9)])),
        ("power", vec![c(OFF_BELOW, n(0.9))], Err("Load manager: the on line (80 %) is below the off line (90 %): it would switch at every run")),
        ("power", vec![c(PERIOD, n(600.0))], Ok(vec![Setting::Period(600.0)])),
        ("power", vec![c(LOADS, list(&["dragon.docking", "dragon.docking"]))], Err("Load manager: dragon.docking is listed twice (at 1)")),
        ("power", vec![c(LOADS, n(1.0))], Err("`loads` is a list of component ids")),
        ("ascent", vec![c(PERIGEE, n(330e3)), c(APOGEE, n(685e3)), c(INCLINATION, n(9.0)), c(PITCH_ANGLE, n(3.5))], Ok(vec![Setting::Perigee(330e3), Setting::Apogee(685e3), Setting::Inclination(9f64.to_radians()), Setting::PitchAngle(3.5f64.to_radians())])),
        ("ascent", vec![c(APOGEE, n(100e3))], Err("Ascent guidance: a perigee of 0 m or more under the apogee, not 200000 × 100000 m")),
        ("ascent", vec![c(INSERTION, n(-2.0)), c(JETTISON, n(1_000.0))], Ok(vec![Setting::InsertionAngle((-2f64).to_radians()), Setting::JettisonHeating(1_000.0)])),
        ("ascent", vec![c(PERIOD, n(1.0))], Err("Ascent guidance has no setting `period_s` (it has perigee_m, apogee_m, inclination_deg, pitch_time_s, pitch_deg, stage_wait_s, insertion_deg, jettison_w_m2)")),
        ("warp", vec![c(PERIOD, n(1.0))], Err("no program `warp` aboard (it has maneuver, chutes, power, ascent)")),
    ];
    for (program, changes, want) in table {
        let got = settings_of(&x, program, &changes);
        assert_eq!(got, want.map(|s| (program.to_string(), s)).map_err(String::from), "{program} {changes:?}");
    }
    let bad = settings_of(&x, "power", &[c(LOADS, list(&["dragon.nowhere"]))]).unwrap_err();
    assert!(bad.starts_with("Load manager: dragon.nowhere is not a component that draws power"), "{bad}");
}

/// The craft's warp stops by its notifications, the program installed and
/// its computer, and the risks read; an installed warp-stop program's row.
#[test]
fn the_warp_stops_by_notify_program_and_computer() {
    let sim = crate::state::SimState::with_craft(&crate::state::craft_or_fallback("falcon9-crew"));
    let x0 = Inputs::of(sim.ship(), sim.clock).expect("a craft of parts");
    assert!(x0.notify && x0.risks.is_empty(), "on by default, nothing seen on the pad");
    let line = warp_stop::Line { crew: true, vessel: false, control: false, power: true };
    let program = |switch| warp_stop::Program { slot: Slot { switch, pressed: false }, line };
    let with = |notify, p: Option<warp_stop::Program>, computing, risks: &[&str]| {
        let mut x = x0.clone();
        x.notify = notify;
        x.software.warp_stop = p;
        x.computing = computing;
        x.risks = risks.iter().map(|s| s.to_string()).collect();
        warp_stops(&x)
    };
    let built_in = |w: &WarpStops| w.does.ends_with("the built-in line");
    // (notify, program, computing, the built-in line decides)
    let cases = [
        (true, None, true, true),
        (true, Some(program(Switch::Auto)), true, false),
        (true, Some(program(Switch::Off)), true, true),
        (true, Some(program(Switch::Auto)), false, true), // its computer lost: the fail-safe is the parts'
    ];
    for (notify, p, computing, decides) in cases {
        let w = with(notify, p, computing, &[]);
        assert_eq!(built_in(&w), decides, "{p:?} {computing}: {}", w.does);
        assert_eq!((w.now.as_str(), w.tone), ("no risk read now", Tone::Normal));
    }
    let w = with(true, Some(program(Switch::Auto)), true, &[]);
    assert!(w.does.contains("(the crew, an essential load shed)"), "{}", w.does);
    let off = with(false, None, true, &["crew at risk: cabin CO₂ over its limit"]);
    assert!(!off.on && off.does.starts_with("OFF: nothing on this craft stops time warp"), "{}", off.does);
    assert_eq!(off.now, "at risk now (seen: only a new risk stops warp): crew at risk: cabin CO₂ over its limit");
    assert_eq!(off.tone, Tone::Warn);
    assert_eq!(set_notify(VesselId(3), false), GameCommand::SetNotify { vessel: VesselId(3), on: false });

    // An installed program: its row, its switch by the one rule, no press.
    let mut x = x0;
    x.software.warp_stop = Some(program(Switch::Auto));
    let rows = rows(&x);
    let r = find(&rows, "warp_stop").expect("its row");
    assert_eq!(
        (r.title.as_str(), r.now.as_str(), r.tone),
        ("Warp-stop program", "deciding: stops on the crew, an essential load shed", Tone::Good)
    );
    assert!(r.press.is_err());
    let v = VesselId(1);
    assert_eq!(
        set_switch(&rows, v, "warp_stop", Switch::Off),
        Ok(GameCommand::SetSwitch { vessel: v, program: "warp_stop".into(), switch: Switch::Off })
    );
}

/// A setting's one shown form (the tab's field, the row's text, the
/// menus' rows): its unit and decimals, trailing zeros trimmed; the field
/// back to the key's unit (a share's percent to 0–1).
#[test]
fn a_settings_field_and_text() {
    // (value, text, the field's shown value, its input back)
    let cases = [
        (Value::Height(Some(5_500.0)), "5500 m", 5_500.0, 5_500.0),
        (Value::Height(None), "none set", 0.0, 0.0),
        (Value::Share(0.3), "30 %", 30.0, 0.3),
        (Value::Share(0.255), "25.5 %", 25.5, 0.255),
        (Value::Seconds(20.0), "20 s", 20.0, 20.0),
        (Value::Seconds(0.126), "0.13 s", 0.126, 0.126),
        (Value::Angle(0.035), "2.01°", 0.035f64.to_degrees(), 0.035f64.to_degrees()),
        (Value::Rate(0.009), "0.52°/s", 0.009f64.to_degrees(), 0.009f64.to_degrees()),
    ];
    for (v, text, shown, input) in cases {
        let f = v.field().expect("a number");
        assert_eq!((v.text().as_str(), f.shown), (text, shown), "{v:?}");
        assert!((f.input(f.shown) - input).abs() < 1e-12, "{v:?}");
    }
    let loads = Value::Loads { chosen: vec![], offered: vec!["a".into()] };
    assert_eq!((loads.field(), loads.text().as_str()), (None, "none"));
}

/// The ascent guidance's row (D126's switch with its config menu, D145):
/// on a press by default, a press starts it with its settings; while it
/// waits on the pad or flies there is nothing to press, and it says what it
/// is doing; `auto` starts it by itself; off, a press is refused.
#[test]
fn the_ascent_guidances_row() {
    use sim::systems::ascent::{Phase, Program, Settings, Target};
    let mut sw = sim::systems::ship_os::Software::default();
    let r = ascent(&sw);
    assert_eq!(
        (r.name.as_str(), r.switch, r.now.as_str()),
        ("ascent", Switch::Press, "not started: waits for a press")
    );
    assert!(r.press.is_ok(), "{:?}", r.press);
    let keys: Vec<&str> = r.settings.iter().map(|p| p.key).collect();
    assert_eq!(keys, [PERIGEE, APOGEE, INCLINATION, PITCH_TIME, PITCH_ANGLE, STAGE_WAIT, INSERTION, JETTISON]);
    let target = Target { perigee: 330e3, apogee: 685e3, inclination: 9f64.to_radians() };
    sw.ascent_settings = Some(Settings::new(target));
    assert_eq!(ascent(&sw).settings[1].value, Value::Meters(685e3));
    assert_eq!(ascent(&sw).settings[2].value.text(), "9°");
    let mut p = Program::new(Settings::new(target), sim::frame::NodeId(3), true, t0(), Default::default());
    sw.ascent = Some(p.clone());
    let r = ascent(&sw);
    assert_eq!((r.now.as_str(), r.press.clone()), (ascent_label(Phase::Pad), Err("it is flying".to_string())));
    p.phase = Phase::Done;
    sw.ascent = Some(p);
    assert!(ascent(&sw).press.is_ok(), "a press starts a new one");
    sw.ascent_slot.switch = Switch::Off;
    assert_eq!(ascent(&sw).press, Err(off()));
    sw.ascent = None;
    sw.ascent_slot.switch = Switch::Auto;
    let r = ascent(&sw);
    assert_eq!((r.now.as_str(), r.press), ("starting", Err("it starts by itself".to_string())));
}
