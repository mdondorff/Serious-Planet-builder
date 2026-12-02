//! Tier A, GEN-167 and TEST-185: the bowl of a lake in the water section of a tile of L. The bowl is every cell whose H1 parent is a water cell, a ring cell or a basin cell of the lake (the bowl, to its
//! spill rim), whatever the surface does there; the wet cells stay the mask of the bake (GEN-167) and lie inside it.

use planet_generators::bake::water_mask::{
    decode, decode_with_bowl, encode, encode_with_bowl, lake_bowl, lake_mask, Status, Window, MAX_LAKES_PER_TILE, NO_LAKE,
};

const LEVEL: f64 = 100.0;
const LAKE: u64 = 7;
const OTHER: u64 = 9;
const RATIO: i64 = 8;
const N: usize = 160;
const HALO: usize = 16;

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
    let w = core + 2 * HALO;
    let origin = (ci - HALO as i64, cj - HALO as i64);
    let z: Vec<f64> = (0..w * w).map(|k| zl(origin.0 + (k % w) as i64, origin.1 + (k / w) as i64)).collect();
    let wet = lake_mask(&Window { zl: &z, w, origin, ratio: RATIO }, HALO, core, &status, &level);
    let bowl = lake_bowl(origin, RATIO, HALO, core, &status);
    (wet, bowl)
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
