//! Shape builders (ruling 3: code; a type names one and its parameters
//! drive it). A builder turns a part's values into today's primitives in
//! the part's frame (so `craft::mesh`, `cells`, `mass` and `volume` run on
//! them unchanged), the named anchor frames its surfaces sit on, its shell's
//! derived mass and its compartments' volumes.
//!
//! The part's frame is today's (`catalog::output`): +Z its axis (up the
//! stack), +X its roll reference.

use super::laws::{self, dome_area, dome_volume, Wall};
use super::param::{Params, Value};
use crate::craft::file::{Primitive, Shape, Skin};
use crate::craft::place::Frame;
use crate::materials::{Material, Materials};
use crate::math::{self, PI, TAU};
use glam::DVec3;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The shape builders.
// The set grows with the types (cylinder, dome, cone, body of revolution,
// plate, box, truss: spec section 12). `Tank` and `Engine` carry CORE's
// first fixture (their walls given); the catalogue's builders size their
// walls by the laws of `super::laws` (answer 9; part-laws.md section 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Builder {
    /// A cylindrical tank: a barrel with an elliptical dome at each end
    /// inside the skirts (the outer shape a cylinder) and a common bulkhead
    /// splitting it into a lower and an upper compartment. Its wall is
    /// given (the fixture's).
    Tank,
    /// A liquid engine: a cylindrical chamber below its mount and a conical
    /// nozzle below that.
    Engine,
    /// A propellant tank: a barrel between two ellipsoidal domes, a skirt
    /// out to each dome's tip (the outer shape a cylinder), and, given a
    /// `bulkhead_station`, a common bulkhead making two compartments. Every
    /// wall sized from the design pressure, safety factor, design load and
    /// material, never below the minimum gauge (part-laws 2.1).
    PropellantTank,
    /// A structural shell (interstage, skirt, adapter, thrust structure): a
    /// cylinder or a cone frustum sized against its design load (part-laws
    /// 2.2); given an `engine_count`, engine mounts on its bottom face.
    Shell,
    /// One half of a payload fairing: a cylinder under a tangent ogive, a
    /// sandwich wall (part-laws 2.3).
    FairingHalf,
    /// A mass simulator (answer 77): a cylinder of a stated mass.
    MassSimulator,
}

/// One piece of a part's or component's mass and the law that gave it.
#[derive(Clone, Debug, PartialEq)]
pub struct MassLine {
    pub what: String,
    pub mass: f64,
    pub law: String,
}

/// What a builder gives, in the part's frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Shaped {
    pub primitives: Vec<Primitive>,
    pub anchors: BTreeMap<String, Frame>,
    /// The shell's derived mass (kg): wall area × thickness × density.
    pub shell_mass: f64,
    /// Compartment volumes (m³) by element name.
    pub volumes: BTreeMap<String, f64>,
    /// The shell's mass by piece (they sum to `shell_mass`).
    pub lines: Vec<MassLine>,
    /// Derived values (wall thicknesses, what governs each, lengths), which
    /// a type's surfaces may bind ([`Builder::outputs`]).
    pub derived: Params,
}

impl Builder {
    /// The parameters it reads (a type that uses it must have them).
    pub fn needs(self) -> &'static [&'static str] {
        match self {
            Builder::Tank => &["diameter", "length", "dome_ratio", "bulkhead", "wall", "material"],
            Builder::Engine => &[
                "chamber_radius",
                "chamber_length",
                "throat_radius",
                "exit_radius",
                "nozzle_length",
                "wall",
                "material",
            ],
            Builder::PropellantTank => &[
                "diameter",
                "barrel_length",
                "dome_ratio",
                "material",
                "design_pressure",
                "safety_factor",
                "min_gauge",
                "design_load",
                "stabilising_pressure",
            ],
            Builder::Shell => {
                &["bottom_diameter", "top_diameter", "length", "material", "design_load", "safety_factor", "min_gauge"]
            }
            Builder::FairingHalf => &[
                "diameter",
                "cylinder_length",
                "nose_length",
                "face_thickness",
                "core_thickness",
                "face_material",
                "core_material",
            ],
            Builder::MassSimulator => &["diameter", "height", "mass"],
        }
    }

    /// The values it derives, which a type's surfaces may bind.
    pub fn outputs(self) -> &'static [&'static str] {
        match self {
            Builder::Tank | Builder::Engine | Builder::MassSimulator => &[],
            Builder::PropellantTank => &["length", "barrel_wall", "dome_wall", "skirt_wall", "bulkhead_wall"],
            Builder::Shell => &["wall"],
            Builder::FairingHalf => &["length", "areal_mass"],
        }
    }

    /// The shape of a part with these values.
    pub fn build(self, v: &Params, materials: &Materials) -> Result<Shaped, String> {
        match self {
            Builder::Tank => tank(v, materials),
            Builder::Engine => engine(v, materials),
            Builder::PropellantTank => propellant_tank(v, materials),
            Builder::Shell => shell(v, materials),
            Builder::FairingHalf => fairing_half(v, materials),
            Builder::MassSimulator => mass_simulator(v),
        }
    }
}

