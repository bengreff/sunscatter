//! The bridge from the craft model to flight (brief-flight.md, step 2;
//! D136: today's craft keeps flying beside the new model): a
//! [`crate::craft_model::build::Built`] becomes today's [`CraftDef`], which
//! [`super::Craft::from_def`] turns into the surface, mesh, cells, mass
//! model and (on first use) the aero bake and thermal network, so a build
//! flies on today's motion, aero, heating, contact, joint loads, breakup,
//! splits and saves.
//!
//! * **Ids** ([`PREFIX`]): `model-small` is CORE's fixture
//!   (`craft_model::small`); `model-<name>` is `data/craft_model/craft/<name>.ron`
//!   on the library `data/craft_model/`. Built at [`Levels::Sandbox`]. A
//!   piece `model-<name>#parts` is a subset like every craft's
//!   ([`super::registry`]).
//! * **Geometry**: the build's primitives in craft axes, each with the skin
//!   its shape builder set from its material and wall.
//! * **Parts**: one per built part, its primitives, its parent from a
//!   breadth-first walk of the joints from the first part (the build's
//!   placement order), its dry mass [`Built::dry_mass`] (derived, times its
//!   calibration factor) spread as a shell over its own primitives.
//!   `max_load` is infinite: only the joint loads judge a build (one rule,
//!   exterior-physics-audit.md gap 9).
//! * **Joints**: one [`JointDef`] per built joint: its ring's radius, its
//!   centre and normal from the parent's surface frame, its allowable line
//!   load the weaker side's wall (thickness × its material's ultimate at
//!   room temperature; a side with no wall data is not counted, none at
//!   all: unrated). Bolted.
//!
//! **Not yet** (said honestly): no propellant and no thrust (tanks, engines,
//! power and data are NETWORKS' networks): a build flies dry, unpowered,
//! so not controllable (D083). Components have no pose or envelope in a
//! build, so their mass is in their part's shell. The exterior constants
//! that are still one value per craft (impact limit, contact springs,
//! `cd0`, roughness, the interior grid) are the small rocket's ([`spec`],
//! E; audit gap 7).

use super::assembly::JointKind;
use super::file::{AeroFile, AntennaFile, ContactFile, CraftFile, GeometryFile, ImpactLimits, Spring, ThermalLimits};
use super::parts::{combine_engines, CraftDef, Part};
use super::ship::{JointDef, PartInfo, ShipDef};
use super::CraftId;
use crate::catalog::{Wall, ROOM_K};
use crate::craft_model::build::{build, Built};
use crate::craft_model::load::{load_craft, Library};
use crate::craft_model::mount::Mount;
use crate::craft_model::param::{Levels, Params, Value};
use glam::DVec3;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The ids of builds: `model-<name>`.
pub const PREFIX: &str = "model-";

/// The id of the build `name`.
pub fn id(name: &str) -> CraftId {
    CraftId(format!("{PREFIX}{name}"))
}

/// The craft model's data: `parts/`, `components/`, `designs/`, `craft/`.
pub fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/craft_model")
}

/// The definition a base id names, if it is a build's (`None`: not a
/// `model-` id), or why it does not build.
pub fn definition(base: &str) -> Option<Result<CraftDef, String>> {
    let name = base.strip_prefix(PREFIX)?;
    Some(built(name).and_then(|b| craft_def(&b).map_err(|e| e.join("\n"))))
}

/// The build `model-<name>` names, or every error found.
pub fn built(name: &str) -> Result<Built, String> {
    let (file, lib) = if name == "small" {
        let dir = crate::craft_model::small::dir();
        (load_craft(&dir.join("craft.ron")), Library::load(&dir))
    } else {
        let dir = data_dir();
        (load_craft(&dir.join("craft").join(format!("{name}.ron"))), Library::load(&dir))
    };
    let (file, lib) = (file.map_err(|e| e.to_string())?, lib.map_err(|e| e.to_string())?);
    build(&file, &lib, &Levels::Sandbox).map_err(|e| e.join("\n"))
}

