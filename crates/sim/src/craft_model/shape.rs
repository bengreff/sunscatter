//! Shape builders (ruling 3: code; a type names one and its parameters
//! drive it). A builder turns a part's values into today's primitives in
//! the part's frame (so `craft::mesh`, `cells`, `mass` and `volume` run on
//! them unchanged), the named anchor frames its surfaces sit on, its shell's
//! derived mass and its compartments' volumes.
//!
//! The part's frame is today's (`catalog::output`): +Z its axis (up the
//! stack), +X its roll reference.

use super::param::{Params, Value};
use crate::craft::file::{Primitive, Shape, Skin};
use crate::craft::place::Frame;
use crate::materials::{Material, Materials};
use crate::math::{self, PI};
use glam::DVec3;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The shape builders.
// The set grows with the types (cylinder, dome, cone, body of revolution,
// plate, box, truss: spec section 12); these two carry the first fixture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Builder {
    /// A cylindrical tank: a barrel with an elliptical dome at each end
    /// inside the skirts (the outer shape a cylinder) and a common bulkhead
    /// splitting it into a lower and an upper compartment.
    Tank,
    /// A liquid engine: a cylindrical chamber below its mount and a conical
    /// nozzle below that.
    Engine,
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
        }
    }

    /// The shape of a part with these values.
    pub fn build(self, v: &Params, materials: &Materials) -> Result<Shaped, String> {
        match self {
            Builder::Tank => tank(v, materials),
            Builder::Engine => engine(v, materials),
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

/// The area of half an oblate spheroid of equator radius `a` and height
/// `c` (`c` ≤ `a`): a dome.
fn dome_area(a: f64, c: f64) -> f64 {
    if c >= a {
        return 2.0 * PI * a * a;
    }
    let e = math::sqrt_pos(1.0 - c * c / (a * a));
    PI * a * a * (1.0 + (1.0 - e * e) / e * math::atanh(e))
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
}
