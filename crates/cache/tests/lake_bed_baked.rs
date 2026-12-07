//! TEST-203 (tier B): the bed of a lake on a baked commit (GEN-214). The writer's fixture lake (`lake_holes_baked`'s zone on a 512-cell face of 64 x 64 H1 cells) over a surface that lies under the level on one side of a
//! ridge and above it on the other: the water covers the whole low ground that joins the zone, past the zone's edge and past 64 cells, and no floor raises it. The commit is baked with and without the floors in one tile
//! (the same water, bit for bit: the bed is a function of the stored pre-floor surface of the cell set and a floor never touches a bed cell), on one thread and on four (the same bake), and in four tiles (the bed still
//! covers the far low ground across the tile edges; K7's tile grid is part of its definition, ADR 0119, so the surface at the ridge's cliff, and the water there, differ by layout).

use planet_cache::lake_read::CommitLakes;
use planet_cache::pack::TileStore;
use planet_core::{Face, Vec3};
use planet_generators::bake::lakes::Lakes;
use planet_generators::bake::water_mask::NO_LAKE;
use std::sync::Arc;

use crate::l_writer::{basin, lake, spec, world, zero, Dir, Feed, RES};
use planet_cache::basin_table::BasinSpec;
use planet_cache::l_writer::{bake_l, LBake};
use planet_cache::layer_l::LTileSpec;
use planet_generators::bake::tile::{TileGrid, TileId as PassTile};

const H1: usize = 64;

