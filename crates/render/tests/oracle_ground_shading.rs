//! Tier B: the ground shading's functions run from compute entries of the product module (REND-074, TEST-214): `material_weights`, `tile_drivers` and `tile_channels` of the terrain
//! shader against their f64 twins (`MaterialParams::weights`, `drivers::tile_drivers_at` and the channel decode of GEN-126). Class: presentation data (ADR 0035).
//!
//! Declared bounds (set before the cases; they follow from the arithmetic, not from a measured result; CON-31: a failure is a finding, never a looser bound):
//! - the six material weights: |GPU - twin| <= 1e-5 absolute per weight over the same f32 words (a response is `s s (3 - 2 s)` of an f32 quotient, each factor within 4e-7 of the f64
//!   value, at most 10 factors multiply (about 4e-6) and the sum divides (up to about 8e-6 in all, so 1e-5 covers the worst case by a small margin); the sum of the weights is 1 within 1e-5, or every weight
//!   is exactly 0 where no material is on. No case is excluded: a product that underflows in f32 where the twin's does not is a fault of the shader, and the test reports it;
//! - a driver or channel read: |GPU - twin| <= 1e-6 of the channel's full scale (soil 8 m, moisture and insolation 1, fill and erosion 64 m): a few f32 ulps of the decode, the squares and
//!   the bilinear mixes; one step of a linear code (moisture, insolation) is 4e-3 of the full scale and one step of a square-root code (soil, fill, erosion) is (2c + 1) / 255^2, at least 1.5e-5 at code 0: a wrong code or a missed bit is over 15 times the bound. At a texel's centre the read is the decode of its code.
//! - one octave of the ground detail (`gd_octave`, REND-076, against `look::detail::octave`), in two domains of the tile-local offset `d` in lattice units (`|local| 32 / 2^shift`, the cells of the octave): the shader's
//!   position is an f32 sum of a remainder, a fraction and the scaled offset, so each lattice coordinate is off by at most half an ulp of its magnitude, and the turned lattice of the even salts forms `q.x - q.y` in f32
//!   (one more half ulp of up to twice the magnitude): per uv coordinate 2 x ulp(d)/2 + ulp(2 d)/2. Near, `d <= 32`: 7.6e-6; the value, whose slope is at most 3 per uv coordinate, is off by at most 4.6e-5: bound 1e-4;
//!   the gradient, whose slope is at most 12 and 9, by at most 2.3e-4: bound 5e-4. Far, `d <= 256` (8 m at shift 0): 6e-5, value at most 3.6e-4: bound 5e-4; gradient at most 1.8e-3: bound 3e-3. The hash is integer
//!   arithmetic and agrees exactly. Cases whose fade is within 1e-4 of the skip threshold are not compared (the two precisions decide there); an octave past the threshold is exactly 0 on both.
//! - the endpoint views' colours (`endpoint_colour`, REND-075, against `look::shading::endpoint_view_colour`): the dominant material's colour within 1e-7 (the palette is f32 constants, each rounded by at most 2.4e-8, and the
//!   choice is a comparison of the same f32 numbers); the shading normal within 1e-6 (`normalize` is `x / length` with a length from an inverse square root of a relative error of at most 2^-21 = 4.8e-7: at most 2.4e-7 on
//!   a component of the normal, halved by the `n / 2 + 1 / 2`, plus the roundings of the product and the sum: under 5e-7, doubled for margin); the footprint within 5e-7 (the unclamped scale has `|log2| <= 10`; a `log2` of
//!   3 ulp is at most 2.9e-6 there, over the span of 19.93 and times the colour span of at most 0.9: 1.3e-7; the shader's two constants differ from the exact ones by 2.8e-7 and 4e-7 over 19.93: 1.3e-8; the mix rounds
//!   by 1e-7).
//! - the level-stable normal (`blend_normal_at`, REND-078, against `look::shading::slot_normal`) within 4e-6 per component, over the same slot words. The tile coordinates scaled by `CELLS` and `CELLS / 2` (powers of two) are exact in f32, so
//!   the cell and the weights are exact and agree with the f64 twin at every position, edges included. What remains is the chain of roundings, each `normalize` being `x / length(x)` with a `length` built on an inverse square root of
//!   at most 2 ulp: up to about 6 ulp (7e-7 relative) on a component of a unit vector, and amplified by `1 / |v|` of the vector it normalises. The octahedral decode ends in a `normalize` (7e-7 over the fold's three operations,
//!   3e-7); the bilinear `mix`es of four decoded normals (three mixes of at most 2 operations at 6e-8: 4e-7 on the mixed vector, `|v| >= 0.5` for heightfield normals within 60 degrees of each other, so 8e-7 after the next
//!   `normalize`, which adds 7e-7); the blend between own and parent (one mix, 3e-7 on the mixed vector, and a `normalize`, 7e-7, amplified by 1 / `|mix|` up to 2 where the two normals are within 120 degrees): the sum along the chain
//!   (decode 1e-6, bilinear 1.5e-6, blend 1e-6) is about 3.5e-6 worst case, which gives the bound of 4e-6. The measured worst (1.4e-7 on the software adapter) is far under it, as the roundings rarely align. Not within the bound's reach: a
//!   mix of nearly opposite normals (`|mix|` near 0), which no heightfield has (every tile normal has a positive dot with the local up). The cases include exact cell edges and the four edges of the tile (u, v in {0, 1, k / cells, k / half}) at the
//!   morph factors 0, 0.5 and 1, and slots with crafted words, own and parent normals 110 degrees apart, at 0.5.
//!
//! The functions are the shader's own: the terrain module is compiled with extra compute entries that call them (`planet_render::ground_probe`).

