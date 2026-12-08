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
//!   on the library `data/craft_model/`; `model-<name>+pad=<part>/<surface>`
//!   the same standing on a launch mount ([`with_pad`]). Built at
//!   [`Levels::Sandbox`]. A
//!   piece `model-<name>#parts` is a subset like every craft's
//!   ([`super::registry`]).
//! * **Geometry**: the build's primitives in craft axes, each with the skin
//!   its shape builder set from its material and wall.
//! * **Parts**: one per built part, its primitives, its parent from a
//!   breadth-first walk of the joints from the first part (the build's
//!   placement order), its dry mass [`Built::dry_mass`] (derived, times its
//!   calibration factor) spread as a shell over its own primitives.
//!   `max_load` is infinite: only the joint loads judge a build (one rule,
//!   exterior-physics-audit.md gap 9). Its interior's specific heat and
//!   temperature limit are its wall's skin's (its material's, as the
//!   catalog's parts take theirs; audit gap 7).
//! * **Joints**: one [`JointDef`] per built joint (a joint closing a loop
//!   is a tie: [`loops`]): its ring's radius, its
//!   centre and normal from the parent's surface frame, its allowable line
//!   load the weaker side's wall where it meets the ring (thickness × its
//!   material's ultimate at room temperature; a side with no wall data is
//!   not counted, none at all: unrated). Bolted, unless separation components sit on it.
//! * **Separation by components** (ruling 22, craft-data-model.md §5.4): a
//!   component in a slot on a joint's surface (`Region::Face`) is a
//!   separation component of that joint. One with an `energy` value (J) is a
//!   pusher (springs; a pneumatic pusher's gas later from the fluid
//!   network), any other a release (pyro bolts, a frangible joint, a clamp
//!   band). A joint with a release is a separation system: it parts only
//!   when every release fires (`craft::state`'s `Separate`), cutting exactly
//!   its load path and port links ([`severed`]), and its pushers' summed
//!   energy pushes the pieces apart (`vessel::split::separation_impulse`).
//!   Each separation component is a component of the craft (its number is
//!   its handle: a lost or unpowered release holds the joint), its mass a
//!   disc at the joint's centre.
//!
//! * **Interior** (`super::interior`): the build's fluids on `net::fluid`,
//!   its engines and contents, when its networks assemble (else it flies
//!   dry); and its stage sequence until its flight software carries one
//!   ([`default_sequence`]).
//!
//! **Not yet** (said honestly): power and data (NETWORKS' networks): a
//! build's knowledge is exact (E), and it has no control part (D083). Components have no pose or envelope in a
//! build, so their mass is in their part's shell. The exterior constants
//! that are still one value per craft (impact limit, contact springs,
//! `cd0`, roughness, the interior grid's size and conduction) are the small
//! rocket's ([`spec`], E; audit gap 7).

use super::assembly::{JointKind, SeparationSystem};
use super::command::{ShipCommand, Stage};
use super::file::Shape;
use super::file::{
    AeroFile, AntennaFile, ContactFile, CraftFile, GeometryFile, ImpactLimits, Primitive, Spring, ThermalLimits,
};
use super::parts::{combine_engines, CraftDef, Part};
use super::place::Pose;
use super::ship::{ComponentDef, Hinge, JointDef, PartInfo, ShipDef};
use super::CraftId;
use crate::catalog::{Wall, ROOM_K};
use crate::craft_model::build::{build, Built, BuiltPart};
use crate::craft_model::load::{load_craft, Library};
use crate::craft_model::mount::{Motion, Mount};
use crate::craft_model::network::Owner as NetOwner;
use crate::craft_model::param::{Levels, Params, Value};
use crate::craft_model::types::{Domain, Region};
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
    let (name, pad) = match name.split_once(PAD) {
        Some((name, at)) => (name, Some(at)),
        None => (name, None),
    };
    Some(built(name).and_then(|(b, lib)| {
        let def = craft_def(&b, &lib).map_err(|e| e.join("\n"))?;
        let Some(at) = pad else { return Ok(def) };
        let (part, surface) =
            at.split_once('/').ok_or_else(|| format!("{base:?}: a pad is `{PAD}<part>/<surface>`"))?;
        with_pad(&b, def, part, surface)
    }))
}

