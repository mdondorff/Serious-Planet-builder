use std::path::Path;

use planet_core::Vec3;
use planet_editor::curve_studio::sample_relief_table;
use planet_editor::world_inspector::{
    build_bake_region_command, build_open_regions_command, HealthSeverity, RegionBakeState, RegionBoxInput, RegionCommandContext,
    RegionStatusSummary, WorldDefSummary,
};
use planet_world_def::stamp::{Stamp, StampKind};
use planet_world_def::surface_material::SurfaceMaterialTable;
use planet_world_def::toml_io::SCHEMA_VERSION;
use planet_world_def::{body_relief_scale_path, BodyId, ItemSpec, NodeValue, WorldDefinition};

#[test]
fn world_summary_reports_hashes_tables_layers_and_health_notes() {
    let mut def = WorldDefinition::single_planet(6_371_000.0, 42);
    def.set_height_field("earth_v2");
    def.set_site(46.5, 7.9);
    def.set(&body_relief_scale_path(BodyId::PLANET), NodeValue::F64(1.25));
    def.set("custom.tectonic_bias", NodeValue::F64(0.3));
    def.set_surface_material(BodyId::PLANET, SurfaceMaterialTable::earth()).unwrap();
    def.set_relief(BodyId::PLANET, sample_relief_table());

    // Add one hill stamp and one region stamp on two different layers.
    let anchor = Vec3::new(1.0, 0.0, 0.0);
    let hill = Stamp::new(StampKind::Hill, [300.0, 0.0, 0.0]);
    def.put_item_spec(
        BodyId::PLANET,
        ItemSpec {
            id: 1,
            layer: "stamps".to_string(),
            priority: 0,
            dir: anchor,
            content_hash: 0,
            reach_m: 1_500.0,
            max_delta_m: 300.0,
            stamp: None,
        }
        .with_stamp(hill),
    )
    .unwrap();

    let p0 = Vec3::new(0.0, 1.0, 0.0);
    let p1 = Vec3::new(0.002, 1.0, 0.0).normalized();
    let p2 = Vec3::new(0.0, 1.0, 0.002).normalized();
    let region = Stamp::new(StampKind::Region, [0.0, 0.0, 0.0]).with_points(&[p0, p1, p2]);
    def.put_item_spec(
        BodyId::PLANET,
        ItemSpec {
            id: 2,
            layer: "intent".to_string(),
            priority: 0,
            dir: p0,
            content_hash: 0,
            reach_m: 20_000.0,
            max_delta_m: 0.0,
            stamp: None,
        }
        .with_stamp(region),
    )
    .unwrap();

    let base_before = def.base_hash();
    let hash_before = def.hash();
    let summary = WorldDefSummary::from_definition(&def, BodyId::PLANET);

    assert_eq!(summary.schema_version, SCHEMA_VERSION);
    assert_eq!(summary.seed, Some(42));
    assert_eq!(summary.radius_m, Some(6_371_000.0));
    assert_eq!(summary.base_hash, base_before);
    assert_eq!(summary.definition_hash, hash_before);
    assert_ne!(summary.base_hash, summary.definition_hash, "authored items change definition hash");
    assert_eq!(summary.height_field.as_deref(), Some("earth_v2"));
    assert_eq!(summary.site, Some((46.5, 7.9)));
    assert_eq!(summary.relief_scale, 1.25);
    assert!(summary.surface_material_explicit);
    assert!(summary.surface_material_count > 0);
    assert!(summary.relief_table_present);
    assert!(summary.relief_blend_power.is_some());
    assert!(!summary.relief_recipes.is_empty());
    assert!(summary.relief_recipes.iter().any(|r| r.contains("fallback")));
    assert_eq!(summary.authored_item_count, 2);
    assert_eq!(summary.authored_region_count, 1);
    assert_eq!(summary.authored_layers, vec![("intent".to_string(), 1), ("stamps".to_string(), 1)]);
    assert_eq!(summary.custom_node_count, 1);
    assert_eq!(summary.warning_count(), 0);
    assert!(summary.health_notes.iter().any(|n| n.code == "non_default_relief_scale"));
    assert!(summary.health_notes.iter().any(|n| n.code == "external_items"));
    assert!(!summary.health_notes.iter().any(|n| n.code == "no_site"));
    assert!(!summary.health_notes.iter().any(|n| n.code == "no_relief_table"));
    assert_eq!(WorldDefSummary::format_hash(0x00ab_cdef), "0000000000abcdef");
}

#[test]
fn world_summary_warns_on_missing_seed_and_radius() {
    let def = WorldDefinition::empty();
    let summary = WorldDefSummary::from_definition(&def, BodyId::PLANET);
    assert_eq!(summary.seed, None);
    assert_eq!(summary.radius_m, None);
    assert_eq!(summary.warning_count(), 2);
    assert!(summary.health_notes.iter().any(|n| n.severity == HealthSeverity::Warning && n.code == "missing_seed"));
    assert!(summary.health_notes.iter().any(|n| n.severity == HealthSeverity::Warning && n.code == "missing_radius"));
    assert!(summary.health_notes.iter().any(|n| n.code == "no_site"));
    assert!(summary.health_notes.iter().any(|n| n.code == "no_relief_table"));
}

