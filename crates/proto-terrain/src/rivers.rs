//! Spec v18 Step 6 — Smooth river network (Rules 2, 15, 28, 30, 31, 45, W9).
//!
//! Runs ONCE on the shared 204 m post-lake domain (`z204_after` + kept `lakes`):
//! 1. Routes post-lake flow down to 50 km^2 PLUS every open lake outlet (Rule 15).
//! 2. Decomposes the flow tree into edge-disjoint reaches ordered downstream-to-upstream.
//! 3. Smooths each 204 m polyline (4 passes, endpoints pinned), resamples every ~51 m,
//!    and runs Rule 30 Viterbi valley-bottom fit (`|shift| <= 460 m`, `|d(shift)| <= ds`).
//! 4. Enforces Rule 31 bank-to-bank joins, self-contact shortcuts (`< 1.3 * W`), and zero
//!    crossings (`W9 = 0`), then assigns strictly non-rising water levels with `>= 600 m`
//!    join / lake-mouth ramps (Rule 2, Rule 18, Rule 31).

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, VecDeque};

use planet_core::cube::face_to_direction;
use planet_core::{Face, TangentWarp};
use planet_generators::bake::inputs::BakeInputs;

use crate::bends::{BeltSegment, Bends814Result};
use crate::lakes::{LakeRecord, LakeState};
use crate::params::Params;
use crate::voronoi::CompactVoronoi;

