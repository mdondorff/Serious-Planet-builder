//! The climate field of a tile (ADR 0039 point 2, GEN-021): temperature and precipitation at 9 x 9 points of the tile, two `f16`
//! channels, 324 bytes per tile. A **field** (ADR 0035 point 1): the cache stores it with the tile and keys it, so it has its own
//! implementation id and version, uses `libm`/integer lattice arithmetic only, and is bit-exact across runs, thread counts and
//! operating systems (CON-14). The GPU only decodes the stored values (an exact `f16` to `f32` conversion) and interpolates them
//! for display (presentation data).
//!
//! Where the values come from: the global bake, read with the integer reader of ADR 0027 ([`read_tile_sample`], a tile-array
//! consumer): texel `(a, b)` of the tile is the bake's value at tile sample `(a, b)` of a tile grid of 8 cells per edge, so
//! the 9 x 9 points sit on the tile square including its border and two neighbouring tiles agree on their shared border texels
//! (the reader is face-edge symmetric; its halo rule is never needed because every position is inside the tile). The reader's
//! The rain of the far levels has a second form, off today: the mean over the texel's footprint ([`FarRain`]).
//! [`READER_VERSION`] and [`GLOBAL_VERSION`] enter the field's version word ([`climate_version_word`]) and so every mesh key.
//! A field without a bake (the reference generator, synthetic test fields) takes the analytic global-coarse function of its seed
//! at the same directions ([`analytic_climate`]), a pure function of `(seed, direction)`.
//!
//! The temperature is the temperature at sea level T0 (GEN-220): a bake's lattice temperature carries the bake's own elevation, so it is converted to T0 per lattice sample before the reader
//! ([`SeaLevelLattice`]), and the fragment applies the lapse with its own height ([`ClimateTexture::sample_at`], the same constant as the shader's).
//!
//! The stored value is the `f16` rounding (round to nearest, ties to even) of the reader's `f32`. That rounding is part of the
//! definition: the field *is* the rounded value, so CPU and GPU agree exactly (the GPU decode is exact). Against the bake the
//! rounding costs at most `2^-11` of the value (0.016 degrees below 32 degrees C, 0.03 above; 2 mm per 1,000 mm of rain, 4 mm above
//! 2,048 mm), the declared quantisation of the field (GEN-021).

use crate::global::{
    gather_cells, lapse_c, read_direction, read_tile_sample, sample, temperature_c, GlobalSample, LatticeSource, ReadError, GLOBAL_VERSION,
    READER_VERSION,
};
use planet_core::cube::{FaceMapping, TangentWarp};
use planet_core::hash::hash_u64s;
use planet_core::{Face, TileId, Vec3};

/// Bump whenever any output of this module changes (ADR 0006): the layout of the texture, the sampling positions, the rounding. History: 1 = the temperature at the bake's own elevation; 2 = the temperature at
/// sea level, the lapse applied at the fragment with its own height (GEN-220).
pub const CLIMATE_VERSION: u32 = 2;
/// Names this implementation in cache keys (CON-07).
pub const CLIMATE_IMPLEMENTATION_ID: &str = "cpu-climate-v1";

/// Texels along one edge of the climate texture (cells + 1).
pub const CLIMATE_EDGE: usize = 9;
/// Cells of the tile grid the texture is read on: texel `(a, b)` is tile sample `(a, b)` of an 8-cell grid.
pub const CLIMATE_CELLS: u32 = 8;
/// Texels of the texture.
pub const CLIMATE_TEXELS: usize = CLIMATE_EDGE * CLIMATE_EDGE;
/// Bytes of one tile's climate: two `f16` per texel.
pub const CLIMATE_BYTES: usize = CLIMATE_TEXELS * 4;
/// A compact tile has at least this many cells per edge (GEN-019): the climate no longer rides in the texels, the minimum stays so
/// that the cells 16 configurations and their pool arithmetic are unchanged.
pub const CLIMATE_MIN_COMPACT_CELLS: u32 = 16;

/// How the rain of a tile at level [`RAIN_MEAN_MAX_LEVEL`] and coarser is taken from the bake (GEN-021).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FarRain {
    /// The bake's value at the texel's lattice point. The rain of a mountain range is narrower than the texels of levels 3 to 5 (156, 78 and 39 km on the Earth), so a range shows as dots where a
    /// lattice point happens to hit it, and other dots at the next level.
    Point,
    /// The mean over the texel's footprint ([`rain_footprint`]).
    Mean,
}

