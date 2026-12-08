//! The reader of the kind 21 channels over a commit of the new chain (S-GroundTex-1 E5, STRM-075, STRM-088, ADR 0135): the generators' [`ChannelSource`] for the tile's driver block (GEN-119).
//!
//! - One reader holds one commit's channels: its store and world handles, the commit and the layer of the same commit (the layer's decoded tile is the stored change plus the fill, the `change + pit` of
//!   [`crate::tile_channels::erosion_depth_m`], shared with the heights).
//! - A tile's record is decoded once while it stays in a byte-bounded least-recently-used cache; workers asking for one tile together decode it once. A record the commit names but the store lacks, a damaged one and one under another key
//!   are errors naming the tile and the commit; a tile the commit names no channels for gives none.
//! - Every value is read bilinearly in its plane's own grid on the point's own face (the deposit and the fill on the local cells, the area and the moisture on the regional cells), the four cells clamped to the face: no cross-fade
//!   across a cube edge. At a cell centre the value is the decoded code. A cell whose tile has no channels takes the mean of the present cells beside it, else of the present diagonal ones ([`read_over`]: a value of the cell alone, so the read is continuous at edges and corners); a cell with no present neighbour gives none.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use planet_core::cube::direction_to_face;
use planet_core::{Face, TangentWarp, Vec3};
use planet_generators::bake::face::fill_m;
use planet_generators::bake::tile::{depth_m, TileId as PassTile};
use planet_generators::channels::{pass1_cell_m2, ChannelSource};
use planet_generators::drivers::{AREA_CODE_LOG2_ZERO, AREA_CODE_STEPS_PER_OCTAVE, TILE_CHANNELS_VERSION};
use planet_generators::erosion_layer::LayerSource;

use crate::global_store::GlobalWorld;
use crate::l_writer::Commit;
use crate::layer_l::LTileSpec;
use crate::pack::TileStore;
use crate::region_bake::LOCAL_PER_REGIONAL;
use crate::tile_channels::{read_tile_channels, TileChannels};

/// The default bound of the decoded tiles in bytes (64 MiB, as the river reader's).
pub const DEFAULT_CHANNEL_CACHE_BYTES: usize = 64 << 20;

/// Version of the read rule (bilinear per plane, the snap, the neighbour rule of an absent tile): part of the identity, so a change of the rule changes the keys of the tiles that read it (CON-29).
pub const CHANNEL_READ_VERSION: u32 = 2;

/// Fractions within this many plane cells of a whole cell are read as the cell (a direction made from a cell's indices is its centre).
const SNAP: f64 = 1e-6;

/// An error naming the commit when it names no kind 21 channels (a reader has nothing to read; the viewer checks this before it computes a base).
pub fn names_channels(commit: &Commit) -> Result<(), String> {
    if commit.channels.is_empty() {
        return Err(format!(
            "commit {:016x} names no channels: its bake did not write the kind 21 records (STRM-088); bake the region again to give the driver block its channels",
            commit.id
        ));
    }
    Ok(())
}

/// What one read asks of a cell: the plane it reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Plane {
    Deposit,
    Fill,
    Area,
    Moisture,
    Erosion,
}

impl Plane {
    /// Local cells to a cell of the plane's grid.
    fn scale(self) -> usize {
        match self {
            Plane::Area | Plane::Moisture => LOCAL_PER_REGIONAL,
            Plane::Deposit | Plane::Fill | Plane::Erosion => 1,
        }
    }
}

struct Cache {
    map: HashMap<PassTile, (Arc<TileChannels>, usize)>,
    order: VecDeque<PassTile>,
    bytes: usize,
}

/// The kind 21 channels of one commit as a [`ChannelSource`].
pub struct CommitChannels {
    store: Arc<TileStore>,
    world: Arc<GlobalWorld>,
    res: u32,
    spec: LTileSpec,
    commit: Commit,
    /// The layer the heights read (the commit's own, or the set's of several commits): its decoded tile is the stored change plus the fill.
    layer: Arc<dyn LayerSource>,
    cache: Mutex<Cache>,
    /// A lock for each tile being decoded: workers asking for one tile together decode it once.
    inflight: Mutex<HashMap<PassTile, Arc<Mutex<()>>>>,
    decodes: AtomicU64,
    capacity_bytes: usize,
}

