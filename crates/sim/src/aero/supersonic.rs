//! Supersonic and hypersonic surface pressure by local inclination
//! (physics-verification.md, finding A1): each exposed cell facing the flow
//! takes the pressure of the cone tangent to it while that cone's shock
//! would be attached, and modified Newtonian's where it would stand off.
//!
//! * **Tangent cone** ([`tangent_cone`]): Rasmussen's closed form of
//!   hypersonic small-disturbance theory for an unyawed cone,
//!   C_p/δ² = 1 + [(γ+1)K² + 2]/[(γ−1)K² + 2]·ln[(γ+1)/2 + 1/K²],
//!   K = M·δ (M. L. Rasmussen, "On hypersonic flow past an unyawed cone",
//!   AIAA J. 5(8), 1967, pp. 1495-1497; *Hypersonic Flow*, 1994, §6.3), with
//!   sin θ for δ (θ the cell's inclination to the flow). Within 3 % of
//!   Taylor-Maccoll's exact solution for cones of 5-30° from Mach 1.5 to 8
//!   (measured, `verify_drag`). On a curved body (an ogive) it leaves out
//!   the expansion along the surface, so it runs above the second-order
//!   shock-expansion method by 6-15 % on a fineness-3 ogive (derived from
//!   Syvertson & Dennis, NACA TN 3527).
//! * **Detachment** ([`detachment_deg`]): the largest cone half-angle whose
//!   shock stays attached, from Taylor-Maccoll (γ 1.4; NACA 1135 chart 5
//!   agrees: 40.7° at Mach 2, 57.5° at Mach 20). A cell inclined beyond it
//!   sees a detached, blunt-body shock: modified Newtonian, C_p,max(M)·sin²θ
//!   (`air::cp_max`, the real-gas γ at entry speeds). The two blend over
//!   the last [`BLEND_DEG`] below detachment (smoothstep in sin θ), so the
//!   force is continuous in attitude and Mach.
//! * **A blunt nose** ([`bluntness`]): behind a nose whose shock stands
//!   off (a sphere, a capsule's heat shield, a short ogive at low
//!   supersonic Mach) the flow over the whole body has crossed a strong
//!   bow shock, and modified Newtonian is the engineering law for it (a
//!   sphere's C_D 0.92, within 1 % of Newtonian's; the tangent cone on its
//!   flanks would add 5 %). The nose is the exposed surface within
//!   [`NOSE_DEPTH`] projected radii of the most upstream cell (tapered
//!   linearly to that depth); its bluntness is its projected-area mean of
//!   how far each cell is inclined past detachment, from 0 at θ_d to 1 at
//!   a face square to the flow ((sin θ − sin θ_d)/(1 − sin θ_d)), so a
//!   nose just past detachment stays nearly sharp. The tangent cone's
//!   weight falls with it, to none at [`BLUNT`] (smoothstep).
//! * Cells turned away from the flow or shadowed take nothing (Newtonian's;
//!   the expansion's suction on leeward and aft-facing faces is left out:
//!   gap A2 in physics-verification.md), and a base's suction is
//!   [`super::base`]'s.

use super::bake::CellGeometry;
use crate::math;
use glam::DVec3;

/// The blend from tangent cone to Newtonian spans this much inclination
/// below the detachment angle (deg).
pub const BLEND_DEG: f64 = 10.0;
/// The nose region's depth along the flow, in radii of the craft's
/// projected disc (E: a sphere's front quarter-radius, a sharp nose's tip).
pub const NOSE_DEPTH: f64 = 0.25;
/// A nose this blunt (its share of projected area past detachment) or
/// more takes the Newtonian law alone (E).
pub const BLUNT: f64 = 0.5;

/// Largest attached-shock cone half-angle (deg) against Mach (γ 1.4),
/// from Taylor-Maccoll (the half-angle maximised over the shock angle;
/// computed with `verify_drag`'s solver).
const DETACHMENT: [(f64, f64); 17] = [
    (1.0, 0.0),
    (1.05, 9.75),
    (1.1, 13.74),
    (1.15, 16.84),
    (1.2, 19.47),
    (1.3, 23.87),
    (1.4, 27.49),
    (1.5, 30.56),
    (1.75, 36.48),
    (2.0, 40.69),
    (2.5, 46.12),
    (3.0, 49.34),
    (4.0, 52.79),
    (5.0, 54.48),
    (7.0, 56.02),
    (10.0, 56.86),
    (20.0, 57.48),
];

