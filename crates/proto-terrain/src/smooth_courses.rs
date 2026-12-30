//! Spec v18 Rule 29 — Smooth river courses between the 814 m and 204 m levels.
//!
//! 1. Fixed rivers (`>= fixed_river_min_m2`, 300 km^2) undergo `passes` (6) synchronous
//!    `[1/4, 1/2, 1/4]` smoothing passes along `(largest-area upstream, self, downstream)`.
//!    Sources, mouths, and lake-shore endpoints stay pinned; tributaries share the join
//!    vertex so joins never disconnect; bed levels stay attached to their vertices.
//! 2. The 814 m erosion delta moves along with the smoothed courses: when 204 m reads
//!    `coarse.delta_z` (and pre-erosion lake constraints), it queries at `(qx - sx, qy - sy)`
//!    where `(sx, sy)` is the smooth shift field weighted by `exp(-d^2 / (2*sigma^2)) / (d^2 + c0)`
//!    and smoothly faded to zero with distance from the smoothed river segments.

use planet_core::smoothstep;

use crate::lakes::PreErosionLakes814;
use crate::voronoi::CompactVoronoi;

/// Smoothed 814 m river vertex in global 814 m cell coordinates.
#[derive(Clone, Copy, Debug)]
struct SmoothNode {
    x_new: f64,
    y_new: f64,
    sx: f64,
    sy: f64,
}

/// Smoothed 814 m river segment in `new` global 814 m cell coordinates.
#[derive(Clone, Copy, Debug)]
struct SmoothSeg {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}

/// Result of Rule 29 smooth courses on an 814 m solve.
pub struct SmoothCourses814 {
    /// Smoothed global 814 m coordinates for every site `0..n` (unchanged outside the smoothed network).
    pub pos_new: Vec<(f64, f64)>,
    /// Smooth spatial shift field `(sx, sy)` in 814 m cell units for shifting the 814 m -> 204 m read.
    pub shift_field: CourseShiftField,
    /// Summary diagnostics.
    pub smoothed_nodes: usize,
    pub pinned_endpoints: usize,
    pub max_shift_cells: f64,
    pub mean_shift_cells: f64,
}

/// Spatial-grid accelerated shift field `(sx, sy)` in global 814 m cell units.
#[derive(Clone, Debug)]
pub struct CourseShiftField {
    sigma: f64,
    inv_2sig2: f64,
    c0: f64,
    r_taper: f64,
    r_max: f64,
    r_max2: f64,
    bin_size: f64,
    bx0: isize,
    by0: isize,
    bw: usize,
    bh: usize,
    nodes: Vec<SmoothNode>,
    node_bin_off: Vec<u32>,
    node_bin_idx: Vec<u32>,
    segs: Vec<SmoothSeg>,
    seg_bin_off: Vec<u32>,
    seg_bin_idx: Vec<u32>,
}

impl CourseShiftField {
    pub fn empty() -> Self {
        Self {
            sigma: 2.5,
            inv_2sig2: 1.0 / (2.0 * 2.5 * 2.5),
            c0: 0.3,
            r_taper: 7.5,
            r_max: 10.0,
            r_max2: 100.0,
            bin_size: 4.0,
            bx0: 0,
            by0: 0,
            bw: 0,
            bh: 0,
            nodes: Vec::new(),
            node_bin_off: Vec::new(),
            node_bin_idx: Vec::new(),
            segs: Vec::new(),
            seg_bin_off: Vec::new(),
            seg_bin_idx: Vec::new(),
        }
    }

