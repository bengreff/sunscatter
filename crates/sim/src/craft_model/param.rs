//! Parameters (D131; craft-data-model.md section 4). Every parameter of a
//! part or component type has a name, a class and the values it may take;
//! a number's range is a function of field levels.
//!
//! The class says what changing it means: a **geometry** value is fixed by
//! the design (changing it is a redesign), a **production** value can change
//! between builds, an **operational** value is state (fills, setpoints).
//! [`change`] is that rule; [`resolve`] checks a set of values.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What changing a parameter means (D131, ruling 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Class {
    /// Fixed by the design: changing it needs a new design (ruling 20:
    /// wall thickness and anything else that alters geometry).
    Geometry,
    /// Chosen per build: a material within its family, which component
    /// fills a slot, routes, insulation.
    Production,
    /// Set before launch or in flight: fills, setpoints, valve states.
    Operational,
}

/// A range's end: fixed, or a table over one field's level (answer 70:
/// ranges move with field levels). The table is (level, value) pairs with
/// levels rising, interpolated linearly and held at its ends.
// OPEN(16.16): the TYPE table is a proposal; a range as one field's table
// is the simplest form that moves with a level.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Limit {
    Fixed(f64),
    ByLevel { field: String, table: Vec<(f64, f64)> },
}

/// The field levels ranges are read at.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Levels {
    /// Sandbox (ruling 32): every range at the top of its table.
    #[default]
    Sandbox,
    /// Known levels by field id (`F1` … `F15`, scope 5.1); a field not
    /// listed is at level 0.
    Known(BTreeMap<String, f64>),
}

impl Limit {
    /// The limit at `levels`.
    pub fn at(&self, levels: &Levels) -> f64 {
        match self {
            Limit::Fixed(v) => *v,
            Limit::ByLevel { field, table } => {
                let level = match levels {
                    Levels::Sandbox => f64::INFINITY,
                    Levels::Known(m) => m.get(field).copied().unwrap_or(0.0),
                };
                interpolate(table, level)
            }
        }
    }

    fn validate(&self) -> Result<(), String> {
        match self {
            Limit::Fixed(v) if !v.is_finite() => Err(format!("{v} is not finite")),
            Limit::Fixed(_) => Ok(()),
            Limit::ByLevel { table, .. } if table.is_empty() => Err("its table is empty".into()),
            Limit::ByLevel { table, .. } => {
                if table.iter().any(|(l, v)| !l.is_finite() || !v.is_finite()) {
                    return Err("its table has a value that is not finite".into());
                }
                if table.windows(2).any(|w| w[1].0 <= w[0].0) {
                    return Err("its table's levels must rise".into());
                }
                Ok(())
            }
        }
    }
}

fn interpolate(table: &[(f64, f64)], x: f64) -> f64 {
    let first = table[0];
    if x <= first.0 {
        return first.1;
    }
    for w in table.windows(2) {
        let (a, b) = (w[0], w[1]);
        if x <= b.0 {
            return a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0);
        }
    }
    table[table.len() - 1].1
}

/// The values a parameter takes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Kind {
    /// A number in its SI unit, within [min, max] at the field levels.
    Number { unit: String, min: Limit, max: Limit },
    /// A whole number (a ply count, an engine count).
    Count { min: u32, max: u32 },
    /// One of these words (a dome shape, a designed-for fluid).
    Choice(Vec<String>),
    /// A material id of `data/materials.ron` within this family (ruling 20:
    /// a swap is free only within a family).
    // OPEN(16.19): the family is the list the type gives; the deeper check
    // (every geometry-dependent check still passes) comes with the structure
    // checks.
    Material(Vec<String>),
}

/// A parameter's value: a number or a word.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Value {
    Num(f64),
    Text(String),
}

impl Value {
    pub fn num(&self) -> Option<f64> {
        match self {
            Value::Num(x) => Some(*x),
            Value::Text(_) => None,
        }
    }

    pub fn text(&self) -> Option<&str> {
        match self {
            Value::Text(t) => Some(t),
            Value::Num(_) => None,
        }
    }
}

/// Values by parameter name.
pub type Params = BTreeMap<String, Value>;

