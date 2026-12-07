//! TEST-183: the lake rim read. Over a grid of B + L and a lake label per cell, the lowest cell of each lake's rim stands at or above the lake's level (less an epsilon), the spill cells of an
//! overflowing lake excepted; a lowered rim fails with the lake id and the depth below the level.
use planet_cache::lake_rims::{lake_rims, rim_lakes, RimGrid, RimLake, RIM_EPSILON_M};
use planet_generators::bake::hydro::BasinClass;
use planet_generators::bake::lakes::Lake;
use planet_generators::bake::water_mask::NO_LAKE;

const W: usize = 40;
const H: usize = 40;
const PLAIN: f32 = 100.0;
const LEVEL: f64 = 100.0;

/// A plain of 100 m with a square lake of `side` cells at `(x0, y0)`: the lake's cells are `depth` metres under the level and carry its label.
fn lake_on_plain(label: u64, x0: usize, y0: usize, side: usize, depth: f32) -> (Vec<f32>, Vec<u64>) {
    let (mut z, mut label_of) = (vec![PLAIN; W * H], vec![NO_LAKE; W * H]);
    put(&mut z, &mut label_of, label, x0, y0, side, depth);
    (z, label_of)
}

fn put(z: &mut [f32], labels: &mut [u64], label: u64, x0: usize, y0: usize, side: usize, depth: f32) {
    for y in y0..y0 + side {
        for x in x0..x0 + side {
            z[y * W + x] = PLAIN - depth;
            labels[y * W + x] = label;
        }
    }
}

fn grid<'a>(z: &'a [f32], label: &'a [u64]) -> RimGrid<'a> {
    RimGrid { w: W, h: H, z, label, origin: (0, 0), ratio: 4, bowl: &[] }
}

fn plain_lake(id: u64) -> RimLake {
    RimLake { id, level_m: LEVEL, spill: None }
}

// spec: TEST-183
#[test]
fn a_lake_whose_rim_stands_at_its_level_passes_and_the_rim_is_the_ring_of_dry_cells_round_its_water() {
    let (z, label) = lake_on_plain(7, 10, 10, 10, 8.0);
    let r = lake_rims(&grid(&z, &label), &[plain_lake(7)], RIM_EPSILON_M);
    assert_eq!(r.lakes, 1);
    assert_eq!(r.rim_cells, 12 * 12 - 10 * 10, "the 8 neighbours of the water: the ring of a 10 x 10 block is 44 cells");
    assert!(r.violations.is_empty() && r.check().is_ok(), "{:?}", r.violations);
}

// spec: TEST-183
#[test]
fn a_lowered_rim_cell_fails_with_the_lake_id_and_the_depth_below_the_level() {
    let (mut z, label) = lake_on_plain(7, 10, 10, 10, 8.0);
    z[15 * W + 20] = 96.5; // the cell east of the water at row 15
    let r = lake_rims(&grid(&z, &label), &[plain_lake(7)], RIM_EPSILON_M);
    assert_eq!(r.violations.len(), 1, "one entry per lake: its lowest rim cell");
    let v = r.violations[0];
    assert_eq!((v.lake, v.cell), (7, (20, 15)));
    assert!((v.depth_m - 3.5).abs() < 1e-9 && (v.height_m - 96.5).abs() < 1e-9 && v.level_m == LEVEL, "{v:?}");
    let e = r.check().unwrap_err();
    assert!(e.contains("lake 7") && e.contains("3.50 m below") && e.contains("(20, 15)"), "{e}");
}

// spec: TEST-183, GEN-206, GEN-214
#[test]
fn a_dry_cell_in_another_lakes_bowl_is_no_rim_of_the_lake_beside_it_a_dry_cell_in_no_bowl_is() {
    let (mut z, label) = lake_on_plain(7, 10, 10, 10, 8.0);
    z[15 * W + 20] = 96.5; // the cell east of the water at row 15, 3.5 m under lake 7's level
                           // the cell is in lake 9's bowl (a dam cell between a cascade's two lakes): GEN-206 floors cells in no zone only
    let mut bowl = vec![NO_LAKE; W * H];
    bowl[15 * W + 20] = 9;
    let g = RimGrid { bowl: &bowl, ..grid(&z, &label) };
    let r = lake_rims(&g, &[plain_lake(7), plain_lake(9)], RIM_EPSILON_M);
    assert!(r.violations.is_empty(), "{:?}", r.violations);
    assert_eq!((r.other_bowl_cells, r.other_bowl_under), (1, 1), "the dam cell is counted apart: one cell, 3.5 m under lake 7's level");
    assert_eq!(r.rim_cells, 12 * 12 - 10 * 10 - 1, "the dam cell is not counted as lake 7's rim");
    // in lake 7's own bowl, or in none, it is judged
    bowl[15 * W + 20] = 7;
    let r = lake_rims(&RimGrid { bowl: &bowl, ..grid(&z, &label) }, &[plain_lake(7)], RIM_EPSILON_M);
    assert_eq!(r.violations.len(), 1, "a dry cell of the lake's own bowl is judged");
    let r = lake_rims(&grid(&z, &label), &[plain_lake(7)], RIM_EPSILON_M);
    assert_eq!(r.violations.len(), 1, "a cell in no bowl is judged");
}

