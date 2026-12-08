//! A craft of parts' attitude control within its real actuators' limits
//! (ship-model.md §5.3): the gimbal actuators' rate, SAS's hold tuned to
//! the craft's own state, and slews to far targets capped
//! (`vessel::ship::turn_cap`). The test craft keeps its ideal actuators
//! (`Actuators::limits` is `None`).
//!
//! **The hold's gains are scheduled on the flight condition**, as a launch
//! vehicle's autopilot's are (the rigid-body attitude gain a₀ = (ω² + μ_α)/μ_c
//! and the rate gain a₁ = 2ζω/μ_c; Greensite, *Analysis and Design of Space
//! Vehicle Flight Control Systems*, NASA CR-820, ch. 7): its stiffness is
//! I·ω² plus the aerodynamic stiffness the craft estimates from its own
//! aero model at the air it flies in ([`aero_stiffness`]), so the closed
//! loop keeps its design frequency ω and critical damping however unstable
//! the air makes the stack (a finless launcher at max-q). ω itself
//! ([`hold_omega`]) comes from the craft's inertia, its authority along
//! the error, the aero stiffness and its gimbal actuators' bandwidth;
//! nothing names a vehicle (D125).

use super::{quat_from_rotvec, Gimbal, HOLD_OMEGA};
use crate::math;
use glam::{DMat3, DQuat, DVec3};

/// The limits a real craft's attitude control lives within (a craft of
/// parts; ship-model.md §5.3): the gimbal actuators' rate, and SAS tuned to
/// the craft's own authority so a 70 m stack is not swung at full gimbal
/// for every small error (no bang-bang).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    /// The thrust direction the gimbal holds now (body axes, unit) and how
    /// far it may turn this tick (rad: the actuators' rate × dt).
    pub gimbal_from: DVec3,
    pub gimbal_step: f64,
    /// The fastest turn SAS commands (rad/s).
    pub max_rate: f64,
    /// The gimbal actuators' bandwidth (rad/s): the slowest running
    /// engine's gimbal rate over its range (how fast the thrust can sweep
    /// its whole range and back); infinite without a rate limit.
    pub bandwidth: f64,
    /// The aerodynamic stiffness the craft estimates (N·m/rad per body
    /// axis, [`aero_stiffness`]): positive where the air turns it further
    /// from where it points; zero out of the air.
    pub aero: DVec3,
}

impl Limits {
    /// Limits with no aerodynamic stiffness and no bandwidth limit.
    pub fn new(gimbal_from: DVec3, gimbal_step: f64, max_rate: f64) -> Self {
        Limits { gimbal_from, gimbal_step, max_rate, bandwidth: f64::INFINITY, aero: DVec3::ZERO }
    }
}

/// A hold stays linear (never saturating) for errors under this (rad).
pub(super) const LINEAR_ERROR: f64 = 0.05;

/// The largest angular acceleration (rad/s²) the authority `auth` (per
/// body axis) gives about the direction of `v` (zero vector: none).
pub(super) fn alpha_along(inertia: &DMat3, auth: DVec3, v: DVec3) -> f64 {
    if v.length() == 0.0 {
        return 0.0;
    }
    let need = (*inertia * v.normalize()).abs();
    let a = DVec3::select(need.cmpgt(DVec3::splat(1e-12)), auth / need, DVec3::splat(f64::INFINITY));
    let a = a.min_element();
    if a.is_finite() {
        a
    } else {
        0.0
    }
}

/// The aerodynamic stiffness along `v` per unit inertia (s⁻²): the
/// stiffness `aero` (N·m/rad per body axis) about the direction of `v` over
/// the inertia about it (zero vector: none).
pub(super) fn aero_along(inertia: &DMat3, aero: DVec3, v: DVec3) -> f64 {
    if v.length() == 0.0 {
        return 0.0;
    }
    let n = v.normalize();
    let i = n.dot(*inertia * n);
    if i > 0.0 {
        (aero * n * n).element_sum() / i
    } else {
        0.0
    }
}