/// The craft definition of a build (see the module), or every error found.
pub fn craft_def(b: &Built) -> Result<CraftDef, Vec<String>> {
    let n = b.parts.len();
    if n == 0 {
        return Err(vec![format!("craft {:?}: no parts", b.name)]);
    }
    let (parent, joint_of) = tree(b);
    let mut errors = Vec::new();
    for (i, p) in b.parts.iter().enumerate() {
        if i > 0 && parent[i].is_none() {
            errors.push(format!("part {:?}: joined to nothing the first part reaches", p.id));
        }
        if !b.primitive_part.contains(&(i as u32)) {
            errors.push(format!("part {:?}: no shape to fly", p.id));
        }
    }
    for (j, joint) in b.joints.iter().enumerate() {
        if !joint_of.contains(&Some(j)) {
            let (a, c) = (&b.parts[joint.a.0 as usize].id, &b.parts[joint.b.0 as usize].id);
            errors.push(format!("joint {a:?}-{c:?}: closes a loop (a flying craft is a tree of joints)"));
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let parts: Vec<Part> = (0..n)
        .map(|i| Part {
            id: i as u32,
            name: b.parts[i].id.clone(),
            primitives: (0..b.primitives.len() as u32).filter(|&q| b.primitive_part[q as usize] == i as u32).collect(),
            parent: parent[i],
            dry_mass: b.dry_mass(i as u32),
            engine: None,
            chute: false,
            interior_specific_heat: None,
            node_max_k: None,
            control: false,
            crew: 0,
            max_load: f64::INFINITY,
        })
        .collect();
    let infos = (b.parts.iter().enumerate())
        .map(|(i, p)| PartInfo {
            id: p.id.clone(),
            entry: p.design.clone(),
            part: i as u32,
            pose: p.pose,
            mass: b.dry_mass(i as u32),
            derived: p.derived_mass,
            unmodelled: None,
            material: text(&p.values, "material").unwrap_or_default(),
            finish: None,
            ground: false,
            ratings: Default::default(),
            failures: Vec::new(),
        })
        .collect();
    let joints = (0..n).filter_map(|i| joint_of[i].map(|j| joint(b, j, parent[i]?, i as u32))).flatten().collect();
    let ship = ShipDef { name: b.name.clone(), parts: infos, joints, ..Default::default() };
    let geometry = GeometryFile { skin: super::file::DEFAULT_SKIN, primitives: b.primitives.clone() };
    let mut spec = spec(&b.name);
    spec.dry_mass = parts.iter().map(|p| p.dry_mass).sum();
    Ok(CraftDef { spec, geometry, parts, ship: Some(Arc::new(ship)) })
}

/// Each part's parent and the joint to it, by a breadth-first walk of the
/// joints from the first part (the joints in their order at each part).
fn tree(b: &Built) -> (Vec<Option<u32>>, Vec<Option<usize>>) {
    let n = b.parts.len();
    let (mut parent, mut joint_of) = (vec![None; n], vec![None; n]);
    let mut seen = vec![false; n];
    seen[0] = true;
    let mut queue = VecDeque::from([0u32]);
    while let Some(p) = queue.pop_front() {
        for (j, joint) in b.joints.iter().enumerate() {
            let other = match (joint.a.0 == p, joint.b.0 == p) {
                (true, _) => joint.b.0,
                (_, true) => joint.a.0,
                _ => continue,
            };
            if !seen[other as usize] {
                seen[other as usize] = true;
                (parent[other as usize], joint_of[other as usize]) = (Some(p), Some(j));
                queue.push_back(other);
            }
        }
    }
    (parent, joint_of)
}

/// The joint `j` of the build as today's joint between `parent` and
/// `child` (part ids, the build's indices).
fn joint(b: &Built, j: usize, parent: u32, child: u32) -> Option<JointDef> {
    let joint = &b.joints[j];
    let side = if joint.a.0 == parent { joint.a } else { joint.b };
    let p = &b.parts[parent as usize];
    let surface = p.surfaces.get(side.1 as usize)?;
    let radius = match surface.mount {
        Mount::Ring { diameter, .. } | Mount::PartialRing { diameter, .. } => diameter / 2.0,
        _ => 0.0,
    };
    let (pa, ca) = (wall_allowable(&p.values), wall_allowable(&b.parts[child as usize].values));
    Some(JointDef {
        name: format!("{}|{}", p.id, b.parts[child as usize].id),
        parent,
        child,
        kind: JointKind::Bolted,
        radius,
        allowable: weaker(pa, ca),
        buckling: 0.0,
        normal: p.pose.dir(surface.frame.normal).normalize_or(DVec3::Z),
        pos: p.pose.point(surface.frame.pos),
    })
}

/// The line load (N/m) a part's wall carries at room temperature: its
/// `wall` thickness of its `material` (zero without them).
fn wall_allowable(values: &Params) -> f64 {
    let (Some(thickness), Some(material)) = (values.get("wall").and_then(Value::num), text(values, "material")) else {
        return 0.0;
    };
    Wall::Solid { material, thickness }.allowable(crate::materials::materials(), ROOM_K).unwrap_or(0.0)
}

/// The weaker of two sides' allowables, a side without one not counted
/// (today's joints' rule, `craft::layers`).
pub fn weaker(a: f64, b: f64) -> f64 {
    match (a > 0.0, b > 0.0) {
        (true, true) => a.min(b),
        _ => a.max(b),
    }
}

fn text(values: &Params, name: &str) -> Option<String> {
    values.get(name).and_then(Value::text).map(str::to_string)
}

/// The craft-wide exterior constants a build does not give yet: the small
/// rocket's (`craft::small`), E (audit gap 7).
pub fn spec(name: &str) -> CraftFile {
    CraftFile {
        name: name.to_string(),
        crew: 0,
        dry_mass: 0.0,
        engine: combine_engines(&[]),
        chute: crate::chute::ChuteSpec::none(),
        aero: AeroFile { cd0: 0.4, roughness: 0.0 },
        thermal: ThermalLimits {
            skin_max_k: 1100.0,
            internal_max_k: 400.0,
            node_size: 0.5,
            interior_specific_heat: 900.0,
            propellant_specific_heat: 2000.0,
            interior_conductivity: 5.0,
            internal_coupling: 2.0,
        },
        impact: ImpactLimits { max_speed: 8.0 },
        contact: ContactFile {
            foot: Spring { stiffness: 1.0e5, damping: 1.0e4, stroke: 0.3, friction: 0.8, crush: 0.0 },
            hull: Spring { stiffness: 1.0e6, damping: 1.0e5, stroke: 0.0, friction: 0.5, crush: 0.0 },
            stick_speed: 0.05,
        },
        antenna: AntennaFile { gain_dbi: 0.0, power_w: 0.0 },
    }
}

#[cfg(test)]
#[path = "from_model_tests.rs"]
mod tests;
