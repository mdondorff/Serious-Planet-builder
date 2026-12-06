//! Tier A, GEN-167 and TEST-185: the bowl of a lake in the water section of a tile of L. The bowl is every cell whose H1 parent is a water cell, a ring cell or a basin cell of the lake (the bowl, to its
//! spill rim), whatever the surface does there; the wet cells stay the mask of the bake (GEN-167) and lie inside it.

use planet_generators::bake::water_mask::{
    decode, decode_with_bowl, encode, encode_with_bowl, lake_bowl, lake_bowl_shore, lake_mask, Status, Window, MAX_LAKES_PER_TILE, NO_LAKE,
};

const LEVEL: f64 = 100.0;
const LAKE: u64 = 7;
const OTHER: u64 = 9;
const RATIO: i64 = 8;
const N: usize = 160;
const HALO: usize = 64;

/// H1 cells: the water is the block 6..10 x 6..10 of lake 7, its ring the cells round it (not the east column), its bowl (basin cells above the level, up to the sill) the block 4..14 x 4..14 less
/// those; lake 9 has water at 15..17 x 15..17 and nothing else.
fn status(i: i64, j: i64) -> Status {
    if (6..10).contains(&i) && (6..10).contains(&j) {
        Status::Water(LAKE)
    } else if (5..=10).contains(&i) && (5..=10).contains(&j) && i != 10 {
        Status::Ring(LAKE)
    } else if (4..14).contains(&i) && (4..14).contains(&j) {
        Status::Bowl(LAKE)
    } else if (15..17).contains(&i) && (15..17).contains(&j) {
        Status::Water(OTHER)
    } else {
        Status::Dry
    }
}

fn level(_: u64) -> f64 {
    LEVEL
}

/// The surface: 95 m (under the level) over the water block and 130 m elsewhere (a hillside in the bowl).
fn zl(x: i64, y: i64) -> f64 {
    if (48..80).contains(&x) && (48..80).contains(&y) {
        95.0
    } else {
        130.0
    }
}

fn tile(ci: i64, cj: i64, core: usize) -> (Vec<u64>, Vec<u64>) {
    tile_on(&zl, ci, cj, core)
}

fn tile_on(surface: &dyn Fn(i64, i64) -> f64, ci: i64, cj: i64, core: usize) -> (Vec<u64>, Vec<u64>) {
    tile_with_halo(surface, HALO, ci, cj, core)
}

fn tile_with_halo(surface: &dyn Fn(i64, i64) -> f64, halo: usize, ci: i64, cj: i64, core: usize) -> (Vec<u64>, Vec<u64>) {
    let w = core + 2 * halo;
    let origin = (ci - halo as i64, cj - halo as i64);
    let z: Vec<f64> = (0..w * w).map(|k| surface(origin.0 + (k % w) as i64, origin.1 + (k / w) as i64)).collect();
    let win = Window { zl: &z, w, origin, ratio: RATIO };
    (lake_mask(&win, halo, core, &status, &level), lake_bowl(&win, halo, core, &status, &level))
}

// spec: GEN-167, TEST-185
#[test]
fn the_bowl_is_the_footprint_of_the_lakes_h1_cells_and_holds_the_wet_cells_and_the_dry_ones_above_the_level() {
    let (wet, bowl) = tile(0, 0, N);
    let at = |m: &[u64], x: usize, y: usize| m[y * N + x];
    // The water block, its ring, the basin cells above the level: the lake's bowl; outside it, no label.
    assert_eq!(at(&bowl, 56, 56), LAKE);
    assert_eq!(at(&bowl, 41, 56), LAKE, "a ring cell");
    assert_eq!(at(&bowl, 100, 100), LAKE, "a basin cell above the level, in the bowl and dry in the mask");
    assert_eq!(at(&wet, 100, 100), NO_LAKE);
    assert_eq!(at(&bowl, 125, 125), OTHER);
    assert_eq!(at(&bowl, 20, 20), NO_LAKE, "a cell outside every lake's H1 cells has no label");
    assert_eq!(at(&bowl, 140, 40), NO_LAKE);
    // The bowl is bounded by the lake's own label: no cell of the other lake's blocks carries lake 7, and the wet cells lie inside the bowl with the same label.
    let mut wet_cells = 0;
    for k in 0..N * N {
        if wet[k] != NO_LAKE {
            wet_cells += 1;
            assert_eq!(bowl[k], wet[k], "a wet cell is in its own lake's bowl (cell {k})");
        }
    }
    assert!(wet_cells > 0 && bowl.iter().filter(|&&b| b != NO_LAKE).count() > 4 * wet_cells, "the bowl is much larger than the water");
    // A cell the surface lowers anywhere in the bowl is still in it, and nowhere else is.
    for (x, y) in [(70, 70), (100, 60), (110, 110)] {
        assert_eq!(at(&bowl, x, y), LAKE);
    }
}

