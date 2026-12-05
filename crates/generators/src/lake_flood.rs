//! The live flood of a lake over edited ground (REND-065, GEN-204, E5's follow-up): the lake's baked water is the cells of the commit's wet mask; an edit that digs a bay or a channel into its bank adds cells the bake never
//! saw. [`flood_edited`] grows the lake from its baked water over the live surface `B + L` (the edits included) through the cells an edit touched (`|live - baked| > TOUCH_EPSILON_M`) that lie under the lake's level,
//! 4-connected (across the edges of the cube's faces too), at the mask's local-cell resolution. Unedited ground is never flooded, so main's sub-level rim notches (GEN-167) stay dry; an island raised in the water needs no
//! cell here (the water producer tests the live surface against the level). The flood is a pure function of its inputs, walked in a fixed order (CON-14). [`LiveLakes`] is the mask source the water plan and the water
//! producer read: the baked water, the flood and the baked bowl (GEN-167), whole: the water pass decides per fragment where the water shows (`W - h`), so the mask covers the bowl.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

use planet_core::cube::{direction_to_face, face_to_direction, FaceMapping};
use planet_core::{Face, Vec3};

use crate::global::ReadError;
use crate::lake_water::{LakeCell, LakeMaskSource};

/// A cell is edited when the live surface differs from the baked one by more than this, in metres.
pub const TOUCH_EPSILON_M: f64 = 0.01;
/// The most cells one flood adds; a flood that reaches it stops and says so ([`FloodOverlay::truncated`]).
pub const FLOOD_CELL_CAP: usize = 1 << 20;
/// The most reads one flood makes (a read of the lake mask, or of the live or the baked surface); a flood that reaches it stops and says so.
pub const FLOOD_READ_CAP: usize = 1 << 23;

/// Where an edit may have changed the ground: a unit direction and the distance in metres its change reaches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FloodDisc {
    pub dir: Vec3,
    pub reach_m: f64,
}

/// The cells a flood added, each with the lake it belongs to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FloodOverlay {
    cells: HashMap<(u8, i64, i64), LakeCell>,
    /// The flood stopped at a cap: the lake is not flooded as far as the edits allow.
    pub truncated: bool,
    /// The reads the flood made.
    pub reads: usize,
    /// The box of the cells of each lake on each face, with the lake's level: what the frustum cut asks of a flood (REND-071), made once when the flood is complete.
    extents: Vec<FloodExtent>,
}

/// The box `i0..=i1` by `j0..=j1` of the cells a flood added to one lake on one face, and the lake's level.
#[derive(Clone, Copy, Debug, PartialEq)]
struct FloodExtent {
    face: u8,
    lake: (u8, u32),
    i0: i64,
    j0: i64,
    i1: i64,
    j1: i64,
    level_m: f64,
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

    /// The highest level of a lake the flood added a cell to inside the box `i0..=i1` by `j0..=j1` of `face`: the box of the flood's cells of a lake is what is tested, so a cell may be reported that the box
    /// holds without being flooded (the frustum cut keeps more, never less).
    pub fn highest_level_in(&self, face: Face, i0: i64, j0: i64, i1: i64, j1: i64) -> Option<f64> {
        self.extents
            .iter()
            .filter(|e| e.face == face.0 && e.i0 <= i1 && e.i1 >= i0 && e.j0 <= j1 && e.j1 >= j0)
            .map(|e| e.level_m)
            .fold(None, |b: Option<f64>, l| Some(b.map_or(l, |x| x.max(l))))
    }

