//! The compact tile format (ADR 0033 point 4, SPIKE-06, REND-016): one texel per grid vertex plus a 128-byte record instead of 44
//! bytes per vertex, for levels 3 and finer, with the exact morph target.
//!
//! No vertex buffer exists on the GPU for such a tile: the vertex shader derives `(i, j)` (or the skirt vertex) from the vertex
//! index, reads the texel of the vertex and of the neighbours the morph needs, and places the vertex on a biquadratic base
//! surface through nine tile-local control points plus the tile-relative height along the base normal. This module is the
//! GPU-free builder (CON-02/CON-03: decisions live here, the renderer executes them) and the CPU mirror of the shader.
//!
//! A tile is one slot of contiguous bytes (GEN-025, ADR 0062): a 128-byte header (nine control points, `hr_min`, `hr_step`,
//! the origin height, the skirt depth, the flags), the 324-byte climate block (GEN-021: 81 words, temperature `f16` low, precipitation
//! `f16` high), 4 bytes of padding and the texels. A texel is 8 bytes, two words (GEN-019): word 0 is the 32-bit height step count
//! (`hr_min + f32(q) * hr_step`, relative to the tile origin's height), word 1 holds two signed 15-bit octahedral normal components
//! in bits 0-14 and 15-29 (0.0072 degrees at worst, measured; CON-14: 0.01 degrees), bits 30-31 zero. The slot is the same bytes in
//! the CPU tile, the pack payload, the block of the pool and the shader's reads.
//!
//! CON-11: everything the shader sees is tile-local (control points, heights relative to the tile origin) or a unit vector; the
//! control points are `shell * dir - origin` rounded once from f64.
//!
//! CON-13: the height step is `relief / 16,777,215` (2^24 - 1 levels in the 32-bit field): every level is an integer an f32 holds
//! exactly, so CPU and GPU form the same `f32(q)`, and the step is at most 1 mm up to [`WIDE_RELIEF_1MM_M`] (16.7 km) of relief in one tile; the reconstruction error stays within 1 mm up to 8,192 m (the f32 sum, GEN-019). There is no relief guard and no fallback format: a tile with more relief has a larger step, documented in GEN-019.

use crate::climate::{ClimateTexture, CLIMATE_BYTES, CLIMATE_MIN_COMPACT_CELLS, CLIMATE_TEXELS};
use crate::drivers::DRIVER_TEXELS;
use crate::height::HeightField;
use crate::mesh::{mesh_key_field, skirt_depth, vertex_count, MeshVertex};
use planet_core::cube::FaceMapping;
use planet_core::hash::hash_u64s;
use planet_core::{PlanetFixed, TileId, Vec3};

/// Tiles of level 0 to this level less one keep the vertex format: the compact format starts at level 3 (the biquadratic base
/// surface errs by about 0.018 theta^2 of the tile edge, too much for levels 0-2; ADR 0033 point 4).
pub const COMPACT_MIN_LEVEL: u8 = 3;

/// Bytes of one texel: two words (GEN-019).
pub const TEXEL_BYTES: u64 = 8;

/// Bytes of the slot header: nine control points (27 f32), `hr_min`, `hr_step`, `h_origin`, the skirt depth and the flags word.
pub const SLOT_HEADER_BYTES: u64 = 9 * 12 + 4 * 4 + 4;

/// Offset of the climate block in the slot (GEN-025).
pub const SLOT_CLIMATE_OFFSET: u64 = SLOT_HEADER_BYTES;

/// Bytes of the climate block: 81 words.
pub const SLOT_CLIMATE_BYTES: u64 = CLIMATE_BYTES as u64;

/// Offset of the driver block in the slot (GEN-025, MESH_VERSION 10): right after the climate block.
pub const SLOT_DRIVER_OFFSET: u64 = SLOT_CLIMATE_OFFSET + SLOT_CLIMATE_BYTES;

/// Bytes of the driver block: 81 words (soil depth, moisture, insolation and the neutral insolation, one byte each).
pub const SLOT_DRIVER_BYTES: u64 = 4 * DRIVER_TEXELS as u64;

/// Offset of the channel block in the slot (GEN-025, MESH_VERSION 11): right after the driver block.
pub const SLOT_CHANNEL_OFFSET: u64 = SLOT_DRIVER_OFFSET + SLOT_DRIVER_BYTES;

/// Bytes of the channel block: 81 words (fill depth code, erosion depth code, two zero bytes, GEN-126).
pub const SLOT_CHANNEL_BYTES: u64 = 4 * DRIVER_TEXELS as u64;

/// Offset of the texels in the slot: 1,100 bytes of header, climate block, driver block and channel block (GEN-025), a whole number of words (the slot is read as words).
pub const SLOT_TEXEL_OFFSET: u64 = SLOT_CHANNEL_OFFSET + SLOT_CHANNEL_BYTES;

/// Words of the parent block of a slot at `cells`: `(cells / 2 + 1)^2` (GEN-025, MESH_VERSION 12; REND-078).
pub const fn parent_block_words(cells: u32) -> usize {
    ((cells / 2 + 1) * (cells / 2 + 1)) as usize
}

/// Scale of the 15-bit normal components: `2^14 - 1`.
pub const NORMAL_SCALE: f32 = 16_383.0;

/// Quantisation levels of the height: the field is 32 bits wide, the count of levels is 2^24 - 1 so that `q` converts to f32 exactly
/// (an f32 holds integers up to 2^24), identically on the CPU and in the shader (GEN-019).
pub const HEIGHT_STEPS: f64 = 16_777_215.0;

/// Relief (metres) up to which one tile's height step is at most [`MAX_FINEST_STEP_M`]: 1 mm x [`HEIGHT_STEPS`] = 16,777 m.
pub const WIDE_RELIEF_1MM_M: f64 = MAX_FINEST_STEP_M * HEIGHT_STEPS;

