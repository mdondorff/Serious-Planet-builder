//! Tier A, GEN-208, STRM-088, TEST-197 (ADR 0135): the driver channels of the one bake path. A fixture region (the ridge that falls to the sea, a constant runoff) is baked: every L tile has a channel record that the commit names,
//! the planes hold the codes of the regional fields and K7's deposited depth, the commit without channels keeps its id and its text, a record under another key is refused naming both keys, and `erosion_depth` is the net lowering.

use std::sync::Arc;

use crate::l_writer::{world, Dir};
use planet_cache::l_writer::Commit;
use planet_cache::pack::TileStore;
use planet_cache::region_bake::{bake_region, region_front, RegionSpec, LOCAL_PER_REGIONAL};
use planet_cache::tile_channels::{erosion_depth_m, read_tile_channels, tile_channels_key};
use planet_core::{Face, Vec3};
use planet_generators::bake::tile::{depth_code, TileId};
use planet_generators::drivers::{encode_area_m2, encode_moisture_runoff_ms};

const R: f64 = 6_371_000.0;
const RUNOFF: f64 = 1.0e-8;

fn spec(threads: usize) -> RegionSpec {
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
        threads,
        res: 64,
        base_id: 7,
        inputs_id: 11,
        height_bounds: (-11_000.0, 9_000.0),
        keep_channels: false,
        rivers: true,
    }
}

fn base(d: Vec3) -> f64 {
    500.0 - 2400.0 * (d.x - 0.1) + 120.0 * libm::sin(40.0 * d.z)
}

fn climate(_: Vec3) -> (f64, f64, f64) {
    (RUNOFF, 0.0, 1.0)
}

// spec: GEN-208, STRM-088, TEST-197
#[test]
fn every_tile_of_a_region_bake_has_a_channel_record_the_commit_names_and_the_planes_hold_the_regional_codes() {
    let w = world();
    let d = Dir::new("channels-a");
    let s = spec(2);
    let (commit, _) = bake_region(&w, &s, &base, &climate, d.path()).expect("the bake");
    assert!(!commit.tiles.is_empty());
    assert_eq!(
        commit.channels.keys().collect::<Vec<_>>(),
        commit.tiles.keys().collect::<Vec<_>>(),
        "the commit names the channels of every L tile"
    );
    assert_eq!(Commit::parse(&commit.to_text()).unwrap(), commit, "the commit reads back with its channel keys");
    let front = region_front(&s, &base, &climate).expect("the front");
    let store = Arc::new(TileStore::open(d.path(), w.params()).unwrap());
    let l = commit.spec.l_spec();
    let (ri0, rj0, rw) = (front.solve.ri0 as i64, front.solve.rj0 as i64, front.solve.rw);
    let hc = s.tile / LOCAL_PER_REGIONAL;
    let (mut deposited_cells, mut wet_cells, mut area_big) = (0usize, 0usize, 0usize);
    for (&(f, ti, tj), &key) in &commit.channels {
        let id = TileId { face: Face(f), ti, tj };
        let c = read_tile_channels(&store, &w, commit.spec.res, &l, LOCAL_PER_REGIONAL as u32, Some(key), id)
            .expect("the record reads")
            .expect("it is there");
        assert_eq!((c.deposit.len(), c.area.len(), c.moisture.len()), (s.tile * s.tile, hc * hc, hc * hc));
        // The regional planes are the front's codes of the tile's block of regional cells.
        for j in 0..hc {
            for i in 0..hc {
                let cell = ((tj as usize * hc + j) as i64 - rj0) as usize * rw + ((ti as usize * hc + i) as i64 - ri0) as usize;
                assert_eq!(c.area[j * hc + i], front.area_codes[cell], "tile {ti}/{tj} regional cell ({i}, {j}): the area code");
                assert_eq!(
                    c.moisture[j * hc + i],
                    front.moisture_codes[cell],
                    "tile {ti}/{tj} regional cell ({i}, {j}): the moisture code"
                );
                wet_cells += usize::from(c.moisture[j * hc + i] > 0);
                area_big += usize::from(c.area[j * hc + i] > 0);
            }
        }
        deposited_cells += c.deposit.iter().filter(|&&d| d > 0).count();
    }
    assert_eq!(encode_moisture_runoff_ms(RUNOFF), 27, "the fixture's runoff of 315.6 mm a year is code 27");
    assert!(wet_cells > 0, "land cells carry the fixture's runoff");
    assert!(area_big > 0, "some regional cell drains more than 1,024 m2");
    assert!(deposited_cells > 0, "K7's sweep put material somewhere on the fixture");
    let _ = (depth_code(0.0), encode_area_m2(0.0));
}

