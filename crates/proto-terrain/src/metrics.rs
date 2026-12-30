//! Quantitative terrain and hydrology measures (spec 1.5: A1, A2, A3, R1, W1, W2, C1).
//! Identical definitions run on control and candidate surfaces, bit-deterministic (libm, fixed order).

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use planet_cache::metric_calibration::{lattice_excess_at, lattice_excess_concave_at, lattice_excess_convex_at};
use planet_cache::window_reads::{axis_share, band_rms, lattice_share, percentile, relief_percentiles, square_cells, ReadBox};

use crate::params::Params;

/// Stage-level metrics (computed on any 102 m surface).
#[derive(Clone, Debug)]
pub struct StageMetrics {
    pub stage_id: String,
    pub land_frac: f64,
    // A1: base error against finely evaluated reference, plus multi-period lattice spectral peaks & X8
    pub rmse_vs_ref_m: f64,
    pub max_err_vs_ref_m: f64,
    pub p6_peak: f64,   // 611 m base lattice (period 6.0 L-cells) spectral peak-to-background ratio
    pub p8_peak: f64,   // 814 m K5 lattice (period 8.0 L-cells) spectral peak-to-background ratio
    pub x6_all: f64,    // period-6 lattice excess (611 m base lattice)
    pub x8_all: f64,    // period-8 lattice excess (all)
    pub x8_cx: f64,     // period-8 lattice excess (convex)
    pub x8_cv: f64,     // period-8 lattice excess (concave)
    pub lock6: f64,     // v3 A1 phase-lock at period 6 (611 m)
    pub lock8: f64,     // v3 A1 phase-lock at period 8 (814 m)
    pub lock2: f64,     // v3 A1 phase-lock at period 2 (204 m)
    pub lock_ctrl: f64, // v3 A1 control = max(lock5, lock7); pass mark: lock <= 1.5 * lock_ctrl
    pub lock6_cap: f64, // A1 period 6 with steepest 5% of |d2| capped at p95
    pub lock8_cap: f64, // A1 period 8 with steepest 5% of |d2| capped at p95
    pub lock2_cap: f64, // A1 period 2 with steepest 5% of |d2| capped at p95
    pub lock_ctrl_cap: f64, // max(lock5_cap, lock7_cap)
    pub lock6_axis: char,
    pub lock6_qmax: [u8; 4], // argmax phase per quarter [NW, NE, SW, SE] along dominant axis
    pub lock8_axis: char,
    pub lock8_qmax: [u8; 4],
    pub lock2_axis: char,
    pub lock2_qmax: [u8; 4],
    pub fft102_lat: f64, // 2.5..6.5 L-cell lattice share (isotropic = 0.222)
    pub fft102_axis: f64,
    pub rms102_m: f64,
    // A1b: longest single straight wall along axes vs 45-deg turned control (km; mark: none over 5 km)
    pub a1b_axial_km: f64,
    pub a1b_rot45_km: f64,
    // A2: longest straight river (>= 200 km^2, within 250 m of chord), km (all, and outside >5m unfilled hollows)
    pub longest_straight_km: f64,
    pub longest_straight_nonhollow_km: f64,
    // A3: direction bias (within +/-10 deg of 0/45/90/135 minus isotropic 4/9)
    pub dir_bias_valley_grad: f64, // terrain gradient on valley cells (A >= 1 km^2, slope >= 0.003)
    pub dir_bias_all_grad: f64,    // terrain gradient on all sloped land cells (slope >= 0.005)
    pub dir_bias_chord: f64,       // 8-cell chord tangent on valleys (A >= 5 km^2)
    // R1: relief at 2 km and 10 km (p50 and p95, m)
    pub relief_2km_p50_m: f64,
    pub relief_2km_p95_m: f64,
    pub relief_10km_p50_m: f64,
    pub relief_10km_p95_m: f64,
    // W1: uphill river length % (> 5 m above running upstream min on >= 200 km^2 rivers)
    pub uphill_river_pct: f64,
    pub river_length_km: f64,
    // W2: blocked land % (> 5 m below lowest priority-flood exit)
    pub blocked_land_pct: f64,
    pub mean_fill_m: f64,
}

/// Hydrology extraction result reused for both metrics and optional river overlay rendering.
#[derive(Clone, Debug)]
pub struct HydroSummary {
    pub area_m2: Vec<f64>,
    #[allow(dead_code)]
    pub filled: Vec<f64>,
    #[allow(dead_code)]
    pub receiver: Vec<i32>,
    pub river_mask: Vec<u8>,
    pub uphill_mask: Vec<u8>,
}

const DX8: [isize; 8] = [1, 1, 0, -1, -1, -1, 0, 1];
const DY8: [isize; 8] = [0, 1, 1, 1, 0, -1, -1, -1];
const DIST8: [f64; 8] = [1.0, std::f64::consts::SQRT_2, 1.0, std::f64::consts::SQRT_2, 1.0, std::f64::consts::SQRT_2, 1.0, std::f64::consts::SQRT_2];