/// The id of the build `name` standing on a launch mount held at `part`'s
/// ring `surface` ([`with_pad`]): `model-<name>+pad=<part>/<surface>`.
pub fn pad_id(name: &str, part: &str, surface: &str) -> CraftId {
    CraftId(format!("{PREFIX}{name}{PAD}{part}/{surface}"))
}

/// What marks a build on a pad in its id.
pub const PAD: &str = "+pad=";

/// The launch mount's anchored share (kg), E: ground, not vehicle (it
/// stays when the clamps release; today's pads, `catalog::PadParams`).
pub const PAD_MASS: f64 = 5_000.0;

/// How far the mount's posts reach past the lowest point of the craft
/// below the held ring (m), E: the engines' clearance.
pub const PAD_CLEARANCE: f64 = 0.3;

/// The build's definition `def` standing on a launch mount (audit gap 4;
/// ruling 24's procedural pad, the simplest): four steel posts on a circle
/// of 0.9 × the held ring's radius, from the ring plane to
/// [`PAD_CLEARANCE`] past the lowest point of the craft beyond it, as a
/// ground part ([`PAD_MASS`]) on a `HoldDown` joint to `part` at its ring
/// `surface`. The clamps hold the craft until `ReleaseClamps`; the mount
/// then stays with the ground (`vessel::split`).
pub fn with_pad(b: &Built, mut def: CraftDef, part: &str, surface: &str) -> Result<CraftDef, String> {
    let p = b.part(part).ok_or_else(|| format!("pad: no part {part:?}"))?;
    let bp = &b.parts[p as usize];
    let s =
        bp.surfaces.iter().find(|x| x.name == surface).ok_or_else(|| format!("pad: {part:?} has no {surface:?}"))?;
    let radius = match s.mount {
        Mount::Ring { diameter, .. } | Mount::PartialRing { diameter, .. } => diameter / 2.0,
        _ => return Err(format!("pad: {part:?}.{surface:?} is not a ring")),
    };
    let (c, n) = (bp.pose.point(s.frame.pos), bp.pose.dir(s.frame.normal).normalize());
    let depth = b.primitives.iter().map(|q| reach(&q.shape, c, n)).fold(0.0, f64::max);
    let h = (depth + PAD_CLEARANCE).max(0.5);
    let (u, w) = n.any_orthonormal_pair();
    let material = "stainless-301";
    let skin = Wall::Solid { material: material.into(), thickness: 0.02 }.skin(crate::materials::materials(), None)?;
    let post = (0.08 * radius).clamp(0.03, 0.25);
    let first = def.geometry.primitives.len() as u32;
    for (x, y) in [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)] {
        def.geometry.primitives.push(Primitive {
            name: "hold-down post".into(),
            shape: Shape::Cylinder { base: c + (u * x + w * y) * (0.9 * radius), axis: n * h, radius: post },
            foot: false,
            skin: Some(skin),
            nozzle: false,
        });
    }
    let id = def.parts.len() as u32;
    def.parts.push(Part {
        id,
        name: "pad".into(),
        primitives: (first..first + 4).collect(),
        parent: Some(p),
        dry_mass: PAD_MASS,
        engine: None,
        chute: false,
        interior_specific_heat: None,
        node_max_k: None,
        control: false,
        crew: 0,
        max_load: f64::INFINITY,
    });
    let mut ship = def.ship.as_deref().cloned().unwrap_or_default();
    ship.parts.push(PartInfo {
        id: "pad".into(),
        entry: "launch mount".into(),
        part: id,
        pose: Pose::IDENTITY,
        mass: PAD_MASS,
        derived: PAD_MASS,
        unmodelled: None,
        material: material.into(),
        finish: None,
        ground: true,
        ratings: Default::default(),
        failures: Vec::new(),
    });
    ship.joints.push(JointDef {
        name: "hold-down clamps".into(),
        parent: p,
        child: id,
        kind: JointKind::HoldDown,
        radius,
        allowable: 0.0,
        buckling: 0.0,
        normal: n,
        pos: c,
        energy: 0.0,
        releases: Vec::new(),
        tie: false,
        hinge: None,
    });
    // The launch commit: the clamps let go after the first ignition.
    let release = Stage {
        name: "release".into(),
        key: None,
        actions: vec![super::command::ShipCommand::ReleaseClamps],
        pinned: false,
        abort: false,
    };
    ship.sequence.insert(ship.sequence.len().min(1), release);
    def.ship = Some(Arc::new(ship));
    Ok(def)
}

