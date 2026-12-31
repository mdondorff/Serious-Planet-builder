//! REND-097, GEN-243, STRM-091: the world's rain map and the part it gives a lit plan. The check of the tiles against the map is what keeps the map up to date with the rain, whoever writes the rain.

use planet::matplan::{attach_rain, MaterialRules};
use planet::worldfield::{legacy_world, WorldTerrain};
use planet_cache::global_store::{build_global, GlobalWorld};
use planet_cache::pack::DEFAULT_MAX_PACK_BYTES;
use planet_core::cube::TangentWarp;
use planet_core::{Face, PlanetFixed, TileId, Vec3};
use planet_frame::look::file::LookParams;
use planet_frame::one_material::TileDriverRanges;
use planet_frame::terrain::{TerrainDraw, TileState};
use planet_frame::{Camera, TerrainPlan};
use planet_generators::climate::f16_from_f32;
use planet_generators::compact::compact_tile_field;
use planet_generators::rain_map::RainMap;
use planet_world_def::{BodyId, WorldDefinition};
use std::sync::Arc;

const R: f64 = 6_371_000.0;

fn id(face: u8, level: u8, x: u32, y: u32) -> TileId {
    TileId::new(Face(face), level, x, y).unwrap()
}

fn node(tile: TileId) -> TerrainDraw {
    TerrainDraw {
        tile,
        level: tile.level(),
        origin: PlanetFixed(Vec3::new(R, 0.0, 0.0)),
        camera_relative_origin: [0.0; 3],
        morph: 0.0,
        morph_start_m: 0.0,
        morph_end_m: 0.0,
        color: [0; 4],
        mesh_key: 0,
        preview: false,
        transient_only: false,
        capped: false,
        stitch: 0,
        fine: 0,
        quadrants: 0b1111,
        state: TileState::Exact,
    }
}

/// A lit plan of three far tiles and a near one.
fn plan() -> TerrainPlan {
    let camera = Camera::looking_at_centre(PlanetFixed(Vec3::new(3.0 * R, 0.0, 0.0)), Vec3::new(0.0, 0.0, 1.0), 1.0, 1.0, 1.0);
    let lit = planet_frame::viewer::viewer_lit_plan(&LookParams::default(), R, 0.0, true, false).unwrap();
    let mut p = planet_frame::viewer::lit_warm_plan(camera, (64, 64), 16, lit);
    p.nodes = vec![node(id(0, 3, 4, 4)), node(id(0, 3, 5, 4)), node(id(1, 2, 1, 1)), node(id(0, 9, 100, 200))];
    p
}

// spec: REND-097, GEN-243
#[test]
fn every_far_tile_a_world_builds_agrees_with_the_worlds_map_and_other_rain_is_found_without_being_told() {
    let world = WorldTerrain::open(WorldDefinition::single_planet(R, 5), 64).unwrap();
    let map = world.rain_map().expect("a world over a bake has the map");
    assert!(Arc::ptr_eq(&map, &world.rain_map().unwrap()), "made once");
    let field = world.field().unwrap();
    let ranges = |t: TileId| Some(TileDriverRanges::from_compact_tile(&compact_tile_field(field.as_ref(), &TangentWarp, t, 16, R)));
    let mut p = plan();
    attach_rain(Some(&map), &mut p, ranges);
    let part = p.rain.as_ref().unwrap();
    assert_eq!((part.key, part.stale.as_slice()), (map.key(), &[][..]));
    assert_eq!([0u32, 1, 2, 3].map(|n| part.word(n, p.nodes[n as usize].tile, 64) != 0), [true, true, true, false]);
    // The rain of the world changes at one point of the first tile and the map is not made again (or the other way round): that tile draws its own rain.
    let mut codes = map.codes().to_vec();
    codes[(36 * 65 + 36) as usize] = f16_from_f32(3_999.0);
    let old = Arc::new(RainMap::from_codes(64, codes).unwrap());
    attach_rain(Some(&old), &mut p, ranges);
    assert_eq!(p.rain.as_ref().unwrap().stale, [0]);
    // No map, and no lit frame: no part.
    attach_rain(None, &mut p, ranges);
    assert_eq!(p.rain, None);
    p.lit = None;
    attach_rain(Some(&map), &mut p, ranges);
    assert_eq!(p.rain, None);
}

// spec: REND-097
#[test]
fn the_material_part_of_a_lit_plan_carries_the_map_and_counts_the_stale_tiles() {
    let world = WorldTerrain::open(WorldDefinition::single_planet(R, 5), 64).unwrap();
    let map = world.rain_map().unwrap();
    let field = world.field().unwrap();
    let look = LookParams::default().surface_material;
    let mut rules = MaterialRules::default();
    let mut p = plan();
    rules.attach_with_field(&world.definition(), BodyId::PLANET, &look, field.as_ref(), R, Some(&map), &mut p).unwrap();
    assert_eq!((p.rain.as_ref().unwrap().key, rules.rain_stale), (map.key(), 0));
    let other = Arc::new(RainMap::from_codes(64, vec![f16_from_f32(700.0); map.codes().len()]).unwrap());
    rules.attach_with_field(&world.definition(), BodyId::PLANET, &look, field.as_ref(), R, Some(&other), &mut p).unwrap();
    assert_eq!((p.rain.as_ref().unwrap().stale.as_slice(), rules.rain_stale), (&[0, 1, 2][..], 3));
    rules.attach_with_field(&world.definition(), BodyId::PLANET, &look, field.as_ref(), R, None, &mut p).unwrap();
    assert_eq!((p.rain.as_ref(), rules.rain_stale), (None, 0));
}

