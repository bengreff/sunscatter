//! Sunscatter simulation core.
//!
//! Pure Rust, f64, deterministic, no engine dependencies. See
//! `docs/technical/motion-model.md` for the model this crate implements.
//!
//! Rules for everything in this crate:
//! * all transcendental math goes through [`math`] (libm-backed); no `mul_add`;
//! * bodies are pure functions of time (see [`ephem`]);
//! * vectors carry their frame kind ([`frame`]); relative quantities are formed
//!   through the lowest common ancestor in the frame tree, never by subtracting
//!   two large absolute coordinates.

pub mod aero;
pub mod approach;
pub mod body;
pub mod catalog;
pub mod chute;
pub mod comms;
pub mod contact;
pub mod craft;
pub mod craft_model;
pub mod ephem;
pub mod fluids;
pub mod forces;
pub mod frame;
pub mod gen;
pub mod gravity;
pub mod integrate;
pub mod kepler;
pub mod landing;
pub mod light;
pub mod materials;
pub mod math;
pub mod net;
pub mod props;
pub mod proximity;
pub mod relativity;
pub mod rigid;
pub mod save;
pub mod sol;
pub mod systems;
pub mod terrain;
pub mod thermal;
pub mod time;
pub mod vessel;
pub mod world;
