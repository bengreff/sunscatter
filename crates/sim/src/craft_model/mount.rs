//! Mounting surfaces, mount kinds and ports (D132; craft-data-model.md
//! section 5).
//!
//! Every part type defines its surfaces, each with a mount kind. Compatible
//! surfaces attach directly, a bolted joint implied ([`compatible`]: the
//! same kind and the same size within tolerance, ruling 12). Ports live on
//! surfaces (ruling 13): joining two surfaces joins their matching ports
//! ([`match_ports`]), and fluid, power and data cross a part boundary only
//! there.

use super::param::{Params, Value};
use super::types::Domain;
use crate::craft::place::Frame;
use serde::{Deserialize, Serialize};

/// Two sizes whose difference is at most this share of the larger are the
/// same size (today's stack-mount tolerance, `craft::build::SIZE_TOLERANCE`).
// OPEN(16.5): the size tolerances are not set.
pub const SIZE_TOLERANCE: f64 = 0.01;

/// A ring's bolt-load class: for compatibility only; the real rating comes
/// from the computed load path (ruling 21).
// OPEN(16.5): the numbers (L1 up to 20 kN/m, L2 60, L3 150) are a
// proposal and nothing here reads them; a ring needs the same class.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum LoadClass {
    L1,
    L2,
    L3,
}

/// How an articulated surface moves (ruling 19).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Motion {
    Hinge,
    Gimbal,
    Slider,
}

/// A value given in data, or bound to one of the part's parameters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Bind<T> {
    Lit(T),
    Param(String),
}

impl Bind<f64> {
    /// The number, from `values` if bound.
    pub fn num(&self, values: &Params) -> Result<f64, String> {
        match self {
            Bind::Lit(x) => Ok(*x),
            Bind::Param(p) => match values.get(p) {
                Some(Value::Num(x)) => Ok(*x),
                Some(Value::Text(_)) => Err(format!("parameter {p:?} is a word, not a number")),
                None => Err(format!("no parameter {p:?}")),
            },
        }
    }
}

impl Bind<String> {
    /// The word, from `values` if bound.
    pub fn text(&self, values: &Params) -> Result<String, String> {
        match self {
            Bind::Lit(s) => Ok(s.clone()),
            Bind::Param(p) => match values.get(p) {
                Some(Value::Text(s)) => Ok(s.clone()),
                Some(Value::Num(_)) => Err(format!("parameter {p:?} is a number, not a word")),
                None => Err(format!("no parameter {p:?}")),
            },
        }
    }
}

/// A mount kind and its size (rulings 12, 19, 25). `N` is `f64` on a built
/// surface and [`Bind<f64>`] in a type's data.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Mount<N> {
    /// A ring of a diameter (m) and a bolt-load class.
    Ring {
        diameter: N,
        class: LoadClass,
    },
    /// An arc of a ring (fairing halves).
    PartialRing {
        diameter: N,
        arc_deg: N,
    },
    /// A line joint along an edge (m), with its own release components.
    Seam {
        length: N,
    },
    /// A radial hard point of a rated force (N).
    HardPoint {
        rated_force: N,
    },
    TrussNode,
    /// A docking standard by name.
    Docking(String),
    /// A payload-adapter standard by name (a bolt circle).
    PayloadAdapter(String),
    /// A hinge, gimbal or slider: its interface diameter (m), its range (deg
    /// or m) and stiffness. D103's mechanisms become these.
    Articulated {
        motion: Motion,
        diameter: N,
        range: N,
        stiffness: N,
    },
}

/// A built surface's mount.
pub type MountKind = Mount<f64>;

