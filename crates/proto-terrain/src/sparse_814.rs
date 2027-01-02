//! Sparse O(|dirty|) incremental primitives for Step 8 Part A (814 m editing).
//!
//! All algorithms in this module are engineered for **0 bit-diffs (0 ULP)** against
//! the dense reference solver in [`crate::edit_814::solve_814`], while touching only
//! `O(|dirty|)` sites instead of scanning all `N` sites:
//!
//! - [`StampSet`] / [`SparseScratch`]: reusable generation-stamped membership sets
//!   (`O(1)` clear, zero per-step `vec![false; n]` allocations).
//! - [`incremental_steepest_recv`]: updates `recv` only on `changed_sites` and their
//!   1-ring Voronoi neighbors.
//! - [`incremental_exit_base`]: updates `exit_b` only along affected `recv0` upstream trees.
//! - [`incremental_breach`]: pull-based descending `(filled0, gx, gy)` breach over the
//!   dirty downstream cone (using `global_pos` distance to match dense breach to 0 ULP).
//! - [`incremental_mfd_and_geo`]: pull-based descending `(filled, gx, gy)` MFD discharge
//!   and geometric area update over the dirty downstream cone, summing higher donors in
//!   exact descending `(filled, gx, gy)` order for 0-ULP IEEE-754 bit-exactness.
//! - [`sparse_forward_dirty`] & [`sparse_backward_cone`]: min-heap upstream + 1-ring
//!   forward dirty propagation and max-heap downstream + 1-ring backward causal cone
//!   returning exact ascending-`order` `need_sp_lists` and `need_diff_lists`.
//! - [`run_sparse_steps`]: executes the `steps` interleaved stream-power + diffusion
//!   passes over `need_sp_lists` / `need_diff_lists` (parallelizing diffusion when
//!   `len >= 2048`), supports the Item A.4 planted fault, and restores only
//!   `need_sp_lists[0] \ d_final` (zero `O(N)` restore loop).

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, VecDeque};
use std::time::Instant;

use crate::lakes::PreErosionLakes814;
use crate::params::MeshLevelParams;
use crate::voronoi::CompactVoronoi;

/// Parallelism threshold for sparse diffusion (matches worker count overhead break-even).
pub const SPARSE_DIFF_PAR_MIN: usize = 2048;

/// Reusable `O(1)`-clear membership set backed by a `u32` generation stamp array.
#[derive(Clone, Debug)]
pub struct StampSet {
    stamps: Vec<u32>,
    epoch: u32,
}

impl StampSet {
    pub fn new(n: usize) -> Self {
        Self {
            stamps: vec![0u32; n],
            epoch: 1,
        }
    }

    #[inline]
    pub fn ensure_len(&mut self, n: usize) {
        if self.stamps.len() != n {
            self.stamps.clear();
            self.stamps.resize(n, 0);
            self.epoch = 1;
        }
    }

    /// Clears the set in `O(1)` by bumping the generation counter (wraps safely every ~4e9 clears).
    #[inline]
    pub fn clear(&mut self) {
        if self.epoch == u32::MAX {
            self.stamps.fill(0);
            self.epoch = 1;
        } else {
            self.epoch += 1;
        }
    }

    #[inline]
    pub fn contains(&self, u: usize) -> bool {
        self.stamps[u] == self.epoch
    }

    /// Inserts `u`, returning `true` if `u` was not already present in the current epoch.
    #[inline]
    pub fn insert(&mut self, u: usize) -> bool {
        let slot = &mut self.stamps[u];
        if *slot == self.epoch {
            false
        } else {
            *slot = self.epoch;
            true
        }
    }
}

/// Reusable scratch buffers shared across rounds to eliminate per-round `O(N)` allocations.
pub struct SparseScratch {
    pub stamp_a: StampSet,
    pub stamp_b: StampSet,
    pub stamp_c: StampSet,
    min_heap: BinaryHeap<MinNode>,
    max_heap: BinaryHeap<MaxNode>,
    frontier_a: Vec<usize>,
    frontier_b: Vec<usize>,
    bfs_queue: VecDeque<usize>,
    path_buf: Vec<usize>,
    cur_set: Vec<u32>,
    nbr_v: Vec<usize>,
    nbr_w: Vec<f64>,
    nbr_d: Vec<f64>,
    z_diff_vals: Vec<f64>,
    edge_pool: Vec<(u32, f64)>,
    edge_index: HashMap<u32, (u32, u8)>,
}

impl SparseScratch {
    pub fn new(n: usize) -> Self {
        Self {
            stamp_a: StampSet::new(n),
            stamp_b: StampSet::new(n),
            stamp_c: StampSet::new(n),
            min_heap: BinaryHeap::new(),
            max_heap: BinaryHeap::new(),
            frontier_a: Vec::new(),
            frontier_b: Vec::new(),
            bfs_queue: VecDeque::new(),
            path_buf: Vec::new(),
            cur_set: Vec::new(),
            nbr_v: Vec::with_capacity(24),
            nbr_w: Vec::with_capacity(24),
            nbr_d: Vec::with_capacity(24),
            z_diff_vals: Vec::new(),
            edge_pool: Vec::new(),
            edge_index: HashMap::new(),
        }
    }

    #[inline]
    pub fn ensure_len(&mut self, n: usize) {
        self.stamp_a.ensure_len(n);
        self.stamp_b.ensure_len(n);
        self.stamp_c.ensure_len(n);
    }
}

/// Min-heap node ordered ascending by canonical `(filled[u], gx, gy)` (matches `voronoi_priority_flood`).
#[derive(Clone, Copy)]
struct MinNode {
    z: f64,
    gx: u32,
    gy: u32,
    idx: u32,
}

impl MinNode {
    #[inline]
    fn new(mesh: &CompactVoronoi, z: f64, u: usize) -> Self {
        Self {
            z,
            gx: (mesh.i0 + u % mesh.w) as u32,
            gy: (mesh.j0 + u / mesh.w) as u32,
            idx: u as u32,
        }
    }
}

impl PartialEq for MinNode {
    fn eq(&self, other: &Self) -> bool {
        self.z.to_bits() == other.z.to_bits() && self.gx == other.gx && self.gy == other.gy
    }
}
impl Eq for MinNode {}
impl PartialOrd for MinNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for MinNode {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .z
            .total_cmp(&self.z)
            .then_with(|| other.gx.cmp(&self.gx))
            .then_with(|| other.gy.cmp(&self.gy))
    }
}

/// Max-heap node ordered descending by canonical `(filled[u], gx, gy)` (matches `order.iter().rev()`).
#[derive(Clone, Copy)]
struct MaxNode {
    z: f64,
    gx: u32,
    gy: u32,
    idx: u32,
}

impl MaxNode {
    #[inline]
    fn new(mesh: &CompactVoronoi, z: f64, u: usize) -> Self {
        Self {
            z,
            gx: (mesh.i0 + u % mesh.w) as u32,
            gy: (mesh.j0 + u / mesh.w) as u32,
            idx: u as u32,
        }
    }
}

impl PartialEq for MaxNode {
    fn eq(&self, other: &Self) -> bool {
        self.z.to_bits() == other.z.to_bits() && self.gx == other.gx && self.gy == other.gy
    }
}
impl Eq for MaxNode {}
impl PartialOrd for MaxNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for MaxNode {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        self.z
            .total_cmp(&other.z)
            .then_with(|| self.gx.cmp(&other.gx))
            .then_with(|| self.gy.cmp(&other.gy))
    }
}

/// Canonical ascending comparator matching `voronoi_priority_flood` order `(filled[u], gx, gy)`.
#[inline]
fn cmp_asc_key(w: usize, filled: &[f64], a: u32, b: u32) -> Ordering {
    let ua = a as usize;
    let ub = b as usize;
    filled[ua]
        .total_cmp(&filled[ub])
        .then_with(|| (ua % w).cmp(&(ub % w)))
        .then_with(|| (ua / w).cmp(&(ub / w)))
}

#[inline]
fn sort_asc_by_filled(mesh: &CompactVoronoi, filled: &[f64], sites: &mut [u32]) {
    let w = mesh.w;
    sites.sort_unstable_by(|&a, &b| cmp_asc_key(w, filled, a, b));
}

/// Incrementally updates steepest-descent receivers `recv` (with `forced_recv` override)
/// only on `changed_sites` and their 1-ring Voronoi neighbors.
///
/// Returns all sites whose `recv[w]` actually changed.
pub fn incremental_steepest_recv(
    mesh: &CompactVoronoi,
    filled: &[f64],
    outlet: &[bool],
    forced_recv: &[i32],
    changed_sites: &[usize],
    recv: &mut [i32],
    scratch: &mut SparseScratch,
) -> Vec<usize> {
    if changed_sites.is_empty() {
        return Vec::new();
    }
    scratch.ensure_len(mesh.len());
    scratch.stamp_a.clear();
    scratch.frontier_a.clear();

    for &u in changed_sites {
        if scratch.stamp_a.insert(u) {
            scratch.frontier_a.push(u);
        }
        mesh.for_each_neighbor(u, |v, _| {
            if scratch.stamp_a.insert(v) {
                scratch.frontier_a.push(v);
            }
        });
    }

    let mut changed_recv = Vec::new();
    for &w in &scratch.frontier_a {
        let new_r = if outlet[w] {
            -1i32
        } else if forced_recv[w] >= 0 {
            forced_recv[w]
        } else {
            let fw = filled[w];
            let mut best_slope = 0.0f64;
            let mut best_v = -1i32;
            mesh.for_each_neighbor(w, |v, dist_m| {
                let df = fw - filled[v];
                if df > 0.0 {
                    let s = df / dist_m;
                    if s > best_slope {
                        best_slope = s;
                        best_v = v as i32;
                    }
                }
            });
            best_v
        };
        if recv[w] != new_r {
            recv[w] = new_r;
            changed_recv.push(w);
        }
    }
    changed_recv
}

