//! S-GroundTex-3 E5-O5 (spike code on spike/e5-oracle, never merged): the methods' WGSL (`e5.wgsl`'s `e5_sample`, M1 and M2) through a compute
//! entry against the CPU twin (`crates/app/examples/ground_reqs/e5.rs`) on the same texels, LOD and weights, per set and method.
//!
//! Bounds (spikes/e5-methods/results/results.md, E5-O5; set before the cases):
//! | output | bound |
//! |---|---|
//! | albedo (linear) | 2/255 per channel |
//! | normal (world, unit) | 2e-3 per component |
//!
//! Derivation:
//! - Same texels: the twin reads copies of its own levels packed as `e5lib` packs them for the GPU (sRGB8 albedo, `(n + 1) / 2` 8-bit normals,
//!   8-bit roughness, the mean the 1 x 1 level), decoded. Against the unquantised levels the storage alone would cost up to 1.14/255 a read, and M2's
//!   gain (`2 g - 1 <= 2 sqrt(3) - 1 = 2.46`) would make it 3.6/255, over the bound.
//! - What is left is the GPU filter's fixed point (8 sub-texel bits an axis, 8 bits of mip fraction): at most `3/512 x Delta` a read, `Delta` the
//!   largest neighbour step of a level or between levels. Albedo: `2.46 x 3/512 x Delta <= 2/255` while `Delta <= 0.54`. Normal: `sqrt(3) x 3/512 x
//!   Delta_n / |v|` (`|v|` the blend's length before normalising) can exceed 2e-3 on rough normal maps, so the normal bound is measured, not derived.
//!   The test prints each set's `Delta` and the derived worst case beside the measured maximum. f32 arithmetic and UVs: below 1e-5.
//!
//! Needs the library (`C:/DEV/SeriousPlanetData/library/assets/ambientcg`): `cargo nextest run -p planet-render --test oracle_all --run-ignored all e5_`.

#[path = "../../app/examples/ground_reqs/e5.rs"]
#[allow(dead_code)]
mod e5;

use planet_render::ground_probe::{probe_e5_sample, E5Case, E5Out};
use planet_render::{AdapterPolicy, GpuContext};

const ALBEDO_BOUND: f64 = 2.0 / 255.0;
const NORMAL_BOUND: f64 = 2e-3;
const RADIUS: f64 = 6_371_000.0;
const CASES: usize = 3000;

fn to_srgb8(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 { 12.92 * c } else { 1.055 * libm::powf(c, 1.0 / 2.4) - 0.055 };
    (s * 255.0 + 0.5) as u8
}

fn srgb8_to_linear(u: u8) -> f32 {
    let c = f32::from(u) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        libm::powf((c + 0.055) / 1.055, 2.4)
    }
}

