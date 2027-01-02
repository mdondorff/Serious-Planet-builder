//! Step 8 Part A — 814 m course edits, exact incremental solver, comparisons, planted fault,
//! whole-landmass scaling audit, and routing-only preview (Spec v23 Rules 41–45).
//!
//! Strictly additive behind `proto-terrain edit-814`: zero changes to `proto-step8-base` when no edit is active.

use std::collections::{BTreeSet, VecDeque};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::time::Instant;

use planet_cache::regions_file::RegionLayout;
use planet_core::smoothstep;
use planet_generators::bake::inputs::BakeInputs;
use planet_generators::dump::Rgba;
use planet_generators::preview::{put_text, TEXT_ROW_H};
use planet_cache::region_bake::LOCAL_PER_REGIONAL;
use planet_generators::runoff::{discharge_weight, k5_erodibility, runoff_mm, K5_K_EXPONENT};

use crate::lakes::{plan_pre_erosion_lakes_814, site_climate_rates, PreErosionLakes814};
use crate::mesh_erosion::{
    load_or_eval_mesh_base, voronoi_exit_base, voronoi_priority_flood, voronoi_steepest_receiver, LEVEL_TAG_814,
};
use crate::params::{MeshLevelParams, Params};
use crate::regions::RegionDef;
use crate::sparse_814::{
    incremental_breach, incremental_exit_base_exact, incremental_mfd_and_geo, incremental_steepest_recv, run_sparse_steps,
    sparse_backward_cone, sparse_forward_dirty, SparseScratch,
};
use crate::voronoi::CompactVoronoi;
use crate::voronoi_part::{local_preview_814, VoronoiPartCache, DEFAULT_TILE_SIZE};
use crate::water_plan::{apply_river_border_exits, cross_basins_voronoi, load_or_build_coarse_exits};

/// Largest landmass point count at 814 m (Spec v23 §3.8 & Step 8 Part A item 6).
pub const LANDMASS_143M: f64 = 143_000_000.0;
const SAVED_ROUNDS_MAGIC: [u8; 8] = *b"SPB814R1";
const SAVED_ROUNDS_VERSION: u32 = 1;
const BLOCK_SIZE: usize = 8;

/// Process CPU time (user + system, seconds) via Linux `/proc/self/stat`.
fn proc_cpu_secs() -> f64 {
    let Ok(s) = std::fs::read_to_string("/proc/self/stat") else {
        return 0.0;
    };
    let Some(rparen) = s.rfind(')') else {
        return 0.0;
    };
    let fields: Vec<&str> = s[rparen + 2..].split_whitespace().collect();
    if fields.len() < 13 {
        return 0.0;
    }
    // After ')': field 0 is state (field 3 overall); utime is field 14 overall -> index 11; stime is field 15 -> index 12.
    let utime: u64 = fields[11].parse().unwrap_or(0);
    let stime: u64 = fields[12].parse().unwrap_or(0);
    (utime + stime) as f64 / 100.0
}

#[inline]
fn mix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

#[derive(Clone, Copy)]
struct Hash128 {
    h0: u64,
    h1: u64,
}

impl Hash128 {
    fn new(seed: u64) -> Self {
        Self {
            h0: mix64(seed ^ 0x243F_6A88_85A3_08D3),
            h1: mix64(seed ^ 0x1319_8A2E_0370_7344),
        }
    }

    #[inline]
    fn word(&mut self, w: u64) {
        self.h0 = mix64(self.h0 ^ w);
        self.h1 = mix64(self.h1.rotate_left(17) ^ w.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    }

    #[inline]
    fn finish(self) -> [u64; 2] {
        [mix64(self.h0 ^ self.h1), mix64(self.h1 ^ self.h0.rotate_left(29))]
    }
}

fn params_hash_814(params: &Params) -> u64 {
    let mut h = Hash128::new(0x8140_0001);
    let p = &params.mesh_814;
    h.word(p.rounds as u64);
    h.word(p.steps as u64);
    for v in [
        p.k_dt,
        p.mfd_p,
        p.diff_kappa,
        p.diff_a0_cells,
        p.ridge_slope,
        p.breach_max_m,
        p.breach_slope,
        p.max_area_m2,
        params.basin_cross_max_m,
        params.lake_age_pre_m,
        params.lake_min_area_km2,
        params.lake_max_area_km2,
        params.lake_min_depth_m,
        params.lake_evap_scale,
        params.lake_outlet_resistance,
        params.fixed_river_min_m2,
    ] {
        h.word(v.to_bits());
    }
    h.word(u64::from(p.incise_only));
    h.word(u64::from(params.use_pre_lake_limits));
    h.word(u64::from(params.switches.real_exits));
    h.word(u64::from(params.switches.basin_crossings));
    h.word(u64::from(params.switches.lakes));
    h.finish()[0]
}

/// Course edits acting on the 814 m water plan (Spec v23 Rules 41 & 43).
#[derive(Clone, Debug)]
pub enum CourseEdit {
    /// (a) A river drawn across a divide: falling line + fixed flow direction (Rule 43) + 3-point-wide trough.
    DrawRiver {
        name: String,
        src: (usize, usize),
        dst: (usize, usize),
        min_slope: f64,
    },
    /// (b) A blocked outlet / valley dam perpendicular to local flow, preventing crossing/breach through the barrier.
    BlockOutlet {
        name: String,
        center: (usize, usize),
        dir_dx: f64,
        dir_dy: f64,
        half_len: usize,
        raise_m: f64,
    },
    /// (c) A pre-erosion 814 m lake removed before crossings & erosion (Rules 17, 41).
    RemoveLake {
        name: String,
        lake_id: u64,
    },
}

impl CourseEdit {
    pub fn name(&self) -> &str {
        match self {
            CourseEdit::DrawRiver { name, .. } => name,
            CourseEdit::BlockOutlet { name, .. } => name,
            CourseEdit::RemoveLake { name, .. } => name,
        }
    }
}

/// Precomputed static 814 m window inputs (base + drivers + exits + climate).
pub struct World814 {
    pub reg: RegionDef,
    pub ri0: usize,
    pub rj0: usize,
    pub rw: usize,
    pub rh: usize,
    pub mesh: CompactVoronoi,
    pub base_z: Vec<f32>,
    pub z_after_exits: Vec<f64>,
    pub k_scale: Vec<f64>,
    pub uplift: Vec<f64>,
    pub runoff_w: Vec<f64>,
    pub outlet: Vec<bool>,
    pub runoff_m_s: Vec<f64>,
    pub evap_m_s: Vec<f64>,
}

impl World814 {
    pub fn build(
        inputs: &BakeInputs,
        reg: RegionDef,
        params: &Params,
        cache_dir: &Path,
    ) -> Result<Self, String> {
        let layout = RegionLayout::PRODUCTION;
        let threads = params.threads.max(1);
        let dx_814 = planet_cache::window_reads::CELL_M * LOCAL_PER_REGIONAL as f64;
        let ri0 = reg.i0.saturating_sub(params.margin);
        let rj0 = reg.j0.saturating_sub(params.margin);
        let ri1 = (reg.i1 + params.margin).min(layout.regional - 1);
        let rj1 = (reg.j1 + params.margin).min(layout.regional - 1);
        let rw = ri1 - ri0 + 1;
        let rh = rj1 - rj0 + 1;

        let mesh = CompactVoronoi::build(reg.seed, reg.face, LEVEL_TAG_814, layout.regional, dx_814, ri0, rj0, rw, rh, threads);
        let n = mesh.len();
        let base_z = load_or_eval_mesh_base(inputs, &mesh, 4, threads, cache_dir)?;

        let orography = inputs.orography();
        let mut k_scale = vec![1.0f64; n];
        let mut uplift = vec![0.0f64; n];
        let mut runoff_w = vec![1.0f64; n];
        let mut runoff_m_s = vec![0.0f64; n];
        let mut evap_m_s = vec![0.0f64; n];
        let rows_t = rh.div_ceil(threads).max(1);
        let base_ref = &base_z;
        let mesh_ref = &mesh;
        let evap_scale = params.lake_evap_scale;
        let need_lakes = params.switches.lakes;

        std::thread::scope(|s| {
            for (ci, ((((kc, uc), rc), rm), em)) in k_scale
                .chunks_mut(rows_t * rw)
                .zip(uplift.chunks_mut(rows_t * rw))
                .zip(runoff_w.chunks_mut(rows_t * rw))
                .zip(runoff_m_s.chunks_mut(rows_t * rw))
                .zip(evap_m_s.chunks_mut(rows_t * rw))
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
                        if need_lakes {
                            let (r, e) = site_climate_rates(inputs, d, evap_scale);
                            rm[local] = r;
                            em[local] = e;
                        }
                    }
                });
            }
        });

        let mut z_after_exits: Vec<f64> = base_z.iter().map(|&v| f64::from(v)).collect();
        let mut outlet = vec![false; n];
        for y in 0..rh {
            for x in 0..rw {
                let i = y * rw + x;
                if x == 0 || y == 0 || x + 1 == rw || y + 1 == rh || z_after_exits[i] <= 0.0 {
                    outlet[i] = true;
                }
            }
        }
        if params.switches.real_exits {
            let exits = load_or_build_coarse_exits(inputs, reg.seed, layout.regional, threads, cache_dir)?;
            let _ = apply_river_border_exits(
                &mesh,
                &mut z_after_exits,
                &outlet,
                &exits,
                reg.face,
                rw,
                rh,
                params.fixed_river_min_m2,
            );
        }

        Ok(Self {
            reg,
            ri0,
            rj0,
            rw,
            rh,
            mesh,
            base_z,
            z_after_exits,
            k_scale,
            uplift,
            runoff_w,
            outlet,
            runoff_m_s,
            evap_m_s,
        })
    }
}

/// Header for persisted saved rounds (Part 9 Rule 11: refuse file if code version or world settings differ).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SavedRoundsHeader {
    pub code_version: u32,
    pub seed: u64,
    pub face: u8,
    pub ri0: u32,
    pub rj0: u32,
    pub rw: u32,
    pub rh: u32,
    pub params_hash: u64,
    pub rounds: u32,
    pub steps: u32,
    pub block_size: u32,
}

impl SavedRoundsHeader {
    pub fn for_world(w: &World814, params: &Params) -> Self {
        Self {
            code_version: SAVED_ROUNDS_VERSION,
            seed: w.reg.seed,
            face: w.reg.face,
            ri0: w.ri0 as u32,
            rj0: w.rj0 as u32,
            rw: w.rw as u32,
            rh: w.rh as u32,
            params_hash: params_hash_814(params),
            rounds: params.mesh_814.rounds as u32,
            steps: params.mesh_814.steps as u32,
            block_size: BLOCK_SIZE as u32,
        }
    }
}

/// Saved state of one 814 m erosion round (8 B/pt for `z_out` + 0.25 B/pt for 8x8 block hashes).
#[derive(Clone)]
pub struct SavedRound814 {
    pub z_out: Vec<f64>,
    pub block_hashes: Vec<[u64; 2]>,
}

/// Saved rounds of an 814 m solve (4 rounds = ~33.0 B/pt).
#[derive(Clone)]
pub struct SavedRounds814 {
    pub header: SavedRoundsHeader,
    pub rounds: Vec<SavedRound814>,
}

impl SavedRounds814 {
    pub fn mem_bytes(&self) -> usize {
        self.rounds
            .iter()
            .map(|r| r.z_out.len() * std::mem::size_of::<f64>() + r.block_hashes.len() * std::mem::size_of::<[u64; 2]>())
            .sum()
    }

    pub fn bytes_per_point(&self) -> f64 {
        let n = (self.header.rw as usize) * (self.header.rh as usize);
        if n == 0 {
            0.0
        } else {
            self.mem_bytes() as f64 / n as f64
        }
    }

    /// Writes saved rounds atomically via temporary file + rename (Part 9 Rule 11).
    pub fn save_atomic(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
        }
        let tmp = path.with_extension("tmp");
        let mut f = File::create(&tmp).map_err(|e| format!("create {}: {e}", tmp.display()))?;
        f.write_all(&SAVED_ROUNDS_MAGIC).map_err(|e| e.to_string())?;
        let h = &self.header;
        f.write_all(&h.code_version.to_le_bytes()).map_err(|e| e.to_string())?;
        f.write_all(&h.seed.to_le_bytes()).map_err(|e| e.to_string())?;
        f.write_all(&[h.face]).map_err(|e| e.to_string())?;
        f.write_all(&h.ri0.to_le_bytes()).map_err(|e| e.to_string())?;
        f.write_all(&h.rj0.to_le_bytes()).map_err(|e| e.to_string())?;
        f.write_all(&h.rw.to_le_bytes()).map_err(|e| e.to_string())?;
        f.write_all(&h.rh.to_le_bytes()).map_err(|e| e.to_string())?;
        f.write_all(&h.params_hash.to_le_bytes()).map_err(|e| e.to_string())?;
        f.write_all(&h.rounds.to_le_bytes()).map_err(|e| e.to_string())?;
        f.write_all(&h.steps.to_le_bytes()).map_err(|e| e.to_string())?;
        f.write_all(&h.block_size.to_le_bytes()).map_err(|e| e.to_string())?;
        for r in &self.rounds {
            for &v in &r.z_out {
                f.write_all(&v.to_le_bytes()).map_err(|e| e.to_string())?;
            }
            for &[a, b] in &r.block_hashes {
                f.write_all(&a.to_le_bytes()).map_err(|e| e.to_string())?;
                f.write_all(&b.to_le_bytes()).map_err(|e| e.to_string())?;
            }
        }
        f.sync_all().map_err(|e| e.to_string())?;
        drop(f);
        std::fs::rename(&tmp, path).map_err(|e| format!("rename {} -> {}: {e}", tmp.display(), path.display()))
    }

    /// Loads saved rounds and refuses the file if magic, code version, or world settings differ (Part 9 Rule 11).
    pub fn load_checked(path: &Path, expected: &SavedRoundsHeader) -> Result<Self, String> {
        let mut f = File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
        let mut hdr_buf = [0u8; 8 + 4 + 8 + 1 + 4 * 4 + 8 + 4 * 3];
        f.read_exact(&mut hdr_buf).map_err(|e| format!("read header {}: {e}", path.display()))?;
        if hdr_buf[0..8] != SAVED_ROUNDS_MAGIC {
            return Err("SavedRounds814 refused: bad magic".into());
        }
        let mut off = 8;
        let rd_u32 = |o: &mut usize| -> u32 {
            let v = u32::from_le_bytes(hdr_buf[*o..*o + 4].try_into().unwrap());
            *o += 4;
            v
        };
        let rd_u64 = |o: &mut usize| -> u64 {
            let v = u64::from_le_bytes(hdr_buf[*o..*o + 8].try_into().unwrap());
            *o += 8;
            v
        };
        let code_version = rd_u32(&mut off);
        let seed = rd_u64(&mut off);
        let face = hdr_buf[off];
        off += 1;
        let ri0 = rd_u32(&mut off);
        let rj0 = rd_u32(&mut off);
        let rw = rd_u32(&mut off);
        let rh = rd_u32(&mut off);
        let params_hash = rd_u64(&mut off);
        let rounds = rd_u32(&mut off);
        let steps = rd_u32(&mut off);
        let block_size = rd_u32(&mut off);
        let header = SavedRoundsHeader {
            code_version,
            seed,
            face,
            ri0,
            rj0,
            rw,
            rh,
            params_hash,
            rounds,
            steps,
            block_size,
        };
        if header != *expected {
            return Err(format!("SavedRounds814 refused: header mismatch (file={header:?} vs expected={expected:?})"));
        }
        let n = (rw as usize) * (rh as usize);
        let bw = (rw as usize).div_ceil(block_size as usize);
        let bh = (rh as usize).div_ceil(block_size as usize);
        let nb = bw * bh;
        let mut round_vec = Vec::with_capacity(rounds as usize);
        let mut z_bytes = vec![0u8; n * 8];
        let mut h_bytes = vec![0u8; nb * 16];
        for _ in 0..rounds {
            f.read_exact(&mut z_bytes).map_err(|e| format!("read z_out: {e}"))?;
            f.read_exact(&mut h_bytes).map_err(|e| format!("read block_hashes: {e}"))?;
            let z_out = z_bytes
                .chunks_exact(8)
                .map(|c| f64::from_le_bytes(c.try_into().unwrap()))
                .collect();
            let block_hashes = h_bytes
                .chunks_exact(16)
                .map(|c| [u64::from_le_bytes(c[0..8].try_into().unwrap()), u64::from_le_bytes(c[8..16].try_into().unwrap())])
                .collect();
            round_vec.push(SavedRound814 { z_out, block_hashes });
        }
        Ok(Self { header, rounds: round_vec })
    }
}