/// One sample along a smooth fitted river reach (coordinates in global 102 m cells).
#[derive(Clone, Copy, Debug)]
#[allow(dead_code)]
pub struct RiverSample {
    /// Global 102 m cell-center x coordinate (`gx_204 * 2.0 - 0.5`).
    pub x102: f64,
    /// Global 102 m cell-center y coordinate (`gy_204 * 2.0 - 0.5`).
    pub y102: f64,
    /// Cumulative arc length from reach start (m).
    pub s_m: f64,
    /// Drainage area at this sample (m^2).
    pub area_m2: f64,
    /// Physical discharge at this sample (m^3/s).
    pub q_m3s: f64,
    /// Channel width `7.2 * sqrt(Q)` clamped to `[5, 2000]` m (Rule 28).
    pub width_m: f64,
    /// Bank height above water `(0.25 * depth).clamp(0.5, 3.0)` m (Spec v19; ramps from 0 at lake outlets).
    pub bank_h_m: f64,
    /// Strictly non-rising water surface elevation (m).
    pub z_water: f64,
    /// Valley floor elevation `z_water + bank_h_m` (Rule 33).
    pub z_bank: f64,
    /// True if this sample sits near a Rule 29 neck cut-off transition (excluded from tight-bend audit).
    pub near_cutoff: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ReachStart {
    Headwater,
    EdgeInflow,
    LakeOutlet { lake_idx: usize, lake_level_m: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ReachEnd {
    SeaOrEdge,
    Lake { lake_idx: usize, lake_level_m: f64 },
    Join { parent_reach: usize, parent_pt: usize },
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct RiverReach {
    pub id: u32,
    pub start: ReachStart,
    pub end: ReachEnd,
    pub is_lake_outlet: bool,
    pub has_widened_floor: bool,
    pub handed_id: Option<usize>,
    pub valley_len_m: f64,
    pub max_area_m2: f64,
    pub pts: Vec<RiverSample>,
}

/// Sinuosity (`river_len / valley_len`), straight-piece share, and bend-variety summary for one width class.
#[derive(Clone, Copy, Debug, Default)]
pub struct SinuosityClass {
    pub river_len_km: f64,
    pub valley_len_km: f64,
    pub ratio: f64,
    /// Share (%) of river length in this width class lying in straight pieces (`>= 10 W` long, within `0.35 W` of a line).
    pub straight_pct: f64,
    pub bend_count: usize,
    pub bend_height_med_w: f64,
    /// Median relative height difference between neighbouring bends `|H_{i+1}-H_i|/max(H_i,H_{i+1})` (%).
    pub bend_diff_h_pct: f64,
    /// Median relative half-wavelength difference between neighbouring bends `|L_{i+1}-L_i|/max(L_i,L_{i+1})` (%).
    pub bend_diff_l_pct: f64,
}

#[derive(Clone, Debug, Default)]
pub struct RiverNetworkReport {
    pub reaches: usize,
    pub open_lake_outlets: usize,
    pub total_len_km: f64,
    pub len_200km2_km: f64,
    pub fit_mean_shift_m: f64,
    pub fit_max_shift_m: f64,
    pub w9_crossings: usize,
    pub w9_self_contacts: usize,
    /// W9 (G6 B1.2): real count of open river ends (outside lake/sea/edge) + join continuity failures (< 80% area carried on).
    pub w9_unexplained_ends: usize,
    /// W9 (G6 B1.3): 814 m river sites (>= 300 km^2, excluding lakes & below closed/dry lakes) missing >= 60% area within 14 cells of 102 m.
    pub w9_missing_814_sites: usize,
    /// W9 (G6 B1.4): Section 4B resets (>= 250 km^2 un-fed start) that are NOT below a kept Closed/Dry lake.
    pub w9_unexplained_resets: usize,
    /// W9 (G6 A1): reaches with an unexplained area jump > 20% without a real inflow.
    pub w9_area_jumps: usize,
    /// W9 (G6 A1): reaches starting at >= 300 km^2 from nothing (not window edge, not lake outlet, no inflow).
    pub w9_orphan_starts: usize,
    pub graph_uphill_segments: usize,
    /// Share (%) of rivers > 30 m wide (cut-offs & joins excluded) with local bend radius R < 2 W (mark <= 1.0%).
    pub tight_bend_gt30_pct: f64,
    pub tight_bend_gt30_len_km: f64,
    /// Share (%) of rivers > 80 m wide (cut-offs & joins excluded) with local bend radius R < 2 W.
    pub tight_bend_gt80_pct: f64,
    pub tight_bend_gt80_len_km: f64,
    /// Longest straight reach (>= 200 km^2, within 250 m of chord) directly on the smooth/bent network (mark <= 12 km).
    pub a2_net_straight_km: f64,
    /// Global 102 m coordinates `(x0, y0, x1, y1, med_w_m)` of the longest straight reach >= 200 km^2.
    pub a2_worst_span: Option<(f64, f64, f64, f64, f64)>,
    /// River length / valley length, straight-piece share & bend variety by width class: [<12 m, 12..30 m, 30..80 m, >=80 m].
    pub sinuosity: [SinuosityClass; 4],
}

#[derive(Clone, Debug)]
pub struct RiverNetwork {
    pub reaches: Vec<RiverReach>,
    pub belt_segs: Vec<BeltSegment>,
    pub report: RiverNetworkReport,
}

#[derive(Clone, Copy)]
struct FloodNode {
    z: f64,
    gx: u32,
    gy: u32,
    idx: u32,
}
impl PartialEq for FloodNode {
    fn eq(&self, other: &Self) -> bool {
        self.idx == other.idx && self.z.to_bits() == other.z.to_bits()
    }
}
impl Eq for FloodNode {}
impl PartialOrd for FloodNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for FloodNode {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .z
            .total_cmp(&self.z)
            .then_with(|| other.gx.cmp(&self.gx))
            .then_with(|| other.gy.cmp(&self.gy))
            .then_with(|| other.idx.cmp(&self.idx))
    }
}

#[inline]
fn channel_width_m(q_m3s: f64) -> f64 {
    (7.2 * q_m3s.max(0.0).sqrt()).clamp(5.0, 2000.0)
}

#[inline]
fn channel_bank_h_m(q_m3s: f64) -> f64 {
    let depth = (0.35 * q_m3s.max(0.05).powf(0.38)).clamp(1.0, 18.0);
    (0.25 * depth).clamp(0.5, 3.0)
}

fn priority_flood_204(mesh: &CompactVoronoi, z: &[f64], outlet: &[bool], eps: f64) -> (Vec<f64>, Vec<u32>) {
    let n = mesh.len();
    let mut filled = vec![0.0f64; n];
    let mut closed = vec![false; n];
    let mut heap = BinaryHeap::with_capacity(mesh.w * 2 + mesh.h * 2);
    let mut order = Vec::with_capacity(n);

    for i in 0..n {
        if outlet[i] {
            closed[i] = true;
            filled[i] = z[i];
            heap.push(FloodNode {
                z: z[i],
                gx: (mesh.i0 + i % mesh.w) as u32,
                gy: (mesh.j0 + i / mesh.w) as u32,
                idx: i as u32,
            });
        }
    }

    while let Some(FloodNode { z: zu, idx, .. }) = heap.pop() {
        let u = idx as usize;
        order.push(idx);
        mesh.for_each_neighbor(u, |v, dist_m| {
            if !closed[v] {
                closed[v] = true;
                let zv = z[v].max(zu + eps * (dist_m / mesh.dx_m).max(0.25));
                filled[v] = zv;
                heap.push(FloodNode {
                    z: zv,
                    gx: (mesh.i0 + v % mesh.w) as u32,
                    gy: (mesh.j0 + v / mesh.w) as u32,
                    idx: v as u32,
                });
            }
        });
    }
    (filled, order)
}

fn steepest_receiver_204(mesh: &CompactVoronoi, filled: &[f64], outlet: &[bool]) -> Vec<i32> {
    let n = mesh.len();
    let mut recv = vec![-1i32; n];
    for u in 0..n {
        if outlet[u] {
            continue;
        }
        let zu = filled[u];
        let mut best_v = -1i32;
        let mut best_slope = 0.0f64;
        mesh.for_each_neighbor(u, |v, dist_m| {
            if filled[v] < zu {
                let s = (zu - filled[v]) / dist_m.max(1.0);
                if s > best_slope || (s == best_slope && (best_v < 0 || (v as i32) < best_v)) {
                    best_slope = s;
                    best_v = v as i32;
                }
            }
        });
        recv[u] = best_v;
    }
    recv
}

#[inline]
fn seg_intersect_strict(ax: f64, ay: f64, bx: f64, by: f64, cx: f64, cy: f64, dx: f64, dy: f64) -> Option<(f64, f64)> {
    let r_x = bx - ax;
    let r_y = by - ay;
    let s_x = dx - cx;
    let s_y = dy - cy;
    let denom = r_x * s_y - r_y * s_x;
    if denom.abs() < 1e-12 {
        return None;
    }
    let qp_x = cx - ax;
    let qp_y = cy - ay;
    let t = (qp_x * s_y - qp_y * s_x) / denom;
    let u = (qp_x * r_y - qp_y * r_x) / denom;
    if t > 1e-4 && t < 1.0 - 1e-4 && u > 1e-4 && u < 1.0 - 1e-4 {
        Some((t, u))
    } else {
        None
    }
}

/// Resamples a polyline of `(x102, y102, area_m2, q_m3s)` at uniform spacing `step_cells` (in 102 m cells).
fn resample_polyline(raw: &[(f64, f64, f64, f64)], step_cells: f64, cell_m: f64) -> Vec<RiverSample> {
    if raw.len() < 2 {
        return Vec::new();
    }
    let mut cum = vec![0.0f64; raw.len()];
    for i in 1..raw.len() {
        cum[i] = cum[i - 1] + libm::hypot(raw[i].0 - raw[i - 1].0, raw[i].1 - raw[i - 1].1);
    }
    let total_c = *cum.last().unwrap();
    if total_c < 1e-6 {
        return Vec::new();
    }
    let n_seg = (libm::ceil(total_c / step_cells) as usize).max(1);
    let mut out = Vec::with_capacity(n_seg + 1);
    let mut src = 0usize;
    for k in 0..=n_seg {
        let s_c = (k as f64 / n_seg as f64) * total_c;
        while src + 2 < raw.len() && cum[src + 1] < s_c {
            src += 1;
        }
        let seg_c = (cum[src + 1] - cum[src]).max(1e-12);
        let t = ((s_c - cum[src]) / seg_c).clamp(0.0, 1.0);
        let x102 = raw[src].0 + t * (raw[src + 1].0 - raw[src].0);
        let y102 = raw[src].1 + t * (raw[src + 1].1 - raw[src].1);
        let area_m2 = raw[src].2 + t * (raw[src + 1].2 - raw[src].2);
        let q_m3s = raw[src].3 + t * (raw[src + 1].3 - raw[src].3);
        let width_m = channel_width_m(q_m3s);
        let bank_h_m = channel_bank_h_m(q_m3s);
        out.push(RiverSample {
            x102,
            y102,
            s_m: s_c * cell_m,
            area_m2,
            q_m3s,
            width_m,
            bank_h_m,
            z_water: 0.0,
            z_bank: 0.0,
            near_cutoff: false,
        });
    }
    out
}

/// Recomputes cumulative arc length `s_m` along `pts`.
fn recompute_arc_len(pts: &mut [RiverSample], cell_m: f64) {
    if pts.is_empty() {
        return;
    }
    pts[0].s_m = 0.0;
    for i in 1..pts.len() {
        pts[i].s_m = pts[i - 1].s_m + libm::hypot(pts[i].x102 - pts[i - 1].x102, pts[i].y102 - pts[i - 1].y102) * cell_m;
    }
}

/// Width-scaled Gaussian polyline smoothing (endpoints pinned; Watch #1: smoothing grows with river width).
fn smooth_samples_by_width(pts: &mut [RiverSample], cell_m: f64, min_sigma_m: f64, width_mult: f64) {
    let n = pts.len();
    if n < 3 {
        return;
    }
    let ox: Vec<f64> = pts.iter().map(|p| p.x102).collect();
    let oy: Vec<f64> = pts.iter().map(|p| p.y102).collect();
    for i in 1..(n - 1) {
        let sig = min_sigma_m.max(width_mult * pts[i].width_m);
        let win = 2.5 * sig;
        let inv_2s2 = 0.5 / (sig * sig);
        let si = pts[i].s_m;
        let mut j = i;
        while j > 0 && si - pts[j - 1].s_m <= win {
            j -= 1;
        }
        let mut sw = 0.0;
        let mut ax = 0.0;
        let mut ay = 0.0;
        while j < n && pts[j].s_m - si <= win {
            let ds = pts[j].s_m - si;
            let wt = libm::exp(-ds * ds * inv_2s2);
            sw += wt;
            ax += wt * ox[j];
            ay += wt * oy[j];
            j += 1;
        }
        if sw > 0.0 {
            pts[i].x102 = ax / sw;
            pts[i].y102 = ay / sw;
        }
    }
    recompute_arc_len(pts, cell_m);
}

/// Computes local curvature radius `R` (m) at sample `i` using symmetric chord spacing `~max(100 m, 0.9 * W)`.
fn local_bend_radius_m(pts: &[RiverSample], i: usize, cell_m: f64) -> f64 {
    let n = pts.len();
    if i == 0 || i + 1 >= n {
        return f64::INFINITY;
    }
    let chord_m = (0.9 * pts[i].width_m).max(100.0);
    let si = pts[i].s_m;
    let mut i0 = i;
    while i0 > 0 && si - pts[i0].s_m < chord_m {
        i0 -= 1;
    }
    let mut i1 = i;
    while i1 + 1 < n && pts[i1].s_m - si < chord_m {
        i1 += 1;
    }
    if i0 == i || i1 == i {
        return f64::INFINITY;
    }
    let ax = (pts[i].x102 - pts[i0].x102) * cell_m;
    let ay = (pts[i].y102 - pts[i0].y102) * cell_m;
    let bx = (pts[i1].x102 - pts[i].x102) * cell_m;
    let by = (pts[i1].y102 - pts[i].y102) * cell_m;
    let cx = (pts[i1].x102 - pts[i0].x102) * cell_m;
    let cy = (pts[i1].y102 - pts[i0].y102) * cell_m;
    let area2 = (ax * by - ay * bx).abs();
    if area2 < 1.0e-3 {
        return f64::INFINITY;
    }
    let la = libm::hypot(ax, ay);
    let lb = libm::hypot(bx, by);
    let lc = libm::hypot(cx, cy);
    (la * lb * lc) / (2.0 * area2)
}

/// Relaxes any tight interior kink where `R < min_r_mult * W` (for rivers `> 24 m` wide, endpoints pinned),
/// keeping overall meanders intact while meeting the Watch #1 `<= 1%` tight-bend mark.
fn relax_tight_bends_samples(pts: &mut [RiverSample], cell_m: f64, min_r_mult: f64, max_passes: usize) {
    let n = pts.len();
    if n < 5 {
        return;
    }
    let mut nx = vec![0.0f64; n];
    let mut ny = vec![0.0f64; n];
    for _ in 0..max_passes {
        for i in 0..n {
            nx[i] = pts[i].x102;
            ny[i] = pts[i].y102;
        }
        let mut any = false;
        for i in 1..(n - 1) {
            let w = pts[i].width_m;
            if w <= 24.0 || pts[i].near_cutoff {
                continue;
            }
            let r_m = local_bend_radius_m(pts, i, cell_m);
            let target_r = min_r_mult * w;
            if r_m < target_r {
                let frac = ((target_r - r_m) / target_r).clamp(0.05, 0.55);
                // Smooth over a width-appropriate neighbor span so wide-river kinks relax cleanly
                let span_m = (0.75 * w).max(60.0);
                let si = pts[i].s_m;
                let mut i0 = i;
                while i0 > 0 && si - pts[i0].s_m < span_m {
                    i0 -= 1;
                }
                let mut i1 = i;
                while i1 + 1 < n && pts[i1].s_m - si < span_m {
                    i1 += 1;
                }
                let mx = 0.5 * (pts[i0].x102 + pts[i1].x102);
                let my = 0.5 * (pts[i0].y102 + pts[i1].y102);
                nx[i] = pts[i].x102 + frac * (mx - pts[i].x102);
                ny[i] = pts[i].y102 + frac * (my - pts[i].y102);
                any = true;
            }
        }
        if !any {
            break;
        }
        for i in 1..(n - 1) {
            pts[i].x102 = nx[i];
            pts[i].y102 = ny[i];
        }
        recompute_arc_len(pts, cell_m);
    }
}

/// Rule 30: Moves a reach as a whole into the lowest line of its valley via 1D Viterbi DP.
/// - Lateral shift `<= max_shift_m` (460 m), changes by at most the way travelled (`|d(shift)| <= ds`).
/// - Sideways normal from course smoothed over `max(1000 m, 12 * width)`.
/// - Shift profile smoothed with width-scaled Gaussian window (`max(120 m, 2.0 * width)`).
/// - Endpoints pinned (`delta = 0`), never shifts into a kept lake.
fn fit_reach_to_valley(
    pts: &mut [RiverSample],
    mesh204: &CompactVoronoi,
    z204_f32: &[f32],
    site_lake: &[i32],
    cell_m: f64,
    max_shift_m: f64,
) -> (f64, f64, usize) {
    let n = pts.len();
    if n < 4 || max_shift_m <= 1.0 {
        return (0.0, 0.0, 0);
    }

    // 1. Compute smoothed course positions over window max(1000 m, 12 * width) for stable sideways normal
    let mut sx = vec![0.0f64; n];
    let mut sy = vec![0.0f64; n];
    for i in 0..n {
        let win_m = 1000.0_f64.max(12.0 * pts[i].width_m);
        let inv_2sig2 = 0.5 / (0.35 * win_m * 0.35 * win_m);
        let mut sw = 0.0;
        let mut ax = 0.0;
        let mut ay = 0.0;
        let si = pts[i].s_m;
        let mut j = i;
        while j > 0 && si - pts[j - 1].s_m <= win_m {
            j -= 1;
        }
        while j < n && pts[j].s_m - si <= win_m {
            let ds = pts[j].s_m - si;
            let w = libm::exp(-ds * ds * inv_2sig2);
            sw += w;
            ax += w * pts[j].x102;
            ay += w * pts[j].y102;
            j += 1;
        }
        sx[i] = ax / sw.max(1e-12);
        sy[i] = ay / sw.max(1e-12);
    }

    let mut nx = vec![0.0f64; n];
    let mut ny = vec![0.0f64; n];
    for i in 0..n {
        let i0 = i.saturating_sub(1);
        let i1 = (i + 1).min(n - 1);
        let tx = sx[i1] - sx[i0];
        let ty = sy[i1] - sy[i0];
        let len = libm::hypot(tx, ty);
        if len > 1e-9 {
            nx[i] = -ty / len;
            ny[i] = tx / len;
        } else {
            nx[i] = 0.0;
            ny[i] = 0.0;
        }
    }

    // 2. Viterbi DP across M = 20 steps each side (`dd = max_shift_m / 20 = 23 m`, `|dk| <= 2` -> `<= 46 m <= ds`)
    const M: usize = 20;
    const K: usize = 2 * M + 1;
    let dd_m = max_shift_m / M as f64;
    let dd_c = dd_m / cell_m;
    let r_mls = 2.4;

    let mut dp_prev = vec![f64::INFINITY; K];
    let mut dp_curr = vec![f64::INFINITY; K];
    let mut back = vec![M as u8; n * K];
    dp_prev[M] = 0.0;

    let eval_ground = |x102: f64, y102: f64| -> (f64, bool) {
        let qx204 = (x102 + 0.5) * 0.5;
        let qy204 = (y102 + 0.5) * 0.5;
        let in_lake = mesh204
            .nearest_site_5x5(qx204, qy204)
            .is_some_and(|(u, _)| site_lake[u] >= 0);
        let h = mesh204.eval_mls(z204_f32, qx204, qy204, r_mls);
        (h, in_lake)
    };

    for i in 1..n {
        let ds_m = (pts[i].s_m - pts[i - 1].s_m).max(1.0);
        // Max discrete step per sample so `|d(shift)| <= ds_m` (Spec v19)
        let max_dk = (libm::floor(ds_m / dd_m) as usize).clamp(1, 3);
        let is_end = i + 1 == n;
        dp_curr.fill(f64::INFINITY);

        // Evaluate cross-section outward from center `M` and block crossing a >25 m ridge into another valley
        let mut h_prof = [f64::INFINITY; K];
        let mut valid_k = [false; K];
        let (h0, _) = eval_ground(pts[i].x102, pts[i].y102);
        h_prof[M] = h0;
        valid_k[M] = true;
        if !is_end {
            // Scan +side (M+1..K)
            let mut min_side = h0;
            for k in (M + 1)..K {
                let off_k = (k - M) as f64;
                let (h, in_lake) = eval_ground(pts[i].x102 + off_k * dd_c * nx[i], pts[i].y102 + off_k * dd_c * ny[i]);
                if in_lake || (h > h0 + 25.0 && h > min_side + 20.0) {
                    break;
                }
                if h < min_side {
                    min_side = h;
                }
                h_prof[k] = h;
                valid_k[k] = true;
            }
            // Scan -side (M-1..=0)
            let mut min_side = h0;
            for step in 1..=M {
                let k = M - step;
                let off_k = -(step as f64);
                let (h, in_lake) = eval_ground(pts[i].x102 + off_k * dd_c * nx[i], pts[i].y102 + off_k * dd_c * ny[i]);
                if in_lake || (h > h0 + 25.0 && h > min_side + 20.0) {
                    break;
                }
                if h < min_side {
                    min_side = h;
                }
                h_prof[k] = h;
                valid_k[k] = true;
            }
        }

        let k_lo = if is_end { M } else { 0 };
        let k_hi = if is_end { M } else { K - 1 };

        for k in k_lo..=k_hi {
            if !valid_k[k] {
                continue;
            }
            let off_k = k as isize - M as isize;
            let shift_m = off_k as f64 * dd_m;
            // Lower is always better (Rule 30), with tiny centering bias so dead-flat plains stay stable
            let unary = h_prof[k] + 1.0e-6 * shift_m * shift_m;

            let p_lo = k.saturating_sub(max_dk);
            let p_hi = (k + max_dk).min(K - 1);
            let mut best_cost = f64::INFINITY;
            let mut best_p = M;
            for p in p_lo..=p_hi {
                let prev_c = dp_prev[p];
                if !prev_c.is_finite() {
                    continue;
                }
                let d_shift = (k as f64 - p as f64) * dd_m;
                let cost = prev_c + unary + 2.0e-5 * d_shift * d_shift;
                if cost < best_cost {
                    best_cost = cost;
                    best_p = p;
                }
            }
            dp_curr[k] = best_cost;
            back[i * K + k] = best_p as u8;
        }
        std::mem::swap(&mut dp_prev, &mut dp_curr);
    }

    // Backtrack from pinned endpoint `k = M`
    let mut shifts_m = vec![0.0f64; n];
    if dp_prev[M].is_finite() {
        let mut cur_k = M;
        for i in (1..n).rev() {
            shifts_m[i] = (cur_k as isize - M as isize) as f64 * dd_m;
            cur_k = back[i * K + cur_k] as usize;
        }
    }

    // Width-scaled Gaussian smoothing on the shift profile (endpoints pinned) so wide rivers never get fit-induced kinks
    let raw_sh = shifts_m.clone();
    for i in 1..(n - 1) {
        let sig = (2.0 * pts[i].width_m).max(120.0);
        let win = 2.5 * sig;
        let inv_2s2 = 0.5 / (sig * sig);
        let si = pts[i].s_m;
        let mut j = i;
        while j > 0 && si - pts[j - 1].s_m <= win {
            j -= 1;
        }
        let mut sw = 0.0;
        let mut acc = 0.0;
        while j < n && pts[j].s_m - si <= win {
            let ds = pts[j].s_m - si;
            let wt = libm::exp(-ds * ds * inv_2s2);
            sw += wt;
            acc += wt * raw_sh[j];
            j += 1;
        }
        if sw > 0.0 {
            shifts_m[i] = acc / sw;
        }
    }

    let mut sum_abs = 0.0f64;
    let mut max_abs = 0.0f64;
    for i in 1..(n - 1) {
        let sc = shifts_m[i] / cell_m;
        pts[i].x102 += sc * nx[i];
        pts[i].y102 += sc * ny[i];
        let a = shifts_m[i].abs();
        sum_abs += a;
        if a > max_abs {
            max_abs = a;
        }
    }
    recompute_arc_len(pts, cell_m);
    (sum_abs, max_abs, n.saturating_sub(2))
}

/// Computes per-site `814 m` kept-lake masks and effective catchment area after subtracting water
/// permanently trapped by kept Closed/Dry lakes (both `204 m` kept lakes and `814 m` pre-erosion
/// closed/dry basins, G6 B1.3 & B1.4).
fn compute_814_lake_masks(
    mesh814: &CompactVoronoi,
    recv_814: &[i32],
    geo_area_814: &[f64],
    pre_lakes: Option<&crate::lakes::PreErosionLakes814>,
    mesh204: &CompactVoronoi,
    site_lake: &[i32],
    lakes: &[LakeRecord],
) -> (Vec<bool>, Vec<bool>, Vec<f64>, Vec<f64>) {
    let n8 = mesh814.len();
    let mut in_any_lake_814 = vec![false; n8];
    let mut in_closed_dry_814 = vec![false; n8];
    if let Some(pl) = pre_lakes {
        for u8 in 0..n8.min(pl.is_any_lake_cell.len()) {
            if pl.is_any_lake_cell[u8] {
                in_any_lake_814[u8] = true;
                if !pl.is_open_lake_cell[u8] {
                    in_closed_dry_814[u8] = true;
                }
            }
        }
    }
    for lk in lakes {
        let is_cd = lk.state != LakeState::Open;
        for &u204 in &lk.wet_sites {
            if u204 >= mesh204.len() {
                continue;
            }
            let (gx204, gy204) = mesh204.global_pos(u204);
            if let Some((u8, _)) = mesh814.nearest_site_5x5(gx204 * 0.25, gy204 * 0.25) {
                in_any_lake_814[u8] = true;
                if is_cd {
                    in_closed_dry_814[u8] = true;
                }
            }
        }
    }
    for u8 in 0..n8 {
        let (gx8, gy8) = mesh814.global_pos(u8);
        if let Some((u204, _)) = mesh204.nearest_site_5x5(gx8 * 4.0, gy8 * 4.0) {
            let li = site_lake[u204];
            if li >= 0 {
                in_any_lake_814[u8] = true;
                if lakes[li as usize].state != LakeState::Open {
                    in_closed_dry_814[u8] = true;
                }
            }
        }
    }

    // Kahn topological propagation of catchment area trapped by Closed/Dry lakes along `recv_814`
    let mut indeg8 = vec![0u32; n8];
    for u8 in 0..n8 {
        let r = recv_814[u8];
        if r >= 0 && (r as usize) < n8 {
            indeg8[r as usize] += 1;
        }
    }
    let mut q8: VecDeque<usize> = VecDeque::new();
    for u8 in 0..n8 {
        if indeg8[u8] == 0 {
            q8.push_back(u8);
        }
    }
    let mut consumed_814 = vec![0.0f64; n8];
    while let Some(u8) = q8.pop_front() {
        if in_closed_dry_814[u8] {
            consumed_814[u8] = geo_area_814[u8];
        } else {
            consumed_814[u8] = consumed_814[u8].min(geo_area_814[u8]);
        }
        let r = recv_814[u8];
        if r >= 0 && (r as usize) < n8 {
            let rv = r as usize;
            consumed_814[rv] += consumed_814[u8];
            if indeg8[rv] > 0 {
                indeg8[rv] -= 1;
                if indeg8[rv] == 0 {
                    q8.push_back(rv);
                }
            }
        }
    }
    let eff_area_814: Vec<f64> = (0..n8)
        .map(|u8| (geo_area_814[u8] - consumed_814[u8]).max(0.0))
        .collect();
    (in_any_lake_814, in_closed_dry_814, consumed_814, eff_area_814)
}

/// Checks whether `(x102, y102)` sits at the solved `204 m` domain edge, at sea (`z <= 0`), or touching a kept lake.
fn is_at_sea_edge_or_lake(
    x102: f64,
    y102: f64,
    dom_x0: f64,
    dom_y0: f64,
    dom_x1: f64,
    dom_y1: f64,
    mesh204: &CompactVoronoi,
    z204_after: &[f64],
    site_lake: &[i32],
) -> (bool, Option<usize>) {
    if x102 <= dom_x0 + 6.0 || x102 >= dom_x1 - 6.0 || y102 <= dom_y0 + 6.0 || y102 >= dom_y1 - 6.0 {
        return (true, None);
    }
    let qx204 = (x102 + 0.5) * 0.5;
    let qy204 = (y102 + 0.5) * 0.5;
    if let Some((u, _)) = mesh204.nearest_site_5x5(qx204, qy204) {
        let ux = u % mesh204.w;
        let uy = u / mesh204.w;
        if ux <= 1 || uy <= 1 || ux + 2 >= mesh204.w || uy + 2 >= mesh204.h || z204_after[u] <= 0.0 {
            return (true, None);
        }
        if site_lake[u] >= 0 {
            return (true, Some(site_lake[u] as usize));
        }
        let mut hit_sea_or_edge = false;
        let mut hit_lake = None;
        mesh204.for_each_neighbor(u, |v, _| {
            let vx = v % mesh204.w;
            let vy = v / mesh204.w;
            if vx == 0 || vy == 0 || vx + 1 == mesh204.w || vy + 1 == mesh204.h || z204_after[v] <= 0.0 {
                hit_sea_or_edge = true;
            }
            if hit_lake.is_none() && site_lake[v] >= 0 {
                hit_lake = Some(site_lake[v] as usize);
            }
        });
        if hit_sea_or_edge || hit_lake.is_some() {
            return (true, hit_lake);
        }
    }
    (false, None)
}

/// G6 B1.2: Real measurement of open river ends (ending outside a kept lake, the sea, and the solved domain edge)
/// AND downstream continuity at every join (`>= 80%` of arrival area must carry on downstream).
#[allow(clippy::too_many_arguments)]
fn audit_open_ends_and_continuity(
    reaches: &[RiverReach],
    mesh204: &CompactVoronoi,
    z204_after: &[f64],
    site_lake: &[i32],
    dom_x0: f64,
    dom_y0: f64,
    dom_x1: f64,
    dom_y1: f64,
    verbose: bool,
) -> (usize, usize) {
    let mut open_ends = 0usize;
    let mut bad_continuity = 0usize;
    let mut open_logs = 0usize;
    let mut cont_logs = 0usize;

    for r in reaches {
        let m = r.pts.len();
        if m < 2 {
            continue;
        }
        let last = r.pts[m - 1];
        match r.end {
            ReachEnd::Lake { lake_idx, .. } => {
                if matches!(r.start, ReachStart::LakeOutlet { lake_idx: s_li, .. } if s_li == lake_idx) {
                    open_ends += 1;
                    if verbose && open_logs < 12 {
                        open_logs += 1;
                        println!(
                            "    [W9 SELF-LAKE-LOOP] rid={} lake={} end=({:.1},{:.1}) area={:.1}km2 handed={:?}",
                            r.id,
                            lake_idx,
                            last.x102,
                            last.y102,
                            last.area_m2 * 1e-6,
                            r.handed_id
                        );
                    }
                }
            }
            ReachEnd::SeaOrEdge => {
                let (valid, _) = is_at_sea_edge_or_lake(
                    last.x102, last.y102, dom_x0, dom_y0, dom_x1, dom_y1, mesh204, z204_after, site_lake,
                );
                if !valid {
                    open_ends += 1;
                    if verbose && open_logs < 12 {
                        open_logs += 1;
                        println!(
                            "    [W9 OPEN END] rid={} end=({:.1},{:.1}) area={:.1}km2 w={:.1}m handed={:?}",
                            r.id,
                            last.x102,
                            last.y102,
                            last.area_m2 * 1e-6,
                            last.width_m,
                            r.handed_id
                        );
                    }
                }
            }
            ReachEnd::Join { parent_reach, parent_pt } => {
                let mut ok = false;
                let mut p_area = 0.0f64;
                let mut d_cells = f64::INFINITY;
                if parent_reach < reaches.len() && !reaches[parent_reach].pts.is_empty() {
                    let p_pts = &reaches[parent_reach].pts;
                    let idx = parent_pt.min(p_pts.len() - 1);
                    let jp = p_pts[idx];
                    d_cells = libm::hypot(last.x102 - jp.x102, last.y102 - jp.y102);
                    // Parent carries on at `idx` (or `idx + 1` if join lands right before the next sample)
                    p_area = jp.area_m2.max(p_pts[(idx + 1).min(p_pts.len() - 1)].area_m2);
                    if p_area >= 0.80 * last.area_m2 && d_cells <= 8.0 {
                        ok = true;
                    }
                }
                if !ok {
                    bad_continuity += 1;
                    if verbose && cont_logs < 12 {
                        cont_logs += 1;
                        println!(
                            "    [W9 CONT<80%] rid={} -> parent={} pt={} end=({:.1},{:.1}) a_in={:.1}km2 p_a={:.1}km2 dist={:.1}c",
                            r.id,
                            parent_reach,
                            parent_pt,
                            last.x102,
                            last.y102,
                            last.area_m2 * 1e-6,
                            p_area * 1e-6,
                            d_cells
                        );
                    }
                }
            }
        }
    }
    (open_ends, bad_continuity)
}

/// G6 B1.3: Compares every `814 m` river site (`>= 300 km^2`, inside `core_box_102`, excluding kept lakes
/// and stretches below kept Closed/Dry lakes) against the `RiverNetwork`:
/// requires a network sample carrying `>= 60%` of the effective `814 m` area within `14` cells of `102 m`.
#[allow(clippy::too_many_arguments)]
fn audit_814_coverage(
    reaches: &[RiverReach],
    mesh814: &CompactVoronoi,
    pos_smooth_814: &[(f64, f64)],
    recv_814: &[i32],
    geo_area_814: &[f64],
    in_any_lake_814: &[bool],
    consumed_814: &[f64],
    eff_area_814: &[f64],
    mesh204: &CompactVoronoi,
    z204_after: &[f64],
    core_box_102: (f64, f64, f64, f64),
    verbose: bool,
) -> usize {
    const SEARCH_R_102: f64 = 14.0;
    const SEARCH_R2: f64 = SEARCH_R_102 * SEARCH_R_102;
    const INV_CELL: f64 = 1.0 / SEARCH_R_102;
    let mut grid: HashMap<(i32, i32), Vec<(f64, f64, f64)>> = HashMap::new();
    for r in reaches {
        for p in &r.pts {
            if p.area_m2 < 100.0e6 {
                continue;
            }
            let gx = libm::floor(p.x102 * INV_CELL) as i32;
            let gy = libm::floor(p.y102 * INV_CELL) as i32;
            grid.entry((gx, gy)).or_default().push((p.x102, p.y102, p.area_m2));
        }
    }

    let (cx0, cy0, cx1, cy1) = core_box_102;
    let mut missing = 0usize;
    let mut miss_logs = 0usize;
    for u8 in 0..mesh814.len() {
        if in_any_lake_814[u8] || recv_814[u8] < 0 {
            continue;
        }
        // B1.3: leave out stretches materially below Closed/Dry lakes (`>= 25%` of upstream catchment trapped)
        if geo_area_814[u8] > 1.0 && consumed_814[u8] >= 0.25 * geo_area_814[u8] {
            continue;
        }
        let eff_a = eff_area_814[u8];
        if eff_a < 300.0e6 {
            continue;
        }
        let (x8, y8) = if u8 < pos_smooth_814.len() {
            pos_smooth_814[u8]
        } else {
            mesh814.global_pos(u8)
        };
        let x102 = x8 * 8.0 - 0.5;
        let y102 = y8 * 8.0 - 0.5;
        if x102 < cx0 || x102 > cx1 || y102 < cy0 || y102 > cy1 {
            continue;
        }
        // Skip sea cells
        if let Some((u204, _)) = mesh204.nearest_site_5x5((x102 + 0.5) * 0.5, (y102 + 0.5) * 0.5) {
            if z204_after[u204] <= 0.0 {
                continue;
            }
        }
        let need_a = 0.60 * eff_a;
        let gx = libm::floor(x102 * INV_CELL) as i32;
        let gy = libm::floor(y102 * INV_CELL) as i32;
        let mut found = false;
        let mut best_a = 0.0f64;
        'chk: for dy in -1..=1 {
            for dx in -1..=1 {
                if let Some(bucket) = grid.get(&(gx + dx, gy + dy)) {
                    for &(px, py, pa) in bucket {
                        let d2 = (px - x102).powi(2) + (py - y102).powi(2);
                        if d2 <= SEARCH_R2 {
                            if pa > best_a {
                                best_a = pa;
                            }
                            if pa >= need_a {
                                found = true;
                                break 'chk;
                            }
                        }
                    }
                }
            }
        }
        if !found {
            missing += 1;
            if verbose && miss_logs < 12 {
                miss_logs += 1;
                println!(
                    "    [W9 MISS 814] pos=({:.1},{:.1}) eff_a={:.1}km2 (raw={:.1}km2, best_net={:.1}km2 within 14c)",
                    x102,
                    y102,
                    eff_a * 1e-6,
                    geo_area_814[u8] * 1e-6,
                    best_a * 1e-6
                );
            }
        }
    }
    missing
}

/// G6 B1.5: Proves both B1.2 (open ends + 80% join continuity) and B1.3 (814 m >= 300 km^2 river coverage)
/// with a planted ~10 km interior gap and a planted join area drop, matching W8's planted-fault proof.
#[allow(clippy::too_many_arguments)]
pub fn prove_b1_planted_gap(
    region_name: &str,
    net: &RiverNetwork,
    mesh814: &CompactVoronoi,
    pos_smooth_814: &[(f64, f64)],
    recv_814: &[i32],
    geo_area_814: &[f64],
    pre_lakes: Option<&crate::lakes::PreErosionLakes814>,
    mesh204: &CompactVoronoi,
    z204_after: &[f64],
    lakes: &[LakeRecord],
    core_box_102: (f64, f64, f64, f64),
) {
    let n204 = mesh204.len();
    let mut site_lake = vec![-1i32; n204];
    for (li, lk) in lakes.iter().enumerate() {
        for &u in &lk.wet_sites {
            if u < n204 {
                site_lake[u] = li as i32;
            }
        }
    }
    let (in_any_lake_814, _, consumed_814, eff_area_814) =
        compute_814_lake_masks(mesh814, recv_814, geo_area_814, pre_lakes, mesh204, &site_lake, lakes);
    let dom_x0 = mesh204.i0 as f64 * 2.0 - 0.5;
    let dom_y0 = mesh204.j0 as f64 * 2.0 - 0.5;
    let dom_x1 = (mesh204.i0 + mesh204.w) as f64 * 2.0 - 0.5;
    let dom_y1 = (mesh204.j0 + mesh204.h) as f64 * 2.0 - 0.5;
    let (cx0, cy0, cx1, cy1) = core_box_102;

    let (clean_open, clean_cont) = audit_open_ends_and_continuity(
        &net.reaches, mesh204, z204_after, &site_lake, dom_x0, dom_y0, dom_x1, dom_y1, false,
    );
    let clean_miss814 = audit_814_coverage(
        &net.reaches,
        mesh814,
        pos_smooth_814,
        recv_814,
        geo_area_814,
        &in_any_lake_814,
        &consumed_814,
        &eff_area_814,
        mesh204,
        z204_after,
        core_box_102,
        false,
    );

    // Pick a large interior reach (>= 500 km^2) with >= 250 samples (~12.5 km) well inside the core box
    let mut best_target: Option<(usize, usize, usize, f64)> = None; // (rid, i_start, i_end, area)
    for (ri, r) in net.reaches.iter().enumerate() {
        let mut run_start = None;
        for (i, p) in r.pts.iter().enumerate() {
            let in_core_safe = p.area_m2 >= 500.0e6
                && p.x102 >= cx0 + 40.0
                && p.x102 <= cx1 - 40.0
                && p.y102 >= cy0 + 40.0
                && p.y102 <= cy1 - 40.0;
            if in_core_safe {
                if run_start.is_none() {
                    run_start = Some(i);
                }
            } else if let Some(rs) = run_start.take() {
                if i - rs >= 250 {
                    let mid = (rs + i) / 2;
                    let a = r.pts[mid].area_m2;
                    if best_target.is_none_or(|b| a > b.3) {
                        best_target = Some((ri, rs, i, a));
                    }
                }
            }
        }
        if let Some(rs) = run_start {
            let i = r.pts.len();
            if i - rs >= 250 {
                let mid = (rs + i) / 2;
                let a = r.pts[mid].area_m2;
                if best_target.is_none_or(|b| a > b.3) {
                    best_target = Some((ri, rs, i, a));
                }
            }
        }
    }

    let Some((target_ri, rs, re, target_a)) = best_target else {
        println!("  [B1 PLANTED GAP {region_name}] skipped (no >=500km2 reach >=12.5km inside core)");
        return;
    };

    // Plant 1: cut a ~10 km gap (200 samples) out of `target_ri` -> upstream stops mid-valley as `SeaOrEdge`!
    let mid = (rs + re) / 2;
    let cut_lo = mid.saturating_sub(100).max(rs + 2);
    let cut_hi = (mid + 100).min(re.saturating_sub(2));
    let mut planted = net.reaches.clone();
    let p_lo = planted[target_ri].pts[cut_lo];
    let p_hi = planted[target_ri].pts[cut_hi];
    let gap_km = (p_hi.s_m - p_lo.s_m) * 1e-3;
    let mut tail_pts = planted[target_ri].pts[cut_hi..].to_vec();
    for tp in &mut tail_pts {
        tp.area_m2 = 50.0e6;
    }
    let tail_end = planted[target_ri].end;
    planted[target_ri].pts.truncate(cut_lo + 1);
    planted[target_ri].end = ReachEnd::SeaOrEdge;
    planted.push(RiverReach {
        id: planted.len() as u32,
        start: ReachStart::Headwater,
        end: tail_end,
        is_lake_outlet: false,
        has_widened_floor: false,
        handed_id: None,
        valley_len_m: 1.0,
        max_area_m2: 50.0e6,
        pts: tail_pts,
    });
    let (pl_open, _pl_cont1) = audit_open_ends_and_continuity(
        &planted, mesh204, z204_after, &site_lake, dom_x0, dom_y0, dom_x1, dom_y1, false,
    );
    let pl_miss814 = audit_814_coverage(
        &planted,
        mesh814,
        pos_smooth_814,
        recv_814,
        geo_area_814,
        &in_any_lake_814,
        &consumed_814,
        &eff_area_814,
        mesh204,
        z204_after,
        core_box_102,
        false,
    );

    // Plant 2: drop a parent reach's area at an active join to 50% of its tributary's arrival area -> tests 80% continuity!
    let mut planted_cont = net.reaches.clone();
    let mut cont_target = None;
    for (ri, r) in net.reaches.iter().enumerate() {
        if let ReachEnd::Join { parent_reach, parent_pt } = r.end {
            if let Some(last) = r.pts.last() {
                if last.area_m2 >= 100.0e6 && parent_reach < planted_cont.len() {
                    cont_target = Some((ri, parent_reach, parent_pt, last.area_m2));
                    break;
                }
            }
        }
    }
    let pl_cont2 = if let Some((_, pri, ppt, a_in)) = cont_target {
        let p_pts = &mut planted_cont[pri].pts;
        let idx = ppt.min(p_pts.len() - 1);
        p_pts[idx].area_m2 = 0.50 * a_in;
        if idx + 1 < p_pts.len() {
            p_pts[idx + 1].area_m2 = 0.50 * a_in;
        }
        audit_open_ends_and_continuity(
            &planted_cont, mesh204, z204_after, &site_lake, dom_x0, dom_y0, dom_x1, dom_y1, false,
        )
        .1
    } else {
        0
    };

    let pass = pl_open > clean_open && pl_miss814 > clean_miss814 && (cont_target.is_none() || pl_cont2 > clean_cont);
    println!(
        "  [B1 PLANTED GAP {}] rid={} area={:.0}km2 gap={:.1}km ({:.0},{:.0})->({:.0},{:.0}) | clean(open={},cont={},miss814={}) -> planted(open={},cont={},miss814={}) {}",
        region_name,
        target_ri,
        target_a * 1e-6,
        gap_km,
        p_lo.x102,
        p_lo.y102,
        p_hi.x102,
        p_hi.y102,
        clean_open,
        clean_cont,
        clean_miss814,
        pl_open,
        pl_cont2,
        pl_miss814,
        if pass { "PASS" } else { "FAIL" }
    );
}

/// Builds the ONE smooth fitted river network on the shared 204 m post-lake domain (Rules 2, 15, 28, 29, 30, 31, 45).
#[allow(clippy::too_many_arguments)]
pub fn build_river_network_204(
    inputs: &BakeInputs,
    mesh204: &CompactVoronoi,
    base204: &[f32],
    z204_cut: &[f64],
    z204_after: &[f64],
    lakes: &[LakeRecord],
    runoff_204_m_s: &[f64],
    seed_area_204: &[f64],
    seed_q_204: &[f64],
    handed: Option<&Bends814Result>,
    coarse_814: (
        &CompactVoronoi,
        &[(f64, f64)],
        &[i32],
        &[f64],
        Option<&crate::lakes::PreErosionLakes814>,
    ),
    core_box_102: (f64, f64, f64, f64),
    cell_m_102: f64,
    params: &Params,
) -> RiverNetwork {
    let n = mesh204.len();
    let w204 = mesh204.w;
    let h204 = mesh204.h;

    // 1. Mark kept lake sites (`site_lake[u] = li`) and open-lake outlet starts
    let mut site_lake = vec![-1i32; n];
    for (li, lk) in lakes.iter().enumerate() {
        for &u in &lk.wet_sites {
            if u < n {
                site_lake[u] = li as i32;
            }
        }
    }

    let mut outlet = vec![false; n];
    for y in 0..h204 {
        for x in 0..w204 {
            let i = y * w204 + x;
            if x == 0 || y == 0 || x + 1 == w204 || y + 1 == h204 || z204_after[i] <= 0.0 || site_lake[i] >= 0 {
                outlet[i] = true;
            }
        }
    }

    // Priority flood & steepest descent on post-lake 204 m terrain
    let (filled, _order) = priority_flood_204(mesh204, z204_after, &outlet, 1.0e-4);
    let mut recv = steepest_receiver_204(mesh204, &filled, &outlet);

    // Locate each kept Open lake's dry outlet start site on the 204 m mesh (Rule 15),
    // ensuring the outlet escapes OUTSIDE its own lake (`site_lake[v] != li`) instead of looping back into `li`.
    let mut lake_outlet_start: HashMap<usize, (usize, f64)> = HashMap::new(); // site -> (lake_idx, lake_level_m)
    let mut lake_outlet_wet: HashMap<usize, usize> = HashMap::new(); // start_site -> adjacent wet site inside lake
    let mut area_m2 = vec![0.0f64; n];
    let mut q_m3s = vec![0.0f64; n];
    let mut on_open_outlet = vec![false; n];

    for i in 0..n {
        if !outlet[i] {
            area_m2[i] = mesh204.poly_area_m2(i) + seed_area_204[i];
            q_m3s[i] = mesh204.poly_area_m2(i) * runoff_204_m_s[i] + seed_q_204[i];
        }
    }

    let mut open_lake_outlets_found = 0usize;
    let mut bfs_q: VecDeque<usize> = VecDeque::new();
    for (li, lk) in lakes.iter().enumerate() {
        if lk.state != LakeState::Open {
            continue;
        }
        // Gather dry shore neighbors of `lk.wet_sites` (with their adjacent wet site) sorted by closeness to `spill_pos`
        let mut shore_seeds: Vec<(f64, usize, usize)> = Vec::new();
        for &wu in &lk.wet_sites {
            if wu >= n {
                continue;
            }
            mesh204.for_each_neighbor(wu, |v, _| {
                if site_lake[v] != li as i32 && z204_after[v] <= lk.level_m + 5.0 {
                    let (vx, vy) = mesh204.global_pos(v);
                    let d = libm::hypot(vx - lk.spill_pos.0, vy - lk.spill_pos.1);
                    let score = d + 0.25 * (z204_after[v] - lk.level_m).max(0.0);
                    shore_seeds.push((score, v, wu));
                }
            });
        }
        shore_seeds.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

        // Shortest-path BFS on non-`li` sites (`z204_after <= lk.level_m + 0.5`) to the first site
        // that drains cleanly away from lake `li` (`edge`, `ocean`, `lower_lake`, or non-`li` downhill recv).
        // Prefer shore seeds within 3.0 204m-cells (~600 m) of `lk.spill_pos` so the outlet exits right at the spill point!
        let mut parent_map: HashMap<usize, usize> = HashMap::new();
        let mut seed_wet_map: HashMap<usize, usize> = HashMap::new();
        bfs_q.clear();
        for &(_, v, wu) in &shore_seeds {
            let (vx, vy) = mesh204.global_pos(v);
            let d_sp = libm::hypot(vx - lk.spill_pos.0, vy - lk.spill_pos.1);
            if d_sp <= 3.0 && z204_after[v] <= lk.level_m + 0.5 && !parent_map.contains_key(&v) {
                parent_map.insert(v, usize::MAX);
                seed_wet_map.insert(v, wu);
                bfs_q.push_back(v);
            }
        }
        if bfs_q.is_empty() {
            for &(_, v, wu) in &shore_seeds {
                if z204_after[v] <= lk.level_m + 0.5 && !parent_map.contains_key(&v) {
                    parent_map.insert(v, usize::MAX);
                    seed_wet_map.insert(v, wu);
                    bfs_q.push_back(v);
                }
            }
        }
        if bfs_q.is_empty() {
            for &(_, v, wu) in shore_seeds.iter().take(6) {
                if !parent_map.contains_key(&v) {
                    parent_map.insert(v, usize::MAX);
                    seed_wet_map.insert(v, wu);
                    bfs_q.push_back(v);
                }
            }
        }

        let mut target: Option<usize> = None;
        let mut steps = 0usize;
        while let Some(u) = bfs_q.pop_front() {
            let ux = u % w204;
            let uy = u / w204;
            let is_edge = ux == 0 || uy == 0 || ux + 1 == w204 || uy + 1 == h204;
            let lower_lake = site_lake[u] >= 0
                && site_lake[u] != li as i32
                && lakes[site_lake[u] as usize].level_m < lk.level_m - 0.1;
            let drains_away = !outlet[u]
                && recv[u] >= 0
                && site_lake[recv[u] as usize] != li as i32
                && (z204_after[u] <= lk.level_m - 0.5 || z204_after[recv[u] as usize] <= lk.level_m - 0.1);
            if z204_after[u] <= 0.0 || is_edge || lower_lake || drains_away {
                target = Some(u);
                break;
            }
            steps += 1;
            if steps > 2000 {
                break;
            }
            mesh204.for_each_neighbor(u, |v, _| {
                if site_lake[v] != li as i32
                    && z204_after[v] <= lk.level_m + 0.5
                    && !parent_map.contains_key(&v)
                {
                    parent_map.insert(v, u);
                    bfs_q.push_back(v);
                }
            });
        }

        if let Some(tgt) = target {
            // Reconstruct escape path `path = [s0, ..., tgt]` from lake shore outward
            let mut path = Vec::new();
            let mut cur = tgt;
            while cur != usize::MAX {
                path.push(cur);
                cur = parent_map.get(&cur).copied().unwrap_or(usize::MAX);
            }
            path.reverse();
            if !path.is_empty() {
                let su = path[0];
                // Redirect `recv` along the short escape path if it doesn't introduce a cycle
                let mut path_set: HashMap<usize, usize> = HashMap::new();
                for (k, &node) in path.iter().enumerate() {
                    path_set.insert(node, k);
                }
                // Verify `tgt`'s existing downstream chain doesn't loop back into `path`
                let mut loops = false;
                let mut probe = tgt;
                let mut guard = 0usize;
                while guard < 1024 && !outlet[probe] && recv[probe] >= 0 {
                    guard += 1;
                    let nxt = recv[probe] as usize;
                    if let Some(&pos) = path_set.get(&nxt) {
                        if pos < path.len() - 1 {
                            loops = true;
                            break;
                        }
                    }
                    if site_lake[nxt] == li as i32 {
                        loops = true;
                        break;
                    }
                    probe = nxt;
                }
                if !loops {
                    for k in 0..(path.len().saturating_sub(1)) {
                        let u = path[k];
                        let nxt = path[k + 1];
                        if !outlet[u] {
                            recv[u] = nxt as i32;
                        }
                    }
                }
                if !outlet[su] && recv[su] >= 0 && site_lake[recv[su] as usize] != li as i32 {
                    area_m2[su] += lk.upstream_area_km2 * 1.0e6;
                    q_m3s[su] += lk.q_out_m3s.max(0.5);
                    on_open_outlet[su] = true;
                    let adj_wet = seed_wet_map.get(&su).copied();
                    lake_outlet_start
                        .entry(su)
                        .and_modify(|e| {
                            if lk.level_m > e.1 {
                                *e = (li, lk.level_m);
                                if let Some(w_id) = adj_wet {
                                    lake_outlet_wet.insert(su, w_id);
                                }
                            }
                        })
                        .or_insert_with(|| {
                            if let Some(w_id) = adj_wet {
                                lake_outlet_wet.insert(su, w_id);
                            }
                            (li, lk.level_m)
                        });
                    open_lake_outlets_found += 1;
                }
            }
        }
    }

    // Kahn topological accumulation from upstream to downstream (valid after outlet escape redirects)
    let mut indeg = vec![0u32; n];
    for u in 0..n {
        if !outlet[u] && recv[u] >= 0 {
            indeg[recv[u] as usize] += 1;
        }
    }
    let mut kahn_q: VecDeque<usize> = VecDeque::new();
    for u in 0..n {
        if !outlet[u] && indeg[u] == 0 {
            kahn_q.push_back(u);
        }
    }
    while let Some(u) = kahn_q.pop_front() {
        let r = recv[u];
        if r >= 0 {
            let rv = r as usize;
            area_m2[rv] += area_m2[u];
            q_m3s[rv] += q_m3s[u];
            if on_open_outlet[u] {
                on_open_outlet[rv] = true;
            }
            if indeg[rv] > 0 {
                indeg[rv] -= 1;
                if indeg[rv] == 0 && !outlet[rv] {
                    kahn_q.push_back(rv);
                }
            }
        }
    }

    // Active river sites: >= 50 km^2 (Rule 28) OR open lake outlet chain (Rule 15)
    let min_area_m2 = params.river_net_min_area_m2;
    let mut is_river = vec![false; n];
    for i in 0..n {
        if !outlet[i] && recv[i] >= 0 && (area_m2[i] >= min_area_m2 || on_open_outlet[i]) {
            is_river[i] = true;
        }
    }

    let z204_f32: Vec<f32> = z204_after.iter().map(|&v| v as f32).collect();
    let mut reaches: Vec<RiverReach> = Vec::new();
    let mut fit_sum_m = 0.0f64;
    let mut fit_cnt = 0usize;
    let mut fit_max_m = 0.0f64;

    // 2A. Watch #1 (Spec v19): Ingest handed-over smooth/bent >= 300 km^2 curves FIRST so the 204 m level
    //     keeps their smooth/bent geometry instead of re-tracing a jagged 204 m Voronoi polyline!
    let mut claimed_by_handed: Vec<Option<(usize, f64)>> = vec![None; n]; // 204m site -> (reach_idx, dist_m)
    let mut handed_to_reaches: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut handed_claimed_open_outlet: Vec<bool> = vec![false; lakes.len()];
    let dom_x0 = mesh204.i0 as f64 * 2.0 - 0.5;
    let dom_y0 = mesh204.j0 as f64 * 2.0 - 0.5;
    let dom_x1 = (mesh204.i0 + w204) as f64 * 2.0 - 0.5;
    let dom_y1 = (mesh204.j0 + h204) as f64 * 2.0 - 0.5;

    if let Some(hb) = handed {
        // Reaches in `hb.reaches` are already ordered downstream-to-upstream!
        for hr in &hb.reaches {
            if hr.pts.len() < 2 {
                continue;
            }
            // Hand over all reaches with Rule 29 bends (`has_widened_floor`) OR wide rivers (`>= 20 m`,
            // covering all >30 m / >80 m Watch #1 rivers). Narrow unbent `< 20 m` streams in steep/arid
            // canyons trace directly on the 204 m mesh (with width-scaled smoothing) so 814 m offsets never strand them on gorge walls.
            let max_w = hr.pts.iter().map(|p| p.width_m).fold(0.0f64, f64::max);
            if max_w < 20.0 {
                continue;
            }
            // Split the handed reach into contiguous dry-land pieces inside the 204 m domain (clipping cleanly at kept lakes!)
            struct Piece {
                raw: Vec<(f64, f64, f64, f64, bool, f64, f64)>, // x102, y102, area, q, near_cutoff, ref_x, ref_y
                end_lake: Option<(usize, f64)>,
                starts_at_lake: Option<(usize, f64)>,
                reaches_parent: bool,
                off_ground_cnt: usize,
                max_off_m: f64,
            }
            let mut pieces: Vec<Piece> = Vec::new();
            let mut cur_raw: Vec<(f64, f64, f64, f64, bool, f64, f64)> = Vec::new();
            let mut cur_start_lake: Option<(usize, f64)> = None;
            let mut cur_off_cnt = 0usize;
            let mut cur_max_off = 0.0f64;
            let mut prev_lake: Option<(usize, f64)> = None;
            let mut stopped_at_lake = false;

            for (pi, hp) in hr.pts.iter().enumerate() {
                let inside = hp.x102 >= dom_x0 + 1.0
                    && hp.x102 <= dom_x1 - 1.0
                    && hp.y102 >= dom_y0 + 1.0
                    && hp.y102 <= dom_y1 - 1.0;
                if !inside {
                    if cur_raw.len() >= 2 {
                        pieces.push(Piece {
                            raw: std::mem::take(&mut cur_raw),
                            end_lake: None,
                            starts_at_lake: cur_start_lake.take(),
                            reaches_parent: false,
                            off_ground_cnt: cur_off_cnt,
                            max_off_m: cur_max_off,
                        });
                    } else {
                        cur_raw.clear();
                        cur_start_lake = None;
                    }
                    cur_off_cnt = 0;
                    cur_max_off = 0.0;
                    prev_lake = None;
                    continue;
                }
                let qx204 = (hp.x102 + 0.5) * 0.5;
                let qy204 = (hp.y102 + 0.5) * 0.5;
                let near_site = mesh204.nearest_site_5x5(qx204, qy204).map(|(u, _)| u);
                if near_site.is_some_and(|u| z204_after[u] <= 0.0) {
                    // Handed reach reached the ocean (`z <= 0`): if it already flowed over dry land,
                    // close cleanly at the coast and stop permanently! If still at entry before dry land, skip.
                    if cur_raw.len() >= 2 {
                        cur_raw.push((hp.x102, hp.y102, hp.area_m2, hp.q_m3s, hp.near_cutoff, hp.ref_x102, hp.ref_y102));
                        pieces.push(Piece {
                            raw: std::mem::take(&mut cur_raw),
                            end_lake: None,
                            starts_at_lake: cur_start_lake.take(),
                            reaches_parent: false,
                            off_ground_cnt: cur_off_cnt,
                            max_off_m: cur_max_off,
                        });
                        stopped_at_lake = true;
                        break;
                    } else {
                        cur_raw.clear();
                        cur_start_lake = None;
                        cur_off_cnt = 0;
                        cur_max_off = 0.0;
                        continue;
                    }
                }
                let in_lk = near_site.and_then(|u| {
                    let li = site_lake[u];
                    if li >= 0 {
                        Some((li as usize, lakes[li as usize].level_m))
                    } else {
                        None
                    }
                });
                if let Some((li, lvl)) = in_lk {
                    if cur_start_lake.is_some_and(|(sli, _)| sli == li) {
                        // Handed reach grazed a wet pixel of the SAME lake it just exited!
                        // Discard the shore-grazing sliver, release the outlet claim, and keep walking until it leaves cleanly.
                        cur_raw.clear();
                        cur_start_lake = None;
                        handed_claimed_open_outlet[li] = false;
                        cur_off_cnt = 0;
                        cur_max_off = 0.0;
                        prev_lake = Some((li, lvl));
                        continue;
                    }
                    // Handed reach enters a kept lake: close upstream piece cleanly at the lake shore (Rule 18)
                    if cur_raw.len() >= 2 {
                        // Append shore contact point so the river reaches into the lake mouth cleanly
                        cur_raw.push((hp.x102, hp.y102, hp.area_m2, hp.q_m3s, hp.near_cutoff, hp.ref_x102, hp.ref_y102));
                        pieces.push(Piece {
                            raw: std::mem::take(&mut cur_raw),
                            end_lake: Some((li, lvl)),
                            starts_at_lake: cur_start_lake.take(),
                            reaches_parent: false,
                            off_ground_cnt: cur_off_cnt,
                            max_off_m: cur_max_off,
                        });
                    } else {
                        cur_raw.clear();
                        cur_start_lake = None;
                    }
                    cur_off_cnt = 0;
                    cur_max_off = 0.0;
                    // Rule 14/18: Closed & Dry basins have NO outlet — the river ends permanently inside the lake!
                    if lakes[li].state != LakeState::Open {
                        stopped_at_lake = true;
                        break;
                    }
                    prev_lake = Some((li, lvl));
                    continue;
                }
                if cur_raw.is_empty() {
                    if let Some((li, lvl)) = prev_lake {
                        let lk = &lakes[li];
                        let spx = lk.spill_pos.0 * 2.0 - 0.5;
                        let spy = lk.spill_pos.1 * 2.0 - 0.5;
                        let d_sp = libm::hypot(hp.x102 - spx, hp.y102 - spy);
                        // Rule 14/15: an Open lake has ONE outlet at `spill_pos`. If the 814 m curve emerges
                        // over an island/peninsula or wrong rim (`d_sp > 10` cells), stop here and let Step 2B trace the true outlet.
                        if lk.state == LakeState::Open && d_sp <= 10.0 && !handed_claimed_open_outlet[li] {
                            cur_start_lake = Some((li, lvl));
                            handed_claimed_open_outlet[li] = true;
                        } else {
                            stopped_at_lake = true;
                            break;
                        }
                    }
                }
                prev_lake = None;
                // Check whether the handed 814 m curve actually sits near the post-lake 204 m terrain
                // (reaches skipped by L13 inside deep hollows or coarse-offset canyons can sit 30-90 m off `z204_after`).
                if let Some(u) = near_site {
                    let mut min_err = (z204_after[u] - hp.bed_m).abs();
                    mesh204.for_each_neighbor(u, |v, _| {
                        let e = (z204_after[v] - hp.bed_m).abs();
                        if e < min_err {
                            min_err = e;
                        }
                    });
                    if min_err > 20.0 {
                        cur_off_cnt += 1;
                    }
                    if min_err > cur_max_off {
                        cur_max_off = min_err;
                    }
                }
                // Rule 31 / A1: Keep the handed 814 m reach's OWN catchment area & discharge (never grab a
                // neighboring 204 m trunk's area_m2[v] onto an approaching tributary!).
                cur_raw.push((hp.x102, hp.y102, hp.area_m2, hp.q_m3s, hp.near_cutoff, hp.ref_x102, hp.ref_y102));
                if pi + 1 == hr.pts.len() && cur_raw.len() >= 2 {
                    pieces.push(Piece {
                        raw: std::mem::take(&mut cur_raw),
                        end_lake: None,
                        starts_at_lake: cur_start_lake.take(),
                        reaches_parent: hr.parent_reach.is_some(),
                        off_ground_cnt: cur_off_cnt,
                        max_off_m: cur_max_off,
                    });
                    cur_off_cnt = 0;
                    cur_max_off = 0.0;
                }
            }
            if !stopped_at_lake && cur_raw.len() >= 2 {
                pieces.push(Piece {
                    raw: cur_raw,
                    end_lake: None,
                    starts_at_lake: cur_start_lake,
                    reaches_parent: hr.parent_reach.is_some(),
                    off_ground_cnt: cur_off_cnt,
                    max_off_m: cur_max_off,
                });
            }

            // B1.1: Never drop handed river stretches! Every dry-land piece stays in the network and,
            // if it sits off the post-lake 204 m ground, is fitted into the lowest line of its valley (Rule 30).
            let mut kept_ref_pts: Vec<(f64, f64)> = Vec::new();
            for pc in &pieces {
                for r in &pc.raw {
                    kept_ref_pts.push((r.5, r.6));
                }
            }

            // Process pieces downstream-to-upstream (reverse order) if split, though usually 1 piece
            for piece in pieces.into_iter().rev() {
                let bad_frac = piece.off_ground_cnt as f64 / piece.raw.len().max(1) as f64;
                // Enforce monotonic non-decreasing area and Q along the piece
                let mut poly: Vec<(f64, f64, f64, f64)> = Vec::with_capacity(piece.raw.len());
                let mut a_run = 0.0f64;
                let mut q_run = 0.0f64;
                let mut valley_len_piece = 0.0f64;
                for k in 0..piece.raw.len() {
                    let (x, y, a, q, _, rx, ry) = piece.raw[k];
                    a_run = a_run.max(a);
                    q_run = q_run.max(q);
                    poly.push((x, y, a_run, q_run));
                    if k > 0 {
                        let (_, _, _, _, _, prx, pry) = piece.raw[k - 1];
                        valley_len_piece += libm::hypot(rx - prx, ry - pry) * cell_m_102;
                    }
                }
                let start = if let Some((li, lvl)) = piece.starts_at_lake {
                    // Prepend exact lake `spill_pos` if close so the outlet connects cleanly to the lake shore
                    let lk = &lakes[li];
                    let spx = lk.spill_pos.0 * 2.0 - 0.5;
                    let spy = lk.spill_pos.1 * 2.0 - 0.5;
                    let d_sp = libm::hypot(poly[0].0 - spx, poly[0].1 - spy);
                    if d_sp <= 10.0 && d_sp > 0.25 {
                        poly.insert(0, (spx, spy, poly[0].2, poly[0].3));
                    }
                    ReachStart::LakeOutlet { lake_idx: li, lake_level_m: lvl }
                } else {
                    let (x0p, y0p) = (poly[0].0, poly[0].1);
                    let at_edge = x0p <= dom_x0 + 4.5
                        || x0p >= dom_x1 - 4.5
                        || y0p <= dom_y0 + 4.5
                        || y0p >= dom_y1 - 4.5;
                    if at_edge {
                        ReachStart::EdgeInflow
                    } else {
                        ReachStart::Headwater
                    }
                };

                let mut end = if let Some((li, lvl)) = piece.end_lake {
                    ReachEnd::Lake { lake_idx: li, lake_level_m: lvl }
                } else {
                    ReachEnd::SeaOrEdge
                };

                // Snap tail cleanly onto already-ingested parent handed reach if applicable
                if piece.reaches_parent && piece.end_lake.is_none() {
                    if let Some(parent_hid) = hr.parent_reach {
                        if let Some(cand_rids) = handed_to_reaches.get(&parent_hid) {
                            let tail = *poly.last().unwrap();
                            let mut best_hit: Option<(usize, usize, f64)> = None;
                            for &pri in cand_rids {
                                for (j, ps) in reaches[pri].pts.iter().enumerate() {
                                    let d2 = (ps.x102 - tail.0).powi(2) + (ps.y102 - tail.1).powi(2);
                                    if best_hit.is_none_or(|b| d2 < b.2) {
                                        best_hit = Some((pri, j, d2));
                                    }
                                }
                            }
                            if let Some((pri, best_j, d2)) = best_hit {
                                if d2.sqrt() <= 30.0 {
                                    let jp = reaches[pri].pts[best_j];
                                    if let Some(last) = poly.last_mut() {
                                        last.0 = jp.x102;
                                        last.1 = jp.y102;
                                    }
                                    end = ReachEnd::Join { parent_reach: pri, parent_pt: best_j };
                                }
                            }
                        }
                    }
                }

                // B1.1: Never drop a handed river stretch! Keep every dry-land piece and, if it lacks a widened
                // floor or sits poorly in the post-lake 204 m ground (`bad_frac > 0.08 || max_off_m > 35 m`),
                // fit it into the lowest line of its 204 m valley (Rule 30), while keeping on-ground wide bent
                // rivers un-folded on their widened floors.
                let piece_off_ground = bad_frac > 0.08 || piece.max_off_m > 35.0;
                let piece_has_widened_floor = hr.has_widened_floor && !piece_off_ground;
                let mut pts = resample_polyline(&poly, 0.5, cell_m_102);
                if pts.len() < 2 {
                    continue;
                }
                // Propagate `near_cutoff` flags from `piece.raw`
                if piece.raw.iter().any(|r| r.4) {
                    let cut_pts: Vec<(f64, f64)> = piece.raw.iter().filter(|r| r.4).map(|r| (r.0, r.1)).collect();
                    for p in &mut pts {
                        for &(cx, cy) in &cut_pts {
                            if (p.x102 - cx).powi(2) + (p.y102 - cy).powi(2) <= 9.0 {
                                p.near_cutoff = true;
                                break;
                            }
                        }
                    }
                }

                // Rule 30: fit reaches without a widened floor (or off-ground stretches) into the lowest
                // line of their 204 m valley; keep on-ground bent wide rivers on their widened floors un-folded.
                if !piece_has_widened_floor {
                    smooth_samples_by_width(&mut pts, cell_m_102, 120.0, 1.5);
                    let (fs, fm, fc) = fit_reach_to_valley(
                        &mut pts,
                        mesh204,
                        &z204_f32,
                        &site_lake,
                        cell_m_102,
                        params.river_fit_max_shift_m,
                    );
                    fit_sum_m += fs;
                    fit_cnt += fc;
                    if fm > fit_max_m {
                        fit_max_m = fm;
                    }
                }
                relax_tight_bends_samples(&mut pts, cell_m_102, 2.15, 10);

                // Rule 31 bank-to-bank join trim
                if let ReachEnd::Join { parent_reach, mut parent_pt } = end {
                    let p_pts = &reaches[parent_reach].pts;
                    let mut hit: Option<(usize, usize)> = None;
                    let search_start = pts.len().saturating_sub(24).max(1);
                    'outer_h: for i in search_start..pts.len() {
                        let s = pts[i];
                        for (j, ps) in p_pts.iter().enumerate() {
                            let d_m = libm::hypot(s.x102 - ps.x102, s.y102 - ps.y102) * cell_m_102;
                            if d_m <= 0.5 * (s.width_m + ps.width_m) {
                                hit = Some((i, j));
                                break 'outer_h;
                            }
                        }
                    }
                    if let Some((i_hit, j_hit)) = hit {
                        pts.truncate(i_hit + 1);
                        let jp = p_pts[j_hit];
                        if let Some(last) = pts.last_mut() {
                            last.x102 = jp.x102;
                            last.y102 = jp.y102;
                        }
                        parent_pt = j_hit;
                        recompute_arc_len(&mut pts, cell_m_102);
                    }
                    end = ReachEnd::Join { parent_reach, parent_pt };
                }
                if pts.len() < 2 {
                    continue;
                }

                // Rule 31 bank-to-bank self-contact check (`d_center - 0.5*(W_i+W_j) < 1.3 * max(W_i, W_j)`)
                let mut i = 0usize;
                while i + 6 < pts.len() {
                    let mut shortcut_j = None;
                    for j in (i + 6)..pts.len() {
                        let w_max = pts[i].width_m.max(pts[j].width_m);
                        let thresh = params.bend_cutoff_bank_w * w_max;
                        if pts[j].s_m - pts[i].s_m > 4.5 * w_max {
                            let d_center = libm::hypot(pts[j].x102 - pts[i].x102, pts[j].y102 - pts[i].y102) * cell_m_102;
                            let d_banks = d_center - 0.5 * (pts[i].width_m + pts[j].width_m);
                            if d_banks < thresh {
                                shortcut_j = Some(j);
                                break;
                            }
                        }
                    }
                    if let Some(j) = shortcut_j {
                        pts.drain((i + 1)..j);
                        recompute_arc_len(&mut pts, cell_m_102);
                        pts[i].near_cutoff = true;
                    } else {
                        i += 1;
                    }
                }

                let new_id = reaches.len();
                let max_a = pts.iter().map(|p| p.area_m2).fold(0.0f64, f64::max);
                let is_lo = matches!(start, ReachStart::LakeOutlet { .. });

                // Claim nearby 204 m Voronoi sites so 204 m tracing does not duplicate this handed trunk.
                // For interior Headwater starts (>= 300 km^2), start claiming 2 samples downstream so the
                // upstream 50-300 km^2 Step 2B headwater reaches cleanly into `pts[0]`!
                let claim_start = if matches!(start, ReachStart::Headwater) && pts.len() > 4 { 2 } else { 0 };
                for p in &pts[claim_start..] {
                    let qx204 = (p.x102 + 0.5) * 0.5;
                    let qy204 = (p.y102 + 0.5) * 0.5;
                    let claim_r_c = ((1.0 * p.width_m).max(1.8 * mesh204.dx_m)) / mesh204.dx_m;
                    let pad = libm::ceil(claim_r_c + 1.0) as isize;
                    let ix = libm::floor(qx204) as isize - mesh204.i0 as isize;
                    let iy = libm::floor(qy204) as isize - mesh204.j0 as isize;
                    for oy in -pad..=pad {
                        let y = iy + oy;
                        if y < 0 || y >= h204 as isize {
                            continue;
                        }
                        for ox in -pad..=pad {
                            let x = ix + ox;
                            if x < 0 || x >= w204 as isize {
                                continue;
                            }
                            let u = y as usize * w204 + x as usize;
                            if site_lake[u] >= 0 {
                                continue;
                            }
                            let (gx, gy) = mesh204.global_pos(u);
                            let d_m = libm::hypot(gx - qx204, gy - qy204) * mesh204.dx_m;
                            if d_m <= claim_r_c * mesh204.dx_m {
                                let replace = match claimed_by_handed[u] {
                                    None => true,
                                    Some((_, prev_d)) => d_m < prev_d,
                                };
                                if replace {
                                    claimed_by_handed[u] = Some((new_id, d_m));
                                }
                            }
                        }
                    }
                }

                handed_to_reaches.entry(hr.id).or_default().push(new_id);
                reaches.push(RiverReach {
                    id: new_id as u32,
                    start,
                    end,
                    is_lake_outlet: is_lo,
                    has_widened_floor: piece_has_widened_floor,
                    handed_id: Some(hr.id),
                    valley_len_m: valley_len_piece.max(1.0),
                    max_area_m2: max_a,
                    pts,
                });
            }
            // Also claim the pre-bend reference valley centerline `C_0` of the KEPT on-ground pieces of this handed reach
            // using the nearest kept piece's own reach ID (never a distant piece on the other side of a lake!).
            if let Some(rids) = handed_to_reaches.get(&hr.id) {
                let ref_r_m = 2.5 * mesh204.dx_m;
                let pad = libm::ceil(ref_r_m / mesh204.dx_m) as isize + 1;
                let max_snap_d2 = (14.0_f64).powi(2); // 1.4 km max snap from ref point to its active piece
                for &(ref_x102, ref_y102) in &kept_ref_pts {
                    let mut best_rid: Option<(usize, f64)> = None;
                    for &rid in rids {
                        if !reaches[rid].has_widened_floor {
                            continue;
                        }
                        for ps in &reaches[rid].pts {
                            let d2 = (ps.x102 - ref_x102).powi(2) + (ps.y102 - ref_y102).powi(2);
                            if best_rid.is_none_or(|b| d2 < b.1) {
                                best_rid = Some((rid, d2));
                            }
                        }
                    }
                    let Some((near_rid, d2)) = best_rid else {
                        continue;
                    };
                    if d2 > max_snap_d2 {
                        continue;
                    }
                    // Leave Headwater `pts[0]` unclaimed so upstream Step 2B headwaters reach `pts[0]` directly
                    if matches!(reaches[near_rid].start, ReachStart::Headwater) {
                        let p0 = reaches[near_rid].pts[0];
                        if libm::hypot(ref_x102 - p0.x102, ref_y102 - p0.y102) <= 6.0 {
                            continue;
                        }
                    }
                    let qx204 = (ref_x102 + 0.5) * 0.5;
                    let qy204 = (ref_y102 + 0.5) * 0.5;
                    let ix = libm::floor(qx204) as isize - mesh204.i0 as isize;
                    let iy = libm::floor(qy204) as isize - mesh204.j0 as isize;
                    if ix < -pad || iy < -pad || ix >= w204 as isize + pad || iy >= h204 as isize + pad {
                        continue;
                    }
                    for oy in -pad..=pad {
                        let y = iy + oy;
                        if y < 0 || y >= h204 as isize {
                            continue;
                        }
                        for ox in -pad..=pad {
                            let x = ix + ox;
                            if x < 0 || x >= w204 as isize {
                                continue;
                            }
                            let u = y as usize * w204 + x as usize;
                            if site_lake[u] >= 0 || claimed_by_handed[u].is_some() {
                                continue;
                            }
                            let (gx, gy) = mesh204.global_pos(u);
                            let d_m = libm::hypot(gx - qx204, gy - qy204) * mesh204.dx_m;
                            if d_m <= ref_r_m {
                                claimed_by_handed[u] = Some((near_rid, d_m + 500.0));
                            }
                        }
                    }
                }
            }
        }
        // Claim 204 m sites inside every swept meander belt ONLY when an active kept on-ground piece lies nearby,
        // binding each claimed site to its actual nearest kept piece (never a distant split piece!).
        for bs in &hb.belt_segs {
            let Some(rids) = handed_to_reaches.get(&bs.reach_id) else {
                continue;
            };
            let mx102 = 0.5 * (bs.x0 + bs.x1);
            let my102 = 0.5 * (bs.y0 + bs.y1);
            let max_belt_snap_c = bs.hw0_m.max(bs.hw1_m) / cell_m_102 + 8.0;
            let max_belt_snap_d2 = max_belt_snap_c * max_belt_snap_c;
            let mut best_rid: Option<(usize, f64)> = None;
            for &rid in rids {
                if !reaches[rid].has_widened_floor {
                    continue;
                }
                for ps in &reaches[rid].pts {
                    let d2 = (ps.x102 - mx102).powi(2) + (ps.y102 - my102).powi(2);
                    if best_rid.is_none_or(|b| d2 < b.1) {
                        best_rid = Some((rid, d2));
                    }
                }
            }
            let Some((near_rid, d2)) = best_rid else {
                continue;
            };
            if d2 > max_belt_snap_d2 {
                continue;
            }
            if matches!(reaches[near_rid].start, ReachStart::Headwater) {
                let p0 = reaches[near_rid].pts[0];
                if libm::hypot(mx102 - p0.x102, my102 - p0.y102) <= 6.0 {
                    continue;
                }
            }
            let bx0 = (bs.x0 + 0.5) * 0.5;
            let by0 = (bs.y0 + 0.5) * 0.5;
            let bx1 = (bs.x1 + 0.5) * 0.5;
            let by1 = (bs.y1 + 0.5) * 0.5;
            let max_hw_m = bs.hw0_m.max(bs.hw1_m) + 1.5 * mesh204.dx_m;
            let pad = libm::ceil(max_hw_m / mesh204.dx_m) as isize + 1;
            let x_lo = (libm::floor(bx0.min(bx1)) as isize - pad - mesh204.i0 as isize).max(0) as usize;
            let x_hi = (libm::ceil(bx0.max(bx1)) as isize + pad - mesh204.i0 as isize).min(w204 as isize - 1);
            let y_lo = (libm::floor(by0.min(by1)) as isize - pad - mesh204.j0 as isize).max(0) as usize;
            let y_hi = (libm::ceil(by0.max(by1)) as isize + pad - mesh204.j0 as isize).min(h204 as isize - 1);
            if x_hi < x_lo as isize || y_hi < y_lo as isize {
                continue;
            }
            let ex = bx1 - bx0;
            let ey = by1 - by0;
            let len2 = ex * ex + ey * ey;
            for y in y_lo..=(y_hi as usize) {
                for x in x_lo..=(x_hi as usize) {
                    let u = y * w204 + x;
                    if site_lake[u] >= 0 || claimed_by_handed[u].is_some() {
                        continue;
                    }
                    let (gx, gy) = mesh204.global_pos(u);
                    let t = if len2 > 1e-12 {
                        (((gx - bx0) * ex + (gy - by0) * ey) / len2).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let d_m = libm::hypot(gx - (bx0 + t * ex), gy - (by0 + t * ey)) * mesh204.dx_m;
                    let hw_m = bs.hw0_m + t * (bs.hw1_m - bs.hw0_m) + 1.5 * mesh204.dx_m;
                    if d_m <= hw_m {
                        claimed_by_handed[u] = Some((near_rid, d_m + 500.0));
                    }
                }
            }
        }

        // B1.1: Interior open-end continuation for Step 2A handed reaches.
        // If a handed reach stops strictly inside the solved domain (e.g., at a vanished 814 m pre-lake
        // that was filled/removed on 204 m, like M1b (287, 905), or a split piece beyond snap range),
        // continue tracing downstream along the 204 m D8 graph into another handed reach, kept lake,
        // sea level, or solved domain edge, carrying 100% of upstream area & Q and fitting via Rule 30.
        let reaches_ancestor_2a = |rs: &[RiverReach], start: usize, target: usize| -> bool {
            let mut cur = start;
            let mut guard = 0usize;
            while guard < rs.len() {
                guard += 1;
                if cur == target {
                    return true;
                }
                match rs[cur].end {
                    ReachEnd::Join { parent_reach, .. } if parent_reach < rs.len() => cur = parent_reach,
                    _ => break,
                }
            }
            false
        };
        for ri in 0..reaches.len() {
            if !matches!(reaches[ri].end, ReachEnd::SeaOrEdge) || reaches[ri].pts.len() < 2 {
                continue;
            }
            let tail = *reaches[ri].pts.last().unwrap();
            let (valid_end, adj_lake) = is_at_sea_edge_or_lake(
                tail.x102, tail.y102, dom_x0, dom_y0, dom_x1, dom_y1, mesh204, z204_after, &site_lake,
            );
            if let Some(li) = adj_lake {
                reaches[ri].end = ReachEnd::Lake { lake_idx: li, lake_level_m: lakes[li].level_m };
                continue;
            }
            if valid_end {
                continue;
            }
            let qx204 = (tail.x102 + 0.5) * 0.5;
            let qy204 = (tail.y102 + 0.5) * 0.5;
            let Some((start_u, _)) = mesh204.nearest_site_5x5(qx204, qy204) else {
                continue;
            };
            let mut ext_nodes: Vec<usize> = vec![start_u];
            let mut visited: std::collections::HashSet<usize> = std::collections::HashSet::new();
            visited.insert(start_u);
            let mut cur = start_u;
            let mut new_end = ReachEnd::SeaOrEdge;
            let mut join_target: Option<usize> = None;
            let mut guard = 0usize;
            while guard < n {
                guard += 1;
                if let Some((h_rid, _)) = claimed_by_handed[cur] {
                    if h_rid != ri && !reaches_ancestor_2a(&reaches, h_rid, ri) {
                        join_target = Some(h_rid);
                        break;
                    }
                }
                if site_lake[cur] >= 0 {
                    let li = site_lake[cur] as usize;
                    new_end = ReachEnd::Lake { lake_idx: li, lake_level_m: lakes[li].level_m };
                    break;
                }
                if outlet[cur] || recv[cur] < 0 {
                    break;
                }
                let rv = recv[cur] as usize;
                if !visited.insert(rv) {
                    break;
                }
                ext_nodes.push(rv);
                if site_lake[rv] >= 0 {
                    let li = site_lake[rv] as usize;
                    new_end = ReachEnd::Lake { lake_idx: li, lake_level_m: lakes[li].level_m };
                    break;
                }
                if let Some((h_rid, _)) = claimed_by_handed[rv] {
                    if h_rid != ri && !reaches_ancestor_2a(&reaches, h_rid, ri) {
                        join_target = Some(h_rid);
                        break;
                    }
                }
                if outlet[rv] {
                    break;
                }
                cur = rv;
            }
            let mut ext_poly: Vec<(f64, f64, f64, f64)> = Vec::with_capacity(ext_nodes.len() + 2);
            ext_poly.push((tail.x102, tail.y102, tail.area_m2, tail.q_m3s));
            let mut a_run = tail.area_m2;
            let mut q_run = tail.q_m3s;
            let q_per_a = if tail.area_m2 > 1.0e5 {
                (tail.q_m3s / tail.area_m2).clamp(1.0e-9, 5.0e-6)
            } else {
                1.0e-8
            };
            for &u in ext_nodes.iter().skip(1) {
                let (gx, gy) = mesh204.global_pos(u);
                let px = gx * 2.0 - 0.5;
                let py = gy * 2.0 - 0.5;
                let d_cell = mesh204.poly_area_m2(u);
                a_run += d_cell;
                q_run += d_cell * q_per_a;
                ext_poly.push((px, py, a_run, q_run));
            }
            if let Some(h_rid) = join_target {
                let p_pts = &reaches[h_rid].pts;
                let last_e = *ext_poly.last().unwrap();
                let mut best_j = 0usize;
                let mut best_d2 = f64::INFINITY;
                for (j, ps) in p_pts.iter().enumerate() {
                    let d2 = (ps.x102 - last_e.0).powi(2) + (ps.y102 - last_e.1).powi(2);
                    if d2 < best_d2 {
                        best_d2 = d2;
                        best_j = j;
                    }
                }
                let jp = p_pts[best_j];
                if let Some(last_p) = ext_poly.last_mut() {
                    last_p.0 = jp.x102;
                    last_p.1 = jp.y102;
                }
                new_end = ReachEnd::Join { parent_reach: h_rid, parent_pt: best_j };
            }
            if ext_poly.len() >= 2 {
                // Smooth 204 m D8 jitter (endpoints pinned), resample, and fit via Rule 30
                let mut prev = ext_poly.clone();
                for _ in 0..4 {
                    prev.copy_from_slice(&ext_poly);
                    for i in 1..(ext_poly.len() - 1) {
                        ext_poly[i].0 = 0.25 * prev[i - 1].0 + 0.5 * prev[i].0 + 0.25 * prev[i + 1].0;
                        ext_poly[i].1 = 0.25 * prev[i - 1].1 + 0.5 * prev[i].1 + 0.25 * prev[i + 1].1;
                    }
                }
                let mut ext_pts = resample_polyline(&ext_poly, 0.5, cell_m_102);
                if ext_pts.len() >= 2 {
                    smooth_samples_by_width(&mut ext_pts, cell_m_102, 120.0, 1.5);
                    let (fs, fm, fc) = fit_reach_to_valley(
                        &mut ext_pts,
                        mesh204,
                        &z204_f32,
                        &site_lake,
                        cell_m_102,
                        params.river_fit_max_shift_m,
                    );
                    fit_sum_m += fs;
                    fit_cnt += fc;
                    if fm > fit_max_m {
                        fit_max_m = fm;
                    }
                    relax_tight_bends_samples(&mut ext_pts, cell_m_102, 2.15, 10);
                    let ext_len_m = ext_pts.last().map_or(0.0, |p| p.s_m);
                    // Claim newly extended 204 m sites for `ri` so Step 2B joins cleanly onto the continuation
                    for p in &ext_pts[1..] {
                        let qx = (p.x102 + 0.5) * 0.5;
                        let qy = (p.y102 + 0.5) * 0.5;
                        let claim_r_c = ((1.0 * p.width_m).max(1.8 * mesh204.dx_m)) / mesh204.dx_m;
                        let pad = libm::ceil(claim_r_c + 1.0) as isize;
                        let ix = libm::floor(qx) as isize - mesh204.i0 as isize;
                        let iy = libm::floor(qy) as isize - mesh204.j0 as isize;
                        for oy in -pad..=pad {
                            let y = iy + oy;
                            if y < 0 || y >= h204 as isize {
                                continue;
                            }
                            for ox in -pad..=pad {
                                let x = ix + ox;
                                if x < 0 || x >= w204 as isize {
                                    continue;
                                }
                                let u = y as usize * w204 + x as usize;
                                if site_lake[u] >= 0 || claimed_by_handed[u].is_some() {
                                    continue;
                                }
                                let (gx, gy) = mesh204.global_pos(u);
                                let d_m = libm::hypot(gx - qx, gy - qy) * mesh204.dx_m;
                                if d_m <= claim_r_c * mesh204.dx_m {
                                    claimed_by_handed[u] = Some((ri, d_m));
                                }
                            }
                        }
                    }
                    reaches[ri].pts.extend_from_slice(&ext_pts[1..]);
                    recompute_arc_len(&mut reaches[ri].pts, cell_m_102);
                    // Rule 31 bank-to-bank self-contact cleanup after appending the continuation
                    {
                        let rpts = &mut reaches[ri].pts;
                        let mut si = 0usize;
                        while si + 6 < rpts.len() {
                            let mut sj = None;
                            for j in (si + 6)..rpts.len() {
                                let w_max = rpts[si].width_m.max(rpts[j].width_m);
                                let thresh = params.bend_cutoff_bank_w * w_max;
                                if rpts[j].s_m - rpts[si].s_m > 4.5 * w_max {
                                    let d_center = libm::hypot(rpts[j].x102 - rpts[si].x102, rpts[j].y102 - rpts[si].y102) * cell_m_102;
                                    if d_center - 0.5 * (rpts[si].width_m + rpts[j].width_m) < thresh {
                                        sj = Some(j);
                                        break;
                                    }
                                }
                            }
                            if let Some(j) = sj {
                                rpts.drain((si + 1)..j);
                                recompute_arc_len(rpts, cell_m_102);
                                rpts[si].near_cutoff = true;
                            } else {
                                si += 1;
                            }
                        }
                    }
                    reaches[ri].valley_len_m += ext_len_m;
                    reaches[ri].end = new_end;
                    let new_tail = *reaches[ri].pts.last().unwrap();
                    reaches[ri].max_area_m2 = reaches[ri].max_area_m2.max(new_tail.area_m2);
                    println!(
                        "    [B1 EXTEND] rid={} (handed={:?}) from ({:.1},{:.1}) +{:.2}km -> ({:.1},{:.1}) end={:?}",
                        ri,
                        reaches[ri].handed_id,
                        tail.x102,
                        tail.y102,
                        ext_len_m * 1e-3,
                        new_tail.x102,
                        new_tail.y102,
                        new_end
                    );
                }
            }
        }
    }

    // Rule 14: never trace a duplicate 204 m outlet for an open lake whose outlet was already handed over cleanly
    lake_outlet_start.retain(|_, &mut (li, _)| !handed_claimed_open_outlet[li]);

    // Step 2B flow isolation: once Step 2A claims handed-over trunk sites, treat claimed sites as sinks
    // for Step 2B's 204 m area/Q accumulation so stray 204 m D8 paths wandering outside a claimed strip
    // on flat filled basins can NEVER inherit the handed trunk's discharge and spawn phantom wide arms!
    if handed.is_some() {
        area_m2.fill(0.0);
        q_m3s.fill(0.0);
        on_open_outlet.fill(false);
        for i in 0..n {
            if !outlet[i] && site_lake[i] < 0 {
                let a = mesh204.poly_area_m2(i);
                area_m2[i] = a;
                q_m3s[i] = a * runoff_204_m_s[i];
                // Only keep outer-edge inflows on sites that are NOT near/claimed by a handed trunk
                if claimed_by_handed[i].is_none() {
                    let (gx, gy) = mesh204.global_pos(i);
                    let mut near_handed = false;
                    let ix = (i % w204) as isize;
                    let iy = (i / w204) as isize;
                    let sr: isize = 3;
                    let sr_f = sr as f64 + 0.5;
                    'chk_nh: for oy in -sr..=sr {
                        let ny = iy + oy;
                        if ny < 0 || ny >= h204 as isize {
                            continue;
                        }
                        for ox in -sr..=sr {
                            let nx = ix + ox;
                            if nx < 0 || nx >= w204 as isize {
                                continue;
                            }
                            if claimed_by_handed[ny as usize * w204 + nx as usize].is_some() {
                                let (hx, hy) = mesh204.global_pos(ny as usize * w204 + nx as usize);
                                if libm::hypot(hx - gx, hy - gy) <= sr_f {
                                    near_handed = true;
                                    break 'chk_nh;
                                }
                            }
                        }
                    }
                    if !near_handed {
                        area_m2[i] += seed_area_204[i];
                        q_m3s[i] += seed_q_204[i];
                    }
                }
            }
        }
        for (&su, &(li, _)) in &lake_outlet_start {
            let lk = &lakes[li];
            area_m2[su] += lk.upstream_area_km2 * 1.0e6;
            q_m3s[su] += lk.q_out_m3s.max(0.5);
            on_open_outlet[su] = true;
        }
        let mut indeg2 = vec![0u32; n];
        for u in 0..n {
            if !outlet[u] && recv[u] >= 0 && claimed_by_handed[u].is_none() {
                indeg2[recv[u] as usize] += 1;
            }
        }
        let mut kq2: VecDeque<usize> = VecDeque::new();
        for u in 0..n {
            if !outlet[u] && claimed_by_handed[u].is_none() && indeg2[u] == 0 {
                kq2.push_back(u);
            }
        }
        while let Some(u) = kq2.pop_front() {
            let r = recv[u];
            if r >= 0 {
                let rv = r as usize;
                area_m2[rv] += area_m2[u];
                q_m3s[rv] += q_m3s[u];
                if on_open_outlet[u] {
                    on_open_outlet[rv] = true;
                }
                if indeg2[rv] > 0 {
                    indeg2[rv] -= 1;
                    if indeg2[rv] == 0 && !outlet[rv] && claimed_by_handed[rv].is_none() {
                        kq2.push_back(rv);
                    }
                }
            }
        }
        for i in 0..n {
            is_river[i] = !outlet[i] && recv[i] >= 0 && (area_m2[i] >= min_area_m2 || on_open_outlet[i]);
        }
    }

    // 2B. Horton/trunk reach decomposition for remaining unclaimed 204 m streams (50-300 km^2 tributaries & open-lake outlets)
    //     Sites already claimed by a handed-over trunk are skipped as trunk nodes; tributaries hitting them join cleanly!
    let is_traced_204 = |u: usize| -> bool {
        is_river[u] && (claimed_by_handed[u].is_none() || lake_outlet_start.contains_key(&u))
    };

    let mut main_up: Vec<Option<usize>> = vec![None; n];
    for u in 0..n {
        if !is_traced_204(u) {
            continue;
        }
        let rv = recv[u] as usize;
        if !is_traced_204(rv) || lake_outlet_start.contains_key(&rv) {
            continue;
        }
        let replace = match main_up[rv] {
            None => true,
            Some(prev) => area_m2[u] > area_m2[prev] || (area_m2[u] == area_m2[prev] && u < prev),
        };
        if replace {
            main_up[rv] = Some(u);
        }
    }

    struct RawReach {
        nodes: Vec<usize>,
        start: ReachStart,
        end_node: usize,
        end_lake: Option<(usize, f64)>,
        end_handed: Option<usize>,
        /// True when `nodes.last()` is a parent trunk / lake / handed site whose area/Q MUST NOT
        /// be copied onto this tributary (Rule 31 / A1).
        last_is_external_join: bool,
        is_lake_outlet: bool,
        max_area_m2: f64,
    }
    let mut raw_reaches: Vec<RawReach> = Vec::new();
    let mut node_to_reach: Vec<Option<(usize, usize)>> = vec![None; n];

    for u in 0..n {
        if !is_traced_204(u) || main_up[u].is_some() {
            continue;
        }
        let start = if let Some(&(li, lvl)) = lake_outlet_start.get(&u) {
            ReachStart::LakeOutlet { lake_idx: li, lake_level_m: lvl }
        } else if seed_area_204[u] >= min_area_m2 * 0.5 {
            ReachStart::EdgeInflow
        } else {
            ReachStart::Headwater
        };
        let mut nodes = Vec::new();
        let mut cur = u;
        let mut is_lo = on_open_outlet[u];
        let mut max_a = area_m2[u];
        let mut end_node = u;
        let mut end_lake = None;
        let mut end_handed = None;
        let mut last_is_external_join = false;

        let rid = raw_reaches.len();
        let mut guard = 0usize;
        while guard < n {
            guard += 1;
            node_to_reach[cur] = Some((rid, nodes.len()));
            nodes.push(cur);
            if area_m2[cur] > max_a {
                max_a = area_m2[cur];
            }
            if on_open_outlet[cur] {
                is_lo = true;
            }
            let r = recv[cur];
            if r < 0 {
                end_node = cur;
                break;
            }
            let rv = r as usize;
            if site_lake[rv] >= 0 {
                let li = site_lake[rv] as usize;
                nodes.push(rv);
                end_node = rv;
                end_lake = Some((li, lakes[li].level_m));
                last_is_external_join = true;
                break;
            }
            if let Some((h_rid, _)) = claimed_by_handed[rv] {
                // Step cleanly into the handed-over trunk and join it!
                nodes.push(rv);
                end_node = rv;
                end_handed = Some(h_rid);
                last_is_external_join = true;
                break;
            }
            if outlet[rv] || !is_traced_204(rv) {
                nodes.push(rv);
                end_node = rv;
                last_is_external_join = !is_traced_204(rv);
                break;
            }
            if main_up[rv] != Some(cur) {
                nodes.push(rv);
                end_node = rv;
                last_is_external_join = true;
                break;
            }
            cur = rv;
        }
        if nodes.len() >= 2 {
            raw_reaches.push(RawReach {
                nodes,
                start,
                end_node,
                end_lake,
                end_handed,
                last_is_external_join,
                is_lake_outlet: is_lo,
                max_area_m2: max_a,
            });
        }
    }

    // Build parent links and topological downstream-to-upstream order for 204 m-traced reaches
    let nr = raw_reaches.len();
    let mut parent_of: Vec<Option<usize>> = vec![None; nr];
    for (ri, rr) in raw_reaches.iter().enumerate() {
        if rr.end_lake.is_none() && rr.end_handed.is_none() {
            if let Some((pri, _)) = node_to_reach[rr.end_node] {
                if pri != ri {
                    parent_of[ri] = Some(pri);
                }
            }
        }
    }
    let mut depth = vec![0usize; nr];
    for ri in 0..nr {
        let mut d = 0usize;
        let mut c = parent_of[ri];
        while let Some(p) = c {
            d += 1;
            if d > nr {
                break;
            }
            c = parent_of[p];
        }
        depth[ri] = d;
    }
    let mut order_reaches: Vec<usize> = (0..nr).collect();
    order_reaches.sort_by(|&a, &b| {
        depth[a]
            .cmp(&depth[b])
            .then_with(|| raw_reaches[b].max_area_m2.total_cmp(&raw_reaches[a].max_area_m2))
            .then_with(|| a.cmp(&b))
    });

    // 3. Smooth 204 m polylines (width-scaled!), resample at ~51 m, and run Rule 30 Valley-Bottom Fit
    let mut old_to_new: Vec<Option<usize>> = vec![None; nr];

    for &ri in &order_reaches {
        let rr = &raw_reaches[ri];
        let mut poly: Vec<(f64, f64, f64, f64)> = Vec::with_capacity(rr.nodes.len() + 1);

        if let ReachStart::LakeOutlet { lake_idx, .. } = rr.start {
            let lk = &lakes[lake_idx];
            let sx102 = lk.spill_pos.0 * 2.0 - 0.5;
            let sy102 = lk.spill_pos.1 * 2.0 - 0.5;
            let first = rr.nodes[0];
            let (fx, fy) = mesh204.global_pos(first);
            let fx102 = fx * 2.0 - 0.5;
            let fy102 = fy * 2.0 - 0.5;
            if libm::hypot(fx102 - sx102, fy102 - sy102) > 0.25 {
                poly.push((sx102, sy102, area_m2[first], q_m3s[first]));
            }
        }
        let n_rn = rr.nodes.len();
        for (ni, &u) in rr.nodes.iter().enumerate() {
            let (gx, gy) = mesh204.global_pos(u);
            // Rule 31 / A1: never copy parent trunk's area_m2[rv]/q_m3s[rv] onto the tributary's final point!
            let src_u = if ni + 1 == n_rn && rr.last_is_external_join && n_rn >= 2 {
                rr.nodes[ni - 1]
            } else {
                u
            };
            poly.push((gx * 2.0 - 0.5, gy * 2.0 - 0.5, area_m2[src_u], q_m3s[src_u]));
        }

        // Smooth 204 m Voronoi jitter with 4 Jacobi passes (endpoints pinned!)
        let mut prev = poly.clone();
        for _ in 0..4 {
            prev.copy_from_slice(&poly);
            for i in 1..(poly.len() - 1) {
                poly[i].0 = 0.25 * prev[i - 1].0 + 0.5 * prev[i].0 + 0.25 * prev[i + 1].0;
                poly[i].1 = 0.25 * prev[i - 1].1 + 0.5 * prev[i].1 + 0.25 * prev[i + 1].1;
            }
        }

        // Snap final endpoint to parent reach (either handed-over trunk or already-fitted 204 m parent)
        let mut end = if let Some((li, lvl)) = rr.end_lake {
            ReachEnd::Lake { lake_idx: li, lake_level_m: lvl }
        } else {
            ReachEnd::SeaOrEdge
        };
        let parent_target = rr.end_handed.or_else(|| parent_of[ri].and_then(|po| old_to_new[po]));
        if let Some(pri_new) = parent_target {
            let p_pts = &reaches[pri_new].pts;
            let last = *poly.last().unwrap();
            let mut best_j = 0usize;
            let mut best_d2 = f64::INFINITY;
            for (j, ps) in p_pts.iter().enumerate() {
                let d2 = (ps.x102 - last.0).powi(2) + (ps.y102 - last.1).powi(2);
                if d2 < best_d2 {
                    best_d2 = d2;
                    best_j = j;
                }
            }
            let jp = p_pts[best_j];
            if let Some(tail) = poly.last_mut() {
                tail.0 = jp.x102;
                tail.1 = jp.y102;
            }
            end = ReachEnd::Join { parent_reach: pri_new, parent_pt: best_j };
        }

        let mut pts = resample_polyline(&poly, 0.5, cell_m_102);
        if pts.len() < 2 {
            continue;
        }
        // Width-scaled smoothing before fit (Watch #1: smoothing grows with river width)
        smooth_samples_by_width(&mut pts, cell_m_102, 130.0, 2.0);
        let valley_len_m = pts.last().map_or(1.0, |p| p.s_m).max(1.0);

        // Rule 30 Fit into lowest valley line (shift <= 460 m, |d(shift)| <= ds)
        let (fs, fm, fc) = fit_reach_to_valley(
            &mut pts,
            mesh204,
            &z204_f32,
            &site_lake,
            cell_m_102,
            params.river_fit_max_shift_m,
        );
        fit_sum_m += fs;
        fit_cnt += fc;
        if fm > fit_max_m {
            fit_max_m = fm;
        }
        relax_tight_bends_samples(&mut pts, cell_m_102, 2.15, 10);

        // Rule 31: trim tributary where its bank first meets its parent reach's bank (checked after fit!)
        if let ReachEnd::Join { parent_reach, mut parent_pt } = end {
            let p_pts = &reaches[parent_reach].pts;
            let mut hit: Option<(usize, usize)> = None;
            let search_start = pts.len().saturating_sub(24).max(1);
            'outer: for i in search_start..pts.len() {
                let s = pts[i];
                for (j, ps) in p_pts.iter().enumerate() {
                    let d_m = libm::hypot(s.x102 - ps.x102, s.y102 - ps.y102) * cell_m_102;
                    if d_m <= 0.5 * (s.width_m + ps.width_m) {
                        hit = Some((i, j));
                        break 'outer;
                    }
                }
            }
            if let Some((i_hit, j_hit)) = hit {
                pts.truncate(i_hit + 1);
                let jp = p_pts[j_hit];
                if let Some(last) = pts.last_mut() {
                    last.x102 = jp.x102;
                    last.y102 = jp.y102;
                }
                parent_pt = j_hit;
                recompute_arc_len(&mut pts, cell_m_102);
            }
            end = ReachEnd::Join { parent_reach, parent_pt };
        }
        if pts.len() < 2 {
            continue;
        }

        // Rule 31 bank-to-bank self-contact shortcut (< 1.3 * W between banks)
        let mut i = 0usize;
        while i + 6 < pts.len() {
            let mut shortcut_j = None;
            for j in (i + 6)..pts.len() {
                let w_max = pts[i].width_m.max(pts[j].width_m);
                let thresh = params.bend_cutoff_bank_w * w_max;
                if pts[j].s_m - pts[i].s_m > 4.5 * w_max {
                    let d_center = libm::hypot(pts[j].x102 - pts[i].x102, pts[j].y102 - pts[i].y102) * cell_m_102;
                    let d_banks = d_center - 0.5 * (pts[i].width_m + pts[j].width_m);
                    if d_banks < thresh {
                        shortcut_j = Some(j);
                        break;
                    }
                }
            }
            if let Some(j) = shortcut_j {
                pts.drain((i + 1)..j);
                recompute_arc_len(&mut pts, cell_m_102);
                pts[i].near_cutoff = true;
            } else {
                i += 1;
            }
        }

        let new_id = reaches.len();
        old_to_new[ri] = Some(new_id);
        reaches.push(RiverReach {
            id: new_id as u32,
            start: rr.start,
            end,
            is_lake_outlet: rr.is_lake_outlet,
            has_widened_floor: false,
            handed_id: None,
            valley_len_m,
            max_area_m2: rr.max_area_m2,
            pts,
        });
    }

