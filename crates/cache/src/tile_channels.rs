//! The driver channels of an L tile as a stored kind (S-Erosion-8 E2, GEN-208, STRM-088, ADR 0135): one record of [`KIND_TILE_CHANNELS`] (21) per L tile, filed under the tile's quadtree id in the key family and the commit of the L tile.
//!
//! Four planes, three u8 and one u16 (GEN-213, STRM-089): the deposited depth on the tile's local grid (GEN-111's square-root code), and the drainage area and the moisture on the regional grid of the tile (`tile / ratio` cells a side; GEN-208's codes). The erosion
//! depth is not a plane: it is derived from the deposit plane and the tile's change, [`erosion_depth_m`] (STRM-075's definition, ADR 0135).
//!
//! The payload is `codec (u8) | tile (u32 LE, local cells a side) | ratio (u32 LE, local cells to a regional cell) | channels version (u32 LE) | key (16 bytes) |` a brotli stream (quality 5, window 22 bits) of the four planes one
//! after the other, each row as its first value and the wrapping differences along the row (a u16 as little-endian bytes): deposit `tile x tile`, area and moisture `tile / ratio` squared, fill `tile x tile`.
//! A record found under another key than the one the commit names is an error naming both keys, never mixed (STRM-072).

use std::io::{Read, Write};

use planet_generators::bake::tile::TileId as PassTile;
use planet_generators::drivers::TILE_CHANNELS_VERSION;

use crate::global_store::GlobalWorld;
use crate::key::{cache_key, CacheKey, Kind, PARAM_RESOLUTION, PARAM_TILE_CHANNELS};
use crate::layer_l::LTileSpec;
use crate::layer_store::LayerStoreError;
use crate::layer_tiles::layer_tile_id;
use crate::pack::{Record, TileStore};

/// The kind byte of a tile's channel record.
pub const KIND_TILE_CHANNELS: u8 = Kind::TileChannels as u8;
/// The codec byte of a channel record: 2 is the four planes (the fill plane of GEN-213 joined the deposit, the area and the moisture); codec 1 (three planes, channels version 1) is refused naming both.
pub const CHANNELS_CODEC: u8 = 2;
const IMPLEMENTATION_ID: &str = "layer-tile-channels";
const BROTLI_QUALITY: u32 = 5;
const BROTLI_WINDOW_BITS: u32 = 22;
const BROTLI_BUFFER: usize = 64 * 1024;
const HEADER_LEN: usize = 1 + 4 + 4 + 4 + 16;

/// The channels of one tile as read or to be written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TileChannels {
    /// Local cells to a regional cell.
    pub ratio: u32,
    /// The deposited depth of the core, GEN-111's code, row-major `tile x tile`.
    pub deposit: Vec<u8>,
    /// The drainage area's code (GEN-208) on the regional cells of the tile, row-major `tile / ratio` a side.
    pub area: Vec<u8>,
    /// The moisture's code (GEN-208) on the regional cells of the tile.
    pub moisture: Vec<u8>,
    /// The fill depth of the core (GEN-213): how far each cell lies below the spill level of its basin, as 16-bit codes of 0.25 m (`fill_code`), row-major `tile x tile`; 0 on lake water and bowl cells.
    pub fill: Vec<u16>,
}

/// The erosion depth at a cell in metres, STRM-075's definition: `max(0, deposited - (change + pit))` with `deposited` the decoded deposit plane, `change` the tile's decoded change (kind 13) before the coast fade and before overrides, as STRM-075's reader on main reads it, and `pit` the fill depth where the commit has a fill plane (0 where it has none). It is exact where no stage raised the cell and short by the raise where one did (GEN-111 Detail).
pub fn erosion_depth_m(deposit_code: u8, change_m: f32, pit_m: f32) -> f32 {
    (planet_generators::bake::tile::depth_m(deposit_code) - (change_m + pit_m)).max(0.0)
}

