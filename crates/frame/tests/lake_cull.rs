//! REND-071, tier A: the frustum cut of the node selection keeps the water of a lake above a bed the view does not see. A lake's water stands at the lake's level, up to
//! hundreds of metres over its bed; a camera over the lake that looks down sees that water in the rows under the lower edge of the bed's own view, so the tiles whose
//! volume reaches only the bed were cut and the water of the rows was missing (the owner's frame 25415: a staircase of whole nodes with no water). A field that names the
//! lake's level for the tiles near it (`HeightField::water_cull_level_at`) is cut by a volume that reaches up to it.

use planet_core::cube::TangentWarp;
use planet_core::{PlanetFixed, Vec3};
use planet_frame::lod::{select_nodes_in_view_field, NodeSelection};
use planet_frame::{Camera, LodParams};
use planet_generators::height::HeightField;

const R: f64 = 6_371_000.0;
const BED_M: f64 = -140.0;
const LEVEL_M: f64 = 0.0;

/// A flat deep bed under a lake of the level [`LEVEL_M`] that covers the cap `(at, radius)`; the field names no level of the sea.
struct DeepLake {
    at: Vec3,
    radius: f64,
    /// Whether the field names the lake's level to the frustum cut.
    named: bool,
}

impl DeepLake {
    fn angle(&self, centre: Vec3) -> f64 {
        libm::acos(self.at.dot(centre).clamp(-1.0, 1.0))
    }
}

impl HeightField for DeepLake {
    fn height(&self, _dir: Vec3) -> f64 {
        BED_M
    }
    fn seed(&self) -> u64 {
        1
    }
    fn implementation_id(&self) -> &'static str {
        "test-deep-lake"
    }
    fn version(&self) -> u32 {
        1
    }
    fn max_abs_height_m(&self) -> f64 {
        BED_M.abs()
    }
    fn height_bounds(&self, _centre: Vec3, _angular_radius: f64) -> (f64, f64) {
        (BED_M, BED_M)
    }
    fn bounds_monotone(&self) -> bool {
        true
    }
    fn inputs_hash(&self) -> u64 {
        u64::from(self.named)
    }
    fn water_cull_level_at(&self, centre: Vec3, angular_radius: f64) -> Option<f64> {
        (self.named && self.angle(centre) - angular_radius < self.radius).then_some(LEVEL_M)
    }
}

fn lod() -> LodParams {
    LodParams { viewport_h_px: 720.0, tau_px: 6.0, min_level: 0, max_height_m: 9_000.0, ..LodParams::earth_1080p() }
}

/// The camera `height_m` over the lake level above `over`, heading north, pitched down by `pitch`.
fn camera_over(over: Vec3, height_m: f64, pitch: f64) -> Camera {
    Camera::at_surface_point(
        PlanetFixed(over * (R + LEVEL_M + height_m)),
        Vec3::new(0.0, 0.0, 1.0),
        -pitch,
        60f64.to_radians(),
        16.0 / 9.0,
        0.1,
    )
}

/// The direction of the lake's water surface (the sphere of the level) seen at the pixel `(x, y)` of a 1280 x 720 image, `None` where the ray meets none.
fn water_direction(camera: &Camera, x: f64, y: f64) -> Option<Vec3> {
    let forward = camera.forward.normalized();
    let right = forward.cross(camera.up).normalized();
    let up = right.cross(forward);
    let half = libm::tan(0.5 * camera.fov_y_rad);
    let (nx, ny) = ((x + 0.5) / 640.0 - 1.0, 1.0 - (y + 0.5) / 360.0);
    let d = (forward + up * (ny * half) + right * (nx * half * camera.aspect)).normalized();
    let p = camera.position.0;
    // |p + t d| = R + level, the nearer root.
    let (b, c) = (p.dot(d), p.dot(p) - (R + LEVEL_M) * (R + LEVEL_M));
    let disc = b * b - c;
    if disc < 0.0 {
        return None;
    }
    let t = -b - libm::sqrt(disc);
    (t > 0.0).then(|| (p + d * t).normalized())
}