    // 3B. Rule 31 / A1: if an interior `Headwater` handed reach (>= 300 km^2) receives its true
    //     Step 2B upstream headwater slightly downstream of `pts[0]` (within 1.5 km), trim the
    //     un-fed upstream stub `pts[0..join_pt]` so the handed reach begins cleanly at its inflow.
    let n_all = reaches.len();
    let mut best_head_join: Vec<Option<(usize, f64)>> = vec![None; n_all];
    for r in &reaches {
        if let ReachEnd::Join { parent_reach, parent_pt } = r.end {
            if parent_reach < n_all
                && reaches[parent_reach].handed_id.is_some()
                && matches!(reaches[parent_reach].start, ReachStart::Headwater)
                && parent_pt > 0
                && parent_pt <= 64
                && parent_pt + 2 < reaches[parent_reach].pts.len()
            {
                let a_in = r.pts.last().map_or(0.0, |p| p.area_m2);
                let replace = match best_head_join[parent_reach] {
                    None => true,
                    Some((prev_pt, prev_a)) => {
                        a_in > prev_a || ((a_in - prev_a).abs() < 1.0 && parent_pt < prev_pt)
                    }
                };
                if replace {
                    best_head_join[parent_reach] = Some((parent_pt, a_in));
                }
            }
        }
    }
    for pri in 0..n_all {
        if let Some((trim_pt, a_in)) = best_head_join[pri] {
            // Only trim when there is not already an earlier inflow at `pts[0..2]`
            let has_earlier_inflow = reaches.iter().any(|r| {
                matches!(r.end, ReachEnd::Join { parent_reach, parent_pt } if parent_reach == pri && parent_pt <= 2)
            });
            if !has_earlier_inflow && a_in >= 0.35 * reaches[pri].pts[0].area_m2 {
                reaches[pri].pts.drain(0..trim_pt);
                recompute_arc_len(&mut reaches[pri].pts, cell_m_102);
                for r in &mut reaches {
                    if let ReachEnd::Join { parent_reach, parent_pt } = &mut r.end {
                        if *parent_reach == pri {
                            *parent_pt = parent_pt.saturating_sub(trim_pt);
                        }
                    }
                }
            }
        }
    }