// spec: REND-097
#[test]
fn a_look_without_the_material_function_still_checks_the_far_tiles() {
    let world = WorldTerrain::open(WorldDefinition::single_planet(R, 5), 64).unwrap();
    let field = world.field().unwrap();
    let look = planet_frame::look::file::SurfaceMaterialLook { on: false, ..LookParams::default().surface_material };
    let other = Arc::new(RainMap::from_codes(64, vec![f16_from_f32(700.0); 6 * 65 * 65]).unwrap());
    let (mut rules, mut p) = (MaterialRules::default(), plan());
    rules.attach_with_field(&world.definition(), BodyId::PLANET, &look, field.as_ref(), R, Some(&other), &mut p).unwrap();
    assert!(p.surface_material.is_none());
    assert_eq!(p.rain.unwrap().stale, [0, 1, 2]);
}

// spec: REND-094, REND-097
#[test]
fn a_wet_node_between_a_tiles_points_keeps_the_tile_from_the_one_material_flag() {
    use planet_frame::one_material::Iv;
    use planet_frame::surface_material::NODE_ONE_MATERIAL_BIT;
    // A flat arid tile: all sand at 50 mm.
    let dry = f16_from_f32(50.0);
    let ranges = TileDriverRanges {
        slope_cos: Iv(0.995, 1.0),
        height_m: Iv(100.0, 140.0),
        temp_c: Iv(20.0, 20.0),
        prec_mm: Iv(50.0, 50.0),
        soil_m: Iv(1.0, 1.0),
        moisture: Iv(0.2, 0.2),
        insolation: Iv(0.5, 0.5),
        fill_m: Iv(0.0, 0.0),
        erosion_m: Iv(0.0, 0.0),
        rain: planet_generators::rain_map::rain_fingerprint(&[dry; 81]),
    };
    let codes = vec![dry; 6 * 513 * 513];
    let even = Arc::new(RainMap::from_codes(512, codes.clone()).unwrap());
    // One wet node inside the first tile (nodes 256 to 320), on none of its points (every 8th node).
    let mut wet = codes;
    wet[261 * 513 + 261] = f16_from_f32(2_500.0);
    let wet = Arc::new(RainMap::from_codes(512, wet).unwrap());
    let def = Arc::new(WorldDefinition::single_planet(R, 5));
    let look = LookParams::default().surface_material;
    let mut rules = MaterialRules::default();
    let mut flagged = |map: Option<&Arc<RainMap>>| {
        let mut p = plan();
        rules.attach_with_ranges(&def, BodyId::PLANET, &look, map, &mut p, |_| Some(ranges)).unwrap();
        assert!(p.rain.as_ref().is_none_or(|r| r.stale.is_empty()), "the points of both maps are the tile's");
        let words = &p.surface_material.as_ref().unwrap().node_words;
        [0usize, 1].map(|n| words[n] & NODE_ONE_MATERIAL_BIT != 0)
    };
    assert_eq!(flagged(None), [true, true]);
    assert_eq!(flagged(Some(&even)), [true, true]);
    assert_eq!(flagged(Some(&wet)), [false, true], "the tile with the wet node draws its materials in full, its neighbour stays flagged");
}

// spec: REND-097
#[test]
fn a_world_with_the_map_off_or_without_a_bake_has_none() {
    let world = WorldTerrain::open(WorldDefinition::single_planet(R, 5), 16).unwrap();
    assert!(world.rain_map().is_some());
    assert!(world.with_rain_map(false).rain_map().is_none());
    assert!(WorldTerrain::open(legacy_world(7, R), 16).unwrap().rain_map().is_none(), "the reference field reads no bake");
}

// spec: STRM-091
#[test]
fn a_stored_world_reads_the_map_of_its_store() {
    let def = WorldDefinition::single_planet(R, 5);
    let dir = std::env::temp_dir().join(format!("planet-rain-map-world-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    build_global(&dir, &GlobalWorld::from_definition(&def).unwrap(), 16, 2, DEFAULT_MAX_PACK_BYTES).unwrap();
    let stored = WorldTerrain::open_store(def.clone(), &dir, 16).unwrap().rain_map().expect("the store holds the map");
    assert_eq!(stored.key(), WorldTerrain::open(def, 16).unwrap().rain_map().unwrap().key());
    let _ = std::fs::remove_dir_all(&dir);
}
