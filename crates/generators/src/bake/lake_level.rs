//! The effective level of a lake (GEN-219, owner 2026-12-06 Q6, S-Erosion-9 E3): a lake's H1 level is the coarse spill of its basin on the 816 m cells; on the fine stored surface the water cannot stand
//! above the lowest sill through which it drains. The effective level of lake `l` is its H1 level capped by the minimax sill (the lowest highest-point of a path of cells) from its water to the sea or to
//! the water of a lake processed before it (a lower H1 level, then the lower id); a lake none of whose cells holds water against that drain is dropped.
//!
//! Only a lake whose region (the cells under its H1 level joined to its zone water, the bed's flood without the spill guard) touches a drain needs the sill; every other lake keeps its H1 level. The sea is a
//! cell whose base `B` is at or under the sea level in a connected set of such cells that reaches the edge of the cell set or of the face (an inland depression under the sea level is a wall, as for the bed).
//! A function of the stored pre-floor surface of the cell set, the zones and the H1 levels alone, evaluated in the order of the lakes: the same at any thread count (CON-14).

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap, HashSet, VecDeque};

/// The cell set's surface and zones, as the level stage reads them. Cells are the face's local cells `(i, j)`; `n` is the face's edge in cells.
pub struct LevelField<'a> {
    /// Cells along a face's edge: a neighbour outside `0..n` is no cell.
    pub n: i64,
    /// The pre-floor stored surface `B + L` of the cell, `None` for a cell of no baked tile.
    pub height: &'a dyn Fn(i64, i64) -> Option<f64>,
    /// Whether the cell's base `B` is above the sea level.
    pub land: &'a dyn Fn(i64, i64) -> bool,
    /// The lake whose zone (water, ring or bowl H1 cell) holds the cell, if any.
    pub zone: &'a dyn Fn(i64, i64) -> Option<u64>,
    /// The sea level, metres.
    pub sea_level: f64,
}

/// A lake and its H1 level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LakeLevel {
    pub id: u64,
    pub level: f64,
}

/// The result: the effective level of each lake that keeps water, the lakes dropped, and the seeds that lie in a part of the lake's region that drains (they are not water).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Levels {
    pub level: BTreeMap<u64, f64>,
    pub dropped: BTreeSet<u64>,
    pub excluded: HashSet<(i64, i64)>,
    /// Lakes whose effective level is under their H1 level (dropped lakes not counted).
    pub lowered: usize,
}

fn key(v: f64) -> u64 {
    let b = v.to_bits();
    if b >> 63 == 1 {
        !b
    } else {
        b | (1 << 63)
    }
}

const NEIGHBOURS: [(i64, i64); 8] = [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];

/// The sea test: whether a cell at or under the sea level in no zone belongs to a connected set of such cells that reaches the edge of the cell set (a cell with no height, or past the face's edge).
struct Ocean<'a, 'b> {
    f: &'b LevelField<'a>,
    yes: HashSet<(i64, i64)>,
    no: HashSet<(i64, i64)>,
}

impl Ocean<'_, '_> {
    fn is_ocean(&mut self, c: (i64, i64)) -> bool {
        if self.yes.contains(&c) {
            return true;
        }
        if self.no.contains(&c) {
            return false;
        }
        let mut seen: HashSet<(i64, i64)> = HashSet::new();
        let mut queue: VecDeque<(i64, i64)> = VecDeque::new();
        seen.insert(c);
        queue.push_back(c);
        let mut reaches_edge = false;
        while let Some((x, y)) = queue.pop_front() {
            for (dx, dy) in NEIGHBOURS {
                let n = (x + dx, y + dy);
                if n.0 < 0 || n.1 < 0 || n.0 >= self.f.n || n.1 >= self.f.n || (self.f.height)(n.0, n.1).is_none() {
                    reaches_edge = true;
                    continue;
                }
                if seen.contains(&n) || (self.f.land)(n.0, n.1) || (self.f.zone)(n.0, n.1).is_some() {
                    continue;
                }
                seen.insert(n);
                queue.push_back(n);
            }
        }
        if reaches_edge {
            self.yes.extend(seen);
        } else {
            self.no.extend(seen);
        }
        reaches_edge
    }
}