/// Incrementally updates `exit_b` along steepest-descent chains (`recv0`) when `recv0` or
/// sink elevations (`z_src` where `recv0[u] < 0`) changed at `changed_recv_or_sink_sites`.
///
/// `z_src` must be `&z_eff` when `pre_lakes.is_some()` and `&z` otherwise, matching
/// `voronoi_exit_base` in `edit_814.rs`.
///
/// Returns all sites whose `exit_b[u]` changed in bits.
pub fn incremental_exit_base(
    mesh: &CompactVoronoi,
    z_src: &[f64],
    recv0: &[i32],
    changed_recv_or_sink_sites: &[usize],
    sea_level: f64,
    exit_b: &mut [f64],
    scratch: &mut SparseScratch,
) -> Vec<usize> {
    if changed_recv_or_sink_sites.is_empty() {
        return Vec::new();
    }
    let n = mesh.len();
    scratch.ensure_len(n);
    // stamp_a: untrusted seeds (changed_recv_or_sink_sites)
    // stamp_b: resolved during pass 1
    // stamp_c: already recorded in changed_exit_b
    scratch.stamp_a.clear();
    scratch.stamp_b.clear();
    scratch.stamp_c.clear();
    scratch.bfs_queue.clear();

    for &u in changed_recv_or_sink_sites {
        scratch.stamp_a.insert(u);
    }

    let mut changed_exit_b = Vec::new();

    // Pass 1: resolve every seed by walking downstream to the first sink or clean/resolved node.
    for &start in changed_recv_or_sink_sites {
        if scratch.stamp_b.contains(start) {
            continue;
        }
        scratch.path_buf.clear();
        let mut cur = start;
        let val = loop {
            if scratch.stamp_b.contains(cur) || !scratch.stamp_a.contains(cur) {
                break exit_b[cur];
            }
            scratch.path_buf.push(cur);
            let r = recv0[cur];
            if r < 0 {
                break z_src[cur].max(sea_level);
            }
            if scratch.path_buf.len() >= n {
                break sea_level;
            }
            cur = r as usize;
        };
        for &node in &scratch.path_buf {
            scratch.stamp_b.insert(node);
            if exit_b[node].to_bits() != val.to_bits() {
                exit_b[node] = val;
                if scratch.stamp_c.insert(node) {
                    changed_exit_b.push(node);
                }
                scratch.bfs_queue.push_back(node);
            }
        }
    }

    // Pass 2: propagate changed exit_b values upstream along reverse `recv0` edges.
    while let Some(w) = scratch.bfs_queue.pop_front() {
        let val = exit_b[w];
        let wi = w as i32;
        mesh.for_each_neighbor(w, |u, _| {
            if recv0[u] == wi && exit_b[u].to_bits() != val.to_bits() {
                exit_b[u] = val;
                if scratch.stamp_c.insert(u) {
                    changed_exit_b.push(u);
                }
                scratch.bfs_queue.push_back(u);
            }
        });
    }

    changed_exit_b
}

/// Exact `O(|affected|)` incremental update of `exit_b` matching `voronoi_exit_base`
/// (`mesh_erosion.rs:187-201`) to **0 bit-diffs** even when `forced_recv` introduces
/// uphill edges or cycles in `recv0`.
///
/// In `voronoi_exit_base`, `base` is initialized to `sea_level` and sites are visited in
/// ascending `(filled0, gx, gy)` order (`order0`). Therefore:
/// - Any edge `u -> r` with `(filled0[r], gx, gy) > (filled0[u], gx, gy)` (uphill `forced_recv`)
///   reads `base[r]` BEFORE `r` is visited, so `base[u] = sea_level` (synthetic sink).
/// - All remaining edges are strictly descending in `(filled0, gx, gy)`, forming an acyclic DAG
///   where cycles cannot occur and upstream BFS propagates only along strictly descending edges.
#[allow(clippy::too_many_arguments)]
pub fn incremental_exit_base_exact(
    mesh: &CompactVoronoi,
    z_src: &[f64],
    filled0: &[f64],
    recv0: &[i32],
    changed_recv_or_sink_sites: &[usize],
    sea_level: f64,
    exit_b: &mut [f64],
    scratch: &mut SparseScratch,
) -> Vec<usize> {
    if changed_recv_or_sink_sites.is_empty() {
        return Vec::new();
    }
    let n = mesh.len();
    let w_dim = mesh.w;
    scratch.ensure_len(n);
    // stamp_a: untrusted seeds (changed_recv_or_sink_sites)
    // stamp_b: resolved during pass 1
    // stamp_c: already recorded in changed_exit_b
    scratch.stamp_a.clear();
    scratch.stamp_b.clear();
    scratch.stamp_c.clear();
    scratch.bfs_queue.clear();

    for &u in changed_recv_or_sink_sites {
        scratch.stamp_a.insert(u);
    }

    let mut changed_exit_b = Vec::new();

    // Pass 1: resolve every seed by walking strictly descending `recv0` edges to the first
    // sink, uphill `forced_recv` edge (`sea_level`), or clean/resolved node.
    for &start in changed_recv_or_sink_sites {
        if scratch.stamp_b.contains(start) {
            continue;
        }
        scratch.path_buf.clear();
        let mut cur = start;
        let val = loop {
            if scratch.stamp_b.contains(cur) || !scratch.stamp_a.contains(cur) {
                break exit_b[cur];
            }
            scratch.path_buf.push(cur);
            let r = recv0[cur];
            if r < 0 {
                break z_src[cur].max(sea_level);
            }
            // Uphill edge in canonical ascending order: in `voronoi_exit_base`, `r` has not
            // been visited yet so `base[r]` is still `sea_level`.
            if cmp_asc_key(w_dim, filled0, r as u32, cur as u32) != Ordering::Less {
                break sea_level;
            }
            if scratch.path_buf.len() >= n {
                break sea_level;
            }
            cur = r as usize;
        };
        for &node in &scratch.path_buf {
            scratch.stamp_b.insert(node);
            if exit_b[node].to_bits() != val.to_bits() {
                exit_b[node] = val;
                if scratch.stamp_c.insert(node) {
                    changed_exit_b.push(node);
                }
                scratch.bfs_queue.push_back(node);
            }
        }
    }

    // Pass 2: propagate changed `exit_b` values upstream ONLY along strictly descending `recv0`
    // edges (`(filled0[w], gx, gy) < (filled0[u], gx, gy)`), matching `voronoi_exit_base`.
    while let Some(w) = scratch.bfs_queue.pop_front() {
        let val = exit_b[w];
        let wi = w as i32;
        mesh.for_each_neighbor(w, |u, _| {
            if recv0[u] == wi
                && cmp_asc_key(w_dim, filled0, w as u32, u as u32) == Ordering::Less
                && exit_b[u].to_bits() != val.to_bits()
            {
                exit_b[u] = val;
                if scratch.stamp_c.insert(u) {
                    changed_exit_b.push(u);
                }
                scratch.bfs_queue.push_back(u);
            }
        });
    }

    changed_exit_b
}

/// Statistics and changed-site list returned by [`incremental_breach`].
#[derive(Clone, Debug, Default)]
pub struct IncrementalBreachReport {
    pub cone_pts: usize,
    /// Sites whose post-breach `z_post[u]` differs in bits from `z_post_ref[u]`.
    pub changed_z_sites: Vec<usize>,
}

