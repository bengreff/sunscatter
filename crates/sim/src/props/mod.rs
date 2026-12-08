//! Fluid and combustion properties from offline tables (network-solvers.md
//! section 13; answers 43-47 of the 2026-12-07 interview). Status: playable.
//!
//! `tools/tables/gen.py` writes `data/tables/` from CoolProp 8.1.0 and NASA
//! CEA 3.3.4; the committed files are the truth (each file's FNV-1a hash is in
//! the manifest and checked on load). Interpolation uses only `+ − × ÷`,
//! `floor` and `sim::math`'s `exp` and `ln`, and every inversion runs a fixed
//! number of Newton steps, so the same inputs give the same bits on every
//! machine (the hash test in `tests.rs`, run in CI on macOS and Windows).
//!
//! * [`Fluid::gas`]: p, u at (T, ρ), single phase (gas, vapour, supercritical);
//! * [`Fluid::liquid`]: ρ, u at (T, p), compressed liquid;
//! * [`Fluid::sat`], [`Fluid::t_sat`]: the saturation curve;
//! * [`Fluid::gas_t`], [`Fluid::liquid_t`], [`mix`]: the flashes the networks
//!   need, (ρ, u) → T for a gas, (p, u) → T for a liquid, and an ideal mixture
//!   of real gases (an ullage of helium and oxygen vapour);
//! * [`combustion`]: the thermochemistry table behind the engine boundary.
//!
//! A liquid fuel without a reference equation of state (RP-1) is a class
//! instance: published curves plus a reference fluid's pressure dependence
//! (answer 44), all baked into the same tables by the generator.

pub mod combustion;
pub mod hermite;
pub mod standin;
#[cfg(test)]
mod tests;

use crate::math::{exp, ln};
use hermite::{Axis, T1, T2};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The tables' directory, relative to the repository root.
pub const TABLES_DIR: &str = "data/tables";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum Kind {
    Sat,
    Vap,
    Gas,
    Liq,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum XAxis {
    T,
    LnT,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum YAxis {
    None,
    LnRho,
    LnRhoOverVapSat,
    DpOverSat,
}

/// One table file's header (the manifest's entry).
#[derive(Clone, Debug, Deserialize)]
pub struct TableHdr {
    pub kind: Kind,
    pub x: XAxis,
    pub y: YAxis,
    pub props: Vec<String>,
    pub x0: f64,
    pub dx: f64,
    pub nx: usize,
    #[serde(default)]
    pub y0: f64,
    #[serde(default)]
    pub dy: f64,
    #[serde(default)]
    pub ny: usize,
    pub file: String,
    pub fnv: String,
    pub bytes: usize,
}

#[derive(Clone, Debug, Deserialize)]
pub struct FluidHdr {
    pub name: String,
    pub source: String,
    pub molar_mass: f64,
    pub t_crit: f64,
    pub p_crit: f64,
    pub t_triple: f64,
    /// The saturation table's top (K); vapour above it is referred to ρ_v,sat there.
    pub t_hi: f64,
    pub rho_v_hi: f64,
    pub tables: Vec<TableHdr>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Manifest {
    pub fluids: Vec<FluidHdr>,
    pub combustion: Vec<combustion::Header>,
}

/// FNV-1a, 64 bits.
pub fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Folds an f64's bits into an FNV-1a hash.
pub fn fnv_f64(h: &mut u64, x: f64) {
    for b in x.to_bits().to_le_bytes() {
        *h ^= b as u64;
        *h = h.wrapping_mul(0x0100_0000_01b3);
    }
}

/// Reads `file` in `dir`, checks its length and hash, and decodes f32 or f64
/// little-endian values (an f32 widens to f64 exactly).
pub(crate) fn read_values(dir: &Path, file: &str, fnv_hex: &str, bytes: usize, f32s: bool) -> Result<Vec<f64>, String> {
    let path = dir.join(file);
    let b = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    if b.len() != bytes {
        return Err(format!("{}: {} bytes, the manifest says {bytes}", path.display(), b.len()));
    }
    let h = format!("{:016x}", fnv(&b));
    if h != fnv_hex {
        return Err(format!("{}: hash {h}, the manifest says {fnv_hex}", path.display()));
    }
    Ok(if f32s {
        b.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c) as f64).collect()
    } else {
        b.as_chunks::<8>().0.iter().map(|c| f64::from_le_bytes(*c)).collect()
    })
}

/// Saturation at T, with d/dT of each.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sat {
    pub p: f64,
    pub rho_l: f64,
    pub rho_v: f64,
    pub u_l: f64,
    pub u_v: f64,
    /// The liquid's viscosity (Pa·s).
    pub mu_l: f64,
    pub dp_dt: f64,
    pub dlnrho_v_dt: f64,
}

