//! The lake rim read (TEST-183, S-Erosion-5 E2): over a grid of the final surface `B + L` and the lake label of each cell, the lowest cell of each lake's rim stands at or above the lake's level.
//! A rim cell is a dry cell with a wet cell of the lake among its 8 neighbours (the neighbourhood of the water mask's ring, GEN-167). A rim lower than the level is water that stands above its
//! shore: a cut lake or a floating shore (REND-069's family). The read judges nothing outside the grid, and a rim cell with no height is counted, not judged.
//!
//! The spill cells of an overflowing lake are excepted: the lake's outlet leaves through the H1 cell of `spill_id`, where K7 cuts the river's channel below the level on purpose. The exception is
//! the rim cells inside that one H1 cell.
//!
//! Pure and deterministic (CON-14): the report depends on the grid, the labels and the lake table, not on the order of the table or on a thread count. [`commit_rims`] reads a commit's box into it.

use std::collections::HashMap;

use crate::lake_read::CommitLakes;

use planet_core::{Face, Vec3};
use planet_generators::bake::lakes::Lake;
use planet_generators::bake::tile::TileId as PassTile;
use planet_generators::bake::tile::QUANT_STEP_M;
use planet_generators::bake::water_mask::NO_LAKE;

/// A rim at most this far under its lake's level is a pass: one step of the stored L's grid (the mask is decided on the stored surface, and the read sees it rounded to 0.25 m).
pub const RIM_EPSILON_M: f64 = QUANT_STEP_M as f64;

/// The cells a read looks at: `w x h` heights of `B + L` in metres and one lake label per cell ([`NO_LAKE`] for a dry cell), row-major. Cell `(0, 0)` is the face's local cell `origin`;
/// `ratio` local cells make one H1 cell (the unit of a spill cell). A height that is not finite is no reading.
#[derive(Clone, Copy, Debug)]
pub struct RimGrid<'a> {
    pub w: usize,
    pub h: usize,
    pub z: &'a [f32],
    pub label: &'a [u64],
    pub origin: (i64, i64),
    pub ratio: i64,
}

/// What a read needs of a lake: its id (the mask's label), its level and, when it overflows, the H1 cell `(i, j)` of its spill.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RimLake {
    pub id: u64,
    pub level_m: f64,
    pub spill: Option<(i64, i64)>,
}

/// The rim lakes of a basin table: the spill H1 cell is read from the global cell id (row in the high half, column in the low half) of a lake that overflows only. That is the id of the plane grid of a region
/// bake (`Grid::with_origin`, the face's own H1 coordinates); a compact cube grid files another id and is not read here.
pub fn rim_lakes(lakes: &[Lake]) -> Vec<RimLake> {
    lakes
        .iter()
        .map(|l| RimLake {
            id: l.id,
            level_m: l.level_m,
            spill: l.overflows.then_some(((l.spill_id & 0xffff_ffff) as i64, (l.spill_id >> 32) as i64)),
        })
        .collect()
}

/// The lowest judged rim cell of a lake that stands more than the epsilon under its level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RimViolation {
    pub lake: u64,
    /// The cell in the face's local cells (the grid's origin added).
    pub cell: (i64, i64),
    pub height_m: f64,
    pub level_m: f64,
    /// The level less the height, metres.
    pub depth_m: f64,
    /// The judged rim cells of the lake, and those more than the epsilon under its level.
    pub judged_cells: usize,
    pub under_cells: usize,
}

/// The result of a read. Violations are one per lake (its lowest rim cell), in the order of the lake ids.
#[derive(Clone, Debug, PartialEq)]
pub struct RimReport {
    /// Lakes with at least one rim cell.
    pub lakes: usize,
    /// Rim cells, one count per lake and cell (a cell between two lakes counts for both); the excepted and the unread among them.
    pub rim_cells: usize,
    pub exempt_cells: usize,
    pub unread_cells: usize,
    pub violations: Vec<RimViolation>,
    /// Labels of the grid that the lake table does not list, sorted.
    pub unknown: Vec<u64>,
    /// The lowest judged rim cell of any lake less that lake's level, metres (negative: under the level; `None` when no rim cell was judged).
    pub margin_m: Option<f64>,
}

