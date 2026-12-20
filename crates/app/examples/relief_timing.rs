//! Quiet compact-tile generation timing harness (`cargo xtask relief-timing`, TEST-248, S-Erosion-10 E2-2).
//!
//! Compares `main` (crease band) against `recipes-r2` local relief (`noise`, `stamps` mixed rock=stamps/meadow=noise, and
//! `stamps-all` rock=stamps/meadow=stamps for D2) over the 5 SPIKE-166 bench places across levels 12-17 and 14-17 separately,
//! at 1 thread and N threads (default 20), taking the least of 3 interleaved rounds, and verifying 1T/NT bit-equality (`CON-14`,
//! `CON-30`). Run real measurements only in an owner-confirmed quiet window (`cargo xtask relief-timing`); `--smoke` is a fast
//! sanity check, never a measurement.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;

use planet::regionedit;
use planet::worldfield::{load_world, WorldTerrain};
use planet_cache::regions_file::RegionLayout;
use planet_core::cube::{FaceMapping, TangentWarp};
use planet_core::{Face, PlanetFixed, TileId, Vec3, EARTH_RADIUS_M as RADIUS_M};
use planet_frame::camera::Camera;
use planet_frame::pipeline::residency_of;
use planet_frame::{plan_terrain_par, LodParams, SelectionCache, TerrainRequest, TerrainView};
use planet_generators::bake::tile::TileGrid;
use planet_generators::compact::compact_tile_field;
use planet_generators::erosion_layer::{ErosionLayer, LayerSource, LayerTile};
use planet_generators::height::HeightField;
use planet_generators::height_fields::ErosionSwitch;
use planet_generators::water_halo::WaterHalo;
use planet_world_def::relief::{Method, ReliefTable, StampTerms};
use planet_world_def::{BodyId, WorldDefinition};

const SEED: u64 = 14;
const LEVELS_ALL: [u8; 6] = [12, 13, 14, 15, 16, 17];
const LEVELS_FINE: [u8; 4] = [14, 15, 16, 17];
const OVERHEAD_GATE_PCT: f64 = 25.0;

#[derive(Clone, Copy)]
struct Place {
    name: &'static str,
    lat_deg: f64,
    lon_deg: f64,
    meadow_dominated: bool,
}

/// The five SPIKE-166 round-2 benchmark places across the four bench regions (`alpine`, `hills`, `piedmont`, `coast`).
const PLACES: [Place; 5] = [
    Place { name: "alpine-f35510", lat_deg: -38.259779, lon_deg: -161.631079, meadow_dominated: true },
    Place { name: "alpine-f47911", lat_deg: -38.072516624, lon_deg: -161.378062363, meadow_dominated: false },
    Place { name: "hills", lat_deg: 22.578622, lon_deg: -25.296075, meadow_dominated: true },
    Place { name: "piedmont", lat_deg: 18.625197, lon_deg: -0.433236, meadow_dominated: false },
    Place { name: "coast", lat_deg: -1.3957, lon_deg: 7.0313, meadow_dominated: true },
];

struct Config {
    regions: Option<PathBuf>,
    allow_memory_bake: bool,
    global_res: u32,
    noise: PathBuf,
    stamps: PathBuf,
    threads: usize,
    rounds: usize,
    cells: u32,
    out: PathBuf,
    smoke: bool,
}

fn parse_args() -> Result<Config, String> {
    let mut c = Config {
        regions: None,
        allow_memory_bake: false,
        global_res: 128,
        noise: PathBuf::from("crates/world-def/tests/fixtures/relief_r2_noise.toml"),
        stamps: PathBuf::from("crates/world-def/tests/fixtures/relief_r2_stamps.toml"),
        threads: 20,
        rounds: 3,
        cells: 32,
        out: PathBuf::from("target/review/relief-timing/latest"),
        smoke: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        let mut value = |name: &str| it.next().ok_or_else(|| format!("{name} needs a value"));
        match a.as_str() {
            "--regions" => c.regions = Some(PathBuf::from(value("--regions")?)),
            "--allow-memory-bake" => c.allow_memory_bake = true,
            "--global-res" => {
                c.global_res = value("--global-res")?.parse().map_err(|_| "--global-res must be an integer".to_string())?;
            }
            "--noise" => c.noise = PathBuf::from(value("--noise")?),
            "--stamps" => c.stamps = PathBuf::from(value("--stamps")?),
            "--threads" => {
                c.threads = value("--threads")?.parse().map_err(|_| "--threads must be an integer".to_string())?;
            }
            "--rounds" => {
                c.rounds = value("--rounds")?.parse().map_err(|_| "--rounds must be an integer".to_string())?;
            }
            "--cells" => {
                c.cells = value("--cells")?.parse().map_err(|_| "--cells must be an integer".to_string())?;
            }
            "--out" => c.out = PathBuf::from(value("--out")?),
            "--smoke" => c.smoke = true,
            other => return Err(format!("unknown option '{other}'")),
        }
    }
    if c.regions.is_none() && !c.allow_memory_bake {
        return Err("pass --regions FILE or --allow-memory-bake".into());
    }
    if c.threads == 0 || c.rounds == 0 {
        return Err("--threads and --rounds must be >= 1".into());
    }
    Ok(c)
}

fn git_commit() -> String {
    std::process::Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map_or_else(|| "unknown".into(), |o| String::from_utf8_lossy(&o.stdout).trim().to_string())
}

