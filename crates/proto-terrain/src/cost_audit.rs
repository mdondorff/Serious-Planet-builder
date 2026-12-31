//! Step 7 — Spec v19 Check C1: Generation Cost Audit (1 thread, empty cache, M1b & F1)
//! plus in-run `main` compact-tile calibration (`spikes/local-relief/results/results.md`: 5.3–6.1 ms/tile).

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use planet_cache::global_store::class_inputs;
use planet_cache::region_bake::LOCAL_PER_REGIONAL;
use planet_cache::regions_file::{base_lattice, region_inputs_id, RegionEntry, RegionLayout, SEED_WORLD_RADIUS_M};
use planet_core::cube::direction_to_face;
use planet_core::{Face, TangentWarp, TileId};
use planet_generators::bake::tile::{TileGrid, TileId as PassTile, TileResult, TileStats};
use planet_generators::compact::compact_tile_field;
use planet_generators::erosion::ErosionGenerator;
use planet_generators::erosion_layer::{ErosionLayer, LayerSource, LayerTile};
use planet_generators::water_halo::WaterHalo;
use planet_world_def::{BodyId, GenContext, WorldDefinition};

use crate::mesh_erosion::run_mesh_approach_c;
use crate::metrics::{evaluate_stage, peak_rss_mib};
use crate::params::Params;
use crate::regions::{find_region, RegionDef};
use crate::voronoi::audit_landmass_memory;

/// Global atomic counters for exact C1 per-stage wall/CPU times (ns) and `inputs.base(dir)` sample counts.
/// Reset before each 1-thread `cost-audit` region run; zero overhead during normal bakes.
pub struct C1Counters {
    pub base_ref_ns: AtomicU64,
    pub base_ref_samples: AtomicU64,
    pub base_102_ns: AtomicU64,
    pub base_102_samples: AtomicU64,
    pub base_814_ns: AtomicU64,
    pub base_814_samples: AtomicU64,
    pub base_204_ns: AtomicU64,
    pub base_204_samples: AtomicU64,
    pub base_coarse_exits_ns: AtomicU64,
    pub base_coarse_exits_samples: AtomicU64,
    pub base_rivers_ns: AtomicU64,
    pub base_rivers_samples: AtomicU64,
    pub base_stored611_ns: AtomicU64,
    pub base_checks_ns: AtomicU64,
    pub base_checks_samples: AtomicU64,

    pub stage_814_total_ns: AtomicU64,
    pub stage_814_plan_ns: AtomicU64,
    pub stage_814_smooth_ns: AtomicU64,
    pub stage_814_bends_ns: AtomicU64,

    pub stage_204_ground_ns: AtomicU64,
    pub stage_204_lakes_ns: AtomicU64,
    pub stage_102_lakes_ns: AtomicU64,
    pub stage_rivers_204_ns: AtomicU64,
    pub stage_valleys_ns: AtomicU64,
    pub stage_storage_ns: AtomicU64,
    pub stage_inline_checks_ns: AtomicU64,
}

impl C1Counters {
    const fn new() -> Self {
        Self {
            base_ref_ns: AtomicU64::new(0),
            base_ref_samples: AtomicU64::new(0),
            base_102_ns: AtomicU64::new(0),
            base_102_samples: AtomicU64::new(0),
            base_814_ns: AtomicU64::new(0),
            base_814_samples: AtomicU64::new(0),
            base_204_ns: AtomicU64::new(0),
            base_204_samples: AtomicU64::new(0),
            base_coarse_exits_ns: AtomicU64::new(0),
            base_coarse_exits_samples: AtomicU64::new(0),
            base_rivers_ns: AtomicU64::new(0),
            base_rivers_samples: AtomicU64::new(0),
            base_stored611_ns: AtomicU64::new(0),
            base_checks_ns: AtomicU64::new(0),
            base_checks_samples: AtomicU64::new(0),
            stage_814_total_ns: AtomicU64::new(0),
            stage_814_plan_ns: AtomicU64::new(0),
            stage_814_smooth_ns: AtomicU64::new(0),
            stage_814_bends_ns: AtomicU64::new(0),
            stage_204_ground_ns: AtomicU64::new(0),
            stage_204_lakes_ns: AtomicU64::new(0),
            stage_102_lakes_ns: AtomicU64::new(0),
            stage_rivers_204_ns: AtomicU64::new(0),
            stage_valleys_ns: AtomicU64::new(0),
            stage_storage_ns: AtomicU64::new(0),
            stage_inline_checks_ns: AtomicU64::new(0),
        }
    }

