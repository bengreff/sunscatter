//! A liquid engine's thrust chamber by law (part-laws 4; D138): its
//! contour from the designer's throat radius, contraction ratio,
//! characteristic length L*, convergence angle, area ratio and bell, and its
//! walls from pressure and temperature. A gas generator is the same chamber
//! without a nozzle (`laws::Law::GasGenerator`).
//!
//! Performance is not here: thrust, Isp and c* come through the engine
//! boundary (`sim::net::engine`, D139), which reads this contour and the
//! design's chamber pressure and mixture ratio as plain parameters.

use super::laws::{self, Governs, Wall};
use crate::materials::Material;
use crate::math::{self, PI, TAU};

/// The throat's downstream arc over the throat radius (Rao; Huzel and Huang,
/// *Modern Engineering for Design of Liquid-Propellant Rocket Engines*, ch. 4).
pub const THROAT_ARC: f64 = 0.382;
/// The reference cone's half-angle a bell's length is a fraction of (15°).
pub const REFERENCE_CONE: f64 = 15.0 * PI / 180.0;
/// Points on the throat arc and on the bell when the contour is drawn.
const ARC_POINTS: usize = 8;
const BELL_POINTS: usize = 48;

/// The designer's chamber and nozzle choices (lengths in m, angles in rad).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Design {
    pub throat_radius: f64,
    /// Chamber over throat area, A_c/A_t.
    pub contraction_ratio: f64,
    /// Chamber volume (to the throat) over throat area, V_c/A_t.
    pub l_star: f64,
    /// The convergent cone's half-angle.
    pub convergent_angle: f64,
    /// Exit over throat area, A_e/A_t; 0 for no nozzle (a gas generator).
    pub area_ratio: f64,
    /// The bell's length over the 15° reference cone's (1 with equal angles:
    /// that cone).
    pub bell_fraction: f64,
    /// The bell's wall angle where it leaves the throat arc, θn.
    pub bell_entry: f64,
    /// The bell's wall angle at the exit, θe.
    pub bell_exit: f64,
}

/// The chamber's contour: radii and lengths (m) and the wall's points, (x
/// from the injector face toward the exit, r), from the face to the exit.
#[derive(Clone, Debug, PartialEq)]
pub struct Contour {
    pub chamber_radius: f64,
    pub throat_radius: f64,
    pub exit_radius: f64,
    /// The cylindrical length from the injector face to the convergent cone.
    pub chamber_length: f64,
    pub convergent_length: f64,
    /// From the throat to the exit.
    pub nozzle_length: f64,
    /// The chamber volume to the throat (m³): L*·A_t.
    pub volume: f64,
    pub points: Vec<(f64, f64)>,
    /// The index in `points` of the throat.
    pub throat: usize,
}