impl<N> Mount<N> {
    /// The kind's name, for messages and network models.
    pub fn name(&self) -> &'static str {
        match self {
            Mount::Ring { .. } => "ring",
            Mount::PartialRing { .. } => "partial ring",
            Mount::Seam { .. } => "seam",
            Mount::HardPoint { .. } => "hard point",
            Mount::TrussNode => "truss node",
            Mount::Docking(_) => "docking",
            Mount::PayloadAdapter(_) => "payload adapter",
            Mount::Articulated { .. } => "articulated",
        }
    }

    /// The same kind with every size mapped through `f`.
    pub fn map<M>(&self, mut f: impl FnMut(&N) -> Result<M, String>) -> Result<Mount<M>, String> {
        Ok(match self {
            Mount::Ring { diameter, class } => Mount::Ring { diameter: f(diameter)?, class: *class },
            Mount::PartialRing { diameter, arc_deg } => {
                Mount::PartialRing { diameter: f(diameter)?, arc_deg: f(arc_deg)? }
            }
            Mount::Seam { length } => Mount::Seam { length: f(length)? },
            Mount::HardPoint { rated_force } => Mount::HardPoint { rated_force: f(rated_force)? },
            Mount::TrussNode => Mount::TrussNode,
            Mount::Docking(s) => Mount::Docking(s.clone()),
            Mount::PayloadAdapter(s) => Mount::PayloadAdapter(s.clone()),
            Mount::Articulated { motion, diameter, range, stiffness } => Mount::Articulated {
                motion: *motion,
                diameter: f(diameter)?,
                range: f(range)?,
                stiffness: f(stiffness)?,
            },
        })
    }
}

fn same_size(what: &str, x: f64, y: f64) -> Result<(), String> {
    if (x - y).abs() <= SIZE_TOLERANCE * x.abs().max(y.abs()) {
        Ok(())
    } else {
        Err(format!("{what} {x} and {y} differ by more than {} %", SIZE_TOLERANCE * 100.0))
    }
}

/// Whether two surfaces can join directly (ruling 12): the same kind and the
/// same size within [`SIZE_TOLERANCE`]. Anything else needs an adapter part
/// or a surface-changing component; the error says why.
pub fn compatible(a: &MountKind, b: &MountKind) -> Result<(), String> {
    use Mount::*;
    match (a, b) {
        (Ring { diameter: d1, class: c1 }, Ring { diameter: d2, class: c2 }) => {
            same_size("ring diameters", *d1, *d2)?;
            if c1 == c2 {
                Ok(())
            } else {
                Err(format!("ring load classes {c1:?} and {c2:?} differ"))
            }
        }
        (PartialRing { diameter: d1, arc_deg: a1 }, PartialRing { diameter: d2, arc_deg: a2 }) => {
            same_size("partial-ring diameters", *d1, *d2)?;
            same_size("partial-ring arcs", *a1, *a2)
        }
        (Seam { length: l1 }, Seam { length: l2 }) => same_size("seam lengths", *l1, *l2),
        (HardPoint { rated_force: f1 }, HardPoint { rated_force: f2 }) => same_size("hard-point ratings", *f1, *f2),
        (TrussNode, TrussNode) => Ok(()),
        (Docking(s1), Docking(s2)) | (PayloadAdapter(s1), PayloadAdapter(s2)) => {
            if s1 == s2 {
                Ok(())
            } else {
                Err(format!("standards {s1:?} and {s2:?} differ"))
            }
        }
        (Articulated { motion: m1, diameter: d1, .. }, Articulated { motion: m2, diameter: d2, .. }) => {
            if m1 != m2 {
                return Err(format!("a {m1:?} cannot join a {m2:?}"));
            }
            // OPEN(16.4): which side's range and stiffness the joint takes,
            // and ports across a moving joint.
            same_size("articulated interface diameters", *d1, *d2)
        }
        _ => Err(format!("a {} surface cannot join a {} surface", a.name(), b.name())),
    }
}

/// What a port carries.
// OPEN(16.19): the proposal lists an umbilical as a fifth kind; here it is
// a flag (ruling 13: an umbilical is a port a component severs), so an
// umbilical still says what it carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum PortKind {
    Fluid,
    Power,
    Data,
    /// A mechanical linkage: joins no network.
    Mechanical,
}

