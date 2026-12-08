//! A cabin's carbon dioxide and its scrubber (FOUNDATION-3; the `scrubber`
//! model NETWORKS reserved for `life_support.sorbent`, part-laws 3.10).
//! Status: skeleton.
//!
//! * **The cabin's CO₂** is one lumped amount in the cabin's air (kg; the
//!   property tables carry no CO₂ yet, so it rides beside the cabin's
//!   `gas_volume` on the fluid network, its partial pressure by the ideal-gas
//!   law at the cabin's temperature).
//! * **The crew** breathe it out at their rate (NASA's BVAD nominal,
//!   1.04 kg a day each, P: the bed's own `co2_rate`).
//! * **The bed** takes a share η of the CO₂ in the air its fan pushes
//!   through it each pass, so it removes η·Q·c (Q the fan's flow, c the
//!   concentration): dm/dt = made − k·m with k = η·Q/V, stepped in closed
//!   form, m_eq + (m − m_eq)·e^(−k·dt), exact at any length (live ticks and
//!   the coast's lattice agree). It takes no more than it still can: its
//!   sorbent's capacity times its utilisation, less what it has taken; then
//!   it is spent and the CO₂ climbs at the crew's rate. With its fan
//!   unpowered it takes nothing.
//!
//! The same law as the old craft's `systems::crew::scrub` (moles there), so
//! that module's cabin can go with the old craft. Not yet: oxygen drawn from
//! the cabin's air (the fluid network's volumes have no sink), water
//! vapour, heat, the crew's limits.

use serde::{Deserialize, Serialize};

/// A crew member's CO₂ output when the bed states none (kg/s: BVAD nominal,
/// 1.04 kg/day, P).
pub const CO2_MADE: f64 = 1.04 / 86_400.0;
/// The fan's flow through the bed (m³/s, E: RESEARCH's 15 L/s, falcon9.md
/// §5.5, the old craft's).
pub const FAN_FLOW: f64 = 0.015;
/// The share of the CO₂ the bed takes each pass (E: RESEARCH's 0.9).
pub const EFFICIENCY: f64 = 0.9;
/// CO₂'s gas constant (J/(kg·K)): R / 0.04401 kg/mol.
pub const R_CO2: f64 = 8.314_462_618 / 0.044_01;

/// A sorbent bed serving a cabin (static data).
#[derive(Clone, Debug, PartialEq)]
pub struct Scrubber {
    /// The CO₂ its bed can take in all (kg): sorbent × capacity × utilisation.
    pub capacity: f64,
    /// The crew it serves and each one's output (kg/s).
    pub crew: f64,
    pub made: f64,
    /// The cabin air's volume (m³).
    pub volume: f64,
    /// k = η·Q/V (1/s).
    pub rate: f64,
}

/// The cabin's air as the scrubber sees it (saved with the interior).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CabinAir {
    /// CO₂ in the cabin's air (kg) and what the bed has taken (kg).
    pub co2: f64,
    pub taken: f64,
}

impl Scrubber {
    /// A bed of `capacity` kg of CO₂ for `crew` each making `made` kg/s,
    /// in a cabin of `volume` m³ ([`FAN_FLOW`], [`EFFICIENCY`]).
    pub fn new(capacity: f64, crew: f64, made: f64, volume: f64) -> Scrubber {
        let rate = if volume > 0.0 { EFFICIENCY * FAN_FLOW / volume } else { 0.0 };
        Scrubber { capacity, crew, made, volume, rate }
    }

    /// The air after `dt` (see the module); `fan` whether the fan runs.
    pub fn step(&self, air: &CabinAir, fan: bool, dt: f64) -> CabinAir {
        let made = self.crew * self.made;
        let without = air.co2 + made * dt;
        let k = if fan { self.rate } else { 0.0 };
        let after = if k > 0.0 { made / k + (air.co2 - made / k) * crate::math::exp(-k * dt) } else { without };
        let removed = (without - after).clamp(0.0, (self.capacity - air.taken).max(0.0));
        CabinAir { co2: without - removed, taken: air.taken + removed }
    }

    /// The CO₂'s partial pressure (Pa) at the cabin's temperature `t` (K).
    pub fn partial_pressure(&self, air: &CabinAir, t: f64) -> f64 {
        if self.volume > 0.0 {
            air.co2 * R_CO2 * t / self.volume
        } else {
            0.0
        }
    }

    /// How long the bed lasts from `air` at the crew's rate (s): its time to
    /// spent, the warp stop's (D128). Infinite without crew.
    pub fn left(&self, air: &CabinAir) -> f64 {
        let made = self.crew * self.made;
        if made > 0.0 {
            (self.capacity - air.taken).max(0.0) / made
        } else {
            f64::INFINITY
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three crew in 7 m³ with a 15.6 kg bed (the capsule's): the CO₂ settles
    /// where the bed takes what they make, m_eq = made/k, 149 Pa at 295 K
    /// (by hand: 3 × 1.04 kg/d over η·Q/V = 0.9 × 0.015/7 per s is 0.0187 kg,
    /// times R_CO₂·T/V); within 0.1 % of it after an hour (e^(−k·3600) =
    /// 9.6e-4); chunked equals one step; the bed is spent after capacity over
    /// their rate, and the CO₂ then climbs at their rate; no fan, no
    /// scrubbing.
    #[test]
    fn the_bed_holds_the_cabin_then_is_spent() {
        let s = Scrubber::new(15.6, 3.0, CO2_MADE, 7.0);
        let start = CabinAir::default();
        let hour = s.step(&start, true, 3_600.0);
        let mut chunked = start;
        for _ in 0..3_600 {
            chunked = s.step(&chunked, true, 1.0);
        }
        assert!((hour.co2 - chunked.co2).abs() < 1e-12 && (hour.taken - chunked.taken).abs() < 1e-9);
        let eq = 3.0 * CO2_MADE / s.rate;
        let p = s.partial_pressure(&hour, 295.0);
        println!(
            "an hour: {:.4} kg CO2 ({p:.1} Pa), equilibrium {eq:.4} kg; lasts {:.2} days",
            hour.co2,
            s.left(&hour) / 86_400.0
        );
        assert!((hour.co2 - eq).abs() < 1e-3 * eq && (p - 148.9).abs() < 0.5, "{p} Pa");
        // Spent after its capacity: 5 days for three.
        let days = s.left(&start) / 86_400.0;
        assert!((days - 15.6 / (3.0 * 1.04)).abs() < 1e-9, "{days}");
        let spent = s.step(&start, true, 6.0 * 86_400.0);
        assert!((spent.taken - 15.6).abs() < 1e-9);
        let later = s.step(&spent, true, 3_600.0);
        assert!((later.co2 - spent.co2 - 3.0 * CO2_MADE * 3_600.0).abs() < 1e-9);
        // No fan: nothing taken.
        let off = s.step(&start, false, 3_600.0);
        assert_eq!(off.taken, 0.0);
    }
}
