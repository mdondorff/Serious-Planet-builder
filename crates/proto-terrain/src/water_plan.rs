//! Water plan before erosion (Spec v16 Rules 10–12):
//! - Rule 10: Real river exit heights from one deterministic coarse route over all 6 cube faces
//!   (ocean-only outlets, real uplift, single cumulative breach cap, disk-cached per seed),
//!   applied ONLY at window border cells where a river leaves the solved area (never mixing sea
//!   into land border reads).
//! - Rule 11: Mesh-only overflow-route basin crossings (1-pass: priority flood -> deep-axis
//!   least-effort Dijkstra from each basin's overflow cell with cost/m = exp(4*(1 - d/d_max)) ->
//!   topological source-to-outlet lowering capped at 150 m below original ground).

use std::cmp::Ordering;
use std::collections::{BinaryHeap, VecDeque};
use std::path::Path;
use std::time::Instant;

use planet_cache::regions_file::SEED_WORLD_RADIUS_M;
use planet_core::cube::{direction_to_face, face_to_direction};
use planet_core::{Face, TangentWarp};
use planet_generators::bake::inputs::BakeInputs;
use planet_generators::runoff::{discharge_weight, k5_erodibility, runoff_mm, K5_K_EXPONENT};

/// Resolution per cube face of the global planetary coarse route (Rule 10).
/// `384` cells/face = `24.0 km` spacing (`12_288 / 384 = 32` regional cells per coarse cell; `884,736` global cells).
pub const COARSE_PLANET_N: usize = 384;

const DX8: [isize; 8] = [1, 1, 0, -1, -1, -1, 0, 1];
const DY8: [isize; 8] = [0, 1, 1, 1, 0, -1, -1, -1];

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
        other.z.total_cmp(&self.z).then_with(|| other.idx.cmp(&self.idx))
    }
}

/// Solved global coarse surface across all 6 cube faces (`6 * n * n` f32 heights, ocean-only outlets).
#[derive(Clone, Debug)]
pub struct CoarsePlanetExits {
    pub n: usize,
    pub face_regional_cells: usize,
    pub solved_z: Vec<f32>,
}

impl CoarsePlanetExits {
    /// Bilinearly samples ONLY land (`> 0`) cells of the solved global coarse surface at regional (`814 m`)
    /// continuous coordinates `(px, py)` on `face`, preventing coastal ocean cells from pulling inland
    /// river exits down to sea level. Returns `0.0` only if all 4 surrounding coarse cells are ocean.
    #[inline]
    pub fn sample_regional_land(&self, face: u8, px: f64, py: f64) -> f64 {
        let scale = self.n as f64 / self.face_regional_cells as f64;
        let fx = (px * scale - 0.5).clamp(0.0, (self.n - 1) as f64);
        let fy = (py * scale - 0.5).clamp(0.0, (self.n - 1) as f64);
        let x0 = fx.floor() as usize;
        let y0 = fy.floor() as usize;
        let x1 = (x0 + 1).min(self.n - 1);
        let y1 = (y0 + 1).min(self.n - 1);
        let tx = fx - x0 as f64;
        let ty = fy - y0 as f64;
        let base = face as usize * self.n * self.n;
        let corners = [
            (f64::from(self.solved_z[base + y0 * self.n + x0]), (1.0 - tx) * (1.0 - ty)),
            (f64::from(self.solved_z[base + y0 * self.n + x1]), tx * (1.0 - ty)),
            (f64::from(self.solved_z[base + y1 * self.n + x0]), (1.0 - tx) * ty),
            (f64::from(self.solved_z[base + y1 * self.n + x1]), tx * ty),
        ];
        let mut w_sum = 0.0;
        let mut z_sum = 0.0;
        for &(zv, w) in &corners {
            if zv > 0.0 && w > 0.0 {
                z_sum += zv * w;
                w_sum += w;
            }
        }
        if w_sum > 0.0 {
            z_sum / w_sum
        } else {
            0.0
        }
    }
}

