//! Tier A, STRM-082 and GEN-167 (TEST-109): the bake writer of the new chain. K7 over a few tiles of a small face writes the L records with the lake water mask, the basin tables and the commit record; the
//! commit is read back through, a commit for another spec is refused, a bake with no commit leaves none, a feed in area units is refused and the bytes do not depend on the thread count.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use planet_cache::basin_table::BasinSpec;
use planet_cache::global_store::GlobalWorld;
use planet_cache::l_writer::{bake_l, read_basin_table, read_l_tile, ChannelFeed, Commit, LBake, COMMIT_FILE};
use planet_cache::layer_l::{l_tile_key, LTileSpec};
use planet_cache::layer_tiles::{layer_tile_id, KIND_LAYER_TILE};
use planet_cache::pack::TileStore;
use planet_core::{Face, Vec3};
use planet_generators::bake::hydro::{BasinClass, HydroParams};
use planet_generators::bake::k7::{Channel, K7Params};
use planet_generators::bake::lakes::{Lake, Lakes};
use planet_generators::bake::tile::{TileGrid, TileId as PassTile};
use planet_generators::bake::water_mask::{decode_with_bowl, NO_LAKE};
use planet_world_def::WorldDefinition;

const R: f64 = 6_371_000.0;
pub const RES: u32 = 64;
pub const T: usize = 24;
const H1: usize = 24;
pub const H1_CELLS: usize = H1;
const LAKE: u64 = 42;

pub struct Dir(PathBuf);

