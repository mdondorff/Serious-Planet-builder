//! The live flood of a lake over edited ground (REND-065, E5's follow-up): the lake's baked water is the cells of the commit's wet mask; an edit that digs a bay or a channel into its bank adds cells the bake never
//! saw. [`flood_edited`] grows the lake from its baked water over the live surface `B + L` (the edits included) through the cells an edit touched (`|live - baked| > TOUCH_EPSILON_M`) that lie under the lake's level,
//! 4-connected, at the mask's local-cell resolution. Unedited ground is never flooded, so main's sub-level rim notches (GEN-167) stay dry; an island raised in the water needs no cell here (the water producer
//! tests the live surface against the level). The flood is a pure function of its inputs, walked in a fixed order (CON-14). [`LiveLakes`] is the mask source the water plan and the water producer read: the baked
//! water and the flood, never the baked bowl.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, RwLock};

use planet_core::cube::{direction_to_face, face_to_direction, FaceMapping};
use planet_core::{Face, Vec3};

use crate::global::ReadError;
use crate::lake_water::{LakeCell, LakeMaskSource};

/// A cell is edited when the live surface differs from the baked one by more than this, in metres.
pub const TOUCH_EPSILON_M: f64 = 0.01;
/// The most cells one flood adds; a flood that reaches it stops and says so ([`FloodOverlay::truncated`]).
pub const FLOOD_CELL_CAP: usize = 1 << 20;
/// The most surface reads one flood makes (two a cell: the live and the baked surface).
pub const FLOOD_READ_CAP: usize = 1 << 22;

/// Where an edit may have changed the ground: a unit direction and the distance in metres its change reaches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FloodDisc {
    pub dir: Vec3,
    pub reach_m: f64,
}

/// The cells a flood added, each with the lake it belongs to.
#[derive(Clone, Debug, Default)]
pub struct FloodOverlay {
    cells: HashMap<(u8, i64, i64), LakeCell>,
    /// The flood stopped at a cap: the lake is not flooded as far as the edits allow.
    pub truncated: bool,
    /// The surface reads the flood made.
    pub reads: usize,
}

impl FloodOverlay {
    pub fn empty() -> FloodOverlay {
        FloodOverlay::default()
    }

    /// The lake flooded at local cell `(i, j)` of `face`, if any.
    pub fn get(&self, face: Face, i: i64, j: i64) -> Option<LakeCell> {
        self.cells.get(&(face.0, i, j)).copied()
    }

