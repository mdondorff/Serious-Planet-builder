//! SPIKE (S-Erosion-3 E1, branch spike/stage-attribution-3555; throwaway, not production code): the stage surfaces of a region box on the L grid, for the attribution of looks to K5 or K7.
//! Runs `RegionEntry::region_spec` of the production layout (the bake-region path, rivers off), `region_front` (K5's regional solve), then K7 (`k7_tile`) on every land tile of the box, and writes
//! over the box's core (tiles x 768 cells a side, f32 little-endian, row-major): `base.f32` (B, the C1 read), `s0.f32` (B + the regional change, the start surface after K5), `final.f32`
//! (B + L, L as the commit stores it: 0.25 m counts), `box.txt`. `--check DIR` compares L with the tiles of an existing bake commit (the bench's alpine commit) and prints the largest difference.
//! The variants are the generators' spike switches in the environment (PLANET_SPIKE_C2, _DINF, _DIFF, _DIFF_CHANGE, _R3), none for main.
//! Usage: `stage_attr box FACE TI0,TJ0,TI1,TJ1 OUT_DIR [--seed N] [--threads T] [--check COMMIT_DIR]` | `stage_attr where LAT LON`.
#![allow(clippy::too_many_arguments)]

use std::path::PathBuf;
use std::time::Instant;

use planet_cache::global_store::{class_inputs, GlobalWorld};
use planet_cache::l_writer::Commit;
use planet_cache::layer_l::load_l_tile_keyed;
use planet_cache::pack::TileStore;
use planet_cache::region_bake::{region_front, LOCAL_PER_REGIONAL};
use planet_cache::regions_file::{base_lattice, region_inputs_id, RegionEntry, RegionLayout, SEED_WORLD_RADIUS_M};
use planet_core::{Face, TangentWarp, Vec3};
use planet_generators::bake::k7::{k7_tile, K7Params};
use planet_generators::bake::tile::{dequantise, quantise, tile_has_land, TileGrid};
use planet_generators::global::read_elevation_c1;
use planet_generators::runoff::{discharge_weight, pet_mm, runoff_mm};
use planet_world_def::WorldDefinition;

const SECONDS_PER_YEAR: f64 = 31_557_600.0;

fn par_fill(out: &mut [f32], w: usize, threads: usize, f: &(dyn Fn(usize) -> f64 + Sync)) {
    let rows = (out.len() / w).div_ceil(threads.max(1)).max(1);
    std::thread::scope(|s| {
        for (k, chunk) in out.chunks_mut(rows * w).enumerate() {
            s.spawn(move || {
                for (c, v) in chunk.iter_mut().enumerate() {
                    *v = f(k * rows * w + c) as f32;
                }
            });
        }
    });
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let layout = RegionLayout::PRODUCTION;
    let n = (layout.regional * LOCAL_PER_REGIONAL) as f64;
    match args.first().map(String::as_str) {
        Some("where") => {
            let lat: f64 = args[1].parse().expect("LAT");
            let lon: f64 = args[2].parse().expect("LON");
            let (la, lo) = (lat.to_radians(), lon.to_radians());
            let d = Vec3::new(la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin());
            let (face, s, t) = planet_core::cube::direction_to_face(&TangentWarp, d);
            let (x, y) = ((s + 1.0) / 2.0 * n, (t + 1.0) / 2.0 * n);
            println!("face {} L cell ({x:.2}, {y:.2}), tile ({}, {})", face.0, (x / 768.0) as usize, (y / 768.0) as usize);
        }
        Some("box") => run_box(&args[1..], layout, None),
        Some("win") => {
            // win FACE I0,I1,J0,J1 TI0,TJ0,TI1,TJ1 OUT: the solve of the regional window I0..I1 x J0..J1 (margin 200, as window_dump), K7 and the dump over the tile box only
            let r: Vec<usize> = args[2].split(",").map(|v| v.parse().expect("I0,I1,J0,J1")).collect();
            let mut rest = vec![args[1].clone(), args[3].clone(), args[4].clone()];
            rest.extend(args[5..].iter().cloned());
            run_box(&rest, layout, Some((r[0], r[1], r[2], r[3])));
        }
        _ => eprintln!("usage: stage_attr box FACE TI0,TJ0,TI1,TJ1 OUT_DIR [--seed N] [--threads T] [--check DIR] | stage_attr where LAT LON"),
    }
}