/// Builds the 3x3 (or 1x1 under `--smoke`) tile grid around `place` at `level`.
fn tiles_around(place: Place, level: u8, half_span: i32) -> Vec<TileId> {
    let dir = Vec3::from_lat_lon(place.lat_deg.to_radians(), place.lon_deg.to_radians());
    let centre = TileId::from_direction(&TangentWarp, dir, level);
    let side = 1i64 << level;
    let cx = i64::from(centre.x());
    let cy = i64::from(centre.y());
    let mut out = Vec::new();
    for dy in -half_span..=half_span {
        for dx in -half_span..=half_span {
            let nx = (cx + i64::from(dx)).clamp(0, side - 1) as u32;
            let ny = (cy + i64::from(dy)).clamp(0, side - 1) as u32;
            if let Some(t) = TileId::new(centre.face(), level, nx, ny) {
                out.push(t);
            }
        }
    }
    out
}

#[derive(Clone, Copy)]
struct TileEntry {
    tile: TileId,
    level_idx: usize,
    place_idx: usize,
    meadow_dominated: bool,
}

fn build_workload(smoke: bool) -> Vec<TileEntry> {
    let half_span = if smoke { 0 } else { 1 };
    let mut entries = Vec::new();
    for (level_idx, &level) in LEVELS_ALL.iter().enumerate() {
        for (place_idx, &place) in PLACES.iter().enumerate() {
            for tile in tiles_around(place, level, half_span) {
                entries.push(TileEntry { tile, level_idx, place_idx, meadow_dominated: place.meadow_dominated });
            }
        }
    }
    entries
}

/// Builds the `stamps-all` table (rock=stamps, meadow=stamps with `stamp = "meadow"`, `cell_m = 96`, `texel_m = 2`,
/// matching SPIKE-166 `recipes-r2.txt`) from the `recipes-r2` stamps table so D2 can compare meadow noise vs meadow stamps directly.
fn make_stamps_all_table(stamps_table: &ReliefTable) -> Result<ReliefTable, String> {
    let mut t = stamps_table.clone();
    let mut converted = false;
    for r in &mut t.recipes {
        if r.name == "meadow" {
            r.method = Method::Stamps(StampTerms { stamp: "meadow".into(), cell_m: 96.0, texel_m: 2.0 });
            converted = true;
        }
    }
    if !converted {
        return Err("stamps fixture has no 'meadow' recipe to convert for D2 stamps-all".into());
    }
    Ok(t)
}

fn time_tiles_1t(field: &dyn HeightField, tiles: &[TileId], cells: u32) -> (f64, Vec<u64>) {
    let mut hashes = Vec::with_capacity(tiles.len());
    let started = Instant::now();
    for &tile in tiles {
        let built = compact_tile_field(field, &TangentWarp, tile, cells, RADIUS_M);
        hashes.push(built.content_hash());
    }
    let ms = started.elapsed().as_secs_f64() * 1000.0;
    (ms, hashes)
}

fn time_tiles_nt(field: &dyn HeightField, tiles: &[TileId], cells: u32, threads: usize) -> (f64, Vec<u64>) {
    let n = tiles.len();
    let workers = threads.clamp(1, n.max(1));
    let next = AtomicUsize::new(0);
    let slots: Vec<std::sync::atomic::AtomicU64> = (0..n).map(|_| std::sync::atomic::AtomicU64::new(0)).collect();
    let started = Instant::now();
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= n {
                    break;
                }
                let built = compact_tile_field(field, &TangentWarp, tiles[i], cells, RADIUS_M);
                slots[i].store(built.content_hash(), Ordering::Relaxed);
            });
        }
    });
    let ms = started.elapsed().as_secs_f64() * 1000.0;
    let hashes = slots.into_iter().map(|a| a.into_inner()).collect();
    (ms, hashes)
}

fn time_viewer_tiles_1t(world: &WorldTerrain, tiles: &[TileId], cells: u32) -> Result<(f64, Vec<u64>), String> {
    let mut hashes = Vec::with_capacity(tiles.len());
    let started = Instant::now();
    for &tile in tiles {
        let field = world.field()?;
        let built = compact_tile_field(field.as_ref(), &TangentWarp, tile, cells, RADIUS_M);
        hashes.push(built.content_hash());
    }
    Ok((started.elapsed().as_secs_f64() * 1000.0, hashes))
}

fn time_viewer_tiles_nt(world: &WorldTerrain, tiles: &[TileId], cells: u32, threads: usize) -> Result<(f64, Vec<u64>), String> {
    let n = tiles.len();
    let workers = threads.clamp(1, n.max(1));
    let next = AtomicUsize::new(0);
    let slots: Vec<std::sync::atomic::AtomicU64> = (0..n).map(|_| std::sync::atomic::AtomicU64::new(0)).collect();
    let err: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
    let started = Instant::now();
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= n {
                    break;
                }
                match world.field() {
                    Ok(field) => {
                        let built = compact_tile_field(field.as_ref(), &TangentWarp, tiles[i], cells, RADIUS_M);
                        slots[i].store(built.content_hash(), Ordering::Relaxed);
                    }
                    Err(e) => {
                        let mut g = err.lock().expect("err lock");
                        if g.is_none() {
                            *g = Some(e);
                        }
                        break;
                    }
                }
            });
        }
    });
    let ms = started.elapsed().as_secs_f64() * 1000.0;
    if let Some(e) = err.into_inner().expect("err lock") {
        return Err(e);
    }
    let hashes = slots.into_iter().map(|a| a.into_inner()).collect();
    Ok((ms, hashes))
}

