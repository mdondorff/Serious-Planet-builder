//! The planet's rain map (GEN-243): the precipitation of the global bake on one lattice of at most 512 cells a face edge, the lattice of the orographic
//! climate. A tile stores its rain at 9 x 9 lattice points (GEN-021): 156, 78 and 39 km apart at levels 3, 4 and 5 on the Earth, while the rain of a mountain
//! range is 20 to 60 km wide, so a far tile shows a range as dots that change with the level. The far tiles are drawn with this map instead; from level 6 on a
//! tile's own points are as close as the map's and it is not needed.
//!
//! The values are the tiles' own: a node holds the f16 code a tile stores at that lattice point. So the map is checked against any tile it covers
//! ([`RainMap::agrees`]): the 81 points of a far tile are 81 nodes of the map, and a tile built from other rain than the map differs in its fingerprint.

use crate::climate::{f16_from_f32, f16_to_f32, CLIMATE_CELLS, CLIMATE_EDGE, CLIMATE_TEXELS};
use crate::global::{LatticeSource, ReadError};
use planet_core::hash::hash_u64s;
use planet_core::par::{self, Par};
use planet_core::{Face, TileId};

/// Bump whenever the map of a bake changes its values.
pub const RAIN_MAP_VERSION: u32 = 1;
/// Cells a face edge at most: the lattice of the orographic climate ([`crate::orography::OROGRAPHY_CELLS`]).
pub const RAIN_MAP_CELLS: u32 = crate::orography::OROGRAPHY_CELLS as u32;
/// The finest level drawn with the map: at the next one the 9 x 9 points of a tile are the map's nodes.
pub const RAIN_MAP_MAX_LEVEL: u8 = 5;

/// Tiles a face edge at [`RAIN_MAP_MAX_LEVEL`].
const SIDE: u32 = 1 << RAIN_MAP_MAX_LEVEL;

/// The rain of a planet: `(cells + 1)^2` f16 codes in millimetres a year per face, row-major (`i` fastest), the faces in order.
#[derive(Clone, Debug)]
pub struct RainMap {
    cells: u32,
    codes: Vec<u16>,
    key: u64,
    /// The least and the greatest code over each tile of [`RAIN_MAP_MAX_LEVEL`] (codes of non-negative f16 numbers order as the numbers do).
    bounds: Vec<(u16, u16)>,
}

/// The nodes a map of a bake of `res` cells holds on a face edge less one, or `None` when the bake's lattice does not contain such a map.
pub fn map_cells(res: u32) -> Option<u32> {
    match res {
        0 => None,
        r if r <= RAIN_MAP_CELLS => Some(r),
        r if r.is_multiple_of(RAIN_MAP_CELLS) => Some(RAIN_MAP_CELLS),
        _ => None,
    }
}

/// The fingerprint of the rain a tile stores: a hash of its 81 f16 codes in the order of the climate block.
pub fn rain_fingerprint(codes: &[u16; CLIMATE_TEXELS]) -> u64 {
    hash_u64s(0x7261_696e, &codes.map(u64::from))
}

impl RainMap {
    /// The map of `codes`; refuses a wrong count and a code that is no finite non-negative number.
    pub fn from_codes(cells: u32, codes: Vec<u16>) -> Result<RainMap, String> {
        if map_cells(cells) != Some(cells) {
            return Err(format!("a rain map of {cells} cells a face edge: 1 to {RAIN_MAP_CELLS}"));
        }
        let edge = cells as usize + 1;
        if codes.len() != 6 * edge * edge {
            return Err(format!("{} codes, a rain map of {cells} cells holds {}", codes.len(), 6 * edge * edge));
        }
        if let Some(k) = codes.iter().position(|c| *c >= 0x7c00) {
            return Err(format!("node {k} of the rain map holds the code {:#06x}: rain is finite and not negative", codes[k]));
        }
        let mut words = Vec::with_capacity(codes.len().div_ceil(4) + 2);
        words.extend([u64::from(RAIN_MAP_VERSION), u64::from(cells)]);
        words.extend(codes.chunks(4).map(|c| c.iter().fold(0u64, |w, v| (w << 16) | u64::from(*v))));
        let key = hash_u64s(0x7261_696d, &words);
        let mut bounds = Vec::with_capacity(6 * (SIDE * SIDE) as usize);
        // The nodes of the cells a tile touches: its edges rounded outwards when the map is coarser than the tiles.
        let span = |x: u32| ((x * cells / SIDE) as usize, ((x + 1) * cells).div_ceil(SIDE) as usize);
        for f in 0..6 {
            for y in 0..SIDE {
                for x in 0..SIDE {
                    let ((i0, i1), (j0, j1)) = (span(x), span(y));
                    let mut b = (u16::MAX, 0u16);
                    for j in j0..=j1 {
                        for c in &codes[(f * edge + j) * edge + i0..=(f * edge + j) * edge + i1] {
                            b = (b.0.min(*c), b.1.max(*c));
                        }
                    }
                    bounds.push(b);
                }
            }
        }
        Ok(RainMap { cells, codes, key, bounds })
    }

