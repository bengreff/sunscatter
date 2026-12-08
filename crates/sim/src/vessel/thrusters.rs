//! A build's thrusters as the vessel flies them (D104 for builds;
//! FOUNDATION-3): each thruster is a cold-gas element on its island's fluid
//! network (`net::fluid`, network-solvers.md 17.9), and the vessel reads its
//! push at full duty from the state ([`crate::craft::interior::Interior::couples`]).
//! Two pure rules turn those pushes into attitude control:
//!
//! * [`authority`]: per body axis, the smaller of the torques the thrusters
//!   give either way about the centre of mass (what the hold may command).
//! * [`allocate`]: a tick's duties from the torque the hold wants and the
//!   pilot's translation. About each axis, the thrusters whose torque has
//!   the wanted sense fire together at the share that gives exactly the
//!   wanted torque about it; for a translation, those pushing within 25° of
//!   it fire at its length. The duties add (at most 1), and the force and
//!   torque they then give are the tick's: a layout whose thrusters turn the
//!   craft about two axes at once, or push it as they turn, does so (the
//!   hold is closed-loop and corrects it).
//!
//! A duty is the share of the tick a thruster's valve is open, never under
//! its shortest pulse ([`MIN_PULSE`]): a smaller one is not fired. The duties
//! fly on the fluid network over the tick, so the gas they spend is the
//! network's (the bottle empties, the regulator droops).

use crate::craft::interior::Couple;
use glam::DVec3;

/// A thruster fires for a translation within this cosine of its push (25°,
/// as the old craft's `systems::rcs`).
const ALIGNED: f64 = 0.906;

/// A thruster valve's shortest pulse (s, E: a cold-gas solenoid opens and
/// shuts in 1-5 ms). It also keeps the fluid network's thruster flows
/// above the range its solver resolves (a duty of 0.001 in a 20 ms tick
/// fails to converge, measured).
pub const MIN_PULSE: f64 = 1e-3;

/// A thruster counts about an axis when its torque about it is at least
/// this share of its whole torque (rounding in the centre of mass leaves
/// the rest).
const ABOUT: f64 = 1e-6;

/// Each couple's torque about `com` (body axes, N·m).
fn torques(couples: &[Couple], com: DVec3) -> Vec<DVec3> {
    couples.iter().map(|c| (c.at - com).cross(c.force)).collect()
}

/// The torque each sense can give about each axis: (plus, minus), both at
/// least zero.
fn senses(taus: &[DVec3]) -> (DVec3, DVec3) {
    let (mut plus, mut minus) = (DVec3::ZERO, DVec3::ZERO);
    for t in taus {
        for k in 0..3 {
            if t[k].abs() > ABOUT * t.length() {
                if t[k] > 0.0 {
                    plus[k] += t[k];
                } else {
                    minus[k] -= t[k];
                }
            }
        }
    }
    (plus, minus)
}

/// The thrusters' attitude authority about `com`: per body axis the
/// smaller of the torques they give either way (N·m).
pub fn authority(couples: &[Couple], com: DVec3) -> DVec3 {
    let (plus, minus) = senses(&torques(couples, com));
    plus.min(minus)
}

/// A tick's firing: each thruster's duty (aligned with the couples) and the
/// force and torque about the centre of mass they give (body axes).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Firing {
    pub duties: Vec<f64>,
    pub force: DVec3,
    pub torque: DVec3,
}