/// How much stiffer than the air the hold's own stiffness I·ω² is kept
/// where the authority allows (ω² ≥ `AERO_MARGIN`·μ_α): with the air's
/// stiffness fed forward the loop holds its design frequency, and this
/// margin keeps it stable if the craft's estimate of the air is wrong by up
/// to that factor (E: launch vehicle autopilots put the rigid-body control
/// frequency above the aerodynamic divergence frequency √μ_α).
pub const AERO_MARGIN: f64 = 1.0;

/// The softest hold, as a share of the frequency the authority alone would
/// allow (√(α/[`LINEAR_ERROR`])), when the air leaves too little authority
/// to hold [`LINEAR_ERROR`] (E: it then holds what it can).
const SOFTEST: f64 = 0.25;

/// A craft's hold frequency (rad/s) for an error (or a rotation to damp)
/// along `v` (body axes), with the authority `auth` (N·m per body axis).
/// The test craft's: [`HOLD_OMEGA`]. A craft of parts': [`HOLD_OMEGA`],
/// raised to √([`AERO_MARGIN`]·μ_α) where the air is unstable (μ_α: the
/// air's stiffness along `v` per unit inertia, [`aero_along`]), capped so
/// that on every body axis the hold with the air fed forward, I·ω²·e plus
/// the axis's air stiffness times e, stays within the axis's authority for
/// an error of [`LINEAR_ERROR`] (a stack's weak roll authority caps it as
/// before; its pitch air takes from pitch's), and by the gimbal actuators'
/// bandwidth; never under [`SOFTEST`] of the frequency the authority alone
/// allows.
pub(super) fn hold_omega(limits: Option<&Limits>, inertia: &DMat3, auth: DVec3, v: DVec3) -> f64 {
    let alpha = alpha_along(inertia, auth, v);
    let Some(l) = limits.filter(|_| alpha > 0.0) else { return HOLD_OMEGA };
    let n = v.normalize();
    let want = HOLD_OMEGA.max((AERO_MARGIN * aero_along(inertia, l.aero, v).max(0.0)).sqrt());
    let need = (*inertia * n).abs() * LINEAR_ERROR;
    let air = (l.aero.max(DVec3::ZERO) * n.abs()) * LINEAR_ERROR;
    let room = (0..3).filter(|&i| need[i] > 1e-12).map(|i| (auth[i] - air[i]) / need[i]).fold(f64::INFINITY, f64::min);
    let reach = alpha / LINEAR_ERROR;
    let room = room.max(SOFTEST * SOFTEST * reach).sqrt();
    want.min(room).min(l.bandwidth)
}

/// The step (rad) of [`aero_stiffness`]'s central differences: the aero
/// model's directional tables are smooth over it (E).
pub const STIFFNESS_STEP: f64 = 0.5 * math::PI / 180.0;

/// The aerodynamic stiffness at attitude `q` (body → inertial), per body
/// axis (N·m/rad): how much the air's torque about each body axis grows as
/// the craft turns about it, by central differences of `torque` (the
/// torque about the centre of mass, body axes, at an attitude: the craft's
/// own aero model at the air it flies in) over ±[`STIFFNESS_STEP`].
/// Positive where the air turns it further (a statically unstable stack);
/// clipped at zero, so a stable craft's air is left to help, never fought.
pub fn aero_stiffness(torque: impl Fn(DQuat) -> DVec3, q: DQuat) -> DVec3 {
    let mut k = DVec3::ZERO;
    for axis in 0..3 {
        let d = DVec3::AXES[axis] * STIFFNESS_STEP;
        let plus = torque((q * quat_from_rotvec(d)).normalize());
        let minus = torque((q * quat_from_rotvec(-d)).normalize());
        k[axis] = ((plus[axis] - minus[axis]) / (2.0 * STIFFNESS_STEP)).max(0.0);
    }
    k
}

