//! Tier A, STRM-075 (TEST-215, S-GroundTex-1 E5): the reader of the kind 21 channels over a commit. The fixture region of TEST-197 (the ridge that falls to the sea, a constant runoff) is baked; the reader gives, at every
//! cell centre, the decoded stored codes (the deposit and the fill at the local centres, the area and the moisture at the regional centres), the erosion depth as `erosion_depth_m` of the stored change and the pit,
//! decodes a tile once however many workers ask together, keeps its cache under its bound and reads the same values after an eviction, reads continuously across a tile's edge, and refuses a commit without channels,
//! a record the store lacks and a record under another key, naming the tile and the commit.

use std::sync::Arc;

use crate::l_writer::{world, Dir};
use planet_cache::commit_channels::{channel_over, Plane};
use planet_cache::l_layer::{l_change_range, CommitLayer};
use planet_cache::l_writer::Commit;
use planet_cache::pack::TileStore;
use planet_cache::region_bake::{bake_region, RegionSpec, LOCAL_PER_REGIONAL};
use planet_cache::tile_channels::{erosion_depth_m, read_tile_channels};
use planet_core::cube::{face_to_direction, TangentWarp};
use planet_core::{Face, Vec3};
use planet_generators::bake::face::fill_m;
use planet_generators::bake::tile::{depth_m, TileId};
use planet_generators::channels::{pass1_cell_m2, ChannelSource};
use planet_generators::drivers::encode_unit;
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
                let area =
                    (f64::from(c.area[b * hc + a]) / 6.0 + 10.0 - libm::log2(pass1_cell_m2(R, l.grid.cells / LOCAL_PER_REGIONAL))) as f32;
                let got_area = src.area_log2_cells(d).unwrap().expect("an area");
                assert!((got_area - area).abs() < 1e-4, "tile {}/{} regional ({a}, {b}): the area {got_area} against {area}", id.ti, id.tj);
                let got_m = src.moisture(d).unwrap().expect("a moisture");
                let code = c.moisture[b * hc + a];
                assert_eq!(got_m, (f64::from(code) / 255.0) as f32, "tile {}/{} regional ({a}, {b}): the moisture", id.ti, id.tj);
                // The driver block's own encoding of the read gives the stored code back (the round trip of E5's gate).
                assert_eq!(
                    encode_unit(f64::from(got_m)),
                    code,
                    "tile {}/{} regional ({a}, {b}): the moisture code after the block's encoding",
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
        assert_eq!(got, want, "cell {k}: erosion {got} against erosion_depth_m {want}");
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
    // A commit that names no channels for the right tile: its cells take the neighbour's value, a read inside it with no neighbour present gives none.
    let mut commit = f.commit.clone();
    commit.channels.remove(&(pair.face.0, pair.ti + 1, pair.tj));
    let layer2 = layer_of(&f, &commit);
    let src2 = layer2.channels(1 << 26).unwrap();
    let inside = centre(&commit, TileId { face: pair.face, ti: pair.ti + 1, tj: pair.tj }, g.tile / 2, g.tile / 2);
    assert_eq!(src2.deposited_depth_m(inside).unwrap(), None, "a tile the commit names no channels for gives none");
    assert!(src2.deposited_depth_m(centre(&commit, pair, 10, 10)).unwrap().is_some(), "a tile that has them still reads");
    // 0.3 cell into the absent tile (the last column of the left tile is the nearest present cell), at a row centre: the left column's value.
    let row_v = f64::from(depth_m(cl.deposit[20 * t + t - 1]));
    let into = src2.deposited_depth_m(at(edge + 0.3, 20.5)).unwrap().expect("the strip beside the tile reads");
    assert!(
        (f64::from(into) - row_v).abs() < 1e-4,
        "0.3 cell into the absent tile the read is the left column's value: {into} against {row_v}"
    );
    // A direction that is none is an error, not a panic.
    assert!(src2.moisture(Vec3::ZERO).is_err() && src2.moisture(Vec3::new(f64::NAN, 0.0, 1.0)).is_err(), "no direction is an error");
    // The strip beside the absent tile reads the left column's values, continuously along the edge (no jump where the nearer cell changes): 0.9 of a cell beyond the last column's centre, across the midline of two rows.
    let mut steepest = 0.0_f64;
    for row in [3usize, 10, 20, 30, 40, 50] {
        let (v0, v1) = (f64::from(depth_m(cl.deposit[row * t + t - 1])), f64::from(depth_m(cl.deposit[(row + 1) * t + t - 1])));
        steepest = steepest.max((v1 - v0).abs());
        let x = edge - 0.5 + 0.9;
        for eps in [-1e-3, 0.0, 1e-3] {
            let fy = 0.5 + eps;
            let got = src2.deposited_depth_m(at(x, row as f64 + 0.5 + fy)).unwrap().expect("the strip beside the tile reads");
            let want = ((1.0 - fy) * v0 + fy * v1) as f32;
            assert!(
                (got - want).abs() < 1e-3,
                "the deposit in the strip beside the absent tile at row {row}, fy {fy}: {got} against {want}"
            );
        }
    }
    assert!(steepest > 0.01, "the left column changes between some pair of rows, so the continuity check is not vacuous: {steepest}");
}

