//! Tier A, GEN-213, STRM-089, TEST-202 (ADR 0135 option b): the fill plane of a region bake. The three-stage fill over the tiles of a run equals a global priority-flood oracle on the mosaic (planar tile seams, a tile
//! that is not in the run is sea, outlets at the sea level), leaves the cells a lake holds unfilled and gives the same bytes on any thread count; a bake with a lake writes the plane into the channel records,
//! and the runtime layer reads `B + L + fill` with its bounds over the added-back surface.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};
use std::sync::Arc;

use crate::l_writer::{base, basin, h1_cell, lakes, spec, world, zero, Dir, Feed, H1_CELLS, RES, T};
use planet_cache::l_layer::{l_change_range, CommitLayer};
use planet_cache::l_writer::{bake_l_channels_progress, read_l_tile, Commit, LBake, RegionalCodes};
use planet_cache::pack::TileStore;
use planet_cache::region_fill::fill_planes;
use planet_cache::tile_channels::read_tile_channels;
use planet_core::{Face, Vec3};
use planet_generators::bake::face::{fill_code, fill_m};
use planet_generators::bake::tile::{TileGrid, TileId as PassTile};
use planet_generators::bake::water_mask::{decode_with_bowl, NO_LAKE};
use planet_generators::erosion_layer::LayerSource;

const R: f64 = 6_371_000.0;

/// A mosaic of `n x n` tiles of `tile` cells at the tile indices `lo..lo + n` of face 2 of a face of `cells` cells, with rough terrain: noise with pits, a gentle tilt.
struct Mosaic {
    grid: TileGrid,
    lo: u32,
    n: u32,
}

impl Mosaic {
    fn new(tile: usize, lo: u32, n: u32) -> Mosaic {
        Mosaic { grid: TileGrid { cells: tile * (lo + n + 2) as usize, tile, halo: 4, radius_m: R }, lo, n }
    }

    fn side(&self) -> usize {
        self.n as usize * self.grid.tile
    }

    fn id(&self, a: u32, b: u32) -> PassTile {
        PassTile { face: Face(2), ti: self.lo + a, tj: self.lo + b }
    }