    /// The extents of the cells now held (after the cells are final).
    fn finish(mut self) -> FloodOverlay {
        let mut boxes: HashMap<(u8, (u8, u32)), FloodExtent> = HashMap::new();
        for ((face, i, j), lake) in &self.cells {
            let e = boxes.entry((*face, (lake.face.0, lake.index))).or_insert(FloodExtent {
                face: *face,
                lake: (lake.face.0, lake.index),
                i0: *i,
                j0: *j,
                i1: *i,
                j1: *j,
                level_m: lake.level_m,
            });
            e.i0 = e.i0.min(*i);
            e.j0 = e.j0.min(*j);
            e.i1 = e.i1.max(*i);
            e.j1 = e.j1.max(*j);
        }
        let mut v: Vec<FloodExtent> = boxes.into_values().collect();
        v.sort_by_key(|e| (e.face, e.lake));
        self.extents = v;
        self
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

/// The unit direction of local cell `(i, j)` of `face` on a grid of `n` cells an edge (the cell's centre; the cell under a direction is [`LakeProducer::cell_of`](crate::lake_water::LakeProducer::cell_of)). A cell
/// just outside the face (an index of -1 or `n`) gives the direction of the neighbouring face's cell beyond the edge.
pub fn cell_direction(map: &dyn FaceMapping, n: i64, face: Face, i: i64, j: i64) -> Vec3 {
    face_to_direction(map, face, 2.0 * (i as f64 + 0.5) / n as f64 - 1.0, 2.0 * (j as f64 + 0.5) / n as f64 - 1.0)
}

/// The local cell under a unit direction (the same rule as `LakeProducer::cell_of`).
pub fn direction_cell(map: &dyn FaceMapping, n: i64, dir: Vec3) -> (Face, i64, i64) {
    let (face, u, v) = direction_to_face(map, dir);
    let to = |x: f64| libm::floor((x + 1.0) * 0.5 * n as f64).clamp(0.0, (n - 1) as f64) as i64;
    (face, to(u), to(v))
}

type Key = (u8, i64, i64);

/// [`flood_edited_capped`] at the caps of the viewer ([`FLOOD_CELL_CAP`], [`FLOOD_READ_CAP`]).
pub fn flood_edited(
    base: &dyn LakeMaskSource,
    map: &dyn FaceMapping,
    radius_m: f64,
    live: &(dyn Fn(Vec3) -> f64 + Sync),
    baked: &(dyn Fn(Vec3) -> f64 + Sync),
    discs: &[FloodDisc],
) -> Result<FloodOverlay, ReadError> {
    flood_edited_capped(base, map, radius_m, live, baked, discs, FLOOD_CELL_CAP, FLOOD_READ_CAP)
}

/// Grow the lakes of `base` over the cells the edits of `discs` touched. `live` is the surface `B + L` with the edits, `baked` the same without them (the field below the stamp stages), both in metres at a unit
/// direction; `radius_m` is the planet's radius, for the size of a cell. Seeds are the baked wet cells inside a disc's box with a dry 4-neighbour; a cell is added when it is under the lake's level on `live`, was
/// touched, and is 4-connected to the lake's water through added cells (a step over the edge of a face goes to the neighbouring face's cell). The seeds are walked in (face, row, column, lake) order (CON-14); a cell
/// takes the first lake that reaches it, and a lake that rejects a cell (above its level) does not keep another lake from taking it. The flood stops at `cap_cells` cells or `cap_reads` reads and says so.
#[allow(clippy::too_many_arguments)]
pub fn flood_edited_capped(
    base: &dyn LakeMaskSource,
    map: &dyn FaceMapping,
    radius_m: f64,
    live: &(dyn Fn(Vec3) -> f64 + Sync),
    baked: &(dyn Fn(Vec3) -> f64 + Sync),
    discs: &[FloodDisc],
    cap_cells: usize,
    cap_reads: usize,
) -> Result<FloodOverlay, ReadError> {
    let mut overlay = FloodOverlay::empty();
    let discs: Vec<FloodDisc> = discs.iter().copied().filter(|d| d.reach_m.is_finite() && d.reach_m >= 0.0).collect();
    if discs.is_empty() {
        return Ok(overlay);
    }
    let n = base.cells() as i64;
    let cell_m = radius_m * std::f64::consts::FRAC_PI_2 / n as f64;
    // A cell is near the edits when it lies within a disc's reach, two cells beyond it.
    let near = |dir: Vec3| discs.iter().any(|d| d.dir.angle_to(dir) * radius_m <= d.reach_m + 2.0 * cell_m);
    // The box of each disc on each face it reaches, in cells (a cell is at least 0.6 of the nominal width on the equal-angle grid).
    let mut boxes: Vec<(u8, i64, i64, i64, i64)> = Vec::new();
    for d in &discs {
        let r = libm::ceil(d.reach_m / (cell_m * 0.6)) as i64 + 2;
        for f in 0..6u8 {
            let face = Face(f);
            let w = d.dir.dot(face.normal());
            if w < 0.2 {
                continue;
            }
            let (s, t) = (map.plane_to_face(d.dir.dot(face.u_axis()) / w), map.plane_to_face(d.dir.dot(face.v_axis()) / w));
            let to = |x: f64| libm::floor((x + 1.0) * 0.5 * n as f64).clamp(-1.0e12, 1.0e12) as i64;
            let (ci, cj) = (to(s), to(t));
            let (i0, i1, j0, j1) = ((ci - r).max(0), (ci + r).min(n - 1), (cj - r).max(0), (cj + r).min(n - 1));
            if i0 <= i1 && j0 <= j1 {
                boxes.push((f, i0, i1, j0, j1));
            }
        }
    }
    const NEIGHBOURS: [(i64, i64); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];
    // The cell a step reaches: on the face, or the neighbouring face's cell beyond its edge.
    let step = |(f, i, j): Key, (di, dj): (i64, i64)| -> Key {
        let (ni, nj) = (i + di, j + dj);
        if (0..n).contains(&ni) && (0..n).contains(&nj) {
            (f, ni, nj)
        } else {
            let (face, ci, cj) = direction_cell(map, n, cell_direction(map, n, Face(f), ni, nj));
            (face.0, ci, cj)
        }
    };
    let dir_of = |(f, i, j): Key| cell_direction(map, n, Face(f), i, j);
    // The seeds: baked wet cells in a box with a dry neighbour near the edits; the dry cell is the first candidate of the flood, with the wet cell's lake.
    let mut scanned: HashSet<Key> = HashSet::new();
    let mut candidates: Vec<(Key, LakeCell)> = Vec::new();
    'scan: for &(f, i0, i1, j0, j1) in &boxes {
        for j in j0..=j1 {
            for i in i0..=i1 {
                if !scanned.insert((f, i, j)) {
                    continue;
                }
                overlay.reads += 1;
                if overlay.reads > cap_reads {
                    overlay.truncated = true;
                    break 'scan;
                }
                let Some(lake) = base.lake_at(Face(f), i, j)? else { continue };
                for nb in NEIGHBOURS {
                    let k = step((f, i, j), nb);
                    overlay.reads += 1;
                    if base.lake_at(Face(k.0), k.1, k.2)?.is_none() && near(dir_of(k)) {
                        candidates.push((k, lake));
                    }
                }
            }
        }
    }
    candidates.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then(a.1.face.0.cmp(&b.1.face.0))
            .then(a.1.index.cmp(&b.1.index))
            .then(a.1.level_m.to_bits().cmp(&b.1.level_m.to_bits()))
    });
    let mut queue: VecDeque<(Key, LakeCell)> = candidates.into();
    // A lake that rejects a cell does not keep another lake from taking it: a cell is visited once per lake.
    let mut visited: HashSet<(Key, u8, u32)> = HashSet::new();
    while let Some((key, lake)) = queue.pop_front() {
        if overlay.cells.contains_key(&key) || !visited.insert((key, lake.face.0, lake.index)) {
            continue;
        }
        if overlay.cells.len() >= cap_cells || overlay.reads + 2 > cap_reads {
            overlay.truncated = true;
            break;
        }
        let (l, b) = (live(dir_of(key)), baked(dir_of(key)));
        overlay.reads += 2;
        // Under the level and touched by an edit; a NaN height is neither, so it never floods.
        let floods = l < lake.level_m && (l - b).abs() > TOUCH_EPSILON_M;
        if !floods {
            continue;
        }
        overlay.cells.insert(key, lake);
        for nb in NEIGHBOURS {
            let k = step(key, nb);
            overlay.reads += 1;
            if !overlay.cells.contains_key(&k) && base.lake_at(Face(k.0), k.1, k.2)?.is_none() && near(dir_of(k)) {
                queue.push_back((k, lake));
            }
        }
    }
    Ok(overlay.finish())
}

