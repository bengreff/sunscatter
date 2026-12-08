//! The bridge's mapping (`craft::from_model`): CORE's fixture as today's
//! craft definition, its masses the build's.

use super::*;
use crate::craft::{craft_of, MassProps};

/// The fixture's parts, their masses and shapes, and its one joint: what
/// the build says, nothing else.
#[test]
fn the_fixture_bridges_with_the_builds_masses_and_joint() {
    let (b, lib) = built("small").unwrap();
    let def = craft_def(&b, &lib).unwrap();
    assert_eq!(def.parts.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["tank", "engine"]);
    for (i, p) in def.parts.iter().enumerate() {
        assert_eq!(p.dry_mass, b.dry_mass(i as u32), "{}", p.name);
        assert_eq!(p.primitives.len(), b.primitive_part.iter().filter(|&&q| q == i as u32).count());
        assert_eq!(p.max_load, f64::INFINITY, "only the joints judge a build");
        // Its interior's heat capacity and limit are its wall's material's
        // (destroyed at its destruction temperature).
        let m = crate::materials::materials().get(&ship_material(&def, i)).unwrap();
        assert_eq!(
            (p.interior_specific_heat, p.node_max_k),
            (Some(m.specific_heat), Some(m.destruction_k)),
            "{}",
            p.name
        );
    }
    assert_eq!((def.parts[0].parent, def.parts[1].parent), (None, Some(0)));
    assert_eq!(def.spec.dry_mass, b.dry_mass(0) + b.dry_mass(1));
    let ship = def.ship.as_ref().unwrap();
    assert_eq!(ship.parts.len(), 2);
    assert_eq!(ship.parts[0].material, "al-2219");
    let [j] = &ship.joints[..] else { panic!("one joint: {:?}", ship.joints) };
    assert_eq!((j.parent, j.child, j.kind), (0, 1, JointKind::Bolted));
    // The tank's bottom ring: 1.2 m across, at the tank's base, facing the
    // engine; the weaker wall is the engine's 2 mm of C-103 or the tank's
    // 3 mm of 2219, each its thickness times its ultimate.
    assert_eq!(j.radius, 0.6);
    assert!((j.normal - -DVec3::Z).length() < 1e-12 && j.pos.length() < 1e-12, "{j:?}");
    let ultimate = |m: &str| crate::materials::materials().get(m).unwrap().strength_at(ROOM_K).1;
    let want = weaker(0.003 * ultimate("al-2219"), 0.002 * ultimate("niobium-c103"));
    assert!((j.allowable - want).abs() < 1e-6 * want && want > 0.0, "{} against {want}", j.allowable);
}

/// The flying craft's mass properties are its parts' shells: the total is
/// the build's dry mass, each part's is its own, and the stack is
/// symmetric about its axis with the engine below the tank.
#[test]
fn the_flying_craft_carries_the_builds_mass_properties() {
    let (b, _) = built("small").unwrap();
    let craft = craft_of(&id("small"));
    let total: f64 = (0..b.parts.len() as u32).map(|p| b.dry_mass(p)).sum();
    let dry = craft.mass.dry();
    assert!((dry.mass - total).abs() < 1e-9 * total, "{} against {total}", dry.mass);
    for (i, m) in craft.part_mass.iter().enumerate() {
        assert!((m.mass - b.dry_mass(i as u32)).abs() < 1e-9 * m.mass, "part {i}");
    }
    assert_eq!(dry, MassProps::sum(&craft.part_mass));
    assert!(dry.com.x.abs() < 1e-9 && dry.com.y.abs() < 1e-9, "{:?}", dry.com);
    assert!(craft.part_mass[1].com.z < 0.0 && craft.part_mass[0].com.z > 0.0, "the engine under the tank");
    let i = dry.inertia;
    assert!((i.x_axis.x - i.y_axis.y).abs() < 1e-6 * i.x_axis.x, "symmetric about the axis: {i:?}");
    assert!(i.z_axis.z < i.x_axis.x, "a slender stack");
}

/// A joint closing a loop is flown as a tie (no load, it holds its two
/// parts in one piece); a part with no shape does not fly; a `model-` id
/// that names no file says so.
#[test]
fn what_cannot_fly_is_refused() {
    let (mut b, lib) = built("small").unwrap();
    b.joints.push(b.joints[0].clone());
    assert_eq!(loops(&b), [1], "the second joint closes a loop");
    let joints = craft_def(&b, &lib).unwrap().ship.unwrap().joints.clone();
    assert_eq!(joints.iter().map(|j| j.tie).collect::<Vec<_>>(), [false, true], "the tree's, then the tie");
    assert_eq!((joints[1].parent, joints[1].child), (0, 1));
    let (mut b, lib) = built("small").unwrap();
    b.primitive_part.iter_mut().for_each(|p| *p = 0);
    let e = craft_def(&b, &lib).unwrap_err();
    assert!(e.iter().any(|x| x.contains("\"engine\": no shape")), "{e:?}");
    assert!(definition("small-rocket").is_none(), "not a build's id");
    assert!(matches!(definition("model-no-such-craft"), Some(Err(_))));
}

/// A piece of a build rebuilds from its id (what a split and a save make).
#[test]
fn a_piece_of_a_build_rebuilds_from_its_id() {
    let whole = craft_of(&id("small"));
    let piece = craft_of(&CraftId::piece("model-small", &[1]));
    assert_eq!(piece.parts.len(), 1);
    assert_eq!(piece.parts[0].name, "engine");
    assert_eq!(piece.part_mass[0], whole.part_mass[1]);
    assert!(piece.ship.as_ref().unwrap().joints.is_empty());
}

