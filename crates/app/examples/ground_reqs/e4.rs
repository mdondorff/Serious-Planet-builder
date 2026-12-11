//! S-GroundTex-5 E4 (look layers, spike/look-layers): the three layers on E3's twin (`e5.rs`, M2 at level 11) and their bars.
//! - the height blend of the top two sets from E3's height (the albedo alpha): `b_i = w_i x max(w_i + k h_i - max_j(w_j + k h_j) + d, 0)`,
//!   renormalised to the weights' sum; a weight of 0 stays 0 and a lone weight of 1 stays 1 (switch `PLANET_SPIKE_E4_HB=d`, 0 = off);
//! - the meso-normal: 1 or 2 octaves of world-anchored value-noise gradients (4 m and 1.3 m) on soil, sand and snow, the look's strength
//!   (`PLANET_SPIKE_E4_MESO=s`, the slope amplitude of the gradient);
//! - the macro layer: a zero-mean multiplicative albedo noise at 48 m and 16 m (`PLANET_SPIKE_E4_MACRO=a`), faded by the footprint so its mean
//!   stays 1 at every range.
use super::e5::{self, library, GRASS, ROCK, SCREE, SNOW, SOIL};
use super::e5m::breakup;
use super::{add, dot, frame_at, luma, mul, places, tilted, unit, weights, Rng, R, V3};

fn env_f(name: &str) -> f64 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(0.0)
}

/// The look layers' parameters (spike switches).
#[derive(Clone, Copy)]
pub struct Layers {
    pub hb_d: f64,
    pub hb_k: f64,
    pub meso: f64,
    pub macro_a: f64,
    /// each set's height centred on its mean before the blend (`PLANET_SPIKE_E4_HB_CENTER=0` turns it off)
    pub center: bool,
}

impl Layers {
    pub fn from_env() -> Layers {
        let k = env_f("PLANET_SPIKE_E4_HB_K");
        Layers {
            hb_d: env_f("PLANET_SPIKE_E4_HB"),
            hb_k: if k > 0.0 { k } else { 1.0 },
            meso: env_f("PLANET_SPIKE_E4_MESO"),
            macro_a: env_f("PLANET_SPIKE_E4_MACRO"),
            center: std::env::var("PLANET_SPIKE_E4_HB_CENTER").as_deref() != Ok("0"),
        }
    }
}

/// The height blend of two sets' weights (`w`, summing to at most 1) by their heights `h` (0 to 1).
pub fn height_blend(w: [f64; 2], h: [f64; 2], d: f64, k: f64) -> [f64; 2] {
    if d <= 0.0 {
        return w;
    }
    let a = [w[0] + k * h[0], w[1] + k * h[1]];
    let m = a[0].max(a[1]);
    let b = [w[0] * (a[0] - m + d).max(0.0), w[1] * (a[1] - m + d).max(0.0)];
    let (sb, sw) = (b[0] + b[1], w[0] + w[1]);
    if sb <= 0.0 {
        return w;
    }
    [b[0] / sb * sw, b[1] / sb * sw]
}