// spec: STRM-075, STRM-088, TEST-215
#[test]
fn a_read_over_two_commits_takes_each_cell_from_the_commit_that_holds_its_tile() {
    let f = baked("cc-over");
    let g = f.commit.spec.l_spec().grid;
    let n = g.cells as f64;
    let pair = tiles_of(&f.commit)
        .into_iter()
        .find(|a| f.commit.channels.contains_key(&(a.face.0, a.ti + 1, a.tj)))
        .expect("two neighbouring tiles");
    let right = TileId { face: pair.face, ti: pair.ti + 1, tj: pair.tj };
    // Commit A holds every tile but the right one, commit B only the right one: a read at their border mixes both, as the one commit does.
    let (mut a, mut b) = (f.commit.clone(), f.commit.clone());
    a.channels.remove(&(right.face.0, right.ti, right.tj));
    b.channels.retain(|k, _| *k == (right.face.0, right.ti, right.tj));
    let (la, lb, lall) = (layer_of(&f, &a), layer_of(&f, &b), layer_of(&f, &f.commit));
    let (sa, sb, sall) = (la.channels(1 << 26).unwrap(), lb.channels(1 << 26).unwrap(), lall.channels(1 << 26).unwrap());
    let edge = ((pair.ti as usize + 1) * g.tile) as f64;
    let at = |x: f64, j: f64| {
        face_to_direction(&TangentWarp, pair.face, 2.0 * x / n - 1.0, 2.0 * (pair.tj as usize * g.tile) as f64 / n + 2.0 * j / n - 1.0)
    };
    for (plane, row) in [(Plane::Deposit, 20.5), (Plane::Fill, 20.5), (Plane::Moisture, 20.0), (Plane::Area, 20.0)] {
        for dx in [-0.3, 0.0, 0.3] {
            let d = at(edge + dx, row);
            let want = channel_over(&[&sall], d, plane).unwrap().expect("the whole commit reads");
            let got = channel_over(&[&sa, &sb], d, plane).unwrap().expect("the two commits read");
            assert_eq!(got, want, "{plane:?} at {dx:+} cell of the border: the two commits give the whole commit's read");
        }
    }
    // The first commit alone has nothing beyond the border, so its read there is its extrapolation: it differs from the mix where the two sides differ.
    // Where the two sides differ, the first commit alone is not the mix (so the equality above is not vacuous).
    let differs = [3.5, 10.5, 20.5, 30.5, 40.5, 50.5].iter().any(|&row| {
        let d = at(edge + 0.3, row);
        let (alone, mixed) =
            (channel_over(&[&sa], d, Plane::Deposit).unwrap().unwrap(), channel_over(&[&sa, &sb], d, Plane::Deposit).unwrap().unwrap());
        (alone - mixed).abs() > 1e-3
    });
    assert!(differs, "the two sides' deposits differ at some row, so a read of the first commit alone differs from the mix");
}

// spec: STRM-075, STRM-088, TEST-215
#[test]
fn the_read_is_continuous_at_the_corner_of_absent_tiles() {
    let f = baked("cc-corner");
    let g = f.commit.spec.l_spec().grid;
    let (n, t) = (g.cells as f64, g.tile);
    let has = |c: &Commit, a: u32, b: u32| c.channels.contains_key(&(2, a, b));
    let at = |x: f64, y: f64| face_to_direction(&TangentWarp, Face(2), 2.0 * x / n - 1.0, 2.0 * y / n - 1.0);
    let full = layer_of(&f, &f.commit).channels(1 << 26).unwrap();
    // A block of 2 x 2 tiles whose two cells beside the corner of its first tile differ most: the absent corner cell has two different present neighbours.
    let mut best: Option<(f64, u32, u32)> = None;
    for &(_, a, b) in f.commit.channels.keys().filter(|k| k.0 == 2) {
        if has(&f.commit, a + 1, b) && has(&f.commit, a, b + 1) && has(&f.commit, a + 1, b + 1) {
            let (xe, ye) = (((a as usize + 1) * t) as f64, ((b as usize + 1) * t) as f64);
            let right = full.deposited_depth_m(at(xe + 0.5, ye - 0.5)).unwrap().unwrap();
            let above = full.deposited_depth_m(at(xe - 0.5, ye + 0.5)).unwrap().unwrap();
            let diff = f64::from((right - above).abs());
            if best.is_none_or(|(d, _, _)| diff > d) {
                best = Some((diff, a, b));
            }
        }
    }
    let (diff, a, b) = best.expect("a block of 2 x 2 tiles");
    assert!(diff > 1e-2, "the corner's neighbours differ, so the check is not vacuous: {diff}");
    let (xe, ye) = (((a as usize + 1) * t) as f64, ((b as usize + 1) * t) as f64);
    // A step of the old rule is about half the neighbours' difference; the slope of a continuous read over 0.00002 of a cell is far under a tenth of it.
    let tol = 0.1 * diff;
    // Three absent tiles of the block (all but the first): the cell at the block's inner corner has only a diagonal neighbour present, and the four cells around the corner all read that cell's value.
    {
        let mut commit = f.commit.clone();
        for key in [(2, a + 1, b), (2, a, b + 1), (2, a + 1, b + 1)] {
            assert!(commit.channels.remove(&key).is_some(), "the tile is removed");
        }
        let src = layer_of(&f, &commit).channels(1 << 26).unwrap();
        let (want, got) = (
            src.deposited_depth_m(at(xe - 0.5, ye - 0.5)).unwrap().unwrap(),
            src.deposited_depth_m(at(xe - 0.25, ye - 0.25)).unwrap().expect("the diagonal ring reads"),
        );
        assert!((got - want).abs() < 1e-4, "the cells around the inner corner take the one present diagonal cell: {got} against {want}");
    }
    // One absent tile (the first), and two absent on the diagonal (the first and the last): every crossing of the absent corner cell's centre, in x and in y, is continuous.
    for diagonal in [false, true] {
        let mut commit = f.commit.clone();
        assert!(commit.channels.remove(&(2, a, b)).is_some(), "the tile is removed");
        if diagonal {
            assert!(commit.channels.remove(&(2, a + 1, b + 1)).is_some(), "the tile is removed");
        }
        let src = layer_of(&f, &commit).channels(1 << 26).unwrap();
        for off in [0.0, 0.25] {
            let read = |x: f64, y: f64| f64::from(src.deposited_depth_m(at(x, y)).unwrap().expect("the corner reads"));
            let (cx, cy) = (xe - 0.5, ye - 0.5);
            let (l, r) = (read(cx - 1e-5, cy + off), read(cx + 1e-5, cy + off));
            assert!(
                (l - r).abs() < tol,
                "diagonal {diagonal}: the deposit across x at the corner cell's centre, y {off:+}: {l} against {r}"
            );
            let (lo, hi) = (read(cx + off, cy - 1e-5), read(cx + off, cy + 1e-5));
            assert!(
                (lo - hi).abs() < tol,
                "diagonal {diagonal}: the deposit across y at the corner cell's centre, x {off:+}: {lo} against {hi}"
            );
        }
    }
}