fn num(v: &Params, name: &str) -> Result<f64, String> {
    match v.get(name) {
        Some(Value::Num(x)) if x.is_finite() && *x > 0.0 => Ok(*x),
        Some(Value::Num(x)) => Err(format!("{name} must be positive, got {x}")),
        _ => Err(format!("needs a number {name}")),
    }
}

fn material<'a>(v: &Params, materials: &'a Materials) -> Result<&'a Material, String> {
    let id = v.get("material").and_then(Value::text).ok_or("needs a material")?;
    materials.get(id)
}

/// The skin of a wall of `thickness` (m) of `m` (D065's per-cell data).
fn skin(m: &Material, thickness: f64) -> Skin {
    Skin {
        areal_mass: m.density * thickness,
        specific_heat: m.specific_heat,
        emissivity: m.emissivity,
        conductivity: m.conductivity,
        thickness,
        max_k: Some(m.service_k),
        coupling: None,
    }
}

fn frame(pos: DVec3, normal: DVec3) -> Frame {
    Frame { pos, normal, roll: DVec3::X }
}

fn tank(v: &Params, materials: &Materials) -> Result<Shaped, String> {
    let r = num(v, "diameter")? / 2.0;
    let length = num(v, "length")?;
    let k = num(v, "dome_ratio")?;
    let bulkhead = num(v, "bulkhead")?;
    let wall = num(v, "wall")?;
    let m = material(v, materials)?;
    let dome_h = k * r;
    if length <= 2.0 * dome_h || bulkhead >= 1.0 {
        return Err(format!("length {length} m leaves no barrel between domes {dome_h} m high, or bulkhead ≥ 1"));
    }
    // Inside the walls: the barrel between the domes' equators plus two
    // domes (2/3 π r² h each). The common bulkhead is flat at `bulkhead` of
    // the inside volume (a skeleton's split; its dome shape comes later).
    let inside = PI * r * r * (length - 2.0 * dome_h) + 2.0 * (2.0 / 3.0) * PI * r * r * dome_h;
    let lower = inside * bulkhead;
    let barrel = 2.0 * PI * r * length;
    let area = barrel + 3.0 * dome_area(r, dome_h);
    let primitive = Primitive {
        name: "barrel".into(),
        shape: Shape::Cylinder { base: DVec3::ZERO, axis: DVec3::Z * length, radius: r },
        foot: false,
        skin: Some(skin(m, wall)),
        nozzle: false,
    };
    Ok(Shaped {
        primitives: vec![primitive],
        anchors: [
            ("top".to_string(), frame(DVec3::Z * length, DVec3::Z)),
            ("bottom".to_string(), frame(DVec3::ZERO, -DVec3::Z)),
        ]
        .into(),
        shell_mass: area * wall * m.density,
        volumes: [("lower".to_string(), lower), ("upper".to_string(), inside - lower)].into(),
        lines: vec![given_wall(area * wall * m.density)],
        derived: Params::new(),
    })
}