/// The key of the channel record of a tile: the L tile's key family with the codes' version and the regional ratio.
pub fn tile_channels_key(world: &GlobalWorld, res: u32, spec: &LTileSpec, ratio: u32, id: PassTile) -> Result<CacheKey, LayerStoreError> {
    let tile = layer_tile_id(&spec.grid, id)?;
    let mut inputs = world.base_key_inputs(Kind::TileChannels, tile, res, IMPLEMENTATION_ID);
    inputs.output_params.insert(PARAM_RESOLUTION, (spec.grid.tile as u32).to_le_bytes().to_vec());
    let mut b = spec.bytes();
    b.extend(TILE_CHANNELS_VERSION.to_le_bytes());
    b.extend(ratio.to_le_bytes());
    inputs.output_params.insert(PARAM_TILE_CHANNELS, b);
    Ok(cache_key(&inputs))
}

fn row_deltas(plane: &[u8], w: usize, out: &mut Vec<u8>) {
    for row in plane.chunks(w) {
        let mut prev = 0u8;
        for &v in row {
            out.push(v.wrapping_sub(prev));
            prev = v;
        }
    }
}

/// The u16 plane as little-endian bytes, each row as its first value and the wrapping differences along the row.
fn row_deltas_u16(plane: &[u16], w: usize, out: &mut Vec<u8>) {
    for row in plane.chunks(w) {
        let mut prev = 0u16;
        for &v in row {
            out.extend(v.wrapping_sub(prev).to_le_bytes());
            prev = v;
        }
    }
}

fn undo_row_deltas_u16(raw: &[u8], w: usize) -> Vec<u16> {
    let mut out = Vec::with_capacity(raw.len() / 2);
    for row in raw.chunks(2 * w) {
        let mut prev = 0u16;
        for d in row.as_chunks::<2>().0 {
            prev = prev.wrapping_add(u16::from_le_bytes([d[0], d[1]]));
            out.push(prev);
        }
    }
    out
}

fn undo_row_deltas(raw: &[u8], w: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len());
    for row in raw.chunks(w) {
        let mut prev = 0u8;
        for &d in row {
            prev = prev.wrapping_add(d);
            out.push(prev);
        }
    }
    out
}

/// The record of a tile's channels. The planes' lengths must match the tile and the ratio.
pub fn tile_channels_record(
    world: &GlobalWorld,
    res: u32,
    spec: &LTileSpec,
    id: PassTile,
    channels: &TileChannels,
) -> Result<Record, LayerStoreError> {
    let t = spec.grid.tile;
    let r = channels.ratio as usize;
    if r == 0 || !t.is_multiple_of(r) {
        return Err(LayerStoreError(format!(
            "{t} local cells a tile side are not a whole number of the regional cells of {r} local cells"
        )));
    }
    let h = t / r;
    if channels.deposit.len() != t * t || channels.area.len() != h * h || channels.moisture.len() != h * h || channels.fill.len() != t * t {
        return Err(LayerStoreError(format!(
            "the planes of tile {}/{}/{} hold {}, {}, {} and {} cells; {} (local, twice) and {h} x {h} (regional, twice) are expected",
            id.face.0,
            id.ti,
            id.tj,
            channels.deposit.len(),
            channels.area.len(),
            channels.moisture.len(),
            channels.fill.len(),
            t * t
        )));
    }
    let key = tile_channels_key(world, res, spec, channels.ratio, id)?;
    let mut raw = Vec::with_capacity(3 * t * t + 2 * h * h);
    row_deltas(&channels.deposit, t, &mut raw);
    row_deltas(&channels.area, h, &mut raw);
    row_deltas(&channels.moisture, h, &mut raw);
    row_deltas_u16(&channels.fill, t, &mut raw);
    let mut payload = Vec::with_capacity(HEADER_LEN + raw.len() / 4);
    payload.push(CHANNELS_CODEC);
    payload.extend((t as u32).to_le_bytes());
    payload.extend(channels.ratio.to_le_bytes());
    payload.extend(TILE_CHANNELS_VERSION.to_le_bytes());
    payload.extend(key.0);
    {
        let mut w = brotli::CompressorWriter::new(&mut payload, BROTLI_BUFFER, BROTLI_QUALITY, BROTLI_WINDOW_BITS);
        w.write_all(&raw).expect("writing to a vector");
    }
    Ok(Record {
        key,
        kind: KIND_TILE_CHANNELS,
        tile: layer_tile_id(&spec.grid, id)?,
        generator_version: planet_generators::global::GLOBAL_VERSION,
        hash_version: planet_core::hash::HASH_VERSION,
        node_set_id: world.node_set_id(),
        payload,
    })
}

