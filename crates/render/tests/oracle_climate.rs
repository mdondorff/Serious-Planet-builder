//! Tier B: the terrain shader's `tile_climate` runs from a compute entry of the product module (GEN-220, TEST-220) against its f64 twin: the bilinear read of the tile's 9 x 9 block of sea-level
//! temperatures T0 and precipitations, less the lapse of the fragment's own height above the datum (`global::lapse_c`; the water level does not enter). Class: presentation data (ADR 0035).
//!
//! Declared bounds (set before the cases; CON-31: a failure is a finding, never a looser bound):
//! - the temperature: |GPU - twin| <= 0.01 K. The f16 decode is exact; the bilinear mix is f32 over values of at most 100 (two mixes of three roundings, about 1e-5 at worst); the lapse is one f32 product
//!   of a constant within 4e-8 relative of the exact one and a height of at most 9,000 m (58.5 K x 1e-7 = 6e-6): about 2e-5 in all, 500 times under the bound, and the bound is the lead's;
//! - the precipitation: |GPU - twin| <= 0.01 mm over the range of 0 to 4,500 mm (f32 mixes: at most 1e-3); at a texel's centre (weights 0 and 1) the read is the decode of the texel exactly.
//!
//! The function is the shader's own (`planet_render::ground_probe::probe_tile_climate`).

use planet_generators::climate::{f16_from_f32, f16_to_f32};
use planet_generators::global::lapse_c;
use planet_render::ground_probe::probe_tile_climate;
use planet_render::{AdapterPolicy, GpuContext};

const TEMPERATURE_BOUND_K: f64 = 0.01;
const PRECIPITATION_BOUND_MM: f64 = 0.01;

fn rng(seed: u64) -> impl FnMut() -> f64 {
    let mut state = seed;
    move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// A random block: the temperature of each texel in -40 to 40 degrees, the precipitation in 0 to 4,500 mm, both as the f16 words of GEN-021.
fn block(next: &mut impl FnMut() -> f64) -> [u32; 81] {
    std::array::from_fn(|_| {
        let t = f16_from_f32((next() * 80.0 - 40.0) as f32);
        let p = f16_from_f32((next() * 4500.0) as f32);
        u32::from(t) | u32::from(p) << 16
    })
}

/// The twin: the decoded words, mixed in f64, less the lapse.
fn twin(words: &[u32; 81], u: f64, v: f64, h: f64) -> (f64, f64) {
    let (x, y) = (u.clamp(0.0, 1.0) * 8.0, v.clamp(0.0, 1.0) * 8.0);
    let (a, b) = ((x as usize).min(7), (y as usize).min(7));
    let (wx, wy) = (x - a as f64, y - b as f64);
    let at = |i: usize, j: usize| {
        let w = words[j * 9 + i];
        (f64::from(f16_to_f32((w & 0xffff) as u16)), f64::from(f16_to_f32((w >> 16) as u16)))
    };
    let (c00, c10, c01, c11) = (at(a, b), at(a + 1, b), at(a, b + 1), at(a + 1, b + 1));
    let mix = |p: f64, q: f64, r: f64, s: f64| (p * (1.0 - wx) + q * wx) * (1.0 - wy) + (r * (1.0 - wx) + s * wx) * wy;
    (mix(c00.0, c10.0, c01.0, c11.0) - lapse_c(h), mix(c00.1, c10.1, c01.1, c11.1))
}

fn check(label: &str, words: &[u32; 81], cases: &[[f32; 3]], exact_precipitation: bool) {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    // The lapse starts at the datum: the water level in the globals (0, a raised sea, a sunken one) moves no temperature.
    for water_level_m in [0.0f32, 200.0, -150.0] {
        check_at(&ctx, label, words, water_level_m, cases, exact_precipitation);
    }
}

fn check_at(ctx: &GpuContext, label: &str, words: &[u32; 81], water_level_m: f32, cases: &[[f32; 3]], exact_precipitation: bool) {
    let label = &format!("{label} (water level {water_level_m} m)");
    let got = probe_tile_climate(ctx, words, water_level_m, cases);
    assert_eq!(got.len(), cases.len());
    let (mut worst_t, mut worst_p) = (0.0f64, 0.0f64);
    for (c, g) in cases.iter().zip(&got) {
        let (t, p) = twin(words, f64::from(c[0]), f64::from(c[1]), f64::from(c[2]));
        let (dt, dp) = ((f64::from(g[0]) - t).abs(), (f64::from(g[1]) - p).abs());
        assert!(dt <= TEMPERATURE_BOUND_K, "{label}: at (u {}, v {}, h {} m) the shader's temperature {} differs from the twin's {t} by {dt} K (bound {TEMPERATURE_BOUND_K})", c[0], c[1], c[2], g[0]);
        assert!(dp <= PRECIPITATION_BOUND_MM, "{label}: at (u {}, v {}) the shader's precipitation {} differs from the twin's {p} by {dp} mm (bound {PRECIPITATION_BOUND_MM})", c[0], c[1], g[1]);
        if exact_precipitation {
            assert_eq!(f64::from(g[1]), p, "{label}: at a texel's centre the precipitation is the decode of the texel");
        }
        worst_t = worst_t.max(dt);
        worst_p = worst_p.max(dp);
    }
    println!("{label}: {} cases, worst temperature delta {worst_t:.2e} K, worst precipitation delta {worst_p:.2e} mm", cases.len());
}

const HEIGHTS: [f32; 9] = [-100.0, -0.001, 0.0, 0.001, 1.0, 250.0, 1000.0, 4800.0, 9000.0];

// spec: GEN-220, TEST-220
#[test]
fn the_shaders_climate_matches_the_twin_at_the_texel_centres_at_every_height() {
    let mut next = rng(7);
    let words = block(&mut next);
    let mut cases = Vec::new();
    for i in 0..81 {
        for h in HEIGHTS {
            cases.push([(i % 9) as f32 / 8.0, (i / 9) as f32 / 8.0, h]);
        }
    }
    check("texel centres", &words, &cases, true);
}

// spec: GEN-220, TEST-220
#[test]
fn the_shaders_climate_matches_the_twin_between_the_texels_and_at_the_border() {
    let mut next = rng(21);
    let words = block(&mut next);
    let mut cases: Vec<[f32; 3]> = (0..400).map(|_| [next() as f32, next() as f32, (next() * 9100.0 - 100.0) as f32]).collect();
    cases.extend([
        [0.0, 0.0, 300.0],
        [1.0, 1.0, 300.0],
        [0.0, 1.0, 300.0],
        [1.0, 0.0, 300.0],
        [0.5, 0.5, 300.0],
        [0.125, 0.875, 5000.0],
        [0.999999, 0.999999, 9000.0],
    ]);
    check("random positions", &words, &cases, false);
}
