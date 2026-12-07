//! The lake rim read (TEST-183, S-Erosion-5 E2): over a grid of the final surface `B + L` and the lake label of each cell, the lowest cell of each lake's rim stands at or above the lake's level.
//! A rim cell is a dry cell with a wet cell of the lake among its 8 neighbours (the neighbourhood of the water mask's ring, GEN-167). A rim lower than the level is water that stands above its
//! shore: a cut lake or a floating shore (REND-069's family). The read judges nothing outside the grid, and a rim cell with no height is counted, not judged.
//!
//! The spill cells of an overflowing lake are excepted: the lake's outlet leaves through the H1 cell of `spill_id`, where K7 cuts the river's channel below the level on purpose. The exception is
//! the rim cells inside that one H1 cell.
//!
//! Pure and deterministic (CON-14): the report depends on the grid, the labels and the lake table, not on the order of the table or on a thread count. [`commit_rims`] reads a commit's box into it.

use std::collections::HashMap;

use std::sync::Arc;

use crate::lake_read::CommitLakes;
use crate::river_read::RiverReader;

use planet_core::{Face, Vec3};
use planet_generators::bake::k7::{trench_width_cells, Channel, WidthLaw};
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
    /// The bowl label of each cell (empty: none): a cell in another lake's bowl is no rim of a lake (GEN-206 floors the cells in no zone only; two lakes of a cascade meet at a dam cell of one zone), so the read
    /// does not judge it against the lake whose water lies beside it.
    pub bowl: &'a [u64],
}

/// What a read needs of a lake: its id (the mask's label), its level and, when it overflows, the H1 cell `(i, j)` of its spill.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RimLake {
    pub id: u64,
    pub level_m: f64,
    pub spill: Option<(i64, i64)>,
}