// spec: GEN-208, STRM-088, TEST-197
#[test]
fn the_planes_are_the_same_bytes_on_one_and_eight_threads() {
    let (w1, w8) = (world(), world());
    let (d1, d8) = (Dir::new("channels-t1"), Dir::new("channels-t8"));
    let (c1, _) = bake_region(&w1, &spec(1), &base, &climate, d1.path()).expect("one thread");
    let (c8, _) = bake_region(&w8, &spec(8), &base, &climate, d8.path()).expect("eight threads");
    assert_eq!(c1.channels, c8.channels, "the channel records are under the same keys");
    let (s1, s8) = (TileStore::open(d1.path(), w1.params()).unwrap(), TileStore::open(d8.path(), w8.params()).unwrap());
    let l = c1.spec.l_spec();
    for (&(f, ti, tj), &key) in &c1.channels {
        let id = TileId { face: Face(f), ti, tj };
        let a = planet_cache::tile_channels::load_tile_channels_keyed(&s1, &l, id, key).unwrap().unwrap();
        let b = planet_cache::tile_channels::load_tile_channels_keyed(&s8, &l, id, key).unwrap().unwrap();
        assert_eq!(a, b, "tile {ti}/{tj}: the planes differ between thread counts");
    }
}

// spec: STRM-088, TEST-197
#[test]
fn a_commit_without_channels_keeps_its_text_and_id_and_a_commit_with_them_has_another_id() {
    let w = world();
    let d = Dir::new("channels-old");
    let (commit, _) = bake_region(&w, &spec(2), &base, &climate, d.path()).expect("the bake");
    let bare = Commit::new(commit.spec, commit.tables, commit.tiles.clone(), commit.graph_h1_cells, commit.graph.clone());
    assert!(bare.channels.is_empty() && !bare.to_text().contains("channels "), "a commit made without channels names none");
    assert_eq!(Commit::parse(&bare.to_text()).unwrap(), bare, "and reads back as it was");
    assert_ne!(bare.id, commit.id, "naming the channels changes the id");
    assert_eq!(bare.clone().with_channels(commit.channels.clone()).id, commit.id, "the id is a function of the keys");
}

// spec: STRM-088, TEST-197
#[test]
fn a_channel_record_under_another_key_is_refused_naming_both_keys() {
    let w = world();
    let d = Dir::new("channels-key");
    let (commit, _) = bake_region(&w, &spec(2), &base, &climate, d.path()).expect("the bake");
    let store = TileStore::open(d.path(), w.params()).unwrap();
    let (&(f, ti, tj), &named) = commit.channels.iter().next().expect("a tile");
    let id = TileId { face: Face(f), ti, tj };
    let mut other = commit.spec.l_spec();
    other.inputs_id ^= 1;
    let want = tile_channels_key(&w, commit.spec.res, &other, LOCAL_PER_REGIONAL as u32, id).unwrap();
    let e = read_tile_channels(&store, &w, commit.spec.res, &other, LOCAL_PER_REGIONAL as u32, Some(named), id).unwrap_err().to_string();
    assert!(e.contains(&named.to_string()) && e.contains(&want.to_string()), "the refusal names both keys: {e}");
    assert!(
        read_tile_channels(&store, &w, commit.spec.res, &other, LOCAL_PER_REGIONAL as u32, None, id).unwrap().is_none(),
        "a commit that names none gives none"
    );
}

// spec: GEN-208, TEST-197
#[test]
fn the_erosion_depth_is_the_net_lowering_of_the_change() {
    assert_eq!(erosion_depth_m(-12.5), 12.5);
    assert_eq!(erosion_depth_m(0.0), 0.0);
    assert_eq!(erosion_depth_m(7.0), 0.0, "a raise is not erosion");
}
