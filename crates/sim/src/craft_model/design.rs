//! Designs and units (D130; craft-data-model.md sections 1, 8, 9).
//!
//! A **design** is a design program's output, or bought: the geometry
//! values (fixed), rated performance with a statistical spread, the default
//! production choices (material, which component fills each slot, routes)
//! and each value's provenance. A **unit** is one built object: its serial,
//! its seed, its per-unit variation and its wear.

use super::calibration::Target;
use super::param::Params;
use crate::systems::failure::fates;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A rated quantity: its value and its one-sigma spread as a share of it.
// OPEN(16.12): how a design's spread is represented; one relative sigma,
// drawn normal per unit, is the simplest that keeps the units varied.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rated {
    pub value: f64,
    #[serde(default)]
    pub spread: f64,
}

/// Where a number comes from (section 9.6; the worked example's tags).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Label {
    /// Published, with its source.
    P(String),
    /// Derived, with the method.
    D(String),
    /// Estimated, with the reason.
    E(String),
    Unknown,
}

/// What fills a slot (ruling 2).
// OPEN(16.18): a parametric component's "design" as its parameter set. Both
// paths: a named design, or a parametric type sized inline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Pick {
    /// A component design by id (designed or bought; a parametric one may
    /// have a named design too).
    Design(String),
    /// A parametric component type sized here, every class of value given
    /// in one set.
    Sized {
        of: String,
        #[serde(default)]
        params: Params,
    },
}

/// One component in a slot, by the name the part's routes and ports use.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fill {
    pub name: String,
    pub pick: Pick,
    /// Where it sits, when its place matters to the physics (a thruster's
    /// torque comes from its place and direction, D104).
    #[serde(default)]
    pub at: Option<Place>,
}

/// A component's place in its part's frame (+Z the part's axis, +X its roll
/// reference): a point (m) and the unit direction it acts along (a
/// thruster's push on the craft; normalised at the build).
// OPEN(16.16): the auto-placer will derive places in a slot's region; a
// fill places a component by hand until then.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    pub pos: (f64, f64, f64),
    pub dir: (f64, f64, f64),
}

impl Place {
    /// As a frame: its point, its direction as the normal (unit), the roll
    /// reference any unit vector across it.
    pub fn frame(&self) -> crate::craft::place::Frame {
        use glam::DVec3;
        let n = DVec3::new(self.dir.0, self.dir.1, self.dir.2).normalize_or(DVec3::Z);
        let roll = if n.x.abs() < 0.9 { DVec3::X } else { DVec3::Y };
        let roll = (roll - n * n.dot(roll)).normalize();
        crate::craft::place::Frame { pos: DVec3::new(self.pos.0, self.pos.1, self.pos.2), normal: n, roll }
    }
}

/// Production choices (D131: chosen per build, no design program). A
/// design holds the defaults; a craft file's part may change them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Production {
    /// Production-class parameter values (a material within its family).
    #[serde(default)]
    pub params: Params,
    /// The components in each slot.
    #[serde(default)]
    pub fills: BTreeMap<String, Vec<Fill>>,
    /// Connections between terminals inside the part (`network::TermRef`).
    // OPEN(16.11): the routing data model; a route is a plain connection
    // here, lines and harnesses are components in slots.
    #[serde(default)]
    pub routes: Option<Vec<(String, String)>>,
}

impl Production {
    /// These choices with `over`'s on top: parameters by name, fills by
    /// slot, routes as a whole.
    pub fn merged(&self, over: &Production) -> Production {
        let mut out = self.clone();
        out.params.extend(over.params.iter().map(|(k, v)| (k.clone(), v.clone())));
        out.fills.extend(over.fills.iter().map(|(k, v)| (k.clone(), v.clone())));
        if over.routes.is_some() {
            out.routes = over.routes.clone();
        }
        out
    }
}

/// A design of a part type or a component type.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Design {
    pub id: String,
    /// The type's id.
    pub of: String,
    /// Geometry values (fixed: changing one is a new design).
    #[serde(default)]
    pub geometry: Params,
    /// Rated performance by quantity.
    #[serde(default)]
    pub rated: BTreeMap<String, Rated>,
    #[serde(default)]
    pub production: Production,
    /// Each value's provenance, by parameter or rated quantity.
    #[serde(default)]
    pub labels: BTreeMap<String, Label>,
    /// Published values that calibrate each part made from it (section 9).
    #[serde(default)]
    pub targets: Vec<Target>,
}

/// One built object: a part or a component made from a design.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unit {
    pub design: String,
    pub serial: u64,
    /// Drawn at manufacture (answer 74); seeds every per-unit draw.
    pub seed: u64,
    /// The drawn factors on the design's rated quantities, stored.
    // OPEN(16.9): stored in the save or re-derived from the seed. Both
    // paths: `None` re-derives them ([`Unit::factor`]), `Some` is what the
    // unit carries.
    #[serde(default)]
    pub variation: Option<BTreeMap<String, f64>>,
    /// Wear and damage accumulators by name.
    #[serde(default)]
    pub wear: BTreeMap<String, f64>,
}

impl Unit {
    /// A unit of `design` that re-derives its variation from its seed.
    pub fn new(design: &Design, serial: u64, seed: u64) -> Unit {
        Unit { design: design.id.clone(), serial, seed, variation: None, wear: BTreeMap::new() }
    }

    /// A unit of `design` that stores its variation as drawn.
    pub fn made(design: &Design, serial: u64, seed: u64) -> Unit {
        let variation = Some(drawn(design, serial, seed));
        Unit { variation, ..Unit::new(design, serial, seed) }
    }

