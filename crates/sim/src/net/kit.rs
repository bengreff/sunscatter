//! The solver kit (network-solvers.md section 1.2; answer 49): one owner for
//! the linear algebra, Newton, the step-halving rule and event roots, like
//! `sim::kepler` for Kepler (CLAUDE.md rule 5).
//!
//! Determinism (D127, section 1.3): every loop runs in index order; pivots are
//! chosen by comparing bit-identical values with ties to the lowest index;
//! Newton stops on a test that reads only bit-identical values, or at its cap;
//! a failed step is redone as 2, then 4, … sub-steps, the count fixed by the
//! failures alone. No `mul_add`, no platform math.

/// A dense matrix, row-major, `n × n`.
#[derive(Clone, Debug, PartialEq)]
pub struct Dense {
    pub n: usize,
    pub a: Vec<f64>,
}

impl Dense {
    pub fn zeros(n: usize) -> Dense {
        Dense { n, a: vec![0.0; n * n] }
    }

    #[inline]
    pub fn at(&self, i: usize, j: usize) -> f64 {
        self.a[i * self.n + j]
    }

    #[inline]
    pub fn set(&mut self, i: usize, j: usize, x: f64) {
        self.a[i * self.n + j] = x;
    }
}

/// An LU factorisation with partial pivoting.
#[derive(Clone, Debug, PartialEq)]
pub struct Lu {
    m: Dense,
    perm: Vec<usize>,
}

/// A zero pivot: a modelling error (a node with no path to any pressure, a
/// singular block), reported with its column, never patched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Singular(pub usize);

impl Lu {
    /// Factors `m`. The pivot of column k is the largest |value| at or below
    /// the diagonal, ties to the lowest row.
    pub fn factor(mut m: Dense) -> Result<Lu, Singular> {
        let n = m.n;
        let mut perm: Vec<usize> = (0..n).collect();
        for k in 0..n {
            let mut p = k;
            let mut best = m.at(k, k).abs();
            for i in k + 1..n {
                let v = m.at(i, k).abs();
                if v > best {
                    best = v;
                    p = i;
                }
            }
            if best == 0.0 || !best.is_finite() {
                return Err(Singular(k));
            }
            if p != k {
                for j in 0..n {
                    m.a.swap(k * n + j, p * n + j);
                }
                perm.swap(k, p);
            }
            let d = m.at(k, k);
            for i in k + 1..n {
                let f = m.at(i, k) / d;
                m.set(i, k, f);
                if f != 0.0 {
                    for j in k + 1..n {
                        let v = m.at(i, j) - f * m.at(k, j);
                        m.set(i, j, v);
                    }
                }
            }
        }
        Ok(Lu { m, perm })
    }

    /// Solves A·x = b.
    pub fn solve(&self, b: &[f64]) -> Vec<f64> {
        let n = self.m.n;
        let mut y: Vec<f64> = self.perm.iter().map(|&p| b[p]).collect();
        for i in 0..n {
            let mut s = y[i];
            for j in 0..i {
                s -= self.m.at(i, j) * y[j];
            }
            y[i] = s;
        }
        for i in (0..n).rev() {
            let mut s = y[i];
            for j in i + 1..n {
                s -= self.m.at(i, j) * y[j];
            }
            y[i] = s / self.m.at(i, i);
        }
        y
    }
}

/// Newton's settings: the stopping tolerance on the scaled update, the cap,
/// the finite-difference step for a numerical Jacobian (relative to each
/// unknown's scale), and the line search: an update whose largest scaled
/// component is above `far` is cut in halves (at most `backtracks` times)
/// until the equilibrated residual falls (Armijo's test), so a start far
/// from the root (flows at zero, a pump at speed) does not leap past it.
/// Near the root the full step is always taken (quadratic convergence).
/// The cap is 24: a cold start from rest (flows at zero against a pump at
/// speed, into vacuum) spends 10-11 damped iterations before its quadratic
/// ones (measured on the generic launcher's upper stage: 14 in all, past
/// the old cap of 12); a step that converged under a lower cap is
/// unchanged, bit for bit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Newton {
    pub tol: f64,
    pub cap: usize,
    pub fd: f64,
    pub far: f64,
    pub backtracks: usize,
}

impl Default for Newton {
    fn default() -> Self {
        Newton { tol: 1e-10, cap: 24, fd: 1e-5, far: 0.5, backtracks: 30 }
    }
}

/// Why Newton stopped without converging.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Failure {
    /// The cap was reached; the last scaled update.
    Cap(f64),
    Singular(usize),
    /// A residual or an update was not finite.
    NotFinite,
}

/// A converged solve: the unknowns and the iteration count.
#[derive(Clone, Debug, PartialEq)]
pub struct Solved {
    pub x: Vec<f64>,
    pub iterations: usize,
}

