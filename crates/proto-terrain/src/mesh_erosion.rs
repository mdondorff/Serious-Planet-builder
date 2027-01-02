//! Step 3 — Rough Approach C Voronoi erosion (814 m -> 204 m -> 102 m, K7 removed) + Gate G2 border test.
//!
//! Zero legacy workarounds: no e3p, no D8 jitter, no window_cut, no PreBreach, no 4-cell Catmull-Rom clamp,
//! no K7 trench burn, no post-K7 rim floors, no spread_pits.

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use planet_cache::region_bake::LOCAL_PER_REGIONAL;
use planet_cache::regions_file::{base_lattice, region_inputs_id, RegionEntry, RegionLayout, SEED_WORLD_RADIUS_M};
use planet_core::cube::face_to_direction;
use planet_core::{smoothstep, Face, TangentWarp, Vec3};
use planet_generators::bake::inputs::BakeInputs;
use planet_generators::global::read_elevation_c1;
use planet_generators::runoff::{discharge_weight, k5_erodibility, runoff_mm, K5_K_EXPONENT};
use planet_world_def::WorldDefinition;

use crate::base_cache::{load_or_eval_avg102_2x2, load_or_eval_ref_base, local_dir, par_fill_f32};
use crate::control::{run_control, RunOutput, StageSurface};
use crate::params::{MeshLevelParams, Params};
use crate::regions::RegionDef;
use crate::voronoi::{site_frac, CompactVoronoi};

pub const LEVEL_TAG_814: u64 = 0x0814_0001;
pub const LEVEL_TAG_204: u64 = 0x0204_0002;
pub const LOCAL_PER_204: usize = 2; // 204 m cell = 2 x 2 local 102 m cells
pub const FINE204_PER_814: usize = 4; // 814 m cell = 4 x 4 cells of 204 m

#[derive(Clone, Copy)]
struct HeapNode {
    z: f64,
    gx: u32,
    gy: u32,
    idx: u32,
}

impl PartialEq for HeapNode {
    fn eq(&self, other: &Self) -> bool {
        self.z.to_bits() == other.z.to_bits() && self.gx == other.gx && self.gy == other.gy
    }
}
impl Eq for HeapNode {}
impl PartialOrd for HeapNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for HeapNode {
    fn cmp(&self, other: &Self) -> Ordering {
        // Min-heap by filled elevation, tie-broken strictly by global planet (gx, gy) (E6).
        other
            .z
            .total_cmp(&self.z)
            .then_with(|| other.gx.cmp(&self.gx))
            .then_with(|| other.gy.cmp(&self.gy))
    }
}

/// Evaluates or caches `q x q` area-averaged `inputs.base` around every Voronoi site `(px, py)` of `mesh` (B1, B2).
pub fn load_or_eval_mesh_base(
    inputs: &BakeInputs,
    mesh: &CompactVoronoi,
    quad: usize,
    threads: usize,
    cache_dir: &Path,
) -> Result<Vec<f32>, String> {
    let fname = format!(
        "voro_base_s{}_f{}_t{:x}_q{}_{}_{}_{}x{}.f32",
        mesh.seed, mesh.face, mesh.level_tag, quad, mesh.i0, mesh.j0, mesh.w, mesh.h
    );
    let path: PathBuf = cache_dir.join(fname);
    let n = mesh.len();
    if path.exists() {
        let bytes = std::fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        if bytes.len() == n * 4 {
            return Ok(bytes.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect());
        }
    }
    let t_eval = Instant::now();
    let nf = mesh.face_cells as f64;
    let face = Face(mesh.face);
    let inv_q = 1.0 / quad as f64;
    let inv_q2 = inv_q * inv_q;
    let mut out = vec![0.0f32; n];
    par_fill_f32(&mut out, mesh.w, threads, &|idx| {
        let (px, py) = mesh.global_pos(idx);
        let mut sum = 0.0f64;
        for sj in 0..quad {
            let oy = (sj as f64 + 0.5) * inv_q - 0.5;
            let t = 2.0 * (py + oy) / nf - 1.0;
            for si in 0..quad {
                let ox = (si as f64 + 0.5) * inv_q - 0.5;
                let s = 2.0 * (px + ox) / nf - 1.0;
                sum += inputs.base(face_to_direction(&TangentWarp, face, s, t));
            }
        }
        sum * inv_q2
    });
    let samples = (n * quad * quad) as u64;
    if mesh.level_tag == LEVEL_TAG_814 {
        crate::cost_audit::add_ns(&crate::cost_audit::C1.base_814_ns, t_eval);
        crate::cost_audit::add_cnt(&crate::cost_audit::C1.base_814_samples, samples);
    } else {
        crate::cost_audit::add_ns(&crate::cost_audit::C1.base_204_ns, t_eval);
        crate::cost_audit::add_cnt(&crate::cost_audit::C1.base_204_samples, samples);
    }
    std::fs::create_dir_all(cache_dir).map_err(|e| format!("mkdir {}: {e}", cache_dir.display()))?;
    let mut raw = Vec::with_capacity(n * 4);
    for &v in &out {
        raw.extend_from_slice(&v.to_le_bytes());
    }
    std::fs::write(&path, raw).map_err(|e| format!("write {}: {e}", path.display()))?;
    Ok(out)
}

/// Priority flood on `mesh` returning `(filled, asc_order)` in deterministic global `(z, gx, gy)` order.
pub(crate) fn voronoi_priority_flood(mesh: &CompactVoronoi, z: &[f64], outlet: &[bool], eps: f64) -> (Vec<f64>, Vec<u32>) {
    let n = mesh.len();
    let mut filled = vec![0.0f64; n];
    let mut closed = vec![false; n];
    let mut heap = BinaryHeap::with_capacity(mesh.w * 2 + mesh.h * 2);

    for i in 0..n {
        if outlet[i] {
            filled[i] = z[i];
            closed[i] = true;
            heap.push(HeapNode {
                z: z[i],
                gx: (mesh.i0 + i % mesh.w) as u32,
                gy: (mesh.j0 + i / mesh.w) as u32,
                idx: i as u32,
            });
        }
    }

    let mut order = Vec::with_capacity(n);
    while let Some(HeapNode { z: cz, idx, .. }) = heap.pop() {
        let u = idx as usize;
        order.push(idx);
        mesh.for_each_neighbor(u, |v, dist_m| {
            if !closed[v] {
                closed[v] = true;
                let step_eps = eps * (dist_m / mesh.dx_m).max(0.1);
                let nz = z[v].max(cz + step_eps);
                filled[v] = nz;
                heap.push(HeapNode {
                    z: nz,
                    gx: (mesh.i0 + v % mesh.w) as u32,
                    gy: (mesh.j0 + v / mesh.w) as u32,
                    idx: v as u32,
                });
            }
        });
    }
    (filled, order)
}

/// Steepest-descent single receiver on `filled` (for breaching and single-stem river extraction).
pub(crate) fn voronoi_steepest_receiver(mesh: &CompactVoronoi, filled: &[f64], outlet: &[bool]) -> Vec<i32> {
    let n = mesh.len();
    let mut recv = vec![-1i32; n];
    for u in 0..n {
        if outlet[u] {
            continue;
        }
        let fu = filled[u];
        let mut best_slope = 0.0f64;
        let mut best_v = -1i32;
        mesh.for_each_neighbor(u, |v, dist_m| {
            let df = fu - filled[v];
            if df > 0.0 {
                let s = df / dist_m;
                if s > best_slope {
                    best_slope = s;
                    best_v = v as i32;
                }
            }
        });
        recv[u] = best_v;
    }
    recv
}

/// Computes exit base level for each node along steepest-descent chains (E3: never breach below exit!).
pub(crate) fn voronoi_exit_base(z: &[f64], order: &[u32], recv: &[i32], sea_level: f64) -> Vec<f64> {
    let n = z.len();
    let mut base = vec![sea_level; n];
    // `order` is ascending in `filled` (outlets first -> peaks last), so receiver is always visited before donor.
    for &u32_id in order {
        let u = u32_id as usize;
        let r = recv[u];
        if r < 0 {
            base[u] = z[u].max(sea_level);
        } else {
            base[u] = base[r as usize];
        }
    }
    base
}

