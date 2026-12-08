//! The build over the first fixture (`small`): the test rocket loads, builds
//! into its networks and feeds today's mesh and cells; every rule refuses
//! what it should, naming it.

use super::build::{build, Built};
use super::design::{Fill, Pick};
use super::file::CraftFile;
use super::load::Library;
use super::param::{change, Change, Levels, Value};
use super::small;
use super::types::{Domain, Role};
use glam::DVec3;

fn rocket() -> (Library, CraftFile) {
    (small::library(), small::rocket())
}

fn built() -> Built {
    let (lib, craft) = rocket();
    build(&craft, &lib, &Levels::Sandbox).unwrap_or_else(|e| panic!("{e:#?}"))
}

#[test]
fn the_test_rocket_builds() {
    let b = built();
    assert_eq!(b.parts.len(), 2);
    let (tank, engine) = (&b.parts[0], &b.parts[1]);
    assert_eq!(
        (tank.components.len(), engine.components.len()),
        (3, 3),
        "{:?}",
        tank.components.iter().map(|c| &c.name).collect::<Vec<_>>()
    );
    // The engine's mount meets the tank's bottom ring: the engine hangs
    // below z = 0, its exit 1.1 m down.
    let exit = engine.pose.point(engine.shape.anchors["exit"].pos);
    assert!((exit - DVec3::new(0.0, 0.0, -1.1)).length() < 1e-12, "{exit}");
    assert_eq!(b.joints.len(), 1);
    assert_eq!(b.joints[0].ports.len(), 4, "ox, fuel, power and data meet");
    let open: Vec<String> = (b.open.iter())
        .map(|&(p, s, k)| {
            let surf = &b.parts[p as usize].surfaces[s as usize];
            format!("{}.{}/{}", b.parts[p as usize].id, surf.name, surf.ports[k].name)
        })
        .collect();
    assert_eq!(open, ["tank.top/power", "tank.top/data"], "the upper stage's ports stay open");
    // The values the build resolved, by class: the design's geometry, the
    // default production material, the part's operational fill.
    assert_eq!(tank.values["diameter"], Value::Num(1.2));
    assert_eq!(tank.values["material"], Value::Text("al-2219".into()));
    assert_eq!(tank.values["lower_fill"], Value::Num(0.95));
    assert_eq!(engine.values["material"], Value::Text("niobium-c103".into()));
    // Deterministic: the same file builds the same craft.
    assert_eq!(b, built());
}

/// The fluid network: the LOX outlet reaches the chamber through the joined
/// ox ports and the ox valve; the RP-1 through the feed line, the fuel ports
/// and the fuel valve; one island holds the whole propellant system.
#[test]
fn the_fluid_network() {
    let b = built();
    let n = b.network(Domain::Fluids);
    let net = |e: &str, t: &str| n.net_of(e, t).unwrap_or_else(|| panic!("no {e}.{t}"));
    assert_eq!(net("tank/lower", "outlet"), net("tank.bottom/ox", "a"));
    assert_eq!(net("tank.bottom/ox", "b"), net("engine:ox_valve/valve", "in"));
    assert_eq!(net("engine:ox_valve/valve", "out"), net("engine/chamber", "ox_in"));
    assert_eq!(net("tank/upper", "outlet"), net("tank:fuel_line/line", "a"));
    assert_eq!(net("tank:fuel_line/line", "b"), net("tank.bottom/fuel", "a"));
    assert_eq!(net("tank.bottom/fuel", "b"), net("engine:fuel_valve/valve", "in"));
    assert_eq!(net("engine:fuel_valve/valve", "out"), net("engine/chamber", "fuel_in"));
    assert_eq!(net("tank/lower", "sense"), net("tank:lox_pressure/tap", "port"));
    assert_ne!(net("tank/lower", "outlet"), net("engine/chamber", "ox_in"), "the valve sits between");
    assert!(n.connected(("tank/lower", "vent"), ("tank/upper", "vent")), "one island through the chamber");
    // Nodes: two compartments, the chamber, the tap; links: the line, two
    // valves, two joined port pairs.
    assert_eq!((n.count(Role::Node), n.count(Role::Link)), (4, 5));
    let joint_links: Vec<_> = n.elements.iter().filter(|e| e.model == "port.fluid").map(|e| e.name.as_str()).collect();
    assert_eq!(joint_links, ["tank.bottom/ox", "tank.bottom/fuel"]);
}

/// Power and data cross the joint only at their ports; the controller sees
/// the transducer and both valves on one bus.
#[test]
fn the_power_and_data_networks() {
    let b = built();
    let p = b.network(Domain::Power);
    assert_eq!(p.net_of("tank:harness/power", "b"), p.net_of("tank.bottom/power", "a"));
    assert_eq!(p.net_of("tank.bottom/power", "b"), p.net_of("engine:controller/power", "in"));
    let d = b.network(Domain::Data);
    let bus = d.net_of("engine:controller/bus", "port");
    assert_eq!(bus, d.net_of("engine:ox_valve/actuator", "bus"));
    assert_eq!(bus, d.net_of("engine:fuel_valve/actuator", "bus"));
    assert_eq!(bus, d.net_of("tank.bottom/data", "b"));
    assert_eq!(d.net_of("tank.bottom/data", "a"), d.net_of("tank:lox_pressure/out", "bus"));
    assert!(d.connected(("tank:harness/data", "a"), ("engine:controller/bus", "port")));
}

