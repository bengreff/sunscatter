//! Golden tests against the generator's own values (CoolProp 8.1.0, CEA
//! 3.3.4, off the nodes), flash round trips, and the cross-machine hash.

use super::combustion::{Model, ISP_VAC, P_OVER_PC, T};
use super::*;
use serde::Deserialize;

#[derive(Deserialize)]
enum What {
    Sat,
    Gas,
    Liq,
    Equilibrium,
    FrozenThroat,
}

#[derive(Deserialize)]
struct Golden {
    fluid: String,
    what: What,
    x: f64,
    y: f64,
    values: Vec<f64>,
}

#[derive(Deserialize)]
struct Goldens {
    fluids: Vec<Golden>,
    combustion: Vec<Golden>,
}

fn goldens() -> Goldens {
    let path = Props::default_dir().join("goldens.ron");
    ron::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap()
}

fn rel(a: f64, b: f64) -> f64 {
    ((a - b) / b).abs()
}

/// Worst errors per fluid and quantity against CoolProp at points off the
/// nodes (printed with `--nocapture`; network-solvers.md quotes them).
#[test]
fn fluids_match_coolprop() {
    let props = Props::standard();
    // (fluid, quantity) → worst error.
    let mut worst: Vec<(String, &str, f64, f64, f64)> = Vec::new();
    for g in goldens().fluids {
        let mut note = |f: &str, q: &'static str, e: f64| match worst.iter_mut().find(|w| w.0 == f && w.1 == q) {
            Some(w) if e > w.2 => *w = (f.to_string(), q, e, g.x, g.y),
            Some(_) => {}
            None => worst.push((f.to_string(), q, e, g.x, g.y)),
        };
        let f = props.fluid(&g.fluid).unwrap();
        let v = &g.values;
        match g.what {
            What::Sat => {
                let s = f.sat(g.x);
                note(&g.fluid, "sat p (rel)", rel(s.p, v[0]));
                note(&g.fluid, "sat rho_l (rel)", rel(s.rho_l, v[1]));
                note(&g.fluid, "sat rho_v (rel)", rel(s.rho_v, v[2]));
                note(&g.fluid, "sat u (J/kg)", (s.u_l - v[3]).abs().max((s.u_v - v[4]).abs()));
                note(&g.fluid, "t_sat (K)", (f.t_sat(v[0]) - g.x).abs());
            }
            What::Gas => {
                let s = f.gas(g.x, g.y);
                note(&g.fluid, "gas p (rel)", rel(s.p, v[0]));
                note(&g.fluid, "gas u (J/kg)", (s.u - v[1]).abs());
                note(&g.fluid, "gas flash T (rel)", rel(f.gas_t(g.y, v[1], g.x * 1.3, FLASH_ITERS), g.x));
            }
            What::Liq => {
                let s = f.liquid(g.x, g.y);
                note(&g.fluid, "liquid rho (rel)", rel(s.rho, v[0]));
                note(&g.fluid, "liquid u (J/kg)", (s.u - v[1]).abs());
                note(&g.fluid, "liquid flash T (K)", (f.liquid_t(g.y, v[1], g.x + 5.0, FLASH_ITERS) - g.x).abs());
            }
            _ => unreachable!(),
        }
    }
    for (f, q, e, x, y) in &worst {
        println!("{f:9} {q:20} {e:.2e}  at ({x:.4e}, {y:.4e})");
    }
    // Limits: 2 to 3 times the worst measured on 2026-12-07 (network-solvers.md 13.3).
    for (f, q, e, ..) in &worst {
        let limit = match *q {
            "sat p (rel)" | "sat rho_l (rel)" | "sat rho_v (rel)" => 1e-6,
            "sat u (J/kg)" => 1.0,
            "t_sat (K)" => 1e-6,
            "gas p (rel)" => 5e-4,
            "gas u (J/kg)" => 100.0,
            "gas flash T (rel)" => 1e-4,
            "liquid rho (rel)" => 5e-5,
            "liquid u (J/kg)" => 20.0,
            "liquid flash T (K)" => 0.02,
            _ => 0.0,
        };
        assert!(*e <= limit, "{f} {q}: {e:e} over {limit:e}");
    }
}

