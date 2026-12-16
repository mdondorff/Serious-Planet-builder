//! TEST-232 tier B (S-GroundTex-5 E1, REND-091): the shader's per-layer sums of the function's weights and its blend of the two largest sets, from
//! compute entries, against the CPU twin (`planet_frame::material_sets`) and GEN-221's weights. Written before the WGSL.
//! - the sums: each layer's sum within `n x 1e-4` of the CPU's GEN-221 weights summed by layer, `n` the layer's slot count (REND-080's weight bound);
//!   the loop's and the generated form;
//! - the blend on the GPU's own sums: each layer's weight against the twin in f64 on the same sums, within 1e-6;
//! - the blend against the CPU: each layer's weight, by layer, within `12 dS / (D + 0.02)` (TEST-232's derivation);
//! - the continuity: along the twin's paths through the 2-3 and 1-2 crossings and a three-way tie, each layer's weight moves by at most
//!   `12 ds / (D_min + 0.02) + 1e-6` between neighbouring steps.
#![allow(clippy::needless_range_loop)]
// the per-layer loops index several arrays of the same layer
use planet_frame::material_sets::{layer_sums, ranks, set_blend, MAX_LAYERS};
use planet_frame::surface_material::{SetConstants, SurfaceMaterialTable};
use planet_generators::surface_material::material_weights;
use planet_render::ground_probe::{probe_sm_blend, probe_sm_sets};
use planet_render::{AdapterPolicy, GpuContext};

