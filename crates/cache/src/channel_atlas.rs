//! The slot of the fine-channel atlas (STRM-090): the plane's own cells of a node at levels 11 to 13, as the Rgba8Unorm texels the renderer's atlas holds. Pure data: the cells come from the reader of STRM-075
//! ([`crate::commit_channels::window_over`]), the codes are the atlas's, and the layout is the shader's (`textureLoad` of the cells' texels, each decoded to metres and mixed in metres, so the plane's own bilinear read is
//! the shader's).
//!
//! A slot is [`SLOT_W`] by [`SLOT_H`] texels: the node's `n + 2` by `n + 2` texels of cells with a one-cell border at the top left (texel `(i + 1, j + 1)` the cell `(i, j)` of the node), and below them, at row
//! [`SLOT_W`], the 5 by 5 texels of the parent's block quadrant of the node of the coarsest atlas level (texel `(i, j)` the value the block of the node's parent shows at its texel `(4 qx + i, 4 qy + j)`: the footprint means
//! through the block's own codes). A texel is R the deposit code (the stored code of GEN-111, `round(12 sqrt(m))`), G the fill code and B the erosion depth code (`round(255 sqrt(d / max))`, [`FILL_MAX_M`] and
//! [`EROSION_MAX_M`]), A 255 for a texel with a value and 0 for one without. A value above its scale clamps to code 255.

use crate::commit_channels::{cell_over, CommitChannels, Plane};

use planet_generators::bake::tile::depth_code;
pub use planet_generators::channel_atlas::{
    slot_word, sqrt_code, sqrt_decode, texel_metres, unpack_slot_word, EROSION_MAX_M, FILL_MAX_M, MAX_CELLS, MIP_INTERVALS, MIP_SIDE,
    SLOT_BYTES, SLOT_H, SLOT_W,
};

fn texel(deposit: Option<f64>, fill: Option<f64>, erosion: Option<f64>) -> [u8; 4] {
    match deposit {
        None => [0, 0, 0, 0],
        Some(d) => [depth_code(d), sqrt_code(fill.unwrap_or(0.0), FILL_MAX_M), sqrt_code(erosion.unwrap_or(0.0), EROSION_MAX_M), 255],
    }
}

/// The image of one node: `n + 2` squared texels of the plane's cells, and at level 11 the mip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtlasSlot {
    /// Cells on the node's edge.
    pub n: usize,
    /// `n + 2` by `n + 2` texels, row major.
    pub fine: Vec<[u8; 4]>,
    /// 5 by 5 texels of the parent's block quadrant, row major, for a node that carries it.
    pub mip: Option<Vec<[u8; 4]>>,
}

/// The value the block of `parent` shows at its texel `(a, b)` (GEN-126 at levels 10 and coarser): the mean of each plane over the `BOX_POINTS` squared points of the texel's footprint (`footprint_directions`, in `dirs` from
/// `parent`), read through the block's own codes (the soil code over 8 m for the deposit, the depth codes over 64 m for the fill and the erosion depth), as an atlas texel. `None` where no point has a value.
fn block_texel(readers: &[&CommitChannels], dirs: &[planet_core::Vec3], a: usize, b: usize) -> Result<[u8; 4], String> {
    use planet_generators::drivers::{decode_depth, decode_soil, encode_depth, encode_soil, DriverParams, BOX_POINTS};
    let per = BOX_POINTS * BOX_POINTS;
    let cell = &dirs[(b * 9 + a) * per..(b * 9 + a + 1) * per];
    let mean = |plane: Plane| -> Result<Option<f64>, String> {
        let (mut sum, mut n) = (0.0f64, 0u32);
        for d in cell {
            if let Some(v) = crate::commit_channels::read_over(readers, *d, plane)? {
                sum += v;
                n += 1;
            }
        }
        Ok((n > 0).then(|| sum / f64::from(n)))
    };
    let params = DriverParams::default();
    let Some(deposit) = mean(Plane::Deposit)? else { return Ok([0, 0, 0, 0]) };
    let soil = decode_soil(encode_soil(deposit, &params), &params);
    let fill = decode_depth(encode_depth(mean(Plane::Fill)?.unwrap_or(0.0)));
    let erosion = decode_depth(encode_depth(mean(Plane::Erosion)?.unwrap_or(0.0)));
    Ok(texel(Some(soil), Some(fill), Some(erosion)))
}

