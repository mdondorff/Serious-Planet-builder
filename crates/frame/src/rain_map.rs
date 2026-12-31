//! The rain map part of a lit frame's plan (REND-097, GEN-243): which map the frame draws its far tiles with, and which of them read their own rain instead. The renderer uploads
//! what the part says and decides nothing (CON-03): the part names the map by the hash of its values, so a map whose rain changed is another map and is uploaded with the first plan that carries it.

use planet_core::TileId;
use planet_generators::rain_map::{RainMap, RAIN_MAP_CELLS, RAIN_MAP_MAX_LEVEL};
use std::sync::Arc;

/// Bit of a node's rain word: the fragment reads the map.
pub const RAIN_WORD_READ: u32 = 1 << 16;

/// The part. Two parts are equal when they name the same map and the same stale nodes; the map itself is no part of the plan's text.
#[derive(Clone, Debug)]
pub struct RainMapPart {
    /// [`RainMap::key`]: the hash of the map's values.
    pub key: u64,
    /// The nodes, in rising order, whose tile was built from other rain than the map's ([`RainMap::agrees`]): they read the tile's own points.
    pub stale: Vec<u32>,
    /// The map, for the upload; `None` in a plan read from text (the renderer then needs the map resident).
    pub map: Option<Arc<RainMap>>,
}

impl PartialEq for RainMapPart {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key && self.stale == other.stale
    }
}

impl RainMapPart {
    pub fn new(map: &Arc<RainMap>) -> RainMapPart {
        RainMapPart { key: map.key(), stale: Vec::new(), map: Some(Arc::clone(map)) }
    }

    /// The rain word of node `index`, which draws `tile`, for a resident map of `cells` cells: 0 reads the tile's own rain (a tile finer than the map serves, or a stale one); else
    /// the tile's column and row (5 bits each), level (3), face (3), [`RAIN_WORD_READ`] and the cells less one (9 bits from bit 17).
    pub fn word(&self, index: u32, tile: TileId, cells: u32) -> u32 {
        debug_assert!((1..=RAIN_MAP_CELLS).contains(&cells));
        if tile.level() > RAIN_MAP_MAX_LEVEL || self.stale.binary_search(&index).is_ok() {
            return 0;
        }
        tile.x()
            | (tile.y() << 5)
            | (u32::from(tile.level()) << 10)
            | (u32::from(tile.face().0) << 13)
            | RAIN_WORD_READ
            | ((cells - 1) << 17)
    }

    /// The part's line in the plan's text: the key and the stale nodes.
    pub fn to_text(&self) -> String {
        let mut s = format!("rain {:016x}", self.key);
        for n in &self.stale {
            s += &format!(" {n}");
        }
        s
    }

    /// Reads the tokens after `rain` of the line [`RainMapPart::to_text`] writes.
    pub fn from_tokens(tokens: &[&str]) -> Result<RainMapPart, String> {
        let (key, stale) = tokens.split_first().ok_or("rain: no key")?;
        let key = u64::from_str_radix(key, 16).map_err(|e| format!("rain: bad key '{key}': {e}"))?;
        let stale =
            stale.iter().map(|t| t.parse().map_err(|e| format!("rain: bad node '{t}': {e}"))).collect::<Result<Vec<u32>, String>>()?;
        if !stale.is_sorted_by(|a, b| a < b) {
            return Err("rain: the stale nodes do not rise".into());
        }
        Ok(RainMapPart { key, stale, map: None })
    }
}