impl Newton {
    /// Solves F(x) = 0 from `x0`. `scale[i]` is unknown i's size (its update
    /// is measured against it); `residual` writes F(x) into its second
    /// argument. The Jacobian is by forward differences, one column per
    /// unknown in index order (the step `fd·scale[j]`, so a bit-identical
    /// input gives a bit-identical Jacobian), solved in scaled unknowns with
    /// each row equilibrated. Stops when every scaled update is below `tol`;
    /// fails at `cap`.
    pub fn solve(
        &self,
        x0: &[f64],
        scale: &[f64],
        mut residual: impl FnMut(&[f64], &mut [f64]),
    ) -> Result<Solved, Failure> {
        let n = x0.len();
        let mut x = x0.to_vec();
        let mut r = vec![0.0; n];
        let mut rp = vec![0.0; n];
        for it in 0..self.cap {
            residual(&x, &mut r);
            if r.iter().any(|v| !v.is_finite()) {
                return Err(Failure::NotFinite);
            }
            // The Jacobian in scaled unknowns (column j times scale[j]), each
            // row divided by its largest entry (equilibration, so energies in
            // J and flows in kg/s pivot fairly).
            let mut jac = Dense::zeros(n);
            for j in 0..n {
                let d = self.fd * scale[j];
                let keep = x[j];
                x[j] = keep + d;
                residual(&x, &mut rp);
                x[j] = keep;
                for i in 0..n {
                    jac.set(i, j, (rp[i] - r[i]) / self.fd);
                }
            }
            let mut rhs = vec![0.0; n];
            let mut weight = vec![1.0; n];
            for i in 0..n {
                let mut m = 0.0f64;
                for j in 0..n {
                    m = m.max(jac.at(i, j).abs());
                }
                let w = if m > 0.0 { 1.0 / m } else { 1.0 };
                for j in 0..n {
                    jac.set(i, j, jac.at(i, j) * w);
                }
                rhs[i] = -r[i] * w;
                weight[i] = w;
            }
            let lu = Lu::factor(jac).map_err(|Singular(k)| Failure::Singular(k))?;
            let dx: Vec<f64> = lu.solve(&rhs).iter().zip(scale).map(|(y, s)| y * s).collect();
            let mut big = 0.0f64;
            for j in 0..n {
                if !dx[j].is_finite() {
                    return Err(Failure::NotFinite);
                }
                big = big.max((dx[j] / scale[j]).abs());
            }
            // Far from the root: halve the step until the equilibrated
            // residual's squared norm falls (Armijo, c = 1e-4).
            let mut lambda = 1.0;
            if big > self.far {
                let norm = |r: &[f64]| (0..n).map(|i| (r[i] * weight[i]) * (r[i] * weight[i])).fold(0.0, |a, b| a + b);
                let n0 = norm(&r);
                let mut xt = vec![0.0; n];
                for _ in 0..self.backtracks {
                    for j in 0..n {
                        xt[j] = x[j] + lambda * dx[j];
                    }
                    residual(&xt, &mut rp);
                    let nt = norm(&rp);
                    if nt.is_finite() && nt <= (1.0 - 2e-4 * lambda) * n0 {
                        break;
                    }
                    lambda *= 0.5;
                }
            }
            for j in 0..n {
                x[j] += lambda * dx[j];
            }
            let size = lambda * big;
            if size < self.tol {
                return Ok(Solved { x, iterations: it + 1 });
            }
            if it + 1 == self.cap {
                return Err(Failure::Cap(size));
            }
        }
        Err(Failure::Cap(f64::INFINITY))
    }
}

/// The step-halving rule (section 1.2): a step of `h` that fails is redone as
/// 2 steps of h/2, each of those that fails as 2 of h/4, down to `depth`
/// halvings. `step(h, state)` tries one step of length h from `state` and
/// returns the new state, or `None` on failure. Returns the state after `h`
/// and the number of sub-steps taken, or the failure at the deepest level.
/// The sub-step count depends only on which steps failed, so it is the same
/// on every machine.
pub fn halving<S: Clone>(
    h: f64,
    state: &S,
    depth: u32,
    step: &mut impl FnMut(f64, &S) -> Option<S>,
) -> Option<(S, usize)> {
    if let Some(s) = step(h, state) {
        return Some((s, 1));
    }
    if depth == 0 {
        return None;
    }
    let (mid, a) = halving(0.5 * h, state, depth - 1, step)?;
    let (end, b) = halving(0.5 * h, &mid, depth - 1, step)?;
    Some((end, a + b))
}

/// An event's root inside a step (section 1.2): g(θ) = 0 for θ in [0, 1],
/// given g(0) = `g0` and g(1) = `g1` of opposite signs (or g1 = 0), by the
/// Illinois variant of regula falsi with a fixed cap. `g` evaluates the event
/// function at θ (on the step's interpolant). Returns θ, the end of the
/// bracket on the far side of the root (so the event has happened there).
pub fn root(g0: f64, g1: f64, cap: usize, mut g: impl FnMut(f64) -> f64) -> f64 {
    if g1 == 0.0 {
        return 1.0;
    }
    let (mut a, mut b, mut fa, mut fb) = (0.0f64, 1.0f64, g0, g1);
    let mut side = 0i8;
    for _ in 0..cap {
        let c = (a * fb - b * fa) / (fb - fa);
        if !(c > a && c < b) {
            break;
        }
        let fc = g(c);
        if fc == 0.0 {
            return c;
        }
        if (fc < 0.0) == (fb < 0.0) {
            b = c;
            fb = fc;
            if side == 1 {
                fa *= 0.5;
            }
            side = 1;
        } else {
            a = c;
            fa = fc;
            if side == -1 {
                fb *= 0.5;
            }
            side = -1;
        }
    }
    b
}