    pub fn len(&self) -> usize {
        self.cells.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// The flooded cells in a fixed order (face, i, j), for tests and diagnostics.
    pub fn sorted(&self) -> Vec<((u8, i64, i64), LakeCell)> {
        let mut v: Vec<_> = self.cells.iter().map(|(k, c)| (*k, *c)).collect();
        v.sort_by_key(|(k, _)| *k);
        v
    }
}

/// The field below the stamp stages of `f`: the surface without the live edits (`B + L`), the one the bake's lake mask was made on. A field that reads no item is its own; the walk follows `upstream` while the
/// field reads items (`item_revision` is 0 only for one that reads none), and a wrapper forwards it past the stage it wraps.
pub fn field_below_items(mut f: &dyn crate::height::HeightField) -> &dyn crate::height::HeightField {
    while f.item_revision() != 0 {
        match f.upstream() {
            Some(u) => f = u,
            None => break,
        }
    }
    f
}

/// The unit direction of local cell `(i, j)` of `face` on a grid of `n` cells an edge (the cell's centre; the cell under a direction is [`LakeProducer::cell_of`](crate::lake_water::LakeProducer::cell_of)).
pub fn cell_direction(map: &dyn FaceMapping, n: i64, face: Face, i: i64, j: i64) -> Vec3 {
    face_to_direction(map, face, 2.0 * (i as f64 + 0.5) / n as f64 - 1.0, 2.0 * (j as f64 + 0.5) / n as f64 - 1.0)
}

/// The local cell under a unit direction (the same rule as `LakeProducer::cell_of`).
pub fn direction_cell(map: &dyn FaceMapping, n: i64, dir: Vec3) -> (Face, i64, i64) {
    let (face, u, v) = direction_to_face(map, dir);
    let to = |x: f64| libm::floor((x + 1.0) * 0.5 * n as f64).clamp(0.0, (n - 1) as f64) as i64;
    (face, to(u), to(v))
}

/// Grow the lakes of `base` over the cells the edits of `discs` touched. `live` is the surface `B + L` with the edits, `baked` the same without them (the field below the stamp stages), both in metres at a unit
/// direction; `radius_m` is the planet's radius, for the size of a cell. Seeds are the baked wet cells that border a cell inside a disc's box; a cell is added when it is under the lake's level on `live`, was
/// touched, and is 4-connected to the lake's water through added cells. The lowest face, then row, then column among the seeds goes first (CON-14), and a cell reached by two lakes keeps the first.
pub fn flood_edited(
    base: &dyn LakeMaskSource,
    map: &dyn FaceMapping,
    radius_m: f64,
    live: &(dyn Fn(Vec3) -> f64 + Sync),
    baked: &(dyn Fn(Vec3) -> f64 + Sync),
    discs: &[FloodDisc],
) -> Result<FloodOverlay, ReadError> {
    let mut overlay = FloodOverlay::empty();
    if discs.is_empty() {
        return Ok(overlay);
    }
    let n = base.cells() as i64;
    let cell_m = radius_m * std::f64::consts::FRAC_PI_2 / n as f64;
    // The box of each disc on its face, in cells, a cell wider than the reach.
    let mut boxes: Vec<(u8, i64, i64, i64, i64)> = Vec::new();
    for d in discs {
        if !(d.reach_m.is_finite() && d.reach_m >= 0.0) {
            continue;
        }
        let (face, ci, cj) = direction_cell(map, n, d.dir);
        let r = libm::ceil(d.reach_m / cell_m) as i64 + 2;
        boxes.push((face.0, (ci - r).max(0), (ci + r).min(n - 1), (cj - r).max(0), (cj + r).min(n - 1)));
    }
    let in_box =
        |f: u8, i: i64, j: i64| boxes.iter().any(|&(bf, i0, i1, j0, j1)| bf == f && (i0..=i1).contains(&i) && (j0..=j1).contains(&j));
    let on_face = |i: i64, j: i64| (0..n).contains(&i) && (0..n).contains(&j);
    const NEIGHBOURS: [(i64, i64); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];
    // The seeds: baked wet cells in a box with a dry 4-neighbour in a box; the dry cell is the first candidate of the flood, with the wet cell's lake.
    let mut scanned: HashSet<(u8, i64, i64)> = HashSet::new();
    let mut candidates: Vec<((u8, i64, i64), LakeCell)> = Vec::new();
    for &(f, i0, i1, j0, j1) in &boxes {
        for j in j0..=j1 {
            for i in i0..=i1 {
                if !scanned.insert((f, i, j)) {
                    continue;
                }
                let Some(lake) = base.lake_at(Face(f), i, j)? else { continue };
                for (di, dj) in NEIGHBOURS {
                    let (ni, nj) = (i + di, j + dj);
                    if on_face(ni, nj) && in_box(f, ni, nj) && base.lake_at(Face(f), ni, nj)?.is_none() {
                        candidates.push(((f, ni, nj), lake));
                    }
                }
            }
        }
    }
    candidates.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.index.cmp(&b.1.index)));
    let mut queue: VecDeque<((u8, i64, i64), LakeCell)> = candidates.into();
    let mut visited: HashSet<(u8, i64, i64)> = HashSet::new();
    while let Some((key, lake)) = queue.pop_front() {
        if !visited.insert(key) {
            continue;
        }
        if overlay.cells.len() >= FLOOD_CELL_CAP || overlay.reads + 2 > FLOOD_READ_CAP {
            overlay.truncated = true;
            break;
        }
        let (f, i, j) = key;
        let dir = cell_direction(map, n, Face(f), i, j);
        let (l, b) = (live(dir), baked(dir));
        overlay.reads += 2;
        if !(l < lake.level_m) || !((l - b).abs() > TOUCH_EPSILON_M) {
            continue;
        }
        overlay.cells.insert(key, lake);
        for (di, dj) in NEIGHBOURS {
            let (ni, nj) = (i + di, j + dj);
            if on_face(ni, nj) && in_box(f, ni, nj) && !visited.contains(&(f, ni, nj)) && base.lake_at(Face(f), ni, nj)?.is_none() {
                queue.push_back(((f, ni, nj), lake));
            }
        }
    }
    Ok(overlay)
}

