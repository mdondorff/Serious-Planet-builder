//! TEST-182 / S-Erosion-5 E1: the B + L dump of a window. Runs the production bake-region path's stages (rivers off, as the explorer's window dumps): `region_front` (K5's regional solve with the
//! given margin, so that the solve window holds `region + 2 margin` regional cells a side), then K7 (`k7_tile`) on every land tile the region meets, and writes over the tiles' L cells
//! (f32 little-endian, row-major): `final.f32` (B + L, L as the commit stores it: 0.25 m counts), and with `--s0` also `s0.f32` (B + the regional change, K5's start surface) and with `--base` `base.f32` (B).
//! `window.txt` carries `L window W x H origin (x0, y0)` as the explorer's dumps, plus `box (bx0, by0, bx1, by1)` (the region in L cells of the dump, half open) and `seed`, `margin`, the spike switches.
//! The variants are the generators' spike switches in the environment (`PLANET_SPIKE_*`); none is main.
//! Usage: `bl_dump NAME FACE SEED I0,I1,J0,J1 OUT_DIR [--margin 391] [--threads 8] [--s0] [--base] [--no-k7]`. The region is in regional cells, inclusive; `margin >= (1401 - region side) / 2` gives a solve window of 1,401 cells.
use std::path::PathBuf;
use std::time::Instant;