/// CON-13: tile-vertex quantisation at the finest level at most this many metres.
pub const MAX_FINEST_STEP_M: f64 = 1.0e-3;

/// Texels of a slot at `cells`: `(cells + 1)^2`.
pub const fn texel_count(cells: u32) -> usize {
    ((cells + 1) * (cells + 1)) as usize
}

/// Bytes of the texels of a slot at `cells` (texels only).
pub const fn slot_texel_bytes(cells: u32) -> u64 {
    texel_count(cells) as u64 * TEXEL_BYTES
}

/// Offset of the parent block in the slot at `cells` (GEN-025): right after the texels.
pub const fn slot_parent_offset(cells: u32) -> u64 {
    SLOT_TEXEL_OFFSET + slot_texel_bytes(cells)
}

/// Offset of the parent height block in the slot at `cells` (GEN-025, MESH_VERSION 13, LOD-015): right after the parent normal block.
pub const fn slot_parent_height_offset(cells: u32) -> u64 {
    slot_parent_offset(cells) + 4 * parent_block_words(cells) as u64
}

/// The stride of a slot at `cells`: `1,100 + 8 (cells + 1)^2 + 8 (cells / 2 + 1)^2` (GEN-025: 4,060, 12,124 and 43,612 B at cells 16, 32 and 64).
pub const fn slot_bytes(cells: u32) -> u64 {
    slot_parent_height_offset(cells) + 4 * parent_block_words(cells) as u64
}

/// One compact tile: control points, climate, quantised heights and normals (one slot, GEN-025).
#[derive(Clone, Debug, PartialEq)]
pub struct CompactTile {
    pub id: TileId,
    pub cells: u32,
    /// The mesh key of the tile ([`mesh_key_field`]): a tile has one key whichever format it is drawn in, so a plan's key
    /// matches the resident tile.
    pub key: u64,
    /// Tile centre at its terrain height (identical to `TileMesh::origin`).
    pub origin: PlanetFixed,
    /// Control points `(a, b)` at `ctrl[3 * b + a]`: lattice `(a * cells / 2, b * cells / 2)`, tile-local, on the shell through the
    /// origin.
    pub ctrl: [[f32; 3]; 9],
    /// Height of the origin above the sphere (the field at the tile centre).
    pub h_origin: f32,
    /// Height (relative to `h_origin`) of quantisation level 0.
    pub hr_min: f32,
    /// Height step per quantisation level.
    pub hr_step: f32,
    pub skirt_depth: f32,
    /// True when the base surface's `du x dv` points into the planet.
    pub flip: bool,
    /// Relief of the tile in metres (maximum minus minimum height over own and parent heights, f64): what the CON-13 guard looks at.
    pub relief_m: f64,
    /// Proven upper bound in metres on `|height(dir) - tile_height(dir, L)|` over this tile (GEN-237): 0.0 without band limiting and at full-band fine levels.
    pub deviation_bound_m: f64,
    /// The climate block (GEN-021), 81 words: temperature `f16` low, precipitation `f16` high.
    pub climate_words: [u32; CLIMATE_TEXELS],
    /// The driver block (GEN-074, ADR 0076), 81 words: soil depth code, moisture code, insolation code and the neutral insolation code of the texel's
    /// latitude, one byte each (`drivers::pack_driver_word`). The neutral values: the builder makes no other.
    pub driver_words: [u32; DRIVER_TEXELS],
    /// The channel block (GEN-126), 81 words: fill depth code, erosion depth code, two zero bytes (`drivers::pack_channel_word`). Neutral: all zero.
    pub channel_words: [u32; DRIVER_TEXELS],
    /// `(cells + 1)^2` texels `[height step count, two 15-bit normal components]`, row `j` major.
    pub texels: Vec<[u32; 2]>,
    /// The parent normal block (GEN-025, REND-078): `(cells / 2 + 1)^2` normal words, row-major, the normal words of the parent tile's own texels
    /// in this tile's quadrant (the tile's own words at the even texels for a tile of the render floor).
    pub parent_words: Vec<u32>,
    /// The parent height block (GEN-025, LOD-015, MESH_VERSION 13): `(cells / 2 + 1)^2` height step counts, row-major, quantised in `(hr_min, hr_step)`
    /// for the parent band (`2 s`) at the even lattice vertices (equal to the even texels' step counts on non-band-limited fields, render-floor tiles and fine levels).
    pub parent_heights: Vec<u32>,
}

impl CompactTile {
    /// Bytes of this tile's texels.
    pub fn texel_bytes(&self) -> u64 {
        self.texels.len() as u64 * TEXEL_BYTES
    }

    /// Bytes this tile occupies in its slot (the stride of GEN-025).
    pub fn resident_bytes(&self) -> u64 {
        SLOT_TEXEL_OFFSET + self.texel_bytes() + 4 * self.parent_words.len() as u64 + 4 * self.parent_heights.len() as u64
    }

    /// The texels as the slot holds them: two little-endian words per texel, row `j` major.
    pub fn texel_data(&self) -> Vec<u8> {
        self.texels.iter().flat_map(|t| t.iter().flat_map(|c| c.to_le_bytes())).collect()
    }