fn build_plan_requests(cells: u32, max_height_m: f64) -> Vec<TerrainRequest> {
    let lod = LodParams {
        cells,
        max_level: 17,
        viewport_h_px: 720.0,
        tau_px: 4.0,
        max_height_m: LodParams::earth_1080p().max_height_m.max(max_height_m + 200.0),
        ..LodParams::earth_1080p()
    };
    PLACES
        .iter()
        .map(|p| {
            let dir = Vec3::from_lat_lon(p.lat_deg.to_radians(), p.lon_deg.to_radians());
            let camera =
                Camera::at_surface_point(PlanetFixed(dir * (RADIUS_M + 2_500.0)), Vec3::new(0.0, 1.0, 0.0), 0.35, 1.0, 16.0 / 9.0, 1.0);
            TerrainRequest {
                camera,
                size: (1280, 720),
                view: TerrainView::Level,
                lod: lod.clone(),
                face_mapping: TangentWarp.id().to_string(),
                seed: SEED,
            }
        })
        .collect()
}

fn time_viewer_plans(
    world: &WorldTerrain,
    requests: &[TerrainRequest],
    par: &dyn planet_core::par::Par,
) -> Result<(f64, Vec<usize>), String> {
    let mut cache = SelectionCache::default();
    let mut nodes = Vec::with_capacity(requests.len());
    let started = Instant::now();
    for req in requests {
        let f_plan = world.field()?;
        let plan = plan_terrain_par(req, f_plan.as_ref(), &mut cache, par).map_err(|e| format!("plan_terrain_par: {e:?}"))?;
        let f_res = world.field()?;
        let res = residency_of(req, f_res.as_ref(), &mut cache).map_err(|e| format!("residency_of: {e:?}"))?;
        nodes.push(plan.nodes.len() ^ (res.tiles.len() << 16));
    }
    Ok((started.elapsed().as_secs_f64() * 1000.0, nodes))
}

struct ProdPathStats {
    name: &'static str,
    best_plan_1t_ms: f64,
    best_plan_nt_ms: f64,
    best_tile_1t_ms: f64,
    best_tile_nt_ms: f64,
    rebuilds: u64,
    bit_equal: bool,
}

struct VariantStats {
    name: &'static str,
    note: &'static str,
    /// Best (least of rounds) total wall ms per batch.
    best_12_17_1t_ms: f64,
    best_12_17_nt_ms: f64,
    best_14_17_1t_ms: f64,
    best_14_17_nt_ms: f64,
    /// Best (least of rounds) per-level 1T ms/tile.
    best_level_1t_ms_per_tile: [f64; 6],
    /// Best (least of rounds) per-place 1T ms/tile on levels 14-17.
    best_place_14_17_1t_ms_per_tile: [f64; 5],
    /// Best (least of rounds) D2 meadow-subset (`hills` + `coast` + `alpine-f35510`) total ms.
    best_meadow_12_17_1t_ms: f64,
    best_meadow_12_17_nt_ms: f64,
    best_meadow_14_17_1t_ms: f64,
    best_meadow_14_17_nt_ms: f64,
    /// Max `tile_deviation_bound_m` observed per level 12..=20.
    deviation_bound_m: [f64; 9],
    bit_equal: bool,
}

impl VariantStats {
    fn new(name: &'static str, note: &'static str) -> Self {
        Self {
            name,
            note,
            best_12_17_1t_ms: f64::INFINITY,
            best_12_17_nt_ms: f64::INFINITY,
            best_14_17_1t_ms: f64::INFINITY,
            best_14_17_nt_ms: f64::INFINITY,
            best_level_1t_ms_per_tile: [f64::INFINITY; 6],
            best_place_14_17_1t_ms_per_tile: [f64::INFINITY; 5],
            best_meadow_12_17_1t_ms: f64::INFINITY,
            best_meadow_12_17_nt_ms: f64::INFINITY,
            best_meadow_14_17_1t_ms: f64::INFINITY,
            best_meadow_14_17_nt_ms: f64::INFINITY,
            deviation_bound_m: [0.0; 9],
            bit_equal: true,
        }
    }
}

fn pct(v: f64, base: f64) -> f64 {
    (v / base - 1.0) * 100.0
}

/// Empty erosion layer for `--allow-memory-bake` / `--smoke` so the full `ErosionField` + `LocalRelief` stage runs without a regions store.
struct ZeroLayer(TileGrid);

impl LayerSource for ZeroLayer {
    fn grid(&self) -> &TileGrid {
        &self.0
    }
    fn tile(&self, _face: Face, _ti: u32, _tj: u32) -> Result<Option<Arc<LayerTile>>, String> {
        Ok(None)
    }
    fn global_range(&self) -> (f64, f64) {
        (0.0, 0.0)
    }
    fn id(&self) -> u64 {
        1
    }
}

