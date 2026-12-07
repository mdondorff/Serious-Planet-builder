//! Tier A, GEN-214 and TEST-203: the bed of a lake, the flood over the stored pre-floor surface of the cell set. The grids are one face of `N x N` local cells, `RATIO` cells to an H1 cell.

use std::collections::BTreeMap;

use planet_generators::bake::lake_bed::{lake_beds, BedField};
use planet_generators::bake::water_mask::{lake_bowl_beds, lake_mask_beds, Status, Window, NO_LAKE};

const N: i64 = 400;
const RATIO: i64 = 8;
const LEVEL: f64 = 100.0;

/// A scene: heights by cell, the H1 zones (lake by H1 cell), the lakes' spill H1 cells and the cells with no base above the sea.
struct Scene {
    height: Box<dyn Fn(i64, i64) -> Option<f64>>,
    zone: Box<dyn Fn(i64, i64) -> Option<u64>>,
    spill: Option<(u64, (i64, i64))>,
    sea: Box<dyn Fn(i64, i64) -> bool>,
}

fn beds(s: &Scene, seeds: &[((i64, i64), u64)]) -> BTreeMap<(i64, i64), u64> {
    let level = |_: u64| LEVEL;
    let spill = |l: u64| s.spill.filter(|p| p.0 == l).map(|p| p.1);
    let land = |i: i64, j: i64| !(s.sea)(i, j);
    let zone = |i: i64, j: i64| (s.zone)(i.div_euclid(RATIO), j.div_euclid(RATIO));
    let f = BedField { n: N, height: &*s.height, land: &land, zone: &zone, level: &level, spill: &spill, ratio: RATIO };
    lake_beds(&f, seeds)
}

/// The seeds of a scene: the cells of a lake's zone under the level.
fn seeds_of(s: &Scene) -> Vec<((i64, i64), u64)> {
    let mut v = Vec::new();
    for j in 0..N {
        for i in 0..N {
            if let (Some(l), Some(z)) = ((s.zone)(i.div_euclid(RATIO), j.div_euclid(RATIO)), (s.height)(i, j)) {
                if z < LEVEL {
                    v.push(((i, j), l));
                }
            }
        }
    }
    v
}

/// Lake 7's zone is the H1 block 4..6 x 4..6 (cells 32..48), the plain is the strip y 32..48, x 48..300 under the level (95 m), everything else 130 m.
fn plain() -> Scene {
    Scene {
        height: Box::new(|i, j| Some(if (32..48).contains(&j) && (32..300).contains(&i) { 95.0 } else { 130.0 })),
        zone: Box::new(|hi, hj| ((4..6).contains(&hi) && (4..6).contains(&hj)).then_some(7)),
        spill: None,
        sea: Box::new(|_, _| false),
    }
}

// spec: GEN-214, TEST-203
#[test]
fn the_bed_follows_the_plain_past_the_zone_to_its_far_end_whatever_its_length() {
    let s = plain();
    let b = beds(&s, &seeds_of(&s));
    // the strip beyond the zone: x 48..300, y 32..48
    assert_eq!(b.len(), 252 * 16, "every cell of the plain");
    assert!(b.iter().all(|(&(i, j), &l)| l == 7 && (48..300).contains(&i) && (32..48).contains(&j)));
    assert!(b.contains_key(&(299, 40)), "252 cells from the zone: far beyond the 64 steps of the old flood");
    assert!(!b.contains_key(&(300, 40)), "the ground above the level ends it");
}

// spec: GEN-214, TEST-203
#[test]
fn a_cell_above_the_level_in_the_zone_and_a_cell_above_it_in_the_plain_are_no_bed() {
    let s = Scene {
        height: Box::new(|i, j| {
            Some(if (32..48).contains(&j) && (32..300).contains(&i) && !(100..110).contains(&i) { 95.0 } else { 130.0 })
        }),
        ..plain()
    };
    let b = beds(&s, &seeds_of(&s));
    assert!(
        b.contains_key(&(99, 40)) && !b.contains_key(&(100, 40)) && !b.contains_key(&(110, 40)),
        "a ridge across the plain stops the flood: nothing beyond it"
    );
    assert_eq!(b.len(), (100 - 48) * 16);
}