/// The CEA table against CEA itself off the nodes: c*, chamber temperature,
/// vacuum Isp and exit pressure at area ratio 60.
#[test]
fn combustion_matches_cea() {
    let props = Props::standard();
    let table = props.combustion("oxygen", "rp-1").unwrap();
    let (mut wc, mut wt, mut wi, mut wp) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for g in goldens().combustion {
        let model = match g.what {
            What::Equilibrium => Model::Equilibrium,
            What::FrozenThroat => Model::FrozenThroat,
            _ => unreachable!(),
        };
        let v = &g.values;
        let s = table.state(model, g.x, g.y, v[0], 60.0);
        wc = wc.max(rel(s.cstar, v[1]));
        wt = wt.max(rel(s.chamber[T], v[2]));
        wi = wi.max(rel(s.exit[ISP_VAC], v[3]));
        wp = wp.max(rel(s.exit[P_OVER_PC], v[4]));
    }
    println!("CEA table: c* {wc:.2e}, T_c {wt:.2e}, Isp_vac(60) {wi:.2e}, p_e/Pc(60) {wp:.2e} (worst relative)");
    assert!(wc < 2e-3 && wt < 3e-3 && wi < 2e-3 && wp < 1e-2, "{wc} {wt} {wi} {wp}");
    // The handbook check of network-solvers.md 14.1: 1,000 psia, O/F 2.56.
    let s = table.state(Model::Equilibrium, 6.894_757e6, 2.56, 0.0, 60.0);
    assert!((s.chamber[T] - 3662.0).abs() < 15.0, "{}", s.chamber[T]);
}

/// A mixture of one species is that species; helium over oxygen vapour sums
/// partial pressures.
#[test]
fn mixture_flash() {
    let props = Props::standard();
    let (he, o2) = (props.fluid("helium").unwrap(), props.fluid("oxygen").unwrap());
    let (t, rho) = (120.0, 3.0);
    let g = he.gas(t, rho);
    let (tm, pm, _) = mix(&[(he, rho)], rho * g.u, 200.0, FLASH_ITERS);
    assert!((tm - t).abs() < 1e-9 && rel(pm, g.p) < 1e-12, "{tm} {pm}");
    let (r_he, r_o2) = (1.5, 0.8);
    let e = r_he * he.gas(t, r_he).u + r_o2 * o2.gas(t, r_o2).u;
    let (tm, pm, dp) = mix(&[(he, r_he), (o2, r_o2)], e, 90.0, FLASH_ITERS);
    assert!((tm - t).abs() < 1e-9, "{tm}");
    assert!(rel(pm, he.gas(t, r_he).p + o2.gas(t, r_o2).p) < 1e-12);
    assert!(dp > 0.0);
}

/// Below its tables' lowest density a gas is ideal: continuous at the
/// floor, zero at zero density, linear through it; so a trace of a species
/// in a mixture adds its own share and no more (network-solvers.md 17.4: a
/// trace of oxygen, held at the floor, added about 75 Pa to a helium ullage
/// and made Newton cycle).
#[test]
fn trace_species_are_ideal() {
    let props = Props::standard();
    let (he, o2, n2) =
        (props.fluid("helium").unwrap(), props.fluid("oxygen").unwrap(), props.fluid("nitrogen").unwrap());
    for (f, t) in [(o2, 290.0), (o2, 100.0), (n2, 290.0), (he, 290.0), (he, 30.0)] {
        assert_eq!(f.gas(t, 0.0).p, 0.0, "{} at {t} K", f.name);
        // Linear below the floor: p(ρ)/ρ is the same for 1e-9 and 1e-20.
        let (a, b) = (f.gas(t, 1e-9), f.gas(t, 1e-20));
        assert!(rel(a.p / 1e-9, b.p / 1e-20) < 1e-12 && a.u == b.u, "{} at {t} K", f.name);
        // The ideal gas at the floor: p/ρ = R·T within 1 %.
        let r = 8.314_462_618 / f.molar_mass;
        assert!(rel(a.p / 1e-9, r * t) < 1e-2, "{}: {} against {}", f.name, a.p / 1e-9, r * t);
        let m = f.gas(t, -1e-9);
        assert!(rel(m.p, -a.p) < 1e-12);
    }
    // Continuous where the table takes over: scan densities across the floor.
    for f in [he, o2, n2] {
        let t = 290.0;
        let mut last = f.gas(t, 1e-7).p / 1e-7;
        let mut rho = 1e-7;
        while rho < 10.0 {
            rho *= 1.01;
            let z = f.gas(t, rho).p / rho;
            assert!(rel(z, last) < 2e-3, "{} at {rho} kg/m³: p/ρ {z} after {last}", f.name);
            last = z;
        }
    }
    // A trace of oxygen in a helium ullage changes its pressure by its share.
    let (t, r_he) = (290.0, 2.0);
    let e = r_he * he.gas(t, r_he).u;
    let (_, p0, _) = mix(&[(he, r_he)], e, t, FLASH_ITERS);
    let (_, p1, _) = mix(&[(he, r_he), (o2, 1e-20), (n2, 0.0)], e, t, FLASH_ITERS);
    assert!(rel(p1, p0) < 1e-15, "{p0} {p1}");
}