#[derive(Clone, Copy)]
struct HeapItem {
    z: f64,
    idx: u32,
}

impl PartialEq for HeapItem {
    fn eq(&self, other: &Self) -> bool {
        self.z.to_bits() == other.z.to_bits() && self.idx == other.idx
    }
}
impl Eq for HeapItem {}
impl PartialOrd for HeapItem {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for HeapItem {
    fn cmp(&self, other: &Self) -> Ordering {
        // Min-heap by elevation, tie-broken deterministically by cell index.
        other.z.total_cmp(&self.z).then_with(|| other.idx.cmp(&self.idx))
    }
}

/// Marks cells that are part of the ocean (z <= 0 connected 8-way to the box border),
/// so isolated inland depressions or river beds dipping <= 0 m are not misclassified as ocean outlets.
fn connected_ocean(z: &[f64], w: usize, h: usize) -> Vec<bool> {
    let n = w * h;
    let mut ocean = vec![false; n];
    let mut queue = std::collections::VecDeque::new();
    for y in 0..h {
        for x in 0..w {
            if (x == 0 || y == 0 || x + 1 == w || y + 1 == h) && z[y * w + x] <= 0.0 {
                let i = y * w + x;
                ocean[i] = true;
                queue.push_back(i);
            }
        }
    }
    while let Some(i) = queue.pop_front() {
        let x = (i % w) as isize;
        let y = (i / w) as isize;
        for d in 0..8 {
            let nx = x + DX8[d];
            let ny = y + DY8[d];
            if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                continue;
            }
            let ni = ny as usize * w + nx as usize;
            if !ocean[ni] && z[ni] <= 0.0 {
                ocean[ni] = true;
                queue.push_back(ni);
            }
        }
    }
    ocean
}

