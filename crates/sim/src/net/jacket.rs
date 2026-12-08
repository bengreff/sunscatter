//! The regenerative cooling jacket (D139, answer 58; network-solvers.md
//! 7.5, 17.11). Status: skeleton: its hydraulic drop from the engine's own
//! contour and channels, lumped into the chamber's fuel inlet; its heat at
//! the design point (Bartz on the hot gas, Dittus-Boelter in the channels,
//! the liner between), a readout. The wall's cells on the thermal network
//! and the heat on the network's state come next.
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
/// A hydrocarbon fuel's conductivity (W/(m·K), E: RP-1's published
/// 0.12-0.14; the tables hold none).
pub const FUEL_K: f64 = 0.12;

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
    /// Every channel's flow area together (m²), one channel's hydraulic
    /// diameter, width and height (m).
    pub area: f64,
    pub d_h: f64,
    pub width: f64,
    pub height: f64,
}

/// The jacket's stations from the injector face to `x_end` (the cooled
/// area ratio's station), with the channel count N: square channels at
/// the throat, N = (1 − land)·2π(r_t + liner)/h, at least 8.
pub fn stations(contour: &Contour, x_end: f64, ch: &Channels) -> (f64, Vec<Station>) {
    stations_of(contour, x_end, ch, None)
}

/// [`stations`] with the design's channel count when it states one (the
/// engine type derives it from the channels' depth over width, part-laws
/// 4.11), else square channels at the throat.
pub fn stations_of(contour: &Contour, x_end: f64, ch: &Channels, count: Option<f64>) -> (f64, Vec<Station>) {
    let circ = |r: f64| 2.0 * PI * (r + ch.liner);
    let square = || ((1.0 - ch.land) * circ(contour.throat_radius) / ch.height).floor().max(8.0);
    let n = count.filter(|n| *n >= 1.0).unwrap_or_else(square);
    let out = (contour.bands(0.0, x_end).into_iter())
        .map(|(x0, r0, x1, r1)| {
            let r = 0.5 * (r0 + r1);
            let w = (1.0 - ch.land) * circ(r) / n;
            let length = sqrt_pos((x1 - x0) * (x1 - x0) + (r1 - r0) * (r1 - r0));
            let (area, d_h) = (n * w * ch.height, 2.0 * w * ch.height / (w + ch.height));
            Station { x0, x1, r, length, area, d_h, width: w, height: ch.height }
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

/// The hot gas at the chamber at the design point (the combustion table's
/// frozen chamber state): Pc (Pa), c* (m/s), stagnation temperature (K), γ,
/// cₚ (J/(kg·K)), viscosity (Pa·s) and Prandtl number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hot {
    pub pc: f64,
    pub cstar: f64,
    pub t0: f64,
    pub gamma: f64,
    pub cp: f64,
    pub mu: f64,
    pub pr: f64,
}

impl Hot {
    /// The chamber's gas at Pc and O/F from a combustion table, with frozen
    /// transport for Bartz (E, as his correlation was fit): cₚ the frozen
    /// throat's (the chamber's composition), Pr by Eucken's 4γ/(9γ − 5) at
    /// the frozen γ = cₚ/(cₚ − R); μ, T₀ and γ_s the table's chamber values.
    pub fn of(table: &crate::props::combustion::Table, pc: f64, of: f64) -> Hot {
        use crate::props::combustion::{Model, CP, GAMMA, MOLAR_MASS, MU, T};
        let th = table.state(Model::FrozenThroat, pc, of, 0.0, 1.0);
        let cp = th.throat[CP];
        let r = 8.314_462_618 / th.chamber[MOLAR_MASS];
        let g = cp / (cp - r);
        Hot {
            pc,
            cstar: th.cstar,
            t0: th.chamber[T],
            gamma: th.chamber[GAMMA],
            cp,
            mu: th.chamber[MU],
            pr: 4.0 * g / (9.0 * g - 5.0),
        }
    }
}

/// The coolant: flow (kg/s), inlet temperature (K), cₚ (J/(kg·K)), density
/// (kg/m³), viscosity (Pa·s) and conductivity (W/(m·K)), held along the
/// jacket (E: its properties at the inlet).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coolant {
    pub mdot: f64,
    pub t_in: f64,
    pub cp: f64,
    pub rho: f64,
    pub mu: f64,
    pub k: f64,
}

/// One station's heat: the flux (W/m²), the hot and cold walls'
/// temperatures and the coolant's (K) there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StationHeat {
    pub x: f64,
    pub q: f64,
    pub t_hot: f64,
    pub t_cold: f64,
    pub t_coolant: f64,
}

