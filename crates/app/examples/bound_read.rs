//! S-Erosion-6 E4 / TEST-184: how loose are the terrain tiles' height bounds on the bench? Opens the bench regions as the viewer does (`WorldTerrain::open_regions_in_memory`, `.bounding_water()`) and reads, for
//! random tiles inside each region at each quadtree level, the field's bound range over the tile's cap (exactly the cap the plan builder asks: `planet_frame::tile_extent`) against the height range actually
//! sampled over the tile (17 x 17 samples), and counts the leaves the plan holds back (`capped`, ADR 0074) over random near-ground poses of each region (2 m to 1 km above the ground, the window's LOD parameters).
//! Usage: `bound_read REGIONS_TOML [--seed 14] [--levels 10,12,14,16,18,20] [--tiles 300] [--poses 200] [--alt 2,1000] [--threads 8] [--contain N] [--radius-probe LEVEL]`; `REGIONS_TOML` is a `regions.toml` with `regions/<name>` commits beside it.
//! `--contain N` also checks a 33 x 33 grid and N random points of every tile's cap against its bound (0 outside is the bar); `--radius-probe LEVEL` shrinks the cap of that level by 1, 0.1 ... 1e-4 and reads the bound's width (the floor a term that does not shrink with the cap sets).
//! `--replay BUNDLE[,BUNDLE...]` plans each repro bundle's pose over the same field (the owner's F9 bundles of a flight over these regions) and prints the plan hash recorded against the replayed one, the nodes and the capped leaves by level: a pose with no capped leaf holds back no tile (TEST-184).
//! CPU only, read only. A correctness read, not a measurement of time.
use std::path::PathBuf;

