//! TEST-199: the lake hole read (GEN-209). Over a grid of B + L, a wet label and a bowl label per cell, a cell under a lake's level that is in no bowl and joined to the lake's wet cells through cells under the level
//! (8 neighbours, none of another lake's mask) is a hole; the read counts the holes farther than the fill's reach and the cells joined through a corner only, and a pocket no path joins to the water is none.
use planet_cache::lake_holes::{lake_holes, HoleGrid};
use planet_cache::lake_rims::RimLake;
use planet_generators::bake::water_mask::NO_LAKE;

const W: usize = 40;
const LEVEL: f64 = 100.0;

fn lake(id: u64) -> RimLake {
    RimLake { id, level_m: LEVEL, spill: None }
}

/// A grid of dry ground at 130 m with lake 7's water over the block 10..14 x 10..14 (90 m, wet, in the bowl).
fn fixture() -> (Vec<f64>, Vec<u64>, Vec<u64>) {
    let (mut z, mut wet, mut bowl) = (vec![130.0f64; W * W], vec![NO_LAKE; W * W], vec![NO_LAKE; W * W]);
    for y in 10..14 {
        for x in 10..14 {
            z[y * W + x] = 90.0;
            wet[y * W + x] = 7;
            bowl[y * W + x] = 7;
        }
    }
    (z, wet, bowl)
}

fn read(z: &[f64], wet: &[u64], bowl: &[u64], reach: usize, lakes: &[RimLake]) -> planet_cache::lake_holes::HoleReport {
    lake_holes(&HoleGrid { w: W, h: W, z, wet, bowl, origin: (100, 200), reach, land: &[], spill: &[], ratio: 0 }, lakes)
}

// spec: GEN-209, TEST-199
#[test]
fn a_cell_under_the_level_joined_to_the_water_and_in_no_bowl_is_a_hole_with_the_lake_and_the_first_cell_named() {
    let (mut z, wet, bowl) = fixture();
    // a bay of three cells east of the water, under the level, in no bowl
    for x in 14..17 {
        z[12 * W + x] = 95.0;
    }
    let r = read(&z, &wet, &bowl, 64, &[lake(7)]);
    assert_eq!(r.hole_cells, 3, "{r:?}");
    assert_eq!((r.beyond_reach, r.diagonal_only, r.unknown_cells), (0, 0, 0), "{r:?}");
    assert_eq!(r.by_lake, vec![(7, 3)]);
    assert_eq!(r.first, vec![(7, (100 + 14, 200 + 12))], "the first cell in the face's local cells");
    let e = r.check().unwrap_err();
    assert!(e.contains("lake 7") && e.contains("3 hole cells"), "{e}");
    // the same cells in the bowl are no holes
    let mut filled = bowl.clone();
    for x in 14..17 {
        filled[12 * W + x] = 7;
    }
    let r = read(&z, &wet, &filled, 64, &[lake(7)]);
    assert_eq!(r.hole_cells, 0, "{r:?}");
    r.check().expect("no holes");
}

// spec: GEN-209, TEST-199
#[test]
fn a_hole_farther_than_the_fills_reach_is_counted_apart_and_does_not_fail_the_check() {
    let (mut z, wet, bowl) = fixture();
    for x in 14..17 {
        z[12 * W + x] = 95.0;
    }
    let r = read(&z, &wet, &bowl, 2, &[lake(7)]);
    assert_eq!((r.hole_cells, r.beyond_reach, r.within_reach()), (3, 1, 2), "the third cell is three steps from the water: {r:?}");
    assert!(r.check().is_err(), "two cells within the reach fail the check");
    let r = read(&z, &wet, &bowl, 0, &[lake(7)]);
    assert_eq!((r.hole_cells, r.beyond_reach), (3, 3), "{r:?}");
    r.check().expect("only holes the fill cannot take: reported, not failed");
}

