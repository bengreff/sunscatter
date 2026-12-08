//! The regenerative cooling jacket (D139, answer 58; network-solvers.md
//! 7.5, 17.11). Status: skeleton: its hydraulic drop only, from the
//! engine's own contour and channels; Bartz's heat flux and the wall's cells
//! come next.
//!
//! The coolant (the fuel, E: a LOX/RP-1 engine cools with its fuel) runs
//! counterflow from the cooled area ratio's station to the injector face,
//! through N milled channels of the design's height in the liner, the lands
//! between them its `land_fraction` of the circumference. N is fixed along
//! the wall (E: square channels at the throat, the narrowest place), so the
//! channels widen with the radius. Each band of the contour is a station:
//! its channels' flow area, hydraulic diameter and wetted length along the
//! wall. The drop is Darcy's over every station (Haaland's friction factor
//! for the channels' roughness at the station's Reynolds number), plus the
//! inlet and outlet manifolds' losses, a dynamic head each at the
//! narrowest station (E).
//!
//! Until the engine type's netlist routes the fuel through a jacket element
//! (PARTS), the jacket is lumped into the chamber's fuel inlet: its drop is
//! quadratic in the flow at the design's Reynolds numbers, so it adds in
//! series with the injector's orifice (1/A² summed). The design point's
//! drop is reported in [`super::fluid::DesignPoint::jacket`].

use crate::craft_model::chamber::Contour;
use crate::math::{log10, pow, sqrt_pos, PI};

/// A milled channel's wall roughness (m, E: 1.6 µm, a milled copper
/// finish's Ra).
pub const ROUGHNESS: f64 = 1.6e-6;
/// Each manifold's loss in dynamic heads at the narrowest station (E: a
/// sharp turn into and out of the channels, 1-1.5).
pub const MANIFOLD_K: f64 = 1.5;

/// The jacket's channels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Channels {
    /// Channel height (m), the lands' share of the circumference, and the
    /// liner's thickness under the channels (m).
    pub height: f64,
    pub land: f64,
    pub liner: f64,
}

/// One station of the jacket: a band of the contour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Station {
    /// The band's x from the injector face (m), at its start and end.
    pub x0: f64,
    pub x1: f64,
    /// The wall's mean radius over the band (m).
    pub r: f64,
    /// The wetted length along the wall (m).
    pub length: f64,
    /// Every channel's flow area together (m²) and one channel's hydraulic
    /// diameter (m).
    pub area: f64,
    pub d_h: f64,
}

/// The jacket's stations from the injector face to `x_end` (the cooled
/// area ratio's station), with the channel count N: square channels at
/// the throat, N = (1 − land)·2π(r_t + liner)/h, at least 8.
pub fn stations(contour: &Contour, x_end: f64, ch: &Channels) -> (f64, Vec<Station>) {
    let circ = |r: f64| 2.0 * PI * (r + ch.liner);
    let n = ((1.0 - ch.land) * circ(contour.throat_radius) / ch.height).floor().max(8.0);
    let out = (contour.bands(0.0, x_end).into_iter())
        .map(|(x0, r0, x1, r1)| {
            let r = 0.5 * (r0 + r1);
            let w = (1.0 - ch.land) * circ(r) / n;
            let length = sqrt_pos((x1 - x0) * (x1 - x0) + (r1 - r0) * (r1 - r0));
            Station { x0, x1, r, length, area: n * w * ch.height, d_h: 2.0 * w * ch.height / (w + ch.height) }
        })
        .collect();
    (n, out)
}

/// The Darcy friction factor at Reynolds number `re` and relative roughness
/// `rr`: laminar 64/Re below 2,300, Haaland's above (within 2 % of
/// Colebrook). Read at the design point only, never inside Newton, so the
/// step at transition does no harm.
pub fn friction(re: f64, rr: f64) -> f64 {
    if re < 2300.0 {
        return 64.0 / re.max(1.0);
    }
    let lg = log10(pow(rr / 3.7, 1.11) + 6.9 / re);
    1.0 / (1.8 * lg * 1.8 * lg)
}

/// The jacket's drop (Pa) at coolant flow `mdot` (kg/s) of density `rho`
/// (kg/m³) and viscosity `mu` (Pa·s): Darcy over every station plus the two
/// manifolds' [`MANIFOLD_K`] dynamic heads at the narrowest station.
pub fn drop(stations: &[Station], mdot: f64, rho: f64, mu: f64) -> f64 {
    let mut dp = 0.0;
    let mut narrow = f64::INFINITY;
    for s in stations {
        let v = mdot / (rho * s.area);
        let re = rho * v * s.d_h / mu;
        dp += friction(re, ROUGHNESS / s.d_h) * s.length / s.d_h * 0.5 * rho * v * v;
        narrow = narrow.min(s.area);
    }
    if narrow.is_finite() {
        let v = mdot / (rho * narrow);
        dp += 2.0 * MANIFOLD_K * 0.5 * rho * v * v;
    }
    dp
}

