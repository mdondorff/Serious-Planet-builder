//! Tier A, GEN-238 and TEST-249 (S-Erosion-10 E2-3): the default Earth world (seed 14) carries the shipped
//! `[relief]` recipe table (`ReliefTable::earth()`), activates local relief on land while keeping the crease band
//! on the sea floor, and misses stale pre-cutover tile/meshpack keys in an existing store cleanly without modifying
//! or deleting the store.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use planet::worldfield::{default_world, WorldTerrain};
use planet_cache::meshpack::{render_key, TileSpec};
use planet_cache::pack::{PackWriter, TileStore};
use planet_cache::tiles::World;
use planet_core::cube::{face_to_direction, TangentWarp};
use planet_core::{Face, TileId, Vec3, EARTH_RADIUS_M as R};
use planet_generators::bake::tile::{TileGrid, TileId as PassTile, TileResult, TileStats};
use planet_generators::erosion_layer::{ErosionLayer, LayerSource, LayerTile};
use planet_generators::height_fields::ErosionSwitch;
use planet_generators::water_halo::WaterHalo;
use planet_world_def::relief::ReliefTable;
use planet_world_def::{BodyId, WorldDefinition};

const RES: u32 = 32;
const LAYER_CELLS: usize = 98_304;

/// A zero-delta erosion layer at production geometry so land/sea relief behaviour isolates the recipe stage.
struct ZeroLayer {
    grid: TileGrid,
    tile: Arc<LayerTile>,
}

impl ZeroLayer {
    fn new() -> Self {
        let grid = TileGrid { cells: LAYER_CELLS, tile: 64, halo: 8, radius_m: R };
        let t = grid.tile;
        let result = Arc::new(TileResult {
            id: PassTile { face: Face(0), ti: 0, tj: 0 },
            core: vec![0.0f32; t * t],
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
        let tile = Arc::new(LayerTile::new(result, t).expect("zero layer tile"));
        Self { grid, tile }
    }
}

impl LayerSource for ZeroLayer {
    fn grid(&self) -> &TileGrid {
        &self.grid
    }
    fn tile(&self, _face: Face, _ti: u32, _tj: u32) -> Result<Option<Arc<LayerTile>>, String> {
        Ok(Some(Arc::clone(&self.tile)))
    }
    fn global_range(&self) -> (f64, f64) {
        (0.0, 0.0)
    }
    fn id(&self) -> u64 {
        0xE230_C070_0001
    }
}

fn switch() -> ErosionSwitch {
    let layer = Arc::new(ErosionLayer::new(Arc::new(ZeroLayer::new())).expect("erosion layer"));
    ErosionSwitch { relief: None, layer, sea_level_m: 0.0, channels: None, halo: Arc::new(WaterHalo::sea_only()), plain_read: false }
}

fn snapshot_dir(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        for entry in std::fs::read_dir(&cur).expect("read dir") {
            let entry = entry.expect("dir entry");
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let rel = path.strip_prefix(dir).unwrap().to_string_lossy().replace('\\', "/");
                out.insert(rel, std::fs::read(&path).expect("read file"));
            }
        }
    }
    out
}

// spec: GEN-238
// spec: TEST-249
#[test]
fn default_earth_world_enables_local_relief_on_land_and_keeps_sea_floor_unchanged() {
    let seed = 14u64;
    let cutover_def = default_world(seed, R);
    let legacy_def = WorldDefinition::single_planet(R, seed);

    assert_eq!(cutover_def.relief(BodyId::PLANET), Some(&ReliefTable::earth()));
    assert_eq!(cutover_def.hash(), legacy_def.hash(), "WDEF-023: [relief] does not change the definition hash");

    let sw = switch();
    let cutover_world = WorldTerrain::open(cutover_def, RES).expect("open cutover").with_erosion_switch(sw.clone());
    let legacy_world = WorldTerrain::open(legacy_def, RES).expect("open pre-cutover").with_erosion_switch(sw);

    let cutover_field = cutover_world.field().expect("cutover field");
    let legacy_field = legacy_world.field().expect("pre-cutover field");

    assert_eq!(cutover_world.id(), cutover_field.implementation_id(), "WorldTerrain::id() must match the built local-relief field id");
    assert!(cutover_world.id().ends_with("+localrelief"), "expected +localrelief id, got {}", cutover_world.id());
    assert_eq!(legacy_world.id(), legacy_field.implementation_id(), "pre-cutover WorldTerrain::id() must match its built field id");
    assert!(!legacy_world.id().ends_with("+localrelief"), "unexpected +localrelief on plain single_planet: {}", legacy_world.id());

    assert!(cutover_field.band_limit_version() > 0, "cutover Earth world must have band-limited local relief active");
    assert_eq!(legacy_field.band_limit_version(), 0, "plain single_planet without [relief] keeps band_limit_version == 0");
    assert_ne!(
        cutover_field.inputs_hash(),
        legacy_field.inputs_hash(),
        "shipped relief table must change field inputs_hash so keys differ"
    );

    // Sample a grid across all 6 cube faces to find clear inland (well above sea level) and deep ocean points.
    let mut land_tested = 0usize;
    let mut land_changed = 0usize;
    let mut sea_tested = 0usize;
    for f in 0..6u8 {
        for iy in 0..8 {
            for ix in 0..8 {
                let s = -0.85 + 1.7 * (ix as f64) / 7.0;
                let t = -0.85 + 1.7 * (iy as f64) / 7.0;
                let d: Vec3 = face_to_direction(&TangentWarp, Face(f), s, t);
                let h_old = legacy_field.height(d);
                let h_new = cutover_field.height(d);
                if h_old > 250.0 {
                    land_tested += 1;
                    if h_new.to_bits() != h_old.to_bits() {
                        land_changed += 1;
                    }
                } else if h_old < -250.0 {
                    sea_tested += 1;
                    assert_eq!(
                        h_new.to_bits(),
                        h_old.to_bits(),
                        "sea floor must keep crease band bit-for-bit (face {f}, h_old={h_old}, h_new={h_new})"
                    );
                }
            }
        }
    }
    assert!(land_tested >= 10, "expected >= 10 land probe points, got {land_tested}");
    assert!(land_changed >= 10, "expected local relief to change land heights, got {land_changed}/{land_tested}");
    assert!(sea_tested >= 10, "expected >= 10 deep-ocean probe points, got {sea_tested}");
}