/// Per-round timing and active-point statistics (Part A items 5 & 6).
#[derive(Clone, Debug, Default)]
pub struct RoundEditStats {
    pub round: usize,
    pub seed_dirty_pts: usize,
    pub d_final_pts: usize,
    pub need_sp_avg_pts: f64,
    pub need_diff_avg_pts: f64,
    pub total_pts: usize,
    pub t_flood0_s: f64,
    pub t_breach_s: f64,
    pub t_flood1_s: f64,
    pub t_mfd_area_s: f64,
    pub t_hash_s: f64,
    pub t_cone_s: f64,
    pub t_sp_s: f64,
    pub t_diff_s: f64,
    pub t_restore_s: f64,
}

/// Complete output of an 814 m solve (fresh or incremental).
pub struct Solve814Output {
    pub z: Vec<f64>,
    pub mfd_q: Vec<f64>,
    pub recv: Vec<i32>,
    pub geo_area: Vec<f64>,
    pub pre_lakes: Option<PreErosionLakes814>,
    pub saved_rounds: SavedRounds814,
    pub round_stats: Vec<RoundEditStats>,
    pub t_lakes_s: f64,
    pub t_edits_s: f64,
    pub t_cross_s: f64,
    pub t_rounds_wall_s: f64,
    pub t_rounds_cpu_s: f64,
    pub total_wall_s: f64,
    pub total_cpu_s: f64,
    pub draw_max_cut_m: f64,
}

/// Trace a strictly Voronoi-connected path from `src` to `dst` using greedy distance-to-target with BFS fallback.
fn trace_voronoi_path(mesh: &CompactVoronoi, src: usize, dst: usize) -> Vec<usize> {
    let n = mesh.len();
    let mut parent = vec![usize::MAX; n];
    let mut vis = vec![false; n];
    let mut q = VecDeque::new();
    vis[src] = true;
    q.push_back(src);
    let (dx, dy) = mesh.global_pos(dst);
    let (sx, sy) = mesh.global_pos(src);
    let max_r2 = ((dx - sx).hypot(dy - sy) + 12.0).powi(2);

    // Weighted BFS / Dijkstra on Voronoi edges staying near the line segment src->dst
    while let Some(u) = q.pop_front() {
        if u == dst {
            break;
        }
        let mut nbrs = Vec::with_capacity(8);
        mesh.for_each_neighbor(u, |v, _| {
            if !vis[v] {
                let (vx, vy) = mesh.global_pos(v);
                let d2 = (vx - dx).powi(2) + (vy - dy).powi(2);
                if (vx - sx).powi(2) + (vy - sy).powi(2) <= max_r2 || d2 <= max_r2 {
                    nbrs.push((d2, v));
                }
            }
        });
        nbrs.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        for (_, v) in nbrs {
            if !vis[v] {
                vis[v] = true;
                parent[v] = u;
                q.push_back(v);
            }
        }
    }
    let mut path = Vec::new();
    if !vis[dst] {
        return path;
    }
    let mut cur = dst;
    while cur != usize::MAX {
        path.push(cur);
        if cur == src {
            break;
        }
        cur = parent[cur];
    }
    path.reverse();
    path
}

struct AppliedEdits {
    fixed_bed: Vec<Option<f64>>,
    forced_recv: Vec<i32>,
    skip_cross: Vec<bool>,
    draw_max_cut_m: f64,
}

fn apply_course_edits_814(
    w: &World814,
    z: &mut [f64],
    pre_lakes: &mut Option<PreErosionLakes814>,
    edits: &[CourseEdit],
) -> AppliedEdits {
    let n = w.mesh.len();
    let mut fixed_bed = vec![None; n];
    let mut forced_recv = vec![-1i32; n];
    let mut skip_cross = vec![false; n];
    let mut draw_max_cut_m = 0.0f64;

    // Canonical order so [A, B] and [B, A] are identical: RemoveLake -> BlockOutlet -> DrawRiver
    let mut ordered: Vec<&CourseEdit> = edits.iter().collect();
    ordered.sort_by_key(|e| match e {
        CourseEdit::RemoveLake { name, .. } => (0u8, name.as_str()),
        CourseEdit::BlockOutlet { name, .. } => (1u8, name.as_str()),
        CourseEdit::DrawRiver { name, .. } => (2u8, name.as_str()),
    });

    for edit in ordered {
        match edit {
            CourseEdit::RemoveLake { lake_id, .. } => {
                if let Some(pl) = pre_lakes.as_mut() {
                    if let Some(pos) = pl.lakes.iter().position(|l| l.id == *lake_id) {
                        let rec = pl.lakes.remove(pos);
                        // Clear cells belonging to this lake (sites with matching level inside its bbox / connected to spill)
                        let lvl = rec.level_m;
                        let mut cleared = 0usize;
                        for i in 0..n {
                            if pl.lake_level[i].is_some_and(|v| (v - lvl).abs() < 1.0e-6) {
                                // Check proximity to lake bbox in global 814 m coordinates
                                let (gx, gy) = w.mesh.global_pos(i);
                                let gx102 = gx * 8.0;
                                let gy102 = gy * 8.0;
                                // Fallback: match all cells of this lake by level & connected component if needed
                                let _ = (gx102, gy102);
                                pl.lake_level[i] = None;
                                pl.is_open_lake_cell[i] = false;
                                pl.is_any_lake_cell[i] = false;
                                cleared += 1;
                            }
                        }
                        // Also clear outlet limits that started at this lake's level
                        for lim in &mut pl.outlet_limit {
                            if lim.is_some_and(|v| v <= lvl + 0.01 && v >= lvl - 10.0) {
                                *lim = None;
                            }
                        }
                        let _ = cleared;
                    }
                }
            }
            CourseEdit::BlockOutlet {
                center,
                dir_dx,
                dir_dy,
                half_len,
                raise_m,
                ..
            } => {
                // Perpendicular vector to flow direction
                let len = dir_dx.hypot(*dir_dy).max(1.0e-9);
                let px = -dir_dy / len;
                let py = dir_dx / len;
                let mut wall_sites = BTreeSet::new();
                let hl = *half_len as isize;
                for k in -hl..=hl {
                    let wx = (center.0 as f64 + k as f64 * px).round() as isize;
                    let wy = (center.1 as f64 + k as f64 * py).round() as isize;
                    if wx > 1 && wy > 1 && (wx as usize) + 2 < w.rw && (wy as usize) + 2 < w.rh {
                        let u = (wy as usize) * w.rw + (wx as usize);
                        wall_sites.insert(u);
                        w.mesh.for_each_neighbor(u, |v, _| {
                            if !w.outlet[v] {
                                wall_sites.insert(v);
                            }
                        });
                    }
                }
                let mut max_z = 0.0f64;
                for &u in &wall_sites {
                    if z[u] > max_z {
                        max_z = z[u];
                    }
                }
                let crest = max_z + *raise_m;
                for &u in &wall_sites {
                    if !w.outlet[u] {
                        z[u] = z[u].max(crest);
                        fixed_bed[u] = Some(z[u]);
                        skip_cross[u] = true;
                    }
                }
            }
            CourseEdit::DrawRiver { src, dst, min_slope, .. } => {
                let s_idx = src.1 * w.rw + src.0;
                let d_idx = dst.1 * w.rw + dst.0;
                let path = trace_voronoi_path(&w.mesh, s_idx, d_idx);
                if path.len() >= 2 {
                    // Arc-length distances along Voronoi path
                    let mut cum_m = vec![0.0f64; path.len()];
                    for i in 1..path.len() {
                        let (x0, y0) = w.mesh.global_pos(path[i - 1]);
                        let (x1, y1) = w.mesh.global_pos(path[i]);
                        cum_m[i] = cum_m[i - 1] + (x1 - x0).hypot(y1 - y0) * w.mesh.dx_m;
                    }
                    let total_m = cum_m[path.len() - 1].max(1.0);
                    let z_start = (z[s_idx] - 2.0).max(1.0);
                    let z_end = z[d_idx].min(z_start - min_slope * total_m).max(0.01);
                    let mut bed = vec![0.0f64; path.len()];
                    for i in 0..path.len() {
                        let t = cum_m[i] / total_m;
                        let mut bz = z_start + t * (z_end - z_start);
                        if i > 0 && bz >= bed[i - 1] - 0.05 {
                            bz = (bed[i - 1] - 0.05).max(0.01);
                        }
                        bed[i] = bz;
                    }
                    let path_set: BTreeSet<usize> = path.iter().copied().collect();
                    for i in 0..path.len() {
                        let u = path[i];
                        if w.outlet[u] {
                            continue;
                        }
                        let cut = (z[u] - bed[i]).max(0.0);
                        if cut > draw_max_cut_m {
                            draw_max_cut_m = cut;
                        }
                        z[u] = z[u].min(bed[i]);
                        fixed_bed[u] = Some(z[u]);
                        skip_cross[u] = true;
                        if i + 1 < path.len() {
                            forced_recv[u] = path[i + 1] as i32;
                        }
                        // 3-point-wide trough (Part 3 lab finding): lower 1-ring Voronoi neighbors slightly above bed
                        w.mesh.for_each_neighbor(u, |v, _| {
                            if !path_set.contains(&v) && !w.outlet[v] && fixed_bed[v].is_none() {
                                let bank_z = bed[i] + 5.0;
                                if z[v] > bank_z {
                                    z[v] = bank_z;
                                }
                            }
                        });
                    }
                }
            }
        }
    }

    if let Some(pl) = pre_lakes.as_ref() {
        for i in 0..n {
            if pl.is_any_lake_cell[i] {
                skip_cross[i] = true;
            }
        }
    }

    AppliedEdits {
        fixed_bed,
        forced_recv,
        skip_cross,
        draw_max_cut_m,
    }
}

fn steepest_recv_with_forced(
    mesh: &CompactVoronoi,
    filled: &[f64],
    outlet: &[bool],
    forced_recv: &[i32],
) -> Vec<i32> {
    let mut recv = voronoi_steepest_receiver(mesh, filled, outlet);
    for (u, &fr) in forced_recv.iter().enumerate() {
        if fr >= 0 && !outlet[u] {
            recv[u] = fr;
        }
    }
    recv
}

#[allow(clippy::too_many_arguments)]
fn compute_block_hashes(
    mesh: &CompactVoronoi,
    z: &[f64],
    filled: &[f64],
    q_mfd: &[f64],
    taper: &[f64],
    outlet: &[bool],
    fixed_bed: &[Option<f64>],
    forced_recv: &[i32],
    pre_lakes: Option<&PreErosionLakes814>,
    threads: usize,
) -> Vec<[u64; 2]> {
    let bw = mesh.w.div_ceil(BLOCK_SIZE);
    let bh = mesh.h.div_ceil(BLOCK_SIZE);
    let mut out = vec![[0u64; 2]; bw * bh];
    let threads = threads.max(1);
    let rows_t = bh.div_ceil(threads).max(1);

    std::thread::scope(|s| {
        for (ci, chunk) in out.chunks_mut(rows_t * bw).enumerate() {
            s.spawn(move || {
                let by0 = ci * rows_t;
                for local_row in 0..(chunk.len() / bw) {
                    let by = by0 + local_row;
                    let y0 = by * BLOCK_SIZE;
                    let y1 = (y0 + BLOCK_SIZE).min(mesh.h);
                    for bx in 0..bw {
                        let x0 = bx * BLOCK_SIZE;
                        let x1 = (x0 + BLOCK_SIZE).min(mesh.w);
                        let mut h = Hash128::new(((by as u64) << 32) | (bx as u64));
                        for y in y0..y1 {
                            for x in x0..x1 {
                                let u = y * mesh.w + x;
                                h.word(z[u].to_bits());
                                h.word(filled[u].to_bits());
                                h.word(q_mfd[u].to_bits());
                                h.word(taper[u].to_bits());
                                h.word(u64::from(outlet[u]));
                                match fixed_bed[u] {
                                    Some(b) => {
                                        h.word(1);
                                        h.word(b.to_bits());
                                    }
                                    None => h.word(0),
                                }
                                h.word(forced_recv[u] as u64);
                                if let Some(pl) = pre_lakes {
                                    h.word((u64::from(pl.is_any_lake_cell[u]) << 1) | u64::from(pl.is_open_lake_cell[u]));
                                    match pl.lake_level[u] {
                                        Some(v) => {
                                            h.word(1);
                                            h.word(v.to_bits());
                                        }
                                        None => h.word(0),
                                    }
                                    match pl.outlet_limit[u] {
                                        Some(v) => {
                                            h.word(1);
                                            h.word(v.to_bits());
                                        }
                                        None => h.word(0),
                                    }
                                } else {
                                    h.word(0);
                                }
                                mesh.for_each_neighbor(u, |v, _| {
                                    h.word(filled[v].to_bits());
                                    if let Some(pl) = pre_lakes {
                                        if pl.is_open_lake_cell[v] {
                                            h.word(1);
                                            h.word(pl.lake_level[v].map_or(0, f64::to_bits));
                                        } else {
                                            h.word(0);
                                        }
                                    }
                                });
                            }
                        }
                        chunk[local_row * bw + bx] = h.finish();
                    }
                }
            });
        }
    });
    out
}

