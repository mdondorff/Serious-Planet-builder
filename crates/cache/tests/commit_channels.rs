//! Tier A, STRM-075 (TEST-215, S-GroundTex-1 E5): the reader of the kind 21 channels over a commit. The fixture region of TEST-197 (the ridge that falls to the sea, a constant runoff) is baked; the reader gives, at every
//! cell centre, the decoded stored codes (the deposit and the fill at the local centres, the area and the moisture at the regional centres), the erosion depth as `erosion_depth_m` of the stored change and the pit,
//! decodes a tile once however many workers ask together, keeps its cache under its bound and reads the same values after an eviction, reads continuously across a tile's edge, and refuses a commit without channels,
//! a record the store lacks and a record under another key, naming the tile and the commit.

use std::sync::Arc;

use crate::l_writer::{world, Dir};
use planet_cache::l_layer::{l_change_range, CommitLayer};
use planet_cache::l_writer::Commit;
use planet_cache::pack::TileStore;
use planet_cache::region_bake::{bake_region, RegionSpec, LOCAL_PER_REGIONAL};
use planet_cache::tile_channels::{erosion_depth_m, read_tile_channels};
use planet_core::cube::{face_to_direction, TangentWarp};
use planet_core::{Face, Vec3};
use planet_generators::bake::face::fill_m;
use planet_generators::bake::tile::{depth_m, TileId};
use planet_generators::channels::{ChannelSource, PASS1_CELL_M2};
use planet_generators::erosion_layer::LayerSource;

const R: f64 = 6_371_000.0;
const RUNOFF: f64 = 1.0e-8;

fn spec() -> RegionSpec {
    RegionSpec {
        seed: 3,
        face: Face(2),
        radius_m: R,
        regional: 64,
        region: (16, 39, 16, 39),
        margin: 6,
        tile: 64,
        halo: 24,
        rounds: 2,
        threads: 2,
        res: 64,
        base_id: 7,
        inputs_id: 11,
        height_bounds: (-11_000.0, 9_000.0),
        keep_channels: false,
        rivers: true,
        holes: false,
        body: planet_cache::region_bake::BODY_PLANET,
        sea_level_m: planet_cache::region_bake::DEFAULT_SEA_LEVEL_M,
        k5_drivers: false,
    }
}

fn base(d: Vec3) -> f64 {
    500.0 - 2400.0 * (d.x - 0.1) + 120.0 * libm::sin(40.0 * d.z)
}

fn climate(_: Vec3) -> (f64, f64, f64) {
    (RUNOFF, 0.0, 1.0)
}

struct Fixture {
    w: planet_cache::global_store::GlobalWorld,
    dir: Dir,
    commit: Commit,
}

fn baked(name: &str) -> Fixture {
    let (w, dir) = (world(), Dir::new(name));
    let (commit, _) = bake_region(&w, &spec(), &base, &climate, dir.path()).expect("the bake");
    Fixture { w, dir, commit }
}

fn layer_of(f: &Fixture, commit: &Commit) -> Arc<CommitLayer> {
    let store = Arc::new(TileStore::open(f.dir.path(), f.w.params()).unwrap());
    Arc::new(CommitLayer::with_commit(store, Arc::new(world()), commit.clone(), 64, l_change_range()))
}

/// The direction of the local cell `(i, j)` of a tile's core.
fn centre(commit: &Commit, id: TileId, i: usize, j: usize) -> Vec3 {
    let g = commit.spec.l_spec().grid;
    g.direction(id.face, (id.ti as usize * g.tile + i) as i64, (id.tj as usize * g.tile + j) as i64)
}

/// The direction of the centre of the regional cell `(a, b)` of a tile: the middle of its 8 x 8 local cells.
fn regional_centre(commit: &Commit, id: TileId, a: usize, b: usize) -> Vec3 {
    let g = commit.spec.l_spec().grid;
    let n = g.cells as f64;
    let at = |t: u32, k: usize| 2.0 * ((t as usize * g.tile + k * LOCAL_PER_REGIONAL + LOCAL_PER_REGIONAL / 2) as f64) / n - 1.0;
    face_to_direction(&TangentWarp, id.face, at(id.ti, a), at(id.tj, b))
}