/// The farthest a shape reaches past the plane through `c` along unit `n`
/// (m; a bound for caps and boxes).
fn reach(shape: &Shape, c: DVec3, n: DVec3) -> f64 {
    let rim = |axis: DVec3, r: f64| {
        let a = axis.normalize_or_zero().dot(n);
        r * (1.0 - a * a).max(0.0).sqrt()
    };
    let ends = |p0: DVec3, p1: DVec3, r0: f64, r1: f64| {
        let ax = p1 - p0;
        ((p0 - c).dot(n) + rim(ax, r0)).max((p1 - c).dot(n) + rim(ax, r1))
    };
    match *shape {
        Shape::Cylinder { base, axis, radius } => ends(base, base + axis, radius, radius),
        Shape::Frustum { base, axis, r_base, r_top } => ends(base, base + axis, r_base, r_top),
        Shape::Strut { from, to, radius } => ends(from, to, radius, radius),
        Shape::SphereCap { center, radius, .. } => (center - c).dot(n) + radius,
        Shape::Box { center, half } => (center - c).dot(n) + (half * n).abs().dot(DVec3::ONE),
    }
}

/// The build `model-<name>` names and its library, or every error found.
pub fn built(name: &str) -> Result<(Built, Library), String> {
    let (file, lib) = if name == "small" {
        let dir = crate::craft_model::small::dir();
        (load_craft(&dir.join("craft.ron")), Library::load(&dir))
    } else {
        let dir = data_dir();
        (load_craft(&dir.join("craft").join(format!("{name}.ron"))), Library::load(&dir))
    };
    let (file, lib) = (file.map_err(|e| e.to_string())?, lib.map_err(|e| e.to_string())?);
    Ok((build(&file, &lib, &Levels::Sandbox).map_err(|e| e.join("\n"))?, lib))
}