// spec: GEN-167, TEST-185, CON-14
#[test]
fn the_bowl_of_every_tile_of_a_partition_is_the_whole_grids_bowl() {
    let (_, whole) = tile(0, 0, N);
    let core = 40;
    for tj in 0..N / core {
        for ti in 0..N / core {
            let (_, b) = tile((ti * core) as i64, (tj * core) as i64, core);
            for y in 0..core {
                for x in 0..core {
                    assert_eq!(b[y * core + x], whole[(tj * core + y) * N + ti * core + x], "tile ({ti}, {tj}) cell ({x}, {y})");
                }
            }
        }
    }
}

// spec: GEN-167, TEST-185
#[test]
fn the_section_with_a_bowl_round_trips_and_a_section_without_one_reads_the_bowl_as_the_water() {
    let core = 80;
    let (wet, bowl) = tile(32, 32, core);
    let b = encode_with_bowl(&wet, &bowl, core).expect("encodes");
    let (w2, b2) = decode_with_bowl(&b, core).expect("decodes");
    assert_eq!((w2, b2), (wet.clone(), bowl.clone()));
    // A tile whose bowl is its water has the form of the water-only section, which the old decode reads.
    let plain = encode(&wet, core).unwrap();
    assert_eq!(encode_with_bowl(&wet, &wet, core).unwrap(), plain);
    assert_eq!(decode_with_bowl(&plain, core).unwrap(), (wet.clone(), wet.clone()));
    assert_eq!(decode(&plain, core).unwrap(), wet);
    // A tile with bowl cells and no wet cell has a section (the bowl is read where the water may come).
    let (wet_none, bowl_only) = (vec![NO_LAKE; core * core], tile(96, 96, core).1);
    assert!(bowl_only.iter().any(|&b| b != NO_LAKE));
    let only = encode_with_bowl(&wet_none, &bowl_only, core).unwrap();
    assert!(!only.is_empty());
    let (w3, b3) = decode_with_bowl(&only, core).unwrap();
    assert!(w3.iter().all(|&l| l == NO_LAKE) && b3 == bowl_only);
    // A tile with neither has an empty section.
    assert!(encode_with_bowl(&wet_none, &wet_none, core).unwrap().is_empty());
    assert_eq!(decode_with_bowl(&[], core).unwrap(), (wet_none.clone(), wet_none));
}

// spec: GEN-167, TEST-185
#[test]
fn a_section_with_a_bowl_that_does_not_hold_the_water_or_is_not_canonical_is_refused() {
    let core = 80;
    let (wet, bowl) = tile(32, 32, core);
    // A wet cell outside the bowl, or in another lake's, is a writer's bug and is refused when encoding.
    let mut no_bowl = bowl.clone();
    let k = wet.iter().position(|&l| l != NO_LAKE).unwrap();
    no_bowl[k] = NO_LAKE;
    assert!(encode_with_bowl(&wet, &no_bowl, core).unwrap_err().0.contains("bowl"), "a wet cell outside its bowl");
    let b = encode_with_bowl(&wet, &bowl, core).unwrap();
    assert!(decode_with_bowl(&b[..b.len() - 1], core).is_err(), "a cut section is refused");
    let mut trailing = b.clone();
    trailing.push(0);
    assert!(decode_with_bowl(&trailing, core).unwrap_err().0.contains("follow"));
    // More lakes than a run label holds, counting the lakes of the bowl.
    let many: Vec<u64> = (0..=MAX_LAKES_PER_TILE as u64).collect();
    let mut labels = vec![NO_LAKE; 16 * 16];
    labels[..many.len()].copy_from_slice(&many);
    assert!(encode_with_bowl(&vec![NO_LAKE; 256], &labels, 16).unwrap_err().0.contains("lists 256 lakes"));
}

