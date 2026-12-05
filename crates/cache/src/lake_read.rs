//! The runtime's read of a commit's lakes (REND-058, item 15 PR 4a): the lake water mask of each L tile (its water section) and the basin tables of the six faces, both read under the one commit the layer
//! and the rivers are read under (CON-22). [`CommitLakes`] is the [`LakeMaskSource`] of [`planet_generators::lake_water::LakeProducer`]: decoded masks are kept in a bounded least-recently-used cache.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use planet_core::Face;
use planet_generators::bake::lakes::Lake;
use planet_generators::bake::tile::TileId as PassTile;
use planet_generators::bake::water_mask::{decode_with_bowl, NO_LAKE};
use planet_generators::global::ReadError;
use planet_generators::lake_water::{LakeCell, LakeMaskSource, FLAG_BOWL, FLAG_WATER};

use crate::basin_table::BasinSpec;
use crate::global_store::GlobalWorld;
use crate::l_writer::{read_basin_table, read_l_tile, Commit};
use crate::layer_l::LTileSpec;
use crate::pack::TileStore;

/// Decoded tile masks kept by default (a mask is 8 bytes a cell: 4.7 MB for a tile of 768 cells).
pub const DEFAULT_MASK_TILES: usize = 32;

/// A tile's decoded mask: `None` for a tile whose water section is empty (no lake: nothing is decoded or kept but the entry).
type Mask = Option<Arc<Vec<u64>>>;
/// A tile's wet mask and its bowl (REND-065): `None` for the bowl when it is the water.
type Entry = Option<(Arc<Vec<u64>>, Option<Arc<Vec<u64>>>)>;
type Masks = (HashMap<PassTile, Entry>, VecDeque<PassTile>);

/// The lakes of one commit.
pub struct CommitLakes {
    store: Arc<TileStore>,
    world: Arc<GlobalWorld>,
    commit: Commit,
    spec: LTileSpec,
    /// The basin table of each face, in id order (as stored).
    tables: [Vec<Lake>; 6],
    masks: Mutex<Masks>,
    capacity: usize,
    /// How many times a read took the mask lock (a hit takes it once, a miss twice): what the batched window read counts (GEN-205, TEST-195).
    lock_takes: std::sync::atomic::AtomicU64,
    /// The highest lake level of each tile's water mask, kept once read (REND-071: the frustum cut asks for it per tile every frame; a tile with no lake water holds `None`).
    levels: Mutex<HashMap<PassTile, Option<f64>>>,
    /// The liquid of the lakes: the sea's (REND-065); the water of the Earth table until [`CommitLakes::with_liquid`].
    liquid: planet_world_def::LiquidKindId,
}

impl CommitLakes {
    /// The lakes of `commit` in `store`: the six basin tables are read now (an error names the face whose table the commit names and the store lacks or holds damaged).
    pub fn new(store: Arc<TileStore>, world: Arc<GlobalWorld>, commit: Commit, capacity: usize) -> Result<CommitLakes, String> {
        let s = commit.spec;
        let basin = BasinSpec {
            hydro: planet_generators::bake::hydro::HydroParams::default(),
            tile_cells: s.tile,
            tiles_per_edge: s.cells / s.tile.max(1),
            base_id: s.base_id,
            inputs_id: s.inputs_id,
        };
        let mut tables: [Vec<Lake>; 6] = Default::default();
        for (f, t) in tables.iter_mut().enumerate() {
            *t = read_basin_table(&store, &world, s.res, &basin, &commit, Face(f as u8))?.ok_or_else(|| {
                format!(
                    "commit {:016x} names the basin table of face {f} but the store holds no record of it: the store is incomplete or is not the one the commit was written for",
                    commit.id
                )
            })?;
        }
        Ok(CommitLakes {
            spec: s.l_spec(),
            store,
            world,
            commit,
            tables,
            masks: Mutex::new((HashMap::new(), VecDeque::new())),
            capacity: capacity.max(1),
            lock_takes: std::sync::atomic::AtomicU64::new(0),
            levels: Mutex::new(HashMap::new()),
            liquid: planet_world_def::LiquidKindId::WATER,
        })
    }

    /// The same lakes holding `liquid`, the sea's (`body.<n>.sea.liquid`, WDEF-006).
    pub fn with_liquid(mut self, liquid: planet_world_def::LiquidKindId) -> CommitLakes {
        self.liquid = liquid;
        self
    }

    /// The commit these lakes are read under.
    pub fn commit(&self) -> &Commit {
        &self.commit
    }