// spec: STRM-075, GEN-208, TEST-215
#[test]
fn the_area_unit_follows_the_commits_radius_and_cells_not_the_earth() {
    // 12,288 cells on 6,371 km: about 814 m a side; a body of a quarter the radius has a sixteenth of the cell's area.
    let earth = pass1_cell_m2(R, 12_288);
    assert!((earth.sqrt() - 814.4).abs() < 0.1, "{}", earth.sqrt());
    assert!((pass1_cell_m2(R / 4.0, 12_288) * 16.0 / earth - 1.0).abs() < 1e-12);
    assert!((pass1_cell_m2(R, 6_144) / earth - 4.0).abs() < 1e-12, "half the cells a face: four times the area");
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

// spec: STRM-090, TEST-221
#[test]
fn a_slot_holds_the_planes_cells_within_the_half_step_of_each_code_and_the_parents_block_quadrant_of_a_level_11_node() {
    use planet_cache::channel_atlas::{
        slot_of, slot_word, sqrt_code, sqrt_decode, texel_metres, unpack_slot_word, EROSION_MAX_M, FILL_MAX_M, MAX_CELLS, MIP_SIDE,
        SLOT_BYTES, SLOT_H, SLOT_W,
    };
    use planet_cache::commit_channels::cell_over;
    use planet_core::TileId as FaceTile;
    use planet_generators::compact::footprint_directions;
    use planet_generators::drivers::{decode_depth, decode_soil, encode_depth, encode_soil, DriverParams, BOX_POINTS};
    let f = baked("cc-slot");
    let layer = layer_of(&f, &f.commit);
    let src = layer.channels(1 << 26).expect("the commit names channels");
    let readers = [&src];
    // The half step of a sqrt code over `max` at the depth `d`: rounding in the code (255 sqrt(d / max)) by at most half a code.
    let half_step = |d: f64, max: f64| {
        let x = 255.0 * libm::sqrt((d / max).max(0.0));
        let (hi, lo) = ((x + 0.5) / 255.0, x / 255.0);
        max * (hi * hi) - max * (lo * lo)
    };
    // The same for the deposit's code `round(12 sqrt(m))` (GEN-111).
    let deposit_half_step = |d: f64| {
        let x = 12.0 * libm::sqrt(d.max(0.0));
        let (hi, lo) = ((x + 0.5) / 12.0, x / 12.0);
        hi * hi - lo * lo
    };
    // A level-4 node spans 32 cells here (a level-11 node of the alpine commit: 48): the node (5, 5), local cells 160 to 191 of the region (128 to 319).
    let (n, tile) = (32usize, FaceTile::new(Face(2), 4, 5, 5).unwrap());
    let (a0, b0) = (5 * 32i64, 5 * 32i64);
    let slot = slot_of(&readers, tile, n, true).unwrap().expect("the node has cells");
    assert_eq!((slot.n, slot.fine.len(), slot.mip.as_ref().map(Vec::len)), (n, (n + 2) * (n + 2), Some(MIP_SIDE * MIP_SIDE)));
    let (mut deposited, mut filled, mut eroded) = (0usize, 0usize, 0usize);
    for j in 0..n + 2 {
        for i in 0..n + 2 {
            let (a, b) = (a0 - 1 + i as i64, b0 - 1 + j as i64);
            let t = slot.fine[j * (n + 2) + i];
            assert_eq!(t[3], 255, "cell ({a}, {b}) has a value");
            let m = texel_metres(t);
            let want = |p| cell_over(&readers, Face(2), p, a, b).unwrap().expect("a value");
            let (d, fl, er) = (want(Plane::Deposit), want(Plane::Fill), want(Plane::Erosion));
            // The deposit is the stored code: exact for a cell the commit holds, within the half step of its code for a neighbour mean of an absent cell.
            assert!((m[0] - d).abs() <= deposit_half_step(d) + 1e-6, "cell ({a}, {b}) deposit {} against {d}", m[0]);
            assert!((m[1] - fl).abs() <= half_step(fl, FILL_MAX_M) + 1e-6, "cell ({a}, {b}) fill {} against {fl}", m[1]);
            assert!((m[2] - er).abs() <= half_step(er, EROSION_MAX_M) + 1e-6, "cell ({a}, {b}) erosion {} against {er}", m[2]);
            deposited += usize::from(d > 0.0);
            filled += usize::from(fl > 0.0);
            eroded += usize::from(er > 0.0);
        }
    }
    assert!(deposited > 100 && filled > 10 && eroded > 10, "the cells carry the three planes ({deposited}, {filled}, {eroded})");
    // The quadrant: texel (i, j) is what the block of the parent shows at its texel (4 qx + i, 4 qy + j): the mean of each plane over the 8 x 8 points of the footprint, through the block's own codes (the soil code over 8 m
    // for the deposit, the depth codes over 64 m); node (5, 5) is the quadrant (1, 1) of its parent.
    let mip = slot.mip.as_ref().unwrap();
    let parent = tile.parent().unwrap();
    let dirs = footprint_directions(&planet_core::cube::TangentWarp, parent);
    let (per, params) = (BOX_POINTS * BOX_POINTS, DriverParams::default());
    for jj in 0..MIP_SIDE {
        for ii in 0..MIP_SIDE {
            let (a, b) = (4 + ii, 4 + jj);
            let cell = &dirs[(b * 9 + a) * per..(b * 9 + a + 1) * per];
            let mean = |plane| {
                let v: Vec<f64> =
                    cell.iter().filter_map(|d| planet_cache::commit_channels::read_over(&readers, *d, plane).unwrap()).collect();
                (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
            };
            let got = texel_metres(mip[jj * MIP_SIDE + ii]);
            let Some(dm) = mean(Plane::Deposit) else {
                assert_eq!(mip[jj * MIP_SIDE + ii][3], 0, "no value, no texel");
                continue;
            };
            let soil = decode_soil(encode_soil(dm, &params), &params);
            let fill = decode_depth(encode_depth(mean(Plane::Fill).unwrap_or(0.0)));
            let erosion = decode_depth(encode_depth(mean(Plane::Erosion).unwrap_or(0.0)));
            assert!(
                (got[0] - soil).abs() <= deposit_half_step(soil) + 1e-6,
                "quadrant ({ii}, {jj}) deposit {} against the block's {soil}",
                got[0]
            );
            assert!(
                (got[1] - fill).abs() <= half_step(fill, FILL_MAX_M) + 1e-6,
                "quadrant ({ii}, {jj}) fill {} against the block's {fill}",
                got[1]
            );
            assert!(
                (got[2] - erosion).abs() <= half_step(erosion, EROSION_MAX_M) + 1e-6,
                "quadrant ({ii}, {jj}) erosion {} against the block's {erosion}",
                got[2]
            );
        }
    }
    // The bytes of the slot: the fine image at the top left, the quadrant below it, every other texel zero.
    let bytes = slot.to_bytes();
    assert_eq!(bytes.len(), SLOT_BYTES);
    let at = |x: usize, y: usize| <[u8; 4]>::try_from(&bytes[(y * SLOT_W + x) * 4..(y * SLOT_W + x) * 4 + 4]).unwrap();
    assert_eq!((at(0, 0), at(n + 1, n + 1), at(1, SLOT_W + 1)), (slot.fine[0], slot.fine[(n + 2) * (n + 2) - 1], mip[MIP_SIDE + 1]));
    assert_eq!((at(n + 2, 0), at(0, n + 2), at(SLOT_W - 1, SLOT_H - 1), at(MIP_SIDE, SLOT_W)), ([0; 4], [0; 4], [0; 4], [0; 4]));
    // A node with no quadrant carries none; the root tile has no parent, so it carries none to ask for; a node of a size that does not fit a slot is refused with the size named.
    assert!(slot_of(&readers, tile, 24, false).unwrap().unwrap().mip.is_none());
    assert!(slot_of(&readers, FaceTile::new(Face(2), 0, 0, 0).unwrap(), 32, true).unwrap_err().contains("no parent"));
    assert!(slot_of(&readers, tile, MAX_CELLS + 1, false).unwrap_err().contains("49"));
    // A quadrant whose parent reads a block of lattice points (parent level above BOX_MAX_LEVEL) is refused naming it.
    assert!(slot_of(&readers, FaceTile::new(Face(2), 12, 0, 0).unwrap(), 12, true).unwrap_err().contains("lattice points"));
    // A node of cells with no value reads the blocks as before: no slot.
    assert!(slot_of(&readers, FaceTile::new(Face(2), 5, 0, 0).unwrap(), 16, false).unwrap().is_none());
    // The codes: 0 and the scale, a value above the scale clamps to 255, and the slot word packs and unpacks.
    assert_eq!((sqrt_code(0.0, FILL_MAX_M), sqrt_code(FILL_MAX_M, FILL_MAX_M), sqrt_code(5.0 * FILL_MAX_M, FILL_MAX_M)), (0, 255, 255));
    assert_eq!(sqrt_decode(255, EROSION_MAX_M), EROSION_MAX_M);
    for (s, nn, m) in [(0u32, 1usize, false), (65_535, 48, true), (1234, 24, false)] {
        assert_eq!(unpack_slot_word(slot_word(s, nn, m)), Some((s, nn, m)));
    }
    assert_eq!(unpack_slot_word(0), None);
}

/// A field whose heights are the reference's and whose channels are the commit's reads (the deposit, the fill and the erosion depth at the asked directions): what a world opened with `--channels on` is to the tile builder.
struct CommitField<'a>(&'a planet_cache::commit_channels::CommitChannels);

impl planet_generators::height::HeightField for CommitField<'_> {
    fn height(&self, d: Vec3) -> f64 {
        planet_generators::height::height_at(7, d)
    }
    fn seed(&self) -> u64 {
        7
    }
    fn implementation_id(&self) -> &'static str {
        "test-commit-field"
    }
    fn version(&self) -> u32 {
        1
    }
    fn max_abs_height_m(&self) -> f64 {
        12_000.0
    }
    fn driver_channels(&self, dirs: &[Vec3]) -> Option<Vec<planet_generators::drivers::ChannelSample>> {
        use planet_cache::commit_channels::read_over;
        let r = [self.0];
        dirs.iter()
            .map(|d| {
                let g = |p| read_over(&r, *d, p).ok().flatten().map(|v| v as f32);
                Some(planet_generators::drivers::ChannelSample {
                    soil_m: g(Plane::Deposit),
                    area_log2_cells: None,
                    moisture: None,
                    fill_m: g(Plane::Fill),
                    erosion_m: g(Plane::Erosion),
                })
            })
            .collect()
    }
}

