//! Tier C, S-GroundTex-4 E2 (spike code on `spike/terrain-overdraw`, never merged): the depth complexity counter of the terrain pass
//! (`TerrainRenderer::depth_complexity`) against its oracles, set in `spikes/terrain-overdraw/results/results.md` before the code:
//! O1 at every pixel the shaded count is at most the rasterized one, and at least 1 where the pixel is covered; the tied count (the
//! fragments at the final depth, added after the spike for REND-089's equal depths) likewise;
//! O2 every node drawn twice in a row doubles the rasterized and the tied count exactly and leaves the shaded count exactly as it was
//! (the second copy fails the reversed-Z `Greater` test at its own depth: the counter applies the pass's depth test);
//! O3 the frame's pixels are the same with and without the counter run after it.

use planet_core::cube::TangentWarp;
use planet_frame::pool::compact_format_pool_with;
use planet_frame::{plan_terrain, scripted_views, LodParams, TerrainPlan, TerrainRequest, TerrainView};
use planet_generators::compact::{compact_tile_field, CompactTile};
use planet_generators::height::Reference;
use planet_render::terrain::DepthComplexity;
use planet_render::{AdapterPolicy, GpuContext, TerrainRenderer};
use planet_streaming::PoolConfig;

const R: f64 = 6_371_000.0;
const SIZE: (u32, u32) = (128, 96);
const CELLS: u32 = 16;
const SEED: u64 = 1;

fn lod() -> LodParams {
    LodParams {
        cells: CELLS,
        viewport_h_px: f64::from(SIZE.1),
        tau_px: 2.5,
        max_level: planet_frame::production_finest_level(CELLS),
        ..LodParams::earth_1080p()
    }
}

fn plan_for(index: usize) -> TerrainPlan {
    let (_, camera) = scripted_views(R, f64::from(SIZE.0) / f64::from(SIZE.1), SEED)[index];
    plan_terrain(&TerrainRequest { camera, size: SIZE, view: TerrainView::Level, lod: lod(), face_mapping: "tangent-v1".into(), seed: 1 })
        .unwrap()
}

fn pool() -> PoolConfig {
    let block_slots = 24 * 24;
    compact_format_pool_with(
        (128 << 20) + 4 * u64::from(block_slots) * planet_generators::compact::slot_bytes(CELLS),
        CELLS,
        block_slots,
        1,
    )
    .unwrap()
}

fn renderer(ctx: &GpuContext, plan: &TerrainPlan) -> TerrainRenderer {
    let mut r = TerrainRenderer::with_pools(ctx, SIZE, CELLS, pool());
    let mut seen = std::collections::HashSet::new();
    for n in &plan.nodes {
        if seen.insert(n.tile) {
            let t: CompactTile = compact_tile_field(&Reference(SEED), &TangentWarp, n.tile, CELLS, R);
            r.upload_tile(ctx, &t).unwrap();
        }
    }
    r
}

// spec: REND-089, TEST-230
#[test]
fn the_depth_complexity_counter_applies_the_pass_depth_test_and_leaves_the_frame_alone() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let mut checked = 0;
    for index in [3usize, 5, 6, 9] {
        let plan = plan_for(index);
        let mut r = renderer(&ctx, &plan);
        r.render(&ctx, &plan, false).unwrap();
        let before = r.read_color(&ctx).rgba;
        let once = r.depth_complexity(&ctx, &plan);
        r.render(&ctx, &plan, false).unwrap();
        assert!(r.read_color(&ctx).rgba == before, "view {index}: O3, the frame after the counter differs");
        // O1
        let covered = once.covered();
        assert!(covered > 0, "view {index}: no terrain in the frame");
        for (k, ((&s, &t), &ras)) in once.shaded.iter().zip(&once.tied).zip(&once.rasterized).enumerate() {
            assert!(s <= ras, "view {index}: O1, pixel {k} shaded {s} over rasterized {ras}");
            assert!(ras == 0 || s >= 1, "view {index}: O1, pixel {k} covered ({ras}) but shaded 0");
            assert!(t <= ras && (ras == 0 || t >= 1), "view {index}: O1, pixel {k} tied {t} outside 1..={ras} (rasterized)");
        }
        // O2: every node twice, consecutively
        let mut twice = plan.clone();
        twice.nodes = plan.nodes.iter().flat_map(|n| [*n, *n]).collect();
        let mut r2 = renderer(&ctx, &twice);
        r2.render(&ctx, &twice, false).unwrap();
        let doubled = r2.depth_complexity(&ctx, &twice);
        let mut bad = 0usize;
        for k in 0..once.shaded.len() {
            let tied_x2 = doubled.tied[k] == 2 * once.tied[k];
            if doubled.rasterized[k] != 2 * once.rasterized[k] || doubled.shaded[k] != once.shaded[k] || !tied_x2 {
                bad += 1;
            }
        }
        assert_eq!(bad, 0, "view {index}: O2, {bad} pixels where the doubled plan is not rasterized x2, tied x2 and shaded x1");
        println!("view {index}: {} nodes; {}", plan.nodes.len(), once.line());
        checked += 1;
    }
    assert_eq!(checked, 4);
}

/// TEST-230's bound on the tied pixels (two or more fragments at the final depth, where the draw order picks the colour), as a share of
/// the covered pixels: the scripted views measured 0 to 1 of about 7,700 on WARP and lavapipe (lead, 2026-12-10, after lavapipe's run
/// 48657386554 showed one such pixel at view 6).
const TIED_SHARE_MAX: f64 = 0.001;