/// The pixels of the bottom rows of the image (every 8th column of every 4th of the lowest 120 rows) whose ray meets the water, and how many of them no selected tile holds.
fn uncovered(camera: &Camera, selection: &NodeSelection) -> (usize, usize) {
    let (mut hit, mut missing) = (0, 0);
    for y in (600..720).step_by(4) {
        for x in (0..1280).step_by(8) {
            let Some(dir) = water_direction(camera, f64::from(x), f64::from(y)) else { continue };
            hit += 1;
            if !selection.nodes.iter().any(|n| n.tile.contains(&TangentWarp, dir)) {
                missing += 1;
            }
        }
    }
    (hit, missing)
}

// spec: REND-071
#[test]
fn a_camera_over_a_deep_lake_keeps_the_nodes_whose_water_it_sees_only_when_the_field_names_the_lakes_level() {
    let over = Vec3::new(0.3, 0.8, 0.5).normalized();
    let lod = lod();
    // 170 m over the lake, 12 degrees down: the bottom of the image sees the water about 190 m ahead, whose bed (140 m under it) is far under the image.
    let camera = camera_over(over, 170.0, 12.0f64.to_radians());
    let unnamed = DeepLake { at: over, radius: 0.01, named: false };
    let named = DeepLake { at: over, radius: 0.01, named: true };
    let (hit, missing_unnamed) = uncovered(&camera, &select_nodes_in_view_field(&TangentWarp, &camera, &unnamed, &lod));
    let sel_named = select_nodes_in_view_field(&TangentWarp, &camera, &named, &lod);
    let (hit_named, missing_named) = uncovered(&camera, &sel_named);
    assert!(hit > 1000 && hit == hit_named, "the bottom rows see the lake: {hit} pixels");
    assert!(
        missing_unnamed > 0,
        "without the lake's level the bottom rows lose water nodes (the defect this test pins): {missing_unnamed} of {hit}"
    );
    assert_eq!(
        missing_named, 0,
        "with the lake's level every pixel that sees the water is in a selected tile ({missing_named} of {hit_named} missing)"
    );
}

// spec: REND-071
#[test]
fn a_lake_far_from_the_view_changes_nothing_and_a_wide_cap_keeps_the_sea_alone() {
    let over = Vec3::new(0.3, 0.8, 0.5).normalized();
    let lod = lod();
    let camera = camera_over(over, 170.0, 12.0f64.to_radians());
    // A lake a hundred kilometres away: no tile of the view lies near it.
    let far = Vec3::new(-0.3, 0.8, 0.5).normalized();
    let (a, b) = (DeepLake { at: far, radius: 0.001, named: true }, DeepLake { at: far, radius: 0.001, named: false });
    assert_eq!(
        select_nodes_in_view_field(&TangentWarp, &camera, &a, &lod).nodes,
        select_nodes_in_view_field(&TangentWarp, &camera, &b, &lod).nodes,
        "the selection is the one of a field with no lake level"
    );
    // The same lake named for a cap that is not near it does not raise that cap's volume.
    assert_eq!(a.water_cull_level_at(over, 0.01), None);
    assert_eq!(a.water_cull_level_at(far, 0.0005), Some(LEVEL_M));
}

/// A deep lake whose cut level changes while the selection cache is kept: a live flood that grows (`flooded`) and the revision of the levels (`revision`).
struct Flooding {
    at: Vec3,
    radius: f64,
    flooded: std::sync::atomic::AtomicBool,
    revision: std::sync::atomic::AtomicU64,
}