impl Contour {
    /// The contour of a design. Fails when L* is too short to hold the
    /// convergent cone, or the bell's angles do not make a bell.
    pub fn of(d: &Design) -> Result<Contour, String> {
        let rt = d.throat_radius;
        let positive = [rt, d.contraction_ratio - 1.0, d.l_star, d.convergent_angle];
        if positive.iter().any(|x| !(x.is_finite() && *x > 0.0)) {
            return Err("needs a throat radius, a contraction ratio above 1, an L* and a convergence angle".into());
        }
        let rc = rt * math::sqrt_pos(d.contraction_ratio);
        let a_t = PI * rt * rt;
        let volume = d.l_star * a_t;
        let l_conv = (rc - rt) / math::tan(d.convergent_angle);
        let v_conv = PI / 3.0 * l_conv * (rc * rc + rc * rt + rt * rt);
        let l_cyl = (volume - v_conv) / (PI * rc * rc);
        if l_cyl < 0.0 {
            return Err(format!(
                "L* {} m holds {volume:.5} m³, less than the convergent cone's {v_conv:.5} m³: \
                 a longer L*, a smaller contraction ratio or a steeper convergence",
                d.l_star
            ));
        }
        let x_t = l_cyl + l_conv;
        let mut points = vec![(0.0, rc), (l_cyl, rc), (x_t, rt)];
        let throat = 2;
        if d.area_ratio <= 0.0 {
            return Ok(Contour {
                chamber_radius: rc,
                throat_radius: rt,
                exit_radius: rt,
                chamber_length: l_cyl,
                convergent_length: l_conv,
                nozzle_length: 0.0,
                volume,
                points,
                throat,
            });
        }
        if d.area_ratio <= 1.0 {
            return Err(format!("area ratio {} must be above 1", d.area_ratio));
        }
        let (tn, te) = (d.bell_entry, d.bell_exit);
        let bell = tn > 0.0 && te >= 0.0 && te <= tn && tn < PI / 2.0 && d.bell_fraction > 0.0;
        if !bell {
            return Err("the bell needs 0 ≤ exit angle ≤ entry angle < 90° and a length fraction".into());
        }
        let re = rt * math::sqrt_pos(d.area_ratio);
        let ra = THROAT_ARC * rt;
        // The bell's length: a fraction of the 15° cone's from the throat,
        // with the throat arc (Huzel and Huang, eq. 4-7).
        let l_n =
            d.bell_fraction * (re - rt + ra * (1.0 / math::cos(REFERENCE_CONE) - 1.0)) / math::tan(REFERENCE_CONE);
        for i in 1..=ARC_POINTS {
            let a = tn * i as f64 / ARC_POINTS as f64;
            points.push((x_t + ra * math::sin(a), rt + ra * (1.0 - math::cos(a))));
        }
        let (xn, rn) = points[points.len() - 1];
        let (xe, ree) = (x_t + l_n, re);
        if xe <= xn || ree <= rn {
            return Err(format!("the bell ({l_n:.3} m) is shorter than its throat arc"));
        }
        // A quadratic Bézier from N to E, tangent to θn at N and θe at E
        // (Rao's thrust-optimised parabola); equal angles: a straight cone.
        let (m1, m2) = (math::tan(tn), math::tan(te));
        let q = if (m1 - m2).abs() < 1e-12 {
            None
        } else {
            let xq = (ree - rn + m1 * xn - m2 * xe) / (m1 - m2);
            Some((xq, rn + m1 * (xq - xn)))
        };
        match q {
            Some((xq, rq)) if xq > xn && xq < xe => {
                for i in 1..=BELL_POINTS {
                    let t = i as f64 / BELL_POINTS as f64;
                    let (a, b, c) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
                    points.push((a * xn + b * xq + c * xe, a * rn + b * rq + c * ree));
                }
            }
            None => points.push((xe, ree)),
            Some(_) => {
                return Err(format!(
                    "a bell from {:.1}° to {:.1}° does not fit {l_n:.3} m to an exit of {re:.3} m",
                    tn.to_degrees(),
                    te.to_degrees()
                ))
            }
        }
        Ok(Contour {
            chamber_radius: rc,
            throat_radius: rt,
            exit_radius: re,
            chamber_length: l_cyl,
            convergent_length: l_conv,
            nozzle_length: l_n,
            volume,
            points,
            throat,
        })
    }

    /// The throat's x (m from the injector face).
    pub fn throat_x(&self) -> f64 {
        self.points[self.throat].0
    }

    /// The wall's bands (x0, r0, x1, r1) between x `from` and `to`, the
    /// contour cut where it crosses them.
    pub fn bands(&self, from: f64, to: f64) -> Vec<(f64, f64, f64, f64)> {
        let mut out = Vec::new();
        for w in self.points.windows(2) {
            let ((x0, r0), (x1, r1)) = (w[0], w[1]);
            let (a, b) = (x0.max(from), x1.min(to));
            if b <= a || x1 <= x0 {
                continue;
            }
            let at = |x: f64| r0 + (r1 - r0) * (x - x0) / (x1 - x0);
            out.push((a, at(a), b, at(b)));
        }
        out
    }

    /// The wall's radius (m) at `x` (held at the ends).
    pub fn radius_at(&self, x: f64) -> f64 {
        for w in self.points.windows(2) {
            let ((x0, r0), (x1, r1)) = (w[0], w[1]);
            if x <= x1 && x1 > x0 {
                return r0 + (r1 - r0) * ((x - x0) / (x1 - x0)).clamp(0.0, 1.0);
            }
        }
        self.points[self.points.len() - 1].1
    }

    /// The x (m) where the nozzle reaches the area ratio `eps` (the exit's
    /// x past the exit's area ratio, the throat's below 1).
    pub fn x_at_area_ratio(&self, eps: f64) -> f64 {
        let r = self.throat_radius * math::sqrt_pos(eps.max(1.0));
        let after = &self.points[self.throat..];
        for w in after.windows(2) {
            let ((x0, r0), (x1, r1)) = (w[0], w[1]);
            if r <= r1 && r1 > r0 {
                return x0 + (x1 - x0) * (r - r0) / (r1 - r0);
            }
        }
        self.points[self.points.len() - 1].0
    }
}

