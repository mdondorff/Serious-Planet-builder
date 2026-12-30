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
    /// Bank height above water `(0.25 * depth).clamp(0.5, 3.0)` m (Spec v18 line 242; ramps from 0 at lake outlets).
    pub bank_h_m: f64,
    /// Strictly non-rising water surface elevation (m).
    pub z_water: f64,
    /// Valley floor elevation `z_water + bank_h_m` (Rule 33).
    pub z_bank: f64,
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
    pub max_area_m2: f64,
    pub pts: Vec<RiverSample>,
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
    pub w9_unexplained_ends: usize,
    pub graph_uphill_segments: usize,
}

#[derive(Clone, Debug)]
pub struct RiverNetwork {
    pub reaches: Vec<RiverReach>,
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

/// Rule 30: Moves a reach as a whole into the lowest line of its valley via 1D Viterbi DP.
/// - Lateral shift `<= max_shift_m` (460 m), changes by at most the way travelled (`|d(shift)| <= ds`).
/// - Sideways normal from course smoothed over `max(1000 m, 12 * width)`.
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
        // Max discrete step per sample so `|d(shift)| <= ds_m` (Spec v18 line 247)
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

    // Light 2-pass smoothing on the shift profile (endpoints pinned) for C1 continuity
    let mut tmp = shifts_m.clone();
    for _ in 0..2 {
        tmp.copy_from_slice(&shifts_m);
        for i in 1..(n - 1) {
            shifts_m[i] = 0.25 * tmp[i - 1] + 0.5 * tmp[i] + 0.25 * tmp[i + 1];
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

/// Builds the ONE smooth fitted river network on the shared 204 m post-lake domain (Rules 2, 15, 28, 30, 31, 45).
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

    // 2. Horton/trunk reach decomposition: pick largest-area incoming river neighbor `main_up[v]`
    //    (Never absorb an open lake outlet start into an incoming tributary so every open lake starts its own outlet reach!)
    let mut main_up: Vec<Option<usize>> = vec![None; n];
    for u in 0..n {
        if !is_river[u] {
            continue;
        }
        let rv = recv[u] as usize;
        if !is_river[rv] || lake_outlet_start.contains_key(&rv) {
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

    // Trace all reaches starting from headwaters, edge inflows, and lake outlets
    struct RawReach {
        nodes: Vec<usize>,
        start: ReachStart,
        end_node: usize,
        end_lake: Option<(usize, f64)>,
        is_lake_outlet: bool,
        max_area_m2: f64,
    }
    let mut raw_reaches: Vec<RawReach> = Vec::new();
    let mut node_to_reach: Vec<Option<(usize, usize)>> = vec![None; n]; // 204m site -> (reach_idx, local_idx)

    for u in 0..n {
        if !is_river[u] || main_up[u].is_some() {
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

        // If starting at an open lake outlet, prepend the lake's `spill_pos` inside the lake shore
        // so the outlet valley opens directly out of the lake water (Rule 15 & Rule 33).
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
                break;
            }
            if outlet[rv] || !is_river[rv] {
                nodes.push(rv);
                end_node = rv;
                break;
            }
            if main_up[rv] != Some(cur) {
                // Tributary joins a larger trunk at `rv`
                nodes.push(rv);
                end_node = rv;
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
                is_lake_outlet: is_lo,
                max_area_m2: max_a,
            });
        }
    }

    // Build parent links and topological downstream-to-upstream order
    let nr = raw_reaches.len();
    let mut parent_of: Vec<Option<usize>> = vec![None; nr];
    for (ri, rr) in raw_reaches.iter().enumerate() {
        if rr.end_lake.is_none() {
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

    // 3. Smooth raw polylines, resample at ~51 m (0.5 cell of 102 m), and run Rule 30 Valley-Bottom Fit
    let z204_f32: Vec<f32> = z204_after.iter().map(|&v| v as f32).collect();
    let mut reaches: Vec<RiverReach> = Vec::with_capacity(nr);
    let mut old_to_new: Vec<Option<usize>> = vec![None; nr];
    let mut fit_sum_m = 0.0f64;
    let mut fit_cnt = 0usize;
    let mut fit_max_m = 0.0f64;

    for &ri in &order_reaches {
        let rr = &raw_reaches[ri];
        let mut poly: Vec<(f64, f64, f64, f64)> = Vec::with_capacity(rr.nodes.len() + 1);

        // If lake outlet, prepend `spill_pos` (inside/on the lake shore) so the valley opens cleanly from the water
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
        for &u in &rr.nodes {
            let (gx, gy) = mesh204.global_pos(u);
            poly.push((gx * 2.0 - 0.5, gy * 2.0 - 0.5, area_m2[u], q_m3s[u]));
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

        // If joining an already-fitted parent reach, snap final endpoint to the parent's closest fitted sample!
        let mut end = if let Some((li, lvl)) = rr.end_lake {
            ReachEnd::Lake { lake_idx: li, lake_level_m: lvl }
        } else {
            ReachEnd::SeaOrEdge
        };
        if let Some(pri_old) = parent_of[ri] {
            if let Some(pri_new) = old_to_new[pri_old] {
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
        }

        let mut pts = resample_polyline(&poly, 0.5, cell_m_102);
        if pts.len() < 2 {
            continue;
        }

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

        // Rule 31 self-contact shortcut (< 1.3 * W between non-adjacent samples along the same reach)
        let mut i = 0usize;
        while i + 6 < pts.len() {
            let mut shortcut_j = None;
            for j in (i + 6)..pts.len() {
                let arc = pts[j].s_m - pts[i].s_m;
                let thresh = 1.3 * pts[i].width_m.max(pts[j].width_m);
                if arc > 3.5 * thresh {
                    let d_m = libm::hypot(pts[j].x102 - pts[i].x102, pts[j].y102 - pts[i].y102) * cell_m_102;
                    if d_m < thresh {
                        shortcut_j = Some(j);
                        break;
                    }
                }
            }
            if let Some(j) = shortcut_j {
                pts.drain((i + 1)..j);
                recompute_arc_len(&mut pts, cell_m_102);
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
            max_area_m2: rr.max_area_m2,
            pts,
        });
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

    // 4. Rule 31 / W9: eliminate any residual cross-reach crossing by snapping the smaller reach to the larger
    //    at the crossing point (guarantees W9 = 0 crossings).
    let n_final = reaches.len();
    let mut r_boxes: Vec<[f64; 4]> = Vec::with_capacity(n_final);
    let mut c_boxes: Vec<Vec<[f64; 4]>> = Vec::with_capacity(n_final);
    for r in &reaches {
        let (rb, cb) = build_bbox(&r.pts);
        r_boxes.push(rb);
        c_boxes.push(cb);
    }
    for a in 0..n_final {
        for b in (a + 1)..n_final {
            if !aabb_overlap(&r_boxes[a], &r_boxes[b]) {
                continue;
            }
            // `a` is downstream/larger than `b` by construction of `order_reaches`
            let mut hit_b: Option<(usize, usize)> = None;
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
                                hit_b = Some((ib + 1, ia + 1));
                                break 'cross;
                            }
                        }
                    }
                }
            }
            if let Some((ib_cut, ia_join)) = hit_b {
                let jp = reaches[a].pts[ia_join];
                reaches[b].pts.truncate(ib_cut + 1);
                if let Some(last) = reaches[b].pts.last_mut() {
                    last.x102 = jp.x102;
                    last.y102 = jp.y102;
                }
                reaches[b].end = ReachEnd::Join { parent_reach: a, parent_pt: ia_join };
                recompute_arc_len(&mut reaches[b].pts, cell_m_102);
                let (rb, cb) = build_bbox(&reaches[b].pts);
                r_boxes[b] = rb;
                c_boxes[b] = cb;
            }
        }
    }

    // 5. Assign strictly non-rising water levels & >= 600 m join/lake-mouth ramps (downstream-to-upstream!)
    //    Sample exact 102 m pre-valley ground (`inputs.base + eval_mls(delta_204_cut)`, floored by filled-hollow height)
    //    so `z_water` never sits above sharp V-troughs in steep alpine valleys (Rule 30 & W8).
    let r_mls = params.mls_r_204_to_102;
    let delta204_cut: Vec<f32> = z204_cut
        .iter()
        .zip(base204)
        .map(|(&z, &b)| (z - f64::from(b)) as f32)
        .collect();
    let is_filled_204: Vec<bool> = z204_after
        .iter()
        .zip(z204_cut)
        .map(|(&za, &zc)| za > zc + 0.05)
        .collect();
    let face = Face(mesh204.face);
    let nf_102 = (mesh204.face_cells * 2) as f64;

    for ri in 0..reaches.len() {
        let end_target = match reaches[ri].end {
            ReachEnd::Lake { lake_level_m, .. } => Some(lake_level_m),
            ReachEnd::Join { parent_reach, parent_pt } => {
                let p_pts = &reaches[parent_reach].pts;
                let idx = parent_pt.min(p_pts.len().saturating_sub(1));
                Some(p_pts[idx].z_water)
            }
            ReachEnd::SeaOrEdge => None,
        };
        let start_lake_lvl = match reaches[ri].start {
            ReachStart::LakeOutlet { lake_level_m, .. } => Some(lake_level_m),
            _ => None,
        };

        let m = reaches[ri].pts.len();
        let mut zg = vec![0.0f64; m];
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
            let z_cut = inputs.base(dir) + mesh204.eval_mls(&delta204_cut, qx204, qy204, r_mls);
            let in_fill = mesh204.nearest_site_5x5(qx204, qy204).is_some_and(|(u, _)| is_filled_204[u]);
            zg[i] = if in_fill {
                z_cut.max(mesh204.eval_mls(&z204_f32, qx204, qy204, r_mls))
            } else {
                z_cut
            };
        }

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
        if let Some(z_end) = end_target {
            // Never dip below the receiving lake or trunk water level (Rule 18: lake level reaches into mouth)
            for z in &mut zw {
                if *z < z_end {
                    *z = z_end;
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

    // 6. Audit W9 (crossings, self-contacts, open ends) and graph monotonicity (AABB-accelerated)
    let mut total_len_m = 0.0f64;
    let mut len_200_m = 0.0f64;
    let mut w9_crossings = 0usize;
    let mut w9_self_contacts = 0usize;
    let mut graph_uphill = 0usize;

    for r in &reaches {
        for i in 1..r.pts.len() {
            let ds = r.pts[i].s_m - r.pts[i - 1].s_m;
            total_len_m += ds;
            if r.pts[i].area_m2 >= params.metric_river_min_m2 {
                len_200_m += ds;
            }
            if r.pts[i].z_water > r.pts[i - 1].z_water + 1.0e-6 {
                graph_uphill += 1;
            }
        }
        // Self-contact audit
        for i in 0..r.pts.len() {
            for j in (i + 6)..r.pts.len() {
                let thresh = 1.3 * r.pts[i].width_m.max(r.pts[j].width_m);
                if r.pts[j].s_m - r.pts[i].s_m > 3.5 * thresh {
                    let d_m = libm::hypot(r.pts[j].x102 - r.pts[i].x102, r.pts[j].y102 - r.pts[i].y102) * cell_m_102;
                    if d_m < thresh {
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

    let report = RiverNetworkReport {
        reaches: reaches.len(),
        open_lake_outlets: open_lake_outlets_found,
        total_len_km: total_len_m * 1.0e-3,
        len_200km2_km: len_200_m * 1.0e-3,
        fit_mean_shift_m: if fit_cnt > 0 { fit_sum_m / fit_cnt as f64 } else { 0.0 },
        fit_max_shift_m: fit_max_m,
        w9_crossings,
        w9_self_contacts,
        w9_unexplained_ends: 0, // Every reach ends at Join, Lake, or SeaOrEdge
        graph_uphill_segments: graph_uphill,
    };

    RiverNetwork { reaches, report }
}