/// Runs `p.rounds x p.steps` of implicit MFD-DAG Voronoi stream-power erosion + ridge-preserving diffusion
/// + production `1e-3`/`2e-4` breach rule (E3) with optional fixed river beds & smooth floors (E4)
/// and optional pre-erosion lake constraints (Spec v18 Rules 15–16).
/// Returns final `(mfd_area_m2, single_recv, geo_area_m2)`.
#[allow(clippy::too_many_arguments)]
fn solve_voronoi_level(
    mesh: &CompactVoronoi,
    z: &mut [f64],
    k_scale: &[f64],
    uplift: &[f64],
    runoff_w: &[f64],
    outlet: &[bool],
    fixed_bed: &[Option<f64>],
    floor_z: &[Option<f64>],
    floor_w: &[f64],
    p: &MeshLevelParams,
    sea_level: f64,
    pre_lakes: Option<&crate::lakes::PreErosionLakes814>,
) -> (Vec<f64>, Vec<i32>, Vec<f64>) {
    let n = mesh.len();
    let eps = 1.0e-3;
    let z_initial = z.to_vec();
    let taper: Vec<f64> = if p.incise_only {
        vec![0.0; n]
    } else {
        z_initial.iter().map(|&h| smoothstep(0.0, 40.0, h - sea_level)).collect()
    };

    // Enforce initial fixed beds
    for i in 0..n {
        if let Some(b) = fixed_bed[i] {
            z[i] = b;
        }
    }

    let mut last_mfd_area = vec![0.0f64; n];
    let mut last_recv = vec![-1i32; n];
    let mut last_geo_area = vec![0.0f64; n];

    // Pre-allocate neighbor scratch per site iteration
    let mut nbr_v = Vec::with_capacity(12);
    let mut nbr_w = Vec::with_capacity(12);
    let mut nbr_d = Vec::with_capacity(12);
    let mut z_diff = vec![0.0f64; n];
    let mut z_eff = if pre_lakes.is_some() { vec![0.0f64; n] } else { Vec::new() };

    for _round in 0..p.rounds {
        // 1. Priority flood + steepest receiver + E3 breach (production breach slope, never below exit)
        let (filled0, order0) = if let Some(pl) = pre_lakes {
            for i in 0..n {
                z_eff[i] = if pl.is_open_lake_cell[i] {
                    pl.lake_level[i].unwrap_or(z[i]).max(z[i])
                } else {
                    z[i]
                };
            }
            voronoi_priority_flood(mesh, &z_eff, outlet, eps)
        } else {
            voronoi_priority_flood(mesh, z, outlet, eps)
        };
        let recv0 = voronoi_steepest_receiver(mesh, &filled0, outlet);
        let exit_b = voronoi_exit_base(if pre_lakes.is_some() { &z_eff } else { z }, &order0, &recv0, sea_level);
        let z_round_start = z.to_vec();

        if p.breach_max_m > 0.0 {
            for &u32_id in order0.iter().rev() {
                let u = u32_id as usize;
                let r = recv0[u];
                if r < 0 {
                    continue;
                }
                let rv = r as usize;
                if outlet[rv] || fixed_bed[rv].is_some() || pre_lakes.is_some_and(|pl| pl.is_any_lake_cell[rv]) {
                    continue;
                }
                // Compute distance u -> rv
                let (ux, uy) = mesh.global_pos(u);
                let (vx, vy) = mesh.global_pos(rv);
                let dist_m = libm::hypot(vx - ux, vy - uy) * mesh.dx_m;
                let mut want = (z[u] - p.breach_slope * dist_m).max(sea_level + eps).max(exit_b[rv]);
                if let Some(fl) = floor_z[rv] {
                    if floor_w[rv] >= 0.99 {
                        want = want.max(fl);
                    }
                }
                if z[rv] > want {
                    let min_allowed = z_round_start[rv] - p.breach_max_m;
                    z[rv] = want.max(min_allowed);
                }
            }
        }

        // 2. Re-flood on breached surface & accumulate MFD discharge + single-receiver geometric area
        let (filled, order) = if let Some(pl) = pre_lakes {
            for i in 0..n {
                z_eff[i] = if pl.is_open_lake_cell[i] {
                    pl.lake_level[i].unwrap_or(z[i]).max(z[i])
                } else {
                    z[i]
                };
            }
            voronoi_priority_flood(mesh, &z_eff, outlet, eps)
        } else {
            voronoi_priority_flood(mesh, z, outlet, eps)
        };
        let recv = voronoi_steepest_receiver(mesh, &filled, outlet);

        let mut q_mfd = vec![0.0f64; n];
        let mut a_geo = vec![0.0f64; n];
        for i in 0..n {
            if !outlet[i] {
                let pa = mesh.poly_area_m2(i);
                q_mfd[i] = pa * runoff_w[i];
                a_geo[i] = pa;
            }
        }
        // Accumulate descending in `filled`
        for &u32_id in order.iter().rev() {
            let u = u32_id as usize;
            if outlet[u] {
                continue;
            }
            if recv[u] >= 0 {
                a_geo[recv[u] as usize] += a_geo[u];
            }
            let fu = filled[u];
            nbr_v.clear();
            nbr_w.clear();
            let mut w_sum = 0.0f64;
            mesh.for_each_neighbor_weighted(u, |v, dist_m, edge_len_m| {
                let df = fu - filled[v];
                if df > 0.0 && edge_len_m > 0.0 {
                    let s = df / dist_m;
                    let w = edge_len_m * libm::pow(s, p.mfd_p);
                    nbr_v.push(v);
                    nbr_w.push(w);
                    w_sum += w;
                }
            });
            if w_sum > 0.0 {
                let qu = q_mfd[u];
                let inv = 1.0 / w_sum;
                for (&v, &w) in nbr_v.iter().zip(&nbr_w) {
                    q_mfd[v] += qu * (w * inv);
                }
            }
        }
        if p.max_area_m2 > 0.0 {
            for q in &mut q_mfd {
                *q = q.min(p.max_area_m2);
            }
        }

        // 3. Implicit MFD-DAG stream-power steps (ascending `filled` order: lower neighbors updated first)
        for _step in 0..p.steps {
            for &u32_id in &order {
                let u = u32_id as usize;
                if outlet[u] {
                    continue;
                }
                if let Some(b) = fixed_bed[u] {
                    z[u] = b;
                    continue;
                }
                // Spec v18 Rule 16: kept open lakes are neither cut nor filled; closed/dry basins rise with uplift only.
                if let Some(pl) = pre_lakes {
                    if pl.is_any_lake_cell[u] {
                        if !pl.is_open_lake_cell[u] && !p.incise_only {
                            let up = p.k_dt * uplift[u] * taper[u];
                            z[u] = (z[u] + up).max(sea_level + eps);
                        }
                        continue;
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
                        let w = edge_len_m * libm::pow(df / dist_m, p.mfd_p);
                        nbr_v.push(v);
                        nbr_w.push(w);
                        nbr_d.push(dist_m);
                        w_sum += w;
                    }
                });
                if w_sum <= 0.0 {
                    continue;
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
                // E4: smooth near-river floor protection (full within 300 m, smooth fade to 800 m)
                if let Some(fl) = floor_z[u] {
                    if zn < fl {
                        let w = floor_w[u];
                        zn = zn + w * (fl - zn);
                    }
                }
                // Spec v18 Rule 15: outlets of kept lakes can drop but may not rise above their height limit.
                if let Some(lim) = pre_lakes.and_then(|pl| pl.outlet_limit[u]) {
                    zn = zn.min(lim);
                }
                z[u] = zn;
            }

            // 4. Spec v15 Rule 23 slope smoothing: weighted by shared cell edge / distance,
            //    fading out where water flows (water_fade) and gradually on crests above neighbours' mean (crest_fade).
            if p.diff_kappa > 0.0 {
                let a0_m2 = p.diff_a0_cells * mesh.dx_m * mesh.dx_m;
                z_diff.copy_from_slice(z);
                for u in 0..n {
                    if outlet[u] || fixed_bed[u].is_some() || pre_lakes.is_some_and(|pl| pl.is_any_lake_cell[u]) {
                        continue;
                    }
                    let zu = z[u];
                    let mut lap_num = 0.0f64;
                    let mut lap_den = 0.0f64;
                    let mut max_slope = 0.0f64;
                    mesh.for_each_neighbor_weighted(u, |v, dist_m, edge_len_m| {
                        let zv = if let Some(pl) = pre_lakes {
                            if pl.is_open_lake_cell[v] {
                                pl.lake_level[v].unwrap_or(z[v]).max(z[v])
                            } else {
                                z[v]
                            }
                        } else {
                            z[v]
                        };
                        let dv = zv - zu;
                        let inv_d = 1.0 / dist_m;
                        let w = edge_len_m * inv_d;
                        lap_num += dv * w;
                        lap_den += w;
                        let s = libm::fabs(dv) * inv_d;
                        if s > max_slope {
                            max_slope = s;
                        }
                    });
                    if lap_den <= 0.0 {
                        continue;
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
                    if let Some(fl) = floor_z[u] {
                        if zn < fl {
                            let w = floor_w[u];
                            zn = zn + w * (fl - zn);
                        }
                    }
                    if let Some(lim) = pre_lakes.and_then(|pl| pl.outlet_limit[u]) {
                        zn = zn.min(lim);
                    }
                    z_diff[u] = zn;
                }
                z.copy_from_slice(&z_diff);
            }
        }

        last_mfd_area = q_mfd;
        last_recv = recv;
        last_geo_area = a_geo;
    }

    (last_mfd_area, last_recv, last_geo_area)
}

/// One directed 814 m river edge `(p0 -> p1)` in 204 m cell-index coordinates with monotone bed levels.
#[derive(Clone, Copy, Debug)]
pub struct RiverEdge204 {
    pub x0: f64,
    pub y0: f64,
    pub z0: f64,
    pub x1: f64,
    pub y1: f64,
    pub z1: f64,
    /// Upstream geometric drainage area (m^2) at `p0`.
    pub area_m2: f64,
}

/// Spec v4 W8 measurement: river height above lowest ground within 600 m (along-river slope removed)
/// and directly beneath the river, excluding a 600 m rim inside the region box.
#[derive(Clone, Copy, Debug, Default)]
pub struct W8Stats {
    pub total_len_km: f64,
    pub over_20m_pct: f64,
    #[allow(dead_code)]
    pub over_5m_pct: f64,
    pub w8_p99_m: f64,
    pub w8_max_m: f64,
    pub under_over_5m_pct: f64,
    #[allow(dead_code)]
    pub under_p99_m: f64,
    pub under_max_m: f64,
    /// Fraction of `over_20m` length whose midpoint lies inside a 204 m hollow.
    pub over_20m_in_hollow_pct: f64,
    /// Fraction of `under_over_5m` length whose midpoint lies inside a 204 m hollow.
    pub under_over_5m_in_hollow_pct: f64,
}

/// One detected topological hollow (closed depression) on the 204 m ground `z204_start`.
#[derive(Clone, Copy, Debug)]
pub struct HollowInfo {
    pub id: u32,
    #[allow(dead_code)]
    pub cells: usize,
    pub area_km2: f64,
    pub max_depth_m: f64,
    pub spill_z_m: f64,
    pub min_z_m: f64,
    pub cx_204: f64,
    pub cy_204: f64,
    pub touches_river_50: bool,
    pub touches_river_200: bool,
}

/// Priority-floods `z204_start` on `mesh204` to find every topological hollow (depth > 0.05 m),
/// returning `(filled, site_hollow_id, site_depth_m, hollows)` where `site_hollow_id[i] == u32::MAX` if not in a hollow.
fn detect_hollows_204(mesh: &CompactVoronoi, z: &[f64]) -> (Vec<f64>, Vec<u32>, Vec<f64>, Vec<HollowInfo>) {
    let n = mesh.len();
    let mut outlet = vec![false; n];
    for y in 0..mesh.h {
        for x in 0..mesh.w {
            let i = y * mesh.w + x;
            if x == 0 || y == 0 || x + 1 == mesh.w || y + 1 == mesh.h || z[i] <= 0.0 {
                outlet[i] = true;
            }
        }
    }
    let (filled, _order) = voronoi_priority_flood(mesh, z, &outlet, 1.0e-3);
    let mut depth = vec![0.0f64; n];
    for i in 0..n {
        depth[i] = (filled[i] - z[i]).max(0.0);
    }

    // Group connected depressed sites (`depth > 0.05 m`) via BFS over Voronoi adjacency
    let mut comp_id = vec![u32::MAX; n];
    let mut hollows = Vec::new();
    let mut queue = std::collections::VecDeque::new();
    for start in 0..n {
        if comp_id[start] != u32::MAX || depth[start] <= 0.05 {
            continue;
        }
        let cid = hollows.len() as u32;
        comp_id[start] = cid;
        queue.push_back(start);
        let mut cells = 0usize;
        let mut area_m2 = 0.0f64;
        let mut max_d = 0.0f64;
        let mut spill_z = f64::INFINITY;
        let mut min_z = f64::INFINITY;
        let mut sum_x = 0.0f64;
        let mut sum_y = 0.0f64;
        while let Some(u) = queue.pop_front() {
            cells += 1;
            let pa = mesh.poly_area_m2(u);
            area_m2 += pa;
            if depth[u] > max_d {
                max_d = depth[u];
            }
            if filled[u] < spill_z {
                spill_z = filled[u];
            }
            if z[u] < min_z {
                min_z = z[u];
            }
            let (px, py) = mesh.global_pos(u);
            sum_x += px;
            sum_y += py;
            mesh.for_each_neighbor(u, |v, _dist_m| {
                if comp_id[v] == u32::MAX && depth[v] > 0.05 {
                    comp_id[v] = cid;
                    queue.push_back(v);
                }
            });
        }
        hollows.push(HollowInfo {
            id: cid,
            cells,
            area_km2: area_m2 * 1.0e-6,
            max_depth_m: max_d,
            spill_z_m: spill_z,
            min_z_m: min_z,
            cx_204: sum_x / cells.max(1) as f64,
            cy_204: sum_y / cells.max(1) as f64,
            touches_river_50: false,
            touches_river_200: false,
        });
    }
    (filled, comp_id, depth, hollows)
}

#[inline]
fn sample_bilinear_f32(grid: &[f32], w: usize, h: usize, fx: f64, fy: f64) -> f64 {
    let x = fx.clamp(0.0, (w - 1) as f64);
    let y = fy.clamp(0.0, (h - 1) as f64);
    let x0 = x.floor() as usize;
    let y0 = y.floor() as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = x - x0 as f64;
    let ty = y - y0 as f64;
    let z00 = f64::from(grid[y0 * w + x0]);
    let z10 = f64::from(grid[y0 * w + x1]);
    let z01 = f64::from(grid[y1 * w + x0]);
    let z11 = f64::from(grid[y1 * w + x1]);
    let a = z00 + tx * (z10 - z00);
    let b = z01 + tx * (z11 - z01);
    a + ty * (b - a)
}

struct W8Seg {
    lx0: f64,
    ly0: f64,
    dlx: f64,
    dly: f64,
    len2: f64,
    z0: f64,
    z1: f64,
    bin_start: usize,
    n_bins: usize,
}

#[derive(Clone, Copy)]
struct W8Bin {
    len_m: f64,
    in_core: bool,
    in_hollow: bool,
    under_exc: f64,
    max_exc: f64,
}

/// Evaluates exact Spec v14 W8 (§4 line 155) on `ground_102` (covering local `[x0..x0+w) x [y0..y0+h)`):
/// - Rivers with `area_m2 >= min_area_m2` (200 km²), 3 km box rim excluded (`rim_m = 3000.0`).
/// - Every ground cell within `600 m` is assigned ONLY to its exact nearest point on the river network.
/// - Ground cells separated from that nearest river point by any intermediate ground `> max(z_riv, z_ground) + 5.0 m`
///   are excluded ("without ground 5 m higher between").
/// - Also reports `under_over_5m_pct`: river `> 5 m` directly beneath the river line.
#[allow(clippy::too_many_arguments)]
fn evaluate_w8_bins(
    edges: &[RiverEdge204],
    min_area_m2: f64,
    ground_102: &[f32],
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    cell_m: f64,
    mesh204: Option<&CompactVoronoi>,
    site_in_hollow: Option<&[bool]>,
) -> (W8Stats, Vec<W8Bin>) {
    let radius_m = 600.0;
    let rim_m = 3000.0;
    let barrier_m = 5.0;
    let rad_f = radius_m / cell_m;
    let rim_f = rim_m / cell_m;
    let rim_l = libm::ceil(rim_f) as usize;
    let rad_l = libm::ceil(rad_f) as usize;
    let bucket_sz = 8usize;
    let nb_x = w.div_ceil(bucket_sz);
    let nb_y = h.div_ceil(bucket_sz);

    let mut segs: Vec<W8Seg> = Vec::new();
    let mut bins: Vec<W8Bin> = Vec::new();
    let mut buckets: Vec<Vec<u32>> = vec![Vec::new(); nb_x * nb_y];

    for e in edges {
        if e.area_m2 < min_area_m2 {
            continue;
        }
        let lx0 = e.x0 * LOCAL_PER_204 as f64 - 0.5 - x0 as f64;
        let ly0 = e.y0 * LOCAL_PER_204 as f64 - 0.5 - y0 as f64;
        let lx1 = e.x1 * LOCAL_PER_204 as f64 - 0.5 - x0 as f64;
        let ly1 = e.y1 * LOCAL_PER_204 as f64 - 0.5 - y0 as f64;
        let min_x = lx0.min(lx1) - rad_f;
        let max_x = lx0.max(lx1) + rad_f;
        let min_y = ly0.min(ly1) - rad_f;
        let max_y = ly0.max(ly1) + rad_f;
        if max_x < 0.0 || max_y < 0.0 || min_x >= w as f64 || min_y >= h as f64 {
            continue;
        }
        let dlx = lx1 - lx0;
        let dly = ly1 - ly0;
        let len2 = dlx * dlx + dly * dly;
        let len_m = libm::sqrt(len2) * cell_m;
        if len_m < 1.0 {
            continue;
        }
        let n_bins = (libm::ceil(len_m / 100.0) as usize).max(1);
        let step_len_m = len_m / n_bins as f64;
        let bin_start = bins.len();
        let seg_idx = segs.len() as u32;
        segs.push(W8Seg { lx0, ly0, dlx, dly, len2, z0: e.z0, z1: e.z1, bin_start, n_bins });

        for k in 0..n_bins {
            let t = (k as f64 + 0.5) / n_bins as f64;
            let px = lx0 + t * dlx;
            let py = ly0 + t * dly;
            let in_core = px >= rim_f && px < w as f64 - rim_f && py >= rim_f && py < h as f64 - rim_f;
            let z_riv = e.z0 + t * (e.z1 - e.z0);
            let under_exc = if in_core {
                z_riv - sample_bilinear_f32(ground_102, w, h, px, py)
            } else {
                f64::NEG_INFINITY
            };
            let in_hollow = if let (Some(m204), Some(sih)) = (mesh204, site_in_hollow) {
                let qx204 = e.x0 + t * (e.x1 - e.x0);
                let qy204 = e.y0 + t * (e.y1 - e.y0);
                let mx204 = (libm::floor(qx204) as isize - m204.i0 as isize).clamp(0, m204.w as isize - 1) as usize;
                let my204 = (libm::floor(qy204) as isize - m204.j0 as isize).clamp(0, m204.h as isize - 1) as usize;
                sih[my204 * m204.w + mx204]
            } else {
                false
            };
            bins.push(W8Bin {
                len_m: step_len_m,
                in_core,
                in_hollow,
                under_exc,
                max_exc: under_exc,
            });
        }

        let bx0 = (libm::floor(min_x / bucket_sz as f64) as isize).clamp(0, nb_x as isize - 1) as usize;
        let bx1 = (libm::floor(max_x / bucket_sz as f64) as isize).clamp(0, nb_x as isize - 1) as usize;
        let by0 = (libm::floor(min_y / bucket_sz as f64) as isize).clamp(0, nb_y as isize - 1) as usize;
        let by1 = (libm::floor(max_y / bucket_sz as f64) as isize).clamp(0, nb_y as isize - 1) as usize;
        for by in by0..=by1 {
            for bx in bx0..=bx1 {
                buckets[by * nb_x + bx].push(seg_idx);
            }
        }
    }

    let rad2_cells = rad_f * rad_f;
    let gx_lo = rim_l.saturating_sub(rad_l);
    let gy_lo = rim_l.saturating_sub(rad_l);
    let gx_hi = (w.saturating_sub(rim_l) + rad_l).min(w);
    let gy_hi = (h.saturating_sub(rim_l) + rad_l).min(h);

    for gy in gy_lo..gy_hi {
        let by = gy / bucket_sz;
        let y_f = gy as f64;
        for gx in gx_lo..gx_hi {
            let bx = gx / bucket_sz;
            let cand = &buckets[by * nb_x + bx];
            if cand.is_empty() {
                continue;
            }
            let x_f = gx as f64;
            let mut best_d2 = f64::INFINITY;
            let mut best_seg = u32::MAX;
            let mut best_t = 0.0f64;
            let mut best_px = 0.0f64;
            let mut best_py = 0.0f64;
            for &si in cand {
                let s = &segs[si as usize];
                let t = (((x_f - s.lx0) * s.dlx + (y_f - s.ly0) * s.dly) / s.len2).clamp(0.0, 1.0);
                let px = s.lx0 + t * s.dlx;
                let py = s.ly0 + t * s.dly;
                let dx = x_f - px;
                let dy = y_f - py;
                let d2 = dx * dx + dy * dy;
                if d2 < best_d2 || (d2 == best_d2 && si < best_seg) {
                    best_d2 = d2;
                    best_seg = si;
                    best_t = t;
                    best_px = px;
                    best_py = py;
                }
            }
            if best_seg == u32::MAX || best_d2 > rad2_cells {
                continue;
            }
            let s = &segs[best_seg as usize];
            let k = ((best_t * s.n_bins as f64).floor() as usize).min(s.n_bins - 1);
            let b_idx = s.bin_start + k;
            if !bins[b_idx].in_core {
                continue;
            }
            let z_riv = s.z0 + best_t * (s.z1 - s.z0);
            let zg = f64::from(ground_102[gy * w + gx]);
            let exc = z_riv - zg;
            if exc <= bins[b_idx].max_exc {
                continue;
            }
            // Reject ground cell if any intermediate point on the segment from nearest river point to q
            // rises > 5 m higher than the river (or ground) between them.
            let barrier = z_riv.max(zg) + barrier_m;
            let dist_cells = libm::sqrt(best_d2);
            let steps = (libm::ceil(dist_cells * 2.0) as usize).max(1);
            let mut blocked = false;
            for st in 1..steps {
                let u = st as f64 / steps as f64;
                let mx = best_px + u * (x_f - best_px);
                let my = best_py + u * (y_f - best_py);
                if sample_bilinear_f32(ground_102, w, h, mx, my) > barrier {
                    blocked = true;
                    break;
                }
            }
            if !blocked {
                bins[b_idx].max_exc = exc;
            }
        }
    }

    let mut total_len_m = 0.0f64;
    let mut over_20_m = 0.0f64;
    let mut over_5_m = 0.0f64;
    let mut under_over_5_m = 0.0f64;
    let mut over_20_hol_m = 0.0f64;
    let mut under_over_5_hol_m = 0.0f64;
    let mut w8_vals: Vec<f64> = Vec::new();
    let mut under_vals: Vec<f64> = Vec::new();

    for b in &bins {
        if !b.in_core {
            continue;
        }
        total_len_m += b.len_m;
        w8_vals.push(b.max_exc);
        under_vals.push(b.under_exc);
        if b.max_exc > 20.0 {
            over_20_m += b.len_m;
            if b.in_hollow {
                over_20_hol_m += b.len_m;
            }
        }
        if b.max_exc > 5.0 {
            over_5_m += b.len_m;
        }
        if b.under_exc > 5.0 {
            under_over_5_m += b.len_m;
            if b.in_hollow {
                under_over_5_hol_m += b.len_m;
            }
        }
    }

    w8_vals.sort_by(f64::total_cmp);
    under_vals.sort_by(f64::total_cmp);
    let denom = total_len_m.max(1.0);
    let p99 = |v: &[f64]| if v.is_empty() { 0.0 } else { v[(v.len() - 1) * 99 / 100] };
    let vmax = |v: &[f64]| v.last().copied().unwrap_or(0.0);
    let stats = W8Stats {
        total_len_km: total_len_m * 1.0e-3,
        over_20m_pct: 100.0 * over_20_m / denom,
        over_5m_pct: 100.0 * over_5_m / denom,
        w8_p99_m: p99(&w8_vals),
        w8_max_m: vmax(&w8_vals),
        under_over_5m_pct: 100.0 * under_over_5_m / denom,
        under_p99_m: p99(&under_vals),
        under_max_m: vmax(&under_vals),
        over_20m_in_hollow_pct: if over_20_m > 0.0 { 100.0 * over_20_hol_m / over_20_m } else { 0.0 },
        under_over_5m_in_hollow_pct: if under_over_5_m > 0.0 { 100.0 * under_over_5_hol_m / under_over_5_m } else { 0.0 },
    };
    (stats, bins)
}

#[allow(clippy::too_many_arguments)]
fn measure_w8_on_102(
    edges: &[RiverEdge204],
    min_area_m2: f64,
    ground_102: &[f32],
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    cell_m: f64,
    mesh204: &CompactVoronoi,
    site_in_hollow: &[bool],
) -> W8Stats {
    evaluate_w8_bins(edges, min_area_m2, ground_102, x0, y0, w, h, cell_m, Some(mesh204), Some(site_in_hollow)).0
}

/// Complete 814 m coarse mesh solve that can be shared across multiple overlapping 204 m boxes (spec v3 2.11).
#[derive(Clone, Debug)]
pub struct Coarse814Result {
    pub mesh: CompactVoronoi,
    #[allow(dead_code)]
    pub base_z: Vec<f32>,
    /// Post-water-plan (exits + crossings, pre-erosion) elevation delta vs `base_z` (pictures only).
    pub plan_delta_z: Vec<f32>,
    pub plan_elapsed_s: f64,
    #[allow(dead_code)]
    pub solved_z: Vec<f32>,
    pub delta_z: Vec<f32>,
    pub rivers_50km2: Vec<RiverEdge204>,
    pub pre_lakes: Option<crate::lakes::PreErosionLakes814>,
    #[allow(dead_code)]
    pub pre_lakes_kept: usize,
    #[allow(dead_code)]
    pub pre_lakes_sed_removed: usize,
    pub recv_814: Vec<i32>,
    pub geo_area_814: Vec<f64>,
    pub q_m3s_814: Vec<f64>,
    pub shift_field: Option<crate::smooth_courses::CourseShiftField>,
    pub pos_smooth_814: Vec<(f64, f64)>,
    pub bends: Option<crate::bends::Bends814Result>,
    pub elapsed_s: f64,
}

/// Solves the 814 m Voronoi level over `[ri0..ri0+rw) x [rj0..rj0+rh)` and extracts fixed `>= 50 km^2` river edges.
pub fn solve_coarse_814(
    inputs: &BakeInputs,
    seed: u64,
    face: u8,
    ri0: usize,
    rj0: usize,
    rw: usize,
    rh: usize,
    params: &Params,
    cache_dir: &Path,
) -> Result<Coarse814Result, String> {
    let t0 = Instant::now();
    let layout = RegionLayout::PRODUCTION;
    let threads = params.threads.max(1);
    let dx_814 = planet_cache::window_reads::CELL_M * LOCAL_PER_REGIONAL as f64;

    let mesh = CompactVoronoi::build(seed, face, LEVEL_TAG_814, layout.regional, dx_814, ri0, rj0, rw, rh, threads);
    let n = mesh.len();
    let base_z = load_or_eval_mesh_base(inputs, &mesh, 4, threads, cache_dir)?;

    // Drivers (same K, uplift, runoff as production K5, evaluated at each Voronoi site in parallel)
    let orography = inputs.orography();
    let mut k_scale = vec![1.0f64; n];
    let mut uplift = vec![0.0f64; n];
    let mut runoff_w = vec![1.0f64; n];
    let rows_t = rh.div_ceil(threads).max(1);
    let base_ref = &base_z;
    let mesh_ref = &mesh;
    std::thread::scope(|s| {
        for (ci, ((kc, uc), rc)) in k_scale
            .chunks_mut(rows_t * rw)
            .zip(uplift.chunks_mut(rows_t * rw))
            .zip(runoff_w.chunks_mut(rows_t * rw))
            .enumerate()
        {
            s.spawn(move || {
                let start = ci * rows_t * rw;
                for local in 0..kc.len() {
                    let idx = start + local;
                    let d = mesh_ref.site_dir(idx);
                    let zb = f64::from(base_ref[idx]);
                    kc[local] = k5_erodibility(inputs.carve_factor(d) * inputs.climate_k(d, zb).k, K5_K_EXPONENT);
                    uc[local] = inputs.uplift_at(d);
                    let ro = runoff_mm(orography.precipitation_mm(d), orography.temperature_c(d));
                    rc[local] = discharge_weight(ro);
                }
            });
        }
    });

    let mut z: Vec<f64> = base_z.iter().map(|&v| f64::from(v)).collect();
    let mut outlet = vec![false; n];
    for y in 0..rh {
        for x in 0..rw {
            let i = y * rw + x;
            if x == 0 || y == 0 || x + 1 == rw || y + 1 == rh || z[i] <= 0.0 {
                outlet[i] = true;
            }
        }
    }

    // Spec v16 Rule 10: lower window border ONLY where a major river leaves (`>= fixed_river_min_m2`, 300 km^2),
    // using land-only sampling from the global coarse route (never mixing sea level into land borders).
    let t_plan = Instant::now();
    if params.switches.real_exits {
        let exits = crate::water_plan::load_or_build_coarse_exits(inputs, seed, layout.regional, threads, cache_dir)?;
        let rep = crate::water_plan::apply_river_border_exits(&mesh, &mut z, &outlet, &exits, face, rw, rh, params.fixed_river_min_m2);
        if rep.river_exits > 0 {
            println!(
                "  [Rule 10 exits] river_exits={}/{} (lowered={}) min {:.1}m -> {:.1}m (max drop {:.1}m)",
                rep.river_exits, rep.total_border, rep.lowered_exits, rep.raw_min_m, rep.exit_min_m, rep.max_drop_m
            );
        } else {
            println!("  [Rule 10 exits] river_exits=0/{}", rep.total_border);
        }
    }

    // Step 5 (Spec v18 Rules 13–17): plan pre-erosion lakes on 814 m before basin crossings & erosion
    let mut runoff_m_s_814 = Vec::new();
    let pre_lakes = if params.switches.lakes {
        runoff_m_s_814 = vec![0.0f64; n];
        let mut evap_m_s_814 = vec![0.0f64; n];
        let evap_scale = params.lake_evap_scale;
        std::thread::scope(|s| {
            for (ci, (rc, ec)) in runoff_m_s_814
                .chunks_mut(rows_t * rw)
                .zip(evap_m_s_814.chunks_mut(rows_t * rw))
                .enumerate()
            {
                s.spawn(move || {
                    let start = ci * rows_t * rw;
                    for local in 0..rc.len() {
                        let d = mesh_ref.site_dir(start + local);
                        let (r, e) = crate::lakes::site_climate_rates(inputs, d, evap_scale);
                        rc[local] = r;
                        ec[local] = e;
                    }
                });
            }
        });
        let pl = crate::lakes::plan_pre_erosion_lakes_814(&mesh, &z, &outlet, &runoff_m_s_814, &evap_m_s_814, params);
        let n_open = pl.lakes.iter().filter(|l| l.state == crate::lakes::LakeState::Open).count();
        let n_closed = pl.lakes.iter().filter(|l| l.state == crate::lakes::LakeState::Closed).count();
        let n_dry = pl.lakes.iter().filter(|l| l.state == crate::lakes::LakeState::Dry).count();
        println!(
            "  [Rule 13-17 pre-lakes 814m] limits={} candidates={} kept={} (open={} closed={} dry={}) rm(shore={} riv={} sed={} chain={})",
            params.use_pre_lake_limits,
            pl.total_candidates,
            pl.lakes.len(),
            n_open,
            n_closed,
            n_dry,
            pl.removed_by_shore_cut,
            pl.removed_by_river_lvl,
            pl.removed_by_sediment,
            pl.removed_by_chain,
        );
        Some(pl)
    } else {
        None
    };

    // Spec v16 Rule 11: 1-pass overflow-route deep-axis basin crossings on the 814 m Voronoi mesh (max cut 150 m).
    if params.switches.basin_crossings {
        let skip = pre_lakes.as_ref().map(|p| p.is_any_lake_cell.as_slice());
        let rep = crate::water_plan::cross_basins_voronoi(&mesh, &mut z, &outlet, skip, params.basin_cross_max_m, 0.0);
        println!(
            "  [Rule 11 crossings] basins={} basin_cells={} cells_cut={} max_cut={:.1}m ({:.2}s)",
            rep.basins, rep.basin_cells, rep.cells_cut, rep.max_cut_m, rep.elapsed_s
        );
    }

    // Snapshot water-plan ground delta (after exits + crossings, before 814 m erosion) for _stages.png display only.
    let plan_delta_z: Vec<f32> = z.iter().zip(&base_z).map(|(&p, &b)| (p as f32) - b).collect();
    let plan_elapsed_s = t_plan.elapsed().as_secs_f64();

    let fixed_none = vec![None; n];
    let floor_zero = vec![0.0; n];
    let (_mfd_q, recv, geo_area) = solve_voronoi_level(
        &mesh,
        &mut z,
        &k_scale,
        &uplift,
        &runoff_w,
        &outlet,
        &fixed_none,
        &fixed_none,
        &floor_zero,
        &params.mesh_814,
        0.0,
        pre_lakes.as_ref(),
    );

    // Extract monotone strictly-non-rising river edges down to min(fixed_river_min_m2, metric_river_min_m2)
    // so W8 always measures >=200 km^2 while 204 m only fixes >=fixed_river_min_m2 (300 km^2, Rule 25).
    let extract_min = params.fixed_river_min_m2.min(params.metric_river_min_m2);
    let mut bed = z.clone();
    // Enforce strict downstream monotonicity along river edges (topological descending pass)
    let (filled_post, order_post) = voronoi_priority_flood(&mesh, &z, &outlet, 1.0e-3);
    let _ = filled_post;
    for &u32_id in order_post.iter().rev() {
        let u = u32_id as usize;
        if outlet[u] || geo_area[u] < extract_min {
            continue;
        }
        let r = recv[u];
        if r >= 0 {
            let rv = r as usize;
            if bed[rv] > bed[u] {
                bed[rv] = bed[u];
            }
        }
    }

    // Physical discharge q_m3s_814 along 814 m steepest-descent tree (used by bends, smooth hand-over, and 204 m inflows)
    let q_m3s_814 = if params.switches.lakes || params.switches.smooth_courses || params.switches.meanders {
        let mut q = vec![0.0f64; n];
        for i in 0..n {
            if !outlet[i] {
                q[i] = mesh.poly_area_m2(i) * runoff_m_s_814[i];
            }
        }
        for &u32_id in order_post.iter().rev() {
            let u = u32_id as usize;
            let r = recv[u];
            if r >= 0 {
                q[r as usize] += q[u];
            }
        }
        q
    } else {
        Vec::new()
    };

    // Spec v19 Rule 29: smooth >=300 km^2 river courses (6 passes of 1/4, 1/2, 1/4) and build shift field.
    let smooth_res = if params.switches.smooth_courses || params.switches.meanders {
        let t_sm = Instant::now();
        let sc = crate::smooth_courses::build_smooth_courses_814(
            &mesh,
            &recv,
            &geo_area,
            &outlet,
            pre_lakes.as_ref(),
            params.fixed_river_min_m2,
            params.smooth_course_passes,
            params.smooth_course_sigma_cells,
            params.smooth_course_c0,
        );
        crate::cost_audit::add_ns(&crate::cost_audit::C1.stage_814_smooth_ns, t_sm);
        println!(
            "  [Rule 29 smooth courses] nodes={} pinned={} mean_shift={:.3}c max_shift={:.3}c ({:.0}m)",
            sc.smoothed_nodes,
            sc.pinned_endpoints,
            sc.mean_shift_cells,
            sc.max_shift_cells,
            sc.max_shift_cells * dx_814,
        );
        Some(sc)
    } else {
        None
    };

    // Spec v19 Step 7 (Rule 29 & Watch #1): build handed-over smooth curves, and when `--bends` is ON,
    // evolve large rivers (>= 12 m) via Howard–Knutson lateral migration + neck cut-offs + widened floor.
    let cell_m_102 = planet_cache::window_reads::CELL_M;
    let bends_res = if let Some(sc) = smooth_res.as_ref() {
        let t_bn = Instant::now();
        let br = crate::bends::build_bends_814(
            &mesh,
            inputs,
            &z,
            &bed,
            &recv,
            &geo_area,
            &q_m3s_814,
            &outlet,
            pre_lakes.as_ref(),
            &sc.pos_new,
            cell_m_102,
            params,
            params.switches.meanders,
        );
        crate::cost_audit::add_ns(&crate::cost_audit::C1.stage_814_bends_ns, t_bn);
        if params.switches.meanders {
            println!(
                "  [Rule 29 bends] reaches={} bent={} cutoffs={} belt_segs={} max_belt_hw={:.0}m mean_sinuosity={:.3} rock_str={:.2} ({:.2}s)",
                br.report.reaches_total,
                br.report.reaches_bent,
                br.report.cutoffs_total,
                br.report.belt_segments,
                br.report.max_belt_hw_m,
                br.report.mean_sinuosity_bent,
                params.bend_rock_strength,
                br.report.elapsed_s,
            );
        }
        Some(br)
    } else {
        None
    };

    let mut rivers = Vec::new();
    // Emit 200..300 km^2 (non-fixed) edges for W8 pre-check, plus >= 300 km^2 fixed edges from `bends_res` when active
    for u in 0..n {
        if outlet[u] || geo_area[u] < extract_min {
            continue;
        }
        if bends_res.is_some() && geo_area[u] >= params.fixed_river_min_m2 {
            continue;
        }
        let r = recv[u];
        if r < 0 {
            continue;
        }
        let rv = r as usize;
        if pre_lakes
            .as_ref()
            .is_some_and(|pl| pl.is_any_lake_cell[u] || pl.is_any_lake_cell[rv])
        {
            continue;
        }
        let (ux, uy) = smooth_res.as_ref().map_or_else(|| mesh.global_pos(u), |sc| sc.pos_new[u]);
        let (vx, vy) = smooth_res.as_ref().map_or_else(|| mesh.global_pos(rv), |sc| sc.pos_new[rv]);
        rivers.push(RiverEdge204 {
            x0: ux * FINE204_PER_814 as f64,
            y0: uy * FINE204_PER_814 as f64,
            z0: bed[u],
            x1: vx * FINE204_PER_814 as f64,
            y1: vy * FINE204_PER_814 as f64,
            z1: bed[rv],
            area_m2: geo_area[u],
        });
    }
    if let Some(br) = bends_res.as_ref() {
        for hr in &br.reaches {
            for k in 0..hr.pts.len().saturating_sub(1) {
                let a = hr.pts[k];
                let b = hr.pts[k + 1];
                rivers.push(RiverEdge204 {
                    x0: (a.x102 + 0.5) * 0.5,
                    y0: (a.y102 + 0.5) * 0.5,
                    z0: a.bed_m,
                    x1: (b.x102 + 0.5) * 0.5,
                    y1: (b.y102 + 0.5) * 0.5,
                    z1: b.bed_m,
                    area_m2: a.area_m2.max(params.fixed_river_min_m2),
                });
            }
        }
    }

    let solved_z: Vec<f32> = z.iter().map(|&v| v as f32).collect();
    let delta_z: Vec<f32> = solved_z.iter().zip(&base_z).map(|(&s, &b)| s - b).collect();
    let pre_lakes_kept = pre_lakes.as_ref().map_or(0, |p| p.lakes.len());
    let pre_lakes_sed_removed = pre_lakes.as_ref().map_or(0, |p| p.removed_by_sediment);
    let (shift_field, pos_smooth_814) = match smooth_res {
        Some(sc) => (Some(sc.shift_field), sc.pos_new),
        None => (None, (0..n).map(|u| mesh.global_pos(u)).collect()),
    };
    crate::cost_audit::add_ns(&crate::cost_audit::C1.stage_814_total_ns, t0);
    crate::cost_audit::C1
        .stage_814_plan_ns
        .fetch_add((plan_elapsed_s * 1e9) as u64, std::sync::atomic::Ordering::Relaxed);

    Ok(Coarse814Result {
        mesh,
        base_z,
        plan_delta_z,
        plan_elapsed_s,
        solved_z,
        delta_z,
        rivers_50km2: rivers,
        pre_lakes,
        pre_lakes_kept,
        pre_lakes_sed_removed,
        recv_814: recv,
        geo_area_814: geo_area,
        q_m3s_814,
        shift_field,
        pos_smooth_814,
        bends: bends_res,
        elapsed_s: t0.elapsed().as_secs_f64(),
    })
}

/// Rule 45 (spec v23): lowest height of land whose base lies above the sea.
const LAND_MIN_M: f64 = 0.001;

/// Rule 45: land stays land. Ground above 0 m in the base never falls below `LAND_MIN_M`; ground at or below 0 m in the base
/// (sea or dry basin) is returned unchanged.
#[inline]
fn keep_land(base: f64, z: f64) -> f64 {
    if base > 0.0 && z < LAND_MIN_M {
        LAND_MIN_M
    } else {
        z
    }
}

/// Rule 45 on a 102 m surface made from `base_102` plus the 204 m change. Returns the number of changed points.
fn keep_land_102(base_102: &[f32], surf: &mut [f32]) -> usize {
    let mut changed = 0usize;
    for (z, &b) in surf.iter_mut().zip(base_102) {
        let kept = keep_land(f64::from(b), f64::from(*z)) as f32;
        if f64::from(*z) < LAND_MIN_M && kept != *z {
            *z = kept;
            changed += 1;
        }
    }
    changed
}

/// Per-tile 204 m ground erosion result (Spec v18 Rule 45: tiles compute ground independently with 15 km overlap).
pub struct Tile204Ground {
    pub region: RegionDef,
    pub x0: usize,
    pub y0: usize,
    pub w: usize,
    pub h: usize,
    pub cell_m: f64,
    pub rx0_204: f64,
    pub ry0_204: f64,
    pub rx1_204: f64,
    pub ry1_204: f64,
    pub base_102: Vec<f32>,
    pub stored_base_l: Vec<f32>,
    pub surf_102: Vec<f32>,
    pub mesh204: CompactVoronoi,
    pub base204: Vec<f32>,
    pub z204: Vec<f64>,
    pub stages: Vec<StageSurface>,
    pub t_chain: Instant,
}

/// Evaluates Stages 1–5 (per-tile 204 m ground pass with `margin_204_cells` overlap) on top of `coarse`.
pub fn solve_tile_204_ground(
    def: &WorldDefinition,
    inputs: &BakeInputs,
    region: RegionDef,
    coarse: &Coarse814Result,
    params: &Params,
    cache_dir: &Path,
) -> Result<Tile204Ground, String> {
    let layout = RegionLayout::PRODUCTION;
    let threads = params.threads.max(1);
    let entry = RegionEntry {
        name: region.name.to_string(),
        face: region.face,
        tiles_per_edge: layout.tiles_per_edge(),
        i0: 0,
        j0: 0,
        i1: 0,
        j1: 0,
    };
    let mut spec = entry.region_spec(&layout, region.seed, SEED_WORLD_RADIUS_M, threads, region_inputs_id(def, region.seed), false);
    spec.region = (region.i0, region.i1, region.j0, region.j1);
    spec.margin = params.margin;
    spec.check()?;

    let t = layout.tile;
    let tiles = spec.tiles();
    let ti0 = tiles.iter().map(|id| id.ti).min().ok_or("no tiles")?;
    let ti1 = tiles.iter().map(|id| id.ti).max().ok_or("no tiles")?;
    let tj0 = tiles.iter().map(|id| id.tj).min().ok_or("no tiles")?;
    let tj1 = tiles.iter().map(|id| id.tj).max().ok_or("no tiles")?;
    let (x0, y0) = (ti0 as usize * t, tj0 as usize * t);
    let (w, h) = ((ti1 - ti0 + 1) as usize * t, (tj1 - tj0 + 1) as usize * t);
    let nloc = spec.local();
    let face = Face(region.face);
    let cell_m = planet_cache::window_reads::CELL_M;

    let mut stages = Vec::new();

    // Stage 1: finely evaluated 102 m reference base
    let t1 = Instant::now();
    let (ref_base, _) = load_or_eval_ref_base(inputs, region.seed, face, nloc, x0, y0, w, h, threads, cache_dir)?;
    stages.push(StageSurface {
        id: "01_ref_base".into(),
        title: "1 REF BASE (102m)".into(),
        z: ref_base.clone(),
        elapsed_s: t1.elapsed().as_secs_f64(),
    });

    let t_chain = Instant::now();

    // Stage 2: Clean 2x2 area-averaged 102 m base (Rule 7) + stored 611 m base for B3 subtraction only
    let t2 = Instant::now();
    let (base_102, _) = load_or_eval_avg102_2x2(inputs, region.seed, face, nloc, x0, y0, w, h, threads, cache_dir)?;
    let t_b611 = Instant::now();
    let lattice = base_lattice(def, &spec, threads);
    let stored_base_fn = |d: Vec3| -> f64 {
        read_elevation_c1(&lattice, &TangentWarp, d)
            .map(f64::from)
            .unwrap_or_else(|e| panic!("stored base_lattice: {e}"))
    };
    let mut stored_base_l = vec![0.0f32; w * h];
    par_fill_f32(&mut stored_base_l, w, threads, &|p| stored_base_fn(local_dir(face, nloc, x0 + p % w, y0 + p / w)));
    crate::cost_audit::add_ns(&crate::cost_audit::C1.base_stored611_ns, t_b611);
    stages.push(StageSurface {
        id: "02_base".into(),
        title: "2 BASE (102m 2x2)".into(),
        z: base_102.clone(),
        elapsed_s: t2.elapsed().as_secs_f64(),
    });

    // Stage 3: Water plan (ground after exits and crossings, before 814 m erosion; pictures only)
    if params.switches.real_exits || params.switches.basin_crossings {
        let t3 = Instant::now();
        let mut plan_102 = vec![0.0f32; w * h];
        par_fill_f32(&mut plan_102, w, threads, &|p| {
            let lx = x0 + p % w;
            let ly = y0 + p / w;
            let qx = (lx as f64 + 0.5) / LOCAL_PER_REGIONAL as f64;
            let qy = (ly as f64 + 0.5) / LOCAL_PER_REGIONAL as f64;
            let dz = coarse.mesh.eval_mls(&coarse.plan_delta_z, qx, qy, params.mls_r_204_to_102);
            f64::from(base_102[p]) + dz
        });
        stages.push(StageSurface {
            id: "03_water_plan".into(),
            title: "3 WATER PLAN (814m)".into(),
            z: plan_102,
            elapsed_s: coarse.plan_elapsed_s + t3.elapsed().as_secs_f64(),
        });
    }

    // Stage 4: 814 m Voronoi mesh result read at 102 m via Wendland C2 MLS (R = 2.4 for display)
    let t4 = Instant::now();
    let mut s0_102 = vec![0.0f32; w * h];
    par_fill_f32(&mut s0_102, w, threads, &|p| {
        let lx = x0 + p % w;
        let ly = y0 + p / w;
        let qx = (lx as f64 + 0.5) / LOCAL_PER_REGIONAL as f64;
        let qy = (ly as f64 + 0.5) / LOCAL_PER_REGIONAL as f64;
        let dz = coarse.mesh.eval_mls(&coarse.delta_z, qx, qy, params.mls_r_204_to_102);
        f64::from(base_102[p]) + dz
    });
    stages.push(StageSurface {
        id: "04_mesh_814".into(),
        title: "4 MESH 814M (MLS)".into(),
        z: s0_102,
        elapsed_s: coarse.elapsed_s + t4.elapsed().as_secs_f64(),
    });

    // Stage 5: 204 m Voronoi mesh erosion (Approach C: 4x3, k_dt=0.05, broad 814m transfer R=4.0, fixed >=50 km^2 beds!)
    let t5 = Instant::now();
    let face_204 = layout.regional * FINE204_PER_814;
    let dx_204 = cell_m * LOCAL_PER_204 as f64;
    let m204 = params.margin_204_cells;
    let i0_204 = (x0 / LOCAL_PER_204).saturating_sub(m204);
    let j0_204 = (y0 / LOCAL_PER_204).saturating_sub(m204);
    let w_204 = w / LOCAL_PER_204 + 2 * m204;
    let h_204 = h / LOCAL_PER_204 + 2 * m204;

    let mesh204 = CompactVoronoi::build(region.seed, region.face, LEVEL_TAG_204, face_204, dx_204, i0_204, j0_204, w_204, h_204, threads);
    let n204 = mesh204.len();
    let base204 = load_or_eval_mesh_base(inputs, &mesh204, 2, threads, cache_dir)?;

    // Start 204 m surface = clean 204 m base + broad 814 m delta (E5: read radius R = 4.0 cells)
    let mut z204 = vec![0.0f64; n204];
    let mut k204 = vec![1.0f64; n204];
    let mut ro204 = vec![1.0f64; n204];
    let orography = inputs.orography();
    let rows_t = h_204.div_ceil(threads).max(1);
    let mesh204_ref = &mesh204;
    let base204_ref = &base204;
    let r814 = params.mls_r_814_to_204;
    let shift_field_ref = coarse.shift_field.as_ref();
    std::thread::scope(|s| {
        for (ci, ((zc, kc), rc)) in z204
            .chunks_mut(rows_t * w_204)
            .zip(k204.chunks_mut(rows_t * w_204))
            .zip(ro204.chunks_mut(rows_t * w_204))
            .enumerate()
        {
            s.spawn(move || {
                let start = ci * rows_t * w_204;
                for local in 0..zc.len() {
                    let idx = start + local;
                    let (px, py) = mesh204_ref.global_pos(idx);
                    let qx814 = px / FINE204_PER_814 as f64;
                    let qy814 = py / FINE204_PER_814 as f64;
                    let (sx, sy) = shift_field_ref.map_or((0.0, 0.0), |sf| sf.eval_shift(qx814, qy814));
                    let dz_broad = coarse.mesh.eval_mls(&coarse.delta_z, qx814 - sx, qy814 - sy, r814);
                    let zb = f64::from(base204_ref[idx]);
                    zc[local] = zb + dz_broad;
                    let d = mesh204_ref.site_dir(idx);
                    kc[local] = k5_erodibility(inputs.carve_factor(d) * inputs.climate_k(d, zb).k, K5_K_EXPONENT);
                    let ro = runoff_mm(orography.precipitation_mm(d), orography.temperature_c(d));
                    rc[local] = discharge_weight(ro);
                }
            });
        }
    });

    // Rule 45: where the fine base has a dip, base plus coarse change can fall below 0 m far inland and would count as sea from here on
    let mut land_kept_204 = 0usize;
    for (z, &b) in z204.iter_mut().zip(&base204) {
        let kept = keep_land(f64::from(b), *z);
        if kept != *z {
            *z = kept;
            land_kept_204 += 1;
        }
    }

    // L13: compare each 814 m river against the true 204 m ground (`z204_start = base204 + dz_broad`)
    // BEFORE any ground is raised beside rivers!
    let z204_start = z204.clone();
    let z204_start_f32: Vec<f32> = z204_start.iter().map(|&v| v as f32).collect();
    let r204 = params.mls_r_204_to_102;
    let delta204_start: Vec<f32> = z204_start.iter().zip(&base204).map(|(&z, &b)| (z - f64::from(b)) as f32).collect();
    let mut surf_102_start = vec![0.0f32; w * h];
    par_fill_f32(&mut surf_102_start, w, threads, &|p| {
        let lx = x0 + p % w;
        let ly = y0 + p / w;
        let qx = (lx as f64 + 0.5) / LOCAL_PER_204 as f64;
        let qy = (ly as f64 + 0.5) / LOCAL_PER_204 as f64;
        f64::from(base_102[p]) + mesh204.eval_mls(&delta204_start, qx, qy, r204)
    });
    let land_kept_102_start = keep_land_102(&base_102, &mut surf_102_start);

    // Build `z204_with_cuts` by lowering (NEVER lifting!) sites along 814 m fixed river cores (>= fixed_river_min_m2)
    // down to `zb`, so narrow 814 m valley rims blurred by R=4.0 MLS re-open, while genuine hollows where z204_start < zb stay intact.
    let core_c = 0.90; // ~184 m half-width: watertight chain on full-jitter 204 m Voronoi mesh
    let mut z204_with_cuts = z204_start.clone();
    {
        let pad_core = libm::ceil(core_c + 1.5) as isize;
        for e in &coarse.rivers_50km2 {
            if e.area_m2 < params.fixed_river_min_m2 {
                continue;
            }
            let min_x = libm::floor(e.x0.min(e.x1)) as isize - pad_core - i0_204 as isize;
            let max_x = libm::ceil(e.x0.max(e.x1)) as isize + pad_core - i0_204 as isize;
            let min_y = libm::floor(e.y0.min(e.y1)) as isize - pad_core - j0_204 as isize;
            let max_y = libm::ceil(e.y0.max(e.y1)) as isize + pad_core - j0_204 as isize;
            if max_x < 0 || max_y < 0 || min_x >= w_204 as isize || min_y >= h_204 as isize {
                continue;
            }
            let x_lo = min_x.max(0) as usize;
            let x_hi = max_x.min(w_204 as isize - 1) as usize;
            let y_lo = min_y.max(0) as usize;
            let y_hi = max_y.min(h_204 as isize - 1) as usize;
            let ex = e.x1 - e.x0;
            let ey = e.y1 - e.y0;
            let len2 = ex * ex + ey * ey;
            if len2 < 1.0e-12 {
                continue;
            }
            for y in y_lo..=y_hi {
                let gy = (j0_204 + y) as i64;
                for x in x_lo..=x_hi {
                    let gx = (i0_204 + x) as i64;
                    let (fx, fy) = site_frac(region.seed, region.face, LEVEL_TAG_204, gx, gy);
                    let px = gx as f64 + fx;
                    let py = gy as f64 + fy;
                    let t_seg = (((px - e.x0) * ex + (py - e.y0) * ey) / len2).clamp(0.0, 1.0);
                    let cx = e.x0 + t_seg * ex;
                    let cy = e.y0 + t_seg * ey;
                    if libm::hypot(px - cx, py - cy) <= core_c {
                        let idx = y * w_204 + x;
                        let zb_seg = e.z0 + t_seg * (e.z1 - e.z0);
                        if zb_seg < z204_with_cuts[idx] {
                            z204_with_cuts[idx] = zb_seg;
                        }
                    }
                }
            }
            // Spec v18 Rule 25: walk fixed line in 0.05-cell steps and include every Voronoi cell it passes through.
            let n_walk = (libm::ceil(libm::sqrt(len2) / 0.05) as usize).max(1);
            for k in 0..=n_walk {
                let t = k as f64 / n_walk as f64;
                let qx = e.x0 + t * ex;
                let qy = e.y0 + t * ey;
                if let Some((idx, _d)) = mesh204.nearest_site_5x5(qx, qy) {
                    let zb_seg = e.z0 + t * (e.z1 - e.z0);
                    if zb_seg < z204_with_cuts[idx] {
                        z204_with_cuts[idx] = zb_seg;
                    }
                }
            }
        }
    }

    let (_filled_cut, hollow_id_cut, depth_cut, mut hollows_cut) = detect_hollows_204(&mesh204, &z204_with_cuts);
    // A site is inside a true 204 m hollow if priority flood on `z204_with_cuts` still fills it (> 0.5 m)
    let site_in_hollow: Vec<bool> = depth_cut.iter().map(|&d| d > 0.5).collect();
    for e in &coarse.rivers_50km2 {
        let steps = (libm::ceil(libm::hypot(e.x1 - e.x0, e.y1 - e.y0) * 2.0) as usize).max(1);
        for k in 0..=steps {
            let t = k as f64 / steps as f64;
            let qx = e.x0 + t * (e.x1 - e.x0);
            let qy = e.y0 + t * (e.y1 - e.y0);
            let ix = libm::floor(qx) as isize - i0_204 as isize;
            let iy = libm::floor(qy) as isize - j0_204 as isize;
            if ix >= 0 && iy >= 0 && ix < w_204 as isize && iy < h_204 as isize {
                let hid = hollow_id_cut[iy as usize * w_204 + ix as usize];
                if hid != u32::MAX {
                    hollows_cut[hid as usize].touches_river_50 = true;
                    if e.area_m2 >= params.metric_river_min_m2 {
                        hollows_cut[hid as usize].touches_river_200 = true;
                    }
                }
            }
        }
    }
    // Report large hollows inside the region box (area >= 0.5 km^2 and max_depth >= 5.0 m, Spec v4 L10/L15)
    let rx0_204 = (x0 / LOCAL_PER_204) as f64;
    let ry0_204 = (y0 / LOCAL_PER_204) as f64;
    let rx1_204 = ((x0 + w) / LOCAL_PER_204) as f64;
    let ry1_204 = ((y0 + h) / LOCAL_PER_204) as f64;
    let mut large_hollows: Vec<HollowInfo> = hollows_cut
        .iter()
        .copied()
        .filter(|hl| {
            hl.area_km2 >= 0.5
                && hl.max_depth_m >= 5.0
                && hl.cx_204 >= rx0_204
                && hl.cx_204 < rx1_204
                && hl.cy_204 >= ry0_204
                && hl.cy_204 < ry1_204
        })
        .collect();
    large_hollows.sort_by(|a, b| b.area_km2.total_cmp(&a.area_km2));

    let mut inline_204_chk_ns = 0u64;
    let t_w8p = Instant::now();
    let w8_pre_200 = measure_w8_on_102(
        &coarse.rivers_50km2,
        params.metric_river_min_m2,
        &surf_102_start,
        x0,
        y0,
        w,
        h,
        cell_m,
        &mesh204,
        &site_in_hollow,
    );
    inline_204_chk_ns += t_w8p.elapsed().as_nanos() as u64;
    let large_area_sum: f64 = large_hollows.iter().map(|h| h.area_km2).sum();
    let large_max_d: f64 = large_hollows.iter().map(|h| h.max_depth_m).fold(0.0, f64::max);
    let large_riv50 = large_hollows.iter().filter(|h| h.touches_river_50).count();
    let large_riv200 = large_hollows.iter().filter(|h| h.touches_river_200).count();
    println!(
        "  [W8 PRE-RAISE {}] >=200km2 ({:.0}km): >20m={:.2}% (in_hol={:.0}% of >20m, p99={:.1}m, max={:.1}m) | under>5m={:.2}% (in_hol={:.0}%, max={:.1}m)",
        region.name,
        w8_pre_200.total_len_km,
        w8_pre_200.over_20m_pct,
        w8_pre_200.over_20m_in_hollow_pct,
        w8_pre_200.w8_p99_m,
        w8_pre_200.w8_max_m,
        w8_pre_200.under_over_5m_pct,
        w8_pre_200.under_over_5m_in_hollow_pct,
        w8_pre_200.under_max_m,
    );
    println!(
        "  [HOLLOWS 204m {}] large (>=0.5km2 & >=5m): {} hollows, area={:.1}km2, max_depth={:.1}m (on >=50km2 riv: {}, on >=200km2 riv: {})",
        region.name,
        large_hollows.len(),
        large_area_sum,
        large_max_d,
        large_riv50,
        large_riv200,
    );
    for hl in large_hollows.iter().take(5) {
        println!(
            "    hollow #{:<4} area={:6.2}km2 depth={:5.1}m spill={:6.1}m min={:6.1}m riv50={} riv200={}",
            hl.id, hl.area_km2, hl.max_depth_m, hl.spill_z_m, hl.min_z_m, hl.touches_river_50, hl.touches_river_200
        );
    }

    // L13: build active river edges outside true hollows, compared against `z204_start` (never above ground!)
    let mut active_rivers: Vec<RiverEdge204> = Vec::with_capacity(coarse.rivers_50km2.len() * 2);
    let mut skipped_hollow_len_200_m = 0.0f64;
    let mut total_len_200_m = 0.0f64;

    if params.switches.l13_hollows {
        for e in &coarse.rivers_50km2 {
            if e.area_m2 < params.fixed_river_min_m2 {
                continue;
            }
            let len_c = libm::hypot(e.x1 - e.x0, e.y1 - e.y0);
            let subs = (libm::ceil(len_c) as usize).max(1);
            let sub_len_m = len_c * dx_204 / subs as f64;
            for k in 0..subs {
                let t0 = k as f64 / subs as f64;
                let t1 = (k + 1) as f64 / subs as f64;
                let tm = 0.5 * (t0 + t1);
                let ax = e.x0 + t0 * (e.x1 - e.x0);
                let ay = e.y0 + t0 * (e.y1 - e.y0);
                let bx = e.x0 + t1 * (e.x1 - e.x0);
                let by = e.y0 + t1 * (e.y1 - e.y0);
                let mx = e.x0 + tm * (e.x1 - e.x0);
                let my = e.y0 + tm * (e.y1 - e.y0);
                let za_raw = e.z0 + t0 * (e.z1 - e.z0);
                let zb_raw = e.z0 + t1 * (e.z1 - e.z0);
                let zm_raw = 0.5 * (za_raw + zb_raw);

                let ix = libm::floor(mx) as isize - i0_204 as isize;
                let iy = libm::floor(my) as isize - j0_204 as isize;
                if ix < 0 || iy < 0 || ix >= w_204 as isize || iy >= h_204 as isize {
                    continue;
                }
                let in_reg_box = mx >= rx0_204 && mx < rx1_204 && my >= ry0_204 && my < ry1_204;
                if in_reg_box && e.area_m2 >= params.metric_river_min_m2 {
                    total_len_200_m += sub_len_m;
                }
                let mid_idx = iy as usize * w_204 + ix as usize;
                let gm = mesh204.eval_mls(&z204_start_f32, mx, my, r204);
                // Inside a true hollow OR where the 814 m bed sits > 5 m above the real 204 m ground: do not fix!
                if site_in_hollow[mid_idx] || zm_raw > gm + 5.0 {
                    if in_reg_box && e.area_m2 >= params.metric_river_min_m2 {
                        skipped_hollow_len_200_m += sub_len_m;
                    }
                    continue;
                }
                let ga = mesh204.eval_mls(&z204_start_f32, ax, ay, r204);
                let gb = mesh204.eval_mls(&z204_start_f32, bx, by, r204);
                let za = za_raw.min(ga);
                let zb = zb_raw.min(gb).min(za);
                active_rivers.push(RiverEdge204 {
                    x0: ax,
                    y0: ay,
                    z0: za,
                    x1: bx,
                    y1: by,
                    z1: zb,
                    area_m2: e.area_m2,
                });
            }
        }
        let t_w8l = Instant::now();
        let w8_l13_pre = measure_w8_on_102(
            &active_rivers,
            params.metric_river_min_m2,
            &surf_102_start,
            x0,
            y0,
            w,
            h,
            cell_m,
            &mesh204,
            &site_in_hollow,
        );
        inline_204_chk_ns += t_w8l.elapsed().as_nanos() as u64;
        println!(
            "  [L13 ACTIVE {}] >=200km2: skipped_in_hollows={:.1}km ({:.1}% of {:.0}km) | W8 pre-204m >20m={:.2}% (p99={:.1}m, max={:.1}m) | under>5m={:.2}% (max={:.1}m)",
            region.name,
            skipped_hollow_len_200_m * 1.0e-3,
            100.0 * skipped_hollow_len_200_m / total_len_200_m.max(1.0),
            total_len_200_m * 1.0e-3,
            w8_l13_pre.over_20m_pct,
            w8_l13_pre.w8_p99_m,
            w8_l13_pre.w8_max_m,
            w8_l13_pre.under_over_5m_pct,
            w8_l13_pre.under_max_m,
        );
    } else {
        active_rivers.extend(coarse.rivers_50km2.iter().copied().filter(|e| e.area_m2 >= params.fixed_river_min_m2));
    }

    // Apply E4 fixed >=50 km^2 river beds and smooth near-river floor fade (full <= 306 m, fade -> 816 m)
    let mut fixed_bed: Vec<Option<f64>> = vec![None; n204];
    let mut floor_z: Vec<Option<f64>> = vec![None; n204];
    let mut floor_w: Vec<f64> = vec![0.0; n204];

    if params.switches.fixed_rivers {
        let full_c = params.river_floor_full_m / dx_204;
        let fade_c = params.river_floor_fade_m / dx_204;
        let pad_c = libm::ceil(fade_c + 1.5) as isize;
        let mut best_d = vec![f64::INFINITY; n204];
        let mut best_bed = vec![f64::INFINITY; n204];
        let mut on_line = vec![false; n204];

        for e in &active_rivers {
            let min_x = libm::floor(e.x0.min(e.x1)) as isize - pad_c - i0_204 as isize;
            let max_x = libm::ceil(e.x0.max(e.x1)) as isize + pad_c - i0_204 as isize;
            let min_y = libm::floor(e.y0.min(e.y1)) as isize - pad_c - j0_204 as isize;
            let max_y = libm::ceil(e.y0.max(e.y1)) as isize + pad_c - j0_204 as isize;
            if max_x < 0 || max_y < 0 || min_x >= w_204 as isize || min_y >= h_204 as isize {
                continue;
            }
            let x_lo = min_x.max(0) as usize;
            let x_hi = max_x.min(w_204 as isize - 1) as usize;
            let y_lo = min_y.max(0) as usize;
            let y_hi = max_y.min(h_204 as isize - 1) as usize;
            let ex = e.x1 - e.x0;
            let ey = e.y1 - e.y0;
            let len2 = ex * ex + ey * ey;
            if len2 < 1.0e-12 {
                continue;
            }
            for y in y_lo..=y_hi {
                let gy = (j0_204 + y) as i64;
                for x in x_lo..=x_hi {
                    let gx = (i0_204 + x) as i64;
                    let (fx, fy) = site_frac(region.seed, region.face, LEVEL_TAG_204, gx, gy);
                    let px = gx as f64 + fx;
                    let py = gy as f64 + fy;
                    let t_seg = (((px - e.x0) * ex + (py - e.y0) * ey) / len2).clamp(0.0, 1.0);
                    let cx = e.x0 + t_seg * ex;
                    let cy = e.y0 + t_seg * ey;
                    let d = libm::hypot(px - cx, py - cy);
                    if d <= fade_c {
                        let idx = y * w_204 + x;
                        let zb_seg = e.z0 + t_seg * (e.z1 - e.z0);
                        if d < best_d[idx] {
                            best_d[idx] = d;
                            best_bed[idx] = zb_seg;
                        }
                    }
                }
            }
            // Spec v18 Rule 25: walk fixed line in 0.05-cell steps so every Voronoi cell the line crosses is fixed.
            let n_walk = (libm::ceil(libm::sqrt(len2) / 0.05) as usize).max(1);
            for k in 0..=n_walk {
                let t = k as f64 / n_walk as f64;
                let qx = e.x0 + t * ex;
                let qy = e.y0 + t * ey;
                if let Some((idx, d)) = mesh204.nearest_site_5x5(qx, qy) {
                    on_line[idx] = true;
                    let zb_seg = e.z0 + t * (e.z1 - e.z0);
                    if d < best_d[idx] {
                        best_d[idx] = d;
                        best_bed[idx] = zb_seg;
                    }
                }
            }
        }

        let pre_lakes_204_skip = coarse.pre_lakes.as_ref().map(|pl| {
            crate::lakes::project_pre_lakes_to_204(&coarse.mesh, pl, &mesh204, &z204_start, FINE204_PER_814, coarse.shift_field.as_ref())
        });
        let mut core_fixed_total = 0usize;
        let mut walk_added_gaps = 0usize;
        for idx in 0..n204 {
            let d = best_d[idx];
            if !d.is_finite() {
                continue;
            }
            if pre_lakes_204_skip.as_ref().is_some_and(|pl| pl.is_any_lake_cell[idx]) {
                continue;
            }
            let zb = best_bed[idx];
            let is_core = d <= core_c || on_line[idx];
            if params.switches.l13_hollows {
                // L13: never fix a bed inside a true hollow and never lift existing ground into a dyke
                if site_in_hollow[idx] {
                    continue;
                }
                let zb_safe = zb.min(z204_start[idx]);
                if is_core {
                    core_fixed_total += 1;
                    if d > core_c {
                        walk_added_gaps += 1;
                    }
                    fixed_bed[idx] = Some(zb_safe);
                    floor_z[idx] = Some(zb_safe);
                    floor_w[idx] = 1.0;
                    z204[idx] = zb_safe;
                } else {
                    let w_fade = 1.0 - smoothstep(full_c, fade_c, d);
                    // Only protect from future 204 m incision below zb_safe; never pre-raise lower ground
                    floor_z[idx] = Some(zb_safe);
                    floor_w[idx] = w_fade;
                }
            } else if is_core {
                core_fixed_total += 1;
                if d > core_c {
                    walk_added_gaps += 1;
                }
                fixed_bed[idx] = Some(zb);
                floor_z[idx] = Some(zb);
                floor_w[idx] = 1.0;
                z204[idx] = zb;
            } else {
                let w_fade = 1.0 - smoothstep(full_c, fade_c, d);
                floor_z[idx] = Some(zb);
                floor_w[idx] = w_fade;
                if z204[idx] < zb {
                    z204[idx] = z204[idx] + w_fade * (zb - z204[idx]);
                }
            }
        }
        let mut belt_fixed_total = 0usize;
        if let Some(bends) = coarse.bends.as_ref() {
            if !bends.belt_segs.is_empty() {
                let mut best_bd = vec![f64::INFINITY; n204];
                let mut best_bz = vec![f64::INFINITY; n204];
                for seg in &bends.belt_segs {
                    let max_hw_c = seg.hw0_m.max(seg.hw1_m) / dx_204;
                    if max_hw_c < 0.15 {
                        continue;
                    }
                    let bx0 = (seg.x0 + 0.5) / LOCAL_PER_204 as f64;
                    let by0 = (seg.y0 + 0.5) / LOCAL_PER_204 as f64;
                    let bx1 = (seg.x1 + 0.5) / LOCAL_PER_204 as f64;
                    let by1 = (seg.y1 + 0.5) / LOCAL_PER_204 as f64;
                    let pad_b = libm::ceil(max_hw_c + 1.5) as isize;
                    let min_x = libm::floor(bx0.min(bx1)) as isize - pad_b - i0_204 as isize;
                    let max_x = libm::ceil(bx0.max(bx1)) as isize + pad_b - i0_204 as isize;
                    let min_y = libm::floor(by0.min(by1)) as isize - pad_b - j0_204 as isize;
                    let max_y = libm::ceil(by0.max(by1)) as isize + pad_b - j0_204 as isize;
                    if max_x < 0 || max_y < 0 || min_x >= w_204 as isize || min_y >= h_204 as isize {
                        continue;
                    }
                    let x_lo = min_x.max(0) as usize;
                    let x_hi = max_x.min(w_204 as isize - 1) as usize;
                    let y_lo = min_y.max(0) as usize;
                    let y_hi = max_y.min(h_204 as isize - 1) as usize;
                    let ex = bx1 - bx0;
                    let ey = by1 - by0;
                    let len2 = ex * ex + ey * ey;
                    if len2 < 1.0e-12 {
                        continue;
                    }
                    for y in y_lo..=y_hi {
                        let gy = (j0_204 + y) as i64;
                        for x in x_lo..=x_hi {
                            let gx = (i0_204 + x) as i64;
                            let (fx, fy) = site_frac(region.seed, region.face, LEVEL_TAG_204, gx, gy);
                            let px = gx as f64 + fx;
                            let py = gy as f64 + fy;
                            let t_seg = (((px - bx0) * ex + (py - by0) * ey) / len2).clamp(0.0, 1.0);
                            let cx = bx0 + t_seg * ex;
                            let cy = by0 + t_seg * ey;
                            let d = libm::hypot(px - cx, py - cy);
                            let hw_c = (seg.hw0_m + t_seg * (seg.hw1_m - seg.hw0_m)) / dx_204;
                            if d <= hw_c {
                                let idx = y * w_204 + x;
                                let zb_seg = seg.zb0_m + t_seg * (seg.zb1_m - seg.zb0_m);
                                if d < best_bd[idx] {
                                    best_bd[idx] = d;
                                    best_bz[idx] = zb_seg;
                                }
                            }
                        }
                    }
                }
                for idx in 0..n204 {
                    if !best_bd[idx].is_finite() || fixed_bed[idx].is_some() {
                        continue;
                    }
                    if pre_lakes_204_skip.as_ref().is_some_and(|pl| pl.is_any_lake_cell[idx]) {
                        continue;
                    }
                    if params.switches.l13_hollows && site_in_hollow[idx] {
                        continue;
                    }
                    let zb_safe = if params.switches.l13_hollows {
                        best_bz[idx].min(z204_start[idx])
                    } else {
                        best_bz[idx]
                    };
                    // Land at bank height: start excavated to bank height and protect floor against over-incision,
                    // while letting water drain naturally across the floor into the lower active river channel (`fixed_bed`).
                    floor_z[idx] = Some(zb_safe);
                    floor_w[idx] = 1.0;
                    if z204[idx] > zb_safe {
                        z204[idx] = zb_safe;
                    }
                    belt_fixed_total += 1;
                }
            }
        }
        println!(
            "  [FIXED BEDS 204m {}] total_fixed={} (walk_filled_gaps={}, belt_floor={})",
            region.name, core_fixed_total, walk_added_gaps, belt_fixed_total
        );
    }

    let pre_lakes_204 = coarse.pre_lakes.as_ref().map(|pl| {
        crate::lakes::project_pre_lakes_to_204(&coarse.mesh, pl, &mesh204, &z204_start, FINE204_PER_814, coarse.shift_field.as_ref())
    });
    let mut outlet204 = vec![false; n204];
    for y in 0..h_204 {
        for x in 0..w_204 {
            let i = y * w_204 + x;
            let in_pre_lake = pre_lakes_204.as_ref().is_some_and(|pl| pl.is_any_lake_cell[i]);
            if (!in_pre_lake && (x == 0 || y == 0 || x + 1 == w_204 || y + 1 == h_204))
                || z204[i] <= 0.0
                || fixed_bed[i].is_some()
            {
                outlet204[i] = true;
            }
        }
    }
    let up_zero = vec![0.0f64; n204];
    let _ = solve_voronoi_level(
        &mesh204,
        &mut z204,
        &k204,
        &up_zero,
        &ro204,
        &outlet204,
        &fixed_bed,
        &floor_z,
        &floor_w,
        &params.mesh_204,
        0.0,
        pre_lakes_204.as_ref(),
    );

    let delta204: Vec<f32> = z204.iter().zip(&base204).map(|(&z, &b)| (z - f64::from(b)) as f32).collect();

    // Stage 5 (Approach C: NO K7! Read 204 m delta directly onto 102 m with Wendland C2 MLS R = 2.4, E7)
    let mut surf_102 = vec![0.0f32; w * h];
    par_fill_f32(&mut surf_102, w, threads, &|p| {
        let lx = x0 + p % w;
        let ly = y0 + p / w;
        let qx = (lx as f64 + 0.5) / LOCAL_PER_204 as f64;
        let qy = (ly as f64 + 0.5) / LOCAL_PER_204 as f64;
        let dz = mesh204.eval_mls(&delta204, qx, qy, r204);
        f64::from(base_102[p]) + dz
    });
    let land_kept_102 = keep_land_102(&base_102, &mut surf_102);
    println!(
        "  [RULE 45 LAND {}] raised to {} m: 204m start={} of {} | 102m start={}, after 204m erosion={} of {}",
        region.name,
        LAND_MIN_M,
        land_kept_204,
        n204,
        land_kept_102_start,
        land_kept_102,
        w * h
    );
    let t_w8post = Instant::now();
    let w8_post_200 = measure_w8_on_102(
        &active_rivers,
        params.metric_river_min_m2,
        &surf_102,
        x0,
        y0,
        w,
        h,
        cell_m,
        &mesh204,
        &site_in_hollow,
    );
    inline_204_chk_ns += t_w8post.elapsed().as_nanos() as u64;
    let t5_tot_ns = t5.elapsed().as_nanos() as u64;
    crate::cost_audit::C1
        .stage_204_ground_ns
        .fetch_add(t5_tot_ns.saturating_sub(inline_204_chk_ns), std::sync::atomic::Ordering::Relaxed);
    crate::cost_audit::C1
        .stage_inline_checks_ns
        .fetch_add(inline_204_chk_ns, std::sync::atomic::Ordering::Relaxed);
    println!(
        "  [W8 POST-204M {}] active >=200km2 ({:.0}km): >20m={:.2}% (p99={:.1}m, max={:.1}m) | under>5m={:.2}% (max={:.1}m)",
        region.name,
        w8_post_200.total_len_km,
        w8_post_200.over_20m_pct,
        w8_post_200.w8_p99_m,
        w8_post_200.w8_max_m,
        w8_post_200.under_over_5m_pct,
        w8_post_200.under_max_m,
    );
    let t5_s = t5.elapsed().as_secs_f64();

    stages.push(StageSurface {
        id: "05_mesh_204".into(),
        title: "5 MESH 204M (NO K7)".into(),
        z: surf_102.clone(),
        elapsed_s: t5_s,
    });

    Ok(Tile204Ground {
        region,
        x0,
        y0,
        w,
        h,
        cell_m,
        rx0_204,
        ry0_204,
        rx1_204,
        ry1_204,
        base_102,
        stored_base_l,
        surf_102,
        mesh204,
        base204,
        z204,
        stages,
        t_chain,
    })
}

/// Rule 45 (B3): Stitches independently solved per-tile 204 m ground passes into ONE shared
/// 204 m Voronoi union graph so tile edges are never hollow exits and giant basins solve once.
pub fn build_shared_union_204(
    tiles: &[&Tile204Ground],
    seed: u64,
    face: u8,
    threads: usize,
) -> (CompactVoronoi, Vec<f32>, Vec<f64>) {
    let layout = RegionLayout::PRODUCTION;
    let face_204 = layout.regional * FINE204_PER_814;
    let dx_204 = tiles[0].cell_m * LOCAL_PER_204 as f64;
    let i0_u = tiles.iter().map(|t| t.mesh204.i0).min().unwrap();
    let j0_u = tiles.iter().map(|t| t.mesh204.j0).min().unwrap();
    let i1_u = tiles.iter().map(|t| t.mesh204.i0 + t.mesh204.w).max().unwrap();
    let j1_u = tiles.iter().map(|t| t.mesh204.j0 + t.mesh204.h).max().unwrap();
    let w_u = i1_u - i0_u;
    let h_u = j1_u - j0_u;

    let mesh_u = CompactVoronoi::build(seed, face, LEVEL_TAG_204, face_204, dx_204, i0_u, j0_u, w_u, h_u, threads);
    let n_u = mesh_u.len();
    let mut base_u = vec![0.0f32; n_u];
    let mut z_u = vec![0.0f64; n_u];
    let mut overlap_cnt = 0usize;
    let mut overlap_max_dz = 0.0f64;

    for gy in 0..h_u {
        let gj = j0_u + gy;
        for gx in 0..w_u {
            let gi = i0_u + gx;
            let u = gy * w_u + gx;
            let mut best_margin: isize = -1;
            let mut best_b = 0.0f32;
            let mut best_z = 0.0f64;
            let mut first_inner_z: Option<f64> = None;
            for tile in tiles {
                let m = &tile.mesh204;
                if gi >= m.i0 && gi < m.i0 + m.w && gj >= m.j0 && gj < m.j0 + m.h {
                    let lx = gi - m.i0;
                    let ly = gj - m.j0;
                    let idx = ly * m.w + lx;
                    let edge_d = lx.min(m.w - 1 - lx).min(ly).min(m.h - 1 - ly) as isize;
                    if edge_d >= 74 {
                        if let Some(prev_z) = first_inner_z {
                            overlap_cnt += 1;
                            let dz = libm::fabs(tile.z204[idx] - prev_z);
                            if dz > overlap_max_dz {
                                overlap_max_dz = dz;
                            }
                        } else {
                            first_inner_z = Some(tile.z204[idx]);
                        }
                    }
                    if edge_d > best_margin {
                        best_margin = edge_d;
                        best_b = tile.base204[idx];
                        best_z = tile.z204[idx];
                    }
                }
            }
            base_u[u] = best_b;
            z_u[u] = best_z;
        }
    }
    println!(
        "  [Rule 45 SHARED 204m GRAPH] union={}x{} ({} tiles), inner-15km pre-lake z204 overlap: {} sites, max|dz|={:.4}m",
        w_u,
        h_u,
        tiles.len(),
        overlap_cnt,
        overlap_max_dz
    );
    (mesh_u, base_u, z_u)
}

/// Shared 204 m post-erosion hydrology solved ONCE across tiles (Rule 45): lakes + Step 6 river network.
pub struct SharedHydro204 {
    pub post: Option<crate::lakes::PostErosionLakes204>,
    pub post_s: f64,
    pub rivers: Option<crate::rivers::RiverNetwork>,
    pub rivers_s: f64,
}

/// Rule 45 (B3 & Step 6): Solves post-erosion hollows/lakes and the ONE smooth fitted river network
/// ONCE on the shared 204 m Voronoi graph.
#[allow(clippy::too_many_arguments)]
pub fn solve_shared_204_hydro(
    inputs: &BakeInputs,
    coarse: &Coarse814Result,
    mesh_u: &CompactVoronoi,
    base_u: &[f32],
    z_u: &[f64],
    rx0_204: f64,
    ry0_204: f64,
    rx1_204: f64,
    ry1_204: f64,
    cell_m_102: f64,
    params: &Params,
) -> SharedHydro204 {
    if !params.switches.lakes && !params.switches.analytical_valleys {
        return SharedHydro204 { post: None, post_s: 0.0, rivers: None, rivers_s: 0.0 };
    }
    let t6 = Instant::now();
    let n204 = mesh_u.len();
    let w_204 = mesh_u.w;
    let h_204 = mesh_u.h;
    let i0_204 = mesh_u.i0;
    let j0_204 = mesh_u.j0;
    let threads = params.threads.max(1);
    let rows_t = h_204.div_ceil(threads).max(1);

    let mut runoff_204_m_s = vec![0.0f64; n204];
    let mut evap_204_m_s = vec![0.0f64; n204];
    let evap_scale = params.lake_evap_scale;
    std::thread::scope(|s| {
        for (ci, (rc, ec)) in runoff_204_m_s
            .chunks_mut(rows_t * w_204)
            .zip(evap_204_m_s.chunks_mut(rows_t * w_204))
            .enumerate()
        {
            s.spawn(move || {
                let start = ci * rows_t * w_204;
                for local in 0..rc.len() {
                    let d = mesh_u.site_dir(start + local);
                    let (r, e) = crate::lakes::site_climate_rates(inputs, d, evap_scale);
                    rc[local] = r;
                    ec[local] = e;
                }
            });
        }
    });

    // Seed 204 m outer-edge inflows from coarse 814 m catchments entering across the shared 204 m window edge.
    // Stay strictly inside the non-outlet interior (`1..w_204-2`, `1..h_204-2`) so Voronoi jitter never drops
    // an incoming 814 m river's catchment onto an `outlet[idx] == true` outer border site!
    let mut seed_area_204 = vec![0.0f64; n204];
    let mut seed_q_204 = vec![0.0f64; n204];
    let in_x0 = (i0_204 + 2) as f64;
    let in_y0 = (j0_204 + 2) as f64;
    let in_x1 = (i0_204 + w_204 - 2) as f64;
    let in_y1 = (j0_204 + h_204 - 2) as f64;
    let inside_204 = |x: f64, y: f64| x >= in_x0 && x < in_x1 && y >= in_y0 && y < in_y1;
    let has_q_814 = coarse.q_m3s_814.len() == coarse.mesh.len();
    for u in 0..coarse.mesh.len() {
        let r = coarse.recv_814[u];
        if r < 0 || coarse.geo_area_814[u] <= 0.0 {
            continue;
        }
        let (ux8, uy8) = coarse.mesh.global_pos(u);
        let (vx8, vy8) = coarse.mesh.global_pos(r as usize);
        let ux = ux8 * FINE204_PER_814 as f64;
        let uy = uy8 * FINE204_PER_814 as f64;
        let vx = vx8 * FINE204_PER_814 as f64;
        let vy = vy8 * FINE204_PER_814 as f64;
        if !inside_204(ux, uy) && inside_204(vx, vy) {
            if let Some((raw_idx, _)) = mesh_u.nearest_site_5x5(vx, vy) {
                let ix = (raw_idx % w_204).clamp(1, w_204.saturating_sub(2));
                let iy = (raw_idx / w_204).clamp(1, h_204.saturating_sub(2));
                let idx = iy * w_204 + ix;
                seed_area_204[idx] += coarse.geo_area_814[u];
                if has_q_814 {
                    seed_q_204[idx] += coarse.q_m3s_814[u];
                } else {
                    seed_q_204[idx] += coarse.geo_area_814[u] * runoff_204_m_s[idx];
                }
            }
        }
    }

    let (post, post_s) = if params.switches.lakes {
        let p = crate::lakes::solve_post_erosion_lakes_204(
            mesh_u,
            z_u,
            &runoff_204_m_s,
            &evap_204_m_s,
            &seed_area_204,
            &seed_q_204,
            &coarse.rivers_50km2,
            coarse.pre_lakes.as_ref(),
            rx0_204,
            ry0_204,
            rx1_204,
            ry1_204,
            params,
        );
        crate::cost_audit::add_ns(&crate::cost_audit::C1.stage_204_lakes_ns, t6);
        (Some(p), t6.elapsed().as_secs_f64())
    } else {
        (None, 0.0)
    };

    let (rivers, rivers_s) = if params.switches.analytical_valleys {
        let t_riv = Instant::now();
        let z_cut_for_riv = post.as_ref().map_or(z_u, |p| p.z204_cut.as_slice());
        let z_for_riv = post.as_ref().map_or(z_u, |p| p.z204_after.as_slice());
        let lakes_for_riv = post.as_ref().map_or(&[][..], |p| p.lakes.as_slice());
        let core_box_102 = (rx0_204 * 2.0, ry0_204 * 2.0, rx1_204 * 2.0, ry1_204 * 2.0);
        let net = crate::rivers::build_river_network_204(
            inputs,
            mesh_u,
            base_u,
            z_cut_for_riv,
            z_for_riv,
            lakes_for_riv,
            &runoff_204_m_s,
            &seed_area_204,
            &seed_q_204,
            coarse.bends.as_ref(),
            (
                &coarse.mesh,
                &coarse.pos_smooth_814,
                &coarse.recv_814,
                &coarse.geo_area_814,
                coarse.pre_lakes.as_ref(),
            ),
            core_box_102,
            cell_m_102,
            params,
        );
        crate::cost_audit::add_ns(&crate::cost_audit::C1.stage_rivers_204_ns, t_riv);
        let rs = t_riv.elapsed().as_secs_f64();
        let rrep = &net.report;
        println!(
            "  [STEP 6 RIVERS] reaches={} open_lake_outlets={} len={:.1}km (>=200km2: {:.1}km) fit_shift(mean={:.1}m, max={:.1}m) | W9: cross={} self={} open_ends={} miss814={} bad_reset={} jumps={} orphans={} graph_up={} ({:.2}s)",
            rrep.reaches,
            rrep.open_lake_outlets,
            rrep.total_len_km,
            rrep.len_200km2_km,
            rrep.fit_mean_shift_m,
            rrep.fit_max_shift_m,
            rrep.w9_crossings,
            rrep.w9_self_contacts,
            rrep.w9_unexplained_ends,
            rrep.w9_missing_814_sites,
            rrep.w9_unexplained_resets,
            rrep.w9_area_jumps,
            rrep.w9_orphan_starts,
            rrep.graph_uphill_segments,
            rs,
        );
        let s0 = &rrep.sinuosity[0];
        let s1 = &rrep.sinuosity[1];
        let s2 = &rrep.sinuosity[2];
        let s3 = &rrep.sinuosity[3];
        println!(
            "  [STEP 7 GEOM] tight_bend(>30m)={:.2}% (>80m)={:.2}% | A2_net={:.2}km | belt_segs={} | sinuosity: <12m={:.3}({:.0}km) 12-30m={:.3}({:.0}km) 30-80m={:.3}({:.0}km) >=80m={:.3}({:.0}km)",
            rrep.tight_bend_gt30_pct,
            rrep.tight_bend_gt80_pct,
            rrep.a2_net_straight_km,
            net.belt_segs.len(),
            s0.ratio,
            s0.river_len_km,
            s1.ratio,
            s1.river_len_km,
            s2.ratio,
            s2.river_len_km,
            s3.ratio,
            s3.river_len_km,
        );
        println!(
            "  [STEP 7 BENDS VAR] 12-30m: str={:.1}% n={} medH={:.2}W | 30-80m: str={:.1}% n={} medH={:.2}W dH={:.1}% dL={:.1}% | >=80m: str={:.1}% n={} medH={:.2}W dH={:.1}% dL={:.1}% | <12m: str={:.1}% n={}",
            s1.straight_pct, s1.bend_count, s1.bend_height_med_w,
            s2.straight_pct, s2.bend_count, s2.bend_height_med_w, s2.bend_diff_h_pct, s2.bend_diff_l_pct,
            s3.straight_pct, s3.bend_count, s3.bend_height_med_w, s3.bend_diff_h_pct, s3.bend_diff_l_pct,
            s0.straight_pct, s0.bend_count,
        );
        (Some(net), rs)
    } else {
        (None, 0.0)
    };

    SharedHydro204 { post, post_s, rivers, rivers_s }
}

/// Finishes Stage 6 (102 m lake extraction), Stage 7 (Rule 33 valleys), & Stage 8 (Rule 34 storage)
/// for one tile from a shared 204 m solve (Spec v19 Rule 45: single 204 m ground pass).
#[allow(clippy::too_many_arguments)]
pub fn finish_tile_102_from_204(
    inputs: &BakeInputs,
    mut tile: Tile204Ground,
    mesh_shared: &CompactVoronoi,
    base_shared: &[f32],
    z_shared: &[f64],
    hydro: &SharedHydro204,
    params: &Params,
) -> RunOutput {
    let threads = params.threads.max(1);
    let r204 = params.mls_r_204_to_102;
    let (x0, y0, w, h, cell_m) = (tile.x0, tile.y0, tile.w, tile.h, tile.cell_m);

    // Pre-lake 102 m reference on the same shared 204 m domain (bit-identical to `tile.surf_102` for single-tile runs)
    let surf_102_pre_lake = if mesh_shared.len() == tile.mesh204.len()
        && mesh_shared.i0 == tile.mesh204.i0
        && mesh_shared.j0 == tile.mesh204.j0
    {
        tile.surf_102.clone()
    } else {
        let delta_pre: Vec<f32> = z_shared
            .iter()
            .zip(base_shared)
            .map(|(&z, &b)| (z - f64::from(b)) as f32)
            .collect();
        let mut s = vec![0.0f32; w * h];
        let base_102_ref = &tile.base_102;
        par_fill_f32(&mut s, w, threads, &|p| {
            let lx = x0 + p % w;
            let ly = y0 + p / w;
            let qx = (lx as f64 + 0.5) / LOCAL_PER_204 as f64;
            let qy = (ly as f64 + 0.5) / LOCAL_PER_204 as f64;
            f64::from(base_102_ref[p]) + mesh_shared.eval_mls(&delta_pre, qx, qy, r204)
        });
        keep_land_102(base_102_ref, &mut s);
        s
    };

    let (
        mut surf_102_ground_curr,
        mut surf_102_water_curr,
        lake_mask_l,
        owner_102,
        lake_count,
        mut lake_report_tmp,
    ) = if let Some(post) = hydro.post.as_ref() {
        let t6 = Instant::now();
        let delta204_cut: Vec<f32> = post
            .z204_cut
            .iter()
            .zip(base_shared)
            .map(|(&z, &b)| (z - f64::from(b)) as f32)
            .collect();
        let mut surf_102_cut = vec![0.0f32; w * h];
        let base_102_ref = &tile.base_102;
        par_fill_f32(&mut surf_102_cut, w, threads, &|p| {
            let lx = x0 + p % w;
            let ly = y0 + p / w;
            let qx = (lx as f64 + 0.5) / LOCAL_PER_204 as f64;
            let qy = (ly as f64 + 0.5) / LOCAL_PER_204 as f64;
            f64::from(base_102_ref[p]) + mesh_shared.eval_mls(&delta204_cut, qx, qy, r204)
        });
        let land_kept_cut = keep_land_102(base_102_ref, &mut surf_102_cut);
        println!("  [RULE 45 LAND {}] 102m after lakes and sill cuts={}", tile.region.name, land_kept_cut);

        let surf_102_ground_raw = crate::lakes::apply_filled_hollows_to_102(
            mesh_shared,
            &surf_102_cut,
            &post.filled_hollows,
            x0,
            y0,
            w,
            h,
        );

        let mut report = post.report.clone();
        let (mask_102, owner_102, surf_102_ground_adj, surf_102_water) = crate::lakes::extract_lakes_102(
            mesh_shared,
            &post.lakes,
            &surf_102_ground_raw,
            x0,
            y0,
            w,
            h,
            cell_m,
            params.lake_max_shore_raise_m,
            &mut report,
        );
        crate::cost_audit::add_ns(&crate::cost_audit::C1.stage_102_lakes_ns, t6);
        let t6_s = hydro.post_s + t6.elapsed().as_secs_f64();

        tile.stages.push(StageSurface {
            id: "06_lakes".into(),
            title: "6 LAKES (102M)".into(),
            z: surf_102_water.clone(),
            elapsed_s: t6_s,
        });
        let n_lakes = report.post_lakes_after_sed;
        (surf_102_ground_adj, surf_102_water, mask_102, owner_102, n_lakes, Some((report, t6_s)))
    } else {
        (
            surf_102_pre_lake.clone(),
            surf_102_pre_lake.clone(),
            vec![0u8; w * h],
            vec![u32::MAX; w * h],
            0usize,
            None,
        )
    };

    // Measure G5-A1 check on pre-pass2 / pre-valley stored ground (exact surface `rivers.rs` saw)
    if let Some(net) = hydro.rivers.as_ref() {
        let t_chk1 = Instant::now();
        let z_cut_ref = hydro.post.as_ref().map_or(z_shared, |p| p.z204_cut.as_slice());
        let z_after_ref = hydro.post.as_ref().map_or(z_shared, |p| p.z204_after.as_slice());
        let _ = crate::valleys::measure_below_min_ground_pre_valley(
            tile.region.name,
            inputs,
            mesh_shared,
            z_cut_ref,
            z_after_ref,
            &tile.base_102,
            net,
            &surf_102_ground_curr,
            &lake_mask_l,
            x0,
            y0,
            w,
            h,
            params.metric_river_min_m2,
            tile.region.name == "M1b" || tile.region.name == "Dry",
        );
        crate::cost_audit::add_ns(&crate::cost_audit::C1.stage_inline_checks_ns, t_chk1);
    }

    // Stage 7 (Step 6 — Rule 33 Analytical Valleys cut LAST into 102 m stored ground)
    let z102_pre_valley = surf_102_ground_curr.clone();
    let mut valley_cut_stats: Option<(crate::valleys::ValleyCutStats, f64)> = None;
    if let Some(net) = hydro.rivers.as_ref() {
        let t7 = Instant::now();
        let lakes_slice = hydro.post.as_ref().map_or(&[][..], |p| p.lakes.as_slice());
        let (zg_val, zw_val, cut_stats) = crate::valleys::cut_analytical_valleys_102(
            net,
            lakes_slice,
            &surf_102_ground_curr,
            &surf_102_water_curr,
            &lake_mask_l,
            &owner_102,
            x0,
            y0,
            w,
            h,
            cell_m,
            params,
        );
        crate::cost_audit::add_ns(&crate::cost_audit::C1.stage_valleys_ns, t7);
        let t7_s = hydro.rivers_s + t7.elapsed().as_secs_f64();
        surf_102_ground_curr = zg_val;
        surf_102_water_curr = zw_val;
        tile.stages.push(StageSurface {
            id: "07_valleys".into(),
            title: "7 VALLEYS (102M)".into(),
            z: surf_102_ground_curr.clone(),
            elapsed_s: t7_s,
        });
        valley_cut_stats = Some((cut_stats, t7_s));
    }
    let _ = surf_102_water_curr;
    // Spec v20 Rule 34 & A3: store the GROUND (including underwater lake beds!), NOT flat lake water!
    // Lake water levels live exclusively in `LakeRecord`.
    let surf_102_final = surf_102_ground_curr.clone();

    // Stage 8: Spec v20 Rule 34 storage (`L = surf_102_final - B_611m`), per-tile i16 range-adaptive step
    let t_store = Instant::now();
    let l_vs_stored: Vec<f32> = surf_102_final.iter().zip(&tile.stored_base_l).map(|(&z, &b)| z - b).collect();
    let tile_px = 768usize;
    let tx0 = x0 / tile_px;
    let tx1 = (x0 + w - 1) / tile_px;
    let ty0 = y0 / tile_px;
    let ty1 = (y0 + h - 1) / tile_px;
    let mut stored_l = vec![0.0f32; w * h];
    let mut max_abs_l = 0.0f32;
    let mut max_tile_range = 0.0f32;
    let mut min_step_m = f32::INFINITY;
    let mut max_step_m = 0.0f32;
    let mut max_quant_err_m = 0.0f32;
    for ty in ty0..=ty1 {
        let gy_lo = (ty * tile_px).max(y0) - y0;
        let gy_hi = ((ty + 1) * tile_px).min(y0 + h) - y0;
        for tx in tx0..=tx1 {
            let gx_lo = (tx * tile_px).max(x0) - x0;
            let gx_hi = ((tx + 1) * tile_px).min(x0 + w) - x0;
            let mut lo = f32::INFINITY;
            let mut hi = f32::NEG_INFINITY;
            for y in gy_lo..gy_hi {
                let row = y * w;
                for x in gx_lo..gx_hi {
                    let v = l_vs_stored[row + x];
                    if v < lo { lo = v; }
                    if v > hi { hi = v; }
                    let av = v.abs();
                    if av > max_abs_l { max_abs_l = av; }
                }
            }
            let range = (hi - lo).max(0.0);
            if range > max_tile_range { max_tile_range = range; }
            let mid = 0.5 * (lo + hi);
            let step = (range / 65534.0).max(1.0 / 1024.0);
            if step < min_step_m { min_step_m = step; }
            if step > max_step_m { max_step_m = step; }
            let inv_step = 1.0 / step;
            for y in gy_lo..gy_hi {
                let row = y * w;
                for x in gx_lo..gx_hi {
                    let v = l_vs_stored[row + x];
                    let q = ((v - mid) * inv_step).round().clamp(-32767.0, 32767.0) as i16;
                    let rec = mid + (q as f32) * step;
                    stored_l[row + x] = rec;
                    let err = (v - rec).abs();
                    if err > max_quant_err_m { max_quant_err_m = err; }
                }
            }
        }
    }
    println!(
        "  [STORAGE Rule 34 {}] per-768-tile i16: max|L|={:.1}m (1/32m i16 overflow={}), max_tile_range={:.1}m, step={:.2}..{:.2}mm, max_err={:.2}mm | cost=2.000014 B/cell (+8 B/tile)",
        tile.region.name,
        max_abs_l,
        max_abs_l > 1023.96875,
        max_tile_range,
        min_step_m * 1000.0,
        max_step_m * 1000.0,
        max_quant_err_m * 1000.0,
    );
    let final_bl: Vec<f32> = tile.stored_base_l.iter().zip(&stored_l).map(|(&b, &l)| b + l).collect();
    crate::cost_audit::add_ns(&crate::cost_audit::C1.stage_storage_ns, t_store);

    // Build exact GEN-205 cubic B-spline store reader ONCE for A3 (10 m lake shores) and A4 (10 m broad-floor edges)
    let bspline_bl = crate::spline::BsplineGrid2D::from_f32(&final_bl, w, h);

    if let (Some(net), Some((cut_stats, t7_s))) = (hydro.rivers.as_ref(), valley_cut_stats) {
        let t_chk2 = Instant::now();
        if let Some((ax0, ay0, ax1, ay1, aw)) = net.report.a2_worst_span {
            if net.report.a2_net_straight_km > 12.0 {
                println!(
                    "  [A2 >12km LOC {}] len={:.2}km w={:.1}m span=({:.0},{:.0})->({:.0},{:.0})",
                    tile.region.name,
                    net.report.a2_net_straight_km,
                    aw,
                    ax0 - x0 as f64,
                    ay0 - y0 as f64,
                    ax1 - x0 as f64,
                    ay1 - y0 as f64,
                );
            }
        }
        let vrep = crate::valleys::measure_w8_w10_on_store(
            net,
            &final_bl,
            &lake_mask_l,
            x0,
            y0,
            w,
            h,
            cell_m,
            params.metric_river_min_m2,
            cut_stats,
        );
        println!(
            "  [STEP 6 VALLEYS {}] cut={}px (mean={:.1}m p50={:.1}m p90={:.1}m p99={:.1}m max={:.1}m, {:.2}s) | W1_net(>5m)={:.2}% (max={:.1}m) | W10 (>=12m, {}pts): >30m={} (gorge_exc={}, max_exc={:.1}m) | W8 fitted >=200km2 ({:.0}km): pt>20m={:.2}% (p99={:.1}m max={:.1}m) seg>20m={:.2}% (p99={:.1}m max={:.1}m) under>5m={:.2}% (max={:.1}m)",
            tile.region.name,
            vrep.cut.cells_cut,
            vrep.cut.mean_cut_m,
            vrep.cut.p50_cut_m,
            vrep.cut.p90_cut_m,
            vrep.cut.p99_cut_m,
            vrep.cut.max_cut_m,
            t7_s,
            vrep.w1_net_up_pct,
            vrep.w1_net_max_exc_m,
            vrep.w10_samples_12m,
            vrep.w10_over_30m,
            vrep.w10_gorge_exc,
            vrep.w10_max_excess_m,
            vrep.w8_len_km,
            vrep.w8_over_20m_pct,
            vrep.w8_p99_m,
            vrep.w8_max_m,
            vrep.w8_seg_over_20m_pct,
            vrep.w8_seg_p99_m,
            vrep.w8_seg_max_m,
            vrep.w8_under_5m_pct,
            vrep.w8_under_max_m,
        );
        let a4_rep = crate::valleys::measure_a4_broad_floor_dots_10m(
            net,
            &bspline_bl,
            &z102_pre_valley,
            &final_bl,
            &lake_mask_l,
            x0,
            y0,
            w,
            h,
            cell_m,
        );
        println!(
            "  [A4 BROAD-FLOOR 10m {}] edge_cells={} dot_mean={:.2} dot_p95={:.2} worst_patch={:.2} at ({},{})",
            tile.region.name,
            a4_rep.edge_cells,
            a4_rep.dot_strength_mean,
            a4_rep.dot_strength_p95,
            a4_rep.worst_patch_strength,
            a4_rep.worst_x,
            a4_rep.worst_y,
        );
        let (w2_lakes_pct, w2_lakes_mean_m) = crate::valleys::measure_w2_with_lakes_and_rivers(
            net,
            &final_bl,
            &lake_mask_l,
            x0,
            y0,
            w,
            h,
            params.blocked_tol_m,
        );
        println!(
            "  [W2 LAKES-EXIT {}] blk(>5m)={:.2}% (mean_fill={:.3}m; lakes+dry as exits, gapless river lines)",
            tile.region.name, w2_lakes_pct, w2_lakes_mean_m
        );
        if tile.region.name == "M1b" {
            crate::valleys::prove_w8_store_planted_fault(
                tile.region.name,
                net,
                &final_bl,
                &lake_mask_l,
                x0,
                y0,
                w,
                h,
                cell_m,
                params.metric_river_min_m2,
            );
        }
        crate::cost_audit::add_ns(&crate::cost_audit::C1.stage_inline_checks_ns, t_chk2);
    }

    let lake_report = if let (Some(post), Some((mut rep, t6_s))) = (hydro.post.as_ref(), lake_report_tmp.take()) {
        let t_chk3 = Instant::now();
        let final_bl_f64: Vec<f64> = final_bl.iter().map(|&v| f64::from(v)).collect();
        let (hydro_bl, _, _, _, _, _, _, _) = crate::metrics::analyze_hydro(
            &final_bl_f64,
            w,
            h,
            cell_m,
            params,
            Some(&lake_mask_l),
        );
        crate::lakes::measure_w3_w12_on_store(
            mesh_shared,
            &post.z204_after,
            &post.lakes,
            &owner_102,
            &surf_102_pre_lake,
            &surf_102_ground_curr,
            &final_bl,
            &bspline_bl,
            x0,
            y0,
            w,
            h,
            cell_m,
            &hydro_bl.area_m2,
            hydro.rivers.as_ref(),
            &mut rep,
        );
        crate::cost_audit::add_ns(&crate::cost_audit::C1.stage_inline_checks_ns, t_chk3);
        println!(
            "  [G4 LAKES {}] pre_814: cand={} kept={} rm(sh={} riv={} sed={} ch={}) | post_204 BEFORE sed: lakes={} riv={:.1}km | AFTER (age={:.1}m): lakes={} (open={} closed={} dry={}) rm(sh={} riv={} sed={} ch={}) sed_prom={} filled={} | vol(fill={:.3}km3 vs sed={:.3}km3; all {:.3}/{:.3}km3) ({:.2}s)",
            tile.region.name,
            rep.pre_lakes_candidates,
            rep.pre_lakes_kept,
            rep.pre_lakes_shore_removed,
            rep.pre_lakes_river_removed,
            rep.pre_lakes_sed_removed,
            rep.pre_lakes_chain_removed,
            rep.post_lakes_before_sed,
            rep.post_riv_len_before_sed_km,
            params.lake_age_post_m,
            rep.post_lakes_after_sed,
            rep.post_open,
            rep.post_closed,
            rep.post_dry,
            rep.post_shore_removed,
            rep.post_river_removed,
            rep.post_sed_removed,
            rep.post_chain_removed,
            rep.post_promoted_by_sed_budget,
            rep.post_filled_valleys,
            rep.fill_vol_km3,
            rep.sed_vol_km3,
            rep.fill_vol_all_km3,
            rep.sed_vol_all_km3,
            t6_s,
        );
        println!(
            "  [A1 HOLLOWS 204m {}] before: {} ({:.1}km2, max={:.1}m) -> after: {} ({:.1}km2, max={:.1}m) [all-window after: {} ({:.1}km2, max={:.1}m)]",
            tile.region.name,
            rep.hollows_before_count,
            rep.hollows_before_km2,
            rep.hollows_before_max_depth_m,
            rep.hollows_after_count,
            rep.hollows_after_km2,
            rep.hollows_after_max_depth_m,
            rep.hollows_after_all_count,
            rep.hollows_after_all_km2,
            rep.hollows_after_all_max_depth_m,
        );
        println!(
            "  [W3/W12 STORE {}] W3 checked={} outlet_204m={}/{} (store={}/{}) flat_rec={}/{} (max_bed_depth={:.1}m) closed_102={}/{} | 10m_shore: closed={}/{} holes={} sep_patches={} | no_wall(plain={}/{}, tol={}/{}, near={:.4}/far={:.4}) axis={:.1}% | shore_raise={}px(max={:.1}m) rej_slope={} | W12 walls={} max_run={:.2}km max_exc={:.1}m",
            tile.region.name,
            rep.w3_checked,
            rep.w3_outlet_ok, rep.w3_checked,
            rep.w3_outlet_store_ok, rep.w3_checked,
            rep.w3_flat_ok, rep.w3_checked,
            rep.w3_max_bed_depth_m,
            rep.w3_closed_ok, rep.w3_checked,
            rep.w3_shore10m_closed_ok, rep.w3_shore10m_checked,
            rep.w3_shore10m_subcell_holes,
            rep.w3_shore10m_separate_patches,
            rep.w3_no_wall_plain_ok, rep.w3_checked,
            rep.w3_no_wall_ok, rep.w3_checked,
            rep.w3_mean_near_slope, rep.w3_mean_far_slope,
            rep.w3_axis_pct_weighted,
            rep.w3_shore_raised_cells,
            rep.w3_shore_max_raise_m,
            rep.w3_rejected_slope_lakes,
            rep.w12_wall_count,
            rep.w12_max_run_km,
            rep.w12_max_excess_m,
        );
        if let Some(lk) = &rep.best_multi_inflow {
            println!(
                "  [G4 BEST MULTI-INFLOW {}] state={} A={:.2}km2 depth={:.1}m lvl={:.1}m inflows={} Q_in={:.2} Q_out={:.2}m3/s",
                tile.region.name, lk.state.tag(), lk.area_km2, lk.max_depth_m, lk.level_m, lk.inflow_count, lk.q_in_m3s, lk.q_out_m3s
            );
        }
        Some(rep)
    } else {
        None
    };

    tile.stages.push(StageSurface {
        id: "08_final_bl".into(),
        title: "8 FINAL B+L (APP C)".into(),
        z: final_bl,
        elapsed_s: 0.0,
    });

    RunOutput {
        label: params.switches.label(),
        region: tile.region,
        margin: params.margin,
        x0,
        y0,
        w,
        h,
        cell_m,
        stages: tile.stages,
        lake_mask_l,
        lake_count,
        lake_report,
        river_net: hydro.rivers.clone(),
        total_s: tile.t_chain.elapsed().as_secs_f64(),
    }
}

/// Evaluates the 204 m Approach C box (plus `margin_204_cells` overlap) on top of a given `Coarse814Result`,
/// then transfers smoothly to `102 m` (NO K7!) and stores `B3` (`L = quantise(z - B_611m)`).
pub fn run_fine_204_from_coarse(
    def: &WorldDefinition,
    inputs: &BakeInputs,
    region: RegionDef,
    coarse: &Coarse814Result,
    params: &Params,
    cache_dir: &Path,
) -> Result<RunOutput, String> {
    let tile = solve_tile_204_ground(def, inputs, region, coarse, params, cache_dir)?;
    let hydro = solve_shared_204_hydro(
        inputs,
        coarse,
        &tile.mesh204,
        &tile.base204,
        &tile.z204,
        tile.rx0_204,
        tile.ry0_204,
        tile.rx1_204,
        tile.ry1_204,
        tile.cell_m,
        params,
    );
    if region.name == "M1b" {
        if let Some(net) = hydro.rivers.as_ref() {
            let z_for_riv = hydro.post.as_ref().map_or(tile.z204.as_slice(), |p| p.z204_after.as_slice());
            let lakes_for_riv = hydro.post.as_ref().map_or(&[][..], |p| p.lakes.as_slice());
            crate::rivers::prove_b1_planted_gap(
                region.name,
                net,
                &coarse.mesh,
                &coarse.pos_smooth_814,
                &coarse.recv_814,
                &coarse.geo_area_814,
                coarse.pre_lakes.as_ref(),
                &tile.mesh204,
                z_for_riv,
                lakes_for_riv,
                (tile.rx0_204 * 2.0, tile.ry0_204 * 2.0, tile.rx1_204 * 2.0, tile.ry1_204 * 2.0),
            );
        }
    }
    let mesh_clone = tile.mesh204.clone();
    let base_clone = tile.base204.clone();
    let z_clone = tile.z204.clone();
    Ok(finish_tile_102_from_204(
        inputs,
        tile,
        &mesh_clone,
        &base_clone,
        &z_clone,
        &hydro,
        params,
    ))
}

/// Convenience wrapper baking one region through Approach C (814 m + 204 m, no K7).
pub fn run_mesh_approach_c(
    def: &WorldDefinition,
    inputs: &BakeInputs,
    region: RegionDef,
    params: &Params,
    cache_dir: &Path,
) -> Result<RunOutput, String> {
    let ri0 = region.i0 - params.margin;
    let rj0 = region.j0 - params.margin;
    let rw = region.i1 + params.margin - ri0 + 1;
    let rh = region.j1 + params.margin - rj0 + 1;
    let coarse = solve_coarse_814(inputs, region.seed, region.face, ri0, rj0, rw, rh, params, cache_dir)?;
    run_fine_204_from_coarse(def, inputs, region, &coarse, params, cache_dir)
}

/// Statistics of an overlapping-box border test (Gate G2, HR8).
#[derive(Clone, Debug)]
pub struct BorderStats {
    pub mode: String,
    pub inner_max_m: f64,
    pub inner_p99_m: f64,
    pub inner_rmse_m: f64,
    pub inner_over_1m_pct: f64,
    pub inner_over_10m_pct: f64,
    pub full_max_m: f64,
    pub full_over_1m_pct: f64,
    pub river_match_pct: f64,
    pub river_max_dz_m: f64,
    pub river_p99_dz_m: f64,
}

/// Visual overlap bundle for one border-test mode: label, diff (B-A), stitched (A left | B right), width, height.
#[derive(Clone, Debug)]
pub struct BorderVisual {
    pub label: String,
    pub diff_ba: Vec<f32>,
    pub stitched: Vec<f32>,
    pub w: usize,
    pub h: usize,
}

fn try_load_g0_final(ctrl_root: &Path, region: RegionDef, margin: usize, expected_len: usize) -> Option<Vec<f32>> {
    let p = ctrl_root.join(format!("{}_m{}", region.name, margin)).join("08_final_bl.f32");
    let bytes = std::fs::read(p).ok()?;
    if bytes.len() != expected_len * 4 {
        return None;
    }
    Some(bytes.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect())
}

fn measure_overlap(
    a: &[f32],
    b: &[f32],
    w: usize,
    h: usize,
    shift_l: usize,
    guard_l: usize,
    mode: &str,
    label: &str,
    params: &Params,
) -> (BorderStats, BorderVisual) {
    // Box A covers [0..w) in local x; Box B starts at `shift_l` in A's x.
    // Overlap in A is x in [shift_l..w), in B is x in [0..w - shift_l).
    let ow = w - shift_l;
    let oh = h;
    let seam_x = ow / 2;
    let mut diff_grid = vec![0.0f32; ow * oh];
    let mut stitched = vec![0.0f32; ow * oh];
    let mut oa_f64 = vec![0.0f64; ow * oh];
    let mut ob_f64 = vec![0.0f64; ow * oh];
    let mut inner_abs = Vec::with_capacity(ow * oh);
    let mut inner_sq = 0.0f64;
    let mut inner_over1 = 0usize;
    let mut inner_over10 = 0usize;
    let mut full_max = 0.0f64;
    let mut full_over1 = 0usize;

    for y in 0..oh {
        for ox in 0..ow {
            let za_f = a[y * w + (shift_l + ox)];
            let zb_f = b[y * w + ox];
            let za = f64::from(za_f);
            let zb = f64::from(zb_f);
            let d = zb - za;
            let ad = libm::fabs(d);
            let idx = y * ow + ox;
            diff_grid[idx] = d as f32;
            stitched[idx] = if ox < seam_x { za_f } else { zb_f };
            oa_f64[idx] = za;
            ob_f64[idx] = zb;
            if ad > full_max {
                full_max = ad;
            }
            if ad > 1.0 {
                full_over1 += 1;
            }
            if ox >= guard_l && ox + guard_l < ow && y >= guard_l && y + guard_l < oh {
                inner_abs.push(ad);
                inner_sq += ad * ad;
                if ad > 1.0 {
                    inner_over1 += 1;
                }
                if ad > 10.0 {
                    inner_over10 += 1;
                }
            }
        }
    }
    inner_abs.sort_by(f64::total_cmp);
    let n_in = inner_abs.len().max(1);
    let inner_max = inner_abs.last().copied().unwrap_or(0.0);
    let inner_p99 = inner_abs[(n_in - 1) * 99 / 100];

    // River agreement in the 10 km inner overlap (rivers with A >= 10 km^2 on each overlap surface)
    let cell_m = planet_cache::window_reads::CELL_M;
    let (ha, _, _, _, _, _, _, _) = crate::metrics::analyze_hydro(&oa_f64, ow, oh, cell_m, params, None);
    let (hb, _, _, _, _, _, _, _) = crate::metrics::analyze_hydro(&ob_f64, ow, oh, cell_m, params, None);
    let riv_thresh = 10.0e6; // 10 km^2
    let mut riv_total = 0usize;
    let mut riv_match = 0usize;
    let mut riv_dz = Vec::new();
    for y in guard_l..(oh - guard_l) {
        for ox in guard_l..(ow - guard_l) {
            let idx = y * ow + ox;
            if ha.area_m2[idx] >= riv_thresh {
                riv_total += 1;
                riv_dz.push(libm::fabs(ob_f64[idx] - oa_f64[idx]));
                let mut found = false;
                'nbr: for dy in -1isize..=1 {
                    for dx in -1isize..=1 {
                        let nx = (ox as isize + dx) as usize;
                        let ny = (y as isize + dy) as usize;
                        if hb.area_m2[ny * ow + nx] >= riv_thresh * 0.5 {
                            found = true;
                            break 'nbr;
                        }
                    }
                }
                if found {
                    riv_match += 1;
                }
            }
        }
    }
    riv_dz.sort_by(f64::total_cmp);
    let river_match_pct = if riv_total > 0 { 100.0 * riv_match as f64 / riv_total as f64 } else { 100.0 };
    let river_max_dz_m = riv_dz.last().copied().unwrap_or(0.0);
    let river_p99_dz_m = if riv_dz.is_empty() { 0.0 } else { riv_dz[(riv_dz.len() - 1) * 99 / 100] };

    let stats = BorderStats {
        mode: mode.to_string(),
        inner_max_m: inner_max,
        inner_p99_m: inner_p99,
        inner_rmse_m: libm::sqrt(inner_sq / n_in as f64),
        inner_over_1m_pct: 100.0 * inner_over1 as f64 / n_in as f64,
        inner_over_10m_pct: 100.0 * inner_over10 as f64 / n_in as f64,
        full_max_m: full_max,
        full_over_1m_pct: 100.0 * full_over1 as f64 / (ow * oh) as f64,
        river_match_pct,
        river_max_dz_m,
        river_p99_dz_m,
    };
    let vis = BorderVisual {
        label: label.to_string(),
        diff_ba: diff_grid,
        stitched,
        w: ow,
        h: oh,
    };
    (stats, vis)
}

