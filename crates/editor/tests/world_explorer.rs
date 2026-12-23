//! Tier-A tests for `planet_editor::world_explorer` (`1O-1`).

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use planet_core::Vec3;
use planet_editor::polyline::GeoPoint;
use planet_editor::world_explorer::{
    equirect_direction, equirect_lat_lon, equirect_uv_to_geo, geo_to_equirect_uv, preview_cli_command, MapViewport, WorldDraft,
    WorldExplorer, WorldMapLayer, WorldMapPreview, WorldSampleCell, MAX_PREVIEW_DIM, MAX_RADIUS_M, MAX_RELIEF_SCALE, MAX_SEA_LEVEL_M,
    MIN_RADIUS_M, MIN_RELIEF_SCALE, MIN_SEA_LEVEL_M, RELIEF_CLASS_COLORS, RELIEF_CLASS_NAMES,
};
use planet_world_def::relief::{Basis, Method, NoiseTerms, Recipe, ReliefTable};
use planet_world_def::surface_material::SurfaceMaterialTable;
use planet_world_def::toml_io::{parse_definition, to_toml};
use planet_world_def::{BodyId, LiquidKind, LiquidKindId, NodeValue, WorldDefinition, EARTH_OCEAN_MIN_AREA_FRACTION};

fn temp_dir(tag: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("planet-editor-world-explorer-{tag}-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn sample_relief_table() -> ReliefTable {
    ReliefTable {
        blend_power: 2,
        recipes: vec![Recipe {
            name: "base_hills".to_string(),
            fallback: true,
            when: Vec::new(),
            when_breakup: Vec::new(),
            response_slope_deg: None,
            response_height_over_sea_m: None,
            response_slope_breakup: 0.0,
            response_height_breakup: 0.0,
            slope_floor: 0.2,
            amplitude_m: 120.0,
            slope_max_deg: 65.0,
            method: Method::Noise(NoiseTerms {
                basis: Basis::Perlin,
                wavelength_m: 800.0,
                min_wavelength_m: 100.0,
                lacunarity: 2.0,
                gain: 0.5,
                damping: 0.1,
                warp_m: 0.0,
                warp_wavelength_m: 400.0,
                gully_m: 0.0,
                gully_wavelength_m: 200.0,
                gully_octaves: 1,
                gully_slope_deg: [10.0, 35.0],
            }),
        }],
    }
}

fn rich_world_definition() -> WorldDefinition {
    let mut def = WorldDefinition::single_planet(6_371_000.0, 42);
    // Second body, custom node, liquid table, explicit surface material, relief table, height_field, site.
    def.set_body_radius(BodyId(1), 1_737_400.0);
    def.set("custom.note_num", NodeValue::U64(99));
    def.set_liquid(LiquidKindId::WATER, &LiquidKind::WATER).expect("liquid");
    def.set_height_field("earth-v1");
    def.set_site(46.5, 7.9);
    def.set_surface_material(BodyId::PLANET, SurfaceMaterialTable::earth()).expect("surface material");
    def.set_relief(BodyId::PLANET, sample_relief_table());
    def
}

fn sample_cell(elev: f32, is_land: bool, relief_class: u8, mat_id: u16, rgb: [u8; 3]) -> WorldSampleCell {
    WorldSampleCell {
        continent: if is_land { 0.45 } else { -0.45 },
        elevation_m: elev,
        is_land,
        temperature_c: 14.0,
        precipitation_mm: 900.0,
        relief_class,
        hardness: 0.6,
        uplift: 28.0,
        dominant_material_id: mat_id,
        dominant_material_rgb: rgb,
    }
}

#[test]
fn round_trip_preserves_base_hash_other_tables_and_strips_authored_items() {
    let mut def = rich_world_definition();
    let expected_base_hash = def.base_hash();
    // Attach an authored item; `toml_io::to_toml(&def)` itself would fail with ItemsNotSupported.
    def.put_item(BodyId::PLANET, 1, Vec3::new(1.0, 0.0, 0.0), 0xdead_beef).expect("put_item");
    assert!(def.has_items());
    assert!(to_toml(&def).is_err());

    let explorer = WorldExplorer::from_definition(&def, BodyId::PLANET, None).expect("from_definition");
    assert!(!explorer.is_dirty());
    assert_eq!(explorer.draft().seed, 42);
    assert_eq!(explorer.draft().radius_m, 6_371_000.0);
    assert_eq!(explorer.draft().sea_level_m, 0.0);
    assert_eq!(explorer.draft().sea_min_area_fraction, EARTH_OCEAN_MIN_AREA_FRACTION);
    assert_eq!(explorer.draft().relief_scale, 1.0);
    assert_eq!(explorer.draft().height_field.as_deref(), Some("earth-v1"));
    assert_eq!(explorer.draft().site, Some((46.5, 7.9)));

    let materialized = explorer.to_definition().expect("to_definition");
    assert!(!materialized.has_items());
    assert_eq!(materialized.base_hash(), expected_base_hash, "unchanged draft must preserve base_hash");
    assert_eq!(materialized.body_radius(BodyId(1)), Ok(1_737_400.0));
    assert_eq!(materialized.get("custom.note_num"), Some(NodeValue::U64(99)));
    assert!(materialized.explicit_surface_material(BodyId::PLANET).is_some());
    assert_eq!(materialized.relief(BodyId::PLANET), Some(&sample_relief_table()));

    let toml_text = explorer.to_toml().expect("to_toml");
    let reparsed = parse_definition(&toml_text).expect("parse_definition");
    assert_eq!(reparsed, materialized);
    assert_eq!(reparsed.base_hash(), expected_base_hash);
    assert!(toml_text.contains("[surface_material.0]"));
    assert!(toml_text.contains("[relief.0]"));
}

#[test]
fn validation_rejects_invalid_values_with_rollback_and_deterministic_seed_stepping() {
    let def = WorldDefinition::single_planet(6_371_000.0, 100);
    let mut explorer = WorldExplorer::from_definition(&def, BodyId::PLANET, None).expect("from_definition");

    // Invalid radius values leave state untouched.
    for bad in [0.0, -1.0, MIN_RADIUS_M - 1.0, MAX_RADIUS_M + 1.0, f64::NAN, f64::INFINITY] {
        let err = explorer.set_radius_m(bad).expect_err("bad radius");
        assert!(err.contains("radius_m"), "{err}");
    }
    assert_eq!(explorer.draft().radius_m, 6_371_000.0);
    assert!(!explorer.is_dirty());

    // Invalid sea_level_m.
    for bad in [MIN_SEA_LEVEL_M - 1.0, MAX_SEA_LEVEL_M + 1.0, f64::NAN, f64::NEG_INFINITY] {
        let err = explorer.set_sea_level_m(bad).expect_err("bad sea_level_m");
        assert!(err.contains("sea_level_m"), "{err}");
    }
    // Invalid sea_min_area_fraction.
    for bad in [-0.01, 1.01, f64::NAN] {
        let err = explorer.set_sea_min_area_fraction(bad).expect_err("bad frac");
        assert!(err.contains("sea_min_area_fraction"), "{err}");
    }
    // Invalid relief_scale (below WDEF-017 floor 1.0 or above 4.0).
    for bad in [0.0, 0.5, MIN_RELIEF_SCALE - 0.01, MAX_RELIEF_SCALE + 0.01, f64::NAN] {
        let err = explorer.set_relief_scale(bad).expect_err("bad relief_scale");
        assert!(err.contains("relief_scale"), "{err}");
    }
    // Invalid site.
    for bad in [(91.0, 0.0), (-90.1, 0.0), (0.0, 180.5), (0.0, -181.0), (f64::NAN, 0.0), (0.0, f64::INFINITY)] {
        let err = explorer.set_site(Some(bad)).expect_err("bad site");
        assert!(err.contains("site"), "{err}");
    }
    // Invalid height_field.
    for bad in ["", "bad space", "bad.dot", "bad/slash"] {
        let err = explorer.set_height_field(Some(bad.to_string())).expect_err("bad height_field");
        assert!(err.contains("height_field"), "{err}");
    }
    assert!(!explorer.is_dirty());

    // Valid edits mark dirty, clearing back restores clean state.
    explorer.set_radius_m(3_389_500.0).expect("mars radius");
    explorer.set_sea_level_m(-250.0).expect("sea level");
    explorer.set_sea_min_area_fraction(0.05).expect("min area");
    explorer.set_relief_scale(2.25).expect("relief scale");
    explorer.set_site(Some((-12.5, 134.25))).expect("site");
    explorer.set_height_field(Some("mars_v2".to_string())).expect("height_field");
    assert!(explorer.is_dirty());

    // Clearing optional site and height_field works and round-trips through TOML.
    explorer.set_site(None).expect("clear site");
    explorer.set_height_field(None).expect("clear height_field");
    let def_cleared = explorer.to_definition().expect("to_definition");
    assert_eq!(def_cleared.site(), None);
    assert_eq!(def_cleared.height_field(), None);

    // Reset restores baseline and clears dirty.
    explorer.reset();
    assert!(!explorer.is_dirty());
    assert_eq!(explorer.draft(), explorer.baseline());
    assert_eq!(explorer.to_definition().expect("def").base_hash(), def.base_hash());

    // Deterministic next_seed (including wrap at u64::MAX) and reroll_seed.
    explorer.set_seed(u64::MAX);
    assert_eq!(explorer.next_seed(), 0);
    assert_eq!(explorer.next_seed(), 1);

    let mut a = WorldExplorer::from_definition(&def, BodyId::PLANET, None).expect("a");
    let mut b = WorldExplorer::from_definition(&def, BodyId::PLANET, None).expect("b");
    let seq_a: Vec<u64> = (0..8).map(|_| a.reroll_seed()).collect();
    let seq_b: Vec<u64> = (0..8).map(|_| b.reroll_seed()).collect();
    assert_eq!(seq_a, seq_b, "reroll_seed must be deterministic");
    for w in seq_a.windows(2) {
        assert_ne!(w[0], w[1], "consecutive rerolls must produce fresh seeds");
    }

    // sync_external updates baseline & current and clears dirty; invalid sync leaves state untouched.
    let mut external = WorldDefinition::single_planet(5_000_000.0, 777);
    external.set_relief_scale(BodyId::PLANET, 1.5);
    a.sync_external(&external).expect("sync_external");
    assert!(!a.is_dirty());
    assert_eq!(a.draft().seed, 777);
    assert_eq!(a.draft().radius_m, 5_000_000.0);
    assert_eq!(a.draft().relief_scale, 1.5);

    let broken = WorldDefinition::empty();
    assert!(a.sync_external(&broken).is_err());
    assert_eq!(a.draft().seed, 777, "failed sync_external must not clobber state");
}

#[test]
fn atomic_save_to_preserves_external_disk_tables_and_leaves_no_tmp_files() {
    let dir = temp_dir("save");
    let path = dir.join("world.toml");

    // Explorer starts from a minimal definition without explicit [surface_material.0].
    let initial = WorldDefinition::single_planet(6_371_000.0, 11);
    let mut explorer = WorldExplorer::from_definition(&initial, BodyId::PLANET, Some(path.clone())).expect("explorer");

    // Simulate an external tool (e.g. 1L-2) writing [surface_material.0] and [relief.0] to disk.
    let mut on_disk = WorldDefinition::single_planet(6_371_000.0, 11);
    let mut custom_mat = SurfaceMaterialTable::earth();
    custom_mat.materials[0].1 = "custom_basalt".to_string();
    on_disk.set_surface_material(BodyId::PLANET, custom_mat.clone()).expect("set surface material");
    on_disk.set_relief(BodyId::PLANET, sample_relief_table());
    std::fs::write(&path, to_toml(&on_disk).expect("disk toml")).expect("write disk");

    // User tweaks seed and sea_level_m in WorldExplorer and saves.
    explorer.set_seed(2026);
    explorer.set_sea_level_m(125.0).expect("sea level");
    explorer.set_site(Some((35.0, 139.0))).expect("site");
    assert!(explorer.is_dirty());

    let saved_path = explorer.save().expect("save");
    assert_eq!(saved_path, path);
    assert!(!explorer.is_dirty());
    assert_eq!(explorer.save_path(), Some(path.as_path()));

    // Verify saved file round-trips cleanly and preserved external [surface_material.0] and [relief.0].
    let text = std::fs::read_to_string(&path).expect("read saved");
    let reparsed = parse_definition(&text).expect("parse saved");
    let reparsed_draft = WorldDraft::from_definition(&reparsed, BodyId::PLANET).expect("draft");
    assert_eq!(reparsed_draft.seed, 2026);
    assert_eq!(reparsed_draft.sea_level_m, 125.0);
    assert_eq!(reparsed_draft.site, Some((35.0, 139.0)));
    assert_eq!(reparsed.explicit_surface_material(BodyId::PLANET), Some(&custom_mat));
    assert_eq!(reparsed.relief(BodyId::PLANET), Some(&sample_relief_table()));

    // Verify zero leftover `.tmp` files in the directory.
    let leftovers: Vec<String> = std::fs::read_dir(&dir)
        .expect("read_dir")
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "leftover tmp files: {leftovers:?}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn equirectangular_projection_round_trips_and_directions_are_unit_accurate() {
    // UV <-> Geo round-trip on interior samples.
    for &(u, v) in &[(0.5, 0.5), (0.25, 0.25), (0.75, 0.75), (0.1, 0.9), (0.99, 0.01)] {
        let geo = equirect_uv_to_geo(u, v);
        let back = geo_to_equirect_uv(geo);
        assert!((back[0] - u).abs() < 1e-12 && (back[1] - v).abs() < 1e-12, "({u},{v}) -> {geo:?} -> {back:?}");
    }

    // Poles and prime meridian / antimeridian canonical handling.
    let north = equirect_uv_to_geo(0.3, 0.0);
    assert_eq!(north, GeoPoint::new(90.0, 0.0));
    let south = equirect_uv_to_geo(0.7, 1.0);
    assert_eq!(south, GeoPoint::new(-90.0, 0.0));
    let center = equirect_uv_to_geo(0.5, 0.5);
    assert_eq!(center, GeoPoint::new(0.0, 0.0));
    assert_eq!(equirect_uv_to_geo(0.0, 0.5), GeoPoint::new(0.0, 180.0));

    // Grid centers & directions: unit length, north pole near +z, south pole near -z, prime meridian near +x.
    let (w, h) = (360, 180);
    for &(col, row) in &[(0, 0), (180, 90), (359, 179), (90, 45), (270, 135)] {
        let (lat, lon) = equirect_lat_lon(col, row, w, h);
        let dir = equirect_direction(col, row, w, h);
        assert!((dir.length() - 1.0).abs() < 1e-12, "unit length: {:?}", dir);
        let expected = Vec3::from_lat_lon(lat * std::f64::consts::PI / 180.0, lon * std::f64::consts::PI / 180.0);
        assert!(dir.distance(expected) < 1e-12, "matches Vec3::from_lat_lon");
    }
    // Top row is near north pole (+z), bottom row is near south pole (-z).
    assert!(equirect_direction(0, 0, w, h).z > 0.999);
    assert!(equirect_direction(0, h - 1, w, h).z < -0.999);
    // Odd grid center cell hits exact (0 deg, 0 deg) -> +x.
    let prime = equirect_direction(1, 1, 3, 3);
    assert!((prime.x - 1.0).abs() < 1e-12 && prime.y.abs() < 1e-12 && prime.z.abs() < 1e-12, "{prime:?}");
}

#[test]
fn preview_stats_are_cosine_latitude_weighted_and_render_layer_is_deterministic() {
    let def = WorldDefinition::single_planet(6_371_000.0, 7);
    let draft = WorldDraft::from_definition(&def, BodyId::PLANET).expect("draft");

    // Reject invalid dimensions or cell count mismatches.
    assert!(WorldMapPreview::from_cells(draft.clone(), 0, 4, vec![]).is_err());
    assert!(WorldMapPreview::from_cells(draft.clone(), MAX_PREVIEW_DIM + 1, 1, vec![]).is_err());
    assert!(WorldMapPreview::from_cells(draft.clone(), 2, 2, vec![sample_cell(0.0, false, 0, 1, [1, 2, 3])]).is_err());

    // Build a 4x4 grid where ONLY row 0 (polar band, lat = +67.5 deg) and row 1 (equatorial-ish band, lat = +22.5 deg)
    // differ: put land exclusively in row 0 (near north pole) so uniform fraction = 0.25, while cos(lat) weighted fraction is much smaller!
    let (w, h) = (4, 4);
    let mut cells = Vec::with_capacity(w * h);
    for row in 0..h {
        for col in 0..w {
            if row == 0 {
                // Polar land with varying classes and materials.
                let cls = (col % 4) as u8;
                let mat = if col < 3 { 10 } else { 20 };
                cells.push(sample_cell(1200.0 + col as f32 * 500.0, true, cls, mat, [120, 150, 90]));
            } else {
                // Ocean in rows 1, 2, 3.
                cells.push(sample_cell(-3000.0, false, 0, 1, [20, 40, 80]));
            }
        }
    }

    let preview = WorldMapPreview::from_cells(draft.clone(), w, h, cells).expect("preview");

    // Exact expected cosine-latitude land fraction:
    // Row 0 lat = +67.5 deg, Row 1 = +22.5 deg, Row 2 = -22.5 deg, Row 3 = -67.5 deg.
    let w_pole = libm::cos(67.5 * std::f64::consts::PI / 180.0);
    let w_eq = libm::cos(22.5 * std::f64::consts::PI / 180.0);
    let expected_land_frac = w_pole / (2.0 * w_pole + 2.0 * w_eq);
    assert!(
        (preview.stats.land_fraction - expected_land_frac).abs() < 1e-12,
        "expected cos-weighted land_fraction {expected_land_frac}, got {}",
        preview.stats.land_fraction
    );
    assert!(preview.stats.land_fraction < 0.20, "polar cells must carry less area weight than 0.25 uniform");
    assert_eq!(preview.stats.min_elevation_m, -3000.0);
    assert_eq!(preview.stats.max_elevation_m, 2700.0);
    assert_eq!(preview.stats.mean_land_elevation_m, Some(1950.0));
    assert_eq!(preview.stats.top_classes.len(), 3, "top_classes capped at 3");
    assert!(preview.stats.top_materials.len() <= 4);
    assert_eq!(preview.stats.top_materials[0].0, 1, "ocean material 1 dominates global area");

    // Hover lookup `cell_at_uv`.
    let (geo, cell) = preview.cell_at_uv(0.125, 0.125).expect("in bounds");
    assert!(cell.is_land && cell.elevation_m == 1200.0);
    assert!((geo.lat_deg - 67.5).abs() < 1e-12 && (geo.lon_deg - (-135.0)).abs() < 1e-12);
    assert!(preview.cell_at_uv(-0.1, 0.5).is_none());
    assert!(preview.cell_at_uv(0.5, 1.1).is_none());
    assert!(preview.cell_at_uv(f64::NAN, 0.5).is_none());
    assert!(preview.cell_at_uv(1.0, 1.0).is_some(), "bottom-right boundary clamps to last cell");

    // All 8 layers render deterministically with matching length and expected palette properties.
    assert_eq!(WorldMapLayer::ALL.len(), 8);
    assert_eq!(RELIEF_CLASS_NAMES.len(), 8);
    assert_eq!(RELIEF_CLASS_COLORS.len(), 8);
    for layer in WorldMapLayer::ALL {
        assert!(!layer.key().is_empty());
        assert!(!layer.title().is_empty());
        let first = preview.render_layer(layer);
        let second = preview.render_layer(layer);
        assert_eq!(first.len(), w * h);
        assert_eq!(first, second, "render_layer({layer:?}) must be deterministic");
    }
    // Elevation splits sea/land at draft.sea_level_m: row 0 land pixel is warmer/greener than ocean pixel.
    let elev_img = preview.render_layer(WorldMapLayer::Elevation);
    assert_ne!(elev_img[0], elev_img[w], "land vs sea elevation colors must differ");
    // DominantMaterial reproduces dominant_material_rgb verbatim.
    let mat_img = preview.render_layer(WorldMapLayer::DominantMaterial);
    assert_eq!(mat_img[0], [120, 150, 90]);
    assert_eq!(mat_img[w], [20, 40, 80]);
}

// spec: VIEW-069, CON-11, CON-14
#[test]
fn map_viewport_global_zoom_antimeridian_and_region_box_bounds() {
    let global = MapViewport::GLOBAL;
    assert!(global.is_global());
    assert!(global.validate().is_ok());

    // Global viewport matches equirect_lat_lon and equirect_direction bit-for-bit.
    for &(col, row) in &[(0, 0), (15, 7), (31, 15)] {
        assert_eq!(global.cell_lat_lon(col, row, 32, 16), equirect_lat_lon(col, row, 32, 16));
        assert_eq!(global.cell_direction(col, row, 32, 16), equirect_direction(col, row, 32, 16));
    }

    // Antimeridian-crossing viewport [170°E .. 170°W] (lon_span = 20°): round-trips uv <-> geo cleanly.
    let anti = MapViewport { lat_min_deg: -10.0, lat_max_deg: 10.0, lon_min_deg: 170.0, lon_span_deg: 20.0 };
    assert!(!anti.is_global());
    assert!(anti.validate().is_ok());
    let mid = anti.uv_to_geo(0.5, 0.5);
    assert!((mid.lat_deg - 0.0).abs() < 1e-12 && (mid.lon_deg.abs() - 180.0).abs() < 1e-12, "center on antimeridian: {mid:?}");
    let east_side = GeoPoint::new(5.0, 175.0);
    let west_side = GeoPoint::new(-5.0, -175.0);
    let outside = GeoPoint::new(0.0, 0.0);
    let uv_e = anti.geo_to_uv(east_side).expect("175E inside antimeridian viewport");
    let uv_w = anti.geo_to_uv(west_side).expect("175W inside antimeridian viewport");
    assert!((uv_e[0] - 0.25).abs() < 1e-12 && (uv_e[1] - 0.25).abs() < 1e-12);
    assert!((uv_w[0] - 0.75).abs() < 1e-12 && (uv_w[1] - 0.75).abs() < 1e-12);
    assert!(anti.geo_to_uv(outside).is_none());

    // Zoom in around Alps and zoom back out to Global.
    let alps = GeoPoint::new(46.5, 10.0);
    let z1 = global.zoom_around(alps, 0.25);
    assert!(!z1.is_global());
    assert!((z1.lat_span_deg() - 45.0).abs() < 1e-9);
    assert!((z1.lon_span_deg - 90.0).abs() < 1e-9);
    assert!(z1.geo_to_uv(alps).is_some());
    let z_back = z1.zoom_around(alps, 5.0);
    assert!(z_back.is_global(), "zooming past 180/360 snaps cleanly to GLOBAL");

    // Region box projection on equatorial face 0 and antimeridian face 1 (-X).
    let eq_vp = MapViewport::from_region_box(0, 128, 60, 60, 64, 64, 0.25).expect("face 0 region box");
    assert!(!eq_vp.is_global());
    assert!(eq_vp.lat_span_deg() < 20.0 && eq_vp.lon_span_deg < 20.0);
    let anti_vp = MapViewport::from_region_box(1, 128, 62, 62, 65, 65, 0.25).expect("face 1 antimeridian region box");
    assert!(!anti_vp.is_global());
    assert!(anti_vp.lon_span_deg < 20.0, "antimeridian box must not blow out to 360 deg: {anti_vp:?}");
    // Polar face (face 4 = +Z) box straddling the North Pole spans all longitudes and snaps safely to GLOBAL.
    let pole_vp = MapViewport::from_region_box(4, 128, 62, 62, 65, 65, 0.25).expect("face 4 polar region box");
    assert!(pole_vp.validate().is_ok());
    assert!(pole_vp.is_global(), "box straddling the pole snaps cleanly to GLOBAL: {pole_vp:?}");
    assert!(MapViewport::from_region_box(9, 128, 0, 0, 1, 1, 0.2).is_err());

    // Preview in zoomed viewport reports zoomed cell geo coordinates & CLI command builder.
    let def = WorldDefinition::single_planet(6_371_000.0, 14);
    let draft = WorldDraft::from_definition(&def, BodyId::PLANET).unwrap();
    let preview =
        WorldMapPreview::from_cells_in_viewport(draft.clone(), anti, 2, 2, vec![sample_cell(500.0, true, 2, 4, [80, 140, 60]); 4])
            .expect("zoomed preview");
    assert_eq!(preview.viewport, anti);
    let (pt, _) = preview.cell_at_uv(0.25, 0.25).unwrap();
    assert!((pt.lat_deg - 5.0).abs() < 1e-9 && (pt.lon_deg - 175.0).abs() < 1e-9);
    let cmd_world = preview_cli_command(Some(std::path::Path::new("worlds/demo/world.toml")), &draft, Some(alps));
    assert_eq!(cmd_world, "cargo run --release -p planet -- editor --world worlds/demo/world.toml --site 46.50000,10.00000");
    let cmd_seed = preview_cli_command(None, &draft, Some(alps));
    assert_eq!(cmd_seed, "cargo run --release -p planet -- editor --seed 14 --global-res 1024 --site 46.50000,10.00000");
}
