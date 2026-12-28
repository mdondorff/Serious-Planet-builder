//! Tier B: a live drag of the surface-material table (WDEF-021) keeps the height field, the floods and the material plan's tile caches (WDEF-022:
//! the table is outside both hashes, so no height and no region changed); an edit of the items still takes the full path. The plan and the probe of
//! a material-only swap equal those of a full swap (CON-29).

use planet::matplan::MaterialRules;
use planet::worldfield::WorldTerrain;
use planet_core::{PlanetFixed, TileId, Vec3};
use planet_frame::look::file::{LookParams, SurfaceMaterialLook};
use planet_frame::look::shading::ShadeView;
use planet_frame::terrain::{TerrainDraw, TileState};
use planet_frame::{Camera, TerrainPlan};
use planet_world_def::stamp::{Stamp, StampKind};
use planet_world_def::surface_material::SurfaceMaterialTable;
use planet_world_def::{BodyId, ItemSpec, WorldDefinition};
use std::sync::Arc;

const R: f64 = planet_core::EARTH_RADIUS_M;

fn unit(lat_deg: f64, lon_deg: f64) -> Vec3 {
    let (la, lo) = (lat_deg.to_radians(), lon_deg.to_radians());
    Vec3::new(libm::cos(la) * libm::cos(lo), libm::cos(la) * libm::sin(lo), libm::sin(la))
}

fn hill(id: u128, lat: f64, lon: f64) -> ItemSpec {
    ItemSpec {
        id,
        layer: "stamps".into(),
        priority: 0,
        dir: unit(lat, lon),
        content_hash: 0,
        reach_m: 1_500.0,
        max_delta_m: 500.0,
        stamp: None,
    }
    .with_stamp(Stamp::new(StampKind::Hill, [300.0, 0.0, 0.0]))
}

fn definition_with_a_hill() -> WorldDefinition {
    let mut def = WorldDefinition::single_planet(R, 7);
    def.put_item_spec(BodyId::PLANET, hill(42, 35.0, 12.0)).unwrap();
    def
}

/// The Earth table with the first entry's trapezoid shifted by `shift` (a drag tick).
fn dragged(shift: f64) -> SurfaceMaterialTable {
    let mut t = SurfaceMaterialTable::earth();
    for r in &mut t.substrates[0].responses {
        for a in &mut r.at {
            if a.is_finite() {
                *a += shift;
            }
        }
    }
    t
}

fn with_table(def: &Arc<WorldDefinition>, table: SurfaceMaterialTable) -> Arc<WorldDefinition> {
    Arc::new(planet::worldload::apply_surface_material_preserving_items(def, table, BodyId::PLANET).unwrap())
}

// spec: WDEF-022, REND-080
#[test]
fn a_material_only_swap_keeps_the_field_and_the_epoch_and_a_full_swap_does_not() {
    let world = WorldTerrain::open(definition_with_a_hill(), 16).unwrap();
    let first = world.field().unwrap();
    let (epoch, builds) = (world.geometry_epoch(), world.counters().field_builds);
    for tick in 0..50 {
        let next = with_table(&world.definition(), dragged(f64::from(tick) * 0.01));
        world.set_surface_material_only(next).unwrap();
    }
    assert_eq!(world.geometry_epoch(), epoch, "the geometry did not change");
    assert!(Arc::ptr_eq(&first, &world.field().unwrap()), "the same field, not a rebuild");
    assert_eq!(world.counters().field_builds, builds, "no field was built by 50 drag ticks");
    assert_eq!(world.definition().surface_material(BodyId::PLANET).as_ref(), &dragged(0.49), "the live table is the last tick's");

    // A full swap (an item edit) takes the full path: a new epoch, a new field.
    let mut edited = (*world.definition()).clone();
    edited.put_item_spec(BodyId::PLANET, hill(43, 36.0, 13.0)).unwrap();
    world.set_definition(Arc::new(edited)).unwrap();
    assert_eq!(world.geometry_epoch(), epoch + 1);
    let _ = world.field().unwrap();
    assert_eq!(world.counters().field_builds, builds + 1, "an item edit rebuilds the field once");
}

