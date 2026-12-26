//! Unmodified production chain (control) producing named stage surfaces and side data (HR1, HR2, HR5).

use std::path::Path;
use std::time::Instant;

use planet_generators::bake::inputs::BakeInputs;
use planet_cache::region_bake::{region_front_with, K5Rock, LOCAL_PER_REGIONAL};
use planet_cache::regions_file::{base_lattice, region_inputs_id, RegionEntry, RegionLayout, SEED_WORLD_RADIUS_M};
use planet_core::{Face, TangentWarp, Vec3};
use planet_generators::bake::k7::{k7_tile, K7Params};
use planet_generators::bake::tile::{dequantise, quantise, tile_has_land, TileGrid};
use planet_generators::global::read_elevation_c1;
use planet_generators::runoff::{discharge_weight, pet_mm, runoff_mm};
use planet_world_def::WorldDefinition;

use crate::base_cache::{apply_e3p, load_or_eval_ref_base, local_dir, par_fill_f32};
use crate::params::Params;
use crate::regions::RegionDef;

const SECONDS_PER_YEAR: f64 = 31_557_600.0;

/// One named 102 m surface stage in a run.
#[derive(Clone, Debug)]
pub struct StageSurface {
    pub id: String,
    pub title: String,
    pub z: Vec<f32>,
    pub elapsed_s: f64,
}

/// Complete output of baking one region through a chain (control or prototype).
#[derive(Clone, Debug)]
pub struct RunOutput {
    pub label: String,
    pub region: RegionDef,
    pub margin: usize,
    pub x0: usize,
    pub y0: usize,
    pub w: usize,
    pub h: usize,
    pub cell_m: f64,
    pub stages: Vec<StageSurface>,
    /// Optional 102 m lake mask (`1` = lake water from K6/pre-erosion, `0` = land/sea).
    pub lake_mask_l: Vec<u8>,
    /// Regional H1 lake count reported by K6/lakes stage.
    pub lake_count: usize,
    /// Total wall time (s) for this chain (excluding cached reference base).
    pub total_s: f64,
}

impl RunOutput {
    pub fn stage(&self, id: &str) -> Option<&StageSurface> {
        self.stages.iter().find(|s| s.id == id)
    }
}

/// Runs today's unmodified production chain (`rivers = false`) on `region` and captures every stage.
pub fn run_control(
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

    // Stage 1: finely evaluated terrain function (cached reference)
    let t1 = Instant::now();
    let (ref_base, from_cache) = load_or_eval_ref_base(inputs, region.seed, face, nloc, x0, y0, w, h, threads, cache_dir)?;
    let t1_s = t1.elapsed().as_secs_f64();
    stages.push(StageSurface {
        id: "01_ref_base".into(),
        title: if from_cache { "1 REF BASE (102m)".into() } else { "1 REF BASE (102m)".into() },
        z: ref_base,
        elapsed_s: t1_s,
    });

    let t_chain = Instant::now();

    // Stage 2: production 611 m point-sampled base lattice + C1 read
    let t2 = Instant::now();
    let lattice = base_lattice(def, &spec, threads);
    let base_fn = |d: Vec3| -> f64 {
        read_elevation_c1(&lattice, &TangentWarp, d)
            .map(f64::from)
            .unwrap_or_else(|e| panic!("base_lattice read: {e}"))
    };
    let mut base_l = vec![0.0f32; w * h];
    par_fill_f32(&mut base_l, w, threads, &|p| base_fn(local_dir(face, nloc, x0 + p % w, y0 + p / w)));
    let t2_s = t2.elapsed().as_secs_f64();
    stages.push(StageSurface {
        id: "02_base".into(),
        title: "2 BASE (611m C1)".into(),
        z: base_l.clone(),
        elapsed_s: t2_s,
    });

    // Stage 4: production K5 regional solve (814 m) + Catmull-Rom upsample S0
    let t4 = Instant::now();
    let climate = |d: Vec3| {
        let (pm, tc) = (orography.precipitation_mm(d), orography.temperature_c(d));
        let ro = runoff_mm(pm, tc);
        (ro / 1000.0 / SECONDS_PER_YEAR, (pet_mm(tc) - (pm - ro)).max(0.0) / 1000.0 / SECONDS_PER_YEAR, discharge_weight(ro))
    };
    let rock_k = |d: Vec3, z: f64| inputs.carve_factor(d) * inputs.climate_k(d, z).k;
    let rock_uplift = |d: Vec3| inputs.uplift_at(d) as f32;
    let rock = K5Rock { k: &rock_k, uplift: &rock_uplift };
    let front = region_front_with(&spec, &base_fn, &climate, Some(&rock))?;
    let regional = |d: Vec3| front.regional_field.at(d);
    let mut s0 = vec![0.0f32; w * h];
    par_fill_f32(&mut s0, w, threads, &|p| {
        let d = local_dir(face, nloc, x0 + p % w, y0 + p / w);
        base_fn(d) + regional(d)
    });
    let t4_s = t4.elapsed().as_secs_f64();
    stages.push(StageSurface {
        id: "04_k5_s0".into(),
        title: "4 K5 S0 (814m->102m)".into(),
        z: s0.clone(),
        elapsed_s: t4_s,
    });

    // Extract lake mask at 102 m from production K6 lakes (coarse H1 cells)
    let mut lake_mask_l = vec![0u8; w * h];
    let (ri0, rj0, rw) = (front.solve.ri0, front.solve.rj0, front.solve.rw);
    for &(cell, _lake_idx) in &front.lakes.water {
        let ci = ri0 + (cell as usize) % rw;
        let cj = rj0 + (cell as usize) / rw;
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

    // Stage 7 & 8: production K7 (102 m, rivers off) -> unquantised K7, quantised B+L (0.25 m), and runtime e3p
    let t7 = Instant::now();
    let tile_grid = TileGrid { cells: nloc, tile: t, halo: layout.halo, radius_m: spec.radius_m };
    let k7 = K7Params::standard(spec.seed, spec.sea_level_m);
    let surface = |d: Vec3| base_fn(d) + regional(d);

    let mut k7_unquant = s0.clone();
    let mut l_quant = vec![0.0f32; w * h];
    let mut final_bl = s0.clone();
    for id in &tiles {
        if !tile_has_land(&tile_grid, *id, &surface, spec.sea_level_m, 8) {
            continue;
        }
        let res = k7_tile(&tile_grid, *id, &base_fn, &regional, &[], &k7, threads);
        let stored = dequantise(&quantise(&res.change));
        let (tx, ty) = (id.ti as usize * t - x0, id.tj as usize * t - y0);
        for cy in 0..t {
            for cx in 0..t {
                let p = (ty + cy) * w + tx + cx;
                let idx = cy * t + cx;
                k7_unquant[p] = (f64::from(base_l[p]) + f64::from(res.change[idx])) as f32;
                l_quant[p] = stored[idx];
                final_bl[p] = (f64::from(base_l[p]) + f64::from(stored[idx])) as f32;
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
        title: "8 FINAL B+L (0.25m)".into(),
        z: final_bl,
        elapsed_s: 0.0,
    });

    let t8b = Instant::now();
    let final_e3p = apply_e3p(&base_l, &l_quant, w, h);
    let t8b_s = t8b.elapsed().as_secs_f64();
    stages.push(StageSurface {
        id: "08b_e3p".into(),
        title: "8b RUNTIME e3p".into(),
        z: final_e3p,
        elapsed_s: t8b_s,
    });

    Ok(RunOutput {
        label: "control".into(),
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
        total_s: t_chain.elapsed().as_secs_f64(),
    })
}