    fn build(nodes: Vec<SmoothNode>, segs: Vec<SmoothSeg>, sigma: f64, c0: f64) -> Self {
        let r_taper = 3.0 * sigma;
        let r_max = 4.0 * sigma;
        let r_max2 = r_max * r_max;
        let inv_2sig2 = 0.5 / (sigma * sigma);
        let bin_size = 4.0_f64;

        if nodes.is_empty() {
            return Self::empty();
        }

        let mut min_x = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for nd in &nodes {
            min_x = min_x.min(nd.x_new);
            max_x = max_x.max(nd.x_new);
            min_y = min_y.min(nd.y_new);
            max_y = max_y.max(nd.y_new);
        }

        let bx0 = libm::floor(min_x / bin_size) as isize - 1;
        let by0 = libm::floor(min_y / bin_size) as isize - 1;
        let bx1 = libm::floor(max_x / bin_size) as isize + 1;
        let by1 = libm::floor(max_y / bin_size) as isize + 1;
        let bw = (bx1 - bx0 + 1).max(1) as usize;
        let bh = (by1 - by0 + 1).max(1) as usize;
        let nbins = bw * bh;

        // CSR grid for point nodes (each node lives in exactly one bin)
        let mut n_cnt = vec![0u32; nbins];
        for nd in &nodes {
            let bx = (libm::floor(nd.x_new / bin_size) as isize - bx0).clamp(0, bw as isize - 1) as usize;
            let by = (libm::floor(nd.y_new / bin_size) as isize - by0).clamp(0, bh as isize - 1) as usize;
            n_cnt[by * bw + bx] += 1;
        }
        let mut node_bin_off = vec![0u32; nbins + 1];
        for b in 0..nbins {
            node_bin_off[b + 1] = node_bin_off[b] + n_cnt[b];
        }
        let mut node_bin_idx = vec![0u32; nodes.len()];
        let mut cur = node_bin_off[..nbins].to_vec();
        for (i, nd) in nodes.iter().enumerate() {
            let bx = (libm::floor(nd.x_new / bin_size) as isize - bx0).clamp(0, bw as isize - 1) as usize;
            let by = (libm::floor(nd.y_new / bin_size) as isize - by0).clamp(0, bh as isize - 1) as usize;
            let b = by * bw + bx;
            node_bin_idx[cur[b] as usize] = i as u32;
            cur[b] += 1;
        }

        // CSR grid for river segments (inserted into every bin overlapping the segment bbox)
        let mut s_cnt = vec![0u32; nbins];
        for sg in &segs {
            let sx0 = (libm::floor(sg.x0.min(sg.x1) / bin_size) as isize - bx0).clamp(0, bw as isize - 1) as usize;
            let sx1 = (libm::floor(sg.x0.max(sg.x1) / bin_size) as isize - bx0).clamp(0, bw as isize - 1) as usize;
            let sy0 = (libm::floor(sg.y0.min(sg.y1) / bin_size) as isize - by0).clamp(0, bh as isize - 1) as usize;
            let sy1 = (libm::floor(sg.y0.max(sg.y1) / bin_size) as isize - by0).clamp(0, bh as isize - 1) as usize;
            for by in sy0..=sy1 {
                for bx in sx0..=sx1 {
                    s_cnt[by * bw + bx] += 1;
                }
            }
        }
        let mut seg_bin_off = vec![0u32; nbins + 1];
        for b in 0..nbins {
            seg_bin_off[b + 1] = seg_bin_off[b] + s_cnt[b];
        }
        let mut seg_bin_idx = vec![0u32; seg_bin_off[nbins] as usize];
        let mut scur = seg_bin_off[..nbins].to_vec();
        for (i, sg) in segs.iter().enumerate() {
            let sx0 = (libm::floor(sg.x0.min(sg.x1) / bin_size) as isize - bx0).clamp(0, bw as isize - 1) as usize;
            let sx1 = (libm::floor(sg.x0.max(sg.x1) / bin_size) as isize - bx0).clamp(0, bw as isize - 1) as usize;
            let sy0 = (libm::floor(sg.y0.min(sg.y1) / bin_size) as isize - by0).clamp(0, bh as isize - 1) as usize;
            let sy1 = (libm::floor(sg.y0.max(sg.y1) / bin_size) as isize - by0).clamp(0, bh as isize - 1) as usize;
            for by in sy0..=sy1 {
                for bx in sx0..=sx1 {
                    let b = by * bw + bx;
                    seg_bin_idx[scur[b] as usize] = i as u32;
                    scur[b] += 1;
                }
            }
        }

        Self {
            sigma,
            inv_2sig2,
            c0,
            r_taper,
            r_max,
            r_max2,
            bin_size,
            bx0,
            by0,
            bw,
            bh,
            nodes,
            node_bin_off,
            node_bin_idx,
            segs,
            seg_bin_off,
            seg_bin_idx,
        }
    }

