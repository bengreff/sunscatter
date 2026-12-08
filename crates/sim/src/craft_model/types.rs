//! Part types and component types (D130; craft-data-model.md sections 1,
//! 2, 6, 12). A type is data that composes a few Rust building blocks
//! (ruling 3): a shape builder ([`super::shape::Builder`]), parameters,
//! surfaces, slots for components, network elements, failure modes. A new
//! type is data; new physics or new hand-built geometry is code.

use super::laws::Mass;
use super::mount::{Bind, SurfaceSpec};
use super::param::{ParamSpec, Params};
use super::shape::Builder;
use serde::{Deserialize, Serialize};

/// The system networks (D133), in ruling 31's solve order (the engine
/// tables sit between fluids and thermal; they are not a network).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Domain {
    Data,
    Power,
    Fluids,
    Thermal,
    Loads,
}

impl Domain {
    pub const ALL: [Domain; 5] = [Domain::Data, Domain::Power, Domain::Fluids, Domain::Thermal, Domain::Loads];
}

/// What an element is to its network: a node has state (a tank's volume,
/// a bus, a computer); a link joins two terminals (a line, a valve, a pump,
/// a wire, a switch).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    Node,
    Link,
}

/// One network element a part or component brings (its memberships,
/// section 6): the network, its role, the behaviour model that will run it
/// and its terminals (a link has two).
// The model is a name until PHYSICS settles the element kinds
// (brief-physics.md); nothing checks it against code yet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ElementSpec {
    pub name: String,
    pub domain: Domain,
    pub role: Role,
    pub model: String,
    pub terminals: Vec<String>,
}

/// Where in a part a slot's components sit (ruling 14).
// OPEN(16.16): the slot table is a proposal; regions are names until the
// auto-placer comes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Region {
    Volume,
    Wall,
    Dome,
    /// On a surface (a separation component).
    Face(String),
}

/// A component slot of a part type: which component types fit (ids, or
/// `family.*`), where, and how many.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SlotSpec {
    pub name: String,
    pub fits: Vec<String>,
    pub region: Region,
    #[serde(default)]
    pub min: u32,
    pub max: u32,
}

impl SlotSpec {
    /// Whether a component of type `ty` fits this slot.
    pub fn fits(&self, ty: &ComponentType) -> bool {
        self.fits.iter().any(|f| *f == ty.id || f.strip_suffix(".*").is_some_and(|family| family == ty.family))
    }
}

/// A failure mode's kind (ruling 35 declares the breakup per kind).
// OPEN(16.16): burst, buckle, melt and fatigue are the TYPE table's
// proposal; the breakup data and the starting cell (16.17) come later.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModeKind {
    Burst,
    Buckle,
    Melt,
    Fatigue,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FailureSpec {
    pub name: String,
    pub kind: ModeKind,
}

/// Whether a component is sized freely or needs a design (ruling 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Make {
    /// Lines, valves, sensors, battery packs, heaters: sized freely once
    /// their node is known.
    Parametric,
    /// Turbopumps, flight computers, radios: designed or bought.
    Designed,
}

/// A component's envelope in its host (its placement, CG and fit).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Envelope {
    Box { x: Bind<f64>, y: Bind<f64>, z: Bind<f64> },
    Cylinder { radius: Bind<f64>, length: Bind<f64> },
    Sphere { radius: Bind<f64> },
}

impl Envelope {
    /// Its volume (m³) at `values`.
    pub fn volume(&self, values: &Params) -> Result<f64, String> {
        use crate::math::PI;
        Ok(match self {
            Envelope::Box { x, y, z } => x.num(values)? * y.num(values)? * z.num(values)?,
            Envelope::Cylinder { radius, length } => {
                let r = radius.num(values)?;
                PI * r * r * length.num(values)?
            }
            Envelope::Sphere { radius } => {
                let r = radius.num(values)?;
                4.0 / 3.0 * PI * r * r * r
            }
        })
    }
}

/// A part type (section 1's Type level; spec section 12's outline).
// OPEN(16.16): not yet here: recipe template, design-program model, size
// limits (a class's sanity cap is its size range's top), broken state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartType {
    pub id: String,
    pub family: String,
    /// The modding boundary sits at id, family and version (answer 56).
    pub version: u32,
    /// The science nodes it needs (rulings 15, 20).
    #[serde(default)]
    pub nodes: Vec<String>,
    pub shape: Builder,
    pub params: Vec<ParamSpec>,
    pub surfaces: Vec<SurfaceSpec>,
    #[serde(default)]
    pub slots: Vec<SlotSpec>,
    /// Its own network elements (a tank's compartments, an engine's chamber).
    #[serde(default)]
    pub elements: Vec<ElementSpec>,
    #[serde(default)]
    pub failures: Vec<FailureSpec>,
}

