//! The mass laws of the parts catalogue (answers 6, 9, 10, 41;
//! `docs/technical/part-laws.md` gives each one's equation, inputs, range,
//! source and label). Every law is a pure function of a design's values and
//! a material from `data/materials.ron` (answer 11); the builders
//! ([`super::shape`]) and the component mass rule ([`Mass`]) call them.
//!
//! Where physics is thin (valves, avionics, sensors, release devices,
//! thrusters) the law is a correlation fitted across a committed data set of
//! many real units ([`DataSet`], [`Fit`]), labelled E, never one vehicle's
//! number (answer 5, D125). Parts and components just have masses (answer
//! 10): no allowance fractions for welds and brackets.

use super::mount::Bind;
use super::param::{Params, Value};
use crate::materials::{Material, Materials};
use crate::math::{self, PI, TAU};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The temperature walls are sized at (K): room, where tanks are proof
/// tested; conservative for cryogenic tanks, whose alloys are stronger cold.
pub const SIZING_K: f64 = 295.0;

/// A material's ultimate strength at [`SIZING_K`] (Pa).
pub fn ultimate(m: &Material) -> f64 {
    m.strength_at(SIZING_K).1
}

/// What set a wall's thickness.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Governs {
    Pressure,
    Buckling,
    MinGauge,
}

impl Governs {
    pub fn name(self) -> &'static str {
        match self {
            Governs::Pressure => "pressure",
            Governs::Buckling => "buckling",
            Governs::MinGauge => "minimum gauge",
        }
    }
}

/// A sized wall: its thickness (m) and what set it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wall {
    pub t: f64,
    pub governs: Governs,
}

/// The thickest of a pressure, a buckling and a minimum-gauge thickness.
pub fn wall(pressure: f64, buckling: f64, min_gauge: f64) -> Wall {
    if min_gauge >= pressure && min_gauge >= buckling {
        Wall { t: min_gauge, governs: Governs::MinGauge }
    } else if pressure >= buckling {
        Wall { t: pressure, governs: Governs::Pressure }
    } else {
        Wall { t: buckling, governs: Governs::Buckling }
    }
}

/// A cylinder's wall against its hoop stress p·r/t at `sf` times `p` (Pa):
/// sf·p·r/σu.
pub fn hoop_thickness(p: f64, r: f64, sf: f64, sigma: f64) -> f64 {
    sf * p * r / sigma
}

/// An ellipsoidal head's wall (half a spheroid of radius `r`, height `k`·r):
/// the crown's membrane stress p·r/(2k·t) and, below k = 1/√2, the
/// equator's compressive hoop stress (1/(2k²) − 1)·p·r/t, at `sf` times `p`.
/// k = 1 is a hemisphere (sf·p·r/(2σ)).
pub fn dome_thickness(p: f64, r: f64, k: f64, sf: f64, sigma: f64) -> f64 {
    let crown = sf * p * r / (2.0 * k * sigma);
    let equator = sf * p * r * (1.0 / (2.0 * k * k) - 1.0).max(0.0) / sigma;
    crown.max(equator)
}

