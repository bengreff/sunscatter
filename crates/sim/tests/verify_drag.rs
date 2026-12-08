//! VERIFY (brief-verify.md, finding A1): drag of reference shapes across
//! Mach against independent answers (`docs/technical/physics-verification.md`
//! section 1.4).
//!
//! * **Sharp cones**: Taylor-Maccoll's exact conical flow, solved here
//!   (Anderson, *Modern Compressible Flow*, §10.4).
//! * **A tangent ogive**: the second-order shock-expansion method of
//!   Syvertson & Dennis (NACA TN 3527, 1956; Report 1328), solved here on
//!   the tangent body of ten elements the report uses, its tangent cones by
//!   Taylor-Maccoll. The report finds it "almost indiscernible" from the
//!   method of characteristics at M/f_n = 1 and within the experiments'
//!   accuracy for M/f_n 0.6-1.7; this solver reproduces its Fig. 3(c)
//!   (checked below).
//! * **A sphere**: Krumins' recommended drag table (NOLTR 72-34, 1972,
//!   Table I, Re 10⁴ column), with the sim's friction at that Reynolds
//!   number.
//!
//! Each case writes its curve (sim beside reference) to
//! `$VERIFY_CSV/verify_drag_<case>.csv` when that directory is set.

use glam::DVec3;
use sim::aero::{aero_forces, bake, AeroBake, BakeOptions, Flow};
use sim::craft::cells::build_cells;
use sim::craft::mesh::union_surface;
use sim::craft::{CellOptions, Primitive, Resolution, Shape, Skin};

const DEG: f64 = std::f64::consts::PI / 180.0;
const PI: f64 = std::f64::consts::PI;
const G: f64 = 1.4;

/// Writes rows to `$VERIFY_CSV/<name>.csv` when that directory is set (a
/// hand run for the owner's plots; CI writes nothing).
fn write_csv(name: &str, header: &str, rows: &[Vec<f64>]) {
    let Ok(dir) = std::env::var("VERIFY_CSV") else { return };
    let mut text = format!("{header}\n");
    for r in rows {
        text += &r.iter().map(|v| format!("{v}")).collect::<Vec<_>>().join(",");
        text += "\n";
    }
    std::fs::write(format!("{dir}/{name}.csv"), text).unwrap();
}

/// The free stream at Mach `mach` along −Z (nose first for a body pointing
/// +Z), no friction.
fn flow(mach: f64) -> Flow {
    Flow {
        dir: -DVec3::Z,
        q: 1000.0,
        mach,
        knudsen: 1e-7,
        gamma: G,
        temperature: 250.0,
        speed: mach * 317.0,
        ..Flow::default()
    }
}

const SKIN: Skin = Skin {
    areal_mass: 8.1,
    specific_heat: 900.0,
    emissivity: 0.8,
    conductivity: 150.0,
    thickness: 0.003,
    max_k: None,
    coupling: None,
};

fn baked(shapes: &[Shape]) -> AeroBake {
    let prims: Vec<Primitive> = shapes
        .iter()
        .enumerate()
        .map(|(i, &shape)| Primitive { name: format!("p{i}"), shape, foot: false, skin: None, nozzle: false })
        .collect();
    let s = union_surface(&prims, &Resolution::default());
    let cells = build_cells(&s, &prims, &SKIN, &CellOptions::default());
    bake(&s, &cells, &BakeOptions::default())
}

/// A sharp cone of half-angle `half` (rad), base radius 1 at z = 0, apex at +Z.
fn cone(half: f64) -> AeroBake {
    let h = 1.0 / half.tan();
    baked(&[Shape::Frustum { base: DVec3::ZERO, axis: DVec3::Z * h, r_base: 1.0, r_top: 0.002 }])
}

/// A tangent ogive of base radius `r` and length `l`: radius at height `z`
/// above its base.
fn ogive_radius(r: f64, l: f64, z: f64) -> f64 {
    let rho = (r * r + l * l) / (2.0 * r);
    ((rho * rho - z * z).max(0.0).sqrt() - (rho - r)).max(0.0)
}

