// spec: GEN-236, GEN-237, LOD-015, TEST-246, TEST-247
//! Tier A tests for band-limited local relief tiles, single-pass parent band, deviation bounds,
//! morph continuity, shared borders, 1.8 m far-from-origin precision and wrapper forwarding.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use planet_core::cube::{face_to_direction, TangentWarp};
use planet_core::hash::SplitMix64;
use planet_core::{Face, PlanetFixed, Side, TileId, Vec3};
use planet_generators::bake::tile::{TileGrid, TileId as PassTile, TileResult, TileStats};
use planet_generators::chain::CoupledLensField;
use planet_generators::compact::compact_tile_field;
use planet_generators::coupled::{run as coupled_run, CoupledInput, CoupledLens, CoupledMaps, CoupledParams, Lattice};
use planet_generators::erosion::{ErosionField, ErosionGenerator};
use planet_generators::erosion_layer::{ErosionLayer, LayerSource, LayerTile};
use planet_generators::global::{GlobalSample, LatticeSource, ReadError};
use planet_generators::height::{cache_key_field, generate_tile_field, HeightField, HeightGenerator, ReferenceGenerator};
use planet_generators::lake_water::{LakeCell, LakeMaskSource};
use planet_generators::local_relief::noise::{noise_cap_bounds, noise_deviation_bound_m, noise_terms, noise_value, noise_value_band};
use planet_generators::local_relief::stamps::{Exemplar, StampPack};
use planet_generators::local_relief::{band_spacing_m, band_weight, LOCAL_RELIEF_BAND_LIMIT_VERSION};
use planet_generators::stamp::{StampStage, STAMP_STAGE_VERSION};
use planet_generators::water::WaterBounded;
use planet_generators::water_halo::WaterHalo;
use planet_world_def::relief::{Basis, NoiseTerms, ReliefTable};
use planet_world_def::stamp::{Stamp, StampKind};
use planet_world_def::{BodyId, GenContext, ItemSpec, WorldDefinition, DEFAULT_ITEM_LAYER};

const R: f64 = 6_371_000.0;
const SEED: u64 = 7;
const KEY: [u8; 16] = [0x42; 16];
const LAYER_CELLS: usize = 256;
const TILE: usize = 64;
const SEA: f64 = 0.0;

const NOISE_TOML: &str = include_str!("../../world-def/tests/fixtures/relief_r2_noise.toml");
const STAMPS_TOML: &str = include_str!("../../world-def/tests/fixtures/relief_r2_stamps.toml");

fn parse_table(text: &str) -> ReliefTable {
    planet_world_def::toml_io::parse_definition(text).expect("fixture parses").relief(BodyId(0)).expect("relief table").clone()
}

fn synthetic_pack() -> Arc<StampPack> {
    let make = |salt: u64| -> Exemplar {
        let n = 32usize;
        let mut h = Vec::with_capacity(n * n);
        for y in 0..n {
            for x in 0..n {
                let fx = x as f64 / n as f64 * core::f64::consts::TAU;
                let fy = y as f64 / n as f64 * core::f64::consts::TAU;
                let v = libm::sin(2.0 * fx + salt as f64) * libm::cos(3.0 * fy) + 0.6 * libm::sin(5.0 * fx - 4.0 * fy);
                h.push(v as f32);
            }
        }
        Exemplar { n, h }
    };
    Arc::new(
        StampPack::new(vec![
            ("rock".to_string(), 2.0, vec![make(1), make(2), make(3)]),
            ("meadow".to_string(), 2.0, vec![make(4), make(5), make(6)]),
        ])
        .expect("synthetic stamp pack"),
    )
}

/// Fast Earth-radius base with coast, inland slopes, cube-edge cliffs and a lake basin on face 0.
struct SynthBase;

impl LatticeSource for SynthBase {
    fn res(&self) -> u32 {
        LAYER_CELLS as u32
    }
    fn at(&self, face: Face, i: u32, j: u32) -> Result<GlobalSample, ReadError> {
        let s = 2.0 * f64::from(i) / LAYER_CELLS as f64 - 1.0;
        let t = 2.0 * f64::from(j) / LAYER_CELLS as f64 - 1.0;
        let d = face_to_direction(&TangentWarp, face, s, t);
        // Smooth continent crossing sea level near d.y == 0 and rising to ~1200 m inland.
        let e = 600.0 * libm::sin(3.0 * d.x + 0.7) + 500.0 * libm::cos(2.5 * d.y - 0.3) + 350.0 * d.z + 250.0;
        Ok(GlobalSample {
            continent: if e > SEA { 1.0 } else { -1.0 },
            elevation_m: e as f32,
            temperature_c: 12.0,
            precipitation_mm: 900.0,
        })
    }
}

struct SynthLayer {
    grid: TileGrid,
    held: Mutex<HashMap<(u8, u32, u32), Arc<LayerTile>>>,
}

impl SynthLayer {
    fn new() -> Arc<Self> {
        Arc::new(Self { grid: TileGrid { cells: LAYER_CELLS, tile: TILE, halo: 8, radius_m: R }, held: Mutex::new(HashMap::new()) })
    }
}

impl LayerSource for SynthLayer {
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
                let ci = ti as usize * n + lx;
                let cj = tj as usize * n + ly;
                let d = self.grid.direction(face, ci as i64, cj as i64);
                let mut v = 40.0 * libm::sin(4.0 * d.x) * libm::cos(3.0 * d.y);
                // Lake depression around face 0 cell (128, 128).
                if face.0 == 0 {
                    let r = libm::hypot(ci as f64 - 128.0, cj as f64 - 128.0);
                    if r < 6.0 {
                        v -= 80.0 * (1.0 - r / 6.0);
                    }
                }
                core.push(v as f32);
            }
        }
        let res = Arc::new(TileResult {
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
        let made = Arc::new(LayerTile::new(res, n)?);
        self.held.lock().unwrap().insert((face.0, ti, tj), Arc::clone(&made));
        Ok(Some(made))
    }
    fn global_range(&self) -> (f64, f64) {
        (-130.0, 50.0)
    }
    fn id(&self) -> u64 {
        0x2460_0001
    }
}

struct SynthLakes;