/// Pull-based incremental E3 breach over the dirty downstream `recv0` cone.
///
/// Exactness invariants (0 bit-diffs vs dense `edit_814.rs:918-941`):
/// - `z_post` must hold `z_post_ref` on all clean sites outside the dirty cone on entry;
///   only sites in the dirty cone are written.
/// - `dirty_seeds` must include every site where `z_pre`, `exit_b`, `recv0`, `outlet`,
///   `fixed_bed`, or `pre_lakes.is_any_lake_cell` changed vs the baseline round.
/// - Distance is computed via `mesh.global_pos(u)` / `mesh.global_pos(v)` (matching dense
///   `edit_814.rs:932-934` to 0 ULP, avoiding the 1-ULP difference vs `for_each_neighbor`).
/// - Because breaching a receiver `v` from multiple donors `u` is a commutative `min`
///   clamped below by `z_pre[v] - breach_max_m`, visiting the cone in descending
///   `(filled0, gx, gy)` order ensures every donor `u` has its final `z_post[u]` before `v`.
#[allow(clippy::too_many_arguments)]
pub fn incremental_breach(
    mesh: &CompactVoronoi,
    z_pre: &[f64],
    z_post: &mut [f64],
    z_post_ref: &[f64],
    filled0: &[f64],
    recv0: &[i32],
    recv0_ref: &[i32],
    exit_b: &[f64],
    outlet: &[bool],
    fixed_bed: &[Option<f64>],
    pre_lakes: Option<&PreErosionLakes814>,
    p: &MeshLevelParams,
    sea_level: f64,
    eps: f64,
    dirty_seeds: &[usize],
    scratch: &mut SparseScratch,
) -> IncrementalBreachReport {
    let mut rep = IncrementalBreachReport::default();
    if dirty_seeds.is_empty() {
        return rep;
    }
    scratch.ensure_len(mesh.len());
    scratch.stamp_a.clear();

    if p.breach_max_m <= 0.0 {
        for &u in dirty_seeds {
            if scratch.stamp_a.insert(u) {
                z_post[u] = z_pre[u];
                rep.cone_pts += 1;
                if z_post[u].to_bits() != z_post_ref[u].to_bits() {
                    rep.changed_z_sites.push(u);
                }
            }
        }
        return rep;
    }

    scratch.max_heap.clear();
    for &u in dirty_seeds {
        if scratch.stamp_a.insert(u) {
            scratch.max_heap.push(MaxNode::new(mesh, filled0[u], u));
        }
        let r_old = recv0_ref[u];
        if r_old >= 0 {
            let rv = r_old as usize;
            if scratch.stamp_a.insert(rv) {
                scratch.max_heap.push(MaxNode::new(mesh, filled0[rv], rv));
            }
        }
        let r_new = recv0[u];
        if r_new >= 0 {
            let rv = r_new as usize;
            if scratch.stamp_a.insert(rv) {
                scratch.max_heap.push(MaxNode::new(mesh, filled0[rv], rv));
            }
        }
    }

    while let Some(node) = scratch.max_heap.pop() {
        let v = node.idx as usize;
        rep.cone_pts += 1;

        let new_z = if outlet[v]
            || fixed_bed[v].is_some()
            || pre_lakes.is_some_and(|pl| pl.is_any_lake_cell[v])
        {
            z_pre[v]
        } else {
            let mut zv = z_pre[v];
            let min_allowed = z_pre[v] - p.breach_max_m;
            let (vx, vy) = mesh.global_pos(v);
            let eb_v = exit_b[v];
            let vi = v as i32;
            mesh.for_each_neighbor(v, |u, _| {
                if recv0[u] == vi {
                    let (ux, uy) = mesh.global_pos(u);
                    let dist_m = libm::hypot(vx - ux, vy - uy) * mesh.dx_m;
                    let want = (z_post[u] - p.breach_slope * dist_m)
                        .max(sea_level + eps)
                        .max(eb_v);
                    if zv > want {
                        zv = want.max(min_allowed);
                    }
                }
            });
            zv
        };

        z_post[v] = new_z;
        if new_z.to_bits() != z_post_ref[v].to_bits() {
            rep.changed_z_sites.push(v);
            let r = recv0[v];
            if r >= 0 {
                let rv = r as usize;
                if scratch.stamp_a.insert(rv) {
                    scratch.max_heap.push(MaxNode::new(mesh, filled0[rv], rv));
                }
            }
        }
    }

    rep
}

/// Computes the exact MFD outgoing fraction `(wt_v * (1.0 / w_sum))` from donor `u` to receiver `v`,
/// iterating `mesh.for_each_neighbor_weighted(u, ...)` in exact canonical bit order.
#[inline]
fn mfd_fraction_to(
    mesh: &CompactVoronoi,
    filled: &[f64],
    u: usize,
    target_v: usize,
    mfd_p: f64,
) -> f64 {
    let fu = filled[u];
    let mut w_sum = 0.0f64;
    let mut target_wt = 0.0f64;
    mesh.for_each_neighbor_weighted(u, |v, dist_m, edge_len_m| {
        let df = fu - filled[v];
        if df > 0.0 && edge_len_m > 0.0 {
            let s = df / dist_m;
            let wt = edge_len_m * libm::pow(s, mfd_p);
            w_sum += wt;
            if v == target_v {
                target_wt = wt;
            }
        }
    });
    if w_sum > 0.0 && target_wt > 0.0 {
        target_wt * (1.0 / w_sum)
    } else {
        0.0
    }
}

/// Statistics and changed-site lists returned by [`incremental_mfd_and_geo`].
#[derive(Clone, Debug, Default)]
pub struct IncrementalMfdReport {
    pub cone_pts: usize,
    /// Sites whose (post-clamp) `q_mfd` differs in bits from the baseline round.
    pub changed_q_sites: Vec<usize>,
    /// Sites whose `a_geo` differs in bits from `a_geo_ref`.
    pub changed_a_sites: Vec<usize>,
}

