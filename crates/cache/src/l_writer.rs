//! The bake writer of the new chain (GEN-167, STRM-082; architect D17/D18/D33/D34): K7 over a set of tiles writes the L records (kind 13, layer version 3) with each tile's lake water mask in the record's
//! water section, the basin tables of the six faces (kind 19) from the lake producer's result, and last a commit record that names them all.
//!
//! - **Input**: `B` and the regional change as functions, the channels per window from a [`ChannelFeed`], and the lake producer's [`Lakes`] (the records, and the water and ring lists the mask reads).
//!   The unit of the discharge is `m3/s`: a feed that carries areas is refused (D33), because the width law turns `Q_w` into metres.
//! - **Water section**: the mask of the tile is decided on `zl = B + L` with `L` as stored (quantised), so the runtime reads the surface the mask was made on; a tile that no lake touches takes the empty section.
//! - **Commit** ([`Commit`]): a plain text file, [`COMMIT_FILE`], beside the layer manifest, written last and atomically. It names the commit id and the key of each L tile and each basin table of the commit.
//!   A reader reads through it only ([`read_l_tile`], [`read_basin_table`]): a tile or table stored under another key is never composed with it, and a bake killed before the commit leaves the previous commit current.
//!   The commit id is a hash of the keys, so a commit with other keys has another id.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;

use planet_core::{Face, Vec3};
use planet_generators::bake::k7::{k7_tile_floored_sea, upstream_first, Channel, K7Params, WidthLaw};
use planet_generators::bake::lake_bed::{lake_beds, BedField};
use planet_generators::bake::lake_level::{lake_levels, LakeLevel, LevelField};
use planet_generators::bake::lakes::{Lake, Lakes};
use planet_generators::bake::tile::{dequantise, quantise, TileGrid, TileId as PassTile};
use planet_generators::bake::water_mask::{self, Status, Window, RING_STEPS};

use crate::basin_table::{basin_table_records, load_basin_table, BasinSpec};
use crate::global_store::GlobalWorld;
use crate::graph_store::{graph_block_records, GraphSpec};
use crate::key::CacheKey;
use crate::layer_l::{l_tile_key, l_tile_record, load_l_tile, LTile, LTileSpec, LTileStats};
use crate::layer_store::LayerStoreError;
use crate::pack::{PackWriter, TileStore, DEFAULT_MAX_PACK_BYTES};
use crate::tile_channels::{tile_channels_record, TileChannels};
use planet_generators::bake::channel_graph::ChannelGraph;
use planet_generators::bake::Grid;

/// The file name of the commit record (beside the layer manifest).
pub const COMMIT_FILE: &str = "layer-commit.txt";
/// Version of the commit record's layout.
pub const COMMIT_VERSION: u32 = 3;

/// The channels K7 burns into a window, in face cell-index space with the discharge `Q_w` at each point.
pub trait ChannelFeed {
    /// Whether `Q_w` is a discharge in m3/s (and not an area): the width law needs metres, a feed in area units is refused by the writer.
    fn q_is_discharge(&self) -> bool;
    /// The segments with a point near the window of `w x w` local cells whose cell `(0, 0)` is the face's local cell `(i0, j0)`.
    fn channels_near(&self, face: Face, i0: i64, j0: i64, w: i64) -> Vec<Channel>;
}

/// The in-memory feed (fixtures and regions): channels made once, e.g. by `k7::channels_from_hydro`, and the segments with a point within `MARGIN` local cells of a window handed out per window.
pub struct MemoryFeed {
    /// The face the channels are on (their points are in that face's local cell-index space); other faces get none.
    pub face: Face,
    pub channels: Vec<Channel>,
    /// Whether the `q` of the channels is a discharge in m3/s (see [`ChannelFeed::q_is_discharge`]).
    pub discharge: bool,
}

/// How far outside a window a segment's point may lie for the segment to be handed out (the line enters the window between its points).
const MARGIN: f64 = 16.0;

impl ChannelFeed for MemoryFeed {
    fn q_is_discharge(&self) -> bool {
        self.discharge
    }
    fn channels_near(&self, face: Face, i0: i64, j0: i64, w: i64) -> Vec<Channel> {
        if face != self.face {
            return Vec::new();
        }
        let (x0, x1, y0, y1) = (i0 as f64 - MARGIN, (i0 + w) as f64 + MARGIN, j0 as f64 - MARGIN, (j0 + w) as f64 + MARGIN);
        // Upstream first (GEN-169): the burn and the final pass carry the profile down the channel tree.
        upstream_first(
            self.channels.iter().filter(|c| c.points.iter().any(|&(x, y)| x >= x0 && x <= x1 && y >= y0 && y <= y1)).cloned().collect(),
        )
    }
}

/// What the writer needs besides the tiles.
pub struct LBake<'a> {
    /// Whether K7 floors the lakes' rims (GEN-206). Always on in a bake; off only in a test of the rim read that needs a commit with a rim under its level: its tiles and commit are written under [`unfloored`]'s spec, so no key is shared with a bake with floors (CON-05).
    pub rim_floors: bool,
    /// Whether the mask makes the holes of the bowl (GEN-209). Always on in a bake (`RegionLayout::holes`), with a halo of at least [`water_mask::HOLE_HALO_CELLS`]; off, and only then, for a grid whose halo is shorter (a test fixture):
    /// the halo is in the tile keys, so the two never share a key. A bake whose switch and halo disagree is refused.
    pub holes: bool,
    pub world: &'a GlobalWorld,
    pub res: u32,
    pub spec: LTileSpec,
    pub basin: BasinSpec,
    pub base: &'a (dyn Fn(Vec3) -> f64 + Sync),
    pub regional: &'a (dyn Fn(Vec3) -> f64 + Sync),
    pub feed: &'a dyn ChannelFeed,
    pub lakes: &'a Lakes,
    /// H1 cells a face edge; the local grid is a whole number of local cells to each.
    pub h1_cells: usize,
    /// The H1 cell (index into the hydrology's grid) of the H1 cell `(i, j)` of a face. A window at a face edge holds H1 cells outside the face: the resolver answers them on the neighbouring face (through the
    /// direction on the sphere), or the lake's water across the seam reads as dry there and the mask has a strip of up to 8 cells missing along it. `None` reads as dry. The planet-scale resolver is the caller's (PR 7).
    pub h1_cell: &'a dyn Fn(u8, i64, i64) -> Option<usize>,
    /// The face a lake's table is filed under.
    pub face_of: &'a dyn Fn(&Lake) -> Face,
    pub threads: usize,
    /// The channel graph to store beside the L tiles (PR 7), if the bake has one.
    pub graph: Option<GraphInput<'a>>,
}

/// The channel graph of a bake and what its blocks are made from.
pub struct GraphInput<'a> {
    pub spec: GraphSpec,
    pub graph: &'a ChannelGraph,
    /// The id of each segment of the graph (`Hydro::segments[k].id`).
    pub segment_ids: &'a [u64],
    pub grid: &'a Grid,
    /// The `(face, i, j)` of a cell of `grid` on the face's H1 grid.
    pub cell_xy: &'a dyn Fn(u32) -> (u8, i64, i64),
}

/// What a reader needs of the L spec to form the keys of the commit's tiles: the grid, the seed and sea level of K7's standard parameters, the flood, the width law and the identities of the base and
/// of the other inputs. A bake whose K7 parameters are not the standard ones with these values is refused by the writer (a reader could not rebuild its keys).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CommitSpec {
    /// The `res` the records' keys were made with (the bake's resolution, as the caller named it).
    pub res: u32,
    pub cells: u32,
    pub tile: u32,
    pub halo: u32,
    pub radius_m: f64,
    pub seed: u64,
    pub sea_level_m: f64,
    pub canonical_flood: bool,
    pub width_a: f64,
    pub width_b: f64,
    pub base_id: u64,
    pub inputs_id: u64,
}

