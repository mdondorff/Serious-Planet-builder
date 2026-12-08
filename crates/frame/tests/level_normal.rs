//! The level-stable normal (REND-078, TEST-219) at tier A: the f64 twin of the shader's blend, and the parent block as the coarse normal a fine tile morphs to.

use planet_core::cube::TangentWarp;
use planet_core::{Face, TileId};
use planet_frame::look::shading::{blend_normal, slot_normal};
use planet_generators::compact::compact_tile_field;
use planet_generators::height::Reference;

const R: f64 = 6_371_000.0;

fn words(t: &planet_generators::compact::CompactTile) -> Vec<u32> {
    t.slot_data().as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c)).collect()
}

fn id(f: u8, l: u8, x: u32, y: u32) -> TileId {
    TileId::new(Face(f), l, x, y).unwrap()
}

fn rng(seed: u64) -> impl FnMut() -> f64 {
    let mut state = seed;
    move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn len(n: [f64; 3]) -> f64 {
    (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt()
}

// spec: REND-078, TEST-219
#[test]
fn the_blend_is_the_own_normal_at_zero_the_parents_at_one_a_unit_vector_between_and_clamps() {
    let (a, b) = ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    assert_eq!(blend_normal(a, b, 0.0), a);
    assert_eq!(blend_normal(a, b, 1.0), b);
    assert_eq!(blend_normal(a, b, -3.0), a);
    assert_eq!(blend_normal(a, b, 7.0), b);
    for m in [0.1, 0.37, 0.5, 0.9] {
        let n = blend_normal(a, b, m);
        assert!((len(n) - 1.0).abs() < 1e-12, "m {m}: {n:?}");
        assert!(n[0] > 0.0 && n[2] > 0.0);
    }
    // halfway between two unit vectors at a right angle is their bisector
    let h = blend_normal(a, b, 0.5);
    assert!((h[0] - h[2]).abs() < 1e-12);
}

// spec: REND-078, TEST-219
#[test]
fn a_fine_tile_at_the_end_of_its_morph_shows_the_normal_its_parent_shows_at_the_same_point_in_every_quadrant_at_an_interior_tile_an_edge_and_a_corner(
) {
    let field = Reference(5);
    let mut next = rng(11);
    let mut worst = 0.0f64;
    for cells in [16u32, 32] {
        // an interior parent, a parent on a face edge and one at a cube corner
        for parent in [id(2, 6, 21, 33), id(1, 6, 0, 17), id(0, 6, 0, 0), id(4, 6, 63, 63)] {
            let p = compact_tile_field(&field, &TangentWarp, parent, cells, R);
            let pw = words(&p);
            for child in parent.children().unwrap() {
                let c = compact_tile_field(&field, &TangentWarp, child, cells, R);
                let cw = words(&c);
                let (qx, qy) = (f64::from(child.x() & 1), f64::from(child.y() & 1));
                // random positions, then the tile's edges and the cell edges of both grids exactly (u and v from 0, 1, k / cells, k / half)
                let cells_f = f64::from(cells);
                let marks = [0.0, 1.0, 3.0 / cells_f, 7.0 / cells_f, 5.0 / (cells_f / 2.0), 1.0 - 1.0 / cells_f];
                let mut positions: Vec<(f64, f64)> = (0..60).map(|_| (next(), next())).collect();
                positions.extend(marks.iter().flat_map(|&u| marks.iter().map(move |&v| (u, v))));
                for (u, v) in positions {
                    let fine = slot_normal(&cw, cells, [u, v], 1.0);
                    let coarse = slot_normal(&pw, cells, [(qx + u) / 2.0, (qy + v) / 2.0], 0.0);
                    let d = (0..3).map(|k| (fine[k] - coarse[k]).abs()).fold(0.0, f64::max);
                    worst = worst.max(d);
                    assert!(d < 1e-9, "child {child:?} at ({u}, {v}) cells {cells}: {fine:?} against the parent's {coarse:?}");
                }
                // at m = 0 the child's own texels, unit length everywhere between
                let own = slot_normal(&cw, cells, [0.5, 0.5], 0.0);
                let mid = slot_normal(&cw, cells, [0.5, 0.5], 0.5);
                assert!((len(own) - 1.0).abs() < 1e-12 && (len(mid) - 1.0).abs() < 1e-12);
            }
        }
    }
    eprintln!("the fine tile at m = 1 against its parent: worst component difference {worst:e}");
}
