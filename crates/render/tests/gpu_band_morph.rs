// spec: LOD-015, GEN-025, TEST-247
//! Tier C GPU test for parent-band morph continuity (`COMPACT_VERTEX` `PARENT_HEIGHT_WORD` / `parent_rel_height`):
//! renders a parent tile at `m = 0` and its 4 children at forced `m = 1` over a band-limited field whose own band
//! adds a large 25 m signal absent from the parent band, proving the GPU morph target matches the parent surface
//! with zero step while `m = 0` shows the full child relief.

use planet_core::cube::{face_to_direction, FaceMapping, TangentWarp};
use planet_core::{Face, PlanetFixed, TileId, Vec3};
use planet_frame::camera::Camera;
use planet_frame::pool::compact_format_pool_with;
use planet_frame::{plan_terrain_field, LodParams, TerrainDraw, TerrainRequest, TerrainView};
use planet_generators::climate::ClimateTexture;
use planet_generators::compact::{compact_tile_field, slot_bytes};
use planet_generators::height::{HeightField, TileBandBatch};
use planet_render::{AdapterPolicy, GpuContext, RgbaFrame, TerrainRenderer};

const R: f64 = 6_371_000.0;
const CELLS: u32 = 32;
const SIZE: (u32, u32) = (160, 120);

/// Synthetic band-limited field: smooth 50 m base at L <= 14, plus a strong 35 m bump at L >= 15
/// that is completely absent from the parent band (L = 14).
struct BandStepField;

impl BandStepField {
    fn base(d: Vec3) -> f64 {
        200.0 + 40.0 * libm::sin(400.0 * d.y) * libm::cos(400.0 * d.z)
    }
    fn fine_bump(d: Vec3) -> f64 {
        35.0 * libm::sin(24_000.0 * d.y) * libm::cos(24_000.0 * d.z)
    }
    fn at_level(d: Vec3, level: u8) -> f64 {
        if level >= 15 {
            Self::base(d) + Self::fine_bump(d)
        } else {
            Self::base(d)
        }
    }
}

impl HeightField for BandStepField {
    fn height(&self, d: Vec3) -> f64 {
        Self::base(d) + Self::fine_bump(d)
    }
    fn seed(&self) -> u64 {
        77
    }
    fn implementation_id(&self) -> &'static str {
        "band-step-test"
    }
    fn version(&self) -> u32 {
        1
    }
    fn max_abs_height_m(&self) -> f64 {
        400.0
    }
    fn band_limit_version(&self) -> u32 {
        1
    }
    fn tile_deviation_bound_m(&self, tile: TileId, _cells: u32, _radius_m: f64) -> f64 {
        if tile.level() >= 15 {
            0.0
        } else {
            35.0
        }
    }
    fn tile_heights_and_climate(
        &self,
        map: &dyn FaceMapping,
        id: TileId,
        _cells: u32,
        _radius_m: f64,
        centre: Vec3,
        own_dirs: &[Vec3],
        parent_dirs: &[Vec3],
        _stop: &dyn Fn() -> bool,
    ) -> (TileBandBatch, ClimateTexture) {
        let h_origin = self.height(centre);
        let own = own_dirs.iter().map(|&d| Self::at_level(d, id.level())).collect();
        let p_level = id.level().saturating_sub(1);
        let parent = parent_dirs.iter().map(|&d| Self::at_level(d, p_level)).collect();
        (TileBandBatch { h_origin, own, parent }, self.climate(map, id))
    }
}

fn max_diff_and_fraction(a: &RgbaFrame, b: &RgbaFrame, tol: u8) -> (u8, f64) {
    let mut max_d = 0u8;
    let mut over = 0usize;
    let total = (SIZE.0 * SIZE.1) as usize;
    for (p, q) in a.rgba.as_chunks::<4>().0.iter().zip(b.rgba.as_chunks::<4>().0.iter()) {
        let d = (0..3).map(|c| p[c].abs_diff(q[c])).max().unwrap();
        max_d = max_d.max(d);
        if d > tol {
            over += 1;
        }
    }
    (max_d, over as f64 / total as f64)
}

