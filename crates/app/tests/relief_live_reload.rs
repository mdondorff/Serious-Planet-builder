//! Tier A, WDEF-023, GEN-232, GEN-238, CON-29 (world-authoring O3): live `[relief.0]` reload through
//! `apply_relief_preserving_items` + `WorldTerrain::try_set_relief_definition` advances `geometry_epoch`,
//! rebuilds the shared field exactly once, preserves `base_hash` and authored items, refuses invalid
//! `GEN-232` tables without mutating live state, and produces bit-identical heights and input hashes to a
//! freshly opened world with the same `ReliefTable`.

use std::sync::Arc;

use planet::worldfield::WorldTerrain;
use planet::worldload::apply_relief_preserving_items;
use planet_core::cube::{face_to_direction, TangentWarp};
use planet_core::{Face, Vec3, EARTH_RADIUS_M as R};
use planet_generators::bake::tile::{TileGrid, TileId as PassTile, TileResult, TileStats};
use planet_generators::erosion_layer::{ErosionLayer, LayerSource, LayerTile};
use planet_generators::height::HeightField;
use planet_generators::height_fields::ErosionSwitch;
use planet_generators::water_halo::WaterHalo;
use planet_world_def::relief::{Method, ReliefTable};
use planet_world_def::stamp::{Stamp, StampKind};
use planet_world_def::{BodyId, ItemSpec, WorldDefinition};

const LAYER_CELLS: usize = 98_304;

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
        0x0303_0023_0001
    }
}

fn open_relief_world(def: WorldDefinition) -> WorldTerrain {
    let layer = Arc::new(ErosionLayer::new(Arc::new(ZeroLayer::new())).expect("zero layer"));
    let switch =
        ErosionSwitch { relief: None, layer, sea_level_m: 0.0, channels: None, halo: Arc::new(WaterHalo::sea_only()), plain_read: false };
    WorldTerrain::open(def, 16).expect("open 16-cell world").with_erosion_switch(switch)
}

fn find_land_points(field: &dyn HeightField) -> Vec<Vec3> {
    let mut out = Vec::new();
    for face_idx in 0..6u8 {
        let face = Face(face_idx);
        for iy in 0..8 {
            for ix in 0..8 {
                let u = -0.8 + 1.6 * (ix as f64 / 7.0);
                let v = -0.8 + 1.6 * (iy as f64 / 7.0);
                let d = face_to_direction(&TangentWarp, face, u, v);
                if field.height(d) > 80.0 {
                    out.push(d);
                    if out.len() >= 12 {
                        return out;
                    }
                }
            }
        }
    }
    out
}