fn tiles_of(commit: &Commit) -> Vec<TileId> {
    commit.channels.keys().map(|&(f, ti, tj)| TileId { face: Face(f), ti, tj }).collect()
}

// spec: STRM-075, STRM-088, GEN-208, TEST-215
#[test]
fn the_reader_gives_the_decoded_stored_codes_at_every_cell_centre_and_the_erosion_depth_of_the_stored_change() {
    let f = baked("cc-codes");
    let layer = layer_of(&f, &f.commit);
    let src = layer.channels(1 << 26).expect("the commit names channels");
    let store = TileStore::open(f.dir.path(), f.w.params()).unwrap();
    let l = f.commit.spec.l_spec();
    let t = l.grid.tile;
    let hc = t / LOCAL_PER_REGIONAL;
    let (mut deposited, mut moist) = (0usize, 0usize);
    for id in tiles_of(&f.commit).into_iter().take(2) {
        let key = f.commit.channels[&(id.face.0, id.ti, id.tj)];
        let c = read_tile_channels(&store, &f.w, f.commit.spec.res, &l, LOCAL_PER_REGIONAL as u32, Some(key), id).unwrap().unwrap();
        let tile = layer.tile(id.face, id.ti, id.tj).unwrap().expect("a tile of the commit");
        for j in 0..t {
            for i in 0..t {
                let d = centre(&f.commit, id, i, j);
                let want_depth = depth_m(c.deposit[j * t + i]);
                assert_eq!(src.deposited_depth_m(d).unwrap(), Some(want_depth), "tile {}/{} cell ({i}, {j}): the deposit", id.ti, id.tj);
                assert_eq!(
                    src.fill_depth_m(d).unwrap(),
                    Some(fill_m(c.fill[j * t + i]) as f32),
                    "tile {}/{} cell ({i}, {j}): the fill",
                    id.ti,
                    id.tj
                );
                // The layer's cell is the stored change plus the fill (STRM-089): `change + pit` of `erosion_depth_m`.
                let want = (want_depth - tile.cell(i, j)).max(0.0);
                assert_eq!(src.erosion_depth_m(d).unwrap(), Some(want), "tile {}/{} cell ({i}, {j}): the erosion depth", id.ti, id.tj);
                deposited += usize::from(c.deposit[j * t + i] > 0);
            }
        }
        for b in 0..hc {
            for a in 0..hc {
                let d = regional_centre(&f.commit, id, a, b);
                let area = f32::from(c.area[b * hc + a]) / 6.0 + 10.0 - (PASS1_CELL_M2 as f32).log2();
                let got_area = src.area_log2_cells(d).unwrap().expect("an area");
                assert!((got_area - area).abs() < 1e-4, "tile {}/{} regional ({a}, {b}): the area {got_area} against {area}", id.ti, id.tj);
                let got_m = src.moisture(d).unwrap().expect("a moisture");
                assert!(
                    (got_m - f32::from(c.moisture[b * hc + a]) / 255.0).abs() < 1e-6,
                    "tile {}/{} regional ({a}, {b}): the moisture",
                    id.ti,
                    id.tj
                );
                moist += usize::from(c.moisture[b * hc + a] > 0);
            }
        }
    }
    assert!(deposited > 0 && moist > 0, "the fixture has deposits and runoff on its tiles");
    // The erosion depth is STRM-075's removal as the cache crate states it, from the stored change and the pit.
    let id = tiles_of(&f.commit)[0];
    let stored = planet_cache::l_writer::read_l_tile(&store, &f.w, f.commit.spec.res, &l, &f.commit, id).unwrap().unwrap();
    let key = f.commit.channels[&(id.face.0, id.ti, id.tj)];
    let c = read_tile_channels(&store, &f.w, f.commit.spec.res, &l, LOCAL_PER_REGIONAL as u32, Some(key), id).unwrap().unwrap();
    for k in (0..t * t).step_by(37) {
        let d = centre(&f.commit, id, k % t, k / t);
        let want = erosion_depth_m(c.deposit[k], stored.core[k], fill_m(c.fill[k]) as f32);
        let got = src.erosion_depth_m(d).unwrap().unwrap();
        assert!((got - want).abs() < 2e-3, "cell {k}: erosion {got} against erosion_depth_m {want}");
    }
}

