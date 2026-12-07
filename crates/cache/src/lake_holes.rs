//! The lake hole read (GEN-209, TEST-199, S-Erosion-8 E4): over a grid of the stored surface `B + L`, the lakes' wet mask and their bowl mask, the cells that stand under a lake's level, join that lake's water through
//! cells under the level and are in no bowl. The read is a flood of its own, independent of the bake's fill rule: from the wet cells of each lake it walks the 8 neighbours of cells under the lake's level that no
//! other lake's mask holds, to any distance within the grid. A cell it reaches that the bowl mask does not hold is a hole; the read splits out those joined through corners only and those farther than the bake's
//! reach. A cell under the level near a bowl that no path joins to the water is a pocket: inside when a ring of one lake's bowl closes round it and the piece is at most POCKET_MAX_CELLS across (the rim floor of GEN-206 is all that holds it off the water),
//! outside when the ground round it is open (behind a ridge: dry by the connected rule).
//!
//! Pure and deterministic (CON-14): the report depends on the grid, the masks and the lake table, not on a thread count. [`commit_holes`] reads a commit's box into it.

use std::collections::HashMap;

use crate::lake_read::CommitLakes;
use crate::lake_rims::{rim_lakes, RimLake};

use planet_core::{Face, Vec3};
use planet_generators::bake::lakes::Lake;
use planet_generators::bake::tile::TileId as PassTile;
use planet_generators::bake::water_mask::NO_LAKE;

/// How many steps the bake's fill walks from the water at most: a longer path is a hole the fill leaves (GEN-209).
pub use planet_generators::bake::water_mask::{HOLE_REACH_CELLS, POCKET_MAX_CELLS};

/// The level difference (metres) above which two lakes' wet cells side by side are a step in the water surface (the rim census's epsilon, one step of the stored change, `QUANT_STEP_M`).
pub const LAKE_STEP_M: f64 = 0.25;

/// How near a bowl a cell under the level must lie to be counted as a pocket, in cells.
pub const POCKET_NEAR_CELLS: usize = 16;

/// The cells a read looks at: `w x h` heights of `B + L` in metres, the wet label and the bowl label of each cell ([`NO_LAKE`] for none), row-major, and the steps the bake's fill reaches. Cell `(0, 0)` is the
/// face's local cell `origin`.
#[derive(Clone, Copy, Debug)]
pub struct HoleGrid<'a> {
    pub w: usize,
    pub h: usize,
    pub z: &'a [f64],
    pub wet: &'a [u64],
    pub bowl: &'a [u64],
    pub origin: (i64, i64),
    /// The steps the fill reaches: `min(halo, HOLE_REACH_CELLS)` of the commit's tiles.
    pub reach: usize,
    /// The guards of the bed (GEN-214): per cell, whether its base `B` is above the sea level (a flood does not enter an unlabelled cell that is not); empty for every cell land.
    pub land: &'a [bool],
    /// The H1 cell `(i, j)` of the spill of each overflowing lake, and the local cells to an H1 cell (0: no spill guard): a flood does not enter the spill cell of the lake it walks for.
    pub spill: &'a [(u64, (i64, i64))],
    pub ratio: i64,
}