/// Priority-flood (Barnes 2014) with small epsilon gradient + D8 routing & drainage area on a `w x h` grid.
/// When `lake_mask` is provided (`1=Open, 2=Closed, 3=Dry`), closed lakes and dry basins act as real sinks/exits
/// and all kept lakes/dry basins are excluded from `blocked_land_pct` (Check C).
pub fn analyze_hydro(
    z: &[f64],
    w: usize,
    h: usize,
    cell_m: f64,
    params: &Params,
    lake_mask: Option<&[u8]>,
) -> (HydroSummary, f64, f64, f64, f64, f64, f64, f64) {
    let n = w * h;
    let eps = 1.0e-4; // 0.1 mm step over flats so flow strictly descends
    let ocean = connected_ocean(z, w, h);
    let mut filled = vec![0.0f64; n];
    let mut closed = vec![false; n];
    let mut heap = BinaryHeap::with_capacity(w * 2 + h * 2);

    // Seed outlets: box border, border-connected ocean, and kept Closed/Dry endorheic sinks (mask 2 or 3)
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let on_edge = x == 0 || y == 0 || x + 1 == w || y + 1 == h;
            let is_sink_lake = lake_mask.is_some_and(|lm| lm[i] == 2 || lm[i] == 3);
            if on_edge || ocean[i] || is_sink_lake {
                filled[i] = z[i];
                closed[i] = true;
                heap.push(HeapItem { z: z[i], idx: i as u32 });
            }
        }
    }

    // Also record order of popping (exact ascending filled order!)
    let mut order = Vec::with_capacity(n);
    while let Some(HeapItem { z: cz, idx }) = heap.pop() {
        let i = idx as usize;
        order.push(idx);
        let x = (i % w) as isize;
        let y = (i / w) as isize;
        for d in 0..8 {
            let nx = x + DX8[d];
            let ny = y + DY8[d];
            if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                continue;
            }
            let ni = ny as usize * w + nx as usize;
            if closed[ni] {
                continue;
            }
            closed[ni] = true;
            let nz = z[ni].max(cz + eps * DIST8[d]);
            filled[ni] = nz;
            heap.push(HeapItem { z: nz, idx: ni as u32 });
        }
    }

    // W2: blocked land (> blocked_tol_m below lowest exit), excluding kept lakes & dry basins
    let mut land_n = 0usize;
    let mut blocked_n = 0usize;
    let mut fill_sum = 0.0f64;
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let i = y * w + x;
            let is_lake = lake_mask.is_some_and(|lm| lm[i] != 0);
            if !ocean[i] && !is_lake {
                land_n += 1;
                let depth = (filled[i] - z[i]).max(0.0);
                fill_sum += depth;
                if depth > params.blocked_tol_m {
                    blocked_n += 1;
                }
            }
        }
    }
    let blocked_pct = if land_n > 0 { 100.0 * blocked_n as f64 / land_n as f64 } else { 0.0 };
    let mean_fill_m = if land_n > 0 { fill_sum / land_n as f64 } else { 0.0 };

    // D8 steepest descent on `filled`
    let mut receiver = vec![-1i32; n];
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let i = y * w + x;
            let is_sink_lake = lake_mask.is_some_and(|lm| lm[i] == 2 || lm[i] == 3);
            if ocean[i] || is_sink_lake {
                continue;
            }
            let fi = filled[i];
            let mut best_slope = 0.0f64;
            let mut best_n = -1i32;
            for d in 0..8 {
                let ni = (y as isize + DY8[d]) as usize * w + (x as isize + DX8[d]) as usize;
                let df = fi - filled[ni];
                if df > 0.0 {
                    let s = df / DIST8[d];
                    if s > best_slope {
                        best_slope = s;
                        best_n = ni as i32;
                    }
                }
            }
            receiver[i] = best_n;
        }
    }

    // Accumulate area in descending `filled` order (reverse of `order`)
    let cell_area = cell_m * cell_m;
    let mut area_m2 = vec![0.0f64; n];
    for i in 0..n {
        if !ocean[i] {
            area_m2[i] = cell_area;
        }
    }
    for &idx in order.iter().rev() {
        let i = idx as usize;
        let r = receiver[i];
        if r >= 0 {
            area_m2[r as usize] += area_m2[i];
        }
    }

    // River mask (>= metric_river_min_m2) and W1 (uphill river length %)
    // Topological pass in descending filled order tracking minimum upstream terrain z along river paths
    let mut river_mask = vec![0u8; n];
    let mut uphill_mask = vec![0u8; n];
    let mut min_up = vec![f64::INFINITY; n];
    for i in 0..n {
        if !ocean[i] && area_m2[i] >= params.metric_river_min_m2 {
            river_mask[i] = 1;
            min_up[i] = z[i];
        }
    }
    let mut total_riv_len_m = 0.0f64;
    let mut uphill_riv_len_m = 0.0f64;
    for &idx in order.iter().rev() {
        let i = idx as usize;
        if river_mask[i] == 0 {
            continue;
        }
        let r = receiver[i];
        if r < 0 {
            continue;
        }
        let ru = r as usize;
        let dx = ((ru % w) as isize - (i % w) as isize).abs();
        let dy = ((ru / w) as isize - (i / w) as isize).abs();
        let step_m = if dx + dy == 2 { cell_m * std::f64::consts::SQRT_2 } else { cell_m };
        total_riv_len_m += step_m;
        if z[ru] > min_up[i] + params.uphill_tol_m {
            uphill_riv_len_m += step_m;
            uphill_mask[ru] = 1;
        }
        if river_mask[ru] != 0 {
            let propagated = min_up[i].min(z[ru]);
            if propagated < min_up[ru] {
                min_up[ru] = propagated;
            }
        }
    }
    let uphill_pct = if total_riv_len_m > 0.0 {
        100.0 * uphill_riv_len_m / total_riv_len_m
    } else {
        0.0
    };

    // A2: longest straight river (>= metric_river_min_m2, within straight_tol_m of chord)
    // Decompose river tree into continuous main-stem chains (each cell connects to its largest-area river donor)
    let mut main_donor = vec![-1i32; n];
    let mut main_donor_area = vec![0.0f64; n];
    for i in 0..n {
        if river_mask[i] == 0 {
            continue;
        }
        let r = receiver[i];
        if r >= 0 && river_mask[r as usize] != 0 && area_m2[i] > main_donor_area[r as usize] {
            main_donor_area[r as usize] = area_m2[i];
            main_donor[r as usize] = i as i32;
        }
    }
    let mut is_chain_end = vec![false; n];
    for i in 0..n {
        if river_mask[i] == 0 {
            continue;
        }
        let r = receiver[i];
        if r < 0 || river_mask[r as usize] == 0 || main_donor[r as usize] != i as i32 {
            is_chain_end[i] = true;
        }
    }
    let mut longest_straight_m = 0.0f64;
    let mut longest_straight_nh_m = 0.0f64;
    let mut pts: Vec<(f64, f64)> = Vec::new();
    let mut pts_nh: Vec<(f64, f64)> = Vec::new();
    for end in 0..n {
        if !is_chain_end[end] {
            continue;
        }
        pts.clear();
        pts_nh.clear();
        let mut cur = end as i32;
        while cur >= 0 {
            let cu = cur as usize;
            let p = ((cu % w) as f64 * cell_m, (cu / w) as f64 * cell_m);
            pts.push(p);
            if filled[cu] - z[cu] <= params.blocked_tol_m {
                pts_nh.push(p);
            } else if pts_nh.len() >= 2 {
                pts_nh.reverse();
                let b = longest_straight_subchain(&pts_nh, params.straight_tol_m);
                if b > longest_straight_nh_m {
                    longest_straight_nh_m = b;
                }
                pts_nh.clear();
            } else {
                pts_nh.clear();
            }
            cur = main_donor[cu];
        }
        if pts_nh.len() >= 2 {
            pts_nh.reverse();
            let b = longest_straight_subchain(&pts_nh, params.straight_tol_m);
            if b > longest_straight_nh_m {
                longest_straight_nh_m = b;
            }
        }
        if pts.len() < 2 {
            continue;
        }
        pts.reverse();
        let best = longest_straight_subchain(&pts, params.straight_tol_m);
        if best > longest_straight_m {
            longest_straight_m = best;
        }
    }

    // A3 chord tangent bias over 8-cell steps along valleys (A >= 5 km^2)
    let dir_bias_chord = valley_chord_bias(w, h, &area_m2, &receiver, 5.0e6, 8);

    (
        HydroSummary { area_m2, filled, receiver, river_mask, uphill_mask },
        blocked_pct,
        mean_fill_m,
        uphill_pct,
        total_riv_len_m / 1000.0,
        longest_straight_m / 1000.0,
        longest_straight_nh_m / 1000.0,
        dir_bias_chord,
    )
}