/// The lakes the water plan and the water producer read (REND-065): the commit's baked water and the flood of the edits over it. The bowl of the bake is not read here: where the bake's mask is dry and no edit
/// touched the ground, the ground is dry.
pub struct LiveLakes {
    base: Arc<dyn LakeMaskSource + Send + Sync>,
    flood: RwLock<Arc<FloodOverlay>>,
}

impl LiveLakes {
    pub fn new(base: Arc<dyn LakeMaskSource + Send + Sync>) -> LiveLakes {
        LiveLakes { base, flood: RwLock::new(Arc::new(FloodOverlay::empty())) }
    }

    /// The commit's own lakes.
    pub fn base(&self) -> &Arc<dyn LakeMaskSource + Send + Sync> {
        &self.base
    }

    /// Replace the flood (after an edit); the water plan forgets the tiles the edit changed, so the next plan reads it.
    pub fn set_flood(&self, flood: Arc<FloodOverlay>) {
        *self.flood.write().unwrap_or_else(|p| p.into_inner()) = flood;
    }

    /// The flood now in force.
    pub fn flood(&self) -> Arc<FloodOverlay> {
        Arc::clone(&self.flood.read().unwrap_or_else(|p| p.into_inner()))
    }
}

impl LakeMaskSource for LiveLakes {
    fn cells(&self) -> usize {
        self.base.cells()
    }