fn run_box(args: &[String], layout: RegionLayout, window: Option<(usize, usize, usize, usize)>) {
    let face: u8 = args[0].parse().expect("FACE");
    let b: Vec<u32> = args[1].split(',').map(|v| v.parse().expect("TI0,TJ0,TI1,TJ1")).collect();
    let out = PathBuf::from(&args[2]);
    let get = |k: &str| args.iter().position(|a| a == k).map(|i| args[i + 1].clone());
    let seed: u64 = get("--seed").map_or(14, |s| s.parse().expect("--seed"));
    let threads: usize = get("--threads").map_or(8, |s| s.parse().expect("--threads"));
    let t0 = Instant::now();
    let def = WorldDefinition::single_planet(SEED_WORLD_RADIUS_M, seed);
    let entry = RegionEntry { name: "attr".into(), face, tiles_per_edge: layout.tiles_per_edge(), i0: b[0], j0: b[1], i1: b[2], j1: b[3] };
    let mut spec = entry.region_spec(&layout, seed, SEED_WORLD_RADIUS_M, threads, region_inputs_id(&def, seed), false);
    match window {
        Some(r) => spec.region = r,
        None => entry.check(&layout).unwrap_or_else(|e| panic!("the box: {e}")),
    }
    spec.check().expect("the spec");
    let inputs = class_inputs(&def, seed, threads);
    let lattice = base_lattice(&def, &spec, threads);
    let base = |d: Vec3| -> f64 {
        read_elevation_c1(&lattice, &TangentWarp, d).map(f64::from).unwrap_or_else(|e| panic!("the region's base lattice: {e}"))
    };
    let orography = inputs.orography();
    let climate = |d: Vec3| {
        let (pm, tc) = (orography.precipitation_mm(d), orography.temperature_c(d));
        let ro = runoff_mm(pm, tc);
        (ro / 1000.0 / SECONDS_PER_YEAR, (pet_mm(tc) - (pm - ro)).max(0.0) / 1000.0 / SECONDS_PER_YEAR, discharge_weight(ro))
    };
    println!("base lattice done ({:.1} s)", t0.elapsed().as_secs_f64());
    let front = region_front(&spec, &base, &climate).unwrap_or_else(|e| panic!("the region front: {e}"));
    println!("regional solve done ({:.1} s)", t0.elapsed().as_secs_f64());
    let regional = |d: Vec3| front.regional_field.at(d);
    let t = layout.tile;
    let (x0, y0) = (b[0] as usize * t, b[1] as usize * t);
    let (w, h) = ((b[2] - b[0] + 1) as usize * t, (b[3] - b[1] + 1) as usize * t);
    let nloc = spec.local() as f64;
    let face_id = Face(face);
    let dir_of = |x: usize, y: usize| {
        planet_core::cube::face_to_direction(&TangentWarp, face_id, 2.0 * (x as f64 + 0.5) / nloc - 1.0, 2.0 * (y as f64 + 0.5) / nloc - 1.0)
    };
    let mut base_l = vec![0f32; w * h];
    par_fill(&mut base_l, w, threads, &|p| base(dir_of(x0 + p % w, y0 + p / w)));
    let mut s0 = vec![0f32; w * h];
    par_fill(&mut s0, w, threads, &|p| {
        let d = dir_of(x0 + p % w, y0 + p / w);
        base(d) + regional(d)
    });
    let mut fin = s0.clone();
    let grid = TileGrid { cells: spec.local(), tile: t, halo: layout.halo, radius_m: spec.radius_m };
    let k7 = K7Params::standard(spec.seed, 0.0);
    let surface = |d: Vec3| base(d) + regional(d);
    let check = get("--check").map(|d| {
        let dir = PathBuf::from(d);
        let world = GlobalWorld::from_definition(&def).expect("the world");
        let commit = Commit::read(&dir).expect("the commit").expect("a commit in the check folder");
        let store = TileStore::open(&dir, world.params()).expect("the commit's store");
        (commit, store)
    });
    let (mut worst_check, mut checked, mut skipped_sea) = (0f64, 0usize, 0usize);
    for id in spec.tiles() {
        if id.ti < b[0] || id.ti > b[2] || id.tj < b[1] || id.tj > b[3] {
            continue;
        }
        if !tile_has_land(&grid, id, &surface, 0.0, 8) {
            skipped_sea += 1;
            continue;
        }
        let r = k7_tile(&grid, id, &base, &regional, &[], &k7, threads);
        let stored = dequantise(&quantise(&r.change));
        if let Some((commit, store)) = &check {
            if let Some(&key) = commit.tiles.get(&(face, id.ti, id.tj)) {
                match load_l_tile_keyed(store, &commit.spec.l_spec(), id, key) {
                    Ok(Some(tile)) => {
                        let worst = tile.core.iter().zip(&stored).map(|(a, b)| f64::from((a - b).abs())).fold(0.0, f64::max);
                        worst_check = worst_check.max(worst);
                        checked += 1;
                    }
                    other => println!("check: tile {}/{} not read: {:?}", id.ti, id.tj, other.map(|o| o.is_some())),
                }
            }
        }
        let (tx, ty) = (id.ti as usize * t - x0, id.tj as usize * t - y0);
        for cy in 0..t {
            for cx in 0..t {
                let p = (ty + cy) * w + tx + cx;
                fin[p] = (f64::from(base_l[p]) + f64::from(stored[cy * t + cx])) as f32;
            }
        }
        println!("tile {}/{} done ({:.1} s)", id.ti, id.tj, t0.elapsed().as_secs_f64());
    }
    std::fs::create_dir_all(&out).expect("the output folder");
    let bytes = |v: &[f32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
    std::fs::write(out.join("base.f32"), bytes(&base_l)).expect("base.f32");
    std::fs::write(out.join("s0.f32"), bytes(&s0)).expect("s0.f32");
    std::fs::write(out.join("final.f32"), bytes(&fin)).expect("final.f32");
    let sw: Vec<String> = std::env::vars().filter(|(k, _)| k.starts_with("PLANET_SPIKE")).map(|(k, v)| format!("{k}={v}")).collect();
    std::fs::write(
        out.join("box.txt"),
        format!(
            "face {face} tiles {:?} origin ({x0}, {y0}) size {w} x {h} seed {seed} switches [{}] sea tiles skipped {skipped_sea}\n",
            b,
            sw.join(" ")
        ),
    )
    .expect("box.txt");
    if check.is_some() {
        println!("check: {checked} tiles compared with the commit, largest |L difference| {worst_check:.4} m");
    }
    println!("wrote base.f32, s0.f32, final.f32, {w} x {h} L cells ({:.1} s)", t0.elapsed().as_secs_f64());
}
