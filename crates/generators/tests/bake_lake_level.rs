//! Tier A, GEN-219 and TEST-209: the effective level of a lake, its H1 level capped by the minimax sill to the sea or to a lower lake's water, on grids of `N x N` local cells (one face).

use planet_generators::bake::lake_level::{lake_levels, LakeLevel, LevelField, Levels};

const N: i64 = 16;
const SEA_FLOOR: f64 = 0.4;

/// A scene: the surface `B + L` by cell, the cells whose base is at or under the sea, and the zones by cell.
struct Scene {
    z: Box<dyn Fn(i64, i64) -> f64>,
    sea: Box<dyn Fn(i64, i64) -> bool>,
    zone: Box<dyn Fn(i64, i64) -> Option<u64>>,
}

fn levels(s: &Scene, lakes: &[LakeLevel], reverse_seeds: bool) -> Levels {
    let height = |i: i64, j: i64| Some((s.z)(i, j));
    let land = |i: i64, j: i64| !(s.sea)(i, j);
    let f = LevelField { n: N, height: &height, land: &land, zone: &*s.zone, sea_level: 0.0 };
    let mut seeds = Vec::new();
    for j in 0..N {
        for i in 0..N {
            if let Some(l) = (s.zone)(i, j) {
                let level = lakes.iter().find(|x| x.id == l).map_or(f64::NEG_INFINITY, |x| x.level);
                if (s.z)(i, j) < level {
                    seeds.push(((i, j), l));
                }
            }
        }
    }
    if reverse_seeds {
        seeds.reverse();
    }
    lake_levels(&f, lakes, &seeds, SEA_FLOOR)
}

fn pit(i: i64, j: i64, x0: i64, x1: i64, y0: i64, y1: i64) -> bool {
    (x0..=x1).contains(&i) && (y0..=y1).contains(&j)
}

// spec: GEN-219, TEST-209
#[test]
fn a_closed_basin_keeps_its_h1_level() {
    let s = Scene {
        z: Box::new(|i, j| if pit(i, j, 6, 10, 6, 10) { 1.0 } else { 5.0 }),
        sea: Box::new(|_, _| false),
        zone: Box::new(|i, j| pit(i, j, 6, 10, 6, 10).then_some(1)),
    };
    let r = levels(&s, &[LakeLevel { id: 1, level: 3.0 }], false);
    assert_eq!(r.level.get(&1), Some(&3.0));
    assert!(r.dropped.is_empty() && r.excluded.is_empty() && r.lowered == 0);
}

// spec: GEN-219, TEST-209
#[test]
fn a_lake_on_a_plain_that_slopes_to_the_sea_is_dropped() {
    // the sea at x < 3, then a ramp rising 0.2 m a cell to 2.3 m at the zone (x 11 to 14): every seed stands on the slope, so none holds water against the sea
    let s = Scene {
        z: Box::new(|i, _| if i < 3 { -1.0 } else { 0.2 * (i - 3) as f64 + 0.1 }),
        sea: Box::new(|i, _| i < 3),
        zone: Box::new(|i, j| pit(i, j, 11, 14, 6, 10).then_some(1)),
    };
    let r = levels(&s, &[LakeLevel { id: 1, level: 3.0 }], false);
    assert!(r.dropped.contains(&1), "dropped: {r:?}");
    assert!(r.level.is_empty());
}

// spec: GEN-219, TEST-209
#[test]
fn a_pit_whose_sill_to_the_sea_is_under_its_level_is_lowered_to_the_sill() {
    // a pit at 1 m behind a corridor whose sill is 2 m, the sea beyond: the H1 level of 3 m is above the fine sill
    let s = Scene {
        z: Box::new(|i, j| {
            if pit(i, j, 8, 11, 6, 9) {
                1.0
            } else if j == 7 && (3..8).contains(&i) {
                2.0
            } else if i < 3 {
                -1.0
            } else {
                5.0
            }
        }),
        sea: Box::new(|i, _| i < 3),
        zone: Box::new(|i, j| pit(i, j, 8, 11, 6, 9).then_some(1)),
    };
    let r = levels(&s, &[LakeLevel { id: 1, level: 3.0 }], false);
    assert_eq!(r.level.get(&1), Some(&2.0), "{r:?}");
    assert_eq!(r.lowered, 1);
    assert!(r.excluded.is_empty());
}

fn pair(sill: f64) -> Scene {
    // two pits at 1 m, lake 1 (x 3 to 5) and lake 2 (x 10 to 12), joined along y = 7 by a path whose highest cell is `sill`; ridges of 5 m elsewhere
    Scene {
        z: Box::new(move |i, j| {
            if pit(i, j, 3, 5, 6, 8) || pit(i, j, 10, 12, 6, 8) {
                1.0
            } else if j == 7 && (6..10).contains(&i) {
                sill
            } else {
                5.0
            }
        }),
        sea: Box::new(|_, _| false),
        zone: Box::new(|i, j| {
            if pit(i, j, 3, 5, 6, 8) {
                Some(1)
            } else if pit(i, j, 10, 12, 6, 8) {
                Some(2)
            } else {
                None
            }
        }),
    }
}