    fn lake_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
        if let Some(c) = self.base.lake_at(face, i, j)? {
            return Ok(Some(c));
        }
        Ok(self.flood.read().unwrap_or_else(|p| p.into_inner()).get(face, i, j))
    }

    fn liquid(&self) -> planet_world_def::LiquidKindId {
        self.base.liquid()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use planet_core::cube::TangentWarp;

    const N: i64 = 64;
    const R: f64 = 6400.0;
    const LEVEL: f64 = 100.0;

    /// Face 2, 64 cells an edge (157 m a cell on a planet of 6.4 km): the lake (index 0, level 100 m) holds the cells `i < 8`, every row.
    struct Lake;
    impl LakeMaskSource for Lake {
        fn cells(&self) -> usize {
            N as usize
        }
        fn lake_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
            Ok((face == Face(2) && (0..N).contains(&j) && (0..8).contains(&i)).then_some(LakeCell {
                face: Face(2),
                index: 0,
                level_m: LEVEL,
            }))
        }
    }

    fn cell_of(dir: Vec3) -> (i64, i64) {
        let (_, i, j) = direction_cell(&TangentWarp, N, dir);
        (i, j)
    }

    /// The ground: 150 m everywhere, the lake's cells at 50 m; `dug` lowers the listed cells to 60 m on the live surface only.
    fn ground(dug: &'static [(i64, i64)], notch: &'static [(i64, i64)]) -> (impl Fn(Vec3) -> f64 + Sync, impl Fn(Vec3) -> f64 + Sync) {
        let baked = move |d: Vec3| {
            let (i, j) = cell_of(d);
            if i < 8 || notch.contains(&(i, j)) {
                50.0
            } else {
                150.0
            }
        };
        let live = move |d: Vec3| {
            let (i, j) = cell_of(d);
            if dug.contains(&(i, j)) {
                60.0
            } else {
                baked(d)
            }
        };
        (live, baked)
    }

    fn disc(i: i64, j: i64, reach_m: f64) -> FloodDisc {
        FloodDisc { dir: cell_direction(&TangentWarp, N, Face(2), i, j), reach_m }
    }

    static BAY: [(i64, i64); 8] = [(8, 20), (9, 20), (10, 20), (8, 21), (9, 21), (10, 21), (11, 21), (11, 22)];

    // spec: REND-065, GEN-204, TEST-187
    #[test]
    fn a_bay_dug_into_the_bank_floods_from_the_lake_and_an_unedited_notch_beside_it_does_not() {
        // The notch is under the level in the baked ground too (cells 8 and 9 of row 25, next to the lake, no edit there).
        static NOTCH: [(i64, i64); 2] = [(8, 25), (9, 25)];
        let (live, baked) = ground(&BAY, &NOTCH);
        let o = flood_edited(&Lake, &TangentWarp, R, &live, &baked, &[disc(9, 21, 1_000.0)]).unwrap();
        let got: Vec<(i64, i64)> = o.sorted().into_iter().map(|((_, i, j), _)| (i, j)).collect();
        let mut want: Vec<(i64, i64)> = BAY.to_vec();
        want.sort_by_key(|&(i, j)| (i, j));
        assert_eq!(got, want, "the whole bay is flooded, row 20 and 21 from the lake's edge, the cell (11, 22) through (11, 21)");
        assert!(
            o.get(Face(2), 8, 25).is_none() && o.get(Face(2), 9, 25).is_none(),
            "the unedited notch stays dry though the disc reaches it"
        );
        assert!(o.sorted().iter().all(|(_, c)| c.index == 0 && c.level_m == LEVEL), "every cell carries its lake");
        assert!(!o.truncated);
    }

    // spec: REND-065, GEN-204, TEST-187
    #[test]
    fn a_pit_the_lake_does_not_reach_stays_dry_and_so_does_ground_the_edit_left_above_the_level() {
        // A pit at i = 12..13 with the cells between it and the lake untouched: not connected through edited cells.
        static PIT: [(i64, i64); 2] = [(12, 30), (13, 30)];
        let (live, baked) = ground(&PIT, &[]);
        let o = flood_edited(&Lake, &TangentWarp, R, &live, &baked, &[disc(12, 30, 1_000.0)]).unwrap();
        assert!(o.is_empty(), "a pit with a bank of untouched ground between it and the lake is dry: {:?}", o.sorted());
        // An edit that raised the ground: nothing to flood.
        let raised = |d: Vec3| if cell_of(d).0 == 8 { 400.0 } else { 150.0 };
        let base = |d: Vec3| if cell_of(d).0 < 8 { 50.0 } else { 150.0 };
        let o = flood_edited(&Lake, &TangentWarp, R, &raised, &base, &[disc(8, 20, 1_000.0)]).unwrap();
        assert!(o.is_empty());
        // No edit, no flood.
        assert!(flood_edited(&Lake, &TangentWarp, R, &live, &baked, &[]).unwrap().is_empty());
    }

    // spec: REND-065, GEN-204, TEST-187, CON-14
    #[test]
    fn the_flood_is_the_same_for_the_discs_in_any_order_and_covers_a_face_dug_everywhere() {
        let (live, baked) = ground(&BAY, &[]);
        let (a, b) = (disc(9, 21, 1_000.0), disc(30, 50, 500.0));
        let one = flood_edited(&Lake, &TangentWarp, R, &live, &baked, &[a, b]).unwrap();
        let two = flood_edited(&Lake, &TangentWarp, R, &live, &baked, &[b, a]).unwrap();
        assert_eq!(one.sorted(), two.sorted());
        assert_eq!(one.len(), BAY.len());
        // Ground dug everywhere floods the whole face outside the lake, from the lake's edge, and is not cut short.
        let all_dug = |_: Vec3| 60.0;
        let flat = |_: Vec3| 150.0;
        let o = flood_edited(&Lake, &TangentWarp, R, &all_dug, &flat, &[disc(32, 32, 1.0e7)]).unwrap();
        assert_eq!(o.len() as i64, N * N - 8 * N);
        assert!(!o.truncated && o.reads <= FLOOD_READ_CAP);
    }

    // spec: REND-065, GEN-204, TEST-187
    #[test]
    fn the_live_lakes_read_the_baked_water_and_the_flood_and_pass_the_liquid_on() {
        let live = LiveLakes::new(Arc::new(Lake));
        assert!(live.lake_at(Face(2), 3, 3).unwrap().is_some() && live.lake_at(Face(2), 9, 20).unwrap().is_none());
        let (l, b) = ground(&BAY, &[]);
        live.set_flood(Arc::new(flood_edited(&Lake, &TangentWarp, R, &l, &b, &[disc(9, 21, 1_000.0)]).unwrap()));
        assert_eq!(live.lake_at(Face(2), 9, 20).unwrap().map(|c| c.index), Some(0), "the flooded cell is the lake's");
        assert!(live.bowl_at(Face(2), 9, 20).unwrap().is_some(), "the bowl of the source is its water");
        assert!(live.lake_at(Face(2), 20, 20).unwrap().is_none() && live.lake_at(Face(3), 9, 20).unwrap().is_none());
        assert_eq!(live.cells(), N as usize);
        live.set_flood(Arc::new(FloodOverlay::empty()));
        assert!(live.lake_at(Face(2), 9, 20).unwrap().is_none(), "an undone edit dries the bay");
    }
}