// spec: WDEF-023, GEN-232, GEN-238, CON-29
#[test]
fn live_relief_reload_rebuilds_field_once_preserves_items_and_matches_fresh_world_bit_for_bit() {
    let mut initial = WorldDefinition::single_planet(R, 14);
    initial.set_relief(BodyId::PLANET, ReliefTable::earth());
    initial
        .put_item_spec(
            BodyId::PLANET,
            ItemSpec {
                id: 77,
                layer: "stamps".into(),
                priority: 0,
                dir: Vec3::new(1.0, 0.0, 0.0),
                content_hash: 0,
                reach_m: 1_200.0,
                max_delta_m: 300.0,
                stamp: None,
            }
            .with_stamp(Stamp::new(StampKind::Hill, [250.0, 0.0, 0.0])),
        )
        .unwrap();

    let live = open_relief_world(initial);
    let field_before = live.field().expect("initial field");
    let land = find_land_points(field_before.as_ref());
    assert!(!land.is_empty(), "expected land sample points on seed 14");

    let epoch_before = live.geometry_epoch();
    let builds_before = live.counters().field_builds;
    let hash_before = live.definition().hash();
    let base_before = live.definition().base_hash();
    let key_before = field_before.inputs_hash();

    // Mutate [relief.0]: raise meadow noise amplitude & change min_wavelength_m + blend_power.
    let mut edited_relief = ReliefTable::earth();
    edited_relief.blend_power = 2;
    edited_relief.recipes[1].amplitude_m = 4.5;
    if let Method::Noise(ref mut n) = edited_relief.recipes[1].method {
        n.wavelength_m = 64.0;
        n.min_wavelength_m = 2.0;
        n.gain = 0.6;
    }

    let updated_def = apply_relief_preserving_items(&live.definition(), edited_relief, BodyId::PLANET).expect("apply relief");
    assert_eq!(updated_def.base_hash(), base_before, "live relief swap must not move base_hash");
    assert_eq!(updated_def.hash(), hash_before, "live relief swap must not move item hash");
    assert_eq!(updated_def.item_ids(BodyId::PLANET).len(), 1, "authored item preserved");

    live.try_set_relief_definition(Arc::new(updated_def.clone())).expect("try_set_relief_definition accepts valid live relief");
    assert_eq!(live.geometry_epoch(), epoch_before + 1, "geometry_epoch advances for tile refresh");

    let field_after = live.field().expect("rebuilt field");
    assert_eq!(live.counters().field_builds, builds_before + 1, "compiled once during try_set_relief_definition and reused on field()");
    assert!(Arc::ptr_eq(&field_after, &live.field().expect("cached field")), "subsequent read reuses shared field");
    assert_eq!(live.counters().field_builds, builds_before + 1, "zero extra rebuilds on cached read");
    assert_ne!(field_after.inputs_hash(), key_before, "relief change moves field inputs_hash");

    // GEN-232 refusal safety: an uncompilable table (unknown stamp pack or impossible slope_max_deg) is refused
    // atomically without mutating live.definition(), geometry_epoch(), field_builds, or live field heights.
    let mut bad_stamp = ReliefTable::earth();
    if let Method::Stamps(ref mut s) = bad_stamp.recipes[0].method {
        s.stamp = "no_such_stamp_pack".into();
    }
    let bad_stamp_def = apply_relief_preserving_items(&live.definition(), bad_stamp, BodyId::PLANET).expect("valid WDEF-023 TOML");
    assert!(
        live.try_set_relief_definition(Arc::new(bad_stamp_def)).is_err(),
        "unknown stamp id must be refused before swapping live definition"
    );

    let mut bad_slope = ReliefTable::earth();
    bad_slope.recipes[1].amplitude_m = 500.0;
    bad_slope.recipes[1].slope_max_deg = 1.0;
    let bad_slope_def = apply_relief_preserving_items(&live.definition(), bad_slope, BodyId::PLANET).expect("valid WDEF-023 TOML");
    assert!(
        live.try_set_relief_definition(Arc::new(bad_slope_def)).is_err(),
        "GEN-232 slope-bound violation must be refused before swapping live definition"
    );

    assert_eq!(live.geometry_epoch(), epoch_before + 1, "refused relief changes do not advance geometry_epoch");
    assert_eq!(live.counters().field_builds, builds_before + 1, "refused relief changes do not bump field_builds");
    assert!(Arc::ptr_eq(&field_after, &live.field().expect("live field stays intact")), "live field unchanged after refusal");

    // CON-29: live-reloaded world equals a freshly opened world with the same [relief.0] bit for bit.
    let fresh = open_relief_world(updated_def);
    let field_fresh = fresh.field().expect("fresh field");
    assert_eq!(field_after.inputs_hash(), field_fresh.inputs_hash(), "CON-29 inputs_hash bit-equality");
    let mut any_changed = false;
    for &d in &land {
        let h_before = field_before.height(d);
        let h_after = field_after.height(d);
        let h_fresh = field_fresh.height(d);
        assert_eq!(h_after.to_bits(), h_fresh.to_bits(), "CON-29 bit-identical height at {d:?}: live={h_after} fresh={h_fresh}");
        if h_after.to_bits() != h_before.to_bits() {
            any_changed = true;
        }
    }
    assert!(any_changed, "edited [relief.0] must actually alter land heights");
}