/// The craft definition of a build on its library (see the module), or
/// every error found.
pub fn craft_def(b: &Built, lib: &Library) -> Result<CraftDef, Vec<String>> {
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
    if !errors.is_empty() {
        return Err(errors);
    }
    let parts: Vec<Part> = (0..n)
        .map(|i| {
            let primitives: Vec<u32> =
                (0..b.primitives.len() as u32).filter(|&q| b.primitive_part[q as usize] == i as u32).collect();
            (i, primitives)
        })
        .map(|(i, primitives)| Part {
            id: i as u32,
            name: b.parts[i].id.clone(),
            // The interior's heat capacity and limit are its wall's (the
            // skin its shape gave it), as the catalog's parts take theirs.
            interior_specific_heat: wall_skin(b, &primitives).map(|s| s.specific_heat),
            node_max_k: wall_skin(b, &primitives).and_then(|s| s.max_k),
            primitives,
            parent: parent[i],
            dry_mass: b.dry_mass(i as u32),
            engine: None,
            chute: b.parts[i].components.iter().any(|c| c.type_id == "parachute.canopy"),
            control: flight_computer(b, i as u32),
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
    // The tree's joints in part order, then the ties (the joints closing a
    // loop, [`loops`]), each with its separation components, numbered in
    // joint order.
    let tree_joints = (0..n).filter_map(|i| Some((joint_of[i]?, parent[i]?, i as u32, false)));
    let ties = loops(b).into_iter().map(|j| (j, b.joints[j].a.0, b.joints[j].b.0, true));
    let (mut joints, mut components) = (Vec::new(), Vec::new());
    for (j, parent, child, tie) in tree_joints.chain(ties).collect::<Vec<_>>() {
        let Some(mut def) = joint(b, j, parent, child) else { continue };
        def.tie = tie;
        for (part, c) in separation_components(b, lib, j) {
            let bc = &b.parts[part as usize].components[c];
            let energy = bc.values.get("energy").and_then(Value::num);
            def.energy += energy.unwrap_or(0.0);
            let n = components.len() as u32;
            if energy.is_none() {
                def.releases.push(n);
            }
            let r = def.radius.max(0.05);
            components.push(ComponentDef {
                id: format!("{}:{}", b.parts[part as usize].id, bc.name),
                n,
                entry: bc.type_id.clone(),
                part,
                pose: Pose { rot: b.parts[part as usize].pose.rot, pos: def.pos },
                mass: bc.mass,
                envelope: Shape::Cylinder { base: DVec3::new(0.0, 0.0, -0.005), axis: DVec3::Z * 0.01, radius: r },
                power: 0.0,
                priority: Default::default(),
                ratings: Default::default(),
                failures: Vec::new(),
            });
        }
        if !def.releases.is_empty() {
            def.kind = JointKind::Separation { system: SeparationSystem::Pyrotechnic, impulse: 0.0, strength: 1.0 };
        }
        joints.push(def);
    }
    // The interior on the new networks, when they assemble (`craft::interior`;
    // a build whose fluids hold elements the solvers do not run yet flies dry).
    let interior = super::interior::Interior::of(b, lib).ok().map(Arc::new);
    let sequence = default_sequence(b, &joints);
    // The parachutes' packs, each on its part (a piece holding none has
    // nothing to arm); the descent model's spec is the whole build's.
    let spec_chutes = chutes(b);
    let packs = spec_chutes.as_ref().map_or_else(Vec::new, |c| packs(b, c));
    let ship = ShipDef {
        name: b.name.clone(),
        parts: infos,
        components,
        joints,
        interior,
        sequence,
        chutes: packs,
        mechanisms: legs(b),
        ..Default::default()
    };
    let geometry = GeometryFile { skin: super::file::DEFAULT_SKIN, primitives: b.primitives.clone() };
    let mut spec = spec(&b.name);
    spec.dry_mass = parts.iter().map(|p| p.dry_mass).sum();
    if let Some(c) = spec_chutes {
        spec.chute = c;
    }
    if let Some(foot) = foot_spring(b, &spec.contact.foot) {
        spec.contact.foot = foot;
    }
    Ok(CraftDef { spec, geometry, parts, ship: Some(Arc::new(ship)) })
}

/// A build's parachute packs, each on its part with the build's descent
/// spec `spec` (a piece holding none has nothing to arm).
fn packs(b: &Built, spec: &crate::chute::ChuteSpec) -> Vec<super::ship::Owned<crate::chute::ChuteSpec>> {
    (b.parts.iter().enumerate())
        .flat_map(|(i, bp)| bp.components.iter().map(move |c| (i as u32, bp, c)))
        .filter(|(_, _, c)| c.type_id == "parachute.canopy")
        .map(|(i, bp, c)| super::ship::Owned {
            id: format!("{}:{}", bp.id, c.name),
            part: i,
            owner: super::handle::Owner::Part(i),
            item: spec.clone(),
        })
        .collect()
}

/// How fast a landing leg swings out on its hinge when its type states no
/// actuator rate (deg/s, E: a spring-deployed leg's, as the old catalog's
/// test leg's 30°/s).
pub const LEG_RATE_DPS: f64 = 30.0;

/// A build's landing legs as mechanisms (the old runtime's deploy,
/// `craft::configure`, until the vessel moves a build's joints itself): each
/// joint whose articulated hinge moves a `leg.*` part swings it from as
/// built (hanging, 0) to its hinge's range at [`LEG_RATE_DPS`], not
/// retractable, its foot (the leg's `foot` primitive's centre, craft axes)
/// a contact point once out, crushing its core over its `stroke`.
pub fn legs(b: &Built) -> Vec<super::ship::Owned<crate::catalog::Mechanism>> {
    (0..b.joints.len())
        .filter_map(|j| b.articulation(j).map(|a| (j, a)))
        .filter(|(_, a)| a.motion == Motion::Hinge && b.parts[a.moving as usize].type_id.starts_with("leg."))
        .map(|(_, a)| {
            let bp = &b.parts[a.moving as usize];
            let foot = (b.primitives.iter().enumerate())
                .find(|(q, p)| b.primitive_part[*q] == a.moving && p.foot)
                .and_then(|(_, p)| match p.shape {
                    Shape::Cylinder { base, axis, .. } => Some(base + axis * 0.5),
                    _ => None,
                });
            let stroke = bp.value("stroke").and_then(Value::num).unwrap_or(0.0);
            let m = crate::catalog::Mechanism {
                pos: a.point,
                axis: a.axis,
                stowed_deg: 0.0,
                deployed_deg: a.range,
                rate_dps: LEG_RATE_DPS,
                actuator: crate::catalog::Actuator::Spring,
                retractable: false,
                foot,
                stroke,
            };
            super::ship::Owned {
                id: bp.id.clone(),
                part: a.moving,
                owner: super::handle::Owner::Part(a.moving),
                item: m,
            }
        })
        .collect()
}

/// A build's feet as the contact model flies them: its first landing leg's
/// strut stiffness, crush stroke and core plateau as its type derives them
/// (part-laws 2.7), damped at [`LEG_DAMPING`] of critical for its share of
/// its design mass (`design_mass` over `leg_count`), the friction of
/// `generic` (E). `None` without legs.
pub fn foot_spring(b: &Built, generic: &Spring) -> Option<Spring> {
    let leg = b.parts.iter().find(|p| p.type_id.starts_with("leg."))?;
    let n = |k: &str| leg.value(k).and_then(Value::num);
    let k = n("stiffness")?;
    let share = n("design_mass")? / n("leg_count")?.max(1.0);
    let damping = 2.0 * LEG_DAMPING * crate::math::sqrt_pos(k * share);
    Some(Spring { stiffness: k, damping, stroke: n("stroke")?, crush: n("crush")?, ..*generic })
}

/// A landing leg's damping ratio on its design share of mass (E: the old
/// catalog's test gear's ζ ≈ 0.3).
pub const LEG_DAMPING: f64 = 0.3;

/// A build's parachutes as the descent model flies them (`chute::ChuteSpec`;
/// D146: a packed parachute is a component until deployed, then the
/// descent model's canopy at its riser's mount): its `parachute.canopy`
/// components by role, the drogue cluster and the main cluster (the first
/// of each role), each canopy's fields as the type derives them (part-laws
/// 3.8: `cd_area` and `max_load` the whole cluster's), one reefed stage when
/// its `reef_fraction` is under 1. The mount is the main's place (craft
/// axes), the main opens at its `deploy_height`, and the drogue's
/// `deploy_height` (if any) is where the computer, switched to arm by
/// itself, fires them. `None` without a main.
pub fn chutes(b: &Built) -> Option<crate::chute::ChuteSpec> {
    let of = |role: &str| {
        b.parts.iter().find_map(|bp| {
            (bp.components.iter())
                .find(|c| c.type_id == "parachute.canopy" && text(&c.values, "role").as_deref() == Some(role))
                .map(|c| (bp, c))
        })
    };
    let canopy = |c: &crate::craft_model::build::BuiltComponent| {
        let v = |k: &str| c.values.get(k).or_else(|| c.derived.get(k)).and_then(Value::num);
        let reef = v("reef_fraction").unwrap_or(1.0);
        Some(crate::chute::Canopy {
            cd_area: v("cd_area")?,
            diameter: v("diameter")?,
            fill_constant: v("fill_constant")?,
            reefing: if reef < 1.0 {
                vec![crate::chute::Reef { cd_fraction: reef, until: v("reef_time").unwrap_or(0.0) }]
            } else {
                Vec::new()
            },
            deploy_max_q: v("deploy_max_q")?,
            max_load: v("max_load")?,
        })
    };
    let (bp, main) = of("main")?;
    let height = |c: &crate::craft_model::build::BuiltComponent| {
        c.values.get("deploy_height").and_then(Value::num).filter(|&h| h > 0.0)
    };
    let mount = main.place.map_or_else(|| bp.pose.point(DVec3::ZERO), |f| bp.pose.point(f.pos));
    let drogue = of("drogue");
    Some(crate::chute::ChuteSpec {
        mount,
        drogue: drogue.and_then(|(_, c)| canopy(c)),
        main: canopy(main)?,
        main_height: height(main).unwrap_or(0.0),
        drogue_height: drogue.and_then(|(_, c)| height(c)),
    })
}

/// A build's stage sequence until its flight software carries one (D145;
/// E, derived from the build): the stack burns from its lowest engines up.
/// The separation joints (not ties) cut the build into segments; from the
/// segment holding the lowest engine, each segment's engines ignite
/// together (one stage), then each separation joint from it to a segment
/// not yet reached parts (one stage each, lowest first), and so on breadth
/// first. After a segment's ignition, each tie with releases inside it
/// (a fairing's seam) is a jettison stage of its own, which the ascent
/// guidance presses when the air no longer heats what it covers. A
/// segment without engines adds no ignition. Engines are the parts
/// holding a chamber in the Fluids network, named by part id.
pub fn default_sequence(b: &Built, joints: &[JointDef]) -> Vec<Stage> {
    let n = b.parts.len();
    let separation = |j: &JointDef| !j.tie && !j.releases.is_empty();
    let mut seg: Vec<usize> = (0..n).collect();
    fn find(seg: &mut [usize], mut i: usize) -> usize {
        while seg[i] != i {
            seg[i] = seg[seg[i]];
            i = seg[i];
        }
        i
    }
    for j in joints.iter().filter(|j| !separation(j)) {
        let (a, c) = (find(&mut seg, j.parent as usize), find(&mut seg, j.child as usize));
        let (lo, hi) = (a.min(c), a.max(c));
        seg[hi] = lo;
    }
    let roots: Vec<usize> = (0..n).map(|i| find(&mut seg, i)).collect();
    let net = b.network(Domain::Fluids);
    let mut engines: Vec<(f64, u32)> = (net.elements.iter())
        .filter(|e| e.model == "chamber")
        .filter_map(|e| match e.owner {
            NetOwner::Part(p) => Some((b.parts[p as usize].pose.pos.z, p)),
            _ => None,
        })
        .collect();
    engines.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
    engines.dedup_by_key(|e| e.1);
    let Some(&(_, first)) = engines.first() else { return Vec::new() };
    let stage =
        |name: String, actions: Vec<ShipCommand>| Stage { name, key: None, actions, pinned: false, abort: false };
    let (mut stages, mut seen, mut queue) =
        (Vec::new(), vec![roots[first as usize]], VecDeque::from([roots[first as usize]]));
    while let Some(r) = queue.pop_front() {
        let lit: Vec<ShipCommand> = (engines.iter())
            .filter(|(_, p)| roots[*p as usize] == r)
            .map(|(_, p)| ShipCommand::Ignite(b.parts[*p as usize].id.clone()))
            .collect();
        if !lit.is_empty() {
            stages.push(stage("ignition".into(), lit));
        }
        // Its jettisons after its ignition: each tie with releases inside it
        // (a fairing's seam: its halves swing off their hinges).
        for j in joints.iter().filter(|j| j.tie && !j.releases.is_empty()) {
            if roots[j.parent as usize] == r && roots[j.child as usize] == r {
                stages.push(stage(format!("jettison {}", j.name), vec![ShipCommand::Separate(j.name.clone())]));
            }
        }
        let mut out: Vec<(&JointDef, usize)> = (joints.iter().filter(|j| separation(j)))
            .filter_map(|j| {
                let (a, c) = (roots[j.parent as usize], roots[j.child as usize]);
                match (a == r, c == r) {
                    (true, false) => Some((j, c)),
                    (false, true) => Some((j, a)),
                    _ => None,
                }
            })
            .filter(|(_, other)| !seen.contains(other))
            .collect();
        out.sort_by(|x, y| x.0.pos.z.total_cmp(&y.0.pos.z));
        for (j, other) in out {
            if seen.contains(&other) {
                continue;
            }
            seen.push(other);
            queue.push_back(other);
            stages.push(stage(format!("separation {}", j.name), vec![ShipCommand::Separate(j.name.clone())]));
        }
    }
    stages
}

/// Whether part `p` carries the flight computer (D083's control part: the
/// piece a split keeps as the vessel): a `computer.*` component on a part
/// with no engine chamber of its own (an engine's controller sits in its
/// engine). E until the catalogue gives the flight computer its own type
/// (the owner's answer of 2026-12-07; PARTS).
pub fn flight_computer(b: &Built, p: u32) -> bool {
    let engine =
        (b.network(Domain::Fluids).elements.iter()).any(|e| e.model == "chamber" && e.owner == NetOwner::Part(p));
    !engine && b.parts[p as usize].components.iter().any(|c| c.type_id.starts_with("computer."))
}

/// The skin of the wall a part is made of: its first primitive's that has
/// one (a part's walls are of one material; only their thickness varies).
fn wall_skin<'a>(b: &'a Built, primitives: &[u32]) -> Option<&'a super::file::Skin> {
    primitives.iter().find_map(|&q| b.primitives[q as usize].skin.as_ref())
}

