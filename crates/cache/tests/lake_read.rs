//! Tier A, REND-058: the runtime's read of a commit's lakes. The L writer's fixture (one lake on face 2, its water block and ring in tile (3, 3)) is baked to a commit; `CommitLakes` answers every core cell
//! with the lake the tile's mask has there (its face, table index and level) and dry elsewhere, a tile the commit does not hold and a cell outside the face are dry, and the lake producer answers a direction
//! with the lake's body and level.

use std::sync::Arc;

use crate::l_writer::{bake, basin, expected, lake, lakes, spec, tiles, world, Dir, Feed, RES, T};
use planet_cache::l_writer::read_basin_table;
use planet_cache::lake_read::CommitLakes;
use planet_cache::pack::TileStore;
use planet_core::Face;
use planet_core::TangentWarp;
use planet_generators::bake::tile::TileGrid;
use planet_generators::bake::water_mask::NO_LAKE;
use planet_generators::lake_water::{lake_body, lake_of_body, LakeMaskSource, LakeProducer};
use planet_world_def::LiquidKindId;

fn lakes_of(d: &Dir) -> CommitLakes {
    let w = world();
    let c = bake(d, &w, spec(7), &Feed(true), &lakes(), 2).expect("the bake");
    let store = TileStore::open(d.path(), w.params()).unwrap();
    assert!(read_basin_table(&store, &w, RES, &basin(), &c, Face(2)).unwrap().is_some());
    CommitLakes::new(Arc::new(store), Arc::new(w), c, 4).expect("the lakes of the commit")
}

// spec: REND-058
#[test]
fn every_core_cell_reads_the_lake_its_tile_mask_has_and_the_rest_is_dry() {
    let d = Dir::new("lake-read");
    let l = lakes_of(&d);
    assert_eq!(l.table(Face(2)), &[lake()][..]);
    for id in tiles() {
        let want = expected(id.ti, id.tj);
        for (k, &w) in want.iter().enumerate() {
            let (i, j) = (i64::from(id.ti) * T as i64 + (k % T) as i64, i64::from(id.tj) * T as i64 + (k / T) as i64);
            let got = l.lake_at(Face(2), i, j).unwrap();
            if w == NO_LAKE {
                assert_eq!(got, None, "cell ({i}, {j}) is dry in the mask");
            } else {
                let c = got.unwrap_or_else(|| panic!("cell ({i}, {j}) is wet in the mask"));
                assert_eq!((c.face, c.index, c.level_m), (Face(2), 0, lake().level_m), "cell ({i}, {j})");
            }
        }
    }
    assert!(tiles().iter().any(|id| expected(id.ti, id.tj).iter().any(|&x| x != NO_LAKE)), "the fixture has wet cells");
    // A tile the commit does not hold, another face and a cell outside the face are dry.
    assert_eq!(l.lake_at(Face(2), 6 * T as i64, 6 * T as i64).unwrap(), None);
    assert_eq!(l.lake_at(Face(1), 80, 80).unwrap(), None);
    assert_eq!(l.lake_at(Face(2), -1, 80).unwrap(), None);
    assert_eq!(l.lake_at(Face(2), 192, 80).unwrap(), None);
}

// spec: REND-058
#[test]
fn the_lake_producer_maps_a_direction_to_its_cell_and_names_the_lake_as_its_body() {
    let d = Dir::new("lake-producer");
    let l = lakes_of(&d);
    let p = LakeProducer::new(&TangentWarp, &l, LiquidKindId::WATER);
    let g = TileGrid { cells: 192, tile: T, halo: 8, radius_m: 6_371_000.0 };
    // The centre of every cell maps back to the cell; a wet cell answers with the lake's body.
    let mut wet = 0;
    for (i, j) in [(80i64, 80i64), (85, 82), (72, 81), (10, 10), (100, 100)] {
        assert_eq!(p.cell_of(g.direction(Face(2), i, j)), (Face(2), i, j));
        if let Some(c) = l.lake_at(Face(2), i, j).unwrap() {
            wet += 1;
            assert_eq!(lake_of_body(lake_body(c.face, c.index)), Some((Face(2), 0)));
        }
    }
    assert!(wet > 0, "a probe cell is in the lake");
}

