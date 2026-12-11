//! Tier B, REND-089: the plan's draw order (nearest first by the distance to each node's volume, equal distances by TileId ascending)
//! and the CPU time the order costs the plan builder. The bound is set before the code (TEST-230): ordering 4,096 nodes (over the largest
//! plan of the baseline poses, 2,959 nodes at alpine-30m-midday) takes at most 0.25 ms, the median of 31 runs: about 1.5 % of a 16.6 ms
//! frame. The plan builder sorts on the plan worker (STRM-016); a cover or stale frame sorts its drawn nodes on the frame thread.
//! The sort-time check is a wall-clock check (BUILD-003): ignored here, run alone in release by `cargo xtask perf wallclock` under the
//! readiness gate (on shared CI runners it measured 0.35 ms, the runner's CPU, not the order); the order checks stay tier B.

use planet_core::{Face, TileId};
use planet_frame::{order_front_to_back, plan_terrain, scripted_views, LodParams, TerrainDraw, TerrainRequest, TerrainView};

const SORT_BOUND_MS: f64 = 0.25;
const SORT_NODES: usize = 4_096;

/// A node of a real plan, to copy with another tile (`TerrainDraw` has no default).
fn template() -> TerrainDraw {
    let (_, camera) = scripted_views(6_371_000.0, 4.0 / 3.0, 1)[3];
    let lod = LodParams { cells: 16, viewport_h_px: 96.0, tau_px: 2.5, max_level: 26, ..LodParams::earth_1080p() };
    let req = TerrainRequest { camera, size: (128, 96), view: TerrainView::Level, lod, face_mapping: "tangent-v1".into(), seed: 1 };
    plan_terrain(&req).unwrap().nodes[0]
}

fn node(t: &TerrainDraw, level: u8, x: u32) -> TerrainDraw {
    TerrainDraw { tile: TileId::new(Face(0), level, x, 0).unwrap(), level, ..*t }
}

// spec: REND-089, TEST-230
#[test]
fn the_order_is_by_key_then_tile_id_ascending() {
    let t = template();
    let nodes = vec![node(&t, 5, 1), node(&t, 7, 2), node(&t, 7, 1), node(&t, 6, 3)];
    let keys = [10.0, 0.0, 0.0, 0.0];
    let out = order_front_to_back(nodes, &keys);
    let got: Vec<(u8, u32)> = out.iter().map(|n| (n.level, n.tile.x())).collect();
    // Equal keys (0.0) in TileId order: the coarser tile of a face sorts first (the level is above the path in the id), whatever the input order.
    let mut want: Vec<TerrainDraw> = vec![node(&t, 7, 2), node(&t, 7, 1), node(&t, 6, 3)];
    want.sort_by_key(|n| n.tile);
    let want: Vec<(u8, u32)> = want.iter().map(|n| (n.level, n.tile.x())).chain([(5, 1)]).collect();
    assert_eq!(got, want, "key first, then TileId ascending");
    // Determinism: the same nodes in another input order give the same output.
    let again = order_front_to_back(vec![node(&t, 6, 3), node(&t, 7, 1), node(&t, 5, 1), node(&t, 7, 2)], &[0.0, 0.0, 10.0, 0.0]);
    assert!(again.iter().map(|n| n.tile).eq(out.iter().map(|n| n.tile)), "the order does not depend on the input order");
}

// spec: REND-089, TEST-230
#[test]
#[ignore = "wall clock: cargo xtask perf wallclock"]
fn ordering_a_large_plan_costs_at_most_its_bound() {
    let t = template();
    let base: Vec<TerrainDraw> = (0..SORT_NODES as u32).map(|i| node(&t, 12, i)).collect();
    // Keys from a fixed LCG: a shuffled plan, the sort's worst case of this size.
    let mut s = 0x9e37_79b9_7f4a_7c15u64;
    let keys: Vec<f64> = (0..SORT_NODES)
        .map(|_| {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (s >> 11) as f64 / (1u64 << 53) as f64 * 1.0e6
        })
        .collect();
    let mut times: Vec<f64> = (0..31)
        .map(|_| {
            let nodes = base.clone();
            let t = std::time::Instant::now();
            let out = order_front_to_back(nodes, &keys);
            let ms = t.elapsed().as_secs_f64() * 1000.0;
            assert_eq!(out.len(), SORT_NODES);
            ms
        })
        .collect();
    times.sort_by(f64::total_cmp);
    let median = times[times.len() / 2];
    println!("ordering {SORT_NODES} nodes: median {median:.4} ms (bound {SORT_BOUND_MS} ms), min {:.4}, max {:.4}", times[0], times[30]);
    assert!(median <= SORT_BOUND_MS, "ordering {SORT_NODES} nodes takes {median:.4} ms, over {SORT_BOUND_MS} ms");
}