use planet_frame::look::detail;
use planet_frame::look::materials::{MaterialParams, INPUTS, MATERIALS};
use planet_frame::look::shading::{endpoint_view_colour, slot_normal, ShadeView};
use planet_generators::drivers::{
    decode_depth, pack_channel_word, pack_driver_word, tile_drivers_at, unpack_channel_word, DriverParams, DRIVER_TEXELS,
};
use planet_render::ground_probe::{
    probe_blend_normal, probe_detail_octave, probe_endpoint_colour, probe_look_material_weights, probe_tile_reads, EndpointCase, OctaveCase,
};
use planet_render::{AdapterPolicy, GpuContext};

const WEIGHT_BOUND: f64 = 1e-5;
const READ_BOUND: f64 = 1e-6;

fn rng(seed: u64) -> impl FnMut() -> f64 {
    let mut state = seed;
    move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// The range of each input of the weight function, in the order of `Input`: slope cosine, height, temperature, precipitation, surface type, soil depth, moisture, insolation, fill depth, erosion depth.
const RANGES: [[f64; 2]; INPUTS] =
    [[0.0, 1.0], [-100.0, 6000.0], [-30.0, 40.0], [0.0, 3000.0], [0.0, 5.0], [0.0, 8.0], [0.0, 1.0], [0.0, 1.0], [0.0, 64.0], [0.0, 64.0]];

/// A table with every material on and a curve on every input, rising for some, falling for others and absent (`lo == hi`) for a few, from a seed.
fn busy_table(seed: u64) -> MaterialParams {
    let mut next = rng(seed);
    let mut curves = [[[0.0; 2]; INPUTS]; MATERIALS];
    for (m, per_material) in curves.iter_mut().enumerate() {
        for (k, pair) in per_material.iter_mut().enumerate() {
            let [lo, hi] = RANGES[k];
            let at = |u: f64| lo + (hi - lo) * u;
            let (a, b) = (at(next() * 0.5), at(0.5 + next() * 0.5));
            *pair = match (m + k) % 4 {
                0 => [a, b],
                1 => [b, a],
                2 => [at(0.5), at(0.5)],
                _ => [a, at(0.5 + next() * 0.5)],
            };
        }
    }
    MaterialParams { curves }
}

fn unit_inputs(next: &mut impl FnMut() -> f64) -> [f32; INPUTS] {
    let mut v = [0f32; INPUTS];
    for (k, x) in v.iter_mut().enumerate() {
        let [lo, hi] = RANGES[k];
        *x = (lo + (hi - lo) * next()) as f32;
    }
    v
}

fn check_weights(ctx: &GpuContext, label: &str, table: &MaterialParams, cases: &[[f32; INPUTS]]) {
    let words = table.to_words();
    let seen = table.as_f32();
    let got = probe_look_material_weights(ctx, &words, cases);
    let (mut checked, mut worst, mut lit) = (0, 0f64, 0);
    for (case, g) in cases.iter().zip(&got) {
        let inputs: [f64; INPUTS] = case.map(f64::from);
        checked += 1;
        let want = seen.weights(&inputs);
        for m in 0..MATERIALS {
            let delta = (f64::from(g[m]) - want[m]).abs();
            worst = worst.max(delta);
            lit += usize::from(want[m] > 0.05);
            assert!(
                delta <= WEIGHT_BOUND,
                "{label}: material {m} weight {} (GPU) vs {} (twin): delta {delta:e} over {WEIGHT_BOUND:e}; inputs {case:?}",
                g[m],
                want[m]
            );
        }
        let sum: f64 = g.iter().map(|&v| f64::from(v)).sum();
        assert!(
            sum == 0.0 || (sum - 1.0).abs() <= WEIGHT_BOUND,
            "{label}: the weights sum to {sum} (neither 0 nor 1 within {WEIGHT_BOUND:e}); inputs {case:?}"
        );
    }
    eprintln!(
        "{label}: {checked} of {} cases compared, {lit} weights over 0.05, worst delta {worst:e} (bound {WEIGHT_BOUND:e})",
        cases.len()
    );
    assert!(lit > 0, "{label}: no weight is over 0.05 anywhere: the cases say nothing");
    assert!(
        checked * 10 >= cases.len() * 8,
        "{label}: only {checked} of {} cases are in the domain: the case set is too thin to say anything",
        cases.len()
    );
}

// spec: REND-074, TEST-214
#[test]
fn the_material_weights_match_the_f64_twin_within_their_declared_bound() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let mut next = rng(2024);
    let random: Vec<[f32; INPUTS]> = (0..2000).map(|_| unit_inputs(&mut next)).collect();
    // The default table (three materials, two inputs each) and busy tables: every material on, a curve on most inputs.
    check_weights(&ctx, "earth", &MaterialParams::EARTH, &random);
    for seed in [1, 2, 3, 4, 5] {
        check_weights(&ctx, &format!("busy table {seed}"), &busy_table(seed), &random);
    }
}

