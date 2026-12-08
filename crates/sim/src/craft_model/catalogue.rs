//! The parts catalogue for small multi-stage launchers (brief-parts;
//! `docs/technical/part-laws.md`): generic part and component types with
//! their ranges and mass laws, premade designs as points in those ranges,
//! correlation data sets, and craft built from them, as RON files under
//! `data/craft_model/`. No type carries a real vehicle's number (answer 5,
//! D125); a real vehicle is a craft file that picks these parts.

use super::build::Built;
use super::file::CraftFile;
use super::load::{load_craft, Library};
use std::fmt::Write;
use std::path::{Path, PathBuf};

/// The catalogue's directory: `parts/`, `components/`, `designs/`,
/// `correlations/` and `craft/`.
pub fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/craft_model")
}

/// The catalogue's types, designs and fitted data sets. Panics if they do
/// not load.
pub fn library() -> Library {
    Library::load(&dir()).unwrap_or_else(|e| panic!("{e}"))
}

/// The craft file `craft/<name>.ron`. Panics if it does not load.
pub fn craft(name: &str) -> CraftFile {
    load_craft(&dir().join("craft").join(format!("{name}.ron"))).unwrap_or_else(|e| panic!("{e}"))
}

/// The stress craft of `n` parts (n ≥ 4) on the catalogue, for benchmarks
/// and many-part tests (tear-out.md 4.2; the old `craft::stress`'s job; its
/// shape is still the owner's question): a stack of n / 4 generic upper
/// stages, each a thrust structure, its engine, its tank and an interstage
/// up to the next, the lowest stage's thrust structure carrying n mod 4
/// landing legs, so it has exactly n parts. Not a design the game offers.
pub fn stress(n: usize) -> CraftFile {
    use super::file::{Joint, PartRef};
    assert!(n >= 4, "a stress craft has at least one stage of four parts");
    let (stages, legs) = (n / 4, n % 4);
    let part = |id: String, design: &str| PartRef {
        id,
        design: design.into(),
        production: Default::default(),
        operational: Default::default(),
    };
    let joint = |a: (&str, &str), b: (&str, &str)| Joint {
        a: (a.0.to_string(), a.1.to_string()),
        b: (b.0.to_string(), b.1.to_string()),
        roll_deg: 0.0,
    };
    let (mut parts, mut joints) = (Vec::with_capacity(n), Vec::with_capacity(n));
    for i in 0..stages {
        let [t, e, k, s] = ["thrust", "engine", "tank", "interstage"].map(|w| format!("{w}_{i}"));
        parts.push(part(t.clone(), if i == 0 { "thrust-1.6m-1e-legs" } else { "thrust-1.6m-1e" }));
        parts.push(part(e.clone(), "engine-35kN-vac"));
        parts.push(part(k.clone(), "tank-1.6m-cb-2m"));
        parts.push(part(s.clone(), "interstage-1.6m"));
        joints.push(joint((&t, "engine.0"), (&e, "mount")));
        joints.push(joint((&t, "top"), (&k, "bottom")));
        joints.push(joint((&k, "top"), (&s, "bottom")));
        if i > 0 {
            joints.push(joint((&format!("interstage_{}", i - 1), "top"), (&t, "bottom")));
        }
    }
    for j in 0..legs {
        let id = format!("leg_{j}");
        parts.push(part(id.clone(), "leg-2m"));
        joints.push(joint(("thrust_0", &format!("leg.{j}")), (&id, "hinge")));
    }
    CraftFile { name: format!("stress-{n} (catalogue)"), parts, joints, groups: Default::default() }
}

/// One line of a mass breakdown: the part, the piece or component, its
/// mass (kg) and the law that gave it.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub part: String,
    pub what: String,
    pub mass: f64,
    pub law: String,
}

/// Every piece of every part's dry mass, shells first, then components.
pub fn breakdown(b: &Built) -> Vec<Line> {
    let mut out = Vec::new();
    for p in &b.parts {
        for l in &p.shape.lines {
            out.push(Line { part: p.id.clone(), what: l.what.clone(), mass: l.mass, law: l.law.clone() });
        }
        for c in &p.components {
            let what = format!("{} ({})", c.name, c.type_id);
            out.push(Line { part: p.id.clone(), what, mass: c.mass, law: c.law.clone() });
        }
    }
    out
}