impl CommitSpec {
    /// The part of `spec` the commit records, or an error when `spec`'s K7 parameters are not describable by it.
    pub fn of(spec: &LTileSpec, res: u32) -> Result<CommitSpec, String> {
        let k = &spec.k7;
        let c = CommitSpec {
            res,
            cells: spec.grid.cells as u32,
            tile: spec.grid.tile as u32,
            halo: spec.grid.halo as u32,
            radius_m: spec.grid.radius_m,
            seed: k.pass2.seed,
            sea_level_m: k.pass2.sea_level,
            canonical_flood: k.canonical_flood,
            width_a: k.width.a,
            width_b: k.width.b,
            base_id: spec.base_id,
            inputs_id: spec.inputs_id,
        };
        if c.l_spec() != *spec {
            return Err("the K7 parameters are not the standard ones for this seed and sea level (with the commit's flood and width law): a reader could not rebuild the keys of the tiles".into());
        }
        Ok(c)
    }

    /// The L spec this describes: K7's standard parameters for the seed and sea level, with the flood and the width law.
    pub fn l_spec(&self) -> LTileSpec {
        let mut k7 = K7Params::standard(self.seed, self.sea_level_m);
        k7.canonical_flood = self.canonical_flood;
        k7.width = WidthLaw { a: self.width_a, b: self.width_b };
        LTileSpec {
            grid: TileGrid { cells: self.cells as usize, tile: self.tile as usize, halo: self.halo as usize, radius_m: self.radius_m },
            k7,
            base_id: self.base_id,
            inputs_id: self.inputs_id,
        }
    }

    fn to_line(self) -> String {
        format!(
            "spec {} {} {} {} {:016x} {} {:016x} {} {:016x} {:016x} {} {}",
            self.res,
            self.cells,
            self.tile,
            self.halo,
            self.radius_m.to_bits(),
            self.seed,
            self.sea_level_m.to_bits(),
            u8::from(self.canonical_flood),
            self.width_a.to_bits(),
            self.width_b.to_bits(),
            self.base_id,
            self.inputs_id
        )
    }

    fn parse(parts: &[&str]) -> Result<CommitSpec, String> {
        if parts.len() != 12 {
            return Err(format!("a spec line holds 12 numbers, this one {}", parts.len()));
        }
        let n = |i: usize| parts[i].parse::<u64>().map_err(|e| format!("spec field {i}: {e}"));
        let h = |i: usize| u64::from_str_radix(parts[i], 16).map(f64::from_bits).map_err(|e| format!("spec field {i}: {e}"));
        Ok(CommitSpec {
            res: n(0)? as u32,
            cells: n(1)? as u32,
            tile: n(2)? as u32,
            halo: n(3)? as u32,
            radius_m: h(4)?,
            seed: n(5)?,
            sea_level_m: h(6)?,
            canonical_flood: n(7)? != 0,
            width_a: h(8)?,
            width_b: h(9)?,
            base_id: n(10)?,
            inputs_id: n(11)?,
        })
    }
}

/// The commit: the spec and the keys of the records that are read together.
#[derive(Clone, Debug, PartialEq)]
pub struct Commit {
    pub id: u64,
    /// What the keys of the tiles were made from.
    pub spec: CommitSpec,
    /// The key of the basin table of each face.
    pub tables: [CacheKey; 6],
    /// The key of each L tile, by `(face, ti, tj)`.
    pub tiles: BTreeMap<(u8, u32, u32), CacheKey>,
    /// The channel graph of the commit (PR 7): the H1 cells a face edge (0 when the commit has none) and the key of each block that holds a piece, by `(face, bi, bj)`.
    pub graph_h1_cells: u32,
    pub graph: BTreeMap<(u8, u32, u32), CacheKey>,
    /// The key of each tile's channel record (GEN-208, STRM-088), by `(face, ti, tj)`; empty for a commit baked without them (it reads as before, and its id is the id it had).
    pub channels: BTreeMap<(u8, u32, u32), CacheKey>,
}