// spec: STRM-090, GEN-126, TEST-221
#[test]
fn the_quadrant_of_a_node_is_the_block_the_tile_builder_makes_for_its_parent_within_the_atlas_half_step_so_the_child_ends_its_band_on_its_parents_read(
) {
    use planet_cache::channel_atlas::{slot_of, texel_metres, EROSION_MAX_M, FILL_MAX_M, MIP_INTERVALS, MIP_SIDE};
    use planet_core::TileId as FaceTile;
    use planet_generators::compact::compact_tile_field;
    use planet_generators::drivers::{decode_depth, decode_soil, unpack_channel_word, unpack_driver_word, DriverParams};
    let f = baked("cc-real-block");
    let layer = layer_of(&f, &f.commit);
    let src = layer.channels(1 << 26).expect("the commit names channels");
    let readers = [&src];
    let field = CommitField(&src);
    let params = DriverParams::default();
    let half_step = |d: f64, max: f64| {
        let x = 255.0 * libm::sqrt((d / max).max(0.0));
        let (hi, lo) = ((x + 0.5) / 255.0, x / 255.0);
        max * (hi * hi) - max * (lo * lo)
    };
    let deposit_half_step = |d: f64| {
        let x = 12.0 * libm::sqrt(d.max(0.0));
        let (hi, lo) = ((x + 0.5) / 12.0, x / 12.0);
        hi * hi - lo * lo
    };
    let mut compared = 0usize;
    // Four nodes of level 4 that are the four quadrants of the level-3 parent (2, 2): the real block of the parent, built by the tile builder over the commit's reads.
    let parent = FaceTile::new(Face(2), 3, 2, 2).unwrap();
    let block = compact_tile_field(&field, &TangentWarp, parent, 32, R);
    for (cx, cy) in [(4u32, 4u32), (5, 4), (4, 5), (5, 5)] {
        let tile = FaceTile::new(Face(2), 4, cx, cy).unwrap();
        assert_eq!(tile.parent(), Some(parent));
        let slot = slot_of(&readers, tile, 32, true).unwrap().expect("the node has cells");
        let mip = slot.mip.as_ref().unwrap();
        let (qx, qy) = ((cx & 1) as usize * MIP_INTERVALS, (cy & 1) as usize * MIP_INTERVALS);
        for jj in 0..MIP_SIDE {
            for ii in 0..MIP_SIDE {
                let k = (qy + jj) * 9 + qx + ii;
                let t = mip[jj * MIP_SIDE + ii];
                if t[3] == 0 {
                    continue;
                }
                let got = texel_metres(t);
                let soil = decode_soil(unpack_driver_word(block.driver_words[k]).0[0], &params);
                let fill = decode_depth(unpack_channel_word(block.channel_words[k])[0]);
                let erosion = decode_depth(unpack_channel_word(block.channel_words[k])[1]);
                // The block's own codes against the atlas's: the atlas requantises the block's value (the deposit's code over 451 m, the depths over 256 m and 1,024 m): at most half a step of the atlas code.
                assert!(
                    (got[0] - soil).abs() <= deposit_half_step(soil) + 1e-6,
                    "node ({cx}, {cy}) texel ({ii}, {jj}): deposit {} against the block's {soil}",
                    got[0]
                );
                assert!(
                    (got[1] - fill).abs() <= half_step(fill, FILL_MAX_M) + 1e-6,
                    "node ({cx}, {cy}) texel ({ii}, {jj}): fill {} against the block's {fill}",
                    got[1]
                );
                assert!(
                    (got[2] - erosion).abs() <= half_step(erosion, EROSION_MAX_M) + 1e-6,
                    "node ({cx}, {cy}) texel ({ii}, {jj}): erosion {} against the block's {erosion}",
                    got[2]
                );
                compared += 1;
            }
        }
    }
    assert!(compared > 60, "the four quadrants have texels with values ({compared} of 100)");
}