/// The jacket's heat at the design point: per station (face to exit), the
/// heat into the coolant (W) and its outlet temperature (K).
#[derive(Clone, Debug, PartialEq)]
pub struct Heat {
    pub stations: Vec<StationHeat>,
    pub total: f64,
    pub t_out: f64,
}

/// The Mach number at area ratio `ar` (A/A_t ≥ 1) for γ: the subsonic or
/// supersonic root of the area-Mach relation (64 bisections).
pub fn mach(ar: f64, gamma: f64, supersonic: bool) -> f64 {
    let g1 = gamma - 1.0;
    let ratio = |m: f64| pow(2.0 / (gamma + 1.0) * (1.0 + 0.5 * g1 * m * m), (gamma + 1.0) / (2.0 * g1)) / m;
    let (mut lo, mut hi) = if supersonic { (1.0, 100.0) } else { (1e-6, 1.0) };
    for _ in 0..64 {
        let mid = 0.5 * (lo + hi);
        // Supersonic: the ratio rises with M; subsonic: it falls.
        if (ratio(mid) < ar) == supersonic {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

/// Bartz's hot-gas film coefficient (W/(m²·K); Huzel and Huang eq. 4-13, SI)
/// at area ratio `ar` and Mach `m`, the wall at `t_wall`: the throat's
/// diameter `d_t` and the throat's radius of curvature `r_c` (m).
pub fn bartz(hot: &Hot, d_t: f64, r_c: f64, ar: f64, m: f64, t_wall: f64) -> f64 {
    let k = 1.0 + 0.5 * (hot.gamma - 1.0) * m * m;
    let sigma = 1.0 / (pow(0.5 * t_wall / hot.t0 * k + 0.5, 0.68) * pow(k, 0.12));
    0.026 / pow(d_t, 0.2) * pow(hot.mu, 0.2) * hot.cp / pow(hot.pr, 0.6)
        * pow(hot.pc / hot.cstar, 0.8)
        * pow(d_t / r_c, 0.1)
        * pow(1.0 / ar, 0.9)
        * sigma
}

/// The jacket's heat at the design point (Bartz on the hot side; Dittus and
/// Boelter on the coolant's, its wetted perimeter per pitch over the hot
/// wall's counted with fins of efficiency 1, E; the liner's conduction
/// between): marching the coolant counterflow from the last station to the
/// face, each station's walls solved with four fixed passes (Bartz's
/// correction depends on the hot wall). `throat_x` divides the subsonic
/// stations from the supersonic; `r_t` the throat's radius, `r_c` its
/// curvature; `land` the lands' share; `liner` its thickness (m) and
/// conductivity (W/(m·K)).
#[allow(clippy::too_many_arguments)]
pub fn heat(
    stations: &[Station],
    throat_x: f64,
    r_t: f64,
    r_c: f64,
    land: f64,
    (liner, k_liner): (f64, f64),
    hot: &Hot,
    c: &Coolant,
) -> Heat {
    let mut t_cool = c.t_in;
    let mut out = vec![StationHeat { x: 0.0, q: 0.0, t_hot: 0.0, t_cold: 0.0, t_coolant: 0.0 }; stations.len()];
    let mut total = 0.0;
    for (i, s) in stations.iter().enumerate().rev() {
        let ar = (s.r / r_t) * (s.r / r_t);
        let m = mach(ar.max(1.0), hot.gamma, 0.5 * (s.x0 + s.x1) > throat_x);
        let k = 1.0 + 0.5 * (hot.gamma - 1.0) * m * m;
        let recovery = pow(hot.pr, 1.0 / 3.0);
        let t_aw = hot.t0 * (1.0 + recovery * (k - 1.0)) / k;
        // The coolant side: Dittus-Boelter in the channels, its wetted
        // perimeter per pitch over the hot wall's: (1 − land)(1 + 2h/w).
        let v = c.mdot / (c.rho * s.area);
        let re = c.rho * v * s.d_h / c.mu;
        let pr_c = c.cp * c.mu / c.k;
        let h_c = 0.023 * pow(re, 0.8) * pow(pr_c, 0.4) * c.k / s.d_h;
        let h_eff = h_c * (1.0 - land) * (1.0 + 2.0 * s.height / s.width);
        let mut t_hot = 0.5 * (t_aw + t_cool);
        let mut q = 0.0;
        for _ in 0..4 {
            let h_g = bartz(hot, 2.0 * r_t, r_c, ar.max(1.0), m, t_hot);
            q = (t_aw - t_cool) / (1.0 / h_g + liner / k_liner + 1.0 / h_eff);
            t_hot = t_aw - q / h_g;
        }
        let t_cold = t_cool + q / h_eff;
        let band = 2.0 * PI * s.r * s.length;
        total += q * band;
        out[i] = StationHeat { x: 0.5 * (s.x0 + s.x1), q, t_hot, t_cold, t_coolant: t_cool };
        t_cool += q * band / (c.mdot * c.cp);
    }
    Heat { stations: out, total, t_out: t_cool }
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
        let s = Station { x0: 0.0, x1: 0.1, r: 0.05, length: 0.1, area: 2e-4, d_h: 0.002, width: 0.002, height: 0.002 };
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

    /// Mach from the area ratio: NACA 1135's A/A* 1.6875 at M 2 (and its
    /// subsonic root 0.3722), 1 at the throat.
    #[test]
    fn mach_table() {
        assert!((mach(1.6875, 1.4, true) - 2.0).abs() < 1e-4);
        assert!((mach(1.6875, 1.4, false) - 0.3722).abs() < 2e-4, "{}", mach(1.6875, 1.4, false));
        assert!((mach(1.0, 1.4, true) - 1.0).abs() < 1e-6 && (mach(1.0, 1.4, false) - 1.0).abs() < 1e-6);
    }

    /// The 35 kN engine's jacket at its design point (4 MPa, O/F 2.3; the
    /// table's frozen chamber state; RP-1 at 290 K and 3.65 kg/s, its
    /// conductivity 0.12 W/(m·K), E; a 1 mm NARloy-Z liner, 295 W/(m·K)):
    /// the flux peaks at the throat; the heat the coolant takes is its
    /// temperature rise times its flow and cₚ.
    #[test]
    fn the_upper_stage_engines_jacket_heat() {
        use crate::props::Props;
        let props = Props::standard();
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
        let (_, st) = stations(&c, c.x_at_area_ratio(8.0), &Channels { height: 0.0025, land: 0.4, liner: 0.001 });
        let hot = Hot::of(props.combustion("oxygen", "rp-1").unwrap(), 4e6, 2.3);
        let rp1 = props.fluid("rp-1").unwrap();
        let liq = rp1.liquid(290.0, 6e6);
        let cool =
            Coolant { mdot: 12.05 / 3.3, t_in: 290.0, cp: liq.du_dt, rho: liq.rho, mu: rp1.sat(290.0).mu_l, k: 0.12 };
        let r_c = crate::craft_model::chamber::THROAT_ARC * 0.04;
        let h = heat(&st, c.throat_x(), 0.04, r_c, 0.4, (0.001, 295.0), &hot, &cool);
        let peak = h.stations.iter().max_by(|a, b| a.q.total_cmp(&b.q)).unwrap();
        let hottest = h.stations.iter().map(|s| s.t_hot).fold(0.0, f64::max);
        println!(
            "35 kN jacket heat: T0 {:.0} K, γ {:.3}, cp {:.0}, μ {:.2e}, Pr {:.3}; peak {:.1} MW/m² at x {:.4} m (throat {:.4}); \
             hot wall up to {hottest:.0} K; {:.2} MW into the coolant, {:.1} → {:.1} K",
            hot.t0,
            hot.gamma,
            hot.cp,
            hot.mu,
            hot.pr,
            peak.q / 1e6,
            peak.x,
            c.throat_x(),
            h.total / 1e6,
            cool.t_in,
            h.t_out
        );
        for s in h.stations.iter().step_by(4) {
            println!(
                "  x {:.3} m: {:.1} MW/m², hot wall {:.0} K, cold wall {:.0} K, coolant {:.0} K",
                s.x,
                s.q / 1e6,
                s.t_hot,
                s.t_cold,
                s.t_coolant
            );
        }
        assert!((peak.x - c.throat_x()).abs() < 0.03, "the flux peaks near the throat");
        assert!(peak.q > 5e6 && peak.q < 80e6, "{}", peak.q);
        assert!((h.total - cool.mdot * cool.cp * (h.t_out - cool.t_in)).abs() < 1e-9 * h.total);
    }
}