/// Longest straight sub-chain (chord length in m) such that all intermediate vertices lie within `tol_m` of segment `(p_i, p_j)`.
fn longest_straight_subchain(pts: &[(f64, f64)], tol_m: f64) -> f64 {
    let m = pts.len();
    let mut best = 0.0f64;
    let mut i = 0usize;
    while i + 1 < m {
        let mut j = i + 1;
        while j < m {
            let (x0, y0) = pts[i];
            let (x1, y1) = pts[j];
            let dx = x1 - x0;
            let dy = y1 - y0;
            let len = libm::hypot(dx, dy);
            let mut ok = true;
            if len > 1.0e-6 {
                let inv = 1.0 / len;
                for &(xk, yk) in &pts[i + 1..j] {
                    let cross = libm::fabs((xk - x0) * dy - (yk - y0) * dx) * inv;
                    if cross > tol_m {
                        ok = false;
                        break;
                    }
                }
            }
            if ok {
                if len > best {
                    best = len;
                }
                j += 1;
            } else {
                break;
            }
        }
        i += 1;
    }
    best
}

/// Direction bias (within +/-10 deg of 0/45/90/135 minus isotropic 4/9) of `k`-step chords along valleys (`area >= min_area`).
fn valley_chord_bias(w: usize, h: usize, area_m2: &[f64], receiver: &[i32], min_area: f64, steps: usize) -> f64 {
    let mut hits = 0usize;
    let mut total = 0usize;
    for y in 0..h {
        for x in 0..w {
            let start = y * w + x;
            if area_m2[start] < min_area {
                continue;
            }
            let mut cur = start as i32;
            for _ in 0..steps {
                cur = receiver[cur as usize];
                if cur < 0 {
                    break;
                }
            }
            if cur < 0 {
                continue;
            }
            let cu = cur as usize;
            let dx = (cu % w) as f64 - x as f64;
            let dy = (cu / w) as f64 - y as f64;
            if dx == 0.0 && dy == 0.0 {
                continue;
            }
            total += 1;
            if within_10deg_lattice(dx, dy) {
                hits += 1;
            }
        }
    }
    if total == 0 {
        return 0.0;
    }
    hits as f64 / total as f64 - (4.0 / 9.0)
}

#[inline]
fn within_10deg_lattice(dx: f64, dy: f64) -> bool {
    let deg = libm::atan2(dy, dx).to_degrees().rem_euclid(180.0);
    let m45 = deg.rem_euclid(45.0);
    m45 <= 10.0 || m45 >= 35.0
}

/// Gradient direction bias (within +/-10 deg of 0/45/90/135 minus isotropic 4/9).
fn gradient_dir_bias(z: &[f64], w: usize, h: usize, cell_m: f64, area_m2: Option<&[f64]>, min_area: f64, min_slope: f64) -> f64 {
    let mut hits = 0usize;
    let mut total = 0usize;
    let inv2 = 1.0 / (2.0 * cell_m);
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = y * w + x;
            if z[i] <= 0.0 {
                continue;
            }
            if let Some(a) = area_m2 {
                if a[i] < min_area {
                    continue;
                }
            }
            let gx = (z[i + 1] - z[i - 1]) * inv2;
            let gy = (z[i + w] - z[i - w]) * inv2;
            let slope = libm::hypot(gx, gy);
            if slope < min_slope {
                continue;
            }
            total += 1;
            if within_10deg_lattice(gx, gy) {
                hits += 1;
            }
        }
    }
    if total == 0 {
        return 0.0;
    }
    hits as f64 / total as f64 - (4.0 / 9.0)
}