impl LakeMaskSource for SynthLakes {
    fn cells(&self) -> usize {
        LAYER_CELLS
    }
    fn lake_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
        self.bowl_at(face, i, j)
    }
    fn bowl_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
        if face.0 == 0 && (126..=130).contains(&i) && (126..=130).contains(&j) {
            // Lake surface level near the depression's rim.
            Ok(Some(LakeCell { level_m: 1120.0, face, index: 1 }))
        } else {
            Ok(None)
        }
    }
    fn identity(&self) -> u64 {
        0x2460_0002
    }
}

fn build_field(table: Option<&ReliefTable>) -> ErosionField<'static> {
    static BASE: SynthBase = SynthBase;
    let def = WorldDefinition::single_planet(R, SEED);
    let ctx = GenContext::new(&def);
    let base = ErosionGenerator.field_c1(&ctx, BodyId::PLANET, &BASE, KEY).expect("c1 field");
    let layer = Arc::new(ErosionLayer::new(SynthLayer::new()).expect("layer"));
    let halo = Arc::new(WaterHalo::new(Some(Arc::new(SynthLakes))));
    let field = base.with_layer(layer, SEA).expect("with_layer").with_water_halo(halo).expect("with_water_halo");
    match table {
        Some(t) => field.with_relief_table(t, &[synthetic_pack()]).expect("local relief"),
        None => field,
    }
}

fn dist3(a: [f32; 3], b: [f32; 3]) -> f64 {
    let dx = f64::from(a[0]) - f64::from(b[0]);
    let dy = f64::from(a[1]) - f64::from(b[1]);
    let dz = f64::from(a[2]) - f64::from(b[2]);
    (dx * dx + dy * dy + dz * dz).sqrt()
}

// spec: GEN-236, GEN-237, TEST-246
#[test]
fn band_weight_spacing_noise_band_and_deviation_bound_hold() {
    // Spacing halves exactly with each level (exact IEEE-754 exponent shift).
    for cells in [16u32, 32, 64] {
        for level in 1..=22u8 {
            let s_child = band_spacing_m(level, cells, R);
            let s_parent = band_spacing_m(level - 1, cells, R);
            assert_eq!((2.0 * s_child).to_bits(), s_parent.to_bits(), "cells={cells} level={level}");
        }
    }

    // Smoothstep band_weight: 0 at <= 2s, 1 at >= 4s, 0.5 at 3s, strictly monotone on (2s, 4s).
    let s = 10.0;
    assert_eq!(band_weight(0.0, s), 0.0);
    assert_eq!(band_weight(20.0, s), 0.0);
    assert_eq!(band_weight(30.0, s), 0.5);
    assert_eq!(band_weight(40.0, s), 1.0);
    assert_eq!(band_weight(100.0, s), 1.0);
    let mut prev = 0.0;
    for k in 0..=100 {
        let lam = 20.0 + 0.2 * k as f64;
        let w = band_weight(lam, s);
        assert!(w >= prev && (0.0..=1.0).contains(&w), "lam={lam} w={w} prev={prev}");
        prev = w;
    }

    // Noise single-pass parent parity, fine bit-exactness, coarse early-out, and deviation bound across bases and damping.
    let mut rng = SplitMix64(0x2460_9999);
    for basis in [Basis::Perlin, Basis::Billow, Basis::Ridged] {
        for damping in [0.0, 1.5] {
            let terms = NoiseTerms {
                basis,
                wavelength_m: 64.0,
                min_wavelength_m: 12.0,
                lacunarity: 1.93,
                gain: 0.55,
                damping,
                warp_m: 8.0,
                warp_wavelength_m: 90.0,
                gully_m: 2.5,
                gully_wavelength_m: 40.0,
                gully_octaves: 3,
                gully_slope_deg: [10.0, 30.0],
            };
            let r = noise_terms(SEED, 0, &terms, 6.0);
            for _ in 0..128 {
                let d = Vec3::new(rng.next_f64() * 2.0 - 1.0, rng.next_f64() * 2.0 - 1.0, rng.next_f64() * 2.0 - 1.0).normalized();
                let p = [d.x * R, d.y * R, d.z * R];
                let raw_g = Vec3::new(rng.next_f64() - 0.5, rng.next_f64() - 0.5, rng.next_f64() - 0.5);
                let g = raw_g - d * raw_g.dot(d);
                let grad = [g.x, g.y, g.z];
                let full = noise_value(&r, p, [d.x, d.y, d.z], grad);

                // Zero-radius cap monotonicity regression (LOD-012, GEN-203): angular_radius == 0.0 must nest inside 1e-7 rad.
                let (lo0, hi0) = noise_cap_bounds(&r, [d.x, d.y, d.z], 0.0, R);
                let (loe, hie) = noise_cap_bounds(&r, [d.x, d.y, d.z], 1e-7, R);
                assert!(
                    lo0 >= loe - 1e-9 && hi0 <= hie + 1e-9 && full >= lo0 - 1e-9 && full <= hi0 + 1e-9,
                    "zero-radius noise_cap_bounds [{lo0}, {hi0}] did not nest in [{loe}, {hie}] or missed {full}"
                );

                // Coarse early-out: spacing >= 32 m -> 2s >= 64 m >= max lambda.
                assert_eq!(noise_value_band(&r, p, [d.x, d.y, d.z], grad, 40.0, true), (0.0, 0.0));

                for level in 12..=18u8 {
                    let s = band_spacing_m(level, 32, R);
                    let (own, par) = noise_value_band(&r, p, [d.x, d.y, d.z], grad, s, true);
                    let (par_direct, _) = noise_value_band(&r, p, [d.x, d.y, d.z], grad, 2.0 * s, false);
                    assert_eq!(par.to_bits(), par_direct.to_bits(), "parent parity mismatch basis={basis:?} damp={damping} L={level}");
                    // ADR 0144 point 4 / GEN-203 / GEN-237: small-cap noise bounds hold 0 and enclose every filtered level (including damping == 0.0).
                    assert!(
                        lo0 <= 0.0 && hi0 >= 0.0 && own >= lo0 - 1e-9 && own <= hi0 + 1e-9 && own >= loe - 1e-9 && own <= hie + 1e-9,
                        "small-cap noise_cap_bounds [{lo0}, {hi0}] / [{loe}, {hie}] missed filtered own={own} (basis={basis:?} damp={damping} L={level})"
                    );

                    let dev = noise_deviation_bound_m(&r, s);
                    assert!(
                        (full - own).abs() <= dev,
                        "deviation exceeded: |{full} - {own}| > {dev} (basis={basis:?} damp={damping} L={level})"
                    );

                    if level >= 18 {
                        assert_eq!(own.to_bits(), full.to_bits(), "fine level must equal noise_value bit for bit");
                        assert_eq!(dev, 0.0, "fine level deviation bound must be 0");
                    }
                }
            }
        }
    }
}

