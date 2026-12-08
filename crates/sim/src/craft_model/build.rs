//! The build: a craft file and a library → every part resolved, shaped and
//! placed, its surfaces and components, the joints with their port pairs,
//! one network per domain and the calibration log (craft-data-model.md
//! sections 5-9). Everything here is derived, never stored (section 8). The
//! placed primitives are today's, so `craft::mesh`, `cells`, `mass` and
//! `volume` run on them unchanged (D136).
//!
//! The steps, each error naming its part, joint or group:
//! 1. values: the design's geometry, its production defaults under the
//!    part's choices (a geometry value there needs a new design, D131),
//!    the part's operational values; every one checked at the field levels;
//! 2. the shape builder; surfaces from the type's rule; slot fills;
//! 3. joints: surfaces free and compatible, ports matched;
//! 4. placement, breadth-first from the first part;
//! 5. networks: part and component elements, routes, joined port pairs;
//!    the thermal and loads graphs from parts, components and joints;
//! 6. calibration targets of designs and groups.

use super::calibration::{Log, Scope};
use super::design::Pick;
use super::file::{CraftFile, PartRef};
use super::load::Library;
use super::mount::{compatible, match_ports, Surface};
use super::network::{Draft, Network, Owner, TermRef};
use super::param::{resolve, Class, Levels, Params};
use super::shape::Shaped;
use super::types::{Domain, PartType, Role};
use crate::craft::file::Primitive;
use crate::craft::place::{attach, Frame, Pose};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// A component inside a built part.
#[derive(Clone, Debug, PartialEq)]
pub struct BuiltComponent {
    pub name: String,
    pub slot: String,
    pub type_id: String,
    /// Its design, or `None` when sized in place (a parametric type).
    pub design: Option<String>,
    pub values: Params,
    /// Dry mass (kg).
    pub mass: f64,
    /// The law or fit that gave its mass.
    pub law: String,
    /// What its law derived (a bottle's radius, a tube's wall).
    pub derived: Params,
    /// Where it sits in its part's frame, and the way it acts (a thruster's
    /// push on the craft), when the fill places it (`design::Fill::at`).
    pub place: Option<Frame>,
}

/// A built part, in its own frame but for `pose`.
#[derive(Clone, Debug, PartialEq)]
pub struct BuiltPart {
    pub id: String,
    pub design: String,
    pub type_id: String,
    /// Every parameter's value: geometry, production and operational.
    pub values: Params,
    /// Its frame in craft axes.
    pub pose: Pose,
    pub shape: Shaped,
    pub surfaces: Vec<Surface>,
    pub components: Vec<BuiltComponent>,
    pub routes: Vec<(String, String)>,
    /// Its shell's and components' derived dry mass (kg).
    pub derived_mass: f64,
}

impl BuiltPart {
    /// A parameter's value, or else one its shape derived (an engine's exit
    /// radius and nozzle length, a tank's walls): what a solver reads.
    pub fn value(&self, key: &str) -> Option<&super::param::Value> {
        self.values.get(key).or_else(|| self.shape.derived.get(key))
    }
}

/// Two joined surfaces: (part, surface) each, and their port pairs.
#[derive(Clone, Debug, PartialEq)]
pub struct BuiltJoint {
    pub a: (u32, u32),
    pub b: (u32, u32),
    pub roll_deg: f64,
    pub ports: Vec<(usize, usize)>,
}

/// A built craft.
#[derive(Clone, Debug, PartialEq)]
pub struct Built {
    pub name: String,
    pub parts: Vec<BuiltPart>,
    pub joints: Vec<BuiltJoint>,
    /// Ports on no joint: (part, surface, port).
    pub open: Vec<(u32, u32, usize)>,
    /// One per domain, in [`Domain::ALL`]'s order.
    pub networks: Vec<Network>,
    pub calibration: Log,
    /// Every part's primitives in craft axes, and the part of each.
    pub primitives: Vec<Primitive>,
    pub primitive_part: Vec<u32>,
    /// What the build could not check, or found doubtful without refusing
    /// (`super::checks`).
    pub warnings: Vec<String>,
}

impl Built {
    pub fn network(&self, d: Domain) -> &Network {
        &self.networks[Domain::ALL.iter().position(|&x| x == d).unwrap_or(0)]
    }