/// A frustum band's lateral area.
pub fn band_area((x0, r0, x1, r1): (f64, f64, f64, f64)) -> f64 {
    PI * (r0 + r1) * math::sqrt_pos((x1 - x0) * (x1 - x0) + (r1 - r0) * (r1 - r0))
}

/// A chamber wall's layers: a hot layer (a regenerative liner or an
/// ablator) that carries no load, the lands between coolant channels, and
/// a structural shell holding `pressure` at its design temperature.
#[derive(Clone, Copy, Debug)]
pub struct Layers<'a> {
    /// The liner or ablator and its thickness (m); none for a radiative wall.
    pub hot: Option<(&'a Material, f64)>,
    /// Coolant channel height (m) and the lands' share of the circumference.
    pub channel_height: f64,
    pub land_fraction: f64,
    pub structure: &'a Material,
    /// The structure's design temperature (K): its strength is taken there.
    pub structure_k: f64,
    pub sf: f64,
    pub min_gauge: f64,
}

impl Layers<'_> {
    /// The structural shell at inner radius `r` holding `p` (Pa): hoop
    /// stress at the material's ultimate strength at its temperature, never
    /// below gauge; at the radius outside the hot layer and the channels.
    pub fn structure(&self, r: f64, p: f64) -> Wall {
        let sigma = self.structure.strength_at(self.structure_k).1;
        let outer = r + self.hot.map_or(0.0, |h| h.1) + self.channel_height;
        laws::wall(laws::hoop_thickness(p, outer, self.sf, sigma), 0.0, self.min_gauge)
    }

    /// The wall's mass per area (kg/m²) at radius `r` holding `p`, and the
    /// structural wall.
    pub fn areal_mass(&self, r: f64, p: f64) -> (f64, Wall) {
        let w = self.structure(r, p);
        let hot = self.hot.map_or(0.0, |(m, t)| m.density * (t + self.land_fraction * self.channel_height));
        (hot + w.t * self.structure.density, w)
    }

    /// The mass (kg) of the wall over `bands` holding `p(x)` (Pa), and the
    /// thickest structural wall among them.
    pub fn mass(&self, bands: &[(f64, f64, f64, f64)], p: impl Fn(f64) -> f64) -> (f64, Wall) {
        let mut thickest = Wall { t: 0.0, governs: Governs::MinGauge };
        let mut m = 0.0;
        for &b in bands {
            let (x, r) = (0.5 * (b.0 + b.2), b.1.max(b.3));
            let (areal, w) = self.areal_mass(r, p(x));
            m += areal * band_area(b);
            if w.t > thickest.t {
                thickest = w;
            }
        }
        (m, thickest)
    }
}

/// An injector: a flat plate clamped at the chamber's radius `a` under the
/// manifold pressure `p` (Pa) with nothing in the chamber (a start or a
/// shutdown), σ = 3·p·a²/(4·t²) at its edge (Roark, *Formulas for Stress and
/// Strain*, table 11.2, case 10b), and a hemispherical manifold dome over it
/// at the same pressure. Its plate and dome walls (m) and mass (kg).
pub fn injector(a: f64, p: f64, sf: f64, m: &Material, min_gauge: f64) -> (Wall, Wall, f64) {
    let sigma = laws::ultimate(m);
    let plate = laws::wall(a * math::sqrt_pos(3.0 * sf * p / (4.0 * sigma)), 0.0, min_gauge);
    let dome = laws::wall(laws::sphere_thickness(p, a, sf, sigma), 0.0, min_gauge);
    let mass = (PI * a * a * plate.t + 2.0 * PI * a * a * dome.t) * m.density;
    (plate, dome, mass)
}

/// A regenerative jacket's milled channels, as the designer sizes them at
/// the throat (part-laws 4.11): their depth, width there and count, and the
/// fuel's design velocity in them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Channels {
    pub height: f64,
    pub width: f64,
    pub count: f64,
    pub velocity: f64,
}

/// The fewest channels a jacket has (the jacket model's floor).
pub const MIN_CHANNELS: f64 = 8.0;

