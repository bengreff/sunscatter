//! Pump and turbine maps (D139, answer 57; network-solvers.md 2.1, 7.3):
//! similarity laws scaled to a turbopump's design point. Pure functions,
//! smooth in every argument (Newton's need: network-solvers.md 17.4), with
//! table tests. The shaft that couples them is inside the turbopump component
//! (D146): one speed unknown per turbopump in the fluid network.
//!
//! **Pump** (E: a generic radial pump's non-dimensional curves, scaled to the
//! design point by similarity). With n = ω/ω_d, q = Q/Q_d (volume flow) and
//! r = ρ/ρ_d, the quadratic similarity form (Δp = a·ρ·n² + b·n·ṁ + c·ṁ²/ρ,
//! the form system models fit to pump maps, e.g. Cho and Kim as cited by
//! Çopuroğlu 2026, eq. 3.12):
//! * pressure rise Δp = Δp_d·r·(h₀·n|n| − (h₀ − 1)·q|q|), with the shut-off
//!   head h₀ = 1.15 of the design head (E: radial rocket pumps 1.1-1.2);
//! * shaft torque τ = τ_d·r·(α·q·n + β·n|n| + γ·q|q|), with α = 0.40,
//!   β = 0.45 (the shut-off torque, E: radial pumps 0.4-0.6 of design),
//!   γ = 0.15; α + β + γ = 1 meets the design point, and α − 2γ = 3 − 2h₀
//!   puts the best efficiency at the design flow coefficient (q/n = 1).
//!   The efficiency Q·Δp/(τ·ω) is then η_d at design, 0.81 η_d at half the
//!   design flow coefficient, 0.88 η_d at 1.5 times it.
//!
//! A stopped pump (n = 0) is a quadratic resistance; reverse flow and reverse
//! speed keep the same polynomials (no kinks: |x|·x is C1). Cavitation (the
//! head lost when NPSH falls short) is not built.
//!
//! **Turbine** (E: a single-stage impulse turbine, efficiency parabolic in
//! the velocity ratio U/C₀ with its peak at the design point): its nozzles
//! are the gas generator's throat (choked), so its flow is the gas
//! generator's; the rotor discharges through an exit nozzle sized for the
//! design pressure ratio, so its outlet pressure is max(that nozzle's choke,
//! the duct downstream), smoothly. Power = ṁ·η·Δh_is with
//! Δh_is = cₚ·T_in·(1 − (p_out/p_in)^((γ−1)/γ)) and C₀ = √(2Δh_is); with
//! η = η_d·y·(2 − y), y = (U/C₀)/(U/C₀)_d = n·C₀_d/C₀, the torque is
//! τ = ṁ·η_d·(C₀_d/ω_d)·(C₀ − n·C₀_d/2): finite at rest (an impulse
//! turbine's stall torque), negative when it windmills.

use super::engine::gamma_fn;
use crate::math::{pow, sqrt_pos};

/// The pump's shut-off head over its design head (E).
pub const SHUTOFF_HEAD: f64 = 1.15;
/// The torque polynomial's coefficients (see the module doc).
const TAU_QN: f64 = 0.40;
const TAU_NN: f64 = 0.45;
const TAU_QQ: f64 = 0.15;

/// A pump's design point, in SI.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PumpMap {
    /// Design volume flow (m³/s), pressure rise (Pa), density (kg/m³), speed
    /// (rad/s) and shaft torque (N·m).
    pub q_d: f64,
    pub dp_d: f64,
    pub rho_d: f64,
    pub omega_d: f64,
    pub tau_d: f64,
}

impl PumpMap {
    /// From a turbopump's stated design point: mass flow (kg/s), rise (Pa),
    /// the liquid's density at its inlet (kg/m³), efficiency and speed.
    pub fn design(mdot: f64, rise: f64, rho: f64, eta: f64, omega: f64) -> PumpMap {
        PumpMap { q_d: mdot / rho, dp_d: rise, rho_d: rho, omega_d: omega, tau_d: mdot * rise / (rho * eta * omega) }
    }

    /// The design shaft power (W).
    pub fn power_d(&self) -> f64 {
        self.tau_d * self.omega_d
    }

    /// Pressure rise (Pa) at mass flow `mdot` (kg/s), density `rho` and speed `omega`.
    pub fn rise(&self, mdot: f64, rho: f64, omega: f64) -> f64 {
        let (n, q, r) = (omega / self.omega_d, mdot / (rho * self.q_d), rho / self.rho_d);
        self.dp_d * r * (SHUTOFF_HEAD * n * n.abs() - (SHUTOFF_HEAD - 1.0) * q * q.abs())
    }

