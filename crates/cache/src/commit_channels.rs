//! The reader of the kind 21 channels over a commit of the new chain (S-GroundTex-1 E5, STRM-075, STRM-088, ADR 0135): the generators' [`ChannelSource`] for the tile's driver block (GEN-119).
//!
//! - One reader holds one commit's channels: its store and world handles, the commit and the layer of the same commit (the layer's decoded tile is the stored change plus the fill, the `change + pit` of
//!   [`crate::tile_channels::erosion_depth_m`], shared with the heights).
//! - A tile's record is decoded once while it stays in a byte-bounded least-recently-used cache; workers asking for one tile together decode it once. A record the commit names but the store lacks, a damaged one and one under another key
//!   are errors naming the tile and the commit; a tile the commit names no channels for gives none.
//! - Every value is read bilinearly in its plane's own grid on the point's own face (the deposit and the fill on the local cells, the area and the moisture on the regional cells), the four cells clamped to the face: no cross-fade
//!   across a cube edge. At a cell centre the value is the decoded code. A cell whose tile has no channels takes the nearest present cell of the four; a read whose four cells are all absent gives none.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use planet_core::cube::direction_to_face;
use planet_core::{Face, TangentWarp, Vec3};
use planet_generators::bake::face::fill_m;
use planet_generators::bake::tile::{depth_m, TileId as PassTile};
use planet_generators::channels::{ChannelSource, PASS1_CELL_M2};
use planet_generators::drivers::TILE_CHANNELS_VERSION;
use planet_generators::erosion_layer::LayerSource;

use crate::global_store::GlobalWorld;
use crate::l_writer::Commit;
use crate::layer_l::LTileSpec;
use crate::pack::TileStore;
use crate::region_bake::LOCAL_PER_REGIONAL;
use crate::tile_channels::{read_tile_channels, TileChannels};

/// The default bound of the decoded tiles in bytes (64 MiB, as the river reader's).
pub const DEFAULT_CHANNEL_CACHE_BYTES: usize = 64 << 20;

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

/// What one read asks of a cell.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Plane {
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
                let core = self.layer.tile(face, ti, tj)?.map_or(0.0, |t| f64::from(t.cell(i, j)));
                (f64::from(depth_m(c.deposit[local])) - core).max(0.0)
            }
        }))
    }

    /// The bilinear read of a plane at `d` (see the module's note).
    fn read(&self, d: Vec3, plane: Plane) -> Result<Option<f64>, String> {
        let g = &self.spec.grid;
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
        let mut v = [None; 4];
        for (k, slot) in v.iter_mut().enumerate() {
            // A cell of weight 0 is not read: a tile the commit names none for beside the cell does not matter then.
            if w[k] > 0.0 {
                *slot = self.cell(face, plane, i + (k & 1), j + (k >> 1))?;
            }
        }
        // A weighted cell of a tile with no channels takes the nearest present cell (the heaviest of the four).
        let present: Vec<usize> = (0..4).filter(|&k| v[k].is_some()).collect();
        let Some(&best) = present.iter().max_by(|&&a, &&b| w[a].total_cmp(&w[b])) else { return Ok(None) };
        let mut sum = 0.0;
        for k in 0..4 {
            if w[k] > 0.0 {
                sum += w[k] * v[k].unwrap_or_else(|| v[best].expect("a present cell"));
            }
        }
        Ok(Some(sum))
    }
}

impl ChannelSource for CommitChannels {
    fn identity(&self) -> u64 {
        planet_core::hash::mix64(self.commit.id ^ (u64::from(TILE_CHANNELS_VERSION) << 32) ^ LOCAL_PER_REGIONAL as u64)
    }

    fn area_log2_cells(&self, d: Vec3) -> Result<Option<f32>, String> {
        Ok(self.read(d, Plane::Area)?.map(|code| (code / 6.0 + 10.0 - libm::log2(PASS1_CELL_M2)) as f32))
    }

    fn moisture(&self, d: Vec3) -> Result<Option<f32>, String> {
        Ok(self.read(d, Plane::Moisture)?.map(|code| (code / 255.0) as f32))
    }

    fn deposited_depth_m(&self, d: Vec3) -> Result<Option<f32>, String> {
        Ok(self.read(d, Plane::Deposit)?.map(|m| m as f32))
    }

    fn fill_depth_m(&self, d: Vec3) -> Result<Option<f32>, String> {
        Ok(self.read(d, Plane::Fill)?.map(|m| m as f32))
    }

    fn erosion_depth_m(&self, d: Vec3) -> Result<Option<f32>, String> {
        Ok(self.read(d, Plane::Erosion)?.map(|m| m as f32))
    }
}
