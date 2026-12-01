//! TEST-181: the basin reads of a gate window over all land, and the deepened-basin check.
use planet_cache::basin_reads::{
    basin_labels, basin_reads, deepened_basins, fill_depths, BasinBox, BasinReads, BASIN_MIN_CELLS, DEEP_BASIN_M,
};

const W: usize = 120;
const H: usize = 120;
const PLAIN: f64 = 2000.0;

/// A plain of 2,000 m with square pits of `side` cells whose floors lie `depth` below it: `(x, y, depth)`.
fn landscape(pits: &[(usize, usize, f64)], side: usize) -> Vec<f64> {
    let mut z = vec![PLAIN; W * H];
    for &(px, py, d) in pits {
        for y in py..py + side {
            for x in px..px + side {
                z[y * W + x] = PLAIN - d;
            }
        }
    }
    z
}

fn boxed() -> BasinBox {
    BasinBox::inside(W, H, 4)
}

/// 20 shallow pits (5 m) on a lattice, a medium one (50 m) and a deep one (700 m): the pits of the old statistic's counter-example.
fn pits() -> Vec<(usize, usize, f64)> {
    let mut v: Vec<(usize, usize, f64)> = (0..5).flat_map(|i| (0..4).map(move |j| (10 + 12 * i, 10 + 12 * j, 5.0))).collect();
    v.push((90, 20, 50.0));
    v.push((90, 60, 700.0));
    v
}

fn p95_over_basin_cells(z: &[f64]) -> f64 {
    let depth = fill_depths(z, W, H);
    let (label, _) = basin_labels(&depth, W, H);
    let b = boxed();
    let mut d: Vec<f64> =
        (b.y0..b.y1).flat_map(|y| (b.x0..b.x1).map(move |x| y * W + x)).filter(|&c| z[c] > 0.0 && label[c] > 0).map(|c| depth[c]).collect();
    d.sort_by(f64::total_cmp);
    d[((d.len() - 1) as f64 * 0.95) as usize]
}

fn no_worse(after: &BasinReads, before: &BasinReads) -> bool {
    after.basins <= before.basins
        && after.basin_share <= before.basin_share
        && after.mean_fill_depth <= before.mean_fill_depth
        && after.deep_basins <= before.deep_basins
        && after.deep_share <= before.deep_share
        && after.deepest <= before.deepest
}

// spec: TEST-181
#[test]
fn the_fill_depth_is_the_spill_level_minus_the_floor_and_the_outlets_are_the_border_and_the_sea() {
    // a pit of 1,000 m floor with a one-cell channel of 1,600 m to the left border: it fills to the channel's bed
    let mut z = landscape(&[(50, 50, 1000.0)], 7);
    for x in 0..50 {
        z[53 * W + x] = 1600.0;
    }
    let d = fill_depths(&z, W, H);
    assert_eq!(d[53 * W + 53], 600.0, "the floor: the channel's bed 1,600 minus the floor 1,000 m");
    assert_eq!(d[53 * W + 20], 0.0, "the channel itself drains");
    assert_eq!(d[10 * W + 10], 0.0, "the plain drains");
    // the same pit with a sea cell where the channel leaves the plain: the sea is an outlet too
    let mut s = landscape(&[(50, 50, 1000.0)], 7);
    for x in 40..50 {
        s[53 * W + x] = 1600.0;
    }
    s[53 * W + 39] = 1500.0;
    s[53 * W + 38] = -3.0;
    assert_eq!(fill_depths(&s, W, H)[53 * W + 53], 600.0, "a channel of 1,600 m to a sea cell drains the pit as the border does");
    // a non-finite height: no depth is read
    let mut nan = landscape(&[], 7);
    nan[7 * W + 7] = f64::NAN;
    assert!(fill_depths(&nan, W, H).is_empty());
}

// spec: TEST-181
#[test]
fn a_basin_is_a_connected_set_of_at_least_16_cells_deeper_than_half_a_metre_on_eight_neighbours() {
    let read = |pits: &[(usize, usize, f64)], side: usize| {
        let d = fill_depths(&landscape(pits, side), W, H);
        basin_labels(&d, W, H).1
    };
    assert_eq!(read(&[(40, 40, 30.0)], 4), 1, "16 cells are a basin");
    assert_eq!(BASIN_MIN_CELLS, 16);
    assert_eq!(read(&[(40, 40, 30.0)], 3), 0, "9 cells are none");
    assert_eq!(read(&[(40, 40, 0.4)], 5), 0, "a pit of 0.4 m is a rounding, not a basin");
    assert_eq!(read(&[(40, 40, 30.0), (44, 44, 30.0)], 4), 1, "two pits touching at a corner are one basin (8 neighbours)");
    assert_eq!(read(&[(40, 40, 30.0), (45, 45, 30.0)], 4), 2, "a one-cell gap separates them");
}

// spec: TEST-181
#[test]
fn the_reads_count_all_land_of_the_box_the_shares_are_of_the_land_and_nothing_measured_reads_nan() {
    let r = basin_reads(&landscape(&pits(), 7), W, H, boxed());
    let land = (W - 8) * (H - 8);
    assert_eq!(r.land_cells, land);
    assert_eq!(r.basins, 22);
    assert_eq!(r.deep_basins, 1, "only the 700 m pit is deeper than 500 m");
    assert_eq!(DEEP_BASIN_M, 500.0);
    assert_eq!(r.deepest, 700.0);
    let cells = 49.0;
    assert_eq!(r.basin_share, 22.0 * cells / land as f64);
    assert_eq!(r.deep_share, cells / land as f64);
    assert_eq!(r.mean_fill_depth, cells * (20.0 * 5.0 + 50.0 + 700.0) / land as f64);
    // no land in the box: a plain of sea
    let sea = basin_reads(&vec![-5.0; W * H], W, H, boxed());
    assert!(sea.basin_share.is_nan() && sea.mean_fill_depth.is_nan() && sea.deepest.is_nan());
    // a non-finite height anywhere in the grid
    let mut z = landscape(&pits(), 7);
    z[3] = f64::NEG_INFINITY;
    let bad = basin_reads(&z, W, H, boxed());
    assert!(bad.basin_share.is_nan() && bad.mean_fill_depth.is_nan() && bad.deepest.is_nan());
    assert!(deepened_basins(&z, &landscape(&pits(), 7), W, H, boxed(), 500.0).worst_excess.is_nan());
}