/// Pull-based incremental MFD discharge (`q_mfd`) and single-receiver geometric area (`a_geo`)
/// over the dirty downstream DAG cone.
///
/// Exactness invariants (0 bit-diffs vs dense `edit_814.rs:961-1013`):
/// - `q_mfd_ref` MUST be the **unclamped** baseline `q_mfd` if `p.max_area_m2 > 0.0`
///   (at 814 m `p.max_area_m2 == 0.0`, so unclamped and clamped are identical).
/// - `q_mfd` and `a_geo` are updated in-place ONLY on sites in the dirty downstream cone;
///   clean sites outside the cone are read directly from `q_mfd_ref` / `a_geo_ref`.
/// - `changed_filled_or_edit_sites` must include every site whose `filled`, `outlet`,
///   `forced_recv`, or `recv` changed vs the baseline round. All 1-ring Voronoi neighbors
///   of those sites are automatically seeded so 2-hop `w_sum` weight redistributions are
///   captured with 0 bit-diffs.
/// - For every site `v` in the dirty cone, candidate higher donors `u` are sorted in exact
///   descending `(filled[u], gx(u), gy(u))` order (matching `order.iter().rev()`) and summed
///   with identical parenthesization `qv += qu * (wt * inv)`.
/// - `outlet[v] == true` sites still accumulate inflows from non-outlet donors (starting from `0.0`),
///   matching dense `edit_814.rs:964-1008`.
#[allow(clippy::too_many_arguments)]
pub fn incremental_mfd_and_geo(
    mesh: &CompactVoronoi,
    filled: &[f64],
    filled_ref: &[f64],
    runoff_w: &[f64],
    outlet: &[bool],
    forced_recv: &[i32],
    recv: &[i32],
    recv_ref: &[i32],
    q_mfd_ref: &[f64],
    a_geo_ref: &[f64],
    q_mfd: &mut [f64],
    a_geo: &mut [f64],
    p: &MeshLevelParams,
    changed_filled_or_edit_sites: &[usize],
    scratch: &mut SparseScratch,
) -> IncrementalMfdReport {
    let mut rep = IncrementalMfdReport::default();
    if changed_filled_or_edit_sites.is_empty() {
        return rep;
    }

    let w = mesh.w;
    scratch.ensure_len(mesh.len());
    // stamp_a: membership in dirty downstream cone (pushed to max_heap)
    // stamp_b: 1-ring seed membership (site or neighbor had filled/outlet/forced_recv/recv change)
    scratch.stamp_a.clear();
    scratch.stamp_b.clear();
    scratch.max_heap.clear();
    scratch.cur_set.clear();
    scratch.edge_pool.clear();
    scratch.edge_index.clear();

    // Seed all changed sites AND their 1-ring Voronoi neighbors (captures 2-hop w_sum & recv changes).
    for &x in changed_filled_or_edit_sites {
        scratch.stamp_b.insert(x);
        if scratch.stamp_a.insert(x) {
            scratch.max_heap.push(MaxNode::new(mesh, filled[x], x));
        }
        mesh.for_each_neighbor(x, |u, _| {
            scratch.stamp_b.insert(u);
            if scratch.stamp_a.insert(u) {
                scratch.max_heap.push(MaxNode::new(mesh, filled[u], u));
            }
        });
    }

    // Stack buffer for up to 24 Voronoi neighbors of a site.
    let mut donors = [0u32; 24];
    // Uphill single-receiver edges (`recv[u] == rv` where `rv` is visited BEFORE `u` in
    // `order.iter().rev()`, possible on `forced_recv` segments): in dense `edit_814.rs:976`,
    // `u` adds `a_geo[u]` into `a_geo[rv]` AFTER `rv` has already donated to `recv[rv]`.
    // Deferring `(rv, a_geo_at_visit[u])` until after the descending heap pass preserves
    // 0-ULP bit-exactness even for arbitrary uphill `forced_recv` chains.
    let mut deferred_uphill: Vec<(usize, f64)> = Vec::new();

    while let Some(node) = scratch.max_heap.pop() {
        let v = node.idx as usize;
        rep.cone_pts += 1;
        scratch.cur_set.push(v as u32);

        let fv = filled[v];
        let vi = v as i32;

        // Collect all non-outlet Voronoi neighbors `u` that precede `v` in `order.iter().rev()`
        // (`(filled[u], gx, gy) > (filled[v], gx, gy)`) and can donate `q_mfd` or `a_geo`.
        let mut nd = 0usize;
        mesh.for_each_neighbor(v, |u, _| {
            if !outlet[u]
                && (filled[u] > fv
                    || (recv[u] == vi && cmp_asc_key(w, filled, u as u32, v as u32) == Ordering::Greater))
            {
                donors[nd] = u as u32;
                nd += 1;
            }
        });

        // Sort donors in exact descending `(filled[u], gx, gy)` order (matching `order.iter().rev()`).
        if nd > 1 {
            donors[..nd].sort_unstable_by(|&a, &b| cmp_asc_key(w, filled, b, a));
        }

        let (mut qv, mut av) = if !outlet[v] {
            let pa = mesh.poly_area_m2(v);
            (pa * runoff_w[v], pa)
        } else {
            (0.0f64, 0.0f64)
        };

        for &u32_id in &donors[..nd] {
            let u = u32_id as usize;
            let in_cone = scratch.stamp_a.contains(u);
            if recv[u] == vi {
                let au = if in_cone { a_geo[u] } else { a_geo_ref[u] };
                av += au;
            }
            if filled[u] > fv {
                let qu = if in_cone { q_mfd[u] } else { q_mfd_ref[u] };
                let fr = forced_recv[u];
                if fr >= 0 && filled[u] > filled[fr as usize] {
                    if fr == vi {
                        qv += qu;
                    }
                } else {
                    let frac = if let Some(&(start, len)) = scratch.edge_index.get(&u32_id) {
                        let s = start as usize;
                        let e = s + len as usize;
                        let mut found = 0.0f64;
                        for &(dst, f) in &scratch.edge_pool[s..e] {
                            if dst == v as u32 {
                                found = f;
                                break;
                            }
                        }
                        found
                    } else {
                        mfd_fraction_to(mesh, filled, u, v, p.mfd_p)
                    };
                    if frac > 0.0 {
                        qv += qu * frac;
                    }
                }
            }
        }

        q_mfd[v] = qv;
        a_geo[v] = av;

        // If `v` has an uphill `recv[v]` (visited BEFORE `v` in `order.iter().rev()`), defer
        // `a_geo[rv] += av` until after the descending pass so `rv`'s own downstream receiver
        // reads `rv`'s pre-addition `a_geo`, matching `edit_814.rs:971-978` to 0 ULP.
        let r_cur = recv[v];
        let cur_is_uphill = !outlet[v]
            && r_cur >= 0
            && cmp_asc_key(w, filled, v as u32, r_cur as u32) == Ordering::Less;
        if cur_is_uphill {
            deferred_uphill.push((r_cur as usize, av));
        }

        let q_changed = qv.to_bits() != q_mfd_ref[v].to_bits();
        let a_changed = av.to_bits() != a_geo_ref[v].to_bits();

        // Propagate downstream if `v` is a seed (whose outgoing weights / outlet / forced_recv / recv
        // may have changed) or a non-outlet whose own `q_mfd` / `a_geo` changed.
        if (!outlet[v] && (q_changed || a_changed)) || scratch.stamp_b.contains(v) {
            let mut pushed_any_lower = false;

            // Current and old single-receiver edges (`a_geo` and `forced_recv`).
            if r_cur >= 0 && !cur_is_uphill {
                let rv = r_cur as usize;
                if scratch.stamp_a.insert(rv) {
                    scratch.max_heap.push(MaxNode::new(mesh, filled[rv], rv));
                }
            }
            let r_old = recv_ref[v];
            if r_old >= 0 && cmp_asc_key(w, filled, v as u32, r_old as u32) == Ordering::Greater {
                let rv = r_old as usize;
                if scratch.stamp_a.insert(rv) {
                    scratch.max_heap.push(MaxNode::new(mesh, filled[rv], rv));
                }
            }

            // Current and old MFD lower neighbors.
            let fv_ref = filled_ref[v];
            mesh.for_each_neighbor(v, |dst, _| {
                if filled[dst] < fv || filled_ref[dst] < fv_ref {
                    if filled[dst] < fv {
                        pushed_any_lower = true;
                    }
                    if scratch.stamp_a.insert(dst) {
                        scratch.max_heap.push(MaxNode::new(mesh, filled[dst], dst));
                    }
                }
            });

            // Cache `v`'s outgoing MFD fractions once so its lower neighbors don't re-clip `v`'s polygon.
            let fr_v = forced_recv[v];
            let uses_forced = fr_v >= 0 && fv > filled[fr_v as usize];
            if !outlet[v] && pushed_any_lower && !uses_forced {
                scratch.nbr_v.clear();
                scratch.nbr_w.clear();
                let mut w_sum = 0.0f64;
                mesh.for_each_neighbor_weighted(v, |dst, dist_m, edge_len_m| {
                    let df = fv - filled[dst];
                    if df > 0.0 && edge_len_m > 0.0 {
                        let s = df / dist_m;
                        let wt = edge_len_m * libm::pow(s, p.mfd_p);
                        scratch.nbr_v.push(dst);
                        scratch.nbr_w.push(wt);
                        w_sum += wt;
                    }
                });
                if w_sum > 0.0 {
                    let inv = 1.0 / w_sum;
                    let start = scratch.edge_pool.len() as u32;
                    for (&dst, &wt) in scratch.nbr_v.iter().zip(&scratch.nbr_w) {
                        scratch.edge_pool.push((dst as u32, wt * inv));
                    }
                    let len = scratch.nbr_v.len() as u8;
                    scratch.edge_index.insert(v as u32, (start, len));
                }
            }
        }
    }

    // Apply deferred uphill `forced_recv` additions in exact descending `(filled, gx, gy)` order.
    for &(rv, add_a) in &deferred_uphill {
        if scratch.stamp_a.insert(rv) {
            scratch.cur_set.push(rv as u32);
        }
        a_geo[rv] += add_a;
    }

    // Apply `max_area_m2` clamp AFTER the full cone accumulation (matching `edit_814.rs:1009-1013`),
    // and collect `changed_q_sites` / `changed_a_sites` against the baseline values.
    if p.max_area_m2 > 0.0 {
        for &u32_id in &scratch.cur_set {
            let v = u32_id as usize;
            let clamped = q_mfd[v].min(p.max_area_m2);
            q_mfd[v] = clamped;
            let ref_clamped = q_mfd_ref[v].min(p.max_area_m2);
            if clamped.to_bits() != ref_clamped.to_bits() {
                rep.changed_q_sites.push(v);
            }
            if a_geo[v].to_bits() != a_geo_ref[v].to_bits() {
                rep.changed_a_sites.push(v);
            }
        }
    } else {
        for &u32_id in &scratch.cur_set {
            let v = u32_id as usize;
            if q_mfd[v].to_bits() != q_mfd_ref[v].to_bits() {
                rep.changed_q_sites.push(v);
            }
            if a_geo[v].to_bits() != a_geo_ref[v].to_bits() {
                rep.changed_a_sites.push(v);
            }
        }
    }

    rep
}

/// Sparse forward dirty propagation over `steps` of (stream-power + diffusion).
///
/// Produces the exact same `d_final` site set as dense `edit_814.rs:1059-1101`,
/// touching only `O(|d_final|)` sites via a min-heap ordered by `(filled[u], gx, gy)`
/// for ascending MFD upstream closure and a frontier `Vec` for 1-ring diffusion.
#[allow(clippy::too_many_arguments)]
pub fn sparse_forward_dirty(
    mesh: &CompactVoronoi,
    filled: &[f64],
    outlet: &[bool],
    fixed_bed: &[Option<f64>],
    pre_lakes: Option<&PreErosionLakes814>,
    steps: usize,
    diff_kappa: f64,
    dirty_seeds: &[usize],
    scratch: &mut SparseScratch,
) -> Vec<u32> {
    if dirty_seeds.is_empty() {
        return Vec::new();
    }
    scratch.ensure_len(mesh.len());
    scratch.stamp_a.clear();
    scratch.min_heap.clear();
    scratch.frontier_a.clear();
    scratch.frontier_b.clear();

    let mut d_final = Vec::with_capacity(dirty_seeds.len());
    for &u in dirty_seeds {
        if scratch.stamp_a.insert(u) {
            d_final.push(u as u32);
            scratch.min_heap.push(MinNode::new(mesh, filled[u], u));
            scratch.frontier_a.push(u);
        }
    }

    for step in 0..steps {
        // Stream-power forward propagation: ascending MFD upstream closure (`filled[v] < filled[u]`).
        while let Some(node) = scratch.min_heap.pop() {
            let v = node.idx as usize;
            let fv = filled[v];
            mesh.for_each_neighbor(v, |u, _| {
                if filled[u] > fv
                    && !scratch.stamp_a.contains(u)
                    && !outlet[u]
                    && fixed_bed[u].is_none()
                    && !pre_lakes.is_some_and(|pl| pl.is_any_lake_cell[u])
                {
                    scratch.stamp_a.insert(u);
                    d_final.push(u as u32);
                    scratch.min_heap.push(MinNode::new(mesh, filled[u], u));
                    scratch.frontier_a.push(u);
                }
            });
        }

        // Diffusion forward propagation: 1-ring Voronoi neighbors (matches `edit_814.rs:1084-1097`).
        if diff_kappa > 0.0 {
            scratch.frontier_b.clear();
            for &u in &scratch.frontier_a {
                mesh.for_each_neighbor(u, |v, _| {
                    if !scratch.stamp_a.contains(v) && !outlet[v] && fixed_bed[v].is_none() {
                        scratch.stamp_a.insert(v);
                        d_final.push(v as u32);
                        scratch.frontier_b.push(v);
                    }
                });
            }
            scratch.frontier_a.clear();
            if step + 1 < steps {
                for &v in &scratch.frontier_b {
                    scratch.min_heap.push(MinNode::new(mesh, filled[v], v));
                    scratch.frontier_a.push(v);
                }
            }
        } else {
            scratch.frontier_a.clear();
        }
    }

    d_final
}