/// One parameter of a type.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParamSpec {
    pub name: String,
    pub class: Class,
    pub kind: Kind,
    /// Taken when no value is given; a parameter without one must be given.
    #[serde(default)]
    pub default: Option<Value>,
}

impl ParamSpec {
    /// Whether `v` is a value of this parameter at `levels`; the error
    /// names the parameter.
    pub fn check(&self, v: &Value, levels: &Levels) -> Result<(), String> {
        let name = &self.name;
        match (&self.kind, v) {
            (Kind::Number { unit, min, max }, Value::Num(x)) => {
                let (lo, hi) = (min.at(levels), max.at(levels));
                if x.is_finite() && *x >= lo && *x <= hi {
                    Ok(())
                } else {
                    Err(format!("{name}: {x} {unit} is outside its range {lo}..={hi} {unit}"))
                }
            }
            (Kind::Count { min, max }, Value::Num(x)) => {
                if x.fract() == 0.0 && *x >= f64::from(*min) && *x <= f64::from(*max) {
                    Ok(())
                } else {
                    Err(format!("{name}: {x} is not a whole number in {min}..={max}"))
                }
            }
            (Kind::Choice(options), Value::Text(t)) => {
                if options.contains(t) {
                    Ok(())
                } else {
                    Err(format!("{name}: {t:?} is not one of {options:?}"))
                }
            }
            (Kind::Material(family), Value::Text(t)) => {
                if family.contains(t) {
                    Ok(())
                } else {
                    Err(format!(
                        "{name}: {t:?} is not in its family {family:?} (a material swap is free only within a family, D131)"
                    ))
                }
            }
            (Kind::Number { .. } | Kind::Count { .. }, Value::Text(t)) => {
                Err(format!("{name}: needs a number, got {t:?}"))
            }
            (Kind::Choice(_) | Kind::Material(_), Value::Num(x)) => Err(format!("{name}: needs a word, got {x}")),
        }
    }

    /// Checks the spec itself: its limits, its options, its default (at the
    /// sandbox's levels).
    pub fn validate(&self) -> Result<(), String> {
        let name = &self.name;
        if name.is_empty() {
            return Err("a parameter needs a name".into());
        }
        match &self.kind {
            Kind::Number { min, max, .. } => {
                min.validate().map_err(|e| format!("{name}.min: {e}"))?;
                max.validate().map_err(|e| format!("{name}.max: {e}"))?;
                let (lo, hi) = (min.at(&Levels::Sandbox), max.at(&Levels::Sandbox));
                if lo > hi {
                    return Err(format!("{name}: its min {lo} is above its max {hi}"));
                }
            }
            Kind::Count { min, max } if min > max => {
                return Err(format!("{name}: its min {min} is above its max {max}"));
            }
            Kind::Choice(o) | Kind::Material(o) if o.is_empty() => {
                return Err(format!("{name}: lists no options"));
            }
            _ => {}
        }
        if let Some(d) = &self.default {
            self.check(d, &Levels::Sandbox).map_err(|e| format!("default: {e}"))?;
        }
        Ok(())
    }
}

/// The spec named `name`.
pub fn spec<'a>(specs: &'a [ParamSpec], name: &str) -> Option<&'a ParamSpec> {
    specs.iter().find(|s| s.name == name)
}

/// The values of every parameter of `specs` whose class is in `classes`:
/// each given value checked at `levels`, the default for one not given.
/// Every error names the parameter; a value given for a parameter of
/// another class says what that class means.
pub fn resolve(specs: &[ParamSpec], classes: &[Class], given: &Params, levels: &Levels) -> (Params, Vec<String>) {
    let mut out = Params::new();
    let mut errors = Vec::new();
    for (name, v) in given {
        match spec(specs, name) {
            None => errors.push(format!("{name}: no such parameter")),
            Some(s) if !classes.contains(&s.class) => errors.push(wrong_class(s, classes)),
            Some(s) => match s.check(v, levels) {
                Ok(()) => {
                    out.insert(name.clone(), v.clone());
                }
                Err(e) => errors.push(e),
            },
        }
    }
    for s in specs.iter().filter(|s| classes.contains(&s.class)) {
        if given.contains_key(&s.name) {
            continue;
        }
        match &s.default {
            Some(d) => {
                out.insert(s.name.clone(), d.clone());
            }
            None => errors.push(format!("{}: not given, and it has no default", s.name)),
        }
    }
    (out, errors)
}