impl CommitChannels {
    /// The reader of `commit`'s channels, with `capacity_bytes` of decoded tiles cached: an error naming the commit when it names no channels.
    pub(crate) fn new(
        store: Arc<TileStore>,
        world: Arc<GlobalWorld>,
        commit: Commit,
        layer: Arc<dyn LayerSource>,
        capacity_bytes: usize,
    ) -> Result<CommitChannels, String> {
        names_channels(&commit)?;
        Ok(CommitChannels {
            res: commit.spec.res,
            spec: commit.spec.l_spec(),
            store,
            world,
            commit,
            layer,
            cache: Mutex::new(Cache { map: HashMap::new(), order: VecDeque::new(), bytes: 0 }),
            inflight: Mutex::new(HashMap::new()),
            decodes: 0.into(),
            capacity_bytes: capacity_bytes.max(1),
        })
    }

    /// The commit this reader reads.
    pub fn commit(&self) -> &Commit {
        &self.commit
    }

    /// The cells on a face edge of `plane`'s grid (the deposit, the fill and the erosion depth on the local grid, the area and the moisture on the regional one).
    pub fn plane_cells(&self, plane: Plane) -> usize {
        self.spec.grid.cells / plane.scale()
    }

    /// Tiles decoded so far (a hit is not a decode; a tile that left the cache and comes back is).
    pub fn decodes(&self) -> u64 {
        self.decodes.load(Ordering::Relaxed)
    }

    /// The bytes of the decoded tiles held now.
    pub fn cached_bytes(&self) -> usize {
        self.cache.lock().expect("cache lock").bytes
    }

    fn what(&self, e: impl std::fmt::Display) -> String {
        format!("{e} (commit {:016x})", self.commit.id)
    }

    /// The decoded channels of a tile: `Ok(None)` for a tile the commit names none for.
    fn tile_channels(&self, id: PassTile) -> Result<Option<Arc<TileChannels>>, String> {
        let Some(&key) = self.commit.channels.get(&(id.face.0, id.ti, id.tj)) else { return Ok(None) };
        let hit = |c: &mut Cache| {
            let t = c.map.get(&id).map(|e| e.0.clone());
            if t.is_some() {
                c.order.retain(|x| *x != id);
                c.order.push_back(id);
            }
            t
        };
        if let Some(t) = hit(&mut self.cache.lock().expect("cache lock")) {
            return Ok(Some(t));
        }
        let lock = self.inflight.lock().expect("inflight lock").entry(id).or_default().clone();
        let _one = lock.lock().expect("tile lock");
        if let Some(t) = hit(&mut self.cache.lock().expect("cache lock")) {
            return Ok(Some(t));
        }
        let channels = read_tile_channels(&self.store, &self.world, self.res, &self.spec, LOCAL_PER_REGIONAL as u32, Some(key), id)
            .map_err(|e| self.what(e))?
            .ok_or_else(|| {
                self.what(format!("the commit names the channels of tile {}/{}/{} but the store holds none", id.face.0, id.ti, id.tj))
            })?;
        let t = self.spec.grid.tile;
        let h = t / channels.ratio as usize;
        let bytes = 3 * t * t + 2 * h * h;
        let channels = Arc::new(channels);
        self.decodes.fetch_add(1, Ordering::Relaxed);
        let mut c = self.cache.lock().expect("cache lock");
        if c.map.insert(id, (channels.clone(), bytes)).is_none() {
            c.order.push_back(id);
            c.bytes += bytes;
        }
        // The newest tile stays however small the bound.
        while c.bytes > self.capacity_bytes && c.order.len() > 1 {
            if let Some(old) = c.order.pop_front() {
                if let Some((_, b)) = c.map.remove(&old) {
                    c.bytes -= b;
                }
            }
        }
        Ok(Some(channels))
    }