/// The result of a read.
#[derive(Clone, Debug, PartialEq)]
pub struct HoleReport {
    /// Hole cells over all lakes (joined to the water through 8 neighbours, at any distance).
    pub hole_cells: usize,
    /// Of them, the cells farther than the fill's reach in steps: the fill cannot take them.
    pub beyond_reach: usize,
    /// Of them, the cells joined through corners only (8 neighbours but not 4): the same look from above as the others.
    pub diagonal_only: usize,
    /// Cells under a level near a bowl that no path joins to the water and that a ring of one lake's bowl closes round (GEN-209: held off the water by the rim floor alone).
    pub pockets_inside: usize,
    /// The same with open ground round them: behind a ridge, dry by the connected rule.
    pub pockets_outside: usize,
    /// Per lake id: its hole cells, sorted by id.
    pub by_lake: Vec<(u64, usize)>,
    /// The first hole cell of each of the first lakes, in the face's local cells (the grid's origin added), at most [`HoleReport::LISTED`] lakes.
    pub first: Vec<(u64, (i64, i64))>,
    /// The cells whose label is not the label of a listed lake.
    pub unknown_cells: usize,
    /// Wet cells with a dry 8-neighbour whose `B` is at or under the sea level and that no lake holds: a lake's water beside the sea's, at another level (a step in the water surface). Zero without the `land` guard.
    pub sea_step_cells: usize,
    /// Wet cells beside the wet cell of another lake whose level differs by more than [`LAKE_STEP_M`]: a step in the water surface where two beds meet (the lower id took the cells they both reach, GEN-214). A record.
    pub lake_step_cells: usize,
    /// Wet cells with an 8-neighbour of no height (the edge of the commit's cell set or of the grid): the region-edge limit of GEN-214, a record.
    pub edge_cells: usize,
}

impl HoleReport {
    /// The lakes whose first hole is listed.
    pub const LISTED: usize = 8;

    /// The hole cells within the fill's reach: what the fill must take.
    pub fn within_reach(&self) -> usize {
        self.hole_cells - self.beyond_reach
    }

    /// `Ok` when no hole lies within the fill's reach and no pocket is closed in by a bowl; else one line per lake that has holes, naming a cell.
    pub fn check(&self) -> Result<(), String> {
        if self.within_reach() == 0 && self.pockets_inside == 0 {
            return Ok(());
        }
        let mut lines: Vec<String> = self
            .by_lake
            .iter()
            .map(|(id, n)| {
                let at = self.first.iter().find(|f| f.0 == *id).map_or(String::new(), |f| format!(", the first at {:?}", f.1));
                format!("lake {id}: {n} hole cells under the level joined to its water and in no bowl{at}")
            })
            .collect();
        if self.pockets_inside > 0 {
            lines.push(format!("{} cells under a level in pockets a ring of one lake's bowl closes round", self.pockets_inside));
        }
        Err(lines.join("\n"))
    }
}