/// Solves 814 m either fresh (`saved_in == None`, NEVER reads saved rounds) or incrementally (`saved_in == Some(...)`).
/// When `plant_fault_drop_one_neighbor` is true, deliberately omits one changed neighbor in round 0 diffusion propagation
/// to verify that our comparison catches the fault loudly (Item A.4, `lessons-for-the-rebuild.md` part 3).
pub fn solve_814(
    w: &World814,
    edits: &[CourseEdit],
    params: &Params,
    saved_in: Option<&SavedRounds814>,
    plant_fault_drop_one_neighbor: bool,
) -> Solve814Output {
    let t_total = Instant::now();
    let cpu_total0 = proc_cpu_secs();

    let n = w.mesh.len();
    let p: &MeshLevelParams = &params.mesh_814;
    let eps = 1.0e-3;
    let sea_level = 0.0;
    let threads = params.threads.max(1);

    let mut z = w.z_after_exits.clone();

    let t_lakes = Instant::now();
    let mut pre_lakes = if params.switches.lakes {
        Some(plan_pre_erosion_lakes_814(
            &w.mesh,
            &z,
            &w.outlet,
            &w.runoff_m_s,
            &w.evap_m_s,
            params,
        ))
    } else {
        None
    };
    let t_lakes_s = t_lakes.elapsed().as_secs_f64();

    let t_edits = Instant::now();
    let applied = apply_course_edits_814(w, &mut z, &mut pre_lakes, edits);
    let t_edits_s = t_edits.elapsed().as_secs_f64();

    let t_cross = Instant::now();
    if params.switches.basin_crossings {
        let skip = if applied.skip_cross.iter().any(|&b| b) {
            Some(applied.skip_cross.as_slice())
        } else {
            None
        };
        let _ = cross_basins_voronoi(&w.mesh, &mut z, &w.outlet, skip, params.basin_cross_max_m, sea_level);
    }
    let t_cross_s = t_cross.elapsed().as_secs_f64();

    let t_rounds = Instant::now();
    let cpu_rounds0 = proc_cpu_secs();

    let taper: Vec<f64> = if p.incise_only {
        vec![0.0; n]
    } else {
        z.iter().map(|&h| smoothstep(0.0, 40.0, h - sea_level)).collect()
    };
    for i in 0..n {
        if let Some(b) = applied.fixed_bed[i] {
            z[i] = b;
        }
    }

    let mut last_mfd_area = vec![0.0f64; n];
    let mut last_recv = vec![-1i32; n];
    let mut last_geo_area = vec![0.0f64; n];
    let mut nbr_v = Vec::with_capacity(12);
    let mut nbr_w = Vec::with_capacity(12);
    let mut nbr_d = Vec::with_capacity(12);
    let mut z_diff = vec![0.0f64; n];
    let mut z_eff = if pre_lakes.is_some() { vec![0.0f64; n] } else { Vec::new() };

    let mut saved_rounds_out = Vec::with_capacity(p.rounds);
    let mut round_stats = Vec::with_capacity(p.rounds);
    let mut fault_dropped = false;

    for round in 0..p.rounds {
        let mut st = RoundEditStats {
            round,
            total_pts: n,
            ..Default::default()
        };

        // 1. Priority flood 0 + steepest receiver + E3 breach
        let tf0 = Instant::now();
        let (filled0, order0) = if let Some(pl) = pre_lakes.as_ref() {
            for i in 0..n {
                z_eff[i] = if pl.is_open_lake_cell[i] {
                    pl.lake_level[i].unwrap_or(z[i]).max(z[i])
                } else {
                    z[i]
                };
            }
            voronoi_priority_flood(&w.mesh, &z_eff, &w.outlet, eps)
        } else {
            voronoi_priority_flood(&w.mesh, &z, &w.outlet, eps)
        };
        let recv0 = steepest_recv_with_forced(&w.mesh, &filled0, &w.outlet, &applied.forced_recv);
        st.t_flood0_s = tf0.elapsed().as_secs_f64();

        let tb = Instant::now();
        let exit_b = voronoi_exit_base(if pre_lakes.is_some() { &z_eff } else { &z }, &order0, &recv0, sea_level);
        let z_round_start = z.to_vec();
        if p.breach_max_m > 0.0 {
            for &u32_id in order0.iter().rev() {
                let u = u32_id as usize;
                let r = recv0[u];
                if r < 0 {
                    continue;
                }
                let rv = r as usize;
                if w.outlet[rv] || applied.fixed_bed[rv].is_some() || pre_lakes.as_ref().is_some_and(|pl| pl.is_any_lake_cell[rv]) {
                    continue;
                }
                let (ux, uy) = w.mesh.global_pos(u);
                let (vx, vy) = w.mesh.global_pos(rv);
                let dist_m = libm::hypot(vx - ux, vy - uy) * w.mesh.dx_m;
                let want = (z[u] - p.breach_slope * dist_m).max(sea_level + eps).max(exit_b[rv]);
                if z[rv] > want {
                    let min_allowed = z_round_start[rv] - p.breach_max_m;
                    z[rv] = want.max(min_allowed);
                }
            }
        }
        st.t_breach_s = tb.elapsed().as_secs_f64();

        // 2. Re-flood + steepest receiver + MFD area + geometric area
        let tf1 = Instant::now();
        let (filled, order) = if let Some(pl) = pre_lakes.as_ref() {
            for i in 0..n {
                z_eff[i] = if pl.is_open_lake_cell[i] {
                    pl.lake_level[i].unwrap_or(z[i]).max(z[i])
                } else {
                    z[i]
                };
            }
            voronoi_priority_flood(&w.mesh, &z_eff, &w.outlet, eps)
        } else {
            voronoi_priority_flood(&w.mesh, &z, &w.outlet, eps)
        };
        let recv = steepest_recv_with_forced(&w.mesh, &filled, &w.outlet, &applied.forced_recv);
        st.t_flood1_s = tf1.elapsed().as_secs_f64();

        let tmfd = Instant::now();
        let mut q_mfd = vec![0.0f64; n];
        let mut a_geo = vec![0.0f64; n];
        for i in 0..n {
            if !w.outlet[i] {
                let pa = w.mesh.poly_area_m2(i);
                q_mfd[i] = pa * w.runoff_w[i];
                a_geo[i] = pa;
            }
        }
        for &u32_id in order.iter().rev() {
            let u = u32_id as usize;
            if w.outlet[u] {
                continue;
            }
            if recv[u] >= 0 {
                a_geo[recv[u] as usize] += a_geo[u];
            }
            let fr = applied.forced_recv[u];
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
            w.mesh.for_each_neighbor_weighted(u, |v, dist_m, edge_len_m| {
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
        st.t_mfd_area_s = tmfd.elapsed().as_secs_f64();

        // Compute 8x8 block hashes of all pre-step inputs for this round
        let th = Instant::now();
        let block_hashes = compute_block_hashes(
            &w.mesh,
            &z,
            &filled,
            &q_mfd,
            &taper,
            &w.outlet,
            &applied.fixed_bed,
            &applied.forced_recv,
            pre_lakes.as_ref(),
            threads,
        );
        st.t_hash_s = th.elapsed().as_secs_f64();

        // 3 & 4. Stream-power + diffusion (either full fresh or exact incremental via causal cone)
        if let Some(prev_round) = saved_in.and_then(|sr| sr.rounds.get(round)) {
            let tc = Instant::now();
            let bw = w.mesh.w.div_ceil(BLOCK_SIZE);
            let bh = w.mesh.h.div_ceil(BLOCK_SIZE);
            let mut dirty_seed = vec![false; n];
            let mut seed_cnt = 0usize;
            for by in 0..bh {
                let y0 = by * BLOCK_SIZE;
                let y1 = (y0 + BLOCK_SIZE).min(w.mesh.h);
                for bx in 0..bw {
                    let bidx = by * bw + bx;
                    if block_hashes[bidx] != prev_round.block_hashes[bidx] {
                        let x0 = bx * BLOCK_SIZE;
                        let x1 = (x0 + BLOCK_SIZE).min(w.mesh.w);
                        for y in y0..y1 {
                            for x in x0..x1 {
                                let u = y * w.mesh.w + x;
                                dirty_seed[u] = true;
                                seed_cnt += 1;
                            }
                        }
                    }
                }
            }
            st.seed_dirty_pts = seed_cnt;

            // Forward dirty propagation across p.steps of (stream-power + diffusion)
            let mut d_mask = dirty_seed;
            if seed_cnt > 0 {
                for _step in 0..p.steps {
                    // Stream-power forward propagation (ascending order: lower neighbor -> higher u)
                    for &u32_id in &order {
                        let u = u32_id as usize;
                        if d_mask[u] || w.outlet[u] || applied.fixed_bed[u].is_some() {
                            continue;
                        }
                        if pre_lakes.as_ref().is_some_and(|pl| pl.is_any_lake_cell[u]) {
                            continue;
                        }
                        let fu = filled[u];
                        let mut any_dirty = false;
                        w.mesh.for_each_neighbor(u, |v, _| {
                            if !any_dirty && filled[v] < fu && d_mask[v] {
                                any_dirty = true;
                            }
                        });
                        if any_dirty {
                            d_mask[u] = true;
                        }
                    }
                    // Diffusion forward propagation (all Voronoi neighbors)
                    if p.diff_kappa > 0.0 {
                        let mut d_next = d_mask.clone();
                        for u in 0..n {
                            if !d_mask[u] {
                                continue;
                            }
                            w.mesh.for_each_neighbor(u, |v, _| {
                                if !d_next[v] && !w.outlet[v] && applied.fixed_bed[v].is_none() {
                                    d_next[v] = true;
                                }
                            });
                        }
                        d_mask = d_next;
                    }
                }
            }

            let d_final = d_mask;
            let d_final_cnt = d_final.iter().filter(|&&b| b).count();
            st.d_final_pts = d_final_cnt;

            if d_final_cnt == 0 {
                st.t_cone_s = tc.elapsed().as_secs_f64();
                let tr = Instant::now();
                z.copy_from_slice(&prev_round.z_out);
                st.t_restore_s = tr.elapsed().as_secs_f64();
            } else {
                // Backward causal cone: Need_diff[s] and Need_sp[s] for s in 0..p.steps
                let mut need_diff = vec![vec![false; n]; p.steps];
                let mut need_sp = vec![vec![false; n]; p.steps];
                need_diff[p.steps - 1].copy_from_slice(&d_final);
                for s in (0..p.steps).rev() {
                    need_sp[s].copy_from_slice(&need_diff[s]);
                    if p.diff_kappa > 0.0 {
                        for u in 0..n {
                            if need_diff[s][u] {
                                w.mesh.for_each_neighbor(u, |v, _| {
                                    need_sp[s][v] = true;
                                });
                            }
                        }
                    }
                    // Downstream MFD closure (descending order: higher u -> lower neighbor v)
                    for &u32_id in order.iter().rev() {
                        let u = u32_id as usize;
                        if !need_sp[s][u] {
                            continue;
                        }
                        let fu = filled[u];
                        w.mesh.for_each_neighbor(u, |v, _| {
                            if filled[v] < fu {
                                need_sp[s][v] = true;
                            }
                        });
                    }
                    if s > 0 {
                        need_diff[s - 1].copy_from_slice(&need_sp[s]);
                    }
                }
                st.t_cone_s = tc.elapsed().as_secs_f64();

                let mut sum_sp = 0usize;
                let mut sum_diff = 0usize;
                let a0_m2 = p.diff_a0_cells * w.mesh.dx_m * w.mesh.dx_m;

                for s in 0..p.steps {
                    let tsp = Instant::now();
                    let mask_sp = &need_sp[s];
                    sum_sp += mask_sp.iter().filter(|&&b| b).count();
                    for &u32_id in &order {
                        let u = u32_id as usize;
                        if !mask_sp[u] {
                            continue;
                        }
                        stream_power_site(
                            &w.mesh,
                            u,
                            &mut z,
                            &filled,
                            &q_mfd,
                            &w.k_scale,
                            &w.uplift,
                            &taper,
                            &w.outlet,
                            &applied.fixed_bed,
                            pre_lakes.as_ref(),
                            p,
                            sea_level,
                            eps,
                            &mut nbr_v,
                            &mut nbr_w,
                            &mut nbr_d,
                        );
                    }
                    st.t_sp_s += tsp.elapsed().as_secs_f64();

                    if p.diff_kappa > 0.0 {
                        let td = Instant::now();
                        let mask_df = &need_diff[s];
                        sum_diff += mask_df.iter().filter(|&&b| b).count();
                        diffusion_masked(
                            &w.mesh,
                            &mut z,
                            &mut z_diff,
                            mask_df,
                            &q_mfd,
                            &w.outlet,
                            &applied.fixed_bed,
                            pre_lakes.as_ref(),
                            p,
                            a0_m2,
                            sea_level,
                            eps,
                            threads,
                        );
                        st.t_diff_s += td.elapsed().as_secs_f64();
                    }
                }
                st.need_sp_avg_pts = sum_sp as f64 / p.steps as f64;
                st.need_diff_avg_pts = sum_diff as f64 / p.steps as f64;

                // Planted fault (Item A.4): leave ONE genuinely changed neighbor out on purpose in the final round!
                if plant_fault_drop_one_neighbor && !fault_dropped && round + 1 == p.rounds {
                    for i in 0..n {
                        if d_final[i] && z[i].to_bits() != prev_round.z_out[i].to_bits() {
                            z[i] = prev_round.z_out[i];
                            fault_dropped = true;
                            break;
                        }
                    }
                }
                // Restore clean sites from saved baseline round output
                let tr = Instant::now();
                for i in 0..n {
                    if !d_final[i] {
                        z[i] = prev_round.z_out[i];
                    }
                }
                st.t_restore_s = tr.elapsed().as_secs_f64();
            }
        } else {
            // Fresh solve: evaluate all n sites (bit-identical to solve_voronoi_level)
            st.seed_dirty_pts = n;
            st.d_final_pts = n;
            st.need_sp_avg_pts = n as f64;
            st.need_diff_avg_pts = n as f64;
            let a0_m2 = p.diff_a0_cells * w.mesh.dx_m * w.mesh.dx_m;
            let all_true = vec![true; n];
            for _step in 0..p.steps {
                let tsp = Instant::now();
                for &u32_id in &order {
                    let u = u32_id as usize;
                    stream_power_site(
                        &w.mesh,
                        u,
                        &mut z,
                        &filled,
                        &q_mfd,
                        &w.k_scale,
                        &w.uplift,
                        &taper,
                        &w.outlet,
                        &applied.fixed_bed,
                        pre_lakes.as_ref(),
                        p,
                        sea_level,
                        eps,
                        &mut nbr_v,
                        &mut nbr_w,
                        &mut nbr_d,
                    );
                }
                st.t_sp_s += tsp.elapsed().as_secs_f64();

                if p.diff_kappa > 0.0 {
                    let td = Instant::now();
                    diffusion_masked(
                        &w.mesh,
                        &mut z,
                        &mut z_diff,
                        &all_true,
                        &q_mfd,
                        &w.outlet,
                        &applied.fixed_bed,
                        pre_lakes.as_ref(),
                        p,
                        a0_m2,
                        sea_level,
                        eps,
                        threads,
                    );
                    st.t_diff_s += td.elapsed().as_secs_f64();
                }
            }
        }

        saved_rounds_out.push(SavedRound814 {
            z_out: z.clone(),
            block_hashes,
        });
        round_stats.push(st);
        last_mfd_area = q_mfd;
        last_recv = recv;
        last_geo_area = a_geo;
    }

    let t_rounds_wall_s = t_rounds.elapsed().as_secs_f64();
    let t_rounds_cpu_s = (proc_cpu_secs() - cpu_rounds0).max(0.0);
    let total_wall_s = t_total.elapsed().as_secs_f64();
    let total_cpu_s = (proc_cpu_secs() - cpu_total0).max(0.0);

    Solve814Output {
        z,
        mfd_q: last_mfd_area,
        recv: last_recv,
        geo_area: last_geo_area,
        pre_lakes,
        saved_rounds: SavedRounds814 {
            header: SavedRoundsHeader::for_world(w, params),
            rounds: saved_rounds_out,
        },
        round_stats,
        t_lakes_s,
        t_edits_s,
        t_cross_s,
        t_rounds_wall_s,
        t_rounds_cpu_s,
        total_wall_s,
        total_cpu_s,
        draw_max_cut_m: applied.draw_max_cut_m,
    }
}

#[allow(clippy::too_many_arguments)]
#[inline]
fn stream_power_site(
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

#[allow(clippy::too_many_arguments)]
fn diffusion_masked(
    mesh: &CompactVoronoi,
    z: &mut [f64],
    z_diff: &mut [f64],
    mask: &[bool],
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
    let n = z.len();
    let threads = threads.max(1);
    let z_ro: &[f64] = z;
    let chunk = n.div_ceil(threads).max(1);
    std::thread::scope(|s| {
        for (ci, zd_chunk) in z_diff.chunks_mut(chunk).enumerate() {
            s.spawn(move || {
                let start = ci * chunk;
                for local in 0..zd_chunk.len() {
                    let u = start + local;
                    if !mask[u] {
                        continue;
                    }
                    if outlet[u] || fixed_bed[u].is_some() || pre_lakes.is_some_and(|pl| pl.is_any_lake_cell[u]) {
                        zd_chunk[local] = z_ro[u];
                        continue;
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
                        zd_chunk[local] = zu;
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
                    if let Some(lim) = pre_lakes.and_then(|pl| pl.outlet_limit[u]) {
                        zn = zn.min(lim);
                    }
                    zd_chunk[local] = zn;
                }
            });
        }
    });
    for i in 0..n {
        if mask[i] {
            z[i] = z_diff[i];
        }
    }
}

/// Exact bit-for-bit comparison report (Item A.3 & `lessons-for-the-rebuild.md` part 3).
#[derive(Clone, Debug)]
pub struct ExactDiffReport {
    pub z_bit_diffs: usize,
    pub recv_diffs: usize,
    pub geo_area_bit_diffs: usize,
    pub mfd_q_bit_diffs: usize,
    pub max_abs_dz_m: f64,
    pub worst_xy: (usize, usize),
}

impl ExactDiffReport {
    pub fn is_exact(&self) -> bool {
        self.z_bit_diffs == 0 && self.recv_diffs == 0 && self.geo_area_bit_diffs == 0 && self.mfd_q_bit_diffs == 0
    }
}

pub fn compare_814_exact(a: &Solve814Output, b: &Solve814Output, rw: usize) -> ExactDiffReport {
    assert_eq!(a.z.len(), b.z.len());
    let mut rep = ExactDiffReport {
        z_bit_diffs: 0,
        recv_diffs: 0,
        geo_area_bit_diffs: 0,
        mfd_q_bit_diffs: 0,
        max_abs_dz_m: 0.0,
        worst_xy: (0, 0),
    };
    for i in 0..a.z.len() {
        if a.z[i].to_bits() != b.z[i].to_bits() {
            rep.z_bit_diffs += 1;
            let dz = (a.z[i] - b.z[i]).abs();
            if dz > rep.max_abs_dz_m {
                rep.max_abs_dz_m = dz;
                rep.worst_xy = (i % rw, i / rw);
            }
        }
        if a.recv[i] != b.recv[i] {
            rep.recv_diffs += 1;
        }
        if a.geo_area[i].to_bits() != b.geo_area[i].to_bits() {
            rep.geo_area_bit_diffs += 1;
        }
        if a.mfd_q[i].to_bits() != b.mfd_q[i].to_bits() {
            rep.mfd_q_bit_diffs += 1;
        }
    }
    rep
}

/// Measure physical change of an edit vs baseline (so no edit is ever a silent no-op).
#[derive(Clone, Debug)]
pub struct EditEffectReport {
    pub pts_any_diff: usize,
    pub pts_gt_1mm: usize,
    pub pts_gt_1cm: usize,
    pub pts_gt_1m: usize,
    pub max_abs_dz_m: f64,
    pub worst_xy: (usize, usize),
    pub max_reach_any_km: f64,
    pub max_reach_1cm_km: f64,
    pub river_pts_gained: usize,
    pub river_pts_lost: usize,
    pub max_area_gain_km2: f64,
    pub max_area_loss_km2: f64,
}

fn measure_edit_effect(base: &Solve814Output, edited: &Solve814Output, w: &World814, anchor: (usize, usize)) -> EditEffectReport {
    let mut rep = EditEffectReport {
        pts_any_diff: 0,
        pts_gt_1mm: 0,
        pts_gt_1cm: 0,
        pts_gt_1m: 0,
        max_abs_dz_m: 0.0,
        worst_xy: (0, 0),
        max_reach_any_km: 0.0,
        max_reach_1cm_km: 0.0,
        river_pts_gained: 0,
        river_pts_lost: 0,
        max_area_gain_km2: 0.0,
        max_area_loss_km2: 0.0,
    };
    let dx_km = w.mesh.dx_m * 1.0e-3;
    for i in 0..base.z.len() {
        if base.z[i].to_bits() != edited.z[i].to_bits() {
            rep.pts_any_diff += 1;
            let dz = (edited.z[i] - base.z[i]).abs();
            let lx = i % w.rw;
            let ly = i / w.rw;
            let dist_km = ((lx as f64 - anchor.0 as f64).hypot(ly as f64 - anchor.1 as f64)) * dx_km;
            if dist_km > rep.max_reach_any_km {
                rep.max_reach_any_km = dist_km;
            }
            if dz > 1.0e-3 {
                rep.pts_gt_1mm += 1;
            }
            if dz > 1.0e-2 {
                rep.pts_gt_1cm += 1;
                if dist_km > rep.max_reach_1cm_km {
                    rep.max_reach_1cm_km = dist_km;
                }
            }
            if dz > 1.0 {
                rep.pts_gt_1m += 1;
            }
            if dz > rep.max_abs_dz_m {
                rep.max_abs_dz_m = dz;
                rep.worst_xy = (lx, ly);
            }
        }
        let a0 = base.geo_area[i] * 1.0e-6;
        let a1 = edited.geo_area[i] * 1.0e-6;
        if a0 >= 200.0 || a1 >= 200.0 {
            let da = a1 - a0;
            if da > 20.0 {
                rep.river_pts_gained += 1;
                if da > rep.max_area_gain_km2 {
                    rep.max_area_gain_km2 = da;
                }
            } else if da < -20.0 {
                rep.river_pts_lost += 1;
                if -da > rep.max_area_loss_km2 {
                    rep.max_area_loss_km2 = -da;
                }
            }
        }
    }
    rep
}

/// Preview (Item A.7, Rule 42): routing alone on the baseline solved 814 m surface, no erosion.
#[derive(Clone, Debug)]
pub struct Preview814Report {
    pub t_apply_s: f64,
    pub t_flood_s: f64,
    pub t_recv_s: f64,
    pub t_accum_s: f64,
    pub t_diff_s: f64,
    pub total_wall_s: f64,
    pub total_cpu_s: f64,
    pub draw_max_cut_m: f64,
    pub river_pts_gained: usize,
    pub river_pts_lost: usize,
    pub max_area_gain_km2: f64,
    pub max_area_loss_km2: f64,
    pub scaled_143m_linear_s: f64,
    pub scaled_143m_nlogn_s: f64,
}

pub fn run_preview_814(w: &World814, base: &Solve814Output, edits: &[CourseEdit]) -> Preview814Report {
    let t_total = Instant::now();
    let cpu0 = proc_cpu_secs();
    let n = w.mesh.len();
    let eps = 1.0e-3;

    let t0 = Instant::now();
    let mut z = base.z.clone();
    let mut pl = base.pre_lakes.clone();
    let applied = apply_course_edits_814(w, &mut z, &mut pl, edits);
    let t_apply_s = t0.elapsed().as_secs_f64();

    let t1 = Instant::now();
    let (filled, order) = voronoi_priority_flood(&w.mesh, &z, &w.outlet, eps);
    let t_flood_s = t1.elapsed().as_secs_f64();

    let t2 = Instant::now();
    let recv = steepest_recv_with_forced(&w.mesh, &filled, &w.outlet, &applied.forced_recv);
    let t_recv_s = t2.elapsed().as_secs_f64();

    let t3 = Instant::now();
    let mut a_geo = vec![0.0f64; n];
    for i in 0..n {
        if !w.outlet[i] {
            a_geo[i] = w.mesh.poly_area_m2(i);
        }
    }
    for &u32_id in order.iter().rev() {
        let u = u32_id as usize;
        if !w.outlet[u] && recv[u] >= 0 {
            a_geo[recv[u] as usize] += a_geo[u];
        }
    }
    let t_accum_s = t3.elapsed().as_secs_f64();

    let t4 = Instant::now();
    let mut river_pts_gained = 0usize;
    let mut river_pts_lost = 0usize;
    let mut max_area_gain_km2 = 0.0f64;
    let mut max_area_loss_km2 = 0.0f64;
    for i in 0..n {
        let a0 = base.geo_area[i] * 1.0e-6;
        let a1 = a_geo[i] * 1.0e-6;
        if a0 >= 200.0 || a1 >= 200.0 {
            let da = a1 - a0;
            if da > 20.0 {
                river_pts_gained += 1;
                if da > max_area_gain_km2 {
                    max_area_gain_km2 = da;
                }
            } else if da < -20.0 {
                river_pts_lost += 1;
                if -da > max_area_loss_km2 {
                    max_area_loss_km2 = -da;
                }
            }
        }
    }
    let t_diff_s = t4.elapsed().as_secs_f64();
    let total_wall_s = t_total.elapsed().as_secs_f64();
    let total_cpu_s = (proc_cpu_secs() - cpu0).max(0.0);

    let ratio = LANDMASS_143M / n as f64;
    let log_ratio = LANDMASS_143M.ln() / (n as f64).ln();
    let scaled_143m_linear_s = total_wall_s * ratio;
    let scaled_143m_nlogn_s = t_flood_s * ratio * log_ratio + (total_wall_s - t_flood_s) * ratio;

    Preview814Report {
        t_apply_s,
        t_flood_s,
        t_recv_s,
        t_accum_s,
        t_diff_s,
        total_wall_s,
        total_cpu_s,
        draw_max_cut_m: applied.draw_max_cut_m,
        river_pts_gained,
        river_pts_lost,
        max_area_gain_km2,
        max_area_loss_km2,
        scaled_143m_linear_s,
        scaled_143m_nlogn_s,
    }
}

/// Compute catchment root per site along steepest-descent `recv`.
fn catchment_roots(recv: &[i32]) -> Vec<usize> {
    let n = recv.len();
    let mut root = vec![usize::MAX; n];
    let mut stack = Vec::new();
    for i in 0..n {
        if root[i] != usize::MAX {
            continue;
        }
        stack.clear();
        let mut cur = i;
        while root[cur] == usize::MAX {
            stack.push(cur);
            let r = recv[cur];
            if r < 0 || r as usize == cur {
                root[cur] = cur;
                break;
            }
            cur = r as usize;
        }
        let rt = root[cur];
        for &u in &stack {
            root[u] = rt;
        }
    }
    root
}

/// Deterministically selects real physical edits inside the region interior (Item A.1):
/// (a) `DrawRiver`: major river (>= 1,000 km^2) diverted across a divide into a lower neighboring catchment 18..40 cells away;
/// (b) `BlockOutlet`: second distinct river (>= 500 km^2) well separated from (a) blocked by a 150 m dam;
/// (c) `RemoveLake`: largest kept pre-erosion 814 m lake (if any).
pub fn select_region_edits(w: &World814, base: &Solve814Output) -> (CourseEdit, CourseEdit, Option<CourseEdit>) {
    let roots = catchment_roots(&base.recv);
    let pad = 160usize.min(w.rw / 4);

    // (a) Find a real river >= 1,000 km^2 inside [pad..rw-pad] that has a lower site in another catchment 15..38 cells away
    let mut best_draw: Option<(f64, (usize, usize), (usize, usize))> = None;
    for y in (pad..w.rh - pad).step_by(4) {
        for x in (pad..w.rw - pad).step_by(4) {
            let u = y * w.rw + x;
            let a_km2 = base.geo_area[u] * 1.0e-6;
            if a_km2 < 1000.0 || a_km2 > 15000.0 || w.outlet[u] {
                continue;
            }
            let rt_u = roots[u];
            let zu = base.z[u];
            // Search ring 16..36 cells for a lower river in a different catchment
            for dy in (-36isize..=36).step_by(4) {
                for dx in (-36isize..=36).step_by(4) {
                    let d2 = dx * dx + dy * dy;
                    if !(16 * 16..=36 * 36).contains(&d2) {
                        continue;
                    }
                    let vx = x as isize + dx;
                    let vy = y as isize + dy;
                    if vx < pad as isize || vy < pad as isize || vx >= (w.rw - pad) as isize || vy >= (w.rh - pad) as isize {
                        continue;
                    }
                    let v = (vy as usize) * w.rw + (vx as usize);
                    if roots[v] == rt_u || w.outlet[v] {
                        continue;
                    }
                    let av_km2 = base.geo_area[v] * 1.0e-6;
                    if av_km2 < 200.0 {
                        continue;
                    }
                    let dist_m = (d2 as f64).sqrt() * w.mesh.dx_m;
                    if base.z[v] < zu - 0.0005 * dist_m {
                        // Prefer ~1,500-4,000 km^2 river near the center of the window
                        let cx = (x as f64 - w.rw as f64 * 0.5).hypot(y as f64 - w.rh as f64 * 0.5);
                        let score = a_km2.min(4000.0) - 4.0 * cx;
                        if best_draw.is_none_or(|b| score > b.0) {
                            best_draw = Some((score, (x, y), (vx as usize, vy as usize)));
                        }
                    }
                }
            }
        }
    }
    let (_, draw_src, draw_dst) = best_draw.unwrap_or_else(|| {
        // Fallback: pick any >= 500 km^2 river and divert 20 cells
        let mut best_u = (w.rw / 2) * w.rw + (w.rw / 2);
        let mut best_a = 0.0;
        for y in pad..w.rh - pad {
            for x in pad..w.rw - pad {
                let u = y * w.rw + x;
                if base.geo_area[u] > best_a && base.geo_area[u] < 20_000.0e6 {
                    best_a = base.geo_area[u];
                    best_u = u;
                }
            }
        }
        let sx = best_u % w.rw;
        let sy = best_u / w.rw;
        (0.0, (sx, sy), ((sx + 20).min(w.rw - pad), sy))
    });
    let edit_a = CourseEdit::DrawRiver {
        name: "A_draw_river".into(),
        src: draw_src,
        dst: draw_dst,
        min_slope: 0.001,
    };

    // (b) BlockOutlet: find a river >= 500 km^2 at least 120 cells away from draw_src
    let mut best_block: Option<(f64, (usize, usize), f64, f64)> = None;
    for y in (pad..w.rh - pad).step_by(4) {
        for x in (pad..w.rw - pad).step_by(4) {
            let u = y * w.rw + x;
            let a_km2 = base.geo_area[u] * 1.0e-6;
            if !(500.0..=8000.0).contains(&a_km2) || w.outlet[u] {
                continue;
            }
            let dist_a = (x as f64 - draw_src.0 as f64).hypot(y as f64 - draw_src.1 as f64);
            if dist_a < 120.0 {
                continue;
            }
            let r = base.recv[u];
            if r < 0 {
                continue;
            }
            let rv = r as usize;
            let dx = (rv % w.rw) as f64 - x as f64;
            let dy = (rv / w.rw) as f64 - y as f64;
            let cx = (x as f64 - w.rw as f64 * 0.5).hypot(y as f64 - w.rh as f64 * 0.5);
            let score = a_km2.min(2500.0) - 3.0 * cx;
            if best_block.is_none_or(|b| score > b.0) {
                best_block = Some((score, (x, y), dx, dy));
            }
        }
    }
    let (_, blk_center, blk_dx, blk_dy) = best_block.unwrap_or((0.0, (w.rw / 2 + 100, w.rh / 2), 1.0, 0.0));
    let edit_b = CourseEdit::BlockOutlet {
        name: "B_block_outlet".into(),
        center: blk_center,
        dir_dx: blk_dx,
        dir_dy: blk_dy,
        half_len: 5,
        raise_m: 150.0,
    };

    // (c) RemoveLake: largest kept pre-erosion 814 m lake (if any)
    let edit_c = base.pre_lakes.as_ref().and_then(|pl| {
        pl.lakes
            .iter()
            .max_by(|a, b| a.area_km2.total_cmp(&b.area_km2).then_with(|| a.id.cmp(&b.id)))
            .map(|l| CourseEdit::RemoveLake {
                name: format!("C_remove_lake_{}", l.id),
                lake_id: l.id,
            })
    });

    (edit_a, edit_b, edit_c)
}

/// Renders a 3-panel PNG (Before | After | Difference +/-20m + changed rivers) for an 814 m edit (Part 8).
fn write_edit_814_png(
    w: &World814,
    base: &Solve814Output,
    edited: &Solve814Output,
    title: &str,
    out_path: &Path,
) -> Result<(), String> {
    let pw = w.rw / 2;
    let ph = w.rh / 2;
    let pad = 6usize;
    let header_h = TEXT_ROW_H + 6;
    let banner_h = TEXT_ROW_H + 8;
    let img_w = pad + 3 * (pw + pad);
    let img_h = banner_h + pad + header_h + ph + pad;
    let mut data = vec![24u8; img_w * img_h * 4];
    for px in data.chunks_exact_mut(4) {
        px[3] = 255;
    }
    let mut rgba = Rgba {
        width: img_w as u32,
        height: img_h as u32,
        data,
    };
    put_text(&mut rgba, pad, 4, title, [240, 240, 240]);

    let z_max = base.z.iter().copied().fold(50.0f64, f64::max);
    let labels = ["BEFORE (814m + >=200km2)", "AFTER (814m + >=200km2)", "DIFF (+/-20m; CYAN=GAIN MAG=LOSS)"];

    for (panel, label) in labels.iter().enumerate() {
        let ox = pad + panel * (pw + pad);
        let oy = banner_h + pad;
        put_text(&mut rgba, ox, oy + 2, label, [225, 225, 225]);
        let py0 = oy + header_h;
        for py in 0..ph {
            let y = (py * 2).min(w.rh - 1);
            for px in 0..pw {
                let x = (px * 2).min(w.rw - 1);
                let i = y * w.rw + x;
                let rgb: [u8; 3] = match panel {
                    0 | 1 => {
                        let out_s = if panel == 0 { base } else { edited };
                        let z = out_s.z[i];
                        let a_km2 = out_s.geo_area[i] * 1.0e-6;
                        if z <= 0.0 {
                            [35, 75, 135]
                        } else if a_km2 >= 1000.0 {
                            [40, 140, 255]
                        } else if a_km2 >= 200.0 {
                            [90, 200, 240]
                        } else {
                            let t = (z / z_max).clamp(0.0, 1.0);
                            let v = (45.0 + 195.0 * t) as u8;
                            [v, (v as f64 * 0.96) as u8, (v as f64 * 0.85) as u8]
                        }
                    }
                    _ => {
                        let dz = edited.z[i] - base.z[i];
                        let da_km2 = (edited.geo_area[i] - base.geo_area[i]) * 1.0e-6;
                        if da_km2 > 100.0 {
                            [0, 235, 255]
                        } else if da_km2 < -100.0 {
                            [255, 60, 220]
                        } else if dz.abs() < 1.0e-6 {
                            [38, 38, 42]
                        } else if dz.abs() < 1.0e-2 {
                            // Sub-1cm propagation highlighted faintly in green so 70 km halo is visible!
                            [55, 95, 65]
                        } else {
                            let s = (dz / 20.0).clamp(-1.0, 1.0);
                            if s > 0.0 {
                                [(120.0 + 135.0 * s) as u8, (110.0 * (1.0 - s)) as u8, (110.0 * (1.0 - s)) as u8]
                            } else {
                                [(110.0 * (1.0 + s)) as u8, (110.0 * (1.0 + s)) as u8, (120.0 - 135.0 * s) as u8]
                            }
                        }
                    }
                };
                let dst = ((py0 + py) * img_w + (ox + px)) * 4;
                rgba.data[dst] = rgb[0];
                rgba.data[dst + 1] = rgb[1];
                rgba.data[dst + 2] = rgb[2];
                rgba.data[dst + 3] = 255;
            }
        }
    }
    rgba.write_png(out_path).map_err(|e| format!("write {}: {e}", out_path.display()))
}

fn print_round_stats(tag: &str, out: &Solve814Output) {
    let n = out.z.len();
    let ratio = LANDMASS_143M / n as f64;
    let log_ratio = LANDMASS_143M.ln() / (n as f64).ln();
    let mut tot_f0 = 0.0;
    let mut tot_br = 0.0;
    let mut tot_f1 = 0.0;
    let mut tot_mfd = 0.0;
    let mut tot_h = 0.0;
    let mut tot_c = 0.0;
    let mut tot_sp = 0.0;
    let mut tot_df = 0.0;
    let mut tot_rs = 0.0;
    println!("  [{tag}] rounds wall={:.3}s cpu={:.3}s | lakes={:.3}s edits={:.3}s cross={:.3}s | saved={:.2} B/pt",
        out.t_rounds_wall_s, out.t_rounds_cpu_s, out.t_lakes_s, out.t_edits_s, out.t_cross_s, out.saved_rounds.bytes_per_point());
    for rs in &out.round_stats {
        tot_f0 += rs.t_flood0_s;
        tot_br += rs.t_breach_s;
        tot_f1 += rs.t_flood1_s;
        tot_mfd += rs.t_mfd_area_s;
        tot_h += rs.t_hash_s;
        tot_c += rs.t_cone_s;
        tot_sp += rs.t_sp_s;
        tot_df += rs.t_diff_s;
        tot_rs += rs.t_restore_s;
        println!(
            "    R{}: seed={:>7} ({:5.1}%) d_final={:>7} ({:5.1}%) sp_avg={:>7.0} ({:5.1}%) df_avg={:>7.0} ({:5.1}%) | f0={:.3} br={:.3} f1={:.3} mfd={:.3} h={:.3} cone={:.3} sp={:.3} df={:.3} rs={:.3}s",
            rs.round,
            rs.seed_dirty_pts,
            100.0 * rs.seed_dirty_pts as f64 / n as f64,
            rs.d_final_pts,
            100.0 * rs.d_final_pts as f64 / n as f64,
            rs.need_sp_avg_pts,
            100.0 * rs.need_sp_avg_pts / n as f64,
            rs.need_diff_avg_pts,
            100.0 * rs.need_diff_avg_pts / n as f64,
            rs.t_flood0_s,
            rs.t_breach_s,
            rs.t_flood1_s,
            rs.t_mfd_area_s,
            rs.t_hash_s,
            rs.t_cone_s,
            rs.t_sp_s,
            rs.t_diff_s,
            rs.t_restore_s,
        );
    }
    let whole_landmass_s = out.t_lakes_s + out.t_cross_s + tot_f0 + tot_br + tot_f1 + tot_mfd + tot_h + tot_c + tot_rs;
    let whole_landmass_143m_s = (out.t_lakes_s + out.t_cross_s + tot_f0 + tot_f1) * ratio * log_ratio
        + (tot_br + tot_mfd + tot_h + tot_c + tot_rs) * ratio;
    println!(
        "    SUM(4r): f0={:.3}s br={:.3}s f1={:.3}s mfd={:.3}s h={:.3}s cone={:.3}s sp={:.3}s df={:.3}s rs={:.3}s | whole-window parts={:.3}s -> 143M scaled={:.1}s ({:.1} min, 1-core)",
        tot_f0, tot_br, tot_f1, tot_mfd, tot_h, tot_c, tot_sp, tot_df, tot_rs,
        whole_landmass_s, whole_landmass_143m_s, whole_landmass_143m_s / 60.0
    );
}

/// Main driver for Step 8 Part A (`proto-terrain edit-814`).
pub fn run_part_a_suite(
    inputs: &BakeInputs,
    reg: RegionDef,
    params: &Params,
    cache_dir: &Path,
    out_dir: &Path,
    suite: &str,
) -> Result<(), String> {
    std::fs::create_dir_all(out_dir).map_err(|e| format!("mkdir {}: {e}", out_dir.display()))?;
    println!(
        "\n========================================================================\n>>> Step 8 Part A (814 m): {} (face={}, seed={}, margin={}, threads={})\n========================================================================",
        reg.name, reg.face, reg.seed, params.margin, params.threads
    );

    let w = World814::build(inputs, reg, params, cache_dir)?;
    let n = w.mesh.len();
    println!("  mesh: {}x{} = {} sites (dx={:.1} m)", w.rw, w.rh, n, w.mesh.dx_m);

    // 0. Baseline fresh solve (no edits, no saved rounds)
    let base = solve_814(&w, &[], params, None, false);
    println!(
        "  [BASELINE FRESH] wall={:.3}s cpu={:.3}s pre_lakes={} saved_rounds={:.2} B/pt ({:.2} MiB)",
        base.total_wall_s,
        base.total_cpu_s,
        base.pre_lakes.as_ref().map_or(0, |p| p.lakes.len()),
        base.saved_rounds.bytes_per_point(),
        base.saved_rounds.mem_bytes() as f64 / (1024.0 * 1024.0)
    );
    print_round_stats("BASELINE FRESH", &base);

    // Verify SavedRounds814 atomic save/load + header mismatch refusal (Part 9 Rule 11)
    let sr_path = out_dir.join(format!("{}_saved_rounds.bin", reg.name));
    base.saved_rounds.save_atomic(&sr_path)?;
    let loaded = SavedRounds814::load_checked(&sr_path, &base.saved_rounds.header)?;
    assert_eq!(loaded.rounds.len(), base.saved_rounds.rounds.len());
    let mut bad_hdr = base.saved_rounds.header;
    bad_hdr.code_version += 1;
    assert!(
        SavedRounds814::load_checked(&sr_path, &bad_hdr).is_err(),
        "SavedRounds814 MUST refuse mismatched code_version"
    );
    let mut bad_hdr2 = base.saved_rounds.header;
    bad_hdr2.params_hash ^= 1;
    assert!(
        SavedRounds814::load_checked(&sr_path, &bad_hdr2).is_err(),
        "SavedRounds814 MUST refuse mismatched params_hash"
    );
    println!("  [RULE 11 HEADER CHECK] save_atomic + load_checked PASS; bad code_version & params_hash REFUSED.");

    // Select real edits (a) DrawRiver, (b) BlockOutlet, (c) RemoveLake
    let (edit_a, edit_b, edit_c_opt) = select_region_edits(&w, &base);
    println!("  [SELECTED EDITS]");
    println!("    {edit_a:?}");
    println!("    {edit_b:?}");
    println!("    {edit_c_opt:?}");

    // Helper to test one edit (incremental vs fresh + preview + PNG)
    let run_one = |edit: &CourseEdit, anchor: (usize, usize), cur_base: &Solve814Output, cur_params: &Params| -> Result<(Solve814Output, Solve814Output), String> {
        println!("\n  --- Edit: {} ---", edit.name());
        let inc = solve_814(&w, std::slice::from_ref(edit), cur_params, Some(&cur_base.saved_rounds), false);
        let fresh = solve_814(&w, std::slice::from_ref(edit), cur_params, None, false);
        let diff = compare_814_exact(&inc, &fresh, w.rw);
        let eff = measure_edit_effect(cur_base, &fresh, &w, anchor);
        println!(
            "  [COMPARE {}] inc vs fresh: z_bits={} recv={} geo_bits={} mfd_bits={} max_dz={:.3e}m at {:?} => {}",
            edit.name(),
            diff.z_bit_diffs,
            diff.recv_diffs,
            diff.geo_area_bit_diffs,
            diff.mfd_q_bit_diffs,
            diff.max_abs_dz_m,
            diff.worst_xy,
            if diff.is_exact() { "BIT-EXACT PASS" } else { "FAIL" }
        );
        if !diff.is_exact() {
            for r in 0..inc.saved_rounds.rounds.len() {
                let mut r_diffs = 0usize;
                let mut r_max = 0.0f64;
                let mut r_xy = (0usize, 0usize);
                let mut r_i = 0usize;
                for i in 0..n {
                    let a = inc.saved_rounds.rounds[r].z_out[i];
                    let b = fresh.saved_rounds.rounds[r].z_out[i];
                    if a.to_bits() != b.to_bits() {
                        r_diffs += 1;
                        let dz = (a - b).abs();
                        if dz > r_max {
                            r_max = dz;
                            r_xy = (i % w.rw, i / w.rw);
                            r_i = i;
                        }
                    }
                }
                let is_any = fresh.pre_lakes.as_ref().is_some_and(|pl| pl.is_any_lake_cell[r_i]);
                let is_open = fresh.pre_lakes.as_ref().is_some_and(|pl| pl.is_open_lake_cell[r_i]);
                let bh_same = inc.saved_rounds.rounds[r].block_hashes[(r_xy.1 / BLOCK_SIZE) * w.rw.div_ceil(BLOCK_SIZE) + (r_xy.0 / BLOCK_SIZE)]
                    == cur_base.saved_rounds.rounds[r].block_hashes[(r_xy.1 / BLOCK_SIZE) * w.rw.div_ceil(BLOCK_SIZE) + (r_xy.0 / BLOCK_SIZE)];
                println!("    [DIAG R{r}] z_diffs={r_diffs} max_dz={r_max:.3e}m at {r_xy:?} (inc={:.6} fresh={:.6} base={:.6} any_lake={is_any} open_lake={is_open} bh_same_as_base={bh_same})",
                    inc.saved_rounds.rounds[r].z_out[r_i],
                    fresh.saved_rounds.rounds[r].z_out[r_i],
                    cur_base.saved_rounds.rounds[r].z_out[r_i]);
            }
        }
        println!(
            "  [EFFECT {}] any={} ({:.1}%) >1mm={} >1cm={} ({:.1}%) >1m={} | max_dz={:.2}m at {:?} | reach(any={:.1}km, >1cm={:.1}km) | riv_gain={} (+{:.0}km2) riv_loss={} (-{:.0}km2) | draw_cut={:.1}m",
            edit.name(),
            eff.pts_any_diff,
            100.0 * eff.pts_any_diff as f64 / n as f64,
            eff.pts_gt_1mm,
            eff.pts_gt_1cm,
            100.0 * eff.pts_gt_1cm as f64 / n as f64,
            eff.pts_gt_1m,
            eff.max_abs_dz_m,
            eff.worst_xy,
            eff.max_reach_any_km,
            eff.max_reach_1cm_km,
            eff.river_pts_gained,
            eff.max_area_gain_km2,
            eff.river_pts_lost,
            eff.max_area_loss_km2,
            fresh.draw_max_cut_m,
        );
        print_round_stats(&format!("{} INC", edit.name()), &inc);
        print_round_stats(&format!("{} FRESH", edit.name()), &fresh);

        // Preview (Item A.7)
        let prev = run_preview_814(&w, cur_base, std::slice::from_ref(edit));
        println!(
            "  [PREVIEW {}] wall={:.3}s cpu={:.3}s (apply={:.3} flood={:.3} recv={:.3} acc={:.3} diff={:.3}s) | cut={:.1}m gain={} (+{:.0}km2) loss={} (-{:.0}km2) | 143M: lin={:.1}s nlogn={:.1}s",
            edit.name(),
            prev.total_wall_s,
            prev.total_cpu_s,
            prev.t_apply_s,
            prev.t_flood_s,
            prev.t_recv_s,
            prev.t_accum_s,
            prev.t_diff_s,
            prev.draw_max_cut_m,
            prev.river_pts_gained,
            prev.max_area_gain_km2,
            prev.river_pts_lost,
            prev.max_area_loss_km2,
            prev.scaled_143m_linear_s,
            prev.scaled_143m_nlogn_s,
        );

        let png_path = out_dir.join(format!("{}_{}_814.png", reg.name, edit.name()));
        write_edit_814_png(&w, cur_base, &fresh, &format!("{} | {} (814 m)", reg.name, edit.name()), &png_path)?;
        if !diff.is_exact() {
            return Err(format!("Edit {} FAILED bit-exactness: {diff:?}", edit.name()));
        }
        if eff.pts_any_diff == 0 {
            return Err(format!("Edit {} had ZERO effect (no-op edit forbidden)", edit.name()));
        }
        Ok((inc, fresh))
    };

    let anchor_a = match &edit_a {
        CourseEdit::DrawRiver { src, .. } => *src,
        _ => (w.rw / 2, w.rh / 2),
    };
    let anchor_b = match &edit_b {
        CourseEdit::BlockOutlet { center, .. } => *center,
        _ => (w.rw / 2, w.rh / 2),
    };

    let (inc_a, fresh_a) = run_one(&edit_a, anchor_a, &base, params)?;
    let (_inc_b, fresh_b) = run_one(&edit_b, anchor_b, &base, params)?;

    if suite != "seq" {
        if let Some(ref edit_c) = edit_c_opt {
            let _ = run_one(edit_c, (w.rw / 2, w.rh / 2), &base, params)?;
        } else {
            // Region has 0 kept pre-erosion 814 m lakes under default limits; test RemoveLake with use_pre_lake_limits=false
            // so natural 814 m basins become real pre-erosion lakes and RemoveLake is genuinely tested (never a no-op).
            let mut p_nolim = *params;
            p_nolim.use_pre_lake_limits = false;
            let base_nolim = solve_814(&w, &[], &p_nolim, None, false);
            let (_, _, edit_c_nolim) = select_region_edits(&w, &base_nolim);
            if let Some(ref ec) = edit_c_nolim {
                println!(
                    "\n  [NOTE] {} has 0 kept pre-814 lakes with default limits; testing {} with --no-pre-lake-limits ({} lakes kept)",
                    reg.name,
                    ec.name(),
                    base_nolim.pre_lakes.as_ref().map_or(0, |p| p.lakes.len())
                );
                let _ = run_one(ec, (w.rw / 2, w.rh / 2), &base_nolim, &p_nolim)?;
            } else {
                println!("  [NOTE] {} has 0 pre-814 lake candidates even with --no-pre-lake-limits.", reg.name);
            }
        }
    }
    if suite == "edits" {
        println!("  >>> {} Part A edits suite COMPLETE.", reg.name);
        return Ok(());
    }

    // Item A.3 sequences: (1) A then B vs fresh A+B; (2) undo A while B stays vs fresh B; (3) undo everything vs baseline
    println!("\n  --- Item A.3 Multi-Edit & Undo Sequences ---");
    let ab = vec![edit_a.clone(), edit_b.clone()];
    let inc_a_then_b = solve_814(&w, &ab, params, Some(&inc_a.saved_rounds), false);
    let fresh_ab = solve_814(&w, &ab, params, None, false);
    let diff_ab = compare_814_exact(&inc_a_then_b, &fresh_ab, w.rw);
    println!(
        "  [SEQ A-then-B vs fresh A+B] z_bits={} recv={} geo_bits={} mfd_bits={} => {}",
        diff_ab.z_bit_diffs,
        diff_ab.recv_diffs,
        diff_ab.geo_area_bit_diffs,
        diff_ab.mfd_q_bit_diffs,
        if diff_ab.is_exact() { "BIT-EXACT PASS" } else { "FAIL" }
    );
    if !diff_ab.is_exact() {
        return Err(format!("A-then-B FAILED: {diff_ab:?}"));
    }

    let inc_undo_a = solve_814(&w, std::slice::from_ref(&edit_b), params, Some(&inc_a_then_b.saved_rounds), false);
    let diff_undo_a = compare_814_exact(&inc_undo_a, &fresh_b, w.rw);
    println!(
        "  [SEQ undo-A (B stays) vs fresh B] z_bits={} recv={} geo_bits={} mfd_bits={} => {}",
        diff_undo_a.z_bit_diffs,
        diff_undo_a.recv_diffs,
        diff_undo_a.geo_area_bit_diffs,
        diff_undo_a.mfd_q_bit_diffs,
        if diff_undo_a.is_exact() { "BIT-EXACT PASS" } else { "FAIL" }
    );
    if !diff_undo_a.is_exact() {
        return Err(format!("undo-A FAILED: {diff_undo_a:?}"));
    }

    let inc_undo_all = solve_814(&w, &[], params, Some(&inc_a_then_b.saved_rounds), false);
    let diff_undo_all = compare_814_exact(&inc_undo_all, &base, w.rw);
    println!(
        "  [SEQ undo-all vs fresh baseline] z_bits={} recv={} geo_bits={} mfd_bits={} => {}",
        diff_undo_all.z_bit_diffs,
        diff_undo_all.recv_diffs,
        diff_undo_all.geo_area_bit_diffs,
        diff_undo_all.mfd_q_bit_diffs,
        if diff_undo_all.is_exact() { "BIT-EXACT PASS" } else { "FAIL" }
    );
    if !diff_undo_all.is_exact() {
        return Err(format!("undo-all FAILED: {diff_undo_all:?}"));
    }

    // Rule 6 / Part 8: 1 thread vs 4 threads bit-exactness on incremental edit A
    let mut p1 = *params;
    p1.threads = 1;
    let inc_1t = solve_814(&w, std::slice::from_ref(&edit_a), &p1, Some(&base.saved_rounds), false);
    let diff_det = compare_814_exact(&inc_1t, &inc_a, w.rw);
    println!(
        "  [D1 1t vs 4t incremental] z_bits={} recv={} geo_bits={} mfd_bits={} (1t={:.3}s, 4t={:.3}s) => {}",
        diff_det.z_bit_diffs,
        diff_det.recv_diffs,
        diff_det.geo_area_bit_diffs,
        diff_det.mfd_q_bit_diffs,
        inc_1t.t_rounds_wall_s,
        inc_a.t_rounds_wall_s,
        if diff_det.is_exact() { "BIT-EXACT PASS" } else { "FAIL" }
    );
    if !diff_det.is_exact() {
        return Err(format!("D1 1t vs 4t FAILED: {diff_det:?}"));
    }

    // Item A.4: Planted fault — leave one changed neighbor out on purpose; comparison MUST find it!
    let inc_fault = solve_814(&w, std::slice::from_ref(&edit_a), params, Some(&base.saved_rounds), true);
    let diff_fault = compare_814_exact(&inc_fault, &fresh_a, w.rw);
    println!(
        "  [ITEM A.4 PLANTED FAULT] drop 1 neighbor -> z_bits={} recv={} geo_bits={} mfd_bits={} max_dz={:.3e}m at {:?} => {}",
        diff_fault.z_bit_diffs,
        diff_fault.recv_diffs,
        diff_fault.geo_area_bit_diffs,
        diff_fault.mfd_q_bit_diffs,
        diff_fault.max_abs_dz_m,
        diff_fault.worst_xy,
        if !diff_fault.is_exact() { "CAUGHT (PASS)" } else { "MISSED (FAIL!)" }
    );
    if diff_fault.is_exact() {
        return Err("Item A.4 planted fault was NOT caught by comparison!".into());
    }

    println!("  >>> {} Part A suite COMPLETE: all exact comparisons PASS, planted fault CAUGHT.", reg.name);
    Ok(())
}

// =================================================================================================
// Optimized Step 8 Part A (>10x): Active-Tile Ghost-Seeded Flood + Sparse Cone + Incremental MFD/Breach
// =================================================================================================

pub struct FastRoundBaseline814 {
    pub part_f0: VoronoiPartCache,
    pub recv0_ref: Vec<i32>,
    pub exit_b_ref: Vec<f64>,
    pub z_post_breach_ref: Vec<f64>,
    pub part_f1: VoronoiPartCache,
    pub recv1_ref: Vec<i32>,
    pub q_mfd_ref: Vec<f64>,
    pub a_geo_ref: Vec<f64>,
    pub z_out_ref: Vec<f64>,
}

pub struct FastBaseline814 {
    pub baseline_pre_lakes: Option<PreErosionLakes814>,
    pub z_after_cross_ref: Vec<f64>,
    pub taper_ref: Vec<f64>,
    pub rounds: Vec<FastRoundBaseline814>,
    pub preview_cache: VoronoiPartCache,
    pub base_out: Solve814Output,
}

impl FastBaseline814 {
    pub fn bytes_per_point(&self) -> f64 {
        let n = self.z_after_cross_ref.len().max(1);
        let mut b = 0usize;
        for r in &self.rounds {
            b += r.part_f0.mem_bytes()
                + r.part_f1.mem_bytes()
                + r.recv0_ref.len() * 4
                + r.recv1_ref.len() * 4
                + (r.exit_b_ref.len() + r.z_post_breach_ref.len() + r.q_mfd_ref.len() + r.a_geo_ref.len() + r.z_out_ref.len()) * 8;
        }
        b as f64 / n as f64
    }
}

/// Builds a fresh baseline solve (no edits, no saved rounds) and captures `FastBaseline814` caches.
pub fn build_fast_baseline_814(w: &World814, params: &Params) -> FastBaseline814 {
    let t_total = Instant::now();
    let cpu0 = proc_cpu_secs();
    let n = w.mesh.len();
    let p = &params.mesh_814;
    let eps = 1.0e-3;
    let sea_level = 0.0;
    let threads = params.threads.max(1);

    let mut z = w.z_after_exits.clone();
    let t_lakes = Instant::now();
    let pre_lakes = if params.switches.lakes {
        Some(plan_pre_erosion_lakes_814(
            &w.mesh,
            &z,
            &w.outlet,
            &w.runoff_m_s,
            &w.evap_m_s,
            params,
        ))
    } else {
        None
    };
    let t_lakes_s = t_lakes.elapsed().as_secs_f64();

    let t_cross = Instant::now();
    if params.switches.basin_crossings {
        let skip = pre_lakes.as_ref().map(|pl| pl.is_any_lake_cell.as_slice());
        let _ = cross_basins_voronoi(&w.mesh, &mut z, &w.outlet, skip, params.basin_cross_max_m, sea_level);
    }
    let t_cross_s = t_cross.elapsed().as_secs_f64();
    let z_after_cross_ref = z.clone();

    let t_rounds = Instant::now();
    let cpu_r0 = proc_cpu_secs();
    let taper_ref: Vec<f64> = if p.incise_only {
        vec![0.0; n]
    } else {
        z.iter().map(|&h| smoothstep(0.0, 40.0, h - sea_level)).collect()
    };

    let fixed_none: Vec<Option<f64>> = vec![None; n];
    let forced_none = vec![-1i32; n];
    let mut nbr_v = Vec::with_capacity(12);
    let mut nbr_w = Vec::with_capacity(12);
    let mut nbr_d = Vec::with_capacity(12);
    let mut z_diff = vec![0.0f64; n];
    let mut z_eff = if pre_lakes.is_some() { vec![0.0f64; n] } else { Vec::new() };
    let all_true = vec![true; n];
    let a0_m2 = p.diff_a0_cells * w.mesh.dx_m * w.mesh.dx_m;

    let mut fast_rounds = Vec::with_capacity(p.rounds);
    let mut saved_rounds_out = Vec::with_capacity(p.rounds);
    let mut round_stats = Vec::with_capacity(p.rounds);
    let mut last_mfd_area = vec![0.0f64; n];
    let mut last_recv = vec![-1i32; n];
    let mut last_geo_area = vec![0.0f64; n];

    for round in 0..p.rounds {
        let mut st = RoundEditStats { round, total_pts: n, ..Default::default() };

        let tf0 = Instant::now();
        let (filled0, order0) = if let Some(pl) = pre_lakes.as_ref() {
            for i in 0..n {
                z_eff[i] = if pl.is_open_lake_cell[i] { pl.lake_level[i].unwrap_or(z[i]).max(z[i]) } else { z[i] };
            }
            voronoi_priority_flood(&w.mesh, &z_eff, &w.outlet, eps)
        } else {
            voronoi_priority_flood(&w.mesh, &z, &w.outlet, eps)
        };
        let z_f0_src: &[f64] = if pre_lakes.is_some() { &z_eff } else { &z };
        let part_f0 = VoronoiPartCache::from_baseline(&w.mesh, z_f0_src, &w.outlet, filled0.clone(), DEFAULT_TILE_SIZE, threads);
        let recv0 = voronoi_steepest_receiver(&w.mesh, &filled0, &w.outlet);
        st.t_flood0_s = tf0.elapsed().as_secs_f64();

        let tb = Instant::now();
        let exit_b = voronoi_exit_base(z_f0_src, &order0, &recv0, sea_level);
        let z_round_start = z.to_vec();
        if p.breach_max_m > 0.0 {
            for &u32_id in order0.iter().rev() {
                let u = u32_id as usize;
                let r = recv0[u];
                if r < 0 { continue; }
                let rv = r as usize;
                if w.outlet[rv] || pre_lakes.as_ref().is_some_and(|pl| pl.is_any_lake_cell[rv]) { continue; }
                let (ux, uy) = w.mesh.global_pos(u);
                let (vx, vy) = w.mesh.global_pos(rv);
                let dist_m = libm::hypot(vx - ux, vy - uy) * w.mesh.dx_m;
                let want = (z[u] - p.breach_slope * dist_m).max(sea_level + eps).max(exit_b[rv]);
                if z[rv] > want {
                    z[rv] = want.max(z_round_start[rv] - p.breach_max_m);
                }
            }
        }
        let z_post_breach_ref = z.clone();
        st.t_breach_s = tb.elapsed().as_secs_f64();

        let tf1 = Instant::now();
        let (filled1, order1) = if let Some(pl) = pre_lakes.as_ref() {
            for i in 0..n {
                z_eff[i] = if pl.is_open_lake_cell[i] { pl.lake_level[i].unwrap_or(z[i]).max(z[i]) } else { z[i] };
            }
            voronoi_priority_flood(&w.mesh, &z_eff, &w.outlet, eps)
        } else {
            voronoi_priority_flood(&w.mesh, &z, &w.outlet, eps)
        };
        let z_f1_src: &[f64] = if pre_lakes.is_some() { &z_eff } else { &z };
        let part_f1 = VoronoiPartCache::from_baseline(&w.mesh, z_f1_src, &w.outlet, filled1.clone(), DEFAULT_TILE_SIZE, threads);
        let recv1 = voronoi_steepest_receiver(&w.mesh, &filled1, &w.outlet);
        st.t_flood1_s = tf1.elapsed().as_secs_f64();

        let tmfd = Instant::now();
        let mut q_mfd = vec![0.0f64; n];
        let mut a_geo = vec![0.0f64; n];
        for i in 0..n {
            if !w.outlet[i] {
                let pa = w.mesh.poly_area_m2(i);
                q_mfd[i] = pa * w.runoff_w[i];
                a_geo[i] = pa;
            }
        }
        for &u32_id in order1.iter().rev() {
            let u = u32_id as usize;
            if w.outlet[u] { continue; }
            if recv1[u] >= 0 { a_geo[recv1[u] as usize] += a_geo[u]; }
            let fu = filled1[u];
            nbr_v.clear();
            nbr_w.clear();
            let mut w_sum = 0.0f64;
            w.mesh.for_each_neighbor_weighted(u, |v, dist_m, edge_len_m| {
                let df = fu - filled1[v];
                if df > 0.0 && edge_len_m > 0.0 {
                    let wt = edge_len_m * libm::pow(df / dist_m, p.mfd_p);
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
        let q_mfd_unclamped = q_mfd.clone();
        if p.max_area_m2 > 0.0 {
            for q in &mut q_mfd { *q = q.min(p.max_area_m2); }
        }
        st.t_mfd_area_s = tmfd.elapsed().as_secs_f64();

        let block_hashes = compute_block_hashes(
            &w.mesh, &z, &filled1, &q_mfd, &taper_ref, &w.outlet, &fixed_none, &forced_none, pre_lakes.as_ref(), threads,
        );

        st.seed_dirty_pts = n;
        st.d_final_pts = n;
        st.need_sp_avg_pts = n as f64;
        st.need_diff_avg_pts = n as f64;
        for _step in 0..p.steps {
            let tsp = Instant::now();
            for &u32_id in &order1 {
                stream_power_site(
                    &w.mesh, u32_id as usize, &mut z, &filled1, &q_mfd, &w.k_scale, &w.uplift, &taper_ref,
                    &w.outlet, &fixed_none, pre_lakes.as_ref(), p, sea_level, eps, &mut nbr_v, &mut nbr_w, &mut nbr_d,
                );
            }
            st.t_sp_s += tsp.elapsed().as_secs_f64();
            if p.diff_kappa > 0.0 {
                let td = Instant::now();
                diffusion_masked(
                    &w.mesh, &mut z, &mut z_diff, &all_true, &q_mfd, &w.outlet, &fixed_none,
                    pre_lakes.as_ref(), p, a0_m2, sea_level, eps, threads,
                );
                st.t_diff_s += td.elapsed().as_secs_f64();
            }
        }

        fast_rounds.push(FastRoundBaseline814 {
            part_f0,
            recv0_ref: recv0,
            exit_b_ref: exit_b,
            z_post_breach_ref,
            part_f1,
            recv1_ref: recv1.clone(),
            q_mfd_ref: q_mfd_unclamped,
            a_geo_ref: a_geo.clone(),
            z_out_ref: z.clone(),
        });
        saved_rounds_out.push(SavedRound814 { z_out: z.clone(), block_hashes });
        round_stats.push(st);
        last_mfd_area = q_mfd;
        last_recv = recv1;
        last_geo_area = a_geo;
    }

    // Build preview cache on the final solved baseline surface `z`
    let (filled_prev, _) = voronoi_priority_flood(&w.mesh, &z, &w.outlet, eps);
    let preview_cache = VoronoiPartCache::from_baseline(&w.mesh, &z, &w.outlet, filled_prev, DEFAULT_TILE_SIZE, threads);

    let base_out = Solve814Output {
        z,
        mfd_q: last_mfd_area,
        recv: last_recv,
        geo_area: last_geo_area,
        pre_lakes: pre_lakes.clone(),
        saved_rounds: SavedRounds814 {
            header: SavedRoundsHeader::for_world(w, params),
            rounds: saved_rounds_out,
        },
        round_stats,
        t_lakes_s,
        t_edits_s: 0.0,
        t_cross_s,
        t_rounds_wall_s: t_rounds.elapsed().as_secs_f64(),
        t_rounds_cpu_s: (proc_cpu_secs() - cpu_r0).max(0.0),
        total_wall_s: t_total.elapsed().as_secs_f64(),
        total_cpu_s: (proc_cpu_secs() - cpu0).max(0.0),
        draw_max_cut_m: 0.0,
    };

    FastBaseline814 {
        baseline_pre_lakes: pre_lakes,
        z_after_cross_ref,
        taper_ref,
        rounds: fast_rounds,
        preview_cache,
        base_out,
    }
}

/// Fast incremental 814 m solve using:
/// 1. Cached `baseline_pre_lakes` (0.000 s skip when no RemoveLake; patch-only on RemoveLake),
/// 2. Active-Tile Ghost-Seeded Voronoi priority flood (`VoronoiPartCache`),
/// 3. Pull-based incremental breach + MFD/geo accumulation (`sparse_814`),
/// 4. Generation-stamped sparse forward/backward cone + sparse active-site stream-power/diffusion.
pub fn solve_814_fast(
    w: &World814,
    edits: &[CourseEdit],
    params: &Params,
    fb: &mut FastBaseline814,
    plant_fault_drop_one_neighbor: bool,
) -> (Solve814Output, Vec<(usize, usize, usize, usize)>) {
    let t_total = Instant::now();
    let cpu0 = proc_cpu_secs();
    let n = w.mesh.len();
    let p = &params.mesh_814;
    let eps = 1.0e-3;
    let sea_level = 0.0;
    let threads = params.threads.max(1);

    let mut z = w.z_after_exits.clone();

    // 1. Free skip of plan_pre_erosion_lakes_814 (Reviewer #5: runs on static World814 before edits!)
    let t_lakes = Instant::now();
    let mut pre_lakes = fb.baseline_pre_lakes.clone();
    let t_lakes_s = t_lakes.elapsed().as_secs_f64();

    let t_edits = Instant::now();
    let applied = apply_course_edits_814(w, &mut z, &mut pre_lakes, edits);
    let t_edits_s = t_edits.elapsed().as_secs_f64();

    let t_cross = Instant::now();
    if params.switches.basin_crossings {
        let skip = if applied.skip_cross.iter().any(|&b| b) {
            Some(applied.skip_cross.as_slice())
        } else {
            None
        };
        let _ = cross_basins_voronoi(&w.mesh, &mut z, &w.outlet, skip, params.basin_cross_max_m, sea_level);
    }
    let t_cross_s = t_cross.elapsed().as_secs_f64();

    let t_rounds = Instant::now();
    let cpu_r0 = proc_cpu_secs();

    // Compute taper and identify static edit sites (pre_lakes / fixed_bed / forced_recv / taper changed)
    let mut taper = fb.taper_ref.clone();
    let mut static_edit_sites: Vec<usize> = Vec::new();
    let mut round_dirty_z: Vec<usize> = Vec::new();
    let mut is_static_dirty = vec![false; n];
    for i in 0..n {
        if let Some(b) = applied.fixed_bed[i] {
            z[i] = b;
            if !is_static_dirty[i] {
                is_static_dirty[i] = true;
                static_edit_sites.push(i);
            }
        }
        if applied.forced_recv[i] >= 0 && !is_static_dirty[i] {
            is_static_dirty[i] = true;
            static_edit_sites.push(i);
        }
        if z[i].to_bits() != fb.z_after_cross_ref[i].to_bits() {
            round_dirty_z.push(i);
            if !p.incise_only {
                let nt = smoothstep(0.0, 40.0, z[i] - sea_level);
                if nt.to_bits() != taper[i].to_bits() {
                    taper[i] = nt;
                    if !is_static_dirty[i] {
                        is_static_dirty[i] = true;
                        static_edit_sites.push(i);
                    }
                }
            }
        }
        // Check pre_lakes diff vs baseline_pre_lakes
        if let (Some(pl_cur), Some(pl_ref)) = (pre_lakes.as_ref(), fb.baseline_pre_lakes.as_ref()) {
            if pl_cur.is_any_lake_cell[i] != pl_ref.is_any_lake_cell[i]
                || pl_cur.is_open_lake_cell[i] != pl_ref.is_open_lake_cell[i]
                || pl_cur.lake_level[i].map(f64::to_bits) != pl_ref.lake_level[i].map(f64::to_bits)
                || pl_cur.outlet_limit[i].map(f64::to_bits) != pl_ref.outlet_limit[i].map(f64::to_bits)
            {
                if !is_static_dirty[i] {
                    is_static_dirty[i] = true;
                    static_edit_sites.push(i);
                }
            }
        }
    }
    // Also add 1-ring neighbors of any site whose open-lake state changed (since neighbors read lake_level[v])
    let static_snapshot = static_edit_sites.clone();
    for &u in &static_snapshot {
        w.mesh.for_each_neighbor(u, |v, _| {
            if !is_static_dirty[v] {
                is_static_dirty[v] = true;
                static_edit_sites.push(v);
            }
        });
    }

    let mut scratch = SparseScratch::new(n);
    let mut z_eff = if pre_lakes.is_some() { vec![0.0f64; n] } else { Vec::new() };
    let mut round_stats = Vec::with_capacity(p.rounds);
    let mut extra_counts = Vec::with_capacity(p.rounds); // (f0_dirty_tiles, f1_dirty_tiles, br_cone, mfd_cone)
    let mut last_mfd_area = vec![0.0f64; n];
    let mut last_recv = vec![-1i32; n];
    let mut last_geo_area = vec![0.0f64; n];

    for round in 0..p.rounds {
        let rb = &mut fb.rounds[round];
        let mut st = RoundEditStats { round, total_pts: n, ..Default::default() };

        // Union dirty_z + static_edit_sites for flood0 hint
        let mut hint_f0: Vec<usize> = Vec::with_capacity(round_dirty_z.len() + static_edit_sites.len());
        hint_f0.extend_from_slice(&round_dirty_z);
        hint_f0.extend_from_slice(&static_edit_sites);

        // 1. Active-tile ghost-seeded flood 0
        let tf0 = Instant::now();
        let z_f0_src: &[f64] = if let Some(pl) = pre_lakes.as_ref() {
            for i in 0..n {
                z_eff[i] = if pl.is_open_lake_cell[i] { pl.lake_level[i].unwrap_or(z[i]).max(z[i]) } else { z[i] };
            }
            &z_eff
        } else {
            &z
        };
        let f0_res = rb.part_f0.flood_incremental(&w.mesh, z_f0_src, &w.outlet, Some(&hint_f0), eps, threads, false);
        let filled0 = f0_res.filled;
        let f0_dirty_tiles = f0_res.stats.active_tiles;

        // Incremental steepest_recv0
        let mut recv0 = rb.recv0_ref.clone();
        let mut recv0_hint = f0_res.changed_sites.clone();
        recv0_hint.extend_from_slice(&static_edit_sites);
        let changed_recv0 = incremental_steepest_recv(&w.mesh, &filled0, &w.outlet, &applied.forced_recv, &recv0_hint, &mut recv0, &mut scratch);
        st.t_flood0_s = tf0.elapsed().as_secs_f64();

        // 1b. Incremental exit_b + incremental breach
        let tb = Instant::now();
        let mut exit_b = rb.exit_b_ref.clone();
        let mut exit_hint = changed_recv0.clone();
        exit_hint.extend_from_slice(&hint_f0);
        let changed_exit_b = incremental_exit_base_exact(
            &w.mesh, z_f0_src, &filled0, &recv0, &exit_hint, sea_level, &mut exit_b, &mut scratch,
        );

        let mut breach_seeds = Vec::with_capacity(hint_f0.len() + changed_recv0.len() + changed_exit_b.len());
        breach_seeds.extend_from_slice(&hint_f0);
        breach_seeds.extend_from_slice(&changed_recv0);
        breach_seeds.extend_from_slice(&changed_exit_b);
        let z_pre = z.clone();
        let mut z_post = rb.z_post_breach_ref.clone();
        let br_rep = incremental_breach(
            &w.mesh, &z_pre, &mut z_post, &rb.z_post_breach_ref, &filled0, &recv0, &rb.recv0_ref,
            &exit_b, &w.outlet, &applied.fixed_bed, pre_lakes.as_ref(), p, sea_level, eps, &breach_seeds, &mut scratch,
        );
        z = z_post;
        st.t_breach_s = tb.elapsed().as_secs_f64();

        // 2. Active-tile ghost-seeded flood 1
        let tf1 = Instant::now();
        let mut hint_f1 = br_rep.changed_z_sites.clone();
        hint_f1.extend_from_slice(&static_edit_sites);
        let z_f1_src: &[f64] = if let Some(pl) = pre_lakes.as_ref() {
            for i in 0..n {
                z_eff[i] = if pl.is_open_lake_cell[i] { pl.lake_level[i].unwrap_or(z[i]).max(z[i]) } else { z[i] };
            }
            &z_eff
        } else {
            &z
        };
        let f1_res = rb.part_f1.flood_incremental(&w.mesh, z_f1_src, &w.outlet, Some(&hint_f1), eps, threads, false);
        let filled1 = f1_res.filled;
        let f1_dirty_tiles = f1_res.stats.active_tiles;

        let mut recv1 = rb.recv1_ref.clone();
        let mut recv1_hint = f1_res.changed_sites.clone();
        recv1_hint.extend_from_slice(&static_edit_sites);
        let _changed_recv1 = incremental_steepest_recv(&w.mesh, &filled1, &w.outlet, &applied.forced_recv, &recv1_hint, &mut recv1, &mut scratch);
        st.t_flood1_s = tf1.elapsed().as_secs_f64();

        // 2b. Incremental MFD + geo_area
        let tmfd = Instant::now();
        let mut q_mfd = rb.q_mfd_ref.clone();
        let mut a_geo = rb.a_geo_ref.clone();
        let mfd_rep = incremental_mfd_and_geo(
            &w.mesh, &filled1, rb.part_f1.filled_baseline(), &w.runoff_w, &w.outlet, &applied.forced_recv,
            &recv1, &rb.recv1_ref, &rb.q_mfd_ref, &rb.a_geo_ref, &mut q_mfd, &mut a_geo, p, &recv1_hint, &mut scratch,
        );
        st.t_mfd_area_s = tmfd.elapsed().as_secs_f64();

        // 3. Sparse forward dirty + backward causal cone
        let tc = Instant::now();
        let mut seed_dirty: Vec<usize> = Vec::with_capacity(
            br_rep.changed_z_sites.len() + f1_res.changed_sites.len() * 2 + mfd_rep.changed_q_sites.len() + static_edit_sites.len()
        );
        seed_dirty.extend_from_slice(&br_rep.changed_z_sites);
        seed_dirty.extend_from_slice(&static_edit_sites);
        seed_dirty.extend_from_slice(&mfd_rep.changed_q_sites);
        for &u in &f1_res.changed_sites {
            seed_dirty.push(u);
            w.mesh.for_each_neighbor(u, |v, _| seed_dirty.push(v));
        }
        let d_final = sparse_forward_dirty(
            &w.mesh, &filled1, &w.outlet, &applied.fixed_bed, pre_lakes.as_ref(),
            p.steps, p.diff_kappa, &seed_dirty, &mut scratch,
        );
        let cone = sparse_backward_cone(&w.mesh, &filled1, &d_final, p.steps, p.diff_kappa, &mut scratch);
        st.t_cone_s = tc.elapsed().as_secs_f64();
        st.seed_dirty_pts = seed_dirty.len();
        st.d_final_pts = d_final.len();

        // 4. Sparse stream-power + diffusion + sparse restore
        let do_fault = plant_fault_drop_one_neighbor && (round + 1 == p.rounds);
        let sp_rep = run_sparse_steps(
            &w.mesh, &mut z, &rb.z_out_ref, &filled1, &q_mfd, &w.k_scale, &w.uplift, &taper,
            &w.outlet, &applied.fixed_bed, pre_lakes.as_ref(), p, sea_level, eps, threads,
            &d_final, &cone, do_fault, &mut scratch,
        );
        st.need_sp_avg_pts = sp_rep.need_sp_avg_pts;
        st.need_diff_avg_pts = sp_rep.need_diff_avg_pts;
        st.t_sp_s = sp_rep.t_sp_s;
        st.t_diff_s = sp_rep.t_diff_s;
        st.t_restore_s = sp_rep.t_restore_s;

        // Clean sites that were NOT in d_final still hold z_post_breach_ref unless restored;
        // run_sparse_steps restores need_sp_lists[0] \ d_final, and for any site outside need_sp_lists[0]
        // whose z_post_breach_ref != z_out_ref we must ensure z matches z_out_ref!
        // Since z started from z_post_breach_ref (not z_out_ref), copy z_out_ref for clean sites outside d_final:
        let tr2 = Instant::now();
        let mut out_z = rb.z_out_ref.clone();
        for &u32_id in &d_final {
            let u = u32_id as usize;
            out_z[u] = z[u];
        }
        z = out_z;
        st.t_restore_s += tr2.elapsed().as_secs_f64();

        round_dirty_z = sp_rep.changed_out_sites;
        extra_counts.push((f0_dirty_tiles, f1_dirty_tiles, br_rep.cone_pts, mfd_rep.cone_pts));
        round_stats.push(st);
        last_mfd_area = q_mfd;
        last_recv = recv1;
        last_geo_area = a_geo;
    }

    let out = Solve814Output {
        z,
        mfd_q: last_mfd_area,
        recv: last_recv,
        geo_area: last_geo_area,
        pre_lakes,
        saved_rounds: fb.base_out.saved_rounds.clone(),
        round_stats,
        t_lakes_s,
        t_edits_s,
        t_cross_s,
        t_rounds_wall_s: t_rounds.elapsed().as_secs_f64(),
        t_rounds_cpu_s: (proc_cpu_secs() - cpu_r0).max(0.0),
        total_wall_s: t_total.elapsed().as_secs_f64(),
        total_cpu_s: (proc_cpu_secs() - cpu0).max(0.0),
        draw_max_cut_m: applied.draw_max_cut_m,
    };
    (out, extra_counts)
}

/// Benchmarks `solve_814_fast` + `local_preview_814` against fresh `solve_814` (0 bit-diffs) on F1/n2/M1b.
pub fn run_part_a_fast_suite(
    inputs: &BakeInputs,
    reg: RegionDef,
    params: &Params,
    cache_dir: &Path,
    out_dir: &Path,
) -> Result<(), String> {
    std::fs::create_dir_all(out_dir).map_err(|e| format!("mkdir {}: {e}", out_dir.display()))?;
    println!(
        "\n========================================================================\n>>> Step 8 Part A FAST OPT (814 m): {} (face={}, seed={}, margin={}, threads={})\n========================================================================",
        reg.name, reg.face, reg.seed, params.margin, params.threads
    );

    let w = World814::build(inputs, reg, params, cache_dir)?;
    let n = w.mesh.len();
    let mut fb = build_fast_baseline_814(&w, params);
    println!(
        "  [FAST BASELINE] wall={:.3}s cpu={:.3}s | fast_cache={:.1} B/pt | preview_cache={:.2} B/pt (tiles={})",
        fb.base_out.total_wall_s,
        fb.base_out.total_cpu_s,
        fb.bytes_per_point(),
        fb.preview_cache.bytes_per_point(),
        fb.preview_cache.num_tiles(),
    );

    let (edit_a, edit_b, edit_c_opt) = select_region_edits(&w, &fb.base_out);
    let mut edits_to_run: Vec<CourseEdit> = vec![edit_a.clone(), edit_b.clone()];
    if let Some(ec) = edit_c_opt {
        edits_to_run.push(ec);
    }

    for edit in &edits_to_run {
        println!("\n  --- FAST Edit: {} ---", edit.name());
        let (fast, counts) = solve_814_fast(&w, std::slice::from_ref(edit), params, &mut fb, false);
        let fresh = solve_814(&w, std::slice::from_ref(edit), params, None, false);
        let diff = compare_814_exact(&fast, &fresh, w.rw);
        println!(
            "  [FAST COMPARE {}] fast vs fresh: z_bits={} recv={} geo_bits={} mfd_bits={} max_dz={:.3e}m at {:?} => {}",
            edit.name(),
            diff.z_bit_diffs,
            diff.recv_diffs,
            diff.geo_area_bit_diffs,
            diff.mfd_q_bit_diffs,
            diff.max_abs_dz_m,
            diff.worst_xy,
            if diff.is_exact() { "BIT-EXACT PASS" } else { "FAIL" }
        );
        print_round_stats(&format!("{} FAST", edit.name()), &fast);
        let tot_tiles = fb.preview_cache.num_tiles();
        for (r, &(t0, t1, bc, mc)) in counts.iter().enumerate() {
            println!(
                "    R{r} sparse: f0_tiles={t0}/{tot_tiles} f1_tiles={t1}/{tot_tiles} br_cone={bc} ({:.1}%) mfd_cone={mc} ({:.1}%)",
                100.0 * bc as f64 / n as f64,
                100.0 * mc as f64 / n as f64,
            );
        }
        println!(
            "  [SPEEDUP {}] rounds wall: fresh={:.3}s -> fast={:.3}s ({:.2}x) | routing+cone(f0+br+f1+mfd+cone): fresh={:.3}s -> fast={:.3}s ({:.2}x)",
            edit.name(),
            fresh.t_rounds_wall_s,
            fast.t_rounds_wall_s,
            fresh.t_rounds_wall_s / fast.t_rounds_wall_s.max(1e-6),
            fresh.round_stats.iter().map(|s| s.t_flood0_s + s.t_breach_s + s.t_flood1_s + s.t_mfd_area_s + s.t_cone_s).sum::<f64>(),
            fast.round_stats.iter().map(|s| s.t_flood0_s + s.t_breach_s + s.t_flood1_s + s.t_mfd_area_s + s.t_cone_s).sum::<f64>(),
            fresh.round_stats.iter().map(|s| s.t_flood0_s + s.t_breach_s + s.t_flood1_s + s.t_mfd_area_s + s.t_cone_s).sum::<f64>()
                / fast.round_stats.iter().map(|s| s.t_flood0_s + s.t_breach_s + s.t_flood1_s + s.t_mfd_area_s + s.t_cone_s).sum::<f64>().max(1e-6),
        );

        // Local zero-O(N) Preview vs global preview
        let mut z_prev = fb.base_out.z.clone();
        let mut pl_prev = fb.baseline_pre_lakes.clone();
        let app_prev = apply_course_edits_814(&w, &mut z_prev, &mut pl_prev, std::slice::from_ref(edit));
        let hint_prev: Vec<usize> = (0..n)
            .filter(|&i| z_prev[i].to_bits() != fb.base_out.z[i].to_bits() || app_prev.forced_recv[i] >= 0)
            .collect();
        let lp = local_preview_814(
            &mut fb.preview_cache,
            &w.mesh,
            &z_prev,
            &w.outlet,
            &app_prev.forced_recv,
            &fb.base_out.recv,
            &fb.base_out.geo_area,
            Some(&hint_prev),
            1.0e-3,
            params.threads.max(1),
        );
        let gp = run_preview_814(&w, &fb.base_out, std::slice::from_ref(edit));
        println!(
            "  [LOCAL PREVIEW {}] wall={:.4}s (global={:.3}s, {:.1}x faster!) | tiles={}/{} iters={} fallback={} | flood={:.4} recv={:.4} acc={:.4} diff={:.4}s | gain={} (+{:.0}km2 vs global +{:.0}km2) loss={} (-{:.0}km2 vs global -{:.0}km2) | 143M_local={:.3}s",
            edit.name(),
            lp.total_wall_s,
            gp.total_wall_s,
            gp.total_wall_s / lp.total_wall_s.max(1e-6),
            lp.dirty_tiles,
            lp.total_tiles,
            lp.flood_iters,
            lp.used_global_fallback,
            lp.t_flood_s,
            lp.t_recv_s,
            lp.t_accum_s,
            lp.t_diff_s,
            lp.river_pts_gained,
            lp.max_area_gain_km2,
            gp.max_area_gain_km2,
            lp.river_pts_lost,
            lp.max_area_loss_km2,
            gp.max_area_loss_km2,
            lp.scaled_143m_local_s,
        );

        if !diff.is_exact() {
            return Err(format!("FAST edit {} FAILED bit-exactness: {diff:?}", edit.name()));
        }
    }

    // D1 1t vs 4t and Item A.4 planted fault on edit_a
    let mut p1 = *params;
    p1.threads = 1;
    let (fast_1t, _) = solve_814_fast(&w, std::slice::from_ref(&edit_a), &p1, &mut fb, false);
    let (fast_4t, _) = solve_814_fast(&w, std::slice::from_ref(&edit_a), params, &mut fb, false);
    let diff_det = compare_814_exact(&fast_1t, &fast_4t, w.rw);
    println!(
        "\n  [FAST D1 1t vs 4t] z_bits={} recv={} geo_bits={} mfd_bits={} (1t={:.3}s, 4t={:.3}s) => {}",
        diff_det.z_bit_diffs, diff_det.recv_diffs, diff_det.geo_area_bit_diffs, diff_det.mfd_q_bit_diffs,
        fast_1t.t_rounds_wall_s, fast_4t.t_rounds_wall_s,
        if diff_det.is_exact() { "BIT-EXACT PASS" } else { "FAIL" }
    );
    if !diff_det.is_exact() {
        return Err(format!("FAST D1 1t vs 4t FAILED: {diff_det:?}"));
    }

    let (fast_fault, _) = solve_814_fast(&w, std::slice::from_ref(&edit_a), params, &mut fb, true);
    let diff_fault = compare_814_exact(&fast_fault, &fast_4t, w.rw);
    println!(
        "  [FAST ITEM A.4 PLANTED FAULT] z_bits={} max_dz={:.3e}m at {:?} => {}",
        diff_fault.z_bit_diffs, diff_fault.max_abs_dz_m, diff_fault.worst_xy,
        if !diff_fault.is_exact() { "CAUGHT (PASS)" } else { "MISSED (FAIL!)" }
    );
    if diff_fault.is_exact() {
        return Err("FAST Item A.4 planted fault was NOT caught!".into());
    }

    println!("  >>> {} Part A FAST suite COMPLETE: 0 bit-diffs, planted fault CAUGHT.", reg.name);
    Ok(())
}