/// A single-phase gas at (T, ρ): pressure and specific internal energy, and
/// their partial derivatives.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gas {
    pub p: f64,
    pub u: f64,
    pub dp_dt: f64,
    pub du_dt: f64,
    pub dp_drho: f64,
    pub du_drho: f64,
}

/// A compressed liquid at (T, p): density and specific internal energy, and
/// their partial derivatives.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Liquid {
    pub rho: f64,
    pub u: f64,
    pub drho_dt: f64,
    pub du_dt: f64,
    pub drho_dp: f64,
    pub du_dp: f64,
}

/// One fluid's tables.
#[derive(Clone, Debug)]
pub struct Fluid {
    pub name: String,
    pub molar_mass: f64,
    pub t_crit: f64,
    pub t_triple: f64,
    pub t_hi: f64,
    pub rho_v_hi: f64,
    sat: Option<T1>,
    vap: Option<(T2, XAxis)>,
    gas: Option<(T2, XAxis)>,
    liq: Option<(T2, XAxis)>,
    /// The temperature range the tables cover (K).
    pub t_min: f64,
    pub t_max: f64,
}

/// Fixed Newton counts (a cold start converges in these; the networks warm
/// start and may pass fewer).
pub const FLASH_ITERS: usize = 12;
pub const TSAT_ITERS: usize = 8;

// The saturation table's properties, in the generator's order.
const LNP: usize = 0;
const RHOL: usize = 1;
const LNRHOV: usize = 2;
const UL: usize = 3;
const UV: usize = 4;
const MUL: usize = 5;

impl Fluid {
    fn load(dir: &Path, h: &FluidHdr) -> Result<Fluid, String> {
        let mut f = Fluid {
            name: h.name.clone(),
            molar_mass: h.molar_mass,
            t_crit: h.t_crit,
            t_triple: h.t_triple,
            t_hi: h.t_hi,
            rho_v_hi: h.rho_v_hi,
            sat: None,
            vap: None,
            gas: None,
            liq: None,
            t_min: f64::INFINITY,
            t_max: 0.0,
        };
        for t in &h.tables {
            let v = read_values(dir, &t.file, &t.fnv, t.bytes, t.kind != Kind::Sat)?;
            let x = Axis { x0: t.x0, dx: t.dx, n: t.nx };
            let (lo, hi) = match t.x {
                XAxis::T => (x.x0, x.end()),
                XAxis::LnT => (exp(x.x0), exp(x.end())),
            };
            f.t_min = f.t_min.min(lo);
            f.t_max = f.t_max.max(hi);
            let expect = match t.kind {
                Kind::Sat => t.nx * t.props.len() * 2,
                _ => t.nx * t.ny * t.props.len() * 4,
            };
            if v.len() != expect {
                return Err(format!("{}: {} values, expected {expect}", t.file, v.len()));
            }
            let two = |v| (T2 { x, y: Axis { x0: t.y0, dx: t.dy, n: t.ny }, props: t.props.len(), v }, t.x);
            match t.kind {
                Kind::Sat => f.sat = Some(T1 { x, props: t.props.len(), v }),
                Kind::Vap => f.vap = Some(two(v)),
                Kind::Gas => f.gas = Some(two(v)),
                Kind::Liq => f.liq = Some(two(v)),
            }
        }
        Ok(f)
    }

    pub fn has_liquid(&self) -> bool {
        self.liq.is_some()
    }

    pub fn has_gas(&self) -> bool {
        self.gas.is_some() || self.vap.is_some()
    }