// spec: STRM-075, TEST-215
#[test]
fn a_tile_asked_for_together_is_decoded_once_and_an_evicted_tile_reads_the_same_under_a_bound() {
    let f = baked("cc-cache");
    let layer = layer_of(&f, &f.commit);
    let tiles = tiles_of(&f.commit);
    assert!(tiles.len() >= 2, "the fixture has two tiles at least");
    let src = Arc::new(layer.channels(1 << 26).unwrap());
    let id = tiles[0];
    let d = centre(&f.commit, id, 5, 7);
    std::thread::scope(|s| {
        for _ in 0..4 {
            let src = src.clone();
            s.spawn(move || {
                for _ in 0..20 {
                    src.deposited_depth_m(d).unwrap();
                }
            });
        }
    });
    assert_eq!(src.decodes(), 1, "workers asking together decode the tile once");
    // A bound of one tile: reading two tiles in turn evicts and decodes again, the values stay.
    let t = f.commit.spec.l_spec().grid.tile;
    let one_tile = 3 * t * t + 2 * (t / LOCAL_PER_REGIONAL) * (t / LOCAL_PER_REGIONAL);
    let small = layer.channels(one_tile + one_tile / 2).unwrap();
    let (a, b) = (centre(&f.commit, tiles[0], 9, 9), centre(&f.commit, tiles[1], 9, 9));
    let first = (small.deposited_depth_m(a).unwrap(), small.fill_depth_m(b).unwrap());
    for _ in 0..3 {
        assert_eq!((small.deposited_depth_m(a).unwrap(), small.fill_depth_m(b).unwrap()), first, "an evicted tile reads the same values");
    }
    assert!(small.decodes() > 2, "the bound of one tile evicted a tile: {} decodes", small.decodes());
    assert!(small.cached_bytes() <= one_tile + one_tile / 2, "the cache stays under its bound: {} bytes", small.cached_bytes());
}