/// Sparse backward causal cone for `steps` interleaved stream-power + diffusion passes.
#[derive(Clone, Debug)]
pub struct BackwardCone {
    /// Active sites for stream-power at step `s`, sorted in ascending `(filled[u], gx, gy)` order.
    pub need_sp_lists: Vec<Vec<u32>>,
    /// Active sites for diffusion at step `s`.
    pub need_diff_lists: Vec<Vec<u32>>,
}

/// Sparse backward causal cone matching dense `edit_814.rs:1111-1142` identically.
///
/// Uses a single monotonic `StampSet` and a max-heap ordered by `(filled[u], gx, gy)`
/// descending for downstream MFD closure + 1-ring Voronoi expansion, expanding each site
/// in `need_sp_lists[0]` at most once across all `steps`.
pub fn sparse_backward_cone(
    mesh: &CompactVoronoi,
    filled: &[f64],
    d_final: &[u32],
    steps: usize,
    diff_kappa: f64,
    scratch: &mut SparseScratch,
) -> BackwardCone {
    let mut need_sp_lists = vec![Vec::new(); steps];
    let mut need_diff_lists = vec![Vec::new(); steps];
    if steps == 0 || d_final.is_empty() {
        return BackwardCone {
            need_sp_lists,
            need_diff_lists,
        };
    }

    scratch.ensure_len(mesh.len());
    scratch.stamp_a.clear();
    scratch.max_heap.clear();
    scratch.cur_set.clear();
    scratch.frontier_a.clear();
    scratch.frontier_b.clear();

    for &u32_id in d_final {
        let u = u32_id as usize;
        if scratch.stamp_a.insert(u) {
            scratch.cur_set.push(u32_id);
            scratch.frontier_a.push(u);
            scratch.max_heap.push(MaxNode::new(mesh, filled[u], u));
        }
    }
    need_diff_lists[steps - 1] = scratch.cur_set.clone();

    for s in (0..steps).rev() {
        scratch.frontier_b.clear();

        // 1-ring Voronoi neighbor expansion of newly added `need_diff[s]` sites.
        if diff_kappa > 0.0 {
            for &u in &scratch.frontier_a {
                mesh.for_each_neighbor(u, |v, _| {
                    if scratch.stamp_a.insert(v) {
                        scratch.cur_set.push(v as u32);
                        scratch.max_heap.push(MaxNode::new(mesh, filled[v], v));
                        scratch.frontier_b.push(v);
                    }
                });
            }
        }

        // Downstream MFD closure (`filled[v] < filled[u]`) via descending max-heap.
        while let Some(node) = scratch.max_heap.pop() {
            let u = node.idx as usize;
            let fu = filled[u];
            mesh.for_each_neighbor(u, |v, _| {
                if filled[v] < fu && scratch.stamp_a.insert(v) {
                    scratch.cur_set.push(v as u32);
                    scratch.max_heap.push(MaxNode::new(mesh, filled[v], v));
                    scratch.frontier_b.push(v);
                }
            });
        }

        let mut sp_sorted = scratch.cur_set.clone();
        sort_asc_by_filled(mesh, filled, &mut sp_sorted);
        if s > 0 {
            need_diff_lists[s - 1] = sp_sorted.clone();
        }
        need_sp_lists[s] = sp_sorted;

        std::mem::swap(&mut scratch.frontier_a, &mut scratch.frontier_b);
    }

    BackwardCone {
        need_sp_lists,
        need_diff_lists,
    }
}

/// Timing and change summary returned by [`run_sparse_steps`].
#[derive(Clone, Debug, Default)]
pub struct SparseStepsReport {
    pub t_sp_s: f64,
    pub t_diff_s: f64,
    pub t_restore_s: f64,
    pub need_sp_avg_pts: f64,
    pub need_diff_avg_pts: f64,
    pub fault_dropped: bool,
    /// Subset of `d_final` whose final `z[u]` differs in bits from `z_out_ref[u]`.
    pub changed_out_sites: Vec<usize>,
}

/// Executes `p.steps` interleaved stream-power + diffusion passes over ONLY the sparse
/// active lists `cone.need_sp_lists[s]` and `cone.need_diff_lists[s]`, optionally injects
/// the Item A.4 planted fault, and restores ONLY sites in `cone.need_sp_lists[0] \ d_final`
/// back to `z_out_ref` (zero `O(N)` restore loop).
///
/// Exactness invariants (0 bit-diffs vs dense `edit_814.rs:1149-1222`):
/// - `cone.need_sp_lists[s]` is in ascending `(filled[u], gx, gy)` order.
/// - `z` on entry must hold the round's post-breach elevations on `cone.need_sp_lists[0]`
///   (and `z_out_ref` on clean sites outside `cone.need_sp_lists[0]` if `z` is used directly
///   as the full-grid output of the round).
/// - Diffusion parallelizes over `cone.need_diff_lists[s]` when `len >= SPARSE_DIFF_PAR_MIN`
///   and `threads > 1`, writing into a compact `len`-sized buffer (never allocating `O(N)`).
#[allow(clippy::too_many_arguments)]
pub fn run_sparse_steps(
    mesh: &CompactVoronoi,
    z: &mut [f64],
    z_out_ref: &[f64],
    filled: &[f64],
    q_mfd: &[f64],
    k_scale: &[f64],
    uplift: &[f64],
    taper: &[f64],
    outlet: &[bool],
    fixed_bed: &[Option<f64>],
    pre_lakes: Option<&PreErosionLakes814>,
    p: &MeshLevelParams,
    sea_level: f64,
    eps: f64,
    threads: usize,
    d_final: &[u32],
    cone: &BackwardCone,
    plant_fault: bool,
    scratch: &mut SparseScratch,
) -> SparseStepsReport {
    let mut rep = SparseStepsReport::default();
    if p.steps == 0 || d_final.is_empty() {
        return rep;
    }

    let a0_m2 = p.diff_a0_cells * mesh.dx_m * mesh.dx_m;
    let threads = threads.max(1);
    let mut sum_sp = 0usize;
    let mut sum_diff = 0usize;

    for s in 0..p.steps {
        let tsp = Instant::now();
        let list_sp = &cone.need_sp_lists[s];
        sum_sp += list_sp.len();
        for &u32_id in list_sp {
            stream_power_site_exact(
                mesh,
                u32_id as usize,
                z,
                filled,
                q_mfd,
                k_scale,
                uplift,
                taper,
                outlet,
                fixed_bed,
                pre_lakes,
                p,
                sea_level,
                eps,
                &mut scratch.nbr_v,
                &mut scratch.nbr_w,
                &mut scratch.nbr_d,
            );
        }
        rep.t_sp_s += tsp.elapsed().as_secs_f64();

        if p.diff_kappa > 0.0 {
            let td = Instant::now();
            let list_df = &cone.need_diff_lists[s];
            sum_diff += list_df.len();
            diffusion_sparse_exact(
                mesh,
                z,
                &mut scratch.z_diff_vals,
                list_df,
                q_mfd,
                outlet,
                fixed_bed,
                pre_lakes,
                p,
                a0_m2,
                sea_level,
                eps,
                threads,
            );
            rep.t_diff_s += td.elapsed().as_secs_f64();
        }
    }

    rep.need_sp_avg_pts = sum_sp as f64 / p.steps as f64;
    rep.need_diff_avg_pts = sum_diff as f64 / p.steps as f64;

    // Planted fault (Item A.4): leave ONE genuinely changed site out on purpose, picking the
    // lowest site index in `d_final` (matching dense `for i in 0..n` in `edit_814.rs:1207-1213`).
    if plant_fault {
        let mut best_u = usize::MAX;
        for &u32_id in d_final {
            let u = u32_id as usize;
            if u < best_u && z[u].to_bits() != z_out_ref[u].to_bits() {
                best_u = u;
            }
        }
        if best_u != usize::MAX {
            z[best_u] = z_out_ref[best_u];
            rep.fault_dropped = true;
        }
    }

    // Sparse restore: restore ONLY sites touched in `need_sp_lists[0]` that are NOT in `d_final`.
    let tr = Instant::now();
    scratch.ensure_len(mesh.len());
    scratch.stamp_a.clear();
    for &u32_id in d_final {
        let u = u32_id as usize;
        if scratch.stamp_a.insert(u) && z[u].to_bits() != z_out_ref[u].to_bits() {
            rep.changed_out_sites.push(u);
        }
    }
    for &u32_id in &cone.need_sp_lists[0] {
        let u = u32_id as usize;
        if !scratch.stamp_a.contains(u) {
            z[u] = z_out_ref[u];
        }
    }
    rep.t_restore_s = tr.elapsed().as_secs_f64();

    rep
}

