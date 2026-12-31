//! Step 2 — Fine base evaluation without 611 m point-lattice aliasing (spec 2.2 B1–B3).
//!
//! - 102 m level (`K7`): direct evaluation of `inputs.base(d)` over the full tile+halo footprint, disk-cached.
//! - 814 m level (`K5`): 4x4 area-averaged quadrature (`204 m` sub-grid) inside every `814 m` regional cell
//!   over the solve window, disk-cached, so no sub-814 m crease aliases into K5 (B1, B2).
//! - Stored format (`B3`): `L` is quantised (0.25 m `i16`) against the stored `611 m` base `B_611m`,
//!   and `final_bl = B_611m + L`, cancelling the 611 m base artifact inside baked regions without changing formats.

use std::path::{Path, PathBuf};
use std::time::Instant;

use planet_cache::region_bake::{region_front_with, K5Rock, LOCAL_PER_REGIONAL};
use planet_cache::regions_file::{base_lattice, region_inputs_id, RegionEntry, RegionLayout, SEED_WORLD_RADIUS_M};
use planet_core::cube::face_to_direction;
use planet_core::{Face, TangentWarp, Vec3};
use planet_generators::bake::inputs::BakeInputs;
use planet_generators::bake::k7::{k7_tile, K7Params};
use planet_generators::bake::tile::{dequantise, quantise, tile_has_land, TileGrid};
use planet_generators::global::read_elevation_c1;
use planet_generators::runoff::{discharge_weight, pet_mm, runoff_mm};
use planet_world_def::WorldDefinition;

use crate::base_cache::{load_or_eval_avg102_2x2, load_or_eval_ref_base, local_dir, par_fill_f32};
use crate::control::{RunOutput, StageSurface};
use crate::params::Params;
use crate::regions::RegionDef;

const SECONDS_PER_YEAR: f64 = 31_557_600.0;

/// Evaluates or loads the `4x4` area-averaged `814 m` regional base over `[ri0..ri0+rw) x [rj0..rj0+rh)`.
/// Each regional cell averages 16 stratified sub-samples at `(si + 0.5)/4, (sj + 0.5)/4` (`204 m` spacing),
/// preventing sub-814 m creases from aliasing into K5 (B1, B2). Thread-count independent.
pub fn load_or_eval_avg814_base(
    inputs: &BakeInputs,
    seed: u64,
    face: Face,
    regional: usize,
    ri0: usize,
    rj0: usize,
    rw: usize,
    rh: usize,
    threads: usize,
    cache_dir: &Path,
) -> Result<(Vec<f32>, bool), String> {
    let fname = format!("avg814_4x4_s{seed}_f{}_{ri0}_{rj0}_{rw}x{rh}.f32", face.0);
    let path: PathBuf = cache_dir.join(fname);
    let expected_bytes = rw * rh * 4;
    if path.exists() {
        let bytes = std::fs::read(&path).map_err(|e| format!("read cache {}: {e}", path.display()))?;
        if bytes.len() == expected_bytes {
            let vals: Vec<f32> = bytes.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
            return Ok((vals, true));
        }
    }
    let reg_f = regional as f64;
    let mut out = vec![0.0f32; rw * rh];
    par_fill_f32(&mut out, rw, threads, &|p| {
        let ci = ri0 + p % rw;
        let cj = rj0 + p / rw;
        let mut sum = 0.0f64;
        for sj in 0..4 {
            let t = 2.0 * (cj as f64 + (sj as f64 + 0.5) * 0.25) / reg_f - 1.0;
            for si in 0..4 {
                let s = 2.0 * (ci as f64 + (si as f64 + 0.5) * 0.25) / reg_f - 1.0;
                let d = face_to_direction(&TangentWarp, face, s, t);
                sum += inputs.base(d);
            }
        }
        sum * (1.0 / 16.0)
    });
    std::fs::create_dir_all(cache_dir).map_err(|e| format!("mkdir {}: {e}", cache_dir.display()))?;
    let mut raw = Vec::with_capacity(expected_bytes);
    for &v in &out {
        raw.extend_from_slice(&v.to_le_bytes());
    }
    std::fs::write(&path, raw).map_err(|e| format!("write cache {}: {e}", path.display()))?;
    Ok((out, false))
}

/// Maps a unit direction `d` on `face` into continuous grid cell-centre index `(fx, fy)` on an `n x n` face grid.
#[inline]
fn dir_to_face_cell(face: Face, n: usize, d: Vec3) -> Option<(f64, f64)> {
    let w = d.dot(face.normal());
    if w <= 0.0 || !w.is_finite() {
        return None;
    }
    let plane = |u: f64| libm::atan(u) / core::f64::consts::FRAC_PI_4;
    let s = plane(d.dot(face.u_axis()) / w);
    let t = plane(d.dot(face.v_axis()) / w);
    let nf = n as f64;
    Some(((s + 1.0) * 0.5 * nf - 0.5, (t + 1.0) * 0.5 * nf - 0.5))
}

