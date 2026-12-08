//! The engine boundary (ruling 16; network-solvers.md section 7; interview
//! answers 7, 8, 45-48). Status: skeleton (the CEA placeholder runs in the
//! fluid network's tests).
//!
//! **CRUCIBLE replaces what is behind this boundary** (the owner's engine
//! simulator, `~/inquiry-project`, about two months out). The split follows
//! CRUCIBLE's own system boundary (`VISION_SCOPE.md`, "The system boundary";
//! `TECHNICAL_PLAN.md` steps 4, 6, 9, 12):
//!
//! * **Inputs, from the network:** each supply's composition (the propellant),
//!   its mass flow and its enthalpy (the injector's flow responds to chamber
//!   pressure through the injector orifice, which stays on the network); the
//!   igniter (an event: lit or not, and the time since ignition); the ambient
//!   pressure. The geometry (chamber and nozzle contour) and the walls are the
//!   design's, fixed when the model is built. Pumps and valves stay on the
//!   network: CRUCIBLE does not simulate them.
//! * **Outputs, to the network and the vessel:** the delivered c* (so the
//!   chamber's flow balance Pc·A_t = c*·ṁ closes inside the network's Newton
//!   block), thrust, Isp, the exit state for the plume, and the wall heat flux
//!   (later, with the regen jacket). Over a start, a startup profile; after
//!   it, the steady behaviour: "a startup profile and then a constant behavior
//!   table" (owner).
//!
//! [`ChamberModel`] is that boundary. [`Cea`] is this week's placeholder:
//! NASA CEA 3.3.4 thermochemistry (`sim::props::combustion`) plus per-design
//! algebra: the design's rated c* efficiency (answer 8a), the nozzle's
//! divergence factor from its geometry, the ambient term. A CRUCIBLE model
//! is another implementation reading a per-design table CRUCIBLE writes, on
//! the same inputs; the fluid network does not change.

use crate::math::{atan2, cos};
use crate::props::combustion::{self, Model, Thermo};

/// One supply into the chamber, as the network delivers it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Supply {
    /// Mass flow (kg/s).
    pub mdot: f64,
    /// Specific enthalpy above the combustion table's reference state for
    /// this propellant (J/kg): its inlet temperature, regen heating.
    pub dh: f64,
}

/// The chamber's state as the boundary sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Operating {
    pub pc: f64,
    pub ox: Supply,
    pub fuel: Supply,
    /// Ambient pressure at the nozzle exit (Pa).
    pub p_ambient: f64,
    /// Seconds since ignition (the startup profile's clock).
    pub t_lit: f64,
}

impl Operating {
    pub fn mdot(&self) -> f64 {
        self.ox.mdot + self.fuel.mdot
    }

    /// The mixture ratio O/F, smooth through zero flows: ox/(|fuel| + 1e-6
    /// kg/s). (With `max(fuel, 1e-9)` a finite-difference step on a chamber
    /// lit with no flow sent O/F from 0 to 100 and c* across its table, so
    /// Newton's Jacobian disagreed with its residual.)
    pub fn of(&self) -> f64 {
        self.ox.mdot / (self.fuel.mdot.abs() + 1e-6)
    }

    /// Enthalpy added per kg of mixture (J/kg), the table's Δh axis.
    pub fn dh(&self) -> f64 {
        let m = self.mdot();
        if m > 0.0 {
            (self.ox.mdot * self.ox.dh + self.fuel.mdot * self.fuel.dh) / m
        } else {
            0.0
        }
    }
}

/// What the engine gives back at a converged operating point.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Outputs {
    /// Thrust along the nozzle axis (N).
    pub thrust: f64,
    /// Specific impulse (s), thrust over the supplied flow times g₀.
    pub isp: f64,
    /// Delivered c* (m/s).
    pub cstar: f64,
    /// The exit plane: T (K), p (Pa), γ, molar mass (kg/mol).
    pub exit_t: f64,
    pub exit_p: f64,
    pub exit_gamma: f64,
    pub exit_molar_mass: f64,
}

/// The engine boundary: what CRUCIBLE will implement.
pub trait ChamberModel: Send + Sync {
    /// Throat area (m²): the flow balance is Pc·A_t = c*·ṁ.
    fn throat_area(&self) -> f64;
    /// The delivered c* (m/s) at this operating point (Pc, O/F, Δh, time
    /// since ignition). It closes the chamber's equation in the network.
    fn cstar(&self, op: &Operating) -> f64;
    /// Thrust, Isp and the plume at a converged operating point.
    fn outputs(&self, op: &Operating) -> Outputs;
    /// The oxidizer and fuel the model burns (table names).
    fn propellants(&self) -> (&str, &str);
}