/// A component type: a part type without the shape builder and surfaces
/// (section 6), with an envelope, a mass and whether it needs a design.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentType {
    pub id: String,
    pub family: String,
    pub version: u32,
    #[serde(default)]
    pub nodes: Vec<String>,
    pub make: Make,
    pub params: Vec<ParamSpec>,
    pub envelope: Envelope,
    /// Its dry mass (kg): a physics law, a fitted correlation (answers 6,
    /// 41), or (the first fixture) a parameter the design labels.
    pub mass: Mass,
    #[serde(default)]
    pub elements: Vec<ElementSpec>,
    #[serde(default)]
    pub failures: Vec<FailureSpec>,
    /// It can be dropped, leaving a lump-of-mass debris object (ruling 18).
    #[serde(default)]
    pub jettisonable: bool,
}

fn unique<'a>(what: &str, names: impl Iterator<Item = &'a str>) -> Result<(), String> {
    let mut seen = std::collections::BTreeSet::new();
    for n in names {
        if n.is_empty() {
            return Err(format!("{what}: a name is empty"));
        }
        if !seen.insert(n) {
            return Err(format!("{what}: {n:?} is listed twice"));
        }
    }
    Ok(())
}

fn check_params(params: &[ParamSpec]) -> Result<(), String> {
    unique("params", params.iter().map(|p| p.name.as_str()))?;
    for p in params {
        p.validate().map_err(|e| format!("params.{e}"))?;
    }
    Ok(())
}

fn check_elements(elements: &[ElementSpec]) -> Result<(), String> {
    unique("elements", elements.iter().map(|e| e.name.as_str()))?;
    for e in elements {
        let at = |m: String| format!("elements.{}: {m}", e.name);
        if e.name.contains(['.', ':', '/']) {
            return Err(at("a name cannot hold '.', ':' or '/'".into()));
        }
        unique("terminals", e.terminals.iter().map(String::as_str)).map_err(at)?;
        if e.role == Role::Link && e.terminals.len() != 2 {
            return Err(at(format!("a link has two terminals, not {}", e.terminals.len())));
        }
        if e.terminals.is_empty() {
            return Err(at("it has no terminal".into()));
        }
        if e.domain == Domain::Loads {
            return Err(at("the loads graph is built from parts and joints (ruling 30), not declared".into()));
        }
    }
    Ok(())
}

/// A condition must name a word parameter of the type, and words it can take.
fn check_when(what: &str, when: &Option<super::mount::When>, params: &[ParamSpec]) -> Result<(), String> {
    let Some(w) = when else { return Ok(()) };
    let Some(p) = params.iter().find(|p| p.name == w.param) else {
        return Err(format!("{what}: no parameter {:?}", w.param));
    };
    match &p.kind {
        super::param::Kind::Choice(words) => match w.is.iter().find(|x| !words.contains(x)) {
            Some(x) => Err(format!("{what}: {:?} is not one of {:?}", x, words)),
            None => Ok(()),
        },
        _ => Err(format!("{what}: {:?} is not a choice", w.param)),
    }
}

/// Surface names are unique, except two specs whose conditions on one
/// parameter cannot both hold (one type, two layouts).
fn exclusive_names(surfaces: &[SurfaceSpec]) -> Result<(), String> {
    for (i, a) in surfaces.iter().enumerate() {
        if a.name.is_empty() {
            return Err("surfaces: a name is empty".into());
        }
        for b in &surfaces[..i] {
            if a.name != b.name {
                continue;
            }
            let apart = match (&a.when, &b.when) {
                (Some(x), Some(y)) => x.param == y.param && !x.is.iter().any(|w| y.is.contains(w)),
                _ => false,
            };
            if !apart {
                return Err(format!("surfaces: {:?} is listed twice (conditions that can both hold)", a.name));
            }
        }
    }
    Ok(())
}

/// Checks that every parameter a binding names is a parameter of `params`
/// or a value the type's law derives (`derived`).
fn check_bind(what: &str, b: &Bind<f64>, params: &[ParamSpec], derived: &[&str]) -> Result<(), String> {
    match b {
        Bind::Lit(x) if !x.is_finite() => Err(format!("{what}: {x} is not finite")),
        Bind::Param(p) if !params.iter().any(|s| s.name == *p) && !derived.contains(&p.as_str()) => {
            Err(format!("{what}: no parameter {p:?}"))
        }
        _ => Ok(()),
    }
}

