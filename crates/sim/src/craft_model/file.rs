//! The craft file (craft-data-model.md sections 8, 13; answer 43): which
//! designs, which surfaces are joined, the production choices per part, the
//! groups. Everything else is derived on each build ([`super::build`]).

use super::calibration::Target;
use super::design::Production;
use super::param::Params;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CraftFile {
    pub name: String,
    /// The first part is the root: the others are placed through joints.
    pub parts: Vec<PartRef>,
    #[serde(default)]
    pub joints: Vec<Joint>,
    #[serde(default)]
    pub groups: BTreeMap<String, Group>,
}

/// A part: a design and this build's choices.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartRef {
    pub id: String,
    pub design: String,
    /// Production choices over the design's (a geometry value here is
    /// refused: it needs a new design, D131).
    #[serde(default)]
    pub production: Production,
    /// Operational values before launch (fills, setpoints).
    #[serde(default)]
    pub operational: Params,
}

/// Two surfaces joined (ruling 9): (part id, surface name) each. The second
/// part is turned `roll_deg` about the joint's normal (`craft::place::attach`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Joint {
    pub a: (String, String),
    pub b: (String, String),
    #[serde(default)]
    pub roll_deg: f64,
}

/// A named set of parts (ruling 34): staging, scripts, the editor and
/// published mass checks; no physics.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    pub parts: Vec<String>,
    /// A group's published values (ruling 38); OPEN(16.13): CG targets.
    #[serde(default)]
    pub targets: Vec<Target>,
}