    /// The basin table of `face`, in id order.
    pub fn table(&self, face: Face) -> &[Lake] {
        &self.tables[usize::from(face.0) % 6]
    }

    /// The decoded mask of a tile (`tile x tile` lake ids, [`NO_LAKE`] for a dry cell); `None` when the commit does not hold the tile or the tile holds no lake water (an empty section).
    pub fn mask(&self, id: PassTile) -> Result<Mask, String> {
        Ok(self.entry(id)?.map(|e| e.0))
    }

    /// The decoded bowl of a tile (`tile x tile` lake ids): every cell of the lakes' bowls, wet or not (GEN-167, REND-065), [`NO_LAKE`] elsewhere; the mask itself when the tile's bowl is its water.
    /// `None` when the commit does not hold the tile or the tile has no lake.
    pub fn bowl(&self, id: PassTile) -> Result<Mask, String> {
        Ok(self.entry(id)?.map(|e| e.1.unwrap_or(e.0)))
    }

    /// The highest level of the lakes with water in the cells `(i0, j0)..=(i1, j1)` of tile `id` (tile-local cell coordinates inside the tile), read from the tile's mask.
    fn part_highest_level(&self, id: PassTile, (i0, j0, i1, j1): (i64, i64, i64, i64)) -> Result<Option<f64>, String> {
        let Some(mask) = self.mask(id)? else { return Ok(None) };
        let t = self.spec.grid.tile as i64;
        let mut ids: Vec<u64> = Vec::new();
        for j in j0..=j1 {
            for i in i0..=i1 {
                let lake = mask[(j * t + i) as usize];
                if lake != NO_LAKE && !ids.contains(&lake) {
                    ids.push(lake);
                }
            }
        }
        let mut best: Option<f64> = None;
        for lake in ids {
            let (_, _, level) = self.find(id.face, lake).ok_or_else(|| {
                format!(
                    "L tile {}/{}/{} of commit {:016x} marks a cell as lake {lake:016x}, which no basin table of the commit lists",
                    id.face.0, id.ti, id.tj, self.commit.id
                )
            })?;
            best = Some(best.map_or(level, |b| b.max(level)));
        }
        Ok(best)
    }

    /// The highest level of the lakes with water in tile `id` (`None` for a tile with no lake water or one the commit does not hold), read from the mask once.
    pub fn tile_highest_level(&self, id: PassTile) -> Result<Option<f64>, String> {
        if let Some(l) = self.levels.lock().expect("level lock").get(&id) {
            return Ok(*l);
        }
        let best = match self.mask(id)? {
            None => None,
            Some(mask) => {
                let mut ids: Vec<u64> = mask.iter().copied().filter(|l| *l != NO_LAKE).collect();
                ids.sort_unstable();
                ids.dedup();
                let mut best: Option<f64> = None;
                for lake in ids {
                    let (_, _, level) = self.find(id.face, lake).ok_or_else(|| {
                        format!(
                            "L tile {}/{}/{} of commit {:016x} marks a cell as lake {lake:016x}, which no basin table of the commit lists",
                            id.face.0, id.ti, id.tj, self.commit.id
                        )
                    })?;
                    best = Some(best.map_or(level, |b| b.max(level)));
                }
                best
            }
        };
        self.levels.lock().expect("level lock").insert(id, best);
        Ok(best)
    }

    fn entry(&self, id: PassTile) -> Result<Entry, String> {
        {
            self.lock_takes.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let mut g = self.masks.lock().expect("mask lock");
            if let Some(m) = g.0.get(&id).cloned() {
                g.1.retain(|x| *x != id);
                g.1.push_back(id);
                return Ok(m);
            }
        }
        let Some(tile) =
            read_l_tile(&self.store, &self.world, self.commit.spec.res, &self.spec, &self.commit, id).map_err(|e| e.to_string())?
        else {
            return Ok(None);
        };
        let m: Entry = if tile.water.is_empty() {
            None
        } else {
            let (wet, bowl) = decode_with_bowl(&tile.water, self.spec.grid.tile)
                .map_err(|e| format!("L tile {}/{}/{} of commit {:016x}: {e}", id.face.0, id.ti, id.tj, self.commit.id))?;
            let bowl = (bowl != wet).then(|| Arc::new(bowl));
            Some((Arc::new(wet), bowl))
        };
        self.lock_takes.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut g = self.masks.lock().expect("mask lock");
        if g.0.insert(id, m.clone()).is_none() {
            g.1.push_back(id);
        }
        while g.0.len() > self.capacity {
            if let Some(old) = g.1.pop_front() {
                g.0.remove(&old);
            }
        }
        Ok(m)
    }

