//! SPIKE (S-Erosion-2 E4, spike/k5-defacet; from S-Erosion-1 E2): dumps a window's base and S0 on the L grid, the inputs of SPIKE-140's measures (`base.f32` the C1 read of the base lattice at L, `s0.f32` the base plus
//! the regional solve's change read at L, little-endian f32, row-major, the regional solve's window of `(region + 2 margin) x 8` cells a side, 8,160 for a 620-cell window with margin 200).
//! Usage: `window_dump WINDOW OUT_DIR [--margin M] [--threads T] [--variant NAME]`, WINDOW one of r1h, r3a, r3b, m1, f1 (`planet_cache::window_draw::FIVE`).
//! The variants are the generators' spike switches (SPIKE-145: PLANET_SPIKE_C2, PLANET_SPIKE_DIFF, PLANET_SPIKE_DINF; the S-Erosion-1 ones on the other branch); the label only names the run, `main` is today's base.
#![allow(clippy::too_many_arguments)]

use std::path::PathBuf;
use std::time::Instant;

use planet_cache::global_store::{class_inputs, class_inputs_key};
use planet_cache::look_sheet::{Crop, CropWriter};
use planet_cache::region_bake::{lattice_direction, region_front, RegionSpec, LOCAL_PER_REGIONAL};
use planet_cache::window_draw::FIVE;
use planet_core::{Face, TangentWarp, Vec3};
use planet_generators::global::{read_elevation_c1, GlobalSample, LatticeSource, ReadError};
use planet_generators::runoff::{discharge_weight, pet_mm, runoff_mm};
use planet_world_def::WorldDefinition;

const R: f64 = 6_371_000.0;
const LATTICE: usize = 16_384;
const REGIONAL: usize = 12_288;
const SECONDS_PER_YEAR: f64 = 31_557_600.0;

struct Lattice {
    face: Face,
    i0: usize,
    j0: usize,
    w: usize,
    h: usize,
    z: Vec<f32>,
}

impl LatticeSource for Lattice {
    fn res(&self) -> u32 {
        LATTICE as u32
    }
    fn at(&self, face: Face, i: u32, j: u32) -> Result<GlobalSample, ReadError> {
        let (i, j) = (i as usize, j as usize);
        if face != self.face || i < self.i0 || j < self.j0 || i >= self.i0 + self.w || j >= self.j0 + self.h {
            return Err(ReadError::Source(format!("node ({}, {i}, {j}) is outside the sampled rectangle", face.0)));
        }
        Ok(GlobalSample {
            continent: 0.0,
            elevation_m: self.z[(j - self.j0) * self.w + (i - self.i0)],
            temperature_c: 0.0,
            precipitation_mm: 0.0,
        })
    }
}