// spec: REND-074, TEST-214
#[test]
fn the_material_weights_match_the_twin_on_the_curve_ends_and_where_no_material_is_on() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let table = MaterialParams::EARTH;
    // Every input of the default table's curves at its `lo`, its `hi` and a hair either side; the other inputs at the middle of their ranges.
    let mut cases: Vec<[f32; INPUTS]> = Vec::new();
    let middle: [f32; INPUTS] = std::array::from_fn(|k| (0.5 * (RANGES[k][0] + RANGES[k][1])) as f32);
    for m in 0..MATERIALS {
        for k in 0..INPUTS {
            let [lo, hi] = table.curves[m][k];
            if lo == hi {
                continue;
            }
            for x in [lo, hi, lo + 1e-4 * (hi - lo), hi - 1e-4 * (hi - lo), 0.5 * (lo + hi)] {
                let mut c = middle;
                c[k] = x as f32;
                cases.push(c);
            }
        }
    }
    check_weights(&ctx, "curve ends", &table, &cases);
    // No material on: a table with every pair equal weighs nothing, anywhere.
    let off = MaterialParams { curves: [[[0.0; 2]; INPUTS]; MATERIALS] };
    let got = probe_look_material_weights(&ctx, &off.to_words(), &cases);
    assert!(got.iter().all(|w| w.iter().all(|&v| v == 0.0)), "a table with no interval weighs nothing: every weight is exactly 0");
}