impl PortKind {
    /// The network a joined pair of these ports links.
    pub fn domain(self) -> Option<Domain> {
        match self {
            PortKind::Fluid => Some(Domain::Fluids),
            PortKind::Power => Some(Domain::Power),
            PortKind::Data => Some(Domain::Data),
            PortKind::Mechanical => None,
        }
    }
}

fn no_offset() -> Bind<f64> {
    Bind::Lit(0.0)
}

/// A condition on a part's values: the word parameter `param` is one of
/// `is`. A surface or a port with one exists only where it holds, so one type
/// offers several layouts by a choice (a fairing's hinged or ringed base, a
/// power port when the design carries a harness).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct When {
    pub param: String,
    pub is: Vec<String>,
}

impl When {
    /// Whether it holds for `values` (a missing or numeric parameter: no).
    pub fn holds(&self, values: &Params) -> bool {
        values.get(&self.param).and_then(Value::text).is_some_and(|v| self.is.iter().any(|w| w == v))
    }
}

/// Whether an optional condition holds (none: always).
pub fn holds(when: &Option<When>, values: &Params) -> bool {
    when.as_ref().is_none_or(|w| w.holds(values))
}

/// A port on a type's surface.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PortSpec {
    pub name: String,
    pub kind: PortKind,
    /// What it carries: a fluid id, a bus standard (`None`: anything).
    #[serde(default)]
    pub medium: Option<Bind<String>>,
    /// Its place on the surface: the angle about the surface's outward
    /// normal from its roll reference (right-handed, deg) and the distance
    /// from its centre (m).
    #[serde(default)]
    pub clock_deg: f64,
    #[serde(default = "no_offset")]
    pub offset: Bind<f64>,
    /// The terminal it joins inside the part (`network::TermRef`): `None`
    /// only for a mechanical port.
    #[serde(default)]
    pub terminal: Option<String>,
    /// A component on the surface severs it (ruling 13).
    #[serde(default)]
    pub umbilical: bool,
    /// The port exists only where this holds.
    #[serde(default)]
    pub when: Option<When>,
}

/// A surface of a type: where (an anchor the shape builder gives), its
/// mount kind with sizes bound to parameters, its ports.
// OPEN(16.3): concentric surfaces at one station need two specs on one
// anchor, which this allows; nothing checks their radius bands yet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SurfaceSpec {
    pub name: String,
    pub anchor: String,
    pub mount: Mount<Bind<f64>>,
    #[serde(default)]
    pub ports: Vec<PortSpec>,
    /// One surface per anchor `<anchor>.<i>` the shape gives, named
    /// `<name>.<i>` (a pattern: an engine mount per engine).
    #[serde(default)]
    pub each: bool,
    /// The surface exists only where this holds (two specs may share a name
    /// when their conditions on one parameter exclude each other).
    #[serde(default)]
    pub when: Option<When>,
    /// An articulated surface's axis: the anchor (`<axis>.<i>` with `each`)
    /// whose point is on the axis and whose normal is the axis, a positive
    /// turn right-handed about it, from 0 (as built) to the mount's range
    /// ([`Articulation`]).
    #[serde(default)]
    pub axis: Option<String>,
}

/// How an articulated joint moves, in craft axes (the data the flight side
/// reads, `super::build::Built::articulation`): about `axis` through
/// `point`, a positive turn right-handed, from 0 (as built) to `range` (deg
/// for a hinge or gimbal, m for a slider), with `stiffness` against it (N·m
/// per rad or N per m; 0: free). `moving` is the part that turns (the side
/// whose surface names the axis): the rest of the craft holds the other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Articulation {
    pub motion: Motion,
    pub moving: u32,
    pub point: glam::DVec3,
    pub axis: glam::DVec3,
    pub range: f64,
    pub stiffness: f64,
}

