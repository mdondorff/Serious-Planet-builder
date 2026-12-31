//! Tier B: the terrain shader's read of the planet's rain map (REND-097) runs from a compute entry of the product module against `RainMap::sample`.
//!
//! Declared bounds (set before the cases; CON-31: a failure is a finding, never a looser bound):
//! - |GPU - twin| <= 0.05 mm over 0 to 4,500 mm. The position is f32 below 512 with 23 bits of mantissa: its rounding is at most 3e-5 of a cell, times two steps of 4,500 mm: 0.27 mm at worst for nodes that
//!   jump by the whole range. The nodes here step by at most 600 mm between neighbours: 0.04 mm;
//! - at a node (a tile's own point) the read is the node's value exactly.

use planet_core::{Face, TileId};
use planet_frame::rain_map::RainMapPart;
use planet_generators::climate::{f16_from_f32, f16_to_f32};
use planet_generators::rain_map::RainMap;
use planet_render::ground_probe::probe_rain_map;
use planet_render::{AdapterPolicy, GpuContext};
use std::sync::Arc;

const BOUND_MM: f32 = 0.05;

/// Rain between 0 and 4,500 mm with steps of at most 600 mm between neighbouring nodes, another field on each face.
fn map(cells: u32) -> Arc<RainMap> {
    let mut codes = Vec::new();
    for f in 0..6u32 {
        for (i, j) in (0..=cells).flat_map(|j| (0..=cells).map(move |i| (i, j))) {
            let coarse = ((i / 8 + 3 * (j / 8) + 5 * f) % 7) as f32 * 40.0;
            let fine = ((i.wrapping_mul(7919) ^ j.wrapping_mul(104_729) ^ f.wrapping_mul(1299)) % 300) as f32;
            codes.push(f16_from_f32(500.0 * (f + 1) as f32 + coarse + fine));
        }
    }
    Arc::new(RainMap::from_codes(cells, codes).unwrap())
}

fn id(face: u8, level: u8, x: u32, y: u32) -> TileId {
    TileId::new(Face(face), level, x, y).unwrap()
}

// spec: REND-097, GEN-243
#[test]
fn the_shaders_read_of_the_rain_map_is_the_twins_on_every_face_and_level() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let mut worst = 0.0f32;
    for cells in [512, 64] {
        let map = map(cells);
        let part = RainMapPart::new(&map);
        for t in [id(0, 0, 0, 0), id(1, 1, 1, 0), id(2, 2, 3, 1), id(3, 3, 0, 7), id(4, 4, 15, 6), id(5, 5, 31, 31), id(5, 5, 0, 17)] {
            let mut cases: Vec<[f32; 2]> = (0..81).map(|k| [(k % 9) as f32 / 8.0, (k / 9) as f32 / 8.0]).collect();
            cases
                .extend((0..200u32).map(|k| [(k.wrapping_mul(7919) % 997) as f32 / 996.0, (k.wrapping_mul(104_729) % 991) as f32 / 990.0]));
            let got = probe_rain_map(&ctx, &map, part.word(0, t, cells), &cases);
            assert_eq!(got.len(), cases.len());
            for (k, (c, g)) in cases.iter().zip(&got).enumerate() {
                let want = map.sample(t, c[0], c[1]);
                assert!((g - want).abs() <= BOUND_MM, "{cells} cells, {t:?} at {c:?}: the shader reads {g} mm, the twin {want} mm");
                let points = 8u32 << t.level();
                if k < 81 && cells.is_multiple_of(points) {
                    let step = cells / points;
                    let node = map.code(t.face(), (t.x() * 8 + k as u32 % 9) * step, (t.y() * 8 + k as u32 / 9) * step);
                    assert_eq!(*g, f16_to_f32(node), "{t:?}: point {k}");
                }
                worst = worst.max((g - want).abs());
            }
        }
    }
    println!("worst delta {worst:.2e} mm");
}

// spec: REND-097
#[test]
fn a_node_with_the_word_0_reads_its_own_climate_block() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let map = map(64);
    assert_eq!(probe_rain_map(&ctx, &map, 0, &[[0.0, 0.0], [0.4, 0.9]]), [0.0, 0.0], "the probe's block is zero");
}
