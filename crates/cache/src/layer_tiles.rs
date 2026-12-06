//! The tile layer's shared pieces (STRM-065, STRM-083; the one bake path of ADR 0135): the kind of an L tile record, the version of its layout, the spec its key is made from, the quadtree id a tile is filed under, and
//! the row-delta count packing of its core. The legacy chain's pass-2 store, its bounded decoder, `StoreLayer` and `run_pass2` are retired (S-Erosion-8 E3); the new chain's record is [`crate::layer_l`].
//!
//! Record kind 13 ([`KIND_LAYER_TILE`]) is filed under the tile's id at the level whose grid is the tile grid (`2^level` tiles a face edge); its payload holds the core's `i16` counts of 0.25 m, each row as its
//! first count and the wrapping differences to the left neighbour, in a brotli stream (quality 5, 22-bit window; SPIKE-97).

use std::io::{Read, Write};

use planet_core::TileId;
use planet_generators::bake::tile::{dequantise, quantise, Pass2Params, TileGrid, TileId as PassTile};

use crate::key::Kind;
use crate::layer_store::LayerStoreError;

/// The kind byte of a tile's change.
pub const KIND_LAYER_TILE: u8 = Kind::LayerTile as u8;
/// Version of the tile record's layout and of the meaning of its key. History: 1 = counts in an lz4 block; 2 = row-delta counts in a brotli stream (codec 2); 3 = the new chain's local change L (codec
/// 3, [`crate::layer_l`]: K7's stats block, a key with the base's identity, no fill channel; architect D16; codec 4 adds the lakes' bowl to the water section, GEN-167).
pub const TILE_LAYER_VERSION: u32 = 3;
const BROTLI_QUALITY: u32 = 5;
const BROTLI_WINDOW_BITS: u32 = 22;
const BROTLI_BUFFER: usize = 64 * 1024;

/// What a tile layer is made of besides the bake it is beside.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TileLayerSpec {
    pub grid: TileGrid,
    pub params: Pass2Params,
    /// An identity of the inputs of the base field and the carve factor that the bake's key does not cover (the bake's `inputs_id`).
    pub inputs_id: u64,
    pub uses_factor: bool,
    /// Which rock fields the carves read (`RockFields::mask`: bit 0 the erodibility, bit 1 the uplift, bit 2 the runoff weights, bit 3 the vegetation factor), part of the key: a store written with other fields is another key (GEN-127).
    pub rock: u8,
    /// A digest of the six pass-1 face keys the tile was made from (the legacy chain's; the new chain writes zeros): part of the key bytes, so the key stays what it was.
    pub faces: [u8; 16],
}

impl TileLayerSpec {
    pub(crate) fn bytes(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(256);
        b.extend(TILE_LAYER_VERSION.to_le_bytes());
        b.extend(planet_generators::bake::BAKE_KERNEL_VERSION.to_le_bytes());
        b.extend(planet_generators::bake::PASS2_KERNEL_VERSION.to_le_bytes());
        for v in [self.grid.cells, self.grid.tile, self.grid.halo] {
            b.extend((v as u64).to_le_bytes());
        }
        b.extend(self.grid.radius_m.to_bits().to_le_bytes());
        let p = &self.params;
        for v in [
            p.carve.u_over_k,
            p.carve.k_dt,
            p.carve.epsilon,
            p.carve.breach_slope,
            p.carve.breach_max_m,
            p.carve.breach_height_scale_m,
            p.carve.sea_level,
            p.carve.max_area,
        ] {
            b.extend(v.to_bits().to_le_bytes());
        }
        b.push(u8::from(p.carve.incise_only));
        b.push(u8::from(p.carve.keep_pits));
        b.extend((p.carve.steps as u64).to_le_bytes());
        b.extend((p.carve.reroute_every as u64).to_le_bytes());
        let t = &p.thermal;
        for v in [t.theta_deg, t.perturb, t.k, t.min_excess, t.sea_level] {
            b.extend(v.to_bits().to_le_bytes());
        }
        b.extend((t.passes as u64).to_le_bytes());
        for v in [p.kc, p.zeta, p.local_area_cells, p.sea_level, p.pit_min_m] {
            b.extend(v.to_bits().to_le_bytes());
        }
        b.extend((p.pit_passes as u64).to_le_bytes());
        b.extend(p.seed.to_le_bytes());
        b.extend(self.inputs_id.to_le_bytes());
        b.push(u8::from(self.uses_factor));
        b.push(self.rock);
        b.extend(self.faces);
        b
    }
}

