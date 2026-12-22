//! Tier A, GEN-203, GEN-230, GEN-237, GEN-238 and TEST-249 (S-Erosion-10 E2-3; collapsed onto one opened
//! world pair per F7 so `cargo-nextest` opens the cutover + legacy worlds once instead of four times across
//! separate processes, keeping every assertion with a per-case message).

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
use planet_generators::compact::compact_tile_field;
use planet_generators::erosion_layer::{ErosionLayer, LayerSource, LayerTile};
use planet_generators::height::HeightField;
use planet_generators::height_fields::ErosionSwitch;
use planet_generators::water_halo::WaterHalo;
use planet_world_def::relief::ReliefTable;
use planet_world_def::stamp::{Stamp, StampKind};
use planet_world_def::{BodyId, ItemSpec, WorldDefinition};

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

fn find_inland_point(field: &dyn HeightField) -> Vec3 {
    for f in 0..6u8 {
        for iy in 0..16 {
            for ix in 0..16 {
                let s = -0.8 + 1.6 * (ix as f64) / 15.0;
                let t = -0.8 + 1.6 * (iy as f64) / 15.0;
                let d = face_to_direction(&TangentWarp, Face(f), s, t);
                if field.height(d) > 300.0 {
                    return d;
                }
            }
        }
    }
    panic!("[case: inland-probe] expected an inland sample point above 300 m");
}

fn check_land_relief_and_sea_floor(
    cutover_def: &WorldDefinition,
    legacy_def: &WorldDefinition,
    cutover_world: &WorldTerrain,
    legacy_world: &WorldTerrain,
    cutover_field: &dyn HeightField,
    legacy_field: &dyn HeightField,
) {
    assert_eq!(
        cutover_def.relief(BodyId::PLANET),
        Some(&ReliefTable::earth()),
        "[case: default_earth_world_enables_local_relief_on_land_and_keeps_sea_floor_unchanged] default Earth world must carry ReliefTable::earth()"
    );
    assert_eq!(
        cutover_def.hash(),
        legacy_def.hash(),
        "[case: default_earth_world_enables_local_relief_on_land_and_keeps_sea_floor_unchanged] WDEF-023: [relief] does not change the definition hash"
    );

    assert_eq!(
        cutover_world.id(),
        cutover_field.implementation_id(),
        "[case: default_earth_world_enables_local_relief_on_land_and_keeps_sea_floor_unchanged] WorldTerrain::id() must match the built local-relief field id"
    );
    assert!(
        cutover_world.id().ends_with("+localrelief"),
        "[case: default_earth_world_enables_local_relief_on_land_and_keeps_sea_floor_unchanged] expected +localrelief id, got {}",
        cutover_world.id()
    );
    assert_eq!(
        legacy_world.id(),
        legacy_field.implementation_id(),
        "[case: default_earth_world_enables_local_relief_on_land_and_keeps_sea_floor_unchanged] pre-cutover WorldTerrain::id() must match its built field id"
    );
    assert!(
        !legacy_world.id().ends_with("+localrelief"),
        "[case: default_earth_world_enables_local_relief_on_land_and_keeps_sea_floor_unchanged] unexpected +localrelief on plain single_planet: {}",
        legacy_world.id()
    );

    assert!(
        cutover_field.band_limit_version() > 0,
        "[case: default_earth_world_enables_local_relief_on_land_and_keeps_sea_floor_unchanged] cutover Earth world must have band-limited local relief active"
    );
    assert_eq!(
        legacy_field.band_limit_version(),
        0,
        "[case: default_earth_world_enables_local_relief_on_land_and_keeps_sea_floor_unchanged] plain single_planet without [relief] keeps band_limit_version == 0"
    );
    assert_eq!(
        cutover_field.bounds_version(),
        planet_generators::local_relief::LOCAL_RELIEF_BOUNDS_VERSION,
        "[case: default_earth_world_enables_local_relief_on_land_and_keeps_sea_floor_unchanged] cutover Earth world must report LOCAL_RELIEF_BOUNDS_VERSION"
    );
    assert_eq!(
        legacy_field.bounds_version(),
        0,
        "[case: default_earth_world_enables_local_relief_on_land_and_keeps_sea_floor_unchanged] plain single_planet without [relief] keeps bounds_version == 0"
    );
    assert_ne!(
        cutover_field.inputs_hash(),
        legacy_field.inputs_hash(),
        "[case: default_earth_world_enables_local_relief_on_land_and_keeps_sea_floor_unchanged] shipped relief table must change field inputs_hash so keys differ"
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
                        "[case: default_earth_world_enables_local_relief_on_land_and_keeps_sea_floor_unchanged] sea floor must keep crease band bit-for-bit (face {f}, h_old={h_old}, h_new={h_new})"
                    );
                }
            }
        }
    }
    assert!(
        land_tested >= 10,
        "[case: default_earth_world_enables_local_relief_on_land_and_keeps_sea_floor_unchanged] expected >= 10 land probe points, got {land_tested}"
    );
    assert!(
        land_changed >= 10,
        "[case: default_earth_world_enables_local_relief_on_land_and_keeps_sea_floor_unchanged] expected local relief to change land heights, got {land_changed}/{land_tested}"
    );
    assert!(
        sea_tested >= 10,
        "[case: default_earth_world_enables_local_relief_on_land_and_keeps_sea_floor_unchanged] expected >= 10 deep-ocean probe points, got {sea_tested}"
    );
}

