//! Several region commits read together (VIEW-079): every ready region of a regions file over one in-memory base. The commits hold disjoint L tiles of one grid; a read of a tile goes to the
//! commit that holds it, and every other tile has no change. The decoded tiles of all commits share one cache budget, and the lakes of two commits keep apart in the water's identity.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, RwLock};

use planet_cache::commit_channels::{channel_over, Plane};
use planet_cache::l_layer::CommitLayer;
use planet_cache::lake_read::CommitLakes;
use planet_core::Face;
use planet_generators::bake::tile::TileGrid;
use planet_generators::erosion_layer::{LayerSource, LayerTile};
use planet_generators::global::ReadError;
use planet_generators::lake_water::{LakeCell, LakeMaskSource};

type TileKey = (u8, u32, u32);

/// The tile grid two commits must share to be read together: cells and tile edge (the halo and radius follow the layout and the body).
fn same_grid(a: &TileGrid, b: &TileGrid) -> bool {
    a.cells == b.cells && a.tile == b.tile && a.halo == b.halo && a.radius_m.to_bits() == b.radius_m.to_bits()
}

/// The owner of every tile of `tiles` (the commit's index): refuses a tile two commits hold.
fn owners(tiles: &[Vec<TileKey>]) -> Result<HashMap<TileKey, usize>, String> {
    let mut owner = HashMap::new();
    for (k, ts) in tiles.iter().enumerate() {
        for t in ts {
            if let Some(other) = owner.insert(*t, k) {
                return Err(format!(
                    "regions {other} and {k} both hold L tile {}/{}/{}: boxes that overlap cannot open together",
                    t.0, t.1, t.2
                ));
            }
        }
    }
    Ok(owner)
}

/// The layer of several commits (VIEW-079): a tile is read from the commit that holds it, through one cache of `capacity` decoded tiles for all of them (the first decoded leaves first;
/// each commit keeps the one tile it decoded last besides).
pub struct MultiLayer {
    layers: Vec<CommitLayer>,
    owner: HashMap<TileKey, usize>,
    face_bounds: [Option<(u32, u32, u32, u32)>; 6],
    grid: TileGrid,
    range: (f64, f64),
    id: u64,
    capacity: usize,
    cache: RwLock<TileCache>,
}

/// The decoded tiles and their order of use (the oldest first).
type TileCache = (HashMap<TileKey, Arc<LayerTile>>, VecDeque<TileKey>);

/// The kind 21 channels of several commits read together (STRM-075, VIEW-066): a cell of a read comes from the commit that holds its tile (the others have none there), so a read between two regions mixes both, the identity is the commits' in order.
pub struct MultiChannels {
    readers: Vec<planet_cache::commit_channels::CommitChannels>,
    /// A set of one commit given as such ([`MultiChannels::single`]): its identity is the reader's own, so a single commit's channel word is what it was before the atlas read the readers through this type.
    single: bool,
}

impl MultiChannels {
    /// One reader for each commit of `layer`, the erosion depth taken from the set's decoded tiles: an error naming the folder of the first commit that names no channels (`dirs` are the commits' folders in order).
    pub fn new(layer: &Arc<MultiLayer>, dirs: &[std::path::PathBuf], capacity_bytes: usize) -> Result<MultiChannels, String> {
        let n = layer.layers.len().max(1);
        let source: Arc<dyn LayerSource> = layer.clone();
        let readers = layer
            .layers
            .iter()
            .zip(dirs)
            .map(|(l, d)| l.channels_over(source.clone(), capacity_bytes / n).map_err(|e| format!("{}: {e}", d.display())))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(MultiChannels { readers, single: false })
    }

    /// The channels of one commit read as a set of one (STRM-090: the atlas takes its readers from this type); the identity, and so every key made under it, is the reader's.
    pub fn single(reader: planet_cache::commit_channels::CommitChannels) -> MultiChannels {
        MultiChannels { readers: vec![reader], single: true }
    }

