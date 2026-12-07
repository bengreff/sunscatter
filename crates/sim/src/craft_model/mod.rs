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
//!   primitives, the anchors surfaces sit on and the shell's mass.
//! * [`design`]: designs (geometry, rated performance with spread,
//!   production defaults, provenance) and units (serial, seed, variation,
//!   wear).
//! * [`calibration`]: targets, records and the log (D134).
//! * [`network`]: one netlist per domain (D133): elements with terminals,
//!   nets of joined terminals, islands. Structure only, no solvers.

pub mod calibration;
pub mod design;
pub mod mount;
pub mod network;
pub mod param;
pub mod shape;
pub mod types;
