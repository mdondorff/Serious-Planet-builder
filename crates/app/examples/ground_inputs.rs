//! SPIKE-156 (S-GroundTex-1 E4, spike code, never merged): the shift of a snowline and of a lapse edge per level pair of the tile climate (GEN-021), on a bench commit.
//! Three reads of the same temperature: `bench` = the climate the viewer draws on the bench (`WorldTerrain::open_commit_in_memory`'s field, tile by tile, the 9 x 9 block read bilinearly as the fragment
//! stage does), `prod` = the same tile read from a 16384-node lattice of the class source's true samples (the stored bake of the product), `truth` = the class source's pointwise temperature.
//! The shift of an iso-line between two reads is `(I_a - I_b) / |grad truth|` (first order) at the points whose truth lies within `--band` K of `--t0`; the points of the steepest quarter of
//! the gradient are the lapse edges. Writes `pairs.csv` and prints a table.
//! `cargo run --release -p planet --example ground_inputs -- COMMIT_DIR [--levels 9..17] [--step 4] [--t0 -4.5] [--band 2.5] [--gmin 0.001] [--threads 8] [--out DIR]`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use planet::worldfield::WorldTerrain;
use planet_cache::global_store::GlobalWorld;
use planet_cache::l_writer::Commit;
use planet_cache::regions_file::SEED_WORLD_RADIUS_M;
use planet_core::cube::{direction_to_face, face_to_direction, TangentWarp};
use planet_core::{Face, TileId, Vec3};
use planet_generators::climate::{climate_tile_direct, ClimateTexture};
use planet_generators::global::{GlobalSample, LatticeSource, ReadError};
use planet_generators::height::HeightField;
use planet_world_def::WorldDefinition;

/// The true class-source samples at the nodes of a lattice of `res` cells a face edge, made on demand and kept.
struct ProdLattice<'a> {
    world: &'a GlobalWorld,
    res: u32,
    memo: Mutex<HashMap<(u8, u32, u32), GlobalSample>>,
}

impl LatticeSource for ProdLattice<'_> {
    fn res(&self) -> u32 {
        self.res
    }
    fn at(&self, face: Face, i: u32, j: u32) -> Result<GlobalSample, ReadError> {
        if let Some(s) = self.memo.lock().unwrap().get(&(face.0, i, j)) {
            return Ok(*s);
        }
        let d = planet_cache::region_bake::lattice_direction(face, self.res as usize, i as usize, j as usize);
        let s = self.world.field(d);
        self.memo.lock().unwrap().insert((face.0, i, j), s);
        Ok(s)
    }
}

fn tile_of(face: Face, u: f64, v: f64, level: u8) -> (TileId, f32, f32) {
    let n = (1u64 << level) as f64;
    let (sx, sy) = ((u + 1.0) / 2.0 * n, (v + 1.0) / 2.0 * n);
    let (x, y) = ((sx.floor().max(0.0) as u32).min((1u32 << level) - 1), (sy.floor().max(0.0) as u32).min((1u32 << level) - 1));
    (TileId::new(face, level, x, y).expect("a tile"), (sx - f64::from(x)) as f32, (sy - f64::from(y)) as f32)
}