// spec: GEN-025, GEN-203, GEN-236, GEN-237, TEST-246
#[test]
fn band_limited_erosion_field_parent_parity_fine_exactness_deviation_and_gen203() {
    let noise_tbl = parse_table(NOISE_TOML);
    let stamps_tbl = parse_table(STAMPS_TOML);
    let plain_field = build_field(None);
    let noise_field = build_field(Some(&noise_tbl));
    let stamps_field = build_field(Some(&stamps_tbl));

    // Version and key sensitivity.
    assert_eq!(plain_field.band_limit_version(), 0);
    assert_eq!(noise_field.band_limit_version(), LOCAL_RELIEF_BAND_LIMIT_VERSION);
    assert_eq!(stamps_field.band_limit_version(), LOCAL_RELIEF_BAND_LIMIT_VERSION);
    let sample_tile = TileId::new(Face(0), 14, 1 << 13, 1 << 13).unwrap();
    assert_ne!(cache_key_field(&plain_field, &TangentWarp, sample_tile, 32), cache_key_field(&noise_field, &TangentWarp, sample_tile, 32));
    assert_eq!(plain_field.tile_deviation_bound_m(sample_tile, 32, R), 0.0);

    // Representative locations: inland interior, coast, lake bowl/rim, cube edge, cube corner.
    let probe_dirs = [
        face_to_direction(&TangentWarp, Face(0), 0.1, 0.1),       // inland
        face_to_direction(&TangentWarp, Face(0), 0.0, 0.0),       // lake bowl/rim on face 0
        face_to_direction(&TangentWarp, Face(0), 0.015, 0.015),   // lake rim fade
        face_to_direction(&TangentWarp, Face(0), -0.35, 0.55),    // coast transition
        face_to_direction(&TangentWarp, Face(0), 0.9995, 0.12),   // cube edge
        face_to_direction(&TangentWarp, Face(0), 0.9995, 0.9995), // cube corner
    ];

    for (name, field) in [("noise", &noise_field), ("stamps", &stamps_field)] {
        for &d in &probe_dirs {
            let full = field.height(d);
            // Zero-radius cap monotonicity on ErosionField::height_bounds (LOD-012, GEN-203).
            let (hlo0, hhi0) = field.height_bounds(d, 0.0);
            let (hloe, hhie) = field.height_bounds(d, 1e-7);
            assert!(
                hlo0 >= hloe - 1e-4 && hhi0 <= hhie + 1e-4 && full >= hlo0 && full <= hhi0,
                "{name}: zero-radius height_bounds [{hlo0}, {hhi0}] did not nest in [{hloe}, {hhie}] or missed {full}"
            );
            for level in 12..=18u8 {
                let s = band_spacing_m(level, 32, R);
                let (own, par) = field.relief_sample_band_at(d, s, true);
                let (par_direct, _) = field.relief_sample_band_at(d, 2.0 * s, false);
                assert_eq!(par.to_bits(), par_direct.to_bits(), "{name}: single-pass parent parity failed at L={level} d={d:?}");
                let tile = TileId::from_direction(&TangentWarp, d, level);
                let dev = field.tile_deviation_bound_m(tile, 32, R);
                assert!((full - own).abs() <= dev + 1e-12, "{name}: deviation bound violated at L={level}: |{full} - {own}| > {dev}");
                // GEN-203 & GEN-237 cap bounds enclose every filtered height at both tightened small caps and tile-sized caps.
                let tile_cap_r = core::f64::consts::FRAC_PI_2 / f64::from(1u32 << level);
                for cap_r in [0.0, 1e-7, 1e-6, tile_cap_r] {
                    let (blo, bhi) = field.height_bounds(d, cap_r);
                    assert!(
                        own >= blo && own <= bhi,
                        "{name}: GEN-203/GEN-237 bounds [{blo}, {bhi}] at cap_r={cap_r:e} missed filtered height {own} at L={level}"
                    );
                }
                if level >= 18 {
                    assert_eq!(own.to_bits(), full.to_bits(), "{name}: L={level} must match height(dir) bit for bit");
                    assert_eq!(dev, 0.0, "{name}: L={level} deviation_bound_m must be 0");
                }
            }
        }

        // Compact tiles across levels 12..=18: unfiltered origin (LOD-009), conservative_min_height_m (GEN-237),
        // and generate_tile_field fine bit-exactness.
        for &d in &probe_dirs[..4] {
            for level in [12u8, 13, 14, 15, 16, 18] {
                let tile = TileId::from_direction(&TangentWarp, d, level);
                let ct = compact_tile_field(field, &TangentWarp, tile, 32, R);
                let centre = tile.center_direction(&TangentWarp);
                let expected_origin = PlanetFixed(centre * (R + field.height(centre)));
                assert_eq!(ct.origin, expected_origin, "{name}: LOD-009 origin must use unfiltered height(centre)");

                // Verify conservative_min_height_m <= min(height(dir)) over all tile vertices.
                let mut min_full = f64::INFINITY;
                for j in 0..=32u32 {
                    for i in 0..=32u32 {
                        let vd = tile.sample_direction(&TangentWarp, 32, i, j);
                        let hf = field.height(vd);
                        min_full = min_full.min(hf);
                    }
                }
                let cons = ct.conservative_min_height_m();
                assert!(cons <= ct.min_height_m(), "{name} L={level}: conservative_min > min_height_m");
                assert!(f64::from(cons) <= min_full, "{name} L={level}: conservative_min_height_m {cons} > min(height(dir)) {min_full}");

                if level == 18 {
                    let td = generate_tile_field(field, &TangentWarp, tile, 32);
                    for j in 0..=32u32 {
                        for i in 0..=32u32 {
                            let vd = tile.sample_direction(&TangentWarp, 32, i, j);
                            assert_eq!(td.at(i, j).to_bits(), (field.height(vd) as f32).to_bits());
                        }
                    }
                }
            }
        }
    }
}