    /// Shaft torque (N·m) the pump takes.
    pub fn torque(&self, mdot: f64, rho: f64, omega: f64) -> f64 {
        let (n, q, r) = (omega / self.omega_d, mdot / (rho * self.q_d), rho / self.rho_d);
        self.tau_d * r * (TAU_QN * q * n + TAU_NN * n * n.abs() + TAU_QQ * q * q.abs())
    }
}

/// A turbine's design point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TurbineMap {
    /// Design efficiency (total to static), speed (rad/s), power (W).
    pub eta_d: f64,
    pub omega_d: f64,
    pub power_d: f64,
    /// Design spouting velocity C₀ (m/s).
    pub c0_d: f64,
    /// The rotor's exit nozzle (m²) and the design outlet-to-inlet
    /// temperature ratio its choke is taken at.
    pub a_exit: f64,
    pub theta_d: f64,
    /// The design outlet-to-inlet pressure ratio (a first guess for the duct
    /// after it when its gas generator lights).
    pub ratio_d: f64,
}

/// The gas driving a turbine.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drive {
    /// Inlet temperature (K), γ, gas constant (J/(kg·K)), inlet pressure (Pa).
    pub t: f64,
    pub gamma: f64,
    pub r: f64,
    pub p: f64,
}

impl Drive {
    pub fn cp(&self) -> f64 {
        self.gamma * self.r / (self.gamma - 1.0)
    }
}

/// What a turbine does at one state.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TurbineState {
    pub torque: f64,
    /// The rotor's outlet pressure (Pa) and the gas's outlet temperature (K).
    pub p_out: f64,
    pub t_out: f64,
    pub c0: f64,
}

/// The smooth maximum of two pressures (width 1 kPa).
fn smax(a: f64, b: f64) -> f64 {
    let d = a - b;
    0.5 * (a + b + sqrt_pos(d * d + 1.0e6))
}

/// The smooth positive part of an enthalpy drop (width 1 kJ/kg).
fn spos(y: f64) -> f64 {
    0.5 * (y + sqrt_pos(y * y + 1.0e6))
}

impl TurbineMap {
    /// Sizes a turbine for its design: the pumps' power `power` (W) at speed
    /// `omega`, efficiency `eta`, driven by `mdot` (kg/s) of `gas`. The
    /// isentropic drop it needs is P/(η·ṁ); its exit nozzle is sized for the
    /// pressure ratio that gives it. Fails when the gas cannot give that much.
    pub fn design(power: f64, omega: f64, eta: f64, mdot: f64, gas: Drive) -> Result<TurbineMap, String> {
        let dh = power / (eta * mdot);
        let cpt = gas.cp() * gas.t;
        if !(dh > 0.0 && dh < 0.9 * cpt) {
            return Err(format!(
                "the turbine needs {:.0} kJ/kg from a gas that holds {:.0} kJ/kg: its gas generator's flow is too small",
                dh / 1e3,
                cpt / 1e3
            ));
        }
        let e = (gas.gamma - 1.0) / gas.gamma;
        // (p_out/p_in)^e = 1 − Δh/(cₚT)
        let ratio = pow(1.0 - dh / cpt, 1.0 / e);
        let p_out = gas.p * ratio;
        let theta = 1.0 - eta * dh / cpt;
        let a_exit = mdot * sqrt_pos(gas.r * gas.t * theta) / (p_out * gamma_fn(gas.gamma));
        Ok(TurbineMap {
            eta_d: eta,
            omega_d: omega,
            power_d: power,
            c0_d: sqrt_pos(2.0 * dh),
            a_exit,
            theta_d: theta,
            ratio_d: ratio,
        })
    }

    /// A turbine's design before its gas generator sizes it ([`Self::design`]):
    /// efficiency, speed and power only.
    pub fn rated(eta: f64, omega: f64, power: f64) -> TurbineMap {
        TurbineMap { eta_d: eta, omega_d: omega, power_d: power, c0_d: 0.0, a_exit: 0.0, theta_d: 1.0, ratio_d: 1.0 }
    }