/// Runs Gate G2 overlapping-box border test (`shift_reg` regional cells = 96 = 78 km) on `region`,
/// comparing Control (indep), Mesh Approach C (indep 814m), and Mesh Approach C (shared 814m + fixed >=50 km^2 beds).
pub fn run_border_test(
    def: &WorldDefinition,
    inputs: &BakeInputs,
    region: RegionDef,
    shift_reg: usize,
    params: &Params,
    cache_dir: &Path,
    ctrl_root: &Path,
    shared_only: bool,
) -> Result<(Vec<BorderStats>, Vec<BorderVisual>), String> {
    let box_a = region;
    let box_b = RegionDef {
        name: region.name,
        i0: region.i0 + shift_reg,
        i1: region.i1 + shift_reg,
        ..region
    };
    let shift_l = shift_reg * LOCAL_PER_REGIONAL;
    let guard_l = 147usize; // ~15.0 km from edges (Spec v14 G2 / Rule 45: "agree from 15 km inside their edges")

    let mut all_stats = Vec::new();
    let mut visuals = Vec::new();

    // 1. Control (independent margin windows; reuse G0 cached Box A and cached Box B if present)
    let mut cp = *params;
    cp.switches = Default::default();
    let w_exp = (box_a.i1 - box_a.i0 + 1) * LOCAL_PER_REGIONAL;
    let h_exp = (box_a.j1 - box_a.j0 + 1) * LOCAL_PER_REGIONAL;
    println!("  [G2 1/3] Control independent boxes...");
    let ca_z = if let Some(cached) = try_load_g0_final(ctrl_root, box_a, params.margin, w_exp * h_exp) {
        println!("    reused cached G0 Control Box A ({w_exp}x{h_exp})");
        cached
    } else {
        run_control(def, inputs, box_a, &cp, cache_dir)?.stage("08_final_bl").expect("final").z.clone()
    };
    let box_b_cache = cache_dir.join(format!("ctrl_box_b_{}_s{}_m{}.f32", region.name, shift_reg, params.margin));
    let cb_z = if box_b_cache.exists() {
        let bytes = std::fs::read(&box_b_cache).map_err(|e| format!("read {}: {e}", box_b_cache.display()))?;
        if bytes.len() == w_exp * h_exp * 4 {
            println!("    reused cached Control Box B ({w_exp}x{h_exp})");
            bytes.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
        } else {
            run_control(def, inputs, box_b, &cp, cache_dir)?.stage("08_final_bl").expect("final").z.clone()
        }
    } else {
        let z = run_control(def, inputs, box_b, &cp, cache_dir)?.stage("08_final_bl").expect("final").z.clone();
        let mut raw = Vec::with_capacity(z.len() * 4);
        for &v in &z {
            raw.extend_from_slice(&v.to_le_bytes());
        }
        let _ = std::fs::create_dir_all(cache_dir);
        let _ = std::fs::write(&box_b_cache, raw);
        z
    };
    let (sa, va) = measure_overlap(
        &ca_z,
        &cb_z,
        w_exp,
        h_exp,
        shift_l,
        guard_l,
        "control_indep",
        "CTRL",
        params,
    );
    all_stats.push(sa);
    visuals.push(va);

    // 2. Mesh Approach C (independent 814 m windows + fixed rivers)
    let mut mp = *params;
    mp.switches.fine_base = true;
    mp.switches.mesh_erosion = true;
    mp.switches.fixed_rivers = true;
    if !shared_only {
        println!("  [G2 2/3] Mesh Approach C independent 814m windows...");
        let ma_ind = run_mesh_approach_c(def, inputs, box_a, &mp, cache_dir)?;
        let mb_ind = run_mesh_approach_c(def, inputs, box_b, &mp, cache_dir)?;
        let (si, vi) = measure_overlap(
            &ma_ind.stage("08_final_bl").expect("final").z,
            &mb_ind.stage("08_final_bl").expect("final").z,
            ma_ind.w,
            ma_ind.h,
            shift_l,
            guard_l,
            "mesh_c_indep_814",
            "MESH INDEP",
            params,
        );
        all_stats.push(si);
        visuals.push(vi);
    }

    // 3. Mesh Approach C (Spec v18 Rule 45 / B3: ONE shared 814 m landmass + independent per-tile 204 m ground
    //    with 15 km overlap + ONE shared 204 m hollow/lake graph across tiles + independent per-tile 102 m extraction)
    println!("  [G2 3/3] Mesh Approach C Rule 45 SHARED 814m + independent 204m ground + SHARED 204m hydrology (lakes/rivers)...");
    let ri0 = box_a.i0 - params.margin;
    let rj0 = box_a.j0 - params.margin;
    let rw = box_b.i1 + params.margin - ri0 + 1;
    let rh = box_a.j1 + params.margin - rj0 + 1;
    let shared_coarse = solve_coarse_814(inputs, region.seed, region.face, ri0, rj0, rw, rh, &mp, cache_dir)?;
    let (ma_sh, mb_sh) = if mp.switches.lakes || mp.switches.analytical_valleys {
        let ta = solve_tile_204_ground(def, inputs, box_a, &shared_coarse, &mp, cache_dir)?;
        let tb = solve_tile_204_ground(def, inputs, box_b, &shared_coarse, &mp, cache_dir)?;
        let (mesh_u, base_u, z_u) = build_shared_union_204(&[&ta, &tb], region.seed, region.face, mp.threads.max(1));
        let rx0_u = ta.rx0_204.min(tb.rx0_204);
        let ry0_u = ta.ry0_204.min(tb.ry0_204);
        let rx1_u = ta.rx1_204.max(tb.rx1_204);
        let ry1_u = ta.ry1_204.max(tb.ry1_204);
        let hydro_u = solve_shared_204_hydro(
            inputs,
            &shared_coarse,
            &mesh_u,
            &base_u,
            &z_u,
            rx0_u,
            ry0_u,
            rx1_u,
            ry1_u,
            ta.cell_m,
            &mp,
        );
        let ra = finish_tile_102_from_204(inputs, ta, &mesh_u, &base_u, &z_u, &hydro_u, &mp);
        let rb = finish_tile_102_from_204(inputs, tb, &mesh_u, &base_u, &z_u, &hydro_u, &mp);
        (ra, rb)
    } else {
        let ra = run_fine_204_from_coarse(def, inputs, box_a, &shared_coarse, &mp, cache_dir)?;
        let rb = run_fine_204_from_coarse(def, inputs, box_b, &shared_coarse, &mp, cache_dir)?;
        (ra, rb)
    };
    let (ss, vs) = measure_overlap(
        &ma_sh.stage("08_final_bl").expect("final").z,
        &mb_sh.stage("08_final_bl").expect("final").z,
        ma_sh.w,
        ma_sh.h,
        shift_l,
        guard_l,
        "mesh_c_shared_814",
        "MESH SHARED",
        params,
    );
    if mp.switches.lakes {
        let ow = ma_sh.w - shift_l;
        let oh = ma_sh.h;
        let seam_x = ow / 2;
        let za = &ma_sh.stage("08_final_bl").expect("final").z;
        let zb = &mb_sh.stage("08_final_bl").expect("final").z;
        let mut lake_a_in = 0usize;
        let mut lake_b_in = 0usize;
        let mut mask_diff_in = 0usize;
        let mut lake_max_dz = 0.0f64;
        let mut seam_lake_px = 0usize;
        let mut seam_mask_diff = 0usize;
        let mut seam_max_dz = 0.0f64;
        for y in guard_l..(oh - guard_l) {
            for ox in guard_l..(ow - guard_l) {
                let ia = y * ma_sh.w + (shift_l + ox);
                let ib = y * mb_sh.w + ox;
                let la = ma_sh.lake_mask_l[ia];
                let lb = mb_sh.lake_mask_l[ib];
                if la != 0 { lake_a_in += 1; }
                if lb != 0 { lake_b_in += 1; }
                if la != lb { mask_diff_in += 1; }
                if la != 0 || lb != 0 {
                    let dz = libm::fabs(f64::from(zb[ib]) - f64::from(za[ia]));
                    if dz > lake_max_dz { lake_max_dz = dz; }
                }
                if ox == seam_x && (la != 0 || lb != 0) {
                    seam_lake_px += 1;
                    if la != lb { seam_mask_diff += 1; }
                    let dz = libm::fabs(f64::from(zb[ib]) - f64::from(za[ia]));
                    if dz > seam_max_dz { seam_max_dz = dz; }
                }
            }
        }
        println!(
            "  [BORDER LAKES {}] inner_overlap: A_lake_px={} B_lake_px={} mask_diffs={} max_lake_dz={:.3}m | seam_x={}: seam_lake_px={} seam_mask_diffs={} seam_max_dz={:.3}m",
            region.name,
            lake_a_in,
            lake_b_in,
            mask_diff_in,
            lake_max_dz,
            seam_x,
            seam_lake_px,
            seam_mask_diff,
            seam_max_dz,
        );
    }
    all_stats.push(ss);
    visuals.push(vs);

    Ok((all_stats, visuals))
}