fn engine(v: &Params, materials: &Materials) -> Result<Shaped, String> {
    let rc = num(v, "chamber_radius")?;
    let lc = num(v, "chamber_length")?;
    let rt = num(v, "throat_radius")?;
    let re = num(v, "exit_radius")?;
    let ln = num(v, "nozzle_length")?;
    let wall = num(v, "wall")?;
    let m = material(v, materials)?;
    if rt >= rc || rt >= re {
        return Err(format!("the throat ({rt} m) must be narrower than the chamber ({rc} m) and the exit ({re} m)"));
    }
    let slant = math::sqrt_pos((re - rt) * (re - rt) + ln * ln);
    let area = 2.0 * PI * rc * lc + PI * rc * rc + PI * (re + rt) * slant;
    let chamber = Primitive {
        name: "chamber".into(),
        shape: Shape::Cylinder { base: DVec3::new(0.0, 0.0, -lc), axis: DVec3::Z * lc, radius: rc },
        foot: false,
        skin: Some(skin(m, wall)),
        nozzle: false,
    };
    let nozzle = Primitive {
        name: "nozzle".into(),
        shape: Shape::Frustum { base: DVec3::new(0.0, 0.0, -lc - ln), axis: DVec3::Z * ln, r_base: re, r_top: rt },
        foot: false,
        skin: Some(skin(m, wall)),
        nozzle: true,
    };
    Ok(Shaped {
        primitives: vec![chamber, nozzle],
        anchors: [
            ("mount".to_string(), frame(DVec3::ZERO, DVec3::Z)),
            ("exit".to_string(), frame(DVec3::new(0.0, 0.0, -lc - ln), -DVec3::Z)),
        ]
        .into(),
        shell_mass: area * wall * m.density,
        volumes: BTreeMap::new(),
        lines: vec![given_wall(area * wall * m.density)],
        derived: Params::new(),
    })
}

fn given_wall(mass: f64) -> MassLine {
    MassLine { what: "shell".into(), mass, law: "area × given wall × density (fixture)".into() }
}

fn nonneg(v: &Params, name: &str) -> Result<f64, String> {
    match v.get(name) {
        Some(Value::Num(x)) if x.is_finite() && *x >= 0.0 => Ok(*x),
        Some(Value::Num(x)) => Err(format!("{name} must be ≥ 0, got {x}")),
        _ => Err(format!("needs a number {name}")),
    }
}

fn material_of<'a>(v: &Params, name: &str, materials: &'a Materials) -> Result<&'a Material, String> {
    let id = v.get(name).and_then(Value::text).ok_or(format!("needs a material {name}"))?;
    materials.get(id)
}

/// A mass line for a sized wall: what set it and how thick it is.
fn sized(what: &str, mass: f64, w: Wall, law: &str) -> MassLine {
    let law = format!("{law}; {} governs, {:.2} mm", w.governs.name(), w.t * 1e3);
    MassLine { what: what.into(), mass, law }
}

fn derived(items: &[(&str, f64)]) -> Params {
    items.iter().map(|(k, x)| (k.to_string(), Value::Num(*x))).collect()
}