impl RimReport {
    /// `Ok` when no lake has a rim under its level and every label is a listed lake; else one line per finding, naming the lake and the depth below its level.
    pub fn check(&self) -> Result<(), String> {
        let mut lines: Vec<String> = self
            .violations
            .iter()
            .map(|v| {
                format!(
                    "lake {}: the lowest rim cell {:?} stands at {:.2} m, {:.2} m below the level {:.2} m (epsilon {RIM_EPSILON_M} m); {} of {} rim cells are under it",
                    v.lake, v.cell, v.height_m, v.depth_m, v.level_m, v.under_cells, v.judged_cells
                )
            })
            .collect();
        lines.extend(self.unknown.iter().map(|id| format!("lake {id}: the grid labels water of a lake the table does not list")));
        if lines.is_empty() {
            Ok(())
        } else {
            Err(lines.join("\n"))
        }
    }
}

/// The lowest judged rim cell of one lake so far.
#[derive(Clone, Copy)]
struct Low {
    height: f64,
    x: usize,
    y: usize,
    /// Judged rim cells, and those of them more than the epsilon under the level.
    judged: usize,
    under: usize,
}

/// Reads the rim of every lake of the grid against its level: a lake's lowest judged rim cell more than `epsilon` under the level is a violation.
pub fn lake_rims(g: &RimGrid, lakes: &[RimLake], epsilon: f64) -> RimReport {
    assert!(g.z.len() == g.w * g.h && g.label.len() == g.w * g.h, "one height and one label per cell of the {} x {} grid", g.w, g.h);
    assert!(g.ratio > 0, "local cells per H1 cell is positive, it is {}", g.ratio);
    let by_id: HashMap<u64, &RimLake> = lakes.iter().map(|l| (l.id, l)).collect();
    let mut low: HashMap<u64, Low> = HashMap::new();
    let (mut rim_cells, mut exempt_cells, mut unread_cells) = (0usize, 0usize, 0usize);
    let mut unknown: Vec<u64> = Vec::new();
    for y in 0..g.h {
        for x in 0..g.w {
            if g.label[y * g.w + x] != NO_LAKE {
                continue;
            }
            // The distinct lakes among the 8 neighbours: at most 8, so a small list.
            let mut near = [NO_LAKE; 8];
            let mut n = 0;
            for (dx, dy) in [(-1i64, -1i64), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                if nx < 0 || ny < 0 || nx >= g.w as i64 || ny >= g.h as i64 {
                    continue;
                }
                let l = g.label[ny as usize * g.w + nx as usize];
                if l != NO_LAKE && !near[..n].contains(&l) {
                    near[n] = l;
                    n += 1;
                }
            }
            for &id in &near[..n] {
                let Some(lake) = by_id.get(&id) else {
                    if !unknown.contains(&id) {
                        unknown.push(id);
                    }
                    continue;
                };
                rim_cells += 1;
                // The lake is read from its first rim cell on, even when no cell of its rim is judged.
                let e = low.entry(id).or_insert(Low { height: f64::INFINITY, x, y, judged: 0, under: 0 });
                let z = f64::from(g.z[y * g.w + x]);
                if !z.is_finite() {
                    unread_cells += 1;
                    continue;
                }
                let parent = ((g.origin.0 + x as i64).div_euclid(g.ratio), (g.origin.1 + y as i64).div_euclid(g.ratio));
                if lake.spill == Some(parent) {
                    exempt_cells += 1;
                } else {
                    e.judged += 1;
                    e.under += usize::from(lake.level_m - z > epsilon);
                    if z < e.height {
                        (e.height, e.x, e.y) = (z, x, y);
                    }
                }
            }
        }
    }
    unknown.sort_unstable();
    let mut violations: Vec<RimViolation> = low
        .iter()
        .filter_map(|(&id, l)| {
            let level = by_id[&id].level_m;
            (l.height.is_finite() && level - l.height > epsilon).then(|| RimViolation {
                lake: id,
                cell: (g.origin.0 + l.x as i64, g.origin.1 + l.y as i64),
                height_m: l.height,
                level_m: level,
                depth_m: level - l.height,
                judged_cells: l.judged,
                under_cells: l.under,
            })
        })
        .collect();
    violations.sort_unstable_by_key(|v| v.lake);
    // The tightest lake: its lowest judged rim cell less its level, positive when the rim stands above the level.
    let margin_m = low.iter().filter(|(_, l)| l.height.is_finite()).map(|(id, l)| l.height - by_id[id].level_m).min_by(f64::total_cmp);
    RimReport { lakes: low.len(), rim_cells, exempt_cells, unread_cells, margin_m, violations, unknown }
}