    /// The header as the slot holds it: 9 control points as f32 triples, `hr_min`, `hr_step`, `h_origin`, `skirt_depth`, then the
    /// flags word (bit 0 the orientation flip, every other bit zero); 128 bytes.
    pub fn header_bytes(&self) -> [u8; SLOT_HEADER_BYTES as usize] {
        let mut out = [0u8; SLOT_HEADER_BYTES as usize];
        let mut words = self.ctrl.iter().flatten().copied().collect::<Vec<f32>>();
        words.extend([self.hr_min, self.hr_step, self.h_origin, self.skirt_depth]);
        for (k, w) in words.iter().enumerate() {
            out[k * 4..k * 4 + 4].copy_from_slice(&w.to_le_bytes());
        }
        out[124..128].copy_from_slice(&u32::from(self.flip).to_le_bytes());
        out
    }

    /// The whole slot, byte for byte as the pool's block holds it (GEN-025): header, climate block, driver block, channel block, texels, parent block.
    pub fn slot_data(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.write_slot_into(&mut out);
        out
    }

    /// [`slot_data`](CompactTile::slot_data) appended to `out` (word by word: no byte-wise iterator, REND-018).
    pub fn write_slot_into(&self, out: &mut Vec<u8>) {
        let at = out.len();
        out.reserve(self.resident_bytes() as usize);
        out.extend_from_slice(&self.header_bytes());
        for w in &self.climate_words {
            out.extend_from_slice(&w.to_le_bytes());
        }
        for w in &self.driver_words {
            out.extend_from_slice(&w.to_le_bytes());
        }
        for w in &self.channel_words {
            out.extend_from_slice(&w.to_le_bytes());
        }
        for t in &self.texels {
            out.extend_from_slice(&t[0].to_le_bytes());
            out.extend_from_slice(&t[1].to_le_bytes());
        }
        for w in &self.parent_words {
            out.extend_from_slice(&w.to_le_bytes());
        }
        for w in &self.parent_heights {
            out.extend_from_slice(&w.to_le_bytes());
        }
        debug_assert_eq!((out.len() - at) as u64, self.resident_bytes());
    }

    /// Rebuild a tile from the bytes of its slot (the inverse of [`slot_data`](CompactTile::slot_data)); the fields the slot does
    /// not hold (key, origin, relief, deviation bound) come from the caller. Names what is wrong with the bytes: a wrong length, flag bits
    /// or texel bits that must be zero.
    pub fn from_slot_data(
        id: TileId,
        cells: u32,
        key: u64,
        origin: PlanetFixed,
        relief_m: f64,
        deviation_bound_m: f64,
        bytes: &[u8],
    ) -> Result<CompactTile, String> {
        if bytes.len() as u64 != slot_bytes(cells) {
            return Err(format!("a slot at cells {cells} is {} bytes, got {}", slot_bytes(cells), bytes.len()));
        }
        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"));
        let f = |k: usize| f32::from_bits(word(k * 4));
        let mut ctrl = [[0f32; 3]; 9];
        for (k, c) in ctrl.iter_mut().enumerate() {
            *c = [f(3 * k), f(3 * k + 1), f(3 * k + 2)];
        }
        let flags = word(124);
        if flags > 1 {
            return Err(format!("the slot's flags word {flags:#x} has reserved bits set"));
        }
        let mut driver_words = [0u32; DRIVER_TEXELS];
        for (k, w) in driver_words.iter_mut().enumerate() {
            *w = word(SLOT_DRIVER_OFFSET as usize + 4 * k);
        }
        let mut channel_words = [0u32; DRIVER_TEXELS];
        for (k, w) in channel_words.iter_mut().enumerate() {
            *w = word(SLOT_CHANNEL_OFFSET as usize + 4 * k);
            if *w >> 16 != 0 && !spike_material_slope_on() {
                return Err(format!("the channel word {k} has its reserved bits set ({:#x})", *w));
            }
        }
        let mut climate_words = [0u32; CLIMATE_TEXELS];
        for (k, w) in climate_words.iter_mut().enumerate() {
            *w = word(SLOT_CLIMATE_OFFSET as usize + 4 * k);
        }
        let parent_at = slot_parent_offset(cells) as usize;
        let texels: Vec<[u32; 2]> = bytes[SLOT_TEXEL_OFFSET as usize..parent_at]
            .as_chunks::<8>()
            .0
            .iter()
            .map(|c| [u32::from_le_bytes(c[..4].try_into().expect("4 bytes")), u32::from_le_bytes(c[4..].try_into().expect("4 bytes"))])
            .collect();
        if texels.iter().any(|t| t[1] >> 30 != 0) {
            return Err("a texel has its two reserved normal bits set".into());
        }
        let pwords = parent_block_words(cells);
        let parent_words: Vec<u32> = (0..pwords).map(|k| word(parent_at + 4 * k)).collect();
        if parent_words.iter().any(|w| w >> 30 != 0) {
            return Err("a parent block word has its two reserved normal bits set".into());
        }
        let parent_height_at = slot_parent_height_offset(cells) as usize;
        let parent_heights: Vec<u32> = (0..pwords).map(|k| word(parent_height_at + 4 * k)).collect();
        Ok(CompactTile {
            id,
            cells,
            key,
            origin,
            ctrl,
            hr_min: f(27),
            hr_step: f(28),
            h_origin: f(29),
            skirt_depth: f(30),
            flip: flags == 1,
            relief_m,
            deviation_bound_m,
            climate_words,
            driver_words,
            channel_words,
            texels,
            parent_words,
            parent_heights,
        })
    }

    /// The tile's climate field (ADR 0039 point 2), read from the climate block of the slot.
    pub fn climate(&self) -> ClimateTexture {
        ClimateTexture::from_words(&self.climate_words)
    }

    /// The 32-bit height step count of texel `k`.
    pub fn height_q(&self, k: usize) -> u32 {
        self.texels[k][0]
    }

    /// The two signed 15-bit normal components of texel `k`.
    pub fn normal_components(&self, k: usize) -> [i32; 2] {
        unpack_normal(self.texels[k][1])
    }