/// The thinnest wall (m) with which a cylinder of radius `r` and modulus
/// `e` carries `sf` times a compressive `load` (N, axial plus bending's
/// equivalent), relieved by an internal `pressure` (Pa) on its ends
/// (p·r/2 per metre of circumference) and stiffened by it (SP-8007's Δγ,
/// [`crate::systems::structure::pressurised_buckling`], the runtime check's
/// own law, so a sized wall passes it). The unpressurised buckling line load
/// is γ·0.605·E·t²/r with the knockdown γ = [`crate::catalog::KNOCKDOWN`].
/// Zero when the pressure alone carries the load.
pub fn buckling_thickness(load: f64, r: f64, e: f64, sf: f64, pressure: f64) -> f64 {
    let need = sf * load / (TAU * r) - pressure.max(0.0) * r / 2.0;
    if need <= 0.0 {
        return 0.0;
    }
    let gamma = crate::catalog::KNOCKDOWN;
    let carries = |t: f64| {
        let n0 = gamma * 0.605 * e * t * t / r;
        crate::systems::structure::pressurised_buckling(n0, r, pressure.max(0.0))
    };
    // Unpressurised, the wall that carries `need` exactly: an upper bound.
    let mut hi = math::sqrt_pos(need * r / (gamma * 0.605 * e));
    let mut lo = 0.0;
    for _ in 0..64 {
        let mid = 0.5 * (lo + hi);
        if carries(mid) >= need {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    hi
}

/// A conical shell's wall against `sf` times `load` (N): SP-8019's
/// equivalent cylinder, P_cr = 2π·γ·0.605·E·t²·cos²α (half-angle α), so the
/// cylinder's law with the load over cos²α. Unpressurised.
pub fn cone_buckling_thickness(load: f64, r: f64, half_angle: f64, e: f64, sf: f64) -> f64 {
    let c = math::cos(half_angle);
    buckling_thickness(load / (c * c), r, e, sf, 0.0)
}

/// The area of half a spheroid of equator radius `a` and height `c`
/// (`c` ≤ `a`): an ellipsoidal head.
pub fn dome_area(a: f64, c: f64) -> f64 {
    if c >= a {
        return 2.0 * PI * a * a;
    }
    let e = math::sqrt_pos(1.0 - c * c / (a * a));
    PI * a * a * (1.0 + (1.0 - e * e) / e * math::atanh(e))
}

/// The volume of half a spheroid of equator radius `a` and height `c`.
pub fn dome_volume(a: f64, c: f64) -> f64 {
    2.0 / 3.0 * PI * a * a * c
}

/// A sphere's radius from its volume.
pub fn sphere_radius(v: f64) -> f64 {
    math::cbrt(3.0 * v / (4.0 * PI))
}

/// A thin spherical shell's wall at `sf` times `p`: sf·p·r/(2σu).
pub fn sphere_thickness(p: f64, r: f64, sf: f64, sigma: f64) -> f64 {
    sf * p * r / (2.0 * sigma)
}

/// A thin toroidal manifold's wall at `sf` times `p`: the hoop stress is
/// greatest at the inner equator, p·a/t·(2R − a)/(2(R − a)) (Roark, thin
/// shells of revolution, the torus), for a tube of radius `a` bent round a
/// ring of radius `big_r`; never below `min_gauge`. Its wall and mass
/// 4π²·R·a·t·ρ.
pub fn torus(p: f64, big_r: f64, a: f64, sf: f64, m: &Material, min_gauge: f64) -> (Wall, f64) {
    let t = sf * p * a / ultimate(m) * (2.0 * big_r - a) / (2.0 * (big_r - a));
    let w = wall(t, 0.0, min_gauge);
    (w, 4.0 * PI * PI * big_r * a * w.t * m.density)
}

/// A filament-wound sphere's wall at `sf` times `p` by netting analysis:
/// fibres laid evenly in every direction of the surface carry an equal
/// biaxial membrane stress at half their strength along the fibre σ₁, so
/// p·r/2 = σ₁·t/2 and t = sf·p·r/σ₁ (twice a metal wall of strength σ₁).
pub fn netting_thickness(p: f64, r: f64, sf: f64, sigma_fibre: f64) -> f64 {
    sf * p * r / sigma_fibre
}

/// A tube's wall and mass: hoop stress at `sf` times `p` over the inner
/// diameter `d`, never below `min_gauge`; mass π·(d + t)·t·L·ρ.
pub fn tube(d: f64, length: f64, p: f64, sf: f64, m: &Material, min_gauge: f64) -> (Wall, f64) {
    let w = wall(hoop_thickness(p, d / 2.0, sf, ultimate(m)), 0.0, min_gauge);
    (w, PI * (d + w.t) * w.t * length * m.density)
}

/// A helical spring's mass storing `energy` (J): the wire in torsion holds
/// τ²·V/(4G) at a working stress τ on its surface, so V = 4·G·U/τ², with
/// τ = [`SPRING_SHEAR`]·σu and G = E/(2(1 + ν)), ν = 0.3.
pub fn spring_mass(energy: f64, m: &Material) -> f64 {
    let g = m.modulus / 2.6;
    let tau = SPRING_SHEAR * ultimate(m);
    4.0 * g * energy / (tau * tau) * m.density
}

/// A pump's shaft power (W): its hydraulic power ṁ·Δp/ρ over its
/// efficiency.
pub fn pump_power(mdot: f64, rise: f64, density: f64, efficiency: f64) -> f64 {
    mdot * rise / (density * efficiency)
}

/// A static helical compression spring's allowable shear stress over its
/// wire's ultimate tensile strength (E: Shigley's Mechanical Engineering
/// Design, chapter 10, about 0.45 for static service).
pub const SPRING_SHEAR: f64 = 0.45;

/// Cylindrical cells packed in a square grid fill π/4 of their box.
pub const CELL_PACKING: f64 = PI / 4.0;

/// A battery of `n` cells, each `wh` (Wh) at `specific` (Wh/kg) and
/// `density` (Wh/L), in a cubic case of wall `case_t` (m) of `case`: the
/// cells' mass, the case's mass and the case's side (m).
pub fn battery(n: f64, wh: f64, specific: f64, density: f64, case_t: f64, case: &Material) -> (f64, f64, f64) {
    let cells = n * wh / specific;
    let side = math::cbrt(n * wh / (density * 1000.0) / CELL_PACKING);
    (cells, 6.0 * side * side * case_t * case.density, side)
}

/// A wire harness of `pairs` circuits in parallel, each a conductor out and
/// one back of cross-section `area` (m²) in an insulating wall `t_ins` (m),
/// `length` (m) long (part-laws 3.6): its mass 2·pairs·L·(A·ρc + A_i·ρi),
/// A_i = π((r + t)² − r²), r = √(A/π); its loop resistance 2·ρe·L/(pairs·A)
/// (Ω), ρe the conductor's resistivity.
pub fn harness(
    pairs: f64,
    length: f64,
    area: f64,
    t_ins: f64,
    resistivity: f64,
    c: &Material,
    i: &Material,
) -> (f64, f64) {
    let r = math::sqrt_pos(area / PI);
    let ins = PI * ((r + t_ins) * (r + t_ins) - r * r);
    let mass = 2.0 * pairs * length * (area * c.density + ins * i.density);
    (mass, 2.0 * resistivity * length / (pairs * area))
}

/// A slender rod's diameter (m) against Euler buckling between pins `l`
/// apart under `sf` times `force`, π²EI/l² with I = πd⁴/64, and never below
/// its compressive strength's area.
pub fn rod_diameter(force: f64, l: f64, sf: f64, m: &Material) -> f64 {
    let euler = math::pow(64.0 * sf * force * l * l / (PI * PI * PI * m.modulus), 0.25);
    let crush = math::sqrt_pos(4.0 * sf * force / (PI * ultimate(m)));
    euler.max(crush)
}

/// A flat end plate clamped at radius `a` under `p` at `sf`: Roark's
/// 3·p·a²/(4t²) at the edge (table 11.2, case 10b), so t = a·√(3·sf·p/(4σu)).
pub fn clamped_plate(p: f64, a: f64, sf: f64, sigma: f64) -> f64 {
    a * math::sqrt_pos(3.0 * sf * p / (4.0 * sigma))
}

/// A double-acting hydraulic actuator of rated force `force` (N) and
/// `stroke` (m) on a supply at `p` (Pa) (part-laws 4.7): the piston's area
/// F/p, its bore r = √(F/(πp)); the barrel, the stroke plus two bore
/// diameters long (the piston and the gland, E), holds p by hoop stress
/// (never below gauge); two flat end caps and a piston as clamped plates;
/// the rod, as long as the barrel, against Euler buckling between pins at
/// full stroke. The mass (kg), the bore (m) and the length retracted (m).
/// Not counted: the servovalve and its manifold, the feedback sensor.
pub fn hydraulic_actuator(force: f64, stroke: f64, p: f64, sf: f64, m: &Material, gauge: f64) -> (f64, f64, f64) {
    let sigma = ultimate(m);
    let r = math::sqrt_pos(force / (PI * p));
    let length = stroke + 4.0 * r;
    let t = wall(hoop_thickness(p, r, sf, sigma), 0.0, gauge).t;
    let cap = clamped_plate(p, r, sf, sigma).max(gauge);
    let rod = rod_diameter(force, length + stroke, sf, m);
    let barrel = TAU * (r + t / 2.0) * t * length;
    let plates = 2.0 * PI * (r + t) * (r + t) * cap + PI * r * r * cap;
    let mass = (barrel + plates + PI * rod * rod / 4.0 * length) * m.density;
    (mass, r, length)
}

/// A brushless servomotor's continuous power over its mass (W/kg, E:
/// aerospace frameless servomotors run about 0.5-2 kW/kg).
pub const MOTOR_SPECIFIC_POWER: f64 = 1000.0;

/// An electromechanical actuator of rated force `force` (N), `stroke` (m)
/// and slew speed `speed` (m/s) (part-laws 4.7): a ball screw whose shaft,
/// the stroke plus a nut's length long, resists Euler buckling at full
/// stroke; a nut a cylinder two shaft diameters long and wide (E); a housing
/// tube round the screw at gauge; a motor of power F·v at
/// [`MOTOR_SPECIFIC_POWER`] (E). The mass (kg) and the motor's power (W).
/// Not counted: the gearing, the brake, the controller.
pub fn electromechanical_actuator(
    force: f64,
    stroke: f64,
    speed: f64,
    sf: f64,
    m: &Material,
    gauge: f64,
) -> (f64, f64) {
    let rough = rod_diameter(force, 2.0 * stroke, sf, m);
    let screw_len = stroke + 2.0 * rough;
    let d = rod_diameter(force, screw_len + stroke, sf, m);
    let screw = PI * d * d / 4.0 * screw_len;
    let nut = PI * (d * d - d * d / 4.0) * 2.0 * d;
    let housing = PI * 2.0 * d * gauge * screw_len;
    let power = force * speed;
    ((screw + nut + housing) * m.density + power / MOTOR_SPECIFIC_POWER, power)
}

/// A pin's allowable shear over its ultimate tensile strength (E: von
/// Mises, 1/√3), and a lug's allowable bearing over it (E: Bruhn D1's 1.5
/// for e/D near 1.5, its ultimate bearing).
pub const PIN_SHEAR: f64 = 0.577;
pub const LUG_BEARING: f64 = 1.5;

/// An engine's gimbal block carrying `sf` times `load` (N) (part-laws 4.8):
/// a cross whose two pins are each in double shear, d = √(2·sf·F/(π·τ)), τ
/// = [`PIN_SHEAR`]·σu; four lug ears (a clevis each side), each bearing
/// half the load over d·t at [`LUG_BEARING`]·σu, an ear 2.5·d wide (edge
/// distance 1.25·d, E) and as long; the cross a cube of 2·d; each pin
/// through two ears and the cross. The mass (kg) and the pin (m).
pub fn gimbal_block(load: f64, sf: f64, m: &Material) -> (f64, f64) {
    let sigma = ultimate(m);
    let d = math::sqrt_pos(2.0 * sf * load / (PI * PIN_SHEAR * sigma));
    let t = sf * load / (2.0 * LUG_BEARING * sigma * d);
    let w = 2.5 * d;
    let ears = 4.0 * (w * w - PI * d * d / 4.0) * t;
    let cross = 8.0 * d * d * d - 2.0 * PI * d * d / 4.0 * 2.0 * d;
    let pins = 2.0 * PI * d * d / 4.0 * (2.0 * d + 2.0 * t);
    ((ears + cross + pins) * m.density, d)
}

/// A hinge fitting carrying `sf` times `load` (N) (part-laws 2.8): one pin
/// in double shear through a clevis of two ears and a lug of twice an ear's
/// thickness, each ear bearing half the load at [`LUG_BEARING`]·σu, every
/// plate 2.5·d square less its hole (the gimbal block's proportions, E).
/// The mass (kg) and the pin (m).
pub fn hinge_fitting(load: f64, sf: f64, m: &Material) -> (f64, f64) {
    let sigma = ultimate(m);
    let d = math::sqrt_pos(2.0 * sf * load / (PI * PIN_SHEAR * sigma));
    let t = sf * load / (2.0 * LUG_BEARING * sigma * d);
    let plates = 4.0 * t * (6.25 * d * d - PI * d * d / 4.0);
    let pin = PI * d * d / 4.0 * 4.0 * t;
    ((plates + pin) * m.density, d)
}

// ---------------------------------------------------------------------------
// Recovery, landing and crew (part-laws 3.8-3.10, 2.7-2.9).

/// A parachute canopy's inflated diameter over its nominal diameter D₀
/// (E: solid and ringsail canopies inflate to about 0.67-0.70 of D₀;
/// Knacke, *Parachute Recovery Systems Design Manual*, NWC TP 6575, 1991).
pub const INFLATED_RATIO: f64 = 0.7;

/// One parachute's pieces (part-laws 3.8), each in kg, and its design
/// opening load (N) and packed size (m).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Canopy {
    pub cloth: f64,
    pub lines: f64,
    pub riser: f64,
    pub bag: f64,
    /// The design opening load, Cx·q·Cd·S₀ (reefed: times the first
    /// stage's fraction).
    pub load: f64,
    /// The side of its packed cube.
    pub side: f64,
}

impl Canopy {
    pub fn mass(&self) -> f64 {
        self.cloth + self.lines + self.riser + self.bag
    }
}

/// The inputs of [`parachute`]: a canopy's design (all the designer's).
#[derive(Clone, Copy, Debug)]
pub struct ChuteDesign<'a> {
    /// Nominal diameter D₀ (m): S₀ = π·D₀²/4.
    pub d0: f64,
    /// Drag coefficient on S₀.
    pub cd: f64,
    /// The highest dynamic pressure it opens at (Pa).
    pub q: f64,
    /// Opening-load factor Cx.
    pub cx: f64,
    /// The first reefed stage's fraction of the full drag area (1: none).
    pub reef: f64,
    pub sf: f64,
    /// The canopy cloth's areal mass (kg/m²: the cloth the designer picks).
    pub cloth: f64,
    /// Suspension lines (one per gore).
    pub lines: f64,
    /// Suspension line length over D₀.
    pub line_ratio: f64,
    /// Riser length (m).
    pub riser: f64,
    /// Lines and riser: a cord's material (its strength on its solid area).
    pub cord: &'a Material,
    /// Packed density (kg/m³).
    pub pack_density: f64,
    /// The deployment bag's cloth (kg/m²).
    pub bag_cloth: f64,
}