/// Bit-exact copy of `edit_814.rs::stream_power_site` (lines 1319–1409).
#[allow(clippy::too_many_arguments)]
#[inline]
fn stream_power_site_exact(
    mesh: &CompactVoronoi,
    u: usize,
    z: &mut [f64],
    filled: &[f64],
    q_mfd: &[f64],
    k_scale: &[f64],
    uplift: &[f64],
    taper: &[f64],
    outlet: &[bool],
    fixed_bed: &[Option<f64>],
    pre_lakes: Option<&PreErosionLakes814>,
    p: &MeshLevelParams,
    sea_level: f64,
    eps: f64,
    nbr_v: &mut Vec<usize>,
    nbr_w: &mut Vec<f64>,
    nbr_d: &mut Vec<f64>,
) {
    if outlet[u] {
        return;
    }
    if let Some(b) = fixed_bed[u] {
        z[u] = b;
        return;
    }
    if let Some(pl) = pre_lakes {
        if pl.is_any_lake_cell[u] {
            if !pl.is_open_lake_cell[u] && !p.incise_only {
                let up = p.k_dt * uplift[u] * taper[u];
                z[u] = (z[u] + up).max(sea_level + eps);
            }
            return;
        }
    }
    let fu = filled[u];
    nbr_v.clear();
    nbr_w.clear();
    nbr_d.clear();
    let mut w_sum = 0.0f64;
    mesh.for_each_neighbor_weighted(u, |v, dist_m, edge_len_m| {
        let df = fu - filled[v];
        if df > 0.0 && edge_len_m > 0.0 {
            let wt = edge_len_m * libm::pow(df / dist_m, p.mfd_p);
            nbr_v.push(v);
            nbr_w.push(wt);
            nbr_d.push(dist_m);
            w_sum += wt;
        }
    });
    if w_sum <= 0.0 {
        return;
    }
    let inv_w = 1.0 / w_sum;
    let coeff = p.k_dt * k_scale[u] * libm::sqrt(q_mfd[u]);
    let mut sum_f = 0.0f64;
    let mut sum_fz = 0.0f64;
    let mut min_nbr_z = f64::INFINITY;
    for i in 0..nbr_v.len() {
        let fv = coeff * (nbr_w[i] * inv_w) / nbr_d[i];
        let nv = nbr_v[i];
        let zv = if let Some(pl) = pre_lakes {
            if pl.is_open_lake_cell[nv] {
                pl.lake_level[nv].unwrap_or(z[nv]).max(z[nv])
            } else {
                z[nv]
            }
        } else {
            z[nv]
        };
        sum_f += fv;
        sum_fz += fv * zv;
        if zv < min_nbr_z {
            min_nbr_z = zv;
        }
    }
    let up = if p.incise_only { 0.0 } else { p.k_dt * uplift[u] * taper[u] };
    let hn = (z[u] + up + sum_fz) / (1.0 + sum_f);
    let mut zn = if !p.incise_only && z[u] < min_nbr_z {
        (z[u] + up).max(sea_level + eps)
    } else {
        hn.max(min_nbr_z + eps).max(sea_level + eps)
    };
    if p.incise_only {
        zn = zn.min(z[u]);
    }
    if let Some(lim) = pre_lakes.and_then(|pl| pl.outlet_limit[u]) {
        zn = zn.min(lim);
    }
    z[u] = zn;
}

/// Evaluates one site of ridge-preserving slope diffusion (bit-exact to `edit_814.rs:1440-1484`).
#[allow(clippy::too_many_arguments)]
#[inline]
fn eval_diffusion_site(
    mesh: &CompactVoronoi,
    u: usize,
    z_ro: &[f64],
    q_mfd: &[f64],
    outlet: &[bool],
    fixed_bed: &[Option<f64>],
    pre_lakes: Option<&PreErosionLakes814>,
    p: &MeshLevelParams,
    a0_m2: f64,
    sea_level: f64,
    eps: f64,
) -> f64 {
    if outlet[u] || fixed_bed[u].is_some() || pre_lakes.is_some_and(|pl| pl.is_any_lake_cell[u]) {
        return z_ro[u];
    }
    let zu = z_ro[u];
    let mut lap_num = 0.0f64;
    let mut lap_den = 0.0f64;
    let mut max_slope = 0.0f64;
    mesh.for_each_neighbor_weighted(u, |v, dist_m, edge_len_m| {
        let zv = if let Some(pl) = pre_lakes {
            if pl.is_open_lake_cell[v] {
                pl.lake_level[v].unwrap_or(z_ro[v]).max(z_ro[v])
            } else {
                z_ro[v]
            }
        } else {
            z_ro[v]
        };
        let dv = zv - zu;
        let inv_d = 1.0 / dist_m;
        let wt = edge_len_m * inv_d;
        lap_num += dv * wt;
        lap_den += wt;
        let sl = libm::fabs(dv) * inv_d;
        if sl > max_slope {
            max_slope = sl;
        }
    });
    if lap_den <= 0.0 {
        return zu;
    }
    let lap = lap_num / lap_den;
    let water_fade = if a0_m2 > 0.0 { 1.0 / (1.0 + q_mfd[u] / a0_m2) } else { 1.0 };
    let crest_fade = if lap < 0.0 && p.ridge_slope > 0.0 {
        let r = max_slope / p.ridge_slope;
        1.0 / (1.0 + r * r)
    } else {
        1.0
    };
    let mut zn = (zu + p.diff_kappa * water_fade * crest_fade * lap).max(sea_level + eps);
    if let Some(lim) = pre_lakes.and_then(|pl| pl.outlet_limit[u]) {
        zn = zn.min(lim);
    }
    zn
}