    /// The readers of the commits, in the order of the set: what the fine-channel atlas builds its slots from (STRM-090).
    pub fn readers(&self) -> Vec<&planet_cache::commit_channels::CommitChannels> {
        self.readers.iter().collect()
    }

    /// A plane's read over all the regions' commits: each cell comes from the commit that holds its tile (a read between two regions mixes both).
    fn over(&self, d: planet_core::Vec3, plane: Plane) -> Result<Option<f32>, String> {
        let readers: Vec<&planet_cache::commit_channels::CommitChannels> = self.readers.iter().collect();
        channel_over(&readers, d, plane)
    }
}

impl planet_generators::channels::ChannelSource for MultiChannels {
    fn identity(&self) -> u64 {
        if self.single {
            return self.readers[0].identity();
        }
        self.readers.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, r| (h ^ r.identity()).wrapping_mul(0x0000_0100_0000_01b3))
    }

    fn area_log2_cells(&self, d: planet_core::Vec3) -> Result<Option<f32>, String> {
        self.over(d, Plane::Area)
    }

    fn moisture(&self, d: planet_core::Vec3) -> Result<Option<f32>, String> {
        self.over(d, Plane::Moisture)
    }

    fn deposited_depth_m(&self, d: planet_core::Vec3) -> Result<Option<f32>, String> {
        self.over(d, Plane::Deposit)
    }

    fn fill_depth_m(&self, d: planet_core::Vec3) -> Result<Option<f32>, String> {
        self.over(d, Plane::Fill)
    }

    fn erosion_depth_m(&self, d: planet_core::Vec3) -> Result<Option<f32>, String> {
        self.over(d, Plane::Erosion)
    }
}

impl MultiLayer {
    /// `layers` opened with a cache of one tile each: this layer's cache of `capacity` tiles is the budget of all (12 GB rule).
    pub fn new(layers: Vec<CommitLayer>, capacity: usize) -> Result<MultiLayer, String> {
        let first = layers.first().ok_or("no commit to read")?;
        let grid = *first.grid();
        if let Some(k) = layers.iter().position(|l| !same_grid(l.grid(), &grid)) {
            return Err(format!("region {k}'s commit is of another tile grid than region 0's: they cannot open together"));
        }
        let owner = owners(&layers.iter().map(|l| l.commit().tiles.keys().copied().collect()).collect::<Vec<_>>())?;
        let mut face_bounds: [Option<(u32, u32, u32, u32)>; 6] = [None; 6];
        for &(f, ti, tj) in owner.keys() {
            if let Some(slot) = face_bounds.get_mut(usize::from(f)) {
                *slot = Some(match *slot {
                    Some((x0, y0, x1, y1)) => (x0.min(ti), y0.min(tj), x1.max(ti), y1.max(tj)),
                    None => (ti, tj, ti, tj),
                });
            }
        }
        let range = layers.iter().fold((0.0_f64, 0.0_f64), |(lo, hi), l| {
            let (a, b) = l.global_range();
            (lo.min(a), hi.max(b))
        });
        // The identity of the set: the commits in order (another set, or another order of the same, is another layer for the fields that read it).
        let id = layers.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, l| (h ^ l.id()).wrapping_mul(0x0000_0100_0000_01b3));
        Ok(MultiLayer {
            layers,
            owner,
            face_bounds,
            grid,
            range,
            id,
            capacity: capacity.max(1),
            cache: RwLock::new((HashMap::new(), VecDeque::new())),
        })
    }

    /// The decoded tiles the shared cache holds now.
    pub fn cached(&self) -> usize {
        self.cache.read().expect("the layer cache").0.len()
    }
}

impl LayerSource for MultiLayer {
    fn grid(&self) -> &TileGrid {
        &self.grid
    }

