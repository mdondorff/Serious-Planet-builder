//! TEST-200 (tier B): the sea floor of a baked commit (GEN-210). A plain of land at 5 m whose regional change lowers it to 3 m under the sea: baked with the floors, every cell outside the lake's zone ends above the
//! sea level by more than 0.25 m (the wet test of the sea finds no dry hole inland), and the lake's own cells keep K7's surface; baked without the floors the plain lies under the sea.

use planet_cache::global_store::GlobalWorld;
use planet_cache::l_writer::{bake_l, read_l_tile, sea_floor, sea_floor_height, unfloored, LBake};
use planet_cache::pack::TileStore;
use planet_core::{Face, Vec3};
use planet_generators::bake::tile::TileId as PassTile;
use planet_generators::bake::water_mask::Status;

use crate::l_writer::{basin, h1_cell, lakes, spec, world, Dir, Feed, H1_CELLS, RES};

const LAND_M: f64 = 5.0;

fn plain(_: Vec3) -> f64 {
    LAND_M
}

fn sunk(_: Vec3) -> f64 {
    -8.0
}

/// The surface `B + L` of the tile (3, 3) of the fixture baked over a plain sunk under the sea, with or without the floors: row-major, 24 x 24 cells.
fn surface(name: &str, floors: bool, (ti, tj): (u32, u32), lakes: &planet_generators::bake::lakes::Lakes) -> Vec<f64> {
    let (d, w): (Dir, GlobalWorld) = (Dir::new(name), world());
    let l = lakes;
    let b = LBake {
        rim_floors: floors,
        holes: false,
        world: &w,
        res: RES,
        spec: spec(7),
        basin: basin(),
        base: &plain,
        regional: &sunk,
        feed: &Feed(true),
        lakes: l,
        h1_cells: H1_CELLS,
        h1_cell: &h1_cell,
        face_of: &|_| Face(2),
        threads: 2,
        graph: None,
    };
    let ts = crate::l_writer::tiles();
    let c = bake_l(d.path(), &b, &ts).expect("the bake");
    let store = TileStore::open(d.path(), w.params()).unwrap();
    let s = if floors { spec(7) } else { unfloored(spec(7)) };
    let tile = read_l_tile(&store, &w, RES, &s, &c, PassTile { face: Face(2), ti, tj }).expect("the read").expect("the tile");
    tile.core.iter().map(|v| LAND_M + f64::from(*v)).collect()
}

/// Whether the cell `(x, y)` of the face's local grid (8 local cells to an H1 cell) is in the lake's zone of the fixture.
fn in_zone(x: usize, y: usize) -> bool {
    let (i, j) = (x / 8, y / 8);
    ((10..12).contains(&i) && (10..12).contains(&j)) || (i, j) == (9, 10)
}

// spec: GEN-210, TEST-200
#[test]
fn a_baked_plain_sunk_under_the_sea_ends_above_it_outside_the_zone_and_keeps_k7s_surface_inside() {
    let on = surface("sea-floor-on", true, (3, 3), &lakes());
    let off = surface("sea-floor-off", false, (3, 3), &lakes());
    let t = 24;
    let (mut outside, mut inside_low, mut off_low) = (0, 0, 0);
    for k in 0..t * t {
        let (x, y) = (3 * t + k % t, 3 * t + k / t);
        if in_zone(x, y) {
            inside_low += usize::from(on[k] <= 0.0);
        } else {
            assert!(on[k] > 0.25, "cell ({x}, {y}) is above the sea by more than 0.25 m with the floors: {}", on[k]);
            outside += 1;
            off_low += usize::from(off[k] <= 0.0);
        }
    }
    assert!(outside > 200, "the tile holds {outside} cells outside the zone");
    assert!(off_low > 100, "without the floors the plain lies under the sea on {off_low} of its cells: the fixture bites");
    assert!(inside_low > 0, "a cell of the lake's zone keeps K7's surface, under the sea: {inside_low}");
}