    /// The factor on `design`'s rated `quantity` for this unit: stored if
    /// the unit stores its variation, else drawn; 1 for a quantity the
    /// design does not rate.
    pub fn factor(&self, design: &Design, quantity: &str) -> f64 {
        if let Some(v) = &self.variation {
            return v.get(quantity).copied().unwrap_or(1.0);
        }
        design.rated.get(quantity).map_or(1.0, |r| factor(r, self.seed, &design.id, self.serial, quantity))
    }

    /// This unit's value of `design`'s rated `quantity`.
    pub fn rated(&self, design: &Design, quantity: &str) -> Option<f64> {
        design.rated.get(quantity).map(|r| r.value * self.factor(design, quantity))
    }
}

/// Every rated quantity's factor for unit `serial` of `design` from `seed`.
pub fn drawn(design: &Design, serial: u64, seed: u64) -> BTreeMap<String, f64> {
    design.rated.iter().map(|(q, r)| (q.clone(), factor(r, seed, &design.id, serial, q))).collect()
}

/// 1 + spread · z, z standard normal (Box-Muller over two counter-hash
/// draws of the seed, the design, the serial and the quantity: the same
/// unit draws the same on every machine); held at zero below.
fn factor(r: &Rated, seed: u64, design: &str, serial: u64, quantity: &str) -> f64 {
    if r.spread == 0.0 {
        return 1.0;
    }
    let u = |which: u64| {
        let mut h = fates::mix(seed ^ 0x5bd1_e995_9e37_79b9 ^ which);
        h = fates::mix(h ^ fates::text(design));
        h = fates::mix(h ^ serial);
        h = fates::mix(h ^ fates::text(quantity));
        ((h >> 11) + 1) as f64 / (1u64 << 53) as f64
    };
    let z = crate::math::sqrt_pos(-2.0 * crate::math::ln(u(1))) * crate::math::cos(2.0 * crate::math::PI * u(2));
    (1.0 + r.spread * z).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn design(spread: f64) -> Design {
        Design {
            id: "test-engine".into(),
            of: "engine.liquid_bipropellant".into(),
            geometry: Params::new(),
            rated: [
                ("thrust_vac".to_string(), Rated { value: 300e3, spread }),
                ("isp_vac".to_string(), Rated { value: 300.0, spread: 0.0 }),
            ]
            .into(),
            production: Production::default(),
            labels: BTreeMap::new(),
            targets: vec![],
        }
    }

    /// The same unit draws the same; another serial draws differently; a
    /// stored variation is what the unit carries (16.9's two paths agree).
    #[test]
    fn units_draw_their_variation_deterministically() {
        let d = design(0.02);
        let a = Unit::new(&d, 42, 7);
        assert_eq!(a.factor(&d, "thrust_vac"), Unit::new(&d, 42, 7).factor(&d, "thrust_vac"));
        assert_ne!(a.factor(&d, "thrust_vac"), Unit::new(&d, 43, 7).factor(&d, "thrust_vac"));
        assert_ne!(a.factor(&d, "thrust_vac"), Unit::new(&d, 42, 8).factor(&d, "thrust_vac"));
        assert_eq!(a.factor(&d, "isp_vac"), 1.0, "no spread, no variation");
        assert_eq!(a.factor(&d, "mass"), 1.0, "not rated");
        let stored = Unit::made(&d, 42, 7);
        assert_eq!(stored.factor(&d, "thrust_vac"), a.factor(&d, "thrust_vac"));
        assert_eq!(stored.rated(&d, "thrust_vac"), a.rated(&d, "thrust_vac"));
        let mut edited = stored.clone();
        edited.variation.as_mut().unwrap().insert("thrust_vac".into(), 0.9);
        assert_eq!(edited.rated(&d, "thrust_vac"), Some(270e3), "a stored variation wins");
    }

    /// Over many units the factors have the design's spread.
    #[test]
    fn unit_draws_have_the_design_spread() {
        let d = design(0.02);
        let n = 4000;
        let f: Vec<f64> = (0..n).map(|s| Unit::new(&d, s, 1).factor(&d, "thrust_vac")).collect();
        let mean = f.iter().sum::<f64>() / n as f64;
        let sd = (f.iter().map(|x| (x - mean) * (x - mean)).sum::<f64>() / (n - 1) as f64).sqrt();
        assert!((mean - 1.0).abs() < 0.002, "mean {mean}");
        assert!((sd - 0.02).abs() < 0.002, "sigma {sd}");
    }

    #[test]
    fn production_choices_merge_over_the_design() {
        use super::super::param::Value;
        let base = Production {
            params: [("material".to_string(), Value::Text("al-2219".into()))].into(),
            fills: [("valves".to_string(), vec![]), ("sensors".to_string(), vec![])].into(),
            routes: Some(vec![("a.x".into(), "b.y".into())]),
        };
        let over = Production {
            params: [("material".to_string(), Value::Text("al-li-2195".into()))].into(),
            fills: [("valves".to_string(), vec![Fill { name: "v".into(), pick: Pick::Design("d".into()), at: None }])]
                .into(),
            routes: None,
        };
        let m = base.merged(&over);
        assert_eq!(m.params["material"], Value::Text("al-li-2195".into()));
        assert_eq!((m.fills["valves"].len(), m.fills["sensors"].len()), (1, 0));
        assert_eq!(m.routes, base.routes, "routes kept unless given");
    }
}