fn wrong_class(s: &ParamSpec, classes: &[Class]) -> String {
    let name = &s.name;
    match s.class {
        Class::Geometry => format!("{name} is a geometry parameter: changing it needs a new design (D131)"),
        Class::Production => format!("{name} is a production parameter: it is chosen per build, not here"),
        Class::Operational if classes.contains(&Class::Geometry) => {
            format!("{name} is operational: it is state, not part of a design")
        }
        Class::Operational => format!("{name} is operational: it is set before launch or in flight, not per build"),
    }
}

/// What a change of values needs (D131): ordered, so a set of changes needs
/// the most any one of them needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Change {
    /// Nothing changed.
    None,
    /// Operational values only: state.
    State,
    /// Production values: a unit built differently, no design program.
    Build,
    /// A geometry value: a new design.
    Redesign,
}

/// What going from `before` to `after` needs; an error for a name that is
/// not a parameter of `specs`.
pub fn change(specs: &[ParamSpec], before: &Params, after: &Params) -> Result<Change, String> {
    let mut need = Change::None;
    for name in before.keys().chain(after.keys()) {
        if before.get(name) == after.get(name) {
            continue;
        }
        let s = spec(specs, name).ok_or_else(|| format!("{name}: no such parameter"))?;
        let this = match s.class {
            Class::Geometry => Change::Redesign,
            Class::Production => Change::Build,
            Class::Operational => Change::State,
        };
        need = need.max(this);
    }
    Ok(need)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(name: &str, class: Class, lo: f64, hi: f64) -> ParamSpec {
        ParamSpec {
            name: name.into(),
            class,
            kind: Kind::Number { unit: "m".into(), min: Limit::Fixed(lo), max: Limit::Fixed(hi) },
            default: None,
        }
    }

    fn specs() -> Vec<ParamSpec> {
        vec![
            number("diameter", Class::Geometry, 0.3, 12.0),
            number("wall", Class::Geometry, 0.001, 0.05),
            ParamSpec {
                name: "material".into(),
                class: Class::Production,
                kind: Kind::Material(vec!["al-2219".into(), "al-li-2195".into()]),
                default: Some(Value::Text("al-2219".into())),
            },
            ParamSpec {
                name: "fill".into(),
                class: Class::Operational,
                kind: Kind::Number { unit: "1".into(), min: Limit::Fixed(0.0), max: Limit::Fixed(1.0) },
                default: Some(Value::Num(0.0)),
            },
        ]
    }

    fn params(items: &[(&str, Value)]) -> Params {
        items.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()
    }

    /// D131's rule: only a geometry change needs a new design.
    #[test]
    fn a_geometry_change_needs_a_new_design() {
        let base = params(&[
            ("diameter", Value::Num(1.2)),
            ("wall", Value::Num(0.004)),
            ("material", Value::Text("al-2219".into())),
            ("fill", Value::Num(0.0)),
        ]);
        let with = |k: &str, v: Value| {
            let mut p = base.clone();
            p.insert(k.into(), v);
            p
        };
        let cases = [
            (with("diameter", Value::Num(1.5)), Change::Redesign),
            (with("wall", Value::Num(0.005)), Change::Redesign),
            (with("material", Value::Text("al-li-2195".into())), Change::Build),
            (with("fill", Value::Num(0.95)), Change::State),
            (base.clone(), Change::None),
        ];
        for (after, want) in cases {
            assert_eq!(change(&specs(), &base, &after), Ok(want), "{after:?}");
        }
        let mut both = with("fill", Value::Num(0.5));
        both.insert("material".into(), Value::Text("al-li-2195".into()));
        assert_eq!(change(&specs(), &base, &both), Ok(Change::Build), "the most any change needs");
        assert!(change(&specs(), &base, &with("radius", Value::Num(1.0))).is_err());
    }

    /// Values given in the wrong class are refused, naming what the class means.
    #[test]
    fn values_are_resolved_by_class() {
        let given = params(&[("material", Value::Text("al-li-2195".into())), ("diameter", Value::Num(2.0))]);
        let (out, errors) = resolve(&specs(), &[Class::Production], &given, &Levels::Sandbox);
        assert_eq!(out.get("material"), Some(&Value::Text("al-li-2195".into())));
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("geometry parameter") && errors[0].contains("new design"), "{errors:?}");

        let (out, errors) = resolve(&specs(), &[Class::Operational], &Params::new(), &Levels::Sandbox);
        assert_eq!((out.get("fill"), errors.len()), (Some(&Value::Num(0.0)), 0), "the default");

        let (_, errors) =
            resolve(&specs(), &[Class::Geometry], &params(&[("wall", Value::Num(0.01))]), &Levels::Sandbox);
        assert_eq!(errors, vec!["diameter: not given, and it has no default".to_string()]);
    }

    /// Range checks, each kind, each way to fail.
    #[test]
    fn range_checks() {
        let by_level = ParamSpec {
            name: "diameter".into(),
            class: Class::Geometry,
            kind: Kind::Number {
                unit: "m".into(),
                min: Limit::Fixed(0.3),
                max: Limit::ByLevel { field: "F5".into(), table: vec![(1.0, 4.0), (3.0, 12.0)] },
            },
            default: None,
        };
        let count = ParamSpec {
            name: "plies".into(),
            class: Class::Geometry,
            kind: Kind::Count { min: 2, max: 40 },
            default: None,
        };
        let choice = ParamSpec {
            name: "dome".into(),
            class: Class::Geometry,
            kind: Kind::Choice(vec!["elliptical".into(), "hemispherical".into()]),
            default: None,
        };
        let all = specs();
        let material = &all[2];
        let level = |l: f64| Levels::Known([("F5".to_string(), l)].into());
        let n = Value::Num;
        let t = |s: &str| Value::Text(s.into());
        let cases: Vec<(&ParamSpec, Value, Levels, bool)> = vec![
            (&by_level, n(3.0), Levels::Sandbox, true),
            (&by_level, n(12.0), Levels::Sandbox, true),
            (&by_level, n(12.1), Levels::Sandbox, false),
            (&by_level, n(0.29), Levels::Sandbox, false),
            (&by_level, n(5.0), level(1.0), false),
            (&by_level, n(5.0), Levels::Known(BTreeMap::new()), false),
            (&by_level, n(8.0), level(2.0), true),
            (&by_level, n(8.1), level(2.0), false),
            (&by_level, n(f64::NAN), Levels::Sandbox, false),
            (&by_level, t("big"), Levels::Sandbox, false),
            (&count, n(12.0), Levels::Sandbox, true),
            (&count, n(12.5), Levels::Sandbox, false),
            (&count, n(41.0), Levels::Sandbox, false),
            (&choice, t("elliptical"), Levels::Sandbox, true),
            (&choice, t("conical"), Levels::Sandbox, false),
            (&choice, n(1.0), Levels::Sandbox, false),
            (material, t("al-li-2195"), Levels::Sandbox, true),
            (material, t("cfrp"), Levels::Sandbox, false),
        ];
        for (s, v, levels, ok) in cases {
            let r = s.check(&v, &levels);
            assert_eq!(r.is_ok(), ok, "{} = {v:?} at {levels:?}: {r:?}", s.name);
            if let Err(e) = r {
                assert!(e.starts_with(&s.name), "the error names the parameter: {e}");
            }
        }
    }

    #[test]
    fn specs_are_validated() {
        let mut bad = number("wall", Class::Geometry, 0.05, 0.001);
        assert!(bad.validate().unwrap_err().contains("above its max"));
        bad = number("wall", Class::Geometry, 0.001, 0.05);
        bad.default = Some(Value::Num(1.0));
        assert!(bad.validate().unwrap_err().starts_with("default: wall"));
        bad.kind = Kind::Number {
            unit: "m".into(),
            min: Limit::Fixed(0.0),
            max: Limit::ByLevel { field: "F5".into(), table: vec![(2.0, 1.0), (1.0, 2.0)] },
        };
        bad.default = None;
        assert!(bad.validate().unwrap_err().contains("wall.max"));
        assert!(specs().iter().all(|s| s.validate().is_ok()));
    }
}
