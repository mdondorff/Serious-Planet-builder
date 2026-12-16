//! Tier C: TEST-238 (per-tile one-material flag on vs off parity at 13 poses: 0 px > 2/255)
//! and TEST-239 (LOD 6.5 to 8 no-pop still pair across M2's fade with height blend and `far_g`).

use std::path::Path;
use std::sync::Arc;

use planet_core::cube::TangentWarp;
use planet_core::{PlanetFixed, Vec3};
use planet_frame::camera::Camera;
use planet_frame::look::atmosphere::Atmosphere;
use planet_frame::look::file::LookParams;
use planet_frame::look::materials::MaterialParams;
use planet_frame::look::LitPlan;
use planet_frame::one_material::{apply_one_material_flags, clear_one_material_flags};
use planet_frame::pool::compact_format_pool_with;
use planet_frame::surface_material::build_part;
use planet_frame::{plan_terrain_cached, LodParams, SelectionCache, TerrainRequest, TerrainView};
use planet_generators::climate::f16_from_f32;
use planet_generators::compact::{compact_tile_field, slot_bytes};
use planet_generators::height::{HeightField, Reference};
use planet_render::groundpack::GroundPack;
use planet_render::{AdapterPolicy, GpuContext, TerrainRenderer};
use planet_world_def::surface_material::SurfaceMaterialTable;

const R: f64 = 6_371_000.0;
const SIZE: (u32, u32) = (320, 180);
const CELLS: u32 = 32;
const FINEST: u8 = 24;
const EV: f32 = 14.5;

fn dir_lat_lon(lat_deg: f64, lon_deg: f64) -> Vec3 {
    let (la, lo) = (lat_deg.to_radians(), lon_deg.to_radians());
    Vec3::new(libm::cos(la) * libm::cos(lo), libm::cos(la) * libm::sin(lo), libm::sin(la))
}

fn sun_vec(up: Vec3, elev_deg: f64, az_x: f64, az_y: f64) -> Vec3 {
    let east = Vec3::new(0.0, 0.0, 1.0).cross(up).normalized();
    let north = up.cross(east).normalized();
    let el = elev_deg.to_radians();
    (up * libm::sin(el) + (east * az_x + north * az_y).normalized() * libm::cos(el)).normalized()
}