// spec: LOD-015, GEN-236, GEN-237, TEST-246, TEST-247
#[test]
fn morph_continuity_shared_borders_far_out_precision_and_wrappers_hold() {
    let noise_tbl = parse_table(NOISE_TOML);
    let stamps_tbl = parse_table(STAMPS_TOML);
    let noise_field = build_field(Some(&noise_tbl));
    let stamps_field = build_field(Some(&stamps_tbl));
    let cells = 32u32;
    let half = (cells / 2) as usize;
    let w = (cells + 1) as usize;

    for (name, field) in [("noise", &noise_field), ("stamps", &stamps_field)] {
        // 1. L / L+1 morph continuity on CPU (`CompactTile::shade_vertex`) across transition levels 13..=16.
        let inland = face_to_direction(&TangentWarp, Face(0), 0.12, 0.08);
        for level in [13u8, 14, 15, 16] {
            let parent_id = TileId::from_direction(&TangentWarp, inland, level);
            let parent = compact_tile_field(field, &TangentWarp, parent_id, cells, R);
            let p_verts = parent.shade_all();
            let children = parent_id.children().expect("children");
            for child_id in children {
                let child = compact_tile_field(field, &TangentWarp, child_id, cells, R);
                let c_verts = child.shade_all();
                let qx = (child_id.x() & 1) as usize * half;
                let qy = (child_id.y() & 1) as usize * half;
                let origin_delta = child.origin.0 - parent.origin.0;

                // Parent normal words match parent's own texel normal words bit for bit.
                for b in 0..=half {
                    for a in 0..=half {
                        let p_word = parent.texels[(qy + b) * w + (qx + a)][1];
                        let c_word = child.parent_words[b * (half + 1) + a];
                        assert_eq!(c_word, p_word, "{name} L={level}: parent_words mismatch at ({a},{b})");
                    }
                }

                // Every even vertex's coarse target meets the parent's vertex (within quantization + biquadratic base error; <= 1 mm at L=16).
                let theta = core::f64::consts::FRAC_PI_2 / f64::from(1u32 << level);
                let edge = R * theta;
                let max_pos_err = if level >= 16 {
                    1.0e-3
                } else {
                    edge * (0.04 * theta * theta + 2e-6) + f64::from(parent.hr_step + child.hr_step) + 1e-3
                };
                let max_h_err = f64::from(parent.hr_step + child.hr_step) + 2e-4;
                for b in 0..=half {
                    for a in 0..=half {
                        let cv = c_verts[(2 * b) * w + (2 * a)];
                        let pv = p_verts[(qy + b) * w + (qx + a)];
                        let h_diff = (f64::from(cv.coarse_height) - f64::from(pv.height)).abs();
                        assert!(h_diff <= max_h_err, "{name} L={level} ({a},{b}): height step {h_diff} > {max_h_err}");
                        // Compare positions in parent-local f64 frame (CON-11).
                        let c_in_p = [
                            (f64::from(cv.coarse[0]) + origin_delta.x) as f32,
                            (f64::from(cv.coarse[1]) + origin_delta.y) as f32,
                            (f64::from(cv.coarse[2]) + origin_delta.z) as f32,
                        ];
                        let pos_diff = dist3(c_in_p, pv.pos);
                        assert!(pos_diff <= max_pos_err, "{name} L={level} ({a},{b}): pos step {pos_diff} > {max_pos_err}");
                    }
                }

                // Odd vertices morph to exact midpoints of adjacent even vertices' coarse targets.
                for j in 0..=cells as usize {
                    for i in 0..=cells as usize {
                        if (i & 1) == 0 && (j & 1) == 0 {
                            continue;
                        }
                        let v = c_verts[j * w + i];
                        let (a, b) = match (i & 1, j & 1) {
                            (1, 0) => (c_verts[j * w + (i - 1)], c_verts[j * w + (i + 1)]),
                            (0, 1) => (c_verts[(j - 1) * w + i], c_verts[(j + 1) * w + i]),
                            _ => (c_verts[(j - 1) * w + (i - 1)], c_verts[(j + 1) * w + (i + 1)]),
                        };
                        let mid = [(a.coarse[0] + b.coarse[0]) * 0.5, (a.coarse[1] + b.coarse[1]) * 0.5, (a.coarse[2] + b.coarse[2]) * 0.5];
                        assert!(dist3(v.coarse, mid) <= 1e-6, "{name} L={level}: odd coarse midpoint drift");
                        let h_tol = 2.0 * f64::from(v.coarse_height.abs().max(1.0) * f32::EPSILON);
                        assert!(
                            (f64::from(v.coarse_height) - 0.5 * (f64::from(a.coarse_height) + f64::from(b.coarse_height))).abs() <= h_tol,
                            "{name} L={level}: odd coarse height drift"
                        );
                    }
                }

                // 1.8 m far-from-origin precision check (CON-11, CON-13): at L=16, hr_step <= 1 mm and Earth-radius positions have zero jitter.
                if level == 16 {
                    assert!(child.step_within_con13(), "{name}: L=17 child hr_step {} exceeds 1 mm", child.hr_step);
                }
            }
        }

        // 2. Shared same-level border vertices (including across a cube-face edge) match on own and parent heights.
        let n_tiles = 1u32 << 14;
        let edge_a = TileId::new(Face(0), 14, n_tiles - 1, n_tiles / 2).unwrap();
        let edge_b = edge_a.neighbor(&TangentWarp, Side::East);
        assert_ne!(edge_a.face(), edge_b.face(), "expected cube-face edge neighbour");
        let ct_a = compact_tile_field(field, &TangentWarp, edge_a, cells, R);
        let ct_b = compact_tile_field(field, &TangentWarp, edge_b, cells, R);
        let td_a = generate_tile_field(field, &TangentWarp, edge_a, cells);
        let td_b = generate_tile_field(field, &TangentWarp, edge_b, cells);
        let mut matched_border = 0usize;
        for ja in 0..=cells {
            let da = edge_a.sample_direction(&TangentWarp, cells, cells, ja);
            for jb in 0..=cells {
                for ib in [0u32, cells] {
                    let db = edge_b.sample_direction(&TangentWarp, cells, ib, jb);
                    if da.dot(db) > 1.0 - 1e-14 {
                        assert_eq!(td_a.at(cells, ja).to_bits(), td_b.at(ib, jb).to_bits(), "{name}: cube-edge own height mismatch");
                        assert_eq!(
                            ct_a.texels[(ja as usize) * w + (cells as usize)][1],
                            ct_b.texels[(jb as usize) * w + (ib as usize)][1],
                            "{name}: cube-edge own normal mismatch"
                        );
                        if (ja & 1) == 0 && (jb & 1) == 0 && (ib & 1) == 0 {
                            let pa = f64::from(ct_a.h_origin) + f64::from(ct_a.parent_rel_height(half, (ja / 2) as usize));
                            let pb = f64::from(ct_b.h_origin) + f64::from(ct_b.parent_rel_height((ib / 2) as usize, (jb / 2) as usize));
                            let tol = f64::from(ct_a.hr_step + ct_b.hr_step) + 1e-4;
                            assert!((pa - pb).abs() <= tol, "{name}: cube-edge parent height mismatch {pa} vs {pb}");
                            assert_eq!(
                                ct_a.parent_words[(ja / 2) as usize * (half + 1) + half],
                                ct_b.parent_words[(jb / 2) as usize * (half + 1) + (ib / 2) as usize],
                                "{name}: cube-edge parent normal mismatch"
                            );
                        }
                        matched_border += 1;
                    }
                }
            }
        }
        assert!(matched_border >= (cells as usize) / 2, "{name}: expected shared cube-edge vertices, got {matched_border}");
    }

    // 3. Wrapper forwarding: Box, WaterBounded, StampStage (with state-dependent Plateau + Hill), CoupledLensField.
    let base_arc: Arc<dyn HeightField> = Arc::new(build_field(Some(&noise_tbl)));
    let tile_id = TileId::from_direction(&TangentWarp, face_to_direction(&TangentWarp, Face(0), 0.12, 0.08), 14);
    let base_ct = compact_tile_field(base_arc.as_ref(), &TangentWarp, tile_id, cells, R);
    let base_dev = base_arc.tile_deviation_bound_m(tile_id, cells, R);
    assert!(base_dev > 0.0);

    // Bound<F> wrapper via ReferenceGenerator
    let ref_def = WorldDefinition::single_planet(R, SEED);
    let bound_ref = ReferenceGenerator.field(&GenContext::new(&ref_def), BodyId::PLANET).expect("bound reference");
    assert_eq!(bound_ref.band_limit_version(), 0);
    assert_eq!(bound_ref.tile_deviation_bound_m(tile_id, cells, R), 0.0);

    // Box<dyn HeightField>
    let boxed: Box<dyn HeightField> = Box::new(build_field(Some(&noise_tbl)));
    assert_eq!(boxed.band_limit_version(), LOCAL_RELIEF_BAND_LIMIT_VERSION);
    assert_eq!(boxed.tile_deviation_bound_m(tile_id, cells, R).to_bits(), base_dev.to_bits());
    assert_eq!(compact_tile_field(&boxed, &TangentWarp, tile_id, cells, R), base_ct);

    // WaterBounded
    let wb = WaterBounded::new(Box::new(build_field(Some(&noise_tbl))), SEA);
    assert_eq!(wb.band_limit_version(), LOCAL_RELIEF_BAND_LIMIT_VERSION);
    assert_eq!(wb.tile_deviation_bound_m(tile_id, cells, R).to_bits(), base_dev.to_bits());
    assert_eq!(compact_tile_field(&wb, &TangentWarp, tile_id, cells, R), base_ct);

    // StampStage with state-dependent Plateau + Hill overlapping tile_id: preserves parent parity and 1-Lipschitz deviation bound.
    let mut def = WorldDefinition::single_planet(R, SEED);
    let centre = tile_id.center_direction(&TangentWarp);
    let h_mid = base_arc.height(centre);
    def.put_item_spec(
        BodyId(0),
        ItemSpec {
            id: 1,
            layer: DEFAULT_ITEM_LAYER.into(),
            priority: 1,
            dir: centre,
            content_hash: 0,
            reach_m: 400.0,
            max_delta_m: 30.0,
            stamp: None,
        }
        .with_stamp(Stamp::new(StampKind::Hill, [25.0, 0.0, 0.0])),
    )
    .unwrap();
    def.put_item_spec(
        BodyId(0),
        ItemSpec {
            id: 2,
            layer: DEFAULT_ITEM_LAYER.into(),
            priority: 2,
            dir: centre,
            content_hash: 0,
            reach_m: 300.0,
            max_delta_m: 20.0,
            stamp: None,
        }
        .with_stamp(Stamp::new(StampKind::Plateau, [h_mid + 5.0, 0.0, 0.0])),
    )
    .unwrap();
    let stage = StampStage::new(Arc::clone(&base_arc), Arc::new(def), BodyId(0), DEFAULT_ITEM_LAYER, 0, STAMP_STAGE_VERSION).unwrap();
    assert_eq!(stage.band_limit_version(), LOCAL_RELIEF_BAND_LIMIT_VERSION);
    assert_eq!(stage.tile_deviation_bound_m(tile_id, cells, R).to_bits(), base_dev.to_bits());
    let stage_parent = compact_tile_field(&stage, &TangentWarp, tile_id, cells, R);
    let stage_child_id = tile_id.children().unwrap()[0];
    let stage_child = compact_tile_field(&stage, &TangentWarp, stage_child_id, cells, R);
    let qx = (stage_child_id.x() & 1) as usize * half;
    let qy = (stage_child_id.y() & 1) as usize * half;
    for b in 0..=half {
        for a in 0..=half {
            let cp = f64::from(stage_child.h_origin) + f64::from(stage_child.parent_rel_height(a, b));
            let pp = f64::from(stage_parent.h_origin) + f64::from(stage_parent.rel_height(qx + a, qy + b));
            let tol = f64::from(stage_child.hr_step + stage_parent.hr_step) + 1e-4;
            assert!((cp - pp).abs() <= tol, "StampStage parent parity failed at ({a},{b}): {cp} vs {pp}");
        }
    }
    // 1-Lipschitz deviation bound check through StampStage.
    let stage_td = generate_tile_field(&stage, &TangentWarp, tile_id, cells);
    for j in 0..=cells {
        for i in 0..=cells {
            let vd = tile_id.sample_direction(&TangentWarp, cells, i, j);
            let diff = (stage.height(vd) - f64::from(stage_td.at(i, j))).abs();
            assert!(diff <= base_dev + 1e-3, "StampStage deviation bound violated: {diff} > {base_dev}");
        }
    }

    // CoupledLensField
    let lat = Lattice::new(8, R);
    let z = vec![300.0f32; lat.len()];
    let c_in = CoupledInput { uplift: vec![1.0e-3; z.len()], erodibility: vec![2.0e-5; z.len()], z };
    let st = coupled_run(&lat, &c_in, &CoupledParams::default(), 2);
    let maps = Arc::new(CoupledMaps::new(lat, st.z, st.area_m2, 1));
    let lens_field = CoupledLensField::new(Box::new(build_field(Some(&noise_tbl))), maps, CoupledLens::Height);
    assert_eq!(lens_field.band_limit_version(), LOCAL_RELIEF_BAND_LIMIT_VERSION);
    assert_eq!(lens_field.tile_deviation_bound_m(tile_id, cells, R).to_bits(), base_dev.to_bits());
    let lens_ct = compact_tile_field(&lens_field, &TangentWarp, tile_id, cells, R);
    assert_eq!(lens_ct.texels, base_ct.texels);
    assert_eq!(lens_ct.parent_heights, base_ct.parent_heights);
    assert_eq!(lens_ct.deviation_bound_m.to_bits(), base_ct.deviation_bound_m.to_bits());
}

