//! GEN-243: the planet's rain map: the nodes are the values the tiles store, the shader's twin between them, the ranges, the key and the check of a tile against the map.

use planet_core::cube::TangentWarp;
use planet_core::{Face, TileId};
use planet_generators::climate::{climate_tile, f16_from_f32, f16_to_f32};
use planet_generators::global::{bake, GlobalGrid, GridSource};
use planet_generators::rain_map::{map_cells, rain_fingerprint, RainMap, RAIN_MAP_CELLS, RAIN_MAP_MAX_LEVEL};

const SEED: u64 = 7;

fn grid(res: u32) -> GlobalGrid {
    bake(SEED, &TangentWarp, res, 2).unwrap()
}

fn id(face: u8, level: u8, x: u32, y: u32) -> TileId {
    TileId::new(Face(face), level, x, y).unwrap()
}

/// A map of `cells` cells whose nodes differ from their neighbours (0 to 4,095 mm).
fn rough(cells: u32) -> RainMap {
    let edge = cells + 1;
    RainMap::from_codes(cells, (0..6 * edge * edge).map(|k| f16_from_f32((k.wrapping_mul(2_654_435_761) >> 20) as f32)).collect()).unwrap()
}

// spec: GEN-243
#[test]
fn the_map_is_the_tiles_own_rain_at_their_points_and_every_far_tile_of_the_bake_agrees() {
    let g = grid(64);
    let src = GridSource(&g);
    let map = RainMap::of_lattice(&src, &2usize).unwrap();
    assert_eq!(map.cells(), 64);
    // A map of 64 cells holds the 9 x 9 points of the tiles up to level 3.
    for level in 0..=3u8 {
        let n = 1u32 << level;
        for face in 0..6 {
            for (x, y) in (0..n).flat_map(|y| (0..n).map(move |x| (x, y))) {
                let t = id(face, level, x, y);
                let tile = climate_tile(&src, t).unwrap();
                assert_eq!(map.agrees(t, rain_fingerprint(&tile.precipitation)), Some(true), "{t:?}");
                for k in 0..81usize {
                    let (a, b) = (k % 9, k / 9);
                    let got = map.sample(t, a as f32 / 8.0, b as f32 / 8.0);
                    assert_eq!(got, f16_to_f32(tile.precipitation[k]), "{t:?}: point {a}, {b}");
                }
            }
        }
    }
    // Finer tiles have points between the nodes of so coarse a map: it cannot tell.
    let t = id(0, 4, 3, 5);
    assert_eq!(map.agrees(t, rain_fingerprint(&climate_tile(&src, t).unwrap().precipitation)), None);
}

// spec: GEN-243
#[test]
fn rain_that_changes_at_one_node_changes_the_key_and_the_check_of_the_tiles_that_hold_it_and_of_no_other() {
    let map = rough(RAIN_MAP_CELLS);
    let same = RainMap::from_codes(RAIN_MAP_CELLS, map.codes().to_vec()).unwrap();
    assert_eq!(map.key(), same.key());
    // The authored change: one node of face 2 (column 208, row 336) reads 1,234 mm.
    let mut codes = map.codes().to_vec();
    codes[((2 * 513 + 336) * 513 + 208) as usize] = f16_from_f32(1234.5);
    let edited = RainMap::from_codes(RAIN_MAP_CELLS, codes).unwrap();
    assert_ne!(edited.key(), map.key());
    let fingerprint = |t: TileId| {
        // What a tile built from the old rain stores: the old map's values at its points.
        rain_fingerprint(&std::array::from_fn(|k| f16_from_f32(map.sample(t, (k % 9) as f32 / 8.0, (k / 9) as f32 / 8.0))))
    };
    // Level 5 tiles are 16 nodes wide with a point on every second node: node (208, 336) is the corner of four of them.
    let mut stale = Vec::new();
    for face in 0..6 {
        for (x, y) in (0..32).flat_map(|y| (0..32).map(move |x| (x, y))) {
            let t = id(face, 5, x, y);
            assert_eq!(map.agrees(t, fingerprint(t)), Some(true));
            if edited.agrees(t, fingerprint(t)) == Some(false) {
                stale.push((face, x, y));
            }
        }
    }
    assert_eq!(stale, [(2, 12, 20), (2, 13, 20), (2, 12, 21), (2, 13, 21)]);
    assert_eq!(edited.agrees(id(2, 6, 26, 42), 0), None, "a tile finer than the map's levels draws its own rain");
}