/// A built port.
#[derive(Clone, Debug, PartialEq)]
pub struct Port {
    pub name: String,
    pub kind: PortKind,
    pub medium: Option<String>,
    pub clock_deg: f64,
    pub offset: f64,
    pub terminal: Option<String>,
    pub umbilical: bool,
}

/// A built surface, in its part's frame (its normal points out of the part).
#[derive(Clone, Debug, PartialEq)]
pub struct Surface {
    pub name: String,
    pub frame: Frame,
    pub mount: MountKind,
    pub ports: Vec<Port>,
    /// An articulated surface's axis (its point and its normal, the axis),
    /// in its part's frame.
    pub axis: Option<Frame>,
}

impl PortSpec {
    /// The port with its bindings read from `values`.
    pub fn resolve(&self, values: &Params) -> Result<Port, String> {
        let at = |e: String| format!("port {:?}: {e}", self.name);
        let medium = self.medium.as_ref().map(|m| m.text(values)).transpose().map_err(at)?;
        let offset = self.offset.num(values).map_err(at)?;
        if !(offset.is_finite() && offset >= 0.0 && self.clock_deg.is_finite()) {
            return Err(at(format!("its place ({} deg, {offset} m) is not a place", self.clock_deg)));
        }
        if self.terminal.is_none() && self.kind != PortKind::Mechanical {
            return Err(at(format!("a {:?} port needs a terminal", self.kind)));
        }
        Ok(Port {
            name: self.name.clone(),
            kind: self.kind,
            medium,
            clock_deg: self.clock_deg,
            offset,
            terminal: self.terminal.clone(),
            umbilical: self.umbilical,
        })
    }
}

/// Two ports' places agree to this (deg about the normal, m from the centre).
// OPEN(16.19): port matching is a proposal; these tolerances are not set.
pub const PORT_ANGLE_TOLERANCE_DEG: f64 = 0.5;
pub const PORT_OFFSET_TOLERANCE: f64 = 0.005;

/// Whether port `a` on one surface and port `b` on the surface joined to it
/// sit at the same place. The faces meet mirrored: with the joint turned
/// `roll_deg` (as `craft::place::attach` turns the second part), `a`'s angle
/// plus `b`'s plus the roll is a whole turn. Ports at the centre meet at
/// any angle.
pub fn same_place(a: &Port, b: &Port, roll_deg: f64) -> bool {
    if (a.offset - b.offset).abs() > PORT_OFFSET_TOLERANCE {
        return false;
    }
    if a.offset <= PORT_OFFSET_TOLERANCE {
        return true;
    }
    let s = (a.clock_deg + b.clock_deg + roll_deg).rem_euclid(360.0);
    s.min(360.0 - s) <= PORT_ANGLE_TOLERANCE_DEG
}

/// The ports of two joined surfaces, paired.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Matched {
    /// (port of `a`, port of `b`).
    pub pairs: Vec<(usize, usize)>,
    /// Ports left open on each side (capped; a ground umbilical's is OPEN(16.7)).
    pub open_a: Vec<usize>,
    pub open_b: Vec<usize>,
}