/// A tangent ogive of fineness `fineness` (length over diameter, base radius
/// 1 at z = 0) drawn as `bands` frustums of equal height, as the
/// catalogue's fairing draws its nose, on a cylinder of `afterbody`
/// diameters.
fn ogive(fineness: f64, bands: usize, afterbody: f64) -> AeroBake {
    let l = 2.0 * fineness;
    let mut shapes = Vec::new();
    for i in 0..bands {
        let (z0, z1) = (l * i as f64 / bands as f64, l * (i + 1) as f64 / bands as f64);
        let (r0, r1) = (ogive_radius(1.0, l, z0), ogive_radius(1.0, l, z1).max(0.002));
        shapes.push(Shape::Frustum { base: DVec3::Z * z0, axis: DVec3::Z * (z1 - z0), r_base: r0, r_top: r1 });
    }
    if afterbody > 0.0 {
        let h = 2.0 * afterbody;
        shapes.push(Shape::Cylinder { base: -DVec3::Z * h, axis: DVec3::Z * h, radius: 1.0 });
    }
    baked(&shapes)
}

/// A sphere of radius 1 (two hemispheres).
fn sphere() -> AeroBake {
    let cap = |axis: DVec3| Shape::SphereCap { center: DVec3::ZERO, axis, radius: 1.0, height: 1.0 };
    baked(&[cap(DVec3::Z), cap(-DVec3::Z)])
}

/// Taylor-Maccoll's conical flow behind the shock of angle `beta` at Mach
/// `mach`: the cone's half-angle, its surface pressure over the free
/// stream's, its surface Mach number and the total pressure behind the
/// shock over the free stream's static pressure. The flow is integrated
/// inward from the oblique shock by RK4 until V_θ = 0 (Anderson §10.4).
fn conical(mach: f64, beta: f64) -> (f64, f64, f64, f64) {
    let k = 0.5 * (G - 1.0);
    let mn1 = mach * beta.sin();
    let delta = (2.0 / beta.tan() * (mn1 * mn1 - 1.0) / (mach * mach * (G + (2.0 * beta).cos()) + 2.0)).atan();
    let mn2 = ((1.0 + k * mn1 * mn1) / (G * mn1 * mn1 - k)).sqrt();
    let m2 = mn2 / (beta - delta).sin();
    let p2 = 1.0 + 2.0 * G / (G + 1.0) * (mn1 * mn1 - 1.0);
    let v = (2.0 / ((G - 1.0) * m2 * m2) + 1.0).powf(-0.5);
    let (mut vr, mut vt) = (v * (beta - delta).cos(), -v * (beta - delta).sin());
    let accel = |th: f64, vr: f64, vt: f64| {
        let a = k * (1.0 - vr * vr - vt * vt);
        (vt * vt * vr - a * (2.0 * vr + vt / th.tan())) / (a - vt * vt)
    };
    let (mut th, h) = (beta, -1e-5);
    while vt < 0.0 && th > 1e-3 {
        let (k1r, k1t) = (vt, accel(th, vr, vt));
        let (k2r, k2t) = (vt + 0.5 * h * k1t, accel(th + 0.5 * h, vr + 0.5 * h * k1r, vt + 0.5 * h * k1t));
        let (k3r, k3t) = (vt + 0.5 * h * k2t, accel(th + 0.5 * h, vr + 0.5 * h * k2r, vt + 0.5 * h * k2t));
        let (k4r, k4t) = (vt + h * k3t, accel(th + h, vr + h * k3r, vt + h * k3t));
        vr += h / 6.0 * (k1r + 2.0 * k2r + 2.0 * k3r + k4r);
        vt += h / 6.0 * (k1t + 2.0 * k2t + 2.0 * k3t + k4t);
        th += h;
    }
    let mc2 = 2.0 / (G - 1.0) * vr * vr / (1.0 - vr * vr);
    let total = p2 * (1.0 + k * m2 * m2).powf(G / (G - 1.0));
    let pc = total / (1.0 + k * mc2).powf(G / (G - 1.0));
    (th, pc, mc2.sqrt(), total)
}