// spec: GEN-219, TEST-209
#[test]
fn two_lakes_joined_below_both_levels_stand_at_the_lower_level() {
    let r = levels(&pair(1.5), &[LakeLevel { id: 1, level: 3.0 }, LakeLevel { id: 2, level: 2.0 }], false);
    assert_eq!((r.level.get(&1), r.level.get(&2)), (Some(&2.0), Some(&2.0)), "{r:?}");
    assert_eq!(r.lowered, 1);
}

// spec: GEN-219, TEST-209
#[test]
fn a_lake_above_a_sill_over_the_lower_lake_is_capped_at_the_sill() {
    let r = levels(&pair(2.5), &[LakeLevel { id: 1, level: 3.0 }, LakeLevel { id: 2, level: 2.0 }], false);
    assert_eq!((r.level.get(&1), r.level.get(&2)), (Some(&2.5), Some(&2.0)), "{r:?}");
}

// spec: GEN-219, TEST-209
#[test]
fn a_sill_above_both_levels_changes_nothing() {
    let r = levels(&pair(3.5), &[LakeLevel { id: 1, level: 3.0 }, LakeLevel { id: 2, level: 2.0 }], false);
    assert_eq!((r.level.get(&1), r.level.get(&2)), (Some(&3.0), Some(&2.0)), "{r:?}");
    assert_eq!(r.lowered, 0);
}

// spec: GEN-219, TEST-209, CON-14
#[test]
fn the_levels_do_not_depend_on_the_order_of_the_seeds_or_the_lake_list() {
    let lakes = [LakeLevel { id: 1, level: 3.0 }, LakeLevel { id: 2, level: 2.0 }];
    let rev = [lakes[1], lakes[0]];
    for sill in [1.5, 2.5, 3.5] {
        let a = levels(&pair(sill), &lakes, false);
        assert_eq!(a, levels(&pair(sill), &lakes, true));
        assert_eq!(a, levels(&pair(sill), &rev, false));
    }
}

// spec: GEN-219, TEST-209
#[test]
fn an_inland_depression_under_the_sea_level_is_a_wall_and_not_the_sea() {
    // a pit joined to a depression whose base is under the sea but which the land encloses: it drains nothing
    let s = Scene {
        z: Box::new(|i, j| {
            if pit(i, j, 8, 11, 6, 9) {
                1.0
            } else if pit(i, j, 6, 7, 7, 7) {
                -0.5
            } else {
                5.0
            }
        }),
        sea: Box::new(|i, j| pit(i, j, 6, 7, 7, 7)),
        zone: Box::new(|i, j| pit(i, j, 8, 11, 6, 9).then_some(1)),
    };
    let r = levels(&s, &[LakeLevel { id: 1, level: 3.0 }], false);
    assert_eq!(r.level.get(&1), Some(&3.0), "{r:?}");
}

// spec: GEN-219, TEST-209
#[test]
fn the_ground_of_the_lower_lakes_zone_above_its_level_is_a_sill_the_upper_lake_cannot_pass() {
    // as `pair` with a sill of 1.5 m, but the lower lake's zone also holds the path's last cell at 2.8 m (a ring or bowl cell above its level 2.0): the upper lake cannot stand under 2.8 m
    let mut s = pair(1.5);
    let base_z = s.z;
    let base_zone = s.zone;
    s.z = Box::new(move |i, j| if (i, j) == (9, 7) { 2.8 } else { base_z(i, j) });
    s.zone = Box::new(move |i, j| if (i, j) == (9, 7) { Some(2) } else { base_zone(i, j) });
    let r = levels(&s, &[LakeLevel { id: 1, level: 3.0 }, LakeLevel { id: 2, level: 2.0 }], false);
    assert_eq!((r.level.get(&1), r.level.get(&2)), (Some(&2.8), Some(&2.0)), "{r:?}");
}

// spec: GEN-219, TEST-209
#[test]
fn a_lake_with_a_closed_part_and_a_draining_part_keeps_its_level_and_the_draining_seeds_are_not_water() {
    // the zone holds a pit enclosed by ridges (x 10 to 12) and a strip on the slope to the sea (x 5 and 6): the lake keeps 3 m, and the slope's seeds are excluded
    let s = Scene {
        z: Box::new(|i, j| {
            if pit(i, j, 10, 12, 6, 8) {
                1.0
            } else if i < 3 {
                -1.0
            } else if (3..=8).contains(&i) && (5..=9).contains(&j) {
                0.2 * (i - 3) as f64 + 0.1
            } else {
                5.0
            }
        }),
        sea: Box::new(|i, _| i < 3),
        zone: Box::new(|i, j| if pit(i, j, 10, 12, 6, 8) || pit(i, j, 5, 6, 6, 8) { Some(1) } else { None }),
    };
    let r = levels(&s, &[LakeLevel { id: 1, level: 3.0 }], false);
    assert_eq!(r.level.get(&1), Some(&3.0), "{r:?}");
    assert!(r.dropped.is_empty());
    for j in 6..=8 {
        for i in 5..=6 {
            assert!(r.excluded.contains(&(i, j)), "the slope seed ({i}, {j}) is not water");
        }
        for i in 10..=12 {
            assert!(!r.excluded.contains(&(i, j)), "the pit seed ({i}, {j}) is water");
        }
    }
}