/// Deterministic 1D radix-2 FFT using `libm` twiddles.
fn fft1d(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0usize;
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

/// 2D Hann-windowed power spectrum of an `n x n` crop (power of two).
fn power_spectrum_2d(crop: &[f64], n: usize) -> Vec<f64> {
    let mean = crop.iter().sum::<f64>() / crop.len() as f64;
    let hann = |i: usize| 0.5 - 0.5 * libm::cos(2.0 * std::f64::consts::PI * (i as f64 + 0.5) / n as f64);
    let mut re: Vec<f64> = (0..n * n).map(|c| (crop[c] - mean) * hann(c % n) * hann(c / n)).collect();
    let mut im = vec![0.0; n * n];
    for r in 0..n {
        fft1d(&mut re[r * n..(r + 1) * n], &mut im[r * n..(r + 1) * n]);
    }
    let (mut cr, mut ci) = (vec![0.0; n], vec![0.0; n]);
    for c in 0..n {
        for r in 0..n {
            cr[r] = re[r * n + c];
            ci[r] = im[r * n + c];
        }
        fft1d(&mut cr, &mut ci);
        for r in 0..n {
            re[r * n + c] = cr[r];
            im[r * n + c] = ci[r];
        }
    }
    (0..n * n).map(|c| re[c] * re[c] + im[c] * im[c]).collect()
}

/// Spectral peak-to-background ratio at exact lattice period `period_cells` (axial + diagonal fundamentals)
/// over an `n x n` power spectrum. Isotropic fields score ~1..3; lattice aliasing spikes 10..1000+.
fn lattice_period_peak_ratio(psd: &[f64], n: usize, period_cells: f64) -> f64 {
    let k0 = n as f64 / period_cells;
    let k_lo = k0 * 0.85;
    let k_hi = k0 * 1.15;
    let mut peak = 0.0f64;
    let mut bg = Vec::new();
    for r in 0..n {
        let ky = if r <= n / 2 { r as f64 } else { r as f64 - n as f64 };
        for c in 0..n {
            let kx = if c <= n / 2 { c as f64 } else { c as f64 - n as f64 };
            let kmag = libm::hypot(kx, ky);
            let p = psd[r * n + c];
            let near_axial = (libm::fabs(libm::fabs(kx) - k0) <= 1.5 && libm::fabs(ky) <= 1.5)
                || (libm::fabs(libm::fabs(ky) - k0) <= 1.5 && libm::fabs(kx) <= 1.5);
            let near_diag = libm::fabs(libm::fabs(kx) - k0) <= 1.5 && libm::fabs(libm::fabs(ky) - k0) <= 1.5;
            if near_axial || near_diag {
                if p > peak {
                    peak = p;
                }
            } else if kmag >= k_lo && kmag <= k_hi {
                bg.push(p);
            }
        }
    }
    if bg.is_empty() {
        return 0.0;
    }
    bg.sort_by(f64::total_cmp);
    let med = percentile(&bg, 50.0);
    if med <= 1.0e-30 {
        0.0
    } else {
        peak / med
    }
}

struct PhaseLockDetail {
    plain: f64,
    capped: f64,
    axis: char,
    quarter_max: [u8; 4],
}

/// Computes `d2x` and `d2y` 95th-percentile caps across all masked interior cells.
fn phase_lock_p95_caps(z: &[f64], w: usize, h: usize, mask: &[bool]) -> (f64, f64) {
    let mut vx = Vec::with_capacity(w * h);
    let mut vy = Vec::with_capacity(w * h);
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = y * w + x;
            if !mask[i] {
                continue;
            }
            vx.push(libm::fabs(z[i - 1] - 2.0 * z[i] + z[i + 1]));
            vy.push(libm::fabs(z[i - w] - 2.0 * z[i] + z[i + w]));
        }
    }
    if vx.is_empty() {
        return (f64::INFINITY, f64::INFINITY);
    }
    vx.sort_by(f64::total_cmp);
    vy.sort_by(f64::total_cmp);
    (percentile(&vx, 95.0), percentile(&vy, 95.0))
}

