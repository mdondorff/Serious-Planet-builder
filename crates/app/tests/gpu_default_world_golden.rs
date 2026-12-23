//! Tier C: lit golden of the default Earth world (`default_world(14, R)`, `GEN-238`, `ReliefTable::earth()`) on alpine land at
//! 30 m altitude under a low grazing sun, reaching LOD levels 14+ where local relief survives the band limit (`GEN-236`, `TEST-249`).
//! Self-contained: builds the seed-14 class-source base in memory (64 cells/face) and attaches a deterministic on-demand `ErosionLayer`
//! at production cell scale (`102 m` cells) carrying a smooth alpine ridge/bench so both the shipped `rock` stamp recipe and the
//! `meadow` noise fallback are active in the frame.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use planet::worldfield::{default_world, WorldTerrain};
use planet_core::cube::{direction_to_face, TangentWarp};
use planet_core::{Face, PlanetFixed, Vec3};
use planet_frame::camera::Camera;
use planet_frame::look::atmosphere::Atmosphere;
use planet_frame::look::file::LookParams;
use planet_frame::look::materials::MaterialParams;
use planet_frame::look::LitPlan;
use planet_frame::pool::compact_format_pool_with;
use planet_frame::surface_material::build_part;
use planet_frame::{plan_terrain_cached, LodParams, SelectionCache, TerrainRequest, TerrainView};
use planet_generators::bake::tile::{TileGrid, TileId as PassTile, TileResult, TileStats};
use planet_generators::compact::{compact_tile_field, slot_bytes};
use planet_generators::erosion::EROSION_C1_LAYER_LOCAL_RELIEF_IMPLEMENTATION_ID;
use planet_generators::erosion_layer::{ErosionLayer, LayerSource, LayerTile};
use planet_generators::height_fields::ErosionSwitch;
use planet_generators::water_halo::WaterHalo;
use planet_render::groundpack::GroundPack;
use planet_render::{AdapterPolicy, GpuContext, TerrainRenderer};
use planet_testkit::{GoldenChecks, Image, Tolerance};
use planet_world_def::surface_material::SurfaceMaterialTable;

const R: f64 = 6_371_000.0;
const SEED: u64 = 14;
const SIZE: (u32, u32) = (640, 360);
const CELLS: u32 = 32;
const FINEST: u8 = 16;
const EV: f32 = 14.5;
const LAYER_CELLS: usize = 98_304;
const LAYER_TILE: usize = 64;
const GOLDEN_NAME: &str = "lit_default_world_alpine_30m_lowsun";

/// Deterministic on-demand alpine ridge/bench `LayerSource` at production cell spacing (`~102 m`):
/// creates slopes spanning 6..38 degrees around the anchor so both `rock` stamps (`when = [16, 42, 90, 91]`, `when_breakup = 8.0`) and
/// `meadow` Perlin fallback of `ReliefTable::earth()` actively shape the L14+ mesh in view.
struct AlpineRidgeLayer {
    grid: TileGrid,
    anchor_face: Face,
    anchor_ci: f64,
    anchor_cj: f64,
    held: Mutex<HashMap<(u8, u32, u32), Arc<LayerTile>>>,
}

impl AlpineRidgeLayer {
    fn new(anchor: Vec3) -> Arc<Self> {
        let grid = TileGrid { cells: LAYER_CELLS, tile: LAYER_TILE, halo: 0, radius_m: R };
        let (face, s, t) = direction_to_face(&TangentWarp, anchor);
        let nf = LAYER_CELLS as f64;
        let anchor_ci = (s + 1.0) * 0.5 * nf - 0.5;
        let anchor_cj = (t + 1.0) * 0.5 * nf - 0.5;
        Arc::new(Self { grid, anchor_face: face, anchor_ci, anchor_cj, held: Mutex::new(HashMap::new()) })
    }
}

impl LayerSource for AlpineRidgeLayer {
    fn grid(&self) -> &TileGrid {
        &self.grid
    }

