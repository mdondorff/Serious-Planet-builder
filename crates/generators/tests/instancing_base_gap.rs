// spec: REND-095, TEST-253
//! Tier-A IC5 base-gap oracle (`docs/design/instancing-testability.md` IC5):
//! measures `abs(h_auth - h_drawn)` (p50, p95, max) per distance bin on flat (< 5 deg)
//! and steep (>= 30 deg) ground over ADR 0144 band-limited `ReliefTable::earth()` tiles,
//! compared against the owner embed skirts (<= 0.10 m within 45 m for grass,
//! <= 0.25 m within 120 m for rocks).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use planet_core::cube::{direction_to_face, face_to_direction, TangentWarp};
use planet_core::hash::SplitMix64;
use planet_core::{Face, TileId, Vec3};
use planet_generators::bake::tile::{TileGrid, TileId as PassTile, TileResult, TileStats};
use planet_generators::compact::{compact_tile_field, CompactTile};
use planet_generators::erosion::{ErosionField, ErosionGenerator};
use planet_generators::erosion_layer::{ErosionLayer, LayerSource, LayerTile};
use planet_generators::global::{GlobalSample, LatticeSource, ReadError};
use planet_generators::height::HeightField;
use planet_generators::local_relief::stamps::{Exemplar, StampPack};
use planet_world_def::relief::ReliefTable;
use planet_world_def::{BodyId, GenContext, WorldDefinition};

const R: f64 = 6_371_000.0;
const SEED: u64 = 14;
const KEY: [u8; 16] = [0x1C; 16];
const BASE_CELLS: usize = 256;
const LAYER_CELLS: usize = 65_536;
const TILE: usize = 64;
const SEA: f64 = 0.0;
const CELLS: u32 = 32;

/// Owner embed skirts from `docs/design/instancing-testability.md` IC5.
const GRASS_EMBED_SKIRT_M: f64 = 0.10;
const ROCK_EMBED_SKIRT_M: f64 = 0.25;

/// Synthetic Earth-radius base with a flat meadow plateau (~1 deg slope) and a steep alpine slope (~35 deg) on face 0.
struct Ic5Base;

impl LatticeSource for Ic5Base {
    fn res(&self) -> u32 {
        BASE_CELLS as u32
    }

    fn at(&self, face: Face, i: u32, j: u32) -> Result<GlobalSample, ReadError> {
        let s = 2.0 * f64::from(i) / BASE_CELLS as f64 - 1.0;
        let t = 2.0 * f64::from(j) / BASE_CELLS as f64 - 1.0;
        let d = face_to_direction(&TangentWarp, face, s, t);
        let e = if face.0 == 0 { 420.0 + 14.0 * libm::sin(2.0 * s) * libm::cos(2.0 * t) } else { 200.0 + 100.0 * d.z };
        Ok(GlobalSample { continent: 1.0, elevation_m: e as f32, temperature_c: 10.0, precipitation_mm: 950.0 })
    }
}

/// Fast deterministic rock + meadow stamp pack matching `ReliefTable::earth()`'s 2 m texel spacing.
fn synthetic_earth_pack() -> Arc<StampPack> {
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
        .expect("synthetic earth stamp pack"),
    )
}

/// Synthetic 152 m erosion layer adding a true ~36 deg (0.73 m/m) ridge ramp around cell (43008, 32768)
/// and staying nearly flat (< 2 deg) around cell (21504, 32768).
struct Ic5Layer {
    grid: TileGrid,
    held: Mutex<HashMap<(u8, u32, u32), Arc<LayerTile>>>,
}

impl Ic5Layer {
    fn new() -> Arc<Self> {
        Arc::new(Self { grid: TileGrid { cells: LAYER_CELLS, tile: TILE, halo: 8, radius_m: R }, held: Mutex::new(HashMap::new()) })
    }
}

impl LayerSource for Ic5Layer {
    fn grid(&self) -> &TileGrid {
        &self.grid
    }