    /// The turbine at flow `mdot` of `gas`, speed `omega`, with `p_down` (Pa)
    /// in the duct after it.
    pub fn state(&self, mdot: f64, gas: Drive, omega: f64, p_down: f64) -> TurbineState {
        let choke = mdot * sqrt_pos(gas.r * gas.t * self.theta_d) / (self.a_exit * gamma_fn(gas.gamma));
        let p_out = smax(choke, p_down);
        let e = (gas.gamma - 1.0) / gas.gamma;
        let cp = gas.cp();
        let dh = cp * gas.t * (1.0 - pow(p_out / (gas.p + 1.0), e));
        let c0 = sqrt_pos(2.0 * spos(dh));
        let n = omega / self.omega_d;
        let k = self.eta_d * self.c0_d;
        let torque = mdot * k / self.omega_d * (c0 - 0.5 * n * self.c0_d);
        // Work per kg, ω·τ/ṁ, without dividing by the flow.
        let w = k * n * (c0 - 0.5 * n * self.c0_d);
        TurbineState { torque, p_out, t_out: gas.t - w / cp, c0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, rel: f64) -> bool {
        (a - b).abs() <= rel * b.abs().max(1e-300)
    }

    /// The pump at its design point, at shut-off, stopped, and by similarity
    /// at other speeds; the efficiency curve's shape.
    #[test]
    fn pump_table() {
        // A LOX pump: 23.2 kg/s, 6.2 MPa, 1,141 kg/m³, η 0.65, 3,770 rad/s.
        let p = PumpMap::design(23.2, 6.2e6, 1141.0, 0.65, 3770.0);
        let (m, rho, w) = (23.2, 1141.0, 3770.0);
        assert!(close(p.rise(m, rho, w), 6.2e6, 1e-12));
        assert!(close(p.torque(m, rho, w), p.tau_d, 1e-12));
        // Power at design: ṁ·Δp/(ρ·η) = 193.9 kW.
        assert!(close(p.power_d(), 23.2 * 6.2e6 / (1141.0 * 0.65), 1e-12) && close(p.power_d(), 193_946.0, 1e-4));
        // Shut-off: 1.15 of the head, 0.45 of the torque.
        assert!(close(p.rise(0.0, rho, w), 1.15 * 6.2e6, 1e-12));
        assert!(close(p.torque(0.0, rho, w), 0.45 * p.tau_d, 1e-12));
        // Stopped: a resistance, −0.15·Δp_d at the design flow.
        assert!(close(p.rise(m, rho, 0.0), -0.15 * 6.2e6, 1e-12));
        // Similarity: half speed at half flow is a quarter of the rise.
        assert!(close(p.rise(0.5 * m, rho, 0.5 * w), 0.25 * 6.2e6, 1e-12));
        // Efficiency relative to design: 1 at q/n = 1, 0.81 at 0.5, 0.88 at 1.5.
        let eta = |q: f64| q * m / rho * p.rise(q * m, rho, w) / (p.torque(q * m, rho, w) * w) / 0.65;
        assert!(close(eta(1.0), 1.0, 1e-12));
        assert!(close(eta(0.5), 0.8091, 1e-3) && close(eta(1.5), 0.8786, 1e-3), "{} {}", eta(0.5), eta(1.5));
        assert!(eta(0.95) < 1.0 && eta(1.05) < 1.0);
        // Density scales the rise and torque (the head is the pump's).
        assert!(close(p.rise(m * 0.5, rho * 0.5, w), 0.5 * 6.2e6, 1e-12));
    }

    /// The turbine sized for its design meets it; its choke and torque laws.
    #[test]
    fn turbine_table() {
        let gas = Drive { t: 950.0, gamma: 1.11, r: 262.0, p: 5.0e6 };
        let t = TurbineMap::design(350e3, 3770.0, 0.5, 1.17, gas).unwrap();
        // Δh_is = 350 kW/(0.5 × 1.17) = 598 kJ/kg; C₀ = √(2Δh) = 1,094 m/s.
        assert!(close(t.c0_d, (2.0 * 350e3 / (0.5 * 1.17f64)).sqrt(), 1e-12) && close(t.c0_d, 1093.9, 1e-4));
        let s = t.state(1.17, gas, 3770.0, 1e5);
        assert!(close(s.torque * 3770.0, 350e3, 1e-6), "{}", s.torque * 3770.0);
        assert!(close(s.c0, t.c0_d, 1e-6));
        // The outlet: the gas has lost P/(ṁ·cₚ).
        assert!(close(s.t_out, 950.0 - 350e3 / (1.17 * gas.cp()), 1e-6));
        // Stall torque: twice the design torque's share at rest (impulse).
        let stall = t.state(1.17, gas, 0.0, 1e5);
        assert!(close(stall.torque, 2.0 * 350e3 / 3770.0, 1e-6) && stall.t_out == 950.0);
        // Runaway: zero torque at n = 2·C₀/C₀_d.
        assert!(t.state(1.17, gas, 2.0 * 3770.0 * s.c0 / t.c0_d, 1e5).torque.abs() < 1e-9);
        // A back-pressure above the exit nozzle's choke cuts the drop.
        assert!(t.state(1.17, gas, 3770.0, 2.0 * s.p_out).torque < 0.8 * s.torque);
        // A gas generator too small for its pumps is refused.
        assert!(TurbineMap::design(350e3, 3770.0, 0.5, 0.1, gas).is_err());
    }
}