    /// Evaluates the smooth ground shift `(sx, sy)` at query point `(qx, qy)` in global 814 m cells.
    /// To pull the old 814 m valley under the new smoothed course, read `coarse.delta_z` at `(qx - sx, qy - sy)`.
    #[inline]
    pub fn eval_shift(&self, qx: f64, qy: f64) -> (f64, f64) {
        if self.nodes.is_empty() || self.bw == 0 || self.bh == 0 {
            return (0.0, 0.0);
        }
        let ix0 = libm::floor((qx - self.r_max) / self.bin_size) as isize - self.bx0;
        let ix1 = libm::floor((qx + self.r_max) / self.bin_size) as isize - self.bx0;
        let iy0 = libm::floor((qy - self.r_max) / self.bin_size) as isize - self.by0;
        let iy1 = libm::floor((qy + self.r_max) / self.bin_size) as isize - self.by0;
        if ix1 < 0 || iy1 < 0 || ix0 >= self.bw as isize || iy0 >= self.bh as isize {
            return (0.0, 0.0);
        }
        let bx0 = ix0.max(0) as usize;
        let bx1 = ix1.min(self.bw as isize - 1) as usize;
        let by0 = iy0.max(0) as usize;
        let by1 = iy1.min(self.bh as isize - 1) as usize;

        let mut sum_w = 0.0f64;
        let mut sum_sx = 0.0f64;
        let mut sum_sy = 0.0f64;
        let mut min_pt_d2 = f64::INFINITY;

        for by in by0..=by1 {
            let row = by * self.bw;
            for bx in bx0..=bx1 {
                let b = row + bx;
                let s = self.node_bin_off[b] as usize;
                let e = self.node_bin_off[b + 1] as usize;
                for &ni in &self.node_bin_idx[s..e] {
                    let nd = &self.nodes[ni as usize];
                    let dx = qx - nd.x_new;
                    let dy = qy - nd.y_new;
                    let d2 = dx * dx + dy * dy;
                    if d2 >= self.r_max2 {
                        continue;
                    }
                    if d2 < min_pt_d2 {
                        min_pt_d2 = d2;
                    }
                    let w = libm::exp(-d2 * self.inv_2sig2) / (d2 + self.c0);
                    sum_w += w;
                    sum_sx += w * nd.sx;
                    sum_sy += w * nd.sy;
                }
            }
        }

        if sum_w <= 0.0 {
            return (0.0, 0.0);
        }

        // Exact distance to the nearest smoothed river segment so the fade stays 1.0 uniformly
        // along every river edge (no scalloping between 814 m vertices) and hits exact 0 at r_max.
        let mut min_seg_d2 = min_pt_d2;
        for by in by0..=by1 {
            let row = by * self.bw;
            for bx in bx0..=bx1 {
                let b = row + bx;
                let s = self.seg_bin_off[b] as usize;
                let e = self.seg_bin_off[b + 1] as usize;
                for &si in &self.seg_bin_idx[s..e] {
                    let sg = &self.segs[si as usize];
                    let vx = sg.x1 - sg.x0;
                    let vy = sg.y1 - sg.y0;
                    let len2 = vx * vx + vy * vy;
                    let t = if len2 > 1e-18 {
                        (((qx - sg.x0) * vx + (qy - sg.y0) * vy) / len2).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let dx = qx - (sg.x0 + t * vx);
                    let dy = qy - (sg.y0 + t * vy);
                    let d2 = dx * dx + dy * dy;
                    if d2 < min_seg_d2 {
                        min_seg_d2 = d2;
                    }
                }
            }
        }

        if min_seg_d2 >= self.r_max2 {
            return (0.0, 0.0);
        }
        let d_seg = min_seg_d2.sqrt();
        let fade = libm::exp(-min_seg_d2 * self.inv_2sig2) * (1.0 - smoothstep(self.r_taper, self.r_max, d_seg));
        let inv_w = fade / sum_w;
        (sum_sx * inv_w, sum_sy * inv_w)
    }

    #[allow(dead_code)]
    pub fn sigma(&self) -> f64 {
        self.sigma
    }
}

/// Applies Spec v18 Rule 29 smooth courses to the `>= fixed_river_min_m2` 814 m river graph.
pub fn build_smooth_courses_814(
    mesh: &CompactVoronoi,
    recv: &[i32],
    geo_area: &[f64],
    outlet: &[bool],
    pre_lakes: Option<&PreErosionLakes814>,
    fixed_river_min_m2: f64,
    passes: usize,
    sigma_cells: f64,
    c0: f64,
) -> SmoothCourses814 {
    let n = mesh.len();
    let mut pos_old = Vec::with_capacity(n);
    for u in 0..n {
        pos_old.push(mesh.global_pos(u));
    }
    let mut pos_new = pos_old.clone();

    let is_lake = |u: usize| pre_lakes.is_some_and(|pl| pl.is_any_lake_cell[u]);

    // Identify active `>= fixed_river_min_m2` river edges and their endpoints.
    let mut in_net = vec![false; n];
    let mut down: Vec<Option<usize>> = vec![None; n];
    let mut best_up: Vec<Option<(usize, f64)>> = vec![None; n];

    for u in 0..n {
        if outlet[u] || geo_area[u] < fixed_river_min_m2 || is_lake(u) {
            continue;
        }
        let r = recv[u];
        if r < 0 {
            continue;
        }
        let rv = r as usize;
        if is_lake(rv) {
            // Mouth entering a pre-erosion lake: `u` stays pinned at lake shore.
            continue;
        }
        in_net[u] = true;
        in_net[rv] = true;
        down[u] = Some(rv);

        // Pick largest-area upstream active neighbor (deterministic tie-break: smallest index `u`).
        let replace = match best_up[rv] {
            None => true,
            Some((prev_u, prev_a)) => {
                geo_area[u] > prev_a || (geo_area[u] == prev_a && u < prev_u)
            }
        };
        if replace {
            best_up[rv] = Some((u, geo_area[u]));
        }
    }

    // Synchronous Jacobi passes: 1/4 upstream (largest area), 1/2 self, 1/4 downstream.
    // Sources (`best_up[u].is_none()`) and mouths (`down[u].is_none()`) stay pinned.
    // Tributaries share the join vertex `rv` so joins stay joined automatically.
    let mut prev = pos_new.clone();
    for _ in 0..passes {
        prev.copy_from_slice(&pos_new);
        for u in 0..n {
            if let (Some((up_u, _)), Some(dn_u)) = (best_up[u], down[u]) {
                pos_new[u] = (
                    0.25 * prev[up_u].0 + 0.5 * prev[u].0 + 0.25 * prev[dn_u].0,
                    0.25 * prev[up_u].1 + 0.5 * prev[u].1 + 0.25 * prev[dn_u].1,
                );
            }
        }
    }

    let mut nodes = Vec::new();
    let mut segs = Vec::new();
    let mut smoothed_nodes = 0usize;
    let mut pinned_endpoints = 0usize;
    let mut max_shift_cells = 0.0f64;
    let mut sum_shift_cells = 0.0f64;

    for u in 0..n {
        if !in_net[u] {
            continue;
        }
        let sx = pos_new[u].0 - pos_old[u].0;
        let sy = pos_new[u].1 - pos_old[u].1;
        let mag = (sx * sx + sy * sy).sqrt();
        if best_up[u].is_some() && down[u].is_some() {
            smoothed_nodes += 1;
            sum_shift_cells += mag;
            if mag > max_shift_cells {
                max_shift_cells = mag;
            }
        } else {
            pinned_endpoints += 1;
        }
        nodes.push(SmoothNode {
            x_new: pos_new[u].0,
            y_new: pos_new[u].1,
            sx,
            sy,
        });
        if let Some(rv) = down[u] {
            segs.push(SmoothSeg {
                x0: pos_new[u].0,
                y0: pos_new[u].1,
                x1: pos_new[rv].0,
                y1: pos_new[rv].1,
            });
        }
    }

    let mean_shift_cells = if smoothed_nodes > 0 {
        sum_shift_cells / smoothed_nodes as f64
    } else {
        0.0
    };

    let shift_field = CourseShiftField::build(nodes, segs, sigma_cells, c0);
    SmoothCourses814 {
        pos_new,
        shift_field,
        smoothed_nodes,
        pinned_endpoints,
        max_shift_cells,
        mean_shift_cells,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shift_field_matches_on_river_and_fades_to_zero() {
        let nodes = vec![
            SmoothNode { x_new: 10.0, y_new: 10.0, sx: 0.0, sy: 0.0 },
            SmoothNode { x_new: 11.0, y_new: 10.0, sx: 0.0, sy: 0.5 },
            SmoothNode { x_new: 12.0, y_new: 10.0, sx: 0.0, sy: 0.5 },
            SmoothNode { x_new: 13.0, y_new: 10.0, sx: 0.0, sy: 0.0 },
        ];
        let segs = vec![
            SmoothSeg { x0: 10.0, y0: 10.0, x1: 11.0, y1: 10.0 },
            SmoothSeg { x0: 11.0, y0: 10.0, x1: 12.0, y1: 10.0 },
            SmoothSeg { x0: 12.0, y0: 10.0, x1: 13.0, y1: 10.0 },
        ];
        let field = CourseShiftField::build(nodes, segs, 2.5, 0.3);

        // Right on the smoothed interior segment midpoint: positive shift near 0.4–0.5
        let (sx_mid, sy_mid) = field.eval_shift(11.5, 10.0);
        assert!(sx_mid.abs() < 1e-12);
        assert!(sy_mid > 0.35 && sy_mid <= 0.50, "mid shift={sy_mid}");

        // Monotonic fade away from the river
        let (_, sy_2) = field.eval_shift(11.5, 12.5);
        let (_, sy_5) = field.eval_shift(11.5, 15.0);
        let (_, sy_11) = field.eval_shift(11.5, 21.0);
        assert!(sy_2 > 0.15 && sy_2 < sy_mid, "sy_2={sy_2}");
        assert!(sy_5 > 0.01 && sy_5 < sy_2, "sy_5={sy_5}");
        assert_eq!(sy_11, 0.0, "must hit exact zero beyond cutoff");
    }
}