#[test]
fn region_status_computes_counts_spherical_area_and_cli_commands() {
    let boxes = vec![
        RegionBoxInput {
            name: "alps".to_string(),
            face: 0,
            tiles_per_edge: 128,
            i0: 60,
            j0: 60,
            i1: 61,
            j1: 61,
            state: RegionBakeState::Ready,
            selected: true,
        },
        RegionBoxInput {
            name: "fjord".to_string(),
            face: 1,
            tiles_per_edge: 128,
            i0: 60,
            j0: 60,
            i1: 63,
            j1: 61,
            state: RegionBakeState::Stale,
            selected: false,
        },
        RegionBoxInput {
            name: "coast".to_string(),
            face: 2,
            tiles_per_edge: 128,
            i0: 50,
            j0: 50,
            i1: 51,
            j1: 51,
            state: RegionBakeState::Unbaked,
            selected: false,
        },
    ];
    let world_path = Path::new("worlds/demo/world.toml");
    let regions_path = Path::new("worlds/demo/regions.toml");
    let items_path = Path::new("worlds/my items");
    let ctx = RegionCommandContext {
        world: Some(world_path),
        seed: 14,
        regions_path: Some(regions_path),
        items: Some(items_path),
        rivers_override: Some(false),
    };

    let earth = RegionStatusSummary::from_boxes(&boxes, 6_371_000.0, &ctx);
    assert!(earth.has_file);
    assert_eq!(earth.ready_count, 1);
    assert_eq!(earth.stale_count, 1);
    assert_eq!(earth.unbaked_count, 1);
    assert_eq!(earth.pending_count(), 2);
    assert_eq!(earth.total_tiles, 4 + 8 + 4);
    assert_eq!(earth.footprints.len(), 3);

    // On Earth (4*pi*R^2 ≈ 5.10e8 km^2), 6 faces * 128^2 = 98,304 tiles -> ~5,189 km^2/tile avg,
    // so a 2x2 face-centre box is roughly 20,000..30,000 km^2.
    let alps = &earth.footprints[0];
    assert!(alps.approx_area_km2 > 15_000.0 && alps.approx_area_km2 < 35_000.0, "unexpected area: {}", alps.approx_area_km2);
    assert_eq!(alps.tiles_label, "60..=61 × 60..=61");
    assert_eq!(alps.tile_count, 4);

    // Area scales quadratically with body radius.
    let half = RegionStatusSummary::from_boxes(&boxes, 3_185_500.0, &ctx);
    let ratio = earth.footprints[0].approx_area_km2 / half.footprints[0].approx_area_km2;
    assert!((ratio - 4.0).abs() < 1e-9, "expected quadratic scaling, got {ratio}");

    // Batch command omits --regions when it matches default beside --world, and quotes --items with space.
    let batch = earth.batch_bake_command.as_deref().expect("batch command");
    assert!(batch.starts_with("cargo xtask bake-region --world worlds/demo/world.toml"));
    assert!(!batch.contains("--regions"), "default regions path omitted with --world: {batch}");
    assert!(batch.contains("--items \"worlds/my items\""), "quoted items path: {batch}");
    assert!(batch.contains("--rivers off"), "rivers override preserved: {batch}");
    assert!(!batch.contains("--name"), "batch command bakes all pending: {batch}");

    // Per-region bake command includes --name.
    let fjord_cmd = earth.footprints[1].bake_command.as_deref().expect("fjord bake command");
    assert!(fjord_cmd.contains("--name fjord"), "{fjord_cmd}");

    // Open command appears because ready_count > 0.
    let open = earth.open_ready_command.as_deref().expect("open command");
    assert!(open.starts_with("cargo run --release -p planet -- editor --world worlds/demo/world.toml"));
    assert!(open.contains("--regions worlds/demo/regions.toml"));

    // Hover lookup finds the centre of `alps`.
    let hit = earth.footprint_near_uv(alps.centre_uv[0], alps.centre_uv[1], 0.02);
    assert_eq!(hit.map(|f| f.name.as_str()), Some("alps"));
}

// spec: VIEW-069, VIEW-077, CON-14
#[test]
fn antimeridian_crossing_box_splits_outline_without_cross_map_streak() {
    // Face 1 (-X) centre straddles ±180° longitude on the equirectangular projection.
    let boxes = vec![RegionBoxInput {
        name: "dateline".to_string(),
        face: 1,
        tiles_per_edge: 128,
        i0: 62,
        j0: 62,
        i1: 65,
        j1: 65,
        state: RegionBakeState::Unbaked,
        selected: false,
    }];
    let ctx =
        RegionCommandContext { world: None, seed: 7, regions_path: Some(Path::new("tmp/r.toml")), items: None, rivers_override: None };
    let summary = RegionStatusSummary::from_boxes(&boxes, 6_371_000.0, &ctx);
    assert_eq!(summary.open_ready_command, None, "no ready boxes -> no open command");
    let seed_cmd = build_bake_region_command(&ctx, Path::new("tmp/r.toml"), Some("dateline"));
    assert_eq!(seed_cmd, "cargo xtask bake-region --seed 7 --regions tmp/r.toml --name dateline");
    let open_cmd = build_open_regions_command(&ctx, Path::new("tmp/r.toml"));
    assert_eq!(open_cmd, "cargo run --release -p planet -- editor --seed 7 --regions tmp/r.toml");

    let segments = summary.footprints[0].outline_segments_uv();
    assert!(!segments.is_empty());
    for seg in &segments {
        for pair in seg.windows(2) {
            let du = (pair[1][0] - pair[0][0]).abs();
            assert!(du <= 0.5, "antimeridian jump not split: {:?} -> {:?}", pair[0], pair[1]);
        }
    }

    // Zoomed viewport framing an antimeridian box keeps it contiguous in one segment with zero wrap jump!
    let vp = summary.footprints[0].viewport;
    assert!(!vp.is_global() && vp.lon_span_deg < 20.0);
    let zoomed_segs = summary.footprints[0].outline_segments_in_viewport(vp);
    assert_eq!(zoomed_segs.len(), 1, "antimeridian box stays contiguous inside its own zoomed viewport");
    for pair in zoomed_segs[0].windows(2) {
        assert!((pair[1][0] - pair[0][0]).abs() <= 0.5);
    }
}
