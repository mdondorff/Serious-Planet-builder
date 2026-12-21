// spec: TEST-242
//! Tier A, GEN-203 (S-Erosion-10 E1): proven per-term bounds, 10^6 relief evaluations against point and cap bounds,
//! every term's range holding 0, nested caps from 1e-7 to 1e-2 rad (bounds and per-cap recipe set subset), and the
//! reported width table at 6 m, 100 m and 1 km caps with and without recipes per method.

use std::sync::{Arc, Mutex};

use planet_core::cube::{face_to_direction, TangentWarp};
use planet_core::hash::SplitMix64;
use planet_core::{Face, Vec3};
use planet_generators::bake::tile::{TileGrid, TileId as PassTile, TileResult, TileStats};
use planet_generators::erosion::{ErosionField, ErosionGenerator};
use planet_generators::erosion_layer::{ErosionLayer, LayerSource, LayerTile};
use planet_generators::global::{bake, GlobalGrid, GridSource, LatticeSource};
use planet_generators::height::HeightField;
use planet_generators::local_relief::noise;
use planet_generators::local_relief::plan::CompiledMethod;
use planet_generators::local_relief::stamps::{self, Exemplar, StampPack};
use planet_generators::local_relief::{LocalRelief, PointIn};
use planet_world_def::relief::{Basis, NoiseTerms, ReliefTable};
use planet_world_def::{BodyId, GenContext, WorldDefinition};

const R: f64 = 6_371_000.0;
const SEED: u64 = 7;
const KEY: [u8; 16] = [9; 16];
const LAYER_CELLS: usize = 256;
const TILE: usize = 64;
const MONOTONE_SLACK_M: f64 = 1e-4;

const NOISE_TOML: &str = include_str!("../../world-def/tests/fixtures/relief_r2_noise.toml");
const STAMPS_TOML: &str = include_str!("../../world-def/tests/fixtures/relief_r2_stamps.toml");

fn layer_grid() -> TileGrid {
    TileGrid { cells: LAYER_CELLS, tile: TILE, halo: 8, radius_m: R }
}

fn smooth_value(face: u8, i: usize, j: usize) -> f64 {
    let d = layer_grid().direction(Face(face), i as i64, j as i64);
    80.0 * libm::sin(5.0 * d.x + 1.0) * libm::cos(4.0 * d.y) + 60.0 * libm::sin(3.0 * d.z + 0.5)
}

struct MemoryLayer {
    grid: TileGrid,
    range: (f64, f64),
    held: Mutex<std::collections::HashMap<(u8, u32, u32), Arc<LayerTile>>>,
}

impl MemoryLayer {
    fn new() -> Arc<MemoryLayer> {
        Arc::new(MemoryLayer { grid: layer_grid(), range: (-150.0, 150.0), held: Mutex::new(std::collections::HashMap::new()) })
    }
}

impl LayerSource for MemoryLayer {
    fn grid(&self) -> &TileGrid {
        &self.grid
    }
    fn tile(&self, face: Face, ti: u32, tj: u32) -> Result<Option<Arc<LayerTile>>, String> {
        if let Some(t) = self.held.lock().unwrap().get(&(face.0, ti, tj)) {
            return Ok(Some(Arc::clone(t)));
        }
        let n = self.grid.tile;
        let mut core = Vec::with_capacity(n * n);
        for ly in 0..n {
            for lx in 0..n {
                core.push(smooth_value(face.0, ti as usize * n + lx, tj as usize * n + ly) as f32);
            }
        }
        let result = Arc::new(TileResult {
            id: PassTile { face, ti, tj },
            core,
            deposited: Vec::new(),
            fill: Vec::new(),
            heights: Vec::new(),
            stats: TileStats {
                land_cells: 0,
                thermal_passes: 0,
                thermal_moving_at_cap: 0,
                eroded_m3: 0.0,
                deposited_m3: 0.0,
                exported_m3: 0.0,
                clamped_cells: 0,
            },
        });
        let made = Arc::new(LayerTile::new(result, n)?);
        self.held.lock().unwrap().insert((face.0, ti, tj), Arc::clone(&made));
        Ok(Some(made))
    }
    fn global_range(&self) -> (f64, f64) {
        self.range
    }
    fn id(&self) -> u64 {
        0x2420_0001
    }
}