/// One slot's driver and channel words from `code`: every channel of every texel gets a code, so that over four slots all 256 codes of each channel appear.
fn slot(base: usize) -> ([u32; DRIVER_TEXELS], [u32; DRIVER_TEXELS]) {
    let mut drivers = [0u32; DRIVER_TEXELS];
    let mut channels = [0u32; DRIVER_TEXELS];
    for i in 0..DRIVER_TEXELS {
        let c = (base + i) % 256;
        drivers[i] = pack_driver_word([c as u8, ((c * 7 + 3) % 256) as u8, ((c * 13 + 5) % 256) as u8], ((c * 29 + 1) % 256) as u8);
        channels[i] = pack_channel_word(c as u8, ((c * 11 + 7) % 256) as u8);
    }
    (drivers, channels)
}

/// The twin of the shader's two reads at `(u, v)`: `tile_drivers_at` at weight 1, and the bilinear mix of the decoded channel codes.
fn twin(drivers: &[u32; DRIVER_TEXELS], channels: &[u32; DRIVER_TEXELS], u: f64, v: f64) -> ([f64; 3], [f64; 2]) {
    let d = tile_drivers_at(drivers, u, v, 1.0, &DriverParams::default());
    let (x, y) = (u.clamp(0.0, 1.0) * 8.0, v.clamp(0.0, 1.0) * 8.0);
    let (a, b) = ((x as usize).min(7), (y as usize).min(7));
    let (wx, wy) = (x - a as f64, y - b as f64);
    let texel = |i: usize| {
        let c = unpack_channel_word(channels[i]);
        [decode_depth(c[0]), decode_depth(c[1])]
    };
    let (t00, t10, t01, t11) = (texel(b * 9 + a), texel(b * 9 + a + 1), texel((b + 1) * 9 + a), texel((b + 1) * 9 + a + 1));
    let ch: Vec<f64> =
        (0..2).map(|k| (t00[k] * (1.0 - wx) + t10[k] * wx) * (1.0 - wy) + (t01[k] * (1.0 - wx) + t11[k] * wx) * wy).collect();
    (d, [ch[0], ch[1]])
}

fn check_reads(
    label: &str,
    drivers: &[u32; DRIVER_TEXELS],
    channels: &[u32; DRIVER_TEXELS],
    positions: &[[f32; 2]],
    got: &[([f32; 3], [f32; 2])],
) {
    // Full scales: soil 8 m, moisture 1, insolation 1; fill and erosion 64 m.
    let scale_d = [8.0, 1.0, 1.0];
    let scale_c = [64.0, 64.0];
    let mut worst = 0f64;
    let mut seen = 0f64;
    for (p, g) in positions.iter().zip(got) {
        let (d, c) = twin(drivers, channels, f64::from(p[0]), f64::from(p[1]));
        for k in 0..3 {
            let delta = (f64::from(g.0[k]) - d[k]).abs();
            worst = worst.max(delta / scale_d[k]);
            seen = seen.max(d[k] / scale_d[k]);
            assert!(
                delta <= READ_BOUND * scale_d[k],
                "{label}: driver {k} at ({}, {}): {} (GPU) vs {} (twin), delta {delta:e} over {:e}",
                p[0],
                p[1],
                g.0[k],
                d[k],
                READ_BOUND * scale_d[k]
            );
        }
        for k in 0..2 {
            let delta = (f64::from(g.1[k]) - c[k]).abs();
            worst = worst.max(delta / scale_c[k]);
            seen = seen.max(c[k] / scale_c[k]);
            assert!(
                delta <= READ_BOUND * scale_c[k],
                "{label}: channel {k} at ({}, {}): {} (GPU) vs {} (twin), delta {delta:e} over {:e}",
                p[0],
                p[1],
                g.1[k],
                c[k],
                READ_BOUND * scale_c[k]
            );
        }
    }
    eprintln!(
        "{label}: {} positions, worst delta {worst:e} of full scale (bound {READ_BOUND:e}), largest value {seen:.3} of full scale",
        positions.len()
    );
    assert!(seen > 0.1, "{label}: every value read is under a tenth of its full scale: the cases say nothing");
}