/// Thermal and loads graphs come from parts, components and joints.
#[test]
fn the_thermal_and_loads_graphs() {
    let b = built();
    let t = b.network(Domain::Thermal);
    assert_eq!((t.count(Role::Node), t.count(Role::Link)), (8, 7), "2 parts, 6 components; 6 mounts, 1 contact");
    assert_eq!(t.net_of("tank:harness/mount", "a"), t.net_of("tank", "heat"));
    assert!(t.connected(("tank", "heat"), ("engine:controller", "heat")));
    let l = b.network(Domain::Loads);
    assert_eq!((l.count(Role::Node), l.count(Role::Link)), (2, 1));
    let joint = &l.elements[2];
    assert_eq!((joint.name.as_str(), joint.model.as_str()), ("tank.bottom~engine.mount", "joint.ring"));
}

/// The stage's published mass calibrates the derived one (ruling 38); the
/// tank's derived mass is its shell and its components (by hand: a 1.2 m by
/// 6 m Al 2219 cylinder 3 mm thick with three domes 0.707 r high, plus 5.3 kg).
#[test]
fn the_calibration_log() {
    let b = built();
    let r = &b.calibration.records[0];
    let derived = b.parts[0].derived_mass + b.parts[1].derived_mass;
    assert_eq!((r.derived, r.residual), (derived, 300.0 - derived));
    assert!((b.dry_mass(0) + b.dry_mass(1) - 300.0).abs() < 1e-9);
    use crate::math::{atanh, sqrt_pos, PI};
    let (rad, h) = (0.6, 0.707 * 0.6);
    let e = sqrt_pos(1.0 - h * h / (rad * rad));
    let dome = PI * rad * rad * (1.0 + (1.0 - e * e) / e * atanh(e));
    let density = crate::materials::materials().get("al-2219").unwrap().density;
    let tank = (2.0 * PI * rad * 6.0 + 3.0 * dome) * 0.003 * density + 3.0 + 0.3 + 2.0;
    assert!((b.parts[0].derived_mass - tank).abs() < 1e-9, "{} vs {tank}", b.parts[0].derived_mass);
}

/// The new build feeds today's mesh and cells unchanged (D136).
#[test]
fn todays_mesh_and_cells_run_on_the_build() {
    use crate::craft::cells::{build_cells, CellOptions};
    use crate::craft::file::DEFAULT_SKIN;
    use crate::craft::mesh::{union_surface, Resolution};
    let b = built();
    assert_eq!((b.primitives.len(), b.primitive_part.clone()), (3, vec![0, 1, 1]));
    let surface = union_surface(&b.primitives, &Resolution::default());
    let cells = build_cells(&surface, &b.primitives, &DEFAULT_SKIN, &CellOptions::for_parts(2));
    assert!(!cells.cells.is_empty());
    let z: Vec<f64> = surface.positions.iter().map(|v| v.z).collect();
    let (lo, hi) = z.iter().fold((f64::MAX, f64::MIN), |(a, b), &z| (a.min(z), b.max(z)));
    assert!((lo + 1.1).abs() < 1e-9 && (hi - 6.0).abs() < 1e-9, "{lo}..{hi}");
}