fn run() -> Result<(), String> {
    let cfg = parse_args()?;
    let commit = git_commit();
    let entries = build_workload(cfg.smoke);
    let tiles_all: Vec<TileId> = entries.iter().map(|e| e.tile).collect();
    let tiles_fine: Vec<TileId> = entries.iter().filter(|e| LEVELS_FINE.contains(&e.tile.level())).map(|e| e.tile).collect();
    let tiles_meadow_all: Vec<TileId> = entries.iter().filter(|e| e.meadow_dominated).map(|e| e.tile).collect();
    let tiles_meadow_fine: Vec<TileId> =
        entries.iter().filter(|e| e.meadow_dominated && LEVELS_FINE.contains(&e.tile.level())).map(|e| e.tile).collect();
    let n_all = tiles_all.len() as f64;
    let n_fine = tiles_fine.len() as f64;
    let n_m_all = tiles_meadow_all.len() as f64;
    let n_m_fine = tiles_meadow_fine.len() as f64;

    // Load recipe fixtures and construct the 4 WorldDefinitions (identical base_hash per WDEF-023).
    let noise_def = load_world(&cfg.noise)?;
    let stamps_def = load_world(&cfg.stamps)?;
    let noise_table = noise_def.relief(BodyId::PLANET).ok_or("--noise file has no [relief.0] table")?.clone();
    let stamps_table = stamps_def.relief(BodyId::PLANET).ok_or("--stamps file has no [relief.0] table")?.clone();
    let stamps_all_table = make_stamps_all_table(&stamps_table)?;

    let main_def = WorldDefinition::single_planet(RADIUS_M, SEED);
    let mut def_noise = main_def.clone();
    def_noise.set_relief(BodyId::PLANET, noise_table);
    let mut def_stamps = main_def.clone();
    def_stamps.set_relief(BodyId::PLANET, stamps_table);
    let mut def_stamps_all = main_def.clone();
    def_stamps_all.set_relief(BodyId::PLANET, stamps_all_table);

    let open_started = Instant::now();
    let (world, source_desc) = if let Some(ref regions_path) = cfg.regions {
        let (ready, not_ready) = regionedit::ready_commits(regions_path, &RegionLayout::PRODUCTION, &main_def, None, false)?;
        for (name, state) in &not_ready {
            eprintln!("relief-timing: region {name}: {} (not opened)", state.id());
        }
        if ready.is_empty() {
            return Err(format!("no ready regions in {}", regions_path.display()));
        }
        let dirs: Vec<PathBuf> = ready.iter().map(|(_, d)| d.clone()).collect();
        let open_threads = cfg.threads.min(std::thread::available_parallelism().map_or(8, |n| n.get()));
        let (world, _secs) = WorldTerrain::open_regions_in_memory_with(main_def.clone(), &dirs, open_threads, false)?;
        let names: Vec<&str> = ready.iter().map(|(n, _)| n.as_str()).collect();
        (world, format!("regions {} ({}) [production]", regions_path.display(), names.join(", ")))
    } else {
        let layer = ErosionLayer::new(Arc::new(ZeroLayer(TileGrid { cells: 98_304, tile: 768, halo: 64, radius_m: RADIUS_M })))?;
        let switch = ErosionSwitch {
            relief: None,
            layer: Arc::new(layer),
            sea_level_m: 0.0,
            channels: None,
            halo: Arc::new(WaterHalo::new(None)),
            plain_read: false,
        };
        let world = WorldTerrain::open_class(main_def.clone(), cfg.global_res)?.with_erosion_switch(switch);
        (world, format!("in-memory class base res={} + zero erosion layer [NOT the production source]", cfg.global_res))
    };
    eprintln!("relief-timing: opened {source_desc} in {:.1} s", open_started.elapsed().as_secs_f64());

    // Build all 4 HeightFields upfront so exemplar generation and setup cost stay outside the timing rounds.
    let f_main = world.field()?;
    world.set_definition(Arc::new(def_noise))?;
    let f_noise = world.field()?;
    world.set_definition(Arc::new(def_stamps.clone()))?;
    let f_stamps = world.field()?;
    world.set_definition(Arc::new(def_stamps_all))?;
    let f_stamps_all = world.field()?;

    // Verify local-relief band limiting is actually active on the recipe variants and off on main.
    if f_main.band_limit_version() != 0 {
        return Err(format!("expected main.band_limit_version() == 0, got {}", f_main.band_limit_version()));
    }
    for (name, field) in [("noise", f_noise.as_ref()), ("stamps", f_stamps.as_ref()), ("stamps-all", f_stamps_all.as_ref())] {
        if field.band_limit_version() == 0 {
            return Err(format!("variant '{name}' has band_limit_version() == 0 (local relief not active)"));
        }
    }

    let variants: [(&'static str, &'static str, &dyn HeightField); 4] = [
        ("main", "crease band (no [relief] table)", f_main.as_ref()),
        ("noise", "recipes-r2: rock=noise, meadow=noise", f_noise.as_ref()),
        ("stamps", "recipes-r2: rock=stamps, meadow=noise (default D2)", f_stamps.as_ref()),
        ("stamps-all", "recipes-r2: rock=stamps, meadow=stamps (D2 meadow check)", f_stamps_all.as_ref()),
    ];
    let mut stats: Vec<VariantStats> = variants.iter().map(|(n, note, _)| VariantStats::new(n, note)).collect();

    // Record max deviation_bound_m per level L12..=L20 (deterministic property of each field, GEN-237).
    for (vi, (_, _, field)) in variants.iter().enumerate() {
        for e in &entries {
            let d = field.tile_deviation_bound_m(e.tile, cfg.cells, RADIUS_M);
            stats[vi].deviation_bound_m[e.level_idx] = stats[vi].deviation_bound_m[e.level_idx].max(d);
        }
        for (extra_idx, level) in [18u8, 19, 20].into_iter().enumerate() {
            for &place in &PLACES {
                let dir = Vec3::from_lat_lon(place.lat_deg.to_radians(), place.lon_deg.to_radians());
                let tile = TileId::from_direction(&TangentWarp, dir, level);
                let d = field.tile_deviation_bound_m(tile, cfg.cells, RADIUS_M);
                stats[vi].deviation_bound_m[6 + extra_idx] = stats[vi].deviation_bound_m[6 + extra_idx].max(d);
            }
        }
    }

    // Warm the erosion layer tile cache and lazy per-field OnceLock state (e.g. Lithology) once before timed rounds
    // so round 0 measures steady-state tile generation rather than one-time field initialization.
    let _ = time_tiles_nt(f_main.as_ref(), &tiles_all, cfg.cells, cfg.threads);
    for (_, _, field) in variants.iter().skip(1) {
        let _ = time_tiles_1t(*field, &tiles_fine[..1.min(tiles_fine.len())], cfg.cells);
    }

    // Pre-group tiles by level and by place (14-17) for clean 1T breakdown measurements.
    let by_level: Vec<Vec<TileId>> = (0..6).map(|li| entries.iter().filter(|e| e.level_idx == li).map(|e| e.tile).collect()).collect();
    let by_place_fine: Vec<Vec<TileId>> = (0..PLACES.len())
        .map(|pi| entries.iter().filter(|e| e.place_idx == pi && LEVELS_FINE.contains(&e.tile.level())).map(|e| e.tile).collect())
        .collect();

    for round in 0..cfg.rounds {
        for (vi, (name, _, field)) in variants.iter().enumerate() {
            // 1T pass per level (gives exact per-level, 12-17, and 14-17 1T figures + reference hashes for bit-equality).
            let mut hashes_all_1t = Vec::with_capacity(tiles_all.len());
            let mut hashes_fine_1t = Vec::with_capacity(tiles_fine.len());
            let mut sum_12_17_1t = 0.0;
            let mut sum_14_17_1t = 0.0;
            for (li, level_tiles) in by_level.iter().enumerate() {
                let (ms, h) = time_tiles_1t(*field, level_tiles, cfg.cells);
                let per_tile = ms / (level_tiles.len() as f64);
                stats[vi].best_level_1t_ms_per_tile[li] = stats[vi].best_level_1t_ms_per_tile[li].min(per_tile);
                sum_12_17_1t += ms;
                if LEVELS_FINE.contains(&LEVELS_ALL[li]) {
                    sum_14_17_1t += ms;
                    hashes_fine_1t.extend_from_slice(&h);
                }
                hashes_all_1t.extend_from_slice(&h);
            }
            stats[vi].best_12_17_1t_ms = stats[vi].best_12_17_1t_ms.min(sum_12_17_1t);
            stats[vi].best_14_17_1t_ms = stats[vi].best_14_17_1t_ms.min(sum_14_17_1t);

            // Dedicated NT pass over 12-17 (all 270 tiles) and separately over 14-17 (180 tiles).
            let (ms_12_17_nt, hashes_all_nt) = time_tiles_nt(*field, &tiles_all, cfg.cells, cfg.threads);
            let (ms_14_17_nt, hashes_fine_nt) = time_tiles_nt(*field, &tiles_fine, cfg.cells, cfg.threads);
            stats[vi].best_12_17_nt_ms = stats[vi].best_12_17_nt_ms.min(ms_12_17_nt);
            stats[vi].best_14_17_nt_ms = stats[vi].best_14_17_nt_ms.min(ms_14_17_nt);

            if hashes_all_1t != hashes_all_nt || hashes_fine_1t != hashes_fine_nt {
                stats[vi].bit_equal = false;
            }

            // Per-place 1T breakdown on 14-17 + D2 meadow subset (12-17 and 14-17 at 1T and NT).
            for (pi, p_tiles) in by_place_fine.iter().enumerate() {
                let (ms, _) = time_tiles_1t(*field, p_tiles, cfg.cells);
                let per_tile = ms / (p_tiles.len() as f64);
                stats[vi].best_place_14_17_1t_ms_per_tile[pi] = stats[vi].best_place_14_17_1t_ms_per_tile[pi].min(per_tile);
            }
            let (m_all_1t, _) = time_tiles_1t(*field, &tiles_meadow_all, cfg.cells);
            let (m_all_nt, _) = time_tiles_nt(*field, &tiles_meadow_all, cfg.cells, cfg.threads);
            let (m_fine_1t, _) = time_tiles_1t(*field, &tiles_meadow_fine, cfg.cells);
            let (m_fine_nt, _) = time_tiles_nt(*field, &tiles_meadow_fine, cfg.cells, cfg.threads);
            stats[vi].best_meadow_12_17_1t_ms = stats[vi].best_meadow_12_17_1t_ms.min(m_all_1t);
            stats[vi].best_meadow_12_17_nt_ms = stats[vi].best_meadow_12_17_nt_ms.min(m_all_nt);
            stats[vi].best_meadow_14_17_1t_ms = stats[vi].best_meadow_14_17_1t_ms.min(m_fine_1t);
            stats[vi].best_meadow_14_17_nt_ms = stats[vi].best_meadow_14_17_nt_ms.min(m_fine_nt);

            eprintln!(
                "round {round} {name:<10}: 12-17 {:.3} ms 1T / {:.3} ms {}T | 14-17 {:.3} ms 1T / {:.3} ms {}T | bit-equal {}",
                sum_12_17_1t / n_all,
                ms_12_17_nt / n_all,
                cfg.threads,
                sum_14_17_1t / n_fine,
                ms_14_17_nt / n_fine,
                cfg.threads,
                stats[vi].bit_equal
            );
        }
    }

    // Fail hard on any 1T vs NT determinism violation (CON-14, CON-30).
    if let Some(bad) = stats.iter().find(|s| !s.bit_equal) {
        return Err(format!("1T vs {}T bit-equality failed on variant '{}'", cfg.threads, bad.name));
    }

    // Production-path timing: viewer's shared `world.field()` + `plan_terrain_par` + `residency_of`, and `world.field()` + `compact_tile_field`.
    let max_h = f_main.max_abs_height_m().max(f_stamps.max_abs_height_m());
    // Free the pre-built TEST-248 fields and their caches before timing the shared-field production path.
    drop((f_main, f_noise, f_stamps, f_stamps_all));
    let plan_reqs = build_plan_requests(cfg.cells, max_h);
    let n_plans = plan_reqs.len() as f64;
    let prod_defs = [("main", Arc::new(main_def.clone())), ("stamps", Arc::new(def_stamps))];
    let mut prod_stats: Vec<ProdPathStats> = prod_defs
        .iter()
        .map(|(name, _)| ProdPathStats {
            name,
            best_plan_1t_ms: f64::INFINITY,
            best_plan_nt_ms: f64::INFINITY,
            best_tile_1t_ms: f64::INFINITY,
            best_tile_nt_ms: f64::INFINITY,
            rebuilds: 0,
            bit_equal: true,
        })
        .collect();
    for round in 0..cfg.rounds {
        for (pi, (name, def)) in prod_defs.iter().enumerate() {
            world.set_definition(Arc::clone(def))?;
            // Warm once per variant (1-time build + first tile + all 5 bench places' node pyramids) outside the timed loop
            // so 1T and NT measure steady-state shared-field planning equally.
            let _ = world.field()?;
            if let Some(&first_tile) = tiles_fine.first() {
                let _ = time_viewer_tiles_1t(&world, &[first_tile], cfg.cells)?;
            }
            let (warm_plan_ms, _) = time_viewer_plans(&world, &plan_reqs, &cfg.threads)?;
            let builds_before = world.counters().field_builds;

            let (plan_1t_ms, plan_1t_sig) = time_viewer_plans(&world, &plan_reqs, &1usize)?;
            let (plan_nt_ms, plan_nt_sig) = time_viewer_plans(&world, &plan_reqs, &cfg.threads)?;
            let (tile_1t_ms, tile_1t_h) = time_viewer_tiles_1t(&world, &tiles_fine, cfg.cells)?;
            let (tile_nt_ms, tile_nt_h) = time_viewer_tiles_nt(&world, &tiles_fine, cfg.cells, cfg.threads)?;

            let rebuilds = world.counters().field_builds.saturating_sub(builds_before);
            prod_stats[pi].rebuilds += rebuilds;
            prod_stats[pi].best_plan_1t_ms = prod_stats[pi].best_plan_1t_ms.min(plan_1t_ms);
            prod_stats[pi].best_plan_nt_ms = prod_stats[pi].best_plan_nt_ms.min(plan_nt_ms);
            prod_stats[pi].best_tile_1t_ms = prod_stats[pi].best_tile_1t_ms.min(tile_1t_ms);
            prod_stats[pi].best_tile_nt_ms = prod_stats[pi].best_tile_nt_ms.min(tile_nt_ms);
            if plan_1t_sig != plan_nt_sig || tile_1t_h != tile_nt_h {
                prod_stats[pi].bit_equal = false;
            }
            eprintln!(
                "prod round {round} {name:<6}: warm {:.3} ms ({}T) | plan {:.3} ms 1T / {:.3} ms {}T | tile14-17 {:.3} ms 1T / {:.3} ms {}T | rebuilds {rebuilds} | bit-equal {}",
                warm_plan_ms / n_plans,
                cfg.threads,
                plan_1t_ms / n_plans,
                plan_nt_ms / n_plans,
                cfg.threads,
                tile_1t_ms / n_fine,
                tile_nt_ms / n_fine,
                cfg.threads,
                prod_stats[pi].bit_equal
            );
            if rebuilds != 0 {
                return Err(format!("production path rebuilt field {rebuilds} times during unchanged round {round} ({name})"));
            }
        }
    }
    if let Some(bad) = prod_stats.iter().find(|s| !s.bit_equal) {
        return Err(format!("production-path 1T vs {}T bit-equality failed on variant '{}'", cfg.threads, bad.name));
    }

    // Format markdown report (`timing.md`) and structured JSON (`timing.json`).
    let main = &stats[0];
    let mut md = String::new();
    let _ = writeln!(md, "# E2-2 Local-Relief Tile-Generation Timing (TEST-248)");
    let _ = writeln!(md);
    if cfg.smoke {
        let _ =
            writeln!(md, "> **SMOKE RUN — NOT A MEASUREMENT** (`--smoke`, 1x1 tiles, {} round(s), {} threads).", cfg.rounds, cfg.threads);
        let _ = writeln!(md);
    }
    let _ = writeln!(md, "- **Commit:** `{commit}`");
    let _ = writeln!(md, "- **Source:** {source_desc}");
    let _ = writeln!(
        md,
        "- **Workload:** {} tiles for levels 12-17, {} tiles for levels 14-17 ({} places, {} cells, least of {} interleaved rounds, 1T and {}T)",
        tiles_all.len(),
        tiles_fine.len(),
        PLACES.len(),
        cfg.cells,
        cfg.rounds,
        cfg.threads
    );
    let _ = writeln!(md, "- **Gate:** `<= +{OVERHEAD_GATE_PCT:.0} %` vs `main` on levels 12-17 and 14-17 at both 1T and {}T", cfg.threads);
    let _ = writeln!(md);
    let _ = writeln!(md, "## Summary (ms/tile, least of {} rounds)", cfg.rounds);
    let _ = writeln!(md);
    let _ = writeln!(
        md,
        "| variant | 12-17 1T | 12-17 {}T | vs main 12-17 (1T / {}T) | 14-17 1T | 14-17 {}T | vs main 14-17 (1T / {}T) | bit-equal | gate |",
        cfg.threads, cfg.threads, cfg.threads, cfg.threads
    );
    let _ = writeln!(md, "|---|---|---|---|---|---|---|---|---|");
    for s in &stats {
        let m12_1 = s.best_12_17_1t_ms / n_all;
        let m12_n = s.best_12_17_nt_ms / n_all;
        let m14_1 = s.best_14_17_1t_ms / n_fine;
        let m14_n = s.best_14_17_nt_ms / n_fine;
        let d12_1 = pct(s.best_12_17_1t_ms, main.best_12_17_1t_ms);
        let d12_n = pct(s.best_12_17_nt_ms, main.best_12_17_nt_ms);
        let d14_1 = pct(s.best_14_17_1t_ms, main.best_14_17_1t_ms);
        let d14_n = pct(s.best_14_17_nt_ms, main.best_14_17_nt_ms);
        let gate = if s.name == main.name {
            "baseline"
        } else if [d12_1, d12_n, d14_1, d14_n].into_iter().all(|p| p <= OVERHEAD_GATE_PCT) && s.bit_equal {
            "PASS"
        } else {
            "FAIL"
        };
        let _ = writeln!(
            md,
            "| {} | {:.3} | {:.3} | {:+.1} % / {:+.1} % | {:.3} | {:.3} | {:+.1} % / {:+.1} % | {} | {} |",
            s.name,
            m12_1,
            m12_n,
            d12_1,
            d12_n,
            m14_1,
            m14_n,
            d14_1,
            d14_n,
            if s.bit_equal { "yes" } else { "NO" },
            gate
        );
    }

    let _ = writeln!(md);
    let _ = writeln!(md, "## Per-level 1T breakdown (ms/tile, least of {} rounds)", cfg.rounds);
    let _ = writeln!(md);
    let _ = writeln!(md, "| variant | L12 | L13 | L14 | L15 | L16 | L17 |");
    let _ = writeln!(md, "|---|---|---|---|---|---|---|");
    for s in &stats {
        let b = s.best_level_1t_ms_per_tile;
        let _ = writeln!(md, "| {} | {:.3} | {:.3} | {:.3} | {:.3} | {:.3} | {:.3} |", s.name, b[0], b[1], b[2], b[3], b[4], b[5]);
    }

    let _ = writeln!(md);
    let _ = writeln!(md, "## D2 Meadow Comparison (`hills` + `coast` + `alpine-f35510`, noise vs stamps)");
    let _ = writeln!(md);
    let _ = writeln!(
        md,
        "| variant | note | 12-17 1T | 12-17 {}T | vs main 12-17 | 14-17 1T | 14-17 {}T | vs main 14-17 |",
        cfg.threads, cfg.threads
    );
    let _ = writeln!(md, "|---|---|---|---|---|---|---|---|");
    for s in &stats {
        let m12_1 = s.best_meadow_12_17_1t_ms / n_m_all;
        let m12_n = s.best_meadow_12_17_nt_ms / n_m_all;
        let m14_1 = s.best_meadow_14_17_1t_ms / n_m_fine;
        let m14_n = s.best_meadow_14_17_nt_ms / n_m_fine;
        let d12_1 = pct(s.best_meadow_12_17_1t_ms, main.best_meadow_12_17_1t_ms);
        let d12_n = pct(s.best_meadow_12_17_nt_ms, main.best_meadow_12_17_nt_ms);
        let d14_1 = pct(s.best_meadow_14_17_1t_ms, main.best_meadow_14_17_1t_ms);
        let d14_n = pct(s.best_meadow_14_17_nt_ms, main.best_meadow_14_17_nt_ms);
        let _ = writeln!(
            md,
            "| {} | {} | {:.3} | {:.3} | {:+.1} % / {:+.1} % | {:.3} | {:.3} | {:+.1} % / {:+.1} % |",
            s.name, s.note, m12_1, m12_n, d12_1, d12_n, m14_1, m14_n, d14_1, d14_n
        );
    }

    let _ = writeln!(md);
    let _ = writeln!(md, "## Per-place 1T breakdown on levels 14-17 (ms/tile)");
    let _ = writeln!(md);
    let _ = write!(md, "| variant |");
    for p in PLACES {
        let _ = write!(md, " {} |", p.name);
    }
    let _ = writeln!(md);
    let _ = writeln!(md, "|---|---|---|---|---|---|");
    for s in &stats {
        let p = s.best_place_14_17_1t_ms_per_tile;
        let _ = writeln!(md, "| {} | {:.3} | {:.3} | {:.3} | {:.3} | {:.3} |", s.name, p[0], p[1], p[2], p[3], p[4]);
    }

    let _ = writeln!(md);
    let _ = writeln!(md, "## Deviation Bound per Level (`tile_deviation_bound_m`, metres, GEN-237)");
    let _ = writeln!(md);
    let _ = writeln!(md, "| variant | L12 | L13 | L14 | L15 | L16 | L17 | L18 | L19 | L20 |");
    let _ = writeln!(md, "|---|---|---|---|---|---|---|---|---|---|");
    for s in &stats {
        let d = s.deviation_bound_m;
        let _ = writeln!(
            md,
            "| {} | {:.3} | {:.3} | {:.3} | {:.3} | {:.3} | {:.3} | {:.3} | {:.3} | {:.3} |",
            s.name, d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7], d[8]
        );
    }

    let p_main = &prod_stats[0];
    let _ = writeln!(md);
    let _ = writeln!(md, "## Production-Path Timing (Viewer world.field() + Frame Plan + Tile Load)");
    let _ = writeln!(md);
    let _ = writeln!(
        md,
        "Per-place frame plan + residency ({} places, `1280x720`, `L<=17`) and per-tile load ({} tiles, levels 14-17), calling `world.field()` on every call as the live viewer does.",
        plan_reqs.len(),
        tiles_fine.len()
    );
    let _ = writeln!(md);
    let _ = writeln!(
        md,
        "| variant | plan+res 1T (ms) | plan+res {}T (ms) | vs main plan (1T / {}T) | tile 14-17 1T (ms) | tile 14-17 {}T (ms) | vs main tile (1T / {}T) | rebuilds | bit-equal | gate |",
        cfg.threads, cfg.threads, cfg.threads, cfg.threads
    );
    let _ = writeln!(md, "|---|---|---|---|---|---|---|---|---|---|");
    for s in &prod_stats {
        let p1 = s.best_plan_1t_ms / n_plans;
        let pn = s.best_plan_nt_ms / n_plans;
        let t1 = s.best_tile_1t_ms / n_fine;
        let tn = s.best_tile_nt_ms / n_fine;
        let dp1 = pct(s.best_plan_1t_ms, p_main.best_plan_1t_ms);
        let dpn = pct(s.best_plan_nt_ms, p_main.best_plan_nt_ms);
        let dt1 = pct(s.best_tile_1t_ms, p_main.best_tile_1t_ms);
        let dtn = pct(s.best_tile_nt_ms, p_main.best_tile_nt_ms);
        let gate = if s.name == p_main.name {
            "baseline"
        } else if [dp1, dpn, dt1, dtn].into_iter().all(|p| p <= OVERHEAD_GATE_PCT) && s.bit_equal && s.rebuilds == 0 {
            "PASS"
        } else {
            "FAIL"
        };
        let _ = writeln!(
            md,
            "| {} | {:.3} | {:.3} | {:+.1} % / {:+.1} % | {:.3} | {:.3} | {:+.1} % / {:+.1} % | {} | {} | {} |",
            s.name,
            p1,
            pn,
            dp1,
            dpn,
            t1,
            tn,
            dt1,
            dtn,
            s.rebuilds,
            if s.bit_equal { "yes" } else { "NO" },
            gate
        );
    }

    // Minimal deterministic JSON without adding dependencies.
    let mut json = String::new();
    let _ = writeln!(json, "{{");
    let _ = writeln!(json, "  \"commit\": \"{commit}\",");
    let _ = writeln!(json, "  \"smoke\": {},", cfg.smoke);
    let _ = writeln!(json, "  \"threads\": {},", cfg.threads);
    let _ = writeln!(json, "  \"rounds\": {},", cfg.rounds);
    let _ = writeln!(json, "  \"cells\": {},", cfg.cells);
    let _ = writeln!(json, "  \"tiles_12_17\": {},", tiles_all.len());
    let _ = writeln!(json, "  \"tiles_14_17\": {},", tiles_fine.len());
    let _ = writeln!(json, "  \"variants\": [");
    for (idx, s) in stats.iter().enumerate() {
        let comma = if idx + 1 < stats.len() { "," } else { "" };
        let _ = writeln!(
            json,
            "    {{\"name\": \"{}\", \"ms_12_17_1t\": {:.6}, \"ms_12_17_nt\": {:.6}, \"ms_14_17_1t\": {:.6}, \"ms_14_17_nt\": {:.6}, \"meadow_12_17_1t\": {:.6}, \"meadow_12_17_nt\": {:.6}, \"meadow_14_17_1t\": {:.6}, \"meadow_14_17_nt\": {:.6}, \"bit_equal\": {}}}{comma}",
            s.name,
            s.best_12_17_1t_ms / n_all,
            s.best_12_17_nt_ms / n_all,
            s.best_14_17_1t_ms / n_fine,
            s.best_14_17_nt_ms / n_fine,
            s.best_meadow_12_17_1t_ms / n_m_all,
            s.best_meadow_12_17_nt_ms / n_m_all,
            s.best_meadow_14_17_1t_ms / n_m_fine,
            s.best_meadow_14_17_nt_ms / n_m_fine,
            s.bit_equal
        );
    }
    let _ = writeln!(json, "  ],");
    let _ = writeln!(json, "  \"production_path\": [");
    for (idx, s) in prod_stats.iter().enumerate() {
        let comma = if idx + 1 < prod_stats.len() { "," } else { "" };
        let _ = writeln!(
            json,
            "    {{\"name\": \"{}\", \"plan_1t_ms\": {:.6}, \"plan_nt_ms\": {:.6}, \"tile_14_17_1t_ms\": {:.6}, \"tile_14_17_nt_ms\": {:.6}, \"rebuilds\": {}, \"bit_equal\": {}}}{comma}",
            s.name,
            s.best_plan_1t_ms / n_plans,
            s.best_plan_nt_ms / n_plans,
            s.best_tile_1t_ms / n_fine,
            s.best_tile_nt_ms / n_fine,
            s.rebuilds,
            s.bit_equal
        );
    }
    let _ = writeln!(json, "  ]");
    let _ = writeln!(json, "}}");

    let mut tsv = String::new();
    for s in &stats {
        let _ = writeln!(
            tsv,
            "{}\t{:.6}\t{:.6}\t{:.6}\t{:.6}\t{}",
            s.name,
            s.best_12_17_1t_ms / n_all,
            s.best_12_17_nt_ms / n_all,
            s.best_14_17_1t_ms / n_fine,
            s.best_14_17_nt_ms / n_fine,
            s.bit_equal
        );
    }

    std::fs::create_dir_all(&cfg.out).map_err(|e| format!("create {}: {e}", cfg.out.display()))?;
    std::fs::write(Path::new(&cfg.out).join("timing.md"), &md).map_err(|e| format!("write timing.md: {e}"))?;
    std::fs::write(Path::new(&cfg.out).join("timing.json"), &json).map_err(|e| format!("write timing.json: {e}"))?;
    std::fs::write(Path::new(&cfg.out).join("timing.tsv"), &tsv).map_err(|e| format!("write timing.tsv: {e}"))?;
    print!("{md}");
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("relief_timing: {e}");
        std::process::exit(1);
    }
}