/// The slot of the node `tile` spanning `n` by `n` cells of the plane's grid, over `readers`: `Ok(None)` when none of its cells has a value (the node reads the blocks as before). `with_mip` asks for the parent's block
/// quadrant (the node of the coarsest atlas level, whose parent reads the block; it needs a parent). An `n` over [`MAX_CELLS`] or 0 is an error.
pub fn slot_of(readers: &[&CommitChannels], tile: planet_core::TileId, n: usize, with_mip: bool) -> Result<Option<AtlasSlot>, String> {
    if n == 0 || n > MAX_CELLS {
        return Err(format!("a node of {n} cells on an edge does not fit a slot (1 to {MAX_CELLS})"));
    }
    if with_mip && tile.parent().is_none() {
        return Err(format!("tile {tile:?} has no parent: it carries no block quadrant"));
    }
    if with_mip && tile.level() - 1 > planet_generators::drivers::BOX_MAX_LEVEL {
        return Err(format!("tile {tile:?}: its parent (level {}) reads a block of lattice points, not the footprint means the quadrant holds (levels up to {} do)", tile.level() - 1, planet_generators::drivers::BOX_MAX_LEVEL));
    }
    let Some(first) = readers.first() else { return Ok(None) };
    let (face, a0, b0) = (tile.face(), i64::from(tile.x()) * n as i64, i64::from(tile.y()) * n as i64);
    let m = first.plane_cells(Plane::Deposit) as i64;
    let clamp = |a: i64| a.clamp(0, m - 1);
    let at = |a: i64, b: i64| -> Result<[u8; 4], String> {
        let (a, b) = (clamp(a), clamp(b));
        Ok(texel(
            cell_over(readers, face, Plane::Deposit, a, b)?,
            cell_over(readers, face, Plane::Fill, a, b)?,
            cell_over(readers, face, Plane::Erosion, a, b)?,
        ))
    };
    let mut fine = Vec::with_capacity((n + 2) * (n + 2));
    let mut any = false;
    for j in 0..(n + 2) as i64 {
        for i in 0..(n + 2) as i64 {
            let t = at(a0 - 1 + i, b0 - 1 + j)?;
            any |= t[3] != 0;
            fine.push(t);
        }
    }
    if !any {
        return Ok(None);
    }
    let mip = if with_mip {
        let parent = tile.parent().ok_or_else(|| format!("tile {tile:?} has no parent: it carries no block quadrant"))?;
        let dirs = planet_generators::compact::footprint_directions(&planet_core::cube::TangentWarp, parent);
        let (qx, qy) = ((tile.x() & 1) as usize * MIP_INTERVALS, (tile.y() & 1) as usize * MIP_INTERVALS);
        let mut out = Vec::with_capacity(MIP_SIDE * MIP_SIDE);
        for j in 0..MIP_SIDE {
            for i in 0..MIP_SIDE {
                out.push(block_texel(readers, &dirs, qx + i, qy + j)?);
            }
        }
        Some(out)
    } else {
        None
    };
    Ok(Some(AtlasSlot { n, fine, mip }))
}

impl AtlasSlot {
    /// The slot's [`SLOT_W`] by [`SLOT_H`] texels as Rgba8 bytes, row major: the fine image at the top left, the mip below it, every other texel zero.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = vec![0u8; SLOT_BYTES];
        let mut put = |x: usize, y: usize, t: [u8; 4]| {
            let at = (y * SLOT_W + x) * 4;
            out[at..at + 4].copy_from_slice(&t);
        };
        let side = self.n + 2;
        for j in 0..side {
            for i in 0..side {
                put(i, j, self.fine[j * side + i]);
            }
        }
        if let Some(mip) = &self.mip {
            for j in 0..MIP_SIDE {
                for i in 0..MIP_SIDE {
                    put(i, SLOT_W + j, mip[j * MIP_SIDE + i]);
                }
            }
        }
        out
    }
}

/// The fewest and the most cells of the plane on the edge of a node that reads the atlas (STRM-090): the nodes whose edge spans 12 to 48 cells (levels 11 to 13 on the alpine commit: 48, 24 and 12); coarser nodes read the block
/// of GEN-126, finer ones the block at its lattice points.
pub const ATLAS_MIN_CELLS: usize = 12;
pub const ATLAS_MAX_CELLS: usize = MAX_CELLS;

/// The cells of the plane on the edge of a node of `level` when the plane has `plane_cells` on a face edge: `Some(n)` for a node that reads the atlas (an exact number of cells, 12 to 48), else `None`.
pub fn node_cells(plane_cells: usize, level: u8) -> Option<usize> {
    let tiles = 1usize.checked_shl(u32::from(level))?;
    plane_cells.is_multiple_of(tiles).then_some(plane_cells / tiles).filter(|n| (ATLAS_MIN_CELLS..=ATLAS_MAX_CELLS).contains(n))
}

/// Whether the node of `n` cells at `level` carries the parent's block quadrant: the coarsest atlas level (its parent reads the block, SPIKE-156 section 11), and only while the parent's block is a footprint mean
/// (levels up to `BOX_MAX_LEVEL`): on a commit whose cells put the coarsest atlas level lower down, the node has no quadrant and its handover has no blend.
pub fn has_mip(n: usize, level: u8) -> bool {
    n * 2 > ATLAS_MAX_CELLS && level >= 1 && level - 1 <= planet_generators::drivers::BOX_MAX_LEVEL
}