/// Pairs the ports of surfaces `a` and `b` joined with `roll_deg`: matching
/// means the same kind and medium at the same place (ruling 13). Two ports
/// at one place that do not match are a clash (an error naming both): a
/// LOX coupling against an RP-1 one is not a joint.
pub fn match_ports(a: &[Port], b: &[Port], roll_deg: f64) -> Result<Matched, Vec<String>> {
    let mut m = Matched::default();
    let mut errors = Vec::new();
    let mut taken = vec![false; b.len()];
    for (i, p) in a.iter().enumerate() {
        let mut paired = false;
        for (j, q) in b.iter().enumerate() {
            if !same_place(p, q, roll_deg) {
                continue;
            }
            if p.kind != q.kind || p.medium != q.medium {
                errors.push(format!(
                    "port {:?} ({:?} {:?}) meets port {:?} ({:?} {:?}) at the same place",
                    p.name, p.kind, p.medium, q.name, q.kind, q.medium
                ));
            } else if !paired && !taken[j] {
                m.pairs.push((i, j));
                taken[j] = true;
                paired = true;
            } else {
                errors.push(format!("port {:?} meets more than one port at its place ({:?})", p.name, q.name));
            }
        }
        if !paired {
            m.open_a.push(i);
        }
    }
    m.open_b = (0..b.len()).filter(|&j| !taken[j]).collect();
    if errors.is_empty() {
        Ok(m)
    } else {
        Err(errors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring(d: f64, class: LoadClass) -> MountKind {
        Mount::Ring { diameter: d, class }
    }

    /// The compatibility rule (ruling 12), kind by kind.
    #[test]
    fn mount_compatibility() {
        use LoadClass::*;
        let gimbal = |d: f64| Mount::Articulated { motion: Motion::Gimbal, diameter: d, range: 5.0, stiffness: 1e7 };
        let hinge = Mount::Articulated { motion: Motion::Hinge, diameter: 0.3, range: 90.0, stiffness: 1e6 };
        let cases: Vec<(MountKind, MountKind, bool)> = vec![
            (ring(1.2, L2), ring(1.2, L2), true),
            (ring(1.2, L2), ring(1.205, L2), true),
            (ring(1.2, L2), ring(1.23, L2), false),
            (ring(1.2, L2), ring(1.2, L1), false),
            (ring(1.2, L2), Mount::PartialRing { diameter: 1.2, arc_deg: 180.0 }, false),
            (
                Mount::PartialRing { diameter: 1.2, arc_deg: 180.0 },
                Mount::PartialRing { diameter: 1.2, arc_deg: 180.0 },
                true,
            ),
            (
                Mount::PartialRing { diameter: 1.2, arc_deg: 180.0 },
                Mount::PartialRing { diameter: 1.2, arc_deg: 120.0 },
                false,
            ),
            (Mount::Seam { length: 5.0 }, Mount::Seam { length: 5.0 }, true),
            (Mount::Seam { length: 5.0 }, Mount::Seam { length: 4.0 }, false),
            (Mount::HardPoint { rated_force: 1e4 }, Mount::HardPoint { rated_force: 1e4 }, true),
            (Mount::HardPoint { rated_force: 1e4 }, Mount::TrussNode, false),
            (Mount::TrussNode, Mount::TrussNode, true),
            (Mount::Docking("IDSS".into()), Mount::Docking("IDSS".into()), true),
            (Mount::Docking("IDSS".into()), Mount::Docking("APAS-95".into()), false),
            (Mount::PayloadAdapter("937".into()), Mount::PayloadAdapter("937".into()), true),
            (Mount::PayloadAdapter("937".into()), Mount::Docking("937".into()), false),
            (gimbal(0.4), gimbal(0.4), true),
            (gimbal(0.4), gimbal(0.5), false),
            (gimbal(0.3), hinge.clone(), false),
            (gimbal(1.2), ring(1.2, L2), false),
        ];
        for (a, b, ok) in cases {
            assert_eq!(compatible(&a, &b).is_ok(), ok, "{a:?} with {b:?}: {:?}", compatible(&a, &b));
            assert_eq!(compatible(&b, &a).is_ok(), ok, "symmetric: {b:?} with {a:?}");
        }
    }

    fn port(name: &str, kind: PortKind, medium: Option<&str>, clock_deg: f64, offset: f64) -> Port {
        Port {
            name: name.into(),
            kind,
            medium: medium.map(String::from),
            clock_deg,
            offset,
            terminal: Some("x.y".into()),
            umbilical: false,
        }
    }

    /// Port matching: same kind and medium at the same place, the faces
    /// mirrored and the joint's roll applied.
    #[test]
    fn port_matching() {
        use PortKind::*;
        let lox = |deg: f64| port("ox", Fluid, Some("LOX"), deg, 0.3);
        let rp1 = |deg: f64| port("fuel", Fluid, Some("RP-1"), deg, 0.3);
        // (a, b, roll, matches, clashes)
        let cases: Vec<(Port, Port, f64, bool, bool)> = vec![
            (lox(0.0), lox(0.0), 0.0, true, false),
            (lox(90.0), lox(270.0), 0.0, true, false),
            (lox(90.0), lox(90.0), 0.0, false, false),
            (lox(90.0), lox(0.0), 270.0, true, false),
            (lox(90.0), lox(270.3), 0.0, true, false),
            (lox(90.0), lox(271.0), 0.0, false, false),
            (lox(0.0), port("ox", Fluid, Some("LOX"), 0.0, 0.31), 0.0, false, false),
            (lox(0.0), rp1(0.0), 0.0, false, true),
            (lox(0.0), port("p", Power, None, 0.0, 0.3), 0.0, false, true),
            (port("c", Fluid, Some("LOX"), 0.0, 0.0), port("c", Fluid, Some("LOX"), 123.0, 0.0), 45.0, true, false),
            (port("d", Data, Some("RS-422"), 10.0, 0.5), port("d", Data, Some("RS-422"), 350.0, 0.5), 0.0, true, false),
            (port("d", Data, Some("RS-422"), 10.0, 0.5), port("d", Data, Some("CAN"), 350.0, 0.5), 0.0, false, true),
        ];
        for (a, b, roll, pairs, clash) in cases {
            let r = match_ports(std::slice::from_ref(&a), std::slice::from_ref(&b), roll);
            match r {
                Ok(m) => {
                    assert!(!clash, "{a:?} / {b:?} roll {roll}: should clash");
                    assert_eq!(m.pairs.len() == 1, pairs, "{a:?} / {b:?} roll {roll}");
                    assert_eq!(m.open_a.is_empty(), pairs);
                    assert_eq!(m.open_b.is_empty(), pairs);
                }
                Err(e) => assert!(clash, "{a:?} / {b:?} roll {roll}: {e:?}"),
            }
            // The relation is the same seen from the other side.
            let back = match_ports(std::slice::from_ref(&b), std::slice::from_ref(&a), roll);
            assert_eq!(back.as_ref().map(|m| m.pairs.len() == 1).unwrap_or(false), pairs && !clash);
        }
    }

    /// The mirror rule agrees with `craft::place::attach`: a port's direction
    /// in craft axes is the same seen from both parts.
    #[test]
    fn same_place_agrees_with_attach() {
        use crate::craft::place::{attach, Frame, Pose};
        use crate::math;
        use glam::DVec3;
        let parent = Frame { pos: DVec3::ZERO, normal: -DVec3::Z, roll: DVec3::X };
        let child = Frame { pos: DVec3::new(0.0, 0.0, 0.2), normal: DVec3::Z, roll: DVec3::X };
        // A port's direction from its surface's centre, in craft axes.
        let at =
            |f: Frame, pose: &Pose, deg: f64| pose.dir(math::rotate_axis(f.roll, f.normal, deg * math::PI / 180.0));
        for (pa, pb, roll) in [(90.0, 270.0, 0.0), (30.0, 300.0, 30.0), (0.0, 270.0, 90.0), (200.0, 100.0, 60.0)] {
            let pose = attach(parent, child, roll);
            let a = at(parent, &Pose::IDENTITY, pa);
            let b = at(child, &pose, pb);
            assert!((a - b).length() < 1e-9, "angles {pa}, {pb}, roll {roll}: {a} vs {b}");
            let (p, q) = (port("a", PortKind::Fluid, None, pa, 0.3), port("b", PortKind::Fluid, None, pb, 0.3));
            assert!(same_place(&p, &q, roll), "angles {pa}, {pb}, roll {roll}");
        }
    }
}