/// The tile a record is filed under: `2^level` tiles a face edge. Refused when the tiles a face edge are not a power of two.
pub fn layer_tile_id(grid: &TileGrid, id: PassTile) -> Result<TileId, LayerStoreError> {
    let n = grid.tiles_per_edge();
    if !n.is_power_of_two() {
        return Err(LayerStoreError(format!("{n} tiles a face edge is not a power of two: a tile cannot be filed under a quadtree id")));
    }
    TileId::new(id.face, n.trailing_zeros() as u8, id.ti, id.tj)
        .ok_or_else(|| LayerStoreError(format!("tile ({}, {}) of face {} is outside the {n} tiles a face edge", id.ti, id.tj, id.face.0)))
}

/// The counts stream of a `t x t` core of change in metres, as a layer tile record stores it (quantised to [`planet_generators::bake::tile::QUANT_STEP_M`], row deltas, brotli): the payload after the record's header,
/// for measuring a store of another chain's change (G-STORE, STRM-078). [`decode_change_core`] is its inverse up to the quantisation.
pub fn encode_change_core(change: &[f32], t: usize) -> Vec<u8> {
    assert_eq!(change.len(), t * t, "a core holds tile x tile cells");
    let raw = pack_counts(&quantise(change), t);
    let mut out = Vec::with_capacity(raw.len() / 2);
    {
        let mut w = brotli::CompressorWriter::new(&mut out, BROTLI_BUFFER, BROTLI_QUALITY, BROTLI_WINDOW_BITS);
        w.write_all(&raw).expect("writing to a vector");
    }
    out
}

/// The core of change in metres of an [`encode_change_core`] stream; an error text when it is damaged.
pub fn decode_change_core(stream: &[u8], t: usize) -> Result<Vec<f32>, String> {
    Ok(dequantise(&unpack_counts(stream, t)?))
}

/// The core's counts as bytes: little-endian, each row of `t` as its first count and the wrapping differences along the row.
pub(crate) fn pack_counts(counts: &[i16], t: usize) -> Vec<u8> {
    let mut raw = Vec::with_capacity(counts.len() * 2);
    for row in counts.chunks(t) {
        let mut prev = 0i16;
        for &c in row {
            raw.extend(c.wrapping_sub(prev).to_le_bytes());
            prev = c;
        }
    }
    raw
}

/// The counts of a brotli stream of `t x t` row-delta counts; an error text when the stream is damaged or does not hold exactly that many bytes (reading stops one byte past it).
pub(crate) fn unpack_counts(stream: &[u8], t: usize) -> Result<Vec<i16>, String> {
    let want = t * t * 2;
    let mut raw = Vec::with_capacity(want);
    brotli::Decompressor::new(stream, BROTLI_BUFFER)
        .take(want as u64 + 1)
        .read_to_end(&mut raw)
        .map_err(|e| format!("its counts do not decompress: {e}"))?;
    if raw.len() != want {
        return Err(format!("{} bytes of counts{}, expected {want}", raw.len(), if raw.len() > want { " or more" } else { "" }));
    }
    let mut counts = Vec::with_capacity(t * t);
    for row in raw.as_chunks::<2>().0.chunks(t) {
        let mut acc = 0i16;
        for d in row {
            acc = acc.wrapping_add(i16::from_le_bytes(*d));
            counts.push(acc);
        }
    }
    Ok(counts)
}
