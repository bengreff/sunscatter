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
        for (set, n) in [("turbopumps", 16), ("cold_gas_thrusters", 5), ("imus", 9)] {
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
            assert_eq!(stated, c.type_id == "valve.propellant" || c.type_id == "computer.flight", "{}", c.name);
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