/// The catalogue's propellant tank (part-laws 2.1). Frame: z = 0 at the aft
/// skirt's end (level with the aft dome's tip), the barrel from k·r to
/// k·r + barrel_length, the forward skirt out to the forward dome's tip.
fn propellant_tank(v: &Params, materials: &Materials) -> Result<Shaped, String> {
    let r = num(v, "diameter")? / 2.0;
    let barrel = num(v, "barrel_length")?;
    let k = num(v, "dome_ratio")?;
    let m = material(v, materials)?;
    let p = num(v, "design_pressure")?;
    let sf = num(v, "safety_factor")?;
    let gauge = num(v, "min_gauge")?;
    let load = nonneg(v, "design_load")?;
    let stabilising = nonneg(v, "stabilising_pressure")?;
    if stabilising > p {
        return Err(format!("stabilising_pressure {stabilising} Pa is above the design pressure {p} Pa"));
    }
    let sigma = laws::ultimate(m);
    let h = k * r;
    let barrel_wall = laws::wall(
        laws::hoop_thickness(p, r, sf, sigma),
        laws::buckling_thickness(load, r, m.modulus, sf, stabilising),
        gauge,
    );
    let dome_wall = laws::wall(laws::dome_thickness(p, r, k, sf, sigma), 0.0, gauge);
    let skirt_wall = laws::wall(0.0, laws::buckling_thickness(load, r, m.modulus, sf, 0.0), gauge);
    let length = barrel + 2.0 * h;
    let rho = m.density;
    let mut lines = vec![
        sized("barrel", TAU * r * barrel * barrel_wall.t * rho, barrel_wall, "hoop stress and buckling with pressure"),
        sized("domes (2)", 2.0 * dome_area(r, h) * dome_wall.t * rho, dome_wall, "ellipsoidal head, crown and equator"),
        sized("skirts (2)", 2.0 * TAU * r * h * skirt_wall.t * rho, skirt_wall, "unpressurised buckling"),
    ];
    let (dome_v, disc) = (dome_volume(r, h), PI * r * r);
    let mut bulkhead_wall = 0.0;
    let volumes: BTreeMap<String, f64> = match v.get("bulkhead_station") {
        None => [("tank".to_string(), disc * barrel + 2.0 * dome_v)].into(),
        Some(Value::Num(s)) if *s > 0.0 && *s < 1.0 && s * barrel >= h => {
            // The common bulkhead: a head like the others, its equator at
            // `s` of the barrel, bulging into the lower compartment, sized
            // for the design pressure from either side.
            bulkhead_wall = dome_wall.t;
            lines.push(sized(
                "common bulkhead",
                dome_area(r, h) * dome_wall.t * rho,
                dome_wall,
                "ellipsoidal head, crown and equator",
            ));
            [("lower".to_string(), disc * s * barrel), ("upper".to_string(), disc * (1.0 - s) * barrel + 2.0 * dome_v)]
                .into()
        }
        Some(x) => {
            return Err(format!(
                "bulkhead_station {x:?} must be in (0, 1) and leave the bulkhead's dome ({h} m) inside the barrel"
            ))
        }
    };
    let primitive = Primitive {
        name: "tank".into(),
        shape: Shape::Cylinder { base: DVec3::ZERO, axis: DVec3::Z * length, radius: r },
        foot: false,
        skin: Some(skin(m, barrel_wall.t)),
        nozzle: false,
    };
    let mut derived = derived(&[
        ("length", length),
        ("barrel_wall", barrel_wall.t),
        ("dome_wall", dome_wall.t),
        ("skirt_wall", skirt_wall.t),
        ("bulkhead_wall", bulkhead_wall),
    ]);
    derived.insert("barrel_governs".into(), Value::Text(barrel_wall.governs.name().into()));
    Ok(Shaped {
        primitives: vec![primitive],
        anchors: [
            ("top".to_string(), frame(DVec3::Z * length, DVec3::Z)),
            ("bottom".to_string(), frame(DVec3::ZERO, -DVec3::Z)),
        ]
        .into(),
        shell_mass: lines.iter().map(|l| l.mass).sum(),
        volumes,
        lines,
        derived,
    })
}