    fn height(&self, x: usize, y: usize) -> f64 {
        let mut s = ((x as u64) << 32 | y as u64).wrapping_add(0x9E37_79B9_7F4A_7C15);
        s = (s ^ (s >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        s = (s ^ (s >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        s ^= s >> 31;
        100.0 + ((s >> 11) % 4000) as f64 * 0.01 + 0.004 * x as f64 + 0.003 * y as f64
    }

    fn tile_heights(&self, a: u32, b: u32) -> Vec<f64> {
        let t = self.grid.tile;
        (0..t * t).map(|p| self.height(a as usize * t + p % t, b as usize * t + p / t)).collect()
    }

    fn heights_of(&self, present: &dyn Fn(u32, u32) -> bool) -> BTreeMap<(u8, u32, u32), Vec<f64>> {
        let mut m = BTreeMap::new();
        for b in 0..self.n {
            for a in 0..self.n {
                if present(a, b) {
                    m.insert((2, self.lo + a, self.lo + b), self.tile_heights(a, b));
                }
            }
        }
        m
    }

    fn ids_of(&self, present: &dyn Fn(u32, u32) -> bool) -> Vec<PassTile> {
        (0..self.n).flat_map(|b| (0..self.n).map(move |a| (a, b))).filter(|&(a, b)| present(a, b)).map(|(a, b)| self.id(a, b)).collect()
    }
}

/// The spill level of every cell of a mosaic by a global priority flood (Barnes): the outlets are the cells at or below the sea and the cells with an 8-neighbour outside the run, which drain at their own height.
fn oracle_levels(z: &[f64], present: &[bool], w: usize, h: usize, sea: f64) -> Vec<f64> {
    let mut level = vec![f64::INFINITY; w * h];
    let mut heap: BinaryHeap<Reverse<(u64, usize)>> = BinaryHeap::new();
    let ok = |x: i64, y: i64| x >= 0 && y >= 0 && x < w as i64 && y < h as i64 && present[y as usize * w + x as usize];
    for y in 0..h {
        for x in 0..w {
            let p = y * w + x;
            if !present[p] {
                continue;
            }
            let open = (-1i64..=1).any(|dy| (-1i64..=1).any(|dx| !ok(x as i64 + dx, y as i64 + dy)));
            if z[p] <= sea || open {
                level[p] = z[p];
                heap.push(Reverse((z[p].to_bits(), p)));
            }
        }
    }
    while let Some(Reverse((bits, p))) = heap.pop() {
        if f64::from_bits(bits) > level[p] {
            continue;
        }
        let (x, y) = ((p % w) as i64, (p / w) as i64);
        for dy in -1i64..=1 {
            for dx in -1i64..=1 {
                if (dx, dy) == (0, 0) || !ok(x + dx, y + dy) {
                    continue;
                }
                let q = (y + dy) as usize * w + (x + dx) as usize;
                let l = z[q].max(level[p]);
                if l < level[q] {
                    level[q] = l;
                    heap.push(Reverse((l.to_bits(), q)));
                }
            }
        }
    }
    level
}

fn code_of(level: f64, z: f64) -> u16 {
    if !level.is_finite() || level - z <= 0.0 {
        0
    } else {
        fill_code(level - z)
    }
}

fn oracle_codes(m: &Mosaic, present: &dyn Fn(u32, u32) -> bool, sea: f64) -> BTreeMap<(u8, u32, u32), Vec<u16>> {
    let (t, s) = (m.grid.tile, m.side());
    let mut z = vec![0.0; s * s];
    let mut here = vec![false; s * s];
    for y in 0..s {
        for x in 0..s {
            z[y * s + x] = m.height(x, y);
            here[y * s + x] = present((x / t) as u32, (y / t) as u32);
        }
    }
    let level = oracle_levels(&z, &here, s, s, sea);
    let mut out = BTreeMap::new();
    for b in 0..m.n {
        for a in 0..m.n {
            if !present(a, b) {
                continue;
            }
            let codes = (0..t * t)
                .map(|p| {
                    let (x, y) = (a as usize * t + p % t, b as usize * t + p / t);
                    code_of(level[y * s + x], z[y * s + x])
                })
                .collect();
            out.insert((2, m.lo + a, m.lo + b), codes);
        }
    }
    out
}

fn first_difference(got: &BTreeMap<(u8, u32, u32), Vec<u16>>, want: &BTreeMap<(u8, u32, u32), Vec<u16>>) -> Option<String> {
    for (k, w) in want {
        let g = got.get(k)?;
        if let Some(p) = (0..w.len()).find(|&p| g[p] != w[p]) {
            return Some(format!("tile {k:?} cell {p}: code {} against the oracle's {}", g[p], w[p]));
        }
    }
    (got.len() != want.len()).then(|| format!("{} tiles against {}", got.len(), want.len()))
}

// spec: GEN-213, TEST-202
#[test]
fn the_tiled_fill_equals_a_global_priority_flood_on_the_mosaic_with_a_run_edge_and_a_sea() {
    let m = Mosaic::new(16, 2, 3);
    let all = |_: u32, _: u32| true;
    for sea in [-1.0e9, 104.0] {
        let (codes, report) = fill_planes(&m.grid, &m.ids_of(&all), &m.heights_of(&all), &BTreeMap::new(), sea, 2).expect("the fill");
        let want = oracle_codes(&m, &all, sea);
        assert_eq!(first_difference(&codes, &want), None, "sea {sea}: the planes are the global minimax levels over the run");
        assert!(report.pit_cells > if sea < 0.0 { 500 } else { 50 }, "the terrain has pits ({} cells)", report.pit_cells);
        assert_eq!(report.dropped_pairs, 0, "inside a face no pair is dropped");
    }
}

// spec: GEN-213, TEST-202
#[test]
fn a_tile_that_is_not_in_the_run_is_sea_its_neighbours_border_drains_at_its_own_height() {
    let m = Mosaic::new(16, 2, 3);
    let hole = |a: u32, b: u32| (a, b) != (1, 1);
    let (codes, _) = fill_planes(&m.grid, &m.ids_of(&hole), &m.heights_of(&hole), &BTreeMap::new(), -1.0e9, 1).expect("the fill");
    assert_eq!(first_difference(&codes, &oracle_codes(&m, &hole, -1.0e9)), None, "a missing tile is sea");
    let all = |_: u32, _: u32| true;
    let (full, _) = fill_planes(&m.grid, &m.ids_of(&all), &m.heights_of(&all), &BTreeMap::new(), -1.0e9, 1).unwrap();
    let shallower = codes.iter().any(|(k, b)| full[k].iter().zip(b).any(|(x, y)| y < x));
    assert!(shallower, "a basin that spilled through the missing tile's edge is shallower than with the tile present");
}

// spec: GEN-213, TEST-202
#[test]
fn a_closed_pit_is_filled_to_its_spill_level_and_its_neighbours_stay_dry() {
    let g = TileGrid { cells: 64, tile: 16, halo: 4, radius_m: R };
    let t = 16;
    // A plain at 100 m over a 3 x 3 run with a ring wall at 110 m round a pit of 90 m, 5 x 5 cells at the middle tile.
    let mut heights = BTreeMap::new();
    for b in 0..3u32 {
        for a in 0..3u32 {
            let z: Vec<f64> = (0..t * t)
                .map(|p| {
                    let (x, y) = (a as usize * t + p % t, b as usize * t + p / t);
                    let (dx, dy) = ((x as i64 - 24).abs(), (y as i64 - 24).abs());
                    match dx.max(dy) {
                        0..=2 => 90.0,
                        3 => 110.0,
                        _ => 100.0 + 0.5 * x as f64,
                    }
                })
                .collect();
            heights.insert((2, 1 + a, 1 + b), z);
        }
    }
    let ids: Vec<PassTile> = (0..3u32).flat_map(|b| (0..3u32).map(move |a| PassTile { face: Face(2), ti: 1 + a, tj: 1 + b })).collect();
    let (codes, report) = fill_planes(&g, &ids, &heights, &BTreeMap::new(), -1.0e9, 1).expect("the fill");
    let mid = codes.get(&(2, 2, 2)).unwrap();
    let at = |x: usize, y: usize| mid[(y - 16) * t + (x - 16)];
    assert_eq!(at(24, 24), fill_code(20.0), "the pit's bottom is filled to the wall's height: 110 - 90 m");
    assert_eq!(at(22, 26), fill_code(20.0), "the whole 5 x 5 pit is one level");
    assert_eq!(at(21, 24), 0, "the wall itself is not under a level");
    assert_eq!(at(30, 30), 0, "the plain outside is dry");
    assert_eq!(report.pit_cells, 25, "exactly the 25 pit cells");
    assert!((report.deepest_m - 20.0).abs() < 1e-9);
}

// spec: GEN-213, TEST-202
#[test]
fn a_lake_cell_is_never_filled_and_its_basin_neighbours_keep_the_level() {
    let m = Mosaic::new(16, 2, 3);
    let all = |_: u32, _: u32| true;
    let (plain, _) = fill_planes(&m.grid, &m.ids_of(&all), &m.heights_of(&all), &BTreeMap::new(), -1.0e9, 2).unwrap();
    // Every other filled cell of the middle tile is a lake cell.
    let key = (2, 3, 3);
    let lake: Vec<bool> = plain[&key].iter().enumerate().map(|(p, &c)| c > 0 && p % 2 == 0).collect();
    assert!(lake.iter().any(|&l| l));
    let mut excluded = BTreeMap::new();
    excluded.insert(key, lake.clone());
    let (codes, report) = fill_planes(&m.grid, &m.ids_of(&all), &m.heights_of(&all), &excluded, -1.0e9, 2).unwrap();
    for (p, &l) in lake.iter().enumerate() {
        let want = if l { 0 } else { plain[&key][p] };
        assert_eq!(codes[&key][p], want, "cell {p}: a lake cell has no fill, the others are as without the lake");
    }
    assert_eq!(report.lake_cells_kept, lake.iter().filter(|&&l| l).count() as u64);
    for (k, v) in &plain {
        if *k != key {
            assert_eq!(&codes[k], v, "the tiles without a lake are the same");
        }
    }
}

// spec: GEN-213, TEST-202
#[test]
fn the_planes_are_the_same_on_one_two_and_eight_threads_and_in_the_order_the_tiles_are_given() {
    let m = Mosaic::new(16, 2, 3);
    let all = |_: u32, _: u32| true;
    let (one, _) = fill_planes(&m.grid, &m.ids_of(&all), &m.heights_of(&all), &BTreeMap::new(), 110.0, 1).unwrap();
    let mut reversed = m.ids_of(&all);
    reversed.reverse();
    for threads in [2, 8] {
        let (more, _) = fill_planes(&m.grid, &reversed, &m.heights_of(&all), &BTreeMap::new(), 110.0, threads).unwrap();
        assert_eq!(more, one, "{threads} threads");
    }
}

// spec: GEN-213, TEST-202
#[test]
fn a_surface_that_is_not_finite_or_a_missing_surface_is_refused_naming_the_tile() {
    let m = Mosaic::new(16, 2, 3);
    let all = |_: u32, _: u32| true;
    let mut h = m.heights_of(&all);
    h.get_mut(&(2, 3, 3)).unwrap()[5] = f64::NAN;
    let e = fill_planes(&m.grid, &m.ids_of(&all), &h, &BTreeMap::new(), 0.0, 1).unwrap_err();
    assert!(e.contains("2/3/3") && e.contains("finite"), "{e}");
    h = m.heights_of(&all);
    h.remove(&(2, 4, 4));
    let e = fill_planes(&m.grid, &m.ids_of(&all), &h, &BTreeMap::new(), 0.0, 1).unwrap_err();
    assert!(e.contains("2/4/4"), "{e}");
}

/// The fixture's surface with a field of dimples: closed pits of up to 40 m every 6 cells on the tilted plane.
fn dimpled(d: Vec3) -> f64 {
    base(d) - 10.0 * (1.0 + libm::cos(100.0 * d.x)) * (1.0 + libm::cos(100.0 * d.z))
}

fn bake_with_fill(dir: &Dir, threads: usize, with_lake: bool) -> Commit {
    let w = world();
    let l = if with_lake {
        lakes()
    } else {
        planet_generators::bake::lakes::Lakes {
            lakes: Vec::new(),
            pieces: Vec::new(),
            dropped_cells: 0,
            water: Vec::new(),
            ring: Vec::new(),
            bowl: Vec::new(),
        }
    };
    let b = LBake {
        rim_floors: true,
        holes: false,
        world: &w,
        res: RES,
        spec: spec(7),
        basin: basin(),
        base: &dimpled,
        regional: &zero,
        feed: &Feed(true),
        lakes: &l,
        h1_cells: H1_CELLS,
        h1_cell: &h1_cell,
        face_of: &|_| Face(2),
        threads,
        graph: None,
    };
    let zeros = vec![0u8; H1_CELLS * H1_CELLS];
    let codes = RegionalCodes { face: Face(2), ratio: 8, origin: (0, 0), w: H1_CELLS, h: H1_CELLS, area: &zeros, moisture: &zeros };
    bake_l_channels_progress(dir.path(), &b, &crate::l_writer::tiles(), Some(&codes), &mut |_, _| {}).expect("the bake")
}

fn stored_surface(w: &planet_cache::global_store::GlobalWorld, store: &TileStore, c: &Commit, id: PassTile) -> Vec<f64> {
    let g = spec(7).grid;
    let s = read_l_tile(store, w, RES, &spec(7), c, id).unwrap().expect("a tile");
    (0..T * T)
        .map(|p| {
            dimpled(g.direction(id.face, (id.ti as usize * T + p % T) as i64, (id.tj as usize * T + p / T) as i64)) + f64::from(s.core[p])
        })
        .collect()
}

// spec: GEN-213, STRM-089, TEST-202
#[test]
fn a_region_bake_writes_the_fill_plane_of_the_stored_surface_with_the_lake_cells_unfilled_and_the_same_bytes_on_any_thread_count() {
    let (w, d1, d4) = (world(), Dir::new("fill-a"), Dir::new("fill-b"));
    let c = bake_with_fill(&d1, 1, true);
    assert_eq!(bake_with_fill(&d4, 4, true).id, c.id, "the commit, the channel records included, is the same on 1 and 4 threads");
    let store = TileStore::open(d1.path(), w.params()).unwrap();
    // The stored surfaces as a mosaic of the commit's 3 x 3 tiles (tiles 2..=4 of face 2), and the oracle's codes over them with the lake's cells excluded.
    let (s, tiles) = (3 * T, crate::l_writer::tiles());
    let mut z = vec![0.0; s * s];
    for id in &tiles {
        let surf = stored_surface(&w, &store, &c, *id);
        for p in 0..T * T {
            z[((id.tj as usize - 2) * T + p / T) * s + (id.ti as usize - 2) * T + p % T] = surf[p];
        }
    }
    let level = oracle_levels(&z, &vec![true; s * s], s, s, 0.0);
    let (mut filled, mut lake_with_pit) = (0usize, 0usize);
    for id in &tiles {
        let named = c.channels.get(&(id.face.0, id.ti, id.tj)).copied();
        let ch = read_tile_channels(&store, &w, RES, &spec(7), 8, named, *id).unwrap().expect("the commit names the tile's channels");
        assert_eq!(ch.fill.len(), T * T);
        // The cells a lake holds, as the tile's own record says: the water and the bowl (the dry shore counts).
        let record = read_l_tile(&store, &w, RES, &spec(7), &c, *id).unwrap().expect("a tile");
        let (wet, bowl) = if record.water.is_empty() {
            (vec![NO_LAKE; T * T], vec![NO_LAKE; T * T])
        } else {
            decode_with_bowl(&record.water, T).unwrap()
        };
        for p in 0..T * T {
            let (x, y) = ((id.ti as usize - 2) * T + p % T, (id.tj as usize - 2) * T + p / T);
            let depth_code = code_of(level[y * s + x], z[y * s + x]);
            if wet[p] != NO_LAKE || bowl[p] != NO_LAKE {
                assert_eq!(ch.fill[p], 0, "tile {}/{} cell {p}: a lake cell is not filled", id.ti, id.tj);
                lake_with_pit += usize::from(depth_code > 0);
            } else {
                assert_eq!(
                    ch.fill[p], depth_code,
                    "tile {}/{} cell {p}: the plane is the oracle's depth over the stored surface",
                    id.ti, id.tj
                );
                filled += usize::from(ch.fill[p] > 0);
            }
        }
    }
    assert!(filled > 20, "the dimples leave closed pits on the bake ({filled} cells)");
    assert!(
        lake_with_pit > 0,
        "a lake cell stands in a pit that would have been raised ({lake_with_pit} cells): the exclusion is exercised"
    );
}

// spec: GEN-213, STRM-089, TEST-202
#[test]
fn the_layer_reads_the_stored_core_plus_the_fill_and_its_tight_bounds_hold_the_added_back_surface() {
    let (w, d) = (world(), Dir::new("fill-layer"));
    let c = bake_with_fill(&d, 2, false);
    let store = Arc::new(TileStore::open(d.path(), w.params()).unwrap());
    let layer = CommitLayer::with_commit(store.clone(), Arc::new(world()), c.clone(), 16, l_change_range());
    let mut raised = 0usize;
    for id in crate::l_writer::tiles() {
        let stored = read_l_tile(&store, &w, RES, &spec(7), &c, id).unwrap().unwrap();
        let ch =
            read_tile_channels(&store, &w, RES, &spec(7), 8, c.channels.get(&(id.face.0, id.ti, id.tj)).copied(), id).unwrap().unwrap();
        let t = layer.tile(id.face, id.ti, id.tj).unwrap().expect("a tile");
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        for p in 0..T * T {
            let want = stored.core[p] + fill_m(ch.fill[p]) as f32;
            assert_eq!(t.cell(p % T, p / T), want, "tile {}/{} cell {p}: the layer's cell is the stored core plus the fill", id.ti, id.tj);
            (lo, hi) = (lo.min(want), hi.max(want));
            raised += usize::from(ch.fill[p] > 0);
        }
        let [rlo, rhi] = t.range();
        assert!(
            rlo <= lo && rhi >= hi,
            "tile {}/{}: the bounds [{rlo}, {rhi}] hold the added-back surface [{lo}, {hi}] (GEN-203)",
            id.ti,
            id.tj
        );
        assert!(rhi >= stored.core.iter().cloned().fold(f32::NEG_INFINITY, f32::max) + 0.0, "and the stored core");
    }
    assert!(raised > 20, "the fixture has pits to add back ({raised})");
}

// spec: GEN-213, TEST-202
#[test]
fn a_pit_deeper_than_the_plane_holds_is_refused_naming_the_tile_and_not_truncated() {
    let g = TileGrid { cells: 64, tile: 16, halo: 4, radius_m: R };
    let t = 16;
    let id = PassTile { face: Face(2), ti: 1, tj: 1 };
    // A plain at 0 m with a wall of 20,000 m round a pit of -100 m: 20,100 m deep, more than 16,383.75 m.
    let z: Vec<f64> = (0..t * t)
        .map(|p| {
            let (x, y) = ((p % t) as i64, (p / t) as i64);
            let d = (x - 8).abs().max((y - 8).abs());
            match d {
                0..=1 => -100.0,
                2 => 20_000.0,
                _ => 30_000.0,
            }
        })
        .collect();
    let mut heights = BTreeMap::new();
    heights.insert((2u8, 1u32, 1u32), z);
    let e = fill_planes(&g, &[id], &heights, &BTreeMap::new(), -1.0e9, 1).unwrap_err();
    assert!(e.contains("2/1/1") && e.contains("16383.75"), "{e}");
}

// spec: STRM-083, STRM-089, TEST-202
#[test]
fn a_filled_tile_outside_the_layers_range_is_an_error_naming_the_tile() {
    let (w, d) = (world(), Dir::new("fill-range"));
    let c = bake_with_fill(&d, 2, false);
    let store = Arc::new(TileStore::open(d.path(), w.params()).unwrap());
    // The range check reads the tile's pyramid, which holds the added-back cells: a range one step under the highest filled cell refuses the tile that holds it.
    let mut filled_top = f32::NEG_INFINITY;
    for id in crate::l_writer::tiles() {
        let stored = read_l_tile(&store, &w, RES, &spec(7), &c, id).unwrap().unwrap();
        let ch =
            read_tile_channels(&store, &w, RES, &spec(7), 8, c.channels.get(&(id.face.0, id.ti, id.tj)).copied(), id).unwrap().unwrap();
        for p in 0..T * T {
            filled_top = filled_top.max(stored.core[p] + fill_m(ch.fill[p]) as f32);
        }
    }
    let top = filled_top - 0.25;
    let layer = CommitLayer::with_commit(store, Arc::new(world()), c, 16, (-1.0e6, f64::from(top)));
    let mut errors = Vec::new();
    for id in crate::l_writer::tiles() {
        if let Err(e) = layer.tile(id.face, id.ti, id.tj) {
            errors.push(e);
        }
    }
    assert!(
        !errors.is_empty() && errors.iter().all(|e| e.contains("outside the layer's range") && e.contains("layer tile 2/")),
        "{errors:?}"
    );
}