/// The cross-machine check (answer 56): a fixed set of evaluations and
/// flashes over every table, hashed bit for bit. CI runs it on macOS and
/// Windows; it was also run on Linux (backhouse). A changed table or
/// interpolation changes the hash: then record the new one here.
#[test]
fn hash_is_the_same_everywhere() {
    let props = Props::standard();
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut n = 0usize;
    // Sub-hashes by group (fluid and kind), printed to find where two
    // machines part.
    let mut sub: Vec<(String, u64)> = Vec::new();
    let mut group = String::new();
    let mut put = |x: f64, g: &str| {
        // A NaN's bits differ between ARM and x86 (found 2026-12-07 on
        // backhouse): a NaN here is a bug, not a value.
        assert!(x.is_finite(), "{g}: {x}");
        fnv_f64(&mut h, x);
        n += 1;
        if g != group {
            group = g.to_string();
            if !sub.iter().any(|s| s.0 == g) {
                sub.push((g.to_string(), 0xcbf2_9ce4_8422_2325));
            }
        }
        let e = sub.iter_mut().find(|s| s.0 == g).expect("group");
        fnv_f64(&mut e.1, x);
    };
    // Points by a fixed recurrence (no RNG crate, no platform calls).
    let mut s: u64 = 0x2545_f491_4f6c_dd1d;
    let mut r = || {
        s = s.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (s >> 11) as f64 / (1u64 << 53) as f64
    };
    for f in &props.fluids {
        for _ in 0..200 {
            let t = f.t_min + (f.t_max - f.t_min) * r();
            let rho = exp(ln(1e-3) + (ln(200.0) - ln(1e-3)) * r());
            let g = f.gas(t, rho);
            for x in [g.p, g.u, g.dp_dt, g.du_dt, g.dp_drho, g.du_drho] {
                put(x, &format!("{} gas", f.name));
            }
            put(f.gas_t(rho, g.u, t * 0.8 + 10.0, FLASH_ITERS), &format!("{} gas flash", f.name));
            if f.has_liquid() {
                let tl = f.t_min + (f.t_hi.max(f.t_min + 1.0) - f.t_min) * 0.9 * r();
                let l = f.liquid(tl, f.sat(tl).p + 2e7 * r());
                for x in [l.rho, l.u, l.drho_dt, l.du_dt, l.drho_dp] {
                    put(x, &format!("{} liquid", f.name));
                }
                let s = f.sat(tl);
                for x in [s.p, s.rho_l, s.rho_v, s.u_l, s.u_v, s.mu_l] {
                    put(x, &format!("{} sat", f.name));
                }
                put(f.t_sat(s.p), &format!("{} t_sat", f.name));
            }
        }
    }
    let table = props.combustion("oxygen", "rp-1").unwrap();
    for _ in 0..200 {
        let pc = exp(ln(1.5e5) + (ln(2.5e7) - ln(1.5e5)) * r());
        let model = if r() < 0.5 { Model::Equilibrium } else { Model::FrozenThroat };
        let st = table.state(model, pc, 1.5 + 2.0 * r(), -1.2e5 + 4e5 * r(), 1.0 + 150.0 * r());
        put(st.cstar, "cea cstar");
        for x in st.chamber.iter().chain(&st.throat).chain(&st.exit) {
            put(*x, "cea stations");
        }
    }
    for (g, x) in &sub {
        println!("  {g:20} {x:016x}");
    }
    println!("props hash {h:016x} over {n} values");
    assert_eq!(format!("{h:016x}"), "38f6dd360cb4f2f4", "props hash over {n} values");
}