// spec: REND-074, TEST-214
#[test]
fn the_driver_and_channel_reads_decode_every_code_at_the_texel_centres() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    // The 81 texel centres: the read is the decode of the texel's own code (weights 0 and 1), and four slots cover all 256 codes of each channel.
    let centres: Vec<[f32; 2]> = (0..DRIVER_TEXELS).map(|i| [(i % 9) as f32 / 8.0, (i / 9) as f32 / 8.0]).collect();
    for base in [0, 81, 162, 243] {
        let (drivers, channels) = slot(base);
        let got = probe_tile_reads(&ctx, &drivers, &channels, &centres);
        check_reads(&format!("slot from code {base}"), &drivers, &channels, &centres, &got);
    }
}

// spec: REND-074, TEST-214
#[test]
fn the_driver_and_channel_reads_interpolate_like_the_twin_between_the_texels() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let mut next = rng(99);
    let mut drivers = [0u32; DRIVER_TEXELS];
    let mut channels = [0u32; DRIVER_TEXELS];
    for i in 0..DRIVER_TEXELS {
        drivers[i] = (next() * 4294967296.0) as u32;
        channels[i] = pack_channel_word((next() * 256.0) as u8, (next() * 256.0) as u8);
    }
    let mut positions: Vec<[f32; 2]> = (0..300).map(|_| [next() as f32, next() as f32]).collect();
    // The border, the corners and the half-way points of a cell, where the cell index changes.
    positions.extend([[0.0, 0.0], [1.0, 1.0], [0.0, 1.0], [1.0, 0.0], [0.5, 0.5], [0.125, 0.875], [1.0, 0.5], [0.999999, 0.999999]]);
    let got = probe_tile_reads(&ctx, &drivers, &channels, &positions);
    check_reads("random block", &drivers, &channels, &positions, &got);
}

/// The bounds of a domain: the value and the gradient.
#[derive(Clone, Copy)]
struct Bounds {
    value: f64,
    gradient: f64,
}
/// Offsets up to 32 lattice units.
const NEAR: Bounds = Bounds { value: 1e-4, gradient: 5e-4 };
/// Offsets up to 256 lattice units (8 m at shift 0).
const FAR: Bounds = Bounds { value: 5e-4, gradient: 3e-3 };

/// The twin of one case over the same f32 words.
fn octave_twin(c: &OctaveCase) -> [f64; 4] {
    detail::octave(c.cell, c.frac.map(f64::from), c.local.map(f64::from), f64::from(c.foot), c.shift, c.k, c.ax.map(f64::from))
}

/// Whether the case's fade is within 1e-4 of the skip threshold (the domain of the header excludes it).
fn near_the_threshold(c: &OctaveCase) -> bool {
    let inv = 32.0 / f64::from(1u32 << c.shift);
    let x = f64::from(c.foot) * inv * if c.k & 1 == 0 { core::f64::consts::SQRT_2 } else { 1.0 };
    (x - 0.25).abs() < 1e-4
}