    fn tile(&self, face: Face, ti: u32, tj: u32) -> Result<Option<Arc<LayerTile>>, String> {
        if face != self.anchor_face {
            return Ok(None);
        }
        let key = (face.0, ti, tj);
        if let Some(cached) = self.held.lock().expect("layer cache").get(&key) {
            return Ok(Some(Arc::clone(cached)));
        }
        let n = self.grid.tile;
        let mut core = Vec::with_capacity(n * n);
        for ly in 0..n {
            for lx in 0..n {
                let ci = (ti as usize * n + lx) as f64;
                let cj = (tj as usize * n + ly) as f64;
                let dx = ci - self.anchor_ci;
                let dy = cj - self.anchor_cj;
                // Smooth alpine valley floor near anchor rising into a ~32 deg ridge ~4..10 cells ahead (400..1000 m),
                // modulated along-strike so both rock-stamp flanks and meadow benches sit inside the camera frustum.
                let ridge = 240.0 * libm::sin(dx * 0.24) * libm::cos(dy * 0.20) + 140.0 * libm::cos((dx + dy) * 0.16);
                let env = libm::exp(-((dx * dx + dy * dy) / (28.0 * 28.0)));
                core.push((ridge * env) as f32);
            }
        }
        let res = Arc::new(TileResult {
            id: PassTile { face, ti, tj },
            core,
            deposited: Vec::new(),
            fill: Vec::new(),
            heights: Vec::new(),
            stats: TileStats {
                land_cells: n * n,
                thermal_passes: 0,
                thermal_moving_at_cap: 0,
                eroded_m3: 0.0,
                deposited_m3: 0.0,
                exported_m3: 0.0,
                clamped_cells: 0,
            },
        });
        let built = Arc::new(LayerTile::new(res, n)?);
        self.held.lock().expect("layer cache").insert(key, Arc::clone(&built));
        Ok(Some(built))
    }

    fn global_range(&self) -> (f64, f64) {
        (-400.0, 400.0)
    }

    fn id(&self) -> u64 {
        0x2490_0014
    }
}

