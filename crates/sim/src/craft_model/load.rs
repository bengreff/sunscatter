//! Loading the model's data from RON: a [`Library`] of part types,
//! component types and designs, and craft files. Every error names the file
//! and the field (RON's own errors give the line, column and field; the
//! checks after parsing name the field path).
//!
//! A library directory holds `parts/<id>.ron`, `components/<id>.ron` and
//! `designs/<id>.ron`, one item per file, the id its file's stem.

use super::design::{Design, Pick};
use super::file::CraftFile;
use super::laws::{DataSet, Fits, Mass};
use super::param::{resolve, Class, Levels, ParamSpec};
use super::types::{ComponentType, PartType};
use crate::body::DataError;
use serde::de::DeserializeOwned;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const PARTS_DIR: &str = "parts";
pub const COMPONENTS_DIR: &str = "components";
pub const DESIGNS_DIR: &str = "designs";
pub const CORRELATIONS_DIR: &str = "correlations";

/// The types, designs and fitted data sets a build reads.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Library {
    pub parts: BTreeMap<String, PartType>,
    pub components: BTreeMap<String, ComponentType>,
    pub designs: BTreeMap<String, Design>,
    /// The correlation data sets (`correlations/`) and their fits.
    pub sets: BTreeMap<String, DataSet>,
    pub fits: Fits,
}

/// Parses `text` as the file `path` (newtype variants unwrapped, `Some`
/// implicit: `catalog::ron_options`).
pub fn parse<T: DeserializeOwned>(path: &Path, text: &str) -> Result<T, DataError> {
    crate::catalog::ron_options()
        .from_str(text)
        .map_err(|e| DataError { path: path.to_path_buf(), message: e.to_string() })
}

/// Reads and parses the file `path`.
pub fn read<T: DeserializeOwned>(path: &Path) -> Result<T, DataError> {
    let text =
        std::fs::read_to_string(path).map_err(|e| DataError { path: path.to_path_buf(), message: e.to_string() })?;
    parse(path, &text)
}

/// Reads a craft file.
pub fn load_craft(path: &Path) -> Result<CraftFile, DataError> {
    read(path)
}

fn files(dir: &Path) -> Result<Vec<PathBuf>, DataError> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let err = |e: std::io::Error| DataError { path: dir.to_path_buf(), message: e.to_string() };
    let mut out = Vec::new();
    for item in std::fs::read_dir(dir).map_err(err)? {
        let path = item.map_err(err)?.path();
        if path.extension().is_some_and(|e| e == "ron") {
            out.push(path);
        }
    }
    out.sort();
    Ok(out)
}

fn error(path: &Path, message: String) -> DataError {
    DataError { path: path.to_path_buf(), message }
}