    /// Height of a texel relative to the origin height, as the shader computes it.
    pub fn rel_height(&self, i: usize, j: usize) -> f32 {
        self.hr_min + self.texels[j * (self.cells as usize + 1) + i][0] as f32 * self.hr_step
    }

    /// Parent-band height of even vertex `(2 a, 2 b)` relative to the origin height, as the shader computes it (LOD-015).
    pub fn parent_rel_height(&self, a: usize, b: usize) -> f32 {
        let half = self.cells as usize / 2;
        self.hr_min + self.parent_heights[b * (half + 1) + a] as f32 * self.hr_step
    }

    /// The largest error the 32-bit height quantisation can cause: half a step.
    pub fn height_error_bound_m(&self) -> f64 {
        0.5 * f64::from(self.hr_step)
    }

    /// The lowest height (m, f32 as the shader forms it) over the tile's own `(cells + 1)^2` lattice vertices and its
    /// `(cells / 2 + 1)^2` parent-band vertices: the exact minimum of the drawn terrain at any morph factor (ATMO-020, GEN-237).
    pub fn min_height_m(&self) -> f32 {
        let q_own = self.texels.iter().map(|t| t[0]).min().unwrap_or(0);
        let q = self.parent_heights.iter().copied().fold(q_own, u32::min);
        self.h_origin + (self.hr_min + q as f32 * self.hr_step)
    }

    /// Conservative lower bound on both the drawn terrain (own and parent heights) and the unfiltered field's heights over this tile's
    /// lattice vertices (GEN-237, ATMO-020): subtracts `deviation_bound_m + height_error_bound_m()` and `h_origin` f32 rounding slack,
    /// rounded downward in `f32` (never above `min_height_m()`).
    pub fn conservative_min_height_m(&self) -> f32 {
        let min_drawn = self.min_height_m();
        let q_own = self.texels.iter().map(|t| t[0]).min().unwrap_or(0);
        let q = self.parent_heights.iter().copied().fold(q_own, u32::min);
        let h_drawn_f64 = f64::from(self.h_origin) + (f64::from(self.hr_min) + f64::from(q) * f64::from(self.hr_step));
        let origin_slack = 0.5 * f64::from(self.h_origin.abs()).max(1.0) * f64::from(f32::EPSILON);
        f32_down(h_drawn_f64 - self.deviation_bound_m - self.height_error_bound_m() - origin_slack).min(min_drawn)
    }

    /// The tile's id (the field `id`, as a method for the code that took it from the former `RenderTile`).
    pub fn id(&self) -> TileId {
        self.id
    }

    /// The tile's mesh key (the field `key`).
    pub fn key(&self) -> u64 {
        self.key
    }

    /// Cells per tile edge (the field `cells`).
    pub fn cells(&self) -> u32 {
        self.cells
    }

    /// Tile centre at its terrain height, planet-fixed f64 (the field `origin`; the origin of the plan's camera-relative offsets).
    pub fn origin(&self) -> PlanetFixed {
        self.origin
    }

    /// Whether the CON-13 step bound (1 mm) holds for this tile.
    pub fn step_within_con13(&self) -> bool {
        f64::from(self.hr_step) <= MAX_FINEST_STEP_M * (1.0 + 1.0e-6)
    }

    /// Hash of the exact slot and origin bits, for known-answer tests (CON-14).
    pub fn content_hash(&self) -> u64 {
        let mut v = vec![
            self.id.raw(),
            u64::from(self.cells),
            self.key,
            self.origin.0.x.to_bits(),
            self.origin.0.y.to_bits(),
            self.origin.0.z.to_bits(),
            self.deviation_bound_m.to_bits(),
        ];
        v.extend(self.slot_data().chunks(4).map(|c| u64::from(u32::from_le_bytes(c.try_into().expect("a slot is a multiple of 4 bytes")))));
        hash_u64s(0x0063_706b, &v)
    }
}

// ---- encoding ----

/// Octahedral encoding of a unit vector into two signed 15-bit components in `-16383..=16383` (GEN-019).
pub fn oct_encode(n: Vec3) -> [i32; 2] {
    let l1 = n.x.abs() + n.y.abs() + n.z.abs();
    let (mut x, mut y) = (n.x / l1, n.y / l1);
    if n.z < 0.0 {
        let sx = if x >= 0.0 { 1.0 } else { -1.0 };
        let sy = if y >= 0.0 { 1.0 } else { -1.0 };
        (x, y) = ((1.0 - y.abs()) * sx, (1.0 - x.abs()) * sy);
    }
    let q = |v: f64| (v.clamp(-1.0, 1.0) * f64::from(NORMAL_SCALE)).round() as i32;
    [q(x), q(y)]
}

/// Decode as the shader does (`extractBits` to a signed value, scale, then the octahedral fold, f32).
pub fn oct_decode(e: [i32; 2]) -> [f32; 3] {
    let s = |b: i32| (b as f32 / NORMAL_SCALE).max(-1.0);
    let (x, y) = (s(e[0]), s(e[1]));
    let mut n = [x, y, 1.0 - x.abs() - y.abs()];
    if n[2] < 0.0 {
        let (sx, sy) = (if n[0] >= 0.0 { 1.0 } else { -1.0 }, if n[1] >= 0.0 { 1.0 } else { -1.0 });
        n = [(1.0 - n[1].abs()) * sx, (1.0 - n[0].abs()) * sy, n[2]];
    }
    norm(n)
}

/// The normal word of a texel: component `x` in bits 0-14, `y` in bits 15-29 (two's complement), bits 30-31 zero.
pub fn pack_normal(e: [i32; 2]) -> u32 {
    (e[0] as u32 & 0x7fff) | (e[1] as u32 & 0x7fff) << 15
}

