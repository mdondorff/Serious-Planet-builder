//! Reads of a B + L window dump (TEST-182, S-Erosion-5 E1): relief percentiles in floats and the rib band of a crop. Both are pure and bit-exact (CON-14: `libm`, a fixed order of every sum).
//! A dump is the grid of `final.f32` of `bl_dump` (B + L over the L cells of the tiles a region meets); the box is the region inside it.
use std::collections::VecDeque;

/// The L cell of the seed worlds' region layout (m): the cell the harness and the relief reads use.
pub use crate::metric_calibration::CELL_M;

/// A box of cells of the dump: `x0..x1` by `y0..y1` (half open).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadBox {
    pub x0: usize,
    pub x1: usize,
    pub y0: usize,
    pub y1: usize,
}

/// Relief percentiles over a box's land: p50 and p95 of the relief (max minus min of the heights in a square of `k` cells a side, clipped at the grid's edge), in metres as floats, and the number of samples.
#[derive(Clone, Copy, Debug)]
pub struct Relief {
    pub k: usize,
    pub p50: f64,
    pub p95: f64,
    pub samples: usize,
}

/// The side in cells of a square of `km` kilometres on the L grid.
pub fn square_cells(km: f64) -> usize {
    ((km * 1000.0 / CELL_M).round() as usize).max(3)
}

/// The sliding extreme of `line` over the window `[i - k / 2, i + (k - 1) / 2]` (clipped), by a monotone deque. `max` picks the maximum, else the minimum.
fn sliding(line: &[f64], k: usize, max: bool, out: &mut [f64]) {
    let n = line.len();
    let (left, right) = (k / 2, k - 1 - k / 2);
    let better = |a: f64, b: f64| if max { a >= b } else { a <= b };
    let mut q: VecDeque<usize> = VecDeque::new();
    let mut next = 0usize;
    for (i, o) in out.iter_mut().enumerate().take(n) {
        let hi = (i + right).min(n - 1);
        while next <= hi {
            while q.back().is_some_and(|&b| better(line[next], line[b])) {
                q.pop_back();
            }
            q.push_back(next);
            next += 1;
        }
        let lo = i.saturating_sub(left);
        while q.front().is_some_and(|&f| f < lo) {
            q.pop_front();
        }
        *o = line[*q.front().expect("a window always holds the cell itself")];
    }
}

/// The relief of every cell of the grid: the maximum minus the minimum of the heights in the `k` x `k` square round it (window `[i - k / 2, i + (k - 1) / 2]` on both axes, clipped at the grid's edge).
pub fn relief_grid(z: &[f64], w: usize, h: usize, k: usize) -> Vec<f64> {
    assert!(z.len() == w * h && k >= 1);
    let (mut hi, mut lo) = (vec![0.0f64; w * h], vec![0.0f64; w * h]);
    let (mut row_hi, mut row_lo) = (vec![0.0f64; w], vec![0.0f64; w]);
    for y in 0..h {
        sliding(&z[y * w..(y + 1) * w], k, true, &mut row_hi);
        sliding(&z[y * w..(y + 1) * w], k, false, &mut row_lo);
        hi[y * w..(y + 1) * w].copy_from_slice(&row_hi);
        lo[y * w..(y + 1) * w].copy_from_slice(&row_lo);
    }
    let (mut col, mut col_o) = (vec![0.0f64; h], vec![0.0f64; h]);
    let mut out = vec![0.0f64; w * h];
    for x in 0..w {
        for y in 0..h {
            col[y] = hi[y * w + x];
        }
        sliding(&col, k, true, &mut col_o);
        for y in 0..h {
            hi[y * w + x] = col_o[y];
        }
        for y in 0..h {
            col[y] = lo[y * w + x];
        }
        sliding(&col, k, false, &mut col_o);
        for y in 0..h {
            out[y * w + x] = hi[y * w + x] - col_o[y];
        }
    }
    out
}

/// The percentile `q` (0 to 100) of sorted `v` by linear interpolation between the neighbouring ranks (as numpy's default).
pub fn percentile(sorted: &[f64], q: f64) -> f64 {
    assert!(!sorted.is_empty());
    let pos = q / 100.0 * (sorted.len() - 1) as f64;
    let (lo, hi) = (pos.floor() as usize, pos.ceil() as usize);
    sorted[lo] + (sorted[hi] - sorted[lo]) * (pos - lo as f64)
}