    pub fn reset(&self) {
        for a in [
            &self.base_ref_ns,
            &self.base_ref_samples,
            &self.base_102_ns,
            &self.base_102_samples,
            &self.base_814_ns,
            &self.base_814_samples,
            &self.base_204_ns,
            &self.base_204_samples,
            &self.base_coarse_exits_ns,
            &self.base_coarse_exits_samples,
            &self.base_rivers_ns,
            &self.base_rivers_samples,
            &self.base_stored611_ns,
            &self.base_checks_ns,
            &self.base_checks_samples,
            &self.stage_814_total_ns,
            &self.stage_814_plan_ns,
            &self.stage_814_smooth_ns,
            &self.stage_814_bends_ns,
            &self.stage_204_ground_ns,
            &self.stage_204_lakes_ns,
            &self.stage_102_lakes_ns,
            &self.stage_rivers_204_ns,
            &self.stage_valleys_ns,
            &self.stage_storage_ns,
            &self.stage_inline_checks_ns,
        ] {
            a.store(0, Ordering::Relaxed);
        }
    }
}

pub static C1: C1Counters = C1Counters::new();

#[inline]
pub fn add_ns(counter: &AtomicU64, t0: Instant) {
    counter.fetch_add(t0.elapsed().as_nanos() as u64, Ordering::Relaxed);
}

#[inline]
pub fn add_cnt(counter: &AtomicU64, n: u64) {
    counter.fetch_add(n, Ordering::Relaxed);
}

fn ns_to_s(a: &AtomicU64) -> f64 {
    a.load(Ordering::Relaxed) as f64 * 1.0e-9
}

fn cnt(a: &AtomicU64) -> u64 {
    a.load(Ordering::Relaxed)
}

/// In-memory `LayerSource` serving real 102 m `L = final_bl - stored_base` tiles for `main` compact-tile calibration.
struct RegionLayerSource {
    grid: TileGrid,
    face: Face,
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    layer_l: Vec<f32>,
    global_min: f64,
    global_max: f64,
    held: Mutex<HashMap<(u8, u32, u32), Arc<LayerTile>>>,
}

impl RegionLayerSource {
    fn new(face: Face, x0: usize, y0: usize, w: usize, h: usize, layer_l: Vec<f32>) -> Arc<Self> {
        let layout = RegionLayout::PRODUCTION;
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        for &v in &layer_l {
            let fv = f64::from(v);
            if fv < lo {
                lo = fv;
            }
            if fv > hi {
                hi = fv;
            }
        }
        if !lo.is_finite() {
            lo = -10.0;
            hi = 10.0;
        }
        Arc::new(Self {
            grid: TileGrid {
                cells: layout.regional * LOCAL_PER_REGIONAL,
                tile: layout.tile,
                halo: layout.halo,
                radius_m: SEED_WORLD_RADIUS_M,
            },
            face,
            x0,
            y0,
            w,
            h,
            layer_l,
            global_min: lo,
            global_max: hi,
            held: Mutex::new(HashMap::new()),
        })
    }
}

impl LayerSource for RegionLayerSource {
    fn grid(&self) -> &TileGrid {
        &self.grid
    }
    fn tile(&self, face: Face, ti: u32, tj: u32) -> Result<Option<Arc<LayerTile>>, String> {
        if let Some(t) = self.held.lock().unwrap().get(&(face.0, ti, tj)) {
            return Ok(Some(Arc::clone(t)));
        }
        let n = self.grid.tile;
        let mut core = vec![0.0f32; n * n];
        if face == self.face {
            let tx0 = ti as usize * n;
            let ty0 = tj as usize * n;
            if tx0 + n > self.x0 && tx0 < self.x0 + self.w && ty0 + n > self.y0 && ty0 < self.y0 + self.h {
                for ly in 0..n {
                    let gy = ty0 + ly;
                    if gy < self.y0 || gy >= self.y0 + self.h {
                        continue;
                    }
                    for lx in 0..n {
                        let gx = tx0 + lx;
                        if gx < self.x0 || gx >= self.x0 + self.w {
                            continue;
                        }
                        core[ly * n + lx] = self.layer_l[(gy - self.y0) * self.w + (gx - self.x0)];
                    }
                }
            }
        }
        let res = Arc::new(TileResult {
            id: PassTile { face, ti, tj },
            core,
            deposited: Vec::new(),
            fill: Vec::new(),
            heights: Vec::new(),
            stats: TileStats {
                land_cells: 0,
                thermal_passes: 0,
                thermal_moving_at_cap: 0,
                eroded_m3: 0.0,
                deposited_m3: 0.0,
                exported_m3: 0.0,
                clamped_cells: 0,
            },
        });
        let made = Arc::new(LayerTile::new(res, n)?);
        self.held.lock().unwrap().insert((face.0, ti, tj), Arc::clone(&made));
        Ok(Some(made))
    }
    fn global_range(&self) -> (f64, f64) {
        (self.global_min, self.global_max)
    }
    fn id(&self) -> u64 {
        0xC100_0001
    }
}