/// TEST-230's comparison of two draw orders of one plan (`a` the tile order, `b` nearest first; frames RGBA8, counts from
/// [`TerrainRenderer::depth_complexity`]): the same rasterized fragments, the same tied counts, tied pixels at most [`TIED_SHARE_MAX`] of
/// the covered ones, and the same bytes at every pixel that is not tied (REND-089). A failure lists the differing pixels (their count, the
/// first 20 with tied counts and final depths in both orders) and writes both frames and their difference to `target/review/draw-order/`
/// (uploaded with CI's review images). Returns the tied and the differing (tied) pixels.
pub(crate) fn check_orders(label: &str, a: &[u8], b: &[u8], ca: &DepthComplexity, cb: &DepthComplexity) -> (usize, usize) {
    assert_eq!(ca.rasterized, cb.rasterized, "{label}: the orders rasterize different fragments");
    let differing: Vec<usize> =
        a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0).enumerate().filter(|(_, (x, y))| x != y).map(|(k, _)| k).collect();
    let untied = differing.iter().filter(|&&k| ca.tied[k] < 2 || cb.tied[k] < 2).count();
    let tied = cb.tied_pixels();
    let share = tied as f64 / cb.covered().max(1) as f64;
    if untied > 0 || ca.tied != cb.tied || share > TIED_SHARE_MAX {
        let first: Vec<String> = differing
            .iter()
            .take(20)
            .map(|&k| {
                let (x, y) = (k as u32 % SIZE.0, k as u32 / SIZE.0);
                format!("({x},{y}) tied {}/{} depth {:e}/{:e}", ca.tied[k], cb.tied[k], ca.depth[k], cb.depth[k])
            })
            .collect();
        panic!(
            "{label}: the orders differ beyond REND-089's equal depths: {} differing pixels, {untied} of them not tied in both orders              (tile order/nearest first): {}; tied pixels {} and {} ({:.3} % of {} covered, at most {} %), tied counts {}; {}",
            differing.len(),
            first.join(", "),
            ca.tied_pixels(),
            tied,
            100.0 * share,
            cb.covered(),
            100.0 * TIED_SHARE_MAX,
            if ca.tied == cb.tied { "equal" } else { "different" },
            save_difference(label, a, b)
        );
    }
    (tied, differing.len())
}

/// Writes the two frames and their difference (differing pixels red) to `target/review/draw-order/`; returns the path.
fn save_difference(label: &str, a: &[u8], b: &[u8]) -> String {
    use planet_testkit::{diff_image, repo_root, write_png, Image, Tolerance};
    let dir = repo_root().join("target/review/draw-order");
    std::fs::create_dir_all(&dir).expect("review dir");
    let (ia, ib) = (Image::new(SIZE.0, SIZE.1, a.to_vec()), Image::new(SIZE.0, SIZE.1, b.to_vec()));
    let path = dir.join(format!("{label}-diff.png"));
    write_png(&path, &diff_image(&ia, &ib, Tolerance::Exact)).expect("diff png");
    write_png(&dir.join(format!("{label}-tile-order.png")), &ia).expect("png");
    write_png(&dir.join(format!("{label}-nearest-first.png")), &ib).expect("png");
    path.display().to_string()
}

/// REND-089's bound on the shaded fragments of a nearest-first plan, per covered pixel (SPIKE-162: 1.01 to 1.03 at the 13 baseline poses).
const NEAREST_FIRST_SHADED_MEAN: f64 = 1.10;

// spec: REND-089, TEST-230
#[test]
fn a_nearest_first_plan_shades_about_one_fragment_a_pixel_and_draws_the_frame_of_the_tile_order() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let views = scripted_views(R, f64::from(SIZE.0) / f64::from(SIZE.1), SEED).len();
    for index in 0..views {
        let plan = plan_for(index);
        let mut tile_order = plan.clone();
        tile_order.nodes.sort_by_key(|n| n.tile);
        let mut r = renderer(&ctx, &plan);
        r.render(&ctx, &plan, false).unwrap();
        let nearest = r.depth_complexity(&ctx, &plan);
        let frame = r.read_color(&ctx).rgba;
        r.render(&ctx, &tile_order, false).unwrap();
        let tiles = r.depth_complexity(&ctx, &tile_order);
        let frame_tiles = r.read_color(&ctx).rgba;
        let (n, t) = (nearest.shaded_stats(), tiles.shaded_stats());
        println!(
            "view {index}: {} nodes; tied pixels {}; nearest first shaded {:.3} p95 {}; tile order shaded {:.3} p95 {}",
            plan.nodes.len(),
            nearest.tied_pixels(),
            n.mean,
            n.p95,
            t.mean,
            t.p95
        );
        check_orders(&format!("view{index}-overdraw"), &frame_tiles, &frame, &tiles, &nearest);
        assert!(
            n.mean <= NEAREST_FIRST_SHADED_MEAN,
            "view {index}: nearest first shades {:.3} fragments a pixel, over {NEAREST_FIRST_SHADED_MEAN}",
            n.mean
        );
        assert!(n.mean <= t.mean, "view {index}: nearest first shades more ({:.3}) than the tile order ({:.3})", n.mean, t.mean);
    }
}