/// One parachute (part-laws 3.8): the canopy's cloth over S₀; n suspension
/// lines, each running from the riser over the canopy to the vent (L_s +
/// D₀/2), sized to carry its share of sf·F at the confluence angle (tan θ =
/// [`INFLATED_RATIO`]·D₀/(2·L_s)); a riser carrying sf·F; a deployment bag
/// round the packed canopy and lines.
pub fn parachute(c: &ChuteDesign) -> Canopy {
    let s0 = PI * c.d0 * c.d0 / 4.0;
    let load = c.cx * c.q * c.cd * s0 * c.reef;
    let ls = c.line_ratio * c.d0;
    let half = INFLATED_RATIO * c.d0 / 2.0;
    let cos = ls / math::sqrt_pos(ls * ls + half * half);
    let sigma = ultimate(c.cord);
    let line_area = c.sf * load / (c.lines * cos * sigma);
    let lines = c.lines * line_area * c.cord.density * (ls + c.d0 / 2.0);
    let riser = c.sf * load / sigma * c.cord.density * c.riser;
    let cloth = s0 * c.cloth;
    let side = math::cbrt((cloth + lines + riser) / c.pack_density);
    let bag = 6.0 * side * side * c.bag_cloth;
    Canopy { cloth, lines, riser, bag, load, side }
}

/// Body-mounted solar cells (part-laws 3.9): their area times the cells'
/// areal mass (cell, coverglass and interconnects from the cell's
/// datasheet); the substrate is the host part's wall.
pub fn body_cells(area: f64, areal_mass: f64) -> f64 {
    area * areal_mass
}

/// A CO₂ sorbent bed for `crew` people over `days` (part-laws 3.10): the
/// sorbent at `rate` kg CO₂ per person per day over its `capacity` (kg CO₂
/// per kg) times its `utilisation`, in a cubic canister of the bed's volume
/// at `bulk_density` with a wall `t` of `case`. The sorbent (kg), the
/// canister (kg) and its side (m).
#[allow(clippy::too_many_arguments)]
pub fn sorbent_bed(
    crew: f64,
    days: f64,
    rate: f64,
    capacity: f64,
    utilisation: f64,
    bulk_density: f64,
    t: f64,
    case: &Material,
) -> (f64, f64, f64) {
    let sorbent = crew * days * rate / (capacity * utilisation);
    let side = math::cbrt(sorbent / bulk_density);
    (sorbent, 6.0 * side * side * t * case.density, side)
}

/// The usable crush of a honeycomb core over its length (E: a core
/// densifies at about 70-75 % strain).
pub const CRUSH_USABLE: f64 = 0.7;

/// One landing leg's design (part-laws 2.7): the designer's load case.
#[derive(Clone, Copy, Debug)]
pub struct LegDesign<'a> {
    /// The landed mass the legs share (kg) and their count.
    pub mass: f64,
    pub legs: f64,
    /// Design vertical touchdown speed (m/s).
    pub speed: f64,
    /// The strut's length (m) and its outer diameter (m).
    pub length: f64,
    pub diameter: f64,
    /// The crush stroke along the strut (m), the core's crush strength (Pa).
    pub stroke: f64,
    pub crush_strength: f64,
    pub foot_diameter: f64,
    pub sf: f64,
    pub gauge: f64,
    pub strut: &'a Material,
    pub core: &'a Material,
}

/// A landing leg's pieces (kg) and what it gives the contact model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leg {
    pub strut: f64,
    pub strut_wall: f64,
    pub core: f64,
    pub foot: f64,
    pub hinge: f64,
    /// The crush plateau force along the strut (N) and the strut's axial
    /// stiffness (N/m).
    pub crush: f64,
    pub stiffness: f64,
    pub energy: f64,
}

/// A landing leg (part-laws 2.7): each leg absorbs its share of the
/// touchdown's kinetic energy, ½·(m/n)·v², in its crush core over the
/// stroke s along the strut (the work along the strut: a leg's splay and its
/// secondary struts are the geometry's, not the law's), so the plateau force
/// is F = E/s; the core's area F/σc, its length s/[`CRUSH_USABLE`];
/// the strut a tube of the given diameter whose wall carries sf·F against
/// Euler buckling between pins and its compressive strength, never below
/// gauge; the foot a disc clamped at its rim under sf·F spread over it; the
/// hinge fitting ([`hinge_fitting`]) at sf·F.
pub fn landing_leg(d: &LegDesign) -> Leg {
    let energy = 0.5 * d.mass / d.legs * d.speed * d.speed;
    let crush = energy / d.stroke;
    let f = d.sf * crush;
    let r = d.diameter / 2.0;
    let sigma = ultimate(d.strut);
    // I = π·r³·t for a thin tube: Euler π²EI/L² ≥ f.
    let euler = f * d.length * d.length / (PI * PI * PI * d.strut.modulus * r * r * r);
    let strength = f / (TAU * r * sigma);
    let t = euler.max(strength).max(d.gauge);
    let strut = TAU * r * t * d.length * d.strut.density;
    let core = crush / d.crush_strength * d.stroke / CRUSH_USABLE * d.core.density;
    let a = d.foot_diameter / 2.0;
    let pad = clamped_plate(f / (PI * a * a), a, 1.0, sigma).max(d.gauge);
    let foot = PI * a * a * pad * d.strut.density;
    let hinge = hinge_fitting(crush, d.sf, d.strut).0;
    let stiffness = d.strut.modulus * TAU * r * t / d.length;
    Leg { strut, strut_wall: t, core, foot, hinge, crush, stiffness, energy }
}

// ---------------------------------------------------------------------------
// Stiffening (part-laws 2.6): stringers, ring frames, weld lands.

/// The smeared thickness (m) of an optimum stringer-stiffened panel that
/// carries a compressive line load `n` (N/m) between ring frames `l` apart
/// (m): Farrar's σ = F·√(N·E/L), so t̄ = N/σ = √(N·L/E)/F, with F the
/// stiffening's efficiency (0.81 for Z stringers; Farrar, J. Royal Aeron.
/// Soc. 1949; Bruhn, *Analysis and Design of Flight Vehicle Structures*,
/// C7; E). Zero when nothing presses.
pub fn stiffened_thickness(n: f64, l: f64, e: f64, efficiency: f64) -> f64 {
    if n <= 0.0 {
        0.0
    } else {
        math::sqrt_pos(n * l / e) / efficiency
    }
}

/// Shanley's frame-stiffness coefficient: a ring frame keeps a stiffened
/// shell from general instability when EI ≥ C_f·M·D²/L (Shanley, J. Aeron.
/// Sci. 16, 1949; Bruhn C8; E).
pub const SHANLEY: f64 = 1.0 / 16000.0;

/// A ring frame's cross-section area (m²) for a shell of diameter `d` in
/// bending `m` (N·m) with frames `l` apart: Shanley's EI over a Z or hat
/// section of depth `h`, whose I is A·h²/6 (flanges of h/3 each side, E),
/// never below that section at the minimum gauge (h + 2h/3 of sheet).
pub fn ring_area(m: f64, d: f64, l: f64, e: f64, h: f64, gauge: f64) -> f64 {
    let ei = SHANLEY * m.max(0.0) * d * d / l;
    (6.0 * ei / (e * h * h)).max(gauge * h * (5.0 / 3.0))
}

/// The extra mass (kg) of a weld's land: beside a weld of `length` (m), a
/// band `width` wide (both sides together) thickened from `t` to what the
/// weld needs, t_req/η (η the weld's strength over the parent metal's);
/// nothing when the wall is already that thick.
pub fn land_mass(length: f64, width: f64, t: f64, t_req: f64, efficiency: f64, density: f64) -> f64 {
    let land = t_req / efficiency;
    if land <= t {
        0.0
    } else {
        length * width * (land - t) * density
    }
}

/// The knockdown on a thin cylinder's buckling under lateral pressure (E:
/// NASA SP-8007's 0.56 for external pressure).
pub const LATERAL_KNOCKDOWN: f64 = 0.56;

/// A sandwich cylinder of radius `r` under an external pressure `p` (Pa)
/// at `sf` (a fairing at max-q): each face carries half the hoop
/// compression, sf·p·r/(2·t_f) ≤ σu, so t_f = sf·p·r/(2σu); the wall must
/// not buckle, p_cr = 3·D/r³ (a long ring's, Timoshenko and Gere, *Theory
/// of Elastic Stability*, 7.2) with the sandwich's D = E_f·t_f·h²/(2(1 − ν²)),
/// h the faces' centroid spacing (core plus one face), knocked down by
/// [`LATERAL_KNOCKDOWN`]. The faces (m) and core (m), never below the given.
pub fn sandwich_under_pressure(p: f64, r: f64, sf: f64, face: &Material, t_face: f64, t_core: f64) -> (f64, f64) {
    let tf = t_face.max(sf * p * r / (2.0 * ultimate(face)));
    let h = math::sqrt_pos(2.0 * (1.0 - 0.09) * sf * p * r * r * r / (3.0 * LATERAL_KNOCKDOWN * face.modulus * tf));
    (tf, t_core.max(h - tf))
}

// ---------------------------------------------------------------------------
// Correlations (answer 6): a data set of real units and its fit.

/// One unit in a data set: its name, its class (if the set has classes),
/// its x (if the law has one), its y, the source and whether the values
/// are still to be checked against that source (given from memory, as
/// `data/materials.ron`'s `verify`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    pub name: String,
    #[serde(default)]
    pub class: Option<String>,
    #[serde(default)]
    pub x: Option<f64>,
    pub y: f64,
    pub source: String,
    #[serde(default)]
    pub verify: bool,
}

/// A committed data set of real units (`data/craft_model/correlations/`),
/// one file each, its id the file's stem.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DataSet {
    pub id: String,
    /// What it holds, in words.
    pub what: String,
    pub y: String,
    pub y_unit: String,
    /// The x of a power law y = a·xᵇ; `None`: y is a constant per class.
    #[serde(default)]
    pub x: Option<String>,
    #[serde(default)]
    pub x_unit: String,
    pub rows: Vec<Row>,
}