/// Benchmarks `main`'s `compact_tile_field` (`ErodedC1` + `ErosionLayer` + `WaterHalo`, `32` cells, `1` thread)
/// across levels `12..=17` (`3 x 3` tiles around each region center, least of 3 rounds), matching
/// `spikes/local-relief/results/results.md` (`5.3–6.1 ms/tile` on the owner's machine).
fn benchmark_main_compact_tiles(
    def: &WorldDefinition,
    reg: RegionDef,
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    final_bl: &[f32],
    base_102: &[f32],
) -> Result<(f64, [f64; 6]), String> {
    let layout = RegionLayout::PRODUCTION;
    let entry = RegionEntry {
        name: reg.name.to_string(),
        face: reg.face,
        tiles_per_edge: layout.tiles_per_edge(),
        i0: 0,
        j0: 0,
        i1: 0,
        j1: 0,
    };
    let mut spec = entry.region_spec(&layout, reg.seed, SEED_WORLD_RADIUS_M, 1, region_inputs_id(def, reg.seed), false);
    spec.region = (reg.i0, reg.i1, reg.j0, reg.j1);
    spec.margin = 200;
    spec.check()?;

    let lattice = base_lattice(def, &spec, 1);
    let layer_l: Vec<f32> = final_bl.iter().zip(base_102).map(|(&z, &b)| z - b).collect();
    let src = RegionLayerSource::new(Face(reg.face), x0, y0, w, h, layer_l);
    let layer = Arc::new(ErosionLayer::new(src)?);
    let halo = Arc::new(WaterHalo::sea_only());

    let ctx = GenContext::new(def);
    let field = ErosionGenerator
        .field_c1(&ctx, BodyId::PLANET, &lattice, [0x42; 16])
        .map_err(|e| format!("field_c1: {e}"))?
        .with_layer(layer, 0.0)?
        .with_water_halo(halo)?;

    // Center direction of the region
    let nloc = (layout.regional * LOCAL_PER_REGIONAL) as f64;
    let cx = x0 as f64 + 0.5 * w as f64;
    let cy = y0 as f64 + 0.5 * h as f64;
    let s = 2.0 * (cx + 0.5) / nloc - 1.0;
    let t = 2.0 * (cy + 0.5) / nloc - 1.0;
    let dir = planet_core::cube::face_to_direction(&TangentWarp, Face(reg.face), s, t);
    let (face, fs, ft) = direction_to_face(&TangentWarp, dir);

    // Warm up layer tiles so benchmark measures pure steady-state tile generation (same as `relief_probe`)
    let mut tiles_by_level: [Vec<TileId>; 6] = Default::default();
    for (li, level) in (12u8..=17u8).enumerate() {
        let side = 1u32 << level;
        let tx = (((fs + 1.0) * 0.5 * side as f64).floor() as i64).clamp(1, side as i64 - 2);
        let ty = (((ft + 1.0) * 0.5 * side as f64).floor() as i64).clamp(1, side as i64 - 2);
        for dy in -1..=1 {
            for dx in -1..=1 {
                let tid = TileId::new(face, level, (tx + dx) as u32, (ty + dy) as u32).expect("valid tile id");
                let _ = compact_tile_field(&field, &TangentWarp, tid, 32, SEED_WORLD_RADIUS_M);
                tiles_by_level[li].push(tid);
            }
        }
    }

    // Least of 3 rounds per level (exact `results.md` methodology)
    let mut best_ms = [f64::INFINITY; 6];
    let mut checksum = 0u64;
    for _round in 0..3 {
        for (li, tids) in tiles_by_level.iter().enumerate() {
            let t0 = Instant::now();
            for &tid in tids {
                let ct = compact_tile_field(&field, &TangentWarp, tid, 32, SEED_WORLD_RADIUS_M);
                checksum = checksum.wrapping_add(ct.content_hash());
            }
            let ms_per_tile = t0.elapsed().as_secs_f64() * 1000.0 / tids.len() as f64;
            if ms_per_tile < best_ms[li] {
                best_ms[li] = ms_per_tile;
            }
        }
    }
    std::hint::black_box(checksum);
    let mean_13_17 = best_ms[1..6].iter().sum::<f64>() / 5.0;
    Ok((mean_13_17, best_ms))
}