fn node_for(
    field: &dyn HeightField,
    tile: TileId,
    camera: &Camera,
    morph_start_m: f32,
    morph_end_m: f32,
) -> (TerrainDraw, planet_generators::compact::CompactTile) {
    let ct = compact_tile_field(field, &TangentWarp, tile, CELLS, R);
    let rel = ct.origin.0 - camera.position.0;
    let draw = TerrainDraw {
        tile,
        level: tile.level(),
        origin: ct.origin,
        camera_relative_origin: [rel.x as f32, rel.y as f32, rel.z as f32],
        morph: if morph_end_m <= 1.0 { 1.0 } else { 0.0 },
        morph_start_m,
        morph_end_m,
        color: [200, 200, 200, 255],
        mesh_key: ct.key,
        preview: false,
        transient_only: false,
        quadrants: 0x0f,
        state: planet_frame::TileState::Exact,
        capped: false,
        stitch: 0,
        fine: 0,
    };
    (draw, ct)
}

// spec: LOD-015, GEN-025, TEST-247
#[test]
fn gpu_parent_band_morph_matches_parent_tile_at_full_morph() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let field = BandStepField;
    let site = face_to_direction(&TangentWarp, Face(0), 0.1, 0.1);
    let parent_id = TileId::from_direction(&TangentWarp, site, 14);
    let p_centre = parent_id.center_direction(&TangentWarp);
    let p_h = field.height(p_centre);

    // Camera hovering 350 m above the centre of the L=14 parent tile (~610 m wide), looking straight down so the interior fills the frame.
    let camera = Camera::looking_at_centre(
        PlanetFixed(p_centre * (R + p_h + 350.0)),
        Vec3::new(0.0, 0.0, 1.0),
        50f64.to_radians(),
        f64::from(SIZE.0) / f64::from(SIZE.1),
        1.0,
    );

    let block_slots = 64u32;
    let pool = compact_format_pool_with((128 << 20) + 4 * u64::from(block_slots) * slot_bytes(CELLS), CELLS, block_slots, 1).unwrap();
    let mut r = TerrainRenderer::with_pools(&ctx, SIZE, CELLS, pool);

    let (p_node, p_tile) = node_for(&field, parent_id, &camera, 1.0e9, 2.0e9);
    r.upload_tile(&ctx, &p_tile).expect("upload parent");
    let children = parent_id.children().expect("children");
    let mut c_nodes_m1 = Vec::with_capacity(4);
    let mut c_nodes_m0 = Vec::with_capacity(4);
    for cid in children {
        let (n1, c_tile) = node_for(&field, cid, &camera, 0.0, 1.0);
        let (n0, _) = node_for(&field, cid, &camera, 1.0e9, 2.0e9);
        r.upload_tile(&ctx, &c_tile).expect("upload child");
        c_nodes_m1.push(n1);
        c_nodes_m0.push(n0);
    }

    let lod = LodParams { cells: CELLS, viewport_h_px: f64::from(SIZE.1), tau_px: 1.5, max_level: 16, ..LodParams::earth_1080p() };
    // Render both Height (pure morphed height/position) and Lit (morphed height/position + parent_normal blend):
    // note debug Relief uses unmorphed `in.normal` by design (REND-078), whereas Height and Lit use morphed height and blended normal.
    for view in [TerrainView::Height, TerrainView::MorphHeight] {
        let base_plan = plan_terrain_field(
            &TerrainRequest { camera, size: SIZE, view, lod: lod.clone(), face_mapping: "tangent-v1".into(), seed: 77 },
            &field,
        )
        .expect("base plan");

        let mut plan_parent = base_plan.clone();
        plan_parent.nodes = vec![p_node];
        r.render(&ctx, &plan_parent, false).expect("render parent m=0");
        let img_parent = r.read_color(&ctx);

        let mut plan_child_m1 = base_plan.clone();
        plan_child_m1.nodes = c_nodes_m1.clone();
        r.render(&ctx, &plan_child_m1, false).expect("render children m=1");
        let img_child_m1 = r.read_color(&ctx);

        let mut plan_child_m0 = base_plan;
        plan_child_m0.nodes = c_nodes_m0.clone();
        r.render(&ctx, &plan_child_m0, false).expect("render children m=0");
        let img_child_m0 = r.read_color(&ctx);

        let (m1_max, m1_frac) = max_diff_and_fraction(&img_parent, &img_child_m1, 2);
        let (m0_max, m0_frac) = max_diff_and_fraction(&img_parent, &img_child_m0, 2);
        println!(
            "gpu_band_morph {view:?}: parent vs child(m=1) max={m1_max}/255 frac>2={m1_frac:.5}; parent vs child(m=0) max={m0_max}/255 frac>2={m0_frac:.5}"
        );
        if view == TerrainView::Height {
            // Falsifiability: child at m=0 visibly shows the 35 m fine relief.
            assert!(m0_max > 2 && m0_frac > 0.05, "expected child m=0 to differ visibly from parent (max={m0_max}, frac={m0_frac})");
        }
        // Continuity: child at m=1 matches parent across the entire frame with zero step.
        assert!(m1_max <= 2 && m1_frac == 0.0, "{view:?}: GPU parent-band morph mismatch at m=1: max={m1_max}/255, frac>2={m1_frac}");
    }

    // Production lit path: morphed position + morphed height + parent_normal blend (REND-078 + LOD-015).
    r.enable_lit(&ctx);
    let mut lit_base = plan_terrain_field(
        &TerrainRequest { camera, size: SIZE, view: TerrainView::Level, lod, face_mapping: "tangent-v1".into(), seed: 77 },
        &field,
    )
    .expect("lit base plan");
    // Grazing low sun (~20 deg above local horizon) so the 35 m bump creates strong shading contrast at m=0.
    let east = Vec3::new(0.0, 0.0, 1.0).cross(p_centre).normalized();
    let sun = (p_centre * libm::sin(20f64.to_radians()) + east * libm::cos(20f64.to_radians())).normalized();
    let mut lit = planet_frame::look::LitPlan::fixed(14.5);
    lit.sun_dir = [sun.x as f32, sun.y as f32, sun.z as f32];
    lit_base.lit = Some(lit);

    let mut plan_parent = lit_base.clone();
    plan_parent.nodes = vec![p_node];
    r.render(&ctx, &plan_parent, false).expect("render lit parent m=0");
    let lit_parent = r.read_color(&ctx);

    let mut plan_child_m1 = lit_base.clone();
    plan_child_m1.nodes = c_nodes_m1;
    r.render(&ctx, &plan_child_m1, false).expect("render lit children m=1");
    let lit_child_m1 = r.read_color(&ctx);

    let mut plan_child_m0 = lit_base;
    plan_child_m0.nodes = c_nodes_m0;
    r.render(&ctx, &plan_child_m0, false).expect("render lit children m=0");
    let lit_child_m0 = r.read_color(&ctx);

    let (lm1_max, lm1_frac) = max_diff_and_fraction(&lit_parent, &lit_child_m1, 2);
    let (lm0_max, lm0_frac) = max_diff_and_fraction(&lit_parent, &lit_child_m0, 10);
    println!("gpu_band_morph Lit: parent vs child(m=1) max={lm1_max}/255 frac>2={lm1_frac:.5}; parent vs child(m=0) max={lm0_max}/255 frac>10={lm0_frac:.5}");
    assert!(lm0_max > 12 && lm0_frac > 0.05, "expected lit child m=0 to differ visibly from parent (max={lm0_max}, frac={lm0_frac})");
    assert!(lm1_max <= 4 && lm1_frac <= 0.002, "Lit GPU parent-band morph mismatch at m=1: max={lm1_max}/255, frac>2={lm1_frac}");
}
