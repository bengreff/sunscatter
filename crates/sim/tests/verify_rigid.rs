//! VERIFY (brief-verify.md): rigid-body rotation against the analytic
//! torque-free motion of an asymmetric body (Landau & Lifshitz,
//! *Mechanics*, §37): with I₁ < I₂ < I₃ and 2EI₂ < M² < 2EI₃ the body
//! rates are Ω₁ ∝ cn τ, Ω₂ ∝ sn τ, Ω₃ ∝ dn τ with
//! τ = t·√((I₃ − I₂)(M² − 2EI₁)/(I₁I₂I₃)) and
//! k² = (I₂ − I₁)(2EI₃ − M²)/((I₃ − I₂)(M² − 2EI₁)), so Ω₂ repeats every
//! T = 4K(k)/√(…) and Ω₃ swings between √((M² − 2EI₁)/(I₃(I₃ − I₁))) and
//! that times k' = √(1 − k²). Both the live ticks (`rigid::tick`, RK4 at
//! 20 ms) and the coasts' closed form (`FreeRotation`) are checked, K(k) by
//! the arithmetic-geometric mean here (`docs/technical/physics-verification.md`).

use glam::{DMat3, DQuat, DVec3};
use sim::rigid::{self, FreeRotation};
use sim::vessel::Attitude;

/// K(k) = π / (2·AGM(1, k')).
fn complete_k(k2: f64) -> f64 {
    let (mut a, mut b) = (1.0f64, (1.0 - k2).sqrt());
    for _ in 0..40 {
        (a, b) = (0.5 * (a + b), (a * b).sqrt());
    }
    std::f64::consts::PI / (2.0 * a)
}

/// The analytic period of Ω₂ and the extremes of Ω₃ for principal moments
/// `i` (ascending) and body rates `w` (with Ω₂ = 0 at the start).
fn analytic(i: DVec3, w: DVec3) -> (f64, f64, f64) {
    let two_e = i.x * w.x * w.x + i.y * w.y * w.y + i.z * w.z * w.z;
    let m2 = (i * w).length_squared();
    assert!(two_e * i.y < m2 && m2 < two_e * i.z, "the polhode circles the I₃ axis");
    let scale = ((i.z - i.y) * (m2 - two_e * i.x) / (i.x * i.y * i.z)).sqrt();
    let k2 = (i.y - i.x) * (two_e * i.z - m2) / ((i.z - i.y) * (m2 - two_e * i.x));
    let w3_max = ((m2 - two_e * i.x) / (i.z * (i.z - i.x))).sqrt();
    (4.0 * complete_k(k2) / scale, w3_max, w3_max * (1.0 - k2).sqrt())
}

/// Times at which Ω₂ crosses zero upward (linear interpolation between
/// samples), and the extremes of Ω₃.
fn crossings(samples: &[(f64, DVec3)]) -> (Vec<f64>, f64, f64) {
    let mut up = Vec::new();
    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
    for w in samples.windows(2) {
        let ((t0, a), (t1, b)) = (w[0], w[1]);
        if a.y < 0.0 && b.y >= 0.0 {
            up.push(t0 + (t1 - t0) * (-a.y) / (b.y - a.y));
        }
        lo = lo.min(b.z);
        hi = hi.max(b.z);
    }
    (up, lo, hi)
}

/// An asymmetric body (principal moments 1, 2, 3 × 10⁵ kg·m², turned off
/// the body axes so the tensor is full), spun mostly about its largest
/// axis with a wobble, and spun about its intermediate axis just off the
/// separatrix (the tennis racket's flip, k² = 0.9999): over 20 polhode
/// periods the live RK4 ticks and the closed form both repeat Ω₂ at Landau
/// and Lifshitz's 4K(k) period within 1e-6 and swing Ω₃ between its
/// analytic extremes within 1e-6 rad/s.
#[test]
fn an_asymmetric_body_wobbles_and_flips_at_the_analytic_period() {
    for w_principal in [DVec3::new(0.3, 0.0, 1.0), DVec3::new(0.01, 1.0, 0.01)] {
        wobble(w_principal);
    }
}

fn wobble(w_principal: DVec3) {
    let i = DVec3::new(1.0e5, 2.0e5, 3.0e5);
    let (period, w3_max, w3_min) = analytic(i, w_principal);
    // Principal axes turned off the body axes: body = r · principal.
    let r = DQuat::from_xyzw(0.1, -0.2, 0.3, 0.9).normalize();
    let axes = DMat3::from_quat(r);
    let inertia = axes * DMat3::from_diagonal(i) * axes.transpose();
    let q = DQuat::from_xyzw(-0.3, 0.1, 0.2, 0.8).normalize();
    let att = Attitude { q, omega: q * (r * w_principal) };
    let dt = 0.02;
    let n = (20.0 * period / dt) as usize;
    let to_principal = |a: &Attitude| r.inverse() * (a.q.inverse() * a.omega);
    let mut live = Vec::with_capacity(n);
    let mut a = att;
    for k in 0..=n {
        live.push((k as f64 * dt, to_principal(&a)));
        a = rigid::tick(&a, &inertia, DVec3::ZERO, dt);
    }
    let free = FreeRotation::new(&att, &inertia);
    let closed: Vec<(f64, DVec3)> = (0..=n).map(|k| (k as f64 * dt, to_principal(&free.at(k as f64 * dt)))).collect();
    for (name, samples) in [("live RK4 ticks", &live), ("closed form", &closed)] {
        let (up, lo, hi) = crossings(samples);
        let measured = (up.last().unwrap() - up[0]) / (up.len() - 1) as f64;
        println!(
            "{name}: period {measured:.9} s (Landau-Lifshitz {period:.9} s, {:+.2e}); Ω₃ {lo:.9}..{hi:.9} (analytic {w3_min:.9}..{w3_max:.9})",
            measured / period - 1.0
        );
        assert!((measured / period - 1.0).abs() < 1e-6);
        assert!((lo - w3_min).abs() < 1e-6 && (hi - w3_max).abs() < 1e-6);
    }
}