/// Sums in index order (the only order the networks sum in).
pub fn sum(xs: &[f64]) -> f64 {
    let mut s = 0.0;
    for x in xs {
        s += x;
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// LU: a small system solved exactly; a pivot tie goes to the lowest row;
    /// a singular matrix names its column.
    #[test]
    fn lu_table() {
        let m = Dense { n: 3, a: vec![2.0, 1.0, 1.0, 4.0, -6.0, 0.0, -2.0, 7.0, 2.0] };
        let x = Lu::factor(m).unwrap().solve(&[5.0, -2.0, 9.0]);
        for (a, b) in x.iter().zip([1.0, 1.0, 2.0]) {
            assert!((a - b).abs() < 1e-14, "{x:?}");
        }
        // Rows 0 and 1 tie in column 0: row 0 stays the pivot.
        let lu = Lu::factor(Dense { n: 2, a: vec![1.0, 2.0, -1.0, 3.0] }).unwrap();
        assert_eq!(lu.perm, vec![0, 1]);
        assert_eq!(Lu::factor(Dense { n: 2, a: vec![1.0, 2.0, 2.0, 4.0] }), Err(Singular(1)));
    }

    /// Newton converges quadratically on a smooth system, the same count and
    /// bits each time, and reports its cap.
    #[test]
    fn newton_table() {
        let f = |x: &[f64], r: &mut [f64]| {
            r[0] = x[0] * x[0] + x[1] * x[1] - 4.0;
            r[1] = x[0] - x[1];
        };
        let a = Newton::default().solve(&[1.0, 0.5], &[1.0, 1.0], f).unwrap();
        let b = Newton::default().solve(&[1.0, 0.5], &[1.0, 1.0], f).unwrap();
        assert_eq!(a, b);
        assert!((a.x[0] - 2f64.sqrt()).abs() < 1e-12 && a.iterations <= 7, "{a:?}");
        let capped = Newton { cap: 2, ..Newton::default() }.solve(&[1.0, 0.5], &[1.0, 1.0], f);
        assert!(matches!(capped, Err(Failure::Cap(_))));
        let singular = Newton::default().solve(&[1.0], &[1.0], |_, r| r[0] = 1.0);
        assert_eq!(singular, Err(Failure::Singular(0)));
    }

    /// From far away the line search keeps Newton from leaping: a residual
    /// with a laminar slope at zero (m·(|m| + 1e-3) = 4, root 2) converges
    /// from m = 0 within 12 iterations, which the full steps do not (they
    /// leap to about 4,000 and then only halve).
    #[test]
    fn line_search_table() {
        let f = |x: &[f64], r: &mut [f64]| r[0] = x[0] * (x[0].abs() + 1e-3) - 4.0;
        let a = Newton { cap: 12, ..Newton::default() }.solve(&[0.0], &[1.0], f).unwrap();
        assert!((a.x[0] - 1.999_500_062_5).abs() < 1e-9, "{a:?}");
        let full = Newton { far: f64::INFINITY, cap: 12, ..Newton::default() }.solve(&[0.0], &[1.0], f);
        assert!(matches!(full, Err(Failure::Cap(_))), "{full:?}");
    }

    /// Halving: a step that fails above a length is split until it passes;
    /// the count follows from the failures, and the end state is the same as
    /// stepping the small steps directly.
    #[test]
    fn halving_table() {
        let mut step = |h: f64, s: &f64| if h > 0.3 { None } else { Some(s + h) };
        assert_eq!(halving(0.2, &0.0, 3, &mut step), Some((0.2, 1)));
        assert_eq!(halving(1.0, &0.0, 3, &mut step), Some((1.0, 4)));
        assert_eq!(halving(1.0, &0.0, 1, &mut step), None);
    }

    /// Roots: a line's root exactly, a curve's to the cap's accuracy, and the
    /// returned θ always on the far side.
    #[test]
    fn root_table() {
        let line = |t: f64| 3.0 * t - 1.0;
        assert!((root(-1.0, 2.0, 20, line) - 1.0 / 3.0).abs() < 1e-15);
        let curve = |t: f64| t * t * t - 0.2;
        let r = root(curve(0.0), curve(1.0), 40, curve);
        assert!((r - 0.2f64.powf(1.0 / 3.0)).abs() < 1e-12 && curve(r) >= 0.0, "{r}");
        assert_eq!(root(-1.0, 0.0, 10, line), 1.0);
    }
}