fn check_stale_store_key_miss_and_read_only(legacy_def: &WorldDefinition, cutover_field: &dyn HeightField, legacy_field: &dyn HeightField) {
    let dir = std::env::temp_dir().join(format!("planet-e2-3-stale-store-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp store dir");

    let tile = TileId::new(Face(0), 4, 3, 5).expect("tile id");
    let params = World::from_definition(legacy_def).expect("world params").params();
    {
        let legacy_spec = TileSpec::new(legacy_field, R, 32, 22);
        let built = legacy_spec.generate(tile);
        let rec = legacy_spec.record(&built).expect("encode pre-cutover tile record");
        let mut w = PackWriter::open(&dir, params, 16 * 1024 * 1024).expect("open pack writer");
        w.append(&rec).expect("write pre-cutover tile");
        w.finish().expect("commit pre-cutover pack");
        let store = TileStore::open(&dir, params).expect("open store for verification");
        assert!(
            legacy_spec.lookup(&store, tile).is_some(),
            "[case: cutover_misses_pre_cutover_store_keys_cleanly_without_modifying_the_store] pre-cutover key reads back before cutover"
        );
    }

    // Snapshot every byte on disk before opening with the cutover world.
    let before = snapshot_dir(&dir);

    // Open the existing store with the cutover field: stale key must miss cleanly and never alter or delete any file.
    {
        let store = TileStore::open(&dir, params).expect("open existing store");
        let cutover_spec = TileSpec::new(cutover_field, R, 32, 22);
        assert!(
            cutover_spec.lookup(&store, tile).is_none(),
            "[case: cutover_misses_pre_cutover_store_keys_cleanly_without_modifying_the_store] cutover key must miss pre-cutover meshpack tile cleanly (GEN-238)"
        );
        // Verify persistent render keys and MeshKeyer / mesh_key_field parity (GEN-236, GEN-238).
        let legacy_key = render_key(legacy_field, &TangentWarp, tile, 32, R);
        let cutover_key = render_key(cutover_field, &TangentWarp, tile, 32, R);
        assert_ne!(
            legacy_key, cutover_key,
            "[case: cutover_misses_pre_cutover_store_keys_cleanly_without_modifying_the_store] cutover persistent render_key must differ from pre-cutover"
        );
        let cutover_keyer = planet_generators::mesh::MeshKeyer::new(cutover_field, &TangentWarp, 32, R);
        assert_eq!(
            cutover_keyer.key(tile),
            planet_generators::mesh::mesh_key_field(cutover_field, &TangentWarp, tile, 32, R),
            "[case: cutover_misses_pre_cutover_store_keys_cleanly_without_modifying_the_store] MeshKeyer must match mesh_key_field when band_limit_version > 0"
        );
        let legacy_keyer = planet_generators::mesh::MeshKeyer::new(legacy_field, &TangentWarp, 32, R);
        assert_eq!(
            legacy_keyer.key(tile),
            planet_generators::mesh::mesh_key_field(legacy_field, &TangentWarp, tile, 32, R),
            "[case: cutover_misses_pre_cutover_store_keys_cleanly_without_modifying_the_store] MeshKeyer must match mesh_key_field when band_limit_version == 0"
        );
    }

    let after = snapshot_dir(&dir);
    assert_eq!(
        before, after,
        "[case: cutover_misses_pre_cutover_store_keys_cleanly_without_modifying_the_store] opening a pre-cutover store under cutover must neither write into nor delete any store files"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

fn check_micro_deviation_bounds_and_enclosure(field: &dyn HeightField, dir: Vec3) {
    let mut prev = f64::INFINITY;
    let mut devs = [0.0f64; 9];
    for (idx, level) in (12u8..=20).enumerate() {
        let tile = TileId::from_direction(&TangentWarp, dir, level);
        let d = field.tile_deviation_bound_m(tile, 32, R);
        assert!(
            d <= prev + 1e-12,
            "[case: earth_relief_micro_deviation_bounds_decay_to_zero_by_level_20_and_enclose_heights] deviation bound must not grow with finer level: L{level}={d} > prev={prev}"
        );
        prev = d;
        devs[idx] = d;
        // Check GEN-203 height_bounds strictly encloses tile centre and corners at every level.
        let (lo, hi) = field.height_bounds(dir, 2.0e-3 / f64::from(1u32 << (level - 12)));
        let h = field.height(dir);
        assert!(
            lo <= h && h <= hi,
            "[case: earth_relief_micro_deviation_bounds_decay_to_zero_by_level_20_and_enclose_heights] height_bounds [{lo}, {hi}] must enclose h={h} at L{level}"
        );
    }
    // Micro meadow adopts min_wavelength_m = 1.5 (finest octave ~1.79 m): wakes by L19, full band by L20.
    assert!(
        devs[6] > 0.0,
        "[case: earth_relief_micro_deviation_bounds_decay_to_zero_by_level_20_and_enclose_heights] expected positive deviation bound at L18 with micro meadow (1.79 m octave), got {}",
        devs[6]
    );
    assert!(
        devs[7] > 0.0,
        "[case: earth_relief_micro_deviation_bounds_decay_to_zero_by_level_20_and_enclose_heights] expected positive deviation bound at L19 with micro meadow (1.79 m octave), got {}",
        devs[7]
    );
    assert_eq!(
        devs[8], 0.0,
        "[case: earth_relief_micro_deviation_bounds_decay_to_zero_by_level_20_and_enclose_heights] expected zero deviation bound at L20 with micro meadow, got {}",
        devs[8]
    );
}

fn check_shared_field_edits_inside_and_outside_reach(
    base_def: WorldDefinition,
    shared_world: &WorldTerrain,
    pre: &Arc<dyn HeightField>,
    p_in: Vec3,
    sw: ErosionSwitch,
) {
    let reach_rad = pre.read_reach_rad();
    assert!(
        reach_rad > 0.0,
        "[case: shared_field_after_edit_matches_fresh_world_bit_for_bit_inside_and_outside_reach] local relief must report a positive read reach"
    );

    let mut tangent = Vec3::new(0.0, 1.0, 0.0) - p_in * p_in.y;
    if tangent.length() < 1e-6 {
        tangent = Vec3::new(1.0, 0.0, 0.0) - p_in * p_in.x;
    }
    let tangent = tangent.normalized();
    // Just inside the stamp/relief reach (half a reach away) and far outside (antipodal / >10x reach).
    let p_halo = (p_in + tangent * (reach_rad * 0.4)).normalized();
    let p_out = (-p_in).normalized();
    let tile_in = TileId::from_direction(&TangentWarp, p_in, 14);
    let tile_out = TileId::from_direction(&TangentWarp, p_out, 14);
    let cap_rad = 1.5e-4;

    let h_pre_in = pre.height(p_in);
    let h_pre_out = pre.height(p_out);

    // 1. Stamp edit inside relief reach.
    let mut edited_def = base_def;
    let stamp = ItemSpec {
        id: 42,
        layer: "stamps".into(),
        priority: 0,
        dir: p_in,
        content_hash: 0,
        reach_m: 1_000.0,
        max_delta_m: 120.0,
        stamp: None,
    }
    .with_stamp(Stamp::new(StampKind::Hill, [75.0, 0.0, 0.0]));
    edited_def.put_item_spec(BodyId::PLANET, stamp).expect("put stamp");
    shared_world.set_definition(Arc::new(edited_def.clone())).expect("swap edited definition");
    let shared_after_stamp = shared_world.field().expect("shared field after stamp");
    let fresh_after_stamp =
        WorldTerrain::open(edited_def.clone(), RES).expect("fresh open").with_erosion_switch(sw.clone()).field().expect("fresh field");

    assert_eq!(
        shared_after_stamp.inputs_hash(),
        fresh_after_stamp.inputs_hash(),
        "[case: shared_field_after_edit_matches_fresh_world_bit_for_bit_inside_and_outside_reach] inputs_hash matches fresh after stamp"
    );
    // STRM-027: `item_revision()` is unique per `WorldDefinition` instance/clone, so compare non-zero + changed vs pre-edit.
    assert_ne!(
        shared_after_stamp.item_revision(),
        0,
        "[case: shared_field_after_edit_matches_fresh_world_bit_for_bit_inside_and_outside_reach] item_revision must be non-zero after stamp"
    );
    assert_ne!(
        shared_after_stamp.item_revision(),
        pre.item_revision(),
        "[case: shared_field_after_edit_matches_fresh_world_bit_for_bit_inside_and_outside_reach] item_revision must advance after stamp edit"
    );
    assert_ne!(
        shared_after_stamp.height(p_in).to_bits(),
        h_pre_in.to_bits(),
        "[case: shared_field_after_edit_matches_fresh_world_bit_for_bit_inside_and_outside_reach] stamp edit must change height inside reach"
    );
    assert_eq!(
        shared_after_stamp.height(p_out).to_bits(),
        h_pre_out.to_bits(),
        "[case: shared_field_after_edit_matches_fresh_world_bit_for_bit_inside_and_outside_reach] stamp edit must leave antipodal point bit-equal"
    );
    for (label, p) in [("in", p_in), ("halo", p_halo), ("out", p_out)] {
        assert_eq!(
            shared_after_stamp.height(p).to_bits(),
            fresh_after_stamp.height(p).to_bits(),
            "[case: shared_field_after_edit_matches_fresh_world_bit_for_bit_inside_and_outside_reach] shared height matches fresh bit-for-bit after stamp ({label})"
        );
        let (sb_lo, sb_hi) = shared_after_stamp.height_bounds(p, cap_rad);
        let (fb_lo, fb_hi) = fresh_after_stamp.height_bounds(p, cap_rad);
        assert_eq!(
            (sb_lo.to_bits(), sb_hi.to_bits()),
            (fb_lo.to_bits(), fb_hi.to_bits()),
            "[case: shared_field_after_edit_matches_fresh_world_bit_for_bit_inside_and_outside_reach] height_bounds match fresh ({label})"
        );
    }
    for (label, tile) in [("in", tile_in), ("out", tile_out)] {
        let sc = compact_tile_field(shared_after_stamp.as_ref(), &TangentWarp, tile, 32, R);
        let fc = compact_tile_field(fresh_after_stamp.as_ref(), &TangentWarp, tile, 32, R);
        assert_eq!(
            sc.content_hash(),
            fc.content_hash(),
            "[case: shared_field_after_edit_matches_fresh_world_bit_for_bit_inside_and_outside_reach] compact tile matches fresh bit-for-bit after stamp ({label})"
        );
    }

    // 2. Second stamp edit OUTSIDE `tile_in`'s relief read reach (at `p_out`, antipodal > 10x reach away).
    let mut outside_def = edited_def;
    let stamp_out = ItemSpec {
        id: 43,
        layer: "stamps".into(),
        priority: 0,
        dir: p_out,
        content_hash: 0,
        reach_m: 1_000.0,
        max_delta_m: 120.0,
        stamp: None,
    }
    .with_stamp(Stamp::new(StampKind::Hill, [60.0, 0.0, 0.0]));
    outside_def.put_item_spec(BodyId::PLANET, stamp_out).expect("put outside stamp");
    let tile_in_before_out = compact_tile_field(shared_after_stamp.as_ref(), &TangentWarp, tile_in, 32, R);
    shared_world.set_definition(Arc::new(outside_def.clone())).expect("swap outside-reach stamp definition");
    let shared_after_outside = shared_world.field().expect("shared field after outside stamp");
    let fresh_after_outside = WorldTerrain::open(outside_def.clone(), RES)
        .expect("fresh open outside")
        .with_erosion_switch(sw.clone())
        .field()
        .expect("fresh outside field");
    assert_eq!(
        shared_after_outside.inputs_hash(),
        fresh_after_outside.inputs_hash(),
        "[case: shared_field_after_edit_matches_fresh_world_bit_for_bit_inside_and_outside_reach] inputs_hash matches fresh after outside stamp"
    );
    assert_ne!(
        shared_after_outside.height(p_out).to_bits(),
        h_pre_out.to_bits(),
        "[case: shared_field_after_edit_matches_fresh_world_bit_for_bit_inside_and_outside_reach] outside stamp edit must change height at p_out"
    );
    assert_eq!(
        shared_after_outside.height(p_in).to_bits(),
        shared_after_stamp.height(p_in).to_bits(),
        "[case: shared_field_after_edit_matches_fresh_world_bit_for_bit_inside_and_outside_reach] outside stamp edit must leave p_in bit-equal"
    );
    assert_eq!(
        compact_tile_field(shared_after_outside.as_ref(), &TangentWarp, tile_in, 32, R).content_hash(),
        tile_in_before_out.content_hash(),
        "[case: shared_field_after_edit_matches_fresh_world_bit_for_bit_inside_and_outside_reach] outside stamp edit must leave tile_in bit-equal"
    );
    for (label, p) in [("in", p_in), ("halo", p_halo), ("out", p_out)] {
        assert_eq!(
            shared_after_outside.height(p).to_bits(),
            fresh_after_outside.height(p).to_bits(),
            "[case: shared_field_after_edit_matches_fresh_world_bit_for_bit_inside_and_outside_reach] shared height matches fresh bit-for-bit after outside stamp ({label})"
        );
        let (sb_lo, sb_hi) = shared_after_outside.height_bounds(p, cap_rad);
        let (fb_lo, fb_hi) = fresh_after_outside.height_bounds(p, cap_rad);
        assert_eq!(
            (sb_lo.to_bits(), sb_hi.to_bits()),
            (fb_lo.to_bits(), fb_hi.to_bits()),
            "[case: shared_field_after_edit_matches_fresh_world_bit_for_bit_inside_and_outside_reach] height_bounds match fresh after outside stamp ({label})"
        );
    }
    for (label, tile) in [("in", tile_in), ("out", tile_out)] {
        let sc = compact_tile_field(shared_after_outside.as_ref(), &TangentWarp, tile, 32, R);
        let fc = compact_tile_field(fresh_after_outside.as_ref(), &TangentWarp, tile, 32, R);
        assert_eq!(
            sc.content_hash(),
            fc.content_hash(),
            "[case: shared_field_after_edit_matches_fresh_world_bit_for_bit_inside_and_outside_reach] compact tile matches fresh bit-for-bit after outside stamp ({label})"
        );
    }

    // 3. Relief table edit on the same shared WorldTerrain.
    let mut relief_def = outside_def;
    let mut relief = relief_def.relief(BodyId::PLANET).expect("earth relief").clone();
    relief.recipes[0].amplitude_m *= 1.5;
    relief.recipes[1].amplitude_m *= 1.5;
    relief_def.set_relief(BodyId::PLANET, relief);
    shared_world.set_definition(Arc::new(relief_def.clone())).expect("swap relief definition");
    let shared_after_relief = shared_world.field().expect("shared field after relief edit");
    let fresh_after_relief =
        WorldTerrain::open(relief_def, RES).expect("fresh open relief").with_erosion_switch(sw).field().expect("fresh relief field");

    assert_eq!(
        shared_after_relief.inputs_hash(),
        fresh_after_relief.inputs_hash(),
        "[case: shared_field_after_edit_matches_fresh_world_bit_for_bit_inside_and_outside_reach] inputs_hash matches fresh after relief edit"
    );
    assert_ne!(
        shared_after_relief.inputs_hash(),
        shared_after_outside.inputs_hash(),
        "[case: shared_field_after_edit_matches_fresh_world_bit_for_bit_inside_and_outside_reach] relief edit must change inputs_hash compared to pre-relief state"
    );
    assert_ne!(
        shared_after_relief.height(p_in).to_bits(),
        shared_after_outside.height(p_in).to_bits(),
        "[case: shared_field_after_edit_matches_fresh_world_bit_for_bit_inside_and_outside_reach] relief edit must change height at land sample p_in"
    );
    assert_ne!(
        shared_after_relief.item_revision(),
        0,
        "[case: shared_field_after_edit_matches_fresh_world_bit_for_bit_inside_and_outside_reach] item_revision must remain non-zero after relief edit"
    );
    for (label, p) in [("in", p_in), ("halo", p_halo), ("out", p_out)] {
        assert_eq!(
            shared_after_relief.height(p).to_bits(),
            fresh_after_relief.height(p).to_bits(),
            "[case: shared_field_after_edit_matches_fresh_world_bit_for_bit_inside_and_outside_reach] shared height matches fresh bit-for-bit after relief edit ({label})"
        );
        let (sb_lo, sb_hi) = shared_after_relief.height_bounds(p, cap_rad);
        let (fb_lo, fb_hi) = fresh_after_relief.height_bounds(p, cap_rad);
        assert_eq!(
            (sb_lo.to_bits(), sb_hi.to_bits()),
            (fb_lo.to_bits(), fb_hi.to_bits()),
            "[case: shared_field_after_edit_matches_fresh_world_bit_for_bit_inside_and_outside_reach] height_bounds match fresh after relief edit ({label})"
        );
    }
    for (label, tile) in [("in", tile_in), ("out", tile_out)] {
        let sc = compact_tile_field(shared_after_relief.as_ref(), &TangentWarp, tile, 32, R);
        let fc = compact_tile_field(fresh_after_relief.as_ref(), &TangentWarp, tile, 32, R);
        assert_eq!(
            sc.content_hash(),
            fc.content_hash(),
            "[case: shared_field_after_edit_matches_fresh_world_bit_for_bit_inside_and_outside_reach] compact tile matches fresh bit-for-bit after relief edit ({label})"
        );
    }
}

// spec: GEN-203, GEN-230, GEN-237, GEN-238, TEST-249, CON-29
#[test]
fn default_earth_world_relief_cutover_store_edits_and_bounds() {
    let seed = 14u64;
    let sw = switch();
    let cutover_def = default_world(seed, R);
    let legacy_def = WorldDefinition::single_planet(R, seed);

    // Open the cutover and legacy worlds once and reuse them across all four cases.
    let cutover_world = WorldTerrain::open(cutover_def.clone(), RES).expect("open cutover").with_erosion_switch(sw.clone());
    let legacy_world = WorldTerrain::open(legacy_def.clone(), RES).expect("open pre-cutover").with_erosion_switch(sw.clone());
    let cutover_field = cutover_world.field().expect("cutover field");
    let legacy_field = legacy_world.field().expect("pre-cutover field");

    check_land_relief_and_sea_floor(
        &cutover_def,
        &legacy_def,
        &cutover_world,
        &legacy_world,
        cutover_field.as_ref(),
        legacy_field.as_ref(),
    );
    check_stale_store_key_miss_and_read_only(&legacy_def, cutover_field.as_ref(), legacy_field.as_ref());
    let inland = find_inland_point(cutover_field.as_ref());
    check_micro_deviation_bounds_and_enclosure(cutover_field.as_ref(), inland);
    // Run the mutating shared-field edit checks last so earlier cases see the untouched cutover world.
    check_shared_field_edits_inside_and_outside_reach(cutover_def, &cutover_world, &cutover_field, inland, sw);
}