// spec: GEN-214, TEST-203
#[test]
fn another_lakes_zone_the_spill_cell_the_sea_and_a_cell_of_no_tile_stop_the_flood() {
    // another lake's zone across the plain (H1 block 10..11 x 4..6: cells 80..88)
    let s = Scene {
        zone: Box::new(|hi, hj| {
            if (4..6).contains(&hi) && (4..6).contains(&hj) {
                Some(7)
            } else if hi == 10 && (4..6).contains(&hj) {
                Some(9)
            } else {
                None
            }
        }),
        ..plain()
    };
    let b = beds(&s, &seeds_of(&s));
    assert_eq!(b.get(&(79, 40)), Some(&7), "lake 7's bed runs to the edge of lake 9's zone");
    assert!(!b.contains_key(&(80, 40)), "lake 9's zone cells are no bed");
    assert_eq!(b.get(&(120, 40)), Some(&9), "lake 7's flood does not pass lake 9's zone: the plain beyond is lake 9's bed");
    // lake 9's own water cells lie in its zone (under the level there), its bed is the plain past it
    assert!(b.get(&(90, 40)).copied() == Some(9), "lake 9's bed runs on from its zone to the east");
    // the spill H1 cell of lake 7 (H1 block 8..9 x 4..6: cells 64..72)
    // a plain one H1 cell across (y 32..40), the spill H1 cell (8, 4) (cells 64..72 x 32..40) across it
    let s = Scene {
        height: Box::new(|i, j| Some(if (32..40).contains(&j) && (32..300).contains(&i) { 95.0 } else { 130.0 })),
        spill: Some((7, (8, 4))),
        ..plain()
    };
    let b = beds(&s, &seeds_of(&s));
    assert!(
        b.contains_key(&(63, 36)) && !b.contains_key(&(64, 36)) && !b.contains_key(&(71, 36)),
        "the H1 cell of the spill is not walked"
    );
    assert!(!b.contains_key(&(100, 40)), "so nothing beyond it is reached");
    // cells with base at the sea
    let s = Scene { sea: Box::new(|i, _| i >= 150), ..plain() };
    let b = beds(&s, &seeds_of(&s));
    assert!(b.contains_key(&(149, 40)) && !b.contains_key(&(150, 40)), "a cell whose base is at or under the sea is no bed");
    // a cell of no baked tile
    let s = Scene {
        height: Box::new(
            |i, j| if i >= 200 { None } else { Some(if (32..48).contains(&j) && (32..300).contains(&i) { 95.0 } else { 130.0 }) },
        ),
        ..plain()
    };
    let b = beds(&s, &seeds_of(&s));
    assert!(b.contains_key(&(199, 40)) && !b.contains_key(&(200, 40)), "the cell set's edge stops the flood");
}

// spec: GEN-214, TEST-203
#[test]
fn a_corner_join_counts_and_two_beds_that_reach_a_cell_give_it_to_the_lower_id() {
    // a diagonal corridor one cell wide from the zone's corner
    let s = Scene { height: Box::new(|i, j| Some(if i >= 48 && j >= 48 && i - j == 0 && i < 100 { 95.0 } else { 130.0 })), ..plain() };
    let seeds = vec![((47, 47), 7u64)];
    let b = beds(&s, &seeds);
    assert!(b.contains_key(&(48, 48)) && b.contains_key(&(99, 99)), "8 neighbours: the corner join passes");
    // two lakes whose zones flank the same plain: lake 3 on the west, lake 5 on the east, one level
    let s = Scene {
        height: Box::new(|i, j| Some(if (32..48).contains(&j) && (32..240).contains(&i) { 95.0 } else { 130.0 })),
        zone: Box::new(|hi, hj| {
            if (4..6).contains(&hi) && (4..6).contains(&hj) {
                Some(5)
            } else if (28..30).contains(&hi) && (4..6).contains(&hj) {
                Some(3)
            } else {
                None
            }
        }),
        spill: None,
        sea: Box::new(|_, _| false),
    };
    let b = beds(&s, &seeds_of(&s));
    assert_eq!(b.get(&(120, 40)), Some(&3), "reached by both beds: the lower id");
    assert_eq!(b.get(&(60, 40)), Some(&3), "joined to lake 5's water and to lake 3's: the lower id again");
}

