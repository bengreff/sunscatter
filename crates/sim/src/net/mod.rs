//! The network solvers (D133; network-solvers.md). Status: skeleton.
//!
//! * [`kit`]: the one solver kit every network uses (section 1.2): dense LU
//!   with deterministic pivoting, Newton with deterministic stopping, the
//!   step-halving rule, the event root finder.
//! * [`engine`]: the engine boundary (CRUCIBLE's shape) and its CEA placeholder.
//! * [`fluid`]: fluids on the craft model's netlists.
//! * [`power`]: DC power as a nodal circuit on the craft model's netlists.
//! * [`scrubber`]: a cabin's CO₂ and its sorbent bed (closed form).
//! * [`turbo`]: pump and turbine maps (similarity-scaled, E) for the
//!   turbopump's shaft.

pub mod engine;
pub mod fluid;
#[cfg(test)]
mod fluid_tests;
pub mod jacket;
pub mod kit;
pub mod power;
pub mod scrubber;
pub mod turbo;
