//! TEST-199 (tier B): the hole read on a baked commit (GEN-209). The writer's fixture has a lake whose zone surrounds an H1 cell that is in no zone (a bowl without the H1 cell (32, 29), on a face of 64 x 64 H1 cells); its surface lies
//! under the level everywhere. Baked without K7's rim floors the H1 cell's 64 local cells join the water through cells under the level: the mask takes them into the bowl and the census finds no hole. Baked with the
//! floors the cell's rim ring stands above the level and its 6 x 6 inside is a pocket no path joins to the water, within the shore margin: it is bowl, dry in the mask.

use planet_cache::lake_holes::commit_holes;
use planet_cache::lake_read::CommitLakes;
use planet_cache::pack::TileStore;
use planet_core::Face;
use planet_generators::bake::lakes::Lakes;
use std::sync::Arc;

use crate::l_writer::{base, basin, lake, spec, world, zero, Dir, Feed, RES};
use planet_cache::basin_table::BasinSpec;
use planet_cache::l_writer::{bake_l, LBake};
use planet_cache::layer_l::LTileSpec;
use planet_generators::bake::tile::{TileGrid, TileId as PassTile};

/// H1 cells of the fixture: a face of 64 x 64 (8 local cells each, 512 cells: the halo of 64 the holes need is an eighth of the edge at most). The lake's water is the block 30..32 x 30..32, its ring the cell (29, 30), its bowl
/// the square 28..34 x 28..34 less those and less the H1 cell (32, 29): an H1 cell in no zone that the zone surrounds.
const H1: usize = 64;

fn lakes_with_a_hole() -> Lakes {
    let cell = |i: usize, j: usize| (j * H1 + i) as u32;
    let mut water: Vec<(u32, u32)> = [(30, 30), (31, 30), (30, 31), (31, 31)].iter().map(|&(i, j)| (cell(i, j), 0)).collect();
    water.sort_unstable();
    let ring = vec![(cell(29, 30), 0)];
    let mut bowl = Vec::new();
    for j in 28..34usize {
        for i in 28..34usize {
            let c = cell(i, j);
            if water.iter().all(|e| e.0 != c) && ring.iter().all(|e| e.0 != c) && (i, j) != (32, 29) {
                bowl.push((c, 0));
            }
        }
    }
    bowl.sort_unstable();
    Lakes { lakes: vec![lake()], pieces: Vec::new(), dropped_cells: 0, water, ring, bowl }
}

fn h1_cell_64(face: u8, i: i64, j: i64) -> Option<usize> {
    (face == 2 && (0..H1 as i64).contains(&i) && (0..H1 as i64).contains(&j)).then(|| (j * H1 as i64 + i) as usize)
}

/// The commit of the fixture on tiles of `tile` cells (512: one tile, 256: four, the H1 cell of the hole at the edge between two of them) with the production halo of 64 (the holes need it), floors on or off, and the
/// census and the bowl cells of the H1 cell.
fn read(name: &str, floors: bool, tile: usize) -> (planet_cache::lake_holes::HoleReport, usize, usize) {
    let (d, w) = (Dir::new(name), world());
    let l = lakes_with_a_hole();
    let spec = LTileSpec { grid: TileGrid { cells: 512, tile, halo: 64, radius_m: 6_371_000.0 }, ..spec(7) };
    let b = LBake {
        rim_floors: floors,
        holes: true,
        world: &w,
        res: RES,
        spec,
        basin: BasinSpec { tile_cells: tile as u32, tiles_per_edge: (512 / tile) as u32, ..basin() },
        base: &base,
        regional: &zero,
        feed: &Feed(true),
        lakes: &l,
        h1_cells: H1,
        h1_cell: &h1_cell_64,
        face_of: &|_| Face(2),
        threads: 2,
        graph: None,
    };
    let n = (512 / tile) as u32;
    let one: Vec<PassTile> = (0..n).flat_map(|tj| (0..n).map(move |ti| PassTile { face: Face(2), ti, tj })).collect();
    let c = bake_l(d.path(), &b, &one).expect("the bake");
    let store = Arc::new(TileStore::open(d.path(), w.params()).unwrap());
    let lakes = CommitLakes::new(store, Arc::new(w), c, 4).expect("the lakes of the commit");
    let report = commit_holes(&lakes, &base, Face(2), &one, 8).expect("the read");
    // the local cells of the H1 cell (32, 29): x 256..264, y 232..240
    let (mut in_bowl, mut inner_in_bowl) = (0, 0);
    for y in 232..240i64 {
        for x in 256..264i64 {
            if lakes.bowl_cell(Face(2), x, y).unwrap().is_some() {
                in_bowl += 1;
                if (257..263).contains(&x) && (233..239).contains(&y) {
                    inner_in_bowl += 1;
                }
            }
        }
    }
    (report, in_bowl, inner_in_bowl)
}

