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
use planet_generators::bake::tile::{depth_code, depth_m};

/// The scale of the fill's code in metres (STRM-090): the block's 64 m would clamp the alpine fill.
pub const FILL_MAX_M: f64 = 256.0;
/// The scale of the erosion depth's code in metres: the alpine commit's spread is 685 m.
pub const EROSION_MAX_M: f64 = 1_024.0;
/// Cells on a tile edge of the mip a level-11 node carries.
pub const MIP_CELLS: usize = 16;
/// Texels on an edge of the fine image's slot (the most a node has: `n` 48 and its border) and of the mip's (16 and its border).
pub const SLOT_W: usize = 50;
pub const MIP_SIDE: usize = MIP_CELLS + 2;
/// Rows of a slot: the fine image's 50 and the mip's 18.
pub const SLOT_H: usize = SLOT_W + MIP_SIDE;
/// Bytes of a slot's texels (Rgba8).
pub const SLOT_BYTES: usize = SLOT_W * SLOT_H * 4;
/// The most cells on a node's edge (a slot holds `n + 2` texels of them).
pub const MAX_CELLS: usize = SLOT_W - 2;

/// The code of a depth `d` in metres over the scale `max`: `round(255 sqrt(d / max))`, 255 above the scale.
pub fn sqrt_code(d: f64, max: f64) -> u8 {
    (255.0 * libm::sqrt((d / max).max(0.0))).round().min(255.0) as u8
}

/// The depth in metres of a [`sqrt_code`]: `max (code / 255)^2`.
pub fn sqrt_decode(code: u8, max: f64) -> f64 {
    let c = f64::from(code) / 255.0;
    max * c * c
}

/// The metres of the three channels of a texel: the deposit, the fill and the erosion depth.
pub fn texel_metres(t: [u8; 4]) -> [f64; 3] {
    [f64::from(depth_m(t[0])), sqrt_decode(t[1], FILL_MAX_M), sqrt_decode(t[2], EROSION_MAX_M)]
}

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

/// The slot word of a node (STRM-090): bit 31 set, bits 0-15 the slot, bits 16-23 `n`, bit 24 the mip. A node with no slot has the word 0.
pub fn slot_word(slot: u32, n: usize, mip: bool) -> u32 {
    assert!(slot < 1 << 16 && (1..=MAX_CELLS).contains(&n), "slot {slot} and {n} cells do not fit the slot word");
    1 << 31 | u32::from(mip) << 24 | (n as u32) << 16 | slot
}

/// The fields of a slot word: `(slot, n, mip)`, or `None` for the word 0 (no slot).
pub fn unpack_slot_word(word: u32) -> Option<(u32, usize, bool)> {
    if word & (1 << 31) == 0 {
        return None;
    }
    Some((word & 0xffff, ((word >> 16) & 0xff) as usize, word & (1 << 24) != 0))
}