    /// The stored L tile of `id` (`None` when the commit does not hold it), read under the key the commit names: the change `L` of its core, for a reader of `B + L` (TEST-183).
    pub fn l_tile(&self, id: PassTile) -> Result<Option<crate::layer_l::LTile>, String> {
        read_l_tile(&self.store, &self.world, self.commit.spec.res, &self.spec, &self.commit, id).map_err(|e| e.to_string())
    }

    /// The tile store the commit is read from.
    pub fn store(&self) -> &Arc<TileStore> {
        &self.store
    }

    /// The L tile spec of the commit (its grid names the tile and the local cells of a face).
    pub fn l_spec(&self) -> &LTileSpec {
        &self.spec
    }

    /// How many times the mask lock was taken so far (a cached tile costs one, a tile read from the store two).
    pub fn lock_takes(&self) -> u64 {
        self.lock_takes.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Masks held now (a tile without lake water holds none).
    pub fn masks_held(&self) -> usize {
        self.masks.lock().expect("mask lock").0.values().filter(|m| m.is_some()).count()
    }

    /// The table and index of a lake id: its own face's table first, then the others (a lake is filed under the face of its floor cell).
    fn find(&self, face: Face, lake: u64) -> Option<(Face, u32, f64)> {
        let order = std::iter::once(face.0).chain((0..6u8).filter(|&f| f != face.0));
        for f in order {
            let t = &self.tables[usize::from(f)];
            if let Ok(k) = t.binary_search_by_key(&lake, |l| l.id) {
                return Some((Face(f), k as u32, t[k].level_m));
            }
        }
        None
    }

    /// The lake under local cell `(i, j)` of `face` with the face whose table holds it.
    pub fn lake_cell(&self, face: Face, i: i64, j: i64) -> Result<Option<(Face, LakeCell)>, String> {
        self.cell_in(face, i, j, false)
    }

    /// The lake whose bowl holds local cell `(i, j)` of `face` (REND-065): the water or the cell of the lake's basin above it, up to the spill rim.
    pub fn bowl_cell(&self, face: Face, i: i64, j: i64) -> Result<Option<(Face, LakeCell)>, String> {
        self.cell_in(face, i, j, true)
    }

    fn cell_in(&self, face: Face, i: i64, j: i64, bowl: bool) -> Result<Option<(Face, LakeCell)>, String> {
        let g = &self.spec.grid;
        let (n, t) = (g.cells as i64, g.tile as i64);
        if i < 0 || j < 0 || i >= n || j >= n {
            return Ok(None);
        }
        let id = PassTile { face, ti: (i / t) as u32, tj: (j / t) as u32 };
        let Some(mask) = (if bowl { self.bowl(id)? } else { self.mask(id)? }) else { return Ok(None) };
        let lake = mask[((j % t) * t + i % t) as usize];
        if lake == NO_LAKE {
            return Ok(None);
        }
        let (f, index, level_m) = self.find(face, lake).ok_or_else(|| {
            format!(
                "L tile {}/{}/{} of commit {:016x} marks cell ({i}, {j}) as lake {lake:016x}, which no basin table of the commit lists",
                face.0, id.ti, id.tj, self.commit.id
            )
        })?;
        Ok(Some((f, LakeCell { face: f, index, level_m })))
    }
}

impl LakeMaskSource for CommitLakes {
    fn cells(&self) -> usize {
        self.spec.grid.cells
    }

    fn liquid(&self) -> planet_world_def::LiquidKindId {
        self.liquid
    }

    fn lake_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
        self.lake_cell(face, i, j).map(|c| c.map(|(_, l)| l)).map_err(ReadError::Source)
    }

    fn identity(&self) -> u64 {
        self.commit.id
    }