/// Separating at the fixture's joint cuts exactly the joint's own elements
/// (its fluid, power and data port links, its thermal contact and its load
/// path); each piece keeps every element of its own, and nothing else is
/// lost or shared.
#[test]
fn a_separation_cuts_exactly_the_joints_port_links_and_load_path() {
    let (b, _) = built("small").unwrap();
    let cut = severed(&b, 0);
    let (tank, engine) = (piece_elements(&b, &[0]), piece_elements(&b, &[1]));
    let all: usize = b.networks.iter().map(|n| n.elements.len()).sum();
    assert_eq!(cut.len() + tank.len() + engine.len(), all, "every element in exactly one place");
    for x in &cut {
        assert!(!tank.contains(x) && !engine.contains(x));
    }
    for d in Domain::ALL {
        assert!(cut.iter().any(|x| x.0 == d), "{d:?}: the joint carries something in every network");
    }
    for (d, e) in &cut {
        let net = &b.networks[Domain::ALL.iter().position(|x| x == d).unwrap()];
        assert_eq!(net.elements[*e as usize].owner, NetOwner::Joint(0));
    }
    assert_eq!(piece_elements(&b, &[0, 1]).len(), all, "the whole keeps everything");
}

/// The material a bridged part's `PartInfo` names.
fn ship_material(def: &CraftDef, part: usize) -> String {
    def.ship.as_ref().unwrap().parts[part].material.clone()
}

/// A build's stage sequence until its flight software carries one: the
/// generic launcher burns from its lowest engines up (the five first-stage
/// engines together, the interstage's separation, the upper engine, the
/// fairing's jettison (its seam, a tie with a release, after its segment's
/// ignition), the payload's separation), and on a pad the clamps let go
/// after the first ignition.
#[test]
fn a_builds_sequence_burns_from_its_lowest_engines_up() {
    let def = definition("model-small-launcher").unwrap().unwrap();
    let names = |def: &CraftDef| {
        let s = def.ship.as_ref().unwrap();
        s.sequence.iter().map(|st| (st.name.clone(), st.actions.clone())).collect::<Vec<_>>()
    };
    let ignite = |ids: &[&str]| ids.iter().map(|i| ShipCommand::Ignite(i.to_string())).collect::<Vec<_>>();
    let separate = |j: &str| vec![ShipCommand::Separate(j.to_string())];
    let engines = ["s1_engine_0", "s1_engine_1", "s1_engine_2", "s1_engine_3", "s1_engine_4"];
    let want = vec![
        ("ignition".to_string(), ignite(&engines)),
        ("separation interstage|s2_thrust".to_string(), separate("interstage|s2_thrust")),
        ("ignition".to_string(), ignite(&["s2_engine"])),
        ("jettison fairing_a|fairing_b".to_string(), separate("fairing_a|fairing_b")),
        ("separation adapter|payload".to_string(), separate("adapter|payload")),
    ];
    assert_eq!(names(&def), want);
    let padded = definition("model-small-launcher+pad=s1_thrust/bottom").unwrap().unwrap();
    let seq = names(&padded);
    assert_eq!(seq[1], ("release".to_string(), vec![ShipCommand::ReleaseClamps]));
    assert_eq!((seq.len(), &seq[0]), (6, &want[0]));
    // CORE's fixture: its one engine, no separation joint.
    let small = definition("model-small").unwrap().unwrap();
    assert_eq!(names(&small), vec![("ignition".to_string(), ignite(&["engine"]))]);
}

/// The control part (D083) is the part carrying a computer that is not an
/// engine's: the generic launcher's payload adapter (its flight computer);
/// the engines' controllers sit in the engines; CORE's fixture has none.
#[test]
fn the_flight_computers_part_is_the_control_part() {
    let def = definition("model-small-launcher").unwrap().unwrap();
    let control: Vec<&str> = def.parts.iter().filter(|p| p.control).map(|p| p.name.as_str()).collect();
    assert_eq!(control, ["adapter"]);
    let small = definition("model-small").unwrap().unwrap();
    assert!(small.parts.iter().all(|p| !p.control));
}

/// A build's walls come apart at their material's destruction temperature
/// (melting, decomposition), not at its service temperature: Falcon 1's
/// aluminium adapter, its shoulder outside the fairing, reached 400 K
/// (7075-T6's service limit) at Mach 2.8 and was destroyed, taking the
/// flight computer with it, when the shape builders gave every skin
/// `service_k` as its limit (FLIGHT-4). Every skin of the generic launcher
/// and Falcon 1 now has its material's `destruction_k`.
#[test]
fn a_builds_walls_are_destroyed_at_their_materials_destruction_temperature() {
    let table = crate::materials::materials();
    let destruction: Vec<f64> = table.iter().map(|m| m.destruction_k).collect();
    for name in ["small-launcher", "falcon1-flight4"] {
        let (b, _) = built(name).unwrap();
        for q in &b.primitives {
            let Some(max_k) = q.skin.as_ref().and_then(|s| s.max_k) else { continue };
            assert!(destruction.contains(&max_k), "{name} {}: limit {max_k} K is no material's destruction", q.name);
        }
        let adapter = b.part("adapter").unwrap();
        let skin = (b.primitives.iter().zip(&b.primitive_part))
            .find(|(_, &p)| p == adapter)
            .and_then(|(q, _)| q.skin)
            .unwrap();
        assert_eq!(skin.max_k, Some(table.get("al-7075").unwrap().destruction_k), "{name}: the adapter's aluminium");
    }
}
