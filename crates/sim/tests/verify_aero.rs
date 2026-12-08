//! VERIFY (brief-verify.md): aerodynamics against published data and
//! slender-body theory (`docs/technical/physics-verification.md`).
//!
//! The generic launcher's normal force and pitching moment against Munk's
//! slender-body theory with Allen and Perkins' viscous crossflow
//! (Jorgensen, NASA TR R-474, 1977: C_N = (S_b/S) sin 2α cos(α/2) +
//! η C_dc (A_p/S) sin²α; the potential part at the nose's centre of
//! pressure l − V/S_b, the crossflow at the planform's centroid), from the
//! craft's own surface; and its attitude through max-q (the lead's lead,
//! 2026-12-07: FLIGHT-3's run lost attitude near q 30 kPa).

use glam::DVec3;
use sim::aero::{aero_forces, Flow};
use sim::craft::{craft_of, from_model};
use sim::ephem::Ephemeris;
use sim::sol;
use sim::time::Epoch;
use sim::vessel::{Vessel, VesselId};
use sim::world::World;
use std::sync::Arc;

const DEG: f64 = std::f64::consts::PI / 180.0;

fn world() -> World {
    let path = format!("{}/../../{}", env!("CARGO_MANIFEST_DIR"), sol::EPHEMERIS_PATH);
    World::sol(Arc::new(Ephemeris::from_bytes(&std::fs::read(path).unwrap()).unwrap()))
}

fn t0() -> Epoch {
    sol::sol_epoch().add_seconds(2.0 * 86_400.0)
}

/// The free stream at Mach `mach`, the air coming from the nose (+Z)
/// tilted `alpha` toward +X (the nose pitched toward −X relative to the
/// airspeed), no friction.
fn flow(mach: f64, alpha: f64, q: f64) -> Flow {
    let dir = DVec3::new(sim::math::sin(alpha), 0.0, -sim::math::cos(alpha));
    Flow { dir, q, mach, knudsen: 1e-7, gamma: 1.4, temperature: 250.0, speed: mach * 317.0, ..Flow::default() }
}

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

/// The craft's outline r(z) (m) from its surface: the largest distance from
/// the Z axis of the vertices at each station, by station from the nose.
fn outline(craft: &sim::craft::Craft) -> Vec<(f64, f64)> {
    let mut rows: Vec<(f64, f64)> = Vec::new();
    let mut pts: Vec<(f64, f64)> =
        craft.surface.positions.iter().map(|p| (p.z, (p.x * p.x + p.y * p.y).sqrt())).collect();
    pts.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (z, r) in pts {
        match rows.last_mut() {
            Some(last) if (last.0 - z).abs() < 1e-6 => last.1 = last.1.max(r),
            _ => rows.push((z, r)),
        }
    }
    rows
}

/// Slender-body theory for the outline: the reference area (the largest
/// section), the potential C_Nα (2 on the nose's base area) at the nose's
/// centre of pressure (z), and the planform's area and centroid (z) from
/// the tip to the end of the full-diameter body.
struct SlenderBody {
    s_ref: f64,
    z_nose_cp: f64,
    planform: f64,
    z_planform: f64,
}

fn slender_body(outline: &[(f64, f64)]) -> SlenderBody {
    let r_max = outline.iter().map(|p| p.1).fold(0.0, f64::max);
    let tip = outline[0].0;
    // The nose: from the tip to the first station at the full radius.
    let shoulder = outline.iter().position(|p| p.1 > 0.999 * r_max).unwrap();
    let mut volume = 0.0;
    for w in outline[..=shoulder].windows(2) {
        let (h, a, b) = (w[0].0 - w[1].0, w[0].1, w[1].1);
        volume += std::f64::consts::PI * h / 3.0 * (a * a + a * b + b * b);
    }
    let s_ref = std::f64::consts::PI * r_max * r_max;
    let nose = tip - outline[shoulder].0;
    let z_nose_cp = tip - (nose - volume / s_ref);
    // The body ends at the last station at the full radius.
    let end = outline.iter().rposition(|p| p.1 > 0.999 * r_max).unwrap();
    let (mut area, mut moment) = (0.0, 0.0);
    for w in outline[..=end].windows(2) {
        let (h, a, b) = (w[0].0 - w[1].0, w[0].1, w[1].1);
        area += h * (a + b);
        moment += h * (a + b) * 0.5 * (w[0].0 + w[1].0);
    }
    SlenderBody { s_ref, z_nose_cp, planform: area, z_planform: moment / area }
}