/// The relief p50 and p95 over the land (a height above 0) of `b`, sampling every `stride`-th land cell in row-major order (the gate's sampling: 7). NaN percentiles when the box has no land
/// or a height is not finite.
pub fn relief_percentiles(z: &[f64], w: usize, h: usize, b: ReadBox, k: usize, stride: usize) -> Relief {
    assert!(b.x0 <= b.x1 && b.x1 <= w && b.y0 <= b.y1 && b.y1 <= h && stride >= 1, "a box inside the grid");
    if z.iter().any(|v| !v.is_finite()) {
        return Relief { k, p50: f64::NAN, p95: f64::NAN, samples: 0 };
    }
    let rel = relief_grid(z, w, h, k);
    let mut v: Vec<f64> =
        (b.y0..b.y1).flat_map(|y| (b.x0..b.x1).map(move |x| y * w + x)).filter(|&c| z[c] > 0.0).step_by(stride).map(|c| rel[c]).collect();
    if v.is_empty() {
        return Relief { k, p50: f64::NAN, p95: f64::NAN, samples: 0 };
    }
    v.sort_by(f64::total_cmp);
    Relief { k, p50: percentile(&v, 50.0), p95: percentile(&v, 95.0), samples: v.len() }
}

/// In-place radix-2 FFT of `re`, `im` (length a power of two); the twiddles come from `libm`.
fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        for s in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let ang = -2.0 * std::f64::consts::PI * k as f64 / len as f64;
                let (cr, ci) = (libm::cos(ang), libm::sin(ang));
                let (ur, ui) = (re[s + k], im[s + k]);
                let (xr, xi) = (re[s + k + len / 2], im[s + k + len / 2]);
                let (vr, vi) = (xr * cr - xi * ci, xr * ci + xi * cr);
                re[s + k] = ur + vr;
                im[s + k] = ui + vi;
                re[s + k + len / 2] = ur - vr;
                im[s + k + len / 2] = ui - vi;
            }
        }
        len <<= 1;
    }
}

/// The power spectrum (`re^2 + im^2`, row-major, fftshift not applied) of an `n` x `n` crop (`n` a power of two) with its mean removed under a 2D Hann window (the product of two 1D ones: mean square (3/8)^2 = 9/64).
fn power_spectrum(z: &[f64], n: usize) -> Vec<f64> {
    let m = z.iter().sum::<f64>() / z.len() as f64;
    let hann = |i: usize| 0.5 - 0.5 * libm::cos(2.0 * std::f64::consts::PI * (i as f64 + 0.5) / n as f64);
    let mut re: Vec<f64> = (0..n * n).map(|c| (z[c] - m) * hann(c % n) * hann(c / n)).collect();
    let mut im = vec![0.0; n * n];
    for r in 0..n {
        fft(&mut re[r * n..(r + 1) * n], &mut im[r * n..(r + 1) * n]);
    }
    let (mut cr, mut ci) = (vec![0.0; n], vec![0.0; n]);
    for c in 0..n {
        for r in 0..n {
            cr[r] = re[r * n + c];
            ci[r] = im[r * n + c];
        }
        fft(&mut cr, &mut ci);
        for r in 0..n {
            re[r * n + c] = cr[r];
            im[r * n + c] = ci[r];
        }
    }
    (0..n * n).map(|c| re[c] * re[c] + im[c] * im[c]).collect()
}

/// The wave vector `(kx, ky)` of the bin of row `r`, column `c` of an `n` x `n` spectrum (cycles over the crop; negative past the Nyquist bin).
fn wave_vector(r: usize, c: usize, n: usize) -> (f64, f64) {
    let kx = if c <= n / 2 { c as f64 } else { c as f64 - n as f64 };
    let ky = if r <= n / 2 { r as f64 } else { r as f64 - n as f64 };
    (kx, ky)
}