/// One node's entry of a frame's atlas plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtlasEntry {
    /// The caller's index of the node.
    pub node: u32,
    pub slot: u32,
    pub word: u32,
    /// The slot's texels when the slot is written this frame, else `None` (it holds the node's texels already).
    pub texels: Option<Vec<u8>>,
}

/// The slots of the atlas (STRM-090): a tile keeps its slot while it is drawn, the least recently drawn slot is taken for a new tile, and the texels of a slot are built once, on the CPU, from the readers of the commits.
pub struct AtlasSlots {
    capacity: u32,
    frame: u64,
    slots: std::collections::HashMap<planet_core::TileId, (u32, u64)>,
    free: Vec<u32>,
    /// Tiles whose cells hold no value (the node reads the blocks): not asked again.
    empty: std::collections::HashSet<planet_core::TileId>,
    /// The slots a frame builds at most (the build is on the frame's path: the rest come on the next frames).
    pub builds_per_frame: usize,
    error: Option<String>,
}

impl AtlasSlots {
    pub fn new(capacity: u32) -> AtlasSlots {
        AtlasSlots {
            capacity,
            frame: 0,
            slots: Default::default(),
            free: (0..capacity).rev().collect(),
            empty: Default::default(),
            builds_per_frame: 16,
            error: None,
        }
    }

    /// The first read error since the last call (a tile the store could not give), for the caller to report once; `None` when every tile was read.
    pub fn take_error(&mut self) -> Option<String> {
        self.error.take()
    }

    /// The slots in use.
    pub fn used(&self) -> usize {
        self.slots.len()
    }

    /// The atlas plan of a frame over `nodes` (index, tile), nearest first: an entry for each node that reads the atlas and has a slot, and the number of such nodes that got none because every slot is in use by the frame's
    /// own nodes. A new tile is built (at most `builds_per_frame` a frame; the others wait) from `readers`; a tile whose cells hold no value has no entry and is not asked again.
    pub fn plan(&mut self, readers: &[&CommitChannels], nodes: &[(u32, planet_core::TileId)]) -> Result<(Vec<AtlasEntry>, u32), String> {
        let Some(first) = readers.first() else { return Ok((Vec::new(), 0)) };
        self.frame += 1;
        let plane_cells = first.plane_cells(Plane::Deposit);
        let (mut entries, mut dropped, mut built) = (Vec::new(), 0u32, 0usize);
        // The nodes that already have a slot keep it, and are marked used before any slot is taken from the others.
        let wanted: Vec<(u32, planet_core::TileId, usize)> = nodes
            .iter()
            .filter_map(|&(node, tile)| node_cells(plane_cells, tile.level()).map(|n| (node, tile, n)))
            .filter(|(_, t, _)| !self.empty.contains(t))
            .collect();
        for (_, tile, _) in &wanted {
            if let Some(s) = self.slots.get_mut(tile) {
                s.1 = self.frame;
            }
        }
        for (node, tile, n) in wanted {
            if let Some(&(slot, _)) = self.slots.get(&tile) {
                entries.push(AtlasEntry { node, slot, word: slot_word(slot, n, has_mip(n, tile.level())), texels: None });
                continue;
            }
            if built >= self.builds_per_frame {
                continue;
            }
            // A slot first, then the build: a node that cannot get a slot is not built (the atlas full of this frame's own nodes costs no reads).
            let slot = match self.free.pop() {
                Some(s) => s,
                None => {
                    // The least recently drawn slot of a tile this frame does not draw.
                    let victim = self
                        .slots
                        .iter()
                        .filter(|(_, v)| v.1 < self.frame)
                        .min_by_key(|(t, v)| (v.1, t.face().0, t.level(), t.x(), t.y()))
                        .map(|(t, v)| (*t, v.0));
                    match victim {
                        Some((t, s)) => {
                            self.slots.remove(&t);
                            s
                        }
                        None => {
                            dropped += 1;
                            continue;
                        }
                    }
                }
            };
            let mip = has_mip(n, tile.level());
            let slot_image = match slot_of(readers, tile, n, mip) {
                Ok(Some(image)) => image,
                Ok(None) => {
                    // No value in its cells: the node reads the blocks, and the slot goes back.
                    self.empty.insert(tile);
                    self.free.push(slot);
                    continue;
                }
                Err(e) => {
                    // A tile the store cannot give is skipped (its node reads the blocks) and asked again next frame; the tiles built before it in this call keep their slots and their texels are in this call's entries, so
                    // no slot is registered that the renderer never received. The first error of the call is kept for the caller ([`AtlasSlots::take_error`]).
                    self.free.push(slot);
                    self.error.get_or_insert(e);
                    continue;
                }
            };
            built += 1;
            self.slots.insert(tile, (slot, self.frame));
            entries.push(AtlasEntry { node, slot, word: slot_word(slot, n, mip), texels: Some(slot_image.to_bytes()) });
        }
        debug_assert!(self.slots.len() as u32 <= self.capacity);
        Ok((entries, dropped))
    }
}