// spec: STRM-090, TEST-221
#[test]
fn the_slots_of_a_frame_keep_their_tiles_across_frames_evict_the_least_recently_drawn_and_count_the_nodes_that_got_none() {
    use planet_cache::channel_atlas::{has_mip, node_cells, texel_metres, unpack_slot_word, AtlasSlots};
    use planet_cache::commit_channels::cell_over;
    use planet_core::TileId as FaceTile;
    let f = baked("cc-slots");
    let layer = layer_of(&f, &f.commit);
    let src = layer.channels(1 << 26).expect("the commit names channels");
    let readers = [&src];
    // 512 cells a face edge: level 4 nodes span 32 cells (a level-11 node of the alpine commit: 48 cells, here 32), levels 2 and 3 span too many (128, 64) and level 6 too few (8).
    assert_eq!(
        (node_cells(512, 4), node_cells(512, 3), node_cells(512, 2), node_cells(512, 5), node_cells(512, 6)),
        (Some(32), None, None, Some(16), None)
    );
    // The quadrant belongs to the coarsest atlas level (2 n over 48) and only while the parent's block is a footprint mean (parent level up to BOX_MAX_LEVEL 10).
    assert!(has_mip(32, 4) && !has_mip(16, 5) && !has_mip(24, 12) && has_mip(48, 11) && !has_mip(48, 12) && !has_mip(48, 0));
    let tile = |x: u32, y: u32| FaceTile::new(Face(2), 4, x, y).unwrap();
    // Tiles x 4..9 and y 4..9 of level 4 hold the commit's region (local cells 128 to 319); each has values.
    let first: Vec<(u32, FaceTile)> = (0..4u32).map(|k| (k, tile(4 + k % 2, 4 + k / 2))).collect();
    let mut slots = AtlasSlots::new(4);
    let (e1, dropped) = slots.plan(&readers, &first).unwrap();
    assert_eq!((e1.len(), dropped, slots.used()), (4, 0, 4));
    let mut seen = std::collections::HashSet::new();
    for e in &e1 {
        assert!(e.texels.is_some(), "a new tile's texels are written");
        assert!(seen.insert(e.slot), "a slot belongs to one tile");
        assert_eq!(unpack_slot_word(e.word), Some((e.slot, 32, true)));
        // The slot's cell texel (1, 1) is the plane's cell (a0, b0) of the node: the orientation of the node's cells.
        let t = first[e.node as usize].1;
        let (a0, b0) = (i64::from(t.x()) * 32, i64::from(t.y()) * 32);
        let bytes = e.texels.as_ref().unwrap();
        let at = |x: usize, y: usize| {
            [bytes[(y * 50 + x) * 4], bytes[(y * 50 + x) * 4 + 1], bytes[(y * 50 + x) * 4 + 2], bytes[(y * 50 + x) * 4 + 3]]
        };
        let want = cell_over(&readers, Face(2), Plane::Deposit, a0 + 5, b0 + 9).unwrap().unwrap();
        let got = texel_metres(at(1 + 5, 1 + 9))[0];
        assert!((got - want).abs() < 0.2, "node {} cell (5, 9): {got} against {want}", e.node);
    }
    // The next frame draws the same nodes: the same slots, no texels to write.
    let (e2, dropped) = slots.plan(&readers, &first).unwrap();
    assert_eq!(
        (e2.iter().map(|e| (e.node, e.slot)).collect::<Vec<_>>(), dropped),
        (e1.iter().map(|e| (e.node, e.slot)).collect::<Vec<_>>(), 0)
    );
    assert!(e2.iter().all(|e| e.texels.is_none()), "a slot that holds its node's texels is not written again");
    // Two other tiles with the four in use: the atlas is full of this frame's own nodes for all but the slots of tiles this frame does not draw.
    let more: Vec<(u32, FaceTile)> = vec![(0, tile(4, 4)), (1, tile(5, 4)), (2, tile(6, 4)), (3, tile(7, 4))];
    let (e3, dropped) = slots.plan(&readers, &more).unwrap();
    assert_eq!((e3.len(), dropped), (4, 0), "the two tiles of the last frame that this frame does not draw give their slots");
    assert_eq!(e3.iter().filter(|e| e.texels.is_some()).count(), 2, "the two new tiles are written, the two kept are not");
    // More nodes than slots, all drawn this frame: the ones that cannot get a slot are counted.
    let many: Vec<(u32, FaceTile)> = (0..6u32).map(|k| (k, tile(4 + k, 5))).collect();
    let (e4, dropped) = slots.plan(&readers, &many).unwrap();
    assert_eq!(e4.len() + dropped as usize, 6);
    assert!(dropped >= 2, "six nodes, four slots: {dropped} dropped");
    // A node outside the commit's region has no values: no entry and no slot, and it is not asked again.
    let none = vec![(0u32, tile(0, 0))];
    let (e5, dropped) = slots.plan(&readers, &none).unwrap();
    assert_eq!((e5.len(), dropped), (0, 0));
    // A node of a level that does not read the atlas has no entry.
    let coarse = vec![(0u32, FaceTile::new(Face(2), 2, 1, 1).unwrap())];
    assert!(slots.plan(&readers, &coarse).unwrap().0.is_empty());
}