fn stem(path: &Path) -> String {
    path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

fn named(path: &Path, id: &str) -> Result<(), DataError> {
    if id == stem(path) {
        Ok(())
    } else {
        Err(DataError {
            path: path.to_path_buf(),
            message: format!("id: {id:?} must be the file's name {:?}", stem(path)),
        })
    }
}

impl Library {
    /// Loads `dir` (see the module's doc): data sets first, then types,
    /// then designs, each checked against the types.
    pub fn load(dir: &Path) -> Result<Library, DataError> {
        let mut lib = Library::default();
        for path in files(&dir.join(CORRELATIONS_DIR))? {
            let set: DataSet = read(&path)?;
            named(&path, &set.id)?;
            let fits = set.fits().map_err(|m| error(&path, m))?;
            lib.fits.insert(set.id.clone(), fits);
            lib.sets.insert(set.id.clone(), set);
        }
        for path in files(&dir.join(PARTS_DIR))? {
            let t: PartType = read(&path)?;
            named(&path, &t.id)?;
            lib.add_part(t).map_err(|m| error(&path, m))?;
        }
        for path in files(&dir.join(COMPONENTS_DIR))? {
            let t: ComponentType = read(&path)?;
            named(&path, &t.id)?;
            if let Mass::Fit { set, .. } = &t.mass {
                if !lib.fits.contains_key(set) {
                    return Err(error(&path, format!("mass: no data set {set:?} in {CORRELATIONS_DIR}/")));
                }
            }
            lib.add_component(t).map_err(|m| error(&path, m))?;
        }
        let mut designs = Vec::new();
        for path in files(&dir.join(DESIGNS_DIR))? {
            let d: Design = read(&path)?;
            named(&path, &d.id)?;
            if lib.designs.insert(d.id.clone(), d.clone()).is_some() {
                return Err(error(&path, format!("id: design {:?} is defined twice", d.id)));
            }
            designs.push((path, d));
        }
        for (path, d) in &designs {
            lib.check_design(d).map_err(|m| error(path, m))?;
        }
        Ok(lib)
    }

    /// Adds a part type after checking it.
    pub fn add_part(&mut self, t: PartType) -> Result<(), String> {
        t.validate()?;
        if self.parts.contains_key(&t.id) || self.components.contains_key(&t.id) {
            return Err(format!("id: type {:?} is defined twice", t.id));
        }
        self.parts.insert(t.id.clone(), t);
        Ok(())
    }

    /// Adds a component type after checking it.
    pub fn add_component(&mut self, t: ComponentType) -> Result<(), String> {
        t.validate()?;
        if self.parts.contains_key(&t.id) || self.components.contains_key(&t.id) {
            return Err(format!("id: type {:?} is defined twice", t.id));
        }
        self.components.insert(t.id.clone(), t);
        Ok(())
    }

    /// Checks a design against its type (ranges at the sandbox's levels:
    /// the widest; a build checks them at its own), its fills against the
    /// slots, its labels and targets. The error names the field.
    pub fn check_design(&self, d: &Design) -> Result<(), String> {
        let (params, part): (&[ParamSpec], Option<&PartType>) =
            match (self.parts.get(&d.of), self.components.get(&d.of)) {
                (Some(t), _) => (&t.params, Some(t)),
                (None, Some(t)) => (&t.params, None),
                (None, None) => return Err(format!("of: no part or component type {:?}", d.of)),
            };
        let sandbox = Levels::Sandbox;
        let (_, e) = resolve(params, &[Class::Geometry], &d.geometry, &sandbox);
        if let Some(e) = e.first() {
            return Err(format!("geometry.{e}"));
        }
        let (_, e) = resolve(params, &[Class::Production], &d.production.params, &sandbox);
        if let Some(e) = e.first() {
            return Err(format!("production.params.{e}"));
        }
        match part {
            None if !d.production.fills.is_empty() || d.production.routes.is_some() => {
                return Err("production: a component holds no components (ruling 37: one level deep)".into());
            }
            None => {}
            Some(t) => {
                for (slot, fills) in &d.production.fills {
                    if !t.slots.iter().any(|s| s.name == *slot) {
                        return Err(format!("production.fills.{slot}: {:?} has no such slot", t.id));
                    }
                    for f in fills {
                        let (name, of) = match &f.pick {
                            Pick::Design(id) => (id, self.designs.get(id).map(|c| &c.of)),
                            Pick::Sized { of, .. } => (of, Some(of)),
                        };
                        if !of.is_some_and(|of| self.components.contains_key(of)) {
                            return Err(format!(
                                "production.fills.{slot}.{}: {name:?} is no component design or type",
                                f.name
                            ));
                        }
                    }
                }
            }
        }
        for (q, r) in &d.rated {
            if !(r.value.is_finite() && r.spread.is_finite() && r.spread >= 0.0) {
                return Err(format!("rated.{q}: needs a finite value and a spread ≥ 0"));
            }
        }
        for k in d.labels.keys() {
            if !params.iter().any(|p| p.name == *k) && !d.rated.contains_key(k) {
                return Err(format!("labels.{k}: names no parameter or rated quantity"));
            }
        }
        for (i, t) in d.targets.iter().enumerate() {
            t.validate().map_err(|e| format!("targets[{i}].{e}"))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A RON error names the file, the place and the field.
    #[test]
    fn parse_errors_name_the_file_and_field() {
        let path = Path::new("data/model/components/valve.ball.ron");
        let text = r#"(id: "valve.ball", family: "valve", version: 1, make: Parametric,
            params: [], envelope: Sphere(radius: Lit(0.1)))"#;
        let e = parse::<ComponentType>(path, text).unwrap_err();
        let shown = e.to_string();
        assert!(shown.starts_with("data/model/components/valve.ball.ron"), "{shown}");
        assert!(shown.contains("mass"), "names the missing field: {shown}");

        let text = r#"(id: "valve.ball", family: "valve", version: 1, make: Parametric, params: [],
            envelope: Sphere(radius: Lit(0.1)), mass: Lit(1.0), colour: "red")"#;
        let shown = parse::<ComponentType>(path, text).unwrap_err().to_string();
        assert!(shown.contains("colour"), "names the unknown field: {shown}");
    }

    /// A check after parsing names the field path.
    #[test]
    fn check_errors_name_the_field() {
        let text = r#"(id: "valve.ball", family: "valve", version: 1, make: Parametric,
            params: [(name: "diameter", class: Geometry, kind: Number(unit: "m", min: Fixed(0.1), max: Fixed(0.01)))],
            envelope: Sphere(radius: Param("diameter")), mass: Lit(1.0))"#;
        let t: ComponentType = parse(Path::new("x.ron"), text).unwrap();
        let e = t.validate().unwrap_err();
        assert!(e.starts_with("params.diameter"), "{e}");
        let text =
            text.replace("max: Fixed(0.01)", "max: Fixed(1.0)").replace("Param(\"diameter\")", "Param(\"radius\")");
        let t: ComponentType = parse(Path::new("x.ron"), &text).unwrap();
        assert_eq!(t.validate().unwrap_err(), "envelope.radius: no parameter \"radius\"");
    }
}