// spec: GEN-209, TEST-199
#[test]
fn a_pocket_no_path_joins_to_the_water_and_a_cell_above_the_level_are_no_holes_and_a_corner_join_is_one_reported_apart() {
    let (mut z, wet, bowl) = fixture();
    // an open pocket under the level near the water (9 cells away): no path, open ground round it
    for y in 22..25 {
        for x in 22..25 {
            z[y * W + x] = 90.0;
        }
    }
    // a cell beside the water at the level: not under it
    z[12 * W + 14] = LEVEL;
    let r = read(&z, &wet, &bowl, 64, &[lake(7)]);
    assert_eq!(r.hole_cells, 0, "{r:?}");
    assert_eq!((r.pockets_inside, r.pockets_outside), (0, 9), "the open pocket is outside: {r:?}");
    r.check().expect("a pocket outside stays dry");
    // a cell under the level joined to the water through a corner only (the water's corner is (13, 13)): a hole, reported apart
    z[14 * W + 14] = 90.0;
    let r = read(&z, &wet, &bowl, 64, &[lake(7)]);
    assert_eq!((r.hole_cells, r.diagonal_only), (1, 1), "{r:?}");
    assert!(r.check().is_err(), "a corner join is a hole");
}

// spec: GEN-209, TEST-199
#[test]
fn a_pocket_a_ring_of_the_lakes_bowl_closes_round_is_inside_and_fails_the_check() {
    let (mut z, wet, mut bowl) = fixture();
    // a 3 x 3 pocket under the level at (30..33, 30..33) with the lake's bowl (dry shore, above the level) round it: held off the water by the ring alone
    for y in 29..34 {
        for x in 29..34 {
            bowl[y * W + x] = 7;
        }
    }
    for y in 30..33 {
        for x in 30..33 {
            z[y * W + x] = 90.0;
            bowl[y * W + x] = NO_LAKE;
        }
    }
    let r = read(&z, &wet, &bowl, 64, &[lake(7)]);
    assert_eq!((r.hole_cells, r.pockets_inside, r.pockets_outside), (0, 9, 0), "{r:?}");
    let e = r.check().unwrap_err();
    assert!(e.contains("9 cells under a level in pockets"), "{e}");
}

// spec: GEN-209, TEST-199
#[test]
fn another_lakes_mask_blocks_the_path_a_label_no_table_holds_is_counted_and_a_second_read_is_the_same() {
    let (mut z, wet, mut bowl) = fixture();
    for x in 14..17 {
        z[12 * W + x] = 95.0;
    }
    // lake 9's bowl at the first cell of the bay: the path of lake 7 is cut there
    bowl[12 * W + 14] = 9;
    let r = read(&z, &wet, &bowl, 64, &[lake(7), lake(9)]);
    assert_eq!(r.hole_cells, 0, "the bay lies behind another lake's mask: {r:?}");
    let r = read(&z, &wet, &bowl, 64, &[lake(7)]);
    assert!(r.unknown_cells > 0, "label 9 is in no lake of the table: {r:?}");
    let (a, b) = (read(&z, &wet, &bowl, 64, &[lake(7), lake(9)]), read(&z, &wet, &bowl, 64, &[lake(9), lake(7)]));
    assert_eq!(a, b, "the order of the table does not matter");
}

// spec: GEN-209, TEST-199
#[test]
fn a_cell_two_lakes_floods_reach_belongs_to_the_lower_id_and_counts_once() {
    let (mut z, mut wet, mut bowl) = fixture();
    // lake 3's water on the other side of a one-cell bay
    for y in 10..14 {
        for x in 16..20 {
            z[y * W + x] = 90.0;
            wet[y * W + x] = 3;
            bowl[y * W + x] = 3;
        }
    }
    for y in 10..14 {
        z[y * W + 14] = 95.0;
        z[y * W + 15] = 95.0;
    }
    let r = read(&z, &wet, &bowl, 64, &[lake(7), lake(3)]);
    assert_eq!(r.hole_cells, 8, "two columns of four cells, once each: {r:?}");
    assert_eq!(r.by_lake, vec![(3, 8)], "the lower id takes cells both reach: {r:?}");
}

// spec: GEN-209, TEST-199
#[test]
fn a_closed_pocket_is_judged_against_the_level_of_the_lake_that_closes_it_not_a_higher_lake_nearby() {
    let (mut z, wet, mut bowl) = fixture();
    // a 3 x 3 piece of unmasked ground (cells 19..22 x 19..22) ringed by lake 7's bowl (the block 17..24 x 17..24, 130 m)
    for y in 17..24 {
        for x in 17..24 {
            bowl[y * W + x] = 7;
            z[y * W + x] = 130.0;
        }
    }
    for y in 19..22 {
        for x in 19..22 {
            bowl[y * W + x] = NO_LAKE;
        }
    }
    // lake 3 (level 120) has a bowl cell within 16 cells of the piece
    bowl[18 * W + 30] = 3;
    z[18 * W + 30] = 130.0;
    let high = RimLake { id: 3, level_m: 120.0, spill: None };
    let set = |h: f64, z: &mut Vec<f64>| {
        for y in 19..22 {
            for x in 19..22 {
                z[y * W + x] = h;
            }
        }
    };
    set(110.0, &mut z);
    let r = read(&z, &wet, &bowl, 64, &[lake(7), high]);
    assert_eq!(
        r.pockets_inside, 0,
        "110 m is under lake 3's level 120 m but above the closing lake 7's 100 m: the pocket stays dry and is no finding: {r:?}"
    );
    set(95.0, &mut z);
    let r = read(&z, &wet, &bowl, 64, &[lake(7), high]);
    assert_eq!(r.pockets_inside, 9, "95 m is under the closing lake's level: nine cells the bake should have taken: {r:?}");
}