// spec: TEST-183
#[test]
fn the_lowest_of_several_lowered_cells_is_the_one_reported() {
    let (mut z, label) = lake_on_plain(7, 10, 10, 10, 8.0);
    z[9 * W + 12] = 99.0;
    z[20 * W + 12] = 92.0;
    z[15 * W + 9] = 97.0;
    let r = lake_rims(&grid(&z, &label), &[plain_lake(7)], RIM_EPSILON_M);
    assert_eq!(r.violations.len(), 1);
    assert_eq!((r.violations[0].cell, r.violations[0].depth_m), ((12, 20), 8.0));
}

// spec: TEST-183
#[test]
fn a_rim_within_the_epsilon_below_the_level_passes_and_one_cell_more_fails() {
    let (mut z, label) = lake_on_plain(7, 10, 10, 10, 8.0);
    z[15 * W + 20] = (LEVEL - RIM_EPSILON_M) as f32;
    assert!(lake_rims(&grid(&z, &label), &[plain_lake(7)], RIM_EPSILON_M).check().is_ok(), "exactly the epsilon below is a pass");
    z[15 * W + 20] = (LEVEL - RIM_EPSILON_M - 0.0625) as f32;
    let r = lake_rims(&grid(&z, &label), &[plain_lake(7)], RIM_EPSILON_M);
    assert_eq!(r.violations.len(), 1, "{r:?}");
    assert_eq!(RIM_EPSILON_M, 0.25, "one step of the stored L's 0.25 m grid");
}

// spec: TEST-183
#[test]
fn the_spill_cells_of_an_overflowing_lake_are_excepted_and_any_other_lowered_cell_is_not() {
    let (mut z, label) = lake_on_plain(7, 10, 10, 10, 8.0);
    // The spill is the H1 cell (5, 3): the L cells 20..24 by 12..16 (ratio 4); the cell east of the water at row 13 lies in it.
    z[13 * W + 20] = 90.0;
    let overflowing = RimLake { id: 7, level_m: LEVEL, spill: Some((5, 3)) };
    let r = lake_rims(&grid(&z, &label), &[overflowing], RIM_EPSILON_M);
    assert!(r.violations.is_empty() && r.exempt_cells > 0, "the spill cell is not judged: {r:?}");
    assert_eq!(r.rim_cells, 44, "an excepted cell is still a rim cell, counted");
    // The same lowered cell with no spill, or a spill elsewhere, fails.
    assert_eq!(lake_rims(&grid(&z, &label), &[plain_lake(7)], RIM_EPSILON_M).violations.len(), 1);
    let elsewhere = RimLake { id: 7, level_m: LEVEL, spill: Some((2, 2)) };
    assert_eq!(lake_rims(&grid(&z, &label), &[elsewhere], RIM_EPSILON_M).violations.len(), 1);
    // A lowered cell outside the spill's H1 cell still fails on a lake that has a spill.
    z[18 * W + 20] = 90.0;
    let r = lake_rims(&grid(&z, &label), &[overflowing], RIM_EPSILON_M);
    assert_eq!((r.violations.len(), r.violations[0].cell), (1, (20, 18)), "{r:?}");
}

// spec: TEST-183
#[test]
fn the_spill_of_the_producer_is_an_h1_cell_only_for_a_lake_that_overflows() {
    let lake = |id: u64, overflows: bool| Lake {
        id,
        floor_id: 1,
        spill_id: (7u64 << 32) | 5,
        floor_m: 90.0,
        spill_m: 100.0,
        level_m: 100.0,
        class: BasinClass::Lake,
        overflows,
        wet: true,
        area_m2: 1.0,
        cells: 4,
        q_in: 1.0,
        q_out: 0.0,
        tiles: Vec::new(),
    };
    let r = rim_lakes(&[lake(1, true), lake(2, false)], 64);
    assert_eq!(r, vec![RimLake { id: 1, level_m: 100.0, spill: Some((5, 7)) }, RimLake { id: 2, level_m: 100.0, spill: None }]);
}

