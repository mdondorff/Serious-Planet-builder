//! The format of the fine-channel atlas (STRM-090): the codes, the slot's size and the slot word, shared by the CPU that fills the atlas (`planet_cache::channel_atlas`) and the shader that reads it (the renderer forms its
//! constants from these, CON-28). A slot is [`SLOT_W`] by [`SLOT_H`] Rgba8 texels: the node's `n + 2` by `n + 2` texels of cells with a one-cell border at the top left (texel `(i + 1, j + 1)` the cell `(i, j)`), and below
//! them, at row [`SLOT_W`], the [`MIP_SIDE`] by [`MIP_SIDE`] texels of the parent's block quadrant of a level-11 node (texel `(i, j)` the value the block of the node's parent shows at its texel `(4 qx + i, 4 qy + j)`, `(qx, qy)` the node's
//! quadrant of the parent). A texel is R the deposit code (the stored code of GEN-111, `round(12 sqrt(m))`), G the fill code and B the erosion depth code (`round(255 sqrt(d / max))` over [`FILL_MAX_M`] and [`EROSION_MAX_M`]), A 255
//! for a texel with a value and 0 for one without.

use crate::bake::tile::depth_m;

/// The scale of the fill's code in metres (STRM-090): the block's 64 m would clamp the alpine fill.
pub const FILL_MAX_M: f64 = 256.0;
/// The scale of the erosion depth's code in metres: the alpine commit's spread is 685 m.
pub const EROSION_MAX_M: f64 = 1_024.0;
/// Intervals on a node's edge of the parent's block quadrant a level-11 node carries (the parent's 8 texel intervals over two children).
pub const MIP_INTERVALS: usize = 4;
/// Texels on an edge of the fine image's slot (the most a node has: `n` 48 and its border).
pub const SLOT_W: usize = 50;
/// Texels on an edge of the quadrant image (the parent's texels `4 q` to `4 q + 4`, node-based: no border).
pub const MIP_SIDE: usize = MIP_INTERVALS + 1;
/// Rows of a slot: the fine image's 50 and the quadrant's 5.
pub const SLOT_H: usize = SLOT_W + MIP_SIDE;
/// Bytes of a slot's texels (Rgba8).
pub const SLOT_BYTES: usize = SLOT_W * SLOT_H * 4;
/// The most cells on a node's edge (a slot holds `n + 2` texels of them).
pub const MAX_CELLS: usize = SLOT_W - 2;

/// The code of a depth `d` in metres over the scale `max`: `round(255 sqrt(d / max))`, 255 above the scale.
pub fn sqrt_code(d: f64, max: f64) -> u8 {
    libm::round(255.0 * libm::sqrt((d / max).max(0.0))).min(255.0) as u8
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
