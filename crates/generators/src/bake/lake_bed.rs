//! The bed of a lake (GEN-214, owner 2026-12-06, S-Erosion-8 E4 option B): the cells a lake's water covers beyond its H1 zone, found by a flood over the stored pre-floor surface of the commit's cell set.
//!
//! The bed of lake `l` is every cell joined to one of `l`'s zone-wet cells (the seeds: a cell of its zone under its level) through cells whose surface is under `l`'s level (8 neighbours), to any distance,
//! with the guards of GEN-214: no cell of another lake's zone, not the H1 cell of `l`'s spill, only a cell whose `B` is above the sea, and a cell with no height (no baked tile, past the face's edge) stops it.
//! A cell that two beds reach goes to the lowest id. Each bed is its own flood, so the result does not depend on the order of the lakes (CON-14) and, being a function of the stored surface of the cell set alone,
//! not on the thread count or the schedule (CON-14); a different K7 tile layout is a different surface and so a different bed (ADR 0119).

use std::collections::{BTreeMap, HashSet, VecDeque};

/// The cell set's surface and the lakes, as the flood reads them. Cells are the face's local cells `(i, j)`; `n` is the face's edge in cells.
pub struct BedField<'a> {
    /// Cells along a face's edge: a neighbour outside `0..n` is no cell.
    pub n: i64,
    /// The pre-floor stored surface `B + L` of the cell, `None` for a cell of no baked tile.
    pub height: &'a dyn Fn(i64, i64) -> Option<f64>,
    /// Whether the cell's base `B` is above the sea level (the sea guard reads `B`, not the surface: inland beds lie under the sea).
    pub land: &'a dyn Fn(i64, i64) -> bool,
    /// The lake whose zone (water, ring or bowl H1 cell) holds the cell, if any.
    pub zone: &'a dyn Fn(i64, i64) -> Option<u64>,
    /// The level of a lake.
    pub level: &'a dyn Fn(u64) -> f64,
    /// The H1 cell `(i, j)` of the spill of an overflowing lake (its outlet stays K7's), `None` for a lake that does not overflow.
    pub spill: &'a dyn Fn(u64) -> Option<(i64, i64)>,
    /// Local cells to an H1 cell.
    pub ratio: i64,
}

/// The beds of the lakes of `seeds` (cell and lake id; the zone-wet cells): the cell to the lowest lake id whose bed holds it, without the seeds themselves.
pub fn lake_beds(f: &BedField, seeds: &[((i64, i64), u64)]) -> BTreeMap<(i64, i64), u64> {
    let mut by_lake: BTreeMap<u64, Vec<(i64, i64)>> = BTreeMap::new();
    for s in seeds {
        by_lake.entry(s.1).or_default().push(s.0);
    }
    let mut out: BTreeMap<(i64, i64), u64> = BTreeMap::new();
    let seed_cells: HashSet<(i64, i64)> = seeds.iter().map(|s| s.0).collect();
    for (l, cells) in by_lake {
        let level = (f.level)(l);
        let spill = (f.spill)(l);
        let mut seen: HashSet<(i64, i64)> = HashSet::new();
        let mut queue: VecDeque<(i64, i64)> = VecDeque::new();
        for &c in &cells {
            if seen.insert(c) {
                queue.push_back(c);
            }
        }
        while let Some((x, y)) = queue.pop_front() {
            for dy in -1i64..=1 {
                for dx in -1i64..=1 {
                    let c = (x + dx, y + dy);
                    if (dx == 0 && dy == 0) || c.0 < 0 || c.1 < 0 || c.0 >= f.n || c.1 >= f.n || seen.contains(&c) {
                        continue;
                    }
                    let Some(z) = (f.height)(c.0, c.1) else { continue };
                    if z >= level {
                        continue;
                    }
                    match (f.zone)(c.0, c.1) {
                        // a cell of another lake's zone stops the flood; a cell of this lake's zone under the level is its water already
                        Some(o) if o != l => continue,
                        Some(_) => {}
                        None => {
                            if !(f.land)(c.0, c.1) || spill == Some((c.0.div_euclid(f.ratio), c.1.div_euclid(f.ratio))) {
                                continue;
                            }
                        }
                    }
                    seen.insert(c);
                    queue.push_back(c);
                    if !seed_cells.contains(&c) && (f.zone)(c.0, c.1).is_none() {
                        out.entry(c).and_modify(|id| *id = (*id).min(l)).or_insert(l);
                    }
                }
            }
        }
    }
    out
}