// spec: REND-058
#[test]
fn a_tile_without_lake_water_keeps_no_mask() {
    let d = Dir::new("lake-dry");
    let l = lakes_of(&d);
    let dry = tiles().into_iter().find(|id| expected(id.ti, id.tj).iter().all(|&x| x == NO_LAKE)).expect("a dry tile in the fixture");
    assert_eq!(l.lake_at(Face(2), i64::from(dry.ti) * T as i64, i64::from(dry.tj) * T as i64).unwrap(), None);
    assert_eq!(l.masks_held(), 0, "the dry tile is cached without a mask");
    let wet = tiles().into_iter().find(|id| expected(id.ti, id.tj).iter().any(|&x| x != NO_LAKE)).unwrap();
    l.lake_at(Face(2), i64::from(wet.ti) * T as i64, i64::from(wet.tj) * T as i64).unwrap();
    assert_eq!(l.masks_held(), 1);
}

// spec: REND-065, GEN-167, GEN-205, TEST-185, TEST-189
#[test]
fn the_bowl_of_a_commit_holds_the_water_the_bowl_under_the_level_and_the_dry_shore_round_it() {
    use crate::l_writer::{expected_bowl_floored, expected_wet_with_bowl, lakes_with_bowl};
    let (d, w) = (Dir::new("lake-bowl"), world());
    let c = bake(&d, &w, spec(7), &Feed(true), &lakes_with_bowl(), 2).expect("the bake");
    let store = TileStore::open(d.path(), w.params()).unwrap();
    let l = CommitLakes::new(Arc::new(store), Arc::new(w), c, 4).expect("the lakes of the commit");
    let (mut bowl_only, mut wet) = (0usize, 0usize);
    for id in tiles() {
        // GEN-205: a tile that holds a bowl cell is never certified lake free, wet or not (the halo's wet set reaches the bowl and its rim)
        let (ti0, tj0) = (i64::from(id.ti) * T as i64, i64::from(id.tj) * T as i64);
        if expected_bowl_floored(id.ti, id.tj).iter().any(|&x| x != NO_LAKE) {
            assert!(
                !l.lake_free_box(Face(2), ti0, tj0, ti0 + T as i64 - 1, tj0 + T as i64 - 1),
                "tile ({}, {}) holds bowl cells",
                id.ti,
                id.tj
            );
        }
        // GEN-206: a cell of the bowl under the level is wet (the fixture's surface lies under the level everywhere), and the rim K7 floors above the level is the bowl's dry shore
        let (want_wet, want_bowl) = (expected_wet_with_bowl(id.ti, id.tj), expected_bowl_floored(id.ti, id.tj));
        for k in 0..T * T {
            let (i, j) = (i64::from(id.ti) * T as i64 + (k % T) as i64, i64::from(id.tj) * T as i64 + (k / T) as i64);
            let (got_wet, got_bowl) = (l.lake_at(Face(2), i, j).unwrap(), l.bowl_at(Face(2), i, j).unwrap());
            assert_eq!(got_wet.is_some(), want_wet[k] != NO_LAKE, "wet cell ({i}, {j}) as before the bowl");
            assert_eq!(got_bowl.is_some(), want_bowl[k] != NO_LAKE, "bowl cell ({i}, {j})");
            if let Some(b) = got_bowl {
                assert_eq!((b.face, b.index, b.level_m), (Face(2), 0, lake().level_m));
                if got_wet.is_none() {
                    bowl_only += 1;
                } else {
                    wet += 1;
                }
            }
        }
    }
    assert!(
        wet > 0 && bowl_only > 0 && wet > bowl_only,
        "the bowl is the water and the dry shore round it: {bowl_only} dry cells, {wet} wet"
    );
    // A commit without a bowl answers the water for the bowl.
    let (d, w) = (Dir::new("lake-nobowl"), world());
    // (no floors: with them a lake has a dry shore, which is a bowl beyond its water)
    let c = crate::l_writer::bake_unfloored(&d, &w, spec(7), &Feed(true), &lakes(), 2).expect("the bake");
    let l = CommitLakes::new(Arc::new(TileStore::open(d.path(), w.params()).unwrap()), Arc::new(w), c, 4).unwrap();
    for id in tiles() {
        for k in (0..T * T).step_by(7) {
            let (i, j) = (i64::from(id.ti) * T as i64 + (k % T) as i64, i64::from(id.tj) * T as i64 + (k / T) as i64);
            assert_eq!(l.bowl_at(Face(2), i, j).unwrap(), l.lake_at(Face(2), i, j).unwrap(), "cell ({i}, {j})");
        }
    }
}