/// The rain of a product's far tiles. [`FarRain::Mean`] lands switched off (ADR 0118 point 2); a change of this constant raises [`CLIMATE_VERSION`].
pub const FAR_RAIN: FarRain = FarRain::Point;
/// Tiles at this level and coarser take the footprint mean with [`FarRain::Mean`]: from level 6 on the texels are as fine as the lattice of the rain ([`crate::orography::OROGRAPHY_CELLS`], 512 cells a face
/// edge), so a point sample misses nothing.
pub const RAIN_MEAN_MAX_LEVEL: u8 = 5;
/// Points on one edge of a texel's footprint: at level 3 they are one cell of the rain's lattice apart.
pub const RAIN_MEAN_POINTS: usize = 8;

/// The directions of the footprint of the texel at the unit direction `d` of a tile of `level`: `RAIN_MEAN_POINTS` squared centres of an equal split of the square of one texel round `d` in the tangent
/// plane, east and north. A function of `d` and the level alone, never of the tile or the face, so two tiles of one level that share a border texel average the same points bit for bit, across a face edge
/// too (COORD-007: the shared direction has one set of bits).
pub fn rain_footprint(d: Vec3, level: u8) -> [Vec3; RAIN_MEAN_POINTS * RAIN_MEAN_POINTS] {
    let texel = core::f64::consts::FRAC_PI_2 / (f64::from(CLIMATE_CELLS) * (1u64 << level) as f64);
    let (east, north) = crate::coarsehorizon::geographic_frame(d);
    let off = |s: usize| texel * (-0.5 + (2 * s + 1) as f64 / (2 * RAIN_MEAN_POINTS) as f64);
    std::array::from_fn(|k| (d + east * off(k % RAIN_MEAN_POINTS) + north * off(k / RAIN_MEAN_POINTS)).normalized())
}

/// `f32` to `f16` bits, round to nearest, ties to even; overflow gives infinity (the climate never reaches it: 65,504 is the
/// largest finite value).
pub fn f16_from_f32(x: f32) -> u16 {
    let b = x.to_bits();
    let sign = ((b >> 16) & 0x8000) as u16;
    let exp = ((b >> 23) & 0xff) as i32;
    let mant = b & 0x007f_ffff;
    if exp == 0xff {
        return sign | 0x7c00 | if mant != 0 { 0x0200 } else { 0 };
    }
    let e = exp - 127 + 15;
    if e >= 31 {
        return sign | 0x7c00;
    }
    if e <= 0 {
        if e < -10 {
            return sign;
        }
        let m = mant | 0x0080_0000;
        let shift = (14 - e) as u32;
        let half = m >> shift;
        let rem = m & ((1 << shift) - 1);
        let tie = 1u32 << (shift - 1);
        let up = rem > tie || (rem == tie && half & 1 == 1);
        return sign | (half + u32::from(up)) as u16;
    }
    let r = ((e as u32) << 10) | (mant >> 13);
    let rem = mant & 0x1fff;
    let up = rem > 0x1000 || (rem == 0x1000 && r & 1 == 1);
    sign | (r + u32::from(up)) as u16
}

/// `f16` bits to `f32`, exact.
pub fn f16_to_f32(h: u16) -> f32 {
    let sign = u32::from(h & 0x8000) << 16;
    let exp = u32::from((h >> 10) & 0x1f);
    let mant = u32::from(h & 0x03ff);
    let bits = match (exp, mant) {
        (0, 0) => sign,
        (0, m) => {
            // Subnormal: m * 2^-24 with the highest set bit p, normalised: 1.xxx * 2^(p - 24).
            let p = 31 - m.leading_zeros();
            sign | ((p + 103) << 23) | (((m << (10 - p)) & 0x03ff) << 13)
        }
        (0x1f, 0) => sign | 0x7f80_0000,
        (0x1f, m) => sign | 0x7f80_0000 | (m << 13),
        (e, m) => sign | ((e + 127 - 15) << 23) | (m << 13),
    };
    f32::from_bits(bits)
}

