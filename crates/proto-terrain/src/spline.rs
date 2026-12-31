//! Exact GEN-205 cubic B-spline store reader on prefiltered interpolating coefficients (Spec v20 Rules 3 & 34).
//!
//! Uses `planet_generators::erosion_layer::kernel_read` and `bspline_value_gradient_lap` directly on
//! mirror-boundary prefiltered cubic B-spline coefficients (`1/6 c_{i-1} + 4/6 c_i + 1/6 c_{i+1} = z_i`)
//! so every stored cell centre returns its exact stored height while passing C^2 smoothly between cells.

use planet_generators::erosion_layer::{bspline_value_gradient_lap, kernel_read};

/// Mirror-boundary 1D cubic B-spline causal/anti-causal prefilter (Unser 1991, pole z1 = -2 + sqrt(3)).
/// Solves `1/6 c_{i-1} + 4/6 c_i + 1/6 c_{i+1} = x_i` in O(N) time with exact mirror boundary conditions.
fn prefilter_1d_in_place(buf: &mut [f64]) {
    let n = buf.len();
    if n <= 1 {
        return;
    }
    const Z1: f64 = -0.267_949_192_431_122_7; // -2.0 + sqrt(3.0)
    const GAIN: f64 = 6.0;

    for v in buf.iter_mut() {
        *v *= GAIN;
    }

    // Exact causal initialization for mirror boundary (sum_{k=0}^{horizon} z1^k * buf[k])
    let horizon = 24usize.min(n - 1);
    let mut sum = buf[0];
    let mut zn = Z1;
    let iz = Z1.powi((n - 1) as i32);
    if n <= 24 {
        let mut z2n = iz * iz;
        let denom = 1.0 - z2n;
        let mut acc = buf[0] + iz * buf[n - 1];
        let mut zk = Z1;
        z2n = iz * iz / Z1;
        for k in 1..(n - 1) {
            acc += (zk + z2n) * buf[k];
            zk *= Z1;
            z2n /= Z1;
        }
        buf[0] = acc / denom;
    } else {
        for &v in &buf[1..=horizon] {
            sum += zn * v;
            zn *= Z1;
        }
        buf[0] = sum;
    }

    // Causal pass
    for i in 1..n {
        buf[i] += Z1 * buf[i - 1];
    }

    // Anti-causal initialization for mirror boundary
    buf[n - 1] = (Z1 / (Z1 * Z1 - 1.0)) * (Z1 * buf[n - 2] + buf[n - 1]);

    // Anti-causal pass
    for i in (0..(n - 1)).rev() {
        buf[i] = Z1 * (buf[i + 1] - buf[i]);
    }
}

/// Mirror index into `[0, n - 1]`.
#[inline]
fn mirror_idx(mut i: isize, n: usize) -> usize {
    if n <= 1 {
        return 0;
    }
    let m = (n - 1) as isize;
    loop {
        if i < 0 {
            i = -i;
        } else if i > m {
            i = 2 * m - i;
        } else {
            return i as usize;
        }
    }
}

/// Prefiltered 2D cubic B-spline coefficient grid for exact Rule 3 / Rule 34 / GEN-205 reads.
pub struct BsplineGrid2D {
    pub w: usize,
    pub h: usize,
    pub coeffs: Vec<f64>,
}

impl BsplineGrid2D {
    /// Builds interpolating cubic B-spline coefficients from a `w x h` stored height grid.
    pub fn from_f32(z: &[f32], w: usize, h: usize) -> Self {
        assert_eq!(z.len(), w * h);
        let mut coeffs: Vec<f64> = z.iter().map(|&v| f64::from(v)).collect();
        // Prefilter rows
        for y in 0..h {
            prefilter_1d_in_place(&mut coeffs[y * w..(y + 1) * w]);
        }
        // Prefilter columns
        let mut col = vec![0.0f64; h];
        for x in 0..w {
            for y in 0..h {
                col[y] = coeffs[y * w + x];
            }
            prefilter_1d_in_place(&mut col);
            for y in 0..h {
                coeffs[y * w + x] = col[y];
            }
        }
        Self { w, h, coeffs }
    }

    #[inline]
    fn stencil(&self, x: f64, y: f64) -> ([[f64; 4]; 4], f64, f64) {
        let xc = x.clamp(0.0, (self.w - 1) as f64);
        let yc = y.clamp(0.0, (self.h - 1) as f64);
        let i0 = libm::floor(xc) as isize;
        let j0 = libm::floor(yc) as isize;
        let fx = xc - i0 as f64;
        let fy = yc - j0 as f64;
        let mut p = [[0.0f64; 4]; 4];
        for r in 0..4 {
            let yy = mirror_idx(j0 + r as isize - 1, self.h);
            let row = yy * self.w;
            for c in 0..4 {
                let xx = mirror_idx(i0 + c as isize - 1, self.w);
                p[r][c] = self.coeffs[row + xx];
            }
        }
        (p, fx, fy)
    }

    /// Evaluates the exact interpolating GEN-205 cubic B-spline height at cell-center coordinate `(x, y)`.
    #[inline]
    pub fn eval(&self, x: f64, y: f64) -> f64 {
        let (p, fx, fy) = self.stencil(x, y);
        kernel_read(p, fx, fy)
    }

    /// Evaluates `(value, dz/dx_cell, dz/dy_cell)` at cell-center coordinate `(x, y)` using GEN-205's exact derivatives.
    #[inline]
    pub fn eval_val_grad(&self, x: f64, y: f64) -> (f64, f64, f64) {
        let (p, fx, fy) = self.stencil(x, y);
        let (v, gx, gy, _, _, _) = bspline_value_gradient_lap(&p, fx, fy);
        (v, gx, gy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bspline_interpolates_samples_exactly_and_grad_matches_fd() {
        let (w, h) = (32, 28);
        let mut z = vec![0.0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                let v = 100.0
                    + 17.5 * libm::sin(0.31 * x as f64 + 0.19 * y as f64)
                    + 6.2 * libm::cos(0.57 * y as f64 - 0.11 * x as f64)
                    + 0.4 * x as f64;
                z[y * w + x] = v as f32;
            }
        }
        let g = BsplineGrid2D::from_f32(&z, w, h);
        for y in 0..h {
            for x in 0..w {
                let got = g.eval(x as f64, y as f64);
                let exp = f64::from(z[y * w + x]);
                assert!(
                    (got - exp).abs() < 1.0e-9,
                    "sample mismatch at ({x},{y}): got={got} exp={exp}"
                );
            }
        }
        // Check analytical gradient against centered finite difference at interior sub-cell point
        let (qx, qy) = (14.37, 11.62);
        let (_, gx, gy) = g.eval_val_grad(qx, qy);
        let eps = 1.0e-5;
        let fdx = (g.eval(qx + eps, qy) - g.eval(qx - eps, qy)) / (2.0 * eps);
        let fdy = (g.eval(qx, qy + eps) - g.eval(qx, qy - eps)) / (2.0 * eps);
        assert!((gx - fdx).abs() < 1.0e-6, "gx={gx} fdx={fdx}");
        assert!((gy - fdy).abs() < 1.0e-6, "gy={gy} fdy={fdy}");
    }
}