fn check_octaves(ctx: &GpuContext, label: &str, cases: &[OctaveCase], bounds: Bounds) {
    let (value_bound, gradient_bound) = (bounds.value, bounds.gradient);
    let got = probe_detail_octave(ctx, cases);
    let (mut worst_value, mut worst_gradient, mut nonzero) = (0f64, 0f64, 0);
    for (c, g) in cases.iter().zip(&got) {
        if near_the_threshold(c) {
            continue;
        }
        let want = octave_twin(c);
        if want == [0.0; 4] {
            assert!(g.iter().all(|&v| v == 0.0), "{label}: an octave past its footprint threshold is not exactly 0: {g:?} for {c:?}");
            continue;
        }
        nonzero += 1;
        for i in 0..3 {
            let delta = (f64::from(g[i]) - want[i]).abs();
            worst_gradient = worst_gradient.max(delta);
            assert!(
                delta <= gradient_bound,
                "{label}: gradient {i} {} (GPU) vs {} (twin), delta {delta:e} over {gradient_bound:e}; {c:?}",
                g[i],
                want[i]
            );
        }
        let delta = (f64::from(g[3]) - want[3]).abs();
        worst_value = worst_value.max(delta);
        assert!(delta <= value_bound, "{label}: value {} (GPU) vs {} (twin), delta {delta:e} over {value_bound:e}; {c:?}", g[3], want[3]);
    }
    eprintln!("{label}: {} cases, {nonzero} not skipped, worst value delta {worst_value:e} (bound {value_bound:e}), worst gradient delta {worst_gradient:e} (bound {gradient_bound:e})", cases.len());
    assert!(
        nonzero * 2 >= cases.len(),
        "{label}: only {nonzero} of {} cases are compared (the others are skipped octaves): the case set says little",
        cases.len()
    );
}

// spec: REND-076, TEST-217
#[test]
fn one_octave_of_the_ground_detail_matches_its_f64_twin_within_its_declared_bounds() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    // near: the offset within 32 lattice units of the octave (`2^shift` m); far: within 8 m
    for (label, bounds, near, seed) in [("near octaves", NEAR, true, 515u64), ("far octaves", FAR, false, 516u64)] {
        let mut next = rng(seed);
        let cases: Vec<OctaveCase> = (0..3000)
            .map(|_| {
                let shift = [0u32, 3, 6, 8, 9, 10, 11][(next() * 7.0) as usize];
                let cell_m = f64::from(1u32 << shift) / 32.0;
                let reach = if near { 32.0 / (32.0 / f64::from(1u32 << shift)) } else { 8.0 };
                let hot = (next() * 3.0) as usize;
                let mut ax = [0.0f32; 3];
                if next() < 0.7 {
                    ax[hot] = 1.0;
                } else {
                    let w = next() as f32;
                    ax[hot] = w;
                    ax[(hot + 1) % 3] = 1.0 - w;
                }
                OctaveCase {
                    cell: [(next() * 4e6 - 2e6) as i32, (next() * 4e6 - 2e6) as i32, (next() * 4e6 - 2e6) as i32],
                    frac: [next() as f32, next() as f32, next() as f32],
                    local: [
                        ((next() * 2.0 - 1.0) * reach) as f32,
                        ((next() * 2.0 - 1.0) * reach) as f32,
                        ((next() * 2.0 - 1.0) * reach) as f32,
                    ],
                    ax,
                    // a footprint from nothing to 0.3 of the octave's cell
                    foot: (0.3 * cell_m * next()) as f32,
                    shift,
                    k: (next() * 6.0) as u32,
                }
            })
            .collect();
        check_octaves(&ctx, label, &cases, bounds);
    }
}

// spec: REND-076, TEST-217
#[test]
fn the_octave_fades_with_the_footprint_like_the_twin_and_is_zero_beyond_it() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let mut cases = Vec::new();
    for shift in [0u32, 6] {
        for k in [0u32, 1] {
            let cell_m = f64::from(1u32 << shift) / 32.0;
            for i in 0..=300 {
                cases.push(OctaveCase {
                    cell: [123_456, -98_765, 4_321],
                    frac: [0.31, 0.62, 0.93],
                    local: [1.25, -2.5, 0.75],
                    ax: [0.0, 1.0, 0.0],
                    foot: (0.30 * cell_m * f64::from(i) / 300.0) as f32,
                    shift,
                    k,
                });
            }
        }
    }
    check_octaves(&ctx, "footprint sweep", &cases, FAR);
}