/// The built joints that close a loop (a fairing's seam between two halves
/// each on the adapter): flown as ties ([`JointDef::tie`]). The structure's
/// loads are a tree's (D103's exact pass), so a tie carries no load; it
/// holds its two parts in one piece until its releases fire, and its
/// pushers part them then (exterior-physics-audit.md gap 6).
pub fn loops(b: &Built) -> Vec<usize> {
    let (_, joint_of) = tree(b);
    (0..b.joints.len()).filter(|j| !joint_of.contains(&Some(*j))).collect()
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
        Mount::Ring { diameter, .. } | Mount::PartialRing { diameter, .. } | Mount::Articulated { diameter, .. } => {
            diameter / 2.0
        }
        _ => 0.0,
    };
    let (pa, ca) = (wall_allowable(p), wall_allowable(&b.parts[child as usize]));
    // A hinge whose moving side is the child (a clamshell half on its
    // adapter): its axis and range from the build.
    let hinge = b.articulation(j).filter(|a| a.motion == Motion::Hinge && a.moving == child).map(|a| Hinge {
        point: a.point,
        axis: a.axis,
        range: a.range.to_radians(),
    });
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
        energy: 0.0,
        releases: Vec::new(),
        tie: false,
        hinge,
    })
}

/// The separation components of built joint `j`: (part, component index)
/// of each component in a slot on either side's joined surface.
pub fn separation_components(b: &Built, lib: &Library, j: usize) -> Vec<(u32, usize)> {
    let joint = &b.joints[j];
    let mut out = Vec::new();
    for (part, surface) in [joint.a, joint.b] {
        let p = &b.parts[part as usize];
        let (Some(ty), Some(face)) = (lib.parts.get(&p.type_id), p.surfaces.get(surface as usize)) else {
            continue;
        };
        let face = Region::Face(face.name.clone());
        for (c, bc) in p.components.iter().enumerate() {
            if ty.slots.iter().any(|s| s.name == bc.slot && s.region == face) {
                out.push((part, c));
            }
        }
    }
    out
}