    /// The value of the cell `(pa, pb)` of a plane's grid on `face`: `Ok(None)` where the commit names no channels for its tile.
    fn cell(&self, face: Face, plane: Plane, pa: usize, pb: usize) -> Result<Option<f64>, String> {
        let g = &self.spec.grid;
        let scale = plane.scale();
        let (la, lb) = (pa * scale, pb * scale);
        let (ti, tj) = ((la / g.tile) as u32, (lb / g.tile) as u32);
        let id = PassTile { face, ti, tj };
        let Some(c) = self.tile_channels(id)? else { return Ok(None) };
        let (i, j) = (la % g.tile, lb % g.tile);
        let local = j * g.tile + i;
        let regional = (j / scale) * (g.tile / c.ratio as usize) + i / scale;
        Ok(Some(match plane {
            Plane::Deposit => f64::from(depth_m(c.deposit[local])),
            Plane::Fill => fill_m(c.fill[local]),
            Plane::Area => f64::from(c.area[regional]),
            Plane::Moisture => f64::from(c.moisture[regional]),
            Plane::Erosion => {
                // The layer's cell is the stored change plus the fill (STRM-089): `change + pit` of `erosion_depth_m`.
                let core = self.layer.tile(face, ti, tj).map_err(|e| self.what(e))?.map_or(0.0, |t| f64::from(t.cell(i, j)));
                (f64::from(depth_m(c.deposit[local])) - core).max(0.0)
            }
        }))
    }
}

/// The bilinear read of a plane at `d` over the commits of `readers` (one commit, or the regions of one world: a cell is taken from the reader that holds its tile, so a read between two commits mixes both).
/// The four cells are those of the point's own face, clamped to it. A cell whose tile no reader has channels for takes the mean of the present cells beside it (left, right, below, above), else of the present
/// diagonal ones: a value of the cell alone, whichever read asks for it, so the bilinear mix stays continuous across the edges and corners of tiles without channels. A cell with no present neighbour has none,
/// and a read of such a cell gives none.
pub fn read_over(readers: &[&CommitChannels], d: Vec3, plane: Plane) -> Result<Option<f64>, String> {
    let Some(first) = readers.first() else { return Ok(None) };
    if !(d.x.is_finite() && d.y.is_finite() && d.z.is_finite()) || d.dot(d) == 0.0 {
        return Err(format!("direction {d:?} is not a direction"));
    }
    let g = &first.spec.grid;
    let m = g.cells / plane.scale();
    let (face, s, t) = direction_to_face(&TangentWarp, d);
    let top = (m - 1) as f64;
    let snap = |x: f64| {
        let r = x.round();
        if (x - r).abs() < SNAP {
            r
        } else {
            x
        }
    };
    let (x, y) = (snap(((s + 1.0) * 0.5 * m as f64 - 0.5).clamp(0.0, top)), snap(((t + 1.0) * 0.5 * m as f64 - 0.5).clamp(0.0, top)));
    let (i, j) = ((x as usize).min(m - 2), (y as usize).min(m - 2));
    let (fx, fy) = (x - i as f64, y - j as f64);
    let w = [(1.0 - fx) * (1.0 - fy), fx * (1.0 - fy), (1.0 - fx) * fy, fx * fy];
    let mut sum = 0.0;
    for (k, &wk) in w.iter().enumerate() {
        // A cell of weight 0 is not read: a tile beside the cell does not matter then.
        if wk > 0.0 {
            let Some(v) = cell_over(readers, face, plane, (i + (k & 1)) as i64, (j + (k >> 1)) as i64)? else { return Ok(None) };
            sum += wk * v;
        }
    }
    Ok(Some(sum))
}