/// Reads the holes and the pockets of every lake of the grid.
pub fn lake_holes(g: &HoleGrid, lakes: &[RimLake]) -> HoleReport {
    assert!(
        g.z.len() == g.w * g.h && g.wet.len() == g.w * g.h && g.bowl.len() == g.w * g.h,
        "one height and two labels per cell of the {} x {} grid",
        g.w,
        g.h
    );
    let n = g.w * g.h;
    let mut ids: Vec<(u64, f64)> = lakes.iter().map(|l| (l.id, l.level_m)).collect();
    ids.sort_unstable_by_key(|l| l.0);
    let known: HashMap<u64, f64> = ids.iter().copied().collect();
    let unknown_cells = (0..n)
        .filter(|&i| (g.wet[i] != NO_LAKE && !known.contains_key(&g.wet[i])) || (g.bowl[i] != NO_LAKE && !known.contains_key(&g.bowl[i])))
        .count();
    // `taken` holds the lake id that owns a hole cell (the lowest id whose flood reaches it); one cell counts once.
    let mut taken = vec![NO_LAKE; n];
    let mut by_lake: Vec<(u64, usize)> = Vec::new();
    let mut first_cell: HashMap<u64, (i64, i64)> = HashMap::new();
    let (mut hole_cells, mut beyond_reach, mut diagonal_only) = (0usize, 0usize, 0usize);
    let mut dist4 = vec![u32::MAX; n];
    let mut dist8 = vec![u32::MAX; n];
    let mut queue: Vec<u32> = Vec::new();
    for &(l, lvl) in &ids {
        let spill_h1 = g.spill.iter().find(|s| s.0 == l).map(|s| s.1);
        let mut walk = |dist: &mut Vec<u32>, eight: bool| {
            dist.fill(u32::MAX);
            queue.clear();
            for (i, d) in dist.iter_mut().enumerate() {
                if g.wet[i] == l && g.z[i].is_finite() && g.z[i] < lvl {
                    *d = 0;
                    queue.push(i as u32);
                }
            }

            let mut head = 0;
            while head < queue.len() {
                let c = queue[head] as usize;
                head += 1;
                let (x, y) = ((c % g.w) as i64, (c / g.w) as i64);
                for (dx, dy) in
                    [(-1i64, 0i64), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)].iter().take(if eight { 8 } else { 4 })
                {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx < 0 || ny < 0 || nx >= g.w as i64 || ny >= g.h as i64 {
                        continue;
                    }
                    let m = ny as usize * g.w + nx as usize;
                    let other = |lab: u64| lab != NO_LAKE && lab != l;
                    // GEN-214's guards on a cell no mask holds: the sea (`B` at or under it) and the H1 cell of the lake's own spill
                    let guarded = g.wet[m] == NO_LAKE
                        && g.bowl[m] == NO_LAKE
                        && ((!g.land.is_empty() && !g.land[m])
                            || (g.ratio > 0
                                && spill_h1 == Some((((g.origin.0 + nx).div_euclid(g.ratio)), ((g.origin.1 + ny).div_euclid(g.ratio))))));
                    if dist[m] == u32::MAX && g.z[m].is_finite() && g.z[m] < lvl && !other(g.wet[m]) && !other(g.bowl[m]) && !guarded {
                        dist[m] = dist[c] + 1;
                        queue.push(m as u32);
                    }
                }
            }
        };
        walk(&mut dist4, false);
        walk(&mut dist8, true);
        let mut count = 0usize;
        for i in 0..n {
            if g.bowl[i] != NO_LAKE || g.wet[i] != NO_LAKE || dist8[i] == u32::MAX || taken[i] != NO_LAKE {
                continue;
            }
            taken[i] = l;
            count += 1;
            hole_cells += 1;
            if dist8[i] as usize > g.reach {
                beyond_reach += 1;
            }
            if dist4[i] == u32::MAX {
                diagonal_only += 1;
            }
            first_cell.entry(l).or_insert((g.origin.0 + (i % g.w) as i64, g.origin.1 + (i / g.w) as i64));
        }
        if count > 0 {
            by_lake.push((l, count));
        }
    }
    let (pockets_inside, pockets_outside) = pockets(g, &known, &taken);
    let first: Vec<(u64, (i64, i64))> = by_lake.iter().take(HoleReport::LISTED).map(|(id, _)| (*id, first_cell[id])).collect();
    // GEN-214's two limits, read off the wet cells: beside the sea at another level, and at the edge of the cell set.
    let (mut sea_step_cells, mut edge_cells, mut lake_step_cells) = (0usize, 0usize, 0usize);
    for i in 0..n {
        if g.wet[i] == NO_LAKE {
            continue;
        }
        let (x, y) = ((i % g.w) as i64, (i / g.w) as i64);
        let (mut sea, mut edge, mut step) = (false, false, false);
        for dy in -1i64..=1 {
            for dx in -1i64..=1 {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0 || ny < 0 || nx >= g.w as i64 || ny >= g.h as i64 {
                    edge = true;
                    continue;
                }
                let m = ny as usize * g.w + nx as usize;
                if g.wet[m] != NO_LAKE && g.wet[m] != g.wet[i] {
                    if let (Some(a), Some(b)) = (known.get(&g.wet[i]), known.get(&g.wet[m])) {
                        step |= (a - b).abs() > LAKE_STEP_M;
                    }
                }
                if !g.z[m].is_finite() {
                    edge = true;
                } else if g.wet[m] == NO_LAKE && g.bowl[m] == NO_LAKE && !g.land.is_empty() && !g.land[m] {
                    sea = true;
                }
            }
        }
        sea_step_cells += usize::from(sea);
        edge_cells += usize::from(edge);
        lake_step_cells += usize::from(step);
    }
    HoleReport {
        hole_cells,
        beyond_reach,
        diagonal_only,
        pockets_inside,
        pockets_outside,
        by_lake,
        first,
        unknown_cells,
        sea_step_cells,
        edge_cells,
        lake_step_cells,
    }
}

