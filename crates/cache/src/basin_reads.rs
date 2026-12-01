//! Basin reads of a gate window (TEST-181, S-Erosion-4 E1): the closed-basin numbers of the erosion gates over ALL land of a box, in place of the p95 of the depth over the basin cells.
//! The fill is the priority flood of a height grid whose outlets are the sea (a height at or below 0) and the grid's border; a basin is a connected set (8 neighbours) of cells deeper than
//! [`BASIN_MIN_DEPTH_M`] holding at least [`BASIN_MIN_CELLS`] cells. The reads count a basin by its cells inside the box that are land.
//! Removing a basin (raising its cells to the fill level) never worsens any read: the p95 over the basin cells, the gate's old statistic, does (it loses the shallow end of its population).
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// A depth at or below this is no basin (a flat's rounding).
pub const BASIN_MIN_DEPTH_M: f64 = 0.5;
/// A basin holds at least this many cells.
pub const BASIN_MIN_CELLS: usize = 16;
/// "Deep": the breach limit of the lake rules, a basin deeper than this.
pub const DEEP_BASIN_M: f64 = 500.0;

/// The box of a read: cells `x0..x1` by `y0..y1` of the grid (half open).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BasinBox {
    pub x0: usize,
    pub x1: usize,
    pub y0: usize,
    pub y1: usize,
}

impl BasinBox {
    /// The grid without a margin of `m` cells a side.
    pub fn inside(w: usize, h: usize, m: usize) -> BasinBox {
        BasinBox { x0: m, x1: w.saturating_sub(m), y0: m, y1: h.saturating_sub(m) }
    }
}

/// The reads over the land of a box. Shares are of the box's land cells. Every number is NaN when the box holds no land or a height of the grid is not finite.
#[derive(Clone, Copy, Debug)]
pub struct BasinReads {
    /// Land cells of the box (a height above 0).
    pub land_cells: usize,
    /// Basins with a land cell in the box.
    pub basins: usize,
    /// The share of the land that lies in a basin.
    pub basin_share: f64,
    /// The fill depth averaged over all land of the box (0 outside a basin: a pit of fewer than 16 cells or of 0.5 m or less is none), metres.
    pub mean_fill_depth: f64,
    /// Basins whose deepest land cell in the box is deeper than [`DEEP_BASIN_M`], and the share of the land they hold.
    pub deep_basins: usize,
    pub deep_share: f64,
    /// The deepest fill depth of the box's land, metres.
    pub deepest: f64,
}

/// The basins of a candidate against a reference (`main`) over the box's land.
#[derive(Clone, Copy, Debug)]
pub struct Deepened {
    /// Candidate basins whose deepest depth exceeds the reference's deepest depth over the same cells by more than the limit.
    pub basins: usize,
    /// The largest such excess over all candidate basins (0 when none is deeper), metres.
    pub worst_excess: f64,
}

#[derive(Clone, Copy, PartialEq)]
struct Level(f64);
impl Eq for Level {}
impl PartialOrd for Level {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Level {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&o.0)
    }
}

/// The fill depth of every cell of a `w` x `h` grid: the height the priority flood fills to, minus the height. Outlets are the border and every cell at or below 0 m; they have depth 0.
/// A non-finite height gives an empty vector (no read is made of such a grid).
pub fn fill_depths(z: &[f64], w: usize, h: usize) -> Vec<f64> {
    assert!(z.len() == w * h && w > 0 && h > 0, "a grid of w x h cells");
    assert!(w * h <= u32::MAX as usize, "cell indices are u32");
    if z.iter().any(|v| !v.is_finite()) {
        return Vec::new();
    }
    let n = w * h;
    let mut filled = z.to_vec();
    let mut seen = vec![false; n];
    let mut heap: BinaryHeap<Reverse<(Level, u32)>> = BinaryHeap::new();
    for c in 0..n {
        let (x, y) = (c % w, c / w);
        if x == 0 || y == 0 || x + 1 == w || y + 1 == h || z[c] <= 0.0 {
            seen[c] = true;
            heap.push(Reverse((Level(z[c]), c as u32)));
        }
    }
    while let Some(Reverse((Level(f), c))) = heap.pop() {
        let c = c as usize;
        let (x, y) = (c % w, c / w);
        for dy in [-1i64, 0, 1] {
            for dx in [-1i64, 0, 1] {
                let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                if (dx == 0 && dy == 0) || nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                    continue;
                }
                let nb = ny as usize * w + nx as usize;
                if !seen[nb] {
                    seen[nb] = true;
                    filled[nb] = z[nb].max(f);
                    heap.push(Reverse((Level(filled[nb]), nb as u32)));
                }
            }
        }
    }
    filled.iter().zip(z).map(|(f, v)| f - v).collect()
}