fn unorm8(x: f32) -> u8 {
    (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// The set as the GPU holds it: every level packed as `e5lib` packs it and decoded.
fn quantised(set: &e5::Set) -> e5::Set {
    let alb = set
        .albedo
        .levels
        .iter()
        .map(|lv| {
            lv.iter()
                .map(|p| [srgb8_to_linear(to_srgb8(p[0])), srgb8_to_linear(to_srgb8(p[1])), srgb8_to_linear(to_srgb8(p[2])), 1.0])
                .collect()
        })
        .collect();
    let nrm = set
        .nr
        .levels
        .iter()
        .map(|lv| {
            lv.iter()
                .map(|p| {
                    let n = |x: f32| 2.0 * (f32::from(unorm8(x * 0.5 + 0.5)) / 255.0) - 1.0;
                    [n(p[0]), n(p[1]), n(p[2]), f32::from(unorm8(p[3])) / 255.0]
                })
                .collect()
        })
        .collect();
    let albedo = e5::Map { size: set.albedo.size, levels: alb };
    let top = albedo.levels.last().unwrap()[0];
    e5::Set {
        name: set.name.clone(),
        period_m: set.period_m,
        bedded: set.bedded,
        albedo,
        nr: e5::Map { size: set.nr.size, levels: nrm },
        mean_albedo: [f64::from(top[0]), f64::from(top[1]), f64::from(top[2])],
        normal_len_p99_dev: set.normal_len_p99_dev,
        normal_neg_z_share: set.normal_neg_z_share,
    }
}

/// The largest neighbour step of a map's channels `ch` (wrapping, within each level and from each texel to its parent).
fn largest_step(map: &e5::Map, ch: std::ops::Range<usize>) -> f64 {
    let mut d = 0.0f64;
    for (l, lv) in map.levels.iter().enumerate() {
        let s = map.size >> l;
        for y in 0..s {
            for x in 0..s {
                let t = lv[y * s + x];
                let r = lv[y * s + (x + 1) % s];
                let b = lv[((y + 1) % s) * s + x];
                let parent = map.levels.get(l + 1).map(|p| p[(y / 2) * (s / 2).max(1) + x / 2]);
                for c in ch.clone() {
                    d = d.max(f64::from((t[c] - r[c]).abs())).max(f64::from((t[c] - b[c]).abs()));
                    if let Some(pt) = parent {
                        d = d.max(f64::from((t[c] - pt[c]).abs()));
                    }
                }
            }
        }
    }
    d
}

/// SplitMix64 in [0, 1).
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn unit(a: [f64; 3]) -> [f64; 3] {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    [a[0] / l, a[1] / l, a[2] / l]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// One case: the world point (f64), the surface normal and the footprint, and the probe's record of the same point.
struct Case {
    p: [f64; 3],
    nrm: [f64; 3],
    foot: f64,
    gpu: E5Case,
}

fn cases(set: u32, seed: u64, pass: &Pass) -> Vec<Case> {
    let mut rng = Rng(seed);
    let mut out = Vec::with_capacity(CASES);
    while out.len() < CASES {
        let z = 2.0 * rng.next() - 1.0;
        let phi = std::f64::consts::TAU * rng.next();
        let r = (1.0 - z * z).sqrt();
        let dir = [r * phi.cos(), r * phi.sin(), z];
        // no near-tie of the dominant axis (the face of the f32 up and of the f64 point must agree)
        let mut a = dir.map(f64::abs);
        a.sort_by(|x, y| y.partial_cmp(x).unwrap());
        if a[0] - a[1] < 1e-5 {
            continue;
        }
        let h = pass.h.0 + (pass.h.1 - pass.h.0) * rng.next();
        let p = dir.map(|c| c * (RADIUS + h));
        // the surface normal: the up tilted by 0 to 90 degrees (a tenth of the cases flat, a tenth vertical)
        let pick = rng.next();
        let tilt = if pass.flat {
            0.0
        } else if pick < 0.1 {
            0.0
        } else if pick < 0.2 {
            std::f64::consts::FRAC_PI_2
        } else {
            std::f64::consts::FRAC_PI_2 * rng.next()
        };
        let az = std::f64::consts::TAU * rng.next();
        let helper = if dir[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
        let t0 = unit(cross(helper, dir));
        let t1 = cross(dir, t0);
        let nrm = unit([0, 1, 2].map(|c| dir[c] * tilt.cos() + (t0[c] * az.cos() + t1[c] * az.sin()) * tilt.sin()));
        let foot = libm::pow(10.0, -4.0 + 5.0 * rng.next());
        let (face, x, y, _, _, _) = e5::face_plane(p);
        let (x32, y32) = (x * 32.0, y * 32.0);
        let (xi, yi) = (x32.floor(), y32.floor());
        let gpu = E5Case {
            set,
            face: u32::from(face.0),
            xi: xi as i32,
            yi: yi as i32,
            xf: (x32 - xi) as f32,
            yf: (y32 - yi) as f32,
            height: h as f32,
            foot: foot as f32,
            up: dir.map(|c| c as f32),
            nrm: nrm.map(|c| c as f32),
        };
        out.push(Case { p, nrm, foot, gpu });
    }
    out
}

/// A pass of cases: its label, the height range in metres and whether every surface is flat (the up plane alone).
struct Pass {
    label: &'static str,
    h: (f64, f64),
    flat: bool,
}

/// The passes: the full range, then two that attribute a deviation (heights within 5 m: the vertical planes' `v` small; flat: no vertical plane).
const PASSES: [Pass; 3] = [
    Pass { label: "full", h: (-500.0, 4000.0), flat: false },
    Pass { label: "low", h: (-5.0, 5.0), flat: false },
    Pass { label: "flat", h: (-500.0, 4000.0), flat: true },
];

fn p99(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[(v.len() - 1) * 99 / 100]
}

// spec: E5-O5 (S-GroundTex-3 E5; spike, never merged)
#[test]
#[ignore = "E5 spike: needs the library at C:/DEV/SeriousPlanetData/library/assets/ambientcg"]
fn e5_methods_match_the_twin_on_the_same_texels() {
    if std::env::var("PLANET_SPIKE_E5").is_err() {
        std::env::set_var("PLANET_SPIKE_E5", "m2");
    }
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let sets: Vec<e5::Set> = e5::library().iter().map(quantised).collect();
    println!("E5-O5 on {}: albedo bound {:.2}/255, normal bound {NORMAL_BOUND:.0e}", ctx.adapter_name(), ALBEDO_BOUND * 255.0);
    println!("| pass | method | set | albedo max /255 | albedo p99 /255 | normal max | normal p99 | roughness max /255 | Delta albedo | Delta normal | derived albedo worst /255 |");
    println!("|---|---|---|---|---|---|---|---|---|---|---|");
    let mut fails = Vec::new();
    let steps: Vec<(f64, f64)> = sets.iter().map(|s| (largest_step(&s.albedo, 0..3), largest_step(&s.nr, 0..3))).collect();
    for pass in &PASSES {
        for (k, set) in sets.iter().enumerate() {
            let (da, dn) = steps[k];
            let cs = cases(k as u32, 0x0e5_0005 + k as u64, pass);
            let gpu_cases: Vec<E5Case> = cs.iter().map(|c| c.gpu).collect();
            for method in [1u32, 2] {
                let gain = if method == 1 { 1.0 } else { 2.0 * 3f64.sqrt() - 1.0 };
                let got: Vec<E5Out> = probe_e5_sample(&ctx, method, &gpu_cases);
                let (mut ea, mut en, mut er) = (Vec::new(), Vec::new(), 0.0f64);
                for (i, (c, g)) in cs.iter().zip(&got).enumerate() {
                    let (alb, n, rough) = if method == 1 {
                        e5::m1_sample(set, c.p, c.nrm, c.foot, RADIUS)
                    } else {
                        e5::m2_sample(set, c.p, c.nrm, c.foot, RADIUS)
                    };
                    let a = (0..3).map(|j| (f64::from(g.alb[j]) - alb[j]).abs()).fold(0.0, f64::max);
                    let nn = (0..3).map(|j| (f64::from(g.n[j]) - n[j]).abs()).fold(0.0, f64::max);
                    let finite = g.alb.iter().chain(&g.n).all(|v| v.is_finite());
                    er = er.max((f64::from(g.rough) - rough).abs());
                    if !finite || a > ALBEDO_BOUND || nn > NORMAL_BOUND {
                        fails.push(format!(
                            "{} M{method} {} case {i}: albedo {:.2}/255, normal {nn:.2e}; gpu {:?} twin alb {alb:?} n {n:?}; {:?}",
                            pass.label,
                            set.name,
                            a * 255.0,
                            g,
                            c.gpu
                        ));
                    }
                    ea.push(a);
                    en.push(nn);
                }
                let max = |v: &[f64]| v.iter().copied().fold(0.0, f64::max);
                println!(
                    "| {} | M{method} | {} | {:.3} | {:.3} | {:.2e} | {:.2e} | {:.3} | {da:.3} | {dn:.3} | {:.3} |",
                    pass.label,
                    set.name,
                    max(&ea) * 255.0,
                    p99(ea.clone()) * 255.0,
                    max(&en),
                    p99(en.clone()),
                    er * 255.0,
                    gain * 3.0 / 512.0 * da * 255.0
                );
            }
        }
    }
    for f in fails.iter().take(20) {
        println!("{f}");
    }
    assert!(fails.is_empty(), "{} of {} cases over the bounds (first 20 above)", fails.len(), PASSES.len() * 2 * 5 * CASES);
}