// spec: TEST-181
#[test]
fn removing_a_basin_never_worsens_any_read_where_the_old_p95_over_the_basin_cells_does() {
    let all = pits();
    let before = basin_reads(&landscape(&all, 7), W, H, boxed());
    for k in 0..all.len() {
        let mut rest = all.clone();
        rest.remove(k);
        let after = basin_reads(&landscape(&rest, 7), W, H, boxed());
        assert!(no_worse(&after, &before), "removing pit {k} {:?} worsened a read: {after:?} against {before:?}", all[k]);
        let d = deepened_basins(&landscape(&rest, 7), &landscape(&all, 7), W, H, boxed(), 0.0);
        assert_eq!(d.basins, 0, "removing pit {k} deepened a basin");
    }
    // the 20 shallow pits removed together: every read improves or holds, the old statistic gets 14 times worse
    let kept: Vec<_> = all.iter().copied().filter(|p| p.2 > 5.0).collect();
    let after = basin_reads(&landscape(&kept, 7), W, H, boxed());
    assert!(no_worse(&after, &before));
    assert!(after.mean_fill_depth < before.mean_fill_depth && after.basin_share < before.basin_share);
    let (p_before, p_after) = (p95_over_basin_cells(&landscape(&all, 7)), p95_over_basin_cells(&landscape(&kept, 7)));
    assert_eq!(
        (p_before, p_after),
        (50.0, 700.0),
        "the old statistic reads the terrain with fewer basins and no deeper one 14 times deeper"
    );
}

// spec: TEST-181
#[test]
fn a_basin_deeper_than_the_reference_by_more_than_the_limit_is_deepened_and_one_the_reference_lacks_reads_as_its_whole_depth() {
    let main = landscape(&pits(), 7);
    let mut deeper = pits();
    deeper[21].2 = 1300.0;
    let d = deepened_basins(&landscape(&deeper, 7), &main, W, H, boxed(), 500.0);
    assert_eq!((d.basins, d.worst_excess), (1, 600.0), "the 700 m pit dug to 1,300 m is 600 m deeper than main's");
    let d = deepened_basins(&landscape(&deeper, 7), &main, W, H, boxed(), 600.0);
    assert_eq!(d.basins, 0, "exactly the limit is not beyond it");
    // a new pit of 800 m where main has none
    let mut added = pits();
    added.push((30, 90, 800.0));
    let d = deepened_basins(&landscape(&added, 7), &main, W, H, boxed(), 500.0);
    assert_eq!((d.basins, d.worst_excess), (1, 800.0));
    // the candidate against itself
    assert_eq!(deepened_basins(&main, &main, W, H, boxed(), 0.0).basins, 0);
}

// spec: TEST-181
#[test]
fn a_pit_that_is_no_basin_adds_nothing_and_a_check_that_measured_nothing_reads_nan() {
    // a 3 x 3 pit of 100 m (9 cells) and a 5 x 5 pit of 0.4 m (25 cells) are no basin: no read moves
    let z = landscape(&[(40, 40, 100.0)], 3);
    let mut z = z;
    for y in 70..75 {
        for x in 70..75 {
            z[y * W + x] = PLAIN - 0.4;
        }
    }
    let r = basin_reads(&z, W, H, boxed());
    assert_eq!((r.basins, r.basin_share, r.mean_fill_depth, r.deepest, r.deep_basins), (0, 0.0, 0.0, 0.0, 0));
    // the deepened check over a box with no land, and over an empty box, measured nothing
    let main = landscape(&pits(), 7);
    assert!(deepened_basins(&vec![-5.0; W * H], &main, W, H, boxed(), 500.0).worst_excess.is_nan(), "a sea grid");
    let flat = BasinBox { x0: 20, x1: 20, y0: 4, y1: 100 };
    assert!(deepened_basins(&main, &main, W, H, flat, 500.0).worst_excess.is_nan(), "an empty box");
}

// spec: TEST-181
#[test]
#[should_panic(expected = "a box inside the grid")]
fn the_deepened_check_refuses_a_box_outside_the_grid() {
    let main = landscape(&pits(), 7);
    deepened_basins(&main, &main, W, H, BasinBox { x0: 4, x1: W + 5, y0: 4, y1: 100 }, 500.0);
}

// spec: TEST-181
#[test]
fn a_pit_of_the_reference_that_is_no_basin_still_counts_as_its_depth() {
    // main has a 3 x 3 pit of 600 m (9 cells: no basin); the candidate widens it to 7 x 7 at 1,000 m: 400 m deeper than main's fill over the same cells, not 1,000 m
    let main = landscape(&[(40, 40, 600.0)], 3);
    let cand = landscape(&[(40, 40, 1000.0)], 7);
    let d = deepened_basins(&cand, &main, W, H, boxed(), 500.0);
    assert_eq!((d.basins, d.worst_excess), (0, 400.0));
}