/// The generic launcher's normal force and pitching moment about its
/// centre of mass (full, on the pad) at angles of attack of 1° to 4°,
/// subsonic and supersonic, against slender-body theory with crossflow
/// (η 0.66 for its fineness of 12.8, C_dc 1.2: Jorgensen's Figs. 3 and 4):
/// C_N within 15 %, the destabilizing moment within 10 %. The centre of
/// pressure is ahead of the centre of mass (a finless launcher is
/// statically unstable, as Falcon 1 was) by 6 calibres or more.
#[test]
fn the_launchers_normal_force_and_moment_match_slender_body_theory() {
    let w = world();
    let craft = craft_of(&from_model::id("small-launcher"));
    let x = Vessel::coasting(&w, VesselId(1), t0(), w.find("Earth").unwrap().node, DVec3::X * 1e9, DVec3::ZERO, &craft);
    let com = x.mass_props().com.z;
    let sb = slender_body(&outline(&craft));
    let design = craft.design();
    let (eta, cdc) = (0.66, 1.2);
    let q = 27_000.0;
    for mach in [0.5, 0.9, 2.0] {
        for alpha_deg in [1.0, 2.0, 4.0] {
            let a = alpha_deg * DEG;
            let (force, moment) = aero_forces(&design.bake, &flow(mach, a, q), design.cd0);
            let normal = DVec3::new(force.x, force.y, 0.0);
            let zxf = DVec3::Z.cross(normal);
            let z_cp = moment.dot(zxf) / zxf.length_squared();
            let cn = normal.length() / (q * sb.s_ref);
            let potential = sim::math::sin(2.0 * a) * sim::math::cos(0.5 * a);
            let crossflow = eta * cdc * sb.planform / sb.s_ref * sim::math::sin(a).powi(2);
            let cn_ref = potential + crossflow;
            let z_ref = (potential * sb.z_nose_cp + crossflow * sb.z_planform) / cn_ref;
            let (cm, cm_ref) = (cn * (z_cp - com), cn_ref * (z_ref - com));
            println!(
                "M {mach} α {alpha_deg}°: C_N {cn:.4} (theory {cn_ref:.4}, {:+.1} %), z_cp {z_cp:.2} m (theory {z_ref:.2}), moment about the CoM {cm:.4} (theory {cm_ref:.4}, {:+.1} %)",
                (cn / cn_ref - 1.0) * 100.0,
                (cm / cm_ref - 1.0) * 100.0
            );
            assert!((cn / cn_ref - 1.0).abs() < 0.15);
            assert!((cm / cm_ref - 1.0).abs() < 0.10);
            assert!(
                z_cp - com > 6.0 * 2.0 * (sb.s_ref / std::f64::consts::PI).sqrt() * 0.5,
                "statically unstable by 6 calibres"
            );
        }
    }
    println!(
        "nose CP (Munk) {:.3} m, planform {:.2} m² at {:.2} m, CoM {com:.3} m, S_ref {:.3} m²",
        sb.z_nose_cp, sb.planform, sb.z_planform, sb.s_ref
    );
}

const GIMBAL_PARAM: &str = r#"(name: "gimbal_range", class: Geometry, kind: Number(unit: "deg", min: Fixed(0.0), max: Fixed(15.0)), default: 0.0)"#;