/// The conical flow on a cone of half-angle `cone` (rad) at Mach `mach`:
/// the shock angle found by bisection so the flow meets the cone (the weak
/// solution). Returns (surface p/p∞, surface Mach, total p/p∞).
fn taylor_maccoll(mach: f64, cone: f64) -> (f64, f64, f64) {
    let (mut lo, mut hi) = ((1.0 / mach).asin() + 1e-6, cone + 0.6);
    for _ in 0..60 {
        let mid = 0.5 * (lo + hi);
        if conical(mach, mid).0 < cone {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let (_, p, m, total) = conical(mach, 0.5 * (lo + hi));
    (p, m, total)
}

/// Taylor-Maccoll's surface pressure coefficient on a cone.
fn taylor_maccoll_cp(mach: f64, cone: f64) -> f64 {
    (taylor_maccoll(mach, cone).0 - 1.0) / (0.5 * G * mach * mach)
}

/// Prandtl-Meyer angle.
fn prandtl_meyer(m: f64) -> f64 {
    let a = ((G + 1.0) / (G - 1.0)).sqrt();
    a * ((m * m - 1.0) / (a * a)).sqrt().atan() - (m * m - 1.0).sqrt().atan()
}

fn prandtl_meyer_inverse(nu: f64) -> f64 {
    let (mut lo, mut hi) = (1.0, 50.0);
    for _ in 0..100 {
        let mid = 0.5 * (lo + hi);
        if prandtl_meyer(mid) < nu {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

/// The second-order shock-expansion method (Syvertson & Dennis, NACA TN
/// 3527, eqs. 4-10) on a pointed body of revolution `r(x)` with slope
/// `dr/dx`, from its vertex (x = 0) to `l`, at Mach `mach`, on the tangent
/// body of `n` elements tangent at x = k·l/n: the vertex element's
/// pressure is its tangent cone's; at each corner a Prandtl-Meyer
/// expansion (total pressure held: a surface streamline), the gradient
/// just downstream by eq. (4) (∂δ/∂s = 0 on straight elements), and along
/// the element p = p_c − (p_c − p₂)e^(−η) (eqs. 8, 9) toward the element's
/// own tangent cone's p_c; eq. (10) carries the gradient to the next
/// corner. Returns p/p∞ at the tangency points.
fn shock_expansion(mach: f64, r: impl Fn(f64) -> f64, slope: impl Fn(f64) -> f64, l: f64, n: usize) -> Vec<(f64, f64)> {
    let k = 0.5 * (G - 1.0);
    let xs: Vec<f64> = (0..=n).map(|i| l * i as f64 / n as f64).collect();
    let ds: Vec<f64> = xs.iter().map(|&x| slope(x).atan()).collect();
    let (p_vertex, _, total) = taylor_maccoll(mach, ds[0]);
    let p_of = |m: f64| total * (1.0 + k * m * m).powf(-G / (G - 1.0));
    let m_of = |p: f64| (((total / p).powf((G - 1.0) / G) - 1.0) / k).sqrt();
    let b = |p: f64, m: f64| G * p * m * m / (2.0 * (m * m - 1.0));
    let omega = |m: f64| (1.0 / m) * ((1.0 + k * m * m) / ((G + 1.0) / 2.0)).powf((G + 1.0) / (2.0 * (G - 1.0)));
    // The corner between the tangents at xs[a] and xs[a + 1].
    let corner = |a: usize| {
        let (ta, tb) = (ds[a].tan(), ds[a + 1].tan());
        let (xa, xb) = (xs[a], xs[a + 1]);
        let x = if (ta - tb).abs() < 1e-12 { xb } else { (r(xb) - r(xa) + ta * xa - tb * xb) / (ta - tb) };
        (x, r(xa) + ta * (x - xa))
    };
    let mut out = vec![(0.0, p_vertex)];
    let (mut p1, mut dp1, mut d1) = (p_vertex, 0.0, ds[0]);
    for j in 1..=n {
        let (xc, rc) = corner(j - 1);
        let m1 = m_of(p1);
        let m2 = prandtl_meyer_inverse(prandtl_meyer(m1) + (d1 - ds[j]));
        let p2 = p_of(m2);
        let dp2 = b(p2, m2) / rc * (omega(m1) / omega(m2) * d1.sin() - ds[j].sin())
            + b(p2, m2) / b(p1, m1) * omega(m1) / omega(m2) * dp1;
        let pc = taylor_maccoll(mach, ds[j]).0;
        let at = |x: f64| {
            if (pc - p2).abs() < 1e-14 {
                return p2;
            }
            let eta = dp2 * (x - xc) / ((pc - p2) * ds[j].cos());
            pc - (pc - p2) * (-eta).exp()
        };
        out.push((xs[j], at(xs[j])));
        if j < n {
            let p3 = at(corner(j).0);
            dp1 = if (pc - p2).abs() > 1e-14 { (pc - p3) / (pc - p2) * dp2 } else { 0.0 };
            (p1, d1) = (p3, ds[j]);
        }
    }
    out
}

/// The tangent ogive of fineness `fineness` (base radius 1, vertex at
/// x = 0): its pressure drag on its base area at Mach `mach` by the
/// second-order shock-expansion method, the pressure linear between the
/// tangency points.
fn ogive_shock_expansion_cd(fineness: f64, mach: f64) -> f64 {
    let l = 2.0 * fineness;
    let r = |x: f64| ogive_radius(1.0, l, l - x);
    let rho = (1.0 + l * l) / 2.0;
    let slope = move |x: f64| (l - x) / (rho * rho - (l - x) * (l - x)).sqrt();
    let p = shock_expansion(mach, r, slope, l, 10);
    let q = 0.5 * G * mach * mach;
    let mut cd = 0.0;
    let steps = 2000;
    for i in 0..steps {
        let (x0, x1) = (l * i as f64 / steps as f64, l * (i + 1) as f64 / steps as f64);
        let xm = 0.5 * (x0 + x1);
        let k = ((xm / l * 10.0) as usize).min(9);
        let t = (xm - p[k].0) / (p[k + 1].0 - p[k].0);
        let pm = p[k].1 + (p[k + 1].1 - p[k].1) * t;
        cd += (pm - 1.0) / q * (r(x1) * r(x1) - r(x0) * r(x0));
    }
    cd
}

/// Axial pressure drag coefficient (friction off) on area `area` of a body
/// flown nose first at Mach `mach`, its base's share −C_pb(M)·A_b/A
/// (`aero::base`, the published base pressure) apart: (total, forebody).
fn drag(b: &AeroBake, mach: f64, cd0: f64, area: f64, base_area: f64) -> (f64, f64) {
    let (force, _) = aero_forces(b, &flow(mach), cd0);
    let cd = -force.z / (1000.0 * area);
    (cd, cd - sim::aero::base::pressure(mach) * base_area / area)
}

/// The test's own solvers against what they reproduce: Taylor-Maccoll for
/// a 10° cone at Mach 2 (NACA 1135, chart 6: p_c/p∞ ≈ 1.29, C_p 0.1045);
/// the shock-expansion solver on the fineness-3 ogive at Mach 3 against
/// Syvertson & Dennis' Fig. 3(c) (p/p∞ 2.65 at the vertex, 2.07 at x/l
/// 0.2, 1.45 at 0.5, 0.80 at 1.0, read from the figure ±0.03).
#[test]
fn the_references_reproduce_their_sources() {
    let cp = taylor_maccoll_cp(2.0, 10.0 * DEG);
    println!("Taylor-Maccoll 10° M 2: C_p {cp:.4}");
    assert!((cp - 0.1045).abs() < 0.002);
    let l = 6.0;
    let rho = (1.0 + l * l) / 2.0;
    let p = shock_expansion(
        3.0,
        |x| ogive_radius(1.0, l, l - x),
        |x| (l - x) / (rho * rho - (l - x) * (l - x)).sqrt(),
        l,
        10,
    );
    for (i, want) in [(0, 2.65), (2, 2.07), (5, 1.45), (10, 0.80)] {
        println!("shock-expansion x/l {:.1}: p/p∞ {:.3} (TN 3527 fig. 3(c) {want})", p[i].0 / l, p[i].1);
        assert!((p[i].1 - want).abs() < 0.03, "x/l {}", p[i].0 / l);
    }
}

/// The Mach numbers of the curves.
const MACHS: [f64; 19] =
    [0.5, 0.8, 0.9, 1.0, 1.1, 1.2, 1.3, 1.5, 1.75, 2.0, 2.5, 3.0, 3.5, 4.0, 5.0, 6.0, 8.0, 10.0, 15.0];

/// **A1** (fixed): sharp cones of 10° and 15° (Cd₀ 0.4, as every build
/// has) take Taylor-Maccoll's forebody drag within 8 % from Mach 1.5 to
/// 15 (measured: worst −7.5 % for 15° at Mach 1.5, where Rasmussen's closed
/// form runs low near detachment; within 2.5 % from Mach 2). Before the fix
/// (2026-12-07): 0.78, 0.68, 0.47, 0.26 for 10° at Mach 1.5, 2, 3, 4
/// against 0.124, 0.105, 0.088, 0.079 (5-6 times), and Newtonian's 0.056
/// against 0.072 at Mach 6.
#[test]
fn sharp_cones_take_taylor_maccolls_drag() {
    let mut rows = Vec::new();
    let mut worst = 0.0f64;
    let (c10, c15) = (cone(10.0 * DEG), cone(15.0 * DEG));
    for &m in &MACHS {
        let (t10, f10) = drag(&c10, m, 0.4, PI, PI);
        let (t15, f15) = drag(&c15, m, 0.4, PI, PI);
        let (r10, r15) = if m >= 1.5 {
            (taylor_maccoll_cp(m, 10.0 * DEG), taylor_maccoll_cp(m, 15.0 * DEG))
        } else {
            (f64::NAN, f64::NAN)
        };
        println!(
            "cone M {m}: 10° forebody {f10:.4} (TM {r10:.4}, {:+.1} %), 15° {f15:.4} (TM {r15:.4}, {:+.1} %)",
            (f10 / r10 - 1.0) * 100.0,
            (f15 / r15 - 1.0) * 100.0
        );
        if m >= 1.5 {
            worst = worst.max((f10 / r10 - 1.0).abs()).max((f15 / r15 - 1.0).abs());
        }
        rows.push(vec![m, t10, f10, r10, t15, f15, r15]);
    }
    write_csv(
        "verify_drag_cone",
        "mach,cone10_cd_total,cone10_cd_forebody,cone10_taylor_maccoll,cone15_cd_total,cone15_cd_forebody,cone15_taylor_maccoll",
        &rows,
    );
    println!("worst against Taylor-Maccoll: {:.1} %", worst * 100.0);
    assert!(worst < 0.08);
}

/// A tangent ogive of fineness 3 drawn as the catalogue draws a fairing's
/// nose (8 frustums) on a 2-calibre cylinder takes the second-order
/// shock-expansion method's forebody drag within 15 % from Mach 2 to 4,
/// and never less (the tangent cone per cell leaves out the expansion
/// along the curved surface). Measured: +13 %, +7 %, +5 % at Mach 2, 3, 4
/// (0.114, 0.099, 0.090 against 0.101, 0.092, 0.086); before the fix
/// 0.339, 0.251, 0.162.
#[test]
fn a_tangent_ogive_takes_the_shock_expansion_drag() {
    let mut rows = Vec::new();
    let og = ogive(3.0, 8, 2.0);
    for &m in &MACHS {
        let (t, f) = drag(&og, m, 0.4, PI, PI);
        let r = if (2.0..=4.0).contains(&m) { ogive_shock_expansion_cd(3.0, m) } else { f64::NAN };
        println!("ogive f3 M {m}: forebody {f:.4} (shock-expansion {r:.4}, {:+.1} %)", (f / r - 1.0) * 100.0);
        if r.is_finite() {
            assert!(f >= r && f / r - 1.0 < 0.15, "M {m}: {f} against {r}");
        }
        rows.push(vec![m, t, f, r]);
    }
    write_csv("verify_drag_ogive", "mach,ogive3_cd_total,ogive3_cd_forebody,ogive3_shock_expansion", &rows);
}

/// The drag of the shapes above, the sphere and the generic launcher has
/// no jump across Mach 0.3 to 20 (steps of 0.005: the largest step's
/// change is under 0.012, where the transonic blend and the base's
/// published rise are steepest).
#[test]
fn drag_has_no_jumps_across_mach() {
    let launcher = sim::craft::craft_of(&sim::craft::from_model::id("small-launcher"));
    let design = launcher.design();
    let shapes: Vec<(&str, AeroBake, f64)> = vec![
        ("cone 10°", cone(10.0 * DEG), 0.4),
        ("ogive f3", ogive(3.0, 8, 2.0), 0.4),
        ("sphere", sphere(), 0.4),
        ("launcher", design.bake.clone(), design.cd0),
    ];
    for (name, b, cd0) in &shapes {
        let area = b.sums_at(-DVec3::Z).area;
        let cd = |m: f64| -aero_forces(b, &flow(m), *cd0).0.z / (1000.0 * area);
        let (mut worst, mut at) = (0.0f64, 0.0);
        let mut m = 0.3;
        let mut last = cd(m);
        while m < 20.0 {
            m += 0.005;
            let now = cd(m);
            if (now - last).abs() > worst {
                (worst, at) = ((now - last).abs(), m);
            }
            last = now;
        }
        println!("{name}: largest change per 0.005 of Mach {worst:.5} at M {at:.3}");
        assert!(worst < 0.012, "{name}: {worst} at M {at}");
    }
}

/// Krumins' recommended sphere drag at Re 10⁴ (NOLTR 72-34, Table I): (M, C_D).
const KRUMINS_RE1E4: [(f64, f64); 12] = [
    (0.5, 0.440),
    (0.8, 0.523),
    (0.9, 0.585),
    (1.0, 0.710),
    (1.1, 0.857),
    (1.2, 0.927),
    (1.6, 0.962),
    (2.0, 0.978),
    (2.6, 0.994),
    (3.0, 1.008),
    (3.6, 1.028),
    (4.0, 1.040),
];

/// The sphere (radius 1) at Mach `mach` and Re 10⁴ on its diameter, with
/// the sim's friction: its whole drag coefficient on its disc.
fn sphere_cd(b: &AeroBake, mach: f64, cd0: f64) -> f64 {
    let t: f64 = 250.0;
    let a = (1.4 * 287.05 * t).sqrt();
    let f = Flow { reynolds_per_m: 1e4 / 2.0, temperature: t, speed: mach * a, ..flow(mach) };
    let (force, _) = aero_forces(b, &f, cd0);
    -force.z / (1000.0 * PI)
}

/// A sphere at Re 10⁴ (pressure, base and the sim's friction at that
/// Reynolds number) takes Krumins' recommended drag within 10 % from Mach
/// 1.6 to 4 (his table's data scatter about ±7 % near Mach 2). Measured:
/// 5-8 % low (Newtonian on the forebody behind its detached shock, base
/// suction only where it faces downstream past 45°: the attached
/// expansion's suction on its aft shoulder is left out, gap A2), 12 % low
/// at Mach 1.2. Subsonic and transonic follow the craft's Cd₀ (0.4 here, a
/// placeholder) and are written beside the table but not judged.
#[test]
fn a_sphere_takes_krumins_drag() {
    let b = sphere();
    let mut rows = Vec::new();
    let mut worst = 0.0f64;
    for (m, want) in KRUMINS_RE1E4 {
        let cd = sphere_cd(&b, m, 0.4);
        println!("sphere M {m}: C_D {cd:.4} (Krumins {want}, {:+.1} %)", (cd / want - 1.0) * 100.0);
        if m >= 1.6 {
            worst = worst.max((cd / want - 1.0).abs());
        }
        rows.push(vec![m, cd, want]);
    }
    write_csv("verify_drag_sphere", "mach,sphere_cd_re1e4,krumins_1972_re1e4", &rows);
    println!("worst against Krumins from Mach 1.6: {:.1} %", worst * 100.0);
    assert!(worst < 0.10);
}

/// The generic launcher's drag coefficient on its largest section across
/// Mach, with friction at a flight-like Reynolds number (5·10⁶ per metre,
/// 220 K), written for the owner's plot (no reference asserted: the
/// published slender-launcher curves are not yet sourced).
#[test]
fn the_launchers_drag_across_mach() {
    let launcher = sim::craft::craft_of(&sim::craft::from_model::id("small-launcher"));
    let design = launcher.design();
    let area = design.bake.sections.area.iter().copied().fold(0.0, f64::max);
    let mut rows = Vec::new();
    for &m in &MACHS {
        let t: f64 = 220.0;
        let a = (1.4 * 287.05 * t).sqrt();
        let pressure = -aero_forces(&design.bake, &flow(m), design.cd0).0.z / (1000.0 * area);
        let f = Flow { reynolds_per_m: 5e6, temperature: t, speed: m * a, ..flow(m) };
        let total = -aero_forces(&design.bake, &f, design.cd0).0.z / (1000.0 * area);
        println!("launcher M {m}: C_D {total:.4} (pressure {pressure:.4})");
        rows.push(vec![m, total, pressure]);
    }
    write_csv("verify_drag_launcher", "mach,launcher_cd_total,launcher_cd_pressure", &rows);
}