/// Inverse of [`pack_normal`]: sign-extend the two 15-bit fields (what `extractBits` does in the shader).
pub fn unpack_normal(w: u32) -> [i32; 2] {
    let s = |v: u32| ((v << 17) as i32) >> 17;
    [s(w & 0x7fff), s((w >> 15) & 0x7fff)]
}

/// The largest f32 not above `x`.
fn f32_down(x: f64) -> f32 {
    let r = x as f32;
    if f64::from(r) > x {
        f32::from_bits(if r > 0.0 { r.to_bits() - 1 } else { r.to_bits() + 1 })
    } else {
        r
    }
}

/// The smallest f32 not below `x`.
fn f32_up(x: f64) -> f32 {
    let r = x as f32;
    if f64::from(r) < x {
        f32::from_bits(if r >= 0.0 { r.to_bits() + 1 } else { r.to_bits() - 1 })
    } else {
        r
    }
}

/// The driver block and the channel block of tile `id` (GEN-074, GEN-126): at each of the 9 x 9 climate texels the neutral codes, with the neutral insolation of the texel's latitude in the top byte; where `field` reads baked channels the soil
/// and moisture codes come from them (GEN-119).
fn driver_blocks(field: &dyn HeightField, map: &dyn FaceMapping, id: TileId) -> ([u32; DRIVER_TEXELS], [u32; DRIVER_TEXELS]) {
    use crate::climate::{CLIMATE_CELLS, CLIMATE_EDGE};
    use crate::drivers::{neutral_codes, pack_driver_word, DriverParams, NeutralInsolation};
    let dirs: Vec<Vec3> = (0..CLIMATE_EDGE)
        .flat_map(|b| (0..CLIMATE_EDGE).map(move |a| (a, b)))
        .map(|(a, b)| id.sample_direction(map, CLIMATE_CELLS, a as u32, b as u32))
        .collect();
    let params = DriverParams::default();
    let insolation = NeutralInsolation::new();
    let mut words = [0u32; DRIVER_TEXELS];
    for (k, w) in words.iter_mut().enumerate() {
        let neutral = neutral_codes(libm::asin(dirs[k].z.clamp(-1.0, 1.0)), &params, &insolation);
        *w = pack_driver_word(neutral, neutral[2]);
    }
    let mut channel_words = [0u32; DRIVER_TEXELS];
    // Levels BOX_MAX_LEVEL and coarser: the depths are the mean over the texel's footprint (GEN-126). The lattice points are asked first: a field with no channels (or a failed read) answers `None` and the footprint is never made.
    if let Some(samples) = field.driver_channels(&dirs) {
        let samples = if id.level() <= crate::drivers::BOX_MAX_LEVEL {
            match field.driver_channels(&footprint_directions(map, id)) {
                Some(sub) => crate::drivers::footprint_mean(&samples, &sub),
                None => samples,
            }
        } else {
            samples
        };
        crate::drivers::apply_channels(&mut words, &samples);
        crate::drivers::apply_depths(&mut channel_words, &samples);
    }
    (words, channel_words)
}

/// What a tile needs of its parent's lattice for its parent block (GEN-025): the parent's id, the block's first lattice point `(k0, l0)` in
/// it (the tile's quadrant) and the directions of the block's points ([`crate::normals::block_points`]).
struct ParentPlan {
    id: TileId,
    k0: u32,
    l0: u32,
    dirs: Vec<Vec3>,
}

/// The parent block's plan of tile `id` at `cells`, or `None` for a tile of the render floor (no parent in the compact format).
fn parent_block_plan(map: &dyn FaceMapping, id: TileId, cells: u32) -> Option<ParentPlan> {
    if id.level() <= COMPACT_MIN_LEVEL {
        return None;
    }
    let parent = id.parent().expect("a tile above level 0 has a parent");
    let half = cells / 2;
    let (k0, l0) = ((id.x() & 1) * half, (id.y() & 1) * half);
    let points = crate::normals::block_points(cells, k0, l0, half);
    Some(ParentPlan { id: parent, k0, l0, dirs: crate::normals::block_directions(map, parent, cells, &points) })
}

/// The directions of each texel's footprint (GEN-126): for texel `(a, b)` of the 9 x 9 block the `BOX_POINTS` squared centres of an equal split of the square of one texel round the lattice point (half a texel each way), texel after
/// texel in the block's order and row major inside a footprint. Taken from the face lattice index like the lattice points, so two tiles of one face that share a border texel take the same directions bit for bit. A footprint that
/// leaves the face (the texel is on a face edge) is the lattice point alone, `BOX_POINTS` squared times: the extended plane of one face is not its neighbour's, so two faces would average different point sets for the one lattice
/// point, and the lattice point is what both evaluate exactly (COORD-007), so the border texels of two faces agree too.
pub fn footprint_directions(map: &dyn FaceMapping, id: TileId) -> Vec<Vec3> {
    use crate::climate::{CLIMATE_CELLS, CLIMATE_EDGE};
    use crate::drivers::BOX_POINTS;
    let n = (1u64 << id.level()) as f64 * f64::from(CLIMATE_CELLS);
    let lat = |tile: u32, k: f64| 2.0 * (f64::from(tile) * f64::from(CLIMATE_CELLS) + k) / n - 1.0;
    // The offsets of the points from the lattice point, in texels: a multiple of 1 / (2 BOX_POINTS), exact in f64.
    let off = |s: usize| -0.5 + (2 * s + 1) as f64 / (2 * BOX_POINTS) as f64;
    let mut out = Vec::with_capacity(CLIMATE_EDGE * CLIMATE_EDGE * BOX_POINTS * BOX_POINTS);
    for b in 0..CLIMATE_EDGE {
        for a in 0..CLIMATE_EDGE {
            let leaves = (0..BOX_POINTS).any(|s| lat(id.x(), a as f64 + off(s)).abs() > 1.0 || lat(id.y(), b as f64 + off(s)).abs() > 1.0);
            if leaves {
                let centre = planet_core::cube::face_to_direction(map, id.face(), lat(id.x(), a as f64), lat(id.y(), b as f64));
                out.extend(std::iter::repeat_n(centre, BOX_POINTS * BOX_POINTS));
                continue;
            }
            for t in 0..BOX_POINTS {
                for s in 0..BOX_POINTS {
                    out.push(planet_core::cube::face_to_direction(
                        map,
                        id.face(),
                        lat(id.x(), a as f64 + off(s)),
                        lat(id.y(), b as f64 + off(t)),
                    ));
                }
            }
        }
    }
    out
}