    // Precompute 814 m kept-lake and Closed/Dry consumed-area masks for Step 3C, B1.3 & B1.4 audits
    let (mesh814, pos_smooth_814, recv_814, geo_area_814, pre_lakes_814) = coarse_814;
    let (in_any_lake_814, in_closed_dry_814, consumed_814, eff_area_814) =
        compute_814_lake_masks(mesh814, recv_814, geo_area_814, pre_lakes_814, mesh204, &site_lake, lakes);

    // 3C. B1.4: If an interior `ReachStart::Headwater` handed reach starts >= 250 km^2 without a Step 2B
    //     start feeder AND is NOT below a Closed/Dry lake (e.g. a real 300..385 km^2 814 m river start whose
    //     <300 km^2 upstream headwater was un-traced on 204 m), trace its missing 50..300 km^2 upstream
    //     headwater reach(es) on `mesh814` (stopping at <50 km^2, kept lake, or 204 m domain edge), fit via
    //     Rule 30 into the 204 m valley, and attach cleanly at `pts[0]` before Step 4 crossing cleanup!
    let mut below_cd_by_walk: std::collections::HashSet<usize> = std::collections::HashSet::new();
    {
        let mut unfed_starts: Vec<usize> = Vec::new();
        for ri in 0..reaches.len() {
            if !matches!(reaches[ri].start, ReachStart::Headwater) || reaches[ri].pts.len() < 2 {
                continue;
            }
            let p0 = reaches[ri].pts[0];
            if p0.area_m2 < 250.0e6 {
                continue;
            }
            let at_edge = p0.x102 <= dom_x0 + 10.0
                || p0.x102 >= dom_x1 - 10.0
                || p0.y102 <= dom_y0 + 10.0
                || p0.y102 >= dom_y1 - 10.0;
            if at_edge {
                continue;
            }
            let has_feeder = reaches.iter().any(|r| {
                matches!(r.end, ReachEnd::Join { parent_reach, parent_pt } if parent_reach == ri && parent_pt <= 2)
            });
            if has_feeder {
                continue;
            }
            let qx8 = (p0.x102 + 0.5) / 8.0;
            let qy8 = (p0.y102 + 0.5) / 8.0;
            let mut below_cd = false;
            if let Some((u8, _)) = mesh814.nearest_site_5x5(qx8, qy8) {
                if in_closed_dry_814[u8] || consumed_814[u8] >= 100.0e6 {
                    below_cd = true;
                } else {
                    mesh814.for_each_neighbor(u8, |v8, _| {
                        if in_closed_dry_814[v8] || consumed_814[v8] >= 100.0e6 {
                            below_cd = true;
                        }
                    });
                }
            }
            if !below_cd {
                unfed_starts.push(ri);
            }
        }
        if !unfed_starts.is_empty() {
            let n8 = mesh814.len();
            let mut up_814: Vec<Vec<usize>> = vec![Vec::new(); n8];
            for u8 in 0..n8 {
                let r = recv_814[u8];
                if r >= 0 && (r as usize) < n8 {
                    up_814[r as usize].push(u8);
                }
            }
            let mut visited_814: std::collections::HashSet<usize> = std::collections::HashSet::new();
            for &target_ri in &unfed_starts {
                let p0 = reaches[target_ri].pts[0];
                let q_per_a = if p0.area_m2 > 1.0e5 {
                    (p0.q_m3s / p0.area_m2).clamp(1.0e-9, 5.0e-6)
                } else {
                    1.0e-8
                };
                let qx8 = (p0.x102 + 0.5) / 8.0;
                let qy8 = (p0.y102 + 0.5) / 8.0;
                // Find the 814 m site closest to `(qx8, qy8)` in `pos_smooth_814` whose area matches `p0.area_m2`
                // (using a 7x7 grid search so smooth_courses shifts up to 1.8 cells still locate the exact start site).
                let ix8 = libm::floor(qx8) as isize - mesh814.i0 as isize;
                let iy8 = libm::floor(qy8) as isize - mesh814.j0 as isize;
                let mut best_u8: Option<(usize, f64)> = None;
                for oy in -3..=3 {
                    let y = iy8 + oy;
                    if y < 0 || y >= mesh814.h as isize {
                        continue;
                    }
                    for ox in -3..=3 {
                        let x = ix8 + ox;
                        if x < 0 || x >= mesh814.w as isize {
                            continue;
                        }
                        let v8 = y as usize * mesh814.w + x as usize;
                        if geo_area_814[v8] < 150.0e6 {
                            continue;
                        }
                        let (sx, sy) = if v8 < pos_smooth_814.len() {
                            pos_smooth_814[v8]
                        } else {
                            mesh814.global_pos(v8)
                        };
                        let d = libm::hypot(sx - qx8, sy - qy8);
                        if d <= 3.0 {
                            let score = d + 0.8 * ((geo_area_814[v8] - p0.area_m2).abs() / p0.area_m2.max(1.0));
                            if best_u8.is_none_or(|b| score < b.1) {
                                best_u8 = Some((v8, score));
                            }
                        }
                    }
                }
                let Some((start_u8, _)) = best_u8 else {
                    continue;
                };
                if in_closed_dry_814[start_u8] || consumed_814[start_u8] >= 100.0e6 {
                    below_cd_by_walk.insert(target_ri);
                    continue;
                }
                // Queue of upstream headwater branches to trace: `(start_u8, parent_reach, parent_pt, target_x102, target_y102, depth)`
                let mut branch_q: VecDeque<(usize, usize, usize, f64, f64, usize)> = VecDeque::new();
                branch_q.push_back((start_u8, target_ri, 0, p0.x102, p0.y102, 0));
                visited_814.insert(start_u8);
                while let Some((b_start, par_ri, par_pt, tx102, ty102, b_depth)) = branch_q.pop_front() {
                    if b_depth > 4 {
                        continue;
                    }
                    let mut chain: Vec<usize> = vec![b_start];
                    let mut side_branches: Vec<(usize, usize)> = Vec::new(); // (chain_idx, side_u8)
                    let mut cur = b_start;
                    let mut f_start = ReachStart::Headwater;
                    let mut hit_cd_immediately = false;
                    let mut guard = 0usize;
                    while guard < 1024 {
                        guard += 1;
                        let mut ups: Vec<(f64, usize)> = up_814[cur]
                            .iter()
                            .copied()
                            .filter(|&u| !visited_814.contains(&u) && geo_area_814[u] >= 50.0e6)
                            .map(|u| (geo_area_814[u], u))
                            .collect();
                        ups.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
                        let Some(&(_, main_u)) = ups.first() else {
                            break;
                        };
                        for &(_, side_u) in ups.iter().skip(1) {
                            if visited_814.insert(side_u) {
                                side_branches.push((chain.len() - 1, side_u));
                            }
                        }
                        if in_closed_dry_814[main_u] || consumed_814[main_u] >= 100.0e6 {
                            if chain.len() <= 3 && b_depth == 0 {
                                hit_cd_immediately = true;
                            }
                            break;
                        }
                        let (x8, y8) = if main_u < pos_smooth_814.len() {
                            pos_smooth_814[main_u]
                        } else {
                            mesh814.global_pos(main_u)
                        };
                        let x102 = x8 * 8.0 - 0.5;
                        let y102 = y8 * 8.0 - 0.5;
                        // Stop cleanly if we enter a kept 204 m lake
                        if let Some((u204, _)) = mesh204.nearest_site_5x5((x102 + 0.5) * 0.5, (y102 + 0.5) * 0.5) {
                            let li = site_lake[u204];
                            if li >= 0 {
                                let lk = &lakes[li as usize];
                                if lk.state != LakeState::Open {
                                    if chain.len() <= 3 && b_depth == 0 {
                                        hit_cd_immediately = true;
                                    }
                                    break;
                                } else {
                                    f_start = ReachStart::LakeOutlet {
                                        lake_idx: li as usize,
                                        lake_level_m: lk.level_m,
                                    };
                                    visited_814.insert(main_u);
                                    chain.push(main_u);
                                    break;
                                }
                            }
                        }
                        visited_814.insert(main_u);
                        chain.push(main_u);
                        if x102 <= dom_x0 + 4.5
                            || x102 >= dom_x1 - 4.5
                            || y102 <= dom_y0 + 4.5
                            || y102 >= dom_y1 - 4.5
                        {
                            f_start = ReachStart::EdgeInflow;
                            break;
                        }
                        cur = main_u;
                    }
                    if hit_cd_immediately {
                        below_cd_by_walk.insert(target_ri);
                        continue;
                    }
                    if chain.len() < 2 {
                        continue;
                    }
                    // Build upstream-to-downstream polyline ending at `(tx102, ty102)`
                    chain.reverse();
                    let mut poly: Vec<(f64, f64, f64, f64)> = Vec::with_capacity(chain.len() + 1);
                    let mut a_run = 0.0f64;
                    for &u8 in &chain {
                        let (x8, y8) = if u8 < pos_smooth_814.len() {
                            pos_smooth_814[u8]
                        } else {
                            mesh814.global_pos(u8)
                        };
                        let x102 = (x8 * 8.0 - 0.5).clamp(dom_x0 + 1.5, dom_x1 - 1.5);
                        let y102 = (y8 * 8.0 - 0.5).clamp(dom_y0 + 1.5, dom_y1 - 1.5);
                        a_run = a_run.max(geo_area_814[u8]);
                        poly.push((x102, y102, a_run, a_run * q_per_a));
                    }
                    if let Some(lp) = poly.last_mut() {
                        lp.0 = tx102;
                        lp.1 = ty102;
                    }
                    if matches!(f_start, ReachStart::Headwater) {
                        let fp = poly[0];
                        if fp.0 <= dom_x0 + 8.0
                            || fp.0 >= dom_x1 - 8.0
                            || fp.1 <= dom_y0 + 8.0
                            || fp.1 >= dom_y1 - 8.0
                        {
                            f_start = ReachStart::EdgeInflow;
                        }
                    }
                    let mut pts = resample_polyline(&poly, 0.5, cell_m_102);
                    if pts.len() < 2 {
                        continue;
                    }
                    smooth_samples_by_width(&mut pts, cell_m_102, 130.0, 2.0);
                    let (fs, fm, fc) = fit_reach_to_valley(
                        &mut pts,
                        mesh204,
                        &z204_f32,
                        &site_lake,
                        cell_m_102,
                        params.river_fit_max_shift_m,
                    );
                    fit_sum_m += fs;
                    fit_cnt += fc;
                    if fm > fit_max_m {
                        fit_max_m = fm;
                    }
                    relax_tight_bends_samples(&mut pts, cell_m_102, 2.15, 10);
                    if let Some(lp) = pts.last_mut() {
                        lp.x102 = tx102;
                        lp.y102 = ty102;
                    }
                    recompute_arc_len(&mut pts, cell_m_102);
                    let fid = reaches.len();
                    let f_len = pts.last().map_or(1.0, |p| p.s_m).max(1.0);
                    let f_max_a = pts.iter().map(|p| p.area_m2).fold(0.0f64, f64::max);
                    let is_lo = matches!(f_start, ReachStart::LakeOutlet { .. });
                    // Queue any side branches attached along `chain` (now reversed)
                    let clen = chain.len();
                    for (orig_ci, side_u) in side_branches {
                        let rev_ci = clen - 1 - orig_ci;
                        let (sx8, sy8) = if chain[rev_ci] < pos_smooth_814.len() {
                            pos_smooth_814[chain[rev_ci]]
                        } else {
                            mesh814.global_pos(chain[rev_ci])
                        };
                        let sx102 = sx8 * 8.0 - 0.5;
                        let sy102 = sy8 * 8.0 - 0.5;
                        let mut bj = 0usize;
                        let mut bd2 = f64::INFINITY;
                        for (j, ps) in pts.iter().enumerate() {
                            let d2 = (ps.x102 - sx102).powi(2) + (ps.y102 - sy102).powi(2);
                            if d2 < bd2 {
                                bd2 = d2;
                                bj = j;
                            }
                        }
                        branch_q.push_back((side_u, fid, bj, pts[bj].x102, pts[bj].y102, b_depth + 1));
                    }
                    reaches.push(RiverReach {
                        id: fid as u32,
                        start: f_start,
                        end: ReachEnd::Join { parent_reach: par_ri, parent_pt: par_pt },
                        is_lake_outlet: is_lo,
                        has_widened_floor: false,
                        handed_id: None,
                        valley_len_m: f_len,
                        max_area_m2: f_max_a,
                        pts,
                    });
                }
            }
        }
    }