fn pct(v: &mut Vec<f64>, p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[(((v.len() - 1) as f64) * p).round() as usize]
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let commit_dir = PathBuf::from(&a[0]);
    let (mut seed, mut threads, mut lo, mut hi, mut step) = (14u64, 8usize, 9u8, 17u8, 4usize);
    let (mut t0, mut band, mut gmin) = (-4.5f64, 2.5f64, 0.001f64);
    let mut out = PathBuf::from("target/ground-inputs");
    let mut it = a[1..].iter();
    while let Some(k) = it.next() {
        let mut val = || it.next().expect("a value").clone();
        match k.as_str() {
            "--seed" => seed = val().parse().unwrap(),
            "--threads" => threads = val().parse().unwrap(),
            "--levels" => {
                let s = val();
                let (l, h) = s.split_once("..").expect("A..B");
                (lo, hi) = (l.parse().unwrap(), h.parse().unwrap());
            }
            "--step" => step = val().parse().unwrap(),
            "--t0" => t0 = val().parse().unwrap(),
            "--band" => band = val().parse().unwrap(),
            "--gmin" => gmin = val().parse().unwrap(),
            "--out" => out = PathBuf::from(val()),
            other => panic!("unknown argument {other}"),
        }
    }
    std::fs::create_dir_all(&out).unwrap();
    let def = WorldDefinition::single_planet(SEED_WORLD_RADIUS_M, seed);
    let commit = Commit::read(&commit_dir).expect("the commit").expect("a commit");
    let spec = commit.spec;
    let (n, tile) = (spec.cells as usize, spec.tile as usize);
    let tiles: Vec<(u8, u32, u32)> = commit.tiles.keys().copied().collect();
    let face = Face(tiles[0].0);
    let (ti0, ti1) = (tiles.iter().map(|t| t.1).min().unwrap() as usize, tiles.iter().map(|t| t.1).max().unwrap() as usize);
    let (tj0, tj1) = (tiles.iter().map(|t| t.2).min().unwrap() as usize, tiles.iter().map(|t| t.2).max().unwrap() as usize);
    let (x0, x1, y0, y1) = (ti0 * tile, (ti1 + 1) * tile, tj0 * tile, (tj1 + 1) * tile);
    let dir_cell = |x: f64, y: f64| face_to_direction(&TangentWarp, face, 2.0 * x / n as f64 - 1.0, 2.0 * y / n as f64 - 1.0);
    let metre = |p: Vec3, q: Vec3| (p.x * q.x + p.y * q.y + p.z * q.z).clamp(-1.0, 1.0).acos() * SEED_WORLD_RADIUS_M;
    let cell_m = metre(dir_cell(((x0 + x1) / 2) as f64, ((y0 + y1) / 2) as f64), dir_cell(((x0 + x1) / 2 + 1) as f64, ((y0 + y1) / 2) as f64));
    println!("commit {}: face {} cells {n} tile {tile}; window cells x {x0}..{x1} y {y0}..{y1}; one L cell {cell_m:.1} m", commit_dir.display(), face.0);

    let started = std::time::Instant::now();
    let world = WorldTerrain::open_commit_in_memory(def.clone(), &commit_dir, threads).expect("the commit opens in memory");
    let field = world.field().expect("the field");
    let gw = GlobalWorld::from_definition(&def).expect("the world");
    let prod = ProdLattice { world: &gw, res: 16384, memo: Mutex::new(HashMap::new()) };
    println!("opened in {:.1} s", started.elapsed().as_secs_f64());

    // the points: the window's cell centres every `step` cells
    let g = step as f64; // gradient by central differences over +-g cells
    let mut pts: Vec<(f64, f64)> = Vec::new();
    for y in (y0..y1).step_by(step) {
        for x in (x0..x1).step_by(step) {
            pts.push((x as f64 + 0.5, y as f64 + 0.5));
        }
    }
    let truth_at = |x: f64, y: f64| f64::from(gw.field(dir_cell(x, y)).temperature_c);
    let truths: Vec<(f64, f64)> = planet_core::par::map(&threads, pts.len(), &|k| {
        let (x, y) = pts[k];
        let f = truth_at(x, y);
        let gx = (truth_at(x + g, y) - truth_at(x - g, y)) / (2.0 * g * cell_m);
        let gy = (truth_at(x, y + g) - truth_at(x, y - g)) / (2.0 * g * cell_m);
        (f, gx.hypot(gy))
    });
    println!("truth on {} points in {:.1} s; truth range {:.1} .. {:.1} C", pts.len(), started.elapsed().as_secs_f64(), truths.iter().map(|t| t.0).fold(f64::MAX, f64::min), truths.iter().map(|t| t.0).fold(f64::MIN, f64::max));
    let sel: Vec<usize> = (0..pts.len()).filter(|&k| (truths[k].0 - t0).abs() <= band && truths[k].1 >= gmin).collect();
    let near: usize = (0..pts.len()).filter(|&k| (truths[k].0 - t0).abs() <= band).count();
    println!("{} of {} points lie within {band} K of {t0} C; {} of them have |grad| >= {gmin} K/m", near, pts.len(), sel.len());
    if sel.is_empty() {
        println!("no snowline in this window");
        return;
    }
    let mut gs: Vec<f64> = sel.iter().map(|&k| truths[k].1).collect();
    let g75 = pct(&mut gs, 0.75);
    println!("gradient p50 {:.4} p75 {:.4} p95 {:.4} K/m", pct(&mut gs, 0.5), g75, pct(&mut gs, 0.95));

    // the reads, per level
    let levels: Vec<u8> = (lo..=hi).collect();
    let mut bench: Vec<Vec<f64>> = Vec::new();
    let mut prodv: Vec<Vec<f64>> = Vec::new();
    let mut texel_m: Vec<f64> = Vec::new();
    for &lv in &levels {
        let mut ids: Vec<TileId> = Vec::new();
        let mut seen: HashMap<TileId, usize> = HashMap::new();
        let place: Vec<(TileId, f32, f32)> = sel
            .iter()
            .map(|&k| {
                let d = dir_cell(pts[k].0, pts[k].1);
                let (fc, u, v) = direction_to_face(&TangentWarp, d);
                assert_eq!(fc, face);
                tile_of(face, u, v, lv)
            })
            .collect();
        for (id, _, _) in &place {
            seen.entry(*id).or_insert_with(|| {
                ids.push(*id);
                ids.len() - 1
            });
        }
        let t = std::time::Instant::now();
        let tex_b: Vec<ClimateTexture> = ids.iter().map(|id| field.climate(&TangentWarp, *id)).collect();
        let tb = t.elapsed().as_secs_f64();
        let tex_p: Vec<ClimateTexture> = planet_core::par::map(&threads, ids.len(), &|k| climate_tile_direct(&prod, ids[k]).expect("prod climate"));
        let tp = t.elapsed().as_secs_f64() - tb;
        let b: Vec<f64> = place.iter().map(|(id, u, v)| f64::from(tex_b[seen[id]].sample(*u, *v).0)).collect();
        let p: Vec<f64> = place.iter().map(|(id, u, v)| f64::from(tex_p[seen[id]].sample(*u, *v).0)).collect();
        let id0 = ids[0];
        let (e0, e1) = (id0.sample_direction(&TangentWarp, 8, 0, 0), id0.sample_direction(&TangentWarp, 8, 8, 0));
        texel_m.push(metre(e0, e1) / 8.0);
        println!("level {lv}: {} tiles, texel {:.0} m; bench {tb:.1} s, prod {tp:.1} s", ids.len(), texel_m.last().unwrap());
        bench.push(b);
        prodv.push(p);
    }

    let mut csv = String::from("kind,read,level_a,level_b,texel_a_m,texel_b_m,subset,n,dT_p50_K,dT_p95_K,shift_p50_m,shift_p95_m,shift_max_m\n");
    let subsets: [(&str, Box<dyn Fn(f64) -> bool>); 2] = [("all", Box::new(|_| true)), ("lapse-edge(top-quarter-gradient)", Box::new(move |g| g >= g75))];
    for (name, reads) in [("bench", &bench), ("prod", &prodv)] {
        for (sname, keep) in &subsets {
            let idx: Vec<usize> = (0..sel.len()).filter(|&i| keep(truths[sel[i]].1)).collect();
            // pairs of consecutive levels
            for l in 0..levels.len() - 1 {
                let (mut dts, mut sh): (Vec<f64>, Vec<f64>) = (Vec::new(), Vec::new());
                for &i in &idx {
                    let dt = (reads[l][i] - reads[l + 1][i]).abs();
                    dts.push(dt);
                    sh.push(dt / truths[sel[i]].1);
                }
                let line = format!(
                    "pair,{name},{},{},{:.0},{:.0},{sname},{},{:.3},{:.3},{:.1},{:.1},{:.1}\n",
                    levels[l],
                    levels[l + 1],
                    texel_m[l],
                    texel_m[l + 1],
                    idx.len(),
                    pct(&mut dts, 0.5),
                    pct(&mut dts, 0.95),
                    pct(&mut sh, 0.5),
                    pct(&mut sh, 0.95),
                    pct(&mut sh, 1.0)
                );
                csv.push_str(&line);
            }
            // each level against the truth
            for l in 0..levels.len() {
                let (mut dts, mut sh): (Vec<f64>, Vec<f64>) = (Vec::new(), Vec::new());
                for &i in &idx {
                    let dt = (reads[l][i] - truths[sel[i]].0).abs();
                    dts.push(dt);
                    sh.push(dt / truths[sel[i]].1);
                }
                let line = format!(
                    "vs-truth,{name},{},,{:.0},,{sname},{},{:.3},{:.3},{:.1},{:.1},{:.1}\n",
                    levels[l],
                    texel_m[l],
                    idx.len(),
                    pct(&mut dts, 0.5),
                    pct(&mut dts, 0.95),
                    pct(&mut sh, 0.5),
                    pct(&mut sh, 0.95),
                    pct(&mut sh, 1.0)
                );
                csv.push_str(&line);
            }
        }
    }
    // bench against prod at one level (the fixture's climate against the product's)
    for l in 0..levels.len() {
        let (mut dts, mut sh): (Vec<f64>, Vec<f64>) = (Vec::new(), Vec::new());
        for i in 0..sel.len() {
            let dt = (bench[l][i] - prodv[l][i]).abs();
            dts.push(dt);
            sh.push(dt / truths[sel[i]].1);
        }
        csv.push_str(&format!(
            "bench-vs-prod,,{},,{:.0},,all,{},{:.3},{:.3},{:.1},{:.1},{:.1}\n",
            levels[l],
            texel_m[l],
            sel.len(),
            pct(&mut dts, 0.5),
            pct(&mut dts, 0.95),
            pct(&mut sh, 0.5),
            pct(&mut sh, 0.95),
            pct(&mut sh, 1.0)
        ));
    }
    std::fs::write(out.join("pairs.csv"), &csv).unwrap();
    println!("{csv}");
}
