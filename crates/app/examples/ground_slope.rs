//! SPIKE-156 (S-GroundTex-1 E4, spike code, never merged): the slope the ground inputs see, by sampling spacing, on a bench commit. The tile's texel normals are made from the surface at edge / 32 (level 10: 306 m
//! to level 16: 4.8 m); this samples the viewer's field on the same spacings over one 8 km window centred on the region's highest coarse sample and reports the slope distribution (central differences over +-1 spacing).
//! `cargo run --release -p planet --example ground_slope -- COMMIT_DIR [--seed 14] [--threads 8] [--half-km 4]`.
use std::path::PathBuf;

use planet::worldfield::WorldTerrain;
use planet_cache::l_writer::Commit;
use planet_cache::regions_file::SEED_WORLD_RADIUS_M;
use planet_core::cube::{face_to_direction, TangentWarp};
use planet_core::{Face, Vec3};
use planet_generators::height::HeightField;
use planet_world_def::WorldDefinition;

fn pct(v: &mut [f64], p: f64) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() - 1) as f64 * p).round() as usize]
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let commit_dir = PathBuf::from(&a[0]);
    let (mut seed, mut threads, mut half_km) = (14u64, 8usize, 4.0f64);
    let mut it = a[1..].iter();
    while let Some(k) = it.next() {
        let v = it.next().expect("a value");
        match k.as_str() {
            "--seed" => seed = v.parse().unwrap(),
            "--threads" => threads = v.parse().unwrap(),
            "--half-km" => half_km = v.parse().unwrap(),
            o => panic!("unknown {o}"),
        }
    }
    let def = WorldDefinition::single_planet(SEED_WORLD_RADIUS_M, seed);
    let commit = Commit::read(&commit_dir).unwrap().unwrap();
    let spec = commit.spec;
    let (n, tile) = (spec.cells as usize, spec.tile as usize);
    let tiles: Vec<(u8, u32, u32)> = commit.tiles.keys().copied().collect();
    let face = Face(tiles[0].0);
    let (ti0, ti1) = (tiles.iter().map(|t| t.1).min().unwrap() as usize, tiles.iter().map(|t| t.1).max().unwrap() as usize);
    let (tj0, tj1) = (tiles.iter().map(|t| t.2).min().unwrap() as usize, tiles.iter().map(|t| t.2).max().unwrap() as usize);
    let (x0, x1, y0, y1) = (ti0 * tile, (ti1 + 1) * tile, tj0 * tile, (tj1 + 1) * tile);
    let dir = |x: f64, y: f64| -> Vec3 { face_to_direction(&TangentWarp, face, 2.0 * x / n as f64 - 1.0, 2.0 * y / n as f64 - 1.0) };
    let metre = |p: Vec3, q: Vec3| (p.x * q.x + p.y * q.y + p.z * q.z).clamp(-1.0, 1.0).acos() * SEED_WORLD_RADIUS_M;
    let (cx, cy) = ((x0 + x1) as f64 / 2.0, (y0 + y1) as f64 / 2.0);
    let cell_m = metre(dir(cx, cy), dir(cx + 1.0, cy));
    let world = WorldTerrain::open_commit_in_memory(def, &commit_dir, threads).expect("opens");
    let field = world.field().expect("field");
    // the highest sample of a 2 km scan over the region
    let step = (2000.0 / cell_m).round().max(1.0) as usize;
    let pts: Vec<(f64, f64)> = (y0..y1).step_by(step).flat_map(|y| (x0..x1).step_by(step).map(move |x| (x as f64, y as f64))).collect();
    let hs = planet_core::par::map(&threads, pts.len(), &|k| field.height(dir(pts[k].0, pts[k].1)));
    let best = (0..pts.len()).max_by(|&i, &j| hs[i].partial_cmp(&hs[j]).unwrap()).unwrap();
    let (px, py) = pts[best];
    println!("{}: cell {cell_m:.1} m; highest 2 km sample {:.0} m at cell ({px:.0}, {py:.0}); window {} km half-width", commit_dir.display(), hs[best], half_km);
    println!("spacing_m,level,n,p50_deg,p99_deg,gt35,gt45,gt55,gt65");
    for (level, s) in [(10, 306.0), (11, 153.0), (12, 76.0), (13, 38.0), (14, 19.0), (15, 9.5), (16, 4.8)] {
        let m = ((2.0 * half_km * 1000.0 / s).round() as usize).min(1700);
        let sc = s / cell_m; // face cells per spacing
        let (ox, oy) = (px - sc * m as f64 / 2.0, py - sc * m as f64 / 2.0);
        let w = m + 3;
        let z = planet_core::par::map(&threads, w, &|r| (0..w).map(|c| field.height(dir(ox + sc * (c as f64 - 1.0), oy + sc * (r as f64 - 1.0)))).collect::<Vec<f64>>());
        let mut ang: Vec<f64> = Vec::with_capacity(m * m);
        for r in 1..=m {
            for c in 1..=m {
                let gx = (z[r][c + 1] - z[r][c - 1]) / (2.0 * s);
                let gy = (z[r + 1][c] - z[r - 1][c]) / (2.0 * s);
                ang.push(gx.hypot(gy).atan().to_degrees());
            }
        }
        let share = |d: f64| ang.iter().filter(|&&x| x > d).count() as f64 / ang.len() as f64 * 100.0;
        let (g35, g45, g55, g65) = (share(35.0), share(45.0), share(55.0), share(65.0));
        println!("{s},{level},{},{:.1},{:.1},{g35:.2},{g45:.2},{g55:.2},{g65:.2}", ang.len(), pct(&mut ang, 0.5), pct(&mut ang, 0.99));
    }
}