/// [`Gimbal::deflect`]'s direction for torque `tau`, the actuators turning
/// the thrust from `from` (body axes, unit) by at most `step` (rad)
/// towards it; the direction and the torque it gives.
pub(super) fn deflect_from(g: &Gimbal, tau: DVec3, from: DVec3, step: f64) -> (DVec3, DVec3) {
    let (want, _) = g.deflect(tau);
    let c = from.dot(want).clamp(-1.0, 1.0);
    let angle = math::acos(c);
    let dir = if angle <= step || angle == 0.0 {
        want
    } else {
        let perp = (want - from * c).normalize();
        from * math::cos(step) + perp * math::sin(step)
    };
    (dir, g.lever.cross(dir * g.thrust))
}

/// Whether a stability hold has no target yet (it is damping the rotation).
pub(super) fn target_free(control: &super::AttitudeControl, sas: bool) -> bool {
    sas && control.hold.is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The gimbal's actuators turn the thrust at most their step a tick,
    /// towards the deflection asked; a small ask is reached at once.
    #[test]
    fn the_gimbal_turns_at_its_rate() {
        let g =
            Gimbal { lever: DVec3::new(0.0, 0.0, -27.0), dir: DVec3::Z, thrust: 7.6e6, max_angle: 5f64.to_radians() };
        let step = 20f64.to_radians() * 0.02;
        let (full, _) = g.deflect(DVec3::new(1e9, 0.0, 0.0));
        let (first, torque) = deflect_from(&g, DVec3::new(1e9, 0.0, 0.0), DVec3::Z, step);
        assert!((math::acos(first.dot(DVec3::Z)) - step).abs() < 1e-12, "one step");
        assert!((torque - g.lever.cross(first * g.thrust)).length() < 1e-6);
        let mut dir = DVec3::Z;
        let mut ticks = 0;
        while (dir - full).length() > 1e-12 {
            dir = deflect_from(&g, DVec3::new(1e9, 0.0, 0.0), dir, step).0;
            ticks += 1;
        }
        assert_eq!(ticks, 13, "5° at 20°/s: 0.25 s");
        let (small, _) = g.deflect(DVec3::new(1e5, 0.0, 0.0));
        assert_eq!(deflect_from(&g, DVec3::new(1e5, 0.0, 0.0), DVec3::Z, step).0, small);
    }

    /// The hold's frequency from the craft's state (a table; a stack of
    /// pitch inertia 5.6e5 kg·m², its error about pitch unless stated): the
    /// authority alone (the old rule), the air raising it to √μ_α, the
    /// authority with the air fed forward capping it, the softest floor,
    /// the bandwidth, and a weak roll authority capping an error with a
    /// roll share as before, its pitch air not taken from roll's.
    #[test]
    fn the_hold_frequency_from_the_crafts_state() {
        let inertia = DMat3::from_diagonal(DVec3::new(5.6e5, 5.6e5, 2.0e4));
        let i = 5.6e5;
        let l = |aero: f64| Limits { aero: DVec3::new(aero * i, aero * i, 0.0), ..Limits::new(DVec3::Z, 0.1, 0.1) };
        let pitch = |alpha: f64| DVec3::new(alpha * i, alpha * i, 1e4);
        // (limits, authority, error, ω expected)
        let cases: [(Option<Limits>, DVec3, DVec3, f64); 9] = [
            (None, pitch(0.5), DVec3::X, 1.0),                             // the test craft: fixed
            (Some(l(4.0)), DVec3::ZERO, DVec3::X, 1.0),                    // no authority
            (Some(l(0.0)), pitch(0.52), DVec3::X, 1.0),                    // ample authority, no air
            (Some(l(0.0)), pitch(0.0125), DVec3::X, 0.5),                  // weak: √(α/0.05)
            (Some(l(-3.0)), pitch(0.52), DVec3::X, 1.0),                   // stable air: left alone
            (Some(l(2.0)), pitch(0.52), DVec3::X, 2f64.sqrt()),            // max-q: ω² = μ_α
            (Some(l(9.0)), pitch(0.52), DVec3::X, (10.4f64 - 9.0).sqrt()), // the authority caps it
            (Some(l(12.0)), pitch(0.52), DVec3::X, 0.25 * 10.4f64.sqrt()), // past it: the softest
            (Some(Limits { bandwidth: 0.8, ..l(2.0) }), pitch(0.52), DVec3::X, 0.8), // the actuators' bandwidth
        ];
        for (limits, auth, e, expected) in cases {
            let got = hold_omega(limits.as_ref(), &inertia, auth, e);
            assert!((got - expected).abs() < 1e-9, "{limits:?}, {auth}: {got} against {expected}");
        }
        // A 70 m stack: an error with a tenth of roll in it; roll's 640 N·m
        // caps the hold as it did, its pitch air (0.2 s⁻²) costs pitch only.
        let inertia = DMat3::from_diagonal(DVec3::new(1e8, 1e8, 1e6));
        let l = Limits { aero: DVec3::new(2e7, 2e7, 0.0), ..Limits::new(DVec3::Z, 0.1, 0.1) };
        let e = DVec3::new(1.0, 0.0, 0.1);
        let n_z = e.normalize().z;
        let got = hold_omega(Some(&l), &inertia, DVec3::new(9e6, 9e6, 640.0), e);
        assert!((got - (640.0 / (0.05 * 1e6 * n_z)).sqrt()).abs() < 1e-12, "{got}");
    }

    /// The air's stiffness by central differences: an unstable body's
    /// torque growing as k·θ about pitch and yaw (k 1e6 and 4e5 N·m/rad)
    /// and restoring about roll comes out as (k_x, k_y, 0); a quadratic
    /// term (the crossflow's) leaves the central difference exact; a
    /// stable body's is zero.
    #[test]
    fn the_air_stiffness_from_the_crafts_aero_model() {
        let q0 = super::super::quat_from_rotvec(DVec3::new(0.3, -0.2, 0.7));
        let unstable = |q: DQuat| {
            let th = super::super::rotvec_of(q0.inverse() * q);
            DVec3::new(1e6 * th.x + 3e5 * th.x * th.x, 4e5 * th.y, -2e5 * th.z)
        };
        let k = aero_stiffness(unstable, q0);
        assert!((k - DVec3::new(1e6, 4e5, 0.0)).abs().max_element() < 1e6 * 1e-4, "{k}");
        let stable = |q: DQuat| {
            let m = unstable(q);
            DVec3::new(-m.x, -m.y, m.z)
        };
        assert_eq!(aero_stiffness(stable, q0), DVec3::ZERO);
        // Along an error: the stiffness over the inertia about it.
        let inertia = DMat3::from_diagonal(DVec3::new(5e5, 5e5, 2e4));
        let k = DVec3::new(1e6, 1e6, 0.0);
        assert!((aero_along(&inertia, k, DVec3::new(0.01, -0.02, 0.0)) - 2.0).abs() < 1e-12);
        assert_eq!(aero_along(&inertia, k, DVec3::Z), 0.0);
        assert_eq!(aero_along(&inertia, k, DVec3::ZERO), 0.0);
    }

    /// The angular acceleration along an error: a stack's pitch authority
    /// about pitch, unthrottled by its weak roll.
    #[test]
    fn alpha_along_an_axis() {
        let inertia = DMat3::from_diagonal(DVec3::new(2e8, 2e8, 1e6));
        let auth = DVec3::new(18e6, 18e6, 640.0);
        assert!((alpha_along(&inertia, auth, DVec3::X) - 0.09).abs() < 1e-12);
        assert!((alpha_along(&inertia, auth, DVec3::Z) - 6.4e-4).abs() < 1e-12);
        assert_eq!(alpha_along(&inertia, auth, DVec3::ZERO), 0.0);
        let l = Limits::new(DVec3::Z, 0.1, 0.1);
        assert_eq!(hold_omega(Some(&l), &inertia, auth, DVec3::X), 1.0);
        let weak = DVec3::new(2.5e6, 2.5e6, 640.0);
        assert!((hold_omega(Some(&l), &inertia, weak, DVec3::X) - 0.5).abs() < 1e-12);
    }
}