// spec: STRM-090, REND-079, TEST-225
// Declared before the run (S-GroundTex-3 E1): a settled frame (every atlas node holds its slot) builds no slot, writes no texel and takes at most 0.5 ms for 1,000 nodes (the median of 21 plans; the frame thread's
// scheduler target is a p99 of 2 ms, STRM-019); the frames that build slots are measured on the reference machine in a flight (CON-20), not here.
#[test]
fn a_settled_frame_builds_no_slot_and_plans_a_thousand_nodes_within_half_a_millisecond() {
    use planet_cache::channel_atlas::AtlasSlots;
    use planet_core::TileId as FaceTile;
    let f = baked("cc-settled");
    let layer = layer_of(&f, &f.commit);
    let src = layer.channels(1 << 26).expect("the commit names channels");
    let readers = [&src];
    // The 36 level-4 nodes over the commit's region read the atlas (32 cells each); 964 nodes of level 6 (8 cells, no atlas) fill the frame to 1,000.
    let mut frame: Vec<(u32, FaceTile)> = (0..36u32).map(|k| (k, FaceTile::new(Face(2), 4, 4 + k % 6, 4 + k / 6).unwrap())).collect();
    frame.extend((0..964u32).map(|k| (36 + k, FaceTile::new(Face(2), 6, k % 64, k / 64).unwrap())));
    let mut slots = AtlasSlots::new(64);
    slots.builds_per_frame = usize::MAX;
    let t = std::time::Instant::now();
    let (first, dropped) = slots.plan(&readers, &frame).unwrap();
    println!("the first plan builds 36 slots in {:.3} ms (reported, not bounded here)", t.elapsed().as_secs_f64() * 1e3);
    assert_eq!((first.len(), dropped), (36, 0), "the region's 36 nodes get a slot");
    let mut times = Vec::new();
    for _ in 0..21 {
        let t = std::time::Instant::now();
        let (entries, dropped) = slots.plan(&readers, &frame).unwrap();
        times.push(t.elapsed().as_secs_f64() * 1e3);
        assert_eq!((entries.len(), dropped), (36, 0));
        assert!(entries.iter().all(|e| e.texels.is_none()), "a settled frame builds no slot");
    }
    times.sort_by(f64::total_cmp);
    let median = times[10];
    println!("settled atlas plan of 1,000 nodes: median {median:.3} ms (of 21), largest {:.3} ms", times[20]);
    assert!(median <= 0.5, "a settled frame's atlas plan takes {median:.3} ms for 1,000 nodes (bound 0.5 ms)");
}