fn fnv(h: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *h = (*h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
}

impl Commit {
    fn id_of(
        spec: &CommitSpec,
        tables: &[CacheKey; 6],
        tiles: &BTreeMap<(u8, u32, u32), CacheKey>,
        graph_h1_cells: u32,
        graph: &BTreeMap<(u8, u32, u32), CacheKey>,
        channels: &BTreeMap<(u8, u32, u32), CacheKey>,
    ) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        fnv(&mut h, spec.to_line().as_bytes());
        fnv(&mut h, &graph_h1_cells.to_le_bytes());
        for (&(f, i, j), k) in graph {
            fnv(&mut h, &[0xe0, f]);
            fnv(&mut h, &i.to_le_bytes());
            fnv(&mut h, &j.to_le_bytes());
            fnv(&mut h, &k.0);
        }
        for k in tables {
            fnv(&mut h, &k.0);
        }
        for (&(f, i, j), k) in tiles {
            fnv(&mut h, &[f]);
            fnv(&mut h, &i.to_le_bytes());
            fnv(&mut h, &j.to_le_bytes());
            fnv(&mut h, &k.0);
        }
        // Only a commit that names channels hashes them: a commit without keeps its id.
        for (&(f, i, j), k) in channels {
            fnv(&mut h, &[0xe1, f]);
            fnv(&mut h, &i.to_le_bytes());
            fnv(&mut h, &j.to_le_bytes());
            fnv(&mut h, &k.0);
        }
        h
    }

    pub fn new(
        spec: CommitSpec,
        tables: [CacheKey; 6],
        tiles: BTreeMap<(u8, u32, u32), CacheKey>,
        graph_h1_cells: u32,
        graph: BTreeMap<(u8, u32, u32), CacheKey>,
    ) -> Commit {
        let channels = BTreeMap::new();
        Commit {
            id: Commit::id_of(&spec, &tables, &tiles, graph_h1_cells, &graph, &channels),
            spec,
            tables,
            tiles,
            graph_h1_cells,
            graph,
            channels,
        }
    }

    /// The commit with the channel records `channels` named (STRM-088): its id covers them.
    pub fn with_channels(mut self, channels: BTreeMap<(u8, u32, u32), CacheKey>) -> Commit {
        self.channels = channels;
        self.id = Commit::id_of(&self.spec, &self.tables, &self.tiles, self.graph_h1_cells, &self.graph, &self.channels);
        self
    }

    pub fn to_text(&self) -> String {
        let mut t = format!("l-commit {COMMIT_VERSION}\ncommit_id {:016x}\n{}\n", self.id, self.spec.to_line());
        for (f, k) in self.tables.iter().enumerate() {
            t.push_str(&format!("table {f} {k}\n"));
        }
        for (&(f, i, j), k) in &self.tiles {
            t.push_str(&format!("tile {f} {i} {j} {k}\n"));
        }
        if self.graph_h1_cells > 0 {
            t.push_str(&format!("graph_cells {}\n", self.graph_h1_cells));
        }
        for (&(f, i, j), k) in &self.graph {
            t.push_str(&format!("graph {f} {i} {j} {k}\n"));
        }
        for (&(f, i, j), k) in &self.channels {
            t.push_str(&format!("channels {f} {i} {j} {k}\n"));
        }
        t
    }

    /// The commit of `text`: an error naming the line when it is not one this build reads, or when the id does not match the keys.
    pub fn parse(text: &str) -> Result<Commit, String> {
        let mut lines = text.lines();
        let head = lines.next().ok_or("the commit record is empty")?;
        if head != format!("l-commit {COMMIT_VERSION}") {
            return Err(format!("'{head}': this build reads l-commit {COMMIT_VERSION}"));
        }
        let mut id: Option<u64> = None;
        let mut spec: Option<CommitSpec> = None;
        let mut tables: [Option<CacheKey>; 6] = [None; 6];
        let mut tiles = BTreeMap::new();
        let mut graph = BTreeMap::new();
        let mut channels = BTreeMap::new();
        let mut graph_h1_cells = 0u32;
        let key = |s: &str, l: &str| CacheKey::from_hex(s).ok_or_else(|| format!("'{l}': '{s}' is not a key"));
        let num = |s: &str, l: &str| s.parse::<u32>().map_err(|e| format!("'{l}': {e}"));
        for l in lines.filter(|l| !l.trim().is_empty()) {
            let p: Vec<&str> = l.split(' ').collect();
            match p.as_slice() {
                ["commit_id", v] => id = Some(u64::from_str_radix(v, 16).map_err(|e| format!("'{l}': {e}"))?),
                ["spec", rest @ ..] => spec = Some(CommitSpec::parse(rest).map_err(|e| format!("'{l}': {e}"))?),
                ["table", f, k] => {
                    let f = num(f, l)? as usize;
                    if f >= 6 || tables[f].replace(key(k, l)?).is_some() {
                        return Err(format!("'{l}': a face outside 0..6 or a table named twice"));
                    }
                }
                ["tile", f, i, j, k] => {
                    if num(f, l)? >= 6 {
                        return Err(format!("'{l}': a face outside 0..6"));
                    }
                    let at = (num(f, l)? as u8, num(i, l)?, num(j, l)?);
                    if tiles.insert(at, key(k, l)?).is_some() {
                        return Err(format!("'{l}': a tile named twice"));
                    }
                }
                ["graph_cells", n] => {
                    if graph_h1_cells != 0 {
                        return Err(format!("'{l}': graph_cells named twice"));
                    }
                    graph_h1_cells = num(n, l)?;
                }
                ["graph", f, i, j, k] => {
                    if num(f, l)? >= 6 {
                        return Err(format!("'{l}': a face outside 0..6"));
                    }
                    let at = (num(f, l)? as u8, num(i, l)?, num(j, l)?);
                    if graph.insert(at, key(k, l)?).is_some() {
                        return Err(format!("'{l}': a graph block named twice"));
                    }
                }
                ["channels", f, i, j, k] => {
                    if num(f, l)? >= 6 {
                        return Err(format!("'{l}': a face outside 0..6"));
                    }
                    let at = (num(f, l)? as u8, num(i, l)?, num(j, l)?);
                    if channels.insert(at, key(k, l)?).is_some() {
                        return Err(format!("'{l}': the channels of a tile named twice"));
                    }
                }
                _ => return Err(format!("'{l}' is not a line of the commit record")),
            }
        }
        let id = id.ok_or("the commit record has no commit_id")?;
        let mut t = [CacheKey::NONE; 6];
        for (f, k) in tables.iter().enumerate() {
            t[f] = k.ok_or_else(|| format!("the commit record names no table for face {f}"))?;
        }
        let spec = spec.ok_or("the commit record has no spec line")?;
        if !graph.is_empty() && graph_h1_cells == 0 {
            return Err("the commit record names graph blocks but no graph_cells line".into());
        }
        let c = Commit::new(spec, t, tiles, graph_h1_cells, graph).with_channels(channels);
        if c.id != id {
            return Err(format!("the commit id {id:016x} does not match its keys (they hash to {:016x}): the record is damaged", c.id));
        }
        Ok(c)
    }

    /// The commit in `dir`: `Ok(None)` when none was written (a bake killed before its commit, or no bake), an error naming the file when it cannot be read.
    pub fn read(dir: &Path) -> Result<Option<Commit>, String> {
        let path = dir.join(COMMIT_FILE);
        match std::fs::read_to_string(&path) {
            Ok(text) => Commit::parse(&text).map(Some).map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    /// Writes the commit to `dir` atomically (a temporary file, then a rename over [`COMMIT_FILE`]).
    pub fn write(&self, dir: &Path) -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let tmp = dir.join(format!("{COMMIT_FILE}.tmp-{}", std::process::id()));
        std::fs::write(&tmp, self.to_text()).map_err(|e| format!("{}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, dir.join(COMMIT_FILE)).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("{}: {e}", dir.join(COMMIT_FILE).display())
        })
    }
}

/// The L tile of `commit`: `Ok(None)` when the commit does not hold the tile; an error naming both keys when the commit names a key other than the one this build and `spec` make for the tile (another
/// base, parameters or version: the commit is not read with it), and the errors of [`load_l_tile`] otherwise.
pub fn read_l_tile(
    store: &TileStore,
    world: &GlobalWorld,
    res: u32,
    spec: &LTileSpec,
    commit: &Commit,
    id: PassTile,
) -> Result<Option<LTile>, LayerStoreError> {
    let Some(&named) = commit.tiles.get(&(id.face.0, id.ti, id.tj)) else { return Ok(None) };
    let want = l_tile_key(world, res, spec, id)?;
    if named != want {
        return Err(LayerStoreError(format!(
            "commit {:016x} names key {named} for L tile {}/{}/{}, this reader's spec makes {want}: the commit was written for another base, parameters or version",
            commit.id, id.face.0, id.ti, id.tj
        )));
    }
    load_l_tile(store, world, res, spec, id)?.map(Some).ok_or_else(|| {
        LayerStoreError(format!(
            "commit {:016x} names L tile {}/{}/{} (key {named}) but the store holds no record of it: a commit is written after its records, so the store is incomplete or is not the one the commit was written for",
            commit.id, id.face.0, id.ti, id.tj
        ))
    })
}

/// The basin table of `face` of `commit`, read under the key the commit names (an error naming both keys when the reader's spec makes another).
pub fn read_basin_table(
    store: &TileStore,
    world: &GlobalWorld,
    res: u32,
    spec: &BasinSpec,
    commit: &Commit,
    face: Face,
) -> Result<Option<Vec<Lake>>, String> {
    let named = commit.tables[usize::from(face.0)];
    let want = crate::basin_table::basin_key(world, res, spec, face);
    if named != want {
        return Err(format!(
            "commit {:016x} names key {named} for the basin table of face {}, this reader's spec makes {want}: the commit was written for another spec",
            commit.id, face.0
        ));
    }
    load_basin_table(store, world, res, spec, face).map_err(|e| e.to_string())
}

/// The mark a bake without K7's rim floors puts into the inputs id of its spec, so that its tiles and its commit are under other keys than a bake with them (CON-05, GEN-206).
pub const UNFLOORED_INPUTS_MARK: u64 = 0x7f10_0f1e_0000_0001;

/// The spec of a bake without K7's rim floors: `spec` with the mark in its inputs id. A test that reads a floors-off commit by its spec reads it with this.
pub fn unfloored(spec: LTileSpec) -> LTileSpec {
    LTileSpec { inputs_id: spec.inputs_id ^ UNFLOORED_INPUTS_MARK, ..spec }
}

/// The basin spec the tables are written under: the bake's own, with the same mark in its inputs id as [`written_spec`] gives the tiles when the floors are off (the reader makes the basin spec from the commit's).
fn written_basin(b: &LBake) -> BasinSpec {
    if b.rim_floors {
        b.basin
    } else {
        BasinSpec { inputs_id: b.basin.inputs_id ^ UNFLOORED_INPUTS_MARK, ..b.basin }
    }
}

/// The spec the tiles and the commit are written under: the bake's own with the floors, [`unfloored`] without.
fn written_spec(b: &LBake) -> LTileSpec {
    if b.rim_floors {
        b.spec
    } else {
        unfloored(b.spec)
    }
}

/// How far above a lake's level K7 leaves its rim, in metres (GEN-206): the rim's surface stays at least `RIM_ABOVE_LEVEL_M` above the level after the 0.25 m rounding of the stored change, so the floor is
/// `level + RIM_ABOVE_LEVEL_M + QUANT_STEP_M / 2 + RIM_FLOOR_SLACK_M`.
pub const RIM_ABOVE_LEVEL_M: f64 = crate::lake_rims::RIM_EPSILON_M;

/// A millimetre over the rounding bound, so that a stored rim cell is above `level + RIM_ABOVE_LEVEL_M` strictly whatever the f32 error of the change and the tie of the rounding (GEN-206).
pub const RIM_FLOOR_SLACK_M: f64 = 0.001;

/// The floor of a cell of the face's local grid under the lakes' rims (GEN-206): the cell is in no lake's zone (an H1 cell that is the lake's water, ring or bowl) and has one of a lake's zone cells among its 8
/// neighbours: the lowest height K7 leaves there is that lake's level plus [`RIM_ABOVE_LEVEL_M`] and half a quantisation step (the greatest over the lakes it touches). A cell in the H1 cell of the spill of a lake that
/// overflows has no floor for that lake: the outlet stays as K7 makes it. A pure function of the cell and the lakes, so the floors of a window do not depend on the tile layout (CON-30).
pub fn rim_floor(lakes: &Lakes, ratio: i64, h1_cells: i64, status: &dyn Fn(i64, i64) -> Status, gi: i64, gj: i64) -> Option<f64> {
    let zone = |i: i64, j: i64| match status(i.div_euclid(ratio), j.div_euclid(ratio)) {
        Status::Water(l) | Status::Ring(l) | Status::Bowl(l) => Some(l),
        Status::Dry => None,
    };
    if zone(gi, gj).is_some() {
        return None;
    }
    let mut floor: Option<f64> = None;
    let mut seen = [u64::MAX; 8];
    let mut n = 0;
    for (dx, dy) in [(-1i64, -1i64), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
        let Some(l) = zone(gi + dx, gj + dy) else { continue };
        if seen[..n].contains(&l) {
            continue;
        }
        seen[n] = l;
        n += 1;
        let Ok(k) = lakes.lakes.binary_search_by_key(&l, |x| x.id) else { continue };
        let lake = &lakes.lakes[k];
        // the spill cell: the H1 cell of the global cell id (column in the low half, row in the high half modulo the face's H1 cells)
        if lake.overflows
            && planet_generators::bake::lakes::spill_cell(lake.spill_id, h1_cells) == (gi.div_euclid(ratio), gj.div_euclid(ratio))
        {
            continue;
        }
        let f = lake.level_m + RIM_ABOVE_LEVEL_M + f64::from(planet_generators::bake::tile::QUANT_STEP_M) / 2.0 + RIM_FLOOR_SLACK_M;
        floor = Some(floor.map_or(f, |g| g.max(f)));
    }
    floor
}

/// The sea floor of a cell of the face's local grid (GEN-210): the cell is in no lake's zone, and the lowest height K7 leaves there when the cell is land is the sea level plus [`RIM_ABOVE_LEVEL_M`] and half a
/// quantisation step and the slack, so a stored land cell is above the sea level plus [`RIM_ABOVE_LEVEL_M`] strictly. K7 binds it only where `B` is above the sea level and not on a channel cell. A pure function
/// of the cell, the lakes and the sea level, so the floors of a window do not depend on the tile layout (CON-30).
pub fn sea_floor(
    lakes: &Lakes,
    sea_level_m: f64,
    ratio: i64,
    h1_cells: i64,
    status: &dyn Fn(i64, i64) -> Status,
    gi: i64,
    gj: i64,
) -> Option<f64> {
    if status(gi.div_euclid(ratio), gj.div_euclid(ratio)) != Status::Dry {
        return None;
    }
    // The H1 cell of the spill of an overflowing lake whose zone lies beside it keeps K7's outlet, as under GEN-206.
    let (hi, hj) = (gi.div_euclid(ratio), gj.div_euclid(ratio));
    for (dx, dy) in [(-1i64, -1i64), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
        let (Status::Water(l) | Status::Ring(l) | Status::Bowl(l)) = status(hi + dx, hj + dy) else { continue };
        if let Ok(k) = lakes.lakes.binary_search_by_key(&l, |x| x.id) {
            let lake = &lakes.lakes[k];
            if lake.overflows && planet_generators::bake::lakes::spill_cell(lake.spill_id, h1_cells) == (hi, hj) {
                return None;
            }
        }
    }
    Some(sea_floor_height(sea_level_m))
}

/// The height of the sea floor over a sea level, in metres (GEN-210).
pub fn sea_floor_height(sea_level_m: f64) -> f64 {
    sea_level_m + RIM_ABOVE_LEVEL_M + f64::from(planet_generators::bake::tile::QUANT_STEP_M) / 2.0 + RIM_FLOOR_SLACK_M
}

/// The status of an H1 cell of a face for the mask: from the producer's sorted lists.
fn status_of(lakes: &Lakes, cell: Option<usize>) -> Status {
    let Some(c) = cell else { return Status::Dry };
    let c = c as u32;
    if let Ok(k) = lakes.water.binary_search_by_key(&c, |e| e.0) {
        Status::Water(lakes.lakes[lakes.water[k].1 as usize].id)
    } else if let Ok(k) = lakes.ring.binary_search_by_key(&c, |e| e.0) {
        Status::Ring(lakes.lakes[lakes.ring[k].1 as usize].id)
    } else if let Ok(k) = lakes.bowl.binary_search_by_key(&c, |e| e.0) {
        Status::Bowl(lakes.lakes[lakes.bowl[k].1 as usize].id)
    } else {
        Status::Dry
    }
}

/// What the K7 stage of one tile leaves for the mask stage and the record: the core's change (before the 0.25 m rounding), K7's stats and whether a lake touches the tile.
struct KTile {
    change: Vec<f32>,
    stats: LTileStats,
    touches: bool,
    /// The depth deposited on the core in metres (K7's, GEN-208): the channel record's deposit plane.
    deposited: Vec<f32>,
    /// The core cells a floor raised and the change they had before it (K7's `raised`, GEN-214), ascending by cell.
    raised: Vec<(u32, f32)>,
    /// The core cells K7 holds fixed (channel cells), ascending (GEN-219).
    channel: Vec<u32>,
}

/// The geometry of a tile's window: the local cell of its corner, the window, tile and halo sides, the local cells to an H1 cell.
fn window_of(b: &LBake, id: PassTile) -> (i64, i64, usize, usize, usize, i64) {
    let g = &b.spec.grid;
    let (w, t, h) = (g.window(), g.tile, g.halo);
    ((i64::from(id.ti) * t as i64) - h as i64, (i64::from(id.tj) * t as i64) - h as i64, w, t, h, (g.cells / b.h1_cells) as i64)
}

/// Whether a lake touches the tile: some H1 cell of its window (or of the ring of cells round it, which a floor reads) is water, ring or bowl. A tile no lake touches takes the empty section without the mask.
fn touches_lake(b: &LBake, id: PassTile) -> bool {
    let (i0, j0, w, _, _, ratio) = window_of(b, id);
    let status = |i: i64, j: i64| status_of(b.lakes, (b.h1_cell)(id.face.0, i, j));
    ((i0 - 1).div_euclid(ratio)..=(i0 + w as i64).div_euclid(ratio))
        .any(|i| ((j0 - 1).div_euclid(ratio)..=(j0 + w as i64).div_euclid(ratio)).any(|j| status(i, j) != Status::Dry))
}

/// The K7 stage of one tile (GEN-206, GEN-210): the floors and the pass; the mask is made from the stored surface of all the tiles, in [`mask_stage`].
fn k7_stage(b: &LBake, id: PassTile) -> Result<KTile, String> {
    let g = &b.spec.grid;
    let (i0, j0, w, _, h, ratio) = window_of(b, id);
    let channels = b.feed.channels_near(id.face, i0, j0, w as i64);
    if channels.iter().any(|c| c.q_unit != planet_generators::bake::k7::QUnit::Discharge) {
        return Err(format!("tile {}/{}/{}: a channel carries Q_w as an area, not a discharge in m3/s (D33)", id.face.0, id.ti, id.tj));
    }
    if b.holes != (h >= water_mask::HOLE_HALO_CELLS) {
        return Err(format!(
            "tile {}/{}/{}: the halo is {h} cells and the holes of the bowl are {} (GEN-209: on with a halo of {} cells or more, off with a shorter one)",
            id.face.0,
            id.ti,
            id.tj,
            if b.holes { "on" } else { "off" },
            water_mask::HOLE_HALO_CELLS
        ));
    }
    let status = |i: i64, j: i64| status_of(b.lakes, (b.h1_cell)(id.face.0, i, j));
    let touches = touches_lake(b, id);
    let floor =
        |gi: i64, gj: i64| if touches && b.rim_floors { rim_floor(b.lakes, ratio, b.h1_cells as i64, &status, gi, gj) } else { None };
    // GEN-210: with the floors on, a land cell in no zone ends above the sea (a tile no lake touches: every cell).
    let sea = |gi: i64, gj: i64| {
        if !b.rim_floors {
            None
        } else if touches {
            sea_floor(b.lakes, b.spec.k7.pass2.sea_level, ratio, b.h1_cells as i64, &status, gi, gj)
        } else {
            Some(sea_floor_height(b.spec.k7.pass2.sea_level))
        }
    };
    let r = k7_tile_floored_sea(g, id, b.base, b.regional, &channels, &b.spec.k7, b.threads, &floor, &sea);
    let last = &r.pits.last().expect("K7 reports the pits after the whole pass").1;
    let stats = LTileStats {
        land_cells: last.land_cells as u64,
        burned_cells: r.burned as u64,
        pit_cells: last.pit_cells as u64,
        pit_p50_m: last.p50_m,
        pit_p99_m: last.p99_m,
        pit_max_m: last.max_m,
    };
    Ok(KTile { change: r.change, stats, touches, deposited: r.deposited, raised: r.raised, channel: r.channel })
}

/// A lake's bed cells of the bake (GEN-214): the face, the cell and the lake's id.
type Beds = BTreeMap<(u8, i64, i64), u64>;

/// A change as the record stores it: rounded to the 0.25 m step.
fn stored_one(v: f32) -> f32 {
    dequantise(&quantise(&[v]))[0]
}

/// The bed stage (GEN-214): the lakes' beds over the stored pre-floor surface of the whole cell set, and the beds' cells given K7's own value back where a floor raised them (the core, as the record stores it, and the
/// change). With `holes` off (a layout whose halo is under [`water_mask::HOLE_HALO_CELLS`]) there are no beds.
fn bed_stage(b: &LBake, ids: &[PassTile], ktiles: &mut [KTile], cores: &mut Cores, eff: &Eff) -> Beds {
    let mut out = Beds::new();
    if !b.holes {
        return out;
    }
    let g = &b.spec.grid;
    let (t, n) = (g.tile, g.cells as i64);
    let ratio = (g.cells / b.h1_cells) as i64;
    let sea = b.spec.k7.pass2.sea_level;
    // GEN-219: a lake's level is its effective level, and the sill bounds the flood: the spill guard of GEN-214 is gone.
    let level = |lid: u64| eff.level_of(b, lid);
    let spill = |_: u64| None;
    let index: BTreeMap<(u8, u32, u32), usize> = ids.iter().enumerate().map(|(k, i)| ((i.face.0, i.ti, i.tj), k)).collect();
    let faces: BTreeSet<u8> = ids.iter().map(|i| i.face.0).collect();
    for face in faces {
        let status = |i: i64, j: i64| eff.live(status_of(b.lakes, (b.h1_cell)(face, i, j)));
        let mut seeds: Vec<((i64, i64), u64)> = Vec::new();
        for (id, kt) in ids.iter().zip(ktiles.iter()) {
            if id.face.0 != face || !kt.touches {
                continue;
            }
            let core = &cores[&(face, id.ti, id.tj)];
            for (p, &change) in core.iter().enumerate().take(t * t) {
                let (gi, gj) = (i64::from(id.ti) * t as i64 + (p % t) as i64, i64::from(id.tj) * t as i64 + (p / t) as i64);
                if let Status::Water(l) | Status::Ring(l) | Status::Bowl(l) = status(gi.div_euclid(ratio), gj.div_euclid(ratio)) {
                    if (b.base)(g.direction(Face(face), gi, gj)) + f64::from(change) < level(l) && !eff.excluded.contains(&(face, gi, gj)) {
                        seeds.push(((gi, gj), l));
                    }
                }
            }
        }
        if seeds.is_empty() {
            continue;
        }
        let height = |i: i64, j: i64| -> Option<f64> {
            let (ti, tj) = ((i / t as i64) as u32, (j / t as i64) as u32);
            let k = *index.get(&(face, ti, tj))?;
            let p = (j as usize % t) * t + i as usize % t;
            let pre = match ktiles[k].raised.binary_search_by_key(&(p as u32), |r| r.0) {
                Ok(r) => stored_one(ktiles[k].raised[r].1),
                Err(_) => cores[&(face, ti, tj)][p],
            };
            Some((b.base)(g.direction(Face(face), i, j)) + f64::from(pre))
        };
        let land = |i: i64, j: i64| (b.base)(g.direction(Face(face), i, j)) > sea;
        let zone = |i: i64, j: i64| match status(i.div_euclid(ratio), j.div_euclid(ratio)) {
            Status::Water(l) | Status::Ring(l) | Status::Bowl(l) => Some(l),
            Status::Dry => None,
        };
        let field = BedField { n, height: &height, land: &land, zone: &zone, level: &level, spill: &spill, ratio };
        for (cell, l) in lake_beds(&field, &seeds) {
            out.insert((face, cell.0, cell.1), l);
        }
    }
    // A bed cell a floor raised is K7's own again (GEN-206, GEN-210).
    for &(face, i, j) in out.keys() {
        let (ti, tj) = ((i / t as i64) as u32, (j / t as i64) as u32);
        let Some(&k) = index.get(&(face, ti, tj)) else { continue };
        let p = (j as usize % t) * t + i as usize % t;
        if let Ok(r) = ktiles[k].raised.binary_search_by_key(&(p as u32), |r| r.0) {
            let pre = ktiles[k].raised[r].1;
            ktiles[k].change[p] = pre;
            if let Some(core) = cores.get_mut(&(face, ti, tj)) {
                core[p] = stored_one(pre);
            }
        }
    }
    out
}

/// The effective levels of the lakes of the bake (GEN-219): see [`planet_generators::bake::lake_level`]. A lake not in `level` and not `dropped` keeps its H1 level (it has no seed, or `holes` is off).
#[derive(Default)]
struct Eff {
    level: BTreeMap<u64, f64>,
    dropped: BTreeSet<u64>,
    /// Seeds (face, cell) that lie in a part of their lake's region that drains: not water.
    excluded: HashSet<(u8, i64, i64)>,
    /// Lakes whose effective level is under their H1 level.
    lowered: usize,
}

impl Eff {
    /// The level of lake `lid` the bake works with: the effective one, the H1 level when the stage left it alone, minus infinity for a dropped lake.
    fn level_of(&self, b: &LBake, lid: u64) -> f64 {
        if self.dropped.contains(&lid) {
            return f64::NEG_INFINITY;
        }
        if let Some(&e) = self.level.get(&lid) {
            return e;
        }
        match b.lakes.lakes.binary_search_by_key(&lid, |l| l.id) {
            Ok(k) => b.lakes.lakes[k].level_m,
            Err(_) => f64::NEG_INFINITY,
        }
    }

    /// The zone status with the dropped lakes' zones dry.
    fn live(&self, s: Status) -> Status {
        match s {
            Status::Water(l) | Status::Ring(l) | Status::Bowl(l) if self.dropped.contains(&l) => Status::Dry,
            s => s,
        }
    }

    /// The lakes as the commit stores them: the effective level, and a dropped lake dry at its floor (a playa: no water surface).
    fn lakes(&self, b: &LBake) -> Vec<Lake> {
        b.lakes
            .lakes
            .iter()
            .cloned()
            .map(|mut l| {
                if self.dropped.contains(&l.id) {
                    l.wet = false;
                    l.level_m = l.floor_m;
                    l.area_m2 = 0.0;
                } else if let Some(&e) = self.level.get(&l.id) {
                    l.level_m = e;
                }
                l
            })
            .collect()
    }
}

/// The pre-floor stored surface `B + L` of a cell of the set: a cell a floor raised gives its change before the floor (the 0.25 m of the record), `None` for a cell of no baked tile.
fn pre_height(
    b: &LBake,
    face: u8,
    index: &BTreeMap<(u8, u32, u32), usize>,
    ktiles: &[KTile],
    cores: &Cores,
    i: i64,
    j: i64,
) -> Option<f64> {
    let g = &b.spec.grid;
    let t = g.tile;
    let (ti, tj) = ((i / t as i64) as u32, (j / t as i64) as u32);
    let k = *index.get(&(face, ti, tj))?;
    let p = (j as usize % t) * t + i as usize % t;
    let pre = match ktiles[k].raised.binary_search_by_key(&(p as u32), |r| r.0) {
        Ok(r) => stored_one(ktiles[k].raised[r].1),
        Err(_) => cores[&(face, ti, tj)][p],
    };
    Some((b.base)(g.direction(Face(face), i, j)) + f64::from(pre))
}

/// The level stage (GEN-219): the effective level of every lake over the pre-floor stored surface of the whole cell set. With `holes` off (no beds) the lakes keep their H1 levels.
fn level_stage(b: &LBake, ids: &[PassTile], ktiles: &[KTile], cores: &Cores) -> Eff {
    let mut eff = Eff::default();
    if !b.holes {
        return eff;
    }
    let g = &b.spec.grid;
    let (t, n) = (g.tile, g.cells as i64);
    let ratio = (g.cells / b.h1_cells) as i64;
    let sea = b.spec.k7.pass2.sea_level;
    let index: BTreeMap<(u8, u32, u32), usize> = ids.iter().enumerate().map(|(k, i)| ((i.face.0, i.ti, i.tj), k)).collect();
    let faces: BTreeSet<u8> = ids.iter().map(|i| i.face.0).collect();
    let lakes: Vec<LakeLevel> = b.lakes.lakes.iter().map(|l| LakeLevel { id: l.id, level: l.level_m }).collect();
    let level_of = |lid: u64| match b.lakes.lakes.binary_search_by_key(&lid, |l| l.id) {
        Ok(k) => b.lakes.lakes[k].level_m,
        Err(_) => f64::NEG_INFINITY,
    };
    for face in faces {
        let status = |i: i64, j: i64| status_of(b.lakes, (b.h1_cell)(face, i, j));
        let height = |i: i64, j: i64| pre_height(b, face, &index, ktiles, cores, i, j);
        let zone = |i: i64, j: i64| match status(i.div_euclid(ratio), j.div_euclid(ratio)) {
            Status::Water(l) | Status::Ring(l) | Status::Bowl(l) => Some(l),
            Status::Dry => None,
        };
        let land = |i: i64, j: i64| (b.base)(g.direction(Face(face), i, j)) > sea;
        let mut seeds: Vec<((i64, i64), u64)> = Vec::new();
        for (id, kt) in ids.iter().zip(ktiles.iter()) {
            if id.face.0 != face || !kt.touches {
                continue;
            }
            for p in 0..t * t {
                let (gi, gj) = (i64::from(id.ti) * t as i64 + (p % t) as i64, i64::from(id.tj) * t as i64 + (p / t) as i64);
                if let Some(l) = zone(gi, gj) {
                    if height(gi, gj).is_some_and(|z| z < level_of(l)) {
                        seeds.push(((gi, gj), l));
                    }
                }
            }
        }
        if seeds.is_empty() {
            continue;
        }
        let field = LevelField { n, height: &height, land: &land, zone: &zone, sea_level: sea };
        let r = lake_levels(&field, &lakes, &seeds, sea_floor_height(sea));
        // a lake has one face; were one to have seeds on two, the lower level wins and a drop on either face drops it (deterministic: the faces ascend)
        for (l, e) in r.level {
            eff.level.entry(l).and_modify(|o| *o = o.min(e)).or_insert(e);
        }
        eff.dropped.extend(r.dropped);
        eff.excluded.extend(r.excluded.into_iter().map(|(i, j)| (face, i, j)));
    }
    eff.lowered = eff.level.iter().filter(|(l, e)| level_of(**l) > **e).count();
    if std::env::var_os("PLANET_LAKE_LEVELS_LOG").is_some() {
        eprintln!(
            "lake levels (GEN-219): {} lakes keep a level, {} lowered, {} dropped, {} seeds excluded",
            eff.level.len(),
            eff.lowered,
            eff.dropped.len(),
            eff.excluded.len()
        );
    }
    eff
}

/// The floors of pass one with the effective levels (GEN-219): a floor of the H1 level only ever goes down with a lower level, so the cells a floor raised (K7's `raised`) are given their pre-floor value back
/// or raised to the lower floor; the cells of a dropped lake's zone, which no floor touched, get the sea floor like any land cell in no zone.
fn refloor(b: &LBake, ids: &[PassTile], ktiles: &mut [KTile], cores: &mut Cores, eff: &Eff) {
    if !b.rim_floors || (eff.dropped.is_empty() && eff.lowered == 0) {
        return;
    }
    let g = &b.spec.grid;
    let t = g.tile;
    let ratio = (g.cells / b.h1_cells) as i64;
    let sea = b.spec.k7.pass2.sea_level;
    let mut lakes = b.lakes.clone();
    lakes.lakes = eff.lakes(b);
    // the spill H1 cells of the dropped lakes that overflowed (the rim and sea floors leave a standing lake's spill cell alone, GEN-206, GEN-210)
    let dropped_spills: HashSet<(i64, i64)> = b
        .lakes
        .lakes
        .iter()
        .filter(|l| l.overflows && eff.dropped.contains(&l.id))
        .map(|l| planet_generators::bake::lakes::spill_cell(l.spill_id, b.h1_cells as i64))
        .collect();
    for (id, kt) in ids.iter().zip(ktiles.iter_mut()) {
        if !kt.touches {
            continue;
        }
        let status = |i: i64, j: i64| eff.live(status_of(b.lakes, (b.h1_cell)(id.face.0, i, j)));
        let floor_at = |gi: i64, gj: i64| -> Option<f64> {
            let rim = rim_floor(&lakes, ratio, b.h1_cells as i64, &status, gi, gj);
            let sf = if (b.base)(g.direction(id.face, gi, gj)) > sea {
                sea_floor(&lakes, sea, ratio, b.h1_cells as i64, &status, gi, gj)
            } else {
                None
            };
            match (rim, sf) {
                (Some(a), Some(c)) => Some(a.max(c)),
                (a, c) => a.or(c),
            }
        };
        let (i0, j0) = (i64::from(id.ti) * t as i64, i64::from(id.tj) * t as i64);
        let core = cores.get_mut(&(id.face.0, id.ti, id.tj)).expect("the core of a tile of the set");
        // the cells a floor raised
        for &(p, pre) in &kt.raised {
            let p = p as usize;
            let (gi, gj) = (i0 + (p % t) as i64, j0 + (p / t) as i64);
            let bb = (b.base)(g.direction(id.face, gi, gj));
            let change = match floor_at(gi, gj) {
                Some(f) if bb + f64::from(stored_one(pre)) < f => (f - bb) as f32,
                _ => pre,
            };
            kt.change[p] = change;
            core[p] = stored_one(change);
        }
        // the zone cells of the dropped lakes and their spill H1 cells (which no floor touched while the lake stood); a channel cell keeps the burn's cut
        if !eff.dropped.is_empty() {
            for (p, c) in core.iter_mut().enumerate().take(t * t) {
                let (gi, gj) = (i0 + (p % t) as i64, j0 + (p / t) as i64);
                let h1 = (gi.div_euclid(ratio), gj.div_euclid(ratio));
                let was_zone = matches!(status_of(b.lakes, (b.h1_cell)(id.face.0, h1.0, h1.1)), Status::Water(l) | Status::Ring(l) | Status::Bowl(l) if eff.dropped.contains(&l));
                if !(was_zone || dropped_spills.contains(&h1)) || kt.channel.binary_search(&(p as u32)).is_ok() {
                    continue;
                }
                let bb = (b.base)(g.direction(id.face, gi, gj));
                if let Some(f) = floor_at(gi, gj) {
                    if bb + f64::from(*c) < f {
                        kt.change[p] = (f - bb) as f32;
                        *c = stored_one(kt.change[p]);
                    }
                }
            }
        }
    }
}

/// The stored cores of the tiles (the change as the record stores it: f32 metres on the 0.25 m grid), by face and tile.
type Cores = BTreeMap<(u8, u32, u32), Vec<f32>>;

/// The surface `B + L` of a tile's window as the records store it: a cell in the core of a baked tile is that tile's stored value, whichever tile's window holds it; a cell of no baked tile (past the face's edge, or of
/// a tile outside the bake) has no height (NaN), so the flood and the pockets of the mask read the same surface in every tile (CON-30) and the census reads the same on the stored data.
fn stored_window(b: &LBake, id: PassTile, cores: &Cores) -> Vec<f64> {
    let g = &b.spec.grid;
    let (i0, j0, w, t, _, _) = window_of(b, id);
    let n = g.cells as i64;
    (0..w * w)
        .map(|k| {
            let (gi, gj) = (i0 + (k % w) as i64, j0 + (k / w) as i64);
            if gi < 0 || gj < 0 || gi >= n || gj >= n {
                return f64::NAN;
            }
            let (ti, tj) = ((gi / t as i64) as u32, (gj / t as i64) as u32);
            match cores.get(&(id.face.0, ti, tj)) {
                Some(core) => (b.base)(g.direction(id.face, gi, gj)) + f64::from(core[(gj as usize % t) * t + gi as usize % t]),
                None => f64::NAN,
            }
        })
        .collect()
}

/// The surface `B + L` of a tile's core as the record stores it, row-major `t x t`: the heights the fill plane reads (GEN-213).
fn stored_core(b: &LBake, id: PassTile, cores: &Cores) -> Result<Vec<f64>, String> {
    let g = &b.spec.grid;
    let t = g.tile;
    let core = cores.get(&(id.face.0, id.ti, id.tj)).ok_or_else(|| format!("no stored core for tile {}/{}/{}", id.face.0, id.ti, id.tj))?;
    let (gi0, gj0) = (i64::from(id.ti) * t as i64, i64::from(id.tj) * t as i64);
    Ok((0..t * t).map(|p| (b.base)(g.direction(id.face, gi0 + (p % t) as i64, gj0 + (p / t) as i64)) + f64::from(core[p])).collect())
}

/// The record of one tile: its K7 core and the mask on `B + L` as stored, `l_tile_record`, and the cells a lake holds (water or bowl: `t x t`, empty when no lake touches the tile), which the fill plane leaves unfilled (GEN-213).
fn mask_stage(
    b: &LBake,
    id: PassTile,
    k: &KTile,
    cores: &Cores,
    beds: &Beds,
    eff: &Eff,
) -> Result<(crate::pack::Record, Vec<bool>), String> {
    let (i0, j0, w, t, h, ratio) = window_of(b, id);
    let status = |i: i64, j: i64| eff.live(status_of(b.lakes, (b.h1_cell)(id.face.0, i, j)));
    let mut lake_cells = Vec::new();
    // The beds' labels over the window (GEN-214); none when no bed lies in it.
    let bed_win: Vec<u64> = if beds.is_empty() {
        Vec::new()
    } else {
        let v: Vec<u64> = (0..w * w)
            .map(|c| beds.get(&(id.face.0, i0 + (c % w) as i64, j0 + (c / w) as i64)).copied().unwrap_or(water_mask::NO_LAKE))
            .collect();
        if v.iter().all(|&l| l == water_mask::NO_LAKE) {
            Vec::new()
        } else {
            v
        }
    };
    let water = if k.touches || !bed_win.is_empty() {
        let zl = stored_window(b, id, cores);
        let level = |lid: u64| eff.level_of(b, lid);
        let win = Window { zl: &zl, w, origin: (i0, j0), ratio };
        let dry = |i: i64, j: i64| eff.excluded.contains(&(id.face.0, i, j));
        let labels = water_mask::lake_mask_beds(&win, h, t, &status, &level, &bed_win, &dry);
        let bowl = water_mask::lake_bowl_beds(&win, h, t, &status, &level, &bed_win, b.holes);
        lake_cells = (0..t * t).map(|p| labels[p] != water_mask::NO_LAKE || bowl[p] != water_mask::NO_LAKE).collect();
        water_mask::encode_with_bowl(&labels, &bowl, t).map_err(|e| format!("tile {}/{}/{}: {e}", id.face.0, id.ti, id.tj))?
    } else {
        Vec::new()
    };
    let record = l_tile_record(b.world, b.res, &written_spec(b), id, &k.change, &k.stats, &water).map_err(|e| e.to_string())?;
    Ok((record, lake_cells))
}

/// The regional codes of a bake window that a tile's channel record takes its drainage area and moisture planes from (GEN-208): the codes of the regional (H1) cells of the window, row-major `w x h`, whose first cell is
/// the face's regional cell `origin`. A tile whose block of regional cells is not inside the window is refused.
#[derive(Clone, Copy, Debug)]
pub struct RegionalCodes<'a> {
    pub face: Face,
    /// Local cells to a regional cell.
    pub ratio: usize,
    pub origin: (i64, i64),
    pub w: usize,
    pub h: usize,
    pub area: &'a [u8],
    pub moisture: &'a [u8],
}

