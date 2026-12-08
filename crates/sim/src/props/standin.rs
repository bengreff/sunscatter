//! Stand-in gas tables for gas generators (answer 48; D139): published
//! fuel-rich gas properties against mixture ratio, where CEA's equilibrium
//! does not describe the gas (`data/tables/gas_generator.ron`, its source in
//! the file).
//!
//! Interpolation is a C1 cubic Hermite through the published points with
//! Catmull-Rom slopes on the uneven nodes, so Newton sees no kinks (network
//! laws must be smooth: network-solvers.md 17.4). Outside the range each
//! property goes on along its end slope for one span, then is held.

use serde::Deserialize;

/// The gas a gas generator makes at one mixture ratio.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GgGas {
    /// Temperature (K).
    pub t: f64,
    /// Specific heat at constant pressure (J/(kg·K)).
    pub cp: f64,
    pub gamma: f64,
    /// Gas constant (J/(kg·K)).
    pub r: f64,
}

#[derive(Clone, Debug, Deserialize)]
struct File {
    oxidizer: String,
    fuel: String,
    rows: Vec<(f64, f64, f64, f64, f64)>,
}

/// One propellant pair's stand-in table.
#[derive(Clone, Debug, PartialEq)]
pub struct GgTable {
    pub oxidizer: String,
    pub fuel: String,
    /// Mixture ratios (rising) and, per row, (T, cp, γ, R).
    of: Vec<f64>,
    v: Vec<[f64; 4]>,
}

impl GgTable {
    /// Reads `gas_generator.ron` (one table per file).
    pub fn parse(text: &str) -> Result<GgTable, String> {
        let f: File = ron::from_str(text).map_err(|e| format!("gas generator table: {e}"))?;
        if f.rows.len() < 3 || f.rows.windows(2).any(|w| w[1].0 <= w[0].0) {
            return Err("gas generator table: at least three rows with rising mixture ratios".into());
        }
        Ok(GgTable {
            oxidizer: f.oxidizer,
            fuel: f.fuel,
            of: f.rows.iter().map(|r| r.0).collect(),
            v: f.rows.iter().map(|r| [r.1, r.2, r.3, r.4]).collect(),
        })
    }

    /// The mixture ratio range the table covers.
    pub fn range(&self) -> (f64, f64) {
        (self.of[0], self.of[self.of.len() - 1])
    }

    /// The gas at mixture ratio `of`.
    pub fn gas(&self, of: f64) -> GgGas {
        let n = self.of.len();
        let (lo, hi) = self.range();
        // Beyond the ends: the end slope for one span, then held.
        let edge = |i: usize, j: usize, x: f64| {
            let span = self.of[j] - self.of[i];
            let d = (x - self.of[i]).clamp(-span.abs(), span.abs());
            let k = self.slope(i);
            [0, 1, 2, 3].map(|p| self.v[i][p] + k[p] * d)
        };
        let v = if of <= lo {
            edge(0, 1, of)
        } else if of >= hi {
            edge(n - 1, n - 2, of)
        } else {
            let mut i = 0;
            while i + 2 < n && of >= self.of[i + 1] {
                i += 1;
            }
            let h = self.of[i + 1] - self.of[i];
            let t = (of - self.of[i]) / h;
            let (t2, t3) = (t * t, t * t * t);
            let (h00, h10, h01, h11) = (2.0 * t3 - 3.0 * t2 + 1.0, t3 - 2.0 * t2 + t, -2.0 * t3 + 3.0 * t2, t3 - t2);
            let (k0, k1) = (self.slope(i), self.slope(i + 1));
            [0, 1, 2, 3].map(|p| h00 * self.v[i][p] + h10 * h * k0[p] + h01 * self.v[i + 1][p] + h11 * h * k1[p])
        };
        GgGas { t: v[0], cp: v[1], gamma: v[2], r: v[3] }
    }

    /// Node `i`'s slopes: centred differences inside, one-sided at the ends.
    fn slope(&self, i: usize) -> [f64; 4] {
        let n = self.of.len();
        let (a, b) = match i {
            0 => (0, 1),
            _ if i == n - 1 => (n - 2, n - 1),
            _ => (i - 1, i + 1),
        };
        let dx = self.of[b] - self.of[a];
        [0, 1, 2, 3].map(|p| (self.v[b][p] - self.v[a][p]) / dx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The published points are met; between them the cubic is continuous
    /// with a continuous slope; beyond the ends one span of slope, then held.
    #[test]
    fn stand_in_table() {
        let text = std::fs::read_to_string(super::super::Props::default_dir().join("gas_generator.ron")).unwrap();
        let t = GgTable::parse(&text).unwrap();
        let g = t.gas(0.354);
        assert_eq!((g.t, g.cp, g.gamma, g.r), (949.8167, 2704.6728, 1.111, 262.29062223));
        // Continuity of value and slope across a node.
        let x = 0.390;
        let (a, b) = (t.gas(x - 1e-9), t.gas(x + 1e-9));
        assert!((a.t - b.t).abs() < 1e-5, "{} {}", a.t, b.t);
        let s = |x: f64| (t.gas(x + 1e-6).t - t.gas(x - 1e-6).t) / 2e-6;
        assert!((s(x - 1e-4) - s(x + 1e-4)).abs() < 50.0, "{} {}", s(x - 1e-4), s(x + 1e-4));
        // Held beyond one span.
        assert_eq!(t.gas(0.1), t.gas(0.2));
        assert!(t.gas(0.296).t < 866.4833 && t.gas(0.296).t > 830.0);
        // c* of the published gas at O/F 0.35, √(γRT)/Γ; by hand with γ 1.110,
        // R 260.2 and T 943 K: √(272,400)/0.6301 = 828 m/s.
        let g = t.gas(0.35);
        let gam = g.gamma;
        let big = crate::math::sqrt_pos(gam) * crate::math::pow(2.0 / (gam + 1.0), (gam + 1.0) / (2.0 * (gam - 1.0)));
        let cstar = crate::math::sqrt_pos(gam * g.r * g.t) / big;
        assert!((cstar - 828.0).abs() < 3.0, "{cstar}");
    }
}