    // Helper: compute reach AABB and 16-segment chunk AABBs for fast O(N) intersection checks
    let build_bbox = |pts: &[RiverSample]| -> ([f64; 4], Vec<[f64; 4]>) {
        let mut rbox = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        let n_seg = pts.len().saturating_sub(1);
        let n_chk = n_seg.div_ceil(16);
        let mut cboxes = Vec::with_capacity(n_chk);
        for c in 0..n_chk {
            let s0 = c * 16;
            let s1 = ((c + 1) * 16).min(n_seg);
            let mut cb = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
            for i in s0..=s1 {
                let p = pts[i];
                if p.x102 < cb[0] { cb[0] = p.x102; }
                if p.y102 < cb[1] { cb[1] = p.y102; }
                if p.x102 > cb[2] { cb[2] = p.x102; }
                if p.y102 > cb[3] { cb[3] = p.y102; }
            }
            if cb[0] < rbox[0] { rbox[0] = cb[0]; }
            if cb[1] < rbox[1] { rbox[1] = cb[1]; }
            if cb[2] > rbox[2] { rbox[2] = cb[2]; }
            if cb[3] > rbox[3] { rbox[3] = cb[3]; }
            cboxes.push(cb);
        }
        (rbox, cboxes)
    };
    let aabb_overlap = |a: &[f64; 4], b: &[f64; 4]| -> bool {
        a[2] >= b[0] && a[0] <= b[2] && a[3] >= b[1] && a[1] <= b[3]
    };

