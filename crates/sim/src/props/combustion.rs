//! The combustion table (network-solvers.md 7.1 and 14.4): thermochemistry
//! only, from NASA CEA 3.3.4, per propellant pair. The CEA placeholder behind
//! the engine boundary reads it (`sim::net::engine`); CRUCIBLE replaces it
//! later (interview answers 7, 45, 46).
//!
//! Axes: chamber pressure (log-spaced), mixture ratio O/F and the enthalpy
//! added to the reactants per kg of mixture Δh (inlet temperatures, regen
//! heating), for equilibrium and frozen-at-the-throat expansion. Per chamber
//! state: c* and, at fixed stations (0 the chamber, 1 the throat, −ε a
//! subsonic area ratio, +ε a supersonic one), T, p/Pc, molar mass, γₛ, vacuum
//! Isp (m/s), cₚ, μ and Pr. Interpolation: Catmull-Rom in ln Pc and O/F,
//! linear in Δh, linear in ln ε between supersonic stations (ln p/Pc too).

use super::read_values;
use crate::math::ln;
use serde::Deserialize;
use std::path::Path;

#[derive(Clone, Debug, Deserialize)]
pub struct Header {
    pub name: String,
    pub oxidizer: String,
    pub fuel: String,
    pub reactants: String,
    /// The reactants' reference temperatures (K): Δh = 0 there.
    pub ox_ref_t: f64,
    pub fuel_ref_t: f64,
    pub pc: Vec<f64>,
    pub of: Vec<f64>,
    pub dh: Vec<f64>,
    pub stations: Vec<f64>,
    pub models: Vec<String>,
    pub fields: Vec<String>,
    pub file: String,
    pub fnv: String,
    pub bytes: usize,
}

/// The expansion model (answer 47: equilibrium, frozen kept for checks).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Equilibrium = 0,
    FrozenThroat = 1,
}

/// A station's fields, in the table's order.
pub const T: usize = 0;
pub const P_OVER_PC: usize = 1;
pub const MOLAR_MASS: usize = 2;
pub const GAMMA: usize = 3;
pub const ISP_VAC: usize = 4;
pub const CP: usize = 5;
pub const MU: usize = 6;
pub const PR: usize = 7;
pub const FIELDS: usize = 8;

/// The thermochemistry of one chamber state.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Thermo {
    /// Ideal characteristic velocity (m/s).
    pub cstar: f64,
    pub chamber: [f64; FIELDS],
    pub throat: [f64; FIELDS],
    /// At the requested supersonic area ratio.
    pub exit: [f64; FIELDS],
}

#[derive(Clone, Debug)]
pub struct Table {
    pub header: Header,
    v: Vec<f64>,
    per: usize,
    /// (station index, ln ε) of the supersonic stations, the throat first.
    sup: Vec<(usize, f64)>,
}

/// Catmull-Rom weights on a uniform axis at coordinate `s` (in nodes), with
/// linear ghost nodes at the ends: (index of the first of 4, weights).
fn cr(s: f64, n: usize) -> ([isize; 4], [f64; 4]) {
    let i = (s.floor() as isize).clamp(0, n as isize - 2);
    let t = s - i as f64;
    let (t2, t3) = (t * t, t * t * t);
    let w = [
        0.5 * (-t3 + 2.0 * t2 - t),
        0.5 * (3.0 * t3 - 5.0 * t2 + 2.0),
        0.5 * (-3.0 * t3 + 4.0 * t2 + t),
        0.5 * (t3 - t2),
    ];
    ([i - 1, i, i + 1, i + 2], w)
}

impl Table {
    pub fn load(dir: &Path, header: Header) -> Result<Table, String> {
        let v = read_values(dir, &header.file, &header.fnv, header.bytes, true)?;
        let per = 1 + header.stations.len() * FIELDS;
        let n = header.models.len() * header.dh.len() * header.of.len() * header.pc.len() * per;
        if v.len() != n || header.fields.len() != FIELDS {
            return Err(format!("{}: {} values, expected {n}", header.file, v.len()));
        }
        if v.iter().any(|x| !x.is_finite()) {
            return Err(format!("{}: a chamber state did not converge", header.file));
        }
        let mut sup: Vec<(usize, f64)> =
            header.stations.iter().enumerate().filter(|(_, &e)| e >= 1.0).map(|(i, &e)| (i, ln(e))).collect();
        sup.sort_by(|a, b| a.1.total_cmp(&b.1));
        Ok(Table { header, v, per, sup })
    }