use planet_cache::global_store::class_inputs;
use planet_cache::region_bake::{region_front_with, K5Rock, LOCAL_PER_REGIONAL};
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
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() < 5 {
        eprintln!("usage: bl_dump NAME FACE SEED I0,I1,J0,J1 OUT_DIR [--margin 391] [--threads 8] [--s0] [--base] [--no-k7]");
        std::process::exit(2);
    }
    let name = a[0].clone();
    let face: u8 = a[1].parse().expect("FACE");
    let seed: u64 = a[2].parse().expect("SEED");
    let r: Vec<usize> = a[3].split(',').map(|v| v.parse().expect("I0,I1,J0,J1")).collect();
    let out = PathBuf::from(&a[4]);
    let get = |k: &str| a.iter().position(|x| x == k).map(|i| a[i + 1].clone());
    let margin: usize = get("--margin").map_or(391, |s| s.parse().expect("--margin"));
    let threads: usize = get("--threads").map_or(8, |s| s.parse().expect("--threads"));
    let (want_s0, want_base) = (a.iter().any(|x| x == "--s0"), a.iter().any(|x| x == "--base"));
    let layout = RegionLayout::PRODUCTION;
    let t0 = Instant::now();
    let def = WorldDefinition::single_planet(SEED_WORLD_RADIUS_M, seed);
    let entry = RegionEntry { name: name.clone(), face, tiles_per_edge: layout.tiles_per_edge(), i0: 0, j0: 0, i1: 0, j1: 0 };
    let mut spec = entry.region_spec(&layout, seed, SEED_WORLD_RADIUS_M, threads, region_inputs_id(&def, seed), false);
    spec.region = (r[0], r[1], r[2], r[3]);
    spec.margin = margin;
    spec.check().unwrap_or_else(|e| panic!("the spec: {e}"));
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
    // GEN-211: the production bake's K5 drivers (the spec of a region entry asks for them)
    inputs.lithology();
    let rock_k = |d: Vec3, z: f64| inputs.carve_factor(d) * inputs.climate_k(d, z).k;
    let rock_uplift = |d: Vec3| inputs.uplift_at(d) as f32;
    let rock = K5Rock { k: &rock_k, uplift: &rock_uplift };
    let front = region_front_with(&spec, &base, &climate, Some(&rock)).unwrap_or_else(|e| panic!("the region front: {e}"));
    println!("regional solve done ({:.1} s)", t0.elapsed().as_secs_f64());
    let regional = |d: Vec3| front.regional_field.at(d);
    let t = layout.tile;
    let tiles = spec.tiles();
    let (ti0, ti1) = (tiles.iter().map(|id| id.ti).min().expect("tiles"), tiles.iter().map(|id| id.ti).max().expect("tiles"));
    let (tj0, tj1) = (tiles.iter().map(|id| id.tj).min().expect("tiles"), tiles.iter().map(|id| id.tj).max().expect("tiles"));
    let (x0, y0) = (ti0 as usize * t, tj0 as usize * t);
    let (w, h) = ((ti1 - ti0 + 1) as usize * t, (tj1 - tj0 + 1) as usize * t);
    let nloc = spec.local() as f64;
    let face_id = Face(face);
    let dir_of = |x: usize, y: usize| {
        planet_core::cube::face_to_direction(
            &TangentWarp,
            face_id,
            2.0 * (x as f64 + 0.5) / nloc - 1.0,
            2.0 * (y as f64 + 0.5) / nloc - 1.0,
        )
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
    let (mut done, mut skipped_sea) = (0usize, 0usize);
    // `--no-k7` skips the K7 tiles (`final.f32` equals `s0.f32`): the S0 reads (closed basins, relief of K5's surface) need no K7, which is most of the time of a dump.
    let no_k7 = a.iter().any(|x| x == "--no-k7");
    for id in tiles.iter().filter(|_| !no_k7) {
        if !tile_has_land(&grid, *id, &surface, 0.0, 8) {
            skipped_sea += 1;
            continue;
        }
        let res = k7_tile(&grid, *id, &base, &regional, &[], &k7, threads);
        let stored = dequantise(&quantise(&res.change));
        let (tx, ty) = (id.ti as usize * t - x0, id.tj as usize * t - y0);
        for cy in 0..t {
            for cx in 0..t {
                let p = (ty + cy) * w + tx + cx;
                fin[p] = (f64::from(base_l[p]) + f64::from(stored[cy * t + cx])) as f32;
            }
        }
        done += 1;
        println!("tile {}/{} done ({done} of {}, {:.1} s)", id.ti, id.tj, tiles.len(), t0.elapsed().as_secs_f64());
    }
    std::fs::create_dir_all(&out).expect("the output folder");
    let bytes = |v: &[f32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
    std::fs::write(out.join("final.f32"), bytes(&fin)).expect("final.f32");
    if want_s0 {
        std::fs::write(out.join("s0.f32"), bytes(&s0)).expect("s0.f32");
    }
    if want_base {
        std::fs::write(out.join("base.f32"), bytes(&base_l)).expect("base.f32");
    }
    let l = LOCAL_PER_REGIONAL;
    let bx = (r[0] * l).saturating_sub(x0).min(w);
    let by = (r[2] * l).saturating_sub(y0).min(h);
    let (bx1, by1) = (((r[1] + 1) * l).saturating_sub(x0).min(w), ((r[3] + 1) * l).saturating_sub(y0).min(h));
    let sw: Vec<String> = std::env::vars().filter(|(k, _)| k.starts_with("PLANET_SPIKE")).map(|(k, v)| format!("{k}={v}")).collect();
    let variant = if sw.is_empty() { "main".to_string() } else { sw.join(" ") };
    std::fs::write(
        out.join("window.txt"),
        format!(
            "window {name} face {face} seed {seed} region ({}, {}, {}, {}) margin {margin} solve {} x {} regional cells L window {w} x {h} origin ({x0}, {y0}) box ({bx}, {by}, {bx1}, {by1}) variant {variant} sea tiles skipped {skipped_sea}\n",
            r[0],
            r[1],
            r[2],
            r[3],
            front.solve.rw,
            front.solve.rh
        ),
    )
    .expect("window.txt");
    println!(
        "wrote final.f32{}{}, {w} x {h} L cells, box ({bx}, {by}) to ({bx1}, {by1}) ({:.1} s)",
        if want_s0 { ", s0.f32" } else { "" },
        if want_base { ", base.f32" } else { "" },
        t0.elapsed().as_secs_f64()
    );
}