impl PartType {
    /// Checks the type itself; the error names the field.
    pub fn validate(&self) -> Result<(), String> {
        if self.id.is_empty() || self.family.is_empty() {
            return Err("id and family must not be empty".into());
        }
        check_params(&self.params)?;
        for need in self.shape.needs() {
            if !self.params.iter().any(|p| p.name == *need) {
                return Err(format!("shape: the {:?} builder needs a parameter {need:?}", self.shape));
            }
        }
        exclusive_names(&self.surfaces)?;
        for s in &self.surfaces {
            let what = format!("surfaces.{}", s.name);
            let out = self.shape.outputs();
            check_when(&format!("{what}.when"), &s.when, &self.params)?;
            if s.axis.is_some() && !matches!(s.mount, super::mount::Mount::Articulated { .. }) {
                return Err(format!("{what}.axis: only an articulated surface has an axis"));
            }
            for p in &s.ports {
                check_when(&format!("{what}.ports.{}.when", p.name), &p.when, &self.params)?;
            }
            s.mount.map(|b| check_bind(&format!("{what}.mount"), b, &self.params, out).map(|_| 0.0))?;
            unique(&format!("{what}.ports"), s.ports.iter().map(|p| p.name.as_str()))?;
            for p in &s.ports {
                check_bind(&format!("{what}.ports.{}.offset", p.name), &p.offset, &self.params, out)?;
                if let Some(Bind::Param(m)) = &p.medium {
                    if !self.params.iter().any(|s| s.name == *m) {
                        return Err(format!("{what}.ports.{}.medium: no parameter {m:?}", p.name));
                    }
                }
            }
        }
        unique("slots", self.slots.iter().map(|s| s.name.as_str()))?;
        for s in &self.slots {
            if s.min > s.max || s.max == 0 || s.fits.is_empty() {
                return Err(format!("slots.{}: needs 0 <= min <= max, max > 0 and a type that fits", s.name));
            }
        }
        check_elements(&self.elements)
    }
}

impl ComponentType {
    /// Checks the type itself; the error names the field.
    pub fn validate(&self) -> Result<(), String> {
        if self.id.is_empty() || self.family.is_empty() {
            return Err("id and family must not be empty".into());
        }
        check_params(&self.params)?;
        for p in self.mass.reads() {
            if !self.params.iter().any(|s| s.name == p) {
                return Err(format!("mass: needs a parameter {p:?}"));
            }
        }
        let out = self.mass.outputs();
        let bind = |what: &str, b: &Bind<f64>| check_bind(&format!("envelope.{what}"), b, &self.params, out);
        match &self.envelope {
            Envelope::Box { x, y, z } => {
                bind("x", x)?;
                bind("y", y)?;
                bind("z", z)?;
            }
            Envelope::Cylinder { radius, length } => {
                bind("radius", radius)?;
                bind("length", length)?;
            }
            Envelope::Sphere { radius } => bind("radius", radius)?,
        }
        check_elements(&self.elements)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn component(id: &str, family: &str) -> ComponentType {
        ComponentType {
            id: id.into(),
            family: family.into(),
            version: 1,
            nodes: vec![],
            make: Make::Parametric,
            params: vec![],
            envelope: Envelope::Sphere { radius: Bind::Lit(0.1) },
            mass: Mass::Lit(1.0),
            elements: vec![],
            failures: vec![],
            jettisonable: false,
        }
    }

    /// The fit rule: a slot takes the type ids it lists and every type of a
    /// family it lists as `family.*`.
    #[test]
    fn slot_fit() {
        let slot = SlotSpec {
            name: "valves".into(),
            fits: vec!["valve.*".into(), "regulator.pressure".into()],
            region: Region::Volume,
            min: 0,
            max: 4,
        };
        let cases = [
            (component("valve.ball", "valve"), true),
            (component("valve.poppet", "valve"), true),
            (component("regulator.pressure", "regulator"), true),
            (component("regulator.dome", "regulator"), false),
            (component("valveless", "line"), false),
            (component("line.tube_rigid", "line"), false),
        ];
        for (c, ok) in cases {
            assert_eq!(slot.fits(&c), ok, "{}", c.id);
        }
    }

    #[test]
    fn element_rules() {
        let e = |role, terminals: &[&str], domain| ElementSpec {
            name: "e".into(),
            domain,
            role,
            model: "m".into(),
            terminals: terminals.iter().map(|t| t.to_string()).collect(),
        };
        assert!(check_elements(&[e(Role::Link, &["in", "out"], Domain::Fluids)]).is_ok());
        assert!(check_elements(&[e(Role::Link, &["in"], Domain::Fluids)]).unwrap_err().contains("two terminals"));
        assert!(check_elements(&[e(Role::Node, &["a", "a"], Domain::Power)]).unwrap_err().contains("twice"));
        assert!(check_elements(&[e(Role::Node, &["a"], Domain::Loads)]).unwrap_err().contains("loads graph"));
        assert!(check_elements(&[e(Role::Node, &[], Domain::Data)]).unwrap_err().contains("no terminal"));
    }
}
