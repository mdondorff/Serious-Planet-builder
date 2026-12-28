//! Water plan before erosion (Spec v15 Rules 10–12):
//! - Rule 10: Real river exit heights from one deterministic coarse route over all 6 cube faces
//!   (ocean-only outlets, zero artificial land borders, disk-cached per seed).
//! - Rule 11: Mesh-only basin crossings (constrained least-effort path breaching on the 814 m
//!   Voronoi graph, max cut 150 m, never a square grid).

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::path::Path;
use std::time::Instant;

use planet_cache::regions_file::SEED_WORLD_RADIUS_M;
use planet_core::cube::{direction_to_face, face_to_direction};
use planet_core::{Face, TangentWarp};
use planet_generators::bake::inputs::BakeInputs;
use planet_generators::runoff::{discharge_weight, k5_erodibility, runoff_mm, K5_K_EXPONENT};

/// Resolution per cube face of the global planetary coarse route (Rule 10).
/// `384` cells/face = `26.1 km` spacing (`12_288 / 384 = 32` regional cells per coarse cell; `884,736` global cells).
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
    /// Bilinearly samples the solved global coarse elevation at regional (`814 m`) continuous coordinates `(px, py)`
    /// on `face`. Always deterministic and window-independent.
    #[inline]
    pub fn sample_regional(&self, face: u8, px: f64, py: f64) -> f64 {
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
        let z00 = f64::from(self.solved_z[base + y0 * self.n + x0]);
        let z10 = f64::from(self.solved_z[base + y0 * self.n + x1]);
        let z01 = f64::from(self.solved_z[base + y1 * self.n + x0]);
        let z11 = f64::from(self.solved_z[base + y1 * self.n + x1]);
        let a = z00 + tx * (z10 - z00);
        let b = z01 + tx * (z11 - z01);
        a + ty * (b - a)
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

/// Loads or computes the single planet-wide coarse route (Rule 10) for `seed`, cached in `cache_dir`.
/// Runs global priority-flood + `1 m/km` breach + `4 x 5` coarse stream-power with ONLY ocean (`z <= 0`) as outlets.
pub fn load_or_build_coarse_exits(
    inputs: &BakeInputs,
    seed: u64,
    face_regional_cells: usize,
    threads: usize,
    cache_dir: &Path,
) -> Result<CoarsePlanetExits, String> {
    let n = COARSE_PLANET_N;
    let total = 6 * n * n;
    let path = cache_dir.join(format!("coarse_exits_s{seed}_n{n}_v1.f32"));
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
    let mut runoff_w = vec![1.0f64; total];
    let chunk = total.div_ceil(threads).max(1);
    let face_stride = n * n;

    std::thread::scope(|s| {
        for (ci, ((zc, kc), rc)) in z
            .chunks_mut(chunk)
            .zip(k_scale.chunks_mut(chunk))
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
                    let ro = runoff_mm(orography.precipitation_mm(d), orography.temperature_c(d));
                    rc[local] = discharge_weight(ro);
                }
            });
        }
    });

    // Exact global spherical cell spacing and ocean-only outlets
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
    let breach_slope = 1.0e-3;
    let breach_max_m = 500.0;
    let k_dt = 0.05;

    // 4 rounds x 5 steps of global ocean-bounded breach + stream-power (incise-only: never lifts ridges)
    for _round in 0..4 {
        // 1. Global priority-flood from ocean across all 6 cube faces
        let (filled0, order0) = global_priority_flood(n, &z, &outlet, eps);
        let recv0 = global_steepest_receiver(n, &filled0, &outlet, &dist8_m);
        let z_round_start = z.clone();

        // 2. Global 1 m/km breach along drainage paths down to the ocean (never below sea level)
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
            // Compute actual edge distance (dist8_m for same face, geodesic across cube seam)
            let fu = (u / face_stride) as u8;
            let fr = (rv / face_stride) as u8;
            let dist_m = if fu == fr {
                let d_ix = ((rv % face_stride) % n) as isize - ((u % face_stride) % n) as isize;
                let d_iy = ((rv % face_stride) / n) as isize - ((u % face_stride) / n) as isize;
                if d_ix != 0 && d_iy != 0 { dist8_m[1] } else { dist8_m[0] }
            } else {
                dx_m
            };
            let want = (z[u] - breach_slope * dist_m).max(eps);
            if z[rv] > want {
                z[rv] = want.max(z_round_start[rv] - breach_max_m);
            }
        }

        // 3. Re-flood & accumulate global discharge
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

        // 4. 5 implicit stream-power steps (incise-only, ocean base level)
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
                let hn = (z[u] + f * hr) / (1.0 + f);
                z[u] = hn.max(hr + eps).max(eps).min(z[u]);
            }
        }
    }

    let solved_z: Vec<f32> = z.iter().map(|&v| v as f32).collect();
    std::fs::create_dir_all(cache_dir).map_err(|e| format!("mkdir {}: {e}", cache_dir.display()))?;
    let mut bytes = Vec::with_capacity(total * 4);
    for &v in &solved_z {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    let _ = std::fs::write(&path, &bytes);
    println!("  [Rule 10 global coarse route: 6x{n}x{n} ({total} cells, dx={:.1}km) solved & cached in {:.1}s]", dx_m * 1.0e-3, t0.elapsed().as_secs_f64());

    Ok(CoarsePlanetExits { n, face_regional_cells, solved_z })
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

/// Summary of pre-erosion mesh basin crossings (Spec v15 Rule 11).
#[derive(Clone, Debug, Default)]
pub struct BasinCrossReport {
    pub passes: usize,
    pub drained: usize,
    pub kept_over_cap: usize,
    pub cells_cut: usize,
    pub max_cut_m: f64,
    pub elapsed_s: f64,
}

#[derive(Clone, Copy)]
struct DijkstraItem {
    cost: f64,
    hops: u32,
    idx: u32,
}

impl PartialEq for DijkstraItem {
    fn eq(&self, other: &Self) -> bool {
        self.cost.to_bits() == other.cost.to_bits() && self.hops == other.hops && self.idx == other.idx
    }
}
impl Eq for DijkstraItem {}
impl PartialOrd for DijkstraItem {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for DijkstraItem {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .cost
            .total_cmp(&self.cost)
            .then_with(|| other.hops.cmp(&self.hops))
            .then_with(|| other.idx.cmp(&self.idx))
    }
}

/// Ungraded Voronoi priority-flood (`eps = 0`) so every closed basin forms a flat at its exact spill height.
fn voronoi_flood_ungraded(mesh: &crate::voronoi::CompactVoronoi, z: &[f64], outlet: &[bool]) -> Vec<f64> {
    let n = mesh.len();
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
    while let Some(HeapItem { z: cz, idx }) = heap.pop() {
        let u = idx as usize;
        mesh.for_each_neighbor(u, |v, _dist_m| {
            if !closed[v] {
                closed[v] = true;
                let nz = z[v].max(cz);
                filled[v] = nz;
                heap.push(HeapItem { z: nz, idx: v as u32 });
            }
        });
    }
    filled
}

/// Spec v15 Rule 11: drains closed basins on the 814 m Voronoi mesh before erosion along a natural
/// least-effort path over Voronoi neighbors (never a square grid), cutting at most `max_cut_m` (150 m)
/// relative to the initial pre-crossing surface. Higher barriers are left to erosion.
pub fn cross_basins_voronoi(
    mesh: &crate::voronoi::CompactVoronoi,
    z: &mut [f64],
    outlet: &[bool],
    max_cut_m: f64,
    sea_level: f64,
) -> BasinCrossReport {
    let t0 = Instant::now();
    let n = mesh.len();
    let z_init = z.to_vec();
    let min_lift_m = 0.5;
    let max_passes = 8usize;
    let max_hops = 200u32;
    let eps = 1.0e-3;

    let mut report = BasinCrossReport::default();
    let mut comp_id = vec![u32::MAX; n];
    let mut stamp = vec![0u32; n];
    let mut stamp_cur = 0u32;
    let mut best_cost = vec![f64::INFINITY; n];
    let mut best_hops = vec![u32::MAX; n];
    let mut parent = vec![u32::MAX; n];
    let mut touched: Vec<u32> = Vec::with_capacity(4096);
    let mut bfs_q = std::collections::VecDeque::new();
    let mut heap: BinaryHeap<DijkstraItem> = BinaryHeap::new();
    let mut path_buf: Vec<usize> = Vec::new();
    let mut cut_mask = vec![false; n];

    for pass in 1..=max_passes {
        let filled = voronoi_flood_ungraded(mesh, z, outlet);
        comp_id.fill(u32::MAX);

        // Identify connected flat components where `filled[u] > z[u] + 0.05` at the same spill level
        let mut flats: Vec<Vec<u32>> = Vec::new();
        let mut candidates: Vec<(f64, u32, usize)> = Vec::new();
        let mut kept_this_pass = 0usize;

        for start in 0..n {
            if comp_id[start] != u32::MAX || outlet[start] || filled[start] - z[start] <= 0.05 {
                continue;
            }
            let fid = flats.len() as u32;
            let spill = filled[start];
            comp_id[start] = fid;
            bfs_q.clear();
            bfs_q.push_back(start);
            let mut cells = Vec::new();
            let mut floor_idx = start as u32;
            let mut floor_z = z[start];
            while let Some(u) = bfs_q.pop_front() {
                cells.push(u as u32);
                if z[u] < floor_z || (z[u] == floor_z && (u as u32) < floor_idx) {
                    floor_z = z[u];
                    floor_idx = u as u32;
                }
                mesh.for_each_neighbor(u, |v, _d| {
                    if comp_id[v] == u32::MAX
                        && !outlet[v]
                        && filled[v] - z[v] > 0.05
                        && libm::fabs(filled[v] - spill) <= 1.0e-6
                    {
                        comp_id[v] = fid;
                        bfs_q.push_back(v);
                    }
                });
            }
            let lift = spill - floor_z;
            if lift >= min_lift_m {
                if lift > max_cut_m {
                    kept_this_pass += 1;
                } else {
                    candidates.push((floor_z, floor_idx, flats.len()));
                }
            }
            flats.push(cells);
        }

        // Deterministic order: lowest basin floor first, tie-broken by site index
        candidates.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let mut drained_this_pass = 0usize;

        for &(zp_orig, floor_u32, fi) in &candidates {
            let floor = floor_u32 as usize;
            let zp = z[floor];
            if zp > zp_orig + 1.0e-9 {
                continue;
            }
            stamp_cur = stamp_cur.wrapping_add(1);
            if stamp_cur == 0 {
                stamp.fill(0);
                stamp_cur = 1;
            }
            for &c in &flats[fi] {
                stamp[c as usize] = stamp_cur;
            }

            // Valid exit: outside this flat, strictly lower (or outlet <= zp) and drained (`filled < zp`)
            let is_exit = |q: usize, z_slice: &[f64]| -> bool {
                stamp[q] != stamp_cur && if outlet[q] { z_slice[q] <= zp } else { z_slice[q] < zp && filled[q] < zp }
            };

            heap.clear();
            touched.clear();
            best_cost[floor] = 0.0;
            best_hops[floor] = 0;
            parent[floor] = u32::MAX;
            touched.push(floor_u32);
            heap.push(DijkstraItem { cost: 0.0, hops: 0, idx: floor_u32 });

            let mut found_exit: Option<usize> = None;
            while let Some(DijkstraItem { cost, hops, idx }) = heap.pop() {
                let u = idx as usize;
                if cost.to_bits() != best_cost[u].to_bits() || hops != best_hops[u] {
                    continue;
                }
                if is_exit(u, z) {
                    found_exit = Some(u);
                    break;
                }
                if hops >= max_hops {
                    continue;
                }
                mesh.for_each_neighbor(u, |v, dist_m| {
                    let exit = is_exit(v, z);
                    if !exit {
                        if outlet[v] {
                            return;
                        }
                        // Total cut relative to original pre-crossing surface must never exceed `max_cut_m`
                        let cut_from_init = z_init[v] - zp;
                        if cut_from_init > max_cut_m {
                            return;
                        }
                    }
                    let up = (z[v] - zp).max(0.0);
                    let edge_cost = if exit { 1.0e-3 * dist_m } else { up * dist_m + 1.0e-3 * dist_m };
                    let nc = cost + edge_cost;
                    let nh = hops + 1;
                    if nc < best_cost[v] || (nc == best_cost[v] && nh < best_hops[v]) {
                        if best_cost[v].is_infinite() {
                            touched.push(v as u32);
                        }
                        best_cost[v] = nc;
                        best_hops[v] = nh;
                        parent[v] = idx;
                        heap.push(DijkstraItem { cost: nc, hops: nh, idx: v as u32 });
                    }
                });
            }

            if let Some(exit_node) = found_exit {
                path_buf.clear();
                let mut cur = exit_node;
                while cur != floor {
                    path_buf.push(cur);
                    let p = parent[cur];
                    if p == u32::MAX {
                        break;
                    }
                    cur = p as usize;
                }
                path_buf.push(floor);
                path_buf.reverse();

                // Carve strictly falling channel from `floor` to `exit_node` without exceeding `max_cut_m`
                let z_end = z[exit_node];
                let k_steps = path_buf.len().saturating_sub(1);
                for (step_i, &v) in path_buf.iter().enumerate().skip(1).take(k_steps.saturating_sub(1)) {
                    let target = (zp - eps * step_i as f64)
                        .max(z_end)
                        .max(z_init[v] - max_cut_m)
                        .max(sea_level + eps);
                    if z[v] > target {
                        z[v] = target;
                        cut_mask[v] = true;
                        let cut = z_init[v] - z[v];
                        if cut > report.max_cut_m {
                            report.max_cut_m = cut;
                        }
                    }
                }
                drained_this_pass += 1;
            } else {
                kept_this_pass += 1;
            }

            for &t in &touched {
                let ti = t as usize;
                best_cost[ti] = f64::INFINITY;
                best_hops[ti] = u32::MAX;
                parent[ti] = u32::MAX;
            }
        }

        report.kept_over_cap = kept_this_pass;
        if drained_this_pass == 0 {
            break;
        }
        report.passes = pass;
        report.drained += drained_this_pass;
    }

    report.cells_cut = cut_mask.iter().filter(|&&c| c).count();
    report.elapsed_s = t0.elapsed().as_secs_f64();
    report
}