/// Spec v16 A1 lattice lock: plain, steepest-5%-capped (`d2.min(p95)`), dominant axis,
/// and argmax phase per quarter `[NW, NE, SW, SE]` along that dominant axis.
fn phase_lock_detail(z: &[f64], w: usize, h: usize, mask: &[bool], period: usize, cap_x: f64, cap_y: f64) -> PhaseLockDetail {
    let mut sx = vec![0.0f64; period];
    let mut sxc = vec![0.0f64; period];
    let mut cx = vec![0usize; period];
    let mut sy = vec![0.0f64; period];
    let mut syc = vec![0.0f64; period];
    let mut cy = vec![0usize; period];

    let mut qsx = vec![vec![0.0f64; period]; 4];
    let mut qcx = vec![vec![0usize; period]; 4];
    let mut qsy = vec![vec![0.0f64; period]; 4];
    let mut qcy = vec![vec![0usize; period]; 4];

    let half_w = w / 2;
    let half_h = h / 2;
    for y in 1..h - 1 {
        let py = y % period;
        let qy = if y < half_h { 0 } else { 2 };
        for x in 1..w - 1 {
            let i = y * w + x;
            if !mask[i] {
                continue;
            }
            let d2x = libm::fabs(z[i - 1] - 2.0 * z[i] + z[i + 1]);
            let d2y = libm::fabs(z[i - w] - 2.0 * z[i] + z[i + w]);
            let px = x % period;
            let q = qy + usize::from(x >= half_w);
            sx[px] += d2x;
            sxc[px] += d2x.min(cap_x);
            cx[px] += 1;
            sy[py] += d2y;
            syc[py] += d2y.min(cap_y);
            cy[py] += 1;
            qsx[q][px] += d2x;
            qcx[q][px] += 1;
            qsy[q][py] += d2y;
            qcy[q][py] += 1;
        }
    }
    let ratio = |s: &[f64], c: &[usize]| -> f64 {
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        let mut sum = 0.0;
        let mut n = 0usize;
        for (&sv, &cv) in s.iter().zip(c) {
            if cv > 0 {
                let m = sv / cv as f64;
                if m < lo {
                    lo = m;
                }
                if m > hi {
                    hi = m;
                }
                sum += m;
                n += 1;
            }
        }
        if n == 0 || sum <= 1.0e-30 {
            0.0
        } else {
            (hi - lo) / (sum / n as f64)
        }
    };
    let argmax_phase = |s: &[f64], c: &[usize]| -> u8 {
        let mut best_p = 0usize;
        let mut best_m = f64::NEG_INFINITY;
        for (p, (&sv, &cv)) in s.iter().zip(c).enumerate() {
            if cv > 0 {
                let m = sv / cv as f64;
                if m > best_m {
                    best_m = m;
                    best_p = p;
                }
            }
        }
        best_p as u8
    };
    let rx = ratio(&sx, &cx);
    let ry = ratio(&sy, &cy);
    let rxc = ratio(&sxc, &cx);
    let ryc = ratio(&syc, &cy);
    let (plain, axis, qs, qc) = if rx >= ry {
        (rx, 'X', &qsx, &qcx)
    } else {
        (ry, 'Y', &qsy, &qcy)
    };
    let quarter_max = [
        argmax_phase(&qs[0], &qc[0]),
        argmax_phase(&qs[1], &qc[1]),
        argmax_phase(&qs[2], &qc[2]),
        argmax_phase(&qs[3], &qc[3]),
    ];
    PhaseLockDetail {
        plain,
        capped: rxc.max(ryc),
        axis,
        quarter_max,
    }
}

/// Spec v15 A1b: longest continuous single straight wall along the X or Y axes (gradient normal within +/-10 deg
/// of pure Y or pure X, slope >= max(2.5 * p50_slope, 0.015), consistent facing sign), returning km.
fn longest_axial_wall_km(z: &[f64], w: usize, h: usize, cell_m: f64, slope_thresh: f64) -> f64 {
    let inv2 = 1.0 / (2.0 * cell_m);
    let tan10_inv = 5.671281819617709; // 1 / tan(10 deg): |g_perp| >= 5.67 * |g_along|
    let mut best_cells = 0usize;

    for y in 1..h.saturating_sub(1) {
        let mut run_pos = 0usize;
        let mut run_neg = 0usize;
        for x in 1..w.saturating_sub(1) {
            let i = y * w + x;
            if z[i] <= 0.0 {
                run_pos = 0;
                run_neg = 0;
                continue;
            }
            let gx = (z[i + 1] - z[i - 1]) * inv2;
            let gy = (z[i + w] - z[i - w]) * inv2;
            if gy >= slope_thresh && gy >= tan10_inv * libm::fabs(gx) {
                run_pos += 1;
                run_neg = 0;
                if run_pos > best_cells {
                    best_cells = run_pos;
                }
            } else if -gy >= slope_thresh && -gy >= tan10_inv * libm::fabs(gx) {
                run_neg += 1;
                run_pos = 0;
                if run_neg > best_cells {
                    best_cells = run_neg;
                }
            } else {
                run_pos = 0;
                run_neg = 0;
            }
        }
    }

    for x in 1..w.saturating_sub(1) {
        let mut run_pos = 0usize;
        let mut run_neg = 0usize;
        for y in 1..h.saturating_sub(1) {
            let i = y * w + x;
            if z[i] <= 0.0 {
                run_pos = 0;
                run_neg = 0;
                continue;
            }
            let gx = (z[i + 1] - z[i - 1]) * inv2;
            let gy = (z[i + w] - z[i - w]) * inv2;
            if gx >= slope_thresh && gx >= tan10_inv * libm::fabs(gy) {
                run_pos += 1;
                run_neg = 0;
                if run_pos > best_cells {
                    best_cells = run_pos;
                }
            } else if -gx >= slope_thresh && -gx >= tan10_inv * libm::fabs(gy) {
                run_neg += 1;
                run_pos = 0;
                if run_neg > best_cells {
                    best_cells = run_neg;
                }
            } else {
                run_pos = 0;
                run_neg = 0;
            }
        }
    }
    best_cells as f64 * cell_m * 1.0e-3
}

