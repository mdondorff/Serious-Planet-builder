//! SPIKE (S-Erosion-1 E2, ADR 0132 claim 3): the width of H1's channels against the 102 m local cell on a window. Prelude as `window_dump`; dumps a window's base and S0 on the L grid, the inputs of SPIKE-140's measures (`base.f32` the C1 read of the base lattice at L, `s0.f32` the base plus
//! the regional solve's change read at L, little-endian f32, row-major, the regional solve's window of `(region + 2 margin) x 8` cells a side, 8,160 for a 620-cell window with margin 200).
//! Usage: `window_dump WINDOW OUT_DIR [--margin M] [--threads T] [--variant NAME]`, WINDOW one of r1h, r3a, r3b, m1, f1 (`planet_cache::window_draw::FIVE`).
//! The variants are the generators' spike switches PLANET_SPIKE_BELT_LO and PLANET_SPIKE_STRIKE_S (spike code, never merged); the label only names the run, `main` is today's base.
#![allow(clippy::too_many_arguments)]

use std::path::PathBuf;
use std::time::Instant;

use planet_cache::global_store::{class_inputs, class_inputs_key};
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
        Ok(GlobalSample { continent: 0.0, elevation_m: self.z[(j - self.j0) * self.w + (i - self.i0)], temperature_c: 0.0, precipitation_mm: 0.0 })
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
    // The burnt line is the channel's points in L cells; each step's length is its metres, its width the law's `7.2 sqrt(Q)` at the discharge of the step's first point (m3/s).
    let cell_m = 101.8;
    let law = planet_generators::bake::k7::WidthLaw::STANDARD;
    let edges = [0.0, 25.0, 50.0, cell_m, 200.0, 300.0, 600.0, f64::INFINITY];
    let mut len = [0.0f64; 7];
    let mut total = 0.0;
    let (mut steps_diag, mut steps) = (0usize, 0usize);
    for ch in &front.feed.channels {
        for k in 0..ch.points.len().saturating_sub(1) {
            let ((x0, y0), (x1, y1)) = (ch.points[k], ch.points[k + 1]);
            let l = ((x1 - x0).hypot(y1 - y0)) * cell_m;
            let q = ch.q.get(k).copied().unwrap_or(0.0);
            let w = law.width_m(q);
            let bin = (0..7).find(|&b| w >= edges[b] && w < edges[b + 1]).unwrap_or(6);
            len[bin] += l;
            total += l;
            steps += 1;
            if (x1 - x0).abs() > 0.5 && (y1 - y0).abs() > 0.5 {
                steps_diag += 1;
            }
        }
    }
    println!("{name}: {} channels, {steps} steps ({steps_diag} diagonal), {:.0} km of channel line", front.feed.channels.len(), total / 1000.0);
    let labels = ["< 25 m", "25-50 m", "50-102 m", "102-200 m", "200-300 m", "300-600 m", ">= 600 m"];
    for b in 0..7 {
        println!("{name}: width {:>10}: {:5.1} % of channel length", labels[b], 100.0 * len[b] / total);
    }
    let under = len[0] + len[1] + len[2];
    println!("{name}: width under one local cell (102 m), drawn and burnt as one cell: {:.1} % of channel length", 100.0 * under / total);
}