// spec: STRM-090, REND-079, TEST-225
#[test]
fn a_node_built_off_the_frame_path_keeps_no_slot_while_pending_and_gets_one_when_its_image_is_ready() {
    use planet_cache::channel_atlas::{slot_of, AtlasSlots, Built};
    use planet_core::TileId as FaceTile;
    let f = baked("cc-pending");
    let layer = layer_of(&f, &f.commit);
    let src = layer.channels(1 << 26).expect("the commit names channels");
    let readers = [&src];
    let tile = |x: u32, y: u32| FaceTile::new(Face(2), 4, x, y).unwrap();
    let mut slots = AtlasSlots::new(2);
    // Two nodes hold the two slots.
    let held: Vec<(u32, FaceTile)> = vec![(0, tile(4, 4)), (1, tile(5, 4))];
    let p = slots.plan_with(512, &held, |t, n, mip| slot_of(&readers, t, n, mip).map(Built::Image)).unwrap();
    assert_eq!((p.entries.len(), p.dropped, p.pending), (2, 0, 0));
    // A frame that draws the two and a third: the third is not asked (no room), so it is not built.
    let three: Vec<(u32, FaceTile)> = vec![(0, tile(4, 4)), (1, tile(5, 4)), (2, tile(6, 4))];
    let mut asked = Vec::new();
    let p = slots
        .plan_with(512, &three, |t, n, mip| {
            asked.push(t);
            slot_of(&readers, t, n, mip).map(Built::Image)
        })
        .unwrap();
    assert_eq!((p.entries.len(), p.dropped, p.pending, asked.len()), (2, 1, 0, 0), "no room: the third node is dropped and not built");
    // A frame that draws only the third: there is room (two slots of tiles it does not draw), but its image is pending: it keeps no slot and takes none from the others.
    let third: Vec<(u32, FaceTile)> = vec![(0, tile(6, 4))];
    let p = slots.plan_with(512, &third, |_, _, _| Ok(Built::Pending)).unwrap();
    assert_eq!((p.entries.len(), p.dropped, p.pending, slots.used()), (0, 0, 1, 2), "a pending node evicts nothing");
    // The two first nodes come back: their slots and texels are still there.
    let p = slots.plan_with(512, &held, |_, _, _| Ok(Built::Pending)).unwrap();
    assert!(p.entries.len() == 2 && p.entries.iter().all(|e| e.texels.is_none()), "the held slots kept their tiles");
    // The third's image is ready: it takes the least recently drawn slot of a tile the frame does not draw, with its texels.
    let p = slots.plan_with(512, &third, |t, n, mip| slot_of(&readers, t, n, mip).map(Built::Image)).unwrap();
    assert_eq!((p.entries.len(), p.pending, slots.used()), (1, 0, 2));
    assert!(p.entries[0].texels.is_some(), "the ready image is written into its slot");
    // The room is counted once a frame and a pending node reserves it (the numerics review): two slots, one held by a drawn tile, and five new nodes answered pending: one is asked, four are dropped.
    let mut small = AtlasSlots::new(2);
    small.plan_with(512, &[(0, tile(4, 4))], |t, n, mip| slot_of(&readers, t, n, mip).map(Built::Image)).unwrap();
    let mut frame: Vec<(u32, FaceTile)> = vec![(0, tile(4, 4))];
    frame.extend((1..=5u32).map(|k| (k, tile(4 + k, 5))));
    let mut calls = 0;
    let p = small
        .plan_with(512, &frame, |_, _, _| {
            calls += 1;
            Ok(Built::Pending)
        })
        .unwrap();
    assert_eq!((calls, p.pending, p.dropped, p.entries.len()), (1, 1, 4, 1), "one free slot: one image asked, the rest dropped this frame");
}

// spec: STRM-090, TEST-221
#[test]
fn a_tile_the_store_cannot_give_is_skipped_and_registers_no_slot_the_renderer_never_received() {
    use planet_cache::channel_atlas::AtlasSlots;
    use planet_core::TileId as FaceTile;
    let f = baked("cc-slot-error");
    // One tile's record is under another key than the commit names: reading it is an error naming the tile.
    let tiles = tiles_of(&f.commit);
    let bad = tiles[0];
    let good =
        *tiles.iter().max_by_key(|t| (i64::from(t.ti) - i64::from(bad.ti)).abs() + (i64::from(t.tj) - i64::from(bad.tj)).abs()).unwrap();
    assert!(
        (i64::from(good.ti) - i64::from(bad.ti)).abs() + (i64::from(good.tj) - i64::from(bad.tj)).abs() >= 3,
        "the good tile is away from the bad one"
    );
    let mut wrong = f.commit.clone();
    wrong.channels.get_mut(&(bad.face.0, bad.ti, bad.tj)).unwrap().0[0] ^= 0xFF;
    let src = layer_of(&f, &wrong).channels(1 << 26).expect("the commit names channels");
    let readers = [&src];
    // Level-4 nodes span 32 cells: a tile of 64 cells is two nodes a side. The nodes at the tiles' own corners.
    let node = |t: TileId_| FaceTile::new(Face(2), 4, t.ti * 2, t.tj * 2).unwrap();
    type TileId_ = planet_generators::bake::tile::TileId;
    let (bad_node, good_node) = (node(bad), node(good));
    let mut slots = AtlasSlots::new(2);
    // Frame 1: the bad node first, then the good one: the bad one is skipped, the good one is built and uploaded.
    let (e1, dropped) = slots.plan(&readers, &[(0, bad_node), (1, good_node)]).unwrap();
    assert_eq!(dropped, 0);
    assert_eq!(e1.len(), 1, "only the good node has a slot");
    assert_eq!(e1[0].node, 1);
    assert!(e1[0].texels.is_some(), "its texels are in this call's entries");
    let e = slots.take_error().expect("the error of the bad tile is kept for the caller");
    assert!(e.contains(&format!("{}/{}/{}", bad.face.0, bad.ti, bad.tj)), "the error names the tile: {e}");
    assert_eq!((slots.used(), slots.take_error()), (1, None), "one slot is registered, and the error is taken once");
    // Frame 2: the same nodes: the good one is a hit (no texels), the bad one is asked again and skipped again, and no slot is registered that nothing was uploaded to.
    let (e2, _) = slots.plan(&readers, &[(0, bad_node), (1, good_node)]).unwrap();
    assert_eq!((e2.len(), e2[0].slot == e1[0].slot, e2[0].texels.is_none(), slots.used()), (1, true, true, 1));
    assert!(slots.take_error().is_some(), "the bad tile is asked again and fails again");
}