/// Evaluates Spec v15 A1b: `(axial_km, turned_45deg_km)` on the same terrain.
fn measure_a1b_walls(z: &[f64], w: usize, h: usize, cell_m: f64) -> (f64, f64) {
    let inv2 = 1.0 / (2.0 * cell_m);
    let mut slopes = Vec::with_capacity((w * h) / 16);
    for y in (2..h.saturating_sub(2)).step_by(4) {
        for x in (2..w.saturating_sub(2)).step_by(4) {
            let i = y * w + x;
            if z[i] > 0.0 {
                let gx = (z[i + 1] - z[i - 1]) * inv2;
                let gy = (z[i + w] - z[i - w]) * inv2;
                slopes.push(libm::hypot(gx, gy));
            }
        }
    }
    if slopes.is_empty() {
        return (0.0, 0.0);
    }
    slopes.sort_by(f64::total_cmp);
    let p50 = percentile(&slopes, 50.0);
    let thresh = (2.5 * p50).max(0.015);
    let axial = longest_axial_wall_km(z, w, h, cell_m, thresh);

    let side = ((w.min(h) as f64) * std::f64::consts::FRAC_1_SQRT_2).floor() as usize;
    let cx = 0.5 * (w - 1) as f64;
    let cy = 0.5 * (h - 1) as f64;
    let half = 0.5 * (side - 1) as f64;
    let c = std::f64::consts::FRAC_1_SQRT_2;
    let mut rot = vec![0.0f64; side * side];
    for ry in 0..side {
        let dy = ry as f64 - half;
        for rx in 0..side {
            let dx = rx as f64 - half;
            let sx = (cx + c * dx - c * dy).clamp(0.0, (w - 2) as f64);
            let sy = (cy + c * dx + c * dy).clamp(0.0, (h - 2) as f64);
            let x0 = sx.floor() as usize;
            let y0 = sy.floor() as usize;
            let tx = sx - x0 as f64;
            let ty = sy - y0 as f64;
            let a = z[y0 * w + x0] + tx * (z[y0 * w + x0 + 1] - z[y0 * w + x0]);
            let b = z[(y0 + 1) * w + x0] + tx * (z[(y0 + 1) * w + x0 + 1] - z[(y0 + 1) * w + x0]);
            rot[ry * side + rx] = a + ty * (b - a);
        }
    }
    let rot45 = longest_axial_wall_km(&rot, side, side, cell_m, thresh);
    (axial, rot45)
}

