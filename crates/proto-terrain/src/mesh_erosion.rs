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
use planet_generators::bake::tile::{dequantise, quantise};
use planet_generators::global::read_elevation_c1;
use planet_generators::runoff::{discharge_weight, k5_erodibility, runoff_mm, K5_K_EXPONENT};
use planet_world_def::WorldDefinition;

use crate::base_cache::{load_or_eval_ref_base, local_dir, par_fill_f32};
use crate::control::{run_control, RunOutput, StageSurface};
use crate::params::{MeshLevelParams, Params};
use crate::regions::RegionDef;
use crate::voronoi::{site_frac, CompactVoronoi};

const LEVEL_TAG_814: u64 = 0x0814_0001;
const LEVEL_TAG_204: u64 = 0x0204_0002;
const LOCAL_PER_204: usize = 2; // 204 m cell = 2 x 2 local 102 m cells
const FINE204_PER_814: usize = 4; // 814 m cell = 4 x 4 cells of 204 m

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
fn load_or_eval_mesh_base(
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
    std::fs::create_dir_all(cache_dir).map_err(|e| format!("mkdir {}: {e}", cache_dir.display()))?;
    let mut raw = Vec::with_capacity(n * 4);
    for &v in &out {
        raw.extend_from_slice(&v.to_le_bytes());
    }
    std::fs::write(&path, raw).map_err(|e| format!("write {}: {e}", path.display()))?;
    Ok(out)
}