/// The channel record of tile `id`: the deposit plane from K7's deposited depth (GEN-111's code) and the tile's block of the regional codes.
fn channels_record(
    b: &LBake,
    codes: &RegionalCodes,
    id: PassTile,
    deposited: &[f32],
    fill: Vec<u16>,
) -> Result<crate::pack::Record, String> {
    let (t, r) = (b.spec.grid.tile, codes.ratio);
    if r == 0 || !t.is_multiple_of(r) || codes.area.len() != codes.w * codes.h || codes.moisture.len() != codes.w * codes.h {
        return Err(format!("the regional codes are not a {} x {} window of {r}-cell blocks of a tile of {t} cells", codes.w, codes.h));
    }
    if id.face != codes.face {
        return Err(format!("tile {}/{}/{} is not on the face {} of the regional codes", id.face.0, id.ti, id.tj, codes.face.0));
    }
    let hc = t / r;
    let (gi0, gj0) = ((id.ti as usize * t / r) as i64 - codes.origin.0, (id.tj as usize * t / r) as i64 - codes.origin.1);
    if gi0 < 0 || gj0 < 0 || gi0 as usize + hc > codes.w || gj0 as usize + hc > codes.h {
        return Err(format!(
            "tile {}/{}/{}: its {hc} x {hc} regional cells are not inside the window of the regional codes",
            id.face.0, id.ti, id.tj
        ));
    }
    let block = |plane: &[u8]| -> Vec<u8> {
        let mut out = Vec::with_capacity(hc * hc);
        for j in 0..hc {
            let row = (gj0 as usize + j) * codes.w + gi0 as usize;
            out.extend_from_slice(&plane[row..row + hc]);
        }
        out
    };
    let deposit: Vec<u8> = deposited.iter().map(|&d| planet_generators::bake::tile::depth_code(f64::from(d))).collect();
    let channels = TileChannels { ratio: r as u32, deposit, area: block(codes.area), moisture: block(codes.moisture), fill };
    tile_channels_record(b.world, b.res, &written_spec(b), id, &channels).map_err(|e| e.to_string())
}