/// The RMS (m) of the part of an `n` x `n` crop (`n` a power of two) whose wavelength lies in `[lo, hi)` cells: the crop's mean removed, a 2D Hann window (the product of two 1D ones: mean square (3/8)^2 = 9/64), the 2D power spectrum, the band's share
/// of the windowed power by Parseval. Wavelength of a wave vector `(kx, ky)` is `n / |k|` cells; the zero vector is outside every band. NaN when a height is not finite.
pub fn band_rms(z: &[f64], n: usize, lo: f64, hi: f64) -> f64 {
    assert!(z.len() == n * n && n.is_power_of_two() && n >= 4 && lo < hi);
    if z.iter().any(|v| !v.is_finite()) {
        return f64::NAN;
    }
    let p = power_spectrum(z, n);
    let mut band = 0.0;
    for r in 0..n {
        for c in 0..n {
            let (kx, ky) = wave_vector(r, c, n);
            let k = libm::sqrt(kx * kx + ky * ky);
            if k == 0.0 {
                continue;
            }
            let lam = n as f64 / k;
            if lam >= lo && lam < hi {
                band += p[r * n + c];
            }
        }
    }
    let nf = n as f64;
    libm::sqrt(band / (nf * nf * nf * nf * (0.375 * 0.375)))
}

/// The share of the band's windowed power (wavelengths in `[lo, hi)` cells) whose ribs run within `tol` degrees of each of `centres` (degrees in the crop's grid frame: 0 is along +x, 90 along +y, y down).
/// A rib runs across its wave vector: direction `(-ky, kx)`, angle `atan2(kx, -ky)` mod 180. An isotropic field puts `2 tol / 180` in each window. A band holding less than 1e-9 m RMS (no energy, or the round-off of a constant's mean) reads 0 in every window; NaN when a height is not finite.
pub fn direction_shares(z: &[f64], n: usize, lo: f64, hi: f64, centres: &[f64], tol: f64) -> Vec<f64> {
    assert!(z.len() == n * n && n.is_power_of_two() && n >= 4 && lo < hi && tol > 0.0 && tol < 90.0);
    if z.iter().any(|v| !v.is_finite()) {
        return vec![f64::NAN; centres.len()];
    }
    let p = power_spectrum(z, n);
    let (mut total, mut within) = (0.0f64, vec![0.0f64; centres.len()]);
    for r in 0..n {
        for c in 0..n {
            let (kx, ky) = wave_vector(r, c, n);
            let k = libm::sqrt(kx * kx + ky * ky);
            if k == 0.0 {
                continue;
            }
            let lam = n as f64 / k;
            if lam < lo || lam >= hi {
                continue;
            }
            let theta = (libm::atan2(kx, -ky).to_degrees()).rem_euclid(180.0);
            total += p[r * n + c];
            for (w, &c0) in within.iter_mut().zip(centres) {
                let d = (theta - c0).rem_euclid(180.0);
                if d.min(180.0 - d) <= tol {
                    *w += p[r * n + c];
                }
            }
        }
    }
    // a band holding less than 1e-9 m RMS (round-off of a constant's mean, not a signal) has no direction
    let nf = n as f64;
    if total <= 1.0e-18 * nf * nf * nf * nf * (0.375 * 0.375) {
        return vec![0.0; centres.len()];
    }
    within.iter().map(|w| w / total).collect()
}

/// The dominant grid axis' share of the band (TEST-182): the larger of the shares within 20 degrees of the two grid axes (ribs along x, ribs along y); 0.222 for an isotropic field, 1 for a comb along an axis.
pub fn axis_share(z: &[f64], n: usize, lo: f64, hi: f64) -> f64 {
    let s = direction_shares(z, n, lo, hi, &[0.0, 90.0], 20.0);
    s[0].max(s[1])
}

/// The lattice directions' share of the band (TEST-182): the largest of the shares within 20 degrees of the grid's axes (0, 90) and diagonals (45, 135): ribs along any direction of the lattice a grid
/// stage can print. 0.222 for an isotropic field (the expectation: the maximum of four windows reads a little more), 1 for a comb along an axis or a diagonal.
pub fn lattice_share(z: &[f64], n: usize, lo: f64, hi: f64) -> f64 {
    direction_shares(z, n, lo, hi, &[0.0, 45.0, 90.0, 135.0], 20.0).into_iter().fold(0.0, f64::max)
}

/// The `n` x `n` crop of the grid centred on `(cx, cy)` (the cell `(cx - n / 2, cy - n / 2)` is its corner), or `None` when it leaves the grid.
pub fn crop_centred(z: &[f64], w: usize, h: usize, cx: usize, cy: usize, n: usize) -> Option<Vec<f64>> {
    if cx < n / 2 || cy < n / 2 || cx.saturating_add(n - n / 2) > w || cy.saturating_add(n - n / 2) > h {
        return None;
    }
    let (x0, y0) = (cx - n / 2, cy - n / 2);
    Some((0..n * n).map(|c| z[(y0 + c / n) * w + x0 + c % n]).collect())
}