impl Dir {
    pub fn new(name: &str) -> Dir {
        static N: AtomicUsize = AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!("planet-l-writer-{}-{}-{name}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        let _ = fs::remove_dir_all(&p);
        Dir(p)
    }
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub struct Feed(pub bool);

impl ChannelFeed for Feed {
    fn q_is_discharge(&self) -> bool {
        self.0
    }
    fn channels_near(&self, _: Face, _: i64, _: i64, _: i64) -> Vec<Channel> {
        Vec::new()
    }
}

pub fn world() -> GlobalWorld {
    GlobalWorld::from_definition(&WorldDefinition::single_planet(R, 3)).unwrap().with_block_limit(4)
}

pub fn spec(base_id: u64) -> LTileSpec {
    LTileSpec { grid: TileGrid { cells: 192, tile: T, halo: 8, radius_m: R }, k7: K7Params::standard(5, 0.0), base_id, inputs_id: 11 }
}

pub fn basin() -> BasinSpec {
    BasinSpec { hydro: HydroParams::default(), tile_cells: T as u32, tiles_per_edge: 8, base_id: 7, inputs_id: 11 }
}

pub fn lake() -> Lake {
    Lake {
        id: LAKE,
        floor_id: 1,
        spill_id: 2,
        floor_m: 250.0,
        spill_m: 590.5,
        level_m: 450.0,
        class: BasinClass::Lake,
        overflows: true,
        wet: true,
        area_m2: 2.0e7,
        cells: 5,
        q_in: 1.0e-3,
        q_out: 1.0e-3,
        tiles: Vec::new(),
    }
}

/// H1 cells (i, j) of face 2: the water is the block 10..12 x 10..12 and the ring one cell west of it at (9, 10).
pub fn lakes() -> Lakes {
    let cell = |i: usize, j: usize| (j * H1 + i) as u32;
    let mut water: Vec<(u32, u32)> = [(10, 10), (11, 10), (10, 11), (11, 11)].iter().map(|&(i, j)| (cell(i, j), 0)).collect();
    water.sort_unstable();
    Lakes { lakes: vec![lake()], pieces: Vec::new(), dropped_cells: 0, water, ring: vec![(cell(9, 10), 0)], bowl: Vec::new() }
}

pub fn h1_cell(face: u8, i: i64, j: i64) -> Option<usize> {
    (face == 2 && (0..H1 as i64).contains(&i) && (0..H1 as i64).contains(&j)).then(|| (j * H1 as i64 + i) as usize)
}

pub fn base(d: Vec3) -> f64 {
    300.0 + 100.0 * d.z
}

pub fn zero(_: Vec3) -> f64 {
    0.0
}

pub fn tiles() -> Vec<PassTile> {
    (2..=4u32).flat_map(|tj| (2..=4u32).map(move |ti| PassTile { face: Face(2), ti, tj })).collect()
}

pub fn bake(dir: &Dir, w: &GlobalWorld, s: LTileSpec, feed: &Feed, l: &Lakes, threads: usize) -> Result<Commit, String> {
    bake_tiles(dir, w, s, feed, l, threads, &tiles())
}

/// [`bake`] over the given tiles.
pub fn bake_tiles(
    dir: &Dir,
    w: &GlobalWorld,
    s: LTileSpec,
    feed: &Feed,
    l: &Lakes,
    threads: usize,
    ts: &[PassTile],
) -> Result<Commit, String> {
    bake_tiles_floors(dir, w, s, feed, l, threads, ts, true)
}

/// [`bake`] with K7's rim floors off (GEN-206): the commit the rim read's baked-commit tests need, whose rim lies under its level.
pub fn bake_unfloored(dir: &Dir, w: &GlobalWorld, s: LTileSpec, feed: &Feed, l: &Lakes, threads: usize) -> Result<Commit, String> {
    bake_tiles_floors(dir, w, s, feed, l, threads, &tiles(), false)
}

/// [`bake_unfloored`] over the given tiles.
pub fn bake_tiles_unfloored(
    dir: &Dir,
    w: &GlobalWorld,
    s: LTileSpec,
    feed: &Feed,
    l: &Lakes,
    threads: usize,
    ts: &[PassTile],
) -> Result<Commit, String> {
    bake_tiles_floors(dir, w, s, feed, l, threads, ts, false)
}

#[allow(clippy::too_many_arguments)]
fn bake_tiles_floors(
    dir: &Dir,
    w: &GlobalWorld,
    s: LTileSpec,
    feed: &Feed,
    l: &Lakes,
    threads: usize,
    ts: &[PassTile],
    rim_floors: bool,
) -> Result<Commit, String> {
    let b = LBake {
        rim_floors,
        holes: false,
        world: w,
        res: RES,
        spec: s,
        basin: basin(),
        base: &base,
        regional: &zero,
        feed,
        lakes: l,
        h1_cells: H1,
        h1_cell: &h1_cell,
        face_of: &|_| Face(2),
        threads,
        graph: None,
    };
    bake_l(dir.path(), &b, ts)
}

/// The mask the rule gives on this fixture: every level is above the surface, so a cell is wet when its H1 parent is a water cell, or a ring cell within 8 steps of one (the ring cell at (9, 10) is next to the block).
pub fn expected(ti: u32, tj: u32) -> Vec<u64> {
    let in_set =
        |i: i64, j: i64| h1_cell(2, i, j).is_some_and(|c| lakes().water.iter().chain(lakes().ring.iter()).any(|e| e.0 as usize == c));
    (0..T * T)
        .map(|k| {
            let (x, y) = (i64::from(ti) * T as i64 + (k % T) as i64, i64::from(tj) * T as i64 + (k / T) as i64);
            if in_set(x.div_euclid(8), y.div_euclid(8)) {
                LAKE
            } else {
                NO_LAKE
            }
        })
        .collect()
}

// spec: STRM-082, GEN-167, TEST-109
#[test]
fn a_bake_writes_tiles_with_their_masks_the_tables_and_a_commit_that_reads_back() {
    let (w, d) = (world(), Dir::new("round"));
    assert_eq!(Commit::read(d.path()).unwrap(), None, "no bake, no commit");
    let c = bake(&d, &w, spec(7), &Feed(true), &lakes(), 2).expect("the bake");
    assert_eq!(Commit::read(d.path()).unwrap(), Some(c.clone()), "the commit on disk is the one returned");
    assert_eq!(c.tiles.len(), 9);
    let store = TileStore::open(d.path(), w.params()).unwrap();
    for id in tiles() {
        let t = read_l_tile(&store, &w, RES, &spec(7), &c, id).unwrap().expect("a tile of the commit");
        let want = expected(id.ti, id.tj);
        // the section holds the wet mask and the bowl (the dry shore round the water: the floored rim lies above the level, GEN-206)
        let (wet, bowl) = decode_with_bowl(&t.water, T).unwrap();
        assert_eq!(wet, want, "tile ({}, {}): the water section decodes to the mask", id.ti, id.tj);
        assert!(wet.iter().zip(&bowl).all(|(w, b)| *w == NO_LAKE || w == b), "a wet cell is in its lake's bowl");
        assert_eq!(
            t.water.is_empty(),
            want.iter().all(|&l| l == NO_LAKE) && bowl.iter().all(|&l| l == NO_LAKE),
            "a tile no lake touches (no water, no bowl: the dry shore counts) has the empty section"
        );
        assert_eq!(t.core.len(), T * T);
    }
    // The lake is in tile (3, 3) and not in its neighbours' cores.
    let t33 = read_l_tile(&store, &w, RES, &spec(7), &c, PassTile { face: Face(2), ti: 3, tj: 3 }).unwrap().unwrap();
    assert!(!t33.water.is_empty());
    // A tile the commit does not hold reads as absent through it.
    assert_eq!(read_l_tile(&store, &w, RES, &spec(7), &c, PassTile { face: Face(2), ti: 6, tj: 6 }).unwrap(), None);
    // The tables: the producer's lake on its face, the other faces empty.
    for f in 0..6u8 {
        let got = read_basin_table(&store, &w, RES, &basin(), &c, Face(f)).unwrap().expect("a table for every face");
        assert_eq!(got, if f == 2 { vec![lake()] } else { Vec::new() }, "face {f}");
    }
}

// spec: STRM-082
#[test]
fn a_commit_of_another_spec_is_refused_naming_both_keys_and_a_damaged_one_is_an_error() {
    let (w, d) = (world(), Dir::new("other"));
    let c = bake(&d, &w, spec(7), &Feed(true), &lakes(), 1).unwrap();
    let store = TileStore::open(d.path(), w.params()).unwrap();
    let id = PassTile { face: Face(2), ti: 3, tj: 3 };
    let e = read_l_tile(&store, &w, RES, &spec(8), &c, id).unwrap_err().0;
    assert!(
        e.contains("names key") && e.contains(&l_tile_key(&w, RES, &spec(8), id).unwrap().to_hex()) && e.contains("another base"),
        "{e}"
    );
    let other = BasinSpec { base_id: 9, ..basin() };
    assert!(read_basin_table(&store, &w, RES, &other, &c, Face(2)).unwrap_err().contains("another spec"));
    // The records are content-keyed: read without the commit under the other spec they are refused, not mixed (STRM-081).
    let tile = layer_tile_id(&spec(8).grid, id).unwrap();
    assert!(store.keys_for(KIND_LAYER_TILE, tile).len() == 1);
    // A damaged commit: a changed key breaks the id.
    let text = c.to_text();
    let bad = text.replacen("tile 2 3 3 ", "tile 2 3 3 00", 1);
    assert!(Commit::parse(&bad).is_err());
    let swapped = text.replacen(&c.tables[2].to_hex(), &c.tables[3].to_hex(), 1);
    assert!(Commit::parse(&swapped).unwrap_err().contains("does not match its keys"));
    assert_eq!(Commit::parse(&text).unwrap(), c);
}

// spec: STRM-082
#[test]
fn a_bake_that_fails_before_its_commit_leaves_no_commit_and_the_previous_one_stays() {
    let (w, d) = (world(), Dir::new("killed"));
    let first = bake(&d, &w, spec(7), &Feed(true), &lakes(), 1).unwrap();
    // A second bake that is refused (a feed in area units) writes nothing and leaves the first commit current.
    let e = bake(&d, &w, spec(8), &Feed(false), &lakes(), 1).unwrap_err();
    assert!(e.contains("area") && e.contains("m3/s"), "{e}");
    assert_eq!(Commit::read(d.path()).unwrap(), Some(first));
    // A bake with a window halo under the ring's depth is refused before any record.
    let mut s = spec(9);
    s.grid.halo = 6;
    let e = bake(&d, &w, s, &Feed(true), &lakes(), 1).unwrap_err();
    assert!(e.contains("halo"), "{e}");
    // Lists that are not what the mask reads are refused.
    let mut l = lakes();
    l.ring = l.water[..1].to_vec();
    assert!(bake(&d, &w, spec(10), &Feed(true), &l, 1).unwrap_err().contains("water list and in its ring"));
    assert!(d.path().join(COMMIT_FILE).exists());
}

// spec: STRM-082, GEN-167, CON-14
#[test]
fn the_records_do_not_depend_on_the_thread_count() {
    let w = world();
    let (d1, d8) = (Dir::new("t1"), Dir::new("t8"));
    let c1 = bake(&d1, &w, spec(7), &Feed(true), &lakes(), 1).unwrap();
    let c8 = bake(&d8, &w, spec(7), &Feed(true), &lakes(), 8).unwrap();
    assert_eq!(c1, c8);
    let (s1, s8) = (TileStore::open(d1.path(), w.params()).unwrap(), TileStore::open(d8.path(), w.params()).unwrap());
    for id in tiles() {
        let tile = layer_tile_id(&spec(7).grid, id).unwrap();
        let key = c1.tiles[&(id.face.0, id.ti, id.tj)];
        let (a, b) = (s1.get(KIND_LAYER_TILE, tile, key).unwrap().unwrap(), s8.get(KIND_LAYER_TILE, tile, key).unwrap().unwrap());
        assert_eq!(a.payload, b.payload, "tile ({}, {}) is the same bytes", id.ti, id.tj);
    }
}

// spec: STRM-082
#[test]
fn the_memory_feed_hands_out_the_segments_near_a_window() {
    use planet_cache::l_writer::MemoryFeed;
    let ch = |x: f64, y: f64| Channel {
        points: vec![(x, y), (x + 1.0, y)],
        levels: vec![1.0, 0.5],
        q: vec![2.0, 3.0],
        q_unit: planet_generators::bake::k7::QUnit::Discharge,
    };
    let feed =
        MemoryFeed { face: Face(2), channels: vec![ch(50.0, 50.0), ch(400.0, 400.0), ch(30.0, 60.0), ch(-10.0, 60.0)], discharge: true };
    let got = feed.channels_near(Face(2), 40, 40, 40);
    assert_eq!(
        got.len(),
        2,
        "the one at (50, 50) and the one 10 cells outside the window edge, within the margin; the one far outside is left"
    );
    assert!(feed.q_is_discharge());
    assert!(feed.channels_near(Face(3), 40, 40, 40).is_empty(), "the channels of face 2 are not burned into face 3");
    assert!(feed.channels_near(Face(2), 1000, 1000, 40).is_empty());
}

// spec: STRM-082
#[test]
fn a_grid_with_more_than_eight_local_cells_to_an_h1_cell_and_a_commit_naming_a_seventh_face_are_refused() {
    let (w, d) = (world(), Dir::new("ratio"));
    let b = LBake {
        rim_floors: true,
        holes: false,
        world: &w,
        res: RES,
        spec: spec(7),
        basin: basin(),
        base: &base,
        regional: &zero,
        feed: &Feed(true),
        lakes: &lakes(),
        h1_cells: 12,
        h1_cell: &h1_cell,
        face_of: &|_| Face(2),
        threads: 1,
        graph: None,
    };
    let e = bake_l(d.path(), &b, &tiles()).unwrap_err();
    assert!(e.contains("16 local cells to an H1 cell"), "{e}");
    let c = bake(&d, &w, spec(7), &Feed(true), &lakes(), 1).unwrap();
    let bad = c.to_text().replacen("tile 2 ", "tile 258 ", 1);
    assert!(Commit::parse(&bad).unwrap_err().contains("face outside"));
}

// spec: STRM-082
#[test]
fn a_channel_in_area_units_is_refused_even_when_the_feed_claims_discharges() {
    use planet_cache::l_writer::MemoryFeed;
    use planet_generators::bake::k7::QUnit;
    let (w, d) = (world(), Dir::new("area-channel"));
    let feed = MemoryFeed {
        face: Face(2),
        channels: vec![Channel {
            points: vec![(100.0, 100.0), (101.0, 100.0)],
            levels: vec![1.0, 0.5],
            q: vec![2.0, 3.0],
            q_unit: QUnit::Area,
        }],
        discharge: true,
    };
    let b = LBake {
        rim_floors: true,
        holes: false,
        world: &w,
        res: RES,
        spec: spec(7),
        basin: basin(),
        base: &base,
        regional: &zero,
        feed: &feed,
        lakes: &lakes(),
        h1_cells: H1,
        h1_cell: &h1_cell,
        face_of: &|_| Face(2),
        threads: 1,
        graph: None,
    };
    let e = bake_l(d.path(), &b, &tiles()).unwrap_err();
    assert!(e.contains("area") && e.contains("m3/s"), "{e}");
    assert_eq!(Commit::read(d.path()).unwrap(), None, "no commit after the refusal");
}

/// [`lakes`] with a bowl: the H1 cells 8..=13 x 8..=13 that are neither the water nor the ring, the basin above the lake's level up to its spill rim (the fixture's surface lies under the level everywhere, so the
/// bowl cells are wet where the rule lets them: the block of the water and the ring are the only cells the water and the ring lists name).
pub fn lakes_with_bowl() -> Lakes {
    let mut l = lakes();
    let cell = |i: usize, j: usize| (j * H1 + i) as u32;
    for j in 8..=13usize {
        for i in 8..=13usize {
            let c = cell(i, j);
            if l.water.iter().all(|e| e.0 != c) && l.ring.iter().all(|e| e.0 != c) {
                l.bowl.push((c, 0));
            }
        }
    }
    l.bowl.sort_unstable();
    l
}

/// The cells of the zone of [`lakes_with_bowl`] (the water, the ring and the bowl of the lake: GEN-206) and, with `rim`, the cells beside it that K7 floors above the level.
fn zone_cells(ti: u32, tj: u32, rim: bool) -> Vec<u64> {
    let l = lakes_with_bowl();
    let zone = |x: i64, y: i64| {
        h1_cell(2, x.div_euclid(8), y.div_euclid(8))
            .is_some_and(|c| l.water.iter().chain(l.ring.iter()).chain(l.bowl.iter()).any(|e| e.0 as usize == c))
    };
    (0..T * T)
        .map(|k| {
            let (x, y) = (i64::from(ti) * T as i64 + (k % T) as i64, i64::from(tj) * T as i64 + (k / T) as i64);
            let near = || (-1i64..=1).any(|dy| (-1i64..=1).any(|dx| zone(x + dx, y + dy)));
            if zone(x, y) || (rim && near()) {
                LAKE
            } else {
                NO_LAKE
            }
        })
        .collect()
}

/// The wet mask on [`lakes_with_bowl`] (GEN-206): the fixture's surface lies under the level everywhere, so every cell of the lake's zone, the bowl's too, is wet.
pub fn expected_wet_with_bowl(ti: u32, tj: u32) -> Vec<u64> {
    zone_cells(ti, tj, false)
}

/// The bowl on [`lakes_with_bowl`] with K7's rim floors (GEN-206): the zone and the dry shore, the floored cells beside it (above the level), which the bowl takes as the shore of its label.
pub fn expected_bowl_floored(ti: u32, tj: u32) -> Vec<u64> {
    zone_cells(ti, tj, true)
}

// spec: STRM-082, GEN-167, TEST-185
#[test]
fn a_bake_refuses_a_bowl_list_that_is_unsorted_or_holds_a_water_or_ring_cell() {
    let (w, d) = (world(), Dir::new("bowl-refused"));
    let mut unsorted = lakes_with_bowl();
    unsorted.bowl.reverse();
    let e = bake(&d, &w, spec(7), &Feed(true), &unsorted, 2).expect_err("an unsorted bowl is refused");
    assert!(e.contains("bowl list is not sorted"), "{e}");
    let mut with_water = lakes_with_bowl();
    let water_cell = with_water.water[0].0;
    with_water.bowl.push((water_cell, 0));
    with_water.bowl.sort_unstable();
    let e = bake(&d, &w, spec(7), &Feed(true), &with_water, 2).expect_err("a water cell in the bowl is refused");
    assert!(e.contains("bowl list and in its water or ring list"), "{e}");
    assert_eq!(Commit::read(d.path()).unwrap(), None, "a refused bake leaves no commit");
}

// spec: GEN-206
#[test]
fn the_rim_floor_is_the_level_plus_the_margin_beside_a_zone_not_in_it_not_at_a_spill_and_the_greater_beside_two() {
    use planet_cache::l_writer::{rim_floor, RIM_ABOVE_LEVEL_M, RIM_FLOOR_SLACK_M};
    use planet_generators::bake::water_mask::Status;
    // H1 cells are local cells here (ratio 1): lake 1 (level 100, overflows at the H1 cell (3, 4)) has its water at (4, 4), lake 2 (level 120) its bowl at (6, 4), the cell (5, 4) lies between them.
    let mut a = lake();
    (a.id, a.level_m, a.overflows, a.spill_id) = (1, 100.0, true, (4u64 << 32) | 3);
    let mut b = lake();
    (b.id, b.level_m, b.overflows) = (2, 120.0, false);
    let lakes = Lakes { lakes: vec![a, b], pieces: Vec::new(), dropped_cells: 0, water: Vec::new(), ring: Vec::new(), bowl: Vec::new() };
    let status = |i: i64, j: i64| match (i, j) {
        (4, 4) => Status::Water(1),
        (6, 4) => Status::Bowl(2),
        _ => Status::Dry,
    };
    let margin = RIM_ABOVE_LEVEL_M + f64::from(planet_generators::bake::tile::QUANT_STEP_M) / 2.0 + RIM_FLOOR_SLACK_M;
    let floor = |i: i64, j: i64| rim_floor(&lakes, 1, 64, &status, i, j);
    assert_eq!(floor(4, 4), None, "a cell of a zone keeps its surface");
    assert_eq!(floor(6, 4), None, "a cell of another lake's zone keeps its surface");
    assert_eq!(floor(4, 3), Some(100.0 + margin), "beside a zone: the level plus the margin");
    assert_eq!(floor(3, 5), Some(100.0 + margin), "a diagonal neighbour counts");
    assert_eq!(floor(7, 4), Some(120.0 + margin), "beside the bowl of the other lake");
    assert_eq!(floor(5, 4), Some(120.0 + margin), "beside two lakes: the greater floor");
    assert_eq!(
        floor(3, 4),
        None,
        "the H1 cell of the spill of an overflowing lake has no floor for that lake: the outlet stays as K7 makes it"
    );
    assert_eq!(floor(2, 4), None, "two cells away from every zone");
    assert!((margin - 0.376).abs() < 1e-12, "the margin of GEN-206: {margin}");
}

// spec: GEN-206
#[test]
fn a_bake_without_the_floors_is_under_other_keys_than_one_with_them() {
    use planet_cache::l_writer::unfloored;
    let (w, id) = (world(), PassTile { face: Face(2), ti: 3, tj: 3 });
    let (with, without) = (l_tile_key(&w, RES, &spec(7), id).unwrap(), l_tile_key(&w, RES, &unfloored(spec(7)), id).unwrap());
    assert_ne!(with, without, "CON-05: a tile made without the floors is not the tile made with them");
    // the commit of a floors-off bake records its own spec, so its reader finds its keys
    let d = Dir::new("unfloored-keys");
    let c = bake_unfloored(&d, &w, spec(7), &Feed(true), &lakes(), 1).expect("the bake");
    let store = TileStore::open(d.path(), w.params()).unwrap();
    assert!(read_l_tile(&store, &w, RES, &unfloored(spec(7)), &c, id).unwrap().is_some());
    assert!(read_l_tile(&store, &w, RES, &spec(7), &c, id).is_err(), "read with the floored spec the commit names other keys");
}