/// The generic launcher on its pad, its engines on a `gimbal`° TVC (FLIGHT-3's
/// test variant: the catalogue's engine types have no gimbal yet).
fn launcher_with_tvc(gimbal: f64) -> sim::craft::CraftId {
    use sim::craft_model::load::{load_craft, parse, Library};
    use sim::craft_model::param::{ParamSpec, Value};
    let dir = from_model::data_dir();
    let mut lib = Library::load(&dir).unwrap();
    let spec: ParamSpec = parse(std::path::Path::new("verify_aero.rs"), GIMBAL_PARAM).unwrap();
    lib.parts.get_mut("engine.liquid_gas_generator").unwrap().params.push(spec);
    for d in ["engine-90kN", "engine-35kN-vac"] {
        lib.designs.get_mut(d).unwrap().geometry.insert("gimbal_range".into(), Value::Num(gimbal));
    }
    let file = load_craft(&dir.join("craft/small-launcher.ron")).unwrap();
    let b = sim::craft_model::build::build(&file, &lib, &sim::craft_model::param::Levels::Sandbox).unwrap();
    let def = from_model::craft_def(&b, &lib).unwrap();
    let def = from_model::with_pad(&b, def, "s1_thrust", "bottom").unwrap();
    let id = sim::craft::CraftId(format!("verify-launcher-tvc{gimbal}"));
    sim::craft::registry::register(&id, def);
    id
}

/// **Fails today (the attitude hold, FLIGHT's):** the generic launcher with
/// a 5° gimbal, from Omelek under the generic guidance, keeps its angle of
/// attack under 3° through max-q. Measured (2026-12-07): the angle grows
/// from 0.1° at +33 s to 18° at +42 s (q 30 kPa, Mach 0.9) and it tumbles,
/// while the aero moment at 2° is 43 kN·m against 292 kN·m of gimbal
/// authority. The cause: SAS's hold is a PD loop of fixed natural frequency
/// `HOLD_OMEGA` = 1 rad/s (stiffness I·ω²), and the launcher's aerodynamic
/// negative stiffness (dM/dα)/I passes ω² = 1 s⁻² at +29 s (q 15 kPa) and
/// reaches 2.0 s⁻² at max-q; the closed loop ë + 2ωė + (ω² − M_α/I)e = 0
/// diverges from there. The aero moment itself matches slender-body
/// theory within 3 % (above). About 3 minutes:
/// `cargo test -p sim --test verify_aero -- --ignored max_q`.
#[test]
#[ignore]
fn the_launcher_holds_its_attitude_through_max_q() {
    use sim::craft::state::OrderKind;
    use sim::systems::ascent::{Settings, Target};
    use sim::vessel::Controls;
    let w = world();
    let craft = craft_of(&launcher_with_tvc(5.0));
    let mut x = Vessel::landed_at(&w, VesselId(1), "Earth", 9.048, 167.743, t0(), &craft);
    let target = Target { perigee: 200e3, apogee: 250e3, inclination: 10.0 * DEG };
    let pilot = Controls { throttle: 1.0, sas: true, ..Default::default() };
    x.start_ascent(&w, Settings::new(target), &pilot).unwrap();
    let go = t0().add_seconds(1.0);
    for _ in 0..2 {
        x.order_at(go, OrderKind::Stage).unwrap();
    }
    let mut ids = sim::vessel::VesselIds::default();
    ids.allocate();
    let (mut t, mut worst, mut at_worst, mut rows) = (t0(), 0.0f64, (0.0, 0.0), Vec::new());
    while t < go.add_seconds(60.0) {
        t = t.add_seconds(0.1);
        loop {
            x.advance(&w, t, &pilot, usize::MAX);
            match x.plan_breakup() {
                Some(plan) => {
                    x.split(&w, &plan, &plan.crafts(), &mut ids);
                }
                None => break,
            }
        }
        let (anchor, r, v) = x.state(&w);
        let Some(air) = sim::vessel::air_at(&w, &w.snapshot(x.time), anchor, r, v) else { continue };
        if air.wind.length() < 30.0 {
            continue;
        }
        let aoa = x.attitude.nose().dot(-air.wind.normalize()).clamp(-1.0, 1.0).acos() / DEG;
        // The aerodynamic negative stiffness about the live centre of mass
        // per unit pitch inertia (from the bake at 1°), against the hold's
        // stiffness per inertia, ω² = 1 s⁻².
        let props = x.mass_props();
        let mach = air.wind.length() / air.speed_of_sound;
        let (f1, m1) = aero_forces(&craft.design().bake, &flow(mach, DEG, air.q()), craft.design().cd0);
        let pitch = props.inertia.x_axis.x.max(props.inertia.y_axis.y);
        let m_alpha = (m1 - props.com.cross(f1)).length() / DEG / pitch;
        rows.push(vec![x.time.seconds_since(go), mach, air.q(), aoa, m_alpha, 1.0]);
        if aoa > worst {
            (worst, at_worst) = (aoa, (x.time.seconds_since(go), air.q()));
        }
    }
    println!("largest angle of attack {worst:.2}° at +{:.1} s, q {:.0} Pa", at_worst.0, at_worst.1);
    write_csv(
        "verify_max_q",
        "t_s,mach,q_pa,aoa_deg,aero_stiffness_per_inertia_s2,hold_stiffness_per_inertia_s2",
        &rows,
    );
    assert!(worst < 3.0);
}

