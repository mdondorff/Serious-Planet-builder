//! Tier C: the lit ground with the surface material function on and the CI pack bound (REND-091, REND-090; the default D2 switches to), as
//! goldens per adapter. The ground site of `gpu_ground_look` (20 N, 30 E, two stamped hills and a crater) on the lit path with the atmosphere;
//! the tiles carry a temperate climate (15 C, 800 mm a year) so the Earth table's substrates decide by slope (rock and scree on the flanks,
//! grass on the flats); every node is the grass surface type; the part is built as the app's material plan builds it (`build_part`, the look's
//! appearances and texture sets, LOOK-015, LOOK-016). Four views: the pad at eye height, a hill flank from 30 m, the shore (the field's first coast east of
//! the site, the sea level 0 m: the shore band and the seabed; no water surface), and the site from 3 km.

use std::path::Path;
use std::sync::{Arc, RwLock};

use planet_core::cube::TangentWarp;
use planet_core::{PlanetFixed, Vec3};
use planet_frame::camera::Camera;
use planet_frame::look::atmosphere::Atmosphere;
use planet_frame::look::file::LookParams;
use planet_frame::look::materials::MaterialParams;
use planet_frame::look::LitPlan;
use planet_frame::pool::compact_format_pool_with;
use planet_frame::surface_material::build_part;
use planet_frame::{plan_terrain_cached, LodParams, SelectionCache, TerrainRequest, TerrainView};
use planet_generators::climate::f16_from_f32;
use planet_generators::compact::{compact_tile_field, slot_bytes};
use planet_generators::height::{HeightField, Reference};
use planet_generators::stamp::StampStage;
use planet_render::groundpack::GroundPack;
use planet_render::{AdapterPolicy, GpuContext, TerrainRenderer};
use planet_testkit::{GoldenChecks, Image, Tolerance};
use planet_world_def::stamp::{Stamp, StampKind};
use planet_world_def::surface_material::SurfaceMaterialTable;
use planet_world_def::{BodyId, ItemSpec, WorldDefinition, DEFAULT_ITEM_LAYER};

const R: f64 = 6_371_000.0;
const SIZE: (u32, u32) = (640, 360);
const CELLS: u32 = 32;
const FINEST: u8 = 26;
const EV: f32 = 14.5;
/// The grass surface type (WDEF-012's order): its rule weights grass up; rock and scree still take the flanks by slope.
const GRASS_TYPE: usize = 2;