// spec: GEN-210, TEST-200
#[test]
fn a_tile_no_lake_touches_has_the_floor_on_every_cell_as_a_tile_the_zone_touches_has_it_outside_the_zone() {
    use planet_generators::bake::lakes::Lakes;
    let none = Lakes { lakes: Vec::new(), pieces: Vec::new(), dropped_cells: 0, water: Vec::new(), ring: Vec::new(), bowl: Vec::new() };
    let free = surface("sea-floor-free", true, (3, 3), &none);
    assert!(free.iter().all(|z| *z > 0.25), "every cell of a tile no lake touches is above the sea by more than 0.25 m");
    let touched = surface("sea-floor-touched", true, (3, 3), &lakes());
    let t = 24;
    for k in 0..t * t {
        let (x, y) = (3 * t + k % t, 3 * t + k / t);
        if !in_zone(x, y) {
            assert!(
                touched[k] > 0.25 && touched[k] >= free[k],
                "cell ({x}, {y}) outside the zone is above the sea floor with the zone touched, and only the rim floors lift it"
            );
        }
    }
}

// spec: GEN-210, TEST-200
#[test]
fn the_sea_floor_is_the_sea_level_plus_the_margin_outside_every_zone_and_none_inside_one_or_at_a_spill() {
    use planet_generators::bake::lakes::Lakes;
    let mut lake = crate::l_writer::lake();
    (lake.id, lake.overflows, lake.spill_id) = (1, true, (4u64 << 32) | 3); // the spill H1 cell (3, 4)
    let lakes = Lakes { lakes: vec![lake], pieces: Vec::new(), dropped_cells: 0, water: Vec::new(), ring: Vec::new(), bowl: Vec::new() };
    let status = |i: i64, j: i64| if (i, j) == (4, 4) { Status::Water(1) } else { Status::Dry };
    let h = sea_floor_height(0.0);
    assert!((h - 0.376).abs() < 1e-12, "the margin of GEN-206 over the sea: {h}");
    assert_eq!(sea_floor(&lakes, 0.0, 1, 64, &status, 6, 6), Some(h), "a cell in no zone");
    assert_eq!(sea_floor(&lakes, 0.0, 1, 64, &status, 4, 3), Some(h), "a rim cell: the greater of the floors binds in K7");
    assert_eq!(sea_floor(&lakes, 0.0, 1, 64, &status, 4, 4), None, "a cell of a zone keeps its surface");
    assert_eq!(sea_floor(&lakes, 0.0, 1, 64, &status, 3, 4), None, "the H1 cell of the spill of an overflowing lake keeps K7's outlet");
    assert_eq!(sea_floor(&lakes, 0.0, 4, 64, &status, 17, 16), None, "the H1 cell of the local cell (17, 16) at ratio 4 is (4, 4)");
    assert_eq!(sea_floor(&lakes, 2.5, 1, 64, &status, 6, 6), Some(h + 2.5), "another sea level");
}

// spec: GEN-210, TEST-211
#[test]
fn the_spill_cell_of_a_compact_grid_id_is_the_row_modulo_the_face_and_both_floors_exempt_it() {
    use planet_generators::bake::lakes::{spill_cell, Lakes};
    // the compact cube grid files `face * n + row` in the high half (`Grid::global_id`), the plane grid of a region bake the row alone
    const N: i64 = 64;
    assert_eq!(spill_cell((4u64 << 32) | 3, N), (3, 4), "a plane id");
    for face in 0..6u64 {
        assert_eq!(spill_cell(((face * N as u64 + 4) << 32) | 3, N), (3, 4), "the compact id of face {face}");
    }
    let mut lake = crate::l_writer::lake();
    (lake.id, lake.overflows, lake.spill_id) = (1, true, ((5u64 * N as u64 + 4) << 32) | 3); // the spill H1 cell (3, 4) of face 5
    let lakes = Lakes { lakes: vec![lake], pieces: Vec::new(), dropped_cells: 0, water: Vec::new(), ring: Vec::new(), bowl: Vec::new() };
    let status = |i: i64, j: i64| if (i, j) == (4, 4) { Status::Water(1) } else { Status::Dry };
    assert_eq!(sea_floor(&lakes, 0.0, 1, N, &status, 3, 4), None, "the sea floor leaves the spill H1 cell of a compact id alone");
    assert_eq!(planet_cache::l_writer::rim_floor(&lakes, 1, N, &status, 3, 4), None, "and so does the rim floor");
    assert_ne!(planet_cache::l_writer::rim_floor(&lakes, 1, N, &status, 5, 4), None, "a rim cell elsewhere is floored");
}