/// A fitted law: y = a·xᵇ (b = 0 for a constant), fitted by least squares
/// on ln y (and ln x), with its data's extent and its scatter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub a: f64,
    pub b: f64,
    pub n: usize,
    /// The root mean square of the ln residuals (0.1 ≈ ±10 %).
    pub scatter: f64,
    pub x_min: f64,
    pub x_max: f64,
}

/// The fewest units a fit takes (never one vehicle, answer 6).
pub const MIN_ROWS: usize = 3;

impl Fit {
    /// Fits y = a·xᵇ to `(x, y)` pairs (all x given), or y = a to the `y`
    /// alone (no x): least squares on the logarithms.
    pub fn of(rows: &[(Option<f64>, f64)]) -> Result<Fit, String> {
        let n = rows.len();
        if n < MIN_ROWS {
            return Err(format!("{n} units: a fit takes at least {MIN_ROWS}"));
        }
        if rows.iter().any(|&(x, y)| !(y > 0.0 && y.is_finite()) || x.is_some_and(|x| !(x > 0.0 && x.is_finite()))) {
            return Err("every x and y must be positive and finite".into());
        }
        let with_x = rows.iter().filter(|r| r.0.is_some()).count();
        if with_x != 0 && with_x != n {
            return Err("either every unit has an x or none does".into());
        }
        let ly: Vec<f64> = rows.iter().map(|r| math::ln(r.1)).collect();
        let lx: Vec<f64> = rows.iter().map(|r| r.0.map_or(0.0, math::ln)).collect();
        let nf = n as f64;
        let (mx, my) = (lx.iter().sum::<f64>() / nf, ly.iter().sum::<f64>() / nf);
        let sxx: f64 = lx.iter().map(|x| (x - mx) * (x - mx)).sum();
        let sxy: f64 = lx.iter().zip(&ly).map(|(x, y)| (x - mx) * (y - my)).sum();
        let b = if with_x == 0 {
            0.0
        } else if sxx > 0.0 {
            sxy / sxx
        } else {
            return Err("every unit has the same x: no slope to fit".into());
        };
        let ln_a = my - b * mx;
        let ss: f64 = lx.iter().zip(&ly).map(|(x, y)| (y - ln_a - b * x) * (y - ln_a - b * x)).sum();
        let xs = rows.iter().filter_map(|r| r.0);
        Ok(Fit {
            a: math::exp(ln_a),
            b,
            n,
            scatter: math::sqrt_pos(ss / nf),
            x_min: xs.clone().fold(f64::INFINITY, f64::min),
            x_max: xs.fold(f64::NEG_INFINITY, f64::max),
        })
    }

    /// y at `x` (ignored for a constant).
    pub fn at(&self, x: f64) -> f64 {
        if self.b == 0.0 {
            self.a
        } else {
            self.a * math::pow(x, self.b)
        }
    }
}

impl DataSet {
    /// Checks the set and fits it: one fit over all its units (key `None`)
    /// and one per class with enough units.
    pub fn fits(&self) -> Result<BTreeMap<Option<String>, Fit>, String> {
        if self.rows.iter().any(|r| r.x.is_some() != self.x.is_some()) {
            return Err(format!("rows: every unit needs an x {:?} or none", self.x));
        }
        let mut out = BTreeMap::new();
        let mut classes: BTreeMap<Option<String>, Vec<(Option<f64>, f64)>> = BTreeMap::new();
        for r in &self.rows {
            classes.entry(None).or_default().push((r.x, r.y));
            if r.class.is_some() {
                classes.entry(r.class.clone()).or_default().push((r.x, r.y));
            }
        }
        for (class, rows) in classes {
            match Fit::of(&rows) {
                Ok(f) => {
                    out.insert(class, f);
                }
                Err(e) if class.is_none() => return Err(format!("rows: {e}")),
                Err(_) => {}
            }
        }
        Ok(out)
    }
}

/// The fitted data sets a build reads, by set id and class.
pub type Fits = BTreeMap<String, BTreeMap<Option<String>, Fit>>;

// ---------------------------------------------------------------------------
// A component type's mass rule.

/// The physics laws a component type can name (code, ruling 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Law {
    /// A spherical pressure vessel: metal, or a composite overwrap carrying
    /// all the pressure over a metal liner.
    Vessel,
    /// A rigid tube: its wall against pressure, never below gauge.
    Tube,
    /// A battery of cylindrical cells in a cubic case.
    Battery,
    /// A helical-spring pusher by the energy it stores.
    Spring,
    /// A turbopump's shaft power from its pumps' design flows, pressure
    /// rises and efficiency (no mass: a fit over shaft power gives it).
    PumpPower,
    /// A gas generator: a thrust chamber with no nozzle, its wall uncooled
    /// at its design temperature, and its injector (part-laws 4.4).
    GasGenerator,
    /// A wire harness: copper and insulation by length (part-laws 3.6).
    Harness,
    /// A hydraulic actuator: barrel, caps, piston and rod (part-laws 4.7).
    HydraulicActuator,
    /// An electromechanical actuator: ball screw, nut, housing and motor
    /// (part-laws 4.7).
    ElectromechanicalActuator,
    /// A gimbal block: a cross, pins in double shear, lugs in bearing
    /// (part-laws 4.8).
    GimbalBlock,
    /// A parachute, or a cluster of them: cloth, lines, riser and bag by
    /// its opening load (part-laws 3.8).
    Parachute,
    /// Body-mounted solar cells: area times the cells' areal mass
    /// (part-laws 3.9).
    BodyCells,
    /// A CO₂ sorbent bed for a crew over a mission, in its canister
    /// (part-laws 3.10).
    SorbentBed,
    /// A toroidal manifold: its wall against pressure at the inner equator
    /// (part-laws 4.12).
    Torus,
}