/// The effective levels of `lakes` (their H1 levels) for the zone-wet `seeds` (cell and lake id: a cell of the lake's zone whose surface is under its H1 level). `min_level` is the lowest level a lake may
/// keep (the sea floor's height over the sea level, GEN-210): a lake whose effective level would be at or under it is dropped.
pub fn lake_levels(f: &LevelField, lakes: &[LakeLevel], seeds: &[((i64, i64), u64)], min_level: f64) -> Levels {
    let mut by_lake: BTreeMap<u64, Vec<(i64, i64)>> = BTreeMap::new();
    for s in seeds {
        by_lake.entry(s.1).or_default().push(s.0);
    }
    let mut order: Vec<LakeLevel> = lakes.iter().copied().filter(|l| by_lake.contains_key(&l.id)).collect();
    order.sort_by(|a, b| a.level.total_cmp(&b.level).then(a.id.cmp(&b.id)));
    let mut out = Levels::default();
    let mut ocean = Ocean { f, yes: HashSet::new(), no: HashSet::new() };
    for lake in order {
        let cells = &by_lake[&lake.id];
        let z = |c: (i64, i64)| (f.height)(c.0, c.1);
        // The lake's region: the cells under its H1 level joined to its seeds (8 neighbours), without the spill guard; the drains it touches: (region cell, key of the drain).
        let mut seen: HashSet<(i64, i64)> = HashSet::new();
        let mut queue: VecDeque<(i64, i64)> = VecDeque::new();
        for &c in cells {
            if seen.insert(c) {
                queue.push_back(c);
            }
        }
        let mut drains: Vec<((i64, i64), f64)> = Vec::new();
        while let Some((x, y)) = queue.pop_front() {
            for (dx, dy) in NEIGHBOURS {
                let c = (x + dx, y + dy);
                if c.0 < 0 || c.1 < 0 || c.0 >= f.n || c.1 >= f.n || seen.contains(&c) {
                    continue;
                }
                let Some(zc) = z(c) else { continue };
                if zc >= lake.level {
                    continue;
                }
                match (f.zone)(c.0, c.1) {
                    Some(o) if o != lake.id => {
                        // the water of a lake processed before this one, and alive, is a drain at its level
                        if let Some(&e) = out.level.get(&o) {
                            // the drain cell's own surface counts: a cell of the other lake's zone above its level is ground the sill passes
                            drains.push(((x, y), e.max(zc)));
                        }
                        continue;
                    }
                    Some(_) => {}
                    None => {
                        if !(f.land)(c.0, c.1) {
                            if ocean.is_ocean(c) {
                                drains.push(((x, y), f.sea_level.max(zc)));
                            }
                            continue;
                        }
                    }
                }
                seen.insert(c);
                queue.push_back(c);
            }
        }
        if drains.is_empty() {
            out.level.insert(lake.id, lake.level);
            continue;
        }
        // D(c): the lowest level at which water at `c` reaches a drain (the minimax path inside the region), by a best-first search from the drains.
        let mut d: HashMap<(i64, i64), f64> = HashMap::new();
        let mut heap: BinaryHeap<Reverse<(u64, (i64, i64))>> = BinaryHeap::new();
        for &(p, k0) in &drains {
            let v = z(p).unwrap_or(f64::INFINITY).max(k0);
            if d.get(&p).is_none_or(|&o| v < o) {
                d.insert(p, v);
                heap.push(Reverse((key(v), p)));
            }
        }
        while let Some(Reverse((kv, c))) = heap.pop() {
            let v = d[&c];
            if key(v) != kv {
                continue;
            }
            for (dx, dy) in NEIGHBOURS {
                let n = (c.0 + dx, c.1 + dy);
                if !seen.contains(&n) {
                    continue;
                }
                let m = z(n).unwrap_or(f64::INFINITY).max(v);
                if d.get(&n).is_none_or(|&o| m < o) {
                    d.insert(n, m);
                    heap.push(Reverse((key(m), n)));
                }
            }
        }
        let closed = cells.iter().any(|c| !d.contains_key(c));
        let level = if closed {
            lake.level
        } else {
            // every seed drains: the lake keeps the highest level at which some seed holds water against its drain (a pit: D above its own surface)
            let best = cells
                .iter()
                .filter(|&&c| d[&c] > z(c).unwrap_or(f64::INFINITY))
                .map(|c| d[c].min(lake.level))
                .fold(f64::NEG_INFINITY, f64::max);
            if best <= min_level {
                out.dropped.insert(lake.id);
                for &c in cells {
                    out.excluded.insert(c);
                }
                continue;
            }
            best
        };
        for &c in cells {
            if d.get(&c).is_some_and(|&v| v < level) {
                out.excluded.insert(c);
            }
        }
        out.lowered += usize::from(level < lake.level);
        out.level.insert(lake.id, level);
    }
    out
}