/// The catalogue's structural shell (part-laws 2.2): a cylinder or a cone
/// frustum from z = 0 (`bottom_diameter`) to z = `length`, an unstiffened
/// wall sized against its design load. With an `engine_count`, engine mount
/// anchors `engine.<i>` on its bottom face: `centre_engines` (0 or 1) on the
/// axis, the rest evenly round a circle of `engine_circle` diameter from +X.
/// With a `fairing_diameter`, two half-ring anchors `fairing.0` and
/// `fairing.1` on its bottom face, facing up, the second turned 180°.
fn shell(v: &Params, materials: &Materials) -> Result<Shaped, String> {
    let (r0, r1) = (num(v, "bottom_diameter")? / 2.0, num(v, "top_diameter")? / 2.0);
    let length = num(v, "length")?;
    let m = material(v, materials)?;
    let load = nonneg(v, "design_load")?;
    let sf = num(v, "safety_factor")?;
    let gauge = num(v, "min_gauge")?;
    let half_angle = math::atan((r1 - r0).abs() / length);
    let w = laws::wall(0.0, laws::cone_buckling_thickness(load, r0.min(r1), half_angle, m.modulus, sf), gauge);
    let area = PI * (r0 + r1) * math::sqrt_pos((r1 - r0) * (r1 - r0) + length * length);
    let mass = area * w.t * m.density;
    let shape = if r0 == r1 {
        Shape::Cylinder { base: DVec3::ZERO, axis: DVec3::Z * length, radius: r0 }
    } else {
        Shape::Frustum { base: DVec3::ZERO, axis: DVec3::Z * length, r_base: r0, r_top: r1 }
    };
    let primitive = Primitive { name: "shell".into(), shape, foot: false, skin: Some(skin(m, w.t)), nozzle: false };
    let mut anchors: BTreeMap<String, Frame> = [
        ("top".to_string(), frame(DVec3::Z * length, DVec3::Z)),
        ("bottom".to_string(), frame(DVec3::ZERO, -DVec3::Z)),
    ]
    .into();
    if let Some(Value::Num(n)) = v.get("engine_count") {
        let n = *n as usize;
        let centre = match v.get("centre_engines") {
            Some(Value::Num(c)) => *c as usize,
            _ => 0,
        };
        let ring = n.checked_sub(centre).ok_or(format!("{centre} centre engines of {n}"))?;
        let rc = match v.get("engine_circle") {
            Some(Value::Num(d)) => d / 2.0,
            _ => 0.0,
        };
        if ring > 0 && rc <= 0.0 {
            return Err(format!("{ring} engines round the axis need an engine_circle"));
        }
        for i in 0..n {
            let pos = if i < centre {
                DVec3::ZERO
            } else {
                let a = TAU * (i - centre) as f64 / ring as f64;
                DVec3::new(rc * math::cos(a), rc * math::sin(a), 0.0)
            };
            anchors.insert(format!("engine.{i}"), frame(pos, -DVec3::Z));
        }
    }
    if v.contains_key("fairing_diameter") {
        // A fairing's split base ring on the bottom face, facing up: one
        // half-ring anchor per half, the second turned half a turn.
        for (i, roll) in [(0, DVec3::X), (1, -DVec3::X)] {
            anchors.insert(format!("fairing.{i}"), Frame { pos: DVec3::ZERO, normal: DVec3::Z, roll });
        }
    }
    let law = if r0 == r1 { "cylinder buckling" } else { "cone buckling (SP-8019)" };
    Ok(Shaped {
        primitives: vec![primitive],
        anchors,
        shell_mass: mass,
        volumes: BTreeMap::new(),
        lines: vec![sized("shell", mass, w, law)],
        derived: derived(&[("wall", w.t)]),
    })
}

/// The bands a fairing's ogive is drawn with, and summed over for its area.
const OGIVE_PRIMITIVES: usize = 8;
const OGIVE_BANDS: usize = 64;

/// The radius of a tangent ogive of base radius `r` and length `l` at
/// height `z` above its base.
fn ogive_radius(r: f64, l: f64, z: f64) -> f64 {
    let rho = (r * r + l * l) / (2.0 * r);
    (math::sqrt_pos(rho * rho - z * z) - (rho - r)).max(0.0)
}