// spec: TEST-211
#[test]
fn the_rim_lakes_read_the_spill_cell_of_a_compact_id_as_the_row_modulo_the_face() {
    let mut l = Lake {
        id: 1,
        floor_id: 1,
        spill_id: ((2u64 * 64 + 7) << 32) | 5,
        floor_m: 90.0,
        spill_m: 100.0,
        level_m: 100.0,
        class: BasinClass::Lake,
        overflows: true,
        wet: true,
        area_m2: 1.0,
        cells: 4,
        q_in: 1.0,
        q_out: 0.0,
        tiles: Vec::new(),
    };
    assert_eq!(rim_lakes(std::slice::from_ref(&l), 64)[0].spill, Some((5, 7)), "face 2 of the compact grid");
    l.spill_id = (7u64 << 32) | 5;
    assert_eq!(rim_lakes(&[l], 64)[0].spill, Some((5, 7)), "the plane grid");
}

// spec: TEST-183
#[test]
fn each_lake_is_judged_against_its_own_level_and_a_cell_between_two_lakes_is_a_rim_of_both() {
    let (mut z, mut label) = lake_on_plain(1, 5, 5, 6, 5.0);
    put(&mut z, &mut label, 2, 12, 5, 6, 5.0);
    // Column 11 lies between them, one cell from each lake. Lake 2's level is 98: 98.5 is above it, under lake 1's.
    for y in 4..12 {
        z[y * W + 11] = 98.5;
    }
    let lakes = [plain_lake(1), RimLake { id: 2, level_m: 98.0, spill: None }];
    let r = lake_rims(&grid(&z, &label), &lakes, RIM_EPSILON_M);
    assert_eq!(r.violations.iter().map(|v| (v.lake, v.depth_m)).collect::<Vec<_>>(), vec![(1, 1.5)], "{r:?}");
    assert_eq!(r.lakes, 2);
}

// spec: TEST-183
#[test]
fn a_cell_without_a_height_is_not_read_and_a_label_of_no_known_lake_is_an_error() {
    let (mut z, label) = lake_on_plain(7, 10, 10, 10, 8.0);
    z[15 * W + 20] = f32::NAN;
    let r = lake_rims(&grid(&z, &label), &[plain_lake(7)], RIM_EPSILON_M);
    assert_eq!((r.unread_cells, r.violations.len()), (1, 0), "{r:?}");
    let r = lake_rims(&grid(&z, &label), &[plain_lake(8)], RIM_EPSILON_M);
    assert_eq!(r.unknown, vec![7]);
    assert!(r.check().unwrap_err().contains("lake 7"), "a lake the table does not list is named");
}

// spec: TEST-183
#[test]
fn water_at_the_edge_of_the_grid_has_no_rim_there_and_the_window_origin_names_the_cell() {
    let (z, mut label) = lake_on_plain(7, 0, 0, 5, 8.0);
    let r = lake_rims(&grid(&z, &label), &[plain_lake(7)], RIM_EPSILON_M);
    assert_eq!(r.rim_cells, 6 * 6 - 5 * 5, "only the cells inside the grid");
    label.iter_mut().for_each(|l| *l = NO_LAKE);
    assert_eq!(lake_rims(&grid(&z, &label), &[plain_lake(7)], RIM_EPSILON_M).lakes, 0, "no water: no rim, no lake read");
    // A violation's cell is in the face's cells: the window's origin is added.
    let (mut z, label) = lake_on_plain(7, 10, 10, 10, 8.0);
    z[15 * W + 20] = 90.0;
    let g = RimGrid { origin: (1000, 2000), ..grid(&z, &label) };
    assert_eq!(lake_rims(&g, &[plain_lake(7)], RIM_EPSILON_M).violations[0].cell, (1020, 2015));
}

// spec: TEST-183
#[test]
fn the_read_is_the_same_whatever_the_order_of_the_lake_table() {
    let (mut z, mut label) = lake_on_plain(9, 5, 5, 6, 5.0);
    put(&mut z, &mut label, 3, 25, 25, 6, 5.0);
    z[8 * W + 11] = 90.0;
    z[24 * W + 24] = 80.0;
    let a = lake_rims(&grid(&z, &label), &[plain_lake(3), plain_lake(9)], RIM_EPSILON_M);
    let b = lake_rims(&grid(&z, &label), &[plain_lake(9), plain_lake(3)], RIM_EPSILON_M);
    assert_eq!(a, b);
    assert_eq!(a.violations.iter().map(|v| v.lake).collect::<Vec<_>>(), vec![3, 9], "by lake id");
}

