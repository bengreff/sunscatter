//! Aerodynamics on the craft's surface cells (D061, realism-1 §5a,
//! `docs/technical/aero-thermal.md`).
//!
//! [`bake`] runs once per craft design; [`aero_forces`] runs per tick. Both
//! are pure. The runtime blends the regimes:
//!
//! * **Subsonic (M < 0.8):** pressure drag q·Cd₀·A along the flow (A the
//!   projected area, Cd₀ a craft property; blunt bodies ≈ 0.8): the Newtonian pressure
//!   distribution scaled to that drag, so the centre of pressure is the
//!   shape's. Where the scale would exceed Cp,max (slender shapes), the
//!   normal force stays Newtonian and the extra drag acts at the Newtonian
//!   drag lever.
//! * **Supersonic and hypersonic (M ≥ 1.2):** each exposed cell facing the
//!   flow takes its local-inclination pressure ([`supersonic`]): the
//!   tangent cone's (Rasmussen's closed form, within 3 % of Taylor-Maccoll)
//!   while a cone of its inclination would carry an attached shock,
//!   modified Newtonian's beyond (Cp,max from the Rayleigh pitot formula,
//!   [`air::cp_max`], with the effective γ of equilibrium air behind the
//!   shock at the flight speed, [`air::real_gas_gamma`]: Cp,max 1.84 →
//!   ≈ 1.94 at 11 km/s). Cd₀ plays no part: the forebody's wave drag is the
//!   law's, the base's suction [`base`]'s.
//! * **Transonic (0.8-1.2):** the subsonic model blends into the supersonic
//!   law at M 1.2 ([`supersonic_share`], smoothstep): the drag rise.
//! * **Slender bodies and fins** ([`slender`]), full to M 4 and faded out
//!   by M 5 (where the local-inclination law's own normal force takes
//!   over): where the craft is slender along
//!   the flow, the slender-body normal force (Munk's potential term and
//!   Allen–Perkins crossflow, per section along the long axis) with the
//!   drag as an axial force replaces the distribution's force; fins add
//!   finite-wing lift.
//! * **Skin friction** ([`friction`]) on the wetted cells, in every
//!   continuum regime: a compressible flat plate per cell.
//! * **Rarefied:** free molecular (fully accommodating, cold wall: the
//!   incoming momentum is absorbed, force 2·q·A along the flow), bridged in
//!   the Knudsen number by Wilmoth's formula ([`bridge`]).
//!
//! Forces and moments are in body axes; moments are about the craft origin
//! (the caller moves them to the centre of mass: τ_cm = τ − r_cm × F).

pub mod air;
pub mod bake;
pub mod base;
pub mod boundary;
pub mod crossflow;
pub mod equilibrium;
mod fin_search;
pub mod friction;
pub mod gas;
pub mod geodesic;
pub mod lattice;
pub mod relief;
pub mod shock;
pub mod slender;
pub mod supersonic;
pub mod wave;

pub use bake::{bake, AeroBake, BakeOptions, CellGeometry, DirSums, Exposure, Relief};

use crate::math;
use glam::DVec3;

/// The slender-body and fin lift models are gone by this Mach number.
pub const HYPERSONIC_MACH: f64 = 5.0;
/// The subsonic model starts to blend into the supersonic law here.
pub const TRANSONIC_MACH: f64 = 0.8;
/// The supersonic law ([`supersonic`]) alone from this Mach number.
pub const SUPERSONIC_MACH: f64 = 1.2;
/// Slender-body and fin lift at full strength up to this Mach number,
/// fading to none at [`HYPERSONIC_MACH`].
pub const LIFT_FULL_MACH: f64 = 4.0;

/// The free stream seen by the craft.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Flow {
    /// Direction the air moves relative to the craft, body axes (unit; the
    /// opposite of the craft's airspeed direction).
    pub dir: DVec3,
    /// Dynamic pressure ½ρV² (Pa).
    pub q: f64,
    pub mach: f64,
    /// Mean free path / craft length.
    pub knudsen: f64,
    /// Ratio of specific heats of the air.
    pub gamma: f64,
    /// Reynolds number per metre ρV/μ (1/m); zero: no skin friction.
    pub reynolds_per_m: f64,
    /// Free-stream static temperature (K).
    pub temperature: f64,
    /// Airspeed (m/s), for the real-gas stagnation pressure; zero: a
    /// perfect gas.
    pub speed: f64,
    /// The gas (viscosity, Prandtl number, shock density ratio).
    pub gas: gas::Gas,
    /// The surface's roughness height (m, peak to valley; zero: smooth),
    /// for roughness-induced transition ([`boundary::Edge::tripped`]).
    pub roughness: f64,
}