/// The climate of one tile: temperature (degrees C) and precipitation (mm per year) as `f16` bits at 9 x 9 points, row `b`
/// major (`index = 9 b + a`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClimateTexture {
    pub temperature: [u16; CLIMATE_TEXELS],
    pub precipitation: [u16; CLIMATE_TEXELS],
}

impl Default for ClimateTexture {
    fn default() -> Self {
        Self { temperature: [0; CLIMATE_TEXELS], precipitation: [0; CLIMATE_TEXELS] }
    }
}

impl ClimateTexture {
    /// The texture of 32-bit values, rounded once to `f16`.
    pub fn from_f32(temperature_c: &[f32; CLIMATE_TEXELS], precipitation_mm: &[f32; CLIMATE_TEXELS]) -> Self {
        Self { temperature: temperature_c.map(f16_from_f32), precipitation: precipitation_mm.map(f16_from_f32) }
    }

    /// Temperature in degrees C and precipitation in mm at texel `(a, b)`, decoded exactly.
    pub fn texel(&self, a: usize, b: usize) -> (f32, f32) {
        let k = b * CLIMATE_EDGE + a;
        (f16_to_f32(self.temperature[k]), f16_to_f32(self.precipitation[k]))
    }

    /// The bytes the pack stores: per texel the temperature then the precipitation, each `f16` little endian.
    pub fn to_bytes(&self) -> [u8; CLIMATE_BYTES] {
        let mut out = [0u8; CLIMATE_BYTES];
        for k in 0..CLIMATE_TEXELS {
            out[4 * k..4 * k + 2].copy_from_slice(&self.temperature[k].to_le_bytes());
            out[4 * k + 2..4 * k + 4].copy_from_slice(&self.precipitation[k].to_le_bytes());
        }
        out
    }

    /// Inverse of [`to_bytes`](ClimateTexture::to_bytes).
    pub fn from_bytes(bytes: &[u8; CLIMATE_BYTES]) -> Self {
        let mut t = Self::default();
        for k in 0..CLIMATE_TEXELS {
            t.temperature[k] = u16::from_le_bytes([bytes[4 * k], bytes[4 * k + 1]]);
            t.precipitation[k] = u16::from_le_bytes([bytes[4 * k + 2], bytes[4 * k + 3]]);
        }
        t
    }

    /// The climate block of a compact slot (GEN-025): per texel one word, the temperature `f16` in the low half and the
    /// precipitation `f16` in the high half.
    pub fn to_words(&self) -> [u32; CLIMATE_TEXELS] {
        std::array::from_fn(|k| u32::from(self.temperature[k]) | u32::from(self.precipitation[k]) << 16)
    }

    /// Inverse of [`to_words`](ClimateTexture::to_words).
    pub fn from_words(words: &[u32; CLIMATE_TEXELS]) -> Self {
        Self {
            temperature: std::array::from_fn(|k| (words[k] & 0xffff) as u16),
            precipitation: std::array::from_fn(|k| (words[k] >> 16) as u16),
        }
    }

    /// Bilinear interpolation at tile coordinates `(u, v)` in `[0, 1]` (clamped), in `f32` with `mix(a, b, t) = a (1 - t) + b t`:
    /// what the fragment stage computes (the CPU mirror of the GPU lookup; presentation data).
    pub fn sample(&self, u: f32, v: f32) -> (f32, f32) {
        let e = (CLIMATE_EDGE - 1) as f32;
        let (x, y) = (u.clamp(0.0, 1.0) * e, v.clamp(0.0, 1.0) * e);
        let (a, b) = ((x as usize).min(CLIMATE_EDGE - 2), (y as usize).min(CLIMATE_EDGE - 2));
        let (wx, wy) = (x - a as f32, y - b as f32);
        let mix = |p: f32, q: f32, t: f32| p * (1.0 - t) + q * t;
        let at = |a: usize, b: usize| self.texel(a, b);
        let (t00, t10, t01, t11) = (at(a, b), at(a + 1, b), at(a, b + 1), at(a + 1, b + 1));
        (mix(mix(t00.0, t10.0, wx), mix(t01.0, t11.0, wx), wy), mix(mix(t00.1, t10.1, wx), mix(t01.1, t11.1, wx), wy))
    }