/// Runs Step 2 (`fine_base` on, production `K5` and `K7` unchanged, `L` stored relative to `B_611m` per B3).
pub fn run_fine_base(
    def: &WorldDefinition,
    inputs: &BakeInputs,
    region: RegionDef,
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

    let orography = inputs.orography();
    let t = layout.tile;
    let halo = layout.halo;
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

    // Stage 1: finely evaluated terrain function over box (reference)
    let t1 = Instant::now();
    let (ref_base, _) = load_or_eval_ref_base(inputs, region.seed, face, nloc, x0, y0, w, h, threads, cache_dir)?;
    let t1_s = t1.elapsed().as_secs_f64();
    stages.push(StageSurface {
        id: "01_ref_base".into(),
        title: "1 REF BASE (102m)".into(),
        z: ref_base.clone(),
        elapsed_s: t1_s,
    });

    let t_chain = Instant::now();

    // Stage 2: Fine base inputs — cached 2x2 area-averaged 102 m tile+halo grid and 4x4 area-averaged 814 m grid (Rule 7)
    let t2 = Instant::now();
    let (hx0, hy0) = (x0 - halo, y0 - halo);
    let (hw, hh) = (w + 2 * halo, h + 2 * halo);
    let (fine_halo, _) = load_or_eval_avg102_2x2(inputs, region.seed, face, nloc, hx0, hy0, hw, hh, threads, cache_dir)?;
    let mut base_102 = vec![0.0f32; w * h];
    for y in 0..h {
        let src = (y + halo) * hw + halo;
        base_102[y * w..(y + 1) * w].copy_from_slice(&fine_halo[src..src + w]);
    }

    let (ri0, rj0) = (region.i0 - spec.margin, region.j0 - spec.margin);
    let (rw, rh) = (region.i1 + spec.margin - ri0 + 1, region.j1 + spec.margin - rj0 + 1);
    let (avg814, _) = load_or_eval_avg814_base(inputs, region.seed, face, spec.regional, ri0, rj0, rw, rh, threads, cache_dir)?;

    // Stored 611 m base only for B3 subtraction (`L = z_k7 - B_611m`) so runtime `B_611m + L` stays format-compatible.
    let lattice = base_lattice(def, &spec, threads);
    let stored_base_fn = |d: Vec3| -> f64 {
        read_elevation_c1(&lattice, &TangentWarp, d)
            .map(f64::from)
            .unwrap_or_else(|e| panic!("stored base_lattice read: {e}"))
    };
    let mut stored_base_l = vec![0.0f32; w * h];
    par_fill_f32(&mut stored_base_l, w, threads, &|p| stored_base_fn(local_dir(face, nloc, x0 + p % w, y0 + p / w)));
    let t2_s = t2.elapsed().as_secs_f64();

    stages.push(StageSurface {
        id: "02_base".into(),
        title: "2 BASE (102m 2x2)".into(),
        z: base_102.clone(),
        elapsed_s: t2_s,
    });

    // Stage 4: Production K5 unchanged, fed with area-averaged 814 m base (B2)
    let t4 = Instant::now();
    let k5_base_fn = |d: Vec3| -> f64 {
        if let Some((fx, fy)) = dir_to_face_cell(face, spec.regional, d) {
            let gi = libm::round(fx) as isize;
            let gj = libm::round(fy) as isize;
            if libm::fabs(fx - gi as f64) < 1.0e-4 && libm::fabs(fy - gj as f64) < 1.0e-4 {
                let lx = gi - ri0 as isize;
                let ly = gj - rj0 as isize;
                if lx >= 0 && ly >= 0 && (lx as usize) < rw && (ly as usize) < rh {
                    return f64::from(avg814[ly as usize * rw + lx as usize]);
                }
            }
        }
        inputs.base(d)
    };
    let climate = |d: Vec3| {
        let (pm, tc) = (orography.precipitation_mm(d), orography.temperature_c(d));
        let ro = runoff_mm(pm, tc);
        (ro / 1000.0 / SECONDS_PER_YEAR, (pet_mm(tc) - (pm - ro)).max(0.0) / 1000.0 / SECONDS_PER_YEAR, discharge_weight(ro))
    };
    let rock_k = |d: Vec3, z: f64| inputs.carve_factor(d) * inputs.climate_k(d, z).k;
    let rock_uplift = |d: Vec3| inputs.uplift_at(d) as f32;
    let rock = K5Rock { k: &rock_k, uplift: &rock_uplift };
    let front = region_front_with(&spec, &k5_base_fn, &climate, Some(&rock))?;
    let regional = |d: Vec3| front.regional_field.at(d);

    let mut s0 = vec![0.0f32; w * h];
    par_fill_f32(&mut s0, w, threads, &|p| {
        let d = local_dir(face, nloc, x0 + p % w, y0 + p / w);
        f64::from(base_102[p]) + regional(d)
    });
    let t4_s = t4.elapsed().as_secs_f64();
    stages.push(StageSurface {
        id: "04_k5_s0".into(),
        title: "4 K5 S0 (FINE+K5)".into(),
        z: s0.clone(),
        elapsed_s: t4_s,
    });

    // Lake mask from production K6 lakes
    let mut lake_mask_l = vec![0u8; w * h];
    let (f_ri0, f_rj0, f_rw) = (front.solve.ri0, front.solve.rj0, front.solve.rw);
    for &(cell, _lake_idx) in &front.lakes.water {
        let ci = f_ri0 + (cell as usize) % f_rw;
        let cj = f_rj0 + (cell as usize) / f_rw;
        let lx0 = ci * LOCAL_PER_REGIONAL;
        let ly0 = cj * LOCAL_PER_REGIONAL;
        for dy in 0..LOCAL_PER_REGIONAL {
            for dx in 0..LOCAL_PER_REGIONAL {
                let lx = lx0 + dx;
                let ly = ly0 + dy;
                if lx >= x0 && lx < x0 + w && ly >= y0 && ly < y0 + h {
                    lake_mask_l[(ly - y0) * w + (lx - x0)] = 1;
                }
            }
        }
    }
    let lake_count = front.lakes.lakes.len();

    // Stage 7 & 8: Production K7 unchanged on fine 102 m base, then store `L = quantise(z_k7 - B_611m)` (B3)
    let t7 = Instant::now();
    let k7_base_fn = |d: Vec3| -> f64 {
        if let Some((fx, fy)) = dir_to_face_cell(face, nloc, d) {
            let gi = libm::round(fx) as isize;
            let gj = libm::round(fy) as isize;
            if libm::fabs(fx - gi as f64) < 1.0e-4 && libm::fabs(fy - gj as f64) < 1.0e-4 {
                let lx = gi - hx0 as isize;
                let ly = gj - hy0 as isize;
                if lx >= 0 && ly >= 0 && (lx as usize) < hw && (ly as usize) < hh {
                    return f64::from(fine_halo[ly as usize * hw + lx as usize]);
                }
            }
        }
        inputs.base(d)
    };
    let tile_grid = TileGrid { cells: nloc, tile: t, halo, radius_m: spec.radius_m };
    let k7 = K7Params::standard(spec.seed, spec.sea_level_m);
    let surface = |d: Vec3| k7_base_fn(d) + regional(d);

    let mut k7_unquant = s0.clone();
    let mut final_bl = s0.clone();
    for id in &tiles {
        if !tile_has_land(&tile_grid, *id, &surface, spec.sea_level_m, 8) {
            continue;
        }
        let res = k7_tile(&tile_grid, *id, &k7_base_fn, &regional, &[], &k7, threads);
        let (tx, ty) = (id.ti as usize * t - x0, id.tj as usize * t - y0);
        // B3: L holds difference between K7 final surface and the stored 611 m base that runtime reads.
        let mut l_vs_stored = Vec::with_capacity(t * t);
        for cy in 0..t {
            for cx in 0..t {
                let p = (ty + cy) * w + tx + cx;
                let idx = cy * t + cx;
                let z_k7 = f64::from(ref_base[p]) + f64::from(res.change[idx]);
                k7_unquant[p] = z_k7 as f32;
                l_vs_stored.push((z_k7 - f64::from(stored_base_l[p])) as f32);
            }
        }
        let stored_l = dequantise(&quantise(&l_vs_stored));
        for cy in 0..t {
            for cx in 0..t {
                let p = (ty + cy) * w + tx + cx;
                let idx = cy * t + cx;
                final_bl[p] = (f64::from(stored_base_l[p]) + f64::from(stored_l[idx])) as f32;
            }
        }
    }
    let t7_s = t7.elapsed().as_secs_f64();

    stages.push(StageSurface {
        id: "07_k7".into(),
        title: "7 K7 (102m float)".into(),
        z: k7_unquant,
        elapsed_s: t7_s,
    });
    stages.push(StageSurface {
        id: "08_final_bl".into(),
        title: "8 FINAL B+L (B3)".into(),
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
        lake_mask_l,
        lake_count,
        lake_report: None,
        river_net: None,
        total_s: t_chain.elapsed().as_secs_f64(),
    })
}
