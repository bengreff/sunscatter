//! VERIFY (brief-verify.md): Earth's atmosphere against the U.S. Standard
//! Atmosphere 1976's defining equations (NOAA-S/T 76-1562, §1.2-1.3),
//! evaluated here, not from the shipped table
//! (`docs/technical/physics-verification.md`).

use sim::body;

/// US76's constants: g₀ (m/s²), the gas constant R* (J/(mol·K), US76's
/// own), sea-level molar mass M₀ (kg/mol), the geopotential radius r₀ (m).
const G0: f64 = 9.806_65;
const R_STAR: f64 = 8.314_32;
const M0: f64 = 0.028_964_4;
const R0: f64 = 6_356_766.0;
/// Layer bases: geopotential height (m), temperature (K), lapse rate (K/m),
/// pressure (Pa) (US76 Table 4).
const LAYERS: [(f64, f64, f64, f64); 7] = [
    (0.0, 288.15, -0.0065, 101_325.0),
    (11_000.0, 216.65, 0.0, 22_632.06),
    (20_000.0, 216.65, 0.001, 5_474.889),
    (32_000.0, 228.65, 0.0028, 868.018_7),
    (47_000.0, 270.65, 0.0, 110.906_3),
    (51_000.0, 270.65, -0.0028, 66.938_87),
    (71_000.0, 214.65, -0.002, 3.956_420),
];

/// US76 temperature (K), pressure (Pa) and density (kg/m³) at geometric
/// height `z` (m) below 80 km (where the molar mass is M₀).
fn us76(z: f64) -> (f64, f64, f64) {
    let h = R0 * z / (R0 + z);
    let &(hb, tb, lb, pb) = LAYERS.iter().rev().find(|l| l.0 <= h).unwrap();
    let t = tb + lb * (h - hb);
    let p = if lb == 0.0 {
        pb * libm::exp(-G0 * M0 * (h - hb) / (R_STAR * tb))
    } else {
        pb * libm::pow(tb / t, G0 * M0 / (R_STAR * lb))
    };
    (t, p, p * M0 / (R_STAR * t))
}

/// Every 100 m from the ground to 80 km, the shipped table (1 km rows,
/// log-linear between them) is the standard's equations within 0.06 % in
/// pressure and density and 0.01 K in temperature. The residual is the
/// interpolation's own: Δh²/8 times the curvature of ln p, (1/H)(L/T),
/// largest mid-row at the top of the troposphere (5.7e-4 at 10.5 km,
/// derived; measured 5.63e-4 there).
#[test]
fn the_atmosphere_is_us76_from_its_defining_equations() {
    let atm = body::earth().atmosphere.unwrap();
    let (mut worst_t, mut worst_p, mut worst_rho) = ((0.0f64, 0.0), (0.0f64, 0.0), (0.0f64, 0.0));
    for k in 0..=800 {
        let z = 100.0 * k as f64;
        let (t, p, rho) = us76(z);
        let s = atm.profile(z, G0);
        let (dt, dp, drho) = ((s.temperature - t).abs(), (s.pressure / p - 1.0).abs(), (s.rho / rho - 1.0).abs());
        if dt > worst_t.0 {
            worst_t = (dt, z);
        }
        if dp > worst_p.0 {
            worst_p = (dp, z);
        }
        if drho > worst_rho.0 {
            worst_rho = (drho, z);
        }
    }
    println!(
        "0-80 km every 100 m: worst T {:.4} K at {} m, p {:.2e} at {} m, ρ {:.2e} at {} m",
        worst_t.0, worst_t.1, worst_p.0, worst_p.1, worst_rho.0, worst_rho.1
    );
    assert!(worst_t.0 < 0.01 && worst_p.0 < 6e-4 && worst_rho.0 < 6e-4);
}
