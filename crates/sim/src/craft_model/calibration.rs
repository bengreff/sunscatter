//! Calibration (D134; craft-data-model.md section 9). Data trust is
//! derived first, then published, then estimate: a published figure
//! calibrates the derived one, and a mismatch is logged as a model error,
//! never silently overridden. A group's published mass calibrates the
//! group's total, spread over its parts in proportion to their derived
//! masses (ruling 38).
//!
//! A [`Target`] sits on a design (each part made from it) or on a group;
//! every build writes the [`Log`], one [`Record`] per target.

use serde::{Deserialize, Serialize};

/// The quantities a target can calibrate so far.
pub const QUANTITIES: &[&str] = &["dry_mass"];

/// A published value to calibrate against (section 9.7).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub quantity: String,
    pub value: f64,
    /// Where it was published (a P label's source).
    pub source: String,
    /// The one stated free parameter that absorbs the mismatch (ruling 21).
    /// `None` for a mass: ruling 38's spread over the parts by derived mass.
    #[serde(default)]
    pub free: Option<String>,
    /// The published values the free parameter gives up (ruling 21).
    #[serde(default)]
    pub gives_up: Vec<String>,
}

impl Target {
    /// Checks the target itself; the error names the field.
    pub fn validate(&self) -> Result<(), String> {
        if !QUANTITIES.contains(&self.quantity.as_str()) {
            return Err(format!("quantity: {:?} is not one of {QUANTITIES:?}", self.quantity));
        }
        if !(self.value.is_finite() && self.value > 0.0) {
            return Err(format!("value: {} is not a positive number", self.value));
        }
        if self.source.trim().is_empty() {
            return Err("source: a published value needs its source".into());
        }
        Ok(())
    }
}

/// What a target calibrates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
    /// One part, by its id in the craft file (its design's target).
    Part(String),
    /// A group of the craft file, by name.
    Group(String),
}

/// One target against the build (section 9.7: the target, the derived
/// value, the free parameter and its value, the residual, the values given
/// up).
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub scope: Scope,
    pub target: Target,
    /// The derived value (a mass: the sum of its parts' derived masses).
    pub derived: f64,
    /// Published minus derived: the model error.
    pub residual: f64,
    /// What each part's derived mass is multiplied by: published / derived
    /// when the spread absorbs the mismatch, 1 when another free parameter
    /// is named (the skeleton does not solve for it: the residual stands).
    pub factor: f64,
    /// The parts it covers (indices into the build's parts).
    pub parts: Vec<u32>,
}

impl Record {
    pub fn new(scope: Scope, target: Target, derived: f64, parts: Vec<u32>) -> Record {
        let residual = target.value - derived;
        let factor = if target.free.is_none() && derived > 0.0 { target.value / derived } else { 1.0 };
        Record { scope, target, derived, residual, factor, parts }
    }

    /// The residual as a share of the derived value.
    pub fn relative(&self) -> f64 {
        if self.derived > 0.0 {
            self.residual / self.derived
        } else {
            f64::INFINITY
        }
    }
}

/// The calibration log of one build.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Log {
    pub records: Vec<Record>,
}

impl Log {
    /// The log of `targets` (each with the parts it covers) over the parts'
    /// derived dry masses. A part under two mass targets is an error naming
    /// both (nested groups are not resolved yet).
    pub fn of(targets: Vec<(Scope, Target, Vec<u32>)>, derived: &[f64]) -> Result<Log, Vec<String>> {
        let mut errors = Vec::new();
        let mut by_part: Vec<Option<usize>> = vec![None; derived.len()];
        let mut records = Vec::new();
        for (scope, target, parts) in targets {
            let k = records.len();
            for &p in &parts {
                let slot = &mut by_part[p as usize];
                if let Some(other) = *slot {
                    let first: &Record = &records[other];
                    errors.push(format!("part {p} is under two mass targets: {:?} and {scope:?}", first.scope));
                } else {
                    *slot = Some(k);
                }
            }
            let sum = parts.iter().map(|&p| derived[p as usize]).sum();
            records.push(Record::new(scope, target, sum, parts));
        }
        if errors.is_empty() {
            Ok(Log { records })
        } else {
            Err(errors)
        }
    }

    /// The factor on part `p`'s derived dry mass (1 if no target covers it).
    pub fn factor(&self, p: u32) -> f64 {
        self.records.iter().find(|r| r.parts.contains(&p)).map_or(1.0, |r| r.factor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mass(value: f64, free: Option<&str>) -> Target {
        Target {
            quantity: "dry_mass".into(),
            value,
            source: "test".into(),
            free: free.map(String::from),
            gives_up: vec![],
        }
    }

    /// Ruling 38: a group's published mass is spread over its parts by
    /// derived mass, so the calibrated parts sum to the published value;
    /// the residual is logged either way.
    #[test]
    fn a_group_mass_is_spread_by_derived_mass() {
        let derived = [100.0, 300.0, 50.0];
        let log = Log::of(vec![(Scope::Group("stage".into()), mass(480.0, None), vec![0, 1])], &derived).unwrap();
        let r = &log.records[0];
        assert_eq!((r.derived, r.residual, r.factor), (400.0, 80.0, 1.2));
        assert!((r.relative() - 0.2).abs() < 1e-15);
        let calibrated: f64 = (0..2).map(|p| derived[p] * log.factor(p as u32)).sum();
        assert!((calibrated - 480.0).abs() < 1e-12);
        assert_eq!(log.factor(2), 1.0, "a part under no target keeps its derived mass");

        let log = Log::of(vec![(Scope::Group("stage".into()), mass(480.0, Some("throttle")), vec![0, 1])], &derived);
        let r = &log.unwrap().records[0];
        assert_eq!((r.residual, r.factor), (80.0, 1.0), "another free parameter: the residual stands");
    }

    #[test]
    fn a_part_under_two_targets_is_an_error() {
        let derived = [100.0, 300.0];
        let targets = vec![
            (Scope::Part("tank".into()), mass(110.0, None), vec![0]),
            (Scope::Group("stage".into()), mass(420.0, None), vec![0, 1]),
        ];
        let e = Log::of(targets, &derived).unwrap_err();
        assert_eq!(e.len(), 1);
        assert!(e[0].contains("two mass targets") && e[0].contains("tank") && e[0].contains("stage"), "{e:?}");
    }

    #[test]
    fn targets_are_validated() {
        assert!(mass(1.0, None).validate().is_ok());
        assert!(mass(-1.0, None).validate().unwrap_err().starts_with("value"));
        let mut t = mass(1.0, None);
        t.source = " ".into();
        assert!(t.validate().unwrap_err().starts_with("source"));
        t.quantity = "isp".into();
        assert!(t.validate().unwrap_err().starts_with("quantity"));
    }
}
