//! The interior's tests: CORE's fixture's fluids as a build's interior
//! (loading, places, engine), its engine lit and stepped, its state carried
//! through a split and back.

use super::*;
use crate::craft::from_model;

fn fixture() -> (Built, Library, Interior) {
    let (b, lib) = from_model::built("small").unwrap();
    let i = Interior::of(&b, &lib).unwrap_or_else(|e| panic!("{e}"));
    (b, lib, i)
}

/// The fixture's tank and engine are one island (its feeds cross their
/// joint); its engine is the chamber on the engine part, at its mount,
/// thrusting up the stack; each compartment holds its fill, LOX at its
/// normal boiling point under RP-1, the LOX column below the RP-1's.
#[test]
fn the_fixture_loads_its_compartments() {
    let (b, _, i) = fixture();
    assert_eq!(i.islands.len(), 1);
    assert_eq!(i.engines.len(), 1);
    let e = &i.engines[0];
    assert_eq!((e.id.as_str(), e.valves.len()), ("engine", 2));
    assert!(e.dir.z > 0.999, "thrust up the stack: {:?}", e.dir);
    let tank = b.part("tank").unwrap();
    let isl = &i.islands[0];
    assert_eq!(isl.home, tank);
    let s = i.initial();
    let props = Props::standard();
    let mut column = Vec::new();
    for (name, fluid, fill) in [("lower", "oxygen", 0.95), ("upper", "rp-1", 0.95)] {
        let v = isl.fluid.volume(&isl.net, &format!("tank/{name}")).unwrap();
        let (liquid, _, p, t, _) = isl.fluid.contents(&s.islands[0], v);
        let volume = b.parts[tank as usize].shape.volumes[name];
        let rho = props.fluid(fluid).unwrap().liquid(t, p).rho;
        println!("{name}: {liquid:.1} kg of {fluid} at {t:.2} K, ullage {p:.0} Pa");
        assert!((liquid - fill * volume * rho).abs() < 1e-9 * liquid, "{name}");
        let Where::Column { base, .. } = isl.places[v].at else { panic!("a column") };
        column.push(base.z);
    }
    assert!(column[0] < column[1], "LOX below RP-1: {column:?}");
    // The fixture's tank states a rated burst (6 bar) and no regulator: its
    // ullage at its working pressure.
    let (_, _, p, ..) = isl.fluid.contents(&s.islands[0], 0);
    assert!((p - 6.0e5 / BURST_FACTOR).abs() < 1.0, "{p}");
    let (m, _) = isl.fluid.totals(&s.islands[0]);
    assert_eq!(i.mass(&s), m);
}

/// Lit and stepped in vacuum under 10 m/s² along the stack: it burns, the
/// mass aboard falls by what the chamber burned, the engine's thrust acts
/// at its mount along its axis, and a shutdown stops it.
#[test]
fn the_fixture_burns_and_shuts_down() {
    let (_, _, i) = fixture();
    let mut s = i.initial();
    assert!(!s.busy());
    assert_eq!(i.command(&mut s, "engine", true), 1);
    assert!(s.busy() && s.lit(), "a pressure-fed engine lights at once");
    let m0 = i.mass(&s);
    let accel = DVec3::Z * 10.0;
    for _ in 0..100 {
        assert!(i.step(&mut s, 0.02, accel, 0.0, 0.0).is_empty());
    }
    let out = i.output(&s, 0.0);
    let burned: f64 = s.islands[0].burned.iter().map(|b| b[0] + b[1]).sum();
    println!(
        "2 s: thrust {:.1} kN, flow {:.2} kg/s, Isp {:.1} s; burned {burned:.3} kg",
        out.thrust / 1e3,
        out.mdot,
        out.thrust / (out.mdot * 9.80665)
    );
    assert!(s.lit() && out.thrust > 0.0 && out.dir.z > 0.999);
    assert!(((m0 - i.mass(&s)) - burned).abs() < 1e-9 * m0);
    assert!((s.islands[0].t - 2.0).abs() < 1e-12, "{}", s.islands[0].t);
    assert_eq!(i.pushes(&s, 0.0, None).len(), 1);
    assert_eq!(i.command(&mut s, "engine", false), 1);
    assert!(!s.busy());
    assert_eq!(i.output(&s, 0.0).thrust, 0.0);
    // Selectors: by id or by prefix; naming nothing does nothing.
    assert_eq!(i.command(&mut s, "nothing", true), 0);
    assert_eq!(i.command(&mut s, "eng*", true), 1);
    assert!(s.lit() && s.starting.is_empty());
}