/// The channels that carry the coolant's design flow `m_fuel` (kg/s) of
/// density `rho` (kg/m³) past the throat at `velocity` (m/s) (part-laws
/// 4.11): the flow area A = ṁ/(ρ·v) spread round the circumference behind
/// the liner, C = (1 − land)·2π·(r_t + liner), so every channel is A/C deep;
/// `aspect` times deeper than wide, N = C·aspect/depth of them (whole, at
/// least [`MIN_CHANNELS`]; the width then C/N). The depth does not depend on
/// the aspect: a deep narrow channel and a square one carry the same flow at
/// the same speed, the narrow ones wetting more wall (their fins).
pub fn channels(m_fuel: f64, rho: f64, velocity: f64, r_t: f64, liner: f64, land: f64, aspect: f64) -> Channels {
    let c = (1.0 - land) * TAU * (r_t + liner);
    let height = m_fuel / (rho * velocity) / c;
    let count = (c * aspect / height).floor().max(MIN_CHANNELS);
    let width = c / count;
    Channels { height, width, count, velocity }
}

/// The gas pressure on a nozzle's wall at area ratio `eps` past the throat,
/// bounded above by Pc/ε (an isentropic expansion falls faster for any γ
/// above 1 past ε ≈ 1.1: at γ = 1.2 and ε = 2, p/Pc is 0.09 against 0.5),
/// so a wall sized to it is on the safe side. Pc before the throat.
pub fn wall_pressure(pc: f64, eps: f64) -> f64 {
    if eps <= 1.0 {
        pc
    } else {
        pc / eps
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::materials::materials;

    fn close(a: f64, b: f64, rel: f64) -> bool {
        (a - b).abs() <= rel * b.abs().max(1e-300)
    }

    fn design() -> Design {
        Design {
            throat_radius: 0.06,
            contraction_ratio: 3.0,
            l_star: 1.1,
            convergent_angle: 30f64.to_radians(),
            area_ratio: 16.0,
            bell_fraction: 0.8,
            bell_entry: 27f64.to_radians(),
            bell_exit: 10f64.to_radians(),
        }
    }

    /// The contour by hand (part-laws 4.1): the radii from the area ratios,
    /// the volume L*·A_t split between the cylinder and the cone, the bell's
    /// length from the 15° cone, its end at the exit and tangent there.
    #[test]
    fn contour_by_hand() {
        let c = Contour::of(&design()).unwrap();
        let (rt, rc, re) = (0.06, 0.06 * 3f64.sqrt(), 0.06 * 4.0);
        assert!(close(c.chamber_radius, rc, 1e-12) && close(c.exit_radius, re, 1e-12));
        let l_conv = (rc - rt) / 30f64.to_radians().tan();
        let v_conv = PI / 3.0 * l_conv * (rc * rc + rc * rt + rt * rt);
        assert!(close(c.convergent_length, l_conv, 1e-12));
        assert!(close(c.chamber_length, (1.1 * PI * rt * rt - v_conv) / (PI * rc * rc), 1e-12));
        assert!(close(c.volume, 1.1 * PI * rt * rt, 1e-12));
        let l_n = 0.8 * (re - rt + 0.382 * rt * (1.0 / 15f64.to_radians().cos() - 1.0)) / 15f64.to_radians().tan();
        assert!(close(c.nozzle_length, l_n, 1e-12), "{} vs {l_n}", c.nozzle_length);
        let (xe, r_end) = c.points[c.points.len() - 1];
        assert!(close(xe, c.throat_x() + l_n, 1e-12) && close(r_end, re, 1e-12));
        // The wall leaves the arc at θn and meets the exit at θe.
        let n = c.points.len();
        let slope = |i: usize| (c.points[i].1 - c.points[i - 1].1) / (c.points[i].0 - c.points[i - 1].0);
        assert!((slope(n - 1).atan().to_degrees() - 10.0).abs() < 0.5, "{}", slope(n - 1).atan().to_degrees());
        assert!((slope(c.throat + ARC_POINTS + 1).atan().to_degrees() - 27.0).abs() < 1.0);
        // The radius never falls past the throat; the bands cover the wall.
        assert!(c.points[c.throat..].windows(2).all(|w| w[1].1 >= w[0].1 && w[1].0 > w[0].0));
        let at = c.x_at_area_ratio(4.0);
        assert!(at > c.throat_x() && at < xe, "{at}");
        let bands = c.bands(0.0, f64::INFINITY);
        let cyl = 2.0 * PI * rc * c.chamber_length;
        let cone = PI * (rc + rt) * ((rc - rt).powi(2) + l_conv * l_conv).sqrt();
        let total: f64 = bands.iter().map(|&b| band_area(b)).sum();
        let straight = PI * (rt + re) * ((re - rt).powi(2) + l_n * l_n).sqrt();
        assert!(total > cyl + cone + straight, "a bell bulges past its straight cone: {total}");
        assert!(total < cyl + cone + straight * 1.1, "{total}");
        // Too short an L*, and a bell that cannot be drawn, are refused.
        assert!(Contour::of(&Design { l_star: 0.05, ..design() }).unwrap_err().contains("L*"));
        assert!(Contour::of(&Design { bell_exit: 30f64.to_radians(), ..design() }).is_err());
        // A gas generator: no nozzle, the contour ends at the throat.
        let g = Contour::of(&Design { area_ratio: 0.0, ..design() }).unwrap();
        assert_eq!((g.points.len(), g.nozzle_length, g.exit_radius), (3, 0.0, rt));
    }

    /// The walls: hoop stress at the structure's strength at its temperature
    /// outside the hot layer; the hot layer and lands by their volume; the
    /// injector plate's √(3·sf·p/(4σ))·a; the nozzle's pressure bound.
    #[test]
    fn walls_by_hand() {
        let m = materials();
        let (cu, inco) = (m.get("copper-narloy-z").unwrap(), m.get("inconel-718").unwrap());
        let l = Layers {
            hot: Some((cu, 0.001)),
            channel_height: 0.003,
            land_fraction: 0.4,
            structure: inco,
            structure_k: 811.0,
            sf: 1.4,
            min_gauge: 0.0005,
        };
        let (r, p) = (0.1, 7.5e6);
        let sigma = inco.strength_at(811.0).1;
        assert_eq!(sigma, 1150.0e6, "the table's 811 K point");
        let t = 1.4 * p * (r + 0.004) / sigma;
        let (areal, w) = l.areal_mass(r, p);
        assert!(close(w.t, t, 1e-12) && w.governs == Governs::Pressure);
        assert!(close(areal, cu.density * (0.001 + 0.4 * 0.003) + t * inco.density, 1e-12));
        // A hotter structure is weaker, so thicker.
        let hot = Layers { structure_k: 1144.0, ..l };
        assert!(hot.structure(r, p).t > w.t * 2.0);
        // A radiative wall: no hot layer, at gauge under low pressure.
        let rad = Layers { hot: None, channel_height: 0.0, land_fraction: 0.0, ..l };
        assert_eq!(rad.structure(r, 1.0e3).governs, Governs::MinGauge);
        let (plate, dome, mass) = injector(0.1, 6.0e6, 1.4, inco, 0.0005);
        let s = laws::ultimate(inco);
        assert!(close(plate.t, 0.1 * (3.0 * 1.4 * 6.0e6 / (4.0 * s)).sqrt(), 1e-12));
        let membrane = 1.4 * 6.0e6 * 0.1 / (2.0 * s);
        assert!(membrane < 0.0005 && dome == Wall { t: 0.0005, governs: Governs::MinGauge }, "{dome:?}");
        assert!(close(mass, (PI * 0.01 * plate.t + 2.0 * PI * 0.01 * dome.t) * inco.density, 1e-12));
        let cases = [(0.5, 5.0e6), (1.0, 5.0e6), (2.0, 2.5e6), (50.0, 1.0e5)];
        for (eps, want) in cases {
            assert_eq!(wall_pressure(5.0e6, eps), want, "ε {eps}");
        }
    }

    /// The channels by hand (part-laws 4.11): their depth is the flow area
    /// over the circumference behind the liner whatever their shape; four
    /// times deeper than wide is four times as many; a flood through a
    /// small throat keeps the floor of eight.
    #[test]
    fn channels_by_hand() {
        let (m, rho, v, rt, liner, land) = (10.0, 800.0, 20.0, 0.05, 0.001, 0.4);
        let c = 0.6 * TAU * 0.051;
        let square = channels(m, rho, v, rt, liner, land, 1.0);
        let deep = channels(m, rho, v, rt, liner, land, 4.0);
        let h = m / (rho * v) / c;
        assert!((square.height - h).abs() < 1e-15 && (deep.height - h).abs() < 1e-15);
        assert_eq!((square.count, deep.count), ((c / h).floor(), (4.0 * c / h).floor()));
        assert!((deep.width - c / deep.count).abs() < 1e-15 && deep.velocity == v);
        assert_eq!(channels(1.0e4, rho, v, rt, liner, land, 1.0).count, MIN_CHANNELS);
    }
}