/// The hillside of the shore fixture: 130 m everywhere, a notch under the level (90 m) beyond the west edge of the bowl, a cell exactly at the level, a bank at 100 m.
fn shore(x: i64, y: i64) -> f64 {
    if ((26..30).contains(&x) || (10..14).contains(&x)) && (60..64).contains(&y) {
        90.0
    } else if (x, y) == (29, 70) {
        LEVEL
    } else {
        130.0
    }
}

// spec: GEN-167, TEST-185, GEN-209, TEST-199
#[test]
fn a_dry_shore_margin_reaches_one_h1_cell_past_the_label_across_the_edge_and_a_pocket_inside_the_margin_is_bowl_and_one_beyond_it_stays_out(
) {
    let (wet, bowl) = tile_on(&shore, 0, 0, N);
    let at = |m: &[u64], x: usize, y: usize| m[y * N + x];
    // The bowl's H1 cells are 32..112 a side; the margin is 8 cells round them.
    assert_eq!(at(&bowl, 28, 50), LAKE, "a dry bank 4 cells past the label is bowl: a bay dug across the edge floods there");
    assert_eq!(at(&bowl, 24, 50), LAKE, "the margin reaches 8 cells");
    assert_eq!(at(&bowl, 23, 50), NO_LAKE, "and not 9");
    assert_eq!(at(&bowl, 26, 26), LAKE, "the corner is within 8 cells either axis");
    assert_eq!(at(&bowl, 29, 70), LAKE, "a cell at the level is dry shore (at or above)");
    // A pocket under the level inside the margin (GEN-209: the rim floor of GEN-206 is the only thing between it and the water) is bowl, dry in the mask; one beyond the margin is not.
    for y in 60..64 {
        for x in 26..30 {
            assert_eq!(at(&bowl, x, y), LAKE, "the pocket cell ({x}, {y}) is under the level, inside the margin");
            assert_eq!(at(&wet, x, y), NO_LAKE, "and it is no wet cell: its H1 parent is no zone cell");
        }
        for x in 10..14 {
            assert_eq!(at(&bowl, x, y), NO_LAKE, "the pocket cell ({x}, {y}) lies beyond the margin: masked out");
        }
    }
    assert_eq!(at(&bowl, 30, 62), LAKE, "the bank beside the notch is still bowl");
    // The wet mask is what it was: no margin cell is wet, and every wet cell is in the bowl.
    assert_eq!(at(&wet, 28, 50), NO_LAKE);
    assert!((0..N * N).all(|k| wet[k] == NO_LAKE || bowl[k] == wet[k]));
    // Where two lakes reach a cell the lower id takes it: (116, 116) is 5 cells from lake 7's bowl and 4 from lake 9's water.
    assert_eq!(at(&bowl, 116, 116), LAKE);
    assert_eq!(at(&bowl, 118, 130), OTHER, "a cell only the other lake reaches is its own");
}

// spec: GEN-167, TEST-185, CON-14
#[test]
fn the_shore_margin_gives_the_same_bowl_in_every_tile_of_a_partition() {
    let (_, whole) = tile_on(&shore, 0, 0, N);
    let core = 40;
    for tj in 0..N / core {
        for ti in 0..N / core {
            let (_, b) = tile_on(&shore, (ti * core) as i64, (tj * core) as i64, core);
            for y in 0..core {
                for x in 0..core {
                    assert_eq!(b[y * core + x], whole[(tj * core + y) * N + ti * core + x], "tile ({ti}, {tj}) cell ({x}, {y})");
                }
            }
        }
    }
}

// spec: GEN-167, TEST-185
#[test]
fn a_section_whose_bowl_rows_repeat_the_water_rows_is_not_canonical_and_is_refused() {
    let core = 80;
    let (wet, _) = tile(32, 32, core);
    let one = encode(&wet, core).unwrap();
    let rows = one[1 + 8 * lakes_in(&one)..].to_vec();
    let mut two = one.clone();
    two.extend(rows);
    assert!(decode_with_bowl(&two, core).unwrap_err().0.contains("equal the rows of the water"));
}

fn lakes_in(section: &[u8]) -> usize {
    usize::from(section[0])
}