    /// The map of the bake behind `src`. A pure function of the bake's values at the nodes, for any `par`.
    pub fn of_lattice(src: &dyn LatticeSource, par: &dyn Par) -> Result<RainMap, ReadError> {
        let res = src.res();
        let cells = map_cells(res)
            .ok_or_else(|| ReadError::Source(format!("a bake of {res} cells a face edge holds no rain map of {RAIN_MAP_CELLS} cells")))?;
        let (edge, step) = (cells as usize + 1, res / cells);
        let rows = par::map(par, 6 * edge, &|r| {
            let (face, j) = (Face((r / edge) as u8), (r % edge) as u32);
            (0..edge as u32)
                .map(|i| Ok(rain_code(src.at(face, i * step, j * step)?.precipitation_mm)))
                .collect::<Result<Vec<u16>, ReadError>>()
        });
        let mut codes = Vec::with_capacity(6 * edge * edge);
        for row in rows {
            codes.extend(row?);
        }
        RainMap::from_codes(cells, codes).map_err(ReadError::Source)
    }

    pub fn cells(&self) -> u32 {
        self.cells
    }

    /// The hash of the map's values: another map of the same rain has the same key, and a map with one node changed another.
    pub fn key(&self) -> u64 {
        self.key
    }

    pub fn codes(&self) -> &[u16] {
        &self.codes
    }

    /// The code at node `(i, j)` of `face`.
    pub fn code(&self, face: Face, i: u32, j: u32) -> u16 {
        let edge = self.cells as usize + 1;
        self.codes[(face.0 as usize * edge + j as usize) * edge + i as usize]
    }

    /// The rain in millimetres a year at `(u, v)` in `[0, 1]^2` of `tile`, bilinear between the nodes: what the shader reads for a tile up to
    /// [`RAIN_MAP_MAX_LEVEL`] (`rain_map_at`), in the same f32 steps.
    pub fn sample(&self, tile: TileId, u: f32, v: f32) -> f32 {
        let scale = self.cells as f32 / (1u32 << tile.level()) as f32;
        let at = |k: u32, a: f32| {
            let p = (k as f32 + a.clamp(0.0, 1.0)) * scale;
            let c = (p as u32).min(self.cells - 1);
            (c, p - c as f32)
        };
        let ((i, wx), (j, wy)) = (at(tile.x(), u), at(tile.y(), v));
        let t = |i, j| f16_to_f32(self.code(tile.face(), i, j));
        let mix = |a: f32, b: f32, w: f32| a * (1.0 - w) + b * w;
        mix(mix(t(i, j), t(i + 1, j), wx), mix(t(i, j + 1), t(i + 1, j + 1), wx), wy)
    }

    /// The least and the greatest rain [`RainMap::sample`] gives over `tile`, or `None` for a tile finer than [`RAIN_MAP_MAX_LEVEL`].
    pub fn range(&self, tile: TileId) -> Option<(f32, f32)> {
        let shift = RAIN_MAP_MAX_LEVEL.checked_sub(tile.level())?;
        let n = 1u32 << shift;
        let (x0, y0) = (tile.x() << shift, tile.y() << shift);
        let mut b = (u16::MAX, 0u16);
        for y in y0..y0 + n {
            for x in x0..x0 + n {
                let t = self.bounds[((u32::from(tile.face().0) * SIDE + y) * SIDE + x) as usize];
                b = (b.0.min(t.0), b.1.max(t.1));
            }
        }
        Some((f16_to_f32(b.0), f16_to_f32(b.1)))
    }

    /// Whether a tile whose stored rain has the fingerprint `tile_rain` ([`rain_fingerprint`]) was built from the rain of this map: its 81 points are nodes of
    /// the map and hold the same codes. `None` when the map cannot tell: a tile finer than [`RAIN_MAP_MAX_LEVEL`], or a map so coarse that the points fall between
    /// its nodes.
    pub fn agrees(&self, tile: TileId, tile_rain: u64) -> Option<bool> {
        if tile.level() > RAIN_MAP_MAX_LEVEL {
            return None;
        }
        let points = CLIMATE_CELLS << tile.level();
        if !self.cells.is_multiple_of(points) {
            return None;
        }
        let step = self.cells / points;
        let codes = core::array::from_fn(|k| {
            let (a, b) = ((k % CLIMATE_EDGE) as u32, (k / CLIMATE_EDGE) as u32);
            self.code(tile.face(), (tile.x() * CLIMATE_CELLS + a) * step, (tile.y() * CLIMATE_CELLS + b) * step)
        });
        Some(rain_fingerprint(&codes) == tile_rain)
    }
}

/// The code of a rain value, as a tile's climate block holds it.
pub fn rain_code(precipitation_mm: f32) -> u16 {
    f16_from_f32(precipitation_mm)
}
