//! Cubic and bicubic Hermite interpolation on uniform nodes (network-solvers.md
//! section 13): only `+ − × ÷` and `floor`, so the same bits on every machine.
//! A query outside the nodes extrapolates the edge cell's cubic for at most one
//! cell, then is held there.

/// A uniform axis: node `i` at `x0 + i·dx`, `n` nodes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axis {
    pub x0: f64,
    pub dx: f64,
    pub n: usize,
}

impl Axis {
    /// The cell index and the coordinate inside it (0..1 inside the table).
    #[inline]
    pub fn cell(&self, x: f64) -> (usize, f64) {
        let s = ((x - self.x0) / self.dx).clamp(-1.0, self.n as f64);
        let i = (s.floor() as isize).clamp(0, self.n as isize - 2) as usize;
        (i, s - i as f64)
    }

    pub fn end(&self) -> f64 {
        self.x0 + self.dx * (self.n - 1) as f64
    }
}

/// The Hermite basis at `t` and its derivative: (h00, h10, h01, h11).
#[inline]
fn basis(t: f64) -> ([f64; 4], [f64; 4]) {
    let t2 = t * t;
    let t3 = t2 * t;
    (
        [2.0 * t3 - 3.0 * t2 + 1.0, t3 - 2.0 * t2 + t, -2.0 * t3 + 3.0 * t2, t3 - t2],
        [6.0 * t2 - 6.0 * t, 3.0 * t2 - 4.0 * t + 1.0, -6.0 * t2 + 6.0 * t, 3.0 * t2 - 2.0 * t],
    )
}

/// A 1-D table: per node and property (value, d/dx), node-major.
#[derive(Clone, Debug, PartialEq)]
pub struct T1 {
    pub x: Axis,
    pub props: usize,
    pub v: Vec<f64>,
}

impl T1 {
    /// (value, d/dx) of property `k` at `x`.
    pub fn at(&self, k: usize, x: f64) -> (f64, f64) {
        let (i, t) = self.x.cell(x);
        let w = 2 * self.props;
        let dx = self.x.dx;
        let (f0, d0) = (self.v[i * w + 2 * k], self.v[i * w + 2 * k + 1] * dx);
        let (f1, d1) = (self.v[(i + 1) * w + 2 * k], self.v[(i + 1) * w + 2 * k + 1] * dx);
        let (b, db) = basis(t);
        let f = b[0] * f0 + b[1] * d0 + b[2] * f1 + b[3] * d1;
        let g = db[0] * f0 + db[1] * d0 + db[2] * f1 + db[3] * d1;
        (f, g / dx)
    }
}

/// A 2-D table: per node (row `j` of y, column `i` of x) and property,
/// (f, f_x·dx, f_y·dy, f_xy·dx·dy).
#[derive(Clone, Debug, PartialEq)]
pub struct T2 {
    pub x: Axis,
    pub y: Axis,
    pub props: usize,
    pub v: Vec<f64>,
}

impl T2 {
    /// (f, ∂f/∂x, ∂f/∂y) of property `k` at (x, y).
    pub fn at(&self, k: usize, x: f64, y: f64) -> (f64, f64, f64) {
        let (i, u) = self.x.cell(x);
        let (j, w) = self.y.cell(y);
        let node = |ii: usize, jj: usize| {
            let o = ((jj * self.x.n + ii) * self.props + k) * 4;
            [self.v[o], self.v[o + 1], self.v[o + 2], self.v[o + 3]]
        };
        let (a, b, c, d) = (node(i, j), node(i + 1, j), node(i, j + 1), node(i + 1, j + 1));
        let (bx, dbx) = basis(u);
        let (by, dby) = basis(w);
        let g = |wx: &[f64; 4], wy: &[f64; 4]| {
            let r0 = wx[0] * a[0] + wx[1] * a[1] + wx[2] * b[0] + wx[3] * b[1];
            let r0y = wx[0] * a[2] + wx[1] * a[3] + wx[2] * b[2] + wx[3] * b[3];
            let r1 = wx[0] * c[0] + wx[1] * c[1] + wx[2] * d[0] + wx[3] * d[1];
            let r1y = wx[0] * c[2] + wx[1] * c[3] + wx[2] * d[2] + wx[3] * d[3];
            wy[0] * r0 + wy[1] * r0y + wy[2] * r1 + wy[3] * r1y
        };
        (g(&bx, &by), g(&dbx, &by) / self.x.dx, g(&bx, &dby) / self.y.dx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cubic is reproduced exactly (to round-off) by its own Hermite data,
    /// in one axis and as a tensor product in two.
    #[test]
    fn cubics_are_exact() {
        let f = |x: f64| 2.0 - x + 0.5 * x * x - 0.1 * x * x * x;
        let df = |x: f64| -1.0 + x - 0.3 * x * x;
        let ax = Axis { x0: -1.0, dx: 0.5, n: 7 };
        let mut v = Vec::new();
        for i in 0..ax.n {
            let x = ax.x0 + ax.dx * i as f64;
            v.extend([f(x), df(x)]);
        }
        let t = T1 { x: ax, props: 1, v };
        for x in [-1.0, -0.3, 0.0, 0.77, 1.9, 2.0] {
            let (a, b) = t.at(0, x);
            assert!((a - f(x)).abs() < 1e-12 && (b - df(x)).abs() < 1e-12, "{x}");
        }
        let g = |x: f64, y: f64| f(x) * (1.0 + y * y);
        let (ay, ny) = (Axis { x0: 0.0, dx: 0.25, n: 5 }, 5);
        let mut v = Vec::new();
        for j in 0..ny {
            for i in 0..ax.n {
                let (x, y) = (ax.x0 + ax.dx * i as f64, ay.x0 + ay.dx * j as f64);
                v.extend([
                    g(x, y),
                    df(x) * (1.0 + y * y) * ax.dx,
                    f(x) * 2.0 * y * ay.dx,
                    df(x) * 2.0 * y * ax.dx * ay.dx,
                ]);
            }
        }
        let t = T2 { x: ax, y: ay, props: 1, v };
        for (x, y) in [(0.1, 0.3), (-0.9, 0.99), (1.6, 0.05)] {
            let (a, bx, by) = t.at(0, x, y);
            assert!((a - g(x, y)).abs() < 1e-12, "{x} {y}");
            assert!((bx - df(x) * (1.0 + y * y)).abs() < 1e-11);
            assert!((by - f(x) * 2.0 * y).abs() < 1e-11);
        }
    }

    /// Outside the nodes: one cell of extrapolation, then held.
    #[test]
    fn held_beyond_one_cell() {
        let ax = Axis { x0: 0.0, dx: 1.0, n: 3 };
        assert_eq!(ax.cell(-5.0), (0, -1.0));
        assert_eq!(ax.cell(1.5), (1, 0.5));
        assert_eq!(ax.cell(9.0), (1, 2.0));
        assert_eq!(ax.end(), 2.0);
    }
}