// spec: STRM-075, STRM-088, TEST-215
#[test]
fn the_read_is_continuous_across_a_tile_edge_and_a_tile_without_channels_gives_none() {
    let f = baked("cc-edge");
    let layer = layer_of(&f, &f.commit);
    let src = layer.channels(1 << 26).unwrap();
    let g = f.commit.spec.l_spec().grid;
    let n = g.cells as f64;
    // Two neighbouring tiles of the commit: a pair along i.
    let pair = tiles_of(&f.commit)
        .into_iter()
        .find(|a| f.commit.channels.contains_key(&(a.face.0, a.ti + 1, a.tj)))
        .expect("two neighbouring tiles");
    let edge = ((pair.ti as usize + 1) * g.tile) as f64;
    let at = |x: f64, j: f64| {
        face_to_direction(&TangentWarp, pair.face, 2.0 * x / n - 1.0, 2.0 * (pair.tj as usize * g.tile) as f64 / n + 2.0 * j / n - 1.0)
    };
    // 0.05 cell either side of the edge the read is the bilinear mix of the last column of the left tile and the first of the right: the neighbouring tile's cells are read, there is no jump.
    let store = TileStore::open(f.dir.path(), f.w.params()).unwrap();
    let l = f.commit.spec.l_spec();
    let right = TileId { face: pair.face, ti: pair.ti + 1, tj: pair.tj };
    let read = |id: TileId| {
        let key = f.commit.channels[&(id.face.0, id.ti, id.tj)];
        read_tile_channels(&store, &f.w, f.commit.spec.res, &l, LOCAL_PER_REGIONAL as u32, Some(key), id).unwrap().unwrap()
    };
    let (cl, cr) = (read(pair), read(right));
    let t = g.tile;
    let hc = t / LOCAL_PER_REGIONAL;
    for row in [3usize, 20, 40] {
        let (left_v, right_v) = (f64::from(depth_m(cl.deposit[row * t + t - 1])), f64::from(depth_m(cr.deposit[row * t])));
        for (dx, f_right) in [(-0.05, 0.45), (0.05, 0.55)] {
            let got = src.deposited_depth_m(at(edge + dx, row as f64 + 0.5)).unwrap().unwrap();
            let want = ((1.0 - f_right) * left_v + f_right * right_v) as f32;
            assert!((got - want).abs() < 1e-4, "the deposit across the edge at row {row}, {dx:+} cell: {got} against {want}");
        }
    }
    for rrow in [1usize, 3, 6] {
        let (left_v, right_v) = (f64::from(cl.moisture[rrow * hc + hc - 1]), f64::from(cr.moisture[rrow * hc]));
        let half_cell = 0.05 / LOCAL_PER_REGIONAL as f64;
        for (dx, f_right) in [(-0.05, 0.5 - half_cell), (0.05, 0.5 + half_cell)] {
            let got = src.moisture(at(edge + dx, (rrow * LOCAL_PER_REGIONAL + LOCAL_PER_REGIONAL / 2) as f64)).unwrap().unwrap();
            let want = (((1.0 - f_right) * left_v + f_right * right_v) / 255.0) as f32;
            assert!((got - want).abs() < 1e-5, "the moisture across the edge at regional row {rrow}, {dx:+} cell: {got} against {want}");
        }
    }
    // A commit that names no channels for the right tile: its cells are the nearest present cell of the read; a read inside it with no neighbour present gives none.
    let mut commit = f.commit.clone();
    commit.channels.remove(&(pair.face.0, pair.ti + 1, pair.tj));
    let layer2 = layer_of(&f, &commit);
    let src2 = layer2.channels(1 << 26).unwrap();
    let inside = centre(&commit, TileId { face: pair.face, ti: pair.ti + 1, tj: pair.tj }, g.tile / 2, g.tile / 2);
    assert_eq!(src2.deposited_depth_m(inside).unwrap(), None, "a tile the commit names no channels for gives none");
    assert!(src2.deposited_depth_m(centre(&commit, pair, 10, 10)).unwrap().is_some(), "a tile that has them still reads");
}

// spec: STRM-075, STRM-088, TEST-215
#[test]
fn a_commit_without_channels_a_missing_record_and_another_key_are_refused_naming_the_tile_and_the_commit() {
    let f = baked("cc-refuse");
    let bare = Commit::new(f.commit.spec, f.commit.tables, f.commit.tiles.clone(), f.commit.graph_h1_cells, f.commit.graph.clone());
    let layer = layer_of(&f, &bare);
    let e = layer.channels(1 << 20).err().expect("a commit without channels has no reader");
    assert!(e.contains("names no channels") && e.contains(&format!("{:016x}", bare.id)), "the refusal says so and names the commit: {e}");

    // A record the store lacks: the same commit over an empty store.
    let empty = Dir::new("cc-empty");
    std::fs::create_dir_all(empty.path()).unwrap();
    let store = Arc::new(TileStore::open(empty.path(), f.w.params()).unwrap());
    let layer = Arc::new(CommitLayer::with_commit(store, Arc::new(world()), f.commit.clone(), 8, l_change_range()));
    let src = layer.channels(1 << 20).unwrap();
    let id = tiles_of(&f.commit)[0];
    let e = src.deposited_depth_m(centre(&f.commit, id, 3, 3)).unwrap_err();
    assert!(
        e.contains(&format!("{}/{}/{}", id.face.0, id.ti, id.tj)) && e.contains(&format!("{:016x}", f.commit.id)),
        "the error names the tile and the commit: {e}"
    );

    // A record under another key than the commit names.
    let mut wrong = f.commit.clone();
    let k = wrong.channels.get_mut(&(id.face.0, id.ti, id.tj)).unwrap();
    k.0[0] ^= 0xFF;
    let named = *k;
    let src = layer_of(&f, &wrong).channels(1 << 20).unwrap();
    let e = src.moisture(regional_centre(&wrong, id, 2, 2)).unwrap_err();
    assert!(e.contains(&named.to_string()) && e.contains(&format!("{:016x}", wrong.id)), "the error names the key and the commit: {e}");
}