/// The orifice area (m²) that drops `dp` at `mdot` of density `rho`:
/// ṁ = A·√(2ρΔp), the jacket's equivalent at its design point.
pub fn equivalent_area(mdot: f64, rho: f64, dp: f64) -> f64 {
    if dp > 0.0 {
        mdot / sqrt_pos(2.0 * rho * dp)
    } else {
        f64::INFINITY
    }
}

/// Two quadratic resistances in series (orifice areas, m²): 1/A² summed.
pub fn in_series(a: f64, b: f64) -> f64 {
    if !b.is_finite() {
        return a;
    }
    1.0 / sqrt_pos(1.0 / (a * a) + 1.0 / (b * b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft_model::chamber::Design;

    /// The friction factor against Moody's chart (Haaland within 2 % of
    /// Colebrook): smooth at Re 1e5, 0.0180; laminar 64/Re at Re 1,000.
    #[test]
    fn friction_table() {
        assert!((friction(1e5, 0.0) - 0.0180).abs() < 0.0004, "{}", friction(1e5, 0.0));
        assert!((friction(1e3, 0.0) - 0.064).abs() < 1e-12);
        assert!(friction(1e5, 1e-3) > friction(1e5, 0.0));
    }

    /// One straight band (a cylinder 0.1 m long at r 0.05 m) against Darcy by
    /// hand, the manifolds included; and the drop quadratic in the flow
    /// where the friction factor holds still.
    #[test]
    fn drop_table() {
        let s = Station { x0: 0.0, x1: 0.1, r: 0.05, length: 0.1, area: 2e-4, d_h: 0.002 };
        let (m, rho, mu) = (1.0, 800.0, 1.5e-3);
        let v = m / (rho * 2e-4);
        let re = rho * v * 0.002 / mu;
        let want = friction(re, ROUGHNESS / 0.002) * 0.1 / 0.002 * 0.5 * rho * v * v + 3.0 * 0.5 * rho * v * v;
        assert!((drop(&[s], m, rho, mu) - want).abs() < 1e-9 * want);
        let ratio = drop(&[s], 2.0, rho, mu) / drop(&[s], 1.0, rho, mu);
        // Less than 4: the friction factor falls as Re rises.
        assert!(ratio > 3.5 && ratio < 4.0, "{ratio}");
        // Series: equal areas give 1/√2 of one.
        assert!((in_series(1.0, 1.0) - 0.5f64.sqrt()).abs() < 1e-15 && in_series(1.0, f64::INFINITY) == 1.0);
    }

    /// The generic 35 kN upper-stage engine's jacket (engine-35kN-vac: r_t
    /// 40 mm, contraction 4, L* 1.1 m, cooled to ε 8, 2.5 mm channels with
    /// 40 % lands over a 1 mm liner): N = 61 channels; the stations run from
    /// the face to ε 8 and their flow area is least at the throat.
    #[test]
    fn the_upper_stage_engines_jacket() {
        let d = Design {
            throat_radius: 0.04,
            contraction_ratio: 4.0,
            l_star: 1.1,
            convergent_angle: 30f64.to_radians(),
            area_ratio: 100.0,
            bell_fraction: 0.8,
            bell_entry: 32f64.to_radians(),
            bell_exit: 7.5f64.to_radians(),
        };
        let c = Contour::of(&d).unwrap();
        let x_end = c.x_at_area_ratio(8.0);
        let (n, st) = stations(&c, x_end, &Channels { height: 0.0025, land: 0.4, liner: 0.001 });
        // N = floor(0.6 × 2π × 0.041 / 0.0025) = floor(61.8) = 61.
        assert_eq!(n, 61.0);
        let narrow = st.iter().fold(f64::INFINITY, |a, s| a.min(s.area));
        let at_throat = st.iter().min_by(|a, b| a.r.total_cmp(&b.r)).unwrap();
        assert_eq!(narrow, at_throat.area);
        assert!((st.last().unwrap().x1 - x_end).abs() < 1e-12 && st[0].x0 == 0.0);
        // 3.65 kg/s of RP-1 (12.05 kg/s at O/F 2.3) at 290 K.
        let dp = drop(&st, 12.05 / 3.3, 810.0, 1.9e-3);
        println!("35 kN jacket: {n} channels, {} stations to x {x_end:.4} m, drop {:.3} MPa", st.len(), dp / 1e6);
        assert!(dp > 0.1e6 && dp < 3.0e6, "{dp}");
    }
}