/// The channel record stored under `key`: `Ok(None)` when the store holds none under it; an error naming the record when it is damaged or made for another tile size or version.
pub fn load_tile_channels_keyed(
    store: &TileStore,
    spec: &LTileSpec,
    id: PassTile,
    key: CacheKey,
) -> Result<Option<TileChannels>, LayerStoreError> {
    let tile = layer_tile_id(&spec.grid, id)?;
    let what = |why: String| {
        LayerStoreError(format!("channels of tile {}/{}/{} (record kind {KIND_TILE_CHANNELS}) key {key}: {why}", id.face.0, id.ti, id.tj))
    };
    let Some(rec) = store.get(KIND_TILE_CHANNELS, tile, key).map_err(|e| what(e.to_string()))? else { return Ok(None) };
    let p = &rec.payload;
    let t = spec.grid.tile;
    if p.len() < HEADER_LEN || p[0] != CHANNELS_CODEC {
        let found = p.first().map_or("an empty payload".to_string(), |c| format!("codec {c}"));
        return Err(what(format!("a payload of {} bytes with {found}; this build reads codec {CHANNELS_CODEC}", p.len())));
    }
    let u32_at = |a: usize| u32::from_le_bytes(p[a..a + 4].try_into().expect("four bytes"));
    let (stored_tile, ratio, version) = (u32_at(1) as usize, u32_at(5), u32_at(9));
    if stored_tile != t {
        return Err(what(format!("it holds a tile of {stored_tile} cells a side, the layout says {t}")));
    }
    if version != TILE_CHANNELS_VERSION {
        return Err(what(format!("it holds channels version {version}, this build reads {TILE_CHANNELS_VERSION}")));
    }
    if ratio == 0 || !t.is_multiple_of(ratio as usize) {
        return Err(what(format!("its regional ratio {ratio} does not divide the tile side {t}")));
    }
    if p[13..29] != key.0 {
        return Err(what("its payload names another key than its record".into()));
    }
    let h = t / ratio as usize;
    let want = 3 * t * t + 2 * h * h;
    let mut raw = Vec::with_capacity(want);
    brotli::Decompressor::new(&p[HEADER_LEN..], BROTLI_BUFFER)
        .take(want as u64 + 1)
        .read_to_end(&mut raw)
        .map_err(|e| what(format!("its planes cannot be decoded: {e}")))?;
    if raw.len() != want {
        return Err(what(format!("its planes hold {} bytes, {want} are expected", raw.len())));
    }
    Ok(Some(TileChannels {
        ratio,
        deposit: undo_row_deltas(&raw[..t * t], t),
        area: undo_row_deltas(&raw[t * t..t * t + h * h], h),
        moisture: undo_row_deltas(&raw[t * t + h * h..t * t + 2 * h * h], h),
        fill: undo_row_deltas_u16(&raw[t * t + 2 * h * h..], t),
    }))
}

/// The channels of `id` under the key `commit_key` that a commit names (`None` when the commit names none for the tile): an error naming both keys when the key this build and `spec` make for the tile is another.
pub fn read_tile_channels(
    store: &TileStore,
    world: &GlobalWorld,
    res: u32,
    spec: &LTileSpec,
    ratio: u32,
    named: Option<CacheKey>,
    id: PassTile,
) -> Result<Option<TileChannels>, LayerStoreError> {
    let Some(named) = named else { return Ok(None) };
    let want = tile_channels_key(world, res, spec, ratio, id)?;
    if named != want {
        return Err(LayerStoreError(format!(
            "the commit names key {named} for the channels of tile {}/{}/{}, this reader's spec makes {want}: the commit was written for another base, parameters or version",
            id.face.0, id.ti, id.tj
        )));
    }
    load_tile_channels_keyed(store, spec, id, named)?.map(Some).ok_or_else(|| {
        LayerStoreError(format!(
            "the commit names the channels of tile {}/{}/{} (key {named}) but the store holds no record of them",
            id.face.0, id.ti, id.tj
        ))
    })
}