/// What separating at built joint `j` cuts (ruling 22, D133): exactly the
/// joint's own elements in every network, its port links and its load
/// path (the loads and thermal contact links): (domain, element index).
pub fn severed(b: &Built, j: usize) -> Vec<(Domain, u32)> {
    let mut out = Vec::new();
    for (d, net) in Domain::ALL.iter().zip(&b.networks) {
        let own = (net.elements.iter().enumerate()).filter(|(_, e)| e.owner == NetOwner::Joint(j as u32));
        out.extend(own.map(|(i, _)| (*d, i as u32)));
    }
    out
}

/// The elements a piece of the build made of `parts` keeps in every
/// network: its parts', their components', and the joints with both sides
/// in it: (domain, element index).
pub fn piece_elements(b: &Built, parts: &[u32]) -> Vec<(Domain, u32)> {
    let inside = |o: NetOwner| match o {
        NetOwner::Part(p) | NetOwner::Component { part: p, .. } => parts.contains(&p),
        NetOwner::Joint(k) => {
            let j = &b.joints[k as usize];
            parts.contains(&j.a.0) && parts.contains(&j.b.0)
        }
    };
    let mut out = Vec::new();
    for (d, net) in Domain::ALL.iter().zip(&b.networks) {
        out.extend((net.elements.iter().enumerate()).filter(|(_, e)| inside(e.owner)).map(|(i, _)| (*d, i as u32)));
    }
    out
}

/// The line load (N/m) a part's wall carries at a ring joint at room
/// temperature: the thickness of the wall that meets the ring (a
/// propellant tank's skirt, a shell's wall, as its shape derived them; else
/// the part's `wall` value) of its `material`. Zero without them (a
/// sandwich fairing, a mass simulator: unrated, never breaks).
fn wall_allowable(p: &BuiltPart) -> f64 {
    let derived = |n: &str| p.shape.derived.get(n).and_then(Value::num);
    let thickness = (derived("skirt_wall").or_else(|| derived("wall")).or_else(|| derived("barrel_wall")))
        .or_else(|| p.values.get("wall").and_then(Value::num));
    let (Some(thickness), Some(material)) = (thickness, text(&p.values, "material")) else {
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