/// Priority flood on `mesh` returning `(filled, asc_order)` in deterministic global `(z, gx, gy)` order.
fn voronoi_priority_flood(mesh: &CompactVoronoi, z: &[f64], outlet: &[bool], eps: f64) -> (Vec<f64>, Vec<u32>) {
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
fn voronoi_steepest_receiver(mesh: &CompactVoronoi, filled: &[f64], outlet: &[bool]) -> Vec<i32> {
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
fn voronoi_exit_base(z: &[f64], order: &[u32], recv: &[i32], sea_level: f64) -> Vec<f64> {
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
/// + production `1e-3`/`2e-4` breach rule (E3) with optional fixed river beds & smooth floors (E4).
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

    for _round in 0..p.rounds {
        // 1. Priority flood + steepest receiver + E3 breach (production breach slope, never below exit)
        let (filled0, order0) = voronoi_priority_flood(mesh, z, outlet, eps);
        let recv0 = voronoi_steepest_receiver(mesh, &filled0, outlet);
        let exit_b = voronoi_exit_base(z, &order0, &recv0, sea_level);
        let z_round_start = z.to_vec();

        if p.breach_max_m > 0.0 {
            for &u32_id in order0.iter().rev() {
                let u = u32_id as usize;
                let r = recv0[u];
                if r < 0 {
                    continue;
                }
                let rv = r as usize;
                if outlet[rv] || fixed_bed[rv].is_some() {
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
        let (filled, order) = voronoi_priority_flood(mesh, z, outlet, eps);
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
            mesh.for_each_neighbor(u, |v, dist_m| {
                let df = fu - filled[v];
                if df > 0.0 {
                    let s = df / dist_m;
                    let w = libm::pow(s, p.mfd_p);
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
                let fu = filled[u];
                nbr_v.clear();
                nbr_w.clear();
                nbr_d.clear();
                let mut w_sum = 0.0f64;
                mesh.for_each_neighbor(u, |v, dist_m| {
                    let df = fu - filled[v];
                    if df > 0.0 {
                        let w = libm::pow(df / dist_m, p.mfd_p);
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
                    let zv = z[nbr_v[i]];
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
                z[u] = zn;
            }

            // 4. Ridge-preserving Voronoi hillslope diffusion (`diff_kappa`, suppressed on steep convex crests)
            if p.diff_kappa > 0.0 {
                z_diff.copy_from_slice(z);
                for u in 0..n {
                    if outlet[u] || fixed_bed[u].is_some() {
                        continue;
                    }
                    let zu = z[u];
                    let mut lap_num = 0.0f64;
                    let mut lap_den = 0.0f64;
                    let mut max_down_slope = 0.0f64;
                    let mut is_convex = true;
                    mesh.for_each_neighbor(u, |v, dist_m| {
                        let dv = z[v] - zu;
                        let inv_d = 1.0 / dist_m;
                        lap_num += dv * inv_d;
                        lap_den += inv_d;
                        if dv > 0.0 {
                            is_convex = false;
                        } else {
                            let s = (-dv) * inv_d;
                            if s > max_down_slope {
                                max_down_slope = s;
                            }
                        }
                    });
                    if lap_den <= 0.0 {
                        continue;
                    }
                    // Suppress diffusion smoothly on sharp convex ridges (`max_down_slope > ridge_slope`)
                    let ridge_atten = if is_convex && max_down_slope > p.ridge_slope {
                        let r = max_down_slope / p.ridge_slope;
                        1.0 / (1.0 + (r - 1.0) * (r - 1.0) * 6.0)
                    } else {
                        1.0
                    };
                    let mut zn = (zu + p.diff_kappa * ridge_atten * (lap_num / lap_den)).max(sea_level + eps);
                    if let Some(fl) = floor_z[u] {
                        if zn < fl {
                            let w = floor_w[u];
                            zn = zn + w * (fl - zn);
                        }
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
}

/// Complete 814 m coarse mesh solve that can be shared across multiple overlapping 204 m boxes (spec v3 2.11).
#[derive(Clone, Debug)]
pub struct Coarse814Result {
    pub mesh: CompactVoronoi,
    #[allow(dead_code)]
    pub base_z: Vec<f32>,
    #[allow(dead_code)]
    pub solved_z: Vec<f32>,
    pub delta_z: Vec<f32>,
    pub rivers_50km2: Vec<RiverEdge204>,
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
    );

    // Extract monotone strictly-non-rising fixed river edges (>= fixed_river_min_m2, default 50 km^2, E4)
    let mut bed = z.clone();
    // Enforce strict downstream monotonicity along river edges (topological descending pass)
    let (filled_post, order_post) = voronoi_priority_flood(&mesh, &z, &outlet, 1.0e-3);
    let _ = filled_post;
    for &u32_id in order_post.iter().rev() {
        let u = u32_id as usize;
        if outlet[u] || geo_area[u] < params.fixed_river_min_m2 {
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

    let mut rivers = Vec::new();
    for u in 0..n {
        if outlet[u] || geo_area[u] < params.fixed_river_min_m2 {
            continue;
        }
        let r = recv[u];
        if r < 0 {
            continue;
        }
        let rv = r as usize;
        let (ux, uy) = mesh.global_pos(u);
        let (vx, vy) = mesh.global_pos(rv);
        rivers.push(RiverEdge204 {
            x0: ux * FINE204_PER_814 as f64,
            y0: uy * FINE204_PER_814 as f64,
            z0: bed[u],
            x1: vx * FINE204_PER_814 as f64,
            y1: vy * FINE204_PER_814 as f64,
            z1: bed[rv],
        });
    }

    let solved_z: Vec<f32> = z.iter().map(|&v| v as f32).collect();
    let delta_z: Vec<f32> = solved_z.iter().zip(&base_z).map(|(&s, &b)| s - b).collect();

    Ok(Coarse814Result {
        mesh,
        base_z,
        solved_z,
        delta_z,
        rivers_50km2: rivers,
        elapsed_s: t0.elapsed().as_secs_f64(),
    })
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

    // Stage 2: Clean 102 m base (also compute stored 611 m base for B3 subtraction only)
    let t2 = Instant::now();
    let lattice = base_lattice(def, &spec, threads);
    let stored_base_fn = |d: Vec3| -> f64 {
        read_elevation_c1(&lattice, &TangentWarp, d)
            .map(f64::from)
            .unwrap_or_else(|e| panic!("stored base_lattice: {e}"))
    };
    let mut stored_base_l = vec![0.0f32; w * h];
    par_fill_f32(&mut stored_base_l, w, threads, &|p| stored_base_fn(local_dir(face, nloc, x0 + p % w, y0 + p / w)));
    stages.push(StageSurface {
        id: "02_base".into(),
        title: "2 BASE (102m FINE)".into(),
        z: ref_base.clone(),
        elapsed_s: t2.elapsed().as_secs_f64(),
    });

    // Stage 4: 814 m Voronoi mesh result read at 102 m via Wendland C2 MLS (R = 2.4 for display)
    let t4 = Instant::now();
    let mut s0_102 = vec![0.0f32; w * h];
    par_fill_f32(&mut s0_102, w, threads, &|p| {
        let lx = x0 + p % w;
        let ly = y0 + p / w;
        let qx = (lx as f64 + 0.5) / LOCAL_PER_REGIONAL as f64;
        let qy = (ly as f64 + 0.5) / LOCAL_PER_REGIONAL as f64;
        let dz = coarse.mesh.eval_mls(&coarse.delta_z, qx, qy, params.mls_r_204_to_102);
        f64::from(ref_base[p]) + dz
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
                    let dz_broad = coarse.mesh.eval_mls(&coarse.delta_z, qx814, qy814, r814);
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

    // Apply E4 fixed >=50 km^2 river beds and smooth near-river floor fade (full <= 306 m, fade -> 816 m)
    let mut fixed_bed: Vec<Option<f64>> = vec![None; n204];
    let mut floor_z: Vec<Option<f64>> = vec![None; n204];
    let mut floor_w: Vec<f64> = vec![0.0; n204];

    if params.switches.fixed_rivers {
        let full_c = params.river_floor_full_m / dx_204;
        let fade_c = params.river_floor_fade_m / dx_204;
        let core_c = 0.90; // ~184 m half-width: watertight chain on full-jitter 204 m Voronoi mesh
        let pad_c = libm::ceil(fade_c + 1.5) as isize;
        let mut best_d = vec![f64::INFINITY; n204];
        let mut best_bed = vec![f64::INFINITY; n204];

        for e in &coarse.rivers_50km2 {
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
        }

        for idx in 0..n204 {
            let d = best_d[idx];
            if d.is_finite() {
                let zb = best_bed[idx];
                if d <= core_c {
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
        }
    }

    let mut outlet204 = vec![false; n204];
    for y in 0..h_204 {
        for x in 0..w_204 {
            let i = y * w_204 + x;
            if x == 0 || y == 0 || x + 1 == w_204 || y + 1 == h_204 || z204[i] <= 0.0 || fixed_bed[i].is_some() {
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
    );

    let delta204: Vec<f32> = z204.iter().zip(&base204).map(|(&z, &b)| (z - f64::from(b)) as f32).collect();

    // Stage 5 & 8 (Approach C: NO K7! Read 204 m delta directly onto 102 m with Wendland C2 MLS R = 2.4, E7)
    let mut surf_102 = vec![0.0f32; w * h];
    let r204 = params.mls_r_204_to_102;
    par_fill_f32(&mut surf_102, w, threads, &|p| {
        let lx = x0 + p % w;
        let ly = y0 + p / w;
        let qx = (lx as f64 + 0.5) / LOCAL_PER_204 as f64;
        let qy = (ly as f64 + 0.5) / LOCAL_PER_204 as f64;
        let dz = mesh204.eval_mls(&delta204, qx, qy, r204);
        f64::from(ref_base[p]) + dz
    });
    let t5_s = t5.elapsed().as_secs_f64();

    stages.push(StageSurface {
        id: "05_mesh_204".into(),
        title: "5 MESH 204M (NO K7)".into(),
        z: surf_102.clone(),
        elapsed_s: t5_s,
    });

    // Stage 8: B3 storage (`L = quantise(surf_102 - B_611m)`, 0.25 m i16)
    let l_vs_stored: Vec<f32> = surf_102.iter().zip(&stored_base_l).map(|(&z, &b)| z - b).collect();
    let stored_l = dequantise(&quantise(&l_vs_stored));
    let final_bl: Vec<f32> = stored_base_l.iter().zip(&stored_l).map(|(&b, &l)| b + l).collect();
    stages.push(StageSurface {
        id: "08_final_bl".into(),
        title: "8 FINAL B+L (APP C)".into(),
        z: final_bl,
        elapsed_s: 0.0,
    });

    Ok(RunOutput {
        label: params.switches.label(),
        region,
        margin: params.margin,
        x0,
        y0,
        w,
        h,
        cell_m,
        stages,
        lake_mask_l: vec![0u8; w * h],
        lake_count: 0,
        total_s: t_chain.elapsed().as_secs_f64(),
    })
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
    let (ha, _, _, _, _, _, _) = crate::metrics::analyze_hydro(&oa_f64, ow, oh, cell_m, params);
    let (hb, _, _, _, _, _, _) = crate::metrics::analyze_hydro(&ob_f64, ow, oh, cell_m, params);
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
) -> Result<(Vec<BorderStats>, Vec<BorderVisual>), String> {
    let box_a = region;
    let box_b = RegionDef {
        name: region.name,
        i0: region.i0 + shift_reg,
        i1: region.i1 + shift_reg,
        ..region
    };
    let shift_l = shift_reg * LOCAL_PER_REGIONAL;
    let guard_l = 100usize; // ~10.2 km from edges (spec v3 G2: "agree from 10 km inside their edges")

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

    // 2. Mesh Approach C (independent 814 m windows + fixed >=50 km^2 beds)
    let mut mp = *params;
    mp.switches.fine_base = true;
    mp.switches.mesh_erosion = true;
    mp.switches.fixed_rivers = true;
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

    // 3. Mesh Approach C (ONE shared 814 m landmass/window + independent 204 m boxes with +13.1 km overlap & fixed >=50 km^2 sinks!)
    println!("  [G2 3/3] Mesh Approach C SHARED 814m landmass-domain + independent 204m boxes...");
    let ri0 = box_a.i0 - params.margin;
    let rj0 = box_a.j0 - params.margin;
    let rw = box_b.i1 + params.margin - ri0 + 1;
    let rh = box_a.j1 + params.margin - rj0 + 1;
    let shared_coarse = solve_coarse_814(inputs, region.seed, region.face, ri0, rj0, rw, rh, &mp, cache_dir)?;
    let ma_sh = run_fine_204_from_coarse(def, inputs, box_a, &shared_coarse, &mp, cache_dir)?;
    let mb_sh = run_fine_204_from_coarse(def, inputs, box_b, &shared_coarse, &mp, cache_dir)?;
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
    all_stats.push(ss);
    visuals.push(vs);

    Ok((all_stats, visuals))
}