/// Flies `x` to `end` in frames of `frame` seconds, splitting off whatever
/// leaves it (the clamps' release).
fn fly_frames(w: &World, x: &mut Vessel, end: Epoch, frame: f64, pilot: &sim::vessel::Controls) {
    let mut ids = sim::vessel::VesselIds::default();
    ids.allocate();
    let start = x.time;
    let n = (end.seconds_since(start) / frame).round() as usize;
    for k in 1..=n {
        let t = if k == n { end } else { start.add_seconds(frame * k as f64) };
        loop {
            x.advance(w, t, pilot, usize::MAX);
            match x.plan_breakup() {
                Some(plan) => {
                    x.split(w, &plan, &plan.crafts(), &mut ids);
                }
                None => break,
            }
        }
    }
}

/// The bug hunt's frame check (rule 4): the generic launcher (5° TVC) lit
/// on its pad at Omelek, released, and climbing under the generic guidance
/// for 12 s (contact, clamps, the fluid network, aero, the attitude hold
/// all live) ends with the same bits flown in 1/60 s frames, in 0.25 s
/// frames and in one jump (measured 2026-12-07: identical, climbing at
/// 56 m/s). About 100 s: `cargo test -p sim --test verify_aero -- --ignored
/// any_frames`.
#[test]
#[ignore]
fn the_launcher_lifts_off_the_same_in_any_frames() {
    use sim::craft::state::OrderKind;
    use sim::systems::ascent::{Settings, Target};
    use sim::vessel::Controls;
    let w = world();
    let craft = craft_of(&launcher_with_tvc(5.0));
    let pilot = Controls { throttle: 1.0, sas: true, ..Default::default() };
    let go = t0().add_seconds(1.0);
    let end = go.add_seconds(12.0);
    let mut bits = Vec::new();
    for frame in [1.0 / 60.0, 0.25, 13.0] {
        let mut x = Vessel::landed_at(&w, VesselId(1), "Earth", 9.048, 167.743, t0(), &craft);
        let target = Target { perigee: 200e3, apogee: 250e3, inclination: 10.0 * DEG };
        x.start_ascent(&w, Settings::new(target), &pilot).unwrap();
        for _ in 0..2 {
            x.order_at(go, OrderKind::Stage).unwrap();
        }
        let t = std::time::Instant::now();
        fly_frames(&w, &mut x, end, frame, &pilot);
        let (_, r, v) = x.state(&w);
        println!("frames of {frame:.4} s: r {r:?} v {v:?} ({:?})", t.elapsed());
        bits.push((r, v, x.attitude.q, x.attitude.omega, x.mass()));
    }
    let (r, v) = (bits[0].0, bits[0].1);
    let climb = v.dot(r.normalize());
    println!("climbing at {climb:.2} m/s");
    assert!(climb > 20.0, "it climbs");
    assert_eq!(bits[0], bits[1], "1/60 s and 0.25 s frames");
    assert_eq!(bits[0], bits[2], "1/60 s frames and one jump");
}

