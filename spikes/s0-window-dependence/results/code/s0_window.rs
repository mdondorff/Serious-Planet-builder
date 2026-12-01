//! SPIKE (S-Erosion-4 E2, throwaway): S0 (the regional solve `zs`) at a place against the solve rectangle.
//! Usage: `s0_window FACE SEED CI,CJ HALF OUT_PREFIX RECT...` where each RECT is `i0,i1,j0,j1` (regional cells, margin 200 as production: the region the solve starts from).
//! The first RECT is the reference; for every other prints max and rms of the difference of `zs` over the 16 x 16 regional cells at (CI,CJ) (= the 128 L cell crop) and over (2 HALF + 1)^2 cells, and the count of cells over 1 m.
//! `PLANET_SPIKE_NOCUT=1` is read by `solve_region` in this working tree only (the window cut off).
use planet_cache::region_bake::solve_region;
use planet_cache::regions_file::{base_lattice, region_inputs_id, RegionEntry, RegionLayout, SEED_WORLD_RADIUS_M};
use planet_core::{TangentWarp, Vec3};
use planet_generators::global::read_elevation_c1;
use planet_world_def::WorldDefinition;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let face: u8 = a[0].parse().unwrap();
    let seed: u64 = a[1].parse().unwrap();
    let c: Vec<usize> = a[2].split(',').map(|v| v.parse().unwrap()).collect();
    let half: usize = a[3].parse().unwrap();
    let prefix = &a[4];
    let layout = RegionLayout::PRODUCTION;
    let def = WorldDefinition::single_planet(SEED_WORLD_RADIUS_M, seed);
    let entry = RegionEntry { name: "s0w".into(), face, tiles_per_edge: layout.tiles_per_edge(), i0: 0, j0: 0, i1: 0, j1: 0 };
    let threads = 8;
    let mut reference: Option<Vec<f64>> = None;
    for (k, r) in a[5..].iter().enumerate() {
        let v: Vec<usize> = r.split(',').map(|x| x.parse().unwrap()).collect();
        let mut spec = entry.region_spec(&layout, seed, SEED_WORLD_RADIUS_M, threads, region_inputs_id(&def, seed), false);
        spec.region = (v[0], v[1], v[2], v[3]);
        spec.check().expect("the spec");
        let t0 = std::time::Instant::now();
        let lattice = base_lattice(&def, &spec, threads);
        let base = |d: Vec3| -> f64 { read_elevation_c1(&lattice, &TangentWarp, d).map(f64::from).unwrap() };
        let s = solve_region(&spec, &base).expect("the solve");
        let at = |i: usize, j: usize| s.zs[(j - s.rj0) * s.rw + (i - s.ri0)];
        let (ci, cj) = (c[0], c[1]);
        let crop: Vec<f64> = (cj - half..=cj + half).flat_map(|j| (ci - half..=ci + half).map(move |i| (i, j))).map(|(i, j)| at(i, j)).collect();
        let side = 2 * half + 1;
        std::fs::write(format!("{prefix}-{k}.f32"), crop.iter().flat_map(|x| (*x as f32).to_le_bytes()).collect::<Vec<u8>>()).unwrap();
        match &reference {
            None => {
                println!("rect {r} (ref): {} x {} cells, {:.0} s", s.rw, s.rh, t0.elapsed().as_secs_f64());
                reference = Some(crop);
            }
            Some(rf) => {
                let stat = |lo: usize, hi: usize| {
                    let (mut mx, mut ss, mut n, mut over) = (0f64, 0f64, 0usize, 0usize);
                    for y in lo..hi {
                        for x in lo..hi {
                            let d = (crop[y * side + x] - rf[y * side + x]).abs();
                            mx = mx.max(d);
                            ss += d * d;
                            n += 1;
                            if d > 1.0 {
                                over += 1;
                            }
                        }
                    }
                    (mx, (ss / n as f64).sqrt(), over, n)
                };
                let (m1, r1, o1, n1) = stat(half - 8, half + 8);
                let (m2, r2, o2, n2) = stat(0, side);
                println!(
                    "rect {r}: {} x {} cells {:.0} s; place 16x16 max {m1:.3} m rms {r1:.3} m over1m {o1}/{n1}; crop {side}x{side} max {m2:.3} m rms {r2:.3} m over1m {o2}/{n2}",
                    s.rw,
                    s.rh,
                    t0.elapsed().as_secs_f64()
                );
            }
        }
    }
}