    fn window_flags(&self, face: Face, i0: i64, j0: i64, w: usize, h: usize) -> Result<Vec<u8>, ReadError> {
        let g = &self.spec.grid;
        let (n, t) = (g.cells as i64, g.tile as i64);
        let mut out = vec![0u8; w * h];
        let (a0, b0, a1, b1) = (i0.max(0), j0.max(0), (i0 + w as i64 - 1).min(n - 1), (j0 + h as i64 - 1).min(n - 1));
        if w == 0 || h == 0 || a0 > a1 || b0 > b1 {
            return Ok(out);
        }
        for tj in b0 / t..=b1 / t {
            for ti in a0 / t..=a1 / t {
                let id = PassTile { face, ti: ti as u32, tj: tj as u32 };
                // one lookup of the tile (a tile without water or one the commit lacks is dry: nothing to read)
                let Some((wet, bowl)) = self.entry(id).map_err(ReadError::Source)? else { continue };
                let bowl = bowl.as_ref().unwrap_or(&wet);
                // a lake id the commit's tables do not list is an error, as `lake_at` and `bowl_at` give it
                let mut known: Vec<u64> = Vec::new();
                for j in (tj * t).max(b0)..=((tj + 1) * t - 1).min(b1) {
                    for i in (ti * t).max(a0)..=((ti + 1) * t - 1).min(a1) {
                        let k = ((j % t) * t + i % t) as usize;
                        let mut f = 0;
                        for (mask, flag) in [(&wet, FLAG_WATER), (bowl, FLAG_BOWL)] {
                            let lake = mask[k];
                            if lake == NO_LAKE {
                                continue;
                            }
                            if !known.contains(&lake) {
                                if self.find(face, lake).is_none() {
                                    return Err(ReadError::Source(format!(
                                        "L tile {}/{}/{} of commit {:016x} marks cell ({i}, {j}) as lake {lake:016x}, which no basin table of the commit lists",
                                        face.0, id.ti, id.tj, self.commit.id
                                    )));
                                }
                                known.push(lake);
                            }
                            f |= flag;
                        }
                        out[((j - j0) as usize) * w + (i - i0) as usize] = f;
                    }
                }
            }
        }
        Ok(out)
    }

    fn lake_free_box(&self, face: Face, i0: i64, j0: i64, i1: i64, j1: i64) -> bool {
        let g = &self.spec.grid;
        let (n, t) = (g.cells as i64, g.tile as i64);
        let (i0, j0, i1, j1) = (i0.max(0), j0.max(0), i1.min(n - 1), j1.min(n - 1));
        if i0 > i1 || j0 > j1 {
            return true;
        }
        for tj in j0 / t..=j1 / t {
            for ti in i0 / t..=i1 / t {
                // a tile whose water section is empty has no lake; any other tile (or one that cannot be read) may
                if !matches!(self.mask(PassTile { face, ti: ti as u32, tj: tj as u32 }), Ok(None)) {
                    return false;
                }
            }
        }
        true
    }
    fn bowl_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
        self.bowl_cell(face, i, j).map(|c| c.map(|(_, l)| l)).map_err(ReadError::Source)
    }
    fn highest_level(&self) -> Result<Option<f64>, ReadError> {
        Ok(self.tables.iter().flatten().map(|l| l.level_m).fold(None, |b: Option<f64>, l| Some(b.map_or(l, |x| x.max(l)))))
    }
    fn cull_key(&self) -> u64 {
        self.commit.id
    }
    fn highest_level_in(&self, face: Face, i0: i64, j0: i64, i1: i64, j1: i64) -> Result<Option<f64>, ReadError> {
        let g = &self.spec.grid;
        let (n, t) = (g.cells as i64, g.tile as i64);
        let (i0, j0, i1, j1) = (i0.max(0), j0.max(0), i1.min(n - 1), j1.min(n - 1));
        if i0 > i1 || j0 > j1 {
            return Ok(None);
        }
        let mut best: Option<f64> = None;
        for tj in j0 / t..=j1 / t {
            for ti in i0 / t..=i1 / t {
                let id = PassTile { face, ti: ti as u32, tj: tj as u32 };
                // The part of the box in this tile: a box that holds the whole tile asks the memo of its level; a part of one reads the cells of the part, so a lake far off inside a large
                // tile does not raise the level of the ground beside the box (REND-071).
                let (a, b, c, d) = ((ti * t).max(i0), (tj * t).max(j0), ((ti + 1) * t - 1).min(i1), ((tj + 1) * t - 1).min(j1));
                let level = if (a, b, c, d) == (ti * t, tj * t, (ti + 1) * t - 1, (tj + 1) * t - 1) {
                    self.tile_highest_level(id)
                } else {
                    self.part_highest_level(id, (a - ti * t, b - tj * t, c - ti * t, d - tj * t))
                }
                .map_err(ReadError::Source)?;
                if let Some(l) = level {
                    best = Some(best.map_or(l, |b| b.max(l)));
                }
            }
        }
        Ok(best)
    }
}