// spec: WDEF-022
#[test]
fn a_material_only_swap_refuses_a_definition_whose_hash_or_base_differs() {
    let world = WorldTerrain::open(definition_with_a_hill(), 16).unwrap();
    let epoch = world.geometry_epoch();
    let current = world.definition();

    let mut more_items = (*current).clone();
    more_items.put_item_spec(BodyId::PLANET, hill(43, 36.0, 13.0)).unwrap();
    assert_ne!(more_items.hash(), current.hash());
    assert!(world.set_surface_material_only(Arc::new(more_items)).is_err(), "an item edit is not a material-only swap");

    let other_base = WorldDefinition::single_planet(R, 8);
    assert_ne!(other_base.base_hash(), current.base_hash());
    assert!(world.set_surface_material_only(Arc::new(other_base)).is_err(), "another base is refused");

    assert!(Arc::ptr_eq(&current, &world.definition()), "a refused swap changes nothing");
    assert_eq!(world.geometry_epoch(), epoch);
}

fn region_item(id: u128, surface: usize, mode: f64, lon_shift: f64) -> ItemSpec {
    let dirs: Vec<Vec3> = [(19.98, 29.98), (19.98, 30.02 + lon_shift), (20.02, 30.02 + lon_shift), (20.02, 29.98)]
        .iter()
        .map(|(la, lo)| unit(*la, *lo))
        .collect();
    ItemSpec { id, layer: "stamps".into(), priority: 0, dir: dirs[0], content_hash: 0, reach_m: 10_000.0, max_delta_m: 0.0, stamp: None }
        .with_stamp(Stamp::new(StampKind::Region, [surface as f64, mode, 0.0]).with_points(&dirs))
}