    /// Saturation at `t` (K), held at the table's ends.
    pub fn sat(&self, t: f64) -> Sat {
        let Some(s) = &self.sat else { return Sat::default() };
        let (lp, dlp) = s.at(LNP, t);
        let (rl, _) = s.at(RHOL, t);
        let (lrv, dlrv) = s.at(LNRHOV, t);
        let p = exp(lp);
        Sat {
            p,
            rho_l: rl,
            rho_v: exp(lrv),
            u_l: s.at(UL, t).0,
            u_v: s.at(UV, t).0,
            mu_l: s.at(MUL, t).0,
            dp_dt: p * dlp,
            dlnrho_v_dt: dlrv,
        }
    }

    /// The saturation temperature at `p` (Pa): bisection on the nodes, then
    /// [`TSAT_ITERS`] Newton steps.
    pub fn t_sat(&self, p: f64) -> f64 {
        let Some(s) = &self.sat else { return 0.0 };
        let lp = ln(p);
        let w = 2 * s.props;
        let (mut lo, mut hi) = (0usize, s.x.n - 1);
        while hi - lo > 1 {
            let m = (lo + hi) / 2;
            if s.v[m * w + 2 * LNP] <= lp {
                lo = m
            } else {
                hi = m
            }
        }
        let mut t = s.x.x0 + s.x.dx * (lo as f64 + 0.5);
        for _ in 0..TSAT_ITERS {
            let (f, g) = s.at(LNP, t);
            // A flat stretch (a curve held past its published points) has no
            // root to find: stop there rather than divide by zero.
            if g > 0.0 {
                t = (t - (f - lp) / g).clamp(s.x.x0, s.x.end());
            }
        }
        t
    }

    fn x_of(ax: XAxis, t: f64) -> (f64, f64) {
        match ax {
            XAxis::T => (t, 1.0),
            XAxis::LnT => (ln(t), 1.0 / t),
        }
    }

    /// The vapour table's reference, ln ρ and its T-slope: ρ_v,sat(T) up to
    /// T_hi, then continued with its slope there (no kink in the coordinates).
    fn vap_ref(&self, t: f64) -> (f64, f64) {
        let Some(s) = &self.sat else { return (ln(self.rho_v_hi.max(1e-300)), 0.0) };
        if t <= self.t_hi {
            return s.at(LNRHOV, t);
        }
        let (l, d) = s.at(LNRHOV, self.t_hi);
        (l + d * (t - self.t_hi), d)
    }

    /// Whether a gas at (T, ρ) is read from the vapour table (else the gas
    /// table). The vapour table covers low densities up to 1.05 T_c, the gas
    /// table everything above 1.02 T_c; in their overlap the vapour table
    /// holds what is below its reference.
    fn uses_vap(&self, t: f64, lr: f64) -> bool {
        match (&self.vap, &self.gas) {
            (Some((v, _)), Some((g, gx))) => {
                let t_gas = match gx {
                    XAxis::T => g.x.x0,
                    XAxis::LnT => exp(g.x.x0),
                };
                t < t_gas || (t < v.x.end() && lr <= self.vap_ref(t).0)
            }
            (Some(_), None) => true,
            _ => false,
        }
    }

    /// The lowest density the tables hold at `t` (kg/m³): the vapour table's
    /// lowest node below its reference, or the gas table's.
    fn rho_floor(&self, t: f64) -> f64 {
        match (&self.vap, &self.gas) {
            (Some((v, _)), _) if self.uses_vap(t, f64::NEG_INFINITY) => exp(self.vap_ref(t).0 + v.y.x0),
            (_, Some((g, _))) => exp(g.y.x0),
            _ => 0.0,
        }
    }