/// SPIKE-167 (throwaway, branch `spike/material-scale`): the material-slope block. On with `PLANET_SPIKE_MATERIAL_SLOPE=1`.
pub fn spike_material_slope_on() -> bool {
    std::env::var("PLANET_SPIKE_MATERIAL_SLOPE").is_ok_and(|v| v == "1")
}

/// SPIKE-167 option (e): `PLANET_SPIKE_MATERIAL_SOURCE=relief-free` takes the slope of the ground without the local relief instead.
pub fn spike_material_relief_free() -> bool {
    std::env::var("PLANET_SPIKE_MATERIAL_SOURCE").is_ok_and(|v| v == "relief-free")
}

/// SPIKE-167 option (e): the slope cosine of the relief-free surface (`HeightField::relief_free_heights`, ADR 0144's `h_pre`) at the 81 block points,
/// from its normals on the block's own 8-cell lattice of the tile (GEN-019's vertex rule, a one-point ring), coded as in [`spike_material_slope`].
/// A field without local relief answers `None` and the tile writes no code.
fn spike_relief_free_slope(field: &dyn HeightField, map: &dyn FaceMapping, id: TileId, radius_m: f64, words: &mut [u32; DRIVER_TEXELS]) {
    use crate::climate::{CLIMATE_CELLS, CLIMATE_EDGE};
    let cells = CLIMATE_CELLS;
    let points = crate::normals::block_points(cells, 0, 0, cells);
    let dirs = crate::normals::block_directions(map, id, cells, &points);
    let Some(heights) = field.relief_free_heights(&dirs) else { return };
    if heights.iter().any(|h| !h.is_finite()) {
        return;
    }
    let normals = crate::normals::block_normals(id, cells, radius_m, (0, 0, cells), &dirs, &heights);
    for b in 0..CLIMATE_EDGE {
        for a in 0..CLIMATE_EDGE {
            let k = b * CLIMATE_EDGE + a;
            let d = id.sample_direction(map, cells, a as u32, b as u32);
            let c = normals[k].normalized().dot(d).clamp(0.0, 1.0);
            words[k] |= (1 + (c * 65_534.0).round() as u32) << 16;
        }
    }
}

/// SPIKE-167: the level whose lattice normals the drawn material reads its slope from (GEN-221's landform scale, about 38 m on the Earth).
pub const SPIKE_MATERIAL_LEVEL: u8 = 13;

/// SPIKE-167: write the slope cosine of the material surface into the spare high 16 bits of the 81 channel words, coded `1 + round(cos * 65534)`
/// (0: no code, the shader keeps the mesh normal). The material surface is the band-limited surface of the tile's ancestor at
/// [`SPIKE_MATERIAL_LEVEL`] (cells 32): its lattice normals (GEN-019's rule), bilinear at each block point, the slope against the point's up.
/// Tiles at that level or coarser write no code: their own normal is already at the landform scale or coarser.
fn spike_material_slope(field: &dyn HeightField, map: &dyn FaceMapping, id: TileId, radius_m: f64, words: &mut [u32; DRIVER_TEXELS]) {
    use crate::climate::{CLIMATE_CELLS, CLIMATE_EDGE};
    let lm = std::env::var("PLANET_SPIKE_MATERIAL_LEVEL").ok().and_then(|v| v.parse::<u8>().ok()).unwrap_or(SPIKE_MATERIAL_LEVEL);
    if id.level() <= lm {
        return;
    }
    if spike_material_relief_free() {
        spike_relief_free_slope(field, map, id, radius_m, words);
        return;
    }
    let cells = 32u32;
    let shift = id.level() - lm;
    let mut anc = id;
    while anc.level() > lm {
        anc = anc.parent().expect("parent");
    }
    let mask = (1u32 << shift) - 1;
    let scale = f64::from(cells) / f64::from(1u32 << shift);
    let (xm, ym) = (f64::from(id.x() & mask), f64::from(id.y() & mask));
    let lo = |m: f64| ((m * scale).floor() as u32).min(cells - 1);
    let hi = |m: f64| (((m + 1.0) * scale).ceil() as u32).min(cells);
    let (k0, l0) = (lo(xm), lo(ym));
    let span = (hi(xm) - k0).max(hi(ym) - l0).max(1).min(cells - k0.max(l0));
    let points = crate::normals::block_points(cells, k0, l0, span);
    let dirs = crate::normals::block_directions(map, anc, cells, &points);
    let (batch, _) = field.tile_heights_and_climate(map, anc, cells, radius_m, anc.center_direction(map), &dirs, &[], &|| false);
    let normals = crate::normals::block_normals(anc, cells, radius_m, (k0, l0, span), &dirs, &batch.own);
    let w = (span + 1) as usize;
    for b in 0..CLIMATE_EDGE {
        for a in 0..CLIMATE_EDGE {
            let x = (xm + a as f64 / f64::from(CLIMATE_CELLS)) * scale - f64::from(k0);
            let y = (ym + b as f64 / f64::from(CLIMATE_CELLS)) * scale - f64::from(l0);
            let (ia, ib) = ((x.floor().max(0.0) as usize).min(w - 2), (y.floor().max(0.0) as usize).min(w - 2));
            let (wx, wy) = (x - ia as f64, y - ib as f64);
            let n = |i: usize, j: usize| normals[j * w + i];
            let mix = |p: Vec3, q: Vec3, t: f64| p * (1.0 - t) + q * t;
            let nv = mix(mix(n(ia, ib), n(ia + 1, ib), wx), mix(n(ia, ib + 1), n(ia + 1, ib + 1), wx), wy).normalized();
            let d = id.sample_direction(map, CLIMATE_CELLS, a as u32, b as u32);
            let c = nv.dot(d).clamp(0.0, 1.0);
            let code = 1 + (c * 65_534.0).round() as u32;
            words[b * CLIMATE_EDGE + a] |= code << 16;
        }
    }
}