    /// The climate at tile coordinates `(u, v)` for a point `height_m` above the datum (GEN-220): the temperature is the block's T0 at `(u, v)` less the lapse of that height
    /// ([`lapse_c`], one constant with the terrain shader's), the precipitation is [`sample`](ClimateTexture::sample)'s. What the fragment stage computes with its own height.
    pub fn sample_at(&self, u: f32, v: f32, height_m: f64) -> (f32, f32) {
        let (t0, p) = self.sample(u, v);
        (t0 - lapse_c(height_m) as f32, p)
    }

    /// The value the vertex format carries for grid vertex `(i, j)` of a tile of `cells` cells (skirt vertices take their border
    /// vertex's): [`sample`](ClimateTexture::sample) at `(i / cells, j / cells)`, rounded once to `f16`. Presentation data derived
    /// at upload time; the stored field is the 9 x 9 texture.
    pub fn vertex_value(&self, i: u32, j: u32, cells: u32) -> [u16; 2] {
        let c = cells as f32;
        let (t, p) = self.sample(i as f32 / c, j as f32 / c);
        [f16_from_f32(t), f16_from_f32(p)]
    }

    /// Hash of the exact bits, for known-answer tests (CON-14).
    pub fn content_hash(&self) -> u64 {
        let v: Vec<u64> = self.temperature.iter().chain(&self.precipitation).map(|&h| u64::from(h)).collect();
        hash_u64s(0x636c_696d, &v)
    }
}

/// The version word folded into the keys of a field that reads the bake: the climate version, the reader version and the bake
/// format version (ADR 0039 point 2: `READER_VERSION` folds into this field's version).
pub fn climate_version_word() -> u64 {
    let mut v = vec![u64::from(CLIMATE_VERSION), u64::from(READER_VERSION), u64::from(GLOBAL_VERSION)];
    v.extend(crate::height::fold_str(CLIMATE_IMPLEMENTATION_ID));
    hash_u64s(0x636c_7672, &v)
}

/// The version word of the climate a field without a bake takes from its own heights ([`height_climate`]): the climate version and that function's version. It does
/// not fold `GLOBAL_VERSION`: the climate of such a field is not a function of the generator (GEN-021).
pub fn analytic_version_word() -> u64 {
    let mut v = vec![u64::from(CLIMATE_VERSION), u64::from(HEIGHT_CLIMATE_VERSION)];
    v.extend(crate::height::fold_str(CLIMATE_IMPLEMENTATION_ID));
    hash_u64s(0x636c_7674, &v)
}

/// The version of [`height_climate`]'s function. History: 1 = the global-coarse climate formula ([`crate::global::climate_from_elevation`]) over the field's own heights; 2 = the same formula at sea
/// level (GEN-220: the block holds T0, the fragment applies the lapse with its own height).
pub const HEIGHT_CLIMATE_VERSION: u32 = 2;

/// The climate of tile `id` for a field with no bake: the global-coarse climate formula at the texel directions with the field's OWN seed, at sea level (no inland measure), not the generator's world
/// (GEN-021, GEN-220: the temperature is T0, so the field's heights do not enter). A pure function of `(seed, mapping, tile)`.
pub fn height_climate(seed: u64, map: &dyn FaceMapping, id: TileId) -> ClimateTexture {
    let (mut t, mut p) = ([0f32; CLIMATE_TEXELS], [0f32; CLIMATE_TEXELS]);
    for b in 0..CLIMATE_EDGE {
        for a in 0..CLIMATE_EDGE {
            let d = id.sample_direction(map, CLIMATE_CELLS, a as u32, b as u32);
            let (temperature, precipitation) = crate::global::climate_from_elevation(seed, d, 0.0, 0.0);
            t[b * CLIMATE_EDGE + a] = temperature;
            p[b * CLIMATE_EDGE + a] = precipitation;
        }
    }
    ClimateTexture::from_f32(&t, &p)
}

/// The climate of tile `id` read from the bake `src` (ADR 0027 integer reader). An unreadable block is an error naming it, never a
/// default.
pub fn climate_tile(src: &dyn LatticeSource, id: TileId) -> Result<ClimateTexture, ReadError> {
    // The 81 reads are gathered by block like the heights of a tile (GEN-020): a block is decoded once however small the cache.
    match gather_cells(src, &|g| {
        let _ = climate_tile_direct(g, id);
    }) {
        Some(table) => climate_tile_direct(&table, id),
        None => climate_tile_direct(src, id),
    }
}