    /// p and u of a single-phase gas at (T, ρ) (see [`Fluid::uses_vap`] for
    /// which table). **Below the tables' lowest density the gas is ideal:**
    /// p = p(T, ρ_floor)·ρ/ρ_floor and u = u(T, ρ_floor), continuous at the
    /// floor and zero at zero density, so a trace of a species adds the
    /// partial pressure it holds and no more. (Held at the floor instead, a
    /// trace of oxygen in a helium ullage, put there by round-off, added
    /// about 75 Pa and made Newton cycle: network-solvers.md 17.4.) Zero
    /// and negative densities (a Newton iterate) take the same line.
    pub fn gas(&self, t: f64, rho: f64) -> Gas {
        let floor = self.rho_floor(t);
        if (rho < floor || rho.is_nan()) && floor > 0.0 {
            let g = self.gas_table(t, floor);
            let k = rho / floor;
            return Gas { p: g.p * k, u: g.u, dp_dt: g.dp_dt * k, du_dt: g.du_dt, dp_drho: g.p / floor, du_drho: 0.0 };
        }
        self.gas_table(t, rho)
    }

    fn gas_table(&self, t: f64, rho: f64) -> Gas {
        let lr = ln(rho);
        if self.uses_vap(t, lr) {
            let (tb, ax) = self.vap.as_ref().expect("vap");
            let (lrv, dlrv) = self.vap_ref(t);
            let (x, dxdt) = Self::x_of(*ax, t);
            let y = lr - lrv;
            let (p, px, py) = tb.at(0, x, y);
            let (u, ux, uy) = tb.at(1, x, y);
            return Gas {
                p,
                u,
                dp_dt: px * dxdt - py * dlrv,
                du_dt: ux * dxdt - uy * dlrv,
                dp_drho: py / rho,
                du_drho: uy / rho,
            };
        }
        let Some((tb, ax)) = &self.gas else { return Gas::default() };
        let (x, dxdt) = Self::x_of(*ax, t);
        let (p, px, py) = tb.at(0, x, lr);
        let (u, ux, uy) = tb.at(1, x, lr);
        Gas { p, u, dp_dt: px * dxdt, du_dt: ux * dxdt, dp_drho: py / rho, du_drho: uy / rho }
    }

    /// ρ and u of the compressed liquid at (T, p); below the saturation
    /// pressure the table's edge cell extrapolates.
    pub fn liquid(&self, t: f64, p: f64) -> Liquid {
        let Some((tb, ax)) = &self.liq else { return Liquid::default() };
        let s = self.sat(t);
        let (x, dxdt) = Self::x_of(*ax, t);
        let y = p - s.p;
        let (rho, rx, ry) = tb.at(0, x, y);
        let (u, ux, uy) = tb.at(1, x, y);
        Liquid { rho, u, drho_dt: rx * dxdt - ry * s.dp_dt, du_dt: ux * dxdt - uy * s.dp_dt, drho_dp: ry, du_dp: uy }
    }

    /// T of a single-phase gas from (ρ, u): `iters` Newton steps from `t0`,
    /// held inside the tables' range.
    pub fn gas_t(&self, rho: f64, u: f64, t0: f64, iters: usize) -> f64 {
        let mut t = t0.clamp(self.t_min, self.t_max);
        for _ in 0..iters {
            let g = self.gas(t, rho);
            if g.du_dt > 0.0 {
                t = (t - (g.u - u) / g.du_dt).clamp(self.t_min, self.t_max);
            }
        }
        t
    }

    /// T of the liquid from (p, u): `iters` Newton steps from `t0`.
    pub fn liquid_t(&self, p: f64, u: f64, t0: f64, iters: usize) -> f64 {
        let mut t = t0.clamp(self.t_min, self.t_max);
        for _ in 0..iters {
            let l = self.liquid(t, p);
            if l.du_dt > 0.0 {
                t = (t - (l.u - u) / l.du_dt).clamp(self.t_min, self.t_max);
            }
        }
        t
    }
}

