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
    let (mut t, mut worst, mut at_worst) = (t0(), 0.0f64, (0.0, 0.0));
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
        if aoa > worst {
            (worst, at_worst) = (aoa, (x.time.seconds_since(go), air.q()));
        }
    }
    println!("largest angle of attack {worst:.2}° at +{:.1} s, q {:.0} Pa", at_worst.0, at_worst.1);
    assert!(worst < 3.0);
}
