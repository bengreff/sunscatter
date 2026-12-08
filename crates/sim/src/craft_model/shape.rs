//! Shape builders (ruling 3: code; a type names one and its parameters
//! drive it). A builder turns a part's values into today's primitives in
//! the part's frame (so `craft::mesh`, `cells`, `mass` and `volume` run on
//! them unchanged), the named anchor frames its surfaces sit on, its shell's
//! derived mass and its compartments' volumes.
//!
//! The part's frame is today's (`catalog::output`): +Z its axis (up the
//! stack), +X its roll reference.

use super::chamber::{self, Contour, Layers};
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
    /// A liquid engine's thrust chamber (part-laws 4): its contour from the
    /// throat, contraction ratio, L*, convergence and bell; its walls from
    /// the chamber pressure and each layer's temperature; a radiative
    /// extension by its area and areal mass; the injector plate and dome.
    LiquidEngine,
    /// A flat rectangular plate of a given thickness (part-laws 2.9): a test
    /// part, a deck, a panel.
    Plate,
    /// A crew cabin: a pressure shell (a cylinder or cone frustum between
    /// two ellipsoidal heads, inside skirts), its walls from the cabin's
    /// design pressure, its air a gas volume (part-laws 2.8).
    Cabin,
    /// A landing leg: a strut on a hinge with a crush core and a foot, each
    /// sized from the touchdown it is designed for (part-laws 2.7).
    Leg,
}