    pub fn part(&self, id: &str) -> Option<u32> {
        self.parts.iter().position(|p| p.id == id).map(|i| i as u32)
    }

    /// Part `p`'s dry mass: derived, times its calibration factor (kg).
    pub fn dry_mass(&self, p: u32) -> f64 {
        self.parts[p as usize].derived_mass * self.calibration.factor(p)
    }

    /// How joint `j` moves, in craft axes, when its surfaces are articulated
    /// and one of them names its axis (a fairing half's hinge, an engine's
    /// gimbal); `None` for a fixed joint. The axis and range are the moving
    /// side's (the part whose surface gives the axis).
    pub fn articulation(&self, j: usize) -> Option<super::mount::Articulation> {
        let joint = self.joints.get(j)?;
        let side =
            [joint.a, joint.b].into_iter().find(|s| self.parts[s.0 as usize].surfaces[s.1 as usize].axis.is_some())?;
        let p = &self.parts[side.0 as usize];
        let surface = &p.surfaces[side.1 as usize];
        let (super::mount::Mount::Articulated { motion, range, stiffness, .. }, Some(axis)) =
            (&surface.mount, surface.axis)
        else {
            return None;
        };
        Some(super::mount::Articulation {
            motion: *motion,
            moving: side.0,
            point: p.pose.point(axis.pos),
            axis: p.pose.dir(axis.normal).normalize(),
            range: *range,
            stiffness: *stiffness,
        })
    }
}