/// Runs Spec v14 W8 planted-fault proofs (4 independent checks) and measures W8 on a region
/// BEFORE any ground is raised beside rivers (`04_mesh_814`, `surf_102_start`, `204m_no_raise`)
/// versus after Step 3's current fade-lift strip (`204m_with_strip`).
pub fn run_w8_prove(
    def: &WorldDefinition,
    inputs: &BakeInputs,
    region: RegionDef,
    params: &Params,
    cache_dir: &Path,
    run_planted_proofs: bool,
) -> Result<(), String> {
    let layout = RegionLayout::PRODUCTION;
    let threads = params.threads.max(1);
    let ri0 = region.i0 - params.margin;
    let rj0 = region.j0 - params.margin;
    let rw = region.i1 + params.margin - ri0 + 1;
    let rh = region.j1 + params.margin - rj0 + 1;
    let coarse = solve_coarse_814(inputs, region.seed, region.face, ri0, rj0, rw, rh, params, cache_dir)?;

    let entry = RegionEntry {
        name: region.name.to_string(),
        face: region.face,
        tiles_per_edge: layout.tiles_per_edge(),
        i0: 0,
        j0: 0,
        i1: 0,
        j1: 0,
    };
    let mut spec = entry.region_spec(&layout, region.seed, SEED_WORLD_RADIUS_M, threads, region_inputs_id(def, region.seed), false);
    spec.region = (region.i0, region.i1, region.j0, region.j1);
    spec.margin = params.margin;
    spec.check()?;

    let t = layout.tile;
    let tiles = spec.tiles();
    let ti0 = tiles.iter().map(|id| id.ti).min().ok_or("no tiles")?;
    let ti1 = tiles.iter().map(|id| id.ti).max().ok_or("no tiles")?;
    let tj0 = tiles.iter().map(|id| id.tj).min().ok_or("no tiles")?;
    let tj1 = tiles.iter().map(|id| id.tj).max().ok_or("no tiles")?;
    let (x0, y0) = (ti0 as usize * t, tj0 as usize * t);
    let (w, h) = ((ti1 - ti0 + 1) as usize * t, (tj1 - tj0 + 1) as usize * t);
    let nloc = spec.local();
    let face = Face(region.face);
    let cell_m = planet_cache::window_reads::CELL_M;

    let (base_102, _) = load_or_eval_avg102_2x2(inputs, region.seed, face, nloc, x0, y0, w, h, threads, cache_dir)?;

    // 1. 04_mesh_814 (R=2.4 sharp 814m delta on 2x2 102m base, zero strip)
    let mut surf_814 = vec![0.0f32; w * h];
    par_fill_f32(&mut surf_814, w, threads, &|p| {
        let qx = ((x0 + p % w) as f64 + 0.5) / LOCAL_PER_REGIONAL as f64;
        let qy = ((y0 + p / w) as f64 + 0.5) / LOCAL_PER_REGIONAL as f64;
        f64::from(base_102[p]) + coarse.mesh.eval_mls(&coarse.delta_z, qx, qy, params.mls_r_204_to_102)
    });

    // 2. Build 204 m starting surface (`surf_102_start`, zero strip) + 204 m erosion with ZERO fixed/raised beds
    let face_204 = layout.regional * FINE204_PER_814;
    let dx_204 = cell_m * LOCAL_PER_204 as f64;
    let m204 = params.margin_204_cells;
    let i0_204 = (x0 / LOCAL_PER_204).saturating_sub(m204);
    let j0_204 = (y0 / LOCAL_PER_204).saturating_sub(m204);
    let w_204 = w / LOCAL_PER_204 + 2 * m204;
    let h_204 = h / LOCAL_PER_204 + 2 * m204;
    let mesh204 = CompactVoronoi::build(region.seed, region.face, LEVEL_TAG_204, face_204, dx_204, i0_204, j0_204, w_204, h_204, threads);
    let n204 = mesh204.len();
    let base204 = load_or_eval_mesh_base(inputs, &mesh204, 2, threads, cache_dir)?;

    let mut z204 = vec![0.0f64; n204];
    let mut k204 = vec![1.0f64; n204];
    let mut ro204 = vec![1.0f64; n204];
    let orography = inputs.orography();
    let rows_t = h_204.div_ceil(threads).max(1);
    let coarse_ref = &coarse;
    let mesh204_ref = &mesh204;
    let base204_ref = &base204;
    let r814 = params.mls_r_814_to_204;
    std::thread::scope(|s| {
        for (ci, ((zc, kc), rc)) in z204
            .chunks_mut(rows_t * w_204)
            .zip(k204.chunks_mut(rows_t * w_204))
            .zip(ro204.chunks_mut(rows_t * w_204))
            .enumerate()
        {
            s.spawn(move || {
                let start = ci * rows_t * w_204;
                for local in 0..zc.len() {
                    let idx = start + local;
                    let (px, py) = mesh204_ref.global_pos(idx);
                    let dz_broad = coarse_ref.mesh.eval_mls(&coarse_ref.delta_z, px / FINE204_PER_814 as f64, py / FINE204_PER_814 as f64, r814);
                    let zb = f64::from(base204_ref[idx]);
                    zc[local] = zb + dz_broad;
                    let d = mesh204_ref.site_dir(idx);
                    kc[local] = k5_erodibility(inputs.carve_factor(d) * inputs.climate_k(d, zb).k, K5_K_EXPONENT);
                    let ro = runoff_mm(orography.precipitation_mm(d), orography.temperature_c(d));
                    rc[local] = discharge_weight(ro);
                }
            });
        }
    });

    let r204 = params.mls_r_204_to_102;
    let delta204_start: Vec<f32> = z204.iter().zip(&base204).map(|(&z, &b)| (z - f64::from(b)) as f32).collect();
    let mut surf_102_start = vec![0.0f32; w * h];
    par_fill_f32(&mut surf_102_start, w, threads, &|p| {
        let qx = ((x0 + p % w) as f64 + 0.5) / LOCAL_PER_204 as f64;
        let qy = ((y0 + p / w) as f64 + 0.5) / LOCAL_PER_204 as f64;
        f64::from(base_102[p]) + mesh204.eval_mls(&delta204_start, qx, qy, r204)
    });

    // Hollow diagnostic on z204_with_cuts (lowering only)
    let core_c = 0.90;
    let mut z204_with_cuts = z204.clone();
    {
        let pad_core = libm::ceil(core_c + 1.5) as isize;
        for e in &coarse.rivers_50km2 {
            if e.area_m2 < params.fixed_river_min_m2 {
                continue;
            }
            let min_x = libm::floor(e.x0.min(e.x1)) as isize - pad_core - i0_204 as isize;
            let max_x = libm::ceil(e.x0.max(e.x1)) as isize + pad_core - i0_204 as isize;
            let min_y = libm::floor(e.y0.min(e.y1)) as isize - pad_core - j0_204 as isize;
            let max_y = libm::ceil(e.y0.max(e.y1)) as isize + pad_core - j0_204 as isize;
            if max_x < 0 || max_y < 0 || min_x >= w_204 as isize || min_y >= h_204 as isize {
                continue;
            }
            let ex = e.x1 - e.x0;
            let ey = e.y1 - e.y0;
            let len2 = ex * ex + ey * ey;
            if len2 < 1.0e-12 {
                continue;
            }
            for y in (min_y.max(0) as usize)..=(max_y.min(h_204 as isize - 1) as usize) {
                let gy = (j0_204 + y) as i64;
                for x in (min_x.max(0) as usize)..=(max_x.min(w_204 as isize - 1) as usize) {
                    let gx = (i0_204 + x) as i64;
                    let (fx, fy) = site_frac(region.seed, region.face, LEVEL_TAG_204, gx, gy);
                    let px = gx as f64 + fx;
                    let py = gy as f64 + fy;
                    let ts = (((px - e.x0) * ex + (py - e.y0) * ey) / len2).clamp(0.0, 1.0);
                    if libm::hypot(px - (e.x0 + ts * ex), py - (e.y0 + ts * ey)) <= core_c {
                        let idx = y * w_204 + x;
                        let zb = e.z0 + ts * (e.z1 - e.z0);
                        if zb < z204_with_cuts[idx] {
                            z204_with_cuts[idx] = zb;
                        }
                    }
                }
            }
            let n_walk = (libm::ceil(libm::sqrt(len2) / 0.05) as usize).max(1);
            for k in 0..=n_walk {
                let t = k as f64 / n_walk as f64;
                let qx = e.x0 + t * ex;
                let qy = e.y0 + t * ey;
                if let Some((idx, _d)) = mesh204.nearest_site_5x5(qx, qy) {
                    let zb = e.z0 + t * (e.z1 - e.z0);
                    if zb < z204_with_cuts[idx] {
                        z204_with_cuts[idx] = zb;
                    }
                }
            }
        }
    }
    let (_, _, depth_cut, _) = detect_hollows_204(&mesh204, &z204_with_cuts);
    let site_in_hollow: Vec<bool> = depth_cut.iter().map(|&d| d > 0.5).collect();

    // 3. 204 m solve with ZERO bed raising (no fixed beds, no floor lift — purely eroding 204 m ground!)
    let mut z204_noraise = z204.clone();
    let mut outlet_nr = vec![false; n204];
    for y in 0..h_204 {
        for x in 0..w_204 {
            let i = y * w_204 + x;
            if x == 0 || y == 0 || x + 1 == w_204 || y + 1 == h_204 || z204_noraise[i] <= 0.0 {
                outlet_nr[i] = true;
            }
        }
    }
    let up_zero = vec![0.0f64; n204];
    let none_opt = vec![None; n204];
    let zero_w = vec![0.0f64; n204];
    let _ = solve_voronoi_level(
        &mesh204,
        &mut z204_noraise,
        &k204,
        &up_zero,
        &ro204,
        &outlet_nr,
        &none_opt,
        &none_opt,
        &zero_w,
        &params.mesh_204,
        0.0,
        None,
    );
    let delta204_nr: Vec<f32> = z204_noraise.iter().zip(&base204).map(|(&z, &b)| (z - f64::from(b)) as f32).collect();
    let mut surf_102_noraise = vec![0.0f32; w * h];
    par_fill_f32(&mut surf_102_noraise, w, threads, &|p| {
        let qx = ((x0 + p % w) as f64 + 0.5) / LOCAL_PER_204 as f64;
        let qy = ((y0 + p / w) as f64 + 0.5) / LOCAL_PER_204 as f64;
        f64::from(base_102[p]) + mesh204.eval_mls(&delta204_nr, qx, qy, r204)
    });

    // 4. Current Step 3 204 m solve (with fixed >=300km2 beds and fade lift) for direct comparison
    let mut p_strip = *params;
    p_strip.switches.fine_base = true;
    p_strip.switches.mesh_erosion = true;
    p_strip.switches.fixed_rivers = true;
    p_strip.switches.l13_hollows = false;
    let run_strip = run_fine_204_from_coarse(def, inputs, region, &coarse, &p_strip, cache_dir)?;
    let surf_102_strip = &run_strip.stage("05_mesh_204").expect("05_mesh_204").z;

    println!("\n=== Spec v14 W8 Audit: {} (margin={}, 3km rim, nearest river, 5m barrier, >=200km2) ===", region.name, params.margin);
    for (label, surf) in [
        ("04_mesh_814   (R=2.4, zero strip)    ", &surf_814),
        ("surf_102_start(R=4.0, BEFORE strip)  ", &surf_102_start),
        ("204m_no_raise (204m, ZERO floor lift)", &surf_102_noraise),
        ("204m_w_strip  (Step 3 current lift)  ", surf_102_strip),
    ] {
        let s = measure_w8_on_102(
            &coarse.rivers_50km2,
            params.metric_river_min_m2,
            surf,
            x0,
            y0,
            w,
            h,
            cell_m,
            &mesh204,
            &site_in_hollow,
        );
        println!(
            "  {label} | len={:6.1}km | >20m={:6.2}% (in_hol={:3.0}%, p99={:5.1}m, max={:5.1}m) | under>5m={:6.2}% (in_hol={:3.0}%, max={:5.1}m)",
            s.total_len_km,
            s.over_20m_pct,
            s.over_20m_in_hollow_pct,
            s.w8_p99_m,
            s.w8_max_m,
            s.under_over_5m_pct,
            s.under_over_5m_in_hollow_pct,
            s.under_max_m,
        );
    }

    if !run_planted_proofs {
        return Ok(());
    }

    println!("\n=== Spec v14 W8 Planted-Fault Tool Proofs (on {} >=200km2 river geometry) ===", region.name);
    let rim_f = 3000.0 / cell_m;

    // Subdivide >=200km2 edges into ~90 m sub-edges (matching evaluate_w8_bins AABB filter so 1 sub_edge == 1 W8Bin)
    let rad_f = 600.0 / cell_m;
    let mut sub_edges: Vec<RiverEdge204> = Vec::new();
    for e in &coarse.rivers_50km2 {
        if e.area_m2 < params.metric_river_min_m2 {
            continue;
        }
        let lx0 = e.x0 * LOCAL_PER_204 as f64 - 0.5 - x0 as f64;
        let ly0 = e.y0 * LOCAL_PER_204 as f64 - 0.5 - y0 as f64;
        let lx1 = e.x1 * LOCAL_PER_204 as f64 - 0.5 - x0 as f64;
        let ly1 = e.y1 * LOCAL_PER_204 as f64 - 0.5 - y0 as f64;
        let len_m = libm::hypot(lx1 - lx0, ly1 - ly0) * cell_m;
        if len_m < 1.0 {
            continue;
        }
        let n_sub = (libm::ceil(len_m / 90.0) as usize).max(1);
        for k in 0..n_sub {
            let t0 = k as f64 / n_sub as f64;
            let t1 = (k + 1) as f64 / n_sub as f64;
            let se = RiverEdge204 {
                x0: e.x0 + t0 * (e.x1 - e.x0),
                y0: e.y0 + t0 * (e.y1 - e.y0),
                z0: e.z0 + t0 * (e.z1 - e.z0),
                x1: e.x0 + t1 * (e.x1 - e.x0),
                y1: e.y0 + t1 * (e.y1 - e.y0),
                z1: e.z0 + t1 * (e.z1 - e.z0),
                area_m2: e.area_m2,
            };
            let slx0 = se.x0 * LOCAL_PER_204 as f64 - 0.5 - x0 as f64;
            let sly0 = se.y0 * LOCAL_PER_204 as f64 - 0.5 - y0 as f64;
            let slx1 = se.x1 * LOCAL_PER_204 as f64 - 0.5 - x0 as f64;
            let sly1 = se.y1 * LOCAL_PER_204 as f64 - 0.5 - y0 as f64;
            if slx0.max(slx1) + rad_f < 0.0
                || sly0.max(sly1) + rad_f < 0.0
                || slx0.min(slx1) - rad_f >= w as f64
                || sly0.min(sly1) - rad_f >= h as f64
            {
                continue;
            }
            sub_edges.push(se);
        }
    }

    // Proof 1: Flat 1000 m ground, 4.0% of in-core river length raised by +40 m
    let flat_ground = vec![1000.0f32; w * h];
    let mut flat_edges: Vec<RiverEdge204> = sub_edges
        .iter()
        .copied()
        .map(|mut e| {
            e.z0 = 1000.0;
            e.z1 = 1000.0;
            e
        })
        .collect();
    let (s_flat0, bins_flat0) = evaluate_w8_bins(&flat_edges, params.metric_river_min_m2, &flat_ground, x0, y0, w, h, cell_m, None, None);
    let target_len_m = s_flat0.total_len_km * 1000.0 * 0.04;
    let mut planted_len_m = 0.0f64;
    let mut planted_pts: Vec<(f64, f64)> = Vec::new();
    for e in &mut flat_edges {
        let mx = 0.5 * (e.x0 + e.x1) * LOCAL_PER_204 as f64 - 0.5 - x0 as f64;
        let my = 0.5 * (e.y0 + e.y1) * LOCAL_PER_204 as f64 - 0.5 - y0 as f64;
        if mx >= rim_f && mx < w as f64 - rim_f && my >= rim_f && my < h as f64 - rim_f && planted_len_m < target_len_m {
            let l_m = libm::hypot(e.x1 - e.x0, e.y1 - e.y0) * LOCAL_PER_204 as f64 * cell_m;
            e.z0 += 40.0;
            e.z1 += 40.0;
            planted_len_m += l_m;
            planted_pts.push((mx, my));
        }
    }
    let _ = bins_flat0;
    let planted_pct = 100.0 * planted_len_m / (s_flat0.total_len_km * 1000.0);
    let (s_flat1, _) = evaluate_w8_bins(&flat_edges, params.metric_river_min_m2, &flat_ground, x0, y0, w, h, cell_m, None, None);
    println!(
        "  [Proof 1: Flat +40m river]   planted={:.2}% | baseline={:.2}% -> measured={:.2}% (under>5m={:.2}%)",
        planted_pct, s_flat0.over_20m_pct, s_flat1.over_20m_pct, s_flat1.under_over_5m_pct
    );

    // Proof 2: True lateral dyke (ground directly under the raised 4.0% river ALSO raised to 1040 m within 150 m,
    // so under_exc == 0 m and ONLY lateral ground 200..600 m away can trigger W8!)
    let mut dyke_ground = flat_ground.clone();
    for &(px, py) in &planted_pts {
        let ix0 = (libm::floor(px - 2.0) as isize).max(0) as usize;
        let ix1 = (libm::ceil(px + 2.0) as isize).min(w as isize - 1) as usize;
        let iy0 = (libm::floor(py - 2.0) as isize).max(0) as usize;
        let iy1 = (libm::ceil(py + 2.0) as isize).min(h as isize - 1) as usize;
        for gy in iy0..=iy1 {
            for gx in ix0..=ix1 {
                if libm::hypot(gx as f64 - px, gy as f64 - py) * cell_m <= 150.0 {
                    dyke_ground[gy * w + gx] = 1040.0;
                }
            }
        }
    }
    let (s_dyke, _) = evaluate_w8_bins(&flat_edges, params.metric_river_min_m2, &dyke_ground, x0, y0, w, h, cell_m, None, None);
    println!(
        "  [Proof 2: Lateral dyke only] planted={:.2}% | measured={:.2}% (under>5m={:.2}%, max={:.1}m)",
        planted_pct, s_dyke.over_20m_pct, s_dyke.under_over_5m_pct, s_dyke.w8_max_m
    );

    // Proof 3: Ridge barrier exclusion (surround the 1040 m dyke with a 1050 m ridge at 150..320 m -> +10 m > 5 m barrier)
    let mut barrier_ground = dyke_ground.clone();
    for &(px, py) in &planted_pts {
        let ix0 = (libm::floor(px - 4.0) as isize).max(0) as usize;
        let ix1 = (libm::ceil(px + 4.0) as isize).min(w as isize - 1) as usize;
        let iy0 = (libm::floor(py - 4.0) as isize).max(0) as usize;
        let iy1 = (libm::ceil(py + 4.0) as isize).min(h as isize - 1) as usize;
        for gy in iy0..=iy1 {
            for gx in ix0..=ix1 {
                let d_m = libm::hypot(gx as f64 - px, gy as f64 - py) * cell_m;
                if d_m > 150.0 && d_m <= 320.0 && barrier_ground[gy * w + gx] < 1040.0 {
                    barrier_ground[gy * w + gx] = 1050.0;
                }
            }
        }
    }
    let (s_bar, _) = evaluate_w8_bins(&flat_edges, params.metric_river_min_m2, &barrier_ground, x0, y0, w, h, cell_m, None, None);
    println!(
        "  [Proof 3: +10m ridge wall]   planted={:.2}% | measured={:.2}% (must drop near 0% due to 5m barrier)",
        planted_pct, s_bar.over_20m_pct
    );

    // Proof 4: Real terrain (`surf_102_start`) + 4.0% planted fault on currently clean (`max_exc <= 20 m`) in-core length,
    // lifting each planted sub-edge to `max(z_orig, ground_under) + 40.0 m` (so buried R=4.0 canyons still rise +40 m above ground!).
    let (s_real0, bins_real0) = evaluate_w8_bins(&sub_edges, params.metric_river_min_m2, &surf_102_start, x0, y0, w, h, cell_m, None, None);
    let real_target_m = s_real0.total_len_km * 1000.0 * 0.04;
    let mut real_planted_m = 0.0f64;
    let mut real_edges = sub_edges.clone();
    assert_eq!(real_edges.len(), bins_real0.len());
    for (e, b) in real_edges.iter_mut().zip(&bins_real0) {
        if b.in_core && b.max_exc <= 20.0 && real_planted_m < real_target_m {
            let g0 = sample_bilinear_f32(
                &surf_102_start,
                w,
                h,
                e.x0 * LOCAL_PER_204 as f64 - 0.5 - x0 as f64,
                e.y0 * LOCAL_PER_204 as f64 - 0.5 - y0 as f64,
            );
            let g1 = sample_bilinear_f32(
                &surf_102_start,
                w,
                h,
                e.x1 * LOCAL_PER_204 as f64 - 0.5 - x0 as f64,
                e.y1 * LOCAL_PER_204 as f64 - 0.5 - y0 as f64,
            );
            e.z0 = e.z0.max(g0) + 40.0;
            e.z1 = e.z1.max(g1) + 40.0;
            real_planted_m += b.len_m;
        }
    }
    let real_planted_pct = 100.0 * real_planted_m / (s_real0.total_len_km * 1000.0);
    let (s_real1, _) = evaluate_w8_bins(&real_edges, params.metric_river_min_m2, &surf_102_start, x0, y0, w, h, cell_m, None, None);
    let delta_pct = s_real1.over_20m_pct - s_real0.over_20m_pct;
    println!(
        "  [Proof 4: Real {} +40m]     planted={:.2}% | base={:.2}% -> planted={:.2}% (delta={:+.2}%)",
        region.name, real_planted_pct, s_real0.over_20m_pct, s_real1.over_20m_pct, delta_pct
    );

    if (s_flat1.over_20m_pct - planted_pct).abs() > 0.5
        || (s_dyke.over_20m_pct - planted_pct).abs() > 0.5
        || s_bar.over_20m_pct > 0.3
        || (delta_pct - real_planted_pct).abs() > 0.5
    {
        return Err("W8 planted-fault proof FAILED tolerance".into());
    }
    println!("  W8 PLANTED-FAULT PROOF PASS.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn land_stays_land_and_sea_stays_sea() {
        // Rule 45: a dip of the base pushed below 0 m is raised, higher land is untouched
        assert_eq!(keep_land(5.0, -3.0), LAND_MIN_M);
        assert_eq!(keep_land(5.0, 0.0), LAND_MIN_M);
        assert_eq!(keep_land(5.0, 2.5), 2.5);
        // Sea or dry basin in the base stays as it is
        assert_eq!(keep_land(0.0, -3.0), -3.0);
        assert_eq!(keep_land(-40.0, -45.0), -45.0);

        let base = [5.0f32, 5.0, -1.0, 0.0];
        let mut surf = [-2.0f32, 3.0, -2.0, -2.0];
        assert_eq!(keep_land_102(&base, &mut surf), 1);
        assert_eq!(surf, [LAND_MIN_M as f32, 3.0, -2.0, -2.0]);
        // A second pass changes nothing
        assert_eq!(keep_land_102(&base, &mut surf), 0);
    }
}