    fn tile(&self, face: Face, ti: u32, tj: u32) -> Result<Option<Arc<LayerTile>>, String> {
        let key = (face.0, ti, tj);
        let Some(&k) = self.owner.get(&key) else { return Ok(None) };
        if let Some(t) = self.cache.read().expect("the layer cache").0.get(&key).cloned() {
            return Ok(Some(t));
        }
        // Decoded outside the lock (CON-22): the commit's own lock keeps two decodes of one tile apart.
        let Some(t) = self.layers[k].tile(face, ti, tj)? else { return Ok(None) };
        let mut c = self.cache.write().expect("the layer cache");
        let (tiles, order) = &mut *c;
        if let std::collections::hash_map::Entry::Vacant(v) = tiles.entry(key) {
            v.insert(t.clone());
            order.push_back(key);
            while order.len() > self.capacity {
                if let Some(old) = order.pop_front() {
                    tiles.remove(&old);
                }
            }
        }
        Ok(Some(t))
    }

    fn global_range(&self) -> (f64, f64) {
        self.range
    }

    fn id(&self) -> u64 {
        self.id
    }

    fn face_tile_bounds(&self, face: Face) -> Option<(u32, u32, u32, u32)> {
        self.face_bounds.get(usize::from(face.0)).copied().flatten()
    }
}

/// The lakes of several commits (VIEW-079): a cell is read from the commit that holds its tile, and a lake's index is offset past the lakes of the commits before it on its face, so
/// two commits' lakes are two water bodies.
pub struct MultiLakes {
    parts: Vec<Arc<CommitLakes>>,
    owner: HashMap<TileKey, usize>,
    cells: usize,
    tile: i64,
    /// `offset[k][face]`: the lakes of commits `0..k` on that face.
    offset: Vec<[u32; 6]>,
    /// The liquid of the lakes: the sea's (REND-065); the water of the Earth table until the viewer sets it.
    liquid: planet_world_def::LiquidKindId,
}

impl MultiLakes {
    pub fn new(parts: Vec<Arc<CommitLakes>>) -> Result<MultiLakes, String> {
        let first = parts.first().ok_or("no commit to read")?;
        let (cells, tile) = (first.cells(), i64::from(first.commit().spec.tile));
        if parts.iter().any(|p| p.cells() != cells || i64::from(p.commit().spec.tile) != tile) {
            return Err("the regions' lake grids differ: they cannot open together".into());
        }
        let owner = owners(&parts.iter().map(|p| p.commit().tiles.keys().copied().collect()).collect::<Vec<_>>())?;
        let mut offset = Vec::with_capacity(parts.len());
        let mut sum = [0u32; 6];
        for p in &parts {
            offset.push(sum);
            for f in 0..6u8 {
                sum[usize::from(f)] += p.table(Face(f)).len() as u32;
            }
        }
        Ok(MultiLakes { parts, owner, cells, tile, offset, liquid: planet_world_def::LiquidKindId::WATER })
    }

    /// The liquid the lakes hold, the sea's (`body.<n>.sea.liquid`, WDEF-006).
    pub fn with_liquid(mut self, liquid: planet_world_def::LiquidKindId) -> MultiLakes {
        self.liquid = liquid;
        self
    }

    /// The commit's lakes that hold cell `(i, j)` of `face`, with its index.
    fn part(&self, face: Face, i: i64, j: i64) -> Option<usize> {
        let n = self.cells as i64;
        if i < 0 || j < 0 || i >= n || j >= n {
            return None;
        }
        self.owner.get(&(face.0, (i / self.tile) as u32, (j / self.tile) as u32)).copied()
    }

    /// Whether the cell is lake water (the rivers end there, REND-065).
    pub fn wet(&self, face: Face, i: i64, j: i64) -> Result<bool, String> {
        match self.part(face, i, j) {
            Some(k) => Ok(self.parts[k].lake_cell(face, i, j)?.is_some()),
            None => Ok(false),
        }
    }
}

/// What `window_from_tiles` asks of a tile: the cells of the window it holds, `(a, b, c, d)` inclusive, and answers their flags row by row (`None`: dry).
type TileWindow<'a> = &'a mut dyn FnMut(i64, i64, (i64, i64, i64, i64)) -> Result<Option<Vec<u8>>, ReadError>;