// spec: GEN-205, TEST-189
#[test]
fn a_box_is_certified_lake_free_only_where_every_cell_of_it_is_dry() {
    let d = Dir::new("lake-free-box");
    let l = lakes_of(&d);
    let t = T as i64;
    let (mut free, mut held) = (0, 0);
    // boxes of every size from 1 to 70 cells on every tile corner of the fixture's face and of a face it lacks: a certificate is never given over a wet cell (the soundness the halo's dry block relies on)
    for face in [Face(2), Face(1)] {
        for a in (-8..200i64).step_by(13) {
            for b in (-8..200i64).step_by(17) {
                for size in [1i64, 9, 33, 70] {
                    let (i1, j1) = (a + size - 1, b + size - 1);
                    let wet = (a.max(0)..=i1.min(191)).any(|i| (b.max(0)..=j1.min(191)).any(|j| l.lake_at(face, i, j).unwrap().is_some()));
                    let says_free = l.lake_free_box(face, a, b, i1, j1);
                    assert!(!(says_free && wet), "face {} box ({a}, {b}) size {size}: certified free over a wet cell", face.0);
                    free += usize::from(says_free);
                    held += usize::from(wet);
                }
            }
        }
    }
    assert!(free > 100 && held > 5, "the probes include certified boxes ({free}) and boxes over water ({held})");
    // a tile the commit does not hold, and a box wholly outside the face, are free; the lake's own tile is not
    assert!(l.lake_free_box(Face(2), 6 * t, 6 * t, 6 * t + 5, 6 * t + 5));
    assert!(l.lake_free_box(Face(2), -20, -20, -2, -2));
    let wet = tiles().into_iter().find(|id| expected(id.ti, id.tj).iter().any(|&x| x != NO_LAKE)).unwrap();
    let (i0, j0) = (i64::from(wet.ti) * t, i64::from(wet.tj) * t);
    assert!(!l.lake_free_box(Face(2), i0, j0, i0 + t - 1, j0 + t - 1));
}

// spec: REND-071, TEST-188, CON-30
#[test]
fn the_levels_of_the_mask_tiles_and_the_box_queries_equal_a_scan_of_the_cells_and_the_source_names_its_highest_lake() {
    let d = Dir::new("lake-level-memo");
    let l = lakes_of(&d);
    let n = l.cells() as i64;
    let level = lake().level_m;
    // The reference: the highest level over a box by reading its cells one by one.
    let scan = |i0: i64, j0: i64, i1: i64, j1: i64| -> Option<f64> {
        let mut best: Option<f64> = None;
        for j in j0.max(0)..=j1.min(n - 1) {
            for i in i0.max(0)..=i1.min(n - 1) {
                if let Some(c) = l.lake_at(Face(2), i, j).unwrap() {
                    best = Some(best.map_or(c.level_m, |b| b.max(c.level_m)));
                }
            }
        }
        best
    };
    let boxes = [
        (0, 0, n - 1, n - 1),
        (0, 0, 40, 40),
        (3 * T as i64, 3 * T as i64, 4 * T as i64 - 1, 4 * T as i64 - 1),
        (-50, 20, 5, 60),
        (100, 100, 101, 101),
    ];
    // Twice: the second answers are the memo's, and they are the first ones.
    for pass in 0..2 {
        for &(i0, j0, i1, j1) in &boxes {
            assert_eq!(
                l.highest_level_in(Face(2), i0, j0, i1, j1).unwrap(),
                scan(i0, j0, i1, j1),
                "pass {pass}, box ({i0}, {j0})..({i1}, {j1})"
            );
        }
    }
    for id in tiles() {
        let (i0, j0) = (i64::from(id.ti) * T as i64, i64::from(id.tj) * T as i64);
        let want = scan(i0, j0, i0 + T as i64 - 1, j0 + T as i64 - 1);
        assert_eq!(l.tile_highest_level(id).unwrap(), want, "tile ({}, {})", id.ti, id.tj);
    }
    assert_eq!(l.highest_level_in(Face(2), 0, 0, n - 1, n - 1).unwrap(), Some(level), "the fixture's lake");
    assert_eq!(l.highest_level_in(Face(1), 0, 0, n - 1, n - 1).unwrap(), None, "another face holds none");
    assert_eq!(l.highest_level_in(Face(2), 5, 5, 2, 9).unwrap(), None, "an empty box");
    assert_eq!(l.highest_level().unwrap(), Some(level), "the source's highest level is its table's");
    assert_ne!(l.cull_key(), 0, "the commit's id keys the cut");
}