/// The writer's fixture bakes one lake (level 450 m) whose water block sits on land of 300 to 400 m: the lake floats on a hill, which is the defect the read is for. K7 floors its rim above the level (GEN-206), so a
/// bake that does not floor is the commit the read has to fail.
// spec: TEST-183
#[test]
fn a_baked_commit_whose_lake_floats_on_a_hill_fails_with_the_lake_id_and_the_depth_below_its_level() {
    use crate::l_writer::{bake_unfloored as bake, base, lake, lakes, spec, tiles, world, Dir, Feed};
    use planet_cache::lake_read::CommitLakes;
    use planet_cache::lake_rims::commit_rims;
    use planet_cache::pack::TileStore;
    use planet_core::Face;
    use std::sync::Arc;
    let d = Dir::new("lake-rims-commit");
    let w = world();
    let c = bake(&d, &w, spec(7), &Feed(true), &lakes(), 2).expect("the bake");
    let store = Arc::new(TileStore::open(d.path(), w.params()).unwrap());
    let l = CommitLakes::new(store, Arc::new(w), c, 4).expect("the lakes of the commit");
    let r = commit_rims(&l, &base, Face(2), &tiles(), 8).expect("the read");
    assert!(r.lakes == 1 && r.rim_cells > 0 && r.unknown.is_empty(), "{r:?}");
    assert_eq!(r.violations.len(), 1, "{r:?}");
    let v = r.violations[0];
    assert_eq!(v.lake, lake().id);
    // The surface is 300 + 100 z with z a direction component of about -1 to 1 near the lake, plus K7's change: the whole rim is far under the level.
    assert!(v.level_m == 450.0 && v.depth_m > 100.0 && v.depth_m < 400.0 && v.under_cells == v.judged_cells, "{v:?}");
    assert_eq!(r.under_on_channel(), 0, "a commit with no channel graph has no cell on a channel");
    let e = r.check().unwrap_err();
    assert!(e.contains(&format!("lake {}", lake().id)), "{e}");
}

// spec: TEST-183
#[test]
fn a_tile_the_commit_lacks_inside_the_box_reads_as_no_height_and_no_water() {
    use crate::l_writer::{bake_tiles_unfloored, base, lakes, spec, tiles, world, Dir, Feed};
    use planet_cache::lake_read::CommitLakes;
    use planet_cache::lake_rims::commit_rims;
    use planet_cache::pack::TileStore;
    use planet_core::Face;
    use std::sync::Arc;
    // The lake lies in tile (3, 3); the commit holds eight of the nine tiles, without (2, 2), and the read is given all nine (a bake without floors: the rim under the level is what the two reads compare).
    let (d, w) = (Dir::new("lake-rims-missing"), world());
    let held: Vec<_> = tiles().into_iter().filter(|t| (t.ti, t.tj) != (2, 2)).collect();
    let c = bake_tiles_unfloored(&d, &w, spec(7), &Feed(true), &lakes(), 2, &held).expect("the bake");
    let store = Arc::new(TileStore::open(d.path(), w.params()).unwrap());
    let l = CommitLakes::new(store, Arc::new(w), c, 4).expect("the lakes of the commit");
    let missing = commit_rims(&l, &base, Face(2), &tiles(), 8).expect("the read of nine tiles");
    let eight = commit_rims(&l, &base, Face(2), &held, 8).expect("the read of eight tiles");
    assert_eq!(missing, eight, "the absent tile adds nothing to the read");
    assert!(missing.lakes == 1 && missing.violations.len() == 1, "{missing:?}");
}

fn channel(points: &[(f64, f64)], q: f64) -> planet_generators::bake::k7::Channel {
    planet_generators::bake::k7::Channel {
        points: points.to_vec(),
        levels: vec![0.0; points.len()],
        q: vec![q; points.len()],
        q_unit: planet_generators::bake::k7::QUnit::Discharge,
    }
}