/// The first coast of `field` east of `lon0` along the latitude `lat` (radians): where the height crosses 0 m from above, bisected to a millimetre;
/// the direction and the unit vector east there (the sea's side).
fn coast(field: &dyn HeightField, lat: f64, lon0: f64) -> (Vec3, Vec3) {
    let dir = |lon: f64| Vec3::new(libm::cos(lat) * libm::cos(lon), libm::cos(lat) * libm::sin(lon), libm::sin(lat));
    let step = 1e-3; // about 6 km at 20 degrees
    let mut lon = lon0;
    for _ in 0..(std::f64::consts::TAU / step) as usize {
        let (a, b) = (field.height(dir(lon)), field.height(dir(lon + step)));
        if a > 0.0 && b <= 0.0 {
            let (mut lo, mut hi) = (lon, lon + step);
            for _ in 0..40 {
                let mid = 0.5 * (lo + hi);
                if field.height(dir(mid)) > 0.0 {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let d = dir(lo);
            return (d, Vec3::new(0.0, 0.0, 1.0).cross(d).normalized());
        }
        lon += step;
    }
    panic!("no coast along the latitude {lat} rad");
}

fn item(id: u128, at: Vec3, reach_m: f64, kind: StampKind, amount: f64) -> ItemSpec {
    ItemSpec {
        id,
        layer: DEFAULT_ITEM_LAYER.into(),
        priority: 0,
        dir: at,
        content_hash: 0,
        reach_m,
        max_delta_m: amount.abs() + 1.0,
        stamp: None,
    }
    .with_stamp(Stamp::new(kind, [amount, 0.0, 0.0]))
}

// spec: TEST-235, REND-091, REND-090
#[test]
fn the_lit_ground_with_the_material_and_the_ci_pack_matches_the_adapters_goldens() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let mut goldens = GoldenChecks::new(&ctx.adapter_key(), &ctx.driver_string());
    let pack = GroundPack::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/assets/ground-pack")).expect("the CI pack");
    // The site of gpu_ground_look, the sun 40 degrees up behind the camera's right shoulder.
    let (lat, lon) = (20f64.to_radians(), 30f64.to_radians());
    let up = Vec3::new(libm::cos(lat) * libm::cos(lon), libm::cos(lat) * libm::sin(lon), libm::sin(lat));
    let east = Vec3::new(0.0, 0.0, 1.0).cross(up).normalized();
    let north = up.cross(east).normalized();
    let sun = (up * libm::sin(40f64.to_radians()) + (east * 0.7 - north * 0.7).normalized() * libm::cos(40f64.to_radians())).normalized();
    let at = |ahead_m: f64, right_m: f64| (up * R + north * ahead_m + east * right_m).normalized();
    let mut def = WorldDefinition::single_planet(R, 1);
    for spec in [
        item(1, at(220.0, 90.0), 90.0, StampKind::Hill, 120.0),
        item(2, at(450.0, -200.0), 220.0, StampKind::Hill, 280.0),
        item(3, at(90.0, -45.0), 70.0, StampKind::Crater, 25.0),
    ] {
        def.put_item_spec(BodyId::PLANET, spec).expect("an item");
    }
    let base: Arc<dyn HeightField> = Arc::new(Reference(1));
    let field = StampStage::new(base, Arc::new(RwLock::new(def)), BodyId::PLANET, DEFAULT_ITEM_LAYER, 0, 1).expect("a stage");
    let ground = field.height(up);
    let aspect = f64::from(SIZE.0) / f64::from(SIZE.1);
    let look = LookParams::default();
    let table = SurfaceMaterialTable::earth();
    let appearance = look.surface_material.appearance_for(&table);
    let pbr: Vec<(Option<String>, f32, f32)> = look
        .surface_material
        .pbr_for(&table)
        .iter()
        .map(|m| (m.set.as_ref().map(|s| s.as_str().to_string()), m.f0 as f32, m.metallic as f32))
        .collect();
    // A temperate climate in every climate texel: temperature (f16, low half) 15 C, precipitation (high half) 800 mm a year.
    let climate = u32::from(f16_from_f32(15.0)) | (u32::from(f16_from_f32(800.0)) << 16);
    let lod = LodParams {
        cells: CELLS,
        viewport_h_px: f64::from(SIZE.1),
        tau_px: 2.5,
        max_level: FINEST,
        max_height_m: LodParams::earth_1080p().max_height_m.max(field.max_abs_height_m() + 10.0),
        ..LodParams::earth_1080p()
    };
    let surface = |eye_m: f64, pitch_deg: f64| {
        Camera::at_surface_point(
            PlanetFixed(up * (R + ground + eye_m)),
            Vec3::new(0.0, 0.0, 1.0),
            f64::to_radians(pitch_deg),
            60f64.to_radians(),
            aspect,
            0.05,
        )
    };
    // The shore: the field's first coast east of the site along its latitude, the eye 60 m over the waterline looking east, 15 degrees down, out to sea (the sea level
    // 0 m: the material's shore band and the seabed under the liquid; no water surface is drawn).
    let (coast_dir, sea_side) = coast(&field, lat, lon);
    let shore =
        Camera::at_surface_point(PlanetFixed(coast_dir * (R + 60.0)), sea_side, f64::to_radians(15.0), 60f64.to_radians(), aspect, 0.05);
    let views: [(&str, Camera, Option<f32>); 4] = [
        ("lit_material_pad_eye1p8m", surface(1.8, 5.0), None),
        ("lit_material_flank_30m", surface(30.0, 8.0), None),
        ("lit_material_shore_60m", shore, Some(0.0)),
        (
            "lit_material_site_3km",
            Camera::looking_at_centre(PlanetFixed(up * (R + ground + 3_000.0)), Vec3::new(0.0, 0.0, 1.0), 1.0, aspect, 1.0),
            None,
        ),
    ];
    // One renderer for the four views (the material pipelines compile once; WARP took over 300 s with one renderer a view under load); the pool
    // holds every view's tiles.
    let block_slots = 4096u32;
    let pool = compact_format_pool_with((256 << 20) + 4 * u64::from(block_slots) * slot_bytes(CELLS), CELLS, block_slots, 1).expect("pool");
    let mut r = TerrainRenderer::with_pools_and_ground(&ctx, SIZE, CELLS, pool, Some(&pack));
    r.enable_lit(&ctx);
    r.enable_atmosphere(&ctx, &Atmosphere::earth(R));
    for (golden, camera, sea_level) in views {
        let mut plan = plan_terrain_cached(
            &TerrainRequest { camera, size: SIZE, view: TerrainView::Level, lod: lod.clone(), face_mapping: "tangent-v1".into(), seed: 1 },
            &field,
            &mut SelectionCache::new(),
        )
        .expect("plan");
        let n = plan.nodes.len();
        for node in &plan.nodes {
            if r.slot_of(node.tile).is_none() {
                let mut t = compact_tile_field(&field, &TangentWarp, node.tile, CELLS, R);
                t.climate_words.fill(climate);
                r.upload_tile(&ctx, &t).expect("upload");
            }
        }
        let mut lit = LitPlan::fixed(EV).with_atmosphere(&look, R).expect("an atmosphere plan");
        lit.sun_dir = [sun.x as f32, sun.y as f32, sun.z as f32];
        lit.materials = MaterialParams::EARTH;
        plan.lit = Some(lit);
        let levels = vec![sea_level; n];
        let (mut part, dropped) = build_part(&table, &appearance, true, R, &vec![Some(GRASS_TYPE); n], &levels).expect("a part");
        assert_eq!(dropped, 0, "{golden}: water levels dropped");
        part.pbr = pbr.clone();
        plan.surface_material = Some(part);
        planet_frame::one_material::apply_one_material_flags(
            &table,
            &mut plan,
            &vec![Some(GRASS_TYPE); n],
            |tile| r.tile_driver_ranges(tile),
            |_| None,
        );
        // Two renders: the second sees the settled exposure and caches.
        for _ in 0..2 {
            r.render(&ctx, &plan, false).expect("render");
        }
        let f = r.read_color(&ctx);
        let img = Image::new(f.width, f.height, f.rgba);
        let covered = r.lit_path().expect("lit").read_hdr(&ctx).iter().filter(|px| px[3] > 0.0).count();
        assert!(covered > 10_000, "{golden}: only {covered} terrain pixels");
        let colours: std::collections::BTreeSet<[u8; 3]> = img.pixels().map(|px| [px[0], px[1], px[2]]).collect();
        assert!(colours.len() > 1000, "{golden}: {} colours", colours.len());
        goldens.check(golden, &img, Tolerance::Exact);
    }
    goldens.finish();
}