fn shore_with_halo(surface: &dyn Fn(i64, i64) -> f64, halo: usize, ci: i64, cj: i64, core: usize) -> Vec<u64> {
    let w = core + 2 * halo;
    let origin = (ci - halo as i64, cj - halo as i64);
    let z: Vec<f64> = (0..w * w).map(|k| surface(origin.0 + (k % w) as i64, origin.1 + (k / w) as i64)).collect();
    lake_bowl_shore(&Window { zl: &z, w, origin, ratio: RATIO }, halo, core, &status, &level)
}

// spec: GEN-167, TEST-185, CON-14
#[test]
fn the_shore_margin_is_the_same_with_the_smallest_halo_a_bake_without_holes_allows() {
    // A bake with the holes off (a halo under 64: a fixture) makes the zone and the dry shore only: the margin of 8 cells lies in a halo of 8, whatever the halo and the tiles.
    let whole = shore_with_halo(&shore, 16, 0, 0, N);
    let core = 40;
    for tj in 0..N / core {
        for ti in 0..N / core {
            let b = shore_with_halo(&shore, 8, (ti * core) as i64, (tj * core) as i64, core);
            for y in 0..core {
                for x in 0..core {
                    assert_eq!(b[y * core + x], whole[(tj * core + y) * N + ti * core + x], "tile ({ti}, {tj}) cell ({x}, {y})");
                }
            }
        }
    }
}

// spec: GEN-209, TEST-199, CON-14
#[test]
fn the_shore_margin_is_the_same_with_the_smallest_halo_the_holes_allow() {
    // The bake requires a halo of 64 cells (GEN-209: the reach of the holes, which holds the shore margin of 8): the smallest it allows gives the bowl a longer halo does.
    let (_, whole) = tile_with_halo(&shore, 96, 0, 0, N);
    let core = 40;
    for tj in 0..N / core {
        for ti in 0..N / core {
            let (_, b) = tile_with_halo(&shore, 64, (ti * core) as i64, (tj * core) as i64, core);
            for y in 0..core {
                for x in 0..core {
                    assert_eq!(b[y * core + x], whole[(tj * core + y) * N + ti * core + x], "tile ({ti}, {tj}) cell ({x}, {y})");
                }
            }
        }
    }
}

/// The surface of the flood fixture: the water block under the level (95 m), a corridor of 4 cells under the level from the water east through the bowl and out past its edge (x 80 to 190, y 60 to 63), a pocket
/// under the level beyond the bowl that nothing joins to the water (x 120 to 123, y 100 to 103), a chain of cells joined to the corridor through corners only, and 130 m elsewhere.
fn flood(x: i64, y: i64) -> f64 {
    if ((48..80).contains(&x) && (48..80).contains(&y))
        || ((80..190).contains(&x) && (60..64).contains(&y))
        || ((120..124).contains(&x) && (100..104).contains(&y))
        || ((122..126).contains(&x) && y == x - 58)
    {
        95.0
    } else {
        130.0
    }
}

const FLOOD_N: usize = 200;

// spec: GEN-209, TEST-199
#[test]
fn a_cell_under_the_level_that_joins_the_water_through_cells_under_it_is_bowl_and_a_pocket_and_a_cell_beyond_the_reach_are_not() {
    let (wet, bowl) = tile_on(&flood, 0, 0, FLOOD_N);
    let at = |m: &[u64], x: usize, y: usize| m[y * FLOOD_N + x];
    // the bowl's H1 cells end at x = 112: the corridor beyond it joins the water and is under the level
    assert_eq!(at(&bowl, 100, 61), LAKE, "a corridor cell inside the bowl");
    assert_eq!(at(&bowl, 115, 61), LAKE, "a corridor cell past the bowl's edge, joined to the water, is a hole of the bowl");
    assert_eq!(at(&wet, 115, 61), NO_LAKE, "and it is not wet: only a cell of the zone under the level is");
    assert_eq!(at(&bowl, 175, 61), LAKE, "64 steps from the zone's last wet cell (x 111): the reach of the flood");
    assert_eq!(at(&bowl, 176, 61), NO_LAKE, "65 steps: beyond the reach");
    assert_eq!(
        at(&bowl, 124, 66),
        LAKE,
        "a chain of cells under the level joined to the corridor through corners only (8 neighbours) is a hole too"
    );
    assert_eq!(at(&bowl, 121, 101), NO_LAKE, "a pocket under the level no path joins to the water stays dry");
    assert_eq!(at(&bowl, 125, 66), NO_LAKE, "a cell above the level beside the corridor, past the shore margin, is no hole");
    assert!((0..FLOOD_N * FLOOD_N).all(|k| wet[k] == NO_LAKE || bowl[k] == wet[k]), "every wet cell is in the bowl");
}

