//! The craft data model (D130-D136; `docs/technical/craft-data-model.md`):
//! the new core types, built beside today's `catalog` and `craft` (D136,
//! module map step 2). Status: skeleton; nothing in the game reads it yet.
//!
//! * [`param`]: parameters, their classes (geometry, production,
//!   operational) and ranges by field level; the redesign rule (D131).

pub mod param;