/// g₀ (m/s²), for Isp in seconds.
pub const G0: f64 = 9.80665;

/// The CEA placeholder's design inputs (each labelled where it comes from).
#[derive(Clone, Debug, PartialEq)]
pub struct CeaDesign {
    pub throat_radius: f64,
    pub exit_radius: f64,
    /// Nozzle length from throat to exit (m), for the divergence factor.
    pub nozzle_length: f64,
    /// The design's rated c* efficiency (answer 8a), bounded by the field
    /// level when the career comes.
    pub eta_cstar: f64,
    /// Expansion model (answer 47).
    pub model: Model,
    /// The startup profile: (s since ignition, fraction of the steady c*
    /// efficiency), linear between points, 1 after the last. CEA has no start
    /// transient; this is a stated stand-in (E) until CRUCIBLE gives one.
    pub start: Vec<(f64, f64)>,
}

/// The CEA placeholder.
#[derive(Clone, Debug)]
pub struct Cea {
    pub design: CeaDesign,
    pub table: combustion::Table,
    a_t: f64,
    a_e: f64,
    eps: f64,
    /// The divergence factor λ = (1 + cos α)/2 of the equivalent cone from
    /// throat to exit (derived from the geometry; a bell's own λ when the
    /// contour is designed).
    lambda: f64,
}

impl Cea {
    pub fn new(design: CeaDesign, table: combustion::Table) -> Cea {
        let pi = crate::math::PI;
        let a_t = pi * design.throat_radius * design.throat_radius;
        let a_e = pi * design.exit_radius * design.exit_radius;
        let alpha = atan2(design.exit_radius - design.throat_radius, design.nozzle_length.max(1e-6));
        Cea { a_t, a_e, eps: a_e / a_t, lambda: 0.5 * (1.0 + cos(alpha)), design, table }
    }

    pub fn area_ratio(&self) -> f64 {
        self.eps
    }

    pub fn divergence(&self) -> f64 {
        self.lambda
    }

    /// The startup profile's fraction at `t` s after ignition.
    pub fn start_fraction(&self, t: f64) -> f64 {
        profile(&self.design.start, t)
    }

    fn thermo(&self, op: &Operating) -> Thermo {
        // The table's Pc range (0.2-20 MPa) is extrapolated one node below;
        // a chamber colder than that is not burning (held there).
        let pc = op.pc.max(0.13e6);
        self.table.state(self.design.model, pc, op.of(), op.dh(), self.eps)
    }
}

/// A piecewise-linear profile: 0 before the first point's value is reached,
/// held at 1 after the last point.
pub fn profile(points: &[(f64, f64)], t: f64) -> f64 {
    match points {
        [] => 1.0,
        [first, ..] if t <= first.0 => first.1,
        _ => {
            for w in points.windows(2) {
                let (a, b) = (w[0], w[1]);
                if t <= b.0 {
                    return a.1 + (b.1 - a.1) * (t - a.0) / (b.0 - a.0);
                }
            }
            points[points.len() - 1].1
        }
    }
}

impl ChamberModel for Cea {
    fn throat_area(&self) -> f64 {
        self.a_t
    }

    fn cstar(&self, op: &Operating) -> f64 {
        self.thermo(op).cstar * self.design.eta_cstar * self.start_fraction(op.t_lit)
    }

    /// F = λ·η_c*·Isp_vac,ideal(ε)·ṁ − p_a·A_e: the vacuum thrust coefficient
    /// scales with Pc·A_t = η_c*·c*·ṁ; the ambient term acts on the exit area.
    /// (Flow separation, Summerfield's criterion, comes later.)
    fn outputs(&self, op: &Operating) -> Outputs {
        let th = self.thermo(op);
        let eta = self.design.eta_cstar * self.start_fraction(op.t_lit);
        let mdot = op.mdot();
        let thrust = self.lambda * eta * th.exit[combustion::ISP_VAC] * mdot - op.p_ambient * self.a_e;
        let isp = if mdot > 0.0 { thrust / (mdot * G0) } else { 0.0 };
        Outputs {
            thrust,
            isp,
            cstar: th.cstar * eta,
            exit_t: th.exit[combustion::T],
            exit_p: th.exit[combustion::P_OVER_PC] * op.pc,
            exit_gamma: th.exit[combustion::GAMMA],
            exit_molar_mass: th.exit[combustion::MOLAR_MASS],
        }
    }

    fn propellants(&self) -> (&str, &str) {
        (&self.table.header.oxidizer, &self.table.header.fuel)
    }
}