// spec: GEN-243
#[test]
fn neighbouring_far_tiles_and_the_first_tiles_with_their_own_points_read_one_rain_at_their_border() {
    let map = rough(RAIN_MAP_CELLS);
    for k in 0..=200u32 {
        let v = k as f32 / 200.0;
        // The same level, and a level 3 tile beside the two level 4 tiles at its edge.
        assert_eq!(map.sample(id(1, 4, 6, 9), 1.0, v), map.sample(id(1, 4, 7, 9), 0.0, v), "v {v}");
        let (y, w) = if v < 0.5 { (8, 2.0 * v) } else { (9, 2.0 * v - 1.0) };
        let (a, b) = (map.sample(id(1, 3, 2, 4), 1.0, v), map.sample(id(1, 4, 6, y), 0.0, w));
        assert!((a - b).abs() <= 0.05, "v {v}: {a} against {b}");
        // Level 6: a tile's own nine points on the border are nodes of the map, and it reads them bilinearly.
        let points: [f32; 9] = std::array::from_fn(|i| f16_to_f32(map.code(Face(1), 256, 19 * 8 + i as u32)));
        let at = (v * 8.0).min(7.999_999);
        let (c, f) = (at as usize, at.fract());
        let own = points[c] * (1.0 - f) + points[c + 1] * f;
        let far = map.sample(id(1, 5, 15, 9), 1.0, 0.5 + v / 2.0);
        assert!((own - far).abs() <= 0.05, "v {v}: {own} against {far}");
    }
}

// spec: GEN-243, REND-094
#[test]
fn the_range_of_a_tile_encloses_every_read_and_is_reached() {
    for map in [rough(RAIN_MAP_CELLS), rough(24)] {
        for t in [id(0, 0, 0, 0), id(3, 2, 1, 3), id(4, 3, 7, 0), id(5, 5, 31, 31), id(2, 5, 13, 4)] {
            let (lo, hi) = map.range(t).unwrap();
            assert!(lo < hi);
            let n = 97;
            for (a, b) in (0..=n).flat_map(|b| (0..=n).map(move |a| (a, b))) {
                let r = map.sample(t, a as f32 / n as f32, b as f32 / n as f32);
                assert!(lo - 0.01 <= r && r <= hi + 0.01, "{t:?}: {r} outside {lo} to {hi}");
            }
        }
        assert_eq!(map.range(id(0, RAIN_MAP_MAX_LEVEL + 1, 0, 0)), None);
    }
    let map = rough(RAIN_MAP_CELLS);
    let codes = &map.codes()[..513 * 513];
    let whole = map.range(id(0, 0, 0, 0)).unwrap();
    assert_eq!(whole, (f16_to_f32(*codes.iter().min().unwrap()), f16_to_f32(*codes.iter().max().unwrap())));
}

// spec: GEN-243, CON-14
#[test]
fn the_map_has_one_value_for_any_thread_count_and_a_finer_bake_gives_its_nodes() {
    let g = grid(64);
    let one = RainMap::of_lattice(&GridSource(&g), &1usize).unwrap();
    for threads in [3usize, 8] {
        let other = RainMap::of_lattice(&GridSource(&g), &threads).unwrap();
        assert_eq!((one.codes(), one.key()), (other.codes(), other.key()));
    }
    assert_eq!(
        [map_cells(0), map_cells(24), map_cells(512), map_cells(768), map_cells(16_384)],
        [None, Some(24), Some(512), None, Some(512)]
    );
}

// spec: GEN-243
#[test]
fn a_map_of_the_wrong_size_or_with_a_value_that_is_no_rain_is_refused() {
    let n = 6 * 25;
    assert!(RainMap::from_codes(4, vec![0; n]).is_ok());
    assert!(RainMap::from_codes(4, vec![0; n - 1]).unwrap_err().contains("149 codes"));
    assert!(RainMap::from_codes(0, vec![0; 6]).is_err());
    assert!(RainMap::from_codes(1024, Vec::new()).is_err(), "more cells than the texture holds");
    for bad in [0x7c00u16, 0x7e00, 0xbc00] {
        let mut codes = vec![0; n];
        codes[9] = bad;
        assert!(RainMap::from_codes(4, codes).unwrap_err().contains("node 9"), "{bad:#06x}");
    }
}