/// Build the compact tile from a height field (all geometry in f64, rounded once).
pub fn compact_tile_field(field: &dyn HeightField, map: &dyn FaceMapping, id: TileId, cells: u32, radius_m: f64) -> CompactTile {
    assert!(
        cells >= CLIMATE_MIN_COMPACT_CELLS && cells.is_power_of_two(),
        "a compact tile needs a power-of-two number of cells of at least {CLIMATE_MIN_COMPACT_CELLS}"
    );
    let w = (cells + 1) as usize;
    let centre = id.center_direction(map);
    // One batch call for every height the tile needs (GEN-020, GEN-236, LOD-009): unfiltered origin, own-band lattice + ring,
    // and parent-band stencil (with interior even vertices evaluated once in the single pass).
    let count = w * w;
    let own_dirs = crate::normals::lattice_directions(map, id, cells);
    let parent = parent_block_plan(map, id, cells);
    let parent_dirs: &[Vec3] = parent.as_ref().map_or(&[], |p| p.dirs.as_slice());
    let (batch, climate) = field.tile_heights_and_climate(map, id, cells, radius_m, centre, &own_dirs, parent_dirs, &|| false);
    let (driver_words, mut channel_words) = driver_blocks(field, map, id);
    if spike_material_slope_on() {
        spike_material_slope(field, map, id, radius_m, &mut channel_words);
    }
    let h_origin = batch.h_origin;
    let origin = PlanetFixed(centre * (radius_m + h_origin));
    // The shell through the origin: control points are small tile-local numbers (CON-11), not heights from the sea level.
    let shell = radius_m + h_origin;
    let half = cells / 2;
    let mut ctrl = [[0f32; 3]; 9];
    for b in 0..3 {
        for a in 0..3 {
            let p = id.sample_direction(map, cells, a * half, b * half) * shell - origin.0;
            ctrl[3 * b as usize + a as usize] = [p.x as f32, p.y as f32, p.z as f32];
        }
    }
    let mut hr = vec![0f64; count];
    let lattice_normals = crate::normals::lattice_normals(id, cells, radius_m, &own_dirs, &batch.own);
    let mut normals = vec![0u32; count];
    for k in 0..count {
        hr[k] = batch.own[k] - h_origin;
        normals[k] = pack_normal(oct_encode(lattice_normals[k]));
    }
    let half_u = half as usize;
    let (parent_words, parent_hr): (Vec<u32>, Vec<f64>) = match &parent {
        Some(p) => {
            let n = crate::normals::block_normals(p.id, cells, radius_m, (p.k0, p.l0, half), &p.dirs, &batch.parent);
            let words = n.into_iter().map(|v| pack_normal(oct_encode(v))).collect();
            let mut phr = Vec::with_capacity((half_u + 1) * (half_u + 1));
            for b in 0..=half_u {
                for a in 0..=half_u {
                    // Index of interior point (k0 + a, l0 + b) in `normals::block_points(cells, k0, l0, half)`.
                    let idx = (half_u + 1) + b * (half_u + 3) + (1 + a);
                    phr.push(batch.parent[idx] - h_origin);
                }
            }
            (words, phr)
        }
        None => {
            // The render floor has no parent in the compact format: its own even texels.
            let words = (0..=half_u).flat_map(|b| (0..=half_u).map(move |a| (a, b))).map(|(a, b)| normals[2 * b * w + 2 * a]).collect();
            let phr = (0..=half_u).flat_map(|b| (0..=half_u).map(move |a| (a, b))).map(|(a, b)| hr[2 * b * w + 2 * a]).collect();
            (words, phr)
        }
    };
    let lo = hr.iter().chain(&parent_hr).copied().fold(f64::INFINITY, f64::min);
    let hi = hr.iter().chain(&parent_hr).copied().fold(f64::NEG_INFINITY, f64::max);
    // Rounded so that level 0 is not above the lowest height and the top level not below the highest: no clamping error.
    let hr_min = f32_down(lo);
    let hr_step = if hi > lo { f32_up((hi - f64::from(hr_min)) / HEIGHT_STEPS) } else { 1.0e-30 };
    let quant = |h: f64| if hi > lo { ((h - f64::from(hr_min)) / f64::from(hr_step)).round().clamp(0.0, HEIGHT_STEPS) as u32 } else { 0 };
    let texels: Vec<[u32; 2]> = hr.iter().zip(&normals).map(|(&h, &n)| [quant(h), n]).collect();
    let parent_heights: Vec<u32> = parent_hr.iter().map(|&h| quant(h)).collect();
    let mut tile = CompactTile {
        id,
        cells,
        key: mesh_key_field(field, map, id, cells, radius_m),
        origin,
        ctrl,
        h_origin: h_origin as f32,
        hr_min,
        hr_step,
        skirt_depth: skirt_depth(id.level(), radius_m) as f32,
        flip: false,
        relief_m: hi - lo,
        deviation_bound_m: field.tile_deviation_bound_m(id, cells, radius_m),
        climate_words: climate.to_words(),
        driver_words,
        channel_words,
        texels,
        parent_words,
        parent_heights,
    };
    let (du, dv) = tile.base_derivs(0.5, 0.5);
    let c = [centre.x as f32, centre.y as f32, centre.z as f32];
    let d = cross(du, dv);
    tile.flip = d[0] * c[0] + d[1] * c[1] + d[2] * c[2] < 0.0;
    tile
}