// spec: GEN-238
// spec: TEST-249
#[test]
fn cutover_misses_pre_cutover_store_keys_cleanly_without_modifying_the_store() {
    let seed = 14u64;
    let sw = switch();
    let legacy_def = WorldDefinition::single_planet(R, seed);
    let cutover_def = default_world(seed, R);

    let legacy_world = WorldTerrain::open(legacy_def.clone(), RES).expect("open pre-cutover").with_erosion_switch(sw.clone());
    let cutover_world = WorldTerrain::open(cutover_def, RES).expect("open cutover").with_erosion_switch(sw);

    let legacy_field = legacy_world.field().expect("pre-cutover field");
    let cutover_field = cutover_world.field().expect("cutover field");

    let dir = std::env::temp_dir().join(format!("planet-e2-3-stale-store-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp store dir");

    let tile = TileId::new(Face(0), 4, 3, 5).expect("tile id");
    let params = World::from_definition(&legacy_def).expect("world params").params();
    {
        let legacy_spec = TileSpec::new(legacy_field.as_ref(), R, 32, 22);
        let built = legacy_spec.generate(tile);
        let rec = legacy_spec.record(&built).expect("encode pre-cutover tile record");
        let mut w = PackWriter::open(&dir, params, 16 * 1024 * 1024).expect("open pack writer");
        w.append(&rec).expect("write pre-cutover tile");
        w.finish().expect("commit pre-cutover pack");
        let store = TileStore::open(&dir, params).expect("open store for verification");
        assert!(legacy_spec.lookup(&store, tile).is_some(), "pre-cutover key reads back before cutover");
    }

    // Snapshot every byte on disk before opening with the cutover world.
    let before = snapshot_dir(&dir);

    // Open the existing store with the cutover field: stale key must miss cleanly and never alter or delete any file.
    {
        let store = TileStore::open(&dir, params).expect("open existing store");
        let cutover_spec = TileSpec::new(cutover_field.as_ref(), R, 32, 22);
        assert!(cutover_spec.lookup(&store, tile).is_none(), "cutover key must miss pre-cutover meshpack tile cleanly (GEN-238)");
        // Verify persistent render keys and MeshKeyer / mesh_key_field parity (GEN-236, GEN-238).
        let legacy_key = render_key(legacy_field.as_ref(), &TangentWarp, tile, 32, R);
        let cutover_key = render_key(cutover_field.as_ref(), &TangentWarp, tile, 32, R);
        assert_ne!(legacy_key, cutover_key, "cutover persistent render_key must differ from pre-cutover");
        let cutover_keyer = planet_generators::mesh::MeshKeyer::new(cutover_field.as_ref(), &TangentWarp, 32, R);
        assert_eq!(
            cutover_keyer.key(tile),
            planet_generators::mesh::mesh_key_field(cutover_field.as_ref(), &TangentWarp, tile, 32, R),
            "MeshKeyer must match mesh_key_field when band_limit_version > 0"
        );
        let legacy_keyer = planet_generators::mesh::MeshKeyer::new(legacy_field.as_ref(), &TangentWarp, 32, R);
        assert_eq!(
            legacy_keyer.key(tile),
            planet_generators::mesh::mesh_key_field(legacy_field.as_ref(), &TangentWarp, tile, 32, R),
            "MeshKeyer must match mesh_key_field when band_limit_version == 0"
        );
    }

    let after = snapshot_dir(&dir);
    assert_eq!(before, after, "opening a pre-cutover store under cutover must neither write into nor delete any store files");

    let _ = std::fs::remove_dir_all(&dir);
}