/// The breakdown as text: a line per piece, each part's total, each group's
/// and the craft's dry mass.
pub fn report(b: &Built, file: &CraftFile) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "{}: dry mass by part, piece and law (kg)", b.name);
    let lines = breakdown(b);
    for (i, p) in b.parts.iter().enumerate() {
        let _ = writeln!(s, "{:<12} {:>9.2}  {}", p.id, b.dry_mass(i as u32), p.design);
        for l in lines.iter().filter(|l| l.part == p.id) {
            let _ = writeln!(s, "    {:<34} {:>9.3}  {}", l.what, l.mass, l.law);
        }
    }
    for (name, g) in &file.groups {
        let m: f64 = (g.parts.iter()).filter_map(|id| b.part(id)).map(|i| b.dry_mass(i)).sum();
        let _ = writeln!(s, "group {name:<12} {m:>9.2}");
    }
    let total: f64 = (0..b.parts.len() as u32).map(|i| b.dry_mass(i)).sum();
    let _ = writeln!(s, "dry total          {total:>9.2}");
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft_model::build::build;
    use crate::craft_model::design::Design;
    use crate::craft_model::file::{Joint, PartRef};
    use crate::craft_model::laws::{self, ultimate};
    use crate::craft_model::param::{Levels, Value};
    use crate::materials::materials;
    use crate::math::{PI, TAU};

    fn launcher() -> Built {
        build(&craft("small-launcher"), &library(), &Levels::Sandbox).unwrap_or_else(|e| panic!("{e:#?}"))
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-9 * b.abs().max(1.0)
    }

    /// Every type, design and data set of the catalogue loads and checks,
    /// and every element model name is a plain generic one (the contract
    /// with NETWORKS, brief-parts).
    #[test]
    fn the_catalogue_loads() {
        let lib = library();
        assert!(lib.parts.len() >= 8 && lib.components.len() >= 11, "{} {}", lib.parts.len(), lib.components.len());
        // The committed data sets fit, each over several units (D138).
        for (set, n) in [
            ("turbopumps", 16),
            ("electromechanical_actuators", 7),
            ("c_band_transponders", 3),
            ("cold_gas_thrusters", 5),
            ("imus", 9),
            ("gnss_receivers", 9),
            ("radios", 15),
            ("pdus", 18),
        ] {
            assert_eq!(lib.fits[set][&None].n, n, "{set}");
        }
        assert_eq!(lib.fits["imus"][&Some("mems".to_string())].n, 5);
        assert!(!lib.fits["imus"].contains_key(&Some("fog".to_string())), "two units are too few");
        let known = [
            "tank_compartment",
            "gas_volume",
            "line",
            "valve",
            "actuator",
            "computer",
            "load",
            "pressure_tap",
            "sensor",
            "battery",
            "cold_gas_thruster",
            "chamber",
            "pump",
            "turbine",
            "gas_generator",
            "regulator",
            "wire",
            "radio",
            "solar_array",
        ];
        let models = (lib.parts.values().flat_map(|t| &t.elements))
            .chain(lib.components.values().flat_map(|t| &t.elements))
            .map(|e| e.model.as_str());
        for m in models {
            assert!(known.contains(&m), "model {m:?}: add it to brief-parts' list for NETWORKS");
        }
        // No catalogue type names a vehicle (D125): ids are generic.
        for id in lib.parts.keys().chain(lib.components.keys()) {
            assert!(!["falcon", "merlin", "kestrel", "electron", "rutherford"].iter().any(|v| id.contains(v)), "{id}");
        }
    }

    /// The generic launcher builds: every part placed, the fairing's loop
    /// closed, the feed nets joined from tank to every engine.
    #[test]
    fn the_generic_launcher_builds() {
        let b = launcher();
        assert_eq!(b.parts.len(), 15);
        assert_eq!(b.joints.len(), 15, "fourteen joints place the parts, one closes the fairing");
        let z = |id: &str| b.parts[b.part(id).unwrap() as usize].pose.pos.z;
        // The stack, bottom to top (craft axes: the first tank's aft end at 0).
        assert!(z("s1_thrust") < 0.0 && z("interstage") > 9.0 && z("s2_tank") > z("interstage"));
        assert!(z("payload") > z("adapter") && z("adapter") > z("s2_tank"));
        assert_eq!(z("fairing_a"), z("fairing_b"));
        // The engine pattern: one on the axis, four on a 1 m circle.
        let e = |i: usize| b.parts[b.part(&format!("s1_engine_{i}")).unwrap() as usize].pose.pos;
        assert!(e(0).x.abs() < 1e-12 && (e(1).x - 0.5).abs() < 1e-12 && (e(3).x + 0.5).abs() < 1e-12);
        // LOX reaches all five first-stage engines' valves through the
        // manifold, and the RP-1 too (each across two joints).
        let fluids = b.network(crate::craft_model::types::Domain::Fluids);
        for i in 0..5 {
            let valve = format!("s1_engine_{i}:ox_valve/valve");
            assert!(fluids.connected(("s1_tank/lower", "outlet"), (&valve, "in")), "engine {i} on the LOX");
            let valve = format!("s1_engine_{i}:fuel_valve/valve");
            assert!(fluids.connected(("s1_tank/upper", "outlet"), (&valve, "in")), "engine {i} on the RP-1");
        }
        assert!(fluids.connected(("s2_tank/lower", "outlet"), ("s2_engine:ox_valve/valve", "in")));
        assert!(!fluids.connected(("s1_tank/lower", "outlet"), ("s2_engine:ox_valve/valve", "in")), "stages apart");
    }

    /// The breakdown against hand arithmetic (brief-parts step 4): the first
    /// stage's tank wall by wall, a shell, a fairing half, a pressurant
    /// bottle, the battery, a spring; the parts sum to the craft.
    #[test]
    fn the_mass_breakdown_by_hand() {
        let b = launcher();
        let m = materials();
        let al = m.get("al-2219").unwrap();
        let (r, h, rho, sigma, e) = (0.8, 0.6, al.density, ultimate(al), al.modulus);
        let gamma = crate::catalog::KNOCKDOWN;
        // First-stage tank: 3.5 bar at 1.4, 400 kN held by 2 bar. The hoop
        // wall (0.90 mm) and the pressure-held buckling wall are both under
        // the 1.2 mm gauge, which governs; without the 2 bar, buckling would
        // (2.47 mm, the skirts' wall).
        let s1 = &b.parts[0];
        let hoop = 1.4 * 3.5e5 * r / sigma;
        let bare = (1.4 * 4.0e5 / (TAU * gamma * 0.605 * e)).sqrt();
        let held = laws::buckling_thickness(4.0e5, r, e, 1.4, 2.0e5);
        assert!(hoop < 0.0012 && held < 0.0012 && bare > 0.0012, "{hoop} {held} {bare}");
        let barrel_t = s1.shape.derived["barrel_wall"].num().unwrap();
        assert_eq!((barrel_t, &s1.shape.derived["barrel_governs"]), (0.0012, &Value::Text("minimum gauge".into())));
        let crown = (1.4 * 3.5e5 * r / (2.0 * 0.75 * sigma)).max(0.0012);
        let skirt = bare.max(0.0012);
        // Stiffening (the types' defaults, part-laws 2.6): four ring frames
        // (the head junctions and the skirts' ends) of the 40 mm section at
        // gauge, h + 2h/3 of 1.2 mm sheet; weld lands at 0.65 where the hoop
        // wall over the weld's efficiency passes the gauge: 9 m in 2 m
        // segments (4 welds) and three heads, 7 round welds, and three 2.5 m
        // sheets round (3 long welds of 9 m), 50 mm wide.
        let rings = 4.0 * TAU * r * (0.0012 * 0.04 * 5.0 / 3.0) * rho;
        let need = hoop.max(held);
        assert!(need / 0.65 > 0.0012, "{need}");
        let lands = (7.0 * TAU * r + 3.0 * 9.0) * 0.05 * (need / 0.65 - 0.0012) * rho;
        let tank = TAU * r * 9.0 * barrel_t * rho
            + 3.0 * laws::dome_area(r, h) * crown * rho
            + 2.0 * TAU * r * h * skirt * rho
            + rings
            + lands;
        assert!(close(s1.shape.shell_mass, tank), "{} vs {tank}", s1.shape.shell_mass);
        // The volumes: 62 % of the barrel below the bulkhead.
        let disc = PI * r * r;
        assert!(close(s1.shape.volumes["lower"], disc * 0.675 * 9.0));
        // Interstage: 1.8 m of 2219 carrying 400 kN × 1.4 on Z stringers in
        // three 0.6 m bays (Farrar's √(N·L/E)/0.81), four frames.
        let is = &b.parts[b.part("interstage").unwrap() as usize];
        let n = 1.4 * 4.0e5 / (TAU * r);
        let skin = ((n * 0.6 / e).sqrt() / 0.81).max(0.0012);
        let shanley = 6.0 * (4.0e5 * r / 2.0 * 1.6 * 1.6 / (16000.0 * 0.6)) / (e * 0.04 * 0.04);
        let frame = shanley.max(0.0012 * 0.04 * 5.0 / 3.0);
        let interstage = TAU * r * 1.8 * skin * rho + 4.0 * TAU * r * frame * rho;
        assert!(close(is.shape.shell_mass, interstage), "{} vs {interstage}", is.shape.shell_mass);
        assert!(interstage < 0.6 * TAU * r * 1.8 * bare * rho, "stringers beat the monocoque wall");
        // A fairing half: half the area of a carbon-faced honeycomb sandwich.
        let fa = &b.parts[b.part("fairing_a").unwrap() as usize];
        // Sized for 25 kPa at max-q (part-laws 2.3): the faces stay at 0.6 mm,
        // the core is what 3·D/r³ needs.
        let (tf, tc) = laws::sandwich_under_pressure(2.5e4, r, 1.4, m.get("cfrp").unwrap(), 0.0006, 0.01);
        assert!(tf == 0.0006 && tc > 0.01, "{tf} {tc}");
        let areal = 2.0 * tf * m.get("cfrp").unwrap().density + tc * m.get("al-honeycomb").unwrap().density;
        assert!(close(fa.shape.derived["areal_mass"].num().unwrap(), areal));
        // A 120 L bottle at 300 bar × 1.5: (3/2)·sf·p·V·ρ/σ of carbon plus
        // its 1 mm aluminium liner.
        let he = s1.components.iter().find(|c| c.name == "he_1").unwrap();
        let cfrp = m.get("cfrp").unwrap();
        let rb = laws::sphere_radius(0.12);
        let bottle = 1.5 * 1.5 * 3.0e7 * 0.12 * cfrp.density / ultimate(cfrp)
            + 4.0 * PI * rb * rb * 0.001 * m.get("al-6061").unwrap().density;
        assert!(close(he.mass, bottle), "{} vs {bottle}", he.mass);
        // The battery: 16 cells of 16.2 Wh at 140 Wh/kg, plus its case.
        let ad = &b.parts[b.part("adapter").unwrap() as usize];
        let bat = ad.components.iter().find(|c| c.name == "battery").unwrap();
        let cells = 16.0 * 4.5 * 3.6 / 140.0;
        assert!(bat.mass > cells && bat.mass < cells * 1.2, "{} vs cells {cells}", bat.mass);
        // A 250 J spring of 301: 4·G·U/τ²·ρ.
        let s301 = m.get("stainless-301").unwrap();
        let spring = 4.0 * (s301.modulus / 2.6) * 250.0 / (0.45 * ultimate(s301)).powi(2) * s301.density;
        assert!(close(is.components.iter().find(|c| c.name == "spring_1").unwrap().mass, spring));
        // Every part's derived mass is its pieces; the lines sum to the craft.
        let total: f64 = breakdown(&b).iter().map(|l| l.mass).sum();
        let parts: f64 = b.parts.iter().map(|p| p.derived_mass).sum();
        assert!(close(total, parts), "{total} vs {parts}");
        assert!(report(&b, &craft("small-launcher")).contains("dry total"));
    }

    /// The turbopump data set (SP-8107 Table I) fits to the least-squares
    /// line computed independently (Python over the same 16 rows: a 0.12182,
    /// b 0.48957, scatter 0.5639); the first-stage engine's turbopump is
    /// that fit at its shaft power, its pumps' ṁ·Δp/(ρ·η) by hand.
    #[test]
    fn engines_by_their_laws() {
        let lib = library();
        let fit = lib.fits["turbopumps"][&None];
        assert_eq!(fit.n, 16);
        assert!((fit.a - 0.12182).abs() < 5e-5 && (fit.b - 0.48957).abs() < 5e-5, "{fit:?}");
        assert!((fit.scatter - 0.5639).abs() < 5e-4, "{fit:?}");
        let b = launcher();
        let e = &b.parts[b.part("s1_engine_0").unwrap() as usize];
        // What the engine boundary reads: parameters and derived values.
        let num = |k: &str| e.value(k).and_then(Value::num).unwrap();
        assert!(close(num("exit_radius"), 0.24) && num("chamber_pressure") == 5.0e6 && num("mixture_ratio") == 2.3);
        let tp = e.components.iter().find(|c| c.name == "turbopump").unwrap();
        let f = crate::fluids::fluids();
        let (lox, rp1) = (f.liquid("LOX").unwrap().density(90.0), f.liquid("RP-1").unwrap().density(290.0));
        let power = 23.2 * 6.2e6 / (lox * 0.65) + 10.7 * 7.5e6 / (rp1 * 0.65);
        assert!(close(tp.derived["shaft_power"].num().unwrap(), power));
        assert!(close(tp.mass, fit.a * power.powf(fit.b)), "{} vs {}", tp.mass, fit.a * power.powf(fit.b));
        // Every engine piece is a law's: no stated mass but the valves' and
        // the controller's (their data sets are next, part-laws 5).
        for c in &e.components {
            let stated = c.law.contains("parameter");
            assert_eq!(stated, c.type_id == "valve.propellant" || c.type_id == "controller.engine", "{}", c.name);
        }
        // The upper engine's niobium extension is most of its nozzle's mass.
        let s2 = &b.parts[b.part("s2_engine").unwrap() as usize];
        let line = |w: &str| s2.shape.lines.iter().find(|l| l.what == w).unwrap().mass;
        assert!(line("nozzle extension") > line("nozzle"));
    }

    /// The build checks a pressure-fed engine against its tanks (part-laws
    /// 7): the 1 MPa pressure-fed engine needs 1.2 MPa at its injector, so
    /// the 3 bar upper-stage tank is refused and a 1.5 MPa one builds; the
    /// fixture's engine states no cycle and is only warned about. Each
    /// bottle reaches its compartment through a regulator.
    #[test]
    fn feeds_are_checked() {
        let mut lib = library();
        let mut file = craft("small-launcher");
        let s2 = file.parts.iter().position(|p| p.id == "s2_engine").unwrap();
        file.parts[s2].design = "engine-30kN-pf".into();
        let errors = build(&file, &lib, &Levels::Sandbox).unwrap_err();
        assert!(errors.iter().any(|e| e.contains("needs 1.20 MPa") && e.contains("s2_tank")), "{errors:#?}");
        let mut strong: Design = lib.designs["tank-1.6m-cb-2m"].clone();
        strong.id = "tank-1.6m-cb-2m-15bar".into();
        strong.geometry.insert("design_pressure".into(), Value::Num(1.5e6));
        lib.designs.insert(strong.id.clone(), strong);
        let tank = file.parts.iter().position(|p| p.id == "s2_tank").unwrap();
        file.parts[tank].design = "tank-1.6m-cb-2m-15bar".into();
        let b = build(&file, &lib, &Levels::Sandbox).unwrap_or_else(|e| panic!("{e:#?}"));
        assert!(b.warnings.is_empty(), "{:?}", b.warnings);
        // The thicker tank is heavier by its walls, as the laws say.
        assert!(b.parts[tank].derived_mass > launcher().parts[tank].derived_mass);
        let fixture =
            build(&crate::craft_model::small::rocket(), &crate::craft_model::small::library(), &Levels::Sandbox);
        assert!(fixture.unwrap().warnings.iter().any(|w| w.contains("not checked")));
        // Regulators between the bottles and the tanks.
        let fl = launcher();
        let fluids = fl.network(crate::craft_model::types::Domain::Fluids);
        let at = |e: &str, t: &str| fluids.net_of(e, t).unwrap();
        assert_eq!(at("s1_tank:he_1/bottle", "port"), at("s1_tank:reg_1/regulator", "in"));
        assert_eq!(at("s1_tank:reg_1/regulator", "out"), at("s1_tank/lower", "pressurant"));
        assert_ne!(at("s1_tank:he_1/bottle", "port"), at("s1_tank/lower", "pressurant"));
        assert_eq!(at("s2_tank:reg_2/regulator", "out"), at("s2_tank/upper", "pressurant"));
    }

    /// The engines and the avionics are on a battery (NETWORKS-2's gap):
    /// each engine controller reaches its engine bay's battery through the
    /// mount's power port and the bay's harness; the equipment bay's
    /// computer, IMU, GNSS receiver and radio reach the adapter's battery
    /// through its distribution unit and harness; the stages' buses apart.
    #[test]
    fn every_load_is_on_a_battery() {
        use crate::craft_model::types::Domain;
        let b = launcher();
        let power = b.network(Domain::Power);
        let s1 = ("s1_thrust:battery/battery", "out");
        for i in 0..5 {
            let ecu = format!("s1_engine_{i}:controller/power");
            assert!(power.connected(s1, (&ecu, "in")), "engine {i}");
        }
        let s2 = ("s2_thrust:battery/battery", "out");
        for load in ["controller/power", "tvc_pitch/motor", "tvc_yaw/motor"] {
            assert!(power.connected(s2, (&format!("s2_engine:{load}"), "in")), "{load}");
        }
        let ad = ("adapter:battery/battery", "out");
        for load in ["computer/power", "imu/power", "gnss/power", "radio/power"] {
            assert!(power.connected(ad, (&format!("adapter:{load}"), "in")), "{load}");
        }
        assert!(!power.connected(s1, s2) && !power.connected(s2, ad), "each bay its own bus");
        // The harness is a wire of copper by its law, its resistance derived.
        let bay = &b.parts[b.part("s1_thrust").unwrap() as usize];
        let h = bay.components.iter().find(|c| c.name == "harness").unwrap();
        let m = materials();
        let (cu, etfe) = (m.get("copper-c11000").unwrap(), m.get("etfe").unwrap());
        let (mass, ohm) = laws::harness(2.0, 3.0, 5.19e-7, 2.5e-4, 1.7241e-8, cu, etfe);
        assert!(close(h.mass, mass) && close(h.derived["resistance"].num().unwrap(), ohm), "{} {ohm}", h.mass);
        // The flight computer is its own type; the engines' controllers theirs.
        let types = |p: &str| -> Vec<String> {
            b.parts[b.part(p).unwrap() as usize].components.iter().map(|c| c.type_id.clone()).collect()
        };
        assert!(types("adapter").contains(&"computer.flight".to_string()));
        assert!(types("s1_engine_0").contains(&"controller.engine".to_string()));
        assert!(b.parts.iter().all(|p| p.id == "adapter" || !types(&p.id).iter().any(|t| t.starts_with("computer."))));
    }

    /// The clamshell (owner, 2026-12-07): each fairing half turns about the
    /// base ring's tangent farthest from its seam, +X through (0, −r) for
    /// the first half and −X through (0, +r) for the second, so a positive
    /// turn swings its top outward; the hinge lets go at 30°. An engine's
    /// gimbal pivots at its mount about its thrust axis, 5° either way.
    #[test]
    fn hinges_and_gimbals_give_the_flight_side_their_data() {
        use crate::craft::place::hinge;
        use crate::craft_model::mount::Motion;
        let b = launcher();
        let joint = |a: &str, c: &str| {
            let (pa, pc) = (b.part(a).unwrap(), b.part(c).unwrap());
            (b.joints.iter()).position(|j| (j.a.0, j.b.0) == (pa, pc) || (j.a.0, j.b.0) == (pc, pa)).unwrap()
        };
        let base_z = b.parts[b.part("fairing_a").unwrap() as usize].pose.pos.z;
        for (half, side) in [("fairing_a", -1.0), ("fairing_b", 1.0)] {
            let h = b.articulation(joint("adapter", half)).expect("a hinge");
            assert_eq!((h.motion, h.moving, h.range, h.stiffness), (Motion::Hinge, b.part(half).unwrap(), 30.0, 0.0));
            assert!((h.point - glam::DVec3::new(0.0, side * 0.8, base_z)).length() < 1e-12, "{:?}", h.point);
            assert!((h.axis - glam::DVec3::X * -side).length() < 1e-12, "{:?}", h.axis);
            // The nose tip swings outward (away from the seam plane y = 0).
            let tip = glam::DVec3::new(0.0, 0.0, base_z + 3.4);
            let swung = hinge(h.point, h.axis, 10.0).point(tip);
            assert!(swung.y * side > 0.5, "{half}: {swung:?}");
        }
        assert!(b.articulation(joint("fairing_a", "fairing_b")).is_none(), "the seam is fixed");
        let g = b.articulation(joint("s1_thrust", "s1_engine_1")).expect("a gimbal");
        let e1 = &b.parts[b.part("s1_engine_1").unwrap() as usize];
        assert_eq!((g.motion, g.moving, g.range), (Motion::Gimbal, b.part("s1_engine_1").unwrap(), 5.0));
        assert!((g.point - e1.pose.pos).length() < 1e-12 && (g.axis - glam::DVec3::Z).length() < 1e-12);
        assert!(b.articulation(joint("s1_tank", "s1_thrust")).is_none());
        // The other layout stays a design: a ring base builds with no hinge.
        let mut lib = library();
        for (id, key) in [("fairing-1.6m-ogive", "base"), ("adapter-1.6m-937", "fairing_base")] {
            lib.designs.get_mut(id).unwrap().geometry.insert(key.into(), Value::Text("ring".into()));
        }
        let ringed = build(&craft("small-launcher"), &lib, &Levels::Sandbox).unwrap_or_else(|e| panic!("{e:#?}"));
        assert!(ringed.articulation(joint("adapter", "fairing_a")).is_none());
    }

    /// The thruster fixture (tear-out.md 4.1): the upper stage with its
    /// payload builds; its eight cold-gas thrusters sit where their fills
    /// place them, feed from the nitrogen bottle through the isolation valve
    /// and the regulator, and answer to the flight computer; their torques
    /// cover both ways about every axis, the roll couples with no net force.
    #[test]
    fn the_thruster_fixture() {
        use crate::craft_model::types::Domain;
        let b = build(&craft("upper-stage"), &library(), &Levels::Sandbox).unwrap_or_else(|e| panic!("{e:#?}"));
        assert_eq!(b.parts.len(), 5);
        let ad = &b.parts[b.part("adapter").unwrap() as usize];
        let thrusters: Vec<_> = ad.components.iter().filter(|c| c.type_id == "thruster.cold_gas").collect();
        assert_eq!(thrusters.len(), 8);
        let fluids = b.network(Domain::Fluids);
        let data = b.network(Domain::Data);
        let (mut torque_pos, mut torque_neg) = (glam::DVec3::ZERO, glam::DVec3::ZERO);
        for t in &thrusters {
            let place = t.place.expect("placed");
            let name = format!("adapter:{}/thruster", t.name);
            assert!(fluids.connected(("adapter:n2/bottle", "port"), (&name, "in")), "{}", t.name);
            assert!(data.connected(("adapter:computer/bus", "port"), (&format!("adapter:{}/valve", t.name), "bus")));
            let (r, f) = (ad.pose.point(place.pos), ad.pose.dir(place.normal) * 10.0);
            let tq = r.cross(f);
            torque_pos = torque_pos.max(tq);
            torque_neg = torque_neg.min(tq);
            assert!(t.law.contains("extrapolated"), "10 N is past the data set's 3.6 N: {}", t.law);
        }
        assert!(torque_pos.min_element() > 7.0 && torque_neg.max_element() < -7.0, "{torque_pos} {torque_neg}");
        let couple: glam::DVec3 = ["rcs_5", "rcs_6"]
            .iter()
            .map(|n| ad.components.iter().find(|c| c.name == *n).unwrap().place.unwrap().normal)
            .sum();
        assert!(couple.length() < 1e-12, "a roll couple has no net force");
        // The isolation valve is shut until commanded: the gas waits.
        let iso = ad.components.iter().find(|c| c.name == "rcs_iso").unwrap();
        assert_eq!(iso.values["state"], Value::Text("closed".into()));
        // Every load on a battery, the flight computer in the equipment bay.
        let power = b.network(Domain::Power);
        assert!(power.connected(("adapter:battery/battery", "out"), ("adapter:computer/power", "in")));
        assert!(power.connected(("s2_thrust:battery/battery", "out"), ("s2_engine:controller/power", "in")));
    }

    /// Falcon 1 Flight 4 built from the catalogue like a player would (D137;
    /// falcon1.md 10.2): it builds; its tanks hold the guide's propellant
    /// (21,491 kg and 4,037 kg at the loaded splits) at their fills; its
    /// stack from the Merlin's nozzle exit to the fairing's tip is the
    /// drawing's 22.0 m within the drawing's tolerance; the calibration log
    /// holds each group's published mass beside the derived one with its
    /// residual, not absorbed (the build keeps its own masses: free parameter
    /// "unmodelled mass"), and RatSat's 165 kg exactly.
    #[test]
    fn falcon1_flight4_from_the_catalogue() {
        use crate::craft_model::calibration::Scope;
        let file = craft("falcon1-flight4");
        let b = build(&file, &library(), &Levels::Sandbox).unwrap_or_else(|e| panic!("{e:#?}"));
        let f = crate::fluids::fluids();
        let (lox, rp1) = (f.liquid("LOX").unwrap().density(90.0), f.liquid("RP-1").unwrap().density(290.0));
        let held = |tank: &str| {
            let p = &b.parts[b.part(tank).unwrap() as usize];
            let fill = |k: &str| p.values[k].num().unwrap();
            (p.shape.volumes["upper"] * fill("upper_fill") * lox, p.shape.volumes["lower"] * fill("lower_fill") * rp1)
        };
        let ((o1, f1), (o2, f2)) = (held("s1_tank"), held("s2_tank"));
        println!("stage 1 holds {o1:.0} kg LOX and {f1:.0} kg RP-1; stage 2 {o2:.0} and {f2:.0}");
        assert!((o1 + f1) > 21_491.0 && (o1 + f1) < 1.08 * 21_491.0 && (o1 / f1 - 2.15).abs() < 0.15);
        assert!((o2 + f2) > 4_037.0 && (o2 + f2) < 1.08 * 4_037.0 && (o2 / f2 - 2.32).abs() < 0.15);
        // The stack: the nozzle exit (below the gimbal by the nozzle) to the tip.
        let e = &b.parts[b.part("s1_engine").unwrap() as usize];
        let exit = e.pose.pos.z - e.value("length").and_then(Value::num).unwrap();
        let fa = &b.parts[b.part("fairing_a").unwrap() as usize];
        let tip = fa.pose.pos.z + fa.shape.derived["length"].num().unwrap();
        println!("stack {:.2} m from the nozzle exit to the tip", tip - exit);
        assert!(((tip - exit) - 22.0).abs() < 0.6, "{}", tip - exit);
        // The log: published beside derived, residuals standing.
        for (group, published) in [("stage 1", 1360.8), ("stage 2", 544.3), ("fairing", 145.1)] {
            let r = b.calibration.records.iter().find(|r| r.scope == Scope::Group(group.into())).unwrap();
            let derived: f64 = r.parts.iter().map(|&p| b.parts[p as usize].derived_mass).sum();
            println!("{group}: derived {derived:.1} kg, published {published} kg, residual {:.1} kg", r.residual);
            assert!(r.factor == 1.0 && close(r.derived, derived) && close(r.residual, published - derived));
            assert!(r.parts.iter().all(|&p| b.dry_mass(p) == b.parts[p as usize].derived_mass), "not forced");
        }
        let payload = b.calibration.records.iter().find(|r| r.scope == Scope::Group("payload".into())).unwrap();
        assert!(close(payload.derived, 165.0) && payload.residual.abs() < 1e-9);
        assert!(b.warnings.is_empty(), "{:?}", b.warnings);
    }

    /// The catalogue fixtures the cut-over needs (tear-out.md 4.2, PARTS-4):
    /// the capsule (a pressure cabin with life support, oxygen and nitrogen
    /// into its air, body cells charging its battery, drogues and reefed
    /// mains on its computer), the lander on four hinged legs, the flat
    /// plate. Their masses by hand from part-laws 2.7-2.9 and 3.8-3.10.
    #[test]
    fn the_cut_over_fixtures() {
        use crate::craft_model::mount::Motion;
        use crate::craft_model::types::Domain;
        let lib = library();
        let built = |name: &str| build(&craft(name), &lib, &Levels::Sandbox).unwrap_or_else(|e| panic!("{e:#?}"));
        let m = materials();
        // The plate: 1 m × 1 m × 1 mm of 6061.
        let plate = built("plate");
        assert!(close(plate.parts[0].derived_mass, 0.001 * m.get("al-6061").unwrap().density));
        assert_eq!(plate.parts[0].shape.derived["area"], Value::Num(1.0));
        // The capsule's cabin: a 2 m to 1 m cone 1.6 m long between heads of
        // half its radius; its air the frustum and both heads.
        let cap = built("capsule");
        let cabin = &cap.parts[0];
        let volume = PI * 1.6 / 3.0 * (1.0 + 0.5 + 0.25) + 2.0 / 3.0 * PI * (0.5 + 0.0625);
        assert!(close(cabin.shape.volumes["cabin"], volume), "{}", cabin.shape.volumes["cabin"]);
        // The barrel's hoop at 1 atm and 2.0 is microns: the gauge stands.
        let al = m.get("al-2219").unwrap();
        let slant = (0.25f64 + 1.6 * 1.6).sqrt();
        let barrel = cabin.shape.lines.iter().find(|l| l.what == "barrel").unwrap();
        assert!(close(barrel.mass, PI * 1.5 * slant * 0.0012 * al.density), "{}", barrel.law);
        let c = |n: &str| cabin.components.iter().find(|c| c.name == n).unwrap();
        // The mains: three 15 m canopies, reefed to 12 % at 1.5 kPa.
        let mains = c("mains");
        let s0 = PI * 15.0 * 15.0 / 4.0;
        let load = 1.4 * 1500.0 * 0.8 * s0 * 0.12;
        assert!(close(mains.derived["cd_area"].num().unwrap(), 3.0 * 0.8 * s0));
        assert!(close(mains.derived["max_load"].num().unwrap(), 3.0 * 1.6 * load));
        let nylon = m.get("nylon-66-cord").unwrap();
        let (ls, half): (f64, f64) = (1.15 * 15.0, 0.7 * 7.5);
        let cos = ls / (ls * ls + half * half).sqrt();
        let lines = 1.6 * load / (cos * ultimate(nylon)) * nylon.density * (ls + 7.5);
        let riser = 1.6 * load / ultimate(nylon) * nylon.density * 3.0;
        let cloth = s0 * 0.037;
        let side = ((cloth + lines + riser) / 600.0).cbrt();
        assert!(close(mains.mass, 3.0 * (cloth + lines + riser + 6.0 * side * side * 0.25)), "{}", mains.mass);
        // The sorbent: three crew for five days at 1.04 kg of CO2 a day each.
        let lioh = 3.0 * 5.0 * 1.04 / (0.919 * 0.75);
        assert!(close(c("scrubber").derived["sorbent"].num().unwrap(), lioh));
        assert!(close(c("cells_px").mass, 0.5 * 0.84));
        // On the networks: the cells charge the battery that feeds the fan;
        // the bottles feed the cabin's air; the computer fires the chutes.
        let (power, fluids, data) =
            (cap.network(Domain::Power), cap.network(Domain::Fluids), cap.network(Domain::Data));
        for cells in ["cells_px", "cells_py", "cells_nx", "cells_ny"] {
            let a = format!("cabin:{cells}/array");
            assert!(power.connected((&a, "out"), ("cabin:scrubber/fan", "in")), "{cells}");
        }
        assert!(fluids.connected(("cabin:o2/bottle", "port"), ("cabin:o2_reg/regulator", "in")));
        assert!(fluids.connected(("cabin:o2_reg/regulator", "out"), ("cabin/cabin", "supply")));
        assert!(fluids.connected(("cabin:n2_reg/regulator", "out"), ("cabin/cabin", "supply")));
        for chute in ["drogues", "mains"] {
            let d = format!("cabin:{chute}/deploy");
            assert!(data.connected(("cabin:computer/bus", "port"), (&d, "bus")), "{chute}");
        }
        // The lander: four legs on hinges round the thrust structure's top
        // ring, each swinging its foot outward.
        let lander = built("lander");
        let thrust = lander.part("thrust").unwrap();
        for i in 0..4 {
            let leg = lander.part(&format!("leg_{i}")).unwrap();
            let j = (lander.joints.iter()).position(|j| (j.a.0, j.b.0) == (thrust, leg)).unwrap();
            let h = lander.articulation(j).expect("a hinge");
            assert_eq!((h.motion, h.moving, h.range), (Motion::Hinge, leg, 30.0));
            let lp = &lander.parts[leg as usize];
            let foot = lp.pose.point(glam::DVec3::new(0.0, 0.0, -2.0));
            let out = glam::DVec3::new(foot.x, foot.y, 0.0);
            assert!((out.length() - 0.8).abs() < 1e-9, "{foot:?}");
            let swung = crate::craft::place::hinge(h.point, h.axis, 30.0).point(foot);
            assert!(glam::DVec3::new(swung.x, swung.y, 0.0).length() > 0.8 + 0.9, "{i}: {swung:?}");
            assert!(lp.shape.primitives.iter().any(|p| p.foot), "a foot for the contact model");
        }
        // Each leg absorbs its quarter of 800 kg at 3 m/s over 0.15 m.
        let lp = &lander.parts[lander.part("leg_0").unwrap() as usize];
        let crush = 0.5 * 200.0 * 9.0 / 0.15;
        assert!(close(lp.shape.derived["crush"].num().unwrap(), crush));
        let core = crush / 1.0e6 * 0.15 / 0.7 * m.get("al-honeycomb").unwrap().density;
        assert!(close(lp.shape.lines.iter().find(|l| l.what == "crush core").unwrap().mass, core));
        assert!(lander.warnings.is_empty() && cap.warnings.is_empty(), "{:?} {:?}", lander.warnings, cap.warnings);
    }

    /// The regenerative engines' jackets hold at their design points
    /// (part-laws 4.11; NETWORKS-3's finding at c0e0443: square channels at
    /// 12 m/s let both catalogue engines' throats pass NARloy-Z's 1,330 K):
    /// with the channels the designs now size, every regenerative chamber of
    /// the generic launcher and Falcon 1 keeps its hottest liner wall (Bartz,
    /// `net::jacket`) below 0.8 of its liner's destruction temperature (E: the
    /// design margin) on a jacket drop under 30 % of Pc (E: what the pump's
    /// rise affords).
    #[test]
    fn regenerative_throats_hold_at_their_design_points() {
        use crate::craft_model::network::Owner;
        use crate::craft_model::types::Domain;
        use crate::net::fluid::{specs_from_built, Spec};
        let lib = library();
        let mut seen = 0;
        for name in ["small-launcher", "falcon1-flight4"] {
            let b = build(&craft(name), &lib, &Levels::Sandbox).unwrap_or_else(|e| panic!("{e:#?}"));
            let specs = specs_from_built(&b, &lib, crate::props::Props::standard()).unwrap();
            for (e, s) in b.network(Domain::Fluids).elements.iter().zip(&specs) {
                let (Spec::Chamber { design: Some(d), .. }, Owner::Part(p)) = (s, e.owner) else { continue };
                let bp = &b.parts[p as usize];
                if e.model != "chamber" || bp.value("cooling").and_then(Value::text) != Some("regenerative") {
                    continue;
                }
                let liner = bp.value("liner_material").and_then(Value::text).unwrap();
                let limit = 0.8 * materials().get(liner).unwrap().destruction_k;
                let g = |k: &str| bp.value(k).and_then(Value::num).unwrap();
                println!(
                    "{name} {}: {} channels {:.2} × {:.2} mm, wall {:.0} K (limit {limit:.0}), drop {:.0} % of Pc",
                    e.name,
                    g("channel_count"),
                    g("channel_width") * 1e3,
                    g("channel_height") * 1e3,
                    d.jacket_wall,
                    d.jacket / d.pc * 100.0
                );
                assert!(d.jacket_wall < limit, "{name} {}: {:.0} K", e.name, d.jacket_wall);
                assert!(d.jacket < 0.3 * d.pc, "{name} {}: drop {:.2} MPa", e.name, d.jacket / 1e6);
                seen += 1;
            }
        }
        assert_eq!(seen, 7, "six launcher engines and the Merlin");
    }

    /// The stress craft has exactly the parts asked for and builds: stages
    /// of four, the rest legs on the lowest stage.
    #[test]
    fn the_stress_craft_has_exactly_n_parts() {
        let lib = library();
        for n in [4, 7, 41] {
            let b = build(&stress(n), &lib, &Levels::Sandbox).unwrap_or_else(|e| panic!("{n}: {e:#?}"));
            assert_eq!(b.parts.len(), n);
            assert_eq!(b.joints.len(), n - 1, "a tree");
            let top = b.parts[b.part(&format!("interstage_{}", n / 4 - 1)).unwrap() as usize].pose.pos.z;
            assert!(top > (n / 4 - 1) as f64 * 3.0, "{n}: stacked, {top}");
        }
    }

    /// The composability test (brief-parts step 5; spec section 12): a
    /// stretched tank and another engine count are data alone; the build
    /// succeeds with no code change and the masses move as the laws say.
    #[test]
    fn stretch_and_engine_count_are_data() {
        let base = launcher();
        let mut lib = library();
        let mut file = craft("small-launcher");
        // Stretch the first-stage tank by 2 m: a new design.
        let mut stretched: Design = lib.designs["tank-1.6m-cb-9m"].clone();
        stretched.id = "tank-1.6m-cb-11m".into();
        stretched.geometry.insert("barrel_length".into(), Value::Num(11.0));
        lib.designs.insert(stretched.id.clone(), stretched);
        file.parts[0].design = "tank-1.6m-cb-11m".into();
        // Nine engines: eight round a 1.1 m circle and one on the axis.
        let mut nine = lib.designs["thrust-1.6m-5e"].clone();
        nine.id = "thrust-1.6m-9e".into();
        nine.geometry.insert("engine_count".into(), Value::Num(9.0));
        nine.geometry.insert("engine_circle".into(), Value::Num(1.1));
        lib.designs.insert(nine.id.clone(), nine);
        file.parts[1].design = "thrust-1.6m-9e".into();
        for i in 5..9 {
            let id = format!("s1_engine_{i}");
            let part = PartRef {
                id: id.clone(),
                design: "engine-90kN".into(),
                production: Default::default(),
                operational: Default::default(),
            };
            file.parts.insert(2 + i, part);
            let a = ("s1_thrust".to_string(), format!("engine.{i}"));
            file.joints.push(Joint { a, b: (id, "mount".into()), roll_deg: 0.0 });
        }
        let b = build(&file, &lib, &Levels::Sandbox).unwrap_or_else(|e| panic!("{e:#?}"));
        assert_eq!(b.parts.len(), base.parts.len() + 4);
        // The tank: only the barrel grows, by 2 m of the same wall.
        let (t0, t1) = (&base.parts[0], &b.parts[0]);
        let wall = t0.shape.derived["barrel_wall"].num().unwrap();
        let rho = materials().get("al-2219").unwrap().density;
        let barrel =
            |p: &crate::craft_model::build::BuiltPart| p.shape.lines.iter().find(|l| l.what == "barrel").unwrap().mass;
        assert!(close(barrel(t1) - barrel(t0), TAU * 0.8 * 2.0 * wall * rho));
        let grown = t1.shape.shell_mass - t0.shape.shell_mass;
        assert!(close(t1.shape.volumes["lower"] - t0.shape.volumes["lower"], PI * 0.64 * 0.675 * 2.0));
        // Four more engines add four engines' mass; the stack above rises by 2 m.
        let engine = base.parts[2].derived_mass;
        let dry = |b: &Built| -> f64 { b.parts.iter().map(|p| p.derived_mass).sum() };
        assert!(
            close(dry(&b) - dry(&base), grown + 4.0 * engine),
            "{} vs {}",
            dry(&b) - dry(&base),
            grown + engine * 4.0
        );
        let z = |b: &Built| b.parts[b.part("payload").unwrap() as usize].pose.pos.z;
        assert!(close(z(&b) - z(&base), 2.0));
    }
}