// spec: REND-094, TEST-238
#[test]
fn the_one_material_flag_matches_unflagged_renders_within_2_255_at_13_poses() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let pack = GroundPack::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/assets/ground-pack")).expect("CI pack v2");
    let field: Arc<dyn HeightField> = Arc::new(Reference(1));
    let look = LookParams::default();
    let table = SurfaceMaterialTable::earth();
    let appearance = look.surface_material.appearance_for(&table);
    let pbr: Vec<(Option<String>, f32, f32)> = look
        .surface_material
        .pbr_for(&table)
        .iter()
        .map(|m| (m.set.as_ref().map(|s| s.as_str().to_string()), m.f0 as f32, m.metallic as f32))
        .collect();
    let block_slots = 4096u32;
    let pool = compact_format_pool_with((256 << 20) + 4 * u64::from(block_slots) * slot_bytes(CELLS), CELLS, block_slots, 1).expect("pool");
    let mut r = TerrainRenderer::with_pools_and_ground(&ctx, SIZE, CELLS, pool, Some(&pack));
    r.enable_lit(&ctx);
    r.enable_atmosphere(&ctx, &Atmosphere::earth(R));
    let aspect = f64::from(SIZE.0) / f64::from(SIZE.1);
    let lod = LodParams {
        cells: CELLS,
        viewport_h_px: f64::from(SIZE.1),
        tau_px: 2.5,
        max_level: FINEST,
        max_height_m: LodParams::earth_1080p().max_height_m.max(field.max_abs_height_m() + 10.0),
        ..LodParams::earth_1080p()
    };
    // 13 poses spanning alpine/hills/piedmont/coast-like regimes (30 m & 300 m, midday & sunset, arid/temperate/cold/coastal climates)
    #[allow(clippy::type_complexity)]
    let poses: [(&str, f64, f64, f64, f64, f32, f32, Option<f32>, Option<usize>); 13] = [
        ("alpine-300m-midday", 20.0, 30.0, 300.0, 45.0, -2.0, 900.0, None, Some(0)),
        ("alpine-300m-sunset", 20.0, 30.0, 300.0, 10.0, -2.0, 900.0, None, Some(0)),
        ("alpine-30m-midday", 20.0, 30.0, 30.0, 45.0, -2.0, 900.0, None, Some(0)),
        ("hills-300m-midday", 10.0, -26.0, 300.0, 45.0, 15.0, 800.0, None, Some(2)),
        ("hills-300m-sunset", 10.0, -26.0, 300.0, 10.0, 15.0, 800.0, None, Some(2)),
        ("hills-30m-midday", 10.0, -26.0, 30.0, 45.0, 15.0, 800.0, None, Some(2)),
        ("piedmont-300m-midday", 35.0, 15.0, 300.0, 45.0, 16.0, 1500.0, None, Some(4)),
        ("piedmont-300m-sunset", 35.0, 15.0, 300.0, 10.0, 16.0, 1500.0, None, Some(4)),
        ("piedmont-30m-midday", 35.0, 15.0, 30.0, 45.0, 16.0, 1500.0, None, Some(4)),
        ("coast-300m-midday", 20.0, 35.0, 300.0, 45.0, 18.0, 500.0, Some(0.0), None),
        ("coast-300m-sunset", 20.0, 35.0, 300.0, 10.0, 18.0, 500.0, Some(0.0), None),
        ("coast-30m-midday", 20.0, 35.0, 30.0, 45.0, 18.0, 500.0, Some(0.0), None),
        ("arid-300m-west", -15.0, 20.0, 300.0, 35.0, 25.0, 80.0, None, Some(6)),
    ];
    let mut total_flagged = 0usize;
    let mut total_nodes = 0usize;
    for (name, lat, lon, alt_m, sun_el, temp_c, prec_mm, sea_level, rule) in poses {
        let up = dir_lat_lon(lat, lon);
        let h = field.height(up).max(0.0);
        let sun = sun_vec(up, sun_el, 0.7, -0.7);
        let camera = Camera::at_surface_point(
            PlanetFixed(up * (R + h + alt_m)),
            Vec3::new(0.0, 0.0, 1.0),
            12f64.to_radians(),
            60f64.to_radians(),
            aspect,
            0.05,
        );
        let mut plan = plan_terrain_cached(
            &TerrainRequest { camera, size: SIZE, view: TerrainView::Level, lod: lod.clone(), face_mapping: "tangent-v1".into(), seed: 1 },
            field.as_ref(),
            &mut SelectionCache::new(),
        )
        .expect("plan");
        let climate = u32::from(f16_from_f32(temp_c)) | (u32::from(f16_from_f32(prec_mm)) << 16);
        for node in &mut plan.nodes {
            let mut t = compact_tile_field(field.as_ref(), &TangentWarp, node.tile, CELLS, R);
            t.climate_words.fill(climate);
            t.key ^= u64::from(climate);
            node.mesh_key = t.key;
            r.upload_tile(&ctx, &t).expect("upload");
        }
        let n = plan.nodes.len();
        let mut lit = LitPlan::fixed(EV).with_atmosphere(&look, R).expect("atmo");
        lit.sun_dir = [sun.x as f32, sun.y as f32, sun.z as f32];
        lit.materials = MaterialParams::EARTH;
        plan.lit = Some(lit);
        let rules = vec![rule; n];
        let (mut part, _) = build_part(&table, &appearance, true, R, &rules, &vec![sea_level; n]).expect("part");
        part.pbr = pbr.clone();
        plan.surface_material = Some(part);

        // Render with flag ON
        let (flagged, nodes_n) = apply_one_material_flags(&table, &mut plan, &rules, |tile| r.tile_driver_ranges(tile), |_| None);
        total_flagged += flagged;
        total_nodes += nodes_n;
        r.render(&ctx, &plan, false).expect("render flag on");
        let on_img = r.read_color(&ctx);

        // Render with flag OFF
        clear_one_material_flags(plan.surface_material.as_mut().unwrap());
        r.render(&ctx, &plan, false).expect("render flag off");
        let off_img = r.read_color(&ctx);

        let mut over2 = 0usize;
        let mut max_diff = 0u8;
        for (a, b) in on_img.rgba.as_chunks::<4>().0.iter().zip(off_img.rgba.as_chunks::<4>().0) {
            let d = (0..3).map(|c| a[c].abs_diff(b[c])).max().unwrap();
            max_diff = max_diff.max(d);
            if d > 2 {
                over2 += 1;
            }
        }
        println!("TEST-238 {name}: flagged {flagged}/{nodes_n}, max_diff={max_diff}/255, px>2={over2}");
        assert_eq!(over2, 0, "{name}: {over2} pixels differed by > 2/255 (max {max_diff}/255)");
    }
    println!("TEST-238 total flagged: {total_flagged}/{total_nodes} across 13 poses");
    assert!(total_flagged > 0, "expected one-material flag to activate across the 13 poses");
}