/// The rim lakes of a basin table: the spill H1 cell is read from the global cell id of a lake that overflows only (column in the low half, row in the high half modulo `h1_cells`, the H1 cells of a face's
/// edge: [`planet_generators::bake::lakes::spill_cell`], the plane grid of a region bake and the compact cube grid alike).
pub fn rim_lakes(lakes: &[Lake], h1_cells: i64) -> Vec<RimLake> {
    lakes
        .iter()
        .map(|l| RimLake {
            id: l.id,
            level_m: l.level_m,
            spill: l.overflows.then_some(planet_generators::bake::lakes::spill_cell(l.spill_id, h1_cells)),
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
    /// Of the cells under the level, those on a K7 channel (the predicate of [`lake_rims_with`]; zero without one): a river mouth cut below the level. A split of the count, not a change of the bar.
    pub under_on_channel: usize,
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
    /// The flat-dry guard (GEN-206): the judged rim cells within the epsilon of their lake's level (either side), and the dry cells of the lakes' bowls within the epsilon of the level of the bowl's lake ([`commit_rims`]
    /// counts them from the bowl mask; zero from a grid alone). A rim or a bowl floored to the level is no better than one cut under it.
    pub flat_rim_cells: usize,
    pub flat_bowl_cells: usize,
    /// Dry cells in another lake's bowl beside a lake's water, one count per lake and cell (a dam cell touching the water of two lakes counts for both, as `rim_cells` does; a cascade's dam cells, no rim of that lake: [`RimGrid::bowl`]), and the ones of them standing more than the epsilon under that lake's level. A record: a regression of the count shows here, not in the violations.
    pub other_bowl_cells: usize,
    pub other_bowl_under: usize,
}

impl RimReport {
    /// The cells under their level that lie on a K7 channel, over all lakes (a river mouth cut below the level); zero when the read had no channels.
    pub fn under_on_channel(&self) -> usize {
        self.violations.iter().map(|v| v.under_on_channel).sum()
    }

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

/// The segments (`x0, y0, x1, y1`) and their reach in cells, by bucket.
type ReachBuckets = HashMap<(i64, i64), Vec<([f64; 4], f64)>>;

/// The cells a channel's trench reaches: each segment of each channel with the reach of its trench, for the question "is this cell on a K7 channel". A cell is on a channel when it is within one cell and
/// half the trench's width of a segment; the width is the burn's ([`trench_width_cells`] at the larger discharge of the segment's ends, at least one cell). A channel point is in the face's cell-index space.
pub struct ChannelReach {
    buckets: ReachBuckets,
}

/// Cells a side of the lookup buckets.
const REACH_BUCKET: f64 = 32.0;

impl ChannelReach {
    /// The reach of `channels` under the width law `law` on cells of `cell_m` metres.
    pub fn new(channels: &[Channel], law: &WidthLaw, cell_m: f64) -> ChannelReach {
        let mut buckets = ReachBuckets::new();
        for c in channels {
            let q = |k: usize| c.q.get(k).copied().unwrap_or(0.0);
            for k in 0..c.points.len() {
                let (a, b) = (c.points[k], c.points[(k + 1).min(c.points.len() - 1)]);
                let reach = 1.0 + 0.5 * trench_width_cells(law, cell_m, q(k).max(q((k + 1).min(c.points.len() - 1)))).max(1.0);
                let (x0, x1) = ((a.0.min(b.0) - reach) / REACH_BUCKET, (a.0.max(b.0) + reach) / REACH_BUCKET);
                let (y0, y1) = ((a.1.min(b.1) - reach) / REACH_BUCKET, (a.1.max(b.1) + reach) / REACH_BUCKET);
                for by in libm::floor(y0) as i64..=libm::floor(y1) as i64 {
                    for bx in libm::floor(x0) as i64..=libm::floor(x1) as i64 {
                        buckets.entry((bx, by)).or_default().push(([a.0, a.1, b.0, b.1], reach));
                    }
                }
            }
        }
        ChannelReach { buckets }
    }

    /// Whether the point `(x, y)` (cell-index space) is within the reach of a channel segment.
    pub fn near(&self, x: f64, y: f64) -> bool {
        let key = (libm::floor(x / REACH_BUCKET) as i64, libm::floor(y / REACH_BUCKET) as i64);
        self.buckets.get(&key).is_some_and(|segs| {
            segs.iter().any(|&([x0, y0, x1, y1], reach)| {
                let (dx, dy) = (x1 - x0, y1 - y0);
                let len2 = dx * dx + dy * dy;
                let t = if len2 > 0.0 { (((x - x0) * dx + (y - y0) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
                let (px, py) = (x0 + t * dx - x, y0 + t * dy - y);
                px * px + py * py <= reach * reach
            })
        })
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
    under_channel: usize,
}

/// Reads the rim of every lake of the grid against its level: a lake's lowest judged rim cell more than `epsilon` under the level is a violation.
pub fn lake_rims(g: &RimGrid, lakes: &[RimLake], epsilon: f64) -> RimReport {
    lake_rims_with(g, lakes, epsilon, None)
}

/// [`lake_rims`] with a predicate on cells of the face (`on_channel(x, y)`): the cells under the level that lie on a K7 channel are counted apart in each violation (`under_on_channel`). The bar, the lowest
/// cell and every other number are the ones of [`lake_rims`].
pub fn lake_rims_with(g: &RimGrid, lakes: &[RimLake], epsilon: f64, on_channel: Option<&dyn Fn(i64, i64) -> bool>) -> RimReport {
    assert!(g.z.len() == g.w * g.h && g.label.len() == g.w * g.h, "one height and one label per cell of the {} x {} grid", g.w, g.h);
    assert!(g.ratio > 0, "local cells per H1 cell is positive, it is {}", g.ratio);
    let by_id: HashMap<u64, &RimLake> = lakes.iter().map(|l| (l.id, l)).collect();
    let mut low: HashMap<u64, Low> = HashMap::new();
    let (mut rim_cells, mut exempt_cells, mut unread_cells, mut flat_rim_cells) = (0usize, 0usize, 0usize, 0usize);
    let (mut other_bowl_cells, mut other_bowl_under) = (0usize, 0usize);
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
                if !g.bowl.is_empty() && g.bowl[y * g.w + x] != NO_LAKE && g.bowl[y * g.w + x] != id {
                    match by_id.get(&id) {
                        Some(lake) => {
                            other_bowl_cells += 1;
                            let z = f64::from(g.z[y * g.w + x]);
                            other_bowl_under += usize::from(z.is_finite() && lake.level_m - z > epsilon);
                        }
                        None => {
                            if !unknown.contains(&id) {
                                unknown.push(id);
                            }
                        }
                    }
                    continue;
                }
                let Some(lake) = by_id.get(&id) else {
                    if !unknown.contains(&id) {
                        unknown.push(id);
                    }
                    continue;
                };
                rim_cells += 1;
                // The lake is read from its first rim cell on, even when no cell of its rim is judged.
                let e = low.entry(id).or_insert(Low { height: f64::INFINITY, x, y, judged: 0, under: 0, under_channel: 0 });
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
                    let under = lake.level_m - z > epsilon;
                    flat_rim_cells += usize::from((lake.level_m - z).abs() <= epsilon);
                    e.under += usize::from(under);
                    e.under_channel += usize::from(under && on_channel.is_some_and(|f| f(g.origin.0 + x as i64, g.origin.1 + y as i64)));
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
                under_on_channel: l.under_channel,
            })
        })
        .collect();
    violations.sort_unstable_by_key(|v| v.lake);
    // The tightest lake: its lowest judged rim cell less its level, positive when the rim stands above the level.
    let margin_m = low.iter().filter(|(_, l)| l.height.is_finite()).map(|(id, l)| l.height - by_id[id].level_m).min_by(f64::total_cmp);
    RimReport {
        lakes: low.len(),
        rim_cells,
        exempt_cells,
        unread_cells,
        margin_m,
        violations,
        unknown,
        flat_rim_cells,
        flat_bowl_cells: 0,
        other_bowl_cells,
        other_bowl_under,
    }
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
    let mut bowl_label = vec![NO_LAKE; w * h];
    // One tile at a time: its stored change, its mask and the base under every cell (a measure's read, on the calling thread).
    for &id in &on_face {
        let Some(tile) = lakes.l_tile(id)? else { continue };
        let mask = lakes.mask(id)?;
        let bowl_of_tile = lakes.bowl(id)?;
        let (i0, j0) = (i64::from(id.ti) * t as i64, i64::from(id.tj) * t as i64);
        let (x0, y0) = ((id.ti - ti0) as usize * t, (id.tj - tj0) as usize * t);
        for k in 0..t * t {
            let at = (y0 + k / t) * w + x0 + k % t;
            z[at] = (base(g.direction(face, i0 + (k % t) as i64, j0 + (k / t) as i64)) + f64::from(tile.core[k])) as f32;
            if let Some(m) = &mask {
                label[at] = m[k];
            }
            if let Some(m) = &bowl_of_tile {
                bowl_label[at] = m[k];
            }
        }
    }
    let table: Vec<Lake> = (0..6u8).flat_map(|f| lakes.table(Face(f)).iter().cloned()).collect();
    let grid =
        RimGrid { w, h, z: &z, label: &label, origin: (i64::from(ti0) * t as i64, i64::from(tj0) * t as i64), ratio, bowl: &bowl_label };
    // The dry cells of the bowls within the epsilon of their lake's level: the bowl mask labels every cell of the lakes' bowls, the wet mask the wet ones.
    let level_of: HashMap<u64, f64> = table.iter().map(|l| (l.id, l.level_m)).collect();
    let mut flat_bowl_cells = 0usize;
    for &id in &on_face {
        let (Some(bowl), Some(wet)) = (lakes.bowl(id)?, lakes.mask(id)?) else { continue };
        let (x0, y0) = ((id.ti - ti0) as usize * t, (id.tj - tj0) as usize * t);
        for k in 0..t * t {
            if bowl[k] == NO_LAKE || wet[k] != NO_LAKE {
                continue;
            }
            let zc = f64::from(z[(y0 + k / t) * w + x0 + k % t]);
            flat_bowl_cells += usize::from(level_of.get(&bowl[k]).is_some_and(|l| zc.is_finite() && (l - zc).abs() <= RIM_EPSILON_M));
        }
    }
    // The K7 channels of a commit that has a graph: the cells under the level on one are a river mouth, counted apart. The channels of every tile of the box are taken; tiles overlap, so a segment may be listed twice (memory, not a different answer).
    let reach = if lakes.commit().graph.is_empty() {
        None
    } else {
        let reader = RiverReader::new(Arc::clone(lakes.store()), lakes.commit().clone(), crate::river_read::DEFAULT_CACHE_BYTES)?;
        let mut channels: Vec<Channel> = Vec::new();
        for id in &on_face {
            channels.extend(reader.tile_channels(face, id.ti, id.tj)?.iter().cloned());
        }
        Some(ChannelReach::new(&channels, &lakes.l_spec().k7.width, g.dx()))
    };
    let on = |x: i64, y: i64| reach.as_ref().is_some_and(|r| r.near(x as f64, y as f64));
    let mut report = lake_rims_with(&grid, &rim_lakes(&table, g.cells as i64 / ratio), RIM_EPSILON_M, Some(&on));
    report.flat_bowl_cells = flat_bowl_cells;
    Ok(report)
}