// spec: GEN-209, TEST-199, CON-14
#[test]
fn the_flooded_holes_are_the_same_in_every_tile_of_a_partition_and_from_every_halo_of_64_or_more() {
    let (_, whole) = tile_on(&flood, 0, 0, FLOOD_N);
    let core = 40;
    for tj in 0..FLOOD_N / core {
        for ti in 0..FLOOD_N / core {
            let (_, b) = tile_on(&flood, (ti * core) as i64, (tj * core) as i64, core);
            for y in 0..core {
                for x in 0..core {
                    assert_eq!(b[y * core + x], whole[(tj * core + y) * FLOOD_N + ti * core + x], "tile ({ti}, {tj}) cell ({x}, {y})");
                }
            }
        }
    }
    // a longer halo gives the same bowl
    let (_, long) = tile_with_halo(&flood, 96, 0, 0, FLOOD_N);
    assert_eq!(long, whole, "a halo of 96 cells");
}

// spec: GEN-209, TEST-199
#[test]
#[should_panic(expected = "the holes of the bowl read 64 cells")]
fn a_halo_under_the_reach_of_the_holes_is_refused() {
    let _ = tile_with_halo(&flood, 63, 0, 0, 40);
}

/// H1 cells of the pocket fixture: a bowl of one lake over 2..34 x 2..34 with three holes of ground no mask holds: A (4..7 x 4..7: 24 cells across), B (10..17 x 4..11: 56 cells across: one more than a pocket may be)
/// and C (20..26 x 4..10: 48 cells across).
fn island_status(i: i64, j: i64) -> Status {
    let hole = |i0: i64, i1: i64, j0: i64, j1: i64| (i0..i1).contains(&i) && (j0..j1).contains(&j);
    let holes = hole(4, 7, 4, 7) || hole(10, 17, 4, 11) || hole(20, 26, 4, 10);
    if (2..34).contains(&i) && (2..34).contains(&j) && !holes {
        Status::Bowl(LAKE)
    } else {
        Status::Dry
    }
}

/// The surface of the pocket fixture: the holes under the level (90 m), 130 m elsewhere.
fn islands(x: i64, y: i64) -> f64 {
    let (i, j) = (x.div_euclid(RATIO), y.div_euclid(RATIO));
    if island_status(i, j) == Status::Dry && (2..34).contains(&i) && (2..34).contains(&j) {
        90.0
    } else {
        130.0
    }
}

fn tile_generic(
    status: &dyn Fn(i64, i64) -> Status,
    surface: &dyn Fn(i64, i64) -> f64,
    level: &dyn Fn(u64) -> f64,
    halo: usize,
    ci: i64,
    cj: i64,
    core: usize,
) -> Vec<u64> {
    let w = core + 2 * halo;
    let origin = (ci - halo as i64, cj - halo as i64);
    let z: Vec<f64> = (0..w * w).map(|k| surface(origin.0 + (k % w) as i64, origin.1 + (k / w) as i64)).collect();
    lake_bowl(&Window { zl: &z, w, origin, ratio: RATIO }, halo, core, status, level)
}

fn tile_islands(halo: usize, ci: i64, cj: i64, core: usize) -> Vec<u64> {
    tile_generic(&island_status, &islands, &level, halo, ci, cj, core)
}