// spec: STRM-090, TEST-221
#[test]
fn a_window_of_cells_is_what_the_plane_reads_at_each_cell_centre_with_a_border_of_the_neighbours() {
    use planet_cache::commit_channels::{cell_over, window_over};
    let f = baked("cc-window");
    let layer = layer_of(&f, &f.commit);
    let src = layer.channels(1 << 26).expect("the commit names channels");
    let readers = [&src];
    let g = f.commit.spec.l_spec().grid;
    let m = g.cells as i64;
    let n = 8usize;
    let (mut present, mut border_clamped) = (0usize, 0usize);
    // Windows inside the commit's region, on its edge and across the face's edge (a0 = 0 puts the border outside the face).
    // (The commit's region is regional cells 16 to 39 of 64, so local cells 128 to 319 of 512.)
    for (a0, b0) in [(136i64, 136i64), (192, 160), (256, 256), (122, 200), (312, 300), (0, 200), (m - n as i64, 200)] {
        for plane in [Plane::Deposit, Plane::Fill, Plane::Erosion] {
            let w = window_over(&readers, Face(2), plane, a0, b0, n).unwrap();
            assert_eq!(w.len(), (n + 2) * (n + 2));
            for j in 0..n + 2 {
                for i in 0..n + 2 {
                    let (a, b) = (a0 - 1 + i as i64, b0 - 1 + j as i64);
                    let got = w[j * (n + 2) + i];
                    if (0..m).contains(&a) && (0..m).contains(&b) {
                        // Inside the face: the plane's read at the cell's centre (STRM-075: at a cell centre the value is the cell's own, or the neighbour mean of a cell with no tile).
                        let want = planet_cache::commit_channels::read_over(&readers, g.direction(Face(2), a, b), plane).unwrap();
                        assert_eq!(got, want, "{plane:?} cell ({a}, {b}) of the window at ({a0}, {b0})");
                        assert_eq!(got, cell_over(&readers, Face(2), plane, a, b).unwrap());
                    } else {
                        // Outside the face: the nearest cell of the face, the read's own clamp.
                        let want = cell_over(&readers, Face(2), plane, a.clamp(0, m - 1), b.clamp(0, m - 1)).unwrap();
                        assert_eq!(got, want, "{plane:?} border cell ({a}, {b}) takes the nearest cell of the face");
                        border_clamped += 1;
                    }
                    present += usize::from(got.is_some());
                }
            }
        }
    }
    assert!(present > 500, "the windows hold values ({present})");
    assert!(border_clamped > 40, "the windows reach over the face's edge ({border_clamped})");
}

/// The channels of several commits as one source (the read takes each cell from the commit that holds its tile, as `channel_over` does).
struct Over<'a>(Vec<&'a planet_cache::commit_channels::CommitChannels>);

impl ChannelSource for Over<'_> {
    fn identity(&self) -> u64 {
        self.0.iter().fold(0, |h, c| planet_core::hash::mix64(h ^ c.identity()))
    }
    fn area_log2_cells(&self, d: Vec3) -> Result<Option<f32>, String> {
        channel_over(&self.0, d, Plane::Area)
    }
    fn moisture(&self, d: Vec3) -> Result<Option<f32>, String> {
        channel_over(&self.0, d, Plane::Moisture)
    }
    fn deposited_depth_m(&self, d: Vec3) -> Result<Option<f32>, String> {
        channel_over(&self.0, d, Plane::Deposit)
    }
    fn fill_depth_m(&self, d: Vec3) -> Result<Option<f32>, String> {
        channel_over(&self.0, d, Plane::Fill)
    }
    fn erosion_depth_m(&self, d: Vec3) -> Result<Option<f32>, String> {
        channel_over(&self.0, d, Plane::Erosion)
    }
}

// spec: GEN-221, TEST-224
#[test]
fn the_surface_material_query_over_one_commit_and_over_the_same_planes_split_into_two_commits_gives_the_same_bits() {
    use planet_generators::surface_material::{surface_material_at, MaterialSources, SeaLiquid};
    let f = baked("cc-material");
    let g = f.commit.spec.l_spec().grid;
    let n = g.cells as f64;
    let pair = tiles_of(&f.commit)
        .into_iter()
        .find(|a| f.commit.channels.contains_key(&(a.face.0, a.ti + 1, a.tj)))
        .expect("two neighbouring tiles");
    let right = TileId { face: pair.face, ti: pair.ti + 1, tj: pair.tj };
    let (mut a, mut b) = (f.commit.clone(), f.commit.clone());
    a.channels.remove(&(right.face.0, right.ti, right.tj));
    b.channels.retain(|k, _| *k == (right.face.0, right.ti, right.tj));
    let (la, lb, lall) = (layer_of(&f, &a), layer_of(&f, &b), layer_of(&f, &f.commit));
    let (sa, sb, sall) = (la.channels(1 << 26).unwrap(), lb.channels(1 << 26).unwrap(), lall.channels(1 << 26).unwrap());
    let edge = ((pair.ti as usize + 1) * g.tile) as f64;
    let at = |x: f64, j: f64| {
        face_to_direction(&TangentWarp, pair.face, 2.0 * x / n - 1.0, 2.0 * (pair.tj as usize * g.tile) as f64 / n + 2.0 * j / n - 1.0)
    };
    let def = planet_world_def::WorldDefinition::single_planet(g.radius_m, 3);
    let field = planet_generators::height::Reference(5);
    let ocean = planet_generators::ocean::OceanGrid::zeros(64);
    let sea = SeaLiquid { ocean: &ocean, ocean_identity: 1, level_m: 0.0 };
    let (one, two) = (Over(vec![&sall]), Over(vec![&sa, &sb]));
    let s1 = MaterialSources { field: &field, channels: Some(&one), liquid: &sea };
    let s2 = MaterialSources { field: &field, channels: Some(&two), liquid: &sea };
    let (mut checked, mut read_channels) = (0, false);
    for row in [3.5, 10.5, 20.5, 30.5, 40.5, 50.5] {
        for dx in [-2.0, -0.3, 0.0, 0.3, 2.0] {
            let d = at(edge + dx, row);
            let (x, y) = (
                surface_material_at(&def, planet_world_def::BodyId::PLANET, &s1, d).unwrap(),
                surface_material_at(&def, planet_world_def::BodyId::PLANET, &s2, d).unwrap(),
            );
            let bits = |m: &planet_generators::surface_material::MaterialAnswer| -> Vec<u64> {
                m.weights.iter().map(|(_, w)| w.to_bits()).chain(m.drivers.iter().map(|v| v.to_bits())).collect()
            };
            assert_eq!(bits(&x), bits(&y), "row {row}, {dx:+} cells from the border: the split commits give the one commit's answer");
            checked += 1;
            read_channels |= x.drivers[5] != planet_generators::drivers::NEUTRAL_SOIL_M;
        }
    }
    assert_eq!(checked, 30);
    assert!(read_channels, "the query read the commit's deposit somewhere, so the equality is not of neutral values");
}