/// Γ(γ) = √γ·(2/(γ+1))^((γ+1)/(2(γ−1))): the choked-flow function, so
/// c* = √(γRT)/Γ and a choked throat passes p·A·Γ/√(RT).
pub fn gamma_fn(gamma: f64) -> f64 {
    crate::math::sqrt_pos(gamma) * crate::math::pow(2.0 / (gamma + 1.0), (gamma + 1.0) / (2.0 * (gamma - 1.0)))
}

/// An ideal nozzle of a perfect gas (one-dimensional, isentropic, frozen):
/// the exit's pressure over the stagnation pressure for area ratio `eps`
/// (the supersonic root of the area-Mach relation, by bisection in the Mach
/// number on [1, 100], 64 halvings: the same bits everywhere) and the
/// vacuum thrust coefficient C_F = Γ·√(2γ/(γ−1)·(1 − (p_e/p₀)^((γ−1)/γ))) +
/// ε·p_e/p₀. Cold-gas thrusters (`net::fluid`'s thrusters); later the gas
/// generator's exhaust.
pub fn ideal_nozzle(gamma: f64, eps: f64) -> (f64, f64) {
    use crate::math::{pow, sqrt_pos};
    let g1 = gamma - 1.0;
    let ratio = |m: f64| pow(2.0 / (gamma + 1.0) * (1.0 + 0.5 * g1 * m * m), (gamma + 1.0) / (2.0 * g1)) / m;
    let (mut lo, mut hi) = (1.0, 100.0);
    for _ in 0..64 {
        let mid = 0.5 * (lo + hi);
        if ratio(mid) < eps {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let m = 0.5 * (lo + hi);
    let pe = pow(1.0 + 0.5 * g1 * m * m, -gamma / g1);
    let cf = gamma_fn(gamma) * sqrt_pos(2.0 * gamma / g1 * (1.0 - pow(pe, g1 / gamma))) + eps * pe;
    (pe, cf)
}

/// A gas generator behind the engine boundary (answer 48; D139): its gas from
/// the published fuel-rich stand-in (`props::standin`), not CEA. Its throat is
/// the turbine's nozzles (the choke the gas generator's pressure balances
/// against: Pc·A_t = c*·ṁ); it makes no thrust, and its `outputs` give the
/// gas it hands the turbine (T, p, γ, molar mass) as the exit state.
#[derive(Clone, Debug)]
pub struct GasGenerator {
    pub table: crate::props::standin::GgTable,
    pub throat_radius: f64,
    /// The startup profile (as [`CeaDesign::start`]); empty for none.
    pub start: Vec<(f64, f64)>,
}

impl GasGenerator {
    pub fn gas(&self, op: &Operating) -> crate::props::standin::GgGas {
        self.table.gas(op.of())
    }
}

impl ChamberModel for GasGenerator {
    fn throat_area(&self) -> f64 {
        crate::math::PI * self.throat_radius * self.throat_radius
    }

    fn cstar(&self, op: &Operating) -> f64 {
        let g = self.gas(op);
        crate::math::sqrt_pos(g.gamma * g.r * g.t) / gamma_fn(g.gamma) * profile(&self.start, op.t_lit)
    }

    fn outputs(&self, op: &Operating) -> Outputs {
        let g = self.gas(op);
        Outputs {
            thrust: 0.0,
            isp: 0.0,
            cstar: self.cstar(op),
            exit_t: g.t,
            exit_p: op.pc,
            exit_gamma: g.gamma,
            exit_molar_mass: 8.314_462_618 / g.r,
        }
    }

    fn propellants(&self) -> (&str, &str) {
        (&self.table.oxidizer, &self.table.fuel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::props::Props;

    /// The ideal nozzle against NACA 1135's tables (γ = 1.4): at M = 3,
    /// A/A* = 4.2346 and p/p₀ = 0.02722, so C_F,vac = 0.6847 × √(7 × (1 −
    /// 0.3571)) + 4.2346 × 0.02722 = 1.5678 (by hand); at M = 2, A/A* =
    /// 1.6875, p/p₀ = 0.1278. A sonic exit (ε = 1) gives p*/p₀ = 0.5283 and
    /// C_F = Γ·√(2γ/(γ−1)·(1 − 2/(γ+1))) + 0.5283 = 1.2679.
    #[test]
    fn ideal_nozzle_table() {
        let (pe, cf) = ideal_nozzle(1.4, 4.2346);
        assert!((pe - 0.02722).abs() < 2e-5 && (cf - 1.5678).abs() < 5e-4, "{pe} {cf}");
        let (pe, _) = ideal_nozzle(1.4, 1.6875);
        assert!((pe - 0.1278).abs() < 1e-4, "{pe}");
        let (pe, cf) = ideal_nozzle(1.4, 1.0);
        assert!((pe - 0.5283).abs() < 1e-4 && (cf - 1.2679).abs() < 5e-4, "{pe} {cf}");
        // Helium's thrust coefficient is lower at the same area ratio.
        assert!(ideal_nozzle(5.0 / 3.0, 50.0).1 < ideal_nozzle(1.4, 50.0).1);
    }

    /// The gas generator: c* from the stand-in's γ, R and T (by hand at O/F
    /// 0.35: 828 m/s), its products as the exit state, no thrust.
    #[test]
    fn gas_generator_table() {
        let table = Props::standard().gas_generator("oxygen", "rp-1").unwrap().clone();
        let gg = GasGenerator { table, throat_radius: 0.008, start: vec![] };
        let op = Operating {
            pc: 5e6,
            ox: Supply { mdot: 0.35, dh: 0.0 },
            fuel: Supply { mdot: 1.0, dh: 0.0 },
            p_ambient: 0.0,
            t_lit: 1.0,
        };
        assert!((gg.cstar(&op) - 828.0).abs() < 3.0, "{}", gg.cstar(&op));
        let out = gg.outputs(&op);
        assert_eq!((out.thrust, out.exit_p), (0.0, 5e6));
        assert!((out.exit_t - 943.0).abs() < 2.0 && (out.exit_molar_mass - 0.03195).abs() < 2e-4, "{out:?}");
        // Γ for γ = 1.4 is 0.6847 (the textbook value).
        assert!((gamma_fn(1.4) - 0.684_731).abs() < 1e-6);
    }

    fn kestrel_like() -> Cea {
        // A generic pressure-fed upper-stage engine (test values, E): Pc about
        // 0.9 MPa, area ratio 60, 0.92 c* efficiency.
        let table = Props::standard().combustion("oxygen", "rp-1").unwrap().clone();
        let d = CeaDesign {
            throat_radius: 0.0776,
            exit_radius: 0.0776 * 60f64.sqrt(),
            nozzle_length: 1.2,
            eta_cstar: 0.92,
            model: Model::Equilibrium,
            start: vec![(0.0, 0.5), (0.2, 1.0)],
        };
        Cea::new(d, table)
    }

    /// The boundary's algebra: the flow balance, vacuum and ambient thrust,
    /// Isp, the startup profile.
    #[test]
    fn cea_placeholder_table() {
        let e = kestrel_like();
        assert!((e.area_ratio() - 60.0).abs() < 1e-9);
        let op = Operating {
            pc: 0.93e6,
            ox: Supply { mdot: 6.9, dh: 0.0 },
            fuel: Supply { mdot: 3.0, dh: 0.0 },
            p_ambient: 0.0,
            t_lit: 5.0,
        };
        let c = e.cstar(&op);
        // CEA's c* at 0.93 MPa and O/F 2.3 is about 1,772 m/s (spike 2); times 0.92.
        assert!((c / 0.92 - 1772.0).abs() < 15.0, "{c}");
        let out = e.outputs(&op);
        // Vacuum Isp about 356 s ideal (spike 2) times λ and η.
        let ideal = out.isp / (e.divergence() * 0.92);
        assert!((ideal - 356.0).abs() < 3.0, "{ideal}");
        let sea = e.outputs(&Operating { p_ambient: 101_325.0, ..op });
        assert!((out.thrust - sea.thrust - 101_325.0 * e.a_e).abs() < 1e-6);
        // The start: half the c* efficiency at ignition, full after 0.2 s.
        assert!((e.cstar(&Operating { t_lit: 0.0, ..op }) / c - 0.5).abs() < 1e-12);
        assert!((e.cstar(&Operating { t_lit: 0.1, ..op }) / c - 0.75).abs() < 1e-12);
        assert_eq!(profile(&[], 3.0), 1.0);
    }

    /// Δh mixes by mass; O/F is ox/(|fuel| + 1e-6 kg/s): finite with no fuel.
    #[test]
    fn operating_table() {
        let op = Operating {
            ox: Supply { mdot: 3.0, dh: -10.0 },
            fuel: Supply { mdot: 1.0, dh: 30.0 },
            ..Default::default()
        };
        assert_eq!((op.mdot(), op.dh()), (4.0, 0.0));
        assert!((op.of() - 3.0).abs() < 1e-5);
        assert!(Operating::default().of().is_finite());
    }
}