// spec: REND-075, TEST-216
#[test]
fn the_endpoint_views_colour_like_their_f64_twin_within_their_declared_bounds() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let mut next = rng(75);
    let mut cases: Vec<EndpointCase> = Vec::new();
    for _ in 0..1500 {
        // weights: random, with ties and zeros in a third of the cases
        let mut weights: [f32; 6] = std::array::from_fn(|_| next() as f32);
        match (next() * 3.0) as u32 {
            0 => {
                let k = (next() * 6.0) as usize;
                let j = (next() * 6.0) as usize;
                weights[j] = weights[k];
            }
            1 => weights = weights.map(|w| if w < 0.4 { 0.0 } else { w }),
            _ => {}
        }
        if next() < 0.05 {
            weights = [0.0; 6];
        }
        let v = [next() * 2.0 - 1.0, next() * 2.0 - 1.0, next() * 2.0 - 1.0];
        let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-3);
        // normals of length 0.5 to 2: the view normalises
        let scale = (0.5 + 1.5 * next()) / len;
        cases.push(EndpointCase {
            view: 11 + (next() * 3.0) as u32,
            weights,
            normal: [(v[0] * scale) as f32, (v[1] * scale) as f32, (v[2] * scale) as f32],
            // a footprint from 1 um to 10 km, log-uniform, with the clamps of the scale in reach
            footprint_m: libm::pow(10.0, -6.0 + 10.0 * next()) as f32,
        });
    }
    // ties for the dominant material: all six equal (the first wins), the top two equal in the middle and at the end, a tie below the maximum, one weight alone
    for weights in [
        [0.3; 6],
        [0.1, 0.6, 0.2, 0.6, 0.1, 0.0],
        [0.1, 0.1, 0.1, 0.1, 0.7, 0.7],
        [0.5, 0.2, 0.2, 0.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, 0.0, 0.0, 0.01],
    ] {
        cases.push(EndpointCase { view: 11, weights, normal: [0.0, 0.0, 1.0], footprint_m: 1.0 });
    }
    // the ends of the footprint scale and a zero footprint
    for f in [0.0f32, 1e-12, 1e-3, 1.0, 1e3, 1e6] {
        cases.push(EndpointCase { view: 13, weights: [0.0; 6], normal: [0.0, 0.0, 1.0], footprint_m: f });
    }
    let got = probe_endpoint_colour(&ctx, &cases);
    let (mut worst_m, mut worst_n, mut worst_f) = (0f64, 0f64, 0f64);
    for (c, g) in cases.iter().zip(&got) {
        let view = [ShadeView::Material, ShadeView::ShadingNormal, ShadeView::Footprint][(c.view - 11) as usize];
        let want = endpoint_view_colour(view, c.weights.map(f64::from), c.normal.map(f64::from), f64::from(c.footprint_m));
        let delta = (0..3).map(|k| (f64::from(g[k]) - want[k]).abs()).fold(0.0, f64::max);
        let bound = [1e-7, 1e-6, 5e-7][(c.view - 11) as usize];
        match view {
            ShadeView::Material => worst_m = worst_m.max(delta),
            ShadeView::ShadingNormal => worst_n = worst_n.max(delta),
            _ => worst_f = worst_f.max(delta),
        }
        assert!(delta <= bound, "{view:?}: {g:?} (GPU) vs {want:?} (twin), delta {delta:e} over {bound:e}; {c:?}");
    }
    eprintln!("endpoint views: worst delta material {worst_m:e} (1e-7), normal {worst_n:e} (1e-6), footprint {worst_f:e} (5e-7)");
}