/// A split that cuts the island (the fixture's feeds cross its joint)
/// leaves it whole with its home, the tank, with the engine's valves shut
/// and its chamber out; the engine's piece has no interior. A merge gives
/// the whole back.
#[test]
fn a_cut_island_stays_with_its_home() {
    let (_, _, i) = fixture();
    let mut s = i.initial();
    assert_eq!(i.command(&mut s, "engine", true), 1);
    i.step(&mut s, 0.02, DVec3::Z * 10.0, 0.0, 0.0);
    let tank = i.subset(&[0]).expect("the tank holds the island");
    assert!(i.subset(&[1]).is_none(), "the engine's piece holds no island");
    assert!(tank.engines.is_empty());
    let carried = tank.carry(&i, &s, &[0]);
    assert!(!carried.busy(), "the engine's valves shut, its chamber out");
    assert_eq!(tank.mass(&carried), i.mass(&s), "the contents stay");
    let back = Interior::merge(&i, &[(&tank, &carried)]);
    assert_eq!(back.islands[0].x, s.islands[0].x);
}

/// The contents are cached in the state: asked twice, the same bits; after
/// a step (a new state vector) and in a clone, what a fresh computation
/// gives.
#[test]
fn the_contents_are_cached_and_follow_the_state() {
    let (_, _, i) = fixture();
    let mut s = i.initial();
    let first = i.contents(&s);
    assert_eq!(i.contents(&s), first, "a hit");
    assert_eq!(i.contents_now(&s), first);
    assert_eq!(i.command(&mut s, "engine", true), 1);
    for _ in 0..10 {
        i.step(&mut s, 0.02, DVec3::Z * 10.0, 0.0, 0.0);
    }
    let after = i.contents(&s);
    assert_ne!(after, first, "the burn moved the contents");
    assert_eq!(after, i.contents_now(&s));
    let copy = s.clone();
    assert_eq!(i.contents(&copy), after);
    // A state with the cache of another: still keyed on its own islands.
    let fresh = i.initial();
    let mut stale = fresh.clone();
    stale.cache = s.cache.clone();
    assert_eq!(i.contents(&stale), first);
}

/// The catalogue's engines gimbal by their mounts' ranges at their
/// actuators' rates (`gimbal`): the rate is the actuator's speed over the
/// lever arm its stroke spans the range with, stroke / (2·sin range). The
/// generic launcher's 90 kN engines (hydraulic, 5 cm stroke, the type's
/// unstated speed taken as `ACTUATOR_SPEED`) turn about 20°/s, its 35 kN
/// vacuum engine and Falcon 1's Kestrel (electromechanical, 4 cm at
/// 5 cm/s) about 12.5°/s, Falcon 1's Merlin (hydraulic, 10 cm) about
/// 10°/s; CORE's fixture's engine (no gimbal mount) does not gimbal.
#[test]
fn the_catalogues_engines_gimbal_at_their_actuators_rate() {
    let five = 5f64.to_radians();
    let rate = |speed: f64, stroke: f64| speed * 2.0 * crate::math::sin(five) / stroke;
    let cases = [
        ("small-launcher", "s1_engine_0", rate(ACTUATOR_SPEED, 0.05)),
        ("small-launcher", "s2_engine", rate(0.05, 0.04)),
        ("falcon1-flight4", "s1_engine", rate(ACTUATOR_SPEED, 0.1)),
        ("falcon1-flight4", "s2_engine", rate(0.05, 0.04)),
    ];
    for (craft, engine, expected) in cases {
        let (b, lib) = from_model::built(craft).unwrap_or_else(|e| panic!("{e}"));
        let (range, got) = gimbal(&b.parts[b.part(engine).unwrap() as usize], &lib);
        println!("{craft} {engine}: ±{:.2}° at {:.2}°/s", range.to_degrees(), got.to_degrees());
        assert!((range - five).abs() < 1e-12, "{craft} {engine}: range {range}");
        assert!((got - expected).abs() < 1e-12, "{craft} {engine}: {got} against {expected}");
    }
    let (b, lib, i) = fixture();
    assert_eq!(gimbal(&b.parts[b.part("engine").unwrap() as usize], &lib), (0.0, 0.0));
    assert_eq!((i.engines[0].gimbal, i.engines[0].rate), (0.0, 0.0));
}