fn save_kv(path: &Path, key: &str, s: f64, n: u64) -> Result<(), String> {
    let mut map: std::collections::BTreeMap<String, (f64, u64)> = std::collections::BTreeMap::new();
    if let Ok(txt) = std::fs::read_to_string(path) {
        for line in txt.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() == 3 {
                if let (Ok(v), Ok(c)) = (parts[1].parse::<f64>(), parts[2].parse::<u64>()) {
                    map.insert(parts[0].to_string(), (v, c));
                }
            }
        }
    }
    map.insert(key.to_string(), (s, n));
    let mut out = String::new();
    for (k, (v, c)) in map {
        out.push_str(&format!("{k} {v:.6} {c}\n"));
    }
    std::fs::write(path, out).map_err(|e| format!("write {}: {e}", path.display()))
}

fn load_kv(path: &Path) -> std::collections::BTreeMap<String, (f64, u64)> {
    let mut map = std::collections::BTreeMap::new();
    if let Ok(txt) = std::fs::read_to_string(path) {
        for line in txt.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() == 3 {
                if let (Ok(v), Ok(c)) = (parts[1].parse::<f64>(), parts[2].parse::<u64>()) {
                    map.insert(parts[0].to_string(), (v, c));
                }
            }
        }
    }
    map
}

fn region_local_box(def: &WorldDefinition, reg: RegionDef, margin: usize) -> Result<(usize, usize, usize, usize, usize), String> {
    let layout = RegionLayout::PRODUCTION;
    let entry = RegionEntry {
        name: reg.name.to_string(),
        face: reg.face,
        tiles_per_edge: layout.tiles_per_edge(),
        i0: 0,
        j0: 0,
        i1: 0,
        j1: 0,
    };
    let mut spec = entry.region_spec(&layout, reg.seed, SEED_WORLD_RADIUS_M, 1, region_inputs_id(def, reg.seed), false);
    spec.region = (reg.i0, reg.i1, reg.j0, reg.j1);
    spec.margin = margin;
    spec.check()?;
    let t = layout.tile;
    let tiles = spec.tiles();
    let ti0 = tiles.iter().map(|id| id.ti).min().ok_or("no tiles")?;
    let ti1 = tiles.iter().map(|id| id.ti).max().ok_or("no tiles")?;
    let tj0 = tiles.iter().map(|id| id.tj).min().ok_or("no tiles")?;
    let tj1 = tiles.iter().map(|id| id.tj).max().ok_or("no tiles")?;
    Ok((
        ti0 as usize * t,
        tj0 as usize * t,
        (ti1 - ti0 + 1) as usize * t,
        (tj1 - tj0 + 1) as usize * t,
        spec.local(),
    ))
}