/// The flags of the window `i0..i0 + w` by `j0..j0 + h` made tile by tile: `part` is asked for each tile `(ti, tj)` the window meets inside the face with the cells of the window it holds, `(a, b, c, d)` inclusive,
/// and answers their flags row by row (`None`: dry). A cell outside the face is dry. One call a tile, so a source that locks per call locks once a tile (GEN-205).
fn window_from_tiles(cells: i64, tile: i64, i0: i64, j0: i64, w: usize, h: usize, part: TileWindow) -> Result<Vec<u8>, ReadError> {
    let mut out = vec![0u8; w * h];
    let (a0, b0, a1, b1) = (i0.max(0), j0.max(0), (i0 + w as i64 - 1).min(cells - 1), (j0 + h as i64 - 1).min(cells - 1));
    if w == 0 || h == 0 || a0 > a1 || b0 > b1 {
        return Ok(out);
    }
    for tj in b0 / tile..=b1 / tile {
        for ti in a0 / tile..=a1 / tile {
            let (a, b, c, d) = ((ti * tile).max(a0), (tj * tile).max(b0), ((ti + 1) * tile - 1).min(a1), ((tj + 1) * tile - 1).min(b1));
            let Some(flags) = part(ti, tj, (a, b, c, d))? else { continue };
            let sub_w = (c - a + 1) as usize;
            for (r, row) in flags.chunks(sub_w).enumerate() {
                let at = ((b - j0) as usize + r) * w + (a - i0) as usize;
                out[at..at + sub_w].copy_from_slice(row);
            }
        }
    }
    Ok(out)
}

impl LakeMaskSource for MultiLakes {
    fn cells(&self) -> usize {
        self.cells
    }

    fn liquid(&self) -> planet_world_def::LiquidKindId {
        self.liquid
    }

    fn identity(&self) -> u64 {
        let ids: Vec<u64> = self.parts.iter().map(|p| p.identity()).collect();
        planet_core::hash::hash_u64s(0x6d6c_616b, &ids)
    }

    fn window_flags(&self, face: Face, i0: i64, j0: i64, w: usize, h: usize) -> Result<Vec<u8>, ReadError> {
        window_from_tiles(self.cells as i64, self.tile, i0, j0, w, h, &mut |ti, tj, (a, b, c, d)| {
            // a tile no region holds has no lake: dry
            let Some(k) = self.part(face, ti * self.tile, tj * self.tile) else { return Ok(None) };
            self.parts[k].window_flags(face, a, b, (c - a + 1) as usize, (d - b + 1) as usize).map(Some)
        })
    }

    fn lake_free_box(&self, face: Face, i0: i64, j0: i64, i1: i64, j1: i64) -> bool {
        let (n, t) = (self.cells as i64, self.tile);
        let (i0, j0, i1, j1) = (i0.max(0), j0.max(0), i1.min(n - 1), j1.min(n - 1));
        if i0 > i1 || j0 > j1 {
            return true;
        }
        for tj in j0 / t..=j1 / t {
            for ti in i0 / t..=i1 / t {
                let Some(k) = self.part(face, ti * t, tj * t) else { continue };
                let (a, b, c, d) = ((ti * t).max(i0), (tj * t).max(j0), ((ti + 1) * t - 1).min(i1), ((tj + 1) * t - 1).min(j1));
                if !self.parts[k].lake_free_box(face, a, b, c, d) {
                    return false;
                }
            }
        }
        true
    }