// spec: GEN-205, TEST-195
#[test]
fn the_window_flags_equal_the_cell_reads_and_a_window_takes_the_mask_lock_once_a_tile() {
    use crate::l_writer::lakes_with_bowl;
    use planet_generators::lake_water::{FLAG_BOWL, FLAG_WATER};
    let (d, w) = (Dir::new("lake-window"), world());
    let c = bake(&d, &w, spec(7), &Feed(true), &lakes_with_bowl(), 2).expect("the bake");
    let store = TileStore::open(d.path(), w.params()).unwrap();
    let l = CommitLakes::new(Arc::new(store), Arc::new(w), c, 64).expect("the lakes of the commit");
    let n = l.cells() as i64;
    let t = T as i64;
    // windows of many sizes and places, on the fixture's face and on a face it lacks, reaching beyond the face on every side
    let (mut wet, mut bowl_only) = (0usize, 0usize);
    for face in [Face(2), Face(1)] {
        for (i0, j0, w, h) in [
            (-5i64, -7i64, 20usize, 25usize),
            (3, 4, 1, 1),
            (t - 3, t - 2, 9, 7),
            (0, 0, n as usize, n as usize),
            (n - 6, n - 9, 14, 13),
            (2 * t - 1, 3 * t - 4, 70, 3),
        ] {
            let flags = l.window_flags(face, i0, j0, w, h).unwrap();
            assert_eq!(flags.len(), w * h);
            for j in 0..h as i64 {
                for i in 0..w as i64 {
                    let (ci, cj) = (i0 + i, j0 + j);
                    let (water, bowl) = (l.lake_at(face, ci, cj).unwrap().is_some(), l.bowl_at(face, ci, cj).unwrap().is_some());
                    let want = if water { FLAG_WATER } else { 0 } | if bowl { FLAG_BOWL } else { 0 };
                    let got = flags[(j as usize) * w + i as usize];
                    assert_eq!(got, want, "face {} window ({i0}, {j0}) {w} x {h}: cell ({ci}, {cj})", face.0);
                    wet += usize::from(got & FLAG_WATER != 0);
                    bowl_only += usize::from(got & FLAG_BOWL != 0 && got & FLAG_WATER == 0);
                }
            }
        }
    }
    assert!(wet > 0 && bowl_only > 0, "the probe windows meet water ({wet}) and dry bowl cells ({bowl_only})");
    // the cost: with the tiles cached, a window meeting k tiles takes the lock k times; the same cells read one by one take it once a cell
    let cases = [(t - 3, t - 2, 9usize, 7usize), (0, 0, n as usize, n as usize), (2 * t - 1, 3 * t - 4, 70, 3), (5, 5, 3, 3)];
    for (i0, j0, w, h) in cases {
        let (a0, b0, a1, b1) = (i0.max(0), j0.max(0), (i0 + w as i64 - 1).min(n - 1), (j0 + h as i64 - 1).min(n - 1));
        let tiles_met = ((a1 / t - a0 / t + 1) * (b1 / t - b0 / t + 1)) as u64;
        let before = l.lock_takes();
        l.window_flags(Face(2), i0, j0, w, h).unwrap();
        assert_eq!(l.lock_takes() - before, tiles_met, "window ({i0}, {j0}) {w} x {h} meets {tiles_met} tiles: one lock take each");
    }
    let before = l.lock_takes();
    for j in 0..7i64 {
        for i in 0..9i64 {
            let _ = l.lake_at(Face(2), t - 3 + i, t - 2 + j);
            let _ = l.bowl_at(Face(2), t - 3 + i, t - 2 + j);
        }
    }
    assert!(l.lock_takes() - before >= 2 * 9 * 7, "the cell reads take the lock a read: {}", l.lock_takes() - before);
}

