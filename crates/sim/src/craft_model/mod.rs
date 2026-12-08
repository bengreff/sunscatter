//! The craft data model (D130-D136; `docs/technical/craft-data-model.md`):
//! the new core types, built beside today's `catalog` and `craft` (D136,
//! module map step 2). Status: skeleton; nothing in the game reads it yet.
//!
//! * [`param`]: parameters, their classes (geometry, production,
//!   operational) and ranges by field level; the redesign rule (D131).
//! * [`types`]: part types and component types (D130): parameters,
//!   surfaces, slots, network elements, failure modes.
//! * [`mount`]: mount kinds and the compatibility rule; surfaces, ports and
//!   port matching (D132).
//! * [`shape`]: the shape builders (code, ruling 3) giving today's
//!   primitives, the anchors surfaces sit on and the shell's mass;
//!   [`laws`]: the mass laws and fitted correlations (part-laws.md).
//! * [`design`]: designs (geometry, rated performance with spread,
//!   production defaults, provenance) and units (serial, seed, variation,
//!   wear).
//! * [`calibration`]: targets, records and the log (D134).
//! * [`file`]: the craft file (designs, joints, production choices,
//!   groups); [`load`]: RON loading, errors naming the file and field.
//! * [`build`]: craft file and library to a built craft: placed parts,
//!   surfaces, components, port pairs, networks, the calibration log.
//! * [`small`]: the first fixture, a two-part test rocket;
//!   [`catalogue`]: the parts catalogue in `data/craft_model/` and its
//!   generic launcher, with the mass breakdown report.
//! * [`network`]: one netlist per domain (D133): elements with terminals,
//!   nets of joined terminals, islands. Structure only, no solvers.

pub mod build;
pub mod calibration;
pub mod catalogue;
pub mod chamber;
pub mod checks;
pub mod design;
pub mod file;
pub mod laws;
pub mod load;
pub mod mount;
pub mod network;
pub mod param;
pub mod shape;
pub mod small;
#[cfg(test)]
mod tests;
pub mod types;