fn par_fill_f32(out: &mut [f32], w: usize, threads: usize, f: &(dyn Fn(usize) -> f64 + Sync)) {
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
    let name = args.first().expect("WINDOW: r1h, r3a, r3b, m1 or f1").to_lowercase();
    let out = PathBuf::from(args.get(1).expect("OUT_DIR"));
    let get = |k: &str| args.iter().position(|a| a == k).map(|i| args[i + 1].clone());
    let margin: usize = get("--margin").map_or(200, |s| s.parse().expect("--margin M"));
    let threads: usize = get("--threads").map_or(4, |s| s.parse().expect("--threads T"));
    let variant = get("--variant").unwrap_or_else(|| "main".to_string());
    let idx = ["r1h", "r3a", "r3b", "m1", "f1"].iter().position(|n| *n == name).expect("WINDOW: r1h, r3a, r3b, m1 or f1");
    let b = FIVE[idx];
    // The seeds of xtask/src/rivergate.rs's windows: R1h is seed 14, the others seed 15.
    let (face, seed) = (Face(b.face), if name == "r1h" { 14u64 } else { 15u64 });
    let region = (b.i0, b.i1, b.j0, b.j1);
    let t0 = Instant::now();
    let def = WorldDefinition::single_planet(R, seed);
    let inputs = class_inputs(&def, seed, threads);
    let (ri0, ri1, rj0, rj1) = (region.0 - margin, region.1 + margin, region.2 - margin, region.3 + margin);
    let to_node = |reg: usize| reg * LATTICE / REGIONAL;
    let (ni0, nj0) = (to_node(ri0) - 3, to_node(rj0) - 3);
    let (nw, nh) = (to_node(ri1) + 4 - ni0, to_node(rj1) + 4 - nj0);
    let mut nodes = vec![0f32; nw * nh];
    par_fill_f32(&mut nodes, nw, threads, &|p| inputs.base(lattice_direction(face, LATTICE, ni0 + p % nw, nj0 + p / nw)));
    let lattice = Lattice { face, i0: ni0, j0: nj0, w: nw, h: nh, z: nodes };
    let base = |d: Vec3| -> f64 { f64::from(read_elevation_c1(&lattice, &TangentWarp, d).expect("a node of the sampled rectangle")) };
    println!("{name}: lattice {nw} x {nh} nodes ({:.1} s)", t0.elapsed().as_secs_f64());
    let orography = inputs.orography();
    let climate = |d: Vec3| {
        let (pm, tc) = (orography.precipitation_mm(d), orography.temperature_c(d));
        let ro = runoff_mm(pm, tc);
        (ro / 1000.0 / SECONDS_PER_YEAR, (pet_mm(tc) - (pm - ro)).max(0.0) / 1000.0 / SECONDS_PER_YEAR, discharge_weight(ro))
    };
    let spec = RegionSpec {
        seed,
        face,
        radius_m: R,
        regional: REGIONAL,
        region,
        margin,
        tile: 768,
        halo: 64,
        rounds: 4,
        threads,
        res: LATTICE as u32,
        base_id: 0x6c61_7474_6963_6531 ^ (LATTICE as u64),
        inputs_id: class_inputs_key(&def, seed),
        height_bounds: (-11_000.0, 9_000.0),
        keep_channels: false,
        rivers: true,
    };
    let front = region_front(&spec, &base, &climate).unwrap_or_else(|e| panic!("the region front: {e}"));
    println!("{name}: regional solve and H1 done ({:.1} s)", t0.elapsed().as_secs_f64());
    let l = LOCAL_PER_REGIONAL;
    let (sri0, srj0, srw, srh) = (front.solve.ri0, front.solve.rj0, front.solve.rw, front.solve.rh);
    let (x0, y0, w, h) = ((sri0 * l) as i64, (srj0 * l) as i64, srw * l, srh * l);
    let n = spec.local() as f64;
    let dir_of = |x: i64, y: i64| {
        planet_core::cube::face_to_direction(&TangentWarp, face, 2.0 * (x as f64 + 0.5) / n - 1.0, 2.0 * (y as f64 + 0.5) / n - 1.0)
    };
    let mut base_l = vec![0f32; w * h];
    par_fill_f32(&mut base_l, w, threads, &|p| base(dir_of(x0 + (p % w) as i64, y0 + (p / w) as i64)));
    let mut s0 = vec![0f32; w * h];
    par_fill_f32(&mut s0, w, threads, &|p| {
        let d = dir_of(x0 + (p % w) as i64, y0 + (p / w) as i64);
        base(d) + front.regional_field.at(d)
    });
    std::fs::create_dir_all(&out).expect("the output folder");
    let bytes = |v: &[f32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
    std::fs::write(out.join("base.f32"), bytes(&base_l)).expect("base.f32");
    std::fs::write(out.join("s0.f32"), bytes(&s0)).expect("s0.f32");
    std::fs::write(
        out.join("window.txt"),
        format!(
            "window {name} face {} region {region:?} margin {margin} L window {w} x {h} origin ({x0}, {y0}) variant {variant}\n",
            face.0
        ),
    )
    .expect("window.txt");
    // The crop store of the look sheets (BUILD-067, BUILD-071): three 128-cell crops chosen on the reference run's S0 (`--ref DIR`, default this run's own), so a variant and main show the same places.
    let ref_s0: Vec<f32> = match get("--ref") {
        Some(dir) => std::fs::read(format!("{dir}/s0.f32"))
            .expect("the reference s0.f32")
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect(),
        None => s0.clone(),
    };
    assert_eq!(ref_s0.len(), w * h, "the reference dump has this window's size");
    let side = 128usize;
    let margin_l = margin * l;
    let mut squares: Vec<(f32, usize, usize)> = Vec::new();
    let mut yy = margin_l;
    while yy + side <= h - margin_l {
        let mut xx = margin_l;
        while xx + side <= w - margin_l {
            let (mut lo, mut hi, mut land) = (f32::INFINITY, f32::NEG_INFINITY, true);
            for y in (yy..yy + side).step_by(2) {
                for x in (xx..xx + side).step_by(2) {
                    let v = ref_s0[y * w + x];
                    land &= v > 0.0;
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
            }
            if land {
                squares.push((hi - lo, xx, yy));
            }
            xx += side;
        }
        yy += side;
    }
    squares.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    if !squares.is_empty() {
        let at = |q: f64| squares[((squares.len() - 1) as f64 * q) as usize];
        let crops: Vec<Crop> = [("peak", 1.0), ("mid", 0.5), ("low", 0.25)]
            .iter()
            .map(|(n, q)| {
                let (_, x, y) = at(*q);
                Crop { name: (*n).to_string(), x, y, size: side }
            })
            .collect();
        let mut writer = CropWriter::new(&out.join("crops"), w, h, l, &crops).expect("the crop store");
        writer.stage("base", "base", &base_l).expect("stage base");
        writer.stage("s0", "S0", &s0).expect("stage s0");
        let chain = format!(
            "stage-chain 1
window {x0} {y0} {w} {h}
coarse {l}
cell_m 101.8
sea_m 0
label {name}-{variant}
"
        );
        writer.manifest(&chain).expect("the crops' manifests");
    }
    println!("{name}: wrote base.f32 and s0.f32, {w} x {h} L cells, variant {variant} ({:.1} s)", t0.elapsed().as_secs_f64());
}