/// The value of the cell `(a, b)` of a plane's grid on `face` over the commits of `readers`, the value [`read_over`] mixes (STRM-090: the atlas holds these): the cell's own value where a reader holds its tile, else the
/// mean of the present cells beside it (left, right, below, above), else of the present diagonal ones: a value of the cell alone, whichever read asks for it. `Ok(None)` for a cell outside the face (`a` or `b` negative
/// or at least the plane's cells on a face edge) or with no present neighbour.
pub fn cell_over(readers: &[&CommitChannels], face: Face, plane: Plane, a: i64, b: i64) -> Result<Option<f64>, String> {
    let Some(first) = readers.first() else { return Ok(None) };
    let m = (first.spec.grid.cells / plane.scale()) as i64;
    // The value a commit holds at the cell `(a, b)` of the plane: none outside the face or where no reader holds the tile.
    let own = |a: i64, b: i64| -> Result<Option<f64>, String> {
        if a < 0 || b < 0 || a >= m || b >= m {
            return Ok(None);
        }
        for r in readers {
            if let Some(v) = r.cell(face, plane, a as usize, b as usize)? {
                return Ok(Some(v));
            }
        }
        Ok(None)
    };
    if let Some(v) = own(a, b)? {
        return Ok(Some(v));
    }
    if a < 0 || b < 0 || a >= m || b >= m {
        return Ok(None);
    }
    for around in [[(-1, 0), (1, 0), (0, -1), (0, 1)], [(-1, -1), (1, -1), (-1, 1), (1, 1)]] {
        let (mut sum, mut n) = (0.0, 0u32);
        for (da, db) in around {
            if let Some(v) = own(a + da, b + db)? {
                sum += v;
                n += 1;
            }
        }
        if n > 0 {
            return Ok(Some(sum / f64::from(n)));
        }
    }
    Ok(None)
}

/// The cells of a plane on `face` over a window: `(2 + n)` by `(2 + n)` values, row `j` major, from cell `(a0 - 1, b0 - 1)` to `(a0 + n, b0 + n)`, each as [`cell_over`] gives it, so the window is the `n` by `n` cells of a node with
/// a one-cell border (STRM-090). A cell outside the face takes the nearest cell of the face (the read's own clamp); `None` for a cell [`cell_over`] has no value for.
pub fn window_over(readers: &[&CommitChannels], face: Face, plane: Plane, a0: i64, b0: i64, n: usize) -> Result<Vec<Option<f64>>, String> {
    let Some(first) = readers.first() else { return Ok(Vec::new()) };
    let m = (first.spec.grid.cells / plane.scale()) as i64;
    let side = n + 2;
    let mut out = Vec::with_capacity(side * side);
    for j in 0..side as i64 {
        for i in 0..side as i64 {
            let (a, b) = ((a0 - 1 + i).clamp(0, m - 1), (b0 - 1 + j).clamp(0, m - 1));
            out.push(cell_over(readers, face, plane, a, b)?);
        }
    }
    Ok(out)
}

/// A plane's read over `readers` in the unit of [`ChannelSource`]: the area as log2 of pass 1's cells, the moisture as a unit, the depths in metres (see [`read_over`]).
pub fn channel_over(readers: &[&CommitChannels], d: Vec3, plane: Plane) -> Result<Option<f32>, String> {
    let Some(first) = readers.first() else { return Ok(None) };
    Ok(read_over(readers, d, plane)?.map(|v| match plane {
        Plane::Area => {
            let g = &first.spec.grid;
            let cell_m2 = pass1_cell_m2(g.radius_m, g.cells / LOCAL_PER_REGIONAL);
            (v / AREA_CODE_STEPS_PER_OCTAVE + AREA_CODE_LOG2_ZERO - libm::log2(cell_m2)) as f32
        }
        Plane::Moisture => (v / 255.0) as f32,
        Plane::Deposit | Plane::Fill | Plane::Erosion => v as f32,
    }))
}

impl ChannelSource for CommitChannels {
    fn identity(&self) -> u64 {
        planet_core::hash::mix64(
            self.commit.id ^ (u64::from(TILE_CHANNELS_VERSION) << 32) ^ (u64::from(CHANNEL_READ_VERSION) << 16) ^ LOCAL_PER_REGIONAL as u64,
        )
    }

    fn area_log2_cells(&self, d: Vec3) -> Result<Option<f32>, String> {
        channel_over(&[self], d, Plane::Area)
    }

    fn moisture(&self, d: Vec3) -> Result<Option<f32>, String> {
        channel_over(&[self], d, Plane::Moisture)
    }

    fn deposited_depth_m(&self, d: Vec3) -> Result<Option<f32>, String> {
        channel_over(&[self], d, Plane::Deposit)
    }

    fn fill_depth_m(&self, d: Vec3) -> Result<Option<f32>, String> {
        channel_over(&[self], d, Plane::Fill)
    }

    fn erosion_depth_m(&self, d: Vec3) -> Result<Option<f32>, String> {
        channel_over(&[self], d, Plane::Erosion)
    }
}