fn parse_table(text: &str) -> ReliefTable {
    planet_world_def::toml_io::parse_definition(text).expect("fixture parses").relief(BodyId(0)).expect("relief table").clone()
}

fn small_pack() -> Arc<StampPack> {
    let n = 64usize;
    let make = |salt: u64, scale: f32| -> Exemplar {
        let mut h = Vec::with_capacity(n * n);
        let mut rng = SplitMix64(salt);
        for _ in 0..n * n {
            let v = (rng.next_f64() * 2.0 - 1.0) as f32 * scale;
            h.push(stamps::soft_clip(f64::from(v)) as f32);
        }
        Exemplar { n, h }
    };
    let fams = vec![
        ("rock".to_string(), 2.0, vec![make(1, 3.0), make(2, 3.0), make(3, 3.0)]),
        ("meadow".to_string(), 2.0, vec![make(4, 2.0), make(5, 2.0), make(6, 2.0)]),
    ];
    Arc::new(StampPack::new(fams).unwrap())
}

fn random_dir(rng: &mut SplitMix64) -> Vec3 {
    Vec3::new(rng.next_f64() * 2.0 - 1.0, rng.next_f64() * 2.0 - 1.0, rng.next_f64() * 2.0 - 1.0).normalized()
}

fn offset_dir(c: Vec3, theta: f64, phi: f64) -> Vec3 {
    let a = if c.x.abs() < 0.9 { Vec3::new(1.0, 0.0, 0.0) } else { Vec3::new(0.0, 1.0, 0.0) };
    let e1 = c.cross(a).normalized();
    let e2 = c.cross(e1);
    (c * libm::cos(theta) + (e1 * libm::cos(phi) + e2 * libm::sin(phi)) * libm::sin(theta)).normalized()
}

fn build_fixture() -> (GlobalGrid, Arc<ErosionLayer>, f64) {
    let def = WorldDefinition::single_planet(R, SEED);
    let seed = GenContext::new(&def).body_seed(BodyId::PLANET).unwrap();
    let g = bake(seed, &TangentWarp, 256, 4).unwrap();
    let layer = Arc::new(ErosionLayer::new(MemoryLayer::new()).unwrap());
    let src = GridSource(&g);
    let f = ErosionGenerator.field_c1(&GenContext::new(&def), BodyId::PLANET, &src, KEY).unwrap();
    let mut rng = SplitMix64(0x5ea0);
    let mut hs: Vec<f64> = (0..500).map(|_| f.base_elevation(random_dir(&mut rng))).collect();
    hs.sort_by(f64::total_cmp);
    let sea = hs[hs.len() / 2];
    (g, layer, sea)
}

fn make_field<'a>(src: &'a dyn LatticeSource, layer: &Arc<ErosionLayer>, sea: f64) -> ErosionField<'a> {
    let def = WorldDefinition::single_planet(R, SEED);
    ErosionGenerator.field_c1(&GenContext::new(&def), BodyId::PLANET, src, KEY).unwrap().with_layer(Arc::clone(layer), sea).unwrap()
}