/// Bakes `tiles` into the store in `dir` and commits them: the basin tables of the six faces, the L tile records with their water sections, then the commit record, written last. A refusal or a failure
/// before the commit leaves the previous commit current (the records appended so far are content-keyed and are read only through a commit that names them).
pub fn bake_l(dir: &Path, b: &LBake, tiles: &[PassTile]) -> Result<Commit, String> {
    bake_l_progress(dir, b, tiles, &mut |_, _| {})
}

/// [`bake_l`], calling `progress(done, total)` before the first L tile and after each K7 tile (the tiles are baked in order; a caller paces its own output; the masks and the records are made after the last report).
/// The masks read the stored cores of the neighbouring tiles (GEN-209): `tiles` is the commit's whole tile set, and a tile of the face that is not in it has no height.
pub fn bake_l_progress(dir: &Path, b: &LBake, tiles: &[PassTile], progress: &mut dyn FnMut(usize, usize)) -> Result<Commit, String> {
    bake_l_channels_progress(dir, b, tiles, None, progress)
}

/// [`bake_l_progress`] that also writes each tile's channel record (GEN-208, STRM-088) from `codes` and K7's deposited depth, and names them in the commit. With `None` the commit is the one [`bake_l_progress`] wrote before channels.
pub fn bake_l_channels_progress(
    dir: &Path,
    b: &LBake,
    tiles: &[PassTile],
    codes: Option<&RegionalCodes>,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<Commit, String> {
    if !b.feed.q_is_discharge() {
        return Err("the channel feed carries Q_w as an area, not a discharge in m3/s: the width law needs metres (D33); run the hydrology with runoff".into());
    }
    let g = &b.spec.grid;
    if g.halo < usize::from(RING_STEPS) {
        return Err(format!("the halo is {} cells, the bowl's shore needs at least {RING_STEPS}", g.halo));
    }
    if b.h1_cells == 0 || !g.cells.is_multiple_of(b.h1_cells) {
        return Err(format!("{} local cells a face edge are not a whole number of the {} H1 cells", g.cells, b.h1_cells));
    }
    if g.cells / b.h1_cells > usize::from(RING_STEPS) {
        return Err(format!(
            "{} local cells to an H1 cell: the bowl's shore reaches {RING_STEPS} cells, one H1 cell at most",
            g.cells / b.h1_cells
        ));
    }
    if b.lakes.lakes.iter().any(|l| l.id == water_mask::NO_LAKE) {
        return Err("a lake has the id u64::MAX, the dry label of the mask".into());
    }
    if !b.lakes.water.windows(2).all(|w| w[0].0 < w[1].0) || !b.lakes.ring.windows(2).all(|w| w[0].0 < w[1].0) {
        return Err("the producer's water and ring lists are not sorted with one lake a cell".into());
    }
    if b.lakes.ring.iter().any(|r| b.lakes.water.binary_search_by_key(&r.0, |e| e.0).is_ok()) {
        return Err("a cell is in the producer's water list and in its ring list".into());
    }
    if !b.lakes.bowl.windows(2).all(|w| w[0].0 < w[1].0) {
        return Err("the producer's bowl list is not sorted with one lake a cell".into());
    }
    if b.lakes
        .bowl
        .iter()
        .any(|c| b.lakes.water.binary_search_by_key(&c.0, |e| e.0).is_ok() || b.lakes.ring.binary_search_by_key(&c.0, |e| e.0).is_ok())
    {
        return Err("a cell is in the producer's bowl list and in its water or ring list".into());
    }
    let mut ids: Vec<PassTile> = tiles.to_vec();
    ids.sort_unstable_by_key(|t| (t.face.0, t.ti, t.tj));
    ids.dedup();
    let mut writer = PackWriter::open(dir, b.world.params(), DEFAULT_MAX_PACK_BYTES).map_err(|e| e.to_string())?;
    let mut keys = BTreeMap::new();
    let mut channel_keys = BTreeMap::new();
    let total = ids.len();
    progress(0, total);
    // K7 over every tile first: the mask of a tile reads the stored surface of its neighbours (GEN-209), so a tile's bowl is a function of the stored data and not of its own window's K7. The stored cores of
    // the tiles are held (K7's change and the stored core: 8 bytes a cell) until the records are written.
    let mut ktiles: Vec<KTile> = Vec::with_capacity(total);
    let mut cores: Cores = BTreeMap::new();
    for (k, id) in ids.iter().enumerate() {
        let kt = k7_stage(b, *id)?;
        cores.insert((id.face.0, id.ti, id.tj), dequantise(&quantise(&kt.change)));
        ktiles.push(kt);
        progress(k + 1, total);
    }
    // GEN-214: the lakes' beds over the stored pre-floor surface of the whole set, before any mask: a bed cell is K7's own value, and every mask reads the stored surface with the beds in it.
    // GEN-219: the effective levels over the pre-floor stored surface of the set, the floors of pass one corrected for them, then the beds; the basin tables are written with the effective levels.
    let eff = level_stage(b, &ids, &ktiles, &cores);
    refloor(b, &ids, &mut ktiles, &mut cores, &eff);
    let beds = bed_stage(b, &ids, &mut ktiles, &mut cores, &eff);
    let mut tables = [CacheKey::NONE; 6];
    for (f, r) in basin_table_records(b.world, b.res, &written_basin(b), &eff.lakes(b), b.face_of).iter().enumerate() {
        tables[f] = r.key;
        writer.append(r).map_err(|e| e.to_string())?;
    }
    let mut lake_cells: BTreeMap<(u8, u32, u32), Vec<bool>> = BTreeMap::new();
    for (id, kt) in ids.iter().zip(&ktiles) {
        let (r, lake) = mask_stage(b, *id, kt, &cores, &beds, &eff)?;
        keys.insert((id.face.0, id.ti, id.tj), r.key);
        writer.append(&r).map_err(|e| e.to_string())?;
        lake_cells.insert((id.face.0, id.ti, id.tj), lake);
    }
    if let Some(codes) = codes {
        // GEN-213: the fill plane over the stored surfaces of the run's tiles, the lakes' cells excluded; a tile outside the run is sea.
        let mut heights = BTreeMap::new();
        for id in &ids {
            heights.insert((id.face.0, id.ti, id.tj), stored_core(b, *id, &cores)?);
        }
        let (mut fills, _report) = crate::region_fill::fill_planes(g, &ids, &heights, &lake_cells, b.spec.k7.pass2.sea_level, b.threads)?;
        drop(heights);
        for (id, kt) in ids.iter().zip(&ktiles) {
            let fill = fills
                .remove(&(id.face.0, id.ti, id.tj))
                .ok_or_else(|| format!("no fill plane for tile {}/{}/{}", id.face.0, id.ti, id.tj))?;
            // The layer refuses a tile whose filled change leaves its range (STRM-083): refused here, naming the tile, and not at the first read.
            let core = &cores[&(id.face.0, id.ti, id.tj)];
            let (lo, hi) = crate::l_layer::l_change_range();
            for (p, (&c, &f)) in core.iter().zip(&fill).enumerate() {
                let v = f64::from(c) + planet_generators::bake::face::fill_m(f);
                if v < lo || v > hi {
                    return Err(format!(
                        "tile {}/{}/{} cell {p}: the change {c} m plus the fill {} m is outside the layer's range [{lo}, {hi}] m",
                        id.face.0,
                        id.ti,
                        id.tj,
                        planet_generators::bake::face::fill_m(f)
                    ));
                }
            }
            let c = channels_record(b, codes, *id, &kt.deposited, fill)?;
            channel_keys.insert((id.face.0, id.ti, id.tj), c.key);
            writer.append(&c).map_err(|e| e.to_string())?;
        }
    }
    let (mut graph_keys, mut graph_cells) = (BTreeMap::new(), 0u32);
    if let Some(gi) = &b.graph {
        if gi.graph.q_unit != planet_generators::bake::hydro::QUnit::Discharge {
            return Err("the channel graph carries Q_w as an area, not a discharge in m3/s (D33)".into());
        }
        if gi.spec.h1_cells as usize != b.h1_cells || gi.spec.basin != b.basin || gi.spec.h1_cells % gi.spec.basin.tiles_per_edge != 0 {
            return Err(format!(
                "the graph was made for {} H1 cells a face edge with {} blocks, the bake has {} H1 cells and {} blocks (or the specs differ, or the cells do not divide)",
                gi.spec.h1_cells, gi.spec.basin.tiles_per_edge, b.h1_cells, b.basin.tiles_per_edge
            ));
        }
        let need = gi.spec.required_margin(b.spec.grid.halo as u32);
        if need > gi.spec.h1_per_block() {
            return Err(format!("the tile halo of {} local cells needs a margin of {need} H1 cells, more than the block side of {} H1 cells (a larger tile or a smaller halo)", b.spec.grid.halo, gi.spec.h1_per_block()));
        }
        if gi.spec.margin_h1 < need {
            return Err(format!("the graph reaches {} H1 cells beyond its blocks, the tile halo of {} local cells needs {need} (GEN-169: the profile reads a halo upstream)", gi.spec.margin_h1, b.spec.grid.halo));
        }
        graph_cells = gi.spec.h1_cells;
        for r in graph_block_records(b.world, b.res, &gi.spec, gi.graph, gi.segment_ids, gi.grid, gi.cell_xy) {
            let (face, bi, bj) = crate::graph_store::block_of(&gi.spec, &r)?;
            graph_keys.insert((face, bi, bj), r.key);
            writer.append(&r).map_err(|e| e.to_string())?;
        }
    }
    writer.finish().map_err(|e| e.to_string())?;
    let commit = Commit::new(CommitSpec::of(&written_spec(b), b.res)?, tables, keys, graph_cells, graph_keys).with_channels(channel_keys);
    commit.write(dir)?;
    Ok(commit)
}