    /// One stored value, with linear ghost nodes beyond the O/F and Pc ends.
    fn node(&self, m: usize, d: usize, o: isize, p: isize, off: usize) -> f64 {
        let (no, np) = (self.header.of.len() as isize, self.header.pc.len() as isize);
        let at = |o: isize, p: isize| {
            let i = ((m * self.header.dh.len() + d) * no as usize + o as usize) * np as usize + p as usize;
            self.v[i * self.per + off]
        };
        let ghost = |o: isize, p: isize| -> f64 {
            let pc = |o: isize| {
                if p < 0 {
                    2.0 * at(o, 0) - at(o, 1)
                } else if p >= np {
                    2.0 * at(o, np - 1) - at(o, np - 2)
                } else {
                    at(o, p)
                }
            };
            if o < 0 {
                2.0 * pc(0) - pc(1)
            } else if o >= no {
                2.0 * pc(no - 1) - pc(no - 2)
            } else {
                pc(o)
            }
        };
        ghost(o, p)
    }

    /// The chamber state at (Pc Pa, O/F, Δh J/kg), its exit at area ratio `eps`.
    pub fn state(&self, model: Model, pc: f64, of: f64, dh: f64, eps: f64) -> Thermo {
        let h = &self.header;
        let lp0 = ln(h.pc[0]);
        let dlp = (ln(h.pc[h.pc.len() - 1]) - lp0) / (h.pc.len() - 1) as f64;
        let sp = ((ln(pc) - lp0) / dlp).clamp(-1.0, h.pc.len() as f64);
        let so = ((of - h.of[0]) / (h.of[1] - h.of[0])).clamp(-1.0, h.of.len() as f64);
        let (ip, wp) = cr(sp, h.pc.len());
        let (io, wo) = cr(so, h.of.len());
        // Δh: linear between the bracketing nodes (extrapolated beyond).
        let nd = h.dh.len();
        let mut d = 0;
        while d + 2 < nd && dh > h.dh[d + 1] {
            d += 1;
        }
        let wd = (dh - h.dh[d]) / (h.dh[d + 1] - h.dh[d]);
        let m = model as usize;
        let val = |off: usize| {
            let mut s = 0.0;
            for (k, dw) in [(d, 1.0 - wd), (d + 1, wd)] {
                let mut acc = 0.0;
                for a in 0..4 {
                    let mut row = 0.0;
                    for b in 0..4 {
                        row += wp[b] * self.node(m, k, io[a], ip[b], off);
                    }
                    acc += wo[a] * row;
                }
                s += dw * acc;
            }
            s
        };
        let station = |st: usize| {
            let mut f = [0.0; FIELDS];
            for (k, x) in f.iter_mut().enumerate() {
                *x = val(1 + st * FIELDS + k);
            }
            f
        };
        let chamber = station(0);
        let throat = station(1);
        // The exit: linear in ln ε between bracketing supersonic stations.
        let le = ln(eps.max(1.0));
        let mut k = 0;
        while k + 2 < self.sup.len() && le > self.sup[k + 1].1 {
            k += 1;
        }
        let (a, b) = (self.sup[k], self.sup[k + 1]);
        let w = (le - a.1) / (b.1 - a.1);
        let (fa, fb) = (station(a.0), station(b.0));
        let mut exit = [0.0; FIELDS];
        for i in 0..FIELDS {
            exit[i] = if i == P_OVER_PC {
                crate::math::exp(ln(fa[i]) * (1.0 - w) + ln(fb[i]) * w)
            } else {
                fa[i] * (1.0 - w) + fb[i] * w
            };
        }
        Thermo { cstar: val(0), chamber, throat, exit }
    }
}