/// The lakes the water plan and the water producer read (REND-065): the commit's baked water, the flood of the edits over it and the commit's bowl (the water and the basin cells above it up to the spill rim,
/// GEN-167), whole. The baked wet mask is dry where the basin lies above the level on the bake's surface while the live surface can lie under it, so the water pass reads the bowl and decides per fragment
/// (`W - h`) where the water shows; a mask that held only the baked water and the flood cut the lake's water, and the ground tint that follows it, along the cells of the mask (frames 55698, 7317, 19035).
pub struct LiveLakes {
    base: Arc<dyn LakeMaskSource + Send + Sync>,
    flood: RwLock<Arc<FloodOverlay>>,
    revision: AtomicU64,
}

impl LiveLakes {
    pub fn new(base: Arc<dyn LakeMaskSource + Send + Sync>) -> LiveLakes {
        LiveLakes { base, flood: RwLock::new(Arc::new(FloodOverlay::empty())), revision: AtomicU64::new(0) }
    }

    /// The commit's own lakes.
    pub fn base(&self) -> &Arc<dyn LakeMaskSource + Send + Sync> {
        &self.base
    }

    /// Replace the flood (after an edit); the revision moves when the cells differ, so a caller that keeps answers of the lakes (the water plan) knows to ask again.
    pub fn set_flood(&self, flood: Arc<FloodOverlay>) {
        let mut held = self.flood.write().unwrap_or_else(|p| p.into_inner());
        if held.cells != flood.cells {
            self.revision.fetch_add(1, Ordering::Relaxed);
        }
        *held = flood;
    }