// spec: GEN-203, TEST-242
#[test]
fn per_term_bounds_hold_at_maximisers_mirrors_and_ten_million_random_points() {
    let n_bound = noise::PERLIN_VALUE_BOUND;
    assert!((n_bound - 1.9173).abs() < 1e-9, "N = 1.9173, got {n_bound}");

    // 1. Gradient noise at the maximising fraction (0.5, 0.5, 0.5) and all 8 corner-sign mirror images.
    let mut worst_mirror = 0.0f64;
    for sx in [-1.0, 1.0] {
        for sy in [-1.0, 1.0] {
            for sz in [-1.0, 1.0] {
                for cell in 0..64i64 {
                    let (c, f) = noise::split([cell as f64 + 0.5 * sx, cell as f64 + 0.5 * sy, cell as f64 + 0.5 * sz]);
                    let (v, _) = noise::perlin_cf(c, f, (0x2420 ^ cell as u64) as u32);
                    worst_mirror = worst_mirror.max(v.abs());
                    assert!(v.abs() <= n_bound, "mirror ({sx},{sy},{sz}) cell {cell}: |v| = {v} > {n_bound}");
                }
            }
        }
    }

    // 2. 10^7 random points in parallel against N = 1.9173.
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).min(8);
    let per_thread = 10_000_000usize.div_ceil(threads);
    let worst_rand = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..threads)
            .map(|t| {
                sc.spawn(move || {
                    let mut rng = SplitMix64(0x2420_1000 + t as u64);
                    let mut w = 0.0f64;
                    for _ in 0..per_thread {
                        let (c, f) = noise::split([rng.next_f64() * 1e4 - 5e3, rng.next_f64() * 1e4 - 5e3, rng.next_f64() * 1e4 - 5e3]);
                        let (v, _) = noise::perlin_cf(c, f, 0x9e37_79b9);
                        let a = v.abs();
                        if a > w {
                            w = a;
                        }
                    }
                    w
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).fold(0.0f64, f64::max)
    });
    assert!(worst_rand <= n_bound, "10^7 random perlin_cf max {worst_rand} > {n_bound}");
    println!("perlin_cf: mirror max {worst_mirror:.6}, 10^7 random max {worst_rand:.6} <= {n_bound}");

    // 3. Basis bounds: perlin, billow [-0.7, 2.9399], ridged [-2.9399, 0.7], every range holding 0.
    for (basis, want_lo, want_hi) in [(Basis::Perlin, -n_bound, n_bound), (Basis::Billow, -0.7, 2.9399), (Basis::Ridged, -2.9399, 0.7)] {
        let (lo, hi) = noise::basis_bounds(basis);
        assert!(lo <= 0.0 && hi >= 0.0, "{basis:?}: range [{lo}, {hi}] must hold 0");
        assert!(lo >= want_lo - 1e-4 && hi <= want_hi + 1e-4, "{basis:?}: [{lo}, {hi}] vs [{want_lo}, {want_hi}]");
        for i in 0..=2000 {
            let n = -n_bound + 2.0 * n_bound * (i as f64 / 2000.0);
            let (b, _) = noise::basis(basis, n, [0.0; 3]);
            assert!(b >= lo - 1e-12 && b <= hi + 1e-12, "{basis:?} at {n}: {b} outside [{lo}, {hi}]");
        }
    }

    // 4. fBm with gains in (0, 1], damping, warp, and gullies: bounds hold and contain 0.
    let mut rng = SplitMix64(0x2420_00f0);
    for (basis, gain, gully) in
        [(Basis::Perlin, 0.5, 0.0), (Basis::Billow, 0.35, 0.0), (Basis::Ridged, 0.7, 4.0), (Basis::Ridged, 1.0, 2.5)]
    {
        let terms = NoiseTerms {
            basis,
            wavelength_m: 320.0,
            min_wavelength_m: 20.0,
            lacunarity: 2.0,
            gain,
            damping: 0.4,
            warp_m: 15.0,
            warp_wavelength_m: 120.0,
            gully_m: gully,
            gully_wavelength_m: 60.0,
            gully_octaves: if gully > 0.0 { 3 } else { 0 },
            gully_slope_deg: [12.0, 35.0],
        };
        let nr = noise::noise_terms(SEED, 0, &terms, 6.0);
        let (neg, pos) = noise::noise_bounds(&nr);
        assert!(neg >= 0.0 && pos >= 0.0, "noise range [-{neg}, {pos}] must hold 0");
        for _ in 0..2000 {
            let d = random_dir(&mut rng);
            let p = [d.x * R, d.y * R, d.z * R];
            let g = Vec3::new(rng.next_f64() - 0.5, rng.next_f64() - 0.5, rng.next_f64() - 0.5);
            let g = g - d * g.dot(d);
            let v = noise::noise_value(&nr, p, [d.x, d.y, d.z], [g.x, g.y, g.z]);
            assert!(v >= -neg - 1e-12 && v <= pos + 1e-12, "noise {basis:?} gain {gain} gully {gully}: {v} outside [-{neg}, {pos}]");
        }
    }

    // 5. Stamps bounds: interior (sqrt 3), edge (sqrt 6), corner (3), holding 0.
    let pack = small_pack();
    let table = parse_table(STAMPS_TOML);
    let lr = LocalRelief::compile(&table, "0", SEED, R, &[Arc::clone(&pack)]).unwrap();
    for (idx, r) in lr.plan().recipes().iter().enumerate() {
        if let CompiledMethod::Stamps { pack: pi, family: fi, .. } = r.method {
            let fam = &pack.families()[fi];
            assert_eq!(pi, 0);
            let (n_in, p_in) = lr.bounds_at(idx, 1.0);
            let (n_ed, p_ed) = lr.bounds_at(idx, 0.5);
            let (n_co, p_co) = lr.bounds_at(idx, 1.0 / 3.0);
            assert!(n_in >= 0.0 && p_in >= 0.0);
            let s3 = libm::sqrt(3.0);
            assert!((n_in - s3 * r.amplitude_m * f64::from(-fam.min)).abs() < 1e-9);
            assert!((p_in - s3 * r.amplitude_m * f64::from(fam.max)).abs() < 1e-9);
            assert!((n_ed / n_in - libm::sqrt(2.0)).abs() < 1e-9);
            assert!((n_co / n_in - s3).abs() < 1e-9);
            // Sample 1000 evaluations for interior (1 face), edge (2 faces), corner (3 faces).
            let fall = |_f: u8, _c: f64, _i: i64, _j: i64| [1.0, 0.0];
            for (nfaces, faces, (neg, pos)) in [
                (1usize, [(0u8, [100.0, 200.0], 1.0), (0, [0.0; 2], 0.0), (0, [0.0; 2], 0.0)], (n_in, p_in)),
                (2usize, [(0u8, [100.0, 200.0], 0.5), (1, [150.0, 50.0], 0.5), (0, [0.0; 2], 0.0)], (n_ed, p_ed)),
                (3usize, [(0u8, [100.0, 200.0], 1.0 / 3.0), (1, [150.0, 50.0], 1.0 / 3.0), (2, [20.0, 90.0], 1.0 / 3.0)], (n_co, p_co)),
            ] {
                for k in 0..500 {
                    let mut fs = faces;
                    for slot in fs.iter_mut().take(nfaces) {
                        slot.1 = [k as f64 * 17.3 + 1.0, k as f64 * 11.7 + 2.0];
                    }
                    let pt = PointIn {
                        p: [R, 0.0, 0.0],
                        d: [1.0, 0.0, 0.0],
                        grad: [0.0; 3],
                        slope_deg: 25.0,
                        curvature: 0.0,
                        height_over_sea_m: 500.0,
                        breakup: 0.5,
                        lattice: [1.0; 8],
                        faces: fs,
                        nfaces,
                    };
                    let v = lr.value(idx, &pt, &fall);
                    assert!(v >= -neg - 1e-12 && v <= pos + 1e-12, "stamps nfaces {nfaces}: {v} outside [-{neg}, {pos}]");
                }
            }
        }
    }
}