impl Law {
    /// The parameters it reads.
    pub fn needs(self) -> &'static [&'static str] {
        match self {
            Law::Vessel => &[
                "volume",
                "pressure",
                "safety_factor",
                "construction",
                "shell",
                "liner",
                "liner_thickness",
                "min_gauge",
            ],
            Law::Tube => &["diameter", "length", "pressure", "safety_factor", "material", "min_gauge"],
            Law::Battery => &[
                "series",
                "parallel",
                "cell_capacity",
                "cell_voltage",
                "cell_specific_energy",
                "cell_energy_density",
                "case_wall",
                "case_material",
            ],
            Law::Spring => &["energy", "material"],
            Law::PumpPower => &[
                "oxidizer",
                "fuel",
                "ox_flow",
                "fuel_flow",
                "ox_rise",
                "fuel_rise",
                "ox_inlet_k",
                "fuel_inlet_k",
                "pump_efficiency",
            ],
            Law::GasGenerator => &[
                "chamber_pressure",
                "throat_radius",
                "contraction_ratio",
                "characteristic_length",
                "convergent_angle",
                "wall_material",
                "wall_k",
                "injector_material",
                "injector_drop",
                "safety_factor",
                "min_gauge",
            ],
            Law::Harness => {
                &["pairs", "length", "conductor_area", "insulation_thickness", "resistivity", "conductor", "insulation"]
            }
            Law::HydraulicActuator => {
                &["force", "stroke", "speed", "supply_pressure", "material", "safety_factor", "min_gauge"]
            }
            Law::ElectromechanicalActuator => &["force", "stroke", "speed", "material", "safety_factor", "min_gauge"],
            Law::GimbalBlock => &["load", "material", "safety_factor"],
            Law::Parachute => &[
                "count",
                "diameter",
                "cd",
                "deploy_max_q",
                "opening_factor",
                "reef_fraction",
                "safety_factor",
                "cloth_areal_mass",
                "lines",
                "line_ratio",
                "riser_length",
                "cord",
                "pack_density",
                "bag_areal_mass",
            ],
            Law::BodyCells => &["area", "cell_areal_mass"],
            Law::Torus => &["ring_diameter", "diameter", "pressure", "safety_factor", "material", "min_gauge"],
            Law::SorbentBed => &[
                "crew",
                "days",
                "co2_rate",
                "sorbent_capacity",
                "utilisation",
                "bulk_density",
                "case_wall",
                "case_material",
            ],
        }
    }

    /// The values it derives, which an envelope may bind.
    pub fn outputs(self) -> &'static [&'static str] {
        match self {
            Law::Vessel => &["radius", "wall"],
            Law::Tube => &["wall"],
            Law::Battery => &["side", "energy"],
            Law::Spring => &[],
            Law::PumpPower => &["shaft_power", "ox_power", "fuel_power"],
            Law::GasGenerator => &["radius", "length", "wall"],
            Law::Harness => &["resistance"],
            Law::HydraulicActuator => &["bore", "length", "flow"],
            Law::ElectromechanicalActuator => &["motor_power"],
            Law::GimbalBlock => &["pin"],
            Law::Parachute => &["cd_area", "max_load", "design_load", "side"],
            Law::BodyCells => &[],
            Law::Torus => &["wall"],
            Law::SorbentBed => &["sorbent", "side"],
        }
    }

    /// The law's name and where it is written down.
    pub fn name(self) -> &'static str {
        match self {
            Law::Vessel => "pressure vessel (part-laws 3.1)",
            Law::Tube => "tube wall (part-laws 3.2)",
            Law::Battery => "battery cells and case (part-laws 3.3)",
            Law::Spring => "spring energy (part-laws 3.4)",
            Law::PumpPower => "pump power (part-laws 4.5)",
            Law::GasGenerator => "gas generator chamber and injector (part-laws 4.4)",
            Law::Harness => "harness conductors and insulation (part-laws 3.6)",
            Law::HydraulicActuator => "hydraulic actuator barrel, caps and rod (part-laws 4.7)",
            Law::ElectromechanicalActuator => "electromechanical actuator screw, nut and motor (part-laws 4.7)",
            Law::GimbalBlock => "gimbal cross, pins and lugs (part-laws 4.8)",
            Law::Parachute => "parachute cloth, lines, riser and bag by opening load (part-laws 3.8)",
            Law::BodyCells => "solar cells by area (part-laws 3.9)",
            Law::Torus => "toroidal manifold wall (part-laws 4.12)",
            Law::SorbentBed => "CO2 sorbent by crew-days, and its canister (part-laws 3.10)",
        }
    }

    /// The mass (kg) and the derived values of a component with `v`.
    pub fn eval(self, v: &Params, materials: &Materials) -> Result<(f64, Params), String> {
        let n = |k: &str| num(v, k);
        let mat =
            |k: &str| v.get(k).and_then(Value::text).ok_or(format!("needs a material {k}")).map(|id| materials.get(id));
        let mut out = Params::new();
        let mass = match self {
            Law::Vessel => {
                let (p, sf, gauge) = (n("pressure")?, n("safety_factor")?, n("min_gauge")?);
                let r = sphere_radius(n("volume")?);
                let shell = mat("shell")??;
                let area = 4.0 * PI * r * r;
                let construction = v.get("construction").and_then(Value::text).unwrap_or("");
                let (wall_t, liner_mass) = match construction {
                    "metal" => (wall(sphere_thickness(p, r, sf, ultimate(shell)), 0.0, gauge).t, 0.0),
                    "overwrapped" => {
                        let liner = mat("liner")??;
                        let t = wall(sphere_thickness(p, r, sf, ultimate(shell)), 0.0, gauge).t;
                        (t, area * n("liner_thickness")? * liner.density)
                    }
                    // A filament-wound overwrap by netting analysis: fibres
                    // in every direction of the sphere's surface carry its
                    // biaxial membrane stress at half their strength along
                    // the fibre, t = SF·p·r/σ₁ (part-laws 3.1).
                    "wound" => {
                        let liner = mat("liner")??;
                        let t = wall(netting_thickness(p, r, sf, ultimate(shell)), 0.0, gauge).t;
                        (t, area * n("liner_thickness")? * liner.density)
                    }
                    other => return Err(format!("construction: {other:?} is not metal, overwrapped or wound")),
                };
                out.insert("radius".into(), Value::Num(r + wall_t));
                out.insert("wall".into(), Value::Num(wall_t));
                area * wall_t * shell.density + liner_mass
            }
            Law::Torus => {
                let (big_r, a) = (n("ring_diameter")? / 2.0, n("diameter")? / 2.0);
                if a >= big_r {
                    return Err(format!("a manifold of tube radius {a} m round a ring of {big_r} m is not a torus"));
                }
                let (w, mass) =
                    torus(n("pressure")?, big_r, a, n("safety_factor")?, mat("material")??, n("min_gauge")?);
                out.insert("wall".into(), Value::Num(w.t));
                mass
            }
            Law::Tube => {
                let (w, mass) = tube(
                    n("diameter")?,
                    n("length")?,
                    n("pressure")?,
                    n("safety_factor")?,
                    mat("material")??,
                    n("min_gauge")?,
                );
                out.insert("wall".into(), Value::Num(w.t));
                mass
            }
            Law::Battery => {
                let cells = n("series")? * n("parallel")?;
                let wh = n("cell_capacity")? * n("cell_voltage")?;
                let (c, case, side) = battery(
                    cells,
                    wh,
                    n("cell_specific_energy")?,
                    n("cell_energy_density")?,
                    n("case_wall")?,
                    mat("case_material")??,
                );
                out.insert("side".into(), Value::Num(side));
                out.insert("energy".into(), Value::Num(cells * wh));
                c + case
            }
            Law::Spring => spring_mass(n("energy")?, mat("material")??),
            Law::PumpPower => {
                let liquid = |k: &str| {
                    let id = v.get(k).and_then(Value::text).ok_or(format!("needs a fluid {k}"))?;
                    crate::fluids::fluids().liquid(id)
                };
                let eta = n("pump_efficiency")?;
                let ox = pump_power(n("ox_flow")?, n("ox_rise")?, liquid("oxidizer")?.density(n("ox_inlet_k")?), eta);
                let fu = pump_power(n("fuel_flow")?, n("fuel_rise")?, liquid("fuel")?.density(n("fuel_inlet_k")?), eta);
                out.insert("ox_power".into(), Value::Num(ox));
                out.insert("fuel_power".into(), Value::Num(fu));
                out.insert("shaft_power".into(), Value::Num(ox + fu));
                0.0
            }
            Law::GasGenerator => {
                use super::chamber::{injector, Contour, Design, Layers};
                let c = Contour::of(&Design {
                    throat_radius: n("throat_radius")?,
                    contraction_ratio: n("contraction_ratio")?,
                    l_star: n("characteristic_length")?,
                    convergent_angle: n("convergent_angle")?.to_radians(),
                    area_ratio: 0.0,
                    bell_fraction: 0.0,
                    bell_entry: 0.0,
                    bell_exit: 0.0,
                })?;
                let (pc, sf, gauge) = (n("chamber_pressure")?, n("safety_factor")?, n("min_gauge")?);
                let layers = Layers {
                    hot: None,
                    channel_height: 0.0,
                    land_fraction: 0.0,
                    structure: mat("wall_material")??,
                    structure_k: n("wall_k")?,
                    sf,
                    min_gauge: gauge,
                };
                let (walls, w) = layers.mass(&c.bands(0.0, f64::INFINITY), |_| pc);
                let (_, _, inj) =
                    injector(c.chamber_radius, pc * (1.0 + n("injector_drop")?), sf, mat("injector_material")??, gauge);
                out.insert("radius".into(), Value::Num(c.chamber_radius + w.t));
                out.insert("length".into(), Value::Num(c.throat_x()));
                out.insert("wall".into(), Value::Num(w.t));
                walls + inj
            }
            Law::Harness | Law::HydraulicActuator | Law::ElectromechanicalActuator | Law::GimbalBlock => {
                self.mechanism(v, materials, &mut out)?
            }
            Law::Parachute | Law::BodyCells | Law::SorbentBed => self.recovery(v, materials, &mut out)?,
        };
        Ok((mass, out))
    }

    /// The harness, actuator and gimbal laws (part-laws 3.6, 4.7, 4.8): the
    /// mass, with what each derives put in `out`.
    fn mechanism(self, v: &Params, materials: &Materials, out: &mut Params) -> Result<f64, String> {
        let n = |k: &str| num(v, k);
        let mat =
            |k: &str| v.get(k).and_then(Value::text).ok_or(format!("needs a material {k}")).map(|id| materials.get(id));
        Ok(match self {
            Law::Harness => {
                let (mass, ohm) = harness(
                    n("pairs")?,
                    n("length")?,
                    n("conductor_area")?,
                    n("insulation_thickness")?,
                    n("resistivity")?,
                    mat("conductor")??,
                    mat("insulation")??,
                );
                out.insert("resistance".into(), Value::Num(ohm));
                mass
            }
            Law::HydraulicActuator => {
                let (mass, bore, length) = hydraulic_actuator(
                    n("force")?,
                    n("stroke")?,
                    n("supply_pressure")?,
                    n("safety_factor")?,
                    mat("material")??,
                    n("min_gauge")?,
                );
                out.insert("bore".into(), Value::Num(bore));
                out.insert("length".into(), Value::Num(length));
                // The servovalve's flow at the rated no-load speed (m³/s).
                out.insert("flow".into(), Value::Num(PI * bore * bore * n("speed")?));
                mass
            }
            Law::ElectromechanicalActuator => {
                let (mass, power) = electromechanical_actuator(
                    n("force")?,
                    n("stroke")?,
                    n("speed")?,
                    n("safety_factor")?,
                    mat("material")??,
                    n("min_gauge")?,
                );
                out.insert("motor_power".into(), Value::Num(power));
                mass
            }
            Law::GimbalBlock => {
                let (mass, pin) = gimbal_block(n("load")?, n("safety_factor")?, mat("material")??);
                out.insert("pin".into(), Value::Num(pin));
                mass
            }
            _ => return Err(format!("{} is not a mechanism law", self.name())),
        })
    }

    /// The parachute, solar-cell and life-support laws (part-laws 3.8-3.10).
    fn recovery(self, v: &Params, materials: &Materials, out: &mut Params) -> Result<f64, String> {
        let n = |k: &str| num(v, k);
        let mat =
            |k: &str| v.get(k).and_then(Value::text).ok_or(format!("needs a material {k}")).map(|id| materials.get(id));
        Ok(match self {
            Law::Parachute => {
                let count = n("count")?;
                let c = parachute(&ChuteDesign {
                    d0: n("diameter")?,
                    cd: n("cd")?,
                    q: n("deploy_max_q")?,
                    cx: n("opening_factor")?,
                    reef: n("reef_fraction")?,
                    sf: n("safety_factor")?,
                    cloth: n("cloth_areal_mass")?,
                    lines: n("lines")?,
                    line_ratio: n("line_ratio")?,
                    riser: n("riser_length")?,
                    cord: mat("cord")??,
                    pack_density: n("pack_density")?,
                    bag_cloth: n("bag_areal_mass")?,
                });
                let d0 = n("diameter")?;
                out.insert("cd_area".into(), Value::Num(count * n("cd")? * PI * d0 * d0 / 4.0));
                out.insert("design_load".into(), Value::Num(count * c.load));
                out.insert("max_load".into(), Value::Num(count * n("safety_factor")? * c.load));
                out.insert("side".into(), Value::Num(c.side * math::cbrt(count)));
                count * c.mass()
            }
            Law::BodyCells => body_cells(n("area")?, n("cell_areal_mass")?),
            Law::SorbentBed => {
                let (sorbent, case, side) = sorbent_bed(
                    n("crew")?,
                    n("days")?,
                    n("co2_rate")?,
                    n("sorbent_capacity")?,
                    n("utilisation")?,
                    n("bulk_density")?,
                    n("case_wall")?,
                    mat("case_material")??,
                );
                out.insert("sorbent".into(), Value::Num(sorbent));
                out.insert("side".into(), Value::Num(side));
                sorbent + case
            }
            _ => return Err(format!("{} is not a recovery or crew law", self.name())),
        })
    }
}