// spec: GEN-209, TEST-199, CON-14
#[test]
fn a_pocket_the_bowl_closes_round_is_bowl_whole_up_to_55_cells_across_and_not_at_all_beyond_and_the_same_in_every_tile() {
    let n = 288;
    let whole = tile_islands(64, 0, 0, n);
    let at = |x: usize, y: usize| whole[y * n + x];
    // hole A (x 32..56, y 32..56): 24 cells across; hole C (x 160..208, y 32..80): 48 cells across: bowl whole
    for (x, y) in [(32, 32), (40, 44), (55, 55), (33, 55), (160, 32), (184, 56), (207, 79)] {
        assert_eq!(at(x, y), LAKE, "the cell ({x}, {y}) of a pocket of 55 cells or less across is closed in by the bowl");
    }
    // hole B (x 80..136, y 32..88): 56 cells across, one more than a pocket may be: none of it is bowl (55 itself cannot be built: the holes are whole H1 cells of 8, so 48 is in and 56 out)
    for (x, y) in [(80, 32), (112, 60), (135, 87), (100, 40)] {
        assert_eq!(at(x, y), NO_LAKE, "the cell ({x}, {y}) of the pocket 56 cells across stays out");
    }
    // every tile of a partition (cores of 96 cells, halo 64: the holes lie across tile edges) gives the whole grid's bowl, and a longer halo does too
    let core = 96;
    for tj in 0..n / core {
        for ti in 0..n / core {
            let b = tile_islands(64, (ti * core) as i64, (tj * core) as i64, core);
            for y in 0..core {
                for x in 0..core {
                    assert_eq!(b[y * core + x], whole[(tj * core + y) * n + ti * core + x], "tile ({ti}, {tj}) cell ({x}, {y})");
                }
            }
        }
    }
    assert_eq!(tile_islands(80, 0, 0, n), whole, "a halo of 80 cells");
}

/// Two lakes: lake 7 with its bowl over H1 2..9 x 2..9, lake 9 with its bowl over H1 10..17 x 2..9: a gap of ground between them (H1 column 9, no mask) with the surface under the level, and a pocket in lake 9's bowl.
fn pair_status(i: i64, j: i64) -> Status {
    if (2..9).contains(&i) && (2..9).contains(&j) {
        Status::Bowl(LAKE)
    } else if (10..17).contains(&i) && (2..9).contains(&j) && !(12..14).contains(&i) {
        Status::Bowl(OTHER)
    } else {
        Status::Dry
    }
}

fn pair_level(l: u64) -> f64 {
    if l == LAKE {
        LEVEL
    } else {
        LEVEL + 5.0
    }
}

/// The surface of the pair fixture: the gap between the two bowls (x 72..80) and the pocket of lake 9 (H1 12..14) under their levels (90 m), 130 m elsewhere.
fn pair(x: i64, y: i64) -> f64 {
    let i = x.div_euclid(RATIO);
    if ((9..10).contains(&i) || (12..14).contains(&i)) && (16..64).contains(&y) {
        90.0
    } else {
        130.0
    }
}

// spec: GEN-209, TEST-199
#[test]
fn a_piece_of_ground_between_the_bowls_of_two_lakes_is_no_pocket_and_one_lake_closes_its_own_pocket() {
    let n = 160;
    let whole = tile_generic(&pair_status, &pair, &pair_level, 64, 0, 0, n);
    let at = |x: usize, y: usize| whole[y * n + x];
    assert_eq!(at(76, 40), NO_LAKE, "the gap between two lakes' bowls is closed by both: it is open");
    assert_eq!(at(104, 40), OTHER, "the pocket in lake 9's own bowl is closed by it alone");
}

/// Two lakes with water: lake 7 (lower id) at H1 2..4, lake 9 at H1 6..8; a corridor under both levels from lake 7's water through lake 9's water and beyond it, east.
fn corridor_status(i: i64, j: i64) -> Status {
    if (2..4).contains(&i) && (2..4).contains(&j) {
        Status::Water(LAKE)
    } else if (6..8).contains(&i) && (2..4).contains(&j) {
        Status::Water(OTHER)
    } else {
        Status::Dry
    }
}

fn corridor(x: i64, y: i64) -> f64 {
    if (16..32).contains(&y) && (16..200).contains(&x) {
        90.0
    } else {
        130.0
    }
}

// spec: GEN-209, TEST-199
#[test]
fn a_flood_stops_at_another_lakes_mask_and_the_lower_id_takes_a_cell_two_floods_reach() {
    let n = 224;
    let whole = tile_generic(&corridor_status, &corridor, &pair_level, 64, 0, 0, n);
    let at = |x: usize, y: usize| whole[y * n + x];
    // lake 7's water is x 16..32, lake 9's x 48..64: the cells between them are under both levels and in no mask (x 32..48): both floods reach them, the lower id takes them
    assert_eq!(at(40, 20), LAKE, "a cell both floods reach belongs to the lower id");
    // the cells beyond lake 9's water (x 64..): lake 7's flood stops at lake 9's mask, so only lake 9 reaches them
    assert_eq!(at(80, 20), OTHER, "lake 7's flood does not cross lake 9's water");
}