    /// The flood now in force.
    pub fn flood(&self) -> Arc<FloodOverlay> {
        Arc::clone(&self.flood.read().unwrap_or_else(|p| p.into_inner()))
    }

    /// A number that moves whenever the flooded cells change.
    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Relaxed)
    }
}

impl LakeMaskSource for LiveLakes {
    fn identity(&self) -> u64 {
        // the baked mask's: the live flood is not part of what a halo reads (GEN-204, GEN-205)
        self.base.identity()
    }
    fn holds_live_flood(&self) -> bool {
        true
    }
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

    /// The bowl: the water (baked or flooded) and the commit's bowl whole (REND-065, GEN-167, GEN-204); the water producer keeps the cells whose live surface is under the level.
    fn bowl_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
        if let Some(c) = self.lake_at(face, i, j)? {
            return Ok(Some(c));
        }
        self.base.bowl_at(face, i, j)
    }

    /// The baked lakes' highest level in the box and the flood's: a channel dug far from the baked water floods at the lake's level, and a node over it is kept (REND-071).
    fn highest_level_in(&self, face: Face, i0: i64, j0: i64, i1: i64, j1: i64) -> Result<Option<f64>, ReadError> {
        let base = self.base.highest_level_in(face, i0, j0, i1, j1)?;
        let flood = self.flood.read().unwrap_or_else(|p| p.into_inner()).highest_level_in(face, i0, j0, i1, j1);
        Ok(match (base, flood) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        })
    }
    fn highest_level(&self) -> Result<Option<f64>, ReadError> {
        self.base.highest_level()
    }
    fn cull_key(&self) -> u64 {
        self.base.cull_key()
    }
    /// The flood's revision: the cached volumes of the node selection are dropped when the flooded cells change, whatever the edits' reach (REND-071).
    fn cull_revision(&self) -> u64 {
        self.revision()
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
        fn identity(&self) -> u64 {
            0 // a source with no identity (a test source)
        }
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
        // Ground dug everywhere floods the whole face outside the lake, from the lake's edge, and is not cut short; the flood goes on over the edges of the face.
        let all_dug = |_: Vec3| 60.0;
        let flat = |_: Vec3| 150.0;
        let o = flood_edited(&Lake, &TangentWarp, R, &all_dug, &flat, &[disc(32, 32, 1.0e7)]).unwrap();
        assert!(!o.truncated && o.reads <= FLOOD_READ_CAP);
        assert!(o.len() as i64 >= N * N - 8 * N, "at least the face outside the lake: {}", o.len());
    }

    // spec: REND-065, GEN-204, TEST-187
    #[test]
    fn a_flood_that_reaches_a_cap_stops_and_says_so() {
        let (all_dug, flat) = (|_: Vec3| 60.0, |_: Vec3| 150.0);
        let o = flood_edited_capped(&Lake, &TangentWarp, R, &all_dug, &flat, &[disc(32, 32, 1.0e7)], 5, FLOOD_READ_CAP).unwrap();
        assert!(o.truncated && o.len() <= 5, "five cells at most: {}", o.len());
        let o = flood_edited_capped(&Lake, &TangentWarp, R, &all_dug, &flat, &[disc(32, 32, 1.0e7)], FLOOD_CELL_CAP, 200).unwrap();
        assert!(
            o.truncated && o.reads <= 208,
            "the reads are bounded too, the scan of the box included (a cell's neighbour reads finish after the check): {}",
            o.reads
        );
    }

    /// Face 2's lake on its edge columns (the last four), and the face beyond that edge.
    struct EdgeLake;
    impl LakeMaskSource for EdgeLake {
        fn identity(&self) -> u64 {
            0 // a source with no identity (a test source)
        }
        fn cells(&self) -> usize {
            N as usize
        }
        fn lake_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
            Ok((face == Face(2) && (0..N).contains(&j) && (N - 4..N).contains(&i)).then_some(LakeCell {
                face: Face(2),
                index: 0,
                level_m: LEVEL,
            }))
        }
    }

    // spec: REND-065, GEN-204, TEST-187
    #[test]
    fn a_bay_dug_across_the_edge_of_a_face_floods_on_the_neighbouring_face_too() {
        // The cell beyond the edge at row 30, and the 3 by 3 cells round it on the other face.
        let (beyond, bi, bj) = direction_cell(&TangentWarp, N, cell_direction(&TangentWarp, N, Face(2), N, 30));
        assert_ne!(beyond, Face(2), "the edge leads to another face");
        let centre = cell_direction(&TangentWarp, N, beyond, bi, bj);
        let on_bay = move |d: Vec3| {
            let (f, i, j) = direction_cell(&TangentWarp, N, d);
            f == beyond && (bi - 1..=bi + 1).contains(&i) && (bj - 1..=bj + 1).contains(&j)
        };
        let baked = |d: Vec3| if direction_cell(&TangentWarp, N, d).0 == Face(2) && cell_of(d).0 >= N - 4 { 50.0 } else { 150.0 };
        let live = move |d: Vec3| if on_bay(d) { 60.0 } else { baked(d) };
        let o = flood_edited(&EdgeLake, &TangentWarp, R, &live, &baked, &[FloodDisc { dir: centre, reach_m: 600.0 }]).unwrap();
        assert!(!o.is_empty(), "the bay on the other face floods from the lake over the edge");
        assert!(
            o.sorted().iter().all(|((f, _, _), c)| *f == beyond.0 && c.index == 0),
            "every flooded cell is on the neighbouring face, the lake's own"
        );
        assert!(o.get(beyond, bi, bj).is_some(), "the cell of the bay's centre is flooded");
    }

    /// Two lakes on face 2: the lower one (index 0, 100 m) holds `i < 8`, the higher one (index 1, 120 m) the last eight columns.
    struct TwoLakes;
    impl LakeMaskSource for TwoLakes {
        fn identity(&self) -> u64 {
            0 // a source with no identity (a test source)
        }
        fn cells(&self) -> usize {
            N as usize
        }
        fn lake_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
            if face != Face(2) || !(0..N).contains(&j) {
                return Ok(None);
            }
            Ok(match i {
                0..=7 => Some(LakeCell { face: Face(2), index: 0, level_m: 100.0 }),
                56..=63 => Some(LakeCell { face: Face(2), index: 1, level_m: 120.0 }),
                _ => None,
            })
        }
    }

    // spec: REND-065, GEN-204, TEST-187
    #[test]
    fn a_lower_lake_does_not_keep_a_higher_one_from_flooding_a_channel_that_lies_above_its_own_level() {
        // The channel (row 20, cells 8 to 55) is at 110 m: under the higher lake's level (120 m), over the lower one's (100 m).
        let baked = |d: Vec3| if cell_of(d).0 < 8 || cell_of(d).0 >= 56 { 50.0 } else { 150.0 };
        let live = move |d: Vec3| {
            let (i, j) = cell_of(d);
            if j == 20 && (8..56).contains(&i) {
                110.0
            } else {
                baked(d)
            }
        };
        let o = flood_edited(&TwoLakes, &TangentWarp, R, &live, &baked, &[disc(32, 20, 8_000.0)]).unwrap();
        for i in 8..56 {
            assert_eq!(
                o.get(Face(2), i, 20).map(|c| c.index),
                Some(1),
                "cell {i} of the channel is the higher lake's: the lower lake's rejection of cell 8 did not take it"
            );
        }
        assert_eq!(o.len(), 48);
    }

    /// The lake of `Lake` with a bowl: the cells `i < 24` of face 2 (the water, `i < 8`, and the basin above it).
    struct BowlLake;
    impl LakeMaskSource for BowlLake {
        fn identity(&self) -> u64 {
            0 // a source with no identity (a test source)
        }
        fn cells(&self) -> usize {
            N as usize
        }
        fn lake_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
            Lake.lake_at(face, i, j)
        }
        fn bowl_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
            Ok((face == Face(2) && (0..N).contains(&j) && (0..24).contains(&i)).then_some(LakeCell {
                face: Face(2),
                index: 0,
                level_m: LEVEL,
            }))
        }
    }

    // spec: REND-065, GEN-204, TEST-194
    #[test]
    fn the_live_lakes_serve_the_commits_bowl_whole_with_the_water_and_the_flood_and_the_wet_mask_stays_the_water() {
        let live = LiveLakes::new(Arc::new(BowlLake));
        // The bowl is the commit's: the water, the basin above it, and nothing past its rim or on another face.
        for i in 0..24 {
            assert_eq!(live.bowl_at(Face(2), i, 20).unwrap().map(|c| c.index), Some(0), "cell {i} of the bowl");
        }
        assert!(live.bowl_at(Face(2), 24, 20).unwrap().is_none() && live.bowl_at(Face(3), 3, 20).unwrap().is_none());
        // The wet mask (the water) is not the bowl: a basin cell above the baked water is no lake water.
        assert!(live.lake_at(Face(2), 3, 20).unwrap().is_some() && live.lake_at(Face(2), 15, 20).unwrap().is_none());
        // A flood over an edit adds its cells to the water and the bowl stays whole.
        let (l, b) = ground(&BAY, &[]);
        live.set_flood(Arc::new(flood_edited(&BowlLake, &TangentWarp, R, &l, &b, &[disc(9, 21, 1_000.0)]).unwrap()));
        assert_eq!(live.lake_at(Face(2), 9, 20).unwrap().map(|c| c.index), Some(0), "the flooded cell is the lake's water");
        assert_eq!(live.bowl_at(Face(2), 9, 20).unwrap().map(|c| c.index), Some(0));
        assert_eq!(live.bowl_at(Face(2), 20, 20).unwrap().map(|c| c.index), Some(0), "the bowl stays whole");
    }

    // spec: REND-065, GEN-204, TEST-187
    #[test]
    fn the_live_lakes_read_the_baked_water_and_the_flood_and_pass_the_liquid_on_and_count_the_changes_of_the_flood() {
        let live = LiveLakes::new(Arc::new(Lake));
        assert!(live.lake_at(Face(2), 3, 3).unwrap().is_some() && live.lake_at(Face(2), 9, 20).unwrap().is_none());
        assert_eq!(live.revision(), 0);
        let (l, b) = ground(&BAY, &[]);
        live.set_flood(Arc::new(flood_edited(&Lake, &TangentWarp, R, &l, &b, &[disc(9, 21, 1_000.0)]).unwrap()));
        assert_eq!(live.lake_at(Face(2), 9, 20).unwrap().map(|c| c.index), Some(0), "the flooded cell is the lake's");
        assert!(live.bowl_at(Face(2), 9, 20).unwrap().is_some(), "the bowl of the source is its water");
        assert!(live.lake_at(Face(2), 20, 20).unwrap().is_none() && live.lake_at(Face(3), 9, 20).unwrap().is_none());
        assert_eq!(live.cells(), N as usize);
        assert_eq!(live.revision(), 1, "a flood that differs moves the revision");
        let revision = live.cull_revision();
        assert_ne!(revision, LiveLakes::new(Arc::new(Lake)).cull_revision(), "the flood's revision is the cut's revision (REND-071)");
        live.set_flood(live.flood());
        assert_eq!(live.revision(), 1, "the same flood does not");
        assert_eq!(live.cull_revision(), revision, "nor does it move the cut's revision");
        assert_eq!(live.cull_key(), LiveLakes::new(Arc::new(Lake)).cull_key(), "the key is the source's, not the flood's");
        live.set_flood(Arc::new(FloodOverlay::empty()));
        assert!(live.lake_at(Face(2), 9, 20).unwrap().is_none(), "an undone edit dries the bay");
        assert_eq!(live.revision(), 2);
    }

    /// A channel of row 20 from the lake's edge (cell 8) out to cell 20, dug to 60 m: 12 cells of flood, the last 12 cells from the baked water.
    static CHANNEL: [(i64, i64); 13] =
        [(8, 20), (9, 20), (10, 20), (11, 20), (12, 20), (13, 20), (14, 20), (15, 20), (16, 20), (17, 20), (18, 20), (19, 20), (20, 20)];

    // spec: REND-071, GEN-204, TEST-188
    #[test]
    fn a_channel_dug_far_from_the_baked_water_keeps_the_lakes_level_for_the_frustum_cut_while_the_dry_ground_beside_it_has_none() {
        use crate::water::LakeCull;
        let (live_surface, baked) = ground(&CHANNEL, &[]);
        let o = flood_edited(&Lake, &TangentWarp, R, &live_surface, &baked, &[disc(14, 20, 2_500.0)]).unwrap();
        assert_eq!(o.len(), CHANNEL.len(), "the whole channel floods");
        // The overlay's own box query: the channel's box answers inside it and on its border, none outside it or on another face.
        assert_eq!(o.highest_level_in(Face(2), 18, 19, 22, 21), Some(LEVEL));
        assert_eq!(o.highest_level_in(Face(2), 20, 20, 30, 30), Some(LEVEL), "a box that holds the last flooded cell");
        assert_eq!(o.highest_level_in(Face(2), 21, 0, 40, 40), None, "a box past the last cell");
        assert_eq!(o.highest_level_in(Face(2), 0, 30, 40, 40), None, "a box over other rows");
        assert_eq!(o.highest_level_in(Face(3), 8, 20, 20, 20), None, "another face");
        let lakes = Arc::new(LiveLakes::new(Arc::new(Lake)));
        // A cap of about a cell, at the channel's far end (12 cells from the baked water) and on the dry ground beside it.
        // (A cap under the lookup's reach: 0.2 of a cell.)
        let r = 0.2 * 157.0 / R;
        let at = |i: i64, j: i64| cell_direction(&TangentWarp, N, Face(2), i, j);
        let cull = LakeCull::new(lakes.clone(), Arc::new(TangentWarp));
        assert_eq!(cull.highest_level(at(20, 20), r), None, "before the edit the end of the channel is far from any lake");
        lakes.set_flood(Arc::new(o));
        assert_eq!(cull.highest_level(at(20, 20), r), Some(LEVEL), "the flooded channel names the lake's level there");
        assert_eq!(cull.highest_level(at(16, 20), r), Some(LEVEL));
        assert_eq!(cull.highest_level(at(20, 40), r), None, "dry ground twenty rows from the channel has none");
        lakes.set_flood(Arc::new(FloodOverlay::empty()));
        assert_eq!(cull.highest_level(at(20, 20), r), None, "an undone edit takes it back");
    }
}