fn num(v: &Params, name: &str) -> Result<f64, String> {
    match v.get(name) {
        Some(Value::Num(x)) if x.is_finite() && *x >= 0.0 => Ok(*x),
        Some(Value::Num(x)) => Err(format!("{name} must be ≥ 0, got {x}")),
        _ => Err(format!("needs a number {name}")),
    }
}

/// How a component type's dry mass is found.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Mass {
    /// A literal (test data only).
    Lit(f64),
    /// A parameter the design labels (CORE's first fixture; answer 41 moves
    /// every catalogue type to a law or a fit).
    Param(String),
    /// A physics law in code.
    Law(Law),
    /// A correlation fitted over the data set `set` (E): at the parameter
    /// `x` (if the set has one), within the class the parameter `class`
    /// names (if given), times the count the parameter `count` gives (if
    /// given: channels, units). With a `law`, the law derives x first (a
    /// turbopump's shaft power from its flows and pressure rises); the law
    /// adds no mass of its own.
    Fit {
        set: String,
        #[serde(default)]
        x: Option<String>,
        #[serde(default)]
        class: Option<String>,
        #[serde(default)]
        count: Option<String>,
        #[serde(default)]
        law: Option<Law>,
    },
}

impl Mass {
    /// The parameters it reads.
    pub fn reads(&self) -> Vec<&str> {
        match self {
            Mass::Lit(_) => vec![],
            Mass::Param(p) => vec![p.as_str()],
            Mass::Law(l) => l.needs().to_vec(),
            Mass::Fit { x, class, count, law, .. } => {
                let derived = law.map_or(&[][..], Law::outputs);
                let x = x.as_ref().filter(|x| !derived.contains(&x.as_str()));
                let own = [x, class.as_ref(), count.as_ref()].into_iter().flatten().map(String::as_str);
                law.map_or(&[][..], Law::needs).iter().copied().chain(own).collect()
            }
        }
    }