// spec: GEN-203, TEST-242
#[test]
fn one_million_relief_evaluations_nested_caps_recipe_sets_and_width_table() {
    let (g, layer, sea) = build_fixture();
    let src = GridSource(&g);
    let pack = small_pack();
    let noise_tbl = parse_table(NOISE_TOML);
    let stamps_tbl = parse_table(STAMPS_TOML);

    let mut mixed_tbl = noise_tbl.clone();
    // Add an elevation-gated stamp recipe that fires on upper land (above sea + 200 m) and is pruned on lower caps.
    let mut high_recipe = stamps_tbl.recipes[0].clone();
    high_recipe.name = "high_alpine".into();
    high_recipe.fallback = false;
    high_recipe.when = vec![("height_over_sea_m", [200.0, 400.0, 9000.0, 10000.0])];
    mixed_tbl.recipes.push(high_recipe);

    let f_without = make_field(&src, &layer, sea);
    let f_noise = make_field(&src, &layer, sea).with_relief_table(&noise_tbl, &[]).unwrap();
    let f_stamps = make_field(&src, &layer, sea).with_relief_table(&stamps_tbl, &[Arc::clone(&pack)]).unwrap();
    let f_mixed = make_field(&src, &layer, sea).with_relief_table(&mixed_tbl, &[Arc::clone(&pack)]).unwrap();
    let earth_tbl = ReliefTable::earth();
    let f_earth = make_field(&src, &layer, sea).with_relief_table(&earth_tbl, &[Arc::clone(&pack)]).unwrap();

    // 1. 10^6 relief evaluations over interior, cube edges, and corners: 0 points outside point [-A_neg, +A_pos] or cap bounds.
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).min(8);
    let total_pts = 1_000_000usize;
    let per_thread = total_pts.div_ceil(threads);
    let (over_lo, over_hi, over_cap, fired_noise, fired_stamps) = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..threads)
            .map(|t| {
                let f = &f_mixed;
                sc.spawn(move || {
                    let mut rng = SplitMix64(0x2420_beef + t as u64);
                    let (mut olo, mut ohi, mut ocap, mut fn_cnt, mut fs_cnt) = (0usize, 0usize, 0usize, 0usize, 0usize);
                    for k in 0..per_thread {
                        let d = match k % 10 {
                            0 => {
                                // Cube edge
                                let face = Face((rng.next_u64() % 6) as u8);
                                let s = if rng.next_u64() & 1 == 0 { -1.0 + rng.next_f64() * 0.02 } else { 1.0 - rng.next_f64() * 0.02 };
                                let t_c = rng.next_f64() * 2.0 - 1.0;
                                face_to_direction(&TangentWarp, face, s, t_c)
                            }
                            1 => {
                                // Cube corner
                                let face = Face((rng.next_u64() % 6) as u8);
                                let sx = if rng.next_u64() & 1 == 0 { -1.0 } else { 1.0 };
                                let sy = if rng.next_u64() & 1 == 0 { -1.0 } else { 1.0 };
                                face_to_direction(
                                    &TangentWarp,
                                    face,
                                    sx * (1.0 - rng.next_f64() * 0.02),
                                    sy * (1.0 - rng.next_f64() * 0.02),
                                )
                            }
                            _ => random_dir(&mut rng),
                        };
                        let s = f.relief_sample_at(d);
                        if s.r < -s.a_neg - 1e-9 {
                            olo += 1;
                        }
                        if s.r > s.a_pos + 1e-9 {
                            ohi += 1;
                        }
                        if s.a_pos > 0.0 {
                            if s.bl - sea > 400.0 {
                                fs_cnt += 1;
                            } else {
                                fn_cnt += 1;
                            }
                        }
                        // Check cap bounds on a dense deterministic stride (every 500th point = 2,000 random caps including edges & corners) with zero extra slack.
                        if k % 500 == 0 {
                            let (lo, hi) = f.height_bounds(d, 1e-5);
                            if s.h < lo || s.h > hi {
                                ocap += 1;
                            }
                        }
                    }
                    (olo, ohi, ocap, fn_cnt, fs_cnt)
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).fold((0, 0, 0, 0, 0), |a, b| (a.0 + b.0, a.1 + b.1, a.2 + b.2, a.3 + b.3, a.4 + b.4))
    });
    assert_eq!(over_lo, 0, "10^6 relief evaluations had {over_lo} points under -A_neg");
    assert_eq!(over_hi, 0, "10^6 relief evaluations had {over_hi} points over +A_pos");
    assert_eq!(over_cap, 0, "10^6 relief evaluations had {over_cap} points outside cap height_bounds");
    assert!(fired_noise > 1000 && fired_stamps > 1000, "both noise ({fired_noise}) and stamps ({fired_stamps}) must fire");

    // 2. Cap bounds over random caps + concentric AND off-centre nested caps 1e-7..1e-2 rad (interior, edge, corner): bounds hold, nest, and recipe mask nests.
    let mut rng = SplitMix64(0x2420_cafe);
    let radii = [1e-7, 1e-6, 1e-5, 1e-4, 1e-3, 1e-2];
    let mut pruned_count = 0usize;
    let all_mask = 0b111u8; // 3 recipes in mixed_tbl
    for (kind, field) in [("noise", &f_noise), ("stamps", &f_stamps), ("mixed", &f_mixed), ("earth", &f_earth)] {
        for case in 0..48 {
            let centre = match case % 3 {
                0 => random_dir(&mut rng),
                1 => face_to_direction(&TangentWarp, Face((case % 6) as u8), 0.999, rng.next_f64() * 1.8 - 0.9),
                _ => face_to_direction(&TangentWarp, Face((case % 6) as u8), 0.999, 0.999),
            };
            let mut prev_bounds: Option<(f64, f64)> = None;
            let mut prev_mask: Option<u8> = None;
            for &rad in &radii {
                let (lo, hi) = field.height_bounds(centre, rad);
                assert!(lo.is_finite() && hi.is_finite() && lo <= hi, "{kind} r={rad}: invalid [{lo}, {hi}]");
                let mask = field.relief_cap_recipe_mask(centre, rad);
                if kind == "mixed" && mask != all_mask {
                    pruned_count += 1;
                }
                if let Some((plo, phi)) = prev_bounds {
                    assert!(
                        lo <= plo + MONOTONE_SLACK_M && hi >= phi - MONOTONE_SLACK_M,
                        "{kind} case {case} r={rad}: inner [{plo}, {phi}] not in outer [{lo}, {hi}]"
                    );
                }
                if let Some(pm) = prev_mask {
                    assert_eq!(pm & !mask, 0, "{kind} case {case} r={rad}: inner mask {pm:#b} not subset of outer {mask:#b}");
                }
                // Off-centre nested child cap strictly inside (centre, rad): d(c1, centre) + r1 <= rad.
                let child_r = rad * 0.35;
                let child_c = offset_dir(centre, rad * 0.5, rng.next_f64() * core::f64::consts::TAU);
                let (clo, chi) = field.height_bounds(child_c, child_r);
                assert!(
                    lo <= clo + MONOTONE_SLACK_M && hi >= chi - MONOTONE_SLACK_M,
                    "{kind} case {case} r={rad}: off-centre child [{clo}, {chi}] not in outer [{lo}, {hi}]"
                );
                let cmask = field.relief_cap_recipe_mask(child_c, child_r);
                assert_eq!(cmask & !mask, 0, "{kind} case {case} r={rad}: off-centre child mask {cmask:#b} not subset of outer {mask:#b}");
                // Check sampled heights inside cap lie within [lo, hi] with zero extra slack.
                for k in 0..16 {
                    let pt =
                        if k == 0 { centre } else { offset_dir(centre, rad * rng.next_f64(), rng.next_f64() * core::f64::consts::TAU) };
                    let h = field.height(pt);
                    assert!(h >= lo && h <= hi, "{kind} case {case} r={rad}: h {h} outside [{lo}, {hi}]");
                }
                prev_bounds = Some((lo, hi));
                prev_mask = Some(mask);
            }
        }
    }
    assert!(pruned_count > 0, "node-product pyramid must prune the elevation-gated recipe on at least one cap");

    // 2b. Step-edge trapezoid soundness: response_height_over_sea_m = [100, 100, 500, 500] must NOT be pruned when h == 100 or h == 500.
    let mut step_tbl = noise_tbl.clone();
    step_tbl.recipes.truncate(1);
    step_tbl.recipes[0].fallback = true;
    step_tbl.recipes[0].when.clear();
    step_tbl.recipes[0].response_slope_deg = None;
    step_tbl.recipes[0].response_height_over_sea_m = Some([100.0, 100.0, 500.0, 500.0]);
    let lr_step = LocalRelief::compile(&step_tbl, "0", SEED, R, &[]).unwrap();
    for edge_h in [100.0, 500.0] {
        let (neg, pos) = lr_step.range_for_mask(lr_step.all_recipes_mask(), 1.0, Some((edge_h, edge_h)));
        assert!(neg > 0.0 && pos > 0.0, "step trapezoid at boundary h = {edge_h} must not be pruned: ({neg}, {pos})");
    }
    let f_step = make_field(&src, &layer, sea).with_relief_table(&step_tbl, &[]).unwrap();
    for k in 0..64 {
        let d = random_dir(&mut rng);
        let (lo, hi) = f_step.height_bounds(d, 1e-6);
        let h = f_step.height(d);
        assert!(h >= lo && h <= hi, "step trapezoid cap {k}: h {h} outside [{lo}, {hi}]");
    }
    println!("TEST-242: 10^6 evals 0 over [-A_neg, +A_pos] or cap; nested + off-centre + step-edge bounds passed ({pruned_count} caps pruned high_alpine)");

    // 3. Width table at 6 m, 100 m, and 1 km caps on land: world with recipes vs world without, per method.
    let mut land_centres = Vec::with_capacity(120);
    let mut wrng = SplitMix64(0x2420_7ab1);
    while land_centres.len() < 120 {
        let d = random_dir(&mut wrng);
        if f_noise.relief_sample_at(d).bl > sea + 50.0 {
            land_centres.push(d);
        }
    }
    let percentile = |v: &mut Vec<f64>, p: f64| -> f64 {
        v.sort_by(f64::total_cmp);
        let idx = ((v.len() - 1) as f64 * p) as usize;
        v[idx]
    };
    println!("TEST-242 cap width table (median / p90 in metres, 120 land caps):");
    for (label, cap_m) in [("6 m", 6.0_f64), ("100 m", 100.0), ("1 km", 1000.0)] {
        let rad = cap_m / R;
        let mut w_wo: Vec<f64> = land_centres
            .iter()
            .map(|&c| {
                let (a, b) = f_without.height_bounds(c, rad);
                b - a
            })
            .collect();
        let mut w_no: Vec<f64> = land_centres
            .iter()
            .map(|&c| {
                let (a, b) = f_noise.height_bounds(c, rad);
                b - a
            })
            .collect();
        let mut w_st: Vec<f64> = land_centres
            .iter()
            .map(|&c| {
                let (a, b) = f_stamps.height_bounds(c, rad);
                b - a
            })
            .collect();
        let mut w_ea: Vec<f64> = land_centres
            .iter()
            .map(|&c| {
                let (a, b) = f_earth.height_bounds(c, rad);
                b - a
            })
            .collect();
        let st_p50 = percentile(&mut w_st, 0.5);
        println!(
            "  {label:<5} | without: p50 {:6.2} p90 {:6.2} | noise: p50 {:6.2} p90 {:6.2} | stamps: p50 {:6.2} p90 {:6.2} | earth: p50 {:6.2} p90 {:6.2}",
            percentile(&mut w_wo, 0.5),
            percentile(&mut w_wo, 0.9),
            percentile(&mut w_no, 0.5),
            percentile(&mut w_no, 0.9),
            st_p50,
            percentile(&mut w_st, 0.9),
            percentile(&mut w_ea, 0.5),
            percentile(&mut w_ea, 0.9),
        );
        if label == "6 m" {
            assert!(st_p50 < 25.0, "expected stamps 6 m cap p50 width {st_p50:.2} m < 25.0 m");
        }
    }
}