    fn lake_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
        let Some(k) = self.part(face, i, j) else { return Ok(None) };
        let cell = self.parts[k].lake_at(face, i, j)?;
        Ok(cell.map(|c| LakeCell { index: c.index + self.offset[k][usize::from(c.face.0)], ..c }))
    }

    fn bowl_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
        let Some(k) = self.part(face, i, j) else { return Ok(None) };
        let cell = self.parts[k].bowl_at(face, i, j)?;
        Ok(cell.map(|c| LakeCell { index: c.index + self.offset[k][usize::from(c.face.0)], ..c }))
    }

    fn highest_level(&self) -> Result<Option<f64>, ReadError> {
        let mut best: Option<f64> = None;
        for p in &self.parts {
            if let Some(l) = p.highest_level()? {
                best = Some(best.map_or(l, |b| b.max(l)));
            }
        }
        Ok(best)
    }

    fn cull_key(&self) -> u64 {
        planet_core::hash::hash_u64s(11, &self.parts.iter().map(|p| p.cull_key()).collect::<Vec<_>>())
    }

    /// The highest level over the regions that own a tile of the box (REND-071); a tile no region holds has no lake.
    fn highest_level_in(&self, face: Face, i0: i64, j0: i64, i1: i64, j1: i64) -> Result<Option<f64>, ReadError> {
        let (n, t) = (self.cells as i64, self.tile);
        let (i0, j0, i1, j1) = (i0.max(0), j0.max(0), i1.min(n - 1), j1.min(n - 1));
        if i0 > i1 || j0 > j1 {
            return Ok(None);
        }
        let mut best: Option<f64> = None;
        for tj in j0 / t..=j1 / t {
            for ti in i0 / t..=i1 / t {
                let Some(k) = self.part(face, ti * t, tj * t) else { continue };
                let (a, b, c, d) = ((ti * t).max(i0), (tj * t).max(j0), ((ti + 1) * t - 1).min(i1), ((tj + 1) * t - 1).min(j1));
                if let Some(l) = self.parts[k].highest_level_in(face, a, b, c, d)? {
                    best = Some(best.map_or(l, |x| x.max(l)));
                }
            }
        }
        Ok(best)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // spec: GEN-205, TEST-195
    #[test]
    fn a_window_made_tile_by_tile_equals_the_cell_by_cell_read_and_asks_each_tile_once() {
        // a stub of 3 x 3 tiles of 4 cells with a rule per cell; the window reaches beyond the face on every side
        let (cells, tile) = (12i64, 4i64);
        let rule = |i: i64, j: i64| -> u8 { ((i * 7 + j * 3) % 5) as u8 };
        for (i0, j0, w, h) in [(-3i64, -2i64, 18usize, 17usize), (2, 3, 5, 6), (4, 4, 4, 4), (0, 0, 12, 12), (9, 9, 9, 9), (5, 5, 0, 3)] {
            let mut asked: Vec<(i64, i64)> = Vec::new();
            let got = window_from_tiles(cells, tile, i0, j0, w, h, &mut |ti, tj, (a, b, c, d)| {
                asked.push((ti, tj));
                if (ti, tj) == (1, 2) {
                    return Ok(None); // a tile no region holds
                }
                let mut v = Vec::new();
                for j in b..=d {
                    for i in a..=c {
                        v.push(rule(i, j));
                    }
                }
                Ok(Some(v))
            })
            .unwrap();
            for j in 0..h as i64 {
                for i in 0..w as i64 {
                    let (ci, cj) = (i0 + i, j0 + j);
                    let inside = (0..cells).contains(&ci) && (0..cells).contains(&cj);
                    let want = if inside && (ci / tile, cj / tile) != (1, 2) { rule(ci, cj) } else { 0 };
                    assert_eq!(got[(j as usize) * w + i as usize], want, "window ({i0}, {j0}) {w} x {h}, cell ({ci}, {cj})");
                }
            }
            let mut once = asked.clone();
            once.sort_unstable();
            once.dedup();
            assert_eq!(once.len(), asked.len(), "each tile is asked once ({asked:?})");
        }
    }

    // spec: VIEW-079
    #[test]
    fn a_tile_two_regions_hold_is_refused_and_disjoint_ones_each_have_their_owner() {
        let a = vec![(1, 84, 8), (1, 85, 8)];
        let b = vec![(1, 90, 8)];
        let o = owners(&[a.clone(), b]).unwrap();
        assert_eq!((o[&(1, 84, 8)], o[&(1, 85, 8)], o[&(1, 90, 8)]), (0, 0, 1));
        assert!(!o.contains_key(&(1, 86, 8)), "a tile no region holds has no owner: no change there");
        let err = owners(&[a.clone(), vec![(1, 85, 8)]]).unwrap_err();
        assert!(err.contains("1/85/8") && err.contains("overlap"), "{err}");
    }
}