/// The pockets: cells under the level of a lake whose bowl lies within [`POCKET_NEAR_CELLS`] cells, in no mask and no hole (`taken`), split by whether a ring of one lake's bowl closes round the cell's piece of
/// unmasked ground (inside) or the ground is open to the edge of the grid, to a cell with no height or to ground beside no bowl (outside).
fn pockets(g: &HoleGrid, level: &HashMap<u64, f64>, taken: &[u64]) -> (usize, usize) {
    let (w, h, n) = (g.w, g.h, g.w * g.h);
    let r = POCKET_NEAR_CELLS;
    // the highest level of a bowl within `r` cells (Chebyshev) of each cell, as a separable sliding maximum
    let own: Vec<f64> = (0..n)
        .map(|i| if g.bowl[i] == NO_LAKE { f64::NEG_INFINITY } else { level.get(&g.bowl[i]).map_or(f64::NEG_INFINITY, |&v| v) })
        .collect();
    let mut rows = vec![f64::NEG_INFINITY; n];
    for y in 0..h {
        for x in 0..w {
            let (lo, hi) = (x.saturating_sub(r), (x + r).min(w - 1));
            rows[y * w + x] = own[y * w + lo..=y * w + hi].iter().copied().fold(f64::NEG_INFINITY, f64::max);
        }
    }
    let mut near = vec![f64::NEG_INFINITY; n];
    for x in 0..w {
        for y in 0..h {
            let (lo, hi) = (y.saturating_sub(r), (y + r).min(h - 1));
            near[y * w + x] = (lo..=hi).map(|k| rows[k * w + x]).fold(f64::NEG_INFINITY, f64::max);
        }
    }
    // the pieces of unmasked ground (8 neighbours): enclosed by one lake's bowl, or open
    let unmasked = |i: usize| g.bowl[i] == NO_LAKE && g.wet[i] == NO_LAKE;
    let mut piece = vec![u32::MAX; n];
    let mut enclosed: Vec<bool> = Vec::new();
    let mut closing: Vec<u64> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    for s in 0..n {
        if !unmasked(s) || piece[s] != u32::MAX {
            continue;
        }
        let id = enclosed.len() as u32;
        let (mut open, mut ring_lake) = (false, NO_LAKE);
        let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0usize, 0usize);
        piece[s] = id;
        stack.push(s);
        while let Some(c) = stack.pop() {
            if !g.z[c].is_finite() {
                open = true;
            }
            let (x, y) = ((c % w) as i64, (c / w) as i64);
            (x0, y0, x1, y1) = (x0.min(c % w), y0.min(c / w), x1.max(c % w), y1.max(c / w));
            for dy in -1i64..=1 {
                for dx in -1i64..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let (nx, ny) = (x + dx, y + dy);
                    if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                        open = true;
                        continue;
                    }
                    let m = ny as usize * w + nx as usize;
                    if unmasked(m) {
                        if piece[m] == u32::MAX {
                            piece[m] = id;
                            stack.push(m);
                        }
                    } else {
                        let lab = if g.bowl[m] != NO_LAKE { g.bowl[m] } else { g.wet[m] };
                        if ring_lake == NO_LAKE {
                            ring_lake = lab;
                        } else if ring_lake != lab {
                            open = true;
                        }
                    }
                }
            }
        }
        // a closed piece wider than the fill takes (POCKET_MAX_CELLS across) is dry by the rule: it counts with the open ground
        enclosed.push(!open && ring_lake != NO_LAKE && x1 - x0 < POCKET_MAX_CELLS && y1 - y0 < POCKET_MAX_CELLS);
        closing.push(ring_lake);
    }
    let (mut inside, mut outside) = (0usize, 0usize);
    for i in 0..n {
        if !unmasked(i) || taken[i] != NO_LAKE || !g.z[i].is_finite() {
            continue;
        }
        let p = piece[i] as usize;
        if enclosed[p] {
            // GEN-209 fills a closed piece under the level of the lake that closes it (a cascade's higher neighbour does not count)
            if level.get(&closing[p]).is_some_and(|&l| g.z[i] < l) {
                inside += 1;
            }
        } else if g.z[i] < near[i] {
            outside += 1;
        }
    }
    (inside, outside)
}