// ---- CPU mirror of the vertex shader (f32; same operations, but the shader may fuse multiply-adds, so it is not bit-exact with the GPU) ----

type V = [f32; 3];
fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn scale(a: V, k: f32) -> V {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(a: V) -> V {
    scale(a, 1.0 / (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt())
}

fn basis(t: f32) -> [f32; 3] {
    [(1.0 - t) * (1.0 - 2.0 * t), 4.0 * t * (1.0 - t), t * (2.0 * t - 1.0)]
}

fn dbasis(t: f32) -> [f32; 3] {
    [4.0 * t - 3.0, 4.0 - 8.0 * t, 4.0 * t - 1.0]
}

#[allow(clippy::needless_range_loop)]
impl CompactTile {
    fn base_point(&self, u: f32, v: f32) -> V {
        let (bu, bv) = (basis(u), basis(v));
        let mut p = [0f32; 3];
        for b in 0..3 {
            for a in 0..3 {
                p = add(p, scale(self.ctrl[3 * b + a], bu[a] * bv[b]));
            }
        }
        p
    }

    fn base_derivs(&self, u: f32, v: f32) -> (V, V) {
        let (bu, bv, du, dv) = (basis(u), basis(v), dbasis(u), dbasis(v));
        let (mut pu, mut pv) = ([0f32; 3], [0f32; 3]);
        for b in 0..3 {
            for a in 0..3 {
                pu = add(pu, scale(self.ctrl[3 * b + a], du[a] * bv[b]));
                pv = add(pv, scale(self.ctrl[3 * b + a], bu[a] * dv[b]));
            }
        }
        (pu, pv)
    }

    fn base_normal(&self, u: f32, v: f32) -> V {
        let (pu, pv) = self.base_derivs(u, v);
        let n = norm(cross(pu, pv));
        if self.flip {
            scale(n, -1.0)
        } else {
            n
        }
    }

    /// Position (tile-local) and tile-relative height of lattice vertex `(i, j)`.
    fn place(&self, i: i64, j: i64) -> (V, f32) {
        let c = self.cells as f32;
        let (u, v) = (i as f32 / c, j as f32 / c);
        let hr = self.rel_height(i as usize, j as usize);
        (add(self.base_point(u, v), scale(self.base_normal(u, v), hr)), hr)
    }

    /// Position (tile-local) and tile-relative parent-band height of even lattice vertex `(i, j)` (LOD-015).
    fn place_parent(&self, i: i64, j: i64) -> (V, f32) {
        let c = self.cells as f32;
        let (u, v) = (i as f32 / c, j as f32 / c);
        let hr = self.parent_rel_height((i / 2) as usize, (j / 2) as usize);
        (add(self.base_point(u, v), scale(self.base_normal(u, v), hr)), hr)
    }

    /// What the vertex shader computes for vertex `vi` of the shared grid (grid vertices, then the four skirt runs): position,
    /// morph target, normal and heights, in the vertex format's terms.
    pub fn shade_vertex(&self, vi: usize) -> MeshVertex {
        let cells = self.cells as i64;
        let w = cells + 1;
        let grid = (w * w) as usize;
        let (i, j, skirt) = if vi < grid {
            (vi as i64 % w, vi as i64 / w, false)
        } else {
            let r = (vi - grid) as i64;
            let (k, t) = (r / w, r % w);
            match k {
                0 => (t, 0, true),
                1 => (t, cells, true),
                2 => (0, t, true),
                _ => (cells, t, true),
            }
        };
        let c = self.cells as f32;
        let n_own = self.base_normal(i as f32 / c, j as f32 / c);
        let (own_p, own_h) = self.place(i, j);
        let avg = |a: (i64, i64), b: (i64, i64)| {
            let (pa, ha) = self.place_parent(a.0, a.1);
            let (pb, hb) = self.place_parent(b.0, b.1);
            (scale(add(pa, pb), 0.5), (ha + hb) * 0.5)
        };
        let (cp, ch) = match (i & 1, j & 1) {
            (0, 0) => self.place_parent(i, j),
            (1, 0) => avg((i - 1, j), (i + 1, j)),
            (0, 1) => avg((i, j - 1), (i, j + 1)),
            _ => avg((i - 1, j - 1), (i + 1, j + 1)),
        };
        let (mut pos, mut cpos) = (own_p, cp);
        if skirt {
            let d = scale(n_own, self.skirt_depth);
            pos = sub(pos, d);
            cpos = sub(cpos, d);
        }
        let t = self.texels[j as usize * w as usize + i as usize];
        let normal = oct_decode(unpack_normal(t[1]));
        MeshVertex { pos, coarse: cpos, normal, height: self.h_origin + own_h, coarse_height: self.h_origin + ch }
    }

    /// Every vertex as the shader computes it, in the vertex format's order.
    pub fn shade_all(&self) -> Vec<MeshVertex> {
        (0..vertex_count(self.cells)).map(|vi| self.shade_vertex(vi)).collect()
    }
}