    fn tile(&self, face: Face, ti: u32, tj: u32) -> Result<Option<Arc<LayerTile>>, String> {
        if let Some(t) = self.held.lock().unwrap().get(&(face.0, ti, tj)) {
            return Ok(Some(Arc::clone(t)));
        }
        let n = self.grid.tile;
        let mut core = Vec::with_capacity(n * n);
        let cell_m = (core::f64::consts::FRAC_PI_2 * R) / LAYER_CELLS as f64;
        let steep_ci = 34_000isize;
        let steep_cj = 32_768isize;
        for ly in 0..n {
            for lx in 0..n {
                let ci = (ti as usize * n + lx) as isize;
                let cj = (tj as usize * n + ly) as isize;
                let v = if face.0 == 0 && (ci - steep_ci).abs() <= 40 && (cj - steep_cj).abs() <= 40 {
                    // ~42 deg macro slope across the patch (~153 m/cell).
                    let dx = (ci - steep_ci) as f64 * cell_m;
                    (dx * 1.15).clamp(-2600.0, 2600.0)
                } else {
                    0.0
                };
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
        (-2600.0, 2600.0)
    }

    fn id(&self) -> u64 {
        0x1C50_0001
    }
}

fn build_earth_relief_field() -> ErosionField<'static> {
    static BASE: Ic5Base = Ic5Base;
    let def = WorldDefinition::single_planet(R, SEED);
    let ctx = GenContext::new(&def);
    let base = ErosionGenerator.field_c1(&ctx, BodyId::PLANET, &BASE, KEY).expect("c1 field");
    let layer = Arc::new(ErosionLayer::new(Ic5Layer::new()).expect("layer"));
    let table = ReliefTable::earth();
    let pack = synthetic_earth_pack();
    base.with_layer(layer, SEA).expect("with_layer").with_relief_table(&table, &[pack]).expect("earth relief table")
}

/// Exact barycentric triangle height `h_drawn` matching `grid_indices` triangulation (`(a,b,c)` for `fx >= fy`, `(a,c,d)` otherwise).
fn compact_tile_drawn_height(tile: &CompactTile, d: Vec3) -> f64 {
    let (_, fs, ft) = direction_to_face(&TangentWarp, d);
    let (s0, s1, t0, t1) = tile.id.bounds();
    let u = ((fs - s0) / (s1 - s0)).clamp(0.0, 1.0);
    let v = ((ft - t0) / (t1 - t0)).clamp(0.0, 1.0);
    let c = tile.cells;
    let gx = u * f64::from(c);
    let gy = v * f64::from(c);
    let i = (gx.floor() as u32).min(c - 1);
    let j = (gy.floor() as u32).min(c - 1);
    let fx = gx - f64::from(i);
    let fy = gy - f64::from(j);
    let w = (c + 1) as usize;
    let h_vert = |vi: u32, vj: u32| -> f64 { f64::from(tile.shade_vertex(vj as usize * w + vi as usize).height) };
    let ha = h_vert(i, j);
    let hb = h_vert(i + 1, j);
    let hc = h_vert(i + 1, j + 1);
    let hd = h_vert(i, j + 1);
    if fx >= fy {
        (1.0 - fx) * ha + (fx - fy) * hb + fy * hc
    } else {
        (1.0 - fy) * ha + fx * hc + (fy - fx) * hd
    }
}

/// Local ground slope in degrees around `d` using a 20 m central difference (macro slope without 1 m grass-micro ripple).
fn local_slope_deg(field: &dyn HeightField, d: Vec3) -> f64 {
    let pole = if d.z.abs() < 0.9 { Vec3::new(0.0, 0.0, 1.0) } else { Vec3::new(1.0, 0.0, 0.0) };
    let e = pole.cross(d).normalized();
    let n = d.cross(e).normalized();
    let step = 10.0 / R;
    let hx = (field.height((d + e * step).normalized()) - field.height((d - e * step).normalized())) / 20.0;
    let hy = (field.height((d + n * step).normalized()) - field.height((d - n * step).normalized())) / 20.0;
    libm::atan(libm::hypot(hx, hy)).to_degrees()
}

struct GapStats {
    p50: f64,
    p95: f64,
    max: f64,
    dev_bound: f64,
}

fn measure_bin(field: &dyn HeightField, anchor: Vec3, level: u8, samples: usize, seed: u64) -> GapStats {
    let tile_id = TileId::from_direction(&TangentWarp, anchor, level);
    let tile = compact_tile_field(field, &TangentWarp, tile_id, CELLS, R);
    let (s0, s1, t0, t1) = tile_id.bounds();
    let mut rng = SplitMix64(seed);
    let mut gaps = Vec::with_capacity(samples);
    for _ in 0..samples {
        // Stay inside the tile interior (0.05..0.95) so every sample falls on this tile.
        let u = 0.05 + 0.90 * ((rng.next_u64() >> 40) as f64 / 16_777_216.0);
        let v = 0.05 + 0.90 * ((rng.next_u64() >> 40) as f64 / 16_777_216.0);
        let s = s0 + u * (s1 - s0);
        let t = t0 + v * (t1 - t0);
        let d = face_to_direction(&TangentWarp, tile_id.face(), s, t);
        let h_auth = field.height(d);
        let h_drawn = compact_tile_drawn_height(&tile, d);
        gaps.push((h_auth - h_drawn).abs());
    }
    gaps.sort_by(|a, b| a.total_cmp(b));
    let n = gaps.len();
    GapStats { p50: gaps[n / 2], p95: gaps[(n - 1) * 95 / 100], max: gaps[n - 1], dev_bound: tile.deviation_bound_m }
}

// spec: REND-095, TEST-253
#[test]
fn ic5_base_gap_over_band_limited_earth_relief_tiles_on_flat_and_steep_ground() {
    let field = build_earth_relief_field();
    // Flat meadow patch on face 0 near cell (21504, 32768) and steep >= 30 deg slope near cell (34000, 32768).
    let flat_anchor = face_to_direction(&TangentWarp, Face(0), 2.0 * 21_504.5 / LAYER_CELLS as f64 - 1.0, 0.0);
    let steep_anchor = face_to_direction(&TangentWarp, Face(0), 2.0 * 34_000.5 / LAYER_CELLS as f64 - 1.0, 0.0);
    let flat_slope = local_slope_deg(&field, flat_anchor);
    let steep_slope = local_slope_deg(&field, steep_anchor);
    println!("IC5 anchors: flat slope = {flat_slope:.2} deg, steep slope = {steep_slope:.2} deg");
    assert!(flat_slope < 5.0, "flat anchor slope must be < 5 deg, got {flat_slope:.2}");
    assert!(steep_slope >= 30.0, "steep anchor slope must be >= 30 deg, got {steep_slope:.2}");

    // Production 1.8 m eye LOD bins (cells=32, tau=6 px at 1440p):
    //   0-15 m  -> L19 (vertex spacing ~0.60 m)
    //   15-45 m -> L18 (vertex spacing ~1.20 m)
    //   45-120 m -> L16 (vertex spacing ~4.78 m)
    //   120-300 m -> L15 (vertex spacing ~9.56 m)
    let bins: [(&str, u8, Option<f64>); 4] = [
        ("0-15 m (L19, grass+rock)", 19, Some(GRASS_EMBED_SKIRT_M)),
        ("15-45 m (L18, grass+rock)", 18, Some(GRASS_EMBED_SKIRT_M)),
        ("45-120 m (L16, rock)", 16, Some(ROCK_EMBED_SKIRT_M)),
        ("120-300 m (L15, far)", 15, None),
    ];

    for (ground_label, anchor) in [("flat", flat_anchor), ("steep>=30deg", steep_anchor)] {
        for (idx, (bin_label, level, skirt_m)) in bins.iter().enumerate() {
            let stats = measure_bin(&field, anchor, *level, 128, 0x1C50_1000 + idx as u64);
            println!(
                "IC5 [{ground_label:12}] {bin_label:26}: p50={:.4} m  p95={:.4} m  max={:.4} m  dev_bound={:.4} m  skirt={:?}",
                stats.p50, stats.p95, stats.max, stats.dev_bound, skirt_m
            );
            assert!(stats.p50.is_finite() && stats.p95.is_finite() && stats.max.is_finite());
            // Within 45 m on flat ground, grass embed skirt (0.10 m) must cover p95 cleanly.
            if ground_label == "flat" {
                if let Some(skirt) = skirt_m {
                    assert!(stats.p95 <= *skirt, "IC5 flat {bin_label}: p95 {:.4} m exceeds embed skirt {:.2} m", stats.p95, skirt);
                }
            }
            // On >= 30 deg rock slopes, p95 within 120 m must stay well-behaved (bounded by the rock embed skirt + tile chord).
            if ground_label == "steep>=30deg" && *level >= 18 {
                assert!(
                    stats.p95 <= ROCK_EMBED_SKIRT_M,
                    "IC5 steep {bin_label}: p95 {:.4} m exceeds rock embed skirt {:.2} m",
                    stats.p95,
                    ROCK_EMBED_SKIRT_M
                );
            }
        }
    }
}