// spec: GEN-234, TEST-246
#[test]
fn bowl_box_cache_respects_with_water_halo_replacement() {
    struct DryLakes;
    impl LakeMaskSource for DryLakes {
        fn cells(&self) -> usize {
            LAYER_CELLS
        }
        fn lake_at(&self, _face: Face, _i: i64, _j: i64) -> Result<Option<LakeCell>, ReadError> {
            Ok(None)
        }
        fn identity(&self) -> u64 {
            0x2460_0010
        }
    }

    static BASE: SynthBase = SynthBase;
    let def = WorldDefinition::single_planet(R, SEED);
    let ctx = GenContext::new(&def);
    let base = ErosionGenerator.field_c1(&ctx, BodyId::PLANET, &BASE, KEY).expect("c1 field");
    let layer = Arc::new(ErosionLayer::new(SynthLayer::new()).expect("layer"));
    let halo_dry = Arc::new(WaterHalo::new(Some(Arc::new(DryLakes))));
    let halo_wet = Arc::new(WaterHalo::new(Some(Arc::new(SynthLakes))));
    let f1 = base.with_layer(layer, SEA).expect("with_layer").with_water_halo(halo_dry).expect("with_water_halo dry");

    // Centre of SynthLakes bowl on Face(0) (cells 126..=130 -> s = 0, t = 0).
    let dir = face_to_direction(&TangentWarp, Face(0), 0.0, 0.0);
    // Warm BOWL_BOX_MEMO on this thread with the dry halo.
    assert_eq!(f1.relief_nearest_bowl(dir), None);
    // Replace the halo on the same field (keeping ErosionField::id unchanged and static cull_revision == 0).
    let f2 = f1.with_water_halo(halo_wet).expect("with_water_halo wet");
    let same_thread = f2.relief_nearest_bowl(dir);
    assert_eq!(same_thread, Some((1120.0, 1.0, 0.0, true)), "BOWL_BOX_MEMO must not return stale dry result after with_water_halo");
    let fresh_thread = std::thread::scope(|s| s.spawn(|| f2.relief_nearest_bowl(dir)).join().unwrap());
    assert_eq!(same_thread, fresh_thread, "same-thread cached lookup must match a fresh thread bit for bit");
}