/// The largest cone half-angle (deg) with an attached shock at Mach
/// `mach` (linear between the table's rows, held beyond them).
pub fn detachment_deg(mach: f64) -> f64 {
    let t = &DETACHMENT;
    let m = mach.clamp(t[0].0, t[t.len() - 1].0);
    let k = t.partition_point(|e| e.0 <= m).clamp(1, t.len() - 1);
    let (a, b) = (t[k - 1], t[k]);
    a.1 + (b.1 - a.1) * (m - a.0) / (b.0 - a.0)
}

/// Rasmussen's tangent-cone pressure coefficient for a surface inclined at
/// `sin` (sin θ, > 0) to a flow of Mach `mach` and ratio of specific heats
/// `gamma`.
pub fn tangent_cone(sin: f64, mach: f64, gamma: f64) -> f64 {
    let k2 = mach * sin * mach * sin;
    if k2 <= 0.0 {
        return 0.0;
    }
    let ratio = ((gamma + 1.0) * k2 + 2.0) / ((gamma - 1.0) * k2 + 2.0);
    sin * sin * (1.0 + ratio * math::ln(0.5 * (gamma + 1.0) + 1.0 / k2))
}

/// The local-inclination law at one Mach number: what [`Law::cp`] needs,
/// formed once per force evaluation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Law {
    mach: f64,
    gamma: f64,
    cp_max: f64,
    /// sin θ where the blend to Newtonian starts and ends.
    blend: (f64, f64),
}

impl Law {
    /// The law at Mach `mach` (≥ 1), ratio of specific heats `gamma`, and
    /// stagnation pressure coefficient `cp_max`.
    pub fn new(mach: f64, gamma: f64, cp_max: f64) -> Self {
        let d = detachment_deg(mach) * math::PI / 180.0;
        let lo = (d - BLEND_DEG * math::PI / 180.0).max(0.0);
        Law { mach, gamma, cp_max, blend: (math::sin(lo), math::sin(d)) }
    }

    /// The tangent cone's weight at inclination `sin`: 1 below the blend,
    /// 0 from detachment, smoothstep between.
    pub fn attached(&self, sin: f64) -> f64 {
        let (lo, hi) = self.blend;
        let x = ((hi - sin) / (hi - lo).max(1e-12)).clamp(0.0, 1.0);
        x * x * (3.0 - 2.0 * x)
    }

    /// Newtonian's and the tangent cone's pressure coefficients at
    /// inclination `sin` (> 0), and the tangent cone's weight.
    fn parts(&self, sin: f64) -> (f64, f64, f64) {
        let newton = self.cp_max * sin * sin;
        let w = self.attached(sin);
        let tc = if w > 0.0 { tangent_cone(sin, self.mach, self.gamma) } else { newton };
        (newton, tc, w)
    }

    /// The pressure coefficient on a surface at inclination `sin` (sin θ)
    /// behind a sharp nose.
    pub fn cp(&self, sin: f64) -> f64 {
        if sin <= 0.0 {
            return 0.0;
        }
        let (newton, tc, w) = self.parts(sin);
        newton + (tc - newton) * w
    }
}

/// The nose's bluntness at flow direction `d`: over the exposed cells
/// facing the flow within [`NOSE_DEPTH`] projected radii of the most
/// upstream one (each weighted by its projected area, tapered linearly to
/// nothing at that depth), the mean of how far past detachment each is
/// inclined, (sin θ − sin θ_d)/(1 − sin θ_d) held to 0..1. Zero when
/// nothing faces the flow.
pub fn bluntness(cells: &[CellGeometry], d: DVec3, law: &Law, f: impl Fn(usize) -> f64) -> f64 {
    let (mut front, mut area) = (f64::NEG_INFINITY, 0.0);
    for (i, c) in cells.iter().enumerate() {
        let sin = c.sin_to(d);
        let w = c.area * f(i);
        if sin > 0.0 && w > 0.0 {
            front = front.max(-c.centroid.dot(d));
            area += w * sin;
        }
    }
    let depth = NOSE_DEPTH * (area / math::PI).sqrt();
    if area <= 0.0 || depth <= 0.0 {
        return 0.0;
    }
    let (mut blunt, mut all) = (0.0, 0.0);
    for (i, c) in cells.iter().enumerate() {
        let sin = c.sin_to(d);
        let w = c.area * f(i);
        let t = 1.0 - (front + c.centroid.dot(d)) / depth;
        if sin > 0.0 && w > 0.0 && t > 0.0 {
            let p = t * w * sin;
            let hi = law.blend.1;
            blunt += p * ((sin - hi) / (1.0 - hi).max(1e-12)).clamp(0.0, 1.0);
            all += p;
        }
    }
    if all > 0.0 {
        blunt / all
    } else {
        0.0
    }
}