// spec: REND-078, TEST-219
#[test]
fn the_level_stable_normal_blends_like_its_f64_twin_within_its_declared_bound() {
    use planet_core::cube::TangentWarp;
    use planet_core::{Face, TileId};
    use planet_generators::compact::compact_tile_field;
    use planet_generators::height::Reference;
    const BOUND: f64 = 4e-6;
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let mut next = rng(77);
    let field = Reference(3);
    let id = |f: u8, l: u8, x: u32, y: u32| TileId::new(Face(f), l, x, y).unwrap();
    let mut worst = 0f64;
    for cells in [16u32, 32] {
        // an interior tile, one on a face edge, one at a cube corner and one of the render floor
        for tile in [id(2, 9, 100, 200), id(1, 8, 0, 77), id(0, 8, 255, 255), id(3, 3, 2, 5)] {
            let t = compact_tile_field(&field, &TangentWarp, tile, cells, 6_371_000.0);
            let slot: Vec<u32> = t.slot_data().as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c)).collect();
            let mut cases: Vec<[f32; 3]> = Vec::new();
            for m in [0.0f32, 1.0, 0.1, 0.37, 0.5, 0.62, 0.9, 0.999] {
                for _ in 0..25 {
                    cases.push([next() as f32, next() as f32, m]);
                }
                // the edges of the tile and of the cells of both grids, exactly (the scaled coordinate is exact in f32): u and v from {0, 1, k / cells, k / (cells / 2)}
                let marks: Vec<f32> =
                    [0.0f32, 1.0, 3.0 / cells as f32, 7.0 / cells as f32, 5.0 / (cells / 2) as f32, 1.0 - 1.0 / cells as f32].to_vec();
                for &u in &marks {
                    for &v in &marks {
                        cases.push([u, v, m]);
                    }
                }
            }
            let got = probe_blend_normal(&ctx, cells, &slot, &cases);
            for (c, g) in cases.iter().zip(&got) {
                let want = slot_normal(&slot, cells, [f64::from(c[0]), f64::from(c[1])], f64::from(c[2]));
                let delta = (0..3).map(|k| (f64::from(g[k]) - want[k]).abs()).fold(0.0, f64::max);
                worst = worst.max(delta);
                assert!(
                    delta <= BOUND,
                    "tile {tile:?} cells {cells} at {c:?}: {g:?} (GPU) vs {want:?} (twin), delta {delta:e} over {BOUND:e}"
                );
            }
        }
    }
    // crafted slots: every own texel one normal and every parent texel another about 110 degrees from it, at m of 0.5 (the blend near its worst amplification) and 0.9
    for cells in [16u32, 32] {
        use planet_generators::compact::{oct_encode, pack_normal, slot_bytes, slot_parent_offset, SLOT_TEXEL_OFFSET};
        let words = (slot_bytes(cells) / 4) as usize;
        let mut slot = vec![0u32; words];
        let (own, parent) = (
            pack_normal(oct_encode(planet_core::Vec3::new(0.6, 0.0, 0.8))),
            pack_normal(oct_encode(planet_core::Vec3::new(-0.7, 0.3, 0.64))),
        );
        for k in 0..(cells as usize + 1) * (cells as usize + 1) {
            slot[(SLOT_TEXEL_OFFSET / 4) as usize + 2 * k + 1] = own;
        }
        let from = (slot_parent_offset(cells) / 4) as usize;
        for w in &mut slot[from..] {
            *w = parent;
        }
        let cases: Vec<[f32; 3]> = [0.5f32, 0.9, 0.25].iter().flat_map(|&m| [[0.3, 0.6, m], [0.5, 0.5, m], [1.0, 1.0, m]]).collect();
        let got = probe_blend_normal(&ctx, cells, &slot, &cases);
        for (c, g) in cases.iter().zip(&got) {
            let want = slot_normal(&slot, cells, [f64::from(c[0]), f64::from(c[1])], f64::from(c[2]));
            let delta = (0..3).map(|k| (f64::from(g[k]) - want[k]).abs()).fold(0.0, f64::max);
            worst = worst.max(delta);
            assert!(delta <= BOUND, "crafted slot, cells {cells} at {c:?}: {g:?} (GPU) vs {want:?} (twin), delta {delta:e} over {BOUND:e}");
        }
    }
    eprintln!("level-stable normal: worst component delta {worst:e} (bound {BOUND:e})");
}