fn read_with(
    z: &[f64],
    wet: &[u64],
    bowl: &[u64],
    land: &[bool],
    spill: &[(u64, (i64, i64))],
    lakes: &[RimLake],
) -> planet_cache::lake_holes::HoleReport {
    lake_holes(&HoleGrid { w: W, h: W, z, wet, bowl, origin: (0, 0), reach: 64, land, spill, ratio: 8 }, lakes)
}

// spec: GEN-214, TEST-199
#[test]
fn the_census_does_not_walk_into_the_sea_or_the_lakes_spill_cell_and_counts_a_step_and_the_edge() {
    let (mut z, wet, bowl) = fixture();
    // a corridor under the level east of the water: x 14..30 on rows 11..13
    for x in 14..30 {
        for y in 11..13 {
            z[y * W + x] = 95.0;
        }
    }
    let all = read_with(&z, &wet, &bowl, &[], &[], &[lake(7)]);
    assert_eq!(all.hole_cells, 32, "with no guard the corridor is all holes: {all:?}");
    // the sea: the cells x >= 20 have B at or under the sea level
    let land: Vec<bool> = (0..W * W).map(|c| c % W < 20).collect();
    let sea = read_with(&z, &wet, &bowl, &land, &[], &[lake(7)]);
    assert_eq!(sea.hole_cells, 12, "the flood stops at the first cell whose B is at the sea: {sea:?}");
    // the spill H1 cell: cells 16..24 x 8..16 (H1 cell (2, 1)) of the lake, 8 local cells to an H1 cell
    let spilled = read_with(&z, &wet, &bowl, &[], &[(7, (2, 1))], &[lake(7)]);
    assert_eq!(spilled.hole_cells, 4, "the flood stops at the spill cell (x 16..24): the cells x 14 and 15 on two rows: {spilled:?}");
    // the sea step: the water of lake 7 beside a sea cell at x 9 (B at the sea, no mask)
    let mut land = vec![true; W * W];
    land[11 * W + 9] = false;
    let beside = read_with(&z, &wet, &bowl, &land, &[], &[lake(7)]);
    assert_eq!(
        beside.sea_step_cells, 3,
        "the wet cells (10, 10), (10, 11), (10, 12 is dry: not wet): three wet cells touch the sea cell: {beside:?}"
    );
    // the region edge: a wet cell with a neighbour of no height
    let mut z2 = z.clone();
    z2[11 * W + 9] = f64::NAN;
    let edge = read_with(&z2, &wet, &bowl, &[], &[], &[lake(7)]);
    assert_eq!(edge.edge_cells, 3, "{edge:?}");
}

// spec: GEN-214, TEST-199
#[test]
fn two_lakes_side_by_side_at_levels_more_than_a_quarter_metre_apart_are_a_step() {
    let (mut z, mut wet, mut bowl) = fixture();
    // lake 3 (level 100) wet beside lake 7's water: the block 14..18 x 10..14, wet and in its bowl
    for y in 10..14 {
        for x in 14..18 {
            z[y * W + x] = 90.0;
            wet[y * W + x] = 3;
            bowl[y * W + x] = 3;
        }
    }
    let same = read_with(&z, &wet, &bowl, &[], &[], &[lake(7), lake(3)]);
    assert_eq!(same.lake_step_cells, 0, "equal levels are no step: {same:?}");
    let high = RimLake { id: 3, level_m: LEVEL + 1.0, spill: None };
    let step = read_with(&z, &wet, &bowl, &[], &[], &[lake(7), high]);
    assert_eq!(step.lake_step_cells, 8, "the cells of the two touching columns, four on each side: {step:?}");
}