// spec: GEN-214, GEN-167, TEST-203
#[test]
fn a_bed_cell_is_wet_and_bowl_with_its_lakes_label_in_a_window_and_the_pockets_close_round_it() {
    const W: usize = 192;
    let halo = 64usize;
    let core = W - 2 * halo;
    let origin = (-40i64, -40i64);
    let s = plain();
    let b = beds(&s, &seeds_of(&s));
    let zl: Vec<f64> = (0..W * W).map(|k| (s.height)(origin.0 + (k % W) as i64, origin.1 + (k / W) as i64).unwrap_or(f64::NAN)).collect();
    let bed_win: Vec<u64> =
        (0..W * W).map(|k| b.get(&(origin.0 + (k % W) as i64, origin.1 + (k / W) as i64)).copied().unwrap_or(NO_LAKE)).collect();
    let status = |i: i64, j: i64| if (4..6).contains(&i) && (4..6).contains(&j) { Status::Water(7) } else { Status::Dry };
    let level = |_: u64| LEVEL;
    let win = Window { zl: &zl, w: W, origin, ratio: RATIO };
    let wet = lake_mask_beds(&win, halo, core, &status, &level, &bed_win, &|_, _| false);
    let bowl = lake_bowl_beds(&win, halo, core, &status, &level, &bed_win, true);
    let mut seen_bed = 0;
    for y in 0..core {
        for x in 0..core {
            let (gi, gj) = (origin.0 + (halo + x) as i64, origin.1 + (halo + y) as i64);
            let in_bed = b.contains_key(&(gi, gj));
            let in_zone = (32..48).contains(&gi) && (32..48).contains(&gj);
            let under = (zl[(halo + y) * W + halo + x]) < LEVEL;
            assert_eq!(wet[y * core + x] == 7, in_bed || (in_zone && under), "wet at ({gi}, {gj})");
            if wet[y * core + x] == 7 {
                assert_eq!(bowl[y * core + x], 7, "the bowl holds the wet cell ({gi}, {gj})");
            }
            seen_bed += usize::from(in_bed);
        }
    }
    assert!(seen_bed > 100, "the window holds a long stretch of the bed: {seen_bed}");
}

// spec: GEN-219, TEST-209
#[test]
fn a_zone_cell_the_level_stage_left_dry_is_not_wet_by_the_zone_rule() {
    const W: usize = 192;
    let halo = 64usize;
    let core = W - 2 * halo;
    let origin = (-40i64, -40i64);
    let zl: Vec<f64> = vec![LEVEL - 10.0; W * W];
    let status = |i: i64, j: i64| if (4..6).contains(&i) && (4..6).contains(&j) { Status::Water(7) } else { Status::Dry };
    let level = |_: u64| LEVEL;
    let win = Window { zl: &zl, w: W, origin, ratio: RATIO };
    let dry = |i: i64, j: i64| (i, j) == (36, 36) || (i, j) == (37, 40);
    let wet = lake_mask_beds(&win, halo, core, &status, &level, &[], &dry);
    let at = |i: i64, j: i64| wet[(j - origin.1 - halo as i64) as usize * core + (i - origin.0 - halo as i64) as usize];
    assert_eq!(at(36, 36), NO_LAKE, "a dry cell of the zone");
    assert_eq!(at(37, 40), NO_LAKE, "another");
    assert_eq!(at(35, 36), 7, "its neighbour in the zone is water");
    assert_eq!(at(38, 38), 7, "and the rest of the zone");
}