    // 4. Rule 31 / W9: eliminate any residual cross-reach crossing by snapping the SMALLER reach to the LARGER
    //    at the crossing point (never snap a larger/lower river up onto a smaller/higher handed tributary!).
    let n_final = reaches.len();
    let mut r_boxes: Vec<[f64; 4]> = Vec::with_capacity(n_final);
    let mut c_boxes: Vec<Vec<[f64; 4]>> = Vec::with_capacity(n_final);
    for r in &reaches {
        let (rb, cb) = build_bbox(&r.pts);
        r_boxes.push(rb);
        c_boxes.push(cb);
    }
    let reaches_ancestor = |reaches_slice: &[RiverReach], start: usize, target: usize| -> bool {
        let mut cur = start;
        let mut guard = 0usize;
        while guard < reaches_slice.len() {
            guard += 1;
            if cur == target {
                return true;
            }
            match reaches_slice[cur].end {
                ReachEnd::Join { parent_reach, .. } if parent_reach < reaches_slice.len() => {
                    cur = parent_reach;
                }
                _ => break,
            }
        }
        false
    };
    for _pass in 0..8 {
        let mut any_hit = false;
        for a in 0..n_final {
            for b in (a + 1)..n_final {
                if !aabb_overlap(&r_boxes[a], &r_boxes[b]) {
                    continue;
                }
                let mut hit: Option<(usize, usize)> = None;
                let n_seg_a = reaches[a].pts.len().saturating_sub(1);
                let n_seg_b = reaches[b].pts.len().saturating_sub(1);
                'cross: for (cb_idx, cb) in c_boxes[b].iter().enumerate() {
                    if !aabb_overlap(&r_boxes[a], cb) {
                        continue;
                    }
                    let ib0 = cb_idx * 16;
                    let ib1 = (ib0 + 16).min(n_seg_b);
                    for (ca_idx, ca) in c_boxes[a].iter().enumerate() {
                        if !aabb_overlap(ca, cb) {
                            continue;
                        }
                        let ia0 = ca_idx * 16;
                        let ia1 = (ia0 + 16).min(n_seg_a);
                        for ib in ib0..ib1 {
                            let b0 = reaches[b].pts[ib];
                            let b1 = reaches[b].pts[ib + 1];
                            let bx_lo = b0.x102.min(b1.x102);
                            let bx_hi = b0.x102.max(b1.x102);
                            let by_lo = b0.y102.min(b1.y102);
                            let by_hi = b0.y102.max(b1.y102);
                            for ia in ia0..ia1 {
                                let a0 = reaches[a].pts[ia];
                                let a1 = reaches[a].pts[ia + 1];
                                if a0.x102.max(a1.x102) < bx_lo
                                    || a0.x102.min(a1.x102) > bx_hi
                                    || a0.y102.max(a1.y102) < by_lo
                                    || a0.y102.min(a1.y102) > by_hi
                                {
                                    continue;
                                }
                                if seg_intersect_strict(a0.x102, a0.y102, a1.x102, a1.y102, b0.x102, b0.y102, b1.x102, b1.y102).is_some() {
                                    hit = Some((ia + 1, ib + 1));
                                    break 'cross;
                                }
                            }
                        }
                    }
                }
                if let Some((ia_hit, ib_hit)) = hit {
                    any_hit = true;
                    let area_a = reaches[a].pts[ia_hit.min(reaches[a].pts.len() - 1)].area_m2;
                    let area_b = reaches[b].pts[ib_hit.min(reaches[b].pts.len() - 1)].area_m2;
                    let a_is_big = if (area_a - area_b).abs() > 1.0e6 {
                        area_a >= area_b
                    } else {
                        true
                    };
                    // Pick `(big, big_pt, small, small_pt)`, avoiding cycles in the Join graph
                    let (big, big_pt, small, small_pt) = if a_is_big && !reaches_ancestor(&reaches, a, b) {
                        (a, ia_hit, b, ib_hit)
                    } else if !reaches_ancestor(&reaches, b, a) {
                        (b, ib_hit, a, ia_hit)
                    } else {
                        (a, ia_hit, b, ib_hit)
                    };
                    let jp = reaches[big].pts[big_pt];
                    reaches[small].pts.truncate(small_pt + 1);
                    if let Some(last) = reaches[small].pts.last_mut() {
                        last.x102 = jp.x102;
                        last.y102 = jp.y102;
                    }
                    reaches[small].end = ReachEnd::Join { parent_reach: big, parent_pt: big_pt };
                    recompute_arc_len(&mut reaches[small].pts, cell_m_102);
                    let (rb, cb) = build_bbox(&reaches[small].pts);
                    r_boxes[small] = rb;
                    c_boxes[small] = cb;
                    // Re-attach any child reach that previously joined the truncated tail of `small`
                    for ci in 0..n_final {
                        if ci == small || ci == big {
                            continue;
                        }
                        if let ReachEnd::Join { parent_reach, parent_pt } = reaches[ci].end {
                            if parent_reach == small && parent_pt > small_pt {
                                let ctail = *reaches[ci].pts.last().unwrap();
                                let mut best_j = big_pt;
                                let mut best_d2 = f64::INFINITY;
                                for (j, ps) in reaches[big].pts.iter().enumerate() {
                                    let d2 = (ps.x102 - ctail.x102).powi(2) + (ps.y102 - ctail.y102).powi(2);
                                    if d2 < best_d2 {
                                        best_d2 = d2;
                                        best_j = j;
                                    }
                                }
                                let bjp = reaches[big].pts[best_j];
                                if let Some(clast) = reaches[ci].pts.last_mut() {
                                    clast.x102 = bjp.x102;
                                    clast.y102 = bjp.y102;
                                }
                                reaches[ci].end = ReachEnd::Join { parent_reach: big, parent_pt: best_j };
                                recompute_arc_len(&mut reaches[ci].pts, cell_m_102);
                                let (crb, ccb) = build_bbox(&reaches[ci].pts);
                                r_boxes[ci] = crb;
                                c_boxes[ci] = ccb;
                            }
                        }
                    }
                }
            }
        }
        if !any_hit {
            break;
        }
    }

    // 4B. Rule 2 & A1: Topological catchment-area, discharge, and width reconciliation on the final
    //     post-lake, post-bend `RiverNetwork` graph (upstream-to-downstream).
    //     Guarantees that area along every reach grows strictly by real joining tributaries + smooth
    //     local hillslope runoff (W9 area_jumps = 0) and no reach starts >= 300 km^2 from nothing (W9 orphans = 0).
    let mut indeg_r = vec![0u32; n_final];
    let mut child_joins: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n_final]; // parent -> [(child_rid, parent_pt)]
    for ri in 0..n_final {
        if let ReachEnd::Join { parent_reach, parent_pt } = reaches[ri].end {
            if parent_reach < n_final && parent_reach != ri {
                indeg_r[parent_reach] += 1;
                child_joins[parent_reach].push((ri, parent_pt));
            }
        }
    }
    let mut topo_up_to_down: Vec<usize> = Vec::with_capacity(n_final);
    let mut kq_r: VecDeque<usize> = VecDeque::new();
    for ri in 0..n_final {
        if indeg_r[ri] == 0 {
            kq_r.push_back(ri);
        }
    }
    while let Some(ri) = kq_r.pop_front() {
        topo_up_to_down.push(ri);
        if let ReachEnd::Join { parent_reach, .. } = reaches[ri].end {
            if parent_reach < n_final && parent_reach != ri && indeg_r[parent_reach] > 0 {
                indeg_r[parent_reach] -= 1;
                if indeg_r[parent_reach] == 0 {
                    kq_r.push_back(parent_reach);
                }
            }
        }
    }
    // Append any unvisited reach deterministically (defensive against any degenerate cycle)
    if topo_up_to_down.len() < n_final {
        let mut vis = vec![false; n_final];
        for &ri in &topo_up_to_down {
            vis[ri] = true;
        }
        for ri in 0..n_final {
            if !vis[ri] {
                topo_up_to_down.push(ri);
            }
        }
    }

    let mut w9_unexplained_resets = 0usize;
    for &ri in &topo_up_to_down {
        let m = reaches[ri].pts.len();
        if m < 2 {
            continue;
        }
        let orig_a0 = reaches[ri].pts[0].area_m2;
        let orig_q0 = reaches[ri].pts[0].q_m3s;
        let orig_a1 = reaches[ri].pts[m - 1].area_m2;
        let orig_q1 = reaches[ri].pts[m - 1].q_m3s;
        let total_s = reaches[ri].pts[m - 1].s_m.max(1.0);
        let q_per_a = if orig_a1 > 1.0e5 {
            (orig_q1 / orig_a1).clamp(1.0e-9, 5.0e-6)
        } else if orig_a0 > 1.0e5 {
            (orig_q0 / orig_a0).clamp(1.0e-9, 5.0e-6)
        } else {
            1.0e-8
        };

        // Gather final reconciled inflows from already-processed child reaches
        let mut joins_at: Vec<(usize, f64, f64)> = Vec::with_capacity(child_joins[ri].len());
        let mut sum_in_a = 0.0f64;
        let mut has_start_feeder = false;
        let mut start_feeder_max_idx = 2usize;
        for &(cid, ppt) in &child_joins[ri] {
            if let Some(clast) = reaches[cid].pts.last() {
                let idx = ppt.min(m - 1);
                joins_at.push((idx, clast.area_m2, clast.q_m3s));
                sum_in_a += clast.area_m2;
                if idx <= 2 {
                    has_start_feeder = true;
                } else if idx <= 10 && orig_a0 >= 250.0e6 && clast.area_m2 >= 0.30 * orig_a0 {
                    has_start_feeder = true;
                    start_feeder_max_idx = start_feeder_max_idx.max(idx);
                }
            }
        }

        // True starting (a0, q0) per Rule 2, A1 & B1.4:
        let mut used_start_feeder = false;
        let (a0, q0) = match reaches[ri].start {
            ReachStart::EdgeInflow => (orig_a0, orig_q0),
            ReachStart::LakeOutlet { lake_idx, .. } => {
                let lk = &lakes[lake_idx];
                (lk.upstream_area_km2 * 1.0e6, lk.q_out_m3s.max(0.5))
            }
            ReachStart::Headwater => {
                let p0 = reaches[ri].pts[0];
                let at_edge = p0.x102 <= dom_x0 + 10.0
                    || p0.x102 >= dom_x1 - 10.0
                    || p0.y102 <= dom_y0 + 10.0
                    || p0.y102 >= dom_y1 - 10.0;
                if at_edge {
                    (orig_a0, orig_q0)
                } else if has_start_feeder {
                    // Fed at its start by a headwater reach -> start at 0 and credit start feeders at pts[0]
                    used_start_feeder = true;
                    (0.0, 0.0)
                } else if orig_a0 >= 250.0e6 {
                    // B1.4: Resetting an un-fed >= 250 km^2 start is legitimate ONLY below a kept Closed/Dry lake.
                    // Audit every reset explicitly and count any reset without an upstream Closed/Dry lake as a W9 error!
                    let qx204 = (p0.x102 + 0.5) * 0.5;
                    let qy204 = (p0.y102 + 0.5) * 0.5;
                    let loc_a = mesh204
                        .nearest_site_5x5(qx204, qy204)
                        .map_or(50.0e6, |(u, _)| area_m2[u].clamp(50.0e6, 240.0e6));
                    let loc_q = loc_a * q_per_a;

                    let qx8 = (p0.x102 + 0.5) / 8.0;
                    let qy8 = (p0.y102 + 0.5) / 8.0;
                    let mut below_cd = below_cd_by_walk.contains(&ri);
                    if !below_cd {
                        if let Some((u8, _)) = mesh814.nearest_site_5x5(qx8, qy8) {
                            if in_closed_dry_814[u8] || consumed_814[u8] >= 100.0e6 {
                                below_cd = true;
                            } else {
                                mesh814.for_each_neighbor(u8, |v8, _| {
                                    if in_closed_dry_814[v8] || consumed_814[v8] >= 100.0e6 {
                                        below_cd = true;
                                    }
                                });
                            }
                        }
                    }
                    if !below_cd {
                        // Also check directly whether a kept Closed/Dry lake wet site sits within 24 cells (2.4 km)
                        'chk_cd: for lk in lakes {
                            if lk.state == LakeState::Open {
                                continue;
                            }
                            for &wu in &lk.wet_sites {
                                if wu < n {
                                    let (wx, wy) = mesh204.global_pos(wu);
                                    if libm::hypot(wx - qx204, wy - qy204) <= 12.0 {
                                        below_cd = true;
                                        break 'chk_cd;
                                    }
                                }
                            }
                        }
                    }
                    if below_cd {
                        println!(
                            "    [4B RESET] rid={} pos=({:.1},{:.1}) {:.1}->{:.1}km2 reason=below_closed_or_dry_lake",
                            reaches[ri].id,
                            p0.x102,
                            p0.y102,
                            orig_a0 * 1e-6,
                            loc_a * 1e-6
                        );
                    } else {
                        w9_unexplained_resets += 1;
                        println!(
                            "    [4B RESET ERROR] rid={} pos=({:.1},{:.1}) {:.1}->{:.1}km2 reason=UNEXPLAINED_NO_CLOSED_OR_DRY_LAKE",
                            reaches[ri].id,
                            p0.x102,
                            p0.y102,
                            orig_a0 * 1e-6,
                            loc_a * 1e-6
                        );
                    }
                    (loc_a, loc_q)
                } else {
                    (orig_a0, orig_q0)
                }
            }
        };

        if used_start_feeder {
            for entry in &mut joins_at {
                if entry.0 <= start_feeder_max_idx {
                    entry.0 = 0;
                }
            }
        }

        // Smooth local hillslope lateral runoff along the reach (strictly bounded so no stale 814 m ghost jump leaks in).
        // When `used_start_feeder` set `a0 = 0`, `sum_in_a` already accounts for the starting catchment, so do NOT subtract `orig_a0` twice!
        let base_a0_for_da = if used_start_feeder { 0.0 } else { orig_a0 };
        let orig_da = (orig_a1 - base_a0_for_da - sum_in_a).max(0.0);
        let max_lat_da = (total_s * 1.0e-3 * 12.0e6).max(40.0e6);
        let lat_da = orig_da.min(max_lat_da);
        let lat_dq = lat_da * q_per_a;

        let mut a_cur = a0;
        let mut q_cur = q0;
        let mut max_a_reach = 0.0f64;
        for i in 0..m {
            if i > 0 {
                let ds = (reaches[ri].pts[i].s_m - reaches[ri].pts[i - 1].s_m).max(0.0);
                let frac = ds / total_s;
                a_cur += lat_da * frac;
                q_cur += lat_dq * frac;
            }
            for &(jidx, ja, jq) in &joins_at {
                if jidx == i {
                    a_cur += ja;
                    q_cur += jq;
                }
            }
            let p = &mut reaches[ri].pts[i];
            p.area_m2 = a_cur;
            p.q_m3s = q_cur;
            p.width_m = channel_width_m(q_cur);
            p.bank_h_m = channel_bank_h_m(q_cur);
            if a_cur > max_a_reach {
                max_a_reach = a_cur;
            }
        }
        reaches[ri].max_area_m2 = max_a_reach;
    }

    // 5. Assign strictly non-rising water levels & >= 600 m join/lake-mouth ramps (downstream-to-upstream!)
    //    G5-A1 fix: sample the exact pre-valley ground (`inputs.base + eval_mls(z204_after - base204)`) everywhere,
    //    eliminating the nearest-site `in_fill` discontinuity that cut long ditches across filled plains.
    let r_mls = params.mls_r_204_to_102;
    let delta204_after: Vec<f32> = z204_after
        .iter()
        .zip(base204)
        .map(|(&z, &b)| (z - f64::from(b)) as f32)
        .collect();
    let _ = z204_cut;
    let face = Face(mesh204.face);
    let nf_102 = (mesh204.face_cells * 2) as f64;

    for &ri in topo_up_to_down.iter().rev() {
        let end_target = match reaches[ri].end {
            ReachEnd::Lake { lake_level_m, .. } => Some((lake_level_m, true)),
            ReachEnd::Join { parent_reach, parent_pt } => {
                let p_pts = &reaches[parent_reach].pts;
                let idx = parent_pt.min(p_pts.len().saturating_sub(1));
                Some((p_pts[idx].z_water, false))
            }
            ReachEnd::SeaOrEdge => None,
        };
        let start_lake_lvl = match reaches[ri].start {
            ReachStart::LakeOutlet { lake_level_m, .. } => Some(lake_level_m),
            _ => None,
        };

        let m = reaches[ri].pts.len();
        let mut zg = vec![0.0f64; m];
        let t_rb = std::time::Instant::now();
        for i in 0..m {
            let x102 = reaches[ri].pts[i].x102;
            let y102 = reaches[ri].pts[i].y102;
            let qx204 = (x102 + 0.5) * 0.5;
            let qy204 = (y102 + 0.5) * 0.5;
            let dir = face_to_direction(
                &TangentWarp,
                face,
                2.0 * (x102 + 0.5) / nf_102 - 1.0,
                2.0 * (y102 + 0.5) / nf_102 - 1.0,
            );
            zg[i] = inputs.base(dir) + mesh204.eval_mls(&delta204_after, qx204, qy204, r_mls);
        }
        crate::cost_audit::add_ns(&crate::cost_audit::C1.base_rivers_ns, t_rb);
        crate::cost_audit::add_cnt(&crate::cost_audit::C1.base_rivers_samples, m as u64);

        let mut zw = vec![0.0f64; m];
        zw[0] = match start_lake_lvl {
            Some(lvl) => lvl,
            None => zg[0],
        };
        // Downstream strictly non-rising envelope (never climbs hills, never rises downstream!)
        for i in 1..m {
            let ds = (reaches[ri].pts[i].s_m - reaches[ri].pts[i - 1].s_m).max(1.0);
            let max_allowed = zw[i - 1] - 5.0e-5 * ds;
            zw[i] = zg[i].min(max_allowed);
        }
        // Clamp above sea level if on land
        if matches!(reaches[ri].end, ReachEnd::SeaOrEdge) {
            for z in &mut zw {
                if *z < 0.0 {
                    *z = 0.0;
                }
            }
        }

        // Rule 18 & Rule 31: meet parent river or lake at exact `z_end` with smooth `>= 600 m` ramp!
        if let Some((z_end, is_lake_end)) = end_target {
            // Never dip below the receiving lake or trunk water level (Rule 18: lake level reaches into mouth),
            // but guard against lifting a non-lake river into a flying dyke (> 8 m above its own valley ground).
            if is_lake_end || z_end <= zw[m - 1] + 8.0 {
                for z in &mut zw {
                    if *z < z_end {
                        *z = z_end;
                    }
                }
            }
            // If arrival `zw[m-1]` is above `z_end`, ramp smoothly down over at least 600 m upstream
            if zw[m - 1] > z_end + 1.0e-4 {
                let s_end = reaches[ri].pts[m - 1].s_m;
                let ramp_len = 600.0_f64.min(s_end.max(1.0));
                let mut i_start = m - 1;
                while i_start > 0 && s_end - reaches[ri].pts[i_start].s_m < ramp_len {
                    i_start -= 1;
                }
                let z_start = zw[i_start].max(z_end);
                let span_s = (s_end - reaches[ri].pts[i_start].s_m).max(1.0);
                for i in i_start..m {
                    let t = ((reaches[ri].pts[i].s_m - reaches[ri].pts[i_start].s_m) / span_s).clamp(0.0, 1.0);
                    let z_ramp = z_start + t * (z_end - z_start);
                    zw[i] = zw[i].min(z_ramp);
                }
                zw[m - 1] = z_end;
            }
        }

        // Final strict monotonicity guard (Rule 2: level never rises downstream)
        for i in 1..m {
            if zw[i] > zw[i - 1] {
                zw[i] = zw[i - 1];
            }
        }

        let is_lo_start = start_lake_lvl.is_some();
        for i in 0..m {
            let p = &mut reaches[ri].pts[i];
            p.z_water = zw[i];
            // At an open lake outlet start, keep bank height 0 over the first 250 m (ramping over 250..550 m)
            // so the 102 m store outlet opens cleanly from the lake shore at <= lake.level_m (Rule 15 & W3).
            let bh = if is_lo_start {
                if p.s_m < 250.0 {
                    0.0
                } else if p.s_m < 550.0 {
                    p.bank_h_m * ((p.s_m - 250.0) / 300.0).clamp(0.0, 1.0)
                } else {
                    p.bank_h_m
                }
            } else {
                p.bank_h_m
            };
            p.bank_h_m = bh;
            p.z_bank = p.z_water + bh;
        }
    }

    // 6. Sync swept meander-belt floor elevations to the final active river's `z_bank` (Rule 2: no second height copy!)
    let mut belt_segs: Vec<BeltSegment> = Vec::new();
    if let Some(hb) = handed {
        for bs in &hb.belt_segs {
            if bs.x0.max(bs.x1) < dom_x0 || bs.x0.min(bs.x1) > dom_x1 || bs.y0.max(bs.y1) < dom_y0 || bs.y0.min(bs.y1) > dom_y1 {
                continue;
            }
            // Skip belt segments submerged inside a kept post-erosion lake
            let mx204 = (0.5 * (bs.x0 + bs.x1) + 0.5) * 0.5;
            let my204 = (0.5 * (bs.y0 + bs.y1) + 0.5) * 0.5;
            if mesh204
                .nearest_site_5x5(mx204, my204)
                .is_some_and(|(u, _)| site_lake[u] >= 0)
            {
                continue;
            }
            let Some(cand_rids) = handed_to_reaches.get(&bs.reach_id) else {
                continue;
            };
            let max_d_c = bs.hw0_m.max(bs.hw1_m) / cell_m_102 + 8.0;
            let max_d2 = max_d_c * max_d_c;
            let lookup_z_bank = |x: f64, y: f64| -> Option<f64> {
                let mut best_d2 = f64::INFINITY;
                let mut best_z = None;
                for &rid in cand_rids {
                    if !reaches[rid].has_widened_floor {
                        continue;
                    }
                    for p in &reaches[rid].pts {
                        let d2 = (p.x102 - x).powi(2) + (p.y102 - y).powi(2);
                        if d2 < best_d2 {
                            best_d2 = d2;
                            best_z = Some(p.z_bank);
                        }
                    }
                }
                if best_d2 <= max_d2 {
                    best_z
                } else {
                    None
                }
            };
            if let (Some(zb0), Some(zb1)) = (lookup_z_bank(bs.x0, bs.y0), lookup_z_bank(bs.x1, bs.y1)) {
                belt_segs.push(BeltSegment {
                    reach_id: bs.reach_id,
                    x0: bs.x0,
                    y0: bs.y0,
                    x1: bs.x1,
                    y1: bs.y1,
                    hw0_m: bs.hw0_m,
                    hw1_m: bs.hw1_m,
                    zb0_m: zb0,
                    zb1_m: zb1,
                });
            }
        }
    }

    // 7. Audit W9 (crossings, bank-to-bank self-contacts, open ends, area jumps >20%, >=300 km^2 orphan starts),
    //    graph monotonicity, tight-bend share (Watch #1, >30 m and >80 m), A2 straight river + worst span,
    //    and sinuosity & bend-variety metrics by width class.
    let mut total_len_m = 0.0f64;
    let mut len_200_m = 0.0f64;
    let mut w9_crossings = 0usize;
    let mut w9_self_contacts = 0usize;
    let mut w9_area_jumps = 0usize;
    let mut w9_orphan_starts = 0usize;
    let mut graph_uphill = 0usize;
    let mut tb30_tot_m = 0.0f64;
    let mut tb30_bad_m = 0.0f64;
    let mut tb80_tot_m = 0.0f64;
    let mut tb80_bad_m = 0.0f64;
    let mut a2_net_max_m = 0.0f64;
    let mut a2_worst_span: Option<(f64, f64, f64, f64, f64)> = None;
    let mut sin_riv = [0.0f64; 4]; // [<12, 12..30, 30..80, >=80]
    let mut sin_val = [0.0f64; 4];
    let mut cls_len_m = [0.0f64; 4];
    let mut cls_straight_m = [0.0f64; 4];
    let mut bend_h_all: [Vec<f64>; 4] = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    let mut bend_dh_all: [Vec<f64>; 4] = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    let mut bend_dl_all: [Vec<f64>; 4] = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];

    // Pre-index all reach inflows `(parent_reach -> [(join_s_m, area_m2)])` + all reach endpoints for W9 checks
    let mut inflows_by_parent: Vec<Vec<(f64, f64)>> = vec![Vec::new(); reaches.len()];
    let mut reach_ends: Vec<(usize, f64, f64, f64)> = Vec::with_capacity(reaches.len()); // (rid, x102, y102, end_area)
    for (ri, r) in reaches.iter().enumerate() {
        if let Some(last) = r.pts.last() {
            reach_ends.push((ri, last.x102, last.y102, last.area_m2));
            if let ReachEnd::Join { parent_reach, parent_pt } = r.end {
                if parent_reach < reaches.len() && !reaches[parent_reach].pts.is_empty() {
                    let idx = parent_pt.min(reaches[parent_reach].pts.len() - 1);
                    let ps_m = reaches[parent_reach].pts[idx].s_m;
                    inflows_by_parent[parent_reach].push((ps_m, last.area_m2));
                }
            }
        }
    }

    let mut w9_jump_logs = 0usize;
    let mut w9_orphan_logs = 0usize;

    for (ri, r) in reaches.iter().enumerate() {
        let m = r.pts.len();
        let total_s = r.pts.last().map_or(0.0, |p| p.s_m);
        for i in 1..m {
            let ds = r.pts[i].s_m - r.pts[i - 1].s_m;
            total_len_m += ds;
            if r.pts[i].area_m2 >= params.metric_river_min_m2 {
                len_200_m += ds;
            }
            if r.pts[i].z_water > r.pts[i - 1].z_water + 1.0e-6 {
                graph_uphill += 1;
            }
        }

        // W9 (G6 A1): check for >= 300 km^2 orphan starts (not window edge, not lake outlet, no upstream inflow)
        if m >= 2 && r.pts[0].area_m2 >= 300.0e6 {
            let p0 = r.pts[0];
            let at_edge = p0.x102 <= dom_x0 + 10.0
                || p0.x102 >= dom_x1 - 10.0
                || p0.y102 <= dom_y0 + 10.0
                || p0.y102 >= dom_y1 - 10.0;
            let is_lo_or_edge = matches!(r.start, ReachStart::LakeOutlet { .. } | ReachStart::EdgeInflow);
            if !at_edge && !is_lo_or_edge {
                // Sum any reaches terminating within 6 cells (~600 m) of `p0` or joining `pts[0..6]`
                let mut fed_area = 0.0f64;
                for &(orid, ex, ey, ea) in &reach_ends {
                    if orid == ri {
                        continue;
                    }
                    if libm::hypot(ex - p0.x102, ey - p0.y102) <= 6.0 {
                        fed_area += ea;
                    }
                }
                for &(js, ja) in &inflows_by_parent[ri] {
                    if js <= 600.0 {
                        fed_area = fed_area.max(ja);
                    }
                }
                // Check if `p0` sits inside a lake or right next to an open lake shore
                let qx204 = (p0.x102 + 0.5) * 0.5;
                let qy204 = (p0.y102 + 0.5) * 0.5;
                let near_open_lake = lakes.iter().any(|lk| {
                    lk.state == LakeState::Open
                        && libm::hypot(lk.spill_pos.0 - qx204, lk.spill_pos.1 - qy204) <= 6.0
                });
                if !near_open_lake && fed_area + 60.0e6 < 0.5 * p0.area_m2 {
                    w9_orphan_starts += 1;
                    if w9_orphan_logs < 6 {
                        w9_orphan_logs += 1;
                        println!(
                            "    [W9 ORPHAN] rid={} start=({:.1},{:.1}) a0={:.1}km2 len={:.2}km fed={:.1}km2 handed={:?}",
                            r.id,
                            p0.x102,
                            p0.y102,
                            p0.area_m2 * 1e-6,
                            total_s * 1e-3,
                            fed_area * 1e-6,
                            r.handed_id
                        );
                    }
                }
            }
        }

        // W9 (G6 A1): check for unexplained > 20% area jump along reach without a real inflow
        // (checked over sliding ~1 km window so resampling over 814 m / 204 m steps cannot hide a jump).
        if m >= 2 {
            let mut has_bad_jump = false;
            let mut j_win = 0usize;
            for i in 1..m {
                while j_win + 1 < i && r.pts[i].s_m - r.pts[j_win].s_m > 1000.0 {
                    j_win += 1;
                }
                let a_lo = r.pts[j_win].area_m2;
                let a_hi = r.pts[i].area_m2;
                if a_lo > 1.0e6 && a_hi > a_lo * 1.20 {
                    let s_lo = (r.pts[j_win].s_m - 1200.0).max(0.0);
                    let s_hi = r.pts[i].s_m + 1200.0;
                    let mut inflow_sum = 0.0f64;
                    for &(js, ja) in &inflows_by_parent[ri] {
                        if js >= s_lo && js <= s_hi {
                            inflow_sum += ja;
                        }
                    }
                    // Also count reaches whose endpoint lies within 8 cells of `pts[j_win..=i]`
                    if a_hi > (a_lo + inflow_sum) * 1.20 {
                        let px = r.pts[i].x102;
                        let py = r.pts[i].y102;
                        let mut near_sum = 0.0f64;
                        for &(orid, ex, ey, ea) in &reach_ends {
                            if orid == ri {
                                continue;
                            }
                            if libm::hypot(ex - px, ey - py) <= 10.0 {
                                near_sum += ea;
                            }
                        }
                        inflow_sum = inflow_sum.max(near_sum);
                    }
                    // Streams < 50 km^2 are untraced by Rule 28 (so a sub-50 km^2 creek joining a small
                    // 50-250 km^2 reach can legitimately add up to ~55 km^2). Above 250 km^2, zero allowance!
                    let sub50 = if a_lo >= 250.0e6 { 0.0 } else { 55.0e6 };
                    if a_hi > (a_lo + inflow_sum + sub50) * 1.20 {
                        has_bad_jump = true;
                        if w9_jump_logs < 6 {
                            w9_jump_logs += 1;
                            println!(
                                "    [W9 JUMP] rid={} pt={}/{} pos=({:.1},{:.1}) {:.1}->{:.1}km2 (inflow={:.1}km2, handed={:?})",
                                r.id,
                                i,
                                m,
                                r.pts[i].x102,
                                r.pts[i].y102,
                                a_lo * 1e-6,
                                a_hi * 1e-6,
                                inflow_sum * 1e-6,
                                r.handed_id
                            );
                        }
                        break;
                    }
                }
            }
            if has_bad_jump {
                w9_area_jumps += 1;
            }
        }

        // Sinuosity by width class (river length vs smooth valley centerline length)
        if m >= 3 && total_s > 500.0 {
            let med_w = r.pts[m / 2].width_m;
            let cls = if med_w < 12.0 {
                0
            } else if med_w < 30.0 {
                1
            } else if med_w < 80.0 {
                2
            } else {
                3
            };
            let vlen = if r.handed_id.is_some() {
                r.valley_len_m
            } else {
                // For non-handed 204 m reaches, macro-smooth over `max(2 km, 12 W)` to measure valley length
                let mut vs = r.pts.clone();
                smooth_samples_by_width(&mut vs, cell_m_102, 1500.0, 10.0);
                vs.last().map_or(total_s, |p| p.s_m).max(1.0)
            };
            sin_riv[cls] += total_s;
            sin_val[cls] += vlen.min(total_s);
        }

        // A2 Bend-variety decomposition per width class (contiguous segments inside each width class):
        // Gaussian-smoothed curvature zero-crossings at scale `1.5 W` -> bend height `H / W` and chord `L / W`.
        for (cls, &(wlo, whi)) in [(0.0, 12.0), (12.0, 30.0), (30.0, 80.0), (80.0, 1.0e9)].iter().enumerate() {
            let mut seg_start = None;
            for i in 0..=m {
                let in_cls = i < m && r.pts[i].width_m >= wlo && r.pts[i].width_m < whi;
                if in_cls {
                    if seg_start.is_none() {
                        seg_start = Some(i);
                    }
                } else if let Some(s0) = seg_start.take() {
                    let sub = &r.pts[s0..i];
                    if sub.len() < 2 {
                        continue;
                    }
                    let sub_len_m = (sub.last().unwrap().s_m - sub[0].s_m).max(0.0);
                    cls_len_m[cls] += sub_len_m;
                    let med_w = sub[sub.len() / 2].width_m.max(5.0);
                    let ds_avg = (sub_len_m / (sub.len() - 1) as f64).max(10.0);

                    // B2 straight-piece share: pieces >= 10 W long staying within 0.35 W of a line
                    {
                        let stride = ((0.4 * med_w / ds_avg).floor() as usize).clamp(1, 3);
                        let mut ps: Vec<(f64, f64, f64, f64)> = Vec::with_capacity(sub.len() / stride + 2);
                        for (idx, p) in sub.iter().enumerate() {
                            if idx % stride == 0 || idx + 1 == sub.len() {
                                ps.push((p.x102 * cell_m_102, p.y102 * cell_m_102, p.width_m, p.s_m));
                            }
                        }
                        if ps.len() >= 2 {
                            let mut covered = vec![false; ps.len() - 1];
                            for a in 0..(ps.len() - 1) {
                                let (x0, y0, _, _) = ps[a];
                                let mut best_b = a;
                                for b in (a + 1)..ps.len() {
                                    let (x1, y1, _, _) = ps[b];
                                    let dx = x1 - x0;
                                    let dy = y1 - y0;
                                    let chord = libm::hypot(dx, dy);
                                    let w_mid = ps[(a + b) / 2].2.max(5.0);
                                    let tol = 0.35 * w_mid;
                                    let mut ok = true;
                                    if chord > 1.0e-6 {
                                        let inv = 1.0 / chord;
                                        for &(xk, yk, _, _) in &ps[(a + 1)..b] {
                                            if ((xk - x0) * dy - (yk - y0) * dx).abs() * inv > tol {
                                                ok = false;
                                                break;
                                            }
                                        }
                                    }
                                    if ok {
                                        best_b = b;
                                    } else {
                                        break;
                                    }
                                }
                                if best_b > a {
                                    let chord = libm::hypot(ps[best_b].0 - x0, ps[best_b].1 - y0);
                                    let w_mid = ps[(a + best_b) / 2].2.max(5.0);
                                    if chord >= 10.0 * w_mid {
                                        for cov in &mut covered[a..best_b] {
                                            *cov = true;
                                        }
                                    }
                                }
                            }
                            for k in 0..covered.len() {
                                if covered[k] {
                                    cls_straight_m[cls] += (ps[k + 1].3 - ps[k].3).max(0.0);
                                }
                            }
                        }
                    }

                    if sub.len() < 20 {
                        continue;
                    }
                    let step = ((med_w / ds_avg).round() as usize).max(2);
                    if sub.len() <= 2 * step + 2 {
                        continue;
                    }
                    let mut curv = vec![0.0f64; sub.len()];
                    for k in step..(sub.len() - step) {
                        let ax = (sub[k].x102 - sub[k - step].x102) * cell_m_102;
                        let ay = (sub[k].y102 - sub[k - step].y102) * cell_m_102;
                        let bx = (sub[k + step].x102 - sub[k].x102) * cell_m_102;
                        let by = (sub[k + step].y102 - sub[k].y102) * cell_m_102;
                        let cx = (sub[k + step].x102 - sub[k - step].x102) * cell_m_102;
                        let cy = (sub[k + step].y102 - sub[k - step].y102) * cell_m_102;
                        let d = libm::hypot(ax, ay) * libm::hypot(bx, by) * libm::hypot(cx, cy);
                        if d > 1.0e-6 {
                            curv[k] = 2.0 * (ax * by - ay * bx) / d;
                        }
                    }
                    let sig = (1.5 * med_w / ds_avg).max(1.0);
                    let rad = ((3.0 * sig).round() as usize).max(2);
                    let inv_2s2 = 0.5 / (sig * sig);
                    let mut ks = vec![0.0f64; sub.len()];
                    for k in 0..sub.len() {
                        let lo = k.saturating_sub(rad);
                        let hi = (k + rad + 1).min(sub.len());
                        let mut sw = 0.0;
                        let mut sv = 0.0;
                        for j in lo..hi {
                            let d = (j as f64) - (k as f64);
                            let wt = libm::exp(-d * d * inv_2s2);
                            sw += wt;
                            sv += wt * curv[j];
                        }
                        if sw > 0.0 {
                            ks[k] = sv / sw;
                        }
                    }
                    let mut zcs: Vec<usize> = Vec::new();
                    for k in 1..(sub.len() - 1) {
                        if ks[k] * ks[k + 1] <= 0.0 && (ks[k] != 0.0 || ks[k + 1] != 0.0) {
                            if zcs.last().is_none_or(|&prev| k - prev >= step) {
                                zcs.push(k);
                            }
                        }
                    }
                    let mut bends: Vec<(f64, f64)> = Vec::new();
                    for win in zcs.windows(2) {
                        let a = win[0];
                        let b = win[1];
                        let x0 = sub[a].x102 * cell_m_102;
                        let y0 = sub[a].y102 * cell_m_102;
                        let x1 = sub[b].x102 * cell_m_102;
                        let y1 = sub[b].y102 * cell_m_102;
                        let chord = libm::hypot(x1 - x0, y1 - y0);
                        if chord < 2.0 * med_w {
                            continue;
                        }
                        let mut max_h = 0.0f64;
                        for j in (a + 1)..b {
                            let xj = sub[j].x102 * cell_m_102;
                            let yj = sub[j].y102 * cell_m_102;
                            let h = ((xj - x0) * (y1 - y0) - (yj - y0) * (x1 - x0)).abs() / chord;
                            if h > max_h {
                                max_h = h;
                            }
                        }
                        let hw = max_h / med_w;
                        let lw = chord / med_w;
                        if hw >= 0.30 {
                            bends.push((hw, lw));
                            bend_h_all[cls].push(hw);
                        }
                    }
                    for pair in bends.windows(2) {
                        let (h1, l1) = pair[0];
                        let (h2, l2) = pair[1];
                        bend_dh_all[cls].push((h2 - h1).abs() / h1.max(h2).max(1e-6));
                        bend_dl_all[cls].push((l2 - l1).abs() / l1.max(l2).max(1e-6));
                    }
                }
            }
        }

        // Watch #1 tight-bend share: R < 2 W on rivers > 30 m (and > 80 m), cut-offs and joins excluded
        for i in 1..(m.saturating_sub(1)) {
            let p = r.pts[i];
            if p.width_m <= 30.0 || p.near_cutoff {
                continue;
            }
            let excl = (3.0 * p.width_m).max(400.0);
            if p.s_m < excl || (total_s - p.s_m) < excl {
                continue;
            }
            let ds = 0.5 * ((r.pts[i].s_m - r.pts[i - 1].s_m) + (r.pts[i + 1].s_m - r.pts[i].s_m));
            let rad = local_bend_radius_m(&r.pts, i, cell_m_102);
            let is_tight = rad < 2.0 * p.width_m;
            tb30_tot_m += ds;
            if is_tight {
                tb30_bad_m += ds;
            }
            if p.width_m > 80.0 {
                tb80_tot_m += ds;
                if is_tight {
                    tb80_bad_m += ds;
                }
            }
        }

        // A2 longest straight subchain (>= 200 km^2, within `straight_tol_m` = 250 m of chord) directly on smooth/bent network
        let mut chain: Vec<(f64, f64, f64)> = Vec::new();
        let mut eval_chain = |ch: &[(f64, f64, f64)]| {
            let mut ci = 0usize;
            while ci + 1 < ch.len() {
                let mut cj = ci + 1;
                while cj < ch.len() {
                    let (x0, y0, _) = ch[ci];
                    let (x1, y1, _) = ch[cj];
                    let dx = x1 - x0;
                    let dy = y1 - y0;
                    let len = libm::hypot(dx, dy);
                    let mut ok = true;
                    if len > 1.0e-6 {
                        let inv = 1.0 / len;
                        for &(xk, yk, _) in &ch[ci + 1..cj] {
                            if ((xk - x0) * dy - (yk - y0) * dx).abs() * inv > params.straight_tol_m {
                                ok = false;
                                break;
                            }
                        }
                    }
                    if ok {
                        if len > a2_net_max_m {
                            a2_net_max_m = len;
                            let wm = ch[(ci + cj) / 2].2;
                            a2_worst_span = Some((x0 / cell_m_102, y0 / cell_m_102, x1 / cell_m_102, y1 / cell_m_102, wm));
                        }
                        cj += 1;
                    } else {
                        break;
                    }
                }
                ci += 1;
            }
        };
        for (idx, p) in r.pts.iter().enumerate() {
            if p.area_m2 >= params.metric_river_min_m2 {
                if idx % 4 == 0 || idx + 1 == m {
                    chain.push((p.x102 * cell_m_102, p.y102 * cell_m_102, p.width_m));
                }
            } else {
                if chain.len() >= 2 {
                    eval_chain(&chain);
                }
                chain.clear();
            }
        }
        if chain.len() >= 2 {
            eval_chain(&chain);
        }

        // Bank-to-bank self-contact audit (`d_center - 0.5*(W_i+W_j) < 1.3 * max(W_i, W_j)`)
        for i in 0..m {
            for j in (i + 6)..m {
                let w_max = r.pts[i].width_m.max(r.pts[j].width_m);
                let thresh = params.bend_cutoff_bank_w * w_max;
                if r.pts[j].s_m - r.pts[i].s_m > 4.5 * w_max {
                    let d_center = libm::hypot(r.pts[j].x102 - r.pts[i].x102, r.pts[j].y102 - r.pts[i].y102) * cell_m_102;
                    let d_banks = d_center - 0.5 * (r.pts[i].width_m + r.pts[j].width_m);
                    if d_banks < thresh {
                        w9_self_contacts += 1;
                    }
                }
            }
        }
    }
    for a in 0..reaches.len() {
        for b in (a + 1)..reaches.len() {
            if !aabb_overlap(&r_boxes[a], &r_boxes[b]) {
                continue;
            }
            let n_seg_a = reaches[a].pts.len().saturating_sub(1);
            let n_seg_b = reaches[b].pts.len().saturating_sub(1);
            for (ca_idx, ca) in c_boxes[a].iter().enumerate() {
                if !aabb_overlap(ca, &r_boxes[b]) {
                    continue;
                }
                let ia0 = ca_idx * 16;
                let ia1 = (ia0 + 16).min(n_seg_a);
                for (cb_idx, cb) in c_boxes[b].iter().enumerate() {
                    if !aabb_overlap(ca, cb) {
                        continue;
                    }
                    let ib0 = cb_idx * 16;
                    let ib1 = (ib0 + 16).min(n_seg_b);
                    for ia in ia0..ia1 {
                        let a0 = reaches[a].pts[ia];
                        let a1 = reaches[a].pts[ia + 1];
                        let ax_lo = a0.x102.min(a1.x102);
                        let ax_hi = a0.x102.max(a1.x102);
                        let ay_lo = a0.y102.min(a1.y102);
                        let ay_hi = a0.y102.max(a1.y102);
                        for ib in ib0..ib1 {
                            let b0 = reaches[b].pts[ib];
                            let b1 = reaches[b].pts[ib + 1];
                            if b0.x102.max(b1.x102) < ax_lo
                                || b0.x102.min(b1.x102) > ax_hi
                                || b0.y102.max(b1.y102) < ay_lo
                                || b0.y102.min(b1.y102) > ay_hi
                            {
                                continue;
                            }
                            if seg_intersect_strict(a0.x102, a0.y102, a1.x102, a1.y102, b0.x102, b0.y102, b1.x102, b1.y102).is_some() {
                                w9_crossings += 1;
                            }
                        }
                    }
                }
            }
        }
    }

    // B1.2: Real measurement of open river ends (outside kept lake / sea / solved edge) + >= 80% join continuity
    let (w9_open_ends, w9_bad_cont) = audit_open_ends_and_continuity(
        &reaches, mesh204, z204_after, &site_lake, dom_x0, dom_y0, dom_x1, dom_y1, true,
    );
    let w9_unexplained_ends = w9_open_ends + w9_bad_cont;

    // B1.3: Compare every 814 m >= 300 km^2 river site (in core box, excluding lakes & below Closed/Dry lakes)
    // against the RiverNetwork (>= 60% area within 14 cells of 102 m).
    let w9_missing_814_sites = audit_814_coverage(
        &reaches,
        mesh814,
        pos_smooth_814,
        recv_814,
        geo_area_814,
        &in_any_lake_814,
        &consumed_814,
        &eff_area_814,
        mesh204,
        z204_after,
        core_box_102,
        true,
    );

    let median_f64 = |v: &mut Vec<f64>| -> f64 {
        if v.is_empty() {
            return 0.0;
        }
        v.sort_by(|a, b| a.total_cmp(b));
        let mid = v.len() / 2;
        if v.len() % 2 == 1 {
            v[mid]
        } else {
            0.5 * (v[mid - 1] + v[mid])
        }
    };

    let mut sinuosity = [SinuosityClass::default(); 4];
    for c in 0..4 {
        sinuosity[c] = SinuosityClass {
            river_len_km: sin_riv[c] * 1.0e-3,
            valley_len_km: sin_val[c] * 1.0e-3,
            ratio: if sin_val[c] > 1.0 { sin_riv[c] / sin_val[c] } else { 1.0 },
            straight_pct: if cls_len_m[c] > 1.0 { 100.0 * cls_straight_m[c] / cls_len_m[c] } else { 0.0 },
            bend_count: bend_h_all[c].len(),
            bend_height_med_w: median_f64(&mut bend_h_all[c]),
            bend_diff_h_pct: 100.0 * median_f64(&mut bend_dh_all[c]),
            bend_diff_l_pct: 100.0 * median_f64(&mut bend_dl_all[c]),
        };
    }

    let report = RiverNetworkReport {
        reaches: reaches.len(),
        open_lake_outlets: open_lake_outlets_found,
        total_len_km: total_len_m * 1.0e-3,
        len_200km2_km: len_200_m * 1.0e-3,
        fit_mean_shift_m: if fit_cnt > 0 { fit_sum_m / fit_cnt as f64 } else { 0.0 },
        fit_max_shift_m: fit_max_m,
        w9_crossings,
        w9_self_contacts,
        w9_unexplained_ends,
        w9_missing_814_sites,
        w9_unexplained_resets,
        w9_area_jumps,
        w9_orphan_starts,
        graph_uphill_segments: graph_uphill,
        tight_bend_gt30_pct: if tb30_tot_m > 0.0 { 100.0 * tb30_bad_m / tb30_tot_m } else { 0.0 },
        tight_bend_gt30_len_km: tb30_tot_m * 1.0e-3,
        tight_bend_gt80_pct: if tb80_tot_m > 0.0 { 100.0 * tb80_bad_m / tb80_tot_m } else { 0.0 },
        tight_bend_gt80_len_km: tb80_tot_m * 1.0e-3,
        a2_net_straight_km: a2_net_max_m * 1.0e-3,
        a2_worst_span,
        sinuosity,
    };

    RiverNetwork { reaches, belt_segs, report }
}