/// Wilmoth's rarefied bridging weight: C = C_cont + (C_fm − C_cont)·b with
/// b = sin²[π(3/8 + ⅛·log₁₀ Kn)] for 10⁻³ < Kn < 10, 0 below, 1 above, Kn
/// on the maximum body diameter ([`AeroBake::length`]). Wilmoth,
/// Mitcheltree & Moss, "Low-Density Aerodynamics of the Stardust Sample
/// Return Capsule", AIAA 97-2510 (NTRS 20040105522; J. Spacecraft and
/// Rockets 36(3), 1999): eqs. 1–2 with a₁ = 3/8, a₂ = ⅛ (p. 5), fitted to
/// DSMC on C_A and applied to C_N and C_m; the same constants in
/// Mitcheltree et al., AIAA 97-3658 (NTRS 20040105628, eqs. 2–3).
pub fn bridge(knudsen: f64) -> f64 {
    if knudsen.is_nan() || knudsen <= 1e-3 {
        0.0
    } else if knudsen >= 10.0 {
        1.0
    } else {
        let s = math::sin(math::PI * (0.375 + 0.125 * math::ln(knudsen) / math::ln(10.0)));
        s * s
    }
}

/// The supersonic law's share of the pressure model at Mach `mach`: none
/// below [`TRANSONIC_MACH`], smoothstep to all of it at [`SUPERSONIC_MACH`].
pub fn supersonic_share(mach: f64) -> f64 {
    let x = ((mach - TRANSONIC_MACH) / (SUPERSONIC_MACH - TRANSONIC_MACH)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Weight of the attached-flow lift models (slender body, fins): 1 to
/// [`LIFT_FULL_MACH`], 0 from [`HYPERSONIC_MACH`], linear between.
fn lift_weight(mach: f64) -> f64 {
    ((HYPERSONIC_MACH - mach) / (HYPERSONIC_MACH - LIFT_FULL_MACH)).clamp(0.0, 1.0)
}

/// Continuum pressure force and moment per unit q (friction apart), the
/// bases' suction at the flow's Mach number included ([`base`]).
fn continuum(bake: &AeroBake, s: &DirSums, d: DVec3, flow: &Flow, cd0: f64) -> (DVec3, DVec3) {
    let (f, m) = pressure(bake, s, d, flow, cd0);
    let cb = base::correction(flow.mach);
    (f + s.base * cb, m + s.base_moment * cb)
}

/// The pressure model by regime (bases at the subsonic Cd₀'s suction,
/// fading with it into the supersonic law).
fn pressure(bake: &AeroBake, s: &DirSums, d: DVec3, flow: &Flow, cd0: f64) -> (DVec3, DVec3) {
    let (mach, gamma) = (flow.mach, flow.gamma);
    let drag_n = s.newton.dot(d);
    let share = supersonic_share(mach);
    let (mut f, mut m) = (DVec3::ZERO, DVec3::ZERO);
    if share < 1.0 {
        // Subsonic: the Newtonian distribution scaled so its drag is Cd₀·A
        // (the centre of pressure stays the shape's); where that scale
        // exceeds Cp,max (slender shapes), lift stays Newtonian and the
        // extra drag acts at the Newtonian drag lever.
        let kappa = if drag_n > 1e-12 { cd0 * s.area / drag_n } else { 0.0 };
        let k_lift = kappa.min(air::cp_max_limit(gamma));
        let extra = kappa - k_lift;
        let w = 1.0 - share;
        f += (s.newton * k_lift + d * (drag_n * extra)) * w;
        m += (s.newton_moment * k_lift + s.drag_lever.cross(d) * extra) * w;
    }
    if share > 0.0 {
        // The local-inclination law, at M 1.2 through the transonic blend;
        // with the equilibrium-air γ at entry speeds.
        let at = mach.max(SUPERSONIC_MACH);
        let g_eff = flow.gas.real_gas_gamma(gamma, flow.speed);
        let law = supersonic::Law::new(at, g_eff, air::cp_max(g_eff, at));
        let e = bake.exposure_weights(d);
        let (fs, ms) = supersonic::sums(&bake.geometry, d, &law, |i| e.at(i));
        f += fs * share;
        m += ms * share;
    }
    let lift = lift_weight(mach);
    if lift == 0.0 {
        return (f, m);
    }
    // Slender along the flow: the slender-body normal force, and the drag
    // as an axial force at the drag's centre, replace the distribution.
    let fineness = bake.extent_at(d) / (2.0 * (s.area / math::PI).sqrt()).max(1e-9);
    let sw = slender::slenderness(fineness) * lift;
    if sw > 0.0 && drag_n > 1e-12 {
        let drag = f.dot(d);
        let aft = if d.dot(bake.sections.axis) >= 0.0 { bake.sections.axis } else { -bake.sections.axis };
        let axial = aft * drag;
        let (bf, bm) = slender::body_normal(&bake.sections, d, mach, flow.reynolds_per_m);
        let at = s.drag_lever / drag_n;
        f += (bf + axial - f) * sw;
        m += (bm + at.cross(axial) - m) * sw;
    }
    for fin in &bake.fins {
        let (ff, fm) = slender::fin_normal(fin, &bake.geometry, d, mach, &bake.sections);
        f += ff * lift;
        m += fm * lift;
    }
    (f, m)
}

/// Aerodynamic force and moment (about the craft origin), body axes, at
/// the flow's direction. `cd0` is the craft's subsonic drag coefficient on
/// its projected area (a craft-data field later). Skin friction with an
/// adiabatic wall ([`aero_forces_wall`] with the skin's temperatures).
pub fn aero_forces(bake: &AeroBake, flow: &Flow, cd0: f64) -> (DVec3, DVec3) {
    aero_forces_wall(bake, flow, cd0, None)
}

/// [`aero_forces`] with each cell's skin temperature `wall` (K, one per
/// cell; `None`: adiabatic wall) for the skin friction.
pub fn aero_forces_wall(bake: &AeroBake, flow: &Flow, cd0: f64, wall: Option<&[f64]>) -> (DVec3, DVec3) {
    forces_with(bake, flow, cd0, |d| {
        let (exposure, relief) = (bake.exposure_weights(d), bake.relief_at(d));
        let stream = boundary::Stream::of(flow);
        friction::friction(&bake.geometry, d, &stream, |i| exposure.at(i), |x| relief.at(x), wall)
    })
}

/// [`aero_forces`] with the skin friction from a boundary layer computed
/// once for a nearby flow ([`friction::FlowLayer`]: a live tick's, reused at its
/// integration stages). At the layer's own flow, the same bits as
/// [`aero_forces_wall`] with its wall.
pub fn aero_forces_layer(bake: &AeroBake, flow: &Flow, cd0: f64, layer: &friction::FlowLayer) -> (DVec3, DVec3) {
    forces_with(bake, flow, cd0, |d| layer.friction(&bake.geometry, d))
}

/// The forces with the skin friction `friction(d)` (per unit q).
fn forces_with(bake: &AeroBake, flow: &Flow, cd0: f64, friction: impl Fn(DVec3) -> (DVec3, DVec3)) -> (DVec3, DVec3) {
    if flow.q <= 0.0 || flow.dir.length_squared() == 0.0 {
        return (DVec3::ZERO, DVec3::ZERO);
    }
    let d = flow.dir.normalize();
    let s = bake.sums_at(d);
    let (f_cont, m_cont) = continuum(bake, &s, d, flow, cd0);
    let (f_fr, m_fr) = if flow.reynolds_per_m > 0.0 { friction(d) } else { (DVec3::ZERO, DVec3::ZERO) };
    let (f_cont, m_cont) = (f_cont + f_fr, m_cont + m_fr);
    let f_fm = d * (2.0 * s.area);
    let m_fm = s.area_moment.cross(d) * 2.0;
    let b = bridge(flow.knudsen);
    let f = f_cont + (f_fm - f_cont) * b;
    let m = m_cont + (m_fm - m_cont) * b;
    (f * flow.q, m * flow.q)
}

#[cfg(test)]
mod lift_tests;
#[cfg(test)]
mod shock_tests;
#[cfg(test)]
pub(crate) mod tests;