// spec: WDEF-012, WDEF-022, WDEF-023, WDEF-024, CON-29
#[test]
fn a_material_only_swap_refuses_region_surface_type_mode0_points_relief_and_cover_changes() {
    use planet_world_def::cover::CoverKindTable;
    use planet_world_def::relief::{Method, ReliefTable};

    let mut base = definition_with_a_hill();
    base.put_item_spec(BodyId::PLANET, region_item(100, 1, 0.0, 0.0)).unwrap();
    base.put_item_spec(BodyId::PLANET, region_item(101, 1, 2.0, 0.0)).unwrap();
    base.set_relief(BodyId::PLANET, ReliefTable::earth());
    base.set_cover(BodyId::PLANET, CoverKindTable::earth()).unwrap();

    let world = WorldTerrain::open(base, 16).unwrap();
    let epoch = world.geometry_epoch();
    let current = world.definition();

    // 1. Mode-0 region surface type change (hashes stay equal, WDEF-012/WDEF-022).
    let mut mode0_surface = (*current).clone();
    mode0_surface.put_item_spec(BodyId::PLANET, region_item(100, 2, 0.0, 0.0)).unwrap();
    assert_eq!(mode0_surface.hash(), current.hash(), "mode-0 surface type is outside definition hash");
    assert_eq!(mode0_surface.base_hash(), current.base_hash());
    let err = world.set_surface_material_only(Arc::new(mode0_surface)).unwrap_err();
    assert!(err.contains("region"), "error should name region mismatch: {err}");

    // 2. Mode-0 region polygon points change (hashes stay equal, WDEF-012/WDEF-022).
    let mut mode0_points = (*current).clone();
    mode0_points.put_item_spec(BodyId::PLANET, region_item(100, 1, 0.0, 0.01)).unwrap();
    assert_eq!(mode0_points.hash(), current.hash(), "mode-0 polygon points are outside definition hash");
    assert_eq!(mode0_points.base_hash(), current.base_hash());
    let err = world.set_surface_material_only(Arc::new(mode0_points)).unwrap_err();
    assert!(err.contains("region"), "error should name region mismatch: {err}");

    // 3. Mode-2 region surface type change (hashes stay equal, WDEF-012/WDEF-022).
    let mut mode2_surface = (*current).clone();
    mode2_surface.put_item_spec(BodyId::PLANET, region_item(101, 3, 2.0, 0.0)).unwrap();
    assert_eq!(mode2_surface.hash(), current.hash(), "mode-2 surface type is outside definition hash");
    assert_eq!(mode2_surface.base_hash(), current.base_hash());
    let err = world.set_surface_material_only(Arc::new(mode2_surface)).unwrap_err();
    assert!(err.contains("region"), "error should name region mismatch: {err}");

    // 4. Relief table mutation (hashes stay equal, WDEF-023).
    let mut relief_edited = (*current).clone();
    let mut relief = ReliefTable::earth();
    relief.recipes[0].amplitude_m += 1.0;
    if let Method::Noise(ref mut n) = relief.recipes[0].method {
        n.wavelength_m += 5.0;
    }
    relief_edited.set_relief(BodyId::PLANET, relief);
    assert_eq!(relief_edited.hash(), current.hash(), "relief table is outside definition hash");
    assert_eq!(relief_edited.base_hash(), current.base_hash());
    let err = world.set_surface_material_only(Arc::new(relief_edited)).unwrap_err();
    assert!(err.contains("relief"), "error should name relief mismatch: {err}");

    // 5. Relief table added on a world that had none (hashes stay equal, WDEF-023).
    let no_relief_world = WorldTerrain::open(definition_with_a_hill(), 16).unwrap();
    let mut with_relief = (*no_relief_world.definition()).clone();
    with_relief.set_relief(BodyId::PLANET, ReliefTable::earth());
    assert_eq!(with_relief.hash(), no_relief_world.definition().hash());
    assert_eq!(with_relief.base_hash(), no_relief_world.definition().base_hash());
    let err = no_relief_world.set_surface_material_only(Arc::new(with_relief)).unwrap_err();
    assert!(err.contains("relief"), "error should name relief mismatch: {err}");

    // 6. Cover kind table mutation (hashes stay equal, WDEF-024).
    let mut cover_edited = (*current).clone();
    let mut cover = CoverKindTable::earth();
    cover.kinds[0].spacing_m += 0.5;
    cover_edited.set_cover(BodyId::PLANET, cover).unwrap();
    assert_eq!(cover_edited.hash(), current.hash(), "cover kind table is outside definition hash");
    assert_eq!(cover_edited.base_hash(), current.base_hash());
    let err = world.set_surface_material_only(Arc::new(cover_edited)).unwrap_err();
    assert!(err.contains("cover"), "error should name cover mismatch: {err}");

    // 7. Cover kind table added on a world that had none (hashes stay equal, WDEF-024).
    let mut with_cover = (*no_relief_world.definition()).clone();
    with_cover.set_cover(BodyId::PLANET, CoverKindTable::earth()).unwrap();
    assert_eq!(with_cover.hash(), no_relief_world.definition().hash());
    assert_eq!(with_cover.base_hash(), no_relief_world.definition().base_hash());
    let err = no_relief_world.set_surface_material_only(Arc::new(with_cover)).unwrap_err();
    assert!(err.contains("cover"), "error should name cover mismatch: {err}");

    // 8. Relief table removed from a world that holds one (hashes stay equal, WDEF-023).
    let mut relief_removed = definition_with_a_hill();
    relief_removed.put_item_spec(BodyId::PLANET, region_item(100, 1, 0.0, 0.0)).unwrap();
    relief_removed.put_item_spec(BodyId::PLANET, region_item(101, 1, 2.0, 0.0)).unwrap();
    relief_removed.set_cover(BodyId::PLANET, CoverKindTable::earth()).unwrap();
    assert_eq!(relief_removed.hash(), current.hash());
    assert_eq!(relief_removed.base_hash(), current.base_hash());
    let err = world.set_surface_material_only(Arc::new(relief_removed)).unwrap_err();
    assert!(err.contains("relief"), "error should name relief mismatch on removal: {err}");

    // 9. Cover kind table removed from a world that holds one (hashes stay equal, WDEF-024).
    let mut cover_removed = definition_with_a_hill();
    cover_removed.put_item_spec(BodyId::PLANET, region_item(100, 1, 0.0, 0.0)).unwrap();
    cover_removed.put_item_spec(BodyId::PLANET, region_item(101, 1, 2.0, 0.0)).unwrap();
    cover_removed.set_relief(BodyId::PLANET, ReliefTable::earth());
    assert_eq!(cover_removed.hash(), current.hash());
    assert_eq!(cover_removed.base_hash(), current.base_hash());
    let err = world.set_surface_material_only(Arc::new(cover_removed)).unwrap_err();
    assert!(err.contains("cover"), "error should name cover mismatch on removal: {err}");

    // Nothing mutated on any refusal.
    assert!(Arc::ptr_eq(&current, &world.definition()), "refused swaps leave live definition unchanged");
    assert_eq!(world.geometry_epoch(), epoch, "refused swaps leave geometry_epoch unchanged");

    // 10. A pure surface-material swap on the same world (with regions, relief, and cover present) still succeeds without rebuild.
    let first_field = world.field().unwrap();
    let builds = world.counters().field_builds;
    let next = with_table(&world.definition(), dragged(0.25));
    world.set_surface_material_only(next).unwrap();
    assert_eq!(world.geometry_epoch(), epoch, "pure surface-material swap keeps geometry_epoch");
    assert!(Arc::ptr_eq(&first_field, &world.field().unwrap()), "pure surface-material swap keeps cached field");
    assert_eq!(world.counters().field_builds, builds, "pure surface-material swap triggers zero field rebuilds");
}

