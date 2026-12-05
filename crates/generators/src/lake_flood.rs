//! The live flood of a lake over edited ground (REND-065, GEN-204, E5's follow-up): the lake's baked water is the cells of the commit's wet mask; an edit that digs a bay or a channel into its bank adds cells the bake never
//! saw. [`flood_edited`] grows the lake from its baked water over the live surface `B + L` (the edits included) through the cells an edit touched (`|live - baked| > TOUCH_EPSILON_M`) that lie under the lake's level,
//! 4-connected (across the edges of the cube's faces too), at the mask's local-cell resolution. Unedited ground is never flooded, so main's sub-level rim notches (GEN-167) stay dry; an island raised in the water needs no
//! cell here (the water producer tests the live surface against the level). The flood is a pure function of its inputs, walked in a fixed order (CON-14). [`LiveLakes`] is the mask source the water plan and the water
//! producer read: the baked water, the flood and, under the live surface, the cells of the baked bowl that stand under their lake's level and join its water ([`LiveLakes::bowl_under`]).

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};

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
    /// A number for the edits whose reach holds a cell of a lake's bowl that is not baked water (0: none): the connected cells of the bowl may differ with them even where no cell is flooded.
    bowl_stamp: u64,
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

    /// This flood with the revision of the definition mixed into its bowl stamp when an edit holds a cell of a bowl: an item changed in place (the same anchor and reach, another amount) moves the stamp too, so a
    /// caller that keeps answers read under the live surface asks again (`LiveLakes::set_flood`). A flood no edit's bowl touches keeps stamp 0.
    pub fn with_definition_revision(mut self, revision: u64) -> FloodOverlay {
        if self.bowl_stamp != 0 {
            self.bowl_stamp = planet_core::hash::hash_u64s(0x0062_6f78, &[self.bowl_stamp, revision]) | 1;
        }
        self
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
    let mut boxes: Vec<(u8, i64, i64, i64, i64, usize)> = Vec::new();
    for (di, d) in discs.iter().enumerate() {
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
                boxes.push((f, i0, i1, j0, j1, di));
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
    // The discs whose box holds a cell of a lake's bowl that is not baked water: an edit there may cut or join the bowl's connected cells (`LiveLakes::bowl_under`), whatever the flood.
    let mut touches_bowl = vec![false; discs.len()];
    let mut bowl_dry: HashSet<Key> = HashSet::new();
    'scan: for &(f, i0, i1, j0, j1, _) in &boxes {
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
                let Some(lake) = base.lake_at(Face(f), i, j)? else {
                    if base.bowl_at(Face(f), i, j)?.is_some() {
                        bowl_dry.insert((f, i, j));
                    }
                    continue;
                };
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
    // Every disc whose box holds a bowl cell is marked, also one a disc before it already scanned (the stamp does not depend on the discs' order); a scan that stopped at its read cap saw no cell of the
    // discs after it, so every disc counts as touching (the stamp keeps more, never less).
    if overlay.truncated {
        touches_bowl.fill(true);
    }
    for &(f, i0, i1, j0, j1, di) in &boxes {
        if !touches_bowl[di] {
            touches_bowl[di] = (j0..=j1).any(|j| (i0..=i1).any(|i| bowl_dry.contains(&(f, i, j))));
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
    // The stamp of the edits that touch a bowl, the discs sorted (the same for the discs in any order, CON-14): it moves when such an edit moves or changes its reach.
    let mut touching: Vec<[u64; 4]> = discs
        .iter()
        .zip(&touches_bowl)
        .filter(|(_, t)| **t)
        .map(|(d, _)| [d.dir.x.to_bits(), d.dir.y.to_bits(), d.dir.z.to_bits(), d.reach_m.to_bits()])
        .collect();
    touching.sort_unstable();
    let stamp: Vec<u64> = touching.into_iter().flatten().collect();
    overlay.bowl_stamp = if stamp.is_empty() { 0 } else { planet_core::hash::hash_u64s(0x0062_6f77, &stamp) | 1 };
    Ok(overlay.finish())
}

/// The most cells one search of a bowl visits ([`LiveLakes::bowl_under`]); a search that reaches it answers wet (a part of a bowl that large is the lake's own).
pub const BOWL_SEARCH_CAP: usize = 1 << 16;
/// The most surfaces (tokens) whose answers [`LiveLakes`] keeps at once.
const BOWL_MEMO_TOKENS: usize = 4;

/// What [`LiveLakes`] remembers of its bowl searches: per surface token, per cell, whether the cell is connected to its lake's water (a pure function of the cell, the baked bowl, the flood and the surface).
#[derive(Default)]
struct BowlMemo {
    /// The flood revision the answers were made under.
    revision: u64,
    cells: HashMap<u64, HashMap<Key, bool>>,
}

/// The lakes the water plan and the water producer read (REND-065): the commit's baked water, the flood of the edits over it and, under a live surface ([`LakeMaskSource::bowl_under`]), the cells of the
/// bake's bowl that stand under their lake's level and are 4-connected to its water through such cells. Without a surface the bowl is the water (`bowl_at`).
pub struct LiveLakes {
    base: Arc<dyn LakeMaskSource + Send + Sync>,
    flood: RwLock<Arc<FloodOverlay>>,
    revision: AtomicU64,
    memo: Mutex<BowlMemo>,
    search_cap: usize,
}

impl LiveLakes {
    pub fn new(base: Arc<dyn LakeMaskSource + Send + Sync>) -> LiveLakes {
        LiveLakes {
            base,
            flood: RwLock::new(Arc::new(FloodOverlay::empty())),
            revision: AtomicU64::new(0),
            memo: Mutex::new(BowlMemo::default()),
            search_cap: BOWL_SEARCH_CAP,
        }
    }

    /// These lakes with another cap on the cells one bowl search visits (a test sets a small one).
    pub fn with_search_cap(mut self, cap: usize) -> LiveLakes {
        self.search_cap = cap;
        self
    }

    /// The commit's own lakes.
    pub fn base(&self) -> &Arc<dyn LakeMaskSource + Send + Sync> {
        &self.base
    }

    /// Replace the flood (after an edit); the revision moves when the cells or the bowl stamp differ, so a caller that keeps answers of the lakes (the water plan) knows to ask again.
    pub fn set_flood(&self, flood: Arc<FloodOverlay>) {
        let mut held = self.flood.write().unwrap_or_else(|p| p.into_inner());
        if held.cells != flood.cells || held.bowl_stamp != flood.bowl_stamp {
            self.revision.fetch_add(1, Ordering::Relaxed);
        }
        *held = flood;
    }

    /// Whether the cell `start` of the lake `lake`'s bowl, which is not water, is 4-connected to the lake's water (the baked water or the flood) through cells of that bowl whose live surface is under the lake's level
    /// (REND-065). A breadth-first walk in a fixed order (CON-14) over integer cell indices (a step over a face's edge goes to the neighbouring face's cell, as in the flood); its answer is a function of the cell, the
    /// bowl, the flood and the surface alone, so no tiling and no order of asking changes it (CON-30); every cell it visits shares the answer and is remembered.
    fn bowl_connected(
        &self,
        map: &dyn FaceMapping,
        start: Key,
        lake: LakeCell,
        surface: &(dyn Fn(Vec3) -> f64 + Sync),
        memo: &mut HashMap<Key, bool>,
        flood: &FloodOverlay,
    ) -> Result<bool, ReadError> {
        if let Some(&known) = memo.get(&start) {
            return Ok(known);
        }
        let n = self.base.cells() as i64;
        let same = |c: LakeCell| c.face == lake.face && c.index == lake.index;
        let dir_of = |(f, i, j): Key| cell_direction(map, n, Face(f), i, j);
        const NEIGHBOURS: [(i64, i64); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];
        let step = |(f, i, j): Key, (di, dj): (i64, i64)| -> Key {
            let (ni, nj) = (i + di, j + dj);
            if (0..n).contains(&ni) && (0..n).contains(&nj) {
                (f, ni, nj)
            } else {
                let (face, ci, cj) = direction_cell(map, n, cell_direction(map, n, Face(f), ni, nj));
                (face.0, ci, cj)
            }
        };
        let mut seen: HashSet<Key> = HashSet::new();
        let mut order: Vec<Key> = Vec::new();
        let mut queue: VecDeque<Key> = VecDeque::new();
        seen.insert(start);
        queue.push_back(start);
        let mut connected = false;
        while let Some(k) = queue.pop_front() {
            if let Some(&known) = memo.get(&k) {
                if known {
                    connected = true;
                    break;
                }
                continue;
            }
            // Water of the lake: the baked cell or the flooded one.
            let is_water = self.base.lake_at(Face(k.0), k.1, k.2)?.is_some_and(same) || flood.get(Face(k.0), k.1, k.2).is_some_and(same);
            if is_water {
                connected = true;
                break;
            }
            order.push(k);
            if order.len() >= self.search_cap {
                connected = true;
                break;
            }
            for nb in NEIGHBOURS {
                let nk = step(k, nb);
                if !seen.insert(nk) {
                    continue;
                }
                if memo.get(&nk) == Some(&false) {
                    continue;
                }
                let water = self.base.lake_at(Face(nk.0), nk.1, nk.2)?.is_some_and(same) || flood.get(Face(nk.0), nk.1, nk.2).is_some_and(same);
                let in_bowl = water || self.base.bowl_at(Face(nk.0), nk.1, nk.2)?.is_some_and(same);
                if in_bowl && (water || surface(dir_of(nk)) < lake.level_m) {
                    queue.push_back(nk);
                }
            }
        }
        for k in order {
            memo.insert(k, connected);
        }
        Ok(connected)
    }

    /// The lake a cell belongs to when it is water (baked or flooded) or a bowl cell under its lake's level on `surface` that is 4-connected to the water ([`LiveLakes::bowl_connected`]); the answers are kept per `token`.
    fn bowl_joined(
        &self,
        map: &dyn FaceMapping,
        face: Face,
        i: i64,
        j: i64,
        surface: &(dyn Fn(Vec3) -> f64 + Sync),
        token: u64,
    ) -> Result<Option<LakeCell>, ReadError> {
        if let Some(c) = self.lake_at(face, i, j)? {
            return Ok(Some(c));
        }
        let Some(lake) = self.base.bowl_at(face, i, j)? else { return Ok(None) };
        let n = self.base.cells() as i64;
        if !(surface(cell_direction(map, n, face, i, j)) < lake.level_m) {
            return Ok(None);
        }
        // The revision is read before the flood: a `set_flood` between the two reads leaves the answers under the old revision with the new flood, and the next call drops them.
        let revision = self.revision();
        let flood = self.flood();
        let mut memo = self.memo.lock().unwrap_or_else(|p| p.into_inner());
        if memo.revision != revision {
            memo.cells.clear();
            memo.revision = revision;
        }
        if !memo.cells.contains_key(&token) && memo.cells.len() >= BOWL_MEMO_TOKENS {
            memo.cells.clear();
        }
        let cells = memo.cells.entry(token).or_default();
        let connected = self.bowl_connected(map, (face.0, i, j), lake, surface, cells, &flood)?;
        Ok(connected.then_some(lake))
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

    /// The bowl under the live surface (REND-065): the water (baked or flooded), and the cells of the bake's bowl that stand under their lake's level on `surface` and are 4-connected to that lake's water through
    /// such cells ([`LiveLakes::bowl_connected`]), and the bowl cells beside those (the ring of 8 neighbours, so the mask holds every cell the water can reach in a fragment); a cell of the bowl that is cut off from the water
    /// (a hollow beside the lake, a part a raised edit separated) is dry. A pure function of the cell, the bowl, the flood and the surface of `token`: the answers are kept per token and dropped when the flood moves.
    fn bowl_under(
        &self,
        map: &dyn FaceMapping,
        face: Face,
        i: i64,
        j: i64,
        surface: &(dyn Fn(Vec3) -> f64 + Sync),
        token: u64,
    ) -> Result<Option<LakeCell>, ReadError> {
        if let Some(c) = self.bowl_joined(map, face, i, j, surface, token)? {
            return Ok(Some(c));
        }
        // The ring: a bowl cell beside (8 neighbours, across a face's edge too) a cell of its lake's water or a joined cell is in the mask as well. The GPU decides water per fragment inside the mask, so the mask is a
        // superset of where water can show: a cell whose centre stands above the level but whose area is partly under it is read as wet.
        let Some(lake) = self.base.bowl_at(face, i, j)? else { return Ok(None) };
        let n = self.base.cells() as i64;
        for di in -1i64..=1 {
            for dj in -1i64..=1 {
                if di == 0 && dj == 0 {
                    continue;
                }
                let (ni, nj) = (i + di, j + dj);
                let (nf, ni, nj) = if (0..n).contains(&ni) && (0..n).contains(&nj) {
                    (face, ni, nj)
                } else {
                    direction_cell(map, n, cell_direction(map, n, face, ni, nj))
                };
                if self.bowl_joined(map, nf, ni, nj, surface, token)?.is_some_and(|c| c.face == lake.face && c.index == lake.index) {
                    return Ok(Some(lake));
                }
            }
        }
        Ok(None)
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

    /// Face 2 of 64 cells: the lake's baked water is the cells `i < 8`; its bowl (the water and the basin above it up to the rim) the cells `i < 24`, every row; the level is 100 m.
    struct BowlLake;
    impl LakeMaskSource for BowlLake {
        fn cells(&self) -> usize {
            N as usize
        }
        fn lake_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
            Lake.lake_at(face, i, j)
        }
        fn bowl_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
            Ok((face == Face(2) && (0..N).contains(&j) && (0..24).contains(&i)).then_some(LakeCell { face: Face(2), index: 0, level_m: LEVEL }))
        }
    }

    /// The live surface: 150 m on the bank, 50 m in the baked water, and 60 m (under the level) in the cells of `low` (the dry bowl cells that stand under the water); `high` raises cells to 150 m (an edit).
    fn bowl_ground(low: &'static [(i64, i64)], high: &'static [(i64, i64)]) -> impl Fn(Vec3) -> f64 + Sync {
        move |d: Vec3| {
            let (i, j) = cell_of(d);
            if high.contains(&(i, j)) {
                150.0
            } else if i < 8 {
                50.0
            } else if low.contains(&(i, j)) {
                60.0
            } else {
                150.0
            }
        }
    }

    fn wet(lakes: &LiveLakes, surface: &(dyn Fn(Vec3) -> f64 + Sync), token: u64, i: i64, j: i64) -> bool {
        lakes.bowl_under(&TangentWarp, Face(2), i, j, surface, token).unwrap().is_some()
    }

    /// The cells (row 20, columns 8 to 14) joined to the water, a pocket of three cells (rows 30, columns 16 and 17, and 18 on row 31) the bowl holds apart from it, and a lone cell (18, 40).
    static CORRIDOR: [(i64, i64); 7] = [(8, 20), (9, 20), (10, 20), (11, 20), (12, 20), (13, 20), (14, 20)];
    static POCKETS: [(i64, i64); 4] = [(16, 30), (17, 30), (18, 31), (18, 40)];

    fn all_low() -> &'static [(i64, i64)] {
        static ALL: std::sync::OnceLock<Vec<(i64, i64)>> = std::sync::OnceLock::new();
        ALL.get_or_init(|| CORRIDOR.iter().chain(POCKETS.iter()).copied().collect())
    }

    // spec: REND-065, GEN-207, TEST-194
    #[test]
    fn a_dry_bowl_cell_under_the_live_surface_is_wet_where_it_joins_the_water_and_a_pocket_the_bowl_holds_apart_is_dry() {
        let lakes = LiveLakes::new(Arc::new(BowlLake));
        let s = bowl_ground(all_low(), &[]);
        assert!(wet(&lakes, &s, 1, 3, 3), "the baked water is wet");
        for &(i, j) in &CORRIDOR {
            assert!(wet(&lakes, &s, 1, i, j), "the bowl cell ({i}, {j}) stands under the level and joins the water through the cells beside it");
        }
        assert!(wet(&lakes, &s, 1, 15, 20), "the bowl cell beside the corridor stands above the level but is in the ring of a joined cell");
        assert!(!wet(&lakes, &s, 1, 16, 20), "two cells from the last joined one, above the level, is dry");
        for &(i, j) in &POCKETS {
            assert!(!wet(&lakes, &s, 1, i, j), "the pocket ({i}, {j}) stands under the level but no cell of its neighbours does and the water is not beside it");
        }
        assert!(!wet(&lakes, &s, 1, 30, 20), "a cell outside the bowl is dry whatever its height");
        // Without a surface the bowl is the water: the baked cells and the flood only.
        assert!(lakes.bowl_at(Face(2), 3, 3).unwrap().is_some() && lakes.bowl_at(Face(2), 10, 20).unwrap().is_none());
    }

    // spec: REND-065, GEN-207, TEST-194
    #[test]
    fn a_bowl_cell_above_the_level_beside_the_water_or_a_joined_cell_is_in_the_mask_and_the_cell_two_away_is_not() {
        static LOW: [(i64, i64); 1] = [(9, 40)];
        let lakes = LiveLakes::new(Arc::new(BowlLake));
        let s = bowl_ground(&LOW, &[]);
        assert!(wet(&lakes, &s, 1, 8, 5), "beside the baked water (i < 8), above the level: the ring");
        assert!(!wet(&lakes, &s, 1, 9, 5), "one cell further is dry");
        assert!(wet(&lakes, &s, 1, 8, 41), "(8, 41) is beside the water (7, 41) and diagonal to the low cell (9, 40)");
        // The low cell (9, 40) is separated from the water by the cells (8, 39 to 41), above the level: it is a pocket, and the ring (joined cells only) does not hold it.
        assert!(!wet(&lakes, &s, 1, 9, 40), "a pocket of one cell two cells from the water stays dry");
    }

    // spec: REND-065, GEN-207, TEST-194
    #[test]
    fn a_bowl_cell_an_edit_raised_above_the_level_is_dry_and_cuts_off_the_cells_behind_it_and_the_undone_edit_gives_them_back() {
        static RAISED: [(i64, i64); 1] = [(9, 20)];
        let lakes = LiveLakes::new(Arc::new(BowlLake));
        let (before, edited) = (bowl_ground(&CORRIDOR, &[]), bowl_ground(&CORRIDOR, &RAISED));
        assert!(wet(&lakes, &before, 1, 12, 20));
        assert!(wet(&lakes, &edited, 2, 9, 20), "the raised cell is above the level but beside the joined cell (8, 20): the ring holds it");
        assert!(!wet(&lakes, &edited, 2, 10, 20), "the cell behind the raised one has no joined cell beside it");
        assert!(!wet(&lakes, &edited, 2, 12, 20), "the corridor behind it is cut off from the water");
        assert!(wet(&lakes, &edited, 2, 8, 20), "the cell between the raised one and the water stays wet");
        assert!(wet(&lakes, &before, 1, 12, 20) && wet(&lakes, &before, 1, 9, 20), "the surface of the other token is unchanged: an undone edit gives the cells back");
    }

    /// Every cell of face 2 and the ring of cells round it that a query may ask, as (i, j).
    fn every_cell() -> Vec<(i64, i64)> {
        (-2..N + 2).flat_map(|j| (-2..N + 2).map(move |i| (i, j))).collect()
    }

    /// A surface with a lot of connected parts and pockets in the bowl: the cells whose index mixes to under three of five are under the level.
    fn busy_ground() -> impl Fn(Vec3) -> f64 + Sync {
        move |d: Vec3| {
            let (i, j) = cell_of(d);
            if i < 8 {
                50.0
            } else if (i * 7 + j * 13) % 5 < 3 {
                60.0
            } else {
                150.0
            }
        }
    }

    // spec: REND-065, GEN-207, TEST-194, CON-30
    #[test]
    fn the_wet_cells_of_a_bowl_are_the_same_whatever_the_order_the_cells_are_asked_in_and_whatever_the_tiles_they_are_asked_by() {
        let s = busy_ground();
        let answers = |lakes: &LiveLakes, cells: &[(i64, i64)]| -> Vec<((i64, i64), bool)> {
            let mut v: Vec<_> = cells.iter().map(|&(i, j)| ((i, j), wet(lakes, &s, 7, i, j))).collect();
            v.sort();
            v
        };
        let all = every_cell();
        let in_order = answers(&LiveLakes::new(Arc::new(BowlLake)), &all);
        // Backwards, and in a fixed shuffle of the cells.
        let backwards: Vec<_> = all.iter().rev().copied().collect();
        assert_eq!(answers(&LiveLakes::new(Arc::new(BowlLake)), &backwards), in_order, "the order does not change the wet cells");
        let mut shuffled = all.clone();
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        for k in (1..shuffled.len()).rev() {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            shuffled.swap(k, (state >> 33) as usize % (k + 1));
        }
        assert_eq!(answers(&LiveLakes::new(Arc::new(BowlLake)), &shuffled), in_order, "nor does a shuffle");
        // Four quarters of the face, each asked of a lake source of its own (four tilings of the same world), put together.
        let mut tiled: Vec<((i64, i64), bool)> = Vec::new();
        for (qi, qj) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let part: Vec<_> = all.iter().copied().filter(|&(i, j)| (i >= 32) as i64 == qi && (j >= 32) as i64 == qj).collect();
            tiled.extend(answers(&LiveLakes::new(Arc::new(BowlLake)), &part));
        }
        tiled.sort();
        assert_eq!(tiled, in_order, "the wet cells of a bowl are one set, not one a tile");
        assert!(in_order.iter().any(|(_, w)| *w) && in_order.iter().any(|(_, w)| !*w), "the surface has both wet and dry cells");
        let dry_bowl_cells = in_order.iter().filter(|((i, _), w)| (8..24).contains(i) && !*w).count();
        assert!(dry_bowl_cells > 0, "some cells of the bowl stand under the level and are cut off");
    }

    // spec: REND-065, GEN-207, TEST-194, CON-29
    #[test]
    fn the_wet_cells_after_an_edit_and_its_undo_are_those_of_a_fresh_source_and_the_flood_moving_forgets_what_was_kept() {
        static RAISED: [(i64, i64); 2] = [(9, 20), (9, 21)];
        let lived = LiveLakes::new(Arc::new(BowlLake));
        let (plain, edited) = (bowl_ground(all_low(), &[]), bowl_ground(all_low(), &RAISED));
        let ask = |l: &LiveLakes, s: &(dyn Fn(Vec3) -> f64 + Sync), token: u64| -> Vec<bool> { every_cell().iter().map(|&(i, j)| wet(l, s, token, i, j)).collect() };
        let first = ask(&lived, &plain, 1);
        let after_edit = ask(&lived, &edited, 2);
        let after_undo = ask(&lived, &plain, 1);
        assert_eq!(after_undo, first, "an undone edit gives the same cells (CON-29)");
        assert_eq!(after_edit, ask(&LiveLakes::new(Arc::new(BowlLake)), &edited, 2), "the cells after an edit are those of a fresh source");
        assert_ne!(after_edit, first, "the edit cut the corridor");
        // Even when a caller reuses a token for a changed surface after the flood moved: the memo is dropped with the flood's revision.
        let (l, b) = ground(&[], &[]);
        let o = flood_edited(&BowlLake, &TangentWarp, R, &l, &b, &[disc(12, 50, 300.0)]).unwrap();
        lived.set_flood(Arc::new(o));
        assert_eq!(lived.revision(), 1, "an edit that holds cells of the bowl moved the revision, so the kept answers are dropped");
        assert_eq!(ask(&lived, &edited, 2), after_edit, "and the cells asked again are the same");
    }

    // spec: REND-065, GEN-207, TEST-194
    #[test]
    fn a_search_that_reaches_its_cap_answers_wet_and_a_part_of_the_bowl_smaller_than_the_cap_that_is_cut_off_answers_dry() {
        static PART: [(i64, i64); 30] = [
            (16, 40), (17, 40), (18, 40), (19, 40), (20, 40), (21, 40), (22, 40), (16, 41), (17, 41), (18, 41),
            (19, 41), (20, 41), (21, 41), (22, 41), (16, 42), (17, 42), (18, 42), (19, 42), (20, 42), (21, 42),
            (22, 42), (16, 43), (17, 43), (18, 43), (19, 43), (20, 43), (21, 43), (22, 43), (16, 44), (17, 44),
        ];
        let s = bowl_ground(&PART, &[]);
        // The rule: a part of the bowl that does not hold the lake's water is wet when it has at least `cap` cells and dry when it has fewer, whichever of its cells is asked (a search visits the whole part or stops at `cap`).
        for (cap, wet_part) in [(BOWL_SEARCH_CAP, false), (100, false), (31, false), (30, true), (10, true), (1, true)] {
            for &(i, j) in &PART {
                let fresh = LiveLakes::new(Arc::new(BowlLake)).with_search_cap(cap);
                assert_eq!(wet(&fresh, &s, 1, i, j), wet_part, "cap {cap}, a part of thirty cells, asked at ({i}, {j})");
            }
            // One source asked at every cell in turn (the memo of the first search answers the others the same).
            let shared = LiveLakes::new(Arc::new(BowlLake)).with_search_cap(cap);
            for &(i, j) in PART.iter().rev() {
                assert_eq!(wet(&shared, &s, 1, i, j), wet_part, "cap {cap}, one source, asked at ({i}, {j})");
            }
        }
    }

    /// A lake whose baked water is the cells of face 2 within `water_r` radians of `p` (the middle of the face's `+i` edge) and whose bowl is every cell of every face within `bowl_r` of it.
    struct Belt {
        p: Vec3,
        water_r: f64,
        bowl_r: f64,
    }
    impl Belt {
        fn angle(&self, face: Face, i: i64, j: i64) -> f64 {
            cell_direction(&TangentWarp, N, face, i, j).angle_to(self.p)
        }
    }
    impl LakeMaskSource for Belt {
        fn cells(&self) -> usize {
            N as usize
        }
        fn lake_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
            Ok((face == Face(2) && (0..N).contains(&i) && (0..N).contains(&j) && self.angle(face, i, j) < self.water_r)
                .then_some(LakeCell { face: Face(2), index: 0, level_m: LEVEL }))
        }
        fn bowl_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
            Ok(((0..N).contains(&i) && (0..N).contains(&j) && self.angle(face, i, j) < self.bowl_r).then_some(LakeCell { face: Face(2), index: 0, level_m: LEVEL }))
        }
    }

    // spec: REND-065, GEN-207, TEST-194
    #[test]
    fn a_bowl_joins_the_water_across_the_edge_of_a_cube_face_and_a_ridge_across_the_band_cuts_it_off() {
        let p = planet_core::cube::face_to_direction(&TangentWarp, Face(2), 1.0, 0.0);
        let lake = || LiveLakes::new(Arc::new(Belt { p, water_r: 0.06, bowl_r: 0.18 }));
        let belt = Belt { p, water_r: 0.06, bowl_r: 0.18 };
        // The surface is 60 m under the level in the bowl and 50 m in the water; `ridge` raises the band between 0.065 and 0.11 radians of `p` to 150 m.
        let ground = |ridge: bool| {
            move |d: Vec3| {
                let a = d.angle_to(p);
                if ridge && (0.065..0.11).contains(&a) {
                    150.0
                } else if a < 0.06 {
                    50.0
                } else {
                    60.0
                }
            }
        };
        // The cells of the other faces whose centre lies 0.12 to 0.16 radians from `p`: beyond the face's edge, in the bowl, away from the water of face 2.
        let across: Vec<(Face, i64, i64)> = (0..6u8)
            .filter(|&f| f != 2)
            .flat_map(|f| (0..N).flat_map(move |j| (0..N).map(move |i| (Face(f), i, j))))
            .filter(|&(f, i, j)| (0.12..0.16).contains(&belt.angle(f, i, j)))
            .collect();
        assert!(across.len() > 15, "the bowl reaches cells of the neighbouring face: {}", across.len());
        let (open, ridged) = (ground(false), ground(true));
        let (a, b) = (lake(), lake());
        for &(f, i, j) in &across {
            assert!(a.bowl_under(&TangentWarp, f, i, j, &open, 1).unwrap().is_some(), "cell ({i}, {j}) of {f:?} joins the water of face 2 across the edge");
            assert!(b.bowl_under(&TangentWarp, f, i, j, &ridged, 2).unwrap().is_none(), "cell ({i}, {j}) of {f:?} is cut off by the ridge");
        }
    }

    // spec: REND-065, GEN-207, TEST-194
    #[test]
    fn a_bowl_cell_joins_the_water_through_a_flooded_cell_and_does_not_without_the_flood() {
        // The baked water is the cells i < 8 of face 2; the bowl only the cells 16 to 23; a channel of the cells 8 to 15 of row 20 is dug (60 m on the live surface, 150 m baked), the bowl cells stand at 60 m.
        struct Detached;
        impl LakeMaskSource for Detached {
            fn cells(&self) -> usize {
                N as usize
            }
            fn lake_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
                Lake.lake_at(face, i, j)
            }
            fn bowl_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
                Ok((face == Face(2) && (0..N).contains(&j) && (16..24).contains(&i)).then_some(LakeCell { face: Face(2), index: 0, level_m: LEVEL }))
            }
        }
        let baked = |d: Vec3| {
            let (i, _) = cell_of(d);
            if i < 8 {
                50.0
            } else if (16..24).contains(&i) {
                60.0
            } else {
                150.0
            }
        };
        let live = |d: Vec3| {
            let (i, j) = cell_of(d);
            if (8..16).contains(&i) && j == 20 {
                60.0
            } else {
                baked(d)
            }
        };
        let flooded = LiveLakes::new(Arc::new(Detached));
        flooded.set_flood(Arc::new(flood_edited(&Detached, &TangentWarp, R, &live, &baked, &[disc(12, 20, 1_500.0)]).unwrap()));
        assert!(flooded.lake_at(Face(2), 15, 20).unwrap().is_some() && flooded.lake_at(Face(2), 16, 20).unwrap().is_none(), "the channel is flooded up to the bowl");
        assert!(wet(&flooded, &live, 1, 18, 20), "a bowl cell beside the flooded channel joins the water through it");
        assert!(wet(&flooded, &live, 1, 23, 21), "and so does the rest of that part of the bowl");
        let alone = LiveLakes::new(Arc::new(Detached));
        assert!(!wet(&alone, &live, 1, 18, 20), "without the flood the same cells are a pocket the bowl holds apart from the water");
    }

    // spec: REND-065, GEN-207, TEST-194, CON-14
    #[test]
    fn the_stamp_of_the_edits_that_touch_a_bowl_is_the_same_for_the_discs_in_any_order_and_for_overlapping_boxes() {
        let (l, b) = ground(&[], &[]);
        let (d1, d2) = (disc(12, 40, 400.0), disc(14, 40, 400.0)); // overlapping boxes, both over cells of the bowl
        let ab = flood_edited(&BowlLake, &TangentWarp, R, &l, &b, &[d1, d2]).unwrap();
        let ba = flood_edited(&BowlLake, &TangentWarp, R, &l, &b, &[d2, d1]).unwrap();
        assert_ne!(ab.bowl_stamp, 0, "the discs hold cells of the bowl");
        assert_eq!(ab.bowl_stamp, ba.bowl_stamp, "the discs' order does not change the stamp");
        let only_second = flood_edited(&BowlLake, &TangentWarp, R, &l, &b, &[disc(50, 40, 300.0), d2]).unwrap();
        let only_second_alone = flood_edited(&BowlLake, &TangentWarp, R, &l, &b, &[d2]).unwrap();
        assert_eq!(only_second.bowl_stamp, only_second_alone.bowl_stamp, "a disc far from every bowl does not enter it, one over a bowl does, whichever disc scanned the cells first");
        // The definition's revision moves it: an item changed in place (the same anchor and reach) is a new revision.
        assert_ne!(ab.clone().with_definition_revision(1).bowl_stamp, ab.clone().with_definition_revision(2).bowl_stamp);
        let none = flood_edited(&BowlLake, &TangentWarp, R, &l, &b, &[disc(50, 40, 300.0)]).unwrap();
        assert_eq!(none.with_definition_revision(7).bowl_stamp, 0, "a flood no bowl touches keeps stamp 0");
        // An edit whose box lies wholly inside another's box (nested): it counts whatever the order, so moving it moves the stamp.
        let (outer, inner) = (disc(12, 40, 400.0), disc(12, 40, 100.0));
        let stamp = |discs: &[FloodDisc]| flood_edited(&BowlLake, &TangentWarp, R, &l, &b, discs).unwrap().bowl_stamp;
        assert_eq!(stamp(&[outer, inner]), stamp(&[inner, outer]), "a nested edit enters the stamp whichever disc scanned the cells first");
        assert_ne!(stamp(&[outer, inner]), stamp(&[outer]), "the nested edit is in the stamp");
        // A scan that stops at its read cap counts every edit (the stamp keeps more, never less), in any order.
        let capped = |discs: &[FloodDisc]| flood_edited_capped(&BowlLake, &TangentWarp, R, &l, &b, discs, FLOOD_CELL_CAP, 50).unwrap();
        let (c1, c2) = (capped(&[disc(50, 40, 300.0), outer]), capped(&[outer, disc(50, 40, 300.0)]));
        assert!(c1.truncated && c2.truncated, "fifty reads do not cover the boxes");
        assert_eq!(c1.bowl_stamp, c2.bowl_stamp, "the discs' order does not change a capped stamp");
        assert_ne!(c1.bowl_stamp, stamp(&[disc(50, 40, 300.0), outer]), "a disc the capped scan never reached still counts");
    }

    // spec: REND-065, GEN-207, TEST-194
    #[test]
    fn an_edit_whose_reach_holds_a_cell_of_a_bowl_moves_the_revision_and_one_far_from_every_bowl_does_not() {
        let lakes = LiveLakes::new(Arc::new(BowlLake));
        let (l, b) = ground(&BAY, &[]);
        // The disc over the bay holds cells of the bowl (columns 8 to 23): the revision moves even when no cell is flooded.
        let near = flood_edited(&BowlLake, &TangentWarp, R, &l, &b, &[disc(12, 40, 300.0)]).unwrap();
        assert!(near.is_empty(), "nothing is dug there");
        lakes.set_flood(Arc::new(near));
        assert_eq!(lakes.revision(), 1, "an edit that may cut or join the bowl moves the revision");
        // A disc over cells outside the bowl (columns 40 and more) holds none.
        let far = flood_edited(&BowlLake, &TangentWarp, R, &l, &b, &[disc(50, 40, 300.0)]).unwrap();
        lakes.set_flood(Arc::new(far));
        assert_eq!(lakes.revision(), 2, "taking the edit away moves it back");
        lakes.set_flood(Arc::new(flood_edited(&BowlLake, &TangentWarp, R, &l, &b, &[disc(50, 40, 300.0)]).unwrap()));
        assert_eq!(lakes.revision(), 2, "an edit far from every bowl changes nothing");
    }
}