// spec: GEN-231, GEN-236, TEST-246, TEST-248
#[test]
fn smoothed_stencil_and_bspline_base_memos_satisfy_con06_and_con14() {
    struct OffsetLayer {
        grid: TileGrid,
        offset_m: f32,
        held: Mutex<HashMap<(u8, u32, u32), Arc<LayerTile>>>,
    }
    impl OffsetLayer {
        fn new(offset_m: f32) -> Arc<Self> {
            Arc::new(Self {
                grid: TileGrid { cells: LAYER_CELLS, tile: TILE, halo: 8, radius_m: R },
                offset_m,
                held: Mutex::new(HashMap::new()),
            })
        }
    }
    impl LayerSource for OffsetLayer {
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
                    let ci = ti as usize * n + lx;
                    let cj = tj as usize * n + ly;
                    let d = self.grid.direction(face, ci as i64, cj as i64);
                    let v = 35.0 * libm::sin(4.0 * d.x + 0.2) * libm::cos(3.0 * d.y - 0.1) + f64::from(self.offset_m);
                    core.push(v as f32);
                }
            }
            let res = Arc::new(TileResult {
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
            let made = Arc::new(LayerTile::new(res, n)?);
            self.held.lock().unwrap().insert((face.0, ti, tj), Arc::clone(&made));
            Ok(Some(made))
        }
        fn global_range(&self) -> (f64, f64) {
            (-100.0 + f64::from(self.offset_m), 100.0 + f64::from(self.offset_m))
        }
        fn id(&self) -> u64 {
            0x2480_0000 ^ u64::from(self.offset_m.to_bits())
        }
    }

    struct AltBase;
    impl LatticeSource for AltBase {
        fn res(&self) -> u32 {
            LAYER_CELLS as u32
        }
        fn at(&self, face: Face, i: u32, j: u32) -> Result<GlobalSample, ReadError> {
            let s = 2.0 * f64::from(i) / LAYER_CELLS as f64 - 1.0;
            let t = 2.0 * f64::from(j) / LAYER_CELLS as f64 - 1.0;
            let d = face_to_direction(&TangentWarp, face, s, t);
            let e = 720.0 * libm::cos(2.7 * d.x - 0.4) + 410.0 * libm::sin(3.1 * d.y + 0.5) + 280.0 * d.z + 420.0;
            Ok(GlobalSample {
                continent: if e > SEA { 1.0 } else { -1.0 },
                elevation_m: e as f32,
                temperature_c: 10.0,
                precipitation_mm: 750.0,
            })
        }
    }

    // --- 1. SMOOTHED_STENCIL_MEMO: cold vs warm, cross-instance isolation (CON-06), 1 vs 20 threads (CON-14) ---
    let layer_a = Arc::new(ErosionLayer::new(OffsetLayer::new(0.0)).expect("layer a"));
    let layer_b = Arc::new(ErosionLayer::new(OffsetLayer::new(77.5)).expect("layer b"));
    // 16 distinct stencils (exceeding the 8-entry ring buffer) covering interior and cube-edge cells.
    let probe_points: Vec<(Face, Vec3)> = (0..16)
        .map(|k| {
            let f = Face((k % 6) as u8);
            let s = if k < 12 { -0.6 + 0.11 * f64::from(k) } else { 0.992 - 0.003 * f64::from(k - 12) };
            let t = -0.5 + 0.08 * f64::from(k);
            (f, face_to_direction(&TangentWarp, f, s, t))
        })
        .collect();

    let bits = |r: (f64, Vec3, f64)| (r.0.to_bits(), r.1.x.to_bits(), r.1.y.to_bits(), r.1.z.to_bits(), r.2.to_bits());
    // Cold reference: each point evaluated on its own brand-new thread with an empty thread-local memo.
    let cold_a: Vec<_> = probe_points
        .iter()
        .map(|&(f, d)| {
            let la = Arc::clone(&layer_a);
            std::thread::spawn(move || bits(la.smoothed_on_face(f, d).unwrap())).join().unwrap()
        })
        .collect();
    let cold_b: Vec<_> = probe_points
        .iter()
        .map(|&(f, d)| {
            let lb = Arc::clone(&layer_b);
            std::thread::spawn(move || bits(lb.smoothed_on_face(f, d).unwrap())).join().unwrap()
        })
        .collect();

    // Same thread: (a) warm hits within the 8-entry ring (both exact repeat and a second sub-cell point sharing the same
    // (face, ii, jj) stencil, checked bit-for-bit against a cold thread), (b) cross-instance isolation while layer_a's
    // stencil is live in the ring (CON-06), and (c) full 16-probe ring-eviction passes.
    let sub_delta = 0.05 / LAYER_CELLS as f64;
    for (idx, &(f, d)) in probe_points.iter().enumerate() {
        let cold_a1 = bits(layer_a.smoothed_on_face(f, d).unwrap());
        let warm_a1 = bits(layer_a.smoothed_on_face(f, d).unwrap()); // guaranteed warm hit in ring
        let cold_b1 = bits(layer_b.smoothed_on_face(f, d).unwrap()); // live layer_a entry at identical (f, ii, jj)
        let warm_b1 = bits(layer_b.smoothed_on_face(f, d).unwrap()); // guaranteed warm hit in ring
        let warm_a2 = bits(layer_a.smoothed_on_face(f, d).unwrap()); // guaranteed warm hit after layer_b insert
        assert_eq!(cold_a1, cold_a[idx], "SMOOTHED_STENCIL_MEMO first-read layer_a mismatch at probe {idx}");
        assert_eq!(warm_a1, cold_a[idx], "SMOOTHED_STENCIL_MEMO warm-hit layer_a mismatch at probe {idx}");
        assert_eq!(warm_a2, cold_a[idx], "SMOOTHED_STENCIL_MEMO post-interleave warm-hit layer_a mismatch at probe {idx}");
        assert_eq!(cold_b1, cold_b[idx], "SMOOTHED_STENCIL_MEMO interleaved layer_b mismatch at probe {idx}");
        assert_eq!(warm_b1, cold_b[idx], "SMOOTHED_STENCIL_MEMO warm-hit layer_b mismatch at probe {idx}");
        assert_ne!(warm_a1.0, warm_b1.0, "distinct ErosionLayer instances must not share memo entries (CON-06)");
    }
    // Second sub-cell point sharing the live (face, ii, jj) stencil hits the warm memo with fresh (fx, fy) weights.
    for &(f, s, t) in &[(Face(0), 0.10, -0.20), (Face(2), -0.35, 0.40), (Face(5), 0.992, 0.15)] {
        let d0 = face_to_direction(&TangentWarp, f, s, t);
        let d1 = face_to_direction(&TangentWarp, f, s + sub_delta, t + sub_delta);
        let cold_d1 = {
            let la = Arc::clone(&layer_a);
            std::thread::spawn(move || bits(la.smoothed_on_face(f, d1).unwrap())).join().unwrap()
        };
        let _warm_fill = layer_a.smoothed_on_face(f, d0).unwrap();
        let warm_d1 = bits(layer_a.smoothed_on_face(f, d1).unwrap());
        assert_eq!(warm_d1, cold_d1, "SMOOTHED_STENCIL_MEMO warm sub-cell hit must match cold thread bit for bit");
    }
    // Ring-eviction sweep (> 8 entries) after warm hits.
    for _ in 0..2 {
        for (idx, &(f, d)) in probe_points.iter().enumerate() {
            assert_eq!(bits(layer_a.smoothed_on_face(f, d).unwrap()), cold_a[idx]);
            assert_eq!(bits(layer_b.smoothed_on_face(f, d).unwrap()), cold_b[idx]);
        }
    }

    // 20 threads in parallel reading both layers over all 16 probes must match the 1-thread/cold reference bit for bit.
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..20usize)
            .map(|tid| {
                let la = Arc::clone(&layer_a);
                let lb = Arc::clone(&layer_b);
                let probes = &probe_points;
                scope.spawn(move || {
                    let mut out = Vec::with_capacity(probes.len());
                    for k in 0..probes.len() {
                        let idx = (k + tid) % probes.len();
                        let (f, d) = probes[idx];
                        out.push((idx, bits(la.smoothed_on_face(f, d).unwrap()), bits(lb.smoothed_on_face(f, d).unwrap())));
                    }
                    out
                })
            })
            .collect();
        for h in handles {
            for (idx, got_a, got_b) in h.join().unwrap() {
                assert_eq!(got_a, cold_a[idx], "SMOOTHED_STENCIL_MEMO 20-thread mismatch on layer_a probe {idx}");
                assert_eq!(got_b, cold_b[idx], "SMOOTHED_STENCIL_MEMO 20-thread mismatch on layer_b probe {idx}");
            }
        }
    });

    // --- 2. BSPLINE_BASE_MEMO: cold vs warm, cross-definition isolation (CON-06), 1 vs 20 threads (CON-14) ---
    static BASE_A: SynthBase = SynthBase;
    static BASE_B: AltBase = AltBase;
    let stamps_tbl = parse_table(STAMPS_TOML);
    let pack = synthetic_pack();

    let make_field = |base: &'static dyn LatticeSource, seed: u64, layer: Arc<ErosionLayer>| {
        let def = WorldDefinition::single_planet(R, seed);
        let ctx = GenContext::new(&def);
        ErosionGenerator
            .field_c1(&ctx, BodyId::PLANET, base, KEY)
            .unwrap()
            .with_layer(layer, SEA)
            .unwrap()
            .with_water_halo(Arc::new(WaterHalo::new(None)))
            .unwrap()
            .with_relief_table(&stamps_tbl, &[Arc::clone(&pack)])
            .unwrap()
    };
    let field_a = Arc::new(make_field(&BASE_A, SEED, Arc::clone(&layer_a)));
    let field_b = Arc::new(make_field(&BASE_B, SEED + 1, Arc::clone(&layer_b)));

    // Cold vs warm & interleaved same-thread point heights across 16 distinct stencils (exceeding 8-entry ring).
    let cold_ha: Vec<u64> = probe_points
        .iter()
        .map(|&(_, d)| {
            let fa = Arc::clone(&field_a);
            std::thread::spawn(move || fa.height(d).to_bits()).join().unwrap()
        })
        .collect();
    let cold_hb: Vec<u64> = probe_points
        .iter()
        .map(|&(_, d)| {
            let fb = Arc::clone(&field_b);
            std::thread::spawn(move || fb.height(d).to_bits()).join().unwrap()
        })
        .collect();
    // Same thread: guaranteed warm hits within the 8-entry ring (repeated point + live cross-instance isolation),
    // followed by sub-cell warm hit against a cold thread, then full ring-eviction sweep.
    for (idx, &(_, d)) in probe_points.iter().enumerate() {
        let ha1 = field_a.height(d).to_bits();
        let ha_warm = field_a.height(d).to_bits(); // guaranteed warm BSPLINE_BASE_MEMO hit in ring
        let hb1 = field_b.height(d).to_bits(); // live field_a entry at identical (face, i0, j0)
        let hb_warm = field_b.height(d).to_bits(); // guaranteed warm BSPLINE_BASE_MEMO hit in ring
        let ha_after = field_a.height(d).to_bits(); // guaranteed warm hit after field_b insert
        assert_eq!(ha1, cold_ha[idx], "BSPLINE_BASE_MEMO first-read field_a mismatch at probe {idx}");
        assert_eq!(ha_warm, cold_ha[idx], "BSPLINE_BASE_MEMO warm-hit field_a mismatch at probe {idx}");
        assert_eq!(ha_after, cold_ha[idx], "BSPLINE_BASE_MEMO post-interleave warm-hit field_a mismatch at probe {idx}");
        assert_eq!(hb1, cold_hb[idx], "BSPLINE_BASE_MEMO interleaved field_b mismatch at probe {idx}");
        assert_eq!(hb_warm, cold_hb[idx], "BSPLINE_BASE_MEMO warm-hit field_b mismatch at probe {idx}");
        assert_ne!(ha_warm, hb_warm, "distinct ErosionField instances must not share BSPLINE_BASE_MEMO entries (CON-06)");
    }
    for &(f, s, t) in &[(Face(0), 0.10, -0.20), (Face(1), 0.25, 0.30), (Face(5), 0.992, 0.15)] {
        let d0 = face_to_direction(&TangentWarp, f, s, t);
        let d1 = face_to_direction(&TangentWarp, f, s + sub_delta, t + sub_delta);
        let cold_d1 = {
            let fa = Arc::clone(&field_a);
            std::thread::spawn(move || fa.height(d1).to_bits()).join().unwrap()
        };
        let _warm_fill = field_a.height(d0);
        let warm_d1 = field_a.height(d1).to_bits();
        assert_eq!(warm_d1, cold_d1, "BSPLINE_BASE_MEMO warm sub-cell hit must match cold thread bit for bit");
    }
    for _ in 0..2 {
        for (idx, &(_, d)) in probe_points.iter().enumerate() {
            assert_eq!(field_a.height(d).to_bits(), cold_ha[idx]);
            assert_eq!(field_b.height(d).to_bits(), cold_hb[idx]);
        }
    }

    // Compact tile parity at L15 (where local relief & BSPLINE_BASE_MEMO are hot): 1 thread vs 20 threads bit-identical.
    let tiles: Vec<TileId> = (0..4u32).map(|k| TileId::new(Face(0), 15, 16_384 + k * 7, 16_384 + k * 5).unwrap()).collect();
    let cells = 16u32;
    let ref_a: Vec<_> = tiles.iter().map(|&t| compact_tile_field(field_a.as_ref(), &TangentWarp, t, cells, R)).collect();
    let ref_b: Vec<_> = tiles.iter().map(|&t| compact_tile_field(field_b.as_ref(), &TangentWarp, t, cells, R)).collect();
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..20usize)
            .map(|tid| {
                let fa = Arc::clone(&field_a);
                let fb = Arc::clone(&field_b);
                let idx = tid % tiles.len();
                let tile = tiles[idx];
                scope.spawn(move || {
                    let ca = compact_tile_field(fa.as_ref(), &TangentWarp, tile, cells, R);
                    let cb = compact_tile_field(fb.as_ref(), &TangentWarp, tile, cells, R);
                    (idx, ca, cb)
                })
            })
            .collect();
        for h in handles {
            let (idx, ca, cb) = h.join().unwrap();
            assert_eq!(ca.texels, ref_a[idx].texels, "BSPLINE_BASE_MEMO 20-thread field_a texels mismatch on tile {idx}");
            assert_eq!(ca.parent_heights, ref_a[idx].parent_heights, "BSPLINE_BASE_MEMO 20-thread field_a parent mismatch");
            assert_eq!(ca.deviation_bound_m.to_bits(), ref_a[idx].deviation_bound_m.to_bits());
            assert_eq!(cb.texels, ref_b[idx].texels, "BSPLINE_BASE_MEMO 20-thread field_b texels mismatch on tile {idx}");
            assert_eq!(cb.parent_heights, ref_b[idx].parent_heights, "BSPLINE_BASE_MEMO 20-thread field_b parent mismatch");
            assert_eq!(cb.deviation_bound_m.to_bits(), ref_b[idx].deviation_bound_m.to_bits());
        }
    });
}