// spec: GEN-205, REND-071, TEST-189, TEST-188
#[test]
fn a_dry_sub_box_inside_a_lake_tile_is_certified_lake_free_and_matches_cell_scan() {
    use crate::l_writer::{expected_bowl_floored, expected_wet_with_bowl, lakes_with_bowl};
    let (d, w) = (Dir::new("lake-sub-box"), world());
    let c = bake(&d, &w, spec(7), &Feed(true), &lakes_with_bowl(), 2).expect("the bake");
    let store = TileStore::open(d.path(), w.params()).unwrap();
    let l = CommitLakes::new(Arc::new(store), Arc::new(w), c, 16).expect("the lakes of the commit");
    let t = T as i64;
    let wet_tile = tiles()
        .into_iter()
        .find(|id| {
            let b = expected_bowl_floored(id.ti, id.tj);
            b.iter().any(|&x| x != NO_LAKE) && b.contains(&NO_LAKE)
        })
        .expect("fixture has a partially wet/bowl tile");
    let (ti0, tj0) = (i64::from(wet_tile.ti) * t, i64::from(wet_tile.tj) * t);
    let want_bowl = expected_bowl_floored(wet_tile.ti, wet_tile.tj);
    let want_wet = expected_wet_with_bowl(wet_tile.ti, wet_tile.tj);
    // The whole tile is not lake-free, yet dry sub-boxes inside that same tile ARE certified lake-free.
    assert!(!l.lake_free_box(Face(2), ti0, tj0, ti0 + t - 1, tj0 + t - 1));
    let mut dry_certified = 0usize;
    let mut non_free = 0usize;
    for y0 in (0..T).step_by(4) {
        for x0 in (0..T).step_by(4) {
            let x1 = (x0 + 3).min(T - 1);
            let y1 = (y0 + 3).min(T - 1);
            let mut has_bowl_or_wet = false;
            let mut has_wet = false;
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let k = y * T + x;
                    has_bowl_or_wet |= want_bowl[k] != NO_LAKE || want_wet[k] != NO_LAKE;
                    has_wet |= want_wet[k] != NO_LAKE;
                }
            }
            let free = l.lake_free_box(Face(2), ti0 + x0 as i64, tj0 + y0 as i64, ti0 + x1 as i64, tj0 + y1 as i64);
            assert_eq!(free, !has_bowl_or_wet, "sub-box ({x0}..={x1}, {y0}..={y1}) inside lake tile");
            if free {
                dry_certified += 1;
            } else {
                non_free += 1;
            }
            let lvl = l.highest_level_in(Face(2), ti0 + x0 as i64, tj0 + y0 as i64, ti0 + x1 as i64, tj0 + y1 as i64).unwrap();
            assert_eq!(lvl, has_wet.then_some(lake().level_m), "highest_level_in sub-box ({x0}..={x1}, {y0}..={y1})");
        }
    }
    assert!(dry_certified > 0 && non_free > 0, "lake tile has both dry ({dry_certified}) and wet/bowl ({non_free}) sub-boxes");
}

// spec: GEN-205, VIEW-079, CON-14
#[test]
fn concurrent_reads_of_one_cold_lake_tile_decode_it_once_and_shared_cache_avoids_thrashing() {
    use planet_cache::lake_read::LakeMaskCache;
    let d = Dir::new("lake-concurrent");
    let w = world();
    let c = bake(&d, &w, spec(7), &Feed(true), &lakes(), 2).expect("the bake");
    let store = Arc::new(TileStore::open(d.path(), w.params()).unwrap());
    let shared = Arc::new(LakeMaskCache::new(16));
    let l = Arc::new(CommitLakes::new_shared(Arc::clone(&store), Arc::new(w), c, Arc::clone(&shared)).unwrap());
    let wet = tiles().into_iter().find(|id| expected(id.ti, id.tj).iter().any(|&x| x != NO_LAKE)).unwrap();
    let (i0, j0) = (i64::from(wet.ti) * T as i64, i64::from(wet.tj) * T as i64);
    let barrier = Arc::new(std::sync::Barrier::new(8));
    std::thread::scope(|s| {
        for _ in 0..8 {
            let (l, barrier) = (Arc::clone(&l), Arc::clone(&barrier));
            s.spawn(move || {
                barrier.wait();
                let _ = l.lake_free_box(Face(2), i0, j0, i0 + 3, j0 + 3);
                let _ = l.lake_at(Face(2), i0, j0).unwrap();
            });
        }
    });
    assert_eq!(l.decodes(), 1, "8 concurrent readers of one cold tile must decode it once");
    assert_eq!(shared.decodes(), 1);
    // Reading all fixture tiles fits inside the shared cache without evicting and re-decoding the first tile.
    for id in tiles() {
        let (x, y) = (i64::from(id.ti) * T as i64, i64::from(id.tj) * T as i64);
        let _ = l.lake_at(Face(2), x, y).unwrap();
    }
    let after_first_pass = shared.decodes();
    for id in tiles() {
        let (x, y) = (i64::from(id.ti) * T as i64, i64::from(id.tj) * T as i64);
        let _ = l.lake_at(Face(2), x, y).unwrap();
    }
    assert_eq!(shared.decodes(), after_first_pass, "second pass over cached tiles decodes nothing");
}