/// The basin of every cell: 0 outside a basin, else the label (from 1) of its connected set of cells deeper than [`BASIN_MIN_DEPTH_M`] when the set holds at least [`BASIN_MIN_CELLS`] cells.
pub fn basin_labels(depth: &[f64], w: usize, h: usize) -> (Vec<u32>, usize) {
    assert!(depth.len() == w * h);
    let mut label = vec![0u32; w * h];
    let mut mark = vec![false; w * h];
    let (mut next, mut stack, mut cells) = (0u32, Vec::new(), Vec::new());
    for s in 0..w * h {
        if mark[s] || depth[s] <= BASIN_MIN_DEPTH_M {
            continue;
        }
        mark[s] = true;
        stack.push(s);
        cells.clear();
        while let Some(c) = stack.pop() {
            cells.push(c);
            let (x, y) = (c % w, c / w);
            for dy in [-1i64, 0, 1] {
                for dx in [-1i64, 0, 1] {
                    let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                    if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                        continue;
                    }
                    let nb = ny as usize * w + nx as usize;
                    if !mark[nb] && depth[nb] > BASIN_MIN_DEPTH_M {
                        mark[nb] = true;
                        stack.push(nb);
                    }
                }
            }
        }
        if cells.len() >= BASIN_MIN_CELLS {
            next += 1;
            for &c in &cells {
                label[c] = next;
            }
        }
    }
    (label, next as usize)
}

fn land_in_box(z: &[f64], w: usize, b: BasinBox) -> impl Iterator<Item = usize> + '_ {
    (b.y0..b.y1).flat_map(move |y| (b.x0..b.x1).map(move |x| y * w + x)).filter(move |&c| z[c] > 0.0)
}

/// The basin reads of the land of `b` on the grid `z` (`w` x `h`).
pub fn basin_reads(z: &[f64], w: usize, h: usize, b: BasinBox) -> BasinReads {
    assert!(b.x0 <= b.x1 && b.x1 <= w && b.y0 <= b.y1 && b.y1 <= h, "a box inside the grid");
    let nan = BasinReads {
        land_cells: 0,
        basins: 0,
        basin_share: f64::NAN,
        mean_fill_depth: f64::NAN,
        deep_basins: 0,
        deep_share: f64::NAN,
        deepest: f64::NAN,
    };
    let depth = fill_depths(z, w, h);
    if depth.is_empty() {
        return nan;
    }
    let (label, count) = basin_labels(&depth, w, h);
    let (mut land, mut in_basin, mut sum, mut deepest) = (0usize, 0usize, 0.0f64, 0.0f64);
    let mut cells = vec![0usize; count + 1];
    let mut top = vec![0.0f64; count + 1];
    for c in land_in_box(z, w, b) {
        land += 1;
        let l = label[c] as usize;
        if l > 0 {
            sum += depth[c];
            deepest = deepest.max(depth[c]);
            in_basin += 1;
            cells[l] += 1;
            top[l] = top[l].max(depth[c]);
        }
    }
    if land == 0 {
        return nan;
    }
    let (mut basins, mut deep, mut deep_cells) = (0usize, 0usize, 0usize);
    for l in 1..=count {
        if cells[l] > 0 {
            basins += 1;
            if top[l] > DEEP_BASIN_M {
                deep += 1;
                deep_cells += cells[l];
            }
        }
    }
    let n = land as f64;
    BasinReads {
        land_cells: land,
        basins,
        basin_share: in_basin as f64 / n,
        mean_fill_depth: sum / n,
        deep_basins: deep,
        deep_share: deep_cells as f64 / n,
        deepest,
    }
}

/// The deepened-basin check: of the candidate's basins (their land cells in the box), those whose deepest depth exceeds `main`'s deepest depth over the same cells by more than `limit_m`.
/// A basin the reference does not have reads as its whole depth. Both grids are `w` x `h`; a non-finite height of either gives NaN `worst_excess`.
pub fn deepened_basins(cand: &[f64], main: &[f64], w: usize, h: usize, b: BasinBox, limit_m: f64) -> Deepened {
    let (dc, dm) = (fill_depths(cand, w, h), fill_depths(main, w, h));
    if dc.is_empty() || dm.is_empty() {
        return Deepened { basins: 0, worst_excess: f64::NAN };
    }
    assert!(b.x0 <= b.x1 && b.x1 <= w && b.y0 <= b.y1 && b.y1 <= h, "a box inside the grid");
    let (label, count) = basin_labels(&dc, w, h);
    let mut top_c = vec![0.0f64; count + 1];
    let mut top_m = vec![0.0f64; count + 1];
    let mut land = 0usize;
    for c in land_in_box(cand, w, b) {
        land += 1;
        let l = label[c] as usize;
        if l > 0 {
            top_c[l] = top_c[l].max(dc[c]);
            top_m[l] = top_m[l].max(dm[c]);
        }
    }
    if land == 0 {
        return Deepened { basins: 0, worst_excess: f64::NAN };
    }
    let (mut basins, mut worst) = (0usize, 0.0f64);
    for l in 1..=count {
        let excess = top_c[l] - top_m[l];
        if excess > limit_m {
            basins += 1;
        }
        worst = worst.max(excess);
    }
    Deepened { basins, worst_excess: worst }
}