/// The catalogue's fairing half (part-laws 2.3): a cylinder of `diameter`
/// and `cylinder_length` from z = 0, a tangent ogive of `nose_length` above
/// it, a sandwich wall (two face sheets and a core). Its mass and area are
/// the half's; its primitives are the whole fairing's (no half-shell
/// primitive yet), so two halves draw one fairing.
fn fairing_half(v: &Params, materials: &Materials) -> Result<Shaped, String> {
    let r = num(v, "diameter")? / 2.0;
    let (lc, ln) = (num(v, "cylinder_length")?, num(v, "nose_length")?);
    let (tf, tc) = (num(v, "face_thickness")?, num(v, "core_thickness")?);
    let face = material_of(v, "face_material", materials)?;
    let core = material_of(v, "core_material", materials)?;
    let areal = 2.0 * tf * face.density + tc * core.density;
    let band = |i: usize, n: usize| {
        let (z0, z1) = (ln * i as f64 / n as f64, ln * (i + 1) as f64 / n as f64);
        (z0, z1, ogive_radius(r, ln, z0), ogive_radius(r, ln, z1))
    };
    let nose_area: f64 = (0..OGIVE_BANDS)
        .map(|i| {
            let (z0, z1, a, b) = band(i, OGIVE_BANDS);
            PI * (a + b) * math::sqrt_pos((b - a) * (b - a) + (z1 - z0) * (z1 - z0))
        })
        .sum();
    let area = (TAU * r * lc + nose_area) / 2.0;
    let mass = area * areal;
    let wall = Skin {
        areal_mass: areal,
        specific_heat: face.specific_heat,
        emissivity: face.emissivity,
        conductivity: face.conductivity,
        thickness: 2.0 * tf + tc,
        max_k: Some(face.service_k),
        coupling: None,
    };
    let mut primitives = vec![Primitive {
        name: "cylinder".into(),
        shape: Shape::Cylinder { base: DVec3::ZERO, axis: DVec3::Z * lc, radius: r },
        foot: false,
        skin: Some(wall),
        nozzle: false,
    }];
    for i in 0..OGIVE_PRIMITIVES {
        let (z0, z1, a, b) = band(i, OGIVE_PRIMITIVES);
        primitives.push(Primitive {
            name: format!("nose.{i}"),
            shape: Shape::Frustum { base: DVec3::Z * (lc + z0), axis: DVec3::Z * (z1 - z0), r_base: a, r_top: b },
            foot: false,
            skin: Some(wall),
            nozzle: false,
        });
    }
    let seam = Frame { pos: DVec3::Z * ((lc + ln) / 2.0), normal: DVec3::Y, roll: DVec3::Z };
    Ok(Shaped {
        primitives,
        anchors: [("base".to_string(), frame(DVec3::ZERO, -DVec3::Z)), ("seam".to_string(), seam)].into(),
        shell_mass: mass,
        volumes: BTreeMap::new(),
        lines: vec![MassLine {
            what: "half shell".into(),
            mass,
            law: format!("half the area × sandwich areal mass {areal:.2} kg/m² (part-laws 2.3)"),
        }],
        derived: derived(&[("length", lc + ln), ("areal_mass", areal)]),
    })
}

