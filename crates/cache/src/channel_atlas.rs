//! The slot of the fine-channel atlas (STRM-090): the plane's own cells of a node at levels 11 to 13, as the Rgba8Unorm texels the renderer's atlas holds. Pure data: the cells come from the reader of STRM-075
//! ([`crate::commit_channels::window_over`]), the codes are the atlas's, and the layout is the shader's (`textureLoad` of the cells' texels, each decoded to metres and mixed in metres, so the plane's own bilinear read is
//! the shader's).
//!
//! A slot is [`SLOT_W`] by [`SLOT_H`] texels: the node's `n + 2` by `n + 2` texels of cells with a one-cell border at the top left (texel `(i + 1, j + 1)` the cell `(i, j)` of the node), and below them, at row
//! [`SLOT_W`], the 18 by 18 texels of the 16-cell box means of a level-11 node (texel `(i + 1, j + 1)` the mean of the `n / 16` by `n / 16` cells of box `(i, j)`, the border the neighbouring boxes). A texel is R the
//! deposit code (the stored code of GEN-111, `round(12 sqrt(m))`), G the fill code and B the erosion depth code (`round(255 sqrt(d / max))`, [`FILL_MAX_M`] and [`EROSION_MAX_M`]), A 255 for a texel with a value and 0
//! for one without. A value above its scale clamps to code 255.

use crate::commit_channels::{cell_over, CommitChannels, Plane};
use planet_core::Face;
use planet_generators::bake::tile::depth_code;
pub use planet_generators::channel_atlas::{
    slot_word, sqrt_code, sqrt_decode, texel_metres, unpack_slot_word, EROSION_MAX_M, FILL_MAX_M, MAX_CELLS, MIP_CELLS, MIP_SIDE,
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
    /// 18 by 18 texels of the 16-cell box means, row major, for a node that carries the mip.
    pub mip: Option<Vec<[u8; 4]>>,
}

/// The slot of the node whose cells start at `(a0, b0)` of the plane's grid on `face` and span `n` by `n` cells, over `readers`: `Ok(None)` when none of its cells has a value (the node reads the blocks as before).
/// `with_mip` asks for the 16-cell mip (a level-11 node): `n` must be a multiple of 16 then. An `n` over [`MAX_CELLS`] or 0 is an error.
pub fn slot_of(readers: &[&CommitChannels], face: Face, a0: i64, b0: i64, n: usize, with_mip: bool) -> Result<Option<AtlasSlot>, String> {
    if n == 0 || n > MAX_CELLS {
        return Err(format!("a node of {n} cells on an edge does not fit a slot (1 to {MAX_CELLS})"));
    }
    if with_mip && !n.is_multiple_of(MIP_CELLS) {
        return Err(format!("a node of {n} cells on an edge has no 16-cell mip ({n} is not a multiple of {MIP_CELLS})"));
    }
    let Some(first) = readers.first() else { return Ok(None) };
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
        let k = (n / MIP_CELLS) as i64;
        let mut out = Vec::with_capacity(MIP_SIDE * MIP_SIDE);
        for jj in 0..MIP_SIDE as i64 {
            for ii in 0..MIP_SIDE as i64 {
                // The box `(ii - 1, jj - 1)`: its `k` by `k` cells; a cell outside the face takes the nearest (the read's clamp); the mean over the cells that have a value.
                let (ba, bb) = (a0 + (ii - 1) * k, b0 + (jj - 1) * k);
                let (mut sum, mut count) = ([0.0f64; 3], 0u32);
                for cb in 0..k {
                    for ca in 0..k {
                        let (a, b) = (clamp(ba + ca), clamp(bb + cb));
                        if let Some(d) = cell_over(readers, face, Plane::Deposit, a, b)? {
                            sum[0] += d;
                            sum[1] += cell_over(readers, face, Plane::Fill, a, b)?.unwrap_or(0.0);
                            sum[2] += cell_over(readers, face, Plane::Erosion, a, b)?.unwrap_or(0.0);
                            count += 1;
                        }
                    }
                }
                out.push(if count == 0 {
                    [0, 0, 0, 0]
                } else {
                    let c = f64::from(count);
                    texel(Some(sum[0] / c), Some(sum[1] / c), Some(sum[2] / c))
                });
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

/// Whether the node of `n` cells carries the 16-cell mip: the coarsest atlas level (its parent reads the block, whose box mean the mip matches, SPIKE-156 section 11), when `n` is a multiple of 16.
pub fn has_mip(n: usize) -> bool {
    n * 2 > ATLAS_MAX_CELLS && n.is_multiple_of(MIP_CELLS)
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
        }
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
                entries.push(AtlasEntry { node, slot, word: slot_word(slot, n, has_mip(n)), texels: None });
                continue;
            }
            if built >= self.builds_per_frame {
                continue;
            }
            let (a0, b0) = (i64::from(tile.x()) * n as i64, i64::from(tile.y()) * n as i64);
            let Some(slot_image) = slot_of(readers, tile.face(), a0, b0, n, has_mip(n))? else {
                self.empty.insert(tile);
                continue;
            };
            let slot = match self.free.pop() {
                Some(s) => s,
                None => {
                    // The least recently drawn slot of a tile this frame does not draw.
                    let victim = self
                        .slots
                        .iter()
                        .filter(|(_, v)| v.1 < self.frame)
                        .min_by_key(|(t, v)| (v.1, t.x(), t.y(), t.level()))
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
            built += 1;
            self.slots.insert(tile, (slot, self.frame));
            entries.push(AtlasEntry { node, slot, word: slot_word(slot, n, has_mip(n)), texels: Some(slot_image.to_bytes()) });
        }
        debug_assert!(self.slots.len() as u32 <= self.capacity);
        Ok((entries, dropped))
    }
}