    /// The values it derives.
    pub fn outputs(&self) -> &'static [&'static str] {
        match self {
            Mass::Law(l) | Mass::Fit { law: Some(l), .. } => l.outputs(),
            _ => &[],
        }
    }

    /// The mass (kg), the derived values and the law's name, for `v`.
    pub fn eval(&self, v: &Params, materials: &Materials, fits: &Fits) -> Result<(f64, Params, String), String> {
        match self {
            Mass::Lit(x) => Ok((*x, Params::new(), "given (test data)".into())),
            Mass::Param(p) => Ok((Bind::Param(p.clone()).num(v)?, Params::new(), format!("parameter {p} (labelled)"))),
            Mass::Law(l) => l.eval(v, materials).map(|(m, d)| (m, d, l.name().to_string())),
            Mass::Fit { set, x, class, count, law } => {
                let fits = fits.get(set).ok_or_else(|| format!("no data set {set:?}"))?;
                let class = match class {
                    Some(c) => Some(v.get(c).and_then(Value::text).ok_or(format!("needs a word {c}"))?.to_string()),
                    None => None,
                };
                let fit =
                    fits.get(&class).ok_or_else(|| format!("data set {set:?} has too few units of class {class:?}"))?;
                let derived = match law {
                    Some(l) => l.eval(v, materials)?.1,
                    None => Params::new(),
                };
                let at = match x {
                    Some(x) => match derived.get(x) {
                        Some(d) => d.num().ok_or(format!("{x} is not a number"))?,
                        None => num(v, x)?,
                    },
                    None => 1.0,
                };
                let times = match count {
                    Some(c) => num(v, c)?,
                    None => 1.0,
                };
                let what = match &class {
                    Some(c) => format!("fit over {set} ({c}, {} units, E)", fit.n),
                    None => format!("fit over {set} ({} units, E)", fit.n),
                };
                // Say the law only when it derives the x (a turbopump's
                // shaft power); a law that derives other values (an
                // actuator's motor power) adds nothing to the fit's words.
                let what = match (law, x) {
                    (Some(l), Some(x)) if l.outputs().contains(&x.as_str()) => {
                        format!("{what}, its {x} by the {}", l.name())
                    }
                    _ => what,
                };
                // Outside the data's x range the law is extrapolated: said.
                let what = if fit.b != 0.0 && (at < fit.x_min || at > fit.x_max) {
                    format!("{what}; extrapolated: {at:.4e} outside its data's {:.4e} to {:.4e}", fit.x_min, fit.x_max)
                } else {
                    what
                };
                Ok((fit.at(at) * times, derived, what))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::materials::materials;

    fn close(a: f64, b: f64, rel: f64) -> bool {
        (a - b).abs() <= rel * b.abs().max(1e-300)
    }

    /// Hoop and dome walls against the textbook forms (by hand: a 1.6 m
    /// tank at 3 bar, safety factor 1.4, σu 434 MPa).
    #[test]
    fn pressure_walls() {
        let (p, r, sf, s) = (3.0e5, 0.8, 1.4, 434.0e6);
        let cases = [
            (hoop_thickness(p, r, sf, s), 1.4 * 3.0e5 * 0.8 / 434.0e6),
            (dome_thickness(p, r, 1.0, sf, s), 1.4 * 3.0e5 * 0.8 / (2.0 * 434.0e6)),
            // √2/2: the crown's p·r/(√2·t); the equator's hoop is zero.
            (dome_thickness(p, r, 0.5_f64.sqrt(), sf, s), 1.4 * 3.0e5 * 0.8 / (2.0_f64.sqrt() * 434.0e6)),
            // k = 0.5: the equator's compressive hoop (2 − 1)·p·r/t governs
            // over the crown's p·r/t (equal here).
            (dome_thickness(p, r, 0.5, sf, s), 1.4 * 3.0e5 * 0.8 / 434.0e6),
            // k = 0.4: equator (1/0.32 − 1 = 2.125) over the crown (1.25).
            (dome_thickness(p, r, 0.4, sf, s), 2.125 * 1.4 * 3.0e5 * 0.8 / 434.0e6),
            (sphere_thickness(p, r, sf, s), 1.4 * 3.0e5 * 0.8 / (2.0 * 434.0e6)),
        ];
        for (i, (got, want)) in cases.into_iter().enumerate() {
            assert!(close(got, want, 1e-12), "case {i}: {got} vs {want}");
        }
    }

    /// Buckling: unpressurised it is the closed form
    /// t = √(sf·P/(2π·γ·0.605·E)); pressure relieves and stiffens; a cone
    /// needs 1/cos α more; enough pressure needs no wall at all.
    #[test]
    fn buckling_walls() {
        let (load, r, e, sf) = (4.0e5, 0.8, 73.1e9, 1.4);
        let gamma = crate::catalog::KNOCKDOWN;
        let closed = (sf * load / (TAU * gamma * 0.605 * e)).sqrt();
        let t0 = buckling_thickness(load, r, e, sf, 0.0);
        assert!(close(t0, closed, 1e-9), "{t0} vs {closed}");
        let t1 = buckling_thickness(load, r, e, sf, 1.0e5);
        assert!(t1 < t0, "pressure helps: {t1} vs {t0}");
        // The sized wall carries exactly what it must at its pressure.
        let n0 = gamma * 0.605 * e * t1 * t1 / r;
        let need = sf * load / (TAU * r) - 1.0e5 * r / 2.0;
        let carries = crate::systems::structure::pressurised_buckling(n0, r, 1.0e5);
        assert!(close(carries, need, 1e-9), "{carries} vs {need}");
        // p·π·r² ≥ sf·load: the pressure carries it all.
        assert_eq!(buckling_thickness(load, r, e, sf, sf * load / (PI * r * r)), 0.0);
        let alpha = 15.0_f64.to_radians();
        let cone = cone_buckling_thickness(load, r, alpha, e, sf);
        assert!(close(cone, closed / math::cos(alpha), 1e-9), "{cone}");
    }

    /// The thickest wall governs, and says why.
    #[test]
    fn walls_say_what_governs() {
        let cases = [
            ((0.002, 0.001, 0.0008), Governs::Pressure, 0.002),
            ((0.001, 0.002, 0.0008), Governs::Buckling, 0.002),
            ((0.0005, 0.0006, 0.0008), Governs::MinGauge, 0.0008),
            ((0.0008, 0.0, 0.0008), Governs::MinGauge, 0.0008),
        ];
        for ((p, b, g), governs, t) in cases {
            assert_eq!(wall(p, b, g), Wall { t, governs }, "{p} {b} {g}");
        }
    }

    /// A metal sphere's mass is (3/2)·sf·p·V·ρ/σu (thin wall, by hand); an
    /// overwrapped one adds its liner; the tube's is π(d + t)·t·L·ρ.
    #[test]
    fn vessels_and_tubes() {
        let ti = materials().get("ti-6al-4v").unwrap();
        let v = 0.05;
        let mut values: Params = [
            ("volume", Value::Num(v)),
            ("pressure", Value::Num(3.0e7)),
            ("safety_factor", Value::Num(1.5)),
            ("construction", Value::Text("metal".into())),
            ("shell", Value::Text("ti-6al-4v".into())),
            ("liner", Value::Text("al-6061".into())),
            ("liner_thickness", Value::Num(0.001)),
            ("min_gauge", Value::Num(0.0005)),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
        let (m, d) = Law::Vessel.eval(&values, materials()).unwrap();
        let want = 1.5 * 1.5 * 3.0e7 * v * ti.density / ultimate(ti);
        assert!(close(m, want, 1e-12), "{m} vs {want}");
        assert!(d["wall"].num().unwrap() > 0.0005, "pressure governs");

        values.insert("construction".into(), Value::Text("overwrapped".into()));
        values.insert("shell".into(), Value::Text("cfrp".into()));
        let (m2, _) = Law::Vessel.eval(&values, materials()).unwrap();
        let cfrp = materials().get("cfrp").unwrap();
        let al = materials().get("al-6061").unwrap();
        let r = sphere_radius(v);
        let want2 = 1.5 * 1.5 * 3.0e7 * v * cfrp.density / ultimate(cfrp) + 4.0 * PI * r * r * 0.001 * al.density;
        assert!(close(m2, want2, 1e-12), "{m2} vs {want2}");

        let (w, mass) = tube(0.05, 2.0, 1.0e6, 2.0, al, 0.0008);
        assert_eq!(w.governs, Governs::MinGauge, "a low-pressure line is gauge-bound");
        assert!(close(mass, PI * (0.05 + 0.0008) * 0.0008 * 2.0 * al.density, 1e-12));
    }

    /// The spring's wire volume is 4GU/τ²; the battery's cells are their
    /// energy over their specific energy.
    #[test]
    fn springs_and_batteries() {
        let s = materials().get("stainless-301").unwrap();
        let g = s.modulus / 2.6;
        let tau = 0.45 * ultimate(s);
        assert!(close(spring_mass(100.0, s), 400.0 * g / (tau * tau) * s.density, 1e-12));
        let al = materials().get("al-6061").unwrap();
        let (cells, case, side) = battery(16.0, 4.5 * 3.6, 140.0, 314.0, 0.001, al);
        assert!(close(cells, 16.0 * 16.2 / 140.0, 1e-12));
        let box_v = 16.0 * 16.2 / 314.0e3 / (PI / 4.0);
        assert!(close(side, box_v.cbrt(), 1e-12));
        assert!(close(case, 6.0 * side * side * 0.001 * al.density, 1e-12));
    }

    /// The harness, the actuators and the gimbal block by hand.
    #[test]
    fn harnesses_actuators_and_gimbals() {
        let m = materials();
        let (cu, etfe) = (m.get("copper-c11000").unwrap(), m.get("etfe").unwrap());
        // 3 m of two 20 AWG pairs (0.519 mm²) in 0.25 mm of ETFE.
        let (a, t) = (0.519e-6, 0.25e-3);
        let r = (a / PI).sqrt();
        let (mass, ohm) = harness(2.0, 3.0, a, t, 1.7241e-8, cu, etfe);
        let want = 4.0 * 3.0 * (a * cu.density + PI * ((r + t) * (r + t) - r * r) * etfe.density);
        assert!(close(mass, want, 1e-12) && close(ohm, 2.0 * 1.7241e-8 * 3.0 / (2.0 * a), 1e-12), "{mass} {ohm}");
        // A 20 kN, 50 mm hydraulic actuator at 20 MPa in 6061.
        let al = m.get("al-6061").unwrap();
        let (f, stroke, p, sf) = (2.0e4, 0.05, 2.0e7, 1.4);
        let (mass, bore, length) = hydraulic_actuator(f, stroke, p, sf, al, 0.001);
        let rb = (f / (PI * p)).sqrt();
        assert!(close(bore, rb, 1e-12) && close(length, stroke + 4.0 * rb, 1e-12));
        let tw = (sf * p * rb / ultimate(al)).max(0.001);
        let cap = (rb * (3.0 * sf * p / (4.0 * ultimate(al))).sqrt()).max(0.001);
        let rod = (64.0 * sf * f * (length + stroke).powi(2) / (PI.powi(3) * al.modulus))
            .powf(0.25)
            .max((4.0 * sf * f / (PI * ultimate(al))).sqrt());
        let want = (TAU * (rb + tw / 2.0) * tw * length
            + 2.0 * PI * (rb + tw).powi(2) * cap
            + PI * rb * rb * cap
            + PI * rod * rod / 4.0 * length)
            * al.density;
        assert!(close(mass, want, 1e-9), "{mass} {want}");
        // The electromechanical one carries the motor at 1 kW/kg: 20 kN at
        // 0.1 m/s is 2 kW, 2 kg of motor.
        let (emass, power) = electromechanical_actuator(f, stroke, 0.1, sf, m.get("stainless-301").unwrap(), 0.001);
        assert!(close(power, 2000.0, 1e-12) && emass > 2.0, "{emass}");
        // A 100 kN gimbal block of Ti-6Al-4V: the pin from double shear.
        let ti = m.get("ti-6al-4v").unwrap();
        let (gmass, pin) = gimbal_block(1.0e5, 1.4, ti);
        let d = (2.0 * 1.4 * 1.0e5 / (PI * 0.577 * ultimate(ti))).sqrt();
        let tl = 1.4 * 1.0e5 / (2.0 * 1.5 * ultimate(ti) * d);
        let want = (4.0 * (6.25 * d * d - PI * d * d / 4.0) * tl + 8.0 * d.powi(3) - PI * d.powi(3)
            + PI * d * d / 2.0 * (2.0 * d + 2.0 * tl))
            * ti.density;
        assert!(close(pin, d, 1e-12) && close(gmass, want, 1e-9), "{gmass} {want}");
    }

    /// A torus by hand (part-laws 4.12): the inner equator's hoop.
    #[test]
    fn toroidal_manifolds() {
        let inco = materials().get("inconel-718").unwrap();
        let (w, m) = torus(9.0e6, 0.45, 0.04, 1.4, inco, 0.0003);
        let t = 1.4 * 9.0e6 * 0.04 / ultimate(inco) * 0.86 / (2.0 * 0.41);
        assert!(close(w.t, t, 1e-12) && close(m, 4.0 * PI * PI * 0.45 * 0.04 * t * inco.density, 1e-12));
        assert_eq!(torus(1.0e5, 0.45, 0.04, 1.4, inco, 0.0005).0.t, 0.0005, "the gauge at low pressure");
    }

    /// A wound overwrap by netting (part-laws 3.1): t = SF·p·r/σ₁ on the
    /// fibre's strength, so a T700 overwrap is about half the quasi-isotropic
    /// laminate's: a 0.2 m³ bottle at 31 MPa.
    #[test]
    fn wound_vessels() {
        let m = materials();
        let (wound, laminate, inco) =
            (m.get("cfrp-wound").unwrap(), m.get("cfrp").unwrap(), m.get("inconel-718").unwrap());
        let v = |construction: &str, shell: &str| {
            let p: Params = [
                ("volume", Value::Num(0.2)),
                ("pressure", Value::Num(3.1e7)),
                ("safety_factor", Value::Num(1.5)),
                ("construction", Value::Text(construction.into())),
                ("shell", Value::Text(shell.into())),
                ("liner", Value::Text("inconel-718".into())),
                ("liner_thickness", Value::Num(0.0008)),
                ("min_gauge", Value::Num(0.0008)),
            ]
            .into_iter()
            .map(|(k, x)| (k.to_string(), x))
            .collect();
            Law::Vessel.eval(&p, m).unwrap().0
        };
        let r = sphere_radius(0.2);
        let area = 4.0 * PI * r * r;
        let liner = area * 0.0008 * inco.density;
        let t = 1.5 * 3.1e7 * r / ultimate(wound);
        assert!(close(v("wound", "cfrp-wound"), area * t * wound.density + liner, 1e-12));
        let t_lam = 1.5 * 3.1e7 * r / (2.0 * ultimate(laminate));
        assert!(close(v("overwrapped", "cfrp"), area * t_lam * laminate.density + liner, 1e-12));
        assert!(v("wound", "cfrp-wound") < 0.7 * v("overwrapped", "cfrp"));
    }

    /// A landing leg by hand (part-laws 2.7): Euler governs a long thin
    /// strut, its compressive strength a short one; the hinge's pin in
    /// double shear.
    #[test]
    fn legs_and_hinges() {
        let m = materials();
        let (al, core) = (m.get("al-7075").unwrap(), m.get("al-honeycomb").unwrap());
        let design = |length: f64| LegDesign {
            mass: 4000.0,
            legs: 4.0,
            speed: 4.0,
            length,
            diameter: 0.05,
            stroke: 0.2,
            crush_strength: 1.0e6,
            foot_diameter: 0.4,
            sf: 1.4,
            gauge: 0.0005,
            strut: al,
            core,
        };
        let crush = 0.5 * 1000.0 * 16.0 / 0.2;
        let long = landing_leg(&design(4.0));
        let euler = 1.4 * crush * 16.0 / (PI.powi(3) * al.modulus * 0.025f64.powi(3));
        assert!(close(long.crush, crush, 1e-12) && close(long.strut_wall, euler, 1e-12), "{}", long.strut_wall);
        assert!(close(long.strut, TAU * 0.025 * euler * 4.0 * al.density, 1e-12));
        assert!(close(long.stiffness, al.modulus * TAU * 0.025 * euler / 4.0, 1e-12));
        let short = landing_leg(&design(0.3));
        let strength = 1.4 * crush / (TAU * 0.025 * ultimate(al));
        assert!(close(short.strut_wall, strength, 1e-12), "a short strut by its strength");
        let (hm, pin) = hinge_fitting(1.0e4, 1.5, al);
        let d = (2.0 * 1.5 * 1.0e4 / (PI * 0.577 * ultimate(al))).sqrt();
        let t = 1.5 * 1.0e4 / (2.0 * 1.5 * ultimate(al) * d);
        assert!(close(pin, d, 1e-12));
        assert!(close(hm, (4.0 * t * (6.25 * d * d - PI * d * d / 4.0) + PI * d * d * t) * al.density, 1e-12));
    }

    /// Stiffening by hand: Farrar's smeared panel, Shanley's ring and its
    /// gauge floor, a weld land only where the weld needs it.
    #[test]
    fn stiffening() {
        let (e, f) = (73.1e9, 0.81);
        let cases: [(f64, f64); 3] = [(2.0e5, 0.5), (8.0e4, 0.6), (5.0e5, 0.3)];
        for (n, l) in cases {
            let want = (n * l / e).sqrt() / f;
            assert!(close(stiffened_thickness(n, l, e, f), want, 1e-12), "{n} {l}");
        }
        assert_eq!(stiffened_thickness(-1.0, 0.5, e, f), 0.0);
        // A 1.6 m shell in 3e7 N·m with frames 0.5 m apart: EI = M·D²/(16000·L).
        let (m, d, l, h) = (3.0e7, 1.6, 0.5, 0.05);
        let ei = m * d * d / (16000.0 * l);
        assert!(close(ring_area(m, d, l, e, h, 0.0005), 6.0 * ei / (e * h * h), 1e-12));
        assert!(close(ring_area(1.0, d, l, e, h, 0.0012), 0.0012 * h * 5.0 / 3.0, 1e-12), "the gauge floor");
        assert_eq!(land_mass(10.0, 0.05, 0.0012, 0.0006, 0.65, 2850.0), 0.0, "the gauge already carries it");
        let want = 10.0 * 0.05 * (0.0009 / 0.65 - 0.0012) * 2850.0;
        assert!(close(land_mass(10.0, 0.05, 0.0012, 0.0009, 0.65, 2850.0), want, 1e-12));
    }

    /// A fairing's sandwich at max-q by hand: faces at their gauge (the
    /// hoop needs microns), the core from 3·D/r³ at the knockdown.
    #[test]
    fn fairing_sandwich() {
        let cfrp = materials().get("cfrp").unwrap();
        let (p, r, sf) = (2.5e4, 0.8, 1.4);
        let (tf, tc) = sandwich_under_pressure(p, r, sf, cfrp, 0.0006, 0.01);
        assert!(sf * p * r / (2.0 * ultimate(cfrp)) < 0.0006 && tf == 0.0006);
        let d_needed = sf * p * r.powi(3) / (3.0 * LATERAL_KNOCKDOWN);
        let d = cfrp.modulus * tf * (tc + tf).powi(2) / (2.0 * (1.0 - 0.09));
        assert!(close(d, d_needed, 1e-9), "{d} vs {d_needed}");
        assert_eq!(sandwich_under_pressure(p, r, sf, cfrp, 0.0006, 0.05), (0.0006, 0.05), "a thicker core stands");
    }

    /// A turbopump's shaft power is each pump's ṁ·Δp/(ρ·η), the densities
    /// from data/fluids.ron; a fit whose x a law derives reads it from the
    /// law and says when it extrapolates. A gas generator is its chamber's
    /// walls and its injector (chamber.rs's laws, by hand).
    #[test]
    fn pumps_and_gas_generators() {
        let f = crate::fluids::fluids();
        let (lox, rp1) = (f.liquid("LOX").unwrap().density(90.0), f.liquid("RP-1").unwrap().density(290.0));
        let mut v: Params = [
            ("oxidizer", Value::Text("LOX".into())),
            ("fuel", Value::Text("RP-1".into())),
            ("ox_flow", Value::Num(20.0)),
            ("fuel_flow", Value::Num(10.0)),
            ("ox_rise", Value::Num(6.0e6)),
            ("fuel_rise", Value::Num(8.0e6)),
            ("ox_inlet_k", Value::Num(90.0)),
            ("fuel_inlet_k", Value::Num(290.0)),
            ("pump_efficiency", Value::Num(0.65)),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
        let (m, d) = Law::PumpPower.eval(&v, materials()).unwrap();
        let want = 20.0 * 6.0e6 / (lox * 0.65) + 10.0 * 8.0e6 / (rp1 * 0.65);
        assert!(m == 0.0 && close(d["shaft_power"].num().unwrap(), want, 1e-12), "{d:?}");
        // A fit over shaft power: y = 2·x^0.5 through exact rows.
        let rows: Vec<(Option<f64>, f64)> =
            [1.0e5_f64, 1.0e6, 1.0e7].iter().map(|&x| (Some(x), 2.0 * x.sqrt())).collect();
        let fits: Fits = [("tp".to_string(), [(None, Fit::of(&rows).unwrap())].into())].into();
        let mass = Mass::Fit {
            set: "tp".into(),
            x: Some("shaft_power".into()),
            class: None,
            count: None,
            law: Some(Law::PumpPower),
        };
        assert_eq!(mass.reads(), Law::PumpPower.needs().to_vec(), "x is derived, not read");
        let (m, d, what) = mass.eval(&v, materials(), &fits).unwrap();
        assert!(close(m, 2.0 * want.sqrt(), 1e-9) && d.contains_key("shaft_power"), "{m} {what}");
        assert!(!what.contains("extrapolated"), "{what}");
        v.insert("ox_flow".into(), Value::Num(0.1));
        v.insert("fuel_flow".into(), Value::Num(0.05));
        assert!(mass.eval(&v, materials(), &fits).unwrap().2.contains("extrapolated"));

        let inco = materials().get("inconel-718").unwrap();
        let g: Params = [
            ("chamber_pressure", Value::Num(5.0e6)),
            ("throat_radius", Value::Num(0.01)),
            ("contraction_ratio", Value::Num(4.0)),
            ("characteristic_length", Value::Num(2.0)),
            ("convergent_angle", Value::Num(30.0)),
            ("wall_material", Value::Text("inconel-718".into())),
            ("wall_k", Value::Num(1000.0)),
            ("injector_material", Value::Text("inconel-718".into())),
            ("injector_drop", Value::Num(0.2)),
            ("safety_factor", Value::Num(1.4)),
            ("min_gauge", Value::Num(0.0008)),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
        let (m, d) = Law::GasGenerator.eval(&g, materials()).unwrap();
        // rc = 2 cm; the wall is at gauge (the hoop needs 1.4·5 MPa·2 cm/σ(1000 K)).
        let (rt, rc) = (0.01, 0.02);
        let l_conv = (rc - rt) / 30f64.to_radians().tan();
        let v_conv = PI / 3.0 * l_conv * (rc * rc + rc * rt + rt * rt);
        let l_cyl = (2.0 * PI * rt * rt - v_conv) / (PI * rc * rc);
        assert!(1.4 * 5.0e6 * rc / inco.strength_at(1000.0).1 < 0.0008);
        let area = TAU * rc * l_cyl + PI * (rc + rt) * ((rc - rt).powi(2) + l_conv * l_conv).sqrt();
        let (_, _, inj) = super::super::chamber::injector(rc, 6.0e6, 1.4, inco, 0.0008);
        assert!(close(m, area * 0.0008 * inco.density + inj, 1e-9), "{m}");
        assert!(close(d["length"].num().unwrap(), l_cyl + l_conv, 1e-12));
    }

    /// A power law is fitted exactly through exact data; a constant is the
    /// geometric mean; too few units or mixed x are refused.
    #[test]
    fn fits() {
        let exact: Vec<(Option<f64>, f64)> =
            [0.01_f64, 0.02, 0.05, 0.1].iter().map(|&x| (Some(x), 3.0 * x.powf(0.8))).collect();
        let f = Fit::of(&exact).unwrap();
        assert!(close(f.a, 3.0, 1e-9) && close(f.b, 0.8, 1e-9) && f.scatter < 1e-9, "{f:?}");
        assert_eq!((f.x_min, f.x_max, f.n), (0.01, 0.1, 4));
        assert!(close(f.at(0.03), 3.0 * 0.03_f64.powf(0.8), 1e-9));
        let c = Fit::of(&[(None, 1.0), (None, 4.0), (None, 2.0)]).unwrap();
        assert!(close(c.a, 2.0, 1e-12) && c.b == 0.0, "{c:?}");
        assert!(Fit::of(&exact[..2]).unwrap_err().contains("at least"));
        assert!(Fit::of(&[(Some(1.0), 1.0), (None, 1.0), (Some(2.0), 2.0)]).unwrap_err().contains("every unit"));
        assert!(Fit::of(&[(Some(1.0), 1.0), (Some(1.0), 2.0), (Some(1.0), 3.0)]).unwrap_err().contains("same x"));
    }
}