/// [`climate_tile`] reading `src` cell by cell as the reader asks: what a caller that has already gathered the cells (a tile
/// builder that gathers its heights and its climate together, `HeightField::heights_and_climate`) runs against its table.
pub fn climate_tile_direct(src: &dyn LatticeSource, id: TileId) -> Result<ClimateTexture, ReadError> {
    climate_tile_direct_with(src, id, FAR_RAIN)
}

/// [`climate_tile_direct`] with the rain of the far tiles taken as `far_rain` says; the temperature is the lattice point's in both.
pub fn climate_tile_direct_with(src: &dyn LatticeSource, id: TileId, far_rain: FarRain) -> Result<ClimateTexture, ReadError> {
    let src = &SeaLevelLattice(src);
    let mean = far_rain == FarRain::Mean && id.level() <= RAIN_MEAN_MAX_LEVEL;
    let (mut t, mut p) = ([0f32; CLIMATE_TEXELS], [0f32; CLIMATE_TEXELS]);
    for b in 0..CLIMATE_EDGE {
        for a in 0..CLIMATE_EDGE {
            let s = read_tile_sample(src, id, CLIMATE_CELLS, a as i64, b as i64)?;
            t[b * CLIMATE_EDGE + a] = s.temperature_c;
            p[b * CLIMATE_EDGE + a] = if mean {
                let points = rain_footprint(id.sample_direction(&TangentWarp, CLIMATE_CELLS, a as u32, b as u32), id.level());
                let mut sum = 0.0;
                for q in points {
                    sum += f64::from(read_direction(src, &TangentWarp, q)?.precipitation_mm);
                }
                (sum / points.len() as f64) as f32
            } else {
                s.precipitation_mm
            };
        }
    }
    Ok(ClimateTexture::from_f32(&t, &p))
}

/// The climate of tile `id` from the GENERATOR's global-coarse field of `seed` at the texel directions ([`sample`]): what a field that renders the generator's own world
/// without a bake takes, with the temperature at sea level (GEN-220). A field of its own heights (the reference generator, synthetic fields) takes [`height_climate`]. A pure function of `(seed, mapping, tile)`.
pub fn analytic_climate(seed: u64, map: &dyn FaceMapping, id: TileId) -> ClimateTexture {
    let (mut t, mut p) = ([0f32; CLIMATE_TEXELS], [0f32; CLIMATE_TEXELS]);
    for b in 0..CLIMATE_EDGE {
        for a in 0..CLIMATE_EDGE {
            let d = id.sample_direction(map, CLIMATE_CELLS, a as u32, b as u32);
            let s = sample(seed, d);
            t[b * CLIMATE_EDGE + a] = temperature_c(seed, d, 0.0) as f32;
            p[b * CLIMATE_EDGE + a] = s.precipitation_mm;
        }
    }
    ClimateTexture::from_f32(&t, &p)
}

/// A lattice source whose samples carry the temperature at sea level T0 (GEN-220) in place of the bake's: the bake made its temperature with its own elevation `e`, so each sample is converted to
/// `T + lapse_c(e)` with the elevation the source gives, the body's relief scale included. The mesh is built from the same scaled elevations, so the fragment's lapse at the mesh height gives back the bake's own
/// temperature and a relief scale moves no climate (GEN-033: the climate is the bake's own). Every other channel and every hint is the source's, so the reader (the integer position, the face-edge symmetry, the
/// gathered batch of GEN-020) is untouched.
pub struct SeaLevelLattice<'a>(pub &'a dyn LatticeSource);

impl LatticeSource for SeaLevelLattice<'_> {
    fn res(&self) -> u32 {
        self.0.res()
    }
    fn at(&self, face: Face, i: u32, j: u32) -> Result<GlobalSample, ReadError> {
        let mut s = self.0.at(face, i, j)?;
        s.temperature_c = (f64::from(s.temperature_c) + lapse_c(f64::from(s.elevation_m))) as f32;
        Ok(s)
    }
    fn block_cells(&self) -> u32 {
        self.0.block_cells()
    }
    fn relief_scale(&self) -> f64 {
        self.0.relief_scale()
    }
    fn records_reads(&self) -> bool {
        self.0.records_reads()
    }
    fn class_source(&self) -> Option<std::sync::Arc<crate::bake::inputs::BakeInputs>> {
        self.0.class_source()
    }
}