/// The duties over a tick of `dt` that give the torque `want` (body axes,
/// N·m; each axis within [`authority`]) and the translation `translate`
/// (body axes, its length at most 1 the duty), about `com` (see the
/// module); a duty under [`MIN_PULSE`] over `dt` is not fired.
pub fn allocate(couples: &[Couple], com: DVec3, want: DVec3, translate: DVec3, dt: f64) -> Firing {
    let taus = torques(couples, com);
    let (plus, minus) = senses(&taus);
    let mut duties = vec![0.0; couples.len()];
    for k in 0..3 {
        let (w, sense) = (want[k], if want[k] > 0.0 { plus[k] } else { minus[k] });
        if w == 0.0 || sense <= 0.0 {
            continue;
        }
        let share = (w.abs() / sense).min(1.0);
        for (d, t) in duties.iter_mut().zip(&taus) {
            if t[k].abs() > ABOUT * t.length() && t[k].signum() == w.signum() {
                *d += share;
            }
        }
    }
    let along = translate.length().min(1.0);
    if along > 0.0 {
        let dir = translate.normalize();
        for (d, c) in duties.iter_mut().zip(couples) {
            if c.force.length() > 0.0 && c.force.normalize().dot(dir) >= ALIGNED {
                *d += along;
            }
        }
    }
    let (mut force, mut torque) = (DVec3::ZERO, DVec3::ZERO);
    let shortest = MIN_PULSE / dt;
    for ((d, c), t) in duties.iter_mut().zip(couples).zip(&taus) {
        *d = if *d < shortest { 0.0 } else { d.min(1.0) };
        force += c.force * *d;
        torque += *t * *d;
    }
    Firing { duties, force, torque }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The thruster fixture's layout (`adapter-1.6m-937-rcs`): four pushing
    /// +Z at the adapter's radius, four tangential in two roll couples, at
    /// height `h` above the centre of mass, each `f` newtons.
    fn ring(f: f64, h: f64) -> Vec<Couple> {
        let r = 0.78;
        let c = |x: f64, y: f64, d: DVec3| Couple { at: DVec3::new(x, y, h), force: d * f };
        vec![
            c(r, 0.0, DVec3::Z),
            c(0.0, r, DVec3::Z),
            c(-r, 0.0, DVec3::Z),
            c(0.0, -r, DVec3::Z),
            c(r, 0.0, DVec3::Y),
            c(-r, 0.0, -DVec3::Y),
            c(r, 0.0, -DVec3::Y),
            c(-r, 0.0, DVec3::Y),
        ]
    }

    /// The authority of the ring, by hand: about X, one axial thruster
    /// (r·f) and two tangential ones (h·f each) either way; about Y one axial
    /// thruster each way (the tangential ones push along Y); about Z the two
    /// couples' r·f each way; with no gas, none.
    #[test]
    fn the_rings_authority() {
        let (f, h, r) = (10.0, 2.0, 0.78);
        let a = authority(&ring(f, h), DVec3::ZERO);
        let want = DVec3::new(r * f + 2.0 * h * f, r * f, 2.0 * r * f);
        assert!((a - want).length() < 1e-12, "{a} against {want}");
        assert_eq!(authority(&ring(0.0, h), DVec3::ZERO), DVec3::ZERO);
        // One sense missing about an axis: no authority about it.
        let one = [Couple { at: DVec3::X, force: DVec3::Y }];
        assert_eq!(authority(&one, DVec3::ZERO), DVec3::ZERO);
    }

    /// Allocation (table): the torque wanted about each axis given exactly
    /// about it; a roll is a pure couple (no force), a pitch pushes along
    /// the axis too (its axial thruster); a translation fires the thrusters
    /// along it; duties never pass 1.
    #[test]
    fn allocation_gives_the_wanted_torque() {
        let (f, h) = (10.0, 2.0);
        let couples = ring(f, h);
        let a = authority(&couples, DVec3::ZERO);
        // (want, translate, torque given, force given)
        let table = [
            (DVec3::ZERO, DVec3::ZERO, DVec3::ZERO, DVec3::ZERO),
            (DVec3::Z * a.z, DVec3::ZERO, DVec3::Z * a.z, DVec3::ZERO),
            (-DVec3::Z * 0.5 * a.z, DVec3::ZERO, -DVec3::Z * 0.5 * a.z, DVec3::ZERO),
            // +X: thruster 2 (+Z at +Y) and the tangential 6 and 7 (−Y): their
            // roll cancels.
            (DVec3::X * a.x, DVec3::ZERO, DVec3::X * a.x, DVec3::new(0.0, -2.0 * f, f)),
            (DVec3::ZERO, DVec3::Z * 0.5, DVec3::ZERO, DVec3::Z * 2.0 * f),
        ];
        for (i, (want, translate, torque, force)) in table.into_iter().enumerate() {
            let fire = allocate(&couples, DVec3::ZERO, want, translate, 0.02);
            assert!((fire.torque - torque).length() < 1e-9, "case {i}: torque {}", fire.torque);
            assert!((fire.force - force).length() < 1e-9, "case {i}: force {}", fire.force);
            assert!(fire.duties.iter().all(|d| (0.0..=1.0).contains(d)), "case {i}: {:?}", fire.duties);
        }
        // Everything at once: duties clamp at 1.
        let all = allocate(&couples, DVec3::ZERO, a, DVec3::Z, 0.02);
        assert!(all.duties.iter().all(|d| (0.0..=1.0).contains(d)));
        assert!(all.duties.contains(&1.0));
        // Under the shortest pulse: nothing fires.
        let tiny = allocate(&couples, DVec3::ZERO, a * 0.01, DVec3::ZERO, 0.02);
        assert_eq!((tiny.force, tiny.torque), (DVec3::ZERO, DVec3::ZERO));
        assert!(tiny.duties.iter().all(|&d| d == 0.0));
    }
}