/// The rim read of a commit's box: the tiles `tiles` of `face` (any rectangle of the face's tiles; a tile the commit does not hold reads as no height and no water), `B + L` as the runtime reads it
/// (`base` at the cell centre plus the stored change) and the commit's lake masks and basin tables. `ratio` is the local cells of an H1 cell.
pub fn commit_rims(
    lakes: &CommitLakes,
    base: &(dyn Fn(Vec3) -> f64 + Sync),
    face: Face,
    tiles: &[PassTile],
    ratio: i64,
) -> Result<RimReport, String> {
    let (g, t) = (lakes.l_spec().grid, lakes.l_spec().grid.tile);
    let on_face: Vec<PassTile> = tiles.iter().copied().filter(|id| id.face == face).collect();
    let (Some(ti0), Some(tj0)) = (on_face.iter().map(|id| id.ti).min(), on_face.iter().map(|id| id.tj).min()) else {
        return Err(format!("no tile of face {} to read", face.0));
    };
    let (ti1, tj1) = (on_face.iter().map(|id| id.ti).max().unwrap_or(ti0), on_face.iter().map(|id| id.tj).max().unwrap_or(tj0));
    let (w, h) = ((ti1 - ti0 + 1) as usize * t, (tj1 - tj0 + 1) as usize * t);
    let mut z = vec![f32::NAN; w * h];
    let mut label = vec![NO_LAKE; w * h];
    // One tile at a time: its stored change, its mask and the base under every cell, the base on one thread a tile.
    let read: Vec<(PassTile, Option<crate::layer_l::LTile>)> =
        on_face.iter().map(|&id| lakes.l_tile(id).map(|l| (id, l))).collect::<Result<_, _>>()?;
    let heights: Vec<Vec<f32>> = std::thread::scope(|s| {
        let jobs: Vec<_> = read
            .iter()
            .map(|(id, tile)| {
                s.spawn(move || {
                    let Some(tile) = tile else { return Vec::new() };
                    let (i0, j0) = (i64::from(id.ti) * t as i64, i64::from(id.tj) * t as i64);
                    (0..t * t)
                        .map(|k| (base(g.direction(face, i0 + (k % t) as i64, j0 + (k / t) as i64)) + f64::from(tile.core[k])) as f32)
                        .collect::<Vec<f32>>()
                })
            })
            .collect();
        jobs.into_iter().map(|j| j.join().expect("a base read")).collect()
    });
    for ((id, tile), heights) in read.iter().zip(&heights) {
        if tile.is_none() {
            continue;
        }
        let mask = lakes.mask(*id)?;
        let (x0, y0) = ((id.ti - ti0) as usize * t, (id.tj - tj0) as usize * t);
        for k in 0..t * t {
            let at = (y0 + k / t) * w + x0 + k % t;
            z[at] = heights[k];
            if let Some(m) = &mask {
                label[at] = m[k];
            }
        }
    }
    let table: Vec<Lake> = (0..6u8).flat_map(|f| lakes.table(Face(f)).iter().cloned()).collect();
    let grid = RimGrid { w, h, z: &z, label: &label, origin: (i64::from(ti0) * t as i64, i64::from(tj0) * t as i64), ratio };
    Ok(lake_rims(&grid, &rim_lakes(&table), RIM_EPSILON_M))
}