/// The hole read of a commit's box: the tiles `tiles` of `face` (a tile the commit does not hold reads as no height and no water), `B + L` as the runtime reads it (`base` at the cell centre plus the stored
/// change) and the commit's wet and bowl masks and basin tables.
pub fn commit_holes(
    lakes: &CommitLakes,
    base: &(dyn Fn(Vec3) -> f64 + Sync),
    face: Face,
    tiles: &[PassTile],
    ratio: i64,
) -> Result<HoleReport, String> {
    let (g, t) = (lakes.l_spec().grid, lakes.l_spec().grid.tile);
    let on_face: Vec<PassTile> = tiles.iter().copied().filter(|id| id.face == face).collect();
    let (Some(ti0), Some(tj0)) = (on_face.iter().map(|id| id.ti).min(), on_face.iter().map(|id| id.tj).min()) else {
        return Err(format!("no tile of face {} to read", face.0));
    };
    let (ti1, tj1) = (on_face.iter().map(|id| id.ti).max().unwrap_or(ti0), on_face.iter().map(|id| id.tj).max().unwrap_or(tj0));
    let (w, h) = ((ti1 - ti0 + 1) as usize * t, (tj1 - tj0 + 1) as usize * t);
    let mut z = vec![f64::NAN; w * h];
    let mut wet = vec![NO_LAKE; w * h];
    let mut bowl = vec![NO_LAKE; w * h];
    for &id in &on_face {
        let Some(tile) = lakes.l_tile(id)? else { continue };
        let (mask, bowl_mask) = (lakes.mask(id)?, lakes.bowl(id)?);
        let (i0, j0) = (i64::from(id.ti) * t as i64, i64::from(id.tj) * t as i64);
        let (x0, y0) = ((id.ti - ti0) as usize * t, (id.tj - tj0) as usize * t);
        for k in 0..t * t {
            let at = (y0 + k / t) * w + x0 + k % t;
            z[at] = base(g.direction(face, i0 + (k % t) as i64, j0 + (k / t) as i64)) + f64::from(tile.core[k]);
            if let Some(m) = &mask {
                wet[at] = m[k];
            }
            if let Some(m) = &bowl_mask {
                bowl[at] = m[k];
            }
        }
    }
    let table: Vec<Lake> = (0..6u8).flat_map(|f| lakes.table(Face(f)).iter().cloned()).collect();
    let sea = lakes.l_spec().k7.pass2.sea_level;
    let land: Vec<bool> = (0..w * h)
        .map(|c| {
            let (gi, gj) = (i64::from(ti0) * t as i64 + (c % w) as i64, i64::from(tj0) * t as i64 + (c / w) as i64);
            base(g.direction(face, gi, gj)) > sea
        })
        .collect();
    let spill: Vec<(u64, (i64, i64))> = table
        .iter()
        .filter(|l| l.overflows)
        .map(|l| (l.id, planet_generators::bake::lakes::spill_cell(l.spill_id, g.cells as i64 / ratio)))
        .collect();
    let grid = HoleGrid {
        land: &land,
        spill: &spill,
        ratio,
        w,
        h,
        z: &z,
        wet: &wet,
        bowl: &bowl,
        origin: (i64::from(ti0) * t as i64, i64::from(tj0) * t as i64),
        reach: lakes.l_spec().grid.halo.min(HOLE_REACH_CELLS),
    };
    Ok(lake_holes(&grid, &rim_lakes(&table, g.cells as i64 / ratio)))
}