use planet::worldfield::WorldTerrain;
use planet_cache::regions_file::{commit_dir, RegionLayout, RegionsFile};
use planet_core::cube::{face_to_direction, TangentWarp};
use planet_core::tile::TileId;
use planet_core::{Face, PlanetFixed, Vec3, EARTH_RADIUS_M as R};
use planet_frame::lod::tile_extent;
use planet_frame::{plan_terrain_field, production_finest_level, Camera, LodParams, TerrainBundle, TerrainRequest, TerrainView};
use planet_generators::height::HeightField;
use planet_world_def::WorldDefinition;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn pct(v: &mut [f64], q: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(f64::total_cmp);
    let pos = q / 100.0 * (v.len() - 1) as f64;
    let (lo, hi) = (pos.floor() as usize, pos.ceil() as usize);
    v[lo] + (v[hi] - v[lo]) * (pos - lo as f64)
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let path = PathBuf::from(a.first().expect("REGIONS_TOML"));
    let get = |k: &str| a.iter().position(|x| x == k).map(|i| a[i + 1].clone());
    let seed: u64 = get("--seed").map_or(14, |s| s.parse().expect("--seed"));
    let use_default_world = a.iter().any(|x| x == "--default-world");
    let levels: Vec<u8> =
        get("--levels").unwrap_or_else(|| "10,12,14,16,18,20".into()).split(',').map(|v| v.parse().expect("a level")).collect();
    let tiles_n: usize = get("--tiles").map_or(300, |s| s.parse().expect("--tiles"));
    let poses_n: usize = get("--poses").map_or(200, |s| s.parse().expect("--poses"));
    let (alt_lo, alt_hi): (f64, f64) = get("--alt").map_or((2.0, 1000.0), |s| {
        let (x, y) = s.split_once(',').expect("lo,hi");
        (x.parse().expect("lo"), y.parse().expect("hi"))
    });
    let threads: usize = get("--threads").map_or(8, |s| s.parse().expect("--threads"));
    let file = RegionsFile::read(&path).expect("regions.toml");
    let layout = RegionLayout::PRODUCTION;
    let dirs: Vec<PathBuf> = file.regions.iter().map(|e| commit_dir(&path, &e.name)).collect();
    let def = if use_default_world { planet::worldfield::default_world(seed, R) } else { WorldDefinition::single_planet(R, seed) };
    let t0 = std::time::Instant::now();
    let (world, secs) = WorldTerrain::open_regions_in_memory(def, &dirs, threads).unwrap_or_else(|e| panic!("opening the regions: {e}"));
    let world = world.bounding_water();
    println!("opened {} regions ({:?} s per lattice, field {}) in {:.0} s", dirs.len(), secs, world.id(), t0.elapsed().as_secs_f64());
    let field = world.field().expect("the field");
    let field: &dyn HeightField = field.as_ref();
    let map = TangentWarp;
    let size: (u32, u32) = (1280, 720);
    let tau = 6.0 * f64::from(size.1) / 1440.0;
    let lod = LodParams {
        cells: 32,
        viewport_h_px: f64::from(size.1),
        tau_px: tau,
        max_level: production_finest_level(32),
        radius_m: R,
        max_height_m: LodParams::earth_1080p().max_height_m.max(field.max_abs_height_m()),
        ..LodParams::earth_1080p()
    };
    lod.validate().expect("the LOD parameters");
    // the poses of repro bundles: the plan of each over this field
    if let Some(list) = get("--replay") {
        for path in list.split(',') {
            let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("bundle {path}: {e}"));
            let bundle = TerrainBundle::from_text(&text).unwrap_or_else(|e| panic!("bundle {path}: {e}"));
            let plan = plan_terrain_field(&bundle.request, field).unwrap_or_else(|e| panic!("plan of {path}: {e:?}"));
            let mut capped: std::collections::BTreeMap<u8, usize> = Default::default();
            for n in plan.nodes.iter().filter(|n| n.capped) {
                *capped.entry(n.level).or_default() += 1;
            }
            println!(
                "replay {path}: plan hash recorded {:016x} replayed {:016x} ({}); nodes recorded {} replayed {}; capped leaves {} by level {capped:?}",
                bundle.plan.plan_hash(),
                plan.plan_hash(),
                if bundle.plan.plan_hash() == plan.plan_hash() { "the recorded plan" } else { "a different plan: the field or the code changed" },
                bundle.plan.nodes.len(),
                plan.nodes.len(),
                capped.values().sum::<usize>()
            );
        }
        if get("--levels").is_none() && get("--contain").is_none() {
            return;
        }
    }
    let nloc = (layout.regional * planet_cache::region_bake::LOCAL_PER_REGIONAL) as f64;
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15 ^ seed);
    println!("source: regions {:?}, seed {seed}, finest level {}, tau {tau:.2}, {tiles_n} tiles per level and region, {poses_n} poses per region at {alt_lo}-{alt_hi} m", file.regions.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), lod.max_level);
    println!("region | level | tiles | bound range m p50 / p95 / max | sampled range m p50 / p95 / max | ratio p50 / p95 / max | bound above the sampled max m p50 / p95 | bound below the sampled min m p50 / p95");
    for e in &file.regions {
        let (i0, j0, i1, j1) = (e.i0 as f64, e.j0 as f64, e.i1 as f64 + 1.0, e.j1 as f64 + 1.0);
        let tile_cells = layout.tile as f64;
        let random_dir = |rng: &mut Rng| -> Vec3 {
            let (x, y) = ((i0 + rng.next() * (i1 - i0)) * tile_cells, (j0 + rng.next() * (j1 - j0)) * tile_cells);
            face_to_direction(&map, Face(e.face), 2.0 * x / nloc - 1.0, 2.0 * y / nloc - 1.0)
        };
        for &level in &levels {
            let (mut bound, mut sampled, mut ratio, mut above, mut below) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
            let mut kept = 0usize;
            let mut bound_ns = 0u128;
            for _ in 0..tiles_n {
                let dir = random_dir(&mut rng);
                let tile = TileId::from_direction(&map, dir, level);
                let ext = tile_extent(&map, tile, &lod);
                let _ = field.height_bounds(ext.dir, ext.angular_radius); // warms the lattice reads: the timed call below is the warm cost
                let started = std::time::Instant::now();
                let (lo, hi) = field.height_bounds(ext.dir, ext.angular_radius);
                bound_ns += started.elapsed().as_nanos();
                let dirs: Vec<Vec3> = (0..17 * 17).map(|k| tile.sample_direction(&map, 16, k % 17, k / 17)).collect();
                let hs = field.heights(&dirs);
                let (smin, smax) = hs.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &h| (a.min(h), b.max(h)));
                if smax <= 0.0 {
                    continue; // sea
                }
                kept += 1;
                bound.push(hi - lo);
                sampled.push(smax - smin);
                if smax - smin >= 1.0 {
                    ratio.push((hi - lo) / (smax - smin));
                }
                above.push(hi - smax);
                below.push(smin - lo);
            }
            eprintln!("{} | {level}: {:.1} us a warm height_bounds call", e.name, bound_ns as f64 / 1000.0 / tiles_n as f64);
            println!(
                "{} | {level} | {kept} | {:.1} / {:.1} / {:.1} | {:.1} / {:.1} / {:.1} | {:.2} / {:.2} / {:.2} | {:.1} / {:.1} | {:.1} / {:.1}",
                e.name,
                pct(&mut bound.clone(), 50.0),
                pct(&mut bound.clone(), 95.0),
                bound.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                pct(&mut sampled.clone(), 50.0),
                pct(&mut sampled.clone(), 95.0),
                sampled.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                pct(&mut ratio.clone(), 50.0),
                pct(&mut ratio.clone(), 95.0),
                ratio.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                pct(&mut above.clone(), 50.0),
                pct(&mut above.clone(), 95.0),
                pct(&mut below.clone(), 50.0),
                pct(&mut below.clone(), 95.0),
            );
        }
        // containment: the bound holds every height of the cap (a dense grid over the tile and random points in the whole cap, TEST-184)
        if let Some(per) = get("--contain").and_then(|s| s.parse::<usize>().ok()) {
            for &level in &levels {
                let (mut tiles, mut points, mut violations, mut worst) = (0usize, 0usize, 0usize, 0.0f64);
                for _ in 0..tiles_n {
                    let dir = random_dir(&mut rng);
                    let tile = TileId::from_direction(&map, dir, level);
                    let ext = tile_extent(&map, tile, &lod);
                    let (lo, hi) = field.height_bounds(ext.dir, ext.angular_radius);
                    let mut dirs: Vec<Vec3> = (0..33 * 33).map(|k| tile.sample_direction(&map, 32, k % 33, k / 33)).collect();
                    // random points of the cap: uniform in the disc of the angular radius about the extent's centre
                    let up = if ext.dir.z.abs() < 0.9 { Vec3::new(0.0, 0.0, 1.0) } else { Vec3::new(1.0, 0.0, 0.0) };
                    let e1 = ext.dir.cross(up).normalized();
                    let e2 = ext.dir.cross(e1).normalized();
                    for _ in 0..per {
                        let (a, rr) = (std::f64::consts::TAU * rng.next(), ext.angular_radius * libm::sqrt(rng.next()));
                        dirs.push((ext.dir * libm::cos(rr) + (e1 * libm::cos(a) + e2 * libm::sin(a)) * libm::sin(rr)).normalized());
                    }
                    let hs = field.heights(&dirs);
                    tiles += 1;
                    points += hs.len();
                    for &h in &hs {
                        let excess = (lo - h).max(h - hi);
                        if excess > 0.0 {
                            violations += 1;
                            worst = worst.max(excess);
                        }
                    }
                }
                println!("{} containment: level {level}: {tiles} tiles, {points} points, {violations} outside the bound, worst excess {worst:.4} m", e.name);
            }
        }
        // where does the bound's floor come from? The same tiles with a cap shrunk by a factor: a bound that stays wide at a thousandth of the cap is granularity (the lattice's cells, the pin's reach), not the cap
        if let Some(level) = get("--radius-probe").and_then(|s| s.parse::<u8>().ok()) {
            for factor in [1.0, 0.1, 0.01, 0.001, 0.0001] {
                let (mut bound, mut sampled) = (Vec::new(), Vec::new());
                for _ in 0..tiles_n {
                    let dir = random_dir(&mut rng);
                    let tile = TileId::from_direction(&map, dir, level);
                    let ext = tile_extent(&map, tile, &lod);
                    let (lo, hi) = field.height_bounds(ext.dir, ext.angular_radius * factor);
                    let dirs: Vec<Vec3> = (0..17 * 17).map(|k| tile.sample_direction(&map, 16, k % 17, k / 17)).collect();
                    let hs = field.heights(&dirs);
                    let (smin, smax) = hs.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &h| (a.min(h), b.max(h)));
                    if smax <= 0.0 {
                        continue;
                    }
                    bound.push(hi - lo);
                    sampled.push(smax - smin);
                }
                println!("{} radius probe: level {level}, cap radius x {factor}: {} tiles, bound range p50 {:.1} m, p95 {:.1} m; sampled range of the tile p50 {:.2} m", e.name, bound.len(), pct(&mut bound.clone(), 50.0), pct(&mut bound.clone(), 95.0), pct(&mut sampled.clone(), 50.0));
            }
        }
        // held-back leaves: near-ground poses over the region
        let (mut with_capped, mut leaves, mut by_level) = (0usize, 0usize, std::collections::BTreeMap::<u8, usize>::new());
        for _ in 0..poses_n {
            let dir = random_dir(&mut rng);
            let (u_alt, side, u_pitch, u_head) = (rng.next(), rng.next(), rng.next(), rng.next());
            let alt = alt_lo * libm::pow(alt_hi / alt_lo, u_alt);
            let ground = field.height(dir).max(0.0);
            let a = std::f64::consts::TAU * u_head;
            let heading = dir.cross(Vec3::new(libm::cos(a), libm::sin(a), 0.3)).normalized();
            let pitch = if side < 0.5 { 0.05 + u_pitch * 1.3 } else { -(0.05 + u_pitch * 1.3) };
            let cam = Camera::at_surface_point(
                PlanetFixed(dir * (R + ground + alt)),
                heading,
                pitch,
                60f64.to_radians(),
                f64::from(size.0) / f64::from(size.1),
                0.1,
            );
            let req = TerrainRequest {
                camera: cam,
                size,
                view: TerrainView::Level,
                lod: lod.clone(),
                face_mapping: "tangent-v1".into(),
                seed: field.seed(),
            };
            if let Ok(plan) = plan_terrain_field(&req, field) {
                let c: Vec<u8> = plan.nodes.iter().filter(|d| d.capped).map(|d| d.level).collect();
                if !c.is_empty() {
                    with_capped += 1;
                    leaves += c.len();
                    for l in c {
                        *by_level.entry(l).or_default() += 1;
                    }
                }
            }
        }
        println!(
            "{} held back: {with_capped} of {poses_n} poses with a capped leaf ({:.1} %), {leaves} capped leaves by level {by_level:?}",
            e.name,
            100.0 * with_capped as f64 / poses_n.max(1) as f64
        );
    }
    println!("done in {:.0} s", t0.elapsed().as_secs_f64());
}