#[inline]
fn global_cell_dir(n: usize, face: u8, ix: usize, iy: usize) -> planet_core::Vec3 {
    let s = 2.0 * (ix as f64 + 0.5) / n as f64 - 1.0;
    let t = 2.0 * (iy as f64 + 0.5) / n as f64 - 1.0;
    face_to_direction(&TangentWarp, Face(face), s, t)
}

#[inline]
fn global_neighbor(n: usize, face: u8, ix: usize, iy: usize, d: usize) -> usize {
    let nx = ix as isize + DX8[d];
    let ny = iy as isize + DY8[d];
    let face_stride = n * n;
    if nx >= 0 && ny >= 0 && nx < n as isize && ny < n as isize {
        return face as usize * face_stride + ny as usize * n + nx as usize;
    }
    let s = 2.0 * (nx as f64 + 0.5) / n as f64 - 1.0;
    let t = 2.0 * (ny as f64 + 0.5) / n as f64 - 1.0;
    let dir = face_to_direction(&TangentWarp, Face(face), s, t);
    let (nf, ns, nt) = direction_to_face(&TangentWarp, dir);
    let nix = (libm::floor((ns + 1.0) * 0.5 * n as f64) as isize).clamp(0, n as isize - 1) as usize;
    let niy = (libm::floor((nt + 1.0) * 0.5 * n as f64) as isize).clamp(0, n as isize - 1) as usize;
    nf.0 as usize * face_stride + niy * n + nix
}