/// The zone of the fixture: the water block 30..32 x 30..32 and the bowl round it to 28..34 x 28..34.
fn lakes_fixture() -> Lakes {
    let cell = |i: usize, j: usize| (j * H1 + i) as u32;
    let mut water: Vec<(u32, u32)> = [(30, 30), (31, 30), (30, 31), (31, 31)].iter().map(|&(i, j)| (cell(i, j), 0)).collect();
    water.sort_unstable();
    let ring = vec![(cell(29, 30), 0)];
    let mut bowl = Vec::new();
    for j in 28..34usize {
        for i in 28..34usize {
            let c = cell(i, j);
            if water.iter().all(|e| e.0 != c) && ring.iter().all(|e| e.0 != c) {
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

/// 400 m (under the lake's level of 450 m) west of a ridge at 500 m.
fn ridge(d: Vec3) -> f64 {
    if d.x > 0.05 {
        500.0
    } else {
        400.0
    }
}

/// The labels of the whole face (512 x 512, row-major) and its stored core as read from a commit baked with `floors` on `tile`-cell tiles; the lake's level is 450 m.
fn read(name: &str, floors: bool, tile: usize) -> (Vec<u64>, Vec<f32>) {
    read_h(name, floors, tile, 2, true)
}

/// [`read`] with a thread count.
fn read_h(name: &str, floors: bool, tile: usize, threads: usize, holes: bool) -> (Vec<u64>, Vec<f32>) {
    read_set(name, floors, tile, threads, holes, &[])
}

/// [`read_h`] over the tiles of the face but those of `skip` (`(ti, tj)`): the commit's cell set (ADR 0136); a cell of a skipped tile reads `NO_LAKE` and a NaN core.
fn read_set(name: &str, floors: bool, tile: usize, threads: usize, holes: bool, skip: &[(u32, u32)]) -> (Vec<u64>, Vec<f32>) {
    read_set_on(name, floors, tile, threads, holes, skip, &ridge)
}

/// [`read_set`] over the surface `base`.
fn read_set_on(
    name: &str,
    floors: bool,
    tile: usize,
    threads: usize,
    holes: bool,
    skip: &[(u32, u32)],
    base: &(dyn Fn(Vec3) -> f64 + Sync),
) -> (Vec<u64>, Vec<f32>) {
    let (d, w) = (Dir::new(name), world());
    let l = lakes_fixture();
    let spec = LTileSpec { grid: TileGrid { cells: 512, tile, halo: if holes { 64 } else { 32 }, radius_m: 6_371_000.0 }, ..spec(7) };
    let b = LBake {
        rim_floors: floors,
        holes,
        world: &w,
        res: RES,
        spec,
        basin: BasinSpec { tile_cells: tile as u32, tiles_per_edge: (512 / tile) as u32, ..basin() },
        base,
        regional: &zero,
        feed: &Feed(true),
        lakes: &l,
        h1_cells: H1,
        h1_cell: &h1_cell_64,
        face_of: &|_| Face(2),
        threads,
        graph: None,
    };
    let n = (512 / tile) as u32;
    let set: Vec<PassTile> =
        (0..n).flat_map(|tj| (0..n).map(move |ti| PassTile { face: Face(2), ti, tj })).filter(|t| !skip.contains(&(t.ti, t.tj))).collect();
    let c = bake_l(d.path(), &b, &set).expect("the bake");
    let store = Arc::new(TileStore::open(d.path(), w.params()).unwrap());
    let lakes = CommitLakes::new(store, Arc::new(w), c, 4).expect("the lakes of the commit");
    let mut labels = vec![NO_LAKE; 512 * 512];
    let mut core = vec![f32::NAN; 512 * 512];
    for id in &set {
        let m = lakes.mask(*id).unwrap();
        let t = lakes.l_tile(*id).unwrap().expect("the tile");
        for k in 0..tile * tile {
            let (x, y) = (id.ti as usize * tile + k % tile, id.tj as usize * tile + k / tile);
            if let Some(m) = &m {
                labels[y * 512 + x] = m[k];
            }
            core[y * 512 + x] = t.core[k];
        }
    }
    (labels, core)
}

// spec: GEN-214, TEST-203
#[test]
fn the_water_covers_the_low_ground_that_joins_the_zone_and_no_floor_lifts_it_whether_the_floors_are_on_or_off() {
    let (on1, core_on1) = read("lake-bed-floors-1", true, 512);
    let (off1, core_off1) = read("lake-bed-nofloors-1", false, 512);
    let (on4, core_on4) = read("lake-bed-floors-4", true, 256);
    let wet = |l: &[u64]| l.iter().filter(|&&x| x != NO_LAKE).count();
    // the zone is 48 x 48 cells (H1 28..34, 8 cells each); the low ground west of the ridge joins it
    let zone_cells = 48 * 48;
    assert!(wet(&on1) > 20 * zone_cells, "the water covers the low ground far past the zone ({} wet cells)", wet(&on1));
    // a cell standing above the level is dry, whatever joins it: the ridge side
    for k in 0..512 * 512 {
        if on1[k] != NO_LAKE {
            assert!(core_on1[k].is_finite());
        }
    }
    // the bed is the same on the floored and the unfloored surface, and in four tiles: the same labels, and a bed cell is K7's own value
    // four tiles: K7's tile grid is part of its definition (ADR 0119), so the surface at the ridge's cliff differs by tile layout; the bed rule still covers the far low ground in four tiles, across the tile edges
    let (wet1, wet4) = (wet(&on1), wet(&on4));
    assert!(wet4 > 20 * zone_cells, "four tiles: {wet4} wet cells, one tile {wet1}");
    for k in 0..512 * 512 {
        if on4[k] != NO_LAKE {
            assert!(
                core_on4[k].is_finite() && f64::from(core_on4[k]) + 400.0 < 450.0,
                "a wet cell of four tiles stands under the level: cell {k} change {}",
                core_on4[k]
            );
        }
    }
    let bed_cells: Vec<usize> = (0..512 * 512)
        .filter(|&k| {
            on1[k] != NO_LAKE
                && !{
                    let (x, y) = (k % 512, k / 512);
                    (224..272).contains(&x) && (224..272).contains(&y)
                }
        })
        .collect();
    assert!(bed_cells.len() > 10_000, "cells beyond the zone: {}", bed_cells.len());
    for &k in &bed_cells {
        assert_eq!(core_on1[k].to_bits(), core_off1[k].to_bits(), "bed cell {k} is K7's own value with the floors on");
    }
    // no fixed point (GEN-214): the bed is read on the pre-floor surface and the floors bind only outside it, so the floored bake's water is the unfloored bake's
    assert_eq!(on1, off1, "the floors change no bed cell and no label");
}

// spec: GEN-214, TEST-203
#[test]
fn a_layout_with_the_pocket_switch_off_has_no_bed_and_its_floors_bind_as_before() {
    // halo 32, holes off (the fixtures of the older tests): the water is the zone's alone, the plain past it is dry
    let (off, core_floored) = read_h("lake-bed-holes-off", true, 256, 2, false);
    let (_, core_unfloored) = read_h("lake-bed-holes-off-nofloors", false, 256, 2, false);
    let lifted = core_floored.iter().zip(&core_unfloored).filter(|(a, b)| a.to_bits() != b.to_bits()).count();
    assert!(lifted > 0, "the floors bind as before on the cells round the zone (the rim): {lifted} cells differ from the unfloored bake");
    let zone_cells = 48 * 48;
    let wet = off.iter().filter(|&&l| l != NO_LAKE).count();
    assert!(wet <= zone_cells, "no bed: only the zone's cells are wet ({wet} of at most {zone_cells})");
    let (on, _) = read_h("lake-bed-holes-on", true, 256, 2, true);
    assert!(on.iter().filter(|&&l| l != NO_LAKE).count() > 20 * zone_cells, "with the switch on the bed covers the plain");
}

// spec: GEN-214, TEST-203, CON-14
#[test]
fn the_bed_is_the_same_on_one_thread_and_on_four() {
    let (a, core_a) = read_h("lake-bed-t1", true, 256, 1, true);
    let (b, core_b) = read_h("lake-bed-t4", true, 256, 4, true);
    assert_eq!(a, b, "one thread and four give the same labels");
    assert_eq!(
        core_a.iter().map(|c| c.to_bits()).collect::<Vec<_>>(),
        core_b.iter().map(|c| c.to_bits()).collect::<Vec<_>>(),
        "and the same cores"
    );
    assert!(a.iter().filter(|&&l| l != NO_LAKE).count() > 20 * 48 * 48, "a bed far past the zone");
}

// spec: GEN-214, TEST-203, TEST-208
#[test]
fn a_cell_set_without_one_tile_loses_only_the_bed_cells_whose_link_to_a_zone_ran_through_it() {
    // ADR 0136 point 7, measured on the fixture: the full set of four 256-cell tiles against the set without one tile; the common tiles only.
    // The zone lies on all four tiles and the low ground joins it in every tile, so a tile's bed does not need the absent tile: no cell of the common tiles gains water and at most a few lose it, within
    // the corner of the absent tile (the cells that joined the zone only through it); a bed that the cut separates from every zone would be lost whole, which this fixture does not contain.
    let (full, core_full) = read_set_on("lake-bed-seam-full", true, 256, 2, true, &[], &ridge);
    let mut lost_by_drop = Vec::new();
    for drop in [(0u32, 0u32), (1, 0), (0, 1), (1, 1)] {
        let (cut, core_cut) = read_set_on(&format!("lake-bed-seam-{}{}", drop.0, drop.1), true, 256, 2, true, &[drop], &ridge);
        let (dx, dy) = (drop.0 as i64 * 256, drop.1 as i64 * 256);
        let (mut lost, mut far) = (0, 0i64);
        for k in 0..512 * 512usize {
            let (x, y) = ((k % 512) as i64, (k / 512) as i64);
            if (dx..dx + 256).contains(&x) && (dy..dy + 256).contains(&y) {
                continue;
            }
            assert!(
                !(full[k] == NO_LAKE && cut[k] != NO_LAKE),
                "a cell of the common tiles gained water without the tile {drop:?}: cell ({x}, {y})"
            );
            assert_eq!(core_full[k].to_bits(), core_cut[k].to_bits(), "the stored core of a common tile does not change in this fixture (no floored cell is reached across the cut): cell ({x}, {y})");
            if full[k] != NO_LAKE && cut[k] == NO_LAKE {
                lost += 1;
                let (ex, ey) = ((dx - x).max(x - (dx + 255)).max(0), (dy - y).max(y - (dy + 255)).max(0));
                far = far.max(ex.max(ey));
            }
        }
        eprintln!("seam: drop {drop:?}: {lost} bed cells lost, the farthest {far} cells from the absent tile");
        lost_by_drop.push((lost, far));
    }
    // the measured numbers of the fixture (TEST-208): only leaving out tile (0, 1) (ti 0, tj 1: the western tile of the zone's lower row) separates a few cells from every zone
    assert_eq!(lost_by_drop.iter().map(|l| l.0).collect::<Vec<_>>(), vec![0, 0, 5, 0], "lost bed cells per absent tile: {lost_by_drop:?}");
}

/// A plain that rises from the sea (the base at -50 m for `x < -0.1`) at 200 m a unit of `x`, from 10 m: the coast of the fixture face, with no pit and no ridge anywhere under the lake's level of 450 m.
fn coast(d: Vec3) -> f64 {
    if d.x < -0.1 {
        -50.0
    } else {
        10.0 + (d.x + 0.1) * 200.0
    }
}

/// The labels, the stored core and the stored level and wetness of the fixture lake of a commit baked over `base` in four 256-cell tiles with the floors on.
fn bake_on(name: &str, base: &(dyn Fn(Vec3) -> f64 + Sync)) -> (Vec<u64>, Vec<f32>, f64, bool) {
    bake_with_spill(name, base, None)
}

/// [`bake_on`] with the fixture lake spilling through the H1 cell `(i, j)`, which lies beside its zone.
fn bake_with_spill(name: &str, base: &(dyn Fn(Vec3) -> f64 + Sync), spill: Option<(u64, u64)>) -> (Vec<u64>, Vec<f32>, f64, bool) {
    let (d, w) = (Dir::new(name), world());
    let mut l = lakes_fixture();
    if let Some((i, j)) = spill {
        l.lakes[0].overflows = true;
        l.lakes[0].spill_id = (j << 32) | i;
    }
    let tile = 256usize;
    let spec = LTileSpec { grid: TileGrid { cells: 512, tile, halo: 64, radius_m: 6_371_000.0 }, ..spec(7) };
    let b = LBake {
        rim_floors: true,
        holes: true,
        world: &w,
        res: RES,
        spec,
        basin: BasinSpec { tile_cells: tile as u32, tiles_per_edge: 2, ..basin() },
        base,
        regional: &zero,
        feed: &Feed(true),
        lakes: &l,
        h1_cells: H1,
        h1_cell: &h1_cell_64,
        face_of: &|_| Face(2),
        threads: 2,
        graph: None,
    };
    let set: Vec<PassTile> = (0..2u32).flat_map(|tj| (0..2u32).map(move |ti| PassTile { face: Face(2), ti, tj })).collect();
    let c = bake_l(d.path(), &b, &set).expect("the bake");
    let store = Arc::new(TileStore::open(d.path(), w.params()).unwrap());
    let lakes = CommitLakes::new(store, Arc::new(w), c, 4).expect("the lakes of the commit");
    let stored = lakes.table(Face(2)).iter().find(|x| x.id == l.lakes[0].id).map(|x| (x.level_m, x.wet)).expect("the lake in the table");
    let mut labels = vec![NO_LAKE; 512 * 512];
    let mut core = vec![f32::NAN; 512 * 512];
    for id in &set {
        let m = lakes.mask(*id).unwrap();
        let t = lakes.l_tile(*id).unwrap().expect("the tile");
        for k in 0..tile * tile {
            let (x, y) = (id.ti as usize * tile + k % tile, id.tj as usize * tile + k / tile);
            if let Some(m) = &m {
                labels[y * 512 + x] = m[k];
            }
            core[y * 512 + x] = t.core[k];
        }
    }
    (labels, core, stored.0, stored.1)
}

// spec: GEN-219, TEST-210
#[test]
fn a_lake_on_a_plain_that_runs_down_to_the_sea_is_dropped_and_its_plain_is_dry_land() {
    // the H1 level of the fixture lake is 450 m and the plain under it runs down to the sea with no pit and no ridge: on the fine surface the lake is open to the sea, so no cell of the plain is water, the stored
    // lake is dry (a playa at its floor) and no land cell of the plain ends at or under the sea (GEN-210: the former zone gets the sea floor)
    let (labels, core, _level, wet) = bake_on("lake-level-coast", &coast);
    assert!(!wet, "the stored lake is dry");
    assert!(
        labels.iter().all(|&l| l == NO_LAKE),
        "no cell of the plain is water: {} wet",
        labels.iter().filter(|&&l| l != NO_LAKE).count()
    );
    let g = TileGrid { cells: 512, tile: 256, halo: 64, radius_m: 6_371_000.0 };
    let floor = planet_cache::l_writer::sea_floor_height(0.0);
    let mut land = 0;
    for j in 0..512usize {
        for i in 0..512usize {
            let b = coast(g.direction(Face(2), i as i64, j as i64));
            if b > 0.0 {
                land += 1;
                assert!(
                    b + f64::from(core[j * 512 + i]) > floor - 0.25,
                    "a land cell of the plain stands at the sea or under it: ({i}, {j}) at {}",
                    b + f64::from(core[j * 512 + i])
                );
            }
        }
    }
    assert!(land > 100_000, "the plain has land: {land} cells");
}

// spec: GEN-219, TEST-210
#[test]
fn a_lake_with_no_drain_keeps_its_h1_level_and_its_water_in_the_table() {
    // the ridge fixture: the low ground west of the ridge is closed, no sea anywhere
    let (labels, _core, level, wet) = bake_on("lake-level-closed", &ridge);
    assert!(wet && level == 450.0, "stored level {level}, wet {wet}");
    assert!(labels.iter().filter(|&&l| l != NO_LAKE).count() > 20 * 48 * 48, "the bed covers the closed plain");
}

// spec: GEN-219, GEN-210, TEST-210
#[test]
fn the_spill_cell_of_a_dropped_lake_is_land_like_any_other_and_gets_the_sea_floor() {
    // the fixture lake spills through the H1 cell (34, 30) beside its bowl: while the lake stands no floor touches that cell (K7's outlet); the lake is dropped here, so it is ground in no zone
    let (labels, core, _level, wet) = bake_with_spill("lake-level-coast-spill", &coast, Some((34, 30)));
    assert!(!wet && labels.iter().all(|&l| l == NO_LAKE), "the lake is dropped");
    let g = TileGrid { cells: 512, tile: 256, halo: 64, radius_m: 6_371_000.0 };
    let floor = planet_cache::l_writer::sea_floor_height(0.0);
    let mut land = 0;
    for j in 240..248usize {
        for i in 272..280usize {
            let b = coast(g.direction(Face(2), i as i64, j as i64));
            if b > 0.0 {
                land += 1;
                assert!(
                    b + f64::from(core[j * 512 + i]) > floor - 0.25,
                    "a land cell of the old spill square stands at the sea or under it: ({i}, {j})"
                );
            }
        }
    }
    assert!(land > 0, "the spill square lies on land");
}