// spec: REND-091, TEST-239
#[test]
fn lod_6p5_to_8_height_blend_and_far_normaliser_show_no_pop() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let pack = GroundPack::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/assets/ground-pack")).expect("CI pack v2");
    let field: Arc<dyn HeightField> = Arc::new(Reference(1));
    let look = LookParams::default();
    let table = SurfaceMaterialTable::earth();
    let appearance = look.surface_material.appearance_for(&table);
    let pbr: Vec<(Option<String>, f32, f32)> = look
        .surface_material
        .pbr_for(&table)
        .iter()
        .map(|m| (m.set.as_ref().map(|s| s.as_str().to_string()), m.f0 as f32, m.metallic as f32))
        .collect();
    let block_slots = 4096u32;
    let pool = compact_format_pool_with((256 << 20) + 4 * u64::from(block_slots) * slot_bytes(CELLS), CELLS, block_slots, 1).expect("pool");
    let mut r = TerrainRenderer::with_pools_and_ground(&ctx, SIZE, CELLS, pool, Some(&pack));
    r.enable_lit(&ctx);
    r.enable_atmosphere(&ctx, &Atmosphere::earth(R));
    let up = dir_lat_lon(20.0, 30.0);
    let ground = field.height(up);
    let sun = sun_vec(up, 40.0, 0.7, -0.7);
    let aspect = f64::from(SIZE.0) / f64::from(SIZE.1);
    let lod = LodParams {
        cells: CELLS,
        viewport_h_px: f64::from(SIZE.1),
        tau_px: 2.5,
        max_level: FINEST,
        max_height_m: LodParams::earth_1080p().max_height_m.max(field.max_abs_height_m() + 10.0),
        ..LodParams::earth_1080p()
    };
    let climate = u32::from(f16_from_f32(15.0)) | (u32::from(f16_from_f32(800.0)) << 16);
    // For SIZE=(320,180), FOV 60 deg looking straight down: foot ~ alt * 0.00642 m.
    // CI pack size=128, Grass004 period=1.40625 m -> texel=0.011 m -> LOD 6.5 at alt ~ 155 m, LOD 8.0 at alt ~ 440 m.
    // Rock030 period=2.8125 m -> texel=0.022 m -> LOD 6.5 at alt ~ 310 m, LOD 8.0 at alt ~ 880 m.
    // Sample altitudes straddling the entire LOD 6.5..8.0 fade band in smooth steps.
    let alts = [150.0, 260.0, 420.0, 660.0, 950.0];
    let mut lumas = Vec::new();
    for alt in alts {
        let camera = Camera::looking_at_centre(PlanetFixed(up * (R + ground + alt)), Vec3::new(0.0, 0.0, 1.0), 1.0, aspect, 1.0);
        let mut plan = plan_terrain_cached(
            &TerrainRequest { camera, size: SIZE, view: TerrainView::Level, lod: lod.clone(), face_mapping: "tangent-v1".into(), seed: 1 },
            field.as_ref(),
            &mut SelectionCache::new(),
        )
        .expect("plan");
        for node in &plan.nodes {
            if r.slot_of(node.tile).is_none() {
                let mut t = compact_tile_field(field.as_ref(), &TangentWarp, node.tile, CELLS, R);
                t.climate_words.fill(climate);
                r.upload_tile(&ctx, &t).expect("upload");
            }
        }
        let n = plan.nodes.len();
        let mut lit = LitPlan::fixed(EV).with_atmosphere(&look, R).expect("atmo");
        lit.sun_dir = [sun.x as f32, sun.y as f32, sun.z as f32];
        lit.materials = MaterialParams::EARTH;
        plan.lit = Some(lit);
        let (mut part, _) = build_part(&table, &appearance, true, R, &vec![Some(2); n], &vec![None; n]).expect("part");
        part.pbr = pbr.clone();
        plan.surface_material = Some(part);
        apply_one_material_flags(&table, &mut plan, &vec![Some(2); n], |tile| r.tile_driver_ranges(tile), |_| None);
        for _ in 0..2 {
            r.render(&ctx, &plan, false).expect("render");
        }
        let img = r.read_color(&ctx);
        // Mean luminance over the central 50% crop (avoiding horizon/sky)
        let (w, h) = (img.width as usize, img.height as usize);
        let mut sum = 0.0f64;
        let mut count = 0usize;
        for y in h / 4..3 * h / 4 {
            for x in w / 4..3 * w / 4 {
                let i = (y * w + x) * 4;
                sum += 0.2126 * f64::from(img.rgba[i]) + 0.7152 * f64::from(img.rgba[i + 1]) + 0.0722 * f64::from(img.rgba[i + 2]);
                count += 1;
            }
        }
        let mean_luma = sum / count as f64;
        println!("TEST-239 LOD 6.5-8 no-pop alt={alt:5.0} m: central mean luma = {mean_luma:.2}/255");
        lumas.push(mean_luma);
    }
    for w in lumas.windows(2) {
        let step_diff = (w[1] - w[0]).abs();
        assert!(step_diff < 12.0, "LOD 6.5-8 luminance pop: {:.2} -> {:.2} (delta {:.2}/255)", w[0], w[1], step_diff);
    }
}