/// Loads or computes the single planet-wide coarse route (Spec v16 Rule 10) for `seed`, cached in `cache_dir`.
/// Runs global priority-flood + cumulative-capped `1 m/km` breach (`<= 500 m` vs initial ground) +
/// `4 x 5` coarse stream-power WITH real uplift and ONLY ocean (`z <= 0`) as outlets.
pub fn load_or_build_coarse_exits(
    inputs: &BakeInputs,
    seed: u64,
    face_regional_cells: usize,
    threads: usize,
    cache_dir: &Path,
) -> Result<CoarsePlanetExits, String> {
    let n = COARSE_PLANET_N;
    let total = 6 * n * n;
    let path = cache_dir.join(format!("coarse_exits_s{seed}_n{n}_v3.f32"));
    if let Ok(bytes) = std::fs::read(&path) {
        if bytes.len() == total * 4 {
            let solved_z: Vec<f32> = bytes.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
            return Ok(CoarsePlanetExits { n, face_regional_cells, solved_z });
        }
    }

    let t0 = Instant::now();
    let threads = threads.max(1);
    let orography = inputs.orography();
    let mut z = vec![0.0f64; total];
    let mut k_scale = vec![1.0f64; total];
    let mut uplift = vec![0.0f64; total];
    let mut runoff_w = vec![1.0f64; total];
    let chunk = total.div_ceil(threads).max(1);
    let face_stride = n * n;

    let t_base_exits = Instant::now();
    std::thread::scope(|s| {
        for (ci, (((zc, kc), uc), rc)) in z
            .chunks_mut(chunk)
            .zip(k_scale.chunks_mut(chunk))
            .zip(uplift.chunks_mut(chunk))
            .zip(runoff_w.chunks_mut(chunk))
            .enumerate()
        {
            s.spawn(move || {
                let start = ci * chunk;
                for local in 0..zc.len() {
                    let idx = start + local;
                    let face = (idx / face_stride) as u8;
                    let rem = idx % face_stride;
                    let ix = rem % n;
                    let iy = rem / n;
                    let d = global_cell_dir(n, face, ix, iy);
                    let zb = inputs.base(d);
                    zc[local] = zb;
                    kc[local] = k5_erodibility(inputs.carve_factor(d) * inputs.climate_k(d, zb).k, K5_K_EXPONENT);
                    uc[local] = inputs.uplift_at(d);
                    let ro = runoff_mm(orography.precipitation_mm(d), orography.temperature_c(d));
                    rc[local] = discharge_weight(ro);
                }
            });
        }
    });
    crate::cost_audit::add_ns(&crate::cost_audit::C1.base_coarse_exits_ns, t_base_exits);
    crate::cost_audit::add_cnt(&crate::cost_audit::C1.base_coarse_exits_samples, total as u64);

    let z_init = z.clone();
    let cell_area_m2 = (4.0 * std::f64::consts::PI * SEED_WORLD_RADIUS_M * SEED_WORLD_RADIUS_M) / total as f64;
    let dx_m = libm::sqrt(cell_area_m2);
    let dist8_m: [f64; 8] = [
        dx_m,
        dx_m * std::f64::consts::SQRT_2,
        dx_m,
        dx_m * std::f64::consts::SQRT_2,
        dx_m,
        dx_m * std::f64::consts::SQRT_2,
        dx_m,
        dx_m * std::f64::consts::SQRT_2,
    ];
    let outlet: Vec<bool> = z.iter().map(|&v| v <= 0.0).collect();
    let eps = 1.0e-3;
    let cross_max_m = 150.0;
    let k_dt = 0.05;

    // 4 rounds x 5 steps of global ocean-bounded monotone crossing (<= 150 m vs z_init, no 24 m/cell forced breach)
    // + stream-power with real uplift so continental rivers keep physical equilibrium profiles.
    for _round in 0..4 {
        let (filled0, order0) = global_priority_flood(n, &z, &outlet, eps);
        let recv0 = global_steepest_receiver(n, &filled0, &outlet, &dist8_m);

        // Flat-trough monotone crossing down to the ocean (<= 150 m below z_init)
        for &u32_id in order0.iter().rev() {
            let u = u32_id as usize;
            let r = recv0[u];
            if r < 0 {
                continue;
            }
            let rv = r as usize;
            if outlet[rv] {
                continue;
            }
            let want = (z[u] - eps).max(eps);
            if z[rv] > want {
                z[rv] = want.max(z_init[rv] - cross_max_m);
            }
        }

        let (filled, order) = global_priority_flood(n, &z, &outlet, eps);
        let recv = global_steepest_receiver(n, &filled, &outlet, &dist8_m);
        let mut q = vec![0.0f64; total];
        for i in 0..total {
            if !outlet[i] {
                q[i] = cell_area_m2 * runoff_w[i];
            }
        }
        for &u32_id in order.iter().rev() {
            let u = u32_id as usize;
            if outlet[u] {
                continue;
            }
            let r = recv[u];
            if r >= 0 {
                q[r as usize] += q[u];
            }
        }

        for _step in 0..5 {
            for &u32_id in &order {
                let u = u32_id as usize;
                if outlet[u] {
                    continue;
                }
                let r = recv[u];
                if r < 0 {
                    continue;
                }
                let rv = r as usize;
                let fu = (u / face_stride) as u8;
                let fr = (rv / face_stride) as u8;
                let dist_m = if fu == fr {
                    let d_ix = ((rv % face_stride) % n) as isize - ((u % face_stride) % n) as isize;
                    let d_iy = ((rv % face_stride) / n) as isize - ((u % face_stride) / n) as isize;
                    if d_ix != 0 && d_iy != 0 { dist8_m[1] } else { dist8_m[0] }
                } else {
                    dx_m
                };
                let f = k_dt * k_scale[u] * libm::sqrt(q[u]) / dist_m;
                let hr = z[rv].max(0.0);
                let up = k_dt * uplift[u];
                let hn = (z[u] + up + f * hr) / (1.0 + f);
                z[u] = hn.max(hr + eps).max(eps);
            }
        }
    }

    // Never return an exit level higher than the initial surface
    let solved_z: Vec<f32> = z.iter().zip(&z_init).map(|(&zv, &zi)| zv.min(zi) as f32).collect();
    std::fs::create_dir_all(cache_dir).map_err(|e| format!("mkdir {}: {e}", cache_dir.display()))?;
    let mut bytes = Vec::with_capacity(total * 4);
    for &v in &solved_z {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    let _ = std::fs::write(&path, &bytes);
    println!(
        "  [Rule 10 global coarse route v2: 6x{n}x{n} ({total} cells, dx={:.1}km) solved & cached in {:.1}s]",
        dx_m * 1.0e-3,
        t0.elapsed().as_secs_f64()
    );

    Ok(CoarsePlanetExits { n, face_regional_cells, solved_z })
}

/// Summary of window-border river exit lowering (Spec v16 Rule 10).
#[derive(Clone, Debug, Default)]
pub struct BorderExitReport {
    pub total_border: usize,
    pub land_border: usize,
    pub river_exits: usize,
    pub lowered_exits: usize,
    pub raw_min_m: f64,
    pub exit_min_m: f64,
    pub max_drop_m: f64,
}

/// Spec v16 Rule 10: lowers the window border ONLY where a river actually leaves the solved window
/// (`geo_area >= min_exit_area_m2` with at least one interior donor on the flooded initial surface).
/// Non-river border cells stay at their natural initial elevation.
pub fn apply_river_border_exits(
    mesh: &crate::voronoi::CompactVoronoi,
    z: &mut [f64],
    outlet: &[bool],
    exits: &CoarsePlanetExits,
    face: u8,
    rw: usize,
    rh: usize,
    min_exit_area_m2: f64,
) -> BorderExitReport {
    let n = mesh.len();
    let eps = 1.0e-3;
    // Priority flood + steepest receiver on the unmodified initial window surface to find exiting rivers
    let mut filled = vec![0.0f64; n];
    let mut closed = vec![false; n];
    let mut heap = BinaryHeap::with_capacity(n / 8);
    for i in 0..n {
        if outlet[i] {
            filled[i] = z[i];
            closed[i] = true;
            heap.push(HeapItem { z: z[i], idx: i as u32 });
        }
    }
    let mut order = Vec::with_capacity(n);
    while let Some(HeapItem { z: cz, idx }) = heap.pop() {
        let u = idx as usize;
        order.push(idx);
        mesh.for_each_neighbor(u, |v, _d| {
            if !closed[v] {
                closed[v] = true;
                let nz = z[v].max(cz + eps);
                filled[v] = nz;
                heap.push(HeapItem { z: nz, idx: v as u32 });
            }
        });
    }

    let mut recv = vec![-1i32; n];
    for u in 0..n {
        if outlet[u] {
            continue;
        }
        let fu = filled[u];
        let mut best_s = 0.0f64;
        let mut best_v = -1i32;
        mesh.for_each_neighbor(u, |v, dist_m| {
            let df = fu - filled[v];
            if df > 0.0 {
                let s = df / dist_m;
                if s > best_s || (s == best_s && (best_v < 0 || (v as i32) < best_v)) {
                    best_s = s;
                    best_v = v as i32;
                }
            }
        });
        recv[u] = best_v;
    }

    let mut a_geo = vec![0.0f64; n];
    let mut has_interior_donor = vec![false; n];
    for i in 0..n {
        if !outlet[i] {
            a_geo[i] = mesh.poly_area_m2(i);
        }
    }
    for &u32_id in order.iter().rev() {
        let u = u32_id as usize;
        if outlet[u] {
            continue;
        }
        let r = recv[u];
        if r >= 0 {
            let rv = r as usize;
            a_geo[rv] += a_geo[u];
            has_interior_donor[rv] = true;
        }
    }

    let mut rep = BorderExitReport {
        raw_min_m: f64::INFINITY,
        exit_min_m: f64::INFINITY,
        ..Default::default()
    };
    for y in 0..rh {
        for x in 0..rw {
            if !(x == 0 || y == 0 || x + 1 == rw || y + 1 == rh) {
                continue;
            }
            rep.total_border += 1;
            let i = y * rw + x;
            if z[i] <= 0.0 {
                continue;
            }
            rep.land_border += 1;
            if has_interior_donor[i] && a_geo[i] >= min_exit_area_m2 {
                rep.river_exits += 1;
                let raw = z[i];
                let (px, py) = mesh.global_pos(i);
                let ze = exits.sample_regional_land(face, px, py).min(raw).max(0.0);
                if raw < rep.raw_min_m {
                    rep.raw_min_m = raw;
                }
                if ze < rep.exit_min_m {
                    rep.exit_min_m = ze;
                }
                let drop = raw - ze;
                if drop > 1.0e-6 {
                    rep.lowered_exits += 1;
                    if drop > rep.max_drop_m {
                        rep.max_drop_m = drop;
                    }
                    z[i] = ze;
                }
            }
        }
    }
    rep
}

fn global_priority_flood(n: usize, z: &[f64], outlet: &[bool], eps: f64) -> (Vec<f64>, Vec<u32>) {
    let total = 6 * n * n;
    let face_stride = n * n;
    let mut filled = vec![0.0f64; total];
    let mut closed = vec![false; total];
    let mut heap = BinaryHeap::with_capacity(total / 8);

    for i in 0..total {
        if outlet[i] {
            filled[i] = z[i];
            closed[i] = true;
            heap.push(HeapItem { z: z[i], idx: i as u32 });
        }
    }
    let mut order = Vec::with_capacity(total);
    while let Some(HeapItem { z: cz, idx }) = heap.pop() {
        let u = idx as usize;
        order.push(idx);
        let face = (u / face_stride) as u8;
        let rem = u % face_stride;
        let ix = rem % n;
        let iy = rem / n;
        for d in 0..8 {
            let v = global_neighbor(n, face, ix, iy, d);
            if !closed[v] {
                closed[v] = true;
                let nz = z[v].max(cz + eps * if d % 2 == 1 { std::f64::consts::SQRT_2 } else { 1.0 });
                filled[v] = nz;
                heap.push(HeapItem { z: nz, idx: v as u32 });
            }
        }
    }
    (filled, order)
}

fn global_steepest_receiver(n: usize, filled: &[f64], outlet: &[bool], dist8_m: &[f64; 8]) -> Vec<i32> {
    let total = 6 * n * n;
    let face_stride = n * n;
    let mut recv = vec![-1i32; total];
    for u in 0..total {
        if outlet[u] {
            continue;
        }
        let face = (u / face_stride) as u8;
        let rem = u % face_stride;
        let ix = rem % n;
        let iy = rem / n;
        let fu = filled[u];
        let mut best_s = 0.0f64;
        let mut best_v = -1i32;
        for d in 0..8 {
            let v = global_neighbor(n, face, ix, iy, d);
            let df = fu - filled[v];
            if df > 0.0 {
                let s = df / dist8_m[d];
                if s > best_s || (s == best_s && (best_v < 0 || (v as i32) < best_v)) {
                    best_s = s;
                    best_v = v as i32;
                }
            }
        }
        recv[u] = best_v;
    }
    recv
}

/// Summary of pre-erosion mesh basin crossings (Spec v16 Rule 11).
#[derive(Clone, Debug, Default)]
pub struct BasinCrossReport {
    pub basins: usize,
    pub basin_cells: usize,
    pub cells_cut: usize,
    pub max_cut_m: f64,
    pub elapsed_s: f64,
}

#[derive(Clone, Copy)]
struct CostItem {
    cost: f64,
    idx: u32,
}

impl PartialEq for CostItem {
    fn eq(&self, other: &Self) -> bool {
        self.cost.to_bits() == other.cost.to_bits() && self.idx == other.idx
    }
}
impl Eq for CostItem {}
impl PartialOrd for CostItem {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for CostItem {
    fn cmp(&self, other: &Self) -> Ordering {
        other.cost.total_cmp(&self.cost).then_with(|| other.idx.cmp(&self.idx))
    }
}

/// Spec v16 Rule 11: one-pass overflow-route basin crossing on the 814 m Voronoi mesh:
/// 1. Ungraded priority flood from outlets -> exact flooded height `filled` and unflooded receivers.
/// 2. Inside each flooded basin (`filled > z`), replace receivers by a least-effort Dijkstra tree
///    rooted at the basin's overflow cell with cost/m = `exp(4 * (1 - depth / max_depth))`.
/// 3. Single topological pass from sources down, lowering each non-outlet receiver to just below
///    its donor, never more than `max_cut_m` (150 m) below the original ground.
pub fn cross_basins_voronoi(
    mesh: &crate::voronoi::CompactVoronoi,
    z: &mut [f64],
    outlet: &[bool],
    skip_cell: Option<&[bool]>,
    max_cut_m: f64,
    sea_level: f64,
) -> BasinCrossReport {
    let t0 = Instant::now();
    let n = mesh.len();
    let z_orig = z.to_vec();
    let eps = 1.0e-3;

    // 1. Ungraded priority flood (`eps = 0`) recording exact parent and push rank
    let mut filled = vec![0.0f64; n];
    let mut closed = vec![false; n];
    let mut pf_parent = vec![-1i32; n];
    let mut push_rank = vec![u32::MAX; n];
    let mut rank_ctr = 0u32;
    let mut heap = BinaryHeap::with_capacity(n / 8);

    for i in 0..n {
        if outlet[i] {
            filled[i] = z[i];
            closed[i] = true;
            push_rank[i] = rank_ctr;
            rank_ctr += 1;
            heap.push(HeapItem { z: z[i], idx: i as u32 });
        }
    }
    while let Some(HeapItem { z: cz, idx }) = heap.pop() {
        let u = idx as usize;
        mesh.for_each_neighbor(u, |v, _dist_m| {
            if !closed[v] {
                closed[v] = true;
                pf_parent[v] = u as i32;
                push_rank[v] = rank_ctr;
                rank_ctr += 1;
                let nz = if cz > z[v] { cz } else { z[v] };
                filled[v] = nz;
                heap.push(HeapItem { z: nz, idx: v as u32 });
            }
        });
    }

    // Initial receivers on unflooded cells (`filled[u] == z[u]`): steepest descent on `filled`,
    // falling back to `pf_parent` on flat ties (guaranteed acyclic forest rooted at outlets).
    let mut recv = vec![-1i32; n];
    for u in 0..n {
        if outlet[u] || filled[u] > z[u] {
            continue;
        }
        let fu = filled[u];
        let mut best_s = 0.0f64;
        let mut best_v = -1i32;
        mesh.for_each_neighbor(u, |v, dist_m| {
            let df = fu - filled[v];
            if df > 0.0 {
                let s = df / dist_m;
                if s > best_s || (s == best_s && (best_v < 0 || (v as i32) < best_v)) {
                    best_s = s;
                    best_v = v as i32;
                }
            }
        });
        recv[u] = if best_v >= 0 { best_v } else { pf_parent[u] };
    }

    // 2. Identify connected flooded basins (`!outlet && filled > z` with identical spill height)
    //    and build deep-axis least-effort Dijkstra receiver tree rooted at each basin's overflow cell.
    let mut basin_id = vec![u32::MAX; n];
    let mut bfs_q = VecDeque::new();
    let mut basin_cells_buf: Vec<usize> = Vec::new();
    let mut best_cost = vec![f64::INFINITY; n];
    let mut cost_heap: BinaryHeap<CostItem> = BinaryHeap::new();
    let mut n_basins = 0usize;
    let mut total_basin_cells = 0usize;

    for start in 0..n {
        if outlet[start] || basin_id[start] != u32::MAX || filled[start] <= z[start] {
            continue;
        }
        let bid = n_basins as u32;
        n_basins += 1;
        let spill_bits = filled[start].to_bits();
        basin_id[start] = bid;
        bfs_q.clear();
        bfs_q.push_back(start);
        basin_cells_buf.clear();

        let mut first_cell = start;
        let mut first_rank = push_rank[start];
        let mut max_depth = filled[start] - z[start];

        while let Some(u) = bfs_q.pop_front() {
            basin_cells_buf.push(u);
            if push_rank[u] < first_rank {
                first_rank = push_rank[u];
                first_cell = u;
            }
            let d = filled[u] - z[u];
            if d > max_depth {
                max_depth = d;
            }
            mesh.for_each_neighbor(u, |v, _dist_m| {
                if !outlet[v]
                    && basin_id[v] == u32::MAX
                    && filled[v] > z[v]
                    && filled[v].to_bits() == spill_bits
                {
                    basin_id[v] = bid;
                    bfs_q.push_back(v);
                }
            });
        }
        total_basin_cells += basin_cells_buf.len();

        // Overflow cell = `pf_parent` of the earliest-pushed cell in this basin (guaranteed unflooded & outside `B`)
        let ov_i32 = pf_parent[first_cell];
        debug_assert!(ov_i32 >= 0, "basin has no overflow parent");
        let ov = ov_i32 as usize;

        // Least-effort Dijkstra from `ov` into `B`: cost/m = exp(4 * (1 - depth / max_depth))
        let inv_max_d = if max_depth > 1.0e-12 { 1.0 / max_depth } else { 0.0 };
        cost_heap.clear();
        best_cost[ov] = 0.0;
        cost_heap.push(CostItem { cost: 0.0, idx: ov as u32 });

        while let Some(CostItem { cost, idx }) = cost_heap.pop() {
            let u = idx as usize;
            if cost.to_bits() != best_cost[u].to_bits() {
                continue;
            }
            let du = if u == ov { 0.0 } else { filled[u] - z[u] };
            mesh.for_each_neighbor(u, |v, dist_m| {
                if basin_id[v] != bid {
                    return;
                }
                let dv = filled[v] - z[v];
                let d_edge = if u == ov { dv } else { 0.5 * (du + dv) };
                let frac = (d_edge * inv_max_d).clamp(0.0, 1.0);
                let nc = cost + dist_m * libm::exp(4.0 * (1.0 - frac));
                if nc < best_cost[v] {
                    best_cost[v] = nc;
                    recv[v] = u as i32;
                    cost_heap.push(CostItem { cost: nc, idx: v as u32 });
                }
            });
        }

        // Reset local Dijkstra costs
        best_cost[ov] = f64::INFINITY;
        for &c in &basin_cells_buf {
            best_cost[c] = f64::INFINITY;
        }
    }

    // 3. Single topological pass from sources down: lower each non-outlet receiver to just below its donor,
    //    never more than `max_cut_m` below original ground `z_orig`, skipping kept pre-erosion lake cells & rims.
    let mut in_deg = vec![0u32; n];
    for u in 0..n {
        let r = recv[u];
        if r >= 0 {
            in_deg[r as usize] += 1;
        }
    }
    let mut topo_q = VecDeque::with_capacity(n / 4);
    for i in 0..n {
        if in_deg[i] == 0 {
            topo_q.push_back(i);
        }
    }

    let mut cut_mask = vec![false; n];
    let mut max_cut_seen = 0.0f64;
    let mut visited = 0usize;
    while let Some(u) = topo_q.pop_front() {
        visited += 1;
        let r = recv[u];
        if r >= 0 {
            let rv = r as usize;
            let skipped = skip_cell.is_some_and(|s| s[u] || s[rv]);
            if !outlet[rv] && !skipped {
                let target = (z[u] - eps).max(z_orig[rv] - max_cut_m).max(sea_level + eps);
                if target < z[rv] {
                    z[rv] = target;
                    cut_mask[rv] = true;
                    let cut = z_orig[rv] - z[rv];
                    if cut > max_cut_seen {
                        max_cut_seen = cut;
                    }
                }
            }
            in_deg[rv] -= 1;
            if in_deg[rv] == 0 {
                topo_q.push_back(rv);
            }
        }
    }
    debug_assert_eq!(visited, n, "Rule 11 receiver graph had a cycle ({visited} != {n})");

    let cells_cut = cut_mask.iter().filter(|&&c| c).count();
    BasinCrossReport {
        basins: n_basins,
        basin_cells: total_basin_cells,
        cells_cut,
        max_cut_m: max_cut_seen,
        elapsed_s: t0.elapsed().as_secs_f64(),
    }
}