impl HeightField for Flooding {
    fn height(&self, _dir: Vec3) -> f64 {
        BED_M
    }
    fn seed(&self) -> u64 {
        1
    }
    fn implementation_id(&self) -> &'static str {
        "test-flooding-lake"
    }
    fn version(&self) -> u32 {
        1
    }
    fn max_abs_height_m(&self) -> f64 {
        BED_M.abs()
    }
    fn height_bounds(&self, _centre: Vec3, _angular_radius: f64) -> (f64, f64) {
        (BED_M, BED_M)
    }
    fn bounds_monotone(&self) -> bool {
        true
    }
    fn inputs_hash(&self) -> u64 {
        7
    }
    fn water_cull_level_at(&self, centre: Vec3, angular_radius: f64) -> Option<f64> {
        (self.flooded.load(std::sync::atomic::Ordering::Relaxed)
            && libm::acos(self.at.dot(centre).clamp(-1.0, 1.0)) - angular_radius < self.radius)
            .then_some(LEVEL_M)
    }
    fn water_cull_revision(&self) -> u64 {
        self.revision.load(std::sync::atomic::Ordering::Relaxed)
    }
    // The field reads authored items (STRM-034): the cache tracks the footprint hash of each tile it visits.
    fn item_revision(&self) -> u64 {
        7
    }
    fn inputs_hash_for(&self, _tile: planet_core::tile::TileId, _map: &dyn planet_core::cube::FaceMapping) -> u64 {
        11
    }
}

// spec: REND-071, STRM-034
#[test]
fn a_cut_level_that_changes_drops_the_cached_volumes_when_its_revision_moves_and_the_plan_is_the_one_of_a_fresh_cache() {
    use std::sync::atomic::Ordering;
    let over = Vec3::new(0.3, 0.8, 0.5).normalized();
    let lod = lod();
    let camera = camera_over(over, 170.0, 12.0f64.to_radians());
    let field = Flooding { at: over, radius: 0.01, flooded: false.into(), revision: 0.into() };
    let mut cache = planet_frame::SelectionCache::new();
    let before = planet_frame::lod::select_nodes_in_view_cached(&TangentWarp, &camera, &field, &lod, &mut cache);
    let (_, missing_before) = uncovered(&camera, &before);
    assert!(missing_before > 0, "no flood: the bottom rows lose water nodes");
    // The cache holds what a plan builder keeps beside the volumes: an origin height and the footprint hashes of the visited tiles (STRM-034).
    let tile = before.nodes[0].tile;
    cache.origin_height_for_test(tile, 12.5);
    let hashes = cache.hashes_computed();
    assert!(hashes > 0, "the field reads items, so the cache hashes the footprint of every tile it visits");
    // The revision moves while the levels are the same: the volumes are made again, the plan is the same, and what is not a volume stays:
    // the origin height, and every footprint hash (none is made again for the tiles the plan visits).
    field.revision.store(1, Ordering::Relaxed);
    let moved = planet_frame::lod::select_nodes_in_view_cached(&TangentWarp, &camera, &field, &lod, &mut cache);
    assert_eq!(moved, before, "the same levels give the same plan after a revision");
    assert!(cache.has_origin_for_test(tile), "a revision of the cut levels drops no origin height");
    assert_eq!(cache.hashes_computed(), hashes, "a revision of the cut levels makes no footprint hash again");
    // The flood grows but the revision does not move: the cached volumes are the old ones (what the revision is for).
    field.flooded.store(true, Ordering::Relaxed);
    let stale = planet_frame::lod::select_nodes_in_view_cached(&TangentWarp, &camera, &field, &lod, &mut cache);
    assert_eq!(stale, before, "without a revision the cache keeps its volumes");
    // The revision moves: the volumes are made again and the plan is the one a fresh cache gives.
    field.revision.store(2, Ordering::Relaxed);
    let kept = planet_frame::lod::select_nodes_in_view_cached(&TangentWarp, &camera, &field, &lod, &mut cache);
    let fresh =
        planet_frame::lod::select_nodes_in_view_cached(&TangentWarp, &camera, &field, &lod, &mut planet_frame::SelectionCache::new());
    assert_eq!(kept, fresh, "incremental equals fresh (CON-28)");
    assert_eq!(uncovered(&camera, &kept).1, 0, "with the flood every pixel that sees the water is in a selected tile");
    assert!(cache.has_origin_for_test(tile), "the origin height survives the flood too");
    assert!(kept.nodes.len() > before.nodes.len(), "the flood keeps more nodes: {} against {}", kept.nodes.len(), before.nodes.len());
}
