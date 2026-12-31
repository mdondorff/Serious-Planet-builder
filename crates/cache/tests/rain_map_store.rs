//! STRM-091, GEN-243: the rain map of the global bake in the store: its record, key, codec, build, the migration of a store without it, and verification.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use planet_cache::global_store::{
    build_global, decode_rain_map, encode_rain_map, load_rain_map, rain_map_of_store, verify_global, BlockCodecError, GlobalWorld,
    KIND_GLOBAL_RAIN_MAP, RAIN_MAP_CODEC_VERSION,
};
use planet_cache::key::{Kind, PARAM_GRID_RES};
use planet_cache::pack::{PackWriter, TileStore, DEFAULT_MAX_PACK_BYTES};
use planet_core::cube::TangentWarp;
use planet_generators::global::{bake, GridSource, GLOBAL_VERSION};
use planet_generators::rain_map::RainMap;
use planet_world_def::WorldDefinition;

const R: f64 = 6_371_000.0;

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Dir {
        static N: AtomicUsize = AtomicUsize::new(0);
        let p =
            std::env::temp_dir().join(format!("planet-rain-map-store-{}-{}-{name}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        let _ = fs::remove_dir_all(&p);
        Dir(p)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn world(seed: u64) -> GlobalWorld {
    GlobalWorld::from_definition(&WorldDefinition::single_planet(R, seed)).unwrap().with_block_limit(4)
}

fn a_map(cells: u32) -> RainMap {
    let n = 6 * (cells + 1) * (cells + 1);
    RainMap::from_codes(cells, (0..n).map(|k| (k.wrapping_mul(40_503) % 0x7c00) as u16).collect()).unwrap()
}

// spec: STRM-091
#[test]
fn the_rain_map_payload_round_trips_and_a_hostile_payload_is_refused_from_its_header() {
    let m = a_map(32);
    let bytes = encode_rain_map(32, &m);
    assert_eq!(bytes[0], RAIN_MAP_CODEC_VERSION);
    let (res, back) = decode_rain_map(&bytes).unwrap();
    assert_eq!((res, back.cells(), back.key()), (32, 32, m.key()));
    assert_eq!(back.codes(), m.codes());
    assert_eq!(decode_rain_map(&bytes[..8]).unwrap_err(), BlockCodecError::Short);
    let mut v = bytes.clone();
    v[0] = 9;
    assert_eq!(decode_rain_map(&v).unwrap_err(), BlockCodecError::RainMapVersion(9));
    for res in [0u32, 513, 768, u32::MAX, 1 << 30] {
        let mut h = bytes.clone();
        h[1..5].copy_from_slice(&res.to_le_bytes());
        assert!(matches!(decode_rain_map(&h).unwrap_err(), BlockCodecError::RainMap(_)), "res {res}");
    }
    let mut raw = bytes.clone();
    raw[5..9].copy_from_slice(&7u32.to_le_bytes());
    assert!(matches!(decode_rain_map(&raw).unwrap_err(), BlockCodecError::RawLength { .. }));
    assert!(decode_rain_map(&bytes[..bytes.len() - 1]).is_err(), "a cut LZ4 block");
}

// spec: STRM-091
#[test]
fn the_key_of_the_rain_map_is_the_bakes_so_a_bake_with_other_rain_has_another_map() {
    let w = world(7);
    let base = w.rain_map_key(32);
    assert_ne!(base, w.rain_map_key(64));
    assert_ne!(base, world(8).rain_map_key(32), "another seed is another bake");
    assert_ne!(base, w.summary_key(32, 4));
    let inputs = w.rain_map_key_inputs(32);
    assert_eq!((inputs.kind, KIND_GLOBAL_RAIN_MAP), (Kind::GlobalRainMap, 22));
    assert_eq!(inputs.source, Some(w.stage_key(32)), "whatever moves the bake's rain moves its stage key");
    assert_eq!(inputs.output_params.get(&PARAM_GRID_RES), Some(&32u32.to_le_bytes().to_vec()));
    assert!(inputs.reads.is_empty());
    let r = w.rain_map_record(32, &a_map(32)).unwrap();
    assert_eq!((r.kind, r.key, r.tile), (KIND_GLOBAL_RAIN_MAP, base, GlobalWorld::summary_tile()));
    assert!(w.is_live(&r));
    let mut old = r;
    old.generator_version = GLOBAL_VERSION - 1;
    assert!(!w.is_live(&old), "the map of an older global version is dead");
    assert!(w.rain_map_record(64, &a_map(32)).is_err(), "a map of another size is not the bake's");
}

// spec: STRM-091, GEN-243
#[test]
fn a_build_writes_the_map_once_and_a_store_without_it_gains_only_the_map() {
    let w = world(7);
    let res = 32;
    let (one, three) = (Dir::new("one"), Dir::new("three"));
    assert!(build_global(one.path(), &w, res, 1, DEFAULT_MAX_PACK_BYTES).unwrap().rain_map_written);
    assert!(build_global(three.path(), &w, res, 3, DEFAULT_MAX_PACK_BYTES).unwrap().rain_map_written);
    let store = TileStore::open(one.path(), w.params()).unwrap();
    let a = load_rain_map(&store, &w, res).unwrap().unwrap();
    let b = load_rain_map(&TileStore::open(three.path(), w.params()).unwrap(), &w, res).unwrap().unwrap();
    // The map of the same bake held in memory.
    let grid = bake(w.seed(), &TangentWarp, res, 2).unwrap();
    let mem = RainMap::of_lattice(&GridSource(&grid), &2usize).unwrap();
    assert_eq!(a.codes(), mem.codes());
    assert_eq!((a.key(), b.key()), (mem.key(), mem.key()));
    assert_eq!(rain_map_of_store(&store, &w, res, 3).unwrap().key(), mem.key());
    assert!(!build_global(one.path(), &w, res, 2, DEFAULT_MAX_PACK_BYTES).unwrap().rain_map_written, "written once");

    // The store as a build before the map left it.
    let old = Dir::new("old");
    let mut writer = PackWriter::open(old.path(), w.params(), DEFAULT_MAX_PACK_BYTES).unwrap();
    for item in store.sample_records(0) {
        let rec = item.unwrap().record;
        if rec.kind != KIND_GLOBAL_RAIN_MAP {
            writer.append(&rec).unwrap();
        }
    }
    writer.finish().unwrap();
    let e = load_rain_map(&TileStore::open(old.path(), w.params()).unwrap(), &w, res).unwrap_err().to_string();
    assert!(e.contains("not stored under the current key") && e.contains("generate --global-dir"), "{e}");
    let r = build_global(old.path(), &w, res, 2, DEFAULT_MAX_PACK_BYTES).unwrap();
    assert_eq!((r.written, r.ocean_written, r.summary_written, r.rain_map_written), (0, 0, false, true), "nothing is baked again");
    let migrated = load_rain_map(&TileStore::open(old.path(), w.params()).unwrap(), &w, res).unwrap().unwrap();
    assert_eq!(migrated.key(), mem.key());
}

// spec: STRM-091
#[test]
fn verify_names_the_node_of_a_wrong_map_and_a_damaged_map() {
    let w = world(7);
    let res = 32;
    let d = Dir::new("verify");
    build_global(d.path(), &w, res, 2, DEFAULT_MAX_PACK_BYTES).unwrap();
    let store = TileStore::open(d.path(), w.params()).unwrap();
    assert!(verify_global(&store, &w, 0).passed());
    let mut codes = load_rain_map(&store, &w, res).unwrap().unwrap().codes().to_vec();
    codes[10] ^= 1;
    let wrong = w.rain_map_record(res, &RainMap::from_codes(res, codes).unwrap()).unwrap();
    let append = |r: &planet_cache::pack::Record| {
        let mut writer = PackWriter::open(d.path(), w.params(), DEFAULT_MAX_PACK_BYTES).unwrap();
        writer.append(r).unwrap();
        writer.finish().unwrap();
    };
    append(&wrong);
    let r = verify_global(&TileStore::open(d.path(), w.params()).unwrap(), &w, 0);
    assert_eq!(r.mismatches.len(), 1, "{r:?}");
    assert!(r.mismatches[0].detail.contains("node 10"), "{}", r.mismatches[0].detail);
    let mut junk = wrong.clone();
    junk.payload[0] = 9;
    append(&junk);
    let r = verify_global(&TileStore::open(d.path(), w.params()).unwrap(), &w, 0);
    assert!(r.unreadable.iter().any(|u| u.contains("rain map") && u.contains("version 9")), "{r:?}");
}