/// Every rule refuses what it should, and the error names it.
#[test]
fn the_rules_refuse_with_a_reason() {
    type Edit = Box<dyn Fn(&mut Library, &mut CraftFile)>;
    let set = |k: &str, v: Value| -> Edit {
        let k = k.to_string();
        Box::new(move |_, c| {
            c.parts[0].production.params.insert(k.clone(), v.clone());
        })
    };
    let cases: Vec<(&str, Edit, &str)> = vec![
        ("a geometry change in a craft file", set("diameter", Value::Num(1.5)), "needs a new design"),
        ("a material out of its family", set("material", Value::Text("cfrp".into())), "family"),
        (
            "an operational value out of range",
            Box::new(|_, c| {
                c.parts[0].operational.insert("lower_fill".into(), Value::Num(1.2));
            }),
            "lower_fill: 1.2 1 is outside",
        ),
        ("a surface that does not exist", Box::new(|_, c| c.joints[0].b.1 = "nose".into()), "has no surface \"nose\""),
        (
            "mounts of different sizes",
            Box::new(|l, _| {
                l.designs.get_mut("test-engine").unwrap().geometry.insert("mount_diameter".into(), Value::Num(1.0));
            }),
            "ring diameters",
        ),
        ("an oxidizer port against a fuel port", Box::new(|_, c| c.joints[0].roll_deg = 180.0), "meets port"),
        (
            "a designed component sized freely",
            Box::new(|_, c| {
                let pick = Pick::Sized { of: "computer.engine_controller".into(), params: Default::default() };
                c.parts[1]
                    .production
                    .fills
                    .insert("controller".into(), vec![Fill { name: "c".into(), pick, at: None }]);
            }),
            "needs a design",
        ),
        (
            "a component that does not fit its slot",
            Box::new(|_, c| {
                let pick = Pick::Design("test-transducer".into());
                c.parts[1]
                    .production
                    .fills
                    .insert("controller".into(), vec![Fill { name: "c".into(), pick, at: None }]);
            }),
            "does not fit slot \"controller\"",
        ),
        (
            "a slot below its count",
            Box::new(|_, c| {
                c.parts[1].production.fills.insert("controller".into(), vec![]);
            }),
            "slot \"controller\" holds 0",
        ),
        (
            "a route across domains",
            Box::new(|_, c| {
                c.parts[1].production.routes = Some(vec![("chamber.ox_in".into(), "controller:bus.port".into())]);
            }),
            "a Fluids terminal cannot join a Data one",
        ),
        ("a part on no joint", Box::new(|_, c| c.joints.clear()), "not joined to"),
        (
            "a part under two mass targets",
            Box::new(|l, c| {
                let t = c.groups["stage"].targets[0].clone();
                l.designs.get_mut("test-engine").unwrap().targets.push(t);
            }),
            "two mass targets",
        ),
    ];
    for (what, edit, want) in cases {
        let (mut lib, mut craft) = rocket();
        edit(&mut lib, &mut craft);
        let errors = build(&craft, &lib, &Levels::Sandbox).err().unwrap_or_else(|| panic!("{what}: built"));
        assert!(errors.iter().any(|e| e.contains(want)), "{what}: {errors:#?}");
    }
}

/// Production and operational changes build without a new design; a
/// geometry change is a new design (D131), which then builds as its own.
#[test]
fn production_and_operational_changes_need_no_new_design() {
    let (lib, mut craft) = rocket();
    craft.parts[0].production.params.insert("material".into(), Value::Text("al-li-2195".into()));
    craft.parts[0].operational.insert("upper_fill".into(), Value::Num(0.5));
    let b = build(&craft, &lib, &Levels::Sandbox).unwrap_or_else(|e| panic!("{e:#?}"));
    let before = built().parts[0].values.clone();
    let ty = lib.parts["tank.cylindrical"].clone();
    assert_eq!(change(&ty.params, &before, &b.parts[0].values), Ok(Change::Build));
    assert!(b.parts[0].derived_mass < built().parts[0].derived_mass, "Al-Li is lighter");

    let mut lib = lib;
    let mut stretched = lib.designs["test-tank"].clone();
    stretched.id = "test-tank-stretched".into();
    stretched.geometry.insert("length".into(), Value::Num(8.0));
    assert_eq!(
        change(&ty.params, &before, &{
            let mut v = before.clone();
            v.insert("length".into(), Value::Num(8.0));
            v
        }),
        Ok(Change::Redesign)
    );
    lib.designs.insert(stretched.id.clone(), stretched);
    let mut craft = small::rocket();
    craft.parts[0].design = "test-tank-stretched".into();
    let b = build(&craft, &lib, &Levels::Sandbox).unwrap_or_else(|e| panic!("{e:#?}"));
    assert!((b.parts[0].pose.point(b.parts[0].shape.anchors["top"].pos).z - 8.0).abs() < 1e-12);
}

/// Ranges are read at the field levels a build is given.
#[test]
fn ranges_follow_field_levels() {
    let (mut lib, craft) = rocket();
    lib.designs.get_mut("test-tank").unwrap().geometry.insert("diameter".into(), Value::Num(5.0));
    lib.designs.get_mut("test-engine").unwrap().geometry.insert("mount_diameter".into(), Value::Num(5.0));
    assert!(build(&craft, &lib, &Levels::Sandbox).is_ok());
    let early = Levels::Known([("F5".to_string(), 1.0)].into());
    let errors = build(&craft, &lib, &early).unwrap_err();
    assert!(errors.iter().any(|e| e.contains("diameter: 5 m is outside its range 0.3..=4 m")), "{errors:#?}");
}

/// The fixture's files load, and a broken one is refused naming the file
/// and the field.
#[test]
fn the_fixture_library_loads() {
    let lib = small::library();
    assert_eq!((lib.parts.len(), lib.components.len(), lib.designs.len()), (2, 5, 4));
    let mut d = lib.designs["test-tank"].clone();
    d.geometry.insert("radius".into(), Value::Num(0.6));
    assert_eq!(lib.check_design(&d).unwrap_err(), "geometry.radius: no such parameter");
    d = lib.designs["test-ecu"].clone();
    d.production.routes = Some(vec![]);
    assert!(lib.check_design(&d).unwrap_err().contains("one level deep"));
}