/// Sparse ridge-preserving diffusion iterating ONLY over `active_sites` (parallel when
/// `active_sites.len() >= SPARSE_DIFF_PAR_MIN && threads > 1`).
#[allow(clippy::too_many_arguments)]
fn diffusion_sparse_exact(
    mesh: &CompactVoronoi,
    z: &mut [f64],
    z_diff_vals: &mut Vec<f64>,
    active_sites: &[u32],
    q_mfd: &[f64],
    outlet: &[bool],
    fixed_bed: &[Option<f64>],
    pre_lakes: Option<&PreErosionLakes814>,
    p: &MeshLevelParams,
    a0_m2: f64,
    sea_level: f64,
    eps: f64,
    threads: usize,
) {
    let m = active_sites.len();
    if m == 0 {
        return;
    }
    z_diff_vals.resize(m, 0.0);
    let z_ro: &[f64] = z;

    if m >= SPARSE_DIFF_PAR_MIN && threads > 1 {
        let chunk = m.div_ceil(threads).max(1);
        std::thread::scope(|s| {
            for (site_chunk, out_chunk) in active_sites.chunks(chunk).zip(z_diff_vals.chunks_mut(chunk)) {
                s.spawn(move || {
                    for (&u32_id, out_val) in site_chunk.iter().zip(out_chunk.iter_mut()) {
                        *out_val = eval_diffusion_site(
                            mesh,
                            u32_id as usize,
                            z_ro,
                            q_mfd,
                            outlet,
                            fixed_bed,
                            pre_lakes,
                            p,
                            a0_m2,
                            sea_level,
                            eps,
                        );
                    }
                });
            }
        });
    } else {
        for (&u32_id, out_val) in active_sites.iter().zip(z_diff_vals.iter_mut()) {
            *out_val = eval_diffusion_site(
                mesh,
                u32_id as usize,
                z_ro,
                q_mfd,
                outlet,
                fixed_bed,
                pre_lakes,
                p,
                a0_m2,
                sea_level,
                eps,
            );
        }
    }

    for (&u32_id, &val) in active_sites.iter().zip(z_diff_vals.iter()) {
        z[u32_id as usize] = val;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh_erosion::{voronoi_exit_base, voronoi_priority_flood, voronoi_steepest_receiver};

    fn test_mesh_and_z() -> (CompactVoronoi, Vec<f64>, Vec<bool>, Vec<f64>) {
        let w = 24usize;
        let h = 24usize;
        let mesh = CompactVoronoi::build(42, 0, 814, 1024, 814.0, 100, 200, w, h, 1);
        let n = mesh.len();
        let mut z = vec![0.0f64; n];
        let mut outlet = vec![false; n];
        let mut runoff_w = vec![1.0f64; n];
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                let dx = x as f64 - 11.5;
                let dy = y as f64 - 11.5;
                let r = (dx * dx + dy * dy).sqrt();
                z[i] = (400.0 - 25.0 * r + 15.0 * (x as f64 * 0.4).sin() * (y as f64 * 0.35).cos()).max(1.0);
                runoff_w[i] = 0.7 + 0.6 * ((x * 7 + y * 13) % 11) as f64 / 10.0;
                if x == 0 || y == 0 || x + 1 == w || y + 1 == h {
                    outlet[i] = true;
                    z[i] = 0.0;
                }
            }
        }
        (mesh, z, outlet, runoff_w)
    }

    fn test_params() -> MeshLevelParams {
        MeshLevelParams {
            rounds: 4,
            steps: 5,
            k_dt: 1.5e-4,
            mfd_p: 1.1,
            diff_kappa: 0.12,
            diff_a0_cells: 10.0,
            ridge_slope: 0.15,
            breach_max_m: 12.0,
            breach_slope: 2.0e-4,
            max_area_m2: 0.0,
            incise_only: false,
        }
    }

    #[test]
    fn sparse_cone_matches_dense_bit_for_bit() {
        let (mesh, z, outlet, _runoff_w) = test_mesh_and_z();
        let n = mesh.len();
        let p = test_params();
        let (filled, order) = voronoi_priority_flood(&mesh, &z, &outlet, 1.0e-3);
        let fixed_bed = vec![None; n];
        let seeds = vec![12 * mesh.w + 12, 12 * mesh.w + 13, 13 * mesh.w + 12];

        // Dense forward dirty
        let mut d_mask = vec![false; n];
        for &s in &seeds {
            d_mask[s] = true;
        }
        for _ in 0..p.steps {
            for &u32_id in &order {
                let u = u32_id as usize;
                if d_mask[u] || outlet[u] || fixed_bed[u].is_some() {
                    continue;
                }
                let fu = filled[u];
                let mut any = false;
                mesh.for_each_neighbor(u, |v, _| {
                    if !any && filled[v] < fu && d_mask[v] {
                        any = true;
                    }
                });
                if any {
                    d_mask[u] = true;
                }
            }
            let mut d_next = d_mask.clone();
            for u in 0..n {
                if !d_mask[u] {
                    continue;
                }
                mesh.for_each_neighbor(u, |v, _| {
                    if !d_next[v] && !outlet[v] && fixed_bed[v].is_none() {
                        d_next[v] = true;
                    }
                });
            }
            d_mask = d_next;
        }

        // Dense backward cone
        let mut need_diff = vec![vec![false; n]; p.steps];
        let mut need_sp = vec![vec![false; n]; p.steps];
        need_diff[p.steps - 1].copy_from_slice(&d_mask);
        for s in (0..p.steps).rev() {
            need_sp[s].copy_from_slice(&need_diff[s]);
            for u in 0..n {
                if need_diff[s][u] {
                    mesh.for_each_neighbor(u, |v, _| {
                        need_sp[s][v] = true;
                    });
                }
            }
            for &u32_id in order.iter().rev() {
                let u = u32_id as usize;
                if !need_sp[s][u] {
                    continue;
                }
                let fu = filled[u];
                mesh.for_each_neighbor(u, |v, _| {
                    if filled[v] < fu {
                        need_sp[s][v] = true;
                    }
                });
            }
            if s > 0 {
                need_diff[s - 1].copy_from_slice(&need_sp[s]);
            }
        }

        // Sparse forward + backward
        let mut scratch = SparseScratch::new(n);
        let d_sparse = sparse_forward_dirty(&mesh, &filled, &outlet, &fixed_bed, None, p.steps, p.diff_kappa, &seeds, &mut scratch);
        let mut d_sparse_mask = vec![false; n];
        for &u in &d_sparse {
            d_sparse_mask[u as usize] = true;
        }
        assert_eq!(d_sparse_mask, d_mask, "d_final mismatch");

        let cone = sparse_backward_cone(&mesh, &filled, &d_sparse, p.steps, p.diff_kappa, &mut scratch);
        for s in 0..p.steps {
            let dense_sp_ordered: Vec<u32> = order.iter().copied().filter(|&u| need_sp[s][u as usize]).collect();
            assert_eq!(cone.need_sp_lists[s], dense_sp_ordered, "need_sp[{s}] order/set mismatch");

            let mut sparse_diff_mask = vec![false; n];
            for &u in &cone.need_diff_lists[s] {
                sparse_diff_mask[u as usize] = true;
            }
            assert_eq!(sparse_diff_mask, need_diff[s], "need_diff[{s}] set mismatch");
        }
    }

    #[test]
    fn incremental_mfd_and_breach_match_dense_zero_bit_diffs() {
        let (mesh, z_ref, outlet, runoff_w) = test_mesh_and_z();
        let n = mesh.len();
        let p = test_params();
        let eps = 1.0e-3;
        let sea_level = 0.0;
        let fixed_bed = vec![None; n];
        let forced_recv_ref = vec![-1i32; n];

        // Baseline flood + recv + exit_b + breach + mfd
        let (filled0_ref, order0_ref) = voronoi_priority_flood(&mesh, &z_ref, &outlet, eps);
        let recv0_ref = voronoi_steepest_receiver(&mesh, &filled0_ref, &outlet);
        let exit_b_ref = voronoi_exit_base(&z_ref, &order0_ref, &recv0_ref, sea_level);
        let mut z_post_ref = z_ref.clone();
        for &u32_id in order0_ref.iter().rev() {
            let u = u32_id as usize;
            let r = recv0_ref[u];
            if r < 0 {
                continue;
            }
            let rv = r as usize;
            if outlet[rv] || fixed_bed[rv].is_some() {
                continue;
            }
            let (ux, uy) = mesh.global_pos(u);
            let (vx, vy) = mesh.global_pos(rv);
            let dist_m = libm::hypot(vx - ux, vy - uy) * mesh.dx_m;
            let want = (z_post_ref[u] - p.breach_slope * dist_m).max(sea_level + eps).max(exit_b_ref[rv]);
            if z_post_ref[rv] > want {
                z_post_ref[rv] = want.max(z_ref[rv] - p.breach_max_m);
            }
        }
        let (filled_ref, order_ref) = voronoi_priority_flood(&mesh, &z_post_ref, &outlet, eps);
        let recv_ref = voronoi_steepest_receiver(&mesh, &filled_ref, &outlet);
        let (q_ref, a_ref) = dense_mfd_and_geo(&mesh, &filled_ref, &order_ref, &recv_ref, &forced_recv_ref, &runoff_w, &outlet, &p);

        // Apply a local perturbation + forced_recv
        let mut z_new = z_ref.clone();
        let mut forced_recv = forced_recv_ref.clone();
        let c = 10 * mesh.w + 11;
        z_new[c] -= 35.0;
        z_new[c + 1] += 22.0;
        let mut forced_dst = -1i32;
        mesh.for_each_neighbor(c, |v, _| {
            if forced_dst < 0 && !outlet[v] {
                forced_dst = v as i32;
            }
        });
        if forced_dst >= 0 {
            let fv = forced_dst as usize;
            z_new[fv] = z_new[fv].min(z_new[c] - 5.0).max(1.0);
            forced_recv[c] = forced_dst;
        }

        // Dense new solve
        let (filled0_new, order0_new) = voronoi_priority_flood(&mesh, &z_new, &outlet, eps);
        let mut recv0_dense = voronoi_steepest_receiver(&mesh, &filled0_new, &outlet);
        for (u, &fr) in forced_recv.iter().enumerate() {
            if fr >= 0 && !outlet[u] {
                recv0_dense[u] = fr;
            }
        }
        let exit_b_dense = voronoi_exit_base(&z_new, &order0_new, &recv0_dense, sea_level);
        let mut z_post_dense = z_new.clone();
        for &u32_id in order0_new.iter().rev() {
            let u = u32_id as usize;
            let r = recv0_dense[u];
            if r < 0 {
                continue;
            }
            let rv = r as usize;
            if outlet[rv] || fixed_bed[rv].is_some() {
                continue;
            }
            let (ux, uy) = mesh.global_pos(u);
            let (vx, vy) = mesh.global_pos(rv);
            let dist_m = libm::hypot(vx - ux, vy - uy) * mesh.dx_m;
            let want = (z_post_dense[u] - p.breach_slope * dist_m).max(sea_level + eps).max(exit_b_dense[rv]);
            if z_post_dense[rv] > want {
                z_post_dense[rv] = want.max(z_new[rv] - p.breach_max_m);
            }
        }
        let (filled_new, order_new) = voronoi_priority_flood(&mesh, &z_post_dense, &outlet, eps);
        let mut recv_dense = voronoi_steepest_receiver(&mesh, &filled_new, &outlet);
        for (u, &fr) in forced_recv.iter().enumerate() {
            if fr >= 0 && !outlet[u] {
                recv_dense[u] = fr;
            }
        }
        let (q_dense, a_dense) = dense_mfd_and_geo(&mesh, &filled_new, &order_new, &recv_dense, &forced_recv, &runoff_w, &outlet, &p);

        // Incremental recv0 + exit_b + breach + recv1 + mfd
        let mut scratch = SparseScratch::new(n);
        let mut changed_f0: Vec<usize> = (0..n)
            .filter(|&i| filled0_new[i].to_bits() != filled0_ref[i].to_bits() || forced_recv[i] != forced_recv_ref[i])
            .collect();
        let mut recv0_inc = recv0_ref.clone();
        let changed_r0 = incremental_steepest_recv(&mesh, &filled0_new, &outlet, &forced_recv, &changed_f0, &mut recv0_inc, &mut scratch);
        assert_eq!(recv0_inc, recv0_dense, "incremental recv0 mismatch");

        let mut exit_seeds = changed_r0.clone();
        for i in 0..n {
            if recv0_inc[i] < 0 && z_new[i].to_bits() != z_ref[i].to_bits() {
                exit_seeds.push(i);
            }
        }
        let mut exit_b_inc = exit_b_ref.clone();
        let changed_eb = incremental_exit_base(&mesh, &z_new, &recv0_inc, &exit_seeds, sea_level, &mut exit_b_inc, &mut scratch);
        for i in 0..n {
            assert_eq!(exit_b_inc[i].to_bits(), exit_b_dense[i].to_bits(), "exit_b mismatch at {i}");
        }

        let mut breach_seeds = Vec::new();
        for i in 0..n {
            if z_new[i].to_bits() != z_ref[i].to_bits() {
                breach_seeds.push(i);
            }
        }
        breach_seeds.extend(changed_r0);
        breach_seeds.extend(changed_eb);
        let mut z_post_inc = z_post_ref.clone();
        let _brep = incremental_breach(
            &mesh,
            &z_new,
            &mut z_post_inc,
            &z_post_ref,
            &filled0_new,
            &recv0_inc,
            &recv0_ref,
            &exit_b_inc,
            &outlet,
            &fixed_bed,
            None,
            &p,
            sea_level,
            eps,
            &breach_seeds,
            &mut scratch,
        );
        for i in 0..n {
            assert_eq!(z_post_inc[i].to_bits(), z_post_dense[i].to_bits(), "breach mismatch at {i}");
        }

        changed_f0.clear();
        let changed_f1: Vec<usize> = (0..n)
            .filter(|&i| filled_new[i].to_bits() != filled_ref[i].to_bits() || forced_recv[i] != forced_recv_ref[i])
            .collect();
        let mut recv_inc = recv_ref.clone();
        let _changed_r1 = incremental_steepest_recv(&mesh, &filled_new, &outlet, &forced_recv, &changed_f1, &mut recv_inc, &mut scratch);
        assert_eq!(recv_inc, recv_dense, "incremental recv1 mismatch");

        let mut q_inc = q_ref.clone();
        let mut a_inc = a_ref.clone();
        let _mrep = incremental_mfd_and_geo(
            &mesh,
            &filled_new,
            &filled_ref,
            &runoff_w,
            &outlet,
            &forced_recv,
            &recv_inc,
            &recv_ref,
            &q_ref,
            &a_ref,
            &mut q_inc,
            &mut a_inc,
            &p,
            &changed_f1,
            &mut scratch,
        );
        for i in 0..n {
            assert_eq!(q_inc[i].to_bits(), q_dense[i].to_bits(), "q_mfd bit-diff at {i}");
            assert_eq!(a_inc[i].to_bits(), a_dense[i].to_bits(), "a_geo bit-diff at {i}");
        }
    }

    fn dense_mfd_and_geo(
        mesh: &CompactVoronoi,
        filled: &[f64],
        order: &[u32],
        recv: &[i32],
        forced_recv: &[i32],
        runoff_w: &[f64],
        outlet: &[bool],
        p: &MeshLevelParams,
    ) -> (Vec<f64>, Vec<f64>) {
        let n = mesh.len();
        let mut q_mfd = vec![0.0f64; n];
        let mut a_geo = vec![0.0f64; n];
        for i in 0..n {
            if !outlet[i] {
                let pa = mesh.poly_area_m2(i);
                q_mfd[i] = pa * runoff_w[i];
                a_geo[i] = pa;
            }
        }
        let mut nbr_v = Vec::with_capacity(12);
        let mut nbr_w = Vec::with_capacity(12);
        for &u32_id in order.iter().rev() {
            let u = u32_id as usize;
            if outlet[u] {
                continue;
            }
            if recv[u] >= 0 {
                a_geo[recv[u] as usize] += a_geo[u];
            }
            let fr = forced_recv[u];
            if fr >= 0 {
                let fv = fr as usize;
                if filled[u] > filled[fv] {
                    q_mfd[fv] += q_mfd[u];
                    continue;
                }
            }
            let fu = filled[u];
            nbr_v.clear();
            nbr_w.clear();
            let mut w_sum = 0.0f64;
            mesh.for_each_neighbor_weighted(u, |v, dist_m, edge_len_m| {
                let df = fu - filled[v];
                if df > 0.0 && edge_len_m > 0.0 {
                    let s = df / dist_m;
                    let wt = edge_len_m * libm::pow(s, p.mfd_p);
                    nbr_v.push(v);
                    nbr_w.push(wt);
                    w_sum += wt;
                }
            });
            if w_sum > 0.0 {
                let qu = q_mfd[u];
                let inv = 1.0 / w_sum;
                for (&v, &wt) in nbr_v.iter().zip(&nbr_w) {
                    q_mfd[v] += qu * (wt * inv);
                }
            }
        }
        if p.max_area_m2 > 0.0 {
            for q in &mut q_mfd {
                *q = q.min(p.max_area_m2);
            }
        }
        (q_mfd, a_geo)
    }

    #[test]
    fn incremental_mfd_uphill_forced_recv_zero_bit_diffs() {
        let (mesh, z_ref, outlet, runoff_w) = test_mesh_and_z();
        let n = mesh.len();
        let p = test_params();
        let eps = 1.0e-3;
        let forced_recv_ref = vec![-1i32; n];
        let (filled_ref, order_ref) = voronoi_priority_flood(&mesh, &z_ref, &outlet, eps);
        let recv_ref = voronoi_steepest_receiver(&mesh, &filled_ref, &outlet);
        let (q_ref, a_ref) = dense_mfd_and_geo(&mesh, &filled_ref, &order_ref, &recv_ref, &forced_recv_ref, &runoff_w, &outlet, &p);

        // Pick an interior site `c` and force it to point UPHILL to a higher Voronoi neighbor `hi`.
        let c = 10 * mesh.w + 10;
        let mut hi = usize::MAX;
        mesh.for_each_neighbor(c, |v, _| {
            if !outlet[v] && filled_ref[v] > filled_ref[c] && hi == usize::MAX {
                hi = v;
            }
        });
        assert_ne!(hi, usize::MAX);

        let mut forced_recv = forced_recv_ref.clone();
        forced_recv[c] = hi as i32;

        let mut recv_dense = recv_ref.clone();
        recv_dense[c] = hi as i32;
        let (q_dense, a_dense) = dense_mfd_and_geo(&mesh, &filled_ref, &order_ref, &recv_dense, &forced_recv, &runoff_w, &outlet, &p);

        let mut scratch = SparseScratch::new(n);
        let mut recv_inc = recv_ref.clone();
        let _cr = incremental_steepest_recv(&mesh, &filled_ref, &outlet, &forced_recv, &[c], &mut recv_inc, &mut scratch);
        assert_eq!(recv_inc, recv_dense);

        let mut q_inc = q_ref.clone();
        let mut a_inc = a_ref.clone();
        let _mrep = incremental_mfd_and_geo(
            &mesh,
            &filled_ref,
            &filled_ref,
            &runoff_w,
            &outlet,
            &forced_recv,
            &recv_inc,
            &recv_ref,
            &q_ref,
            &a_ref,
            &mut q_inc,
            &mut a_inc,
            &p,
            &[c],
            &mut scratch,
        );
        for i in 0..n {
            assert_eq!(q_inc[i].to_bits(), q_dense[i].to_bits(), "q_mfd uphill bit-diff at {i}");
            assert_eq!(a_inc[i].to_bits(), a_dense[i].to_bits(), "a_geo uphill bit-diff at {i}");
        }
    }

    #[test]
    fn incremental_exit_base_exact_matches_dense_with_uphill_cycle() {
        let (mesh, mut z_ref, outlet, _runoff_w) = test_mesh_and_z();
        let n = mesh.len();
        let eps = 1.0e-3;
        let sea_level = 0.0;
        // Raise border outlets so baseline exit_b is non-zero (100 m), making sea_level (0 m)
        // differences from uphill forced_recv edges / cycles clearly visible!
        for i in 0..n {
            if outlet[i] {
                z_ref[i] = 100.0;
            }
        }
        let (filled_ref, order_ref) = voronoi_priority_flood(&mesh, &z_ref, &outlet, eps);
        let recv_ref = voronoi_steepest_receiver(&mesh, &filled_ref, &outlet);
        let exit_b_ref = voronoi_exit_base(&z_ref, &order_ref, &recv_ref, sea_level);

        // Pick an interior site `c` and force it UPHILL to a higher neighbor `hi` whose `recv`
        // points back into `c` (creating a 2-cycle `c <-> hi`!).
        let c = 10 * mesh.w + 10;
        let mut hi = usize::MAX;
        mesh.for_each_neighbor(c, |v, _| {
            if !outlet[v] && recv_ref[v] == c as i32 && filled_ref[v] > filled_ref[c] && hi == usize::MAX {
                hi = v;
            }
        });
        if hi == usize::MAX {
            mesh.for_each_neighbor(c, |v, _| {
                if !outlet[v] && filled_ref[v] > filled_ref[c] && hi == usize::MAX {
                    hi = v;
                }
            });
        }
        assert_ne!(hi, usize::MAX);

        let mut recv_new = recv_ref.clone();
        recv_new[c] = hi as i32; // uphill edge (and cycle if recv_ref[hi] == c)

        let exit_b_dense = voronoi_exit_base(&z_ref, &order_ref, &recv_new, sea_level);
        assert_eq!(exit_b_dense[c], sea_level, "dense voronoi_exit_base must set uphill edge to sea_level");

        let mut exit_b_inc = exit_b_ref.clone();
        let mut scratch = SparseScratch::new(n);
        let _changed = incremental_exit_base_exact(&mesh, &z_ref, &filled_ref, &recv_new, &[c], sea_level, &mut exit_b_inc, &mut scratch);

        for i in 0..n {
            assert_eq!(
                exit_b_inc[i].to_bits(),
                exit_b_dense[i].to_bits(),
                "exit_b_exact bit-diff at {i} (got={} dense={})",
                exit_b_inc[i],
                exit_b_dense[i]
            );
        }
    }
}