fn hash3(i: i64, j: i64, k: i64, salt: u64) -> f64 {
    let mut x = (i as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ (j as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f)
        ^ (k as u64).wrapping_mul(0x1656_67b1_9e37_79f9)
        ^ salt;
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^= x >> 33;
    x = x.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    x ^= x >> 33;
    (x >> 11) as f64 / (1u64 << 53) as f64
}

/// Trilinear value noise in [-1, 1] at world position `p` with cell `c` metres (quintic fade), and its gradient (per metre).
fn value_noise(p: V3, c: f64, salt: u64) -> (f64, V3) {
    let q = [p[0] / c, p[1] / c, p[2] / c];
    let f = [q[0].floor(), q[1].floor(), q[2].floor()];
    let t = [q[0] - f[0], q[1] - f[1], q[2] - f[2]];
    let fade = |x: f64| x * x * x * (x * (x * 6.0 - 15.0) + 10.0);
    let dfade = |x: f64| 30.0 * x * x * (x * (x - 2.0) + 1.0);
    let u = [fade(t[0]), fade(t[1]), fade(t[2])];
    let du = [dfade(t[0]), dfade(t[1]), dfade(t[2])];
    let v = |a: i64, b: i64, cc: i64| 2.0 * hash3(f[0] as i64 + a, f[1] as i64 + b, f[2] as i64 + cc, salt) - 1.0;
    let (c000, c100, c010, c110, c001, c101, c011, c111) =
        (v(0, 0, 0), v(1, 0, 0), v(0, 1, 0), v(1, 1, 0), v(0, 0, 1), v(1, 0, 1), v(0, 1, 1), v(1, 1, 1));
    let lerp = |a: f64, b: f64, x: f64| a + (b - a) * x;
    let x00 = lerp(c000, c100, u[0]);
    let x10 = lerp(c010, c110, u[0]);
    let x01 = lerp(c001, c101, u[0]);
    let x11 = lerp(c011, c111, u[0]);
    let y0 = lerp(x00, x10, u[1]);
    let y1 = lerp(x01, x11, u[1]);
    let n = lerp(y0, y1, u[2]);
    let dx = du[0] * lerp(lerp(c100 - c000, c110 - c010, u[1]), lerp(c101 - c001, c111 - c011, u[1]), u[2]);
    let dy = du[1] * ((1.0 - u[2]) * (x10 - x00) + u[2] * (x11 - x01));
    let dz = du[2] * (y1 - y0);
    (n, [dx / c, dy / c, dz / c])
}

/// The fade of an octave of `c` metres by the footprint: full below c / 8, gone above c / 2 (no aliasing, and the filtered mean, 0, beyond).
fn octave_fade(c: f64, foot: f64) -> f64 {
    let x = ((foot / c - 0.125) / (0.5 - 0.125)).clamp(0.0, 1.0);
    1.0 - x * x * (3.0 - 2.0 * x)
}

/// The meso-normal: the shading normal tilted by the tangential gradient of two octaves (4 m, 1.3 m), slope amplitude `s`.
pub fn meso_normal(n: V3, p: V3, foot: f64, s: f64) -> V3 {
    if s <= 0.0 {
        return n;
    }
    let mut g = [0.0; 3];
    for (c, salt, amp) in [(4.0, 41u64, 1.0), (1.3, 43, 0.5)] {
        let fo = octave_fade(c, foot);
        if fo <= 0.0 {
            continue;
        }
        let (_, d) = value_noise(p, c, salt);
        // the gradient in height units per metre: a noise of amplitude `c x amp / 4` metres (slope about amp at its steepest)
        g = add(g, mul(d, amp * c * 0.25 * fo));
    }
    let gt = add(g, mul(n, -dot(g, n)));
    unit(add(n, mul(gt, -s)))
}

/// The macro layer's albedo multiplier: `1 + a (0.7 n48 + 0.3 n16)`, each octave faded by the footprint (mean 1).
pub fn macro_mul(p: V3, foot: f64, a: f64) -> f64 {
    if a <= 0.0 {
        return 1.0;
    }
    let mut m = 0.0;
    for (c, salt, amp) in [(48.0, 51u64, 0.7), (16.0, 53, 0.3)] {
        m += amp * octave_fade(c, foot) * value_noise(p, c, salt).0;
    }
    1.0 + a * m
}

/// The standard deviation of a set's height over mip 0 (computed once per set).
fn height_std(set: usize) -> f64 {
    static STD: std::sync::OnceLock<Vec<f64>> = std::sync::OnceLock::new();
    STD.get_or_init(|| {
        library()
            .iter()
            .map(|s| {
                let l0 = &s.albedo.levels[0];
                let n = l0.len() as f64;
                let m = l0.iter().map(|t| f64::from(t[3])).sum::<f64>() / n;
                (l0.iter().map(|t| (f64::from(t[3]) - m).powi(2)).sum::<f64>() / n).sqrt()
            })
            .collect()
    })[set]
}

/// The composite of two sets with the layers, as the shader's REND-091 rule (length-preserving normals): albedo, shading normal, rock share.
fn composite(lay: &Layers, p: V3, n: V3, foot: f64, sets: [usize; 2], w: [f64; 2], meso_on: [bool; 2]) -> (V3, V3, f64) {
    let lib = library();
    let s0 = e5::with_set_w(w[0], || e5::m2_detail(&lib[sets[0]], p, n, foot, R));
    let h0 = e5::LAST_H.with(|c| c.get());
    let s1 = e5::with_set_w(w[1], || e5::m2_detail(&lib[sets[1]], p, n, foot, R));
    let h1 = e5::LAST_H.with(|c| c.get());
    // each set's height about its own mean (the top mip's alpha), so the blend keeps each set's expected share (REND-087); `+ 0.5` keeps the
    // form's range
    let hm = |k: usize| f64::from(lib[sets[k]].albedo.levels.last().expect("a mip chain")[0][3]);
    // `PLANET_SPIKE_E4_HB_NORM=1`: also each set's spread to one (mip 0's standard deviation of the height, scaled to 0.2)
    let norm = std::env::var("PLANET_SPIKE_E4_HB_NORM").as_deref() == Ok("1");
    let hs = |k: usize| if norm { 0.2 / height_std(sets[k]).max(1e-3) } else { 1.0 };
    let (h0, h1) = if lay.center { ((h0 - hm(0)) * hs(0) + 0.5, (h1 - hm(1)) * hs(1) + 0.5) } else { (h0, h1) };
    let b = height_blend(w, [h0, h1], lay.hb_d, lay.hb_k);
    let a = add(mul(s0.0, b[0]), mul(s1.0, b[1]));
    let mut ns = add(mul(s0.1, b[0]), mul(s1.1, b[1]));
    let meso_w = b[0] * f64::from(u8::from(meso_on[0])) + b[1] * f64::from(u8::from(meso_on[1]));
    if lay.meso > 0.0 && meso_w > 0.0 {
        let len = dot(ns, ns).sqrt();
        ns = mul(meso_normal(unit(ns), p, foot, lay.meso * meso_w), len);
    }
    let m = macro_mul(p, foot, lay.macro_a);
    (mul(a, m), ns, b[0] / (b[0] + b[1]).max(1e-12))
}

pub fn run(what: &str, points: usize) {
    let all = what == "e4";
    if all || what == "e4-edge" {
        edge();
    }
    if all || what == "e4-drift" {
        drift(points);
    }
    if all || what == "e4-blend" {
        blend_checks();
    }
}

/// The height blend's own checks: weights 0 and 1 untouched, the sum kept, continuity in the weights.
fn blend_checks() {
    println!("## E4 height blend checks");
    let mut rng = Rng(5);
    let (mut worst_sum, mut worst_cont) = (0.0f64, 0.0f64);
    for _ in 0..100_000 {
        let w0 = rng.next();
        let h = [rng.next(), rng.next()];
        for d in [0.05, 0.1, 0.2] {
            let b = height_blend([w0, 1.0 - w0], h, d, 1.0);
            worst_sum = worst_sum.max((b[0] + b[1] - 1.0).abs());
            let e = 1e-6;
            let b2 = height_blend([w0 + e, 1.0 - w0 - e], h, d, 1.0);
            worst_cont = worst_cont.max((b2[0] - b[0]).abs() / e);
            assert_eq!(height_blend([0.0, 1.0], h, d, 1.0), [0.0, 1.0]);
            assert_eq!(height_blend([1.0, 0.0], h, d, 1.0), [1.0, 0.0]);
        }
    }
    println!(
        "sum error max {worst_sum:.2e}; largest slope d b0 / d w0 {worst_cont:.1} (Lipschitz, no step); weights 0 and 1 untouched: ok"
    );
}

/// REND-083 on the ramp of `edge_m` (slope 20 -> 50 deg over 200 m, break-up 24 m + 6 m), along each row through the transition: (c) the old form
/// (the rows' mean luminance, 10-90 % width) and the local form (the lengths of each run where the blended rock share is between 0.1 and 0.9:
/// the width of one visible transition), median and p90; the share of the band's ground in a partial blend; islands under 1 m of the blended
/// rock map (connected runs along the row).
fn edge() {
    let lay = Layers::from_env();
    println!("## E4 REND-083 (c) with the height blend d {} k {}, meso {}, macro {}", lay.hb_d, lay.hb_k, lay.meso, lay.macro_a);
    let (_, d) = places()[2];
    let (east, north) = frame_at(d);
    let slope_at = |x: f64| (20.0 + 30.0 * x / 200.0f64).to_radians();
    // the band of the mean rock weight (no break-up), with a margin for the break-up's reach
    let wr = |x: f64| {
        let w = weights(slope_at(x).cos());
        w[0] / (w[0] + w[2]).max(1e-12)
    };
    let cross = |t: f64| (1..4000).map(|i| i as f64 * 0.05).find(|&x| wr(x - 0.05) < t && wr(x) >= t).unwrap_or(f64::NAN);
    let (x10, x90) = (cross(0.1), cross(0.9));
    let (xa, xb) = ((x10 - 20.0).max(0.0), (x90 + 20.0).min(200.0));
    let dx = 0.05;
    let nx = ((xb - xa) / dx) as usize;
    let rows = 64usize;
    let foot = dx;
    println!("band of the mean weight: x {x10:.1} to {x90:.1} m; sampled x {xa:.1} to {xb:.1} m at {dx} m, {rows} rows 1.5 m apart, footprint {foot} m");
    let data: Vec<(Vec<f64>, Vec<f64>)> = super::par_rows(rows, &|j: usize| {
        let y = j as f64 * 1.5;
        let mut share = Vec::with_capacity(nx);
        let mut lum = Vec::with_capacity(nx);
        for i in 0..nx {
            let x = xa + i as f64 * dx;
            let th = slope_at(x);
            let p = add(mul(d, R), add(mul(east, x), mul(north, y)));
            let (n, _, _) = tilted(d, th, 0.0);
            let w = weights((th.cos() + breakup(p, foot)).clamp(0.0, 1.0));
            let t = (w[0] + w[2]).max(1e-12);
            let (a, _, s) = composite(&lay, p, n, foot, [ROCK, GRASS], [w[0] / t, w[2] / t], [false, false]);
            share.push(s);
            lum.push(luma(a));
        }
        (share, lum)
    });
    // the old form: the rows' mean luminance across x, 10-90 % width
    let mut mean = vec![0.0; nx];
    for (_, l) in &data {
        for i in 0..nx {
            mean[i] += l[i] / rows as f64;
        }
    }
    // smooth over 2 m so the texture does not set the crossing
    let k = (2.0 / dx) as usize;
    let sm: Vec<f64> = (0..nx)
        .map(|i| {
            let a = i.saturating_sub(k);
            let b = (i + k).min(nx - 1);
            mean[a..=b].iter().sum::<f64>() / (b - a + 1) as f64
        })
        .collect();
    let (lo, hi) = (sm[k], sm[nx - 1 - k]);
    let at = |t: f64| (k..nx - k).find(|&i| ((sm[i] - lo) / (hi - lo)) >= t).map(|i| i as f64 * dx).unwrap_or(f64::NAN);
    let old_c = (at(0.9) - at(0.1)).abs();
    // the local form: runs of partial share
    let mut runs = Vec::new();
    let mut partial = 0usize;
    let mut islands = 0usize;
    for (s, _) in &data {
        let mut run = 0usize;
        for &v in s {
            if v > 0.1 && v < 0.9 {
                run += 1;
                partial += 1;
            } else if run > 0 {
                runs.push(run as f64 * dx);
                run = 0;
            }
        }
        if run > 0 {
            runs.push(run as f64 * dx);
        }
        // rock islands along the row: runs of share >= 0.5 shorter than 1 m with grass (share < 0.5) on both sides
        let mut i = 0;
        while i < s.len() {
            if s[i] >= 0.5 {
                let st = i;
                while i < s.len() && s[i] >= 0.5 {
                    i += 1;
                }
                if st > 0 && i < s.len() && ((i - st) as f64 * dx) < 1.0 {
                    islands += 1;
                }
            } else {
                i += 1;
            }
        }
    }
    runs.sort_by(f64::total_cmp);
    let q = |p: f64| if runs.is_empty() { 0.0 } else { runs[((runs.len() - 1) as f64 * p) as usize] };
    println!(
        "(c) old form (rows' mean luminance 10-90 %): {old_c:.1} m; local form (one transition's width): median {:.2} m, p90 {:.2} m, max {:.2} m over {} transitions",
        q(0.5),
        q(0.9),
        q(1.0),
        runs.len()
    );
    println!(
        "partial blend share of the sampled ground: {:.1} %; rock islands under 1 m along rows: {islands} ({:.2} per row and 10 m of band)",
        100.0 * partial as f64 / (rows * nx) as f64,
        islands as f64 / rows as f64 / ((x90 - x10) / 10.0)
    );
}

/// REND-087 with the layers: the mean lit luminance at footprints 2 mm to 100 m against 100 m, patch 1 km, flat and 30 deg; single sets and rock+grass.
fn drift(points: usize) {
    let lay = Layers::from_env();
    println!("## E4 REND-087 with the layers: hb {} meso {} macro {}; patch 1000 m", lay.hb_d, lay.meso, lay.macro_a);
    println!("case,slope_deg,max_rel_drift_pct,at_foot_m");
    let (_, d) = places()[2];
    let (east, _) = frame_at(d);
    let sun = unit(add(mul(d, 0.5), mul(east, 0.866)));
    let feet: Vec<f64> = (0..17).map(|i| 0.002 * (100.0f64 / 0.002).powf(i as f64 / 16.0)).collect();
    let patch = 1000.0;
    let report = |label: &str, f: &(dyn Fn(V3, f64) -> f64 + Sync)| {
        let means: Vec<f64> = super::par_rows(feet.len(), &|fi: usize| {
            let foot = feet[fi];
            let mut rng = Rng(17);
            let mut s = 0.0;
            for _ in 0..points {
                let p = add(mul(d, R), add(mul(east, rng.next() * patch), mul(super::cross(d, east), rng.next() * patch)));
                s += f(p, foot);
            }
            s / points as f64
        });
        let far = *means.last().unwrap();
        let (mut worst, mut at) = (0.0f64, 0.0);
        for (i, m) in means.iter().enumerate() {
            let r = 100.0 * (m / far - 1.0);
            if r.abs() > worst.abs() {
                worst = r;
                at = feet[i];
            }
        }
        println!("{label},{worst:.2},{at:.3}");
    };
    let lib = library();
    for (set, meso) in [(ROCK, false), (GRASS, false), (SCREE, false), (SOIL, true), (SNOW, true)] {
        for slope in [0.0, 30.0f64] {
            let (n, _, _) = tilted(d, slope.to_radians(), 0.7);
            report(&format!("{},{slope}", lib[set].name), &|p, foot| {
                let (a, ns, _) = composite(&lay, p, n, foot, [set, set], [1.0, 0.0], [meso, meso]);
                luma(a) * dot(ns, sun).max(0.0)
            });
        }
    }
    let cs_half = (0.62f64 + 0.86) / 2.0;
    let th = cs_half.acos();
    let (n, _, _) = tilted(d, th, 0.7);
    report(&format!("rock+grass with break-up,{:.1}", th.to_degrees()), &|p, foot| {
        let w = weights((cs_half + breakup(p, foot)).clamp(0.0, 1.0));
        let t = (w[0] + w[2]).max(1e-12);
        let (a, ns, _) = composite(&lay, p, n, foot, [ROCK, GRASS], [w[0] / t, w[2] / t], [false, false]);
        luma(a) * dot(ns, sun).max(0.0)
    });
}