/// The tangent cone's share of the law behind a nose of bluntness `b`: 1
/// for a sharp nose, smoothstep to 0 at [`BLUNT`].
pub fn sharpness(b: f64) -> f64 {
    let x = (1.0 - b / BLUNT).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// The pressure force and moment (about the craft origin) per unit q of
/// the law over the cells, at flow direction `d`, each cell weighted by
/// its exposure `f(i)`: at its mean inclination, along its vector area
/// (as [`super::bake::direction_sums`]), the tangent cone weighted by the
/// nose's [`sharpness`].
pub fn sums(cells: &[CellGeometry], d: DVec3, law: &Law, f: impl Fn(usize) -> f64) -> (DVec3, DVec3) {
    let sharp = sharpness(bluntness(cells, d, law, &f));
    // Newtonian's force, and the tangent cone's excess over it.
    let (mut force, mut moment) = (DVec3::ZERO, DVec3::ZERO);
    let (mut excess, mut excess_moment) = (DVec3::ZERO, DVec3::ZERO);
    for (i, c) in cells.iter().enumerate() {
        let sin = c.sin_to(d);
        if sin <= 0.0 {
            continue;
        }
        let w = c.area * f(i);
        if w <= 0.0 {
            continue;
        }
        let (newton, tc, wt) = law.parts(sin);
        let n = c.mean_normal() * w;
        force -= n * newton;
        moment -= c.centroid.cross(n) * newton;
        if wt > 0.0 {
            let e = n * ((tc - newton) * wt);
            excess -= e;
            excess_moment -= c.centroid.cross(e);
        }
    }
    (force + excess * sharp, moment + excess_moment * sharp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_law_is_the_tangent_cone_then_newtonian() {
        // Rasmussen's form at a 10° cone: 0.1060 at Mach 2 (Taylor-Maccoll
        // 0.1045), and its M → ∞ limit 2.094·sin²δ (γ 1.4).
        let s = math::sin(10.0 * math::PI / 180.0);
        assert!((tangent_cone(s, 2.0, 1.4) - 0.1060).abs() < 5e-4, "{}", tangent_cone(s, 2.0, 1.4));
        let inf = 1.0 + 6.0 * math::ln(1.2);
        assert!((tangent_cone(s, 1e6, 1.4) / (s * s) - inf).abs() < 1e-6);
        // The detachment table: Mach 2's 40.69°, held past Mach 20.
        assert_eq!(detachment_deg(2.0), 40.69);
        assert_eq!(detachment_deg(50.0), 57.48);
        assert!((detachment_deg(2.25) - 0.5 * (40.69 + 46.12)).abs() < 1e-12);
        // Below the blend the tangent cone, past detachment Newtonian, and
        // continuous across both ends.
        let law = Law::new(2.0, 1.4, 1.657);
        assert_eq!(law.cp(s), tangent_cone(s, 2.0, 1.4));
        let past = math::sin(50.0 * math::PI / 180.0);
        assert_eq!(law.cp(past), 1.657 * past * past);
        for edge in [law.blend.0, law.blend.1] {
            assert!((law.cp(edge - 1e-9) - law.cp(edge + 1e-9)).abs() < 1e-6, "{edge}");
        }
        assert_eq!(law.cp(0.0), 0.0);
        assert_eq!(law.cp(-0.3), 0.0);
        // Sharpness: whole for a sharp nose, none from BLUNT, continuous.
        assert_eq!(sharpness(0.0), 1.0);
        assert_eq!(sharpness(BLUNT), 0.0);
        assert_eq!(sharpness(1.0), 0.0);
        assert!((sharpness(0.5 * BLUNT) - 0.5).abs() < 1e-12);
    }
}
