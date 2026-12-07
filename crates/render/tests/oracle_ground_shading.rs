//! Tier B: the ground shading's functions run from compute entries of the product module (REND-074, TEST-214): `material_weights`, `tile_drivers` and `tile_channels` of the terrain
//! shader against their f64 twins (`MaterialParams::weights`, `drivers::tile_drivers_at` and the channel decode of GEN-126). Class: presentation data (ADR 0035).
//!
//! Declared bounds (set before the cases; they follow from the arithmetic, not from a measured result; CON-31: a failure is a finding, never a looser bound):
//! - the six material weights: |GPU - twin| <= 1e-5 absolute per weight over the same f32 words (a response is `s s (3 - 2 s)` of an f32 quotient, each factor within 4e-7 of the f64
//!   value, at most 10 factors multiply and the sum divides); the sum of the weights is 1 within 1e-5, or every weight is exactly 0 where no material is on. Domain: inputs for which the
//!   largest material product is at least 1e-20 (an f32 product under that underflows, the twin does not; a state with no real colour);
//! - a driver or channel read: |GPU - twin| <= 1e-6 of the channel's full scale (soil 8 m, moisture and insolation 1, fill and erosion 64 m): a few f32 ulps of the decode, the squares and
//!   the bilinear mixes; one step of a code is 4e-3 of the full scale, so a wrong code or a missed bit is over 3,000 times the bound. At a texel's centre the read is the decode of its code.
//!
//! The functions are the shader's own: the terrain module is compiled with extra compute entries that call them (`planet_render::ground_probe`).

use planet_frame::look::materials::{MaterialParams, INPUTS, MATERIALS};
use planet_generators::drivers::{
    decode_depth, pack_channel_word, pack_driver_word, tile_drivers_at, unpack_channel_word, DriverParams, DRIVER_TEXELS,
};
use planet_render::ground_probe::{probe_material_weights, probe_tile_reads};
use planet_render::{AdapterPolicy, GpuContext};

const WEIGHT_BOUND: f64 = 1e-5;
const READ_BOUND: f64 = 1e-6;
const UNDERFLOW_DOMAIN: f64 = 1e-20;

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

/// The largest unnormalised material product (the domain test of the header).
fn largest_product(table: &MaterialParams, inputs: &[f64; INPUTS]) -> f64 {
    (0..MATERIALS)
        .filter(|&m| table.is_on(m))
        .map(|m| (0..INPUTS).map(|k| MaterialParams::response(table.curves[m][k], inputs[k])).product::<f64>())
        .fold(0.0, f64::max)
}

fn check_weights(ctx: &GpuContext, label: &str, table: &MaterialParams, cases: &[[f32; INPUTS]]) {
    let words = table.to_words();
    let seen = table.as_f32();
    let got = probe_material_weights(ctx, &words, cases);
    let (mut checked, mut worst, mut lit) = (0, 0f64, 0);
    for (case, g) in cases.iter().zip(&got) {
        let inputs: [f64; INPUTS] = case.map(f64::from);
        if largest_product(&seen, &inputs) < UNDERFLOW_DOMAIN && largest_product(&seen, &inputs) > 0.0 {
            continue;
        }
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
    assert!(lit > 0 || label == "curve ends", "{label}: no weight is over 0.05 anywhere: the cases say nothing");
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
    let got = probe_material_weights(&ctx, &off.to_words(), &cases);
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