/// A mass simulator (answer 77): a cylinder from z = 0 up, its mass given.
fn mass_simulator(v: &Params) -> Result<Shaped, String> {
    let (d, h, mass) = (num(v, "diameter")?, num(v, "height")?, num(v, "mass")?);
    Ok(Shaped {
        primitives: vec![Primitive {
            name: "body".into(),
            shape: Shape::Cylinder { base: DVec3::ZERO, axis: DVec3::Z * h, radius: d / 2.0 },
            foot: false,
            skin: None,
            nozzle: false,
        }],
        anchors: [("bottom".to_string(), frame(DVec3::ZERO, -DVec3::Z))].into(),
        shell_mass: mass,
        volumes: BTreeMap::new(),
        lines: vec![MassLine {
            what: "simulated mass".into(),
            mass,
            law: "given: a mass simulator (answer 77)".into(),
        }],
        derived: Params::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tank_values(diameter: f64, length: f64, k: f64) -> Params {
        let n = Value::Num;
        [
            ("diameter", n(diameter)),
            ("length", n(length)),
            ("dome_ratio", n(k)),
            ("bulkhead", n(0.4)),
            ("wall", n(0.004)),
            ("material", Value::Text("al-2219".into())),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect()
    }

    /// A hemispherical dome's area is 2πr²; the tank's volume and mass
    /// follow its geometry (derived by hand: a 1.2 m tank, 6 m long,
    /// domes 0.6 m high).
    #[test]
    fn tank_volumes_and_mass() {
        assert!((dome_area(1.0, 1.0) - 2.0 * PI).abs() < 1e-12);
        assert!((dome_area(1.0, 0.999_999) - 2.0 * PI).abs() < 1e-4, "the oblate formula meets the sphere");
        let s = Builder::Tank.build(&tank_values(1.2, 6.0, 1.0), crate::materials::materials()).unwrap();
        let inside = PI * 0.36 * (6.0 - 1.2) + 2.0 * (2.0 / 3.0) * PI * 0.36 * 0.6;
        let total: f64 = s.volumes.values().sum();
        assert!((total - inside).abs() < 1e-12, "{total} vs {inside}");
        assert!((s.volumes["lower"] - 0.4 * inside).abs() < 1e-12);
        let density = crate::materials::materials().get("al-2219").unwrap().density;
        let area = 2.0 * PI * 0.6 * 6.0 + 3.0 * 2.0 * PI * 0.36;
        assert!((s.shell_mass - area * 0.004 * density).abs() < 1e-9);
        assert_eq!(s.anchors["top"].pos, DVec3::new(0.0, 0.0, 6.0));
        assert_eq!(s.anchors["bottom"].normal, -DVec3::Z);
        assert!(Builder::Tank.build(&tank_values(1.2, 1.0, 1.0), crate::materials::materials()).is_err());
    }

    fn values(items: &[(&str, Value)]) -> Params {
        items.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()
    }

    fn catalogue_tank(bulkhead: Option<f64>, load: f64, stabilising: f64) -> Params {
        let n = Value::Num;
        let mut v = values(&[
            ("diameter", n(1.6)),
            ("barrel_length", n(6.0)),
            ("dome_ratio", n(0.75)),
            ("material", Value::Text("al-2219".into())),
            ("design_pressure", n(4.0e5)),
            ("safety_factor", n(1.4)),
            ("min_gauge", n(0.0008)),
            ("design_load", n(load)),
            ("stabilising_pressure", n(stabilising)),
        ]);
        if let Some(b) = bulkhead {
            v.insert("bulkhead_station".into(), n(b));
        }
        v
    }

    /// The catalogue tank by hand (part-laws 2.1): a 1.6 m Al 2219 tank,
    /// 6 m barrel, domes 0.75 r high, 4 bar at a safety factor of 1.4.
    #[test]
    fn propellant_tank_by_hand() {
        let mats = crate::materials::materials();
        let al = mats.get("al-2219").unwrap();
        let (r, h, sigma, rho) = (0.8, 0.6, laws::ultimate(al), al.density);
        // No load: the barrel is hoop-bound, the domes crown-bound, the
        // skirts at minimum gauge.
        let s = Builder::PropellantTank.build(&catalogue_tank(None, 0.0, 0.0), mats).unwrap();
        let hoop = 1.4 * 4.0e5 * r / sigma;
        let crown = 1.4 * 4.0e5 * r / (2.0 * 0.75 * sigma);
        assert!(hoop > 0.0008 && crown < 0.0008, "{hoop} {crown}");
        let want = TAU * r * 6.0 * hoop * rho
            + 2.0 * dome_area(r, h) * crown.max(0.0008) * rho
            + 2.0 * TAU * r * h * 0.0008 * rho;
        assert!((s.shell_mass - want).abs() < 1e-9 * want, "{} vs {want}", s.shell_mass);
        assert_eq!(s.derived["barrel_governs"], Value::Text("pressure".into()));
        let disc = PI * r * r;
        assert!((s.volumes["tank"] - (disc * 6.0 + 2.0 * dome_volume(r, h))).abs() < 1e-12);
        assert_eq!(s.anchors["top"].pos, DVec3::Z * 7.2, "barrel plus two dome heights");
        assert_eq!(s.lines.len(), 3);
        // A common bulkhead at 40 %: the lower compartment is the barrel
        // below it (its dome takes back what the aft dome adds).
        let s = Builder::PropellantTank.build(&catalogue_tank(Some(0.4), 0.0, 0.0), mats).unwrap();
        assert!((s.volumes["lower"] - disc * 2.4).abs() < 1e-12);
        assert!((s.volumes["upper"] - (disc * 3.6 + 2.0 * dome_volume(r, h))).abs() < 1e-12);
        assert_eq!(s.lines.len(), 4);
        // A heavy load: buckling governs the barrel, and pressure relieves it.
        let bare = Builder::PropellantTank.build(&catalogue_tank(None, 2.0e6, 0.0), mats).unwrap();
        let held = Builder::PropellantTank.build(&catalogue_tank(None, 2.0e6, 2.0e5), mats).unwrap();
        assert_eq!(bare.derived["barrel_governs"], Value::Text("buckling".into()));
        let (tb, th) = (bare.derived["barrel_wall"].num().unwrap(), held.derived["barrel_wall"].num().unwrap());
        assert!(th < tb, "{th} < {tb}");
        let closed = (1.4 * 2.0e6 / (TAU * crate::catalog::KNOCKDOWN * 0.605 * al.modulus)).sqrt();
        assert!((tb - closed).abs() < 1e-9 * closed);
        assert!(Builder::PropellantTank.build(&catalogue_tank(Some(0.05), 0.0, 0.0), mats).is_err(), "no room");
        assert!(Builder::PropellantTank.build(&catalogue_tank(None, 0.0, 5.0e5), mats).is_err());
    }

    /// Shells by hand, the engine pattern, the fairing half and the mass
    /// simulator.
    #[test]
    fn shells_fairings_and_simulators() {
        let mats = crate::materials::materials();
        let al = mats.get("al-2219").unwrap();
        let n = Value::Num;
        let mut v = values(&[
            ("bottom_diameter", n(1.6)),
            ("top_diameter", n(1.6)),
            ("length", n(2.0)),
            ("material", Value::Text("al-2219".into())),
            ("design_load", n(5.0e5)),
            ("safety_factor", n(1.4)),
            ("min_gauge", n(0.0008)),
        ]);
        let s = Builder::Shell.build(&v, mats).unwrap();
        let t = (1.4 * 5.0e5 / (TAU * crate::catalog::KNOCKDOWN * 0.605 * al.modulus)).sqrt();
        assert!((s.shell_mass - TAU * 0.8 * 2.0 * t * al.density).abs() < 1e-9);
        v.insert("engine_count".into(), n(5.0));
        v.insert("centre_engines".into(), n(1.0));
        v.insert("engine_circle".into(), n(1.0));
        let s = Builder::Shell.build(&v, mats).unwrap();
        assert_eq!(s.anchors["engine.0"].pos, DVec3::ZERO);
        assert!((s.anchors["engine.1"].pos - DVec3::new(0.5, 0.0, 0.0)).length() < 1e-12);
        assert!((s.anchors["engine.2"].pos - DVec3::new(0.0, 0.5, 0.0)).length() < 1e-12);
        assert!(!s.anchors.contains_key("engine.5"));
        v.insert("engine_circle".into(), n(0.0));
        assert!(Builder::Shell.build(&v, mats).is_err(), "a ring of engines needs its circle");
        // A cone needs 1/cos α more than the cylinder of the same load.
        v.remove("engine_count");
        v.insert("top_diameter".into(), n(0.8));
        let s = Builder::Shell.build(&v, mats).unwrap();
        let alpha = (0.4_f64 / 2.0).atan();
        assert!((s.derived["wall"].num().unwrap() - t / alpha.cos()).abs() < 1e-9 * t);

        let f = values(&[
            ("diameter", n(1.6)),
            ("cylinder_length", n(1.5)),
            ("nose_length", n(2.0)),
            ("face_thickness", n(0.0005)),
            ("core_thickness", n(0.02)),
            ("face_material", Value::Text("cfrp".into())),
            ("core_material", Value::Text("al-honeycomb".into())),
        ]);
        let s = Builder::FairingHalf.build(&f, mats).unwrap();
        let areal = 2.0 * 0.0005 * mats.get("cfrp").unwrap().density + 0.02 * mats.get("al-honeycomb").unwrap().density;
        // The ogive's area lies between its cone's and its cylinder's.
        let cone = PI * 0.8 * (0.64_f64 + 4.0).sqrt();
        let nose = 2.0 * s.shell_mass / areal - TAU * 0.8 * 1.5;
        assert!(nose > cone && nose < TAU * 0.8 * 2.0, "{nose}");
        assert_eq!(s.primitives.len(), 1 + OGIVE_PRIMITIVES);
        assert!((ogive_radius(0.8, 2.0, 2.0)).abs() < 1e-12 && (ogive_radius(0.8, 2.0, 0.0) - 0.8).abs() < 1e-12);
        let m = Builder::MassSimulator
            .build(&values(&[("diameter", n(1.0)), ("height", n(0.8)), ("mass", n(150.0))]), mats);
        assert_eq!(m.unwrap().shell_mass, 150.0);
    }
}