fn rng(seed: u64) -> impl FnMut() -> f64 {
    let mut x = seed;
    move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn ctx() -> GpuContext {
    GpuContext::new(AdapterPolicy::from_env()).expect("adapter")
}

/// The Earth preset's slots (rock, scree, soil, grass, sand, shore, seabed, wet, snow, forest) on five layers as LOOK-016's default: rock 0, scree 1, snow 2,
/// grass and forest 3 (forest's set is Grass004, WDEF-021 version 4), soil, sand and wet ground 4; shore and seabed without a set.
const EARTH_LAYERS: [Option<usize>; 10] = [Some(0), Some(1), Some(4), Some(3), Some(4), None, None, Some(4), Some(2), Some(3)];

fn sets() -> Vec<SetConstants> {
    [90, 60, 90, 45, 60]
        .iter()
        .enumerate()
        .map(|(k, &p)| SetConstants {
            mean_luminance: 0.1 + 0.05 * k as f32,
            mean_roughness: 0.5,
            period_u: p,
            bedded: k == 0,
            mean_height: 0.5,
            far_g: 0.75,
        })
        .collect()
}

fn random_vector(next: &mut impl FnMut() -> f64) -> [f32; 11] {
    // slope_cos, height_m, liquid_depth_m, temperature_c, precipitation_mm, soil_depth_m, moisture, insolation, fill, erosion, breakup
    let lo = [0.5, -20.0, 0.0, -10.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    // precipitation to 2,400 mm: past the preset's grass-to-forest ramp (1,000 to 2,200 mm, WDEF-021 version 4), so every substrate's response is drawn
    let hi = [1.0, 40.0, 1.5, 10.0, 2400.0, 3.0, 1.0, 1.0, 5.0, 5.0, 1.0];
    std::array::from_fn(|i| (lo[i] + (hi[i] - lo[i]) * next()) as f32)
}

fn slot_counts() -> [usize; MAX_LAYERS] {
    let mut n = [0; MAX_LAYERS];
    for l in EARTH_LAYERS.into_iter().flatten() {
        n[l] += 1;
    }
    n
}

// spec: REND-091, TEST-232
#[test]
fn the_shaders_layer_sums_are_gen_221s_weights_summed_by_layer() {
    let ctx = ctx();
    let table = SurfaceMaterialTable::earth();
    let app = vec![[0.3f32, 0.3, 0.3, 0.6]; table.materials.len()];
    let slots: Vec<(f32, f32, Option<usize>)> = EARTH_LAYERS.iter().map(|&l| (0.04, 0.0, l)).collect();
    let mut next = rng(0x005e_ede1);
    let rules: Vec<Option<usize>> = std::iter::once(None).chain(table.rules.keys().map(|k| Some(*k))).collect();
    let cases: Vec<([f32; 11], Option<usize>)> = (0..2000).map(|k| (random_vector(&mut next), rules[k % rules.len()])).collect();
    let n = slot_counts();
    for generated in [false, true] {
        let got = probe_sm_sets(&ctx, &table, &app, &slots, &sets(), &cases, generated).expect("a table the GPU holds");
        let mut worst = 0.0f64;
        for ((v, rule), g) in cases.iter().zip(&got) {
            let w = material_weights(&table, &v.map(f64::from), *rule);
            // GEN-221's weights by material id, into the table's slot order
            let mut by_slot = vec![0.0; table.materials.len()];
            for (id, x) in &w {
                by_slot[table.materials.iter().position(|(m, _)| m == id).expect("a material of the table")] += x;
            }
            let want = layer_sums(&by_slot, &EARTH_LAYERS, 5).unwrap();
            for l in 0..MAX_LAYERS {
                // a layer no slot names sums nothing: exactly 0 (numerics review N5)
                let bound = n[l] as f64 * 1e-4;
                let d = (f64::from(g[l]) - want[l]).abs();
                if bound > 0.0 {
                    worst = worst.max(d / bound);
                }
                assert!(d <= bound, "generated {generated}, layer {l}: {} against {} (bound {bound})", g[l], want[l]);
            }
        }
        println!("layer sums (generated {generated}): the worst error is {worst:.3} of its bound over {} cases", cases.len());
    }
}

/// TEST-232's derivative coefficient: the sum of a weight's partial derivatives in the three sums is at most 3 / (D + e) for the shares, plus, for the
/// second's `f w2`, `w2 |df|` <= `f'max` x 2 r / (D + e) with r <= FADE_HI where `f' > 0` (the ratio's partials sum to 2 / (s1 - s3), and `w2` carries the
/// factor `(s2 - s3) / (D + e)` = r (s1 - s3) / (D + e)); `f'max` = 1.5 / (FADE_HI - FADE_LO).
fn derivative_coefficient() -> f64 {
    use planet_frame::material_sets::{FADE_HI, FADE_LO};
    3.0 + 3.0 * FADE_HI / (FADE_HI - FADE_LO)
}

/// TEST-232's own-sums bound for sums `s` (the GPU and the f64 twin on the same f32 sums), each step's f32 rounding (u = 2^-24, at most 2 u a step with
/// the operands' magnitudes) carried to the weights:
/// - `s2 - s3`, `s1 - s3` and the denominator `s1 + s2 - 2 s3 + e` round by at most u (s2 + s3), u (s1 + s3) and 3 u (s1 + s2 + 2 s3 + e);
/// - so the shares `w1`, `w2` move by at most `dw = u (s1 + s2 + 2 s3) / (D + e) + w 3 u (s1 + s2 + 2 s3 + e) / (D + e) + u` each;
/// - the ratio moves by at most `dr = (u (s2 + s3) + r u (s1 + s3)) / max(s1 - s3, RATIO_FLOOR) + u`, and `f` by `f'max dr` plus the corners' f32 rounding (`f'max` x u);
/// - the second's weight `T f w2` by `f dw2 + w2 df + 8 u` (T's sum of eight layers), the first's by `dw1 + 8 u`; times 2 for the products' own rounding.
fn own_sums_bound(s: &[f64; MAX_LAYERS]) -> f64 {
    use planet_frame::material_sets::{FADE_HI, FADE_LO, RATIO_FLOOR};
    let u = f64::from(f32::EPSILON) / 2.0;
    let [a, b, c] = ranks(s);
    let (s1, s2, s3) = (s[a], s[b], s[c]);
    let d = s1 + s2 - 2.0 * s3;
    let e = 0.02;
    let w1 = (s1 - s3) / (d + e);
    let w2 = (s2 - s3) / (d + e);
    let mag = s1 + s2 + 2.0 * s3;
    let dw = |w: f64| u * mag / (d + e) + w * 3.0 * u * (mag + e) / (d + e) + u;
    let r = (s2 - s3) / (s1 - s3).max(RATIO_FLOOR);
    let fmax = 1.5 / (FADE_HI - FADE_LO);
    let dr = (u * (s2 + s3) + r * u * (s1 + s3)) / (s1 - s3).max(RATIO_FLOOR) + u;
    let df = fmax * (dr + 2.0 * u);
    let second = dw(w2) + w2 * df + 8.0 * u;
    let first = dw(w1) + 8.0 * u;
    2.0 * second.max(first) + 1e-7
}

// spec: REND-091, TEST-232
#[test]
fn the_shaders_blend_is_the_twins_on_its_own_sums_and_within_the_derived_bound_of_the_cpus() {
    let ctx = ctx();
    let mut next = rng(0xb1e7d);
    // random sums on 5 layers (normalised), ties forced on a share of them
    let mut sums: Vec<[f64; MAX_LAYERS]> = Vec::new();
    for k in 0..3000 {
        let mut s = [0.0; MAX_LAYERS];
        for v in s.iter_mut().take(5) {
            *v = next();
        }
        if k % 5 == 0 {
            s[2] = s[1];
        }
        if k % 7 == 0 {
            s[1] = s[0];
            s[2] = s[0];
        }
        let t: f64 = s.iter().sum();
        sums.push(s.map(|v| v / t));
    }
    let input: Vec<[f32; MAX_LAYERS]> = sums.iter().map(|s| s.map(|v| v as f32)).collect();
    let got = probe_sm_blend(&ctx, &input);
    // TEST-232's own-sums bound, per sample (`own_sums_bound`): the f32 rounding of each step of the blend, carried through the fade's slope
    let mut worst = 0.0f64;
    for (s32, g) in input.iter().zip(&got) {
        let s = s32.map(f64::from);
        let own = set_blend(&s);
        let bound = own_sums_bound(&s);
        for l in 0..MAX_LAYERS {
            let d = (f64::from(g[l]) - own.weight[l]).abs();
            worst = worst.max(d / bound);
            assert!(d <= bound, "on its own sums {s32:?}: layer {l} {} against {} (bound {bound:.2e})", g[l], own.weight[l]);
        }
    }
    println!("the blend on its own sums: the worst error is {worst:.3} of its per-sample bound");
    // against the CPU's f64 sums: dS is the f32 rounding of the sums here (the sums' own bound is the test above)
    for (s, g) in sums.iter().zip(&got) {
        let [a, b, c] = ranks(s);
        let d = s[a] + s[b] - 2.0 * s[c];
        let ds = s.iter().map(|v| (v - f64::from(*v as f32)).abs()).fold(0.0, f64::max);
        let bound = derivative_coefficient() * ds / (d + 0.02) + 8.0 * ds + 1e-6;
        let want = set_blend(s);
        for l in 0..MAX_LAYERS {
            assert!((f64::from(g[l]) - want.weight[l]).abs() <= bound, "{s:?}: layer {l}");
        }
    }
}

// spec: REND-091, TEST-232
#[test]
fn the_shaders_blend_moves_no_more_than_the_bound_through_crossings_and_a_three_way_tie() {
    let ctx = ctx();
    // the paths: the second and third crossing, the first and second crossing far from the third (s1 - s3 = 0.2), near it (s1 - s3 = 0.018, a share
    // of the second near 0.32: numerics review 2026-12-12, where a fade on the second's share alone jumps), within 1e-6 of it (s1 - s3 = 3e-7, the top
    // three just under 0.125 so that an f32 step is 7.45e-9, the other five layers at 0.123 keeping T near 0.99: where a ratio floor of 1e-6 jumps by
    // about 1.5e-5, over the step's bound of about 8.2e-6; numerics review 2026-12-12), and a three-way tie
    let paths: [&dyn Fn(f64) -> [f64; MAX_LAYERS]; 5] = [
        &|t| [0.6, 0.2 + 0.1 * t, 0.2 - 0.1 * t, 0.0, 0.0, 0.0, 0.0, 0.0],
        &|t| [0.4 + 0.1 * t, 0.4 - 0.1 * t, 0.2, 0.0, 0.0, 0.0, 0.0, 0.0],
        &|t| [0.3393 + 1e-4 * t, 0.3393 - 1e-4 * t, 0.3213, 0.0, 0.0, 0.0, 0.0, 0.0],
        &|t| [0.124 + 3e-7 + 1.5e-6 * t, 0.124 + 3e-7 - 1.5e-6 * t, 0.124, 0.123, 0.123, 0.123, 0.123, 0.123],
        &|t| [1.0 / 3.0 + 0.1 * t, 1.0 / 3.0 - 0.05 * t, 1.0 / 3.0 - 0.05 * t, 0.0, 0.0, 0.0, 0.0, 0.0],
    ];
    for (k, path) in paths.iter().enumerate() {
        let steps: Vec<[f32; MAX_LAYERS]> = (0..=2000).map(|i| path(-1.0 + 1e-3 * i as f64).map(|v| v as f32)).collect();
        let got = probe_sm_blend(&ctx, &steps);
        for i in 1..steps.len() {
            let (s, p) = (steps[i].map(f64::from), steps[i - 1].map(f64::from));
            let dd = |x: &[f64; MAX_LAYERS]| {
                let [a, b, c] = ranks(x);
                x[a] + x[b] - 2.0 * x[c]
            };
            let dmin = dd(&s).min(dd(&p));
            let ds = (0..MAX_LAYERS).map(|l| (s[l] - p[l]).abs()).fold(0.0, f64::max);
            let bound = derivative_coefficient() * ds / (dmin + 0.02) + 8.0 * ds + 1e-6;
            for l in 0..MAX_LAYERS {
                let dw = (f64::from(got[i][l]) - f64::from(got[i - 1][l])).abs();
                assert!(dw <= bound, "path {k}, step {i}, layer {l}: moved {dw:.3e} over {bound:.3e}");
            }
        }
    }
}