/// Computes all Step-1..4 metrics for a single stage surface `z_f32` against `ref_base_f32`.
pub fn evaluate_stage(
    stage_id: &str,
    z_f32: &[f32],
    ref_base_f32: &[f32],
    w: usize,
    h: usize,
    cell_m: f64,
    params: &Params,
    lake_mask: Option<&[u8]>,
) -> (StageMetrics, HydroSummary) {
    let n = w * h;
    let z: Vec<f64> = z_f32.iter().map(|&v| f64::from(v)).collect();

    // Land mask & A1 error vs finely evaluated reference base
    let mut mask = vec![false; n];
    let mut land_n = 0usize;
    let mut sq_sum = 0.0f64;
    let mut max_err = 0.0f64;
    for i in 0..n {
        if z[i] > 0.0 {
            mask[i] = true;
            land_n += 1;
            let d = libm::fabs(z[i] - f64::from(ref_base_f32[i]));
            sq_sum += d * d;
            if d > max_err {
                max_err = d;
            }
        }
    }
    let land_frac = land_n as f64 / n as f64;
    let rmse_vs_ref_m = if land_n > 0 { libm::sqrt(sq_sum / land_n as f64) } else { 0.0 };

    // A1: X6/X8 + spec v16 phase-lock (periods 6, 8, 2 vs controls 5, 7; plain, steepest-5%-capped, quarter argmax) + A1b + 2D FFT
    let x6_all = lattice_excess_at(&z, w, h, &mask, 6);
    let x8_all = lattice_excess_at(&z, w, h, &mask, 8);
    let x8_cx = lattice_excess_convex_at(&z, w, h, &mask, 8);
    let x8_cv = lattice_excess_concave_at(&z, w, h, &mask, 8);
    let (cap_x, cap_y) = phase_lock_p95_caps(&z, w, h, &mask);
    let d6 = phase_lock_detail(&z, w, h, &mask, 6, cap_x, cap_y);
    let d8 = phase_lock_detail(&z, w, h, &mask, 8, cap_x, cap_y);
    let d2 = phase_lock_detail(&z, w, h, &mask, 2, cap_x, cap_y);
    let d5 = phase_lock_detail(&z, w, h, &mask, 5, cap_x, cap_y);
    let d7 = phase_lock_detail(&z, w, h, &mask, 7, cap_x, cap_y);
    let lock6 = d6.plain;
    let lock8 = d8.plain;
    let lock2 = d2.plain;
    let lock_ctrl = d5.plain.max(d7.plain);
    let lock6_cap = d6.capped;
    let lock8_cap = d8.capped;
    let lock2_cap = d2.capped;
    let lock_ctrl_cap = d5.capped.max(d7.capped);
    let (a1b_axial_km, a1b_rot45_km) = measure_a1b_walls(&z, w, h, cell_m);

    let mut p6s = Vec::new();
    let mut p8s = Vec::new();
    let mut lat102s = Vec::new();
    let mut ax102s = Vec::new();
    let mut rms102s = Vec::new();
    let crop_n = 256usize;
    let mut cy = 0usize;
    while cy + crop_n <= h {
        let mut cx = 0usize;
        while cx + crop_n <= w {
            let mut crop = Vec::with_capacity(crop_n * crop_n);
            let mut land_crop = 0usize;
            for dy in 0..crop_n {
                for dx in 0..crop_n {
                    let v = z[(cy + dy) * w + (cx + dx)];
                    if v > 0.0 {
                        land_crop += 1;
                    }
                    crop.push(v);
                }
            }
            if land_crop * 10 >= crop_n * crop_n * 8 {
                let psd = power_spectrum_2d(&crop, crop_n);
                p6s.push(lattice_period_peak_ratio(&psd, crop_n, 6.0));
                p8s.push(lattice_period_peak_ratio(&psd, crop_n, 8.0));
                lat102s.push(lattice_share(&crop, crop_n, 2.5, 6.5));
                ax102s.push(axis_share(&crop, crop_n, 2.5, 6.5));
                rms102s.push(band_rms(&crop, crop_n, 2.5, 6.5));
            }
            cx += crop_n;
        }
        cy += crop_n;
    }
    let med_or_nan = |mut v: Vec<f64>| {
        if v.is_empty() {
            f64::NAN
        } else {
            v.sort_by(f64::total_cmp);
            percentile(&v, 50.0)
        }
    };
    let p6_peak = med_or_nan(p6s);
    let p8_peak = med_or_nan(p8s);
    let fft102_lat = med_or_nan(lat102s);
    let fft102_axis = med_or_nan(ax102s);
    let rms102_m = med_or_nan(rms102s);

    // R1: 2 km and 10 km relief (p50 and p95)
    let rbox = ReadBox { x0: 0, x1: w, y0: 0, y1: h };
    let r2 = relief_percentiles(&z, w, h, rbox, square_cells(2.0), 7);
    let r10 = relief_percentiles(&z, w, h, rbox, square_cells(10.0), 7);

    // Hydrology: W1, W2, A2, A3
    let (hydro, blocked_land_pct, mean_fill_m, uphill_river_pct, river_length_km, longest_straight_km, longest_straight_nonhollow_km, dir_bias_chord) =
        analyze_hydro(&z, w, h, cell_m, params, lake_mask);
    let dir_bias_valley_grad = gradient_dir_bias(&z, w, h, cell_m, Some(&hydro.area_m2), 1.0e6, 0.003);
    let dir_bias_all_grad = gradient_dir_bias(&z, w, h, cell_m, None, 0.0, 0.005);

    (
        StageMetrics {
            stage_id: stage_id.to_string(),
            land_frac,
            rmse_vs_ref_m,
            max_err_vs_ref_m: max_err,
            p6_peak,
            p8_peak,
            x6_all,
            x8_all,
            x8_cx,
            x8_cv,
            lock6,
            lock8,
            lock2,
            lock_ctrl,
            lock6_cap,
            lock8_cap,
            lock2_cap,
            lock_ctrl_cap,
            lock6_axis: d6.axis,
            lock6_qmax: d6.quarter_max,
            lock8_axis: d8.axis,
            lock8_qmax: d8.quarter_max,
            lock2_axis: d2.axis,
            lock2_qmax: d2.quarter_max,
            fft102_lat,
            fft102_axis,
            rms102_m,
            a1b_axial_km,
            a1b_rot45_km,
            longest_straight_km,
            longest_straight_nonhollow_km,
            dir_bias_valley_grad,
            dir_bias_all_grad,
            dir_bias_chord,
            relief_2km_p50_m: r2.p50,
            relief_2km_p95_m: r2.p95,
            relief_10km_p50_m: r10.p50,
            relief_10km_p95_m: r10.p95,
            uphill_river_pct,
            river_length_km,
            blocked_land_pct,
            mean_fill_m,
        },
        hydro,
    )
}

/// Reads Linux peak RSS (VmHWM) in MiB for C1 reporting.
pub fn peak_rss_mib() -> f64 {
    let Ok(text) = std::fs::read_to_string("/proc/self/status") else {
        return 0.0;
    };
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            if let Some(kb) = rest.split_whitespace().next().and_then(|s| s.parse::<f64>().ok()) {
                return kb / 1024.0;
            }
        }
    }
    0.0
}