/// Runs the complete Spec v19 Check C1 generation cost audit on 1 thread with an empty cache.
/// Supports `--phase base814 | base204_ref | base102 | compute | all`.
pub fn run_cost_audit(region_names: &[&str], margin: usize, cache_dir: &Path, phase: &str) -> Result<(), String> {
    let reg = find_region(region_names[0]).ok_or_else(|| format!("unknown region {}", region_names[0]))?;
    let kv_path = cache_dir.join(format!("c1_base_{}.txt", reg.name));

    if phase == "base814" || phase == "all" {
        if cache_dir.exists() {
            std::fs::remove_dir_all(cache_dir).map_err(|e| format!("rm {}: {e}", cache_dir.display()))?;
        }
    }
    std::fs::create_dir_all(cache_dir).map_err(|e| format!("mkdir {}: {e}", cache_dir.display()))?;

    let mut params = Params::default();
    params.margin = margin;
    params.threads = 1;
    params.switches.fine_base = true;
    params.switches.mesh_erosion = true;
    params.switches.fixed_rivers = true;
    params.switches.real_exits = true;
    params.switches.basin_crossings = true;
    params.switches.l13_hollows = true;
    params.switches.lakes = true;
    params.switches.smooth_courses = true;
    params.switches.analytical_valleys = true;
    params.switches.meanders = true;

    println!("==========================================================================");
    println!("  SPEC v19 CHECK C1 — GENERATION COST AUDIT (1 THREAD, EMPTY CACHE)");
    println!("  region={}, phase={}, margin={}, cache={}", reg.name, phase, margin, cache_dir.display());
    println!("==========================================================================");

    // Build read-only world inputs (1T on `all` or `world1t`, 4T on sub-phases to keep each phase < 5 min)
    let world_threads = if phase == "all" || phase == "world1t" { 1 } else { 4 };
    let t_world = Instant::now();
    let def = WorldDefinition::single_planet(SEED_WORLD_RADIUS_M, reg.seed);
    let inputs = class_inputs(&def, reg.seed, world_threads);
    inputs.lithology();
    let _ = inputs.orography();
    let world_s = t_world.elapsed().as_secs_f64();
    println!(
        "  [C1 WORLD INPUTS] seed={} ({}T): {:.2}s (RSS={:.0} MiB)",
        reg.seed,
        world_threads,
        world_s,
        peak_rss_mib()
    );
    if phase == "world1t" {
        return Ok(());
    }

    let layout = RegionLayout::PRODUCTION;
    let cell_m = planet_cache::window_reads::CELL_M;

    if phase == "base814" {
        C1.reset();
        let ri0 = reg.i0 - margin;
        let rj0 = reg.j0 - margin;
        let rw = reg.i1 + margin - ri0 + 1;
        let rh = reg.j1 + margin - rj0 + 1;
        let dx_814 = cell_m * LOCAL_PER_REGIONAL as f64;
        let mesh = crate::voronoi::CompactVoronoi::build(
            reg.seed,
            reg.face,
            crate::mesh_erosion::LEVEL_TAG_814,
            layout.regional,
            dx_814,
            ri0,
            rj0,
            rw,
            rh,
            1,
        );
        let _ = crate::mesh_erosion::load_or_eval_mesh_base(&inputs, &mesh, 4, 1, cache_dir)?;
        let _ = crate::water_plan::load_or_build_coarse_exits(&inputs, reg.seed, layout.regional, 1, cache_dir)?;
        let b8_s = ns_to_s(&C1.base_814_ns);
        let b8_n = cnt(&C1.base_814_samples);
        let ex_s = ns_to_s(&C1.base_coarse_exits_ns);
        let ex_n = cnt(&C1.base_coarse_exits_samples);
        save_kv(&kv_path, "base_814", b8_s, b8_n)?;
        save_kv(&kv_path, "base_exits", ex_s, ex_n)?;
        println!(
            "  [PHASE base814 DONE {}] base_814={:.2}s ({} samples, {:.3} us/sample) | coarse_exits={:.2}s ({} samples, {:.3} us/sample)",
            reg.name,
            b8_s,
            b8_n,
            b8_s * 1e6 / b8_n.max(1) as f64,
            ex_s,
            ex_n,
            ex_s * 1e6 / ex_n.max(1) as f64
        );
        return Ok(());
    }

    if phase == "base204_ref" {
        C1.reset();
        let (x0, y0, w, h, nloc) = region_local_box(&def, reg, margin)?;
        let face_204 = layout.regional * crate::mesh_erosion::FINE204_PER_814;
        let dx_204 = cell_m * crate::mesh_erosion::LOCAL_PER_204 as f64;
        let m204 = params.margin_204_cells;
        let i0_204 = (x0 / crate::mesh_erosion::LOCAL_PER_204).saturating_sub(m204);
        let j0_204 = (y0 / crate::mesh_erosion::LOCAL_PER_204).saturating_sub(m204);
        let w_204 = w / crate::mesh_erosion::LOCAL_PER_204 + 2 * m204;
        let h_204 = h / crate::mesh_erosion::LOCAL_PER_204 + 2 * m204;
        let mesh204 = crate::voronoi::CompactVoronoi::build(
            reg.seed,
            reg.face,
            crate::mesh_erosion::LEVEL_TAG_204,
            face_204,
            dx_204,
            i0_204,
            j0_204,
            w_204,
            h_204,
            1,
        );
        let _ = crate::mesh_erosion::load_or_eval_mesh_base(&inputs, &mesh204, 2, 1, cache_dir)?;
        let _ = crate::base_cache::load_or_eval_ref_base(&inputs, reg.seed, Face(reg.face), nloc, x0, y0, w, h, 1, cache_dir)?;
        let b2_s = ns_to_s(&C1.base_204_ns);
        let b2_n = cnt(&C1.base_204_samples);
        let br_s = ns_to_s(&C1.base_ref_ns);
        let br_n = cnt(&C1.base_ref_samples);
        save_kv(&kv_path, "base_204", b2_s, b2_n)?;
        save_kv(&kv_path, "base_ref", br_s, br_n)?;
        println!(
            "  [PHASE base204_ref DONE {}] base_204={:.2}s ({} samples, {:.3} us/sample) | ref_base={:.2}s ({} samples, {:.3} us/sample)",
            reg.name,
            b2_s,
            b2_n,
            b2_s * 1e6 / b2_n.max(1) as f64,
            br_s,
            br_n,
            br_s * 1e6 / br_n.max(1) as f64
        );
        return Ok(());
    }

    if phase == "base102" {
        C1.reset();
        let (x0, y0, w, h, nloc) = region_local_box(&def, reg, margin)?;
        let _ = crate::base_cache::load_or_eval_avg102_2x2(&inputs, reg.seed, Face(reg.face), nloc, x0, y0, w, h, 1, cache_dir)?;
        let b1_s = ns_to_s(&C1.base_102_ns);
        let b1_n = cnt(&C1.base_102_samples);
        save_kv(&kv_path, "base_102", b1_s, b1_n)?;
        println!(
            "  [PHASE base102 DONE {}] base_102={:.2}s ({} samples, {:.3} us/sample)",
            reg.name,
            b1_s,
            b1_n,
            b1_s * 1e6 / b1_n.max(1) as f64
        );
        return Ok(());
    }

    // `compute` or `all` phase: run full 1-thread pipeline, merge saved empty-cache base timings, calibrate main compact_tile_field, print planet scaling!
    C1.reset();
    println!("\n>>> [C1 1T PIPELINE] Baking {} (margin={})...", reg.name, margin);
    let t_run = Instant::now();
    let run = run_mesh_approach_c(&def, &inputs, reg, &params, cache_dir)?;
    let run_wall_s = t_run.elapsed().as_secs_f64();

    let t_chk = Instant::now();
    let ref_z = &run.stages[0].z;
    let final_st = run.stage("08_final_bl").ok_or("missing 08_final_bl")?;
    let lm = run.lake_mask_l.iter().any(|&v| v != 0).then_some(run.lake_mask_l.as_slice());
    let (_m, _h) = evaluate_stage(&final_st.id, &final_st.z, ref_z, run.w, run.h, run.cell_m, &params, lm);
    let post_check_s = t_chk.elapsed().as_secs_f64();

    let saved = load_kv(&kv_path);
    let pick = |live_s: f64, live_n: u64, k: &str| -> (f64, u64) {
        if live_n > 0 {
            (live_s, live_n)
        } else if let Some(&(sv, sn)) = saved.get(k) {
            (sv, sn)
        } else {
            (live_s, live_n)
        }
    };

    let (base_ref_s, base_ref_n) = pick(ns_to_s(&C1.base_ref_ns), cnt(&C1.base_ref_samples), "base_ref");
    let (base_102_s, base_102_n) = pick(ns_to_s(&C1.base_102_ns), cnt(&C1.base_102_samples), "base_102");
    let (base_814_s, base_814_n) = pick(ns_to_s(&C1.base_814_ns), cnt(&C1.base_814_samples), "base_814");
    let (base_204_s, base_204_n) = pick(ns_to_s(&C1.base_204_ns), cnt(&C1.base_204_samples), "base_204");
    let (base_exits_s, base_exits_n) = pick(ns_to_s(&C1.base_coarse_exits_ns), cnt(&C1.base_coarse_exits_samples), "base_exits");
    let base_rivers_s = ns_to_s(&C1.base_rivers_ns);
    let base_rivers_n = cnt(&C1.base_rivers_samples);
    let base_stored611_s = ns_to_s(&C1.base_stored611_ns);
    let base_checks_s = ns_to_s(&C1.base_checks_ns);
    let base_checks_n = cnt(&C1.base_checks_samples);

    let live_b8_s = ns_to_s(&C1.base_814_ns);
    let live_b2_s = ns_to_s(&C1.base_204_ns);
    let live_ex_s = ns_to_s(&C1.base_coarse_exits_ns);

    let stage_814_tot = ns_to_s(&C1.stage_814_total_ns);
    let smooth_814_s = ns_to_s(&C1.stage_814_smooth_ns);
    let bends_814_s = ns_to_s(&C1.stage_814_bends_ns);
    let stage_204_g = ns_to_s(&C1.stage_204_ground_ns);
    let lakes_s = ns_to_s(&C1.stage_204_lakes_ns) + ns_to_s(&C1.stage_102_lakes_ns);
    let rivers_204_tot = ns_to_s(&C1.stage_rivers_204_ns);
    let valleys_s = ns_to_s(&C1.stage_valleys_ns);
    let storage_s = ns_to_s(&C1.stage_storage_ns);
    let inline_checks_s = ns_to_s(&C1.stage_inline_checks_ns);

    let lvl814_compute_s = (stage_814_tot - live_b8_s - live_ex_s - smooth_814_s - bends_814_s).max(0.0);
    let lvl204_compute_s = (stage_204_g - live_b2_s).max(0.0);
    let rivers_204_compute_s = (rivers_204_tot - base_rivers_s).max(0.0);
    let rivers_bends_compute_s = smooth_814_s + bends_814_s + rivers_204_compute_s;
    let checks_s = inline_checks_s + post_check_s;

    let gen_base_read_s = base_814_s + base_204_s + base_102_s + base_rivers_s + base_stored611_s;
    let gen_compute_s = lvl814_compute_s + lvl204_compute_s + rivers_bends_compute_s + lakes_s + valleys_s + storage_s;
    let gen_total_empty_s = gen_base_read_s + gen_compute_s;
    let gen_total_cached_base_s = gen_compute_s + base_rivers_s + base_stored611_s;

    println!("\n--- [C1 BREAKDOWN: {} (1 thread, empty cache)] ---", reg.name);
    println!("  Compute-phase harness wall (cached base files, incl. inline checks): {:.2}s", run_wall_s);
    println!(
        "  Base read — 814m (4x4):    {:7.2}s  ({:10} samples, {:.3} us/sample)",
        base_814_s,
        base_814_n,
        base_814_s * 1e6 / base_814_n.max(1) as f64
    );
    println!(
        "  Base read — 204m (2x2):    {:7.2}s  ({:10} samples, {:.3} us/sample)",
        base_204_s,
        base_204_n,
        base_204_s * 1e6 / base_204_n.max(1) as f64
    );
    println!(
        "  Base read — 102m (2x2):    {:7.2}s  ({:10} samples, {:.3} us/sample)",
        base_102_s,
        base_102_n,
        base_102_s * 1e6 / base_102_n.max(1) as f64
    );
    println!(
        "  Base read — rivers fit:    {:7.2}s  ({:10} samples, {:.3} us/sample)",
        base_rivers_s,
        base_rivers_n,
        base_rivers_s * 1e6 / base_rivers_n.max(1) as f64
    );
    println!("  Base read — B_611m store:  {:7.2}s  (base_lattice + C1 eval for Rule 34 L=z-B)", base_stored611_s);
    println!(
        "  [One-time] coarse_exits:   {:7.2}s  ({:10} samples; prototype window only, not in landmass solve)",
        base_exits_s, base_exits_n
    );
    println!(
        "  [Harness]  ref_base 102m:  {:7.2}s  ({:10} samples; harness only, excluded from generation)",
        base_ref_s, base_ref_n
    );
    println!(
        "  [Checks]   base in checks: {:7.2}s  ({:10} samples; excluded from generation)",
        base_checks_s, base_checks_n
    );
    println!("  ----------------------------------------------------------------------");
    println!("  Stage — 814m level:        {:7.2}s  (mesh + plan {:.2}s + erosion, excl. base_814 & bends)", lvl814_compute_s, ns_to_s(&C1.stage_814_plan_ns));
    println!("  Stage — 204m level:        {:7.2}s  (mesh + L13 + erosion + MLS->102m, excl. base_204)", lvl204_compute_s);
    println!(
        "  Stage — rivers & bends:    {:7.2}s  (smooth814={:.2}s + bends814={:.2}s + rivers204={:.2}s)",
        rivers_bends_compute_s, smooth_814_s, bends_814_s, rivers_204_compute_s
    );
    println!("  Stage — lakes:             {:7.2}s  (204m={:.2}s + 102m={:.2}s)", lakes_s, ns_to_s(&C1.stage_204_lakes_ns), ns_to_s(&C1.stage_102_lakes_ns));
    println!("  Stage — valleys + store:   {:7.2}s  (valleys={:.2}s + Rule34 i16={:.2}s)", valleys_s + storage_s, valleys_s, storage_s);
    println!("  Stage — checks (excluded): {:7.2}s  (inline={:.2}s + evaluate_stage={:.2}s)", checks_s, inline_checks_s, post_check_s);
    println!("  ======================================================================");
    println!(
        "  GENERATION TOTAL (empty cache, excl. ref_base/exits/checks): {:.2}s  (base={:.2}s [{:.1}%] + compute={:.2}s [{:.1}%])",
        gen_total_empty_s,
        gen_base_read_s,
        100.0 * gen_base_read_s / gen_total_empty_s.max(1e-9),
        gen_compute_s,
        100.0 * gen_compute_s / gen_total_empty_s.max(1e-9),
    );
    println!(
        "  GENERATION TOTAL (cached base 814/204/102):                  {:.2}s  | peak RSS={:.0} MiB",
        gen_total_cached_base_s,
        peak_rss_mib()
    );

    // 4. Main compact-tile calibration in the SAME 1-thread run (`results.md`: 5.3–6.1 ms/tile)
    let base_102 = run.stage("02_base").ok_or("missing 02_base")?.z.clone();
    let (vm_ms, by_lvl) = benchmark_main_compact_tiles(&def, reg, run.x0, run.y0, run.w, run.h, &final_st.z, &base_102)?;
    let ratio_lo = 5.3 / vm_ms;
    let ratio_hi = 6.1 / vm_ms;
    println!("\n==========================================================================");
    println!("  [C1 CALIBRATION {}] main compact_tile_field (ErodedC1+Layer+Halo, 32 cells, 1T)", reg.name);
    println!(
        "  ms/tile (least of 3): L12={:.2} | L13={:.2} L14={:.2} L15={:.2} L16={:.2} L17={:.2} | mean(L13..17)={:.2} ms/tile",
        by_lvl[0], by_lvl[1], by_lvl[2], by_lvl[3], by_lvl[4], by_lvl[5], vm_ms
    );
    println!(
        "  vs owner's 5.3–6.1 ms/tile (results.md) -> owner/VM time factor = {:.3}x .. {:.3}x",
        ratio_lo, ratio_hi
    );

    // 3. Planet scaling (Earth-size planet, R=6371 km, 30% land = 153.02M km^2)
    let earth_land_km2 = 0.30 * 4.0 * std::f64::consts::PI * (SEED_WORLD_RADIUS_M * 1e-3).powi(2);
    let dx814_km = 8.0 * 0.1018;
    let cell814_km2 = dx814_km * dx814_km;
    let earth_land_814_cells = earth_land_km2 / cell814_km2;
    let win814_cells = (192 + 2 * margin) * (192 + 2 * margin);
    let core_km2 = (1536.0_f64 * 0.1018).powi(2);
    let n_land_tiles = earth_land_km2 / core_km2;
    let scale_814 = earth_land_814_cells / win814_cells as f64;
    let overlap_area_factor = ((1536.0_f64 + 2.0 * 148.0) / 1536.0).powi(2);

    let h_base_814 = base_814_s * scale_814 / 3600.0;
    let h_base_204 = base_204_s * n_land_tiles / 3600.0;
    let h_base_102 = base_102_s * n_land_tiles / 3600.0;
    let h_base_riv = base_rivers_s * (n_land_tiles / overlap_area_factor) / 3600.0;
    let h_base_611 = base_stored611_s * n_land_tiles / 3600.0;
    let h_base_tot = h_base_814 + h_base_204 + h_base_102 + h_base_riv + h_base_611;

    let h_814_comp = lvl814_compute_s * scale_814 / 3600.0;
    let h_bends_814 = (smooth_814_s + bends_814_s) * scale_814 / 3600.0;
    let h_204_comp = lvl204_compute_s * n_land_tiles / 3600.0;
    let h_riv_204 = rivers_204_compute_s * (n_land_tiles / overlap_area_factor) / 3600.0;
    let h_lakes = lakes_s * (n_land_tiles / overlap_area_factor) / 3600.0;
    let h_valleys = (valleys_s + storage_s) * n_land_tiles / 3600.0;
    let h_comp_tot = h_814_comp + h_bends_814 + h_204_comp + h_riv_204 + h_lakes + h_valleys;
    let h_all_vm = h_base_tot + h_comp_tot;

    println!("\n  [C1 PLANET SCALING — {} -> Earth 30% land ({:.2}M km2, {:.0} tiles, scale814={:.1}x, ovlp={:.2}x)]",
        reg.name, earth_land_km2 * 1e-6, n_land_tiles, scale_814, overlap_area_factor);
    println!(
        "    VM 1T CPU-h — base reads: {:6.1}h (814m={:.1}h, 204m={:.1}h, 102m={:.1}h, riv={:.2}h, B611={:.1}h)",
        h_base_tot, h_base_814, h_base_204, h_base_102, h_base_riv, h_base_611
    );
    println!(
        "    VM 1T CPU-h — compute:    {:6.1}h (814m={:.1}h, bends814={:.1}h, 204m={:.1}h, riv204={:.1}h, lakes={:.1}h, valleys+store={:.1}h)",
        h_comp_tot, h_814_comp, h_bends_814, h_204_comp, h_riv_204, h_lakes, h_valleys
    );
    println!("    VM 1T CPU-h — TOTAL:      {:6.1}h  (base={:.1}%, compute={:.1}%)", h_all_vm, 100.0 * h_base_tot / h_all_vm, 100.0 * h_comp_tot / h_all_vm);
    println!(
        "    Owner machine (1T CPU-h): {:.1} – {:.1} h  (compute-only: {:.1} – {:.1} h)",
        h_all_vm * ratio_lo, h_all_vm * ratio_hi, h_comp_tot * ratio_lo, h_comp_tot * ratio_hi
    );
    println!(
        "    Owner machine (18T wall): {:.2} – {:.2} h  (compute-only: {:.2} – {:.2} h)  [BUDG-014 = 9.6 h]",
        h_all_vm * ratio_lo / 18.0, h_all_vm * ratio_hi / 18.0, h_comp_tot * ratio_lo / 18.0, h_comp_tot * ratio_hi / 18.0
    );

    let mem = audit_landmass_memory(512, 1);
    println!(
        "\n  [C1 MEMORY] peak RSS={:.0} MiB | Voronoi layout={} B/site (persistent={} + transient={}) | measured heap={:.2} B/site | 143M landmass={:.2} GiB (budget <= 12 GiB)",
        peak_rss_mib(),
        mem.total_b_per_site,
        mem.persistent_b_per_site,
        mem.transient_b_per_site,
        mem.measured_sample_b_per_site,
        mem.projected_143m_gib,
    );
    println!("==========================================================================");
    Ok(())
}