// spec: WDEF-024, WDEF-022, WDEF-023, CON-29
#[test]
fn a_cover_and_material_swap_keeps_field_and_epoch_while_refusing_region_and_relief_changes() {
    use planet_world_def::cover::CoverKindTable;
    use planet_world_def::relief::ReliefTable;

    let mut base = definition_with_a_hill();
    base.put_item_spec(BodyId::PLANET, region_item(100, 1, 0.0, 0.0)).unwrap();
    base.set_relief(BodyId::PLANET, ReliefTable::earth());
    base.set_cover(BodyId::PLANET, CoverKindTable::earth()).unwrap();

    let world = WorldTerrain::open(base, 16).unwrap();
    let first_field = world.field().unwrap();
    let epoch = world.geometry_epoch();
    let builds = world.counters().field_builds;

    // Cover-only hot-swap succeeds with zero field rebuilds and unchanged epoch.
    let mut edited_cover = CoverKindTable::earth();
    edited_cover.kinds[0].spacing_m += 1.0;
    let updated = planet::worldload::apply_cover_preserving_items(&world.definition(), edited_cover.clone(), BodyId::PLANET).unwrap();
    world.set_cover_and_surface_material_only(Arc::new(updated)).unwrap();
    assert_eq!(world.geometry_epoch(), epoch);
    assert!(Arc::ptr_eq(&first_field, &world.field().unwrap()));
    assert_eq!(world.counters().field_builds, builds);
    assert_eq!(world.definition().cover(BodyId::PLANET).as_ref(), &edited_cover);

    // Still refuses mode-0 region surface type change.
    let current = world.definition();
    let mut region_edited = (*current).clone();
    region_edited.put_item_spec(BodyId::PLANET, region_item(100, 2, 0.0, 0.0)).unwrap();
    let err = world.set_cover_and_surface_material_only(Arc::new(region_edited)).unwrap_err();
    assert!(err.contains("region"), "expected region refusal, got: {err}");

    // Still refuses relief table change.
    let mut relief_edited = (*current).clone();
    let mut relief = ReliefTable::earth();
    relief.recipes[0].amplitude_m += 2.0;
    relief_edited.set_relief(BodyId::PLANET, relief);
    let err = world.set_cover_and_surface_material_only(Arc::new(relief_edited)).unwrap_err();
    assert!(err.contains("relief"), "expected relief refusal, got: {err}");

    assert!(Arc::ptr_eq(&current, &world.definition()));
    assert_eq!(world.geometry_epoch(), epoch);
}