// spec: GEN-238, TEST-249
#[test]
fn the_default_world_alpine_30m_low_sun_reaches_level_14_plus_and_matches_the_golden() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let mut goldens = GoldenChecks::new(&ctx.adapter_key(), &ctx.driver_string());
    let pack = GroundPack::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/assets/ground-pack")).expect("the CI pack");

    // Alpine land anchor of the shipped Earth preset (seed 14, same coordinates as alpine-f12418).
    let (lat, lon) = ((-37.365351f64).to_radians(), (-162.403135f64).to_radians());
    let up = Vec3::from_lat_lon(lat, lon);
    let east = Vec3::new(0.0, 0.0, 1.0).cross(up).normalized();
    let north = up.cross(east).normalized();
    let heading = 120.0f64.to_radians();
    let forward = (north * libm::cos(heading) + east * libm::sin(heading)).normalized();
    let right = forward.cross(up).normalized();
    // Grazing low sun (14 deg elevation, cross-lighting the alpine ridge from camera-right/front).
    let sun_elev = 14.0f64.to_radians();
    let sun = (up * libm::sin(sun_elev) + (right * 0.85 + forward * 0.52).normalized() * libm::cos(sun_elev)).normalized();

    let layer = Arc::new(ErosionLayer::new(AlpineRidgeLayer::new(up)).expect("alpine layer"));
    let switch = ErosionSwitch {
        relief: None,
        layer: Arc::clone(&layer),
        sea_level_m: 0.0,
        channels: None,
        halo: Arc::new(WaterHalo::new(None)),
        plain_read: false,
    };

    let def = default_world(SEED, R);
    let world = WorldTerrain::open_class(def, 64).expect("default world class bake").with_erosion_switch(switch);
    assert_eq!(world.id(), EROSION_C1_LAYER_LOCAL_RELIEF_IMPLEMENTATION_ID, "default_world(14) must resolve to local relief");
    let field = world.field().expect("default world field");

    // Verify that local relief actively perturbs terrain heights in view compared to the unperturbed B + L surface.
    let mut max_relief_delta_m = 0.0f64;
    for step in 1..=24 {
        let d = (up * R + forward * (f64::from(step) * 35.0) + right * (f64::from(step % 5 - 2) * 40.0)).normalized();
        let bl = world.base_elevation_c1(d).expect("base c1") + layer.change_at(d).expect("layer change");
        let delta = (field.height(d) - bl).abs();
        max_relief_delta_m = max_relief_delta_m.max(delta);
    }
    assert!(
        max_relief_delta_m > 0.5,
        "default-world local relief must visibly perturb alpine terrain ahead of the camera, max delta was {max_relief_delta_m:.3} m"
    );

    let ground = field.height(up);
    assert!(ground > 200.0, "alpine anchor must be high land, got {ground:.1} m");
    let aspect = f64::from(SIZE.0) / f64::from(SIZE.1);
    let camera =
        Camera::at_surface_point(PlanetFixed(up * (R + ground + 30.0)), forward, 10.0f64.to_radians(), 60.0f64.to_radians(), aspect, 0.05);
    let lod = LodParams {
        cells: CELLS,
        viewport_h_px: f64::from(SIZE.1),
        tau_px: 2.5,
        max_level: FINEST,
        max_height_m: LodParams::earth_1080p().max_height_m.max(field.max_abs_height_m() + 10.0),
        ..LodParams::earth_1080p()
    };
    let mut plan = plan_terrain_cached(
        &TerrainRequest { camera, size: SIZE, view: TerrainView::Level, lod, face_mapping: "tangent-v1".into(), seed: SEED },
        field.as_ref(),
        &mut SelectionCache::new(),
    )
    .expect("plan");
    let max_level = plan.nodes.iter().map(|n| n.tile.level()).max().unwrap_or(0);
    assert!(
        max_level >= 14,
        "alpine 30 m view must refine to level 14+ where ReliefTable::earth() survives the band limit, got L{max_level}"
    );

    let block_slots = (plan.nodes.len() as u32 + 64).max(1024);
    let pool = compact_format_pool_with((256 << 20) + 4 * u64::from(block_slots) * slot_bytes(CELLS), CELLS, block_slots, 1).expect("pool");
    let mut r = TerrainRenderer::with_pools_and_ground(&ctx, SIZE, CELLS, pool, Some(&pack));
    r.enable_lit(&ctx);
    r.enable_atmosphere(&ctx, &Atmosphere::earth(R));
    for node in &plan.nodes {
        if r.slot_of(node.tile).is_none() {
            let t = compact_tile_field(field.as_ref(), &TangentWarp, node.tile, CELLS, R);
            r.upload_tile(&ctx, &t).expect("upload");
        }
    }

    let look = LookParams::default();
    let table = SurfaceMaterialTable::earth();
    let appearance = look.surface_material.appearance_for(&table);
    let pbr: Vec<(Option<String>, f32, f32)> = look
        .surface_material
        .pbr_for(&table)
        .iter()
        .map(|m| (m.set.as_ref().map(|s| s.as_str().to_string()), m.f0 as f32, m.metallic as f32))
        .collect();
    let mut lit = LitPlan::fixed(EV).with_atmosphere(&look, R).expect("atmosphere plan");
    lit.sun_dir = [sun.x as f32, sun.y as f32, sun.z as f32];
    lit.materials = MaterialParams::EARTH;
    plan.lit = Some(lit);

    let n = plan.nodes.len();
    let levels = vec![Some(0.0f32); n];
    let (mut part, dropped) = build_part(&table, &appearance, true, R, &vec![None; n], &levels).expect("material part");
    assert_eq!(dropped, 0, "{GOLDEN_NAME}: water levels dropped");
    part.pbr = pbr;
    plan.surface_material = Some(part);
    planet_frame::one_material::apply_one_material_flags(&table, &mut plan, &vec![None; n], |tile| r.tile_driver_ranges(tile), |_| None);

    for _ in 0..2 {
        r.render(&ctx, &plan, false).expect("render");
    }
    let f = r.read_color(&ctx);
    let img = Image::new(f.width, f.height, f.rgba);
    let covered = r.lit_path().expect("lit").read_hdr(&ctx).iter().filter(|px| px[3] > 0.0).count();
    assert!(covered > 10_000, "{GOLDEN_NAME}: only {covered} terrain pixels");
    let colours: std::collections::BTreeSet<[u8; 3]> = img.pixels().map(|px| [px[0], px[1], px[2]]).collect();
    assert!(colours.len() > 1000, "{GOLDEN_NAME}: {} colours", colours.len());
    // SPIKE-169 (throwaway, ported from SPIKE-167): the same frame with the tile overlay, for the grid probe's tile-edge mask.
    if let Ok(out) = std::env::var("PLANET_SPIKE_GRID_MASK") {
        let faces: std::collections::BTreeSet<_> = plan.nodes.iter().map(|n| format!("{:?}", n.tile.face())).collect();
        let lv: std::collections::BTreeSet<_> = plan.nodes.iter().map(|n| n.tile.level()).collect();
        eprintln!("SPIKE-169 grid probe: {} nodes, faces {faces:?}, levels {lv:?}", plan.nodes.len());
        planet_testkit::write_png(Path::new(&format!("{out}.base.png")), &img).expect("base png");
        plan.lit.as_mut().expect("lit").overlay = planet_frame::look::Overlay::Tiles;
        for _ in 0..2 {
            r.render(&ctx, &plan, false).expect("render overlay");
        }
        let f = r.read_color(&ctx);
        planet_testkit::write_png(Path::new(&format!("{out}.tiles.png")), &Image::new(f.width, f.height, f.rgba)).expect("tiles png");
    }
    goldens.check(GOLDEN_NAME, &img, Tolerance::Exact);
    goldens.finish();
}