/// Taylor-Maccoll's exact inviscid surface pressure coefficient on a sharp
/// cone of half-angle `cone` (rad) at Mach `mach` (γ 1.4): the shock angle
/// found by bisection so the conical flow behind it, integrated inward
/// from the oblique shock by RK4, meets the cone where V_θ = 0
/// (Anderson, *Modern Compressible Flow*, §10.4).
fn taylor_maccoll_cp(mach: f64, cone: f64) -> f64 {
    let g = 1.4;
    let k = 0.5 * (g - 1.0);
    // The cone angle and surface pressure ratio for shock angle `beta`.
    let solve = |beta: f64| -> (f64, f64) {
        let mn1 = mach * beta.sin();
        let delta = (2.0 / beta.tan() * (mn1 * mn1 - 1.0) / (mach * mach * (g + (2.0 * beta).cos()) + 2.0)).atan();
        let mn2 = ((1.0 + k * mn1 * mn1) / (g * mn1 * mn1 - k)).sqrt();
        let m2 = mn2 / (beta - delta).sin();
        let p2 = 1.0 + 2.0 * g / (g + 1.0) * (mn1 * mn1 - 1.0);
        let v = (2.0 / ((g - 1.0) * m2 * m2) + 1.0).powf(-0.5);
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
        let mc2 = 2.0 / (g - 1.0) * vr * vr / (1.0 - vr * vr);
        let pc = p2 * ((1.0 + k * m2 * m2) / (1.0 + k * mc2)).powf(g / (g - 1.0));
        (th, pc)
    };
    let (mut lo, mut hi) = ((1.0 / mach).asin() + 1e-6, cone + 0.6);
    for _ in 0..60 {
        let mid = 0.5 * (lo + hi);
        if solve(mid).0 < cone {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (solve(0.5 * (lo + hi)).1 - 1.0) / (0.5 * g * mach * mach)
}

/// **Fails today (finding A1, physics-verification.md):** a sharp cone's
/// supersonic forebody drag (its axial force less the base's, `aero::base`)
/// matches Taylor-Maccoll's exact surface pressure within 25 % at Mach 1.5
/// to 4. Measured (2026-12-07, Cd₀ 0.4 as the bridge gives every build): a
/// 10° cone 0.78, 0.68, 0.47, 0.26 against 0.124, 0.105, 0.088, 0.079;
/// a 15° cone 0.84, 0.74, 0.53, 0.33 against 0.240, 0.202, 0.173, 0.161;
/// at Mach 6 (Newtonian) 0.056 and 0.124 against 0.072 and 0.150. The
/// subsonic Cd₀ drag is kept through the supersonic range and the force
/// from Mach 1.2 to 5 is a straight line from Mach 1.2's to Newtonian's,
/// not the wave drag at the Mach flown (slender-body theory alone gives
/// 0.111 for the 10° cone at Mach 1.5, derived).
#[test]
#[ignore]
fn a_sharp_cones_supersonic_drag_matches_taylor_maccoll() {
    use sim::aero::{bake, BakeOptions};
    use sim::craft::cells::build_cells;
    use sim::craft::mesh::union_surface;
    use sim::craft::{CellOptions, Primitive, Resolution, Shape, Skin};
    let skin = Skin {
        areal_mass: 8.1,
        specific_heat: 900.0,
        emissivity: 0.8,
        conductivity: 150.0,
        thickness: 0.003,
        max_k: None,
        coupling: None,
    };
    let mut worst = 0.0f64;
    for half_deg in [10.0f64, 15.0] {
        let h = 1.0 / (half_deg * DEG).tan();
        let prims = vec![Primitive {
            name: "cone".into(),
            shape: Shape::Frustum { base: DVec3::ZERO, axis: DVec3::Z * h, r_base: 1.0, r_top: 0.002 },
            foot: false,
            skin: None,
            nozzle: false,
        }];
        let s = union_surface(&prims, &Resolution::default());
        let cells = build_cells(&s, &prims, &skin, &CellOptions::default());
        let b = bake(&s, &cells, &BakeOptions::default());
        for mach in [1.5, 2.0, 3.0, 4.0, 6.0] {
            let (force, _) = aero_forces(&b, &flow(mach, 0.0, 1000.0), 0.4);
            let cd = -force.z / (1000.0 * std::f64::consts::PI);
            let base = sim::aero::base::correction(mach);
            let exact = taylor_maccoll_cp(mach, half_deg * DEG);
            println!(
                "cone {half_deg}° M {mach}: C_D {cd:.4}, base {base:.4}, forebody {:.4}; Taylor-Maccoll {exact:.4}",
                cd - base
            );
            if mach <= 4.0 {
                worst = worst.max(((cd - base) / exact - 1.0).abs());
            }
        }
    }
    println!("worst forebody drag against Taylor-Maccoll: {:+.0} %", worst * 100.0);
    assert!(worst < 0.25);
}