/// An ideal mixture of real gases in one volume (an ullage): each species at
/// its own partial density, p = Σ pₛ(T, ρₛ), U/V = Σ ρₛ·uₛ(T, ρₛ). Returns
/// (T, p, ∂p/∂T at fixed densities) from the energy per volume `e` (J/m³),
/// `iters` Newton steps from `t0`, held inside the widest range any listed
/// species' tables cover. The species sums run in the given order.
///
/// Every species with a non-zero density counts, a trace or a negative
/// Newton iterate included: [`Fluid::gas`] is ideal below its tables, so a
/// species' share goes to zero with its density and the closure stays smooth
/// in every species' mass (network-solvers.md 17.4). The temperature range
/// does not depend on which species are present, for the same reason.
pub fn mix(species: &[(&Fluid, f64)], e: f64, t0: f64, iters: usize) -> (f64, f64, f64) {
    let (lo, hi) = species.iter().fold((f64::INFINITY, 0.0f64), |(lo, hi), (f, _)| (lo.min(f.t_min), hi.max(f.t_max)));
    let mut t = t0.clamp(lo, hi);
    let eval = |t: f64| {
        let (mut p, mut ev, mut dp, mut de) = (0.0, 0.0, 0.0, 0.0);
        for (f, rho) in species {
            if *rho != 0.0 {
                let g = f.gas(t, *rho);
                p += g.p;
                ev += rho * g.u;
                dp += g.dp_dt;
                de += rho * g.du_dt;
            }
        }
        (p, ev, dp, de)
    };
    for _ in 0..iters {
        let (_, ev, _, de) = eval(t);
        if de > 0.0 {
            t = (t - (ev - e) / de).clamp(lo, hi);
        }
    }
    let (p, _, dp, _) = eval(t);
    (t, p, dp)
}

/// Every table, loaded once.
#[derive(Clone, Debug)]
pub struct Props {
    pub fluids: Vec<Fluid>,
    pub combustion: Vec<combustion::Table>,
    /// Gas generators' stand-in gases (answer 48), by propellant pair.
    pub gas_generators: Vec<standin::GgTable>,
}

impl Props {
    pub fn load(dir: &Path) -> Result<Props, String> {
        let path = dir.join("manifest.ron");
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let m: Manifest = ron::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let fluids = m.fluids.iter().map(|h| Fluid::load(dir, h)).collect::<Result<Vec<_>, _>>()?;
        let combustion = m.combustion.into_iter().map(|h| combustion::Table::load(dir, h)).collect::<Result<_, _>>()?;
        // Published data entered by hand, not generated (no manifest entry).
        let gg = dir.join("gas_generator.ron");
        let gas_generators = match std::fs::read_to_string(&gg) {
            Ok(text) => vec![standin::GgTable::parse(&text)?],
            Err(_) => Vec::new(),
        };
        Ok(Props { fluids, combustion, gas_generators })
    }

    /// The repository's tables (`data/tables/`).
    pub fn default_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(TABLES_DIR)
    }

    /// The repository's tables, loaded on first use. Panics if they do not load.
    pub fn standard() -> &'static Props {
        static P: OnceLock<Props> = OnceLock::new();
        P.get_or_init(|| Props::load(&Props::default_dir()).unwrap_or_else(|e| panic!("{e}")))
    }

    pub fn fluid(&self, name: &str) -> Option<&Fluid> {
        self.fluids.iter().find(|f| f.name == name)
    }

    /// The index of `name` in [`Props::fluids`].
    pub fn fluid_id(&self, name: &str) -> Option<usize> {
        self.fluids.iter().position(|f| f.name == name)
    }

    /// The gas generator stand-in for a propellant pair (table names).
    pub fn gas_generator(&self, oxidizer: &str, fuel: &str) -> Option<&standin::GgTable> {
        self.gas_generators.iter().find(|g| g.oxidizer == oxidizer && g.fuel == fuel)
    }

    pub fn combustion(&self, oxidizer: &str, fuel: &str) -> Option<&combustion::Table> {
        self.combustion.iter().find(|c| c.header.oxidizer == oxidizer && c.header.fuel == fuel)
    }
}

/// The tables' name for a propellant or gas as the craft model's data names it
/// (`"LOX"`, `"RP-1"`, `"He"`, …), or `None` when no table covers it yet.
pub fn table_name(medium: &str) -> Option<&'static str> {
    Some(match medium {
        "LOX" | "oxygen" | "GOX" | "O2" => "oxygen",
        "RP-1" | "rp-1" | "kerosene" => "rp-1",
        "helium" | "He" => "helium",
        "nitrogen" | "N2" | "GN2" => "nitrogen",
        _ => return None,
    })
}