/// Builds `file` from `lib` at `levels`, or lists every error found.
pub fn build(file: &CraftFile, lib: &Library, levels: &Levels) -> Result<Built, Vec<String>> {
    let mut errors = Vec::new();
    let mut parts = Vec::new();
    for (i, r) in file.parts.iter().enumerate() {
        if file.parts[..i].iter().any(|q| q.id == r.id) {
            errors.push(format!("part {:?}: listed twice", r.id));
        } else if let Some(p) = part(r, lib, levels, &mut errors) {
            parts.push(p);
        }
    }
    if parts.is_empty() && errors.is_empty() {
        errors.push("the craft has no parts".into());
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let joints = joints(file, &parts, &mut errors);
    if errors.is_empty() {
        place(&mut parts, &joints, &mut errors);
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let networks = networks(&parts, &joints, lib, &mut errors);
    let mut warnings = Vec::new();
    if let Some(fluids) = networks.iter().find(|n| n.domain == Domain::Fluids) {
        super::checks::feeds(&parts, fluids, &mut errors, &mut warnings);
    }
    let calibration = calibrate(file, lib, &parts, &mut errors);
    let mut primitives = Vec::new();
    let mut primitive_part = Vec::new();
    for (i, p) in parts.iter().enumerate() {
        for prim in &p.shape.primitives {
            match p.pose.shape(&prim.shape) {
                Ok(shape) => {
                    primitives.push(Primitive { shape, ..prim.clone() });
                    primitive_part.push(i as u32);
                }
                Err(e) => errors.push(format!("part {:?}: {e}", p.id)),
            }
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let paired: BTreeSet<(u32, u32, usize)> = (joints.iter())
        .flat_map(|j| j.ports.iter().flat_map(move |&(x, y)| [(j.a.0, j.a.1, x), (j.b.0, j.b.1, y)]))
        .collect();
    let open = (parts.iter().enumerate())
        .flat_map(|(p, part)| {
            (part.surfaces.iter().enumerate())
                .flat_map(move |(s, surf)| (0..surf.ports.len()).map(move |k| (p as u32, s as u32, k)))
        })
        .filter(|k| !paired.contains(k))
        .collect();
    let calibration = calibration.unwrap_or_default();
    Ok(Built {
        name: file.name.clone(),
        parts,
        joints,
        open,
        networks,
        calibration,
        primitives,
        primitive_part,
        warnings,
    })
}

/// Resolves, shapes and fills one part.
fn part(r: &PartRef, lib: &Library, levels: &Levels, errors: &mut Vec<String>) -> Option<BuiltPart> {
    let at = |e: String| format!("part {:?}: {e}", r.id);
    let Some(design) = lib.designs.get(&r.design) else {
        errors.push(at(format!("no design {:?}", r.design)));
        return None;
    };
    let Some(ty) = lib.parts.get(&design.of) else {
        errors.push(at(format!("design {:?} is of {:?}, not a part type", r.design, design.of)));
        return None;
    };
    let before = errors.len();
    let production = design.production.merged(&r.production);
    let (mut values, e) = resolve(&ty.params, &[Class::Geometry], &design.geometry, levels);
    errors.extend(e.into_iter().map(|e| at(format!("design {:?}: geometry: {e}", r.design))));
    for (class, given, what) in
        [(Class::Production, &production.params, "production"), (Class::Operational, &r.operational, "operational")]
    {
        let (v, e) = resolve(&ty.params, &[class], given, levels);
        errors.extend(e.into_iter().map(|e| at(format!("{what}: {e}"))));
        values.extend(v);
    }
    if errors.len() > before {
        return None;
    }
    let shape = match ty.shape.build(&values, crate::materials::materials()) {
        Ok(s) => s,
        Err(e) => {
            errors.push(at(format!("shape: {e}")));
            return None;
        }
    };
    let mut surfaces = Vec::new();
    // Surfaces bind parameters and what the shape derived.
    let mut bound = values.clone();
    bound.extend(shape.derived.iter().map(|(k, v)| (k.clone(), v.clone())));
    for s in ty.surfaces.iter().filter(|s| super::mount::holds(&s.when, &values)) {
        // (surface name, anchor frame): one, or one per `<anchor>.<i>`.
        let places: Vec<(String, Frame)> = if s.each {
            let mut found: Vec<(usize, Frame)> = (shape.anchors.iter())
                .filter_map(|(k, f)| {
                    let i = k.strip_prefix(&s.anchor)?.strip_prefix('.')?.parse().ok()?;
                    Some((i, *f))
                })
                .collect();
            found.sort_by_key(|x| x.0);
            found.into_iter().map(|(i, f)| (format!("{}.{i}", s.name), f)).collect()
        } else if let Some(&frame) = shape.anchors.get(&s.anchor) {
            vec![(s.name.clone(), frame)]
        } else {
            errors.push(at(format!("surface {:?}: the shape gives no anchor {:?}", s.name, s.anchor)));
            continue;
        };
        for (name, frame) in places {
            let mount = s.mount.map(|b| b.num(&bound));
            let live = s.ports.iter().filter(|p| super::mount::holds(&p.when, &values));
            let ports: Result<Vec<_>, _> = live.map(|p| p.resolve(&bound)).collect();
            // The axis anchor: `<axis>` or, on a pattern, `<axis>.<i>`.
            let axis = match &s.axis {
                None => Ok(None),
                Some(a) => {
                    let key = match name.strip_prefix(&s.name).and_then(|i| i.strip_prefix('.')) {
                        Some(i) if s.each => format!("{a}.{i}"),
                        _ => a.clone(),
                    };
                    shape.anchors.get(&key).map(|f| Some(*f)).ok_or(format!("the shape gives no axis anchor {key:?}"))
                }
            };
            match (mount, ports, axis) {
                (Ok(mount), Ok(ports), Ok(axis)) => surfaces.push(Surface { name, frame, mount, ports, axis }),
                (Err(e), ..) | (_, Err(e), _) | (.., Err(e)) => errors.push(at(format!("surface {name:?}: {e}"))),
            }
        }
    }
    let components = components(ty, &production.fills, lib, levels, &at, errors);
    if errors.len() > before {
        return None;
    }
    let derived_mass = shape.shell_mass + components.iter().map(|c| c.mass).sum::<f64>();
    Some(BuiltPart {
        id: r.id.clone(),
        design: r.design.clone(),
        type_id: ty.id.clone(),
        values,
        pose: Pose::IDENTITY,
        shape,
        surfaces,
        components,
        routes: production.routes.unwrap_or_default(),
        derived_mass,
    })
}

/// The slot fills of a part of type `ty` (ruling 14: production choices).
fn components(
    ty: &PartType,
    fills: &BTreeMap<String, Vec<super::design::Fill>>,
    lib: &Library,
    levels: &Levels,
    at: &dyn Fn(String) -> String,
    errors: &mut Vec<String>,
) -> Vec<BuiltComponent> {
    let mut out: Vec<BuiltComponent> = Vec::new();
    for slot in &ty.slots {
        let n = fills.get(&slot.name).map_or(0, Vec::len) as u32;
        if n < slot.min || n > slot.max {
            errors.push(at(format!("slot {:?} holds {n}, it takes {}..={}", slot.name, slot.min, slot.max)));
        }
    }
    for (slot_name, list) in fills {
        let Some(slot) = ty.slots.iter().find(|s| s.name == *slot_name) else {
            errors.push(at(format!("{:?} has no slot {slot_name:?}", ty.id)));
            continue;
        };
        for f in list {
            let at = |e: String| at(format!("component {:?}: {e}", f.name));
            let taken = out.iter().any(|c| c.name == f.name) || ty.elements.iter().any(|e| e.name == f.name);
            if taken || f.name.contains(['.', ':', '/']) {
                errors.push(at("its name is taken or holds '.', ':' or '/'".into()));
                continue;
            }
            let (of, design, values, errs) = match &f.pick {
                Pick::Design(id) => {
                    let Some(d) = lib.designs.get(id) else {
                        errors.push(at(format!("no design {id:?}")));
                        continue;
                    };
                    let Some(ct) = lib.components.get(&d.of) else {
                        errors.push(at(format!("design {id:?} is of {:?}, not a component type", d.of)));
                        continue;
                    };
                    let (mut v, mut e) = resolve(&ct.params, &[Class::Geometry], &d.geometry, levels);
                    let (p, e2) = resolve(&ct.params, &[Class::Production], &d.production.params, levels);
                    let (o, e3) = resolve(&ct.params, &[Class::Operational], &Params::new(), levels);
                    v.extend(p.into_iter().chain(o));
                    e.extend(e2.into_iter().chain(e3));
                    (ct, Some(id.clone()), v, e)
                }
                Pick::Sized { of, params } => {
                    let Some(ct) = lib.components.get(of) else {
                        errors.push(at(format!("no component type {of:?}")));
                        continue;
                    };
                    if ct.make == super::types::Make::Designed {
                        errors.push(at(format!("{of:?} needs a design: it is not sized freely (ruling 2)")));
                        continue;
                    }
                    let all = [Class::Geometry, Class::Production, Class::Operational];
                    let (v, e) = resolve(&ct.params, &all, params, levels);
                    (ct, None, v, e)
                }
            };
            if !errs.is_empty() {
                errors.extend(errs.into_iter().map(&at));
                continue;
            }
            if !slot.fits(of) {
                errors.push(at(format!("a {:?} does not fit slot {:?} (it takes {:?})", of.id, slot.name, slot.fits)));
                continue;
            }
            match of.mass.eval(&values, crate::materials::materials(), &lib.fits) {
                Ok((mass, derived, law)) if mass.is_finite() && mass >= 0.0 => out.push(BuiltComponent {
                    name: f.name.clone(),
                    slot: slot.name.clone(),
                    type_id: of.id.clone(),
                    design,
                    values,
                    mass,
                    law,
                    derived,
                    place: f.at.map(|a| a.frame()),
                }),
                Ok((m, ..)) => errors.push(at(format!("mass {m} is not a mass"))),
                Err(e) => errors.push(at(format!("mass: {e}"))),
            }
        }
    }
    out
}

/// Checks every joint: both surfaces exist and are free, the mounts are
/// compatible, the ports match.
fn joints(file: &CraftFile, parts: &[BuiltPart], errors: &mut Vec<String>) -> Vec<BuiltJoint> {
    let mut out = Vec::new();
    let mut used = BTreeSet::new();
    let find = |(part, surface): &(String, String)| -> Result<(u32, u32), String> {
        let p = parts.iter().position(|p| p.id == *part).ok_or_else(|| format!("no part {part:?}"))?;
        let s = (parts[p].surfaces.iter().position(|s| s.name == *surface))
            .ok_or_else(|| format!("part {part:?} has no surface {surface:?}"))?;
        Ok((p as u32, s as u32))
    };
    for (k, j) in file.joints.iter().enumerate() {
        let at = |e: String| format!("joint {k} ({}.{} to {}.{}): {e}", j.a.0, j.a.1, j.b.0, j.b.1);
        let (a, b) = match (find(&j.a), find(&j.b)) {
            (Ok(a), Ok(b)) => (a, b),
            (Err(e), _) | (_, Err(e)) => {
                errors.push(at(e));
                continue;
            }
        };
        if a.0 == b.0 {
            errors.push(at("a part cannot join itself".into()));
            continue;
        }
        if !used.insert(a) || !used.insert(b) {
            errors.push(at("a surface joins only once".into()));
            continue;
        }
        let (sa, sb) = (&parts[a.0 as usize].surfaces[a.1 as usize], &parts[b.0 as usize].surfaces[b.1 as usize]);
        if let Err(e) = compatible(&sa.mount, &sb.mount) {
            errors.push(at(format!("{e} (an adapter part or a surface-changing component is needed)")));
            continue;
        }
        match match_ports(&sa.ports, &sb.ports, j.roll_deg) {
            Ok(m) => out.push(BuiltJoint { a, b, roll_deg: j.roll_deg, ports: m.pairs }),
            Err(es) => errors.extend(es.into_iter().map(at)),
        }
    }
    out
}

/// Places the parts breadth-first from the first through the joints, and
/// checks that a joint closing a loop meets.
fn place(parts: &mut [BuiltPart], joints: &[BuiltJoint], errors: &mut Vec<String>) {
    let world = |p: &BuiltPart, s: u32| {
        let f = p.surfaces[s as usize].frame;
        Frame { pos: p.pose.point(f.pos), normal: p.pose.dir(f.normal), roll: p.pose.dir(f.roll) }
    };
    let mut placed = vec![false; parts.len()];
    placed[0] = true;
    let mut queue = VecDeque::from([0u32]);
    while let Some(p) = queue.pop_front() {
        for j in joints.iter().filter(|j| j.a.0 == p || j.b.0 == p) {
            let (me, other) = if j.a.0 == p { (j.a, j.b) } else { (j.b, j.a) };
            if placed[other.0 as usize] {
                continue;
            }
            let parent = world(&parts[me.0 as usize], me.1);
            let child = parts[other.0 as usize].surfaces[other.1 as usize].frame;
            parts[other.0 as usize].pose = attach(parent, child, j.roll_deg);
            placed[other.0 as usize] = true;
            queue.push_back(other.0);
        }
    }
    for (i, p) in parts.iter().enumerate() {
        if !placed[i] {
            errors.push(format!("part {:?}: not joined to {:?}", p.id, parts[0].id));
        }
    }
    for (k, j) in joints.iter().enumerate() {
        let (fa, fb) = (world(&parts[j.a.0 as usize], j.a.1), world(&parts[j.b.0 as usize], j.b.1));
        if (fa.pos - fb.pos).length() > 1e-3 || fa.normal.dot(fb.normal) > -0.9999 {
            errors.push(format!("joint {k}: its surfaces do not meet (a loop of joints that does not close)"));
        }
    }
}

/// Every network: elements of parts and components, routes, joined port
/// pairs; the thermal and loads graphs from parts, components and joints.
fn networks(parts: &[BuiltPart], joints: &[BuiltJoint], lib: &Library, errors: &mut Vec<String>) -> Vec<Network> {
    let mut drafts: Vec<Draft> = Domain::ALL.iter().map(|&d| Draft::new(d)).collect();
    let slot = |d: Domain| Domain::ALL.iter().position(|&x| x == d).unwrap_or(0);
    // (part, component, element) → (domain, element index)
    let mut index: BTreeMap<(u32, Option<String>, String), (Domain, u32)> = BTreeMap::new();
    for (pi, p) in parts.iter().enumerate() {
        let pi = pi as u32;
        for e in &lib.parts[&p.type_id].elements {
            let k = drafts[slot(e.domain)].add(
                format!("{}/{}", p.id, e.name),
                Owner::Part(pi),
                &e.model,
                e.role,
                &e.terminals,
            );
            index.insert((pi, None, e.name.clone()), (e.domain, k));
        }
        for (ci, c) in p.components.iter().enumerate() {
            let owner = Owner::Component { part: pi, index: ci as u32 };
            for e in &lib.components[&c.type_id].elements {
                let name = format!("{}:{}/{}", p.id, c.name, e.name);
                let k = drafts[slot(e.domain)].add(name, owner, &e.model, e.role, &e.terminals);
                index.insert((pi, Some(c.name.clone()), e.name.clone()), (e.domain, k));
            }
        }
    }
    // A slot holding exactly one component also names it (a type's ports
    // can name its slots, whatever the fill is called).
    let mut alias: BTreeMap<(u32, String), String> = BTreeMap::new();
    for (pi, p) in parts.iter().enumerate() {
        for c in &p.components {
            if p.components.iter().filter(|x| x.slot == c.slot).count() == 1 {
                alias.insert((pi as u32, c.slot.clone()), c.name.clone());
            }
        }
    }
    let term = |drafts: &[Draft], part: u32, r: &str| -> Result<(Domain, usize), String> {
        let t = TermRef::parse(r)?;
        let by_slot = || {
            let c = alias.get(&(part, t.component.clone()?))?;
            index.get(&(part, Some(c.clone()), t.element.clone()))
        };
        let &(d, k) = (index.get(&(part, t.component.clone(), t.element.clone())))
            .or_else(by_slot)
            .ok_or_else(|| format!("terminal {r:?}: no element {:?}", t.element))?;
        let flat =
            drafts[slot(d)].terminal(k, &t.terminal).ok_or_else(|| format!("terminal {r:?}: no such terminal"))?;
        Ok((d, flat))
    };
    for (pi, p) in parts.iter().enumerate() {
        let at = |e: String| format!("part {:?}: {e}", p.id);
        for (from, to) in &p.routes {
            match (term(&drafts, pi as u32, from), term(&drafts, pi as u32, to)) {
                (Ok((d1, a)), Ok((d2, b))) if d1 == d2 => drafts[slot(d1)].join(a, b),
                (Ok((d1, _)), Ok((d2, _))) => {
                    errors.push(at(format!("route {from} to {to}: a {d1:?} terminal cannot join a {d2:?} one")))
                }
                (Err(e), _) | (_, Err(e)) => errors.push(at(format!("route {from} to {to}: {e}"))),
            }
        }
        for s in &p.surfaces {
            for port in &s.ports {
                let (Some(domain), Some(r)) = (port.kind.domain(), &port.terminal) else { continue };
                match term(&drafts, pi as u32, r) {
                    Ok((d, _)) if d == domain => {}
                    Ok((d, _)) => {
                        errors.push(at(format!("port {:?}: its terminal {r:?} is {d:?}, not {domain:?}", port.name)))
                    }
                    Err(e) => errors.push(at(format!("port {:?}: {e}", port.name))),
                }
            }
        }
    }
    let two = ["a".to_string(), "b".to_string()];
    for (k, j) in joints.iter().enumerate() {
        let (pa, pb) = (&parts[j.a.0 as usize], &parts[j.b.0 as usize]);
        let (sa, sb) = (&pa.surfaces[j.a.1 as usize], &pb.surfaces[j.b.1 as usize]);
        for &(x, y) in &j.ports {
            let (port_a, port_b) = (&sa.ports[x], &sb.ports[y]);
            let (Some(d), Some(ra), Some(rb)) = (port_a.kind.domain(), &port_a.terminal, &port_b.terminal) else {
                continue;
            };
            let (Ok((_, ta)), Ok((_, tb))) = (term(&drafts, j.a.0, ra), term(&drafts, j.b.0, rb)) else { continue };
            let draft = &mut drafts[slot(d)];
            let model = format!("port.{:?}", port_a.kind).to_lowercase();
            let name = format!("{}.{}/{}", pa.id, sa.name, port_a.name);
            let e = draft.add(name, Owner::Joint(k as u32), &model, Role::Link, &two);
            let (la, lb) = (draft.terminal(e, "a").unwrap_or(0), draft.terminal(e, "b").unwrap_or(0));
            draft.join(la, ta);
            draft.join(lb, tb);
        }
    }
    generated(parts, joints, &mut drafts);
    drafts.into_iter().map(Draft::finish).collect()
}

/// The graphs every craft has without declaring them. Thermal (ruling 29):
/// a node per part and per component; a component conducts to its host,
/// parts by contact at their joined surfaces (the cells come in when the
/// thermal network is built on them). Loads (ruling 30): a node per part,
/// a link per mount joint.
fn generated(parts: &[BuiltPart], joints: &[BuiltJoint], drafts: &mut [Draft]) {
    let slot = |d: Domain| Domain::ALL.iter().position(|&x| x == d).unwrap_or(0);
    let two = ["a".to_string(), "b".to_string()];
    let heat = ["heat".to_string()];
    let load = ["load".to_string()];
    let mut part_heat = Vec::new();
    let mut part_load = Vec::new();
    for (pi, p) in parts.iter().enumerate() {
        let owner = Owner::Part(pi as u32);
        let th = &mut drafts[slot(Domain::Thermal)];
        let node = th.add(p.id.clone(), owner, "part", Role::Node, &heat);
        let host = th.terminal(node, "heat").unwrap_or(0);
        part_heat.push(host);
        for (ci, c) in p.components.iter().enumerate() {
            let owner = Owner::Component { part: pi as u32, index: ci as u32 };
            let n = th.add(format!("{}:{}", p.id, c.name), owner, "component", Role::Node, &heat);
            let l = th.add(format!("{}:{}/mount", p.id, c.name), owner, "mount", Role::Link, &two);
            let (cn, la, lb) = (th.terminal(n, "heat"), th.terminal(l, "a"), th.terminal(l, "b"));
            if let (Some(cn), Some(la), Some(lb)) = (cn, la, lb) {
                th.join(la, host);
                th.join(lb, cn);
            }
        }
        let ld = &mut drafts[slot(Domain::Loads)];
        let node = ld.add(p.id.clone(), owner, "part", Role::Node, &load);
        part_load.push(ld.terminal(node, "load").unwrap_or(0));
    }
    for (k, j) in joints.iter().enumerate() {
        let (pa, pb) = (&parts[j.a.0 as usize], &parts[j.b.0 as usize]);
        let name =
            format!("{}.{}~{}.{}", pa.id, pa.surfaces[j.a.1 as usize].name, pb.id, pb.surfaces[j.b.1 as usize].name);
        let owner = Owner::Joint(k as u32);
        let mount = format!("joint.{}", pa.surfaces[j.a.1 as usize].mount.name()).replace(' ', "_");
        for (d, ends, model) in
            [(Domain::Thermal, &part_heat, "contact".to_string()), (Domain::Loads, &part_load, mount)]
        {
            let draft = &mut drafts[slot(d)];
            let e = draft.add(name.clone(), owner, &model, Role::Link, &two);
            if let (Some(la), Some(lb)) = (draft.terminal(e, "a"), draft.terminal(e, "b")) {
                draft.join(la, ends[j.a.0 as usize]);
                draft.join(lb, ends[j.b.0 as usize]);
            }
        }
    }
}

/// The calibration log: each part's design's targets, each group's.
fn calibrate(file: &CraftFile, lib: &Library, parts: &[BuiltPart], errors: &mut Vec<String>) -> Option<Log> {
    let mut targets = Vec::new();
    for (pi, p) in parts.iter().enumerate() {
        for t in &lib.designs[&p.design].targets {
            targets.push((Scope::Part(p.id.clone()), t.clone(), vec![pi as u32]));
        }
    }
    for (name, g) in &file.groups {
        let mut members = Vec::new();
        for id in &g.parts {
            match parts.iter().position(|p| p.id == *id) {
                Some(i) => members.push(i as u32),
                None => errors.push(format!("group {name:?}: no part {id:?}")),
            }
        }
        for (i, t) in g.targets.iter().enumerate() {
            match t.validate() {
                Ok(()) => targets.push((Scope::Group(name.clone()), t.clone(), members.clone())),
                Err(e) => errors.push(format!("group {name:?}: targets[{i}].{e}")),
            }
        }
    }
    let derived: Vec<f64> = parts.iter().map(|p| p.derived_mass).collect();
    match Log::of(targets, &derived) {
        Ok(log) => Some(log),
        Err(es) => {
            errors.extend(es);
            None
        }
    }
}