// spec: GEN-209, TEST-199
#[test]
fn the_cells_of_a_hole_joined_to_the_water_are_bowl_and_a_pocket_behind_the_rim_floor_is_bowl() {
    let (open, in_bowl, _) = read("lake-holes-unfloored", false, 512);
    assert_eq!(in_bowl, 64, "all 64 cells of the H1 cell are bowl: the flood reaches them from the zone round them");
    assert_eq!(open.within_reach(), 0, "the census finds nothing the fill could take left: {open:?}");
    open.check().expect("no hole");
    let (pocket, in_bowl, inner) = read("lake-holes-floored", true, 512);
    assert_eq!(
        (in_bowl, inner),
        (64, 36),
        "the 6 x 6 inside the rim floor is a pocket the bowl closes round: bowl, dry in the mask, none left closed in"
    );
    assert_eq!((pocket.within_reach(), pocket.pockets_inside), (0, 0), "{pocket:?}");
    pocket.check().expect("no hole and no closed pocket");
}

// spec: GEN-209, TEST-199, CON-30
#[test]
fn the_bowl_and_the_census_are_the_same_on_four_tiles_with_the_hole_at_the_edge_between_two_of_them() {
    for (name, floors) in [("lake-holes-4-unfloored", false), ("lake-holes-4-floored", true)] {
        let (four, bowl4, inner4) = read(name, floors, 256);
        let (one, bowl1, inner1) = read(&format!("{name}-one"), floors, 512);
        assert_eq!((bowl4, inner4), (bowl1, inner1), "the H1 cell's cells in the bowl: four tiles against one ({name})");
        assert_eq!((four.within_reach(), four.pockets_inside), (0, 0), "{four:?}");
        assert_eq!((one.within_reach(), one.pockets_inside), (0, 0), "{one:?}");
        four.check().expect("no hole and no closed pocket on stored data of four tiles");
    }
}

/// The error of a bake of the fixture whose `holes` switch is `holes` over tiles of 512 cells with a halo of `halo`.
fn refused(name: &str, holes: bool, halo: usize) -> String {
    let (d, w) = (Dir::new(name), world());
    let l = lakes_with_a_hole();
    let spec = LTileSpec { grid: TileGrid { cells: 512, tile: 512, halo, radius_m: 6_371_000.0 }, ..spec(7) };
    let b = LBake {
        rim_floors: true,
        holes,
        world: &w,
        res: RES,
        spec,
        basin: BasinSpec { tile_cells: 512, tiles_per_edge: 1, ..basin() },
        base: &base,
        regional: &zero,
        feed: &Feed(true),
        lakes: &l,
        h1_cells: H1,
        h1_cell: &h1_cell_64,
        face_of: &|_| Face(2),
        threads: 1,
        graph: None,
    };
    bake_l(d.path(), &b, &[PassTile { face: Face(2), ti: 0, tj: 0 }]).expect_err("the bake is refused")
}

// spec: GEN-209, TEST-199
#[test]
fn the_writer_refuses_a_halo_under_64_with_the_holes_on_and_a_halo_of_64_or_more_with_them_off() {
    let e = refused("lake-holes-refuse-on", true, 32);
    assert!(e.contains("the halo is 32 cells") && e.contains("the holes of the bowl are on"), "{e}");
    let e = refused("lake-holes-refuse-off", false, 64);
    assert!(e.contains("the halo is 64 cells") && e.contains("the holes of the bowl are off"), "{e}");
}

// spec: GEN-209
const _: () = assert!(
    planet_cache::regions_file::RegionLayout::PRODUCTION.halo >= planet_generators::bake::water_mask::HOLE_HALO_CELLS
        && planet_cache::regions_file::RegionLayout::PRODUCTION.holes,
    "the production layout names the holes and its halo holds them"
);