fn node(tile: TileId, d: Vec3) -> TerrainDraw {
    TerrainDraw {
        tile,
        level: tile.level(),
        origin: PlanetFixed(d * (R + 120.0)),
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

fn plan() -> TerrainPlan {
    let camera = Camera::looking_at_centre(PlanetFixed(unit(35.0, 12.0) * (R + 5_000.0)), Vec3::new(0.0, 0.0, 1.0), 1.0, 1.0, 1.0);
    let mut lit = planet_frame::viewer::viewer_lit_plan(&LookParams::default(), R, 0.0, true, false).unwrap();
    lit.view = ShadeView::Lit;
    let mut p = planet_frame::viewer::lit_warm_plan(camera, (64, 64), 16, lit);
    let t = |x| TileId::new(planet_core::Face(0), 12, x, 0).unwrap();
    p.nodes = vec![node(t(0), unit(35.0, 12.0)), node(t(1), unit(35.1, 12.0)), node(t(2), unit(10.0, 80.0))];
    p
}

// spec: REND-080, REND-094, WDEF-022
#[test]
fn the_material_rules_keep_their_tile_caches_across_a_drag_and_clear_them_when_the_geometry_changes() {
    let look = SurfaceMaterialLook::default();
    let mut rules = MaterialRules::default();
    let mut def = Arc::new(definition_with_a_hill());
    let mut p = plan();
    for tick in 0..50 {
        def = with_table(&def, dragged(f64::from(tick) * 0.01));
        rules.bind_geometry(1);
        rules.attach(&def, BodyId::PLANET, &look, &mut p).unwrap();
    }
    assert_eq!(rules.cache_clears, 1, "the first fill only: 50 ticks of one geometry clear nothing");

    // The geometry moves on (an item edit): the caches start over.
    let mut edited = (*def).clone();
    edited.put_item_spec(BodyId::PLANET, hill(43, 36.0, 13.0)).unwrap();
    def = Arc::new(edited);
    rules.bind_geometry(2);
    rules.attach(&def, BodyId::PLANET, &look, &mut p).unwrap();
    assert_eq!(rules.cache_clears, 2);

    // A caller that binds nothing keeps the old rule: another definition, another cache.
    let mut unbound = MaterialRules::default();
    for tick in 0..5 {
        def = with_table(&def, dragged(f64::from(tick) * 0.01));
        unbound.attach(&def, BodyId::PLANET, &look, &mut p).unwrap();
    }
    assert_eq!(unbound.cache_clears, 5, "attach without an epoch clears on every new definition (REND-094 callers unchanged)");
}

// spec: CON-29, REND-080, GEN-221
#[test]
fn a_material_only_swap_gives_the_plan_and_the_probe_a_full_swap_gives() {
    let look = SurfaceMaterialLook::default();
    let swapped = WorldTerrain::open(definition_with_a_hill(), 16).unwrap();
    let full = WorldTerrain::open(definition_with_a_hill(), 16).unwrap();
    let (mut rules_a, mut rules_b) = (MaterialRules::default(), MaterialRules::default());
    let (mut plan_a, mut plan_b) = (plan(), plan());
    for tick in 0..5 {
        let table = dragged(f64::from(tick) * 0.3);
        swapped.set_surface_material_only(with_table(&swapped.definition(), table.clone())).unwrap();
        full.set_definition(with_table(&full.definition(), table)).unwrap();
        rules_a.bind_geometry(swapped.geometry_epoch());
        rules_a.attach(&swapped.definition(), BodyId::PLANET, &look, &mut plan_a).unwrap();
        rules_b.attach(&full.definition(), BodyId::PLANET, &look, &mut plan_b).unwrap();
        assert_eq!(plan_a.surface_material, plan_b.surface_material, "tick {tick}: the plan's part");
        for (lat, lon) in [(35.0, 12.0), (-20.0, 100.0), (60.0, -40.0)] {
            let d = unit(lat, lon);
            assert_eq!(swapped.surface_material_probe(d), full.surface_material_probe(d), "tick {tick}: the probe at {lat}, {lon}");
        }
    }
}