// spec: TEST-183
#[test]
fn the_cells_under_the_level_on_a_channel_are_split_off_and_the_bar_is_not_moved() {
    use planet_cache::lake_rims::{lake_rims_with, ChannelReach};
    use planet_generators::bake::k7::WidthLaw;
    let (mut z, label) = lake_on_plain(7, 10, 10, 10, 8.0);
    // A river runs east from the lake along row 15; the cell at its mouth and the one beside it lie on it, the cell three rows up does not.
    z[15 * W + 20] = 90.0;
    z[14 * W + 20] = 91.0;
    z[12 * W + 20] = 92.0;
    let reach = ChannelReach::new(&[channel(&[(19.0, 15.0), (30.0, 15.0)], 1.0)], &WidthLaw::STANDARD, 100.0);
    let on = |x: i64, y: i64| reach.near(x as f64, y as f64);
    let g = grid(&z, &label);
    let r = lake_rims_with(&g, &[plain_lake(7)], RIM_EPSILON_M, Some(&on));
    let v = r.violations[0];
    assert_eq!((v.under_cells, v.under_on_channel), (3, 2), "{v:?}");
    assert_eq!(r.under_on_channel(), 2);
    // The bar reads all cells under: the plain read, and the read with a predicate, report the same lowest cell and the same count.
    let plain = lake_rims(&g, &[plain_lake(7)], RIM_EPSILON_M);
    assert_eq!(plain.violations[0].under_on_channel, 0, "no channels given: nothing is split off");
    assert_eq!((plain.violations[0].cell, plain.violations[0].under_cells), (v.cell, v.under_cells));
    assert_eq!((plain.lakes, plain.rim_cells, plain.margin_m), (r.lakes, r.rim_cells, r.margin_m));
}

// spec: TEST-183
#[test]
fn a_channel_reaches_a_cell_within_one_cell_and_half_its_trench_width_and_a_bigger_river_reaches_further() {
    use planet_cache::lake_rims::ChannelReach;
    use planet_generators::bake::k7::WidthLaw;
    let small = ChannelReach::new(&[channel(&[(10.0, 10.0), (20.0, 10.0)], 1.0)], &WidthLaw::STANDARD, 100.0);
    let big = ChannelReach::new(&[channel(&[(10.0, 10.0), (20.0, 10.0)], 10_000.0)], &WidthLaw::STANDARD, 100.0);
    // 1 m3/s is 7.2 m wide, under the one-cell floor: the reach is 1 + 0.5 cell. 10,000 m3/s is 720 m, 7.2 cells: 1 + 3.6.
    assert!(small.near(15.0, 11.4) && !small.near(15.0, 11.6), "a small river reaches 1.5 cells");
    assert!(big.near(15.0, 14.5) && !big.near(15.0, 14.7), "a big river reaches 4.6 cells");
    assert!(small.near(9.0, 10.0) && !small.near(8.0, 10.0), "past the end of the line the reach is a disc");
    assert!(!small.near(15.0, 200.0), "far away is not on it");
    let point = ChannelReach::new(&[channel(&[(50.0, 50.0)], 1.0)], &WidthLaw::STANDARD, 100.0);
    assert!(point.near(50.5, 50.5) && !point.near(53.0, 50.0));
}

/// The same fixture baked with K7's rim floors (GEN-206): the lake of 450 m over land of 300 to 400 m has its rim lifted above the level, so the read passes with a margin of at least 0.25 m, and no cell of the lake's zone
/// is lifted (the wet cells are under the level, the bowl's flat-dry cells are few).
// spec: TEST-183, GEN-206, TEST-190
#[test]
fn a_baked_commit_with_rim_floors_has_no_rim_under_its_level_and_the_zone_is_not_lifted() {
    use crate::l_writer::{bake, base, lake, lakes_with_bowl, spec, tiles, world, Dir, Feed};
    use planet_cache::lake_read::CommitLakes;
    use planet_cache::lake_rims::commit_rims;
    use planet_cache::pack::TileStore;
    use planet_core::Face;
    use std::sync::Arc;
    let d = Dir::new("lake-rims-floored");
    let w = world();
    let c = bake(&d, &w, spec(7), &Feed(true), &lakes_with_bowl(), 2).expect("the bake");
    let store = Arc::new(TileStore::open(d.path(), w.params()).unwrap());
    let l = CommitLakes::new(store, Arc::new(w), c, 4).expect("the lakes of the commit");
    let r = commit_rims(&l, &base, Face(2), &tiles(), 8).expect("the read");
    assert!(r.lakes == 1 && r.rim_cells > 0 && r.unknown.is_empty(), "{r:?}");
    assert!(r.violations.is_empty(), "no rim cell is under its level with the floors: {r:?}");
    assert!(
        r.margin_m.is_some_and(|m| m > RIM_EPSILON_M),
        "the tightest rim stands more than 0.25 m above the level (GEN-206): {:?}",
        r.margin_m
    );
    r.check().expect("the read passes");
    assert_eq!(r.flat_rim_cells, 0, "the floored rim is above the flat band: {r:?}");
    // the lake's own level is the fixture's
    assert_eq!(lake().level_m, 450.0);
}