/// The parameters of [`Builder::LiquidEngine`].
const LIQUID_ENGINE: &[&str] = &[
    "chamber_pressure",
    "throat_radius",
    "contraction_ratio",
    "characteristic_length",
    "convergent_angle",
    "area_ratio",
    "bell_fraction",
    "bell_entry",
    "bell_exit",
    "cooling",
    "cooled_area_ratio",
    "liner_material",
    "liner_thickness",
    "coolant_velocity",
    "channel_aspect",
    "oxidizer",
    "fuel",
    "mixture_ratio",
    "land_fraction",
    "structure_material",
    "structure_k",
    "coolant_pressure_ratio",
    "extension_material",
    "extension_thickness",
    "injector_material",
    "injector_drop",
    "safety_factor",
    "min_gauge",
];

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
            Builder::LiquidEngine => LIQUID_ENGINE,
            Builder::Plate => &["length", "width", "thickness", "material"],
            Builder::Cabin => &[
                "bottom_diameter",
                "top_diameter",
                "length",
                "dome_ratio",
                "material",
                "design_pressure",
                "design_load",
                "safety_factor",
                "min_gauge",
            ],
            Builder::Leg => &[
                "length",
                "strut_diameter",
                "material",
                "core_material",
                "crush_strength",
                "stroke",
                "foot_diameter",
                "design_mass",
                "leg_count",
                "touchdown_speed",
                "safety_factor",
                "min_gauge",
            ],
        }
    }

    /// The values it derives, which a type's surfaces may bind.
    pub fn outputs(self) -> &'static [&'static str] {
        match self {
            Builder::Tank | Builder::Engine | Builder::MassSimulator => &[],
            Builder::Plate => &["area"],
            Builder::Cabin => &["length_overall", "barrel_wall", "dome_wall", "skirt_wall", "cabin_volume"],
            Builder::Leg => &["stroke", "crush", "stiffness", "foot_radius", "strut_wall", "energy"],
            Builder::PropellantTank => &["length", "barrel_wall", "dome_wall", "skirt_wall", "bulkhead_wall"],
            Builder::Shell => &["wall"],
            Builder::FairingHalf => &["length", "areal_mass", "face", "core"],
            Builder::LiquidEngine => &[
                "throat_area",
                "chamber_radius",
                "chamber_length",
                "convergent_length",
                "exit_radius",
                "exit_area",
                "nozzle_length",
                "length",
                "chamber_volume",
                "wall",
                "channel_height",
                "channel_width",
                "channel_count",
            ],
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
            Builder::LiquidEngine => liquid_engine(v, materials),
            Builder::Plate => plate(v, materials),
            Builder::Cabin => cabin(v, materials),
            Builder::Leg => leg(v, materials),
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

/// The skin of a wall of `thickness` (m) of `m` (D065's per-cell data):
/// the material's own (`Material::skin`), destroyed at its destruction
/// temperature, not its service temperature (an aluminium skin past 400 K
/// loses temper, it does not come apart).
fn skin(m: &Material, thickness: f64) -> Skin {
    m.skin(thickness, None)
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

/// How a barrel or shell is stiffened (part-laws 2.6), from the type's
/// optional parameters. Absent ones mean none: monocoque, no ring frames,
/// no weld lands (the type's data gives the defaults, never this code).
struct Stiffening {
    /// Stringers: the panel's efficiency (Farrar's F).
    stringers: Option<f64>,
    /// The ring frames' greatest spacing (stringer construction).
    ring_spacing: f64,
    /// The ring frames' depth (none: no rings).
    ring_depth: Option<f64>,
}

fn opt(v: &Params, name: &str) -> Option<f64> {
    v.get(name).and_then(Value::num).filter(|x| x.is_finite() && *x > 0.0)
}

impl Stiffening {
    fn of(v: &Params) -> Result<Stiffening, String> {
        let stringers = match v.get("construction").and_then(Value::text) {
            None | Some("monocoque") => None,
            Some("stringer") => Some(opt(v, "stiffener_efficiency").ok_or("stringers need a stiffener_efficiency")?),
            Some(other) => return Err(format!("construction {other:?} is not monocoque or stringer")),
        };
        let ring_spacing = match stringers {
            Some(_) => opt(v, "ring_spacing").ok_or("stringers need a ring_spacing between their frames")?,
            None => f64::INFINITY,
        };
        Ok(Stiffening { stringers, ring_spacing, ring_depth: opt(v, "ring_depth") })
    }

    /// A length `l` split into bays no longer than the ring spacing: their
    /// count and length.
    fn bays(&self, l: f64) -> (usize, f64) {
        let n = if self.ring_spacing.is_finite() { (l / self.ring_spacing).ceil().max(1.0) } else { 1.0 };
        (n as usize, l / n)
    }

    /// The buckling thickness (m) against the compressive line load `n`
    /// (N/m) over bays `bay` long: Farrar's stiffened panel with stringers,
    /// else `monocoque` (the unstiffened shell's).
    fn buckling(&self, n: f64, bay: f64, e: f64, monocoque: f64) -> f64 {
        match self.stringers {
            Some(f) => laws::stiffened_thickness(n, bay, e, f),
            None => monocoque,
        }
    }

    /// `count` ring frames of radius `r` on a shell carrying `load` (N, its
    /// equivalent compression, all of it taken as bending for the frames:
    /// M = load·r/2) with bays `bay` long, by Shanley's criterion.
    fn rings(&self, count: usize, r: f64, load: f64, bay: f64, m: &Material, gauge: f64) -> Option<MassLine> {
        let h = self.ring_depth?;
        if count == 0 {
            return None;
        }
        let a = laws::ring_area(load * r / 2.0, 2.0 * r, bay, m.modulus, h, gauge);
        Some(MassLine {
            what: format!("ring frames ({count})"),
            mass: count as f64 * TAU * r * a * m.density,
            law: format!("Shanley's frame stiffness, {:.0} mm deep, {:.1} mm² each (part-laws 2.6)", h * 1e3, a * 1e6),
        })
    }
}

/// A propellant tank's weld lands (part-laws 2.6): circumferential welds
/// between barrel segments `panel_length` long and at each head, `panel_width`
/// sheets round the barrel (its longitudinal welds), `dome_gores` meridional
/// welds per head; each weld thickened to what it needs over the weld's
/// efficiency. None when the type gives no weld efficiency.
#[allow(clippy::too_many_arguments)]
fn weld_lands(
    v: &Params,
    r: f64,
    barrel: f64,
    k: f64,
    heads: f64,
    (barrel_t, barrel_req): (f64, f64),
    (dome_t, dome_req): (f64, f64),
    rho: f64,
) -> Result<Option<MassLine>, String> {
    let Some(eta) = opt(v, "weld_efficiency") else { return Ok(None) };
    let need = |k: &str| opt(v, k).ok_or(format!("weld lands need a {k}"));
    let (width, panel_l, panel_w) = (need("land_width")?, need("panel_length")?, need("panel_width")?);
    let gores = v.get("dome_gores").and_then(Value::num).unwrap_or(0.0);
    let circ = ((barrel / panel_l).ceil() - 1.0 + heads) * TAU * r;
    let long = (TAU * r / panel_w).ceil() * barrel;
    // A head's meridian: a quarter of the ellipse r by k·r (Ramanujan).
    let (a, b) = (r, k * r);
    let meridian = PI * (3.0 * (a + b) - math::sqrt_pos((3.0 * a + b) * (a + 3.0 * b))) / 4.0;
    let mass = laws::land_mass(circ + long, width, barrel_t, barrel_req, eta, rho)
        + laws::land_mass(gores * heads * meridian, width, dome_t, dome_req, eta, rho);
    Ok(Some(MassLine {
        what: "weld lands".into(),
        mass,
        law: format!(
            "{:.1} m of barrel welds and {:.1} m of gores at {eta:.2} efficiency, {:.0} mm wide (part-laws 2.6)",
            circ + long,
            gores * heads * meridian,
            width * 1e3
        ),
    }))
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
    let stiff = Stiffening::of(v)?;
    let ((nb, lb), (ns, ls)) = (stiff.bays(barrel), stiff.bays(h));
    // The line loads: the barrel's relieved by its pressure on the head.
    let line = sf * load / (TAU * r);
    let hoop = laws::hoop_thickness(p, r, sf, sigma);
    let barrel_buckling = stiff.buckling(
        line - stabilising * r / 2.0,
        lb,
        m.modulus,
        laws::buckling_thickness(load, r, m.modulus, sf, stabilising),
    );
    let barrel_wall = laws::wall(hoop, barrel_buckling, gauge);
    let dome_req = laws::dome_thickness(p, r, k, sf, sigma);
    let dome_wall = laws::wall(dome_req, 0.0, gauge);
    let skirt_buckling = stiff.buckling(line, ls, m.modulus, laws::buckling_thickness(load, r, m.modulus, sf, 0.0));
    let skirt_wall = laws::wall(0.0, skirt_buckling, gauge);
    let length = barrel + 2.0 * h;
    let rho = m.density;
    let (barrel_law, skirt_law) = match stiff.stringers {
        Some(_) => ("hoop stress and a stringer panel (Farrar)", "a stringer panel (Farrar)"),
        None => ("hoop stress and buckling with pressure", "unpressurised buckling"),
    };
    let mut lines = vec![
        sized("barrel", TAU * r * barrel * barrel_wall.t * rho, barrel_wall, barrel_law),
        sized("domes (2)", 2.0 * dome_area(r, h) * dome_wall.t * rho, dome_wall, "ellipsoidal head, crown and equator"),
        sized("skirts (2)", 2.0 * TAU * r * h * skirt_wall.t * rho, skirt_wall, skirt_law),
    ];
    // Frames: one at each head's junction and at each skirt's end, and
    // between the bays of a stiffened barrel and skirts.
    lines.extend(stiff.rings(4 + (nb - 1) + 2 * (ns - 1), r, load, lb.min(ls), m, gauge));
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
    let heads = if bulkhead_wall > 0.0 { 3.0 } else { 2.0 };
    let barrel_req = hoop.max(barrel_buckling);
    lines.extend(weld_lands(v, r, barrel, k, heads, (barrel_wall.t, barrel_req), (dome_wall.t, dome_req), rho)?);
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
    let slant = math::sqrt_pos((r1 - r0) * (r1 - r0) + length * length);
    let stiff = Stiffening::of(v)?;
    let (bays, bay) = stiff.bays(slant);
    let r = r0.min(r1);
    // A stiffened cone's panels carry the meridional line load.
    let monocoque = laws::cone_buckling_thickness(load, r, half_angle, m.modulus, sf);
    let line = sf * load / (TAU * r * math::cos(half_angle));
    let w = laws::wall(0.0, stiff.buckling(line, bay, m.modulus, monocoque), gauge);
    let area = PI * (r0 + r1) * slant;
    let mass = area * w.t * m.density;
    // Frames at both ends and between bays.
    let rings = stiff.rings(bays + 1, 0.5 * (r0 + r1), load, bay, m, gauge);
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
    if let Some(Value::Num(n)) = v.get("leg_count") {
        // Landing-leg hinges round the bottom ring (or a circle and station
        // the type gives), facing out, their roll up the stack.
        let n = *n as usize;
        let rc = opt(v, "leg_circle").map_or(r0, |d| d / 2.0);
        let z = v.get("leg_station").and_then(Value::num).unwrap_or(0.0);
        for i in 0..n {
            let a = TAU * i as f64 / n as f64;
            let out = DVec3::new(math::cos(a), math::sin(a), 0.0);
            anchors.insert(format!("leg.{i}"), Frame { pos: out * rc + DVec3::Z * z, normal: out, roll: DVec3::Z });
        }
    }
    let law = match (stiff.stringers, r0 == r1) {
        (Some(_), _) => "skin and stringers, a stringer panel (Farrar)",
        (None, true) => "cylinder buckling",
        (None, false) => "cone buckling (SP-8019)",
    };
    let lines: Vec<MassLine> = std::iter::once(sized("shell", mass, w, law)).chain(rings).collect();
    Ok(Shaped {
        primitives: vec![primitive],
        anchors,
        shell_mass: lines.iter().map(|l| l.mass).sum(),
        volumes: BTreeMap::new(),
        lines,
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
    // Sized at max-q when the type gives a crush pressure (part-laws 2.3):
    // the given faces and core are then minimums.
    let (tf, tc) = match opt(v, "design_pressure") {
        Some(p) => laws::sandwich_under_pressure(p, r, num(v, "safety_factor")?, face, tf, tc),
        None => (tf, tc),
    };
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
    let (wall, mut lines, areal) = match v.get("construction").and_then(Value::text).unwrap_or("sandwich") {
        "sandwich" => {
            let skin = Skin {
                areal_mass: areal,
                specific_heat: face.specific_heat,
                emissivity: face.emissivity,
                conductivity: face.conductivity,
                thickness: 2.0 * tf + tc,
                max_k: Some(face.destruction_k),
                coupling: None,
            };
            let line = MassLine {
                what: "half shell".into(),
                mass: area * areal,
                law: format!("half the area × sandwich areal mass {areal:.2} kg/m² (part-laws 2.3)"),
            };
            (skin, vec![line], areal)
        }
        "stringer" => fairing_stringers(v, r, lc + ln, area, materials)?,
        other => return Err(format!("construction {other:?} is not sandwich or stringer")),
    };
    // The acoustic blanket inside, by its thickness and foam (part-laws 2.3).
    if let Some(t) = opt(v, "blanket_thickness") {
        let foam = material_of(v, "blanket_material", materials)?;
        lines.push(MassLine {
            what: "acoustic blanket".into(),
            mass: area * t * foam.density,
            law: format!("half the area × {:.0} mm of {} (part-laws 2.3)", t * 1e3, foam.id),
        });
    }
    let mass: f64 = lines.iter().map(|l| l.mass).sum();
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
    // A clamshell's hinge: on the base ring at the point farthest from the
    // seam (the half lies at −Y), its axis along +X, so a positive turn
    // swings the half's top outward (part-laws 2.3).
    let hinge = Frame { pos: -DVec3::Y * r, normal: DVec3::X, roll: DVec3::Z };
    Ok(Shaped {
        primitives,
        anchors: [
            ("base".to_string(), frame(DVec3::ZERO, -DVec3::Z)),
            ("seam".to_string(), seam),
            ("hinge".to_string(), hinge),
        ]
        .into(),
        shell_mass: mass,
        volumes: BTreeMap::new(),
        lines,
        derived: derived(&[("length", lc + ln), ("areal_mass", areal), ("face", tf), ("core", tc)]),
    })
}

/// A skin-and-stringer fairing half's wall (part-laws 2.3): an aluminium
/// skin at least the hoop wall against the crush pressure and the designer's
/// skin gauge; stringers by Farrar's optimum panel against the design load
/// between ring frames at most `ring_spacing` apart, the smeared wall the
/// greater; half ring frames by Shanley's criterion at each bay's end, all
/// at the cylinder's radius (an upper bound over the nose). Its skin, its
/// mass lines and its areal mass.
fn fairing_stringers(
    v: &Params,
    r: f64,
    length: f64,
    area: f64,
    materials: &Materials,
) -> Result<(Skin, Vec<MassLine>, f64), String> {
    let m = material_of(v, "skin_material", materials)?;
    let sf = num(v, "safety_factor")?;
    let hoop = laws::hoop_thickness(opt(v, "design_pressure").unwrap_or(0.0), r, sf, laws::ultimate(m));
    let load = v.get("design_load").and_then(Value::num).unwrap_or(0.0);
    let bays = (length / num(v, "ring_spacing")?).ceil().max(1.0);
    let bay = length / bays;
    let n = sf * load / (TAU * r);
    let smeared =
        if n > 0.0 { laws::stiffened_thickness(n, bay, m.modulus, num(v, "stiffener_efficiency")?) } else { 0.0 };
    let w = laws::wall(hoop, smeared, num(v, "skin_thickness")?);
    let ring =
        laws::ring_area(load * r / 2.0, 2.0 * r, bay, m.modulus, num(v, "ring_depth")?, num(v, "skin_thickness")?);
    let lines = vec![
        sized("half shell", area * w.t * m.density, w, "skin and stringers (Farrar) over half the area"),
        MassLine {
            what: format!("half ring frames ({})", bays as usize + 1),
            mass: (bays + 1.0) * PI * r * ring * m.density,
            law: format!("Shanley's frame stiffness, {:.1} mm² each (part-laws 2.6)", ring * 1e6),
        },
    ];
    let areal = lines.iter().map(|l| l.mass).sum::<f64>() / area;
    Ok((m.skin(w.t, None), lines, areal))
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

/// A flat plate (part-laws 2.9): `length` along X, `width` along Y,
/// `thickness` up +Z from z = 0, of `material`; its mass l·w·t·ρ.
fn plate(v: &Params, materials: &Materials) -> Result<Shaped, String> {
    let (l, w, t) = (num(v, "length")?, num(v, "width")?, num(v, "thickness")?);
    let m = material(v, materials)?;
    let mass = l * w * t * m.density;
    Ok(Shaped {
        primitives: vec![Primitive {
            name: "plate".into(),
            shape: Shape::Box { center: DVec3::Z * (t / 2.0), half: DVec3::new(l / 2.0, w / 2.0, t / 2.0) },
            foot: false,
            skin: Some(skin(m, t)),
            nozzle: false,
        }],
        anchors: [
            ("bottom".to_string(), frame(DVec3::ZERO, -DVec3::Z)),
            ("top".to_string(), frame(DVec3::Z * t, DVec3::Z)),
        ]
        .into(),
        shell_mass: mass,
        volumes: BTreeMap::new(),
        lines: vec![MassLine {
            what: "plate".into(),
            mass,
            law: format!("area × {:.2} mm × density (part-laws 2.9)", t * 1e3),
        }],
        derived: derived(&[("area", l * w)]),
    })
}

/// A crew cabin (part-laws 2.8): a pressure shell of a cylinder or cone
/// frustum (`bottom_diameter` to `top_diameter`, `length` long) between two
/// ellipsoidal heads of height k·r, inside skirts out to each head's tip (the
/// outer shape a cylinder, a frustum and a cylinder). The barrel holds the
/// cabin's design pressure by a cone's hoop stress at its widest end,
/// SF·p·r/(σu·cos α); each head by 2.1's head law at its own radius; each
/// skirt carries the design load by cylinder buckling. Frame: z = 0 at the
/// lower skirt's end. Its air is the `cabin` volume.
fn cabin(v: &Params, materials: &Materials) -> Result<Shaped, String> {
    let (r0, r1) = (num(v, "bottom_diameter")? / 2.0, num(v, "top_diameter")? / 2.0);
    let (l, k) = (num(v, "length")?, num(v, "dome_ratio")?);
    let m = material(v, materials)?;
    let (p, load) = (num(v, "design_pressure")?, nonneg(v, "design_load")?);
    let (sf, gauge) = (num(v, "safety_factor")?, num(v, "min_gauge")?);
    let sigma = laws::ultimate(m);
    let half_angle = math::atan((r1 - r0).abs() / l);
    let slant = math::sqrt_pos((r1 - r0) * (r1 - r0) + l * l);
    let barrel = laws::wall(laws::hoop_thickness(p, r0.max(r1), sf, sigma) / math::cos(half_angle), 0.0, gauge);
    let head = |r: f64| laws::wall(laws::dome_thickness(p, r, k, sf, sigma), 0.0, gauge);
    let skirt = |r: f64| laws::wall(0.0, laws::buckling_thickness(load, r, m.modulus, sf, 0.0), gauge);
    let (h0, h1, s0, s1) = (head(r0), head(r1), skirt(r0), skirt(r1));
    let rho = m.density;
    let lines = vec![
        sized("barrel", PI * (r0 + r1) * slant * barrel.t * rho, barrel, "cone hoop at its widest"),
        sized("lower head", dome_area(r0, k * r0) * h0.t * rho, h0, "ellipsoidal head"),
        sized("upper head", dome_area(r1, k * r1) * h1.t * rho, h1, "ellipsoidal head"),
        sized("lower skirt", TAU * r0 * k * r0 * s0.t * rho, s0, "cylinder buckling"),
        sized("upper skirt", TAU * r1 * k * r1 * s1.t * rho, s1, "cylinder buckling"),
    ];
    let volume = PI * l / 3.0 * (r0 * r0 + r0 * r1 + r1 * r1) + dome_volume(r0, k * r0) + dome_volume(r1, k * r1);
    let (z0, z1) = (k * r0, k * r0 + l);
    let top = z1 + k * r1;
    let barrel_shape = if r0 == r1 {
        Shape::Cylinder { base: DVec3::Z * z0, axis: DVec3::Z * l, radius: r0 }
    } else {
        Shape::Frustum { base: DVec3::Z * z0, axis: DVec3::Z * l, r_base: r0, r_top: r1 }
    };
    let prim = |name: &str, shape, t: f64| Primitive {
        name: name.into(),
        shape,
        foot: false,
        skin: Some(skin(m, t)),
        nozzle: false,
    };
    Ok(Shaped {
        primitives: vec![
            prim("lower skirt", Shape::Cylinder { base: DVec3::ZERO, axis: DVec3::Z * z0, radius: r0 }, s0.t),
            prim("barrel", barrel_shape, barrel.t),
            prim("upper skirt", Shape::Cylinder { base: DVec3::Z * z1, axis: DVec3::Z * (k * r1), radius: r1 }, s1.t),
        ],
        anchors: [
            ("top".to_string(), frame(DVec3::Z * top, DVec3::Z)),
            ("bottom".to_string(), frame(DVec3::ZERO, -DVec3::Z)),
        ]
        .into(),
        shell_mass: lines.iter().map(|l| l.mass).sum(),
        volumes: [("cabin".to_string(), volume)].into(),
        lines,
        derived: derived(&[
            ("length_overall", top),
            ("barrel_wall", barrel.t),
            ("dome_wall", h0.t.max(h1.t)),
            ("skirt_wall", s0.t.max(s1.t)),
            ("cabin_volume", volume),
        ]),
    })
}

/// A landing leg (part-laws 2.7): its hinge at the origin, the strut down
/// −Z to the foot at z = −`length` (stowed: hanging along its host), the
/// foot pad below. The `hinge` anchor faces +X (towards its host's axis,
/// roll up the leg); the `axis` anchor's normal is +Y, so a positive turn
/// swings the foot outward (to −X).
fn leg(v: &Params, materials: &Materials) -> Result<Shaped, String> {
    let strut = material(v, materials)?;
    let core = material_of(v, "core_material", materials)?;
    let (length, diameter, foot_d) = (num(v, "length")?, num(v, "strut_diameter")?, num(v, "foot_diameter")?);
    let g = laws::landing_leg(&laws::LegDesign {
        mass: num(v, "design_mass")?,
        legs: num(v, "leg_count")?,
        speed: num(v, "touchdown_speed")?,
        length,
        diameter,
        stroke: num(v, "stroke")?,
        crush_strength: num(v, "crush_strength")?,
        foot_diameter: foot_d,
        sf: num(v, "safety_factor")?,
        gauge: num(v, "min_gauge")?,
        strut,
        core,
    });
    let (r, a) = (diameter / 2.0, foot_d / 2.0);
    // The pad is drawn a fifth of its radius deep (a drawing's choice).
    let pad = a / 5.0;
    let foot_base = DVec3::new(0.0, 0.0, -length - pad);
    let lines = vec![
        MassLine {
            what: "strut".into(),
            mass: g.strut,
            law: format!("tube against Euler buckling at the crush load; {:.2} mm (part-laws 2.7)", g.strut_wall * 1e3),
        },
        MassLine {
            what: "crush core".into(),
            mass: g.core,
            law: format!(
                "touchdown energy {:.0} J over the stroke at the core's crush strength (part-laws 2.7)",
                g.energy
            ),
        },
        MassLine { what: "foot".into(), mass: g.foot, law: "clamped disc under the crush load (part-laws 2.7)".into() },
        MassLine { what: "hinge".into(), mass: g.hinge, law: "pin and lugs at the crush load (part-laws 2.7)".into() },
    ];
    Ok(Shaped {
        primitives: vec![
            Primitive {
                name: "strut".into(),
                shape: Shape::Strut { from: DVec3::ZERO, to: DVec3::new(0.0, 0.0, -length), radius: r },
                foot: false,
                skin: Some(skin(strut, g.strut_wall)),
                nozzle: false,
            },
            Primitive {
                name: "foot".into(),
                shape: Shape::Cylinder { base: foot_base, axis: DVec3::Z * pad, radius: a },
                foot: true,
                skin: Some(skin(strut, g.strut_wall)),
                nozzle: false,
            },
        ],
        anchors: [
            ("hinge".to_string(), Frame { pos: DVec3::ZERO, normal: DVec3::X, roll: DVec3::Z }),
            ("axis".to_string(), Frame { pos: DVec3::ZERO, normal: DVec3::Y, roll: DVec3::Z }),
        ]
        .into(),
        shell_mass: lines.iter().map(|l| l.mass).sum(),
        volumes: BTreeMap::new(),
        lines,
        derived: derived(&[
            ("stroke", num(v, "stroke")?),
            ("crush", g.crush),
            ("stiffness", g.stiffness),
            ("foot_radius", a),
            ("strut_wall", g.strut_wall),
            ("energy", g.energy),
        ]),
    })
}

/// The pieces a nozzle is drawn with.
const NOZZLE_PRIMITIVES: usize = 6;

fn text<'a>(v: &'a Params, name: &str) -> Result<&'a str, String> {
    v.get(name).and_then(Value::text).ok_or(format!("needs a word {name}"))
}

/// The catalogue's liquid engine (part-laws 4). Frame: z = 0 at the mount
/// and the injector face, the chamber, convergent cone and nozzle below it
/// along −Z; the injector's manifold dome sits inside the mount's ring.
/// A liquid engine's drawn primitives: the chamber, the convergent cone,
/// the nozzle in frustums (the extension's past `x_c` in its own skin).
fn engine_primitives(c: &Contour, layers: &Layers, p: f64, x_c: f64, extension: Skin) -> Vec<Primitive> {
    let (rt, rc, x_t) = (c.throat_radius, c.chamber_radius, c.throat_x());
    let x_e = c.points[c.points.len() - 1].0;
    let structure_skin = |r: f64| {
        let (areal, w) = layers.areal_mass(r, p);
        Skin { areal_mass: areal, ..skin(layers.structure, w.t) }
    };
    let mut primitives = Vec::new();
    if c.chamber_length > 0.0 {
        primitives.push(Primitive {
            name: "chamber".into(),
            shape: Shape::Cylinder {
                base: -DVec3::Z * c.chamber_length,
                axis: DVec3::Z * c.chamber_length,
                radius: rc,
            },
            foot: false,
            skin: Some(structure_skin(rc)),
            nozzle: false,
        });
    }
    primitives.push(Primitive {
        name: "convergent".into(),
        shape: Shape::Frustum { base: -DVec3::Z * x_t, axis: DVec3::Z * c.convergent_length, r_base: rt, r_top: rc },
        foot: false,
        skin: Some(structure_skin(rt)),
        nozzle: false,
    });
    for i in 0..NOZZLE_PRIMITIVES {
        let x0 = x_t + (x_e - x_t) * i as f64 / NOZZLE_PRIMITIVES as f64;
        let x1 = x_t + (x_e - x_t) * (i + 1) as f64 / NOZZLE_PRIMITIVES as f64;
        let (r0, r1) = (c.radius_at(x0), c.radius_at(x1));
        primitives.push(Primitive {
            name: format!("nozzle.{i}"),
            shape: Shape::Frustum { base: -DVec3::Z * x1, axis: DVec3::Z * (x1 - x0), r_base: r1, r_top: r0 },
            foot: false,
            skin: Some(if x0 >= x_c { extension } else { structure_skin(r1) }),
            nozzle: true,
        });
    }
    primitives
}

/// A regenerative engine's channels (part-laws 4.11): the fuel's design
/// flow ṁ·1/(1 + O/F), ṁ = Pc·A_t/c* (the ideal c* of the combustion table at
/// the design's Pc and O/F: the rated c* efficiency is the design's rating,
/// not geometry, so the real flow is that much higher and the channels a
/// little faster than designed), at the fuel's density at 290 K; `None` for
/// any other cooling.
fn jacket_channels(v: &Params, r_t: f64) -> Result<Option<chamber::Channels>, String> {
    if text(v, "cooling")? != "regenerative" {
        return Ok(None);
    }
    let props = crate::props::Props::standard();
    let name = |k: &str| {
        let medium = text(v, k)?;
        crate::props::table_name(medium).ok_or(format!("{k} {medium:?}: no property table"))
    };
    let (ox, fu) = (name("oxidizer")?, name("fuel")?);
    let table = props.combustion(ox, fu).ok_or(format!("no combustion table for {ox}/{fu}"))?;
    let (pc, of) = (num(v, "chamber_pressure")?, num(v, "mixture_ratio")?);
    let cstar = table.state(crate::props::combustion::Model::Equilibrium, pc, of, 0.0, 2.0).cstar;
    let rho = props.fluid(fu).ok_or(format!("no fluid table {fu}"))?.liquid(290.0, 1.0e6).rho;
    let m_fuel = pc * PI * r_t * r_t / cstar / (1.0 + of);
    Ok(Some(chamber::channels(
        m_fuel,
        rho,
        num(v, "coolant_velocity")?,
        r_t,
        nonneg(v, "liner_thickness")?,
        nonneg(v, "land_fraction")?,
        num(v, "channel_aspect")?,
    )))
}

/// A liquid engine's wall layers (part-laws 4.2), whether its structure
/// holds a coolant (and at what multiple of Pc), and the law's words; its
/// channels' depth `h` from [`jacket_channels`].
fn engine_layers<'a>(
    v: &Params,
    h: f64,
    materials: &'a Materials,
) -> Result<(Layers<'a>, Option<f64>, String), String> {
    let liner = material_of(v, "liner_material", materials)?;
    let t_liner = nonneg(v, "liner_thickness")?;
    let f = nonneg(v, "land_fraction")?;
    let (hot, h, f, coolant, what) = match text(v, "cooling")? {
        "regenerative" if t_liner > 0.0 && h > 0.0 && f > 0.0 => {
            let k = num(v, "coolant_pressure_ratio")?;
            (Some((liner, t_liner)), h, f, Some(k), format!("regenerative: liner, lands, jacket hoop at {k:.2} Pc"))
        }
        "ablative" if t_liner > 0.0 => {
            (Some((liner, t_liner)), 0.0, 0.0, None, "ablator and its case, hoop at the gas pressure".into())
        }
        "radiative" => (None, 0.0, 0.0, None, "radiative wall, hoop at the gas pressure".into()),
        "regenerative" => return Err("a regenerative wall needs a liner, channels and lands".into()),
        "ablative" => return Err("an ablative wall needs a liner_thickness of ablator".into()),
        other => return Err(format!("cooling {other:?} is not regenerative, ablative or radiative")),
    };
    let layers = Layers {
        hot,
        channel_height: h,
        land_fraction: f,
        structure: material_of(v, "structure_material", materials)?,
        structure_k: num(v, "structure_k")?,
        sf: num(v, "safety_factor")?,
        min_gauge: num(v, "min_gauge")?,
    };
    let what = format!("{what}, {:.0} K", layers.structure_k);
    Ok((layers, coolant, what))
}

/// The catalogue's liquid engine (part-laws 4). Frame: z = 0 at the mount
/// and the injector face, the chamber, convergent cone and nozzle below it
/// along −Z; the injector's manifold dome sits inside the mount's ring.
fn liquid_engine(v: &Params, materials: &Materials) -> Result<Shaped, String> {
    let deg = |k: &str| nonneg(v, k).map(f64::to_radians);
    let d = chamber::Design {
        throat_radius: num(v, "throat_radius")?,
        contraction_ratio: num(v, "contraction_ratio")?,
        l_star: num(v, "characteristic_length")?,
        convergent_angle: deg("convergent_angle")?,
        area_ratio: num(v, "area_ratio")?,
        bell_fraction: num(v, "bell_fraction")?,
        bell_entry: deg("bell_entry")?,
        bell_exit: deg("bell_exit")?,
    };
    let c = Contour::of(&d)?;
    let (pc, sf, gauge) = (num(v, "chamber_pressure")?, num(v, "safety_factor")?, num(v, "min_gauge")?);
    let eps_c = num(v, "cooled_area_ratio")?;
    if eps_c > d.area_ratio {
        return Err(format!("cooled_area_ratio {eps_c} is past the exit's {}", d.area_ratio));
    }
    let ch = jacket_channels(v, c.throat_radius)?;
    let (layers, coolant, what) = engine_layers(v, ch.map_or(0.0, |c| c.height), materials)?;
    let (rt, rc) = (c.throat_radius, c.chamber_radius);
    let (x_t, x_c) = (c.throat_x(), c.x_at_area_ratio(eps_c));
    let x_e = c.points[c.points.len() - 1].0;
    // What the structure holds: a regenerative jacket its coolant at
    // `ratio`·Pc all along; otherwise the gas (part-laws 4.2).
    let held = |x: f64| match coolant {
        Some(k) => k * pc,
        None => {
            let r = c.radius_at(x);
            chamber::wall_pressure(pc, if x <= x_t { 1.0 } else { r * r / (rt * rt) })
        }
    };
    let mut lines = Vec::new();
    let mut wall = Wall { t: 0.0, governs: laws::Governs::MinGauge };
    for (piece, from, to) in
        [("chamber", 0.0, c.chamber_length), ("convergent", c.chamber_length, x_t), ("nozzle", x_t, x_c)]
    {
        let bands = c.bands(from, to);
        if bands.is_empty() {
            continue;
        }
        let (m, w) = layers.mass(&bands, held);
        if piece == "chamber" || wall.t == 0.0 {
            wall = w;
        }
        lines.push(sized(piece, m, w, &what));
    }
    let ext = material_of(v, "extension_material", materials)?;
    let t_ext = num(v, "extension_thickness")?;
    let ext_area: f64 = c.bands(x_c, x_e).iter().map(|&b| chamber::band_area(b)).sum();
    if ext_area > 0.0 {
        let law = format!("radiative extension: area × {:.2} kg/m² ({:.2} mm)", t_ext * ext.density, t_ext * 1e3);
        lines.push(MassLine { what: "nozzle extension".into(), mass: ext_area * t_ext * ext.density, law });
    }
    let inj = material_of(v, "injector_material", materials)?;
    let p_manifold = pc * (1.0 + num(v, "injector_drop")?);
    let (plate, dome, m_inj) = chamber::injector(rc, p_manifold, sf, inj, gauge);
    lines.push(MassLine {
        what: "injector".into(),
        mass: m_inj,
        law: format!(
            "clamped plate {:.2} mm and dome {:.2} mm at the manifold's {:.2} MPa (part-laws 4.3)",
            plate.t * 1e3,
            dome.t * 1e3,
            p_manifold * 1e-6
        ),
    });
    let primitives = engine_primitives(&c, &layers, held(0.0), x_c, skin(ext, t_ext));
    let mut derived = derived(&[
        ("throat_area", PI * rt * rt),
        ("chamber_radius", rc),
        ("chamber_length", c.chamber_length),
        ("convergent_length", c.convergent_length),
        ("exit_radius", c.exit_radius),
        ("exit_area", PI * c.exit_radius * c.exit_radius),
        ("nozzle_length", c.nozzle_length),
        ("length", x_e),
        ("chamber_volume", c.volume),
        ("wall", wall.t),
        ("channel_height", ch.map_or(0.0, |c| c.height)),
        ("channel_width", ch.map_or(0.0, |c| c.width)),
        ("channel_count", ch.map_or(0.0, |c| c.count)),
    ]);
    derived.insert("chamber_governs".into(), Value::Text(wall.governs.name().into()));
    Ok(Shaped {
        primitives,
        // The gimbal's pivot at the mount, its normal the thrust's neutral
        // direction on the craft (an articulated mount's axis, D132).
        anchors: [
            ("mount".to_string(), frame(DVec3::ZERO, DVec3::Z)),
            ("gimbal".to_string(), frame(DVec3::ZERO, DVec3::Z)),
            ("exit".to_string(), frame(-DVec3::Z * x_e, -DVec3::Z)),
        ]
        .into(),
        shell_mass: lines.iter().map(|l| l.mass).sum(),
        volumes: BTreeMap::new(),
        lines,
        derived,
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

    fn engine_values(cooling: &str) -> Params {
        let (n, t) = (Value::Num, |s: &str| Value::Text(s.into()));
        values(&[
            ("chamber_pressure", n(5.0e6)),
            ("throat_radius", n(0.06)),
            ("contraction_ratio", n(3.0)),
            ("characteristic_length", n(1.1)),
            ("convergent_angle", n(30.0)),
            ("area_ratio", n(16.0)),
            ("bell_fraction", n(0.8)),
            ("bell_entry", n(26.0)),
            ("bell_exit", n(10.0)),
            ("cooling", t(cooling)),
            ("cooled_area_ratio", n(4.0)),
            ("liner_material", t("copper-narloy-z")),
            ("liner_thickness", n(0.001)),
            ("oxidizer", t("LOX")),
            ("fuel", t("RP-1")),
            ("mixture_ratio", n(2.3)),
            ("coolant_velocity", n(15.0)),
            ("channel_aspect", n(4.0)),
            ("land_fraction", n(0.4)),
            ("structure_material", t("inconel-718")),
            ("structure_k", n(500.0)),
            ("coolant_pressure_ratio", n(1.5)),
            ("extension_material", t("niobium-c103")),
            ("extension_thickness", n(0.0008)),
            ("injector_material", t("inconel-718")),
            ("injector_drop", n(0.2)),
            ("safety_factor", n(1.4)),
            ("min_gauge", n(0.0005)),
        ])
    }

    /// The liquid engine by hand (part-laws 4): the chamber barrel's
    /// regenerative wall (liner, lands, a jacket holding 1.5 Pc at 500 K),
    /// the extension by area and areal mass, the injector; what the engine
    /// boundary reads is derived; a radiative wall holds only the gas.
    #[test]
    fn liquid_engine_by_hand() {
        use crate::props::combustion::Model::Equilibrium;
        let mats = crate::materials::materials();
        let (cu, inco, nb) =
            (mats.get("copper-narloy-z").unwrap(), mats.get("inconel-718").unwrap(), mats.get("niobium-c103").unwrap());
        let s = Builder::LiquidEngine.build(&engine_values("regenerative"), mats).unwrap();
        let c = chamber::Contour::of(&chamber::Design {
            throat_radius: 0.06,
            contraction_ratio: 3.0,
            l_star: 1.1,
            convergent_angle: 30f64.to_radians(),
            area_ratio: 16.0,
            bell_fraction: 0.8,
            bell_entry: 26f64.to_radians(),
            bell_exit: 10f64.to_radians(),
        })
        .unwrap();
        let rc = 0.06 * 3f64.sqrt();
        // The channels (part-laws 4.11): the fuel's share of Pc·A_t/c* at
        // 15 m/s, spread round 60 % of the circumference behind the liner.
        let props = crate::props::Props::standard();
        let cstar = props.combustion("oxygen", "rp-1").unwrap().state(Equilibrium, 5.0e6, 2.3, 0.0, 2.0).cstar;
        let rho = props.fluid("rp-1").unwrap().liquid(290.0, 1.0e6).rho;
        let m_fuel = 5.0e6 * PI * 0.0036 / cstar / 3.3;
        let h = m_fuel / (rho * 15.0) / (0.6 * TAU * 0.061);
        let count = (0.6 * TAU * 0.061 * 4.0 / h).floor();
        assert!((s.derived["channel_height"].num().unwrap() - h).abs() < 1e-15);
        assert_eq!(s.derived["channel_count"], Value::Num(count));
        let jacket = 1.4 * 1.5 * 5.0e6 * (rc + 0.001 + h) / inco.strength_at(500.0).1;
        let areal = cu.density * (0.001 + 0.4 * h) + jacket * inco.density;
        let line = |what: &str| s.lines.iter().find(|l| l.what == what).unwrap().mass;
        let barrel = TAU * rc * c.chamber_length * areal;
        assert!((line("chamber") - barrel).abs() < 1e-9 * barrel, "{} vs {barrel}", line("chamber"));
        assert!((s.derived["wall"].num().unwrap() - jacket).abs() < 1e-15 * jacket.max(1.0));
        // Past area ratio 4: niobium at 0.8 mm over the rest of the bell.
        let x4 = c.x_at_area_ratio(4.0);
        let ext: f64 = c.bands(x4, f64::INFINITY).iter().map(|&b| chamber::band_area(b)).sum();
        assert!((line("nozzle extension") - ext * 0.0008 * nb.density).abs() < 1e-9);
        let (_, _, inj) = chamber::injector(rc, 6.0e6, 1.4, inco, 0.0005);
        assert!((line("injector") - inj).abs() < 1e-12);
        assert!((s.shell_mass - s.lines.iter().map(|l| l.mass).sum::<f64>()).abs() < 1e-12);
        // What the boundary reads.
        let d = |k: &str| s.derived[k].num().unwrap();
        assert!((d("exit_radius") - 0.24).abs() < 1e-12 && (d("throat_area") - PI * 0.0036).abs() < 1e-15);
        assert_eq!((d("nozzle_length"), d("chamber_length")), (c.nozzle_length, c.chamber_length));
        assert_eq!(s.anchors["exit"].pos, -DVec3::Z * d("length"));
        assert!(s.primitives.iter().filter(|p| p.nozzle).count() == NOZZLE_PRIMITIVES);
        // Radiative: one wall holding the gas, Pc to the throat and at most
        // Pc/ε past it: the nozzle is far lighter than the jacket's.
        let r = Builder::LiquidEngine.build(&engine_values("radiative"), mats).unwrap();
        let rl = |what: &str| r.lines.iter().find(|l| l.what == what).unwrap().mass;
        assert!(rl("nozzle") < line("nozzle") / 3.0, "{} vs {}", rl("nozzle"), line("nozzle"));
        let mut bad = engine_values("regenerative");
        bad.insert("land_fraction".into(), Value::Num(0.0));
        assert!(Builder::LiquidEngine.build(&bad, mats).unwrap_err().contains("lands"));
        bad = engine_values("ablative");
        bad.insert("cooled_area_ratio".into(), Value::Num(20.0));
        assert!(Builder::LiquidEngine.build(&bad, mats).unwrap_err().contains("past the exit"));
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
