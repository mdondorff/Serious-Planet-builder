//! Tier A, GEN-208, STRM-088, TEST-197 (ADR 0135): the driver channels of the one bake path. A fixture region (the ridge that falls to the sea, a constant runoff) is baked: every L tile has a channel record that the commit names,
//! the planes hold the codes of the regional fields and K7's deposited depth, the commit without channels keeps its id and its text, a record under another key is refused naming both keys, and the erosion depth is STRM-075's removal from the deposit and the change.

use std::sync::Arc;

use crate::l_writer::{world, Dir};
use planet_cache::l_writer::Commit;
use planet_cache::pack::TileStore;
use planet_cache::region_bake::{bake_region, region_front, RegionSpec, LOCAL_PER_REGIONAL};
use planet_cache::tile_channels::{erosion_depth_m, read_tile_channels, tile_channels_key};
use planet_core::{Face, Vec3};
use planet_generators::bake::tile::{depth_code, TileId};
use planet_generators::drivers::encode_moisture_runoff_ms;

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
}

// spec: GEN-208, GEN-182, STRM-088, TEST-197
#[test]
fn the_planes_are_the_same_bytes_on_one_two_and_eight_threads_and_on_a_second_run_of_one_l_layout() {
    // The owner's gate (2026-12-06): on one L layout the deposit is bit-exact across thread counts and schedules (GEN-182, CON-14); the regional planes are the region's own and do not depend on the L tiling
    // (the next test). A second run at the same count is another schedule of the same work.
    let runs: Vec<(usize, &str)> = vec![(1, "channels-t1"), (2, "channels-t2"), (8, "channels-t8"), (8, "channels-t8b")];
    let mut baked = Vec::new();
    for (threads, name) in runs {
        let w = world();
        let d = Dir::new(name);
        let (c, _) = bake_region(&w, &spec(threads), &base, &climate, d.path()).unwrap_or_else(|e| panic!("{threads} threads: {e}"));
        baked.push((threads, w, d, c));
    }
    let first = &baked[0];
    let l = first.3.spec.l_spec();
    let store0 = TileStore::open(first.2.path(), first.1.params()).unwrap();
    for (threads, w, d, c) in &baked[1..] {
        assert_eq!(c.channels, first.3.channels, "{threads} threads: the channel records are under the same keys");
        assert_eq!(c.id, first.3.id, "{threads} threads: the same commit");
        let store = TileStore::open(d.path(), w.params()).unwrap();
        for (&(f, ti, tj), &key) in &first.3.channels {
            let id = TileId { face: Face(f), ti, tj };
            let a = planet_cache::tile_channels::load_tile_channels_keyed(&store0, &l, id, key).unwrap().unwrap();
            let b = planet_cache::tile_channels::load_tile_channels_keyed(&store, &l, id, key).unwrap().unwrap();
            assert_eq!(a.deposit, b.deposit, "{threads} threads, tile {ti}/{tj}: the deposit plane differs");
            assert_eq!(a, b, "{threads} threads, tile {ti}/{tj}: the planes differ");
        }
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

// spec: GEN-208, STRM-075, TEST-197
#[test]
fn the_erosion_depth_is_the_removal_the_deposit_and_the_change_give_and_a_pit_is_not_erosion() {
    let code50 = depth_code(50.0);
    let deposited = planet_generators::bake::tile::depth_m(code50);
    assert!((deposited - 50.0).abs() < 1.0, "the deposit code reads back within a step ({deposited} m)");
    // A cell of -100 m of change and 50 m of deposit lost 150 m of rock to the carve; the net lowering alone would say 100.
    assert!((erosion_depth_m(code50, -100.0, 0.0) - (deposited + 100.0)).abs() < 1e-4);
    assert_eq!(erosion_depth_m(0, 0.0, 0.0), 0.0, "nothing deposited, nothing changed");
    assert_eq!(erosion_depth_m(0, 7.0, 0.0), 0.0, "a raise is not erosion");
    assert_eq!(erosion_depth_m(depth_code(3.0), 0.0, 20.0), 0.0, "a pit is not erosion");
    assert!((erosion_depth_m(0, -12.5, 0.0) - 12.5).abs() < 1e-6, "with no deposit it is the lowering");
}

// spec: GEN-208, STRM-088, TEST-197
#[test]
fn the_regional_codes_are_the_regions_own_and_the_same_bytes_on_one_and_eight_threads() {
    let (a, b) =
        (region_front(&spec(1), &base, &climate).expect("one thread"), region_front(&spec(8), &base, &climate).expect("eight threads"));
    assert_eq!(a.area_codes, b.area_codes, "the area codes do not depend on the thread count");
    assert_eq!(a.moisture_codes, b.moisture_codes, "nor do the moisture codes");
    // The codes are of the region's window alone: a tile size or halo changes nothing of them (they are made before any L tile).
    let mut other = spec(2);
    other.tile = 32;
    other.halo = 16;
    let c = region_front(&other, &base, &climate).expect("another tile grid");
    assert_eq!((c.area_codes, c.moisture_codes), (a.area_codes, a.moisture_codes), "the regional planes do not depend on the L tiling");
}

// spec: GEN-208, STRM-088, TEST-197
#[test]
fn the_area_plane_is_the_weighted_routes_discharge_and_the_moisture_plane_does_not_read_the_weight() {
    // The area plane holds the discharge Q the channels and lakes were made from (GEN-129): a weight of 8 over every cell raises it; a weight of 1 is the area. The moisture is the runoff alone.
    let heavy = |_: Vec3| (RUNOFF, 0.0, 8.0);
    let (a, b) = (region_front(&spec(2), &base, &climate).expect("weight 1"), region_front(&spec(2), &base, &heavy).expect("weight 8"));
    assert_eq!(a.moisture_codes, b.moisture_codes, "the moisture does not read the weight");
    assert_ne!(a.area_codes, b.area_codes, "the area plane reads the weight");
    let (wa, wb) = (a.area_codes.iter().map(|&c| u64::from(c)).sum::<u64>(), b.area_codes.iter().map(|&c| u64::from(c)).sum::<u64>());
    assert!(wb > wa, "a weight over 1 raises the codes ({wa} against {wb})");
    assert!(a.area_codes.iter().any(|&c| c > 30), "the fixture has catchments of some size");
}

// spec: STRM-088, STRM-089, TEST-197, TEST-202
#[test]
fn a_record_round_trips_and_a_damaged_or_foreign_one_is_refused_with_what_was_found() {
    use planet_cache::pack::{PackWriter, DEFAULT_MAX_PACK_BYTES};
    use planet_cache::tile_channels::{load_tile_channels_keyed, tile_channels_record, TileChannels};
    let w = world();
    let l = crate::l_writer::spec(7);
    let t = l.grid.tile;
    let id = TileId { face: Face(1), ti: 1, tj: 2 };
    let r = LOCAL_PER_REGIONAL;
    let h = t / r;
    let planes = TileChannels {
        ratio: r as u32,
        deposit: (0..t * t).map(|k| (k * 7 % 251) as u8).collect(),
        area: (0..h * h).map(|k| (k * 13 % 256) as u8).collect(),
        moisture: (0..h * h).map(|k| (k % 27) as u8).collect(),
        // GEN-213: 16-bit codes with steps down across a row (the wrapping deltas) and the top code.
        fill: (0..t * t).map(|k| if k % 97 == 0 { u16::MAX } else { ((k * 977) % 4096) as u16 }).collect(),
    };
    let rec = tile_channels_record(&w, 64, &l, id, &planes).expect("a record");
    let d = Dir::new("channels-rt");
    let mut writer = PackWriter::open(d.path(), w.params(), DEFAULT_MAX_PACK_BYTES).unwrap();
    writer.append(&rec).unwrap();
    // The same tile under a payload of another version and another tile size, under their own keys.
    let mut wrong_version = rec.clone();
    wrong_version.payload[9] ^= 1;
    wrong_version.key = planet_cache::key::CacheKey([9; 16]);
    let mut wrong_tile = rec.clone();
    wrong_tile.payload[1] ^= 1;
    wrong_tile.key = planet_cache::key::CacheKey([8; 16]);
    let mut truncated = rec.clone();
    truncated.payload.truncate(rec.payload.len() - 8);
    truncated.key = planet_cache::key::CacheKey([7; 16]);
    truncated.payload[13..29].copy_from_slice(&truncated.key.0);
    let mut foreign_payload = rec.clone();
    foreign_payload.key = planet_cache::key::CacheKey([4; 16]);
    let mut codec_one = rec.clone();
    codec_one.payload[0] = 1;
    codec_one.key = planet_cache::key::CacheKey([3; 16]);
    let mut other_codec = rec.clone();
    other_codec.payload[0] = 9;
    other_codec.key = planet_cache::key::CacheKey([6; 16]);
    for r in [&wrong_version, &wrong_tile, &truncated, &codec_one, &other_codec, &foreign_payload] {
        writer.append(r).unwrap();
    }
    writer.finish().unwrap();
    let store = TileStore::open(d.path(), w.params()).unwrap();
    assert_eq!(load_tile_channels_keyed(&store, &l, id, rec.key).unwrap().expect("it is there"), planes, "the planes round trip");
    for (name, key, needle) in [
        ("another version", wrong_version.key, "version"),
        ("another tile size", wrong_tile.key, "cells a side"),
        ("a cut stream", truncated.key, "planes"),
        ("another codec", other_codec.key, "codec 9"),
        ("the codec of three planes", codec_one.key, "codec 1"),
        ("a payload that names another key", foreign_payload.key, "another key"),
    ] {
        let e = load_tile_channels_keyed(&store, &l, id, key).unwrap_err().to_string();
        assert!(e.contains(needle) && e.contains(&key.to_string()), "{name}: the refusal names what was found and the key ({e})");
    }
    // STRM-089: a fill plane that is not `tile x tile` is refused when the record is made.
    let short = TileChannels { fill: vec![0; t * t - 1], ..planes.clone() };
    let e = tile_channels_record(&w, 64, &l, id, &short).unwrap_err().to_string();
    assert!(e.contains(&format!("{}", t * t - 1)), "the refusal names the length found ({e})");
    assert!(
        load_tile_channels_keyed(&store, &l, id, planet_cache::key::CacheKey([5; 16])).unwrap().is_none(),
        "no record under a key is none"
    );
}

// spec: STRM-088, TEST-197
#[test]
fn another_ratio_is_another_key_and_the_key_names_the_tile() {
    let w = world();
    let l = crate::l_writer::spec(7);
    let id = TileId { face: Face(1), ti: 1, tj: 2 };
    let k8 = tile_channels_key(&w, 64, &l, 8, id).unwrap();
    assert_ne!(k8, tile_channels_key(&w, 64, &l, 4, id).unwrap(), "another regional ratio is another key");
    assert_ne!(k8, tile_channels_key(&w, 64, &l, 8, TileId { face: Face(1), ti: 2, tj: 2 }).unwrap(), "another tile is another key");
    assert_ne!(k8, planet_cache::layer_l::l_tile_key(&w, 64, &l, id).unwrap(), "the channels are not under the L tile's key");
}
