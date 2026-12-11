//! S-GroundTex-3 E4 (spike code, never merged): the rock and grass requirements' metrics on a method's CPU twin, with today's procedural ground
//! detail as the baseline. Today's twin is the shader's `ground_detail` (crates/render/src/terrain.rs) rebuilt on REND-076's f64 octave
//! (`look::detail::octave`), the Earth curves and coefficients, at the bench's strength 0.6. Each metric is a function of the method interface
//! `pattern(p, n, up, w, foot) -> (albedo multiplier, shading normal)`; synthetic controls (a tiled pattern, a hard frame switch, a bedded
//! pattern) run beside the baseline so each metric is shown to separate what it claims to.
//! `cargo run --release -p planet --example ground_reqs -- [all|stretch|repeat|edge|crest|bedding|continuity|drift] [--points N]`.
// Spike tool (never merged): its sRGB curves, noise and statistics use platform maths on purpose; the GPU-matched parts (the turns,
// the hash) are constants and integers (COORD-009 lets a tool say so).
#![allow(
    clippy::disallowed_methods,
    clippy::too_many_arguments,
    clippy::type_complexity,
    clippy::approx_constant,
    clippy::needless_range_loop,
    clippy::manual_memcpy,
    clippy::identity_op
)]

mod e4;
mod e5;
mod e5m;

use planet_core::cube::TangentWarp;
use planet_core::{TileId, Vec3};
use planet_frame::look::detail::octave;
use planet_frame::look::materials::{neutral_drivers, with_drivers, DetailCoefficients, MaterialParams, INPUTS};
use planet_frame::look::shading::AlbedoParams;

type V3 = [f64; 3];
const R: f64 = planet_core::EARTH_RADIUS_M;
const STRENGTH: f64 = 0.6;
/// The crack depth override for the drift attribution (negative: the Earth value).
static CRACK_OFF: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn mul(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn unit(a: V3) -> V3 {
    mul(a, 1.0 / dot(a, a).sqrt())
}
fn smooth(e0: f64, e1: f64, x: f64) -> f64 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn luma(c: V3) -> f64 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// Material weights: rock, sand, grass, soil, scree, wet.
type W = [f64; 6];
const ROCK: W = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
const GRASS: W = [0.0, 0.0, 1.0, 0.0, 0.0, 0.0];
const SOIL: W = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0];
const SCREE: W = [0.0, 0.0, 0.0, 0.0, 1.0, 0.0];

/// How the method picks its projection planes (today: the blend band of 0.12; the control: the dominant plane only).
#[derive(Clone, Copy, PartialEq)]
enum Frame {
    Blend,
    Hard,
}

/// The method under test.
#[derive(Clone, Copy, PartialEq)]
enum Method {
    /// Today's ground detail (`ground_detail`), with the frame rule.
    Today(Frame),
    /// Control for REQ-2: today's pattern tiled with a period of `0` metres in the patch's own plane coordinates (set by the caller).
    Tiled(f64),
    /// Control for REQ-5: layers 0.5 m thick along the world up, over a weak isotropic noise.
    Bedded,
    /// E5's M1 (64 m cells, a 4 m cross-fade) on the library set of this index.
    M1(usize),
    /// E5's M2 (the hex fetch) on the library set of this index.
    M2(usize),
}

/// A parallel map over `n` indices on 8 workers (the job system's `par::map`, BUDG-004).
fn par_rows<T: Send>(n: usize, f: &(dyn Fn(usize) -> T + Sync)) -> Vec<T> {
    planet_core::par::map(&8usize, n, f)
}

/// The albedo a method's multiplier scales: the climate's for today's detail and its controls, 1 for E5's methods (their albedo is the texture's).
fn base_albedo(method: Method, climate: V3) -> V3 {
    match method {
        Method::M1(_) | Method::M2(_) => [1.0; 3],
        _ => climate,
    }
}

/// The tint of one octave over the materials (`gd_tint`): `a` = rock, sand, -, soil albedo coefficients, `x2` = scree, wet, `grass` the grass colour.
fn tint(w: &W, a: [f64; 4], x2: [f64; 2], grass: V3) -> V3 {
    let mut c = mul([1.0, 0.98, 0.95], w[0] * a[0]);
    c = add(c, mul([1.0, 1.0, 0.98], w[1] * a[1]));
    c = add(c, mul(grass, w[2]));
    c = add(c, mul([1.0, 0.95, 0.90], w[3] * a[3]));
    c = add(c, mul([1.0, 0.97, 0.94], w[4] * x2[0]));
    add(c, mul([0.92, 0.92, 0.95], w[5] * x2[1]))
}

fn tone(w: &W) -> V3 {
    let t: [V3; 6] =
        [[0.285, 0.275, 0.265], [0.58, 0.50, 0.36], [0.10, 0.20, 0.045], [0.12, 0.08, 0.05], [0.33, 0.31, 0.29], [0.07, 0.06, 0.05]];
    (0..6).fold([0.0; 3], |acc, k| add(acc, mul(t[k], w[k])))
}

/// The world point as the shader's anchor: the integer 1/32 m cell and its fraction (the tile-local offset 0).
fn anchor(p: V3) -> ([i32; 3], V3) {
    let s = mul(p, 32.0);
    let c = [s[0].floor(), s[1].floor(), s[2].floor()];
    ([c[0] as i32, c[1] as i32, c[2] as i32], sub(s, c))
}

/// The plane weights of a normal (today's band rule, or the dominant plane only).
fn axes(n: V3, frame: Frame) -> V3 {
    let an = [n[0].abs(), n[1].abs(), n[2].abs()];
    let top = an[0].max(an[1]).max(an[2]);
    if frame == Frame::Hard {
        let i = if an[0] == top {
            0
        } else if an[1] == top {
            1
        } else {
            2
        };
        let mut a = [0.0; 3];
        a[i] = 1.0;
        return a;
    }
    let a0 = an.map(|x| ((x - (top - 0.12)) / 0.12).clamp(0.0, 1.0));
    let s = a0[0] + a0[1] + a0[2];
    a0.map(|x| x / s)
}

/// Today's `ground_detail` on the CPU: the albedo multiplier (strength applied) and the shading normal, for fixed weights `w`, with the patch
/// break-up `patch` (REND-055) acting on the weights only when `weights_from_slope` is set.
fn today(p: V3, n: V3, up: V3, w_in: Option<W>, foot: f64, frame: Frame, patch: f64) -> (V3, V3, W) {
    let coef = DetailCoefficients::EARTH;
    let (cell, frac) = anchor(p);
    let ax = axes(n, frame);
    let cs = dot(n, up).clamp(0.0, 1.0);
    let (mut cs_w, mut steep) = (cs, 0.0);
    if patch > 0.0 {
        let p32 = octave(cell, frac, [0.0; 3], foot * 0.5, 10, 4, ax);
        let p8 = octave(cell, frac, [0.0; 3], foot * 0.5, 8, 5, ax);
        cs_w = (cs + patch * (0.65 * p32[3] + 0.35 * p8[3])).clamp(0.0, 1.0);
        steep = 1.0 - smooth(0.5, 0.86, cs);
    }
    let w = w_in.unwrap_or_else(|| weights(cs_w));
    let mut m = tint(&w, [1.0, 1.0, 0.0, 1.0], [1.0, 1.0], [1.0; 3]);
    let mut slope = [0.0; 3];
    let oct: [(u32, u32); 4] = [(9, 0), (6, 1), (3, 2), (0, 3)];
    for (i, &(shift, k)) in oct.iter().enumerate() {
        let o = octave(cell, frac, [0.0; 3], foot, shift, k, ax);
        let c = coef.octaves[i];
        let a = [c.albedo[0], c.albedo[1], 0.0, c.albedo[2]];
        m = add(m, mul(tint(&w, a, [c.scree[0], c.wet[0]], c.grass), o[3]));
        let rock_tilt = c.tilt[0]
            * match i {
                1 => 1.0 + 2.0 * steep,
                2 => 1.0 + steep,
                _ => 1.0,
            };
        let t = w[0] * rock_tilt + w[1] * c.tilt[1] + w[2] * c.tilt[2] + w[3] * c.tilt[3] + w[4] * c.scree[1] + w[5] * c.wet[1];
        slope = add(slope, mul([o[0], o[1], o[2]], t));
        if i == 2 {
            let fade3 = 1.0 - smooth(0.06, 0.25, foot * 4.0);
            let crack = smooth(0.80, 1.0, 1.0 - (o[3] / fade3.max(1e-3)).abs()) * fade3;
            let depth = if CRACK_OFF.load(std::sync::atomic::Ordering::Relaxed) { 0.0 } else { coef.crack };
            m = sub(m, mul([1.0, 0.98, 0.95], depth * crack * w[0]));
        }
    }
    m = m.map(|x| x.max(0.2));
    let mo = m.map(|x| 1.0 + STRENGTH * (x - 1.0));
    let tang = sub(slope, mul(n, dot(slope, n)));
    (mo, unit(sub(n, mul(tang, STRENGTH))), w)
}

fn weights(cs: f64) -> W {
    let mut inp = [0.0; INPUTS];
    inp[0] = cs;
    inp[1] = 1500.0;
    inp[2] = 8.0;
    inp[3] = 900.0;
    let inp = with_drivers(inp, neutral_drivers(0.6));
    MaterialParams::EARTH.weights(&inp)
}

/// The method's albedo multiplier and shading normal at `p` (frame `e1`, `e2` of the patch for the tiled control).
fn pattern(method: Method, p: V3, n: V3, up: V3, w: W, foot: f64, origin: V3, e1: V3, e2: V3) -> (V3, V3) {
    match method {
        Method::Today(f) => {
            let (m, nn, _) = today(p, n, up, Some(w), foot, f, 0.0);
            (m, nn)
        }
        Method::Tiled(period) => {
            let d = sub(p, origin);
            let (u, v) = (dot(d, e1).rem_euclid(period), dot(d, e2).rem_euclid(period));
            let q = add(origin, add(mul(e1, u), mul(e2, v)));
            let (m, nn, _) = today(q, n, up, Some(w), foot, Frame::Blend, 0.0);
            (m, nn)
        }
        Method::Bedded => {
            let h = dot(sub(p, origin), up);
            let (m0, nn, _) = today(p, n, up, Some(w), foot, Frame::Blend, 0.0);
            let layer = 0.25 * (std::f64::consts::TAU * h / 0.5).sin();
            (m0.map(|x| 1.0 + 0.2 * (x - 1.0) + layer), nn)
        }
        Method::M1(k) => {
            let (a, nn, _) = e5::m1_sample(&e5::library()[k], p, n, foot, R);
            (a, nn)
        }
        Method::M2(k) => {
            let (a, nn, _) = e5::m2_detail(&e5::library()[k], p, n, foot, R);
            (a, nn)
        }
    }
}

fn lit(n_shade: V3, up: V3, east: V3, albedo: V3, m: V3) -> V3 {
    let sun = unit(add(mul(up, 0.5), mul(east, 0.866)));
    let ndl = dot(n_shade, sun).max(0.0);
    let srgb = |c: f64| {
        let c = c.clamp(0.0, 1.0);
        255.0 * if c <= 0.0031308 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
    };
    [srgb(albedo[0] * m[0] * ndl), srgb(albedo[1] * m[1] * ndl), srgb(albedo[2] * m[2] * ndl)]
}

/// SPIKE-157's pair statistic (four points in a line, the local gradient removed), max over the channels.
fn pair_stat(i: [V3; 4]) -> f64 {
    (0..3).map(|k| ((i[2][k] - i[1][k]).abs() - 0.5 * ((i[1][k] - i[0][k]).abs() + (i[3][k] - i[2][k]).abs())).max(0.0)).fold(0.0, f64::max)
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() - 1) as f64 * p).round() as usize]
}

/// The places: a face centre, a cube diagonal and one between (unit directions).
fn places() -> [(&'static str, V3); 3] {
    [("face-centre", [0.0, 0.0, 1.0]), ("diagonal", unit([1.0, 1.0, 1.0])), ("between", unit([0.35, 0.2, 1.0]))]
}

/// The local frame at a direction: up, east, north (east along the z axis' parallels; at the pole an arbitrary one).
fn frame_at(up: V3) -> (V3, V3) {
    let e = if up[0].abs() < 1e-9 && up[1].abs() < 1e-9 { [1.0, 0.0, 0.0] } else { unit([-up[1], up[0], 0.0]) };
    (e, cross(up, e))
}

/// A tilted surface at `up0`: normal of slope `theta` facing azimuth `az` (from east), with its tangent frame (e1 along the dip, e2 along the strike).
fn tilted(up: V3, theta: f64, az: f64) -> (V3, V3, V3) {
    let (east, north) = frame_at(up);
    let h = add(mul(east, az.cos()), mul(north, az.sin()));
    let n = unit(add(mul(up, theta.cos()), mul(h, theta.sin())));
    let strike = unit(cross(up, h));
    let dip = unit(cross(strike, n));
    (n, dip, strike)
}

/// The structure tensor of the pattern's surface gradient over `count` points of a 64 m patch: (S = sqrt(l1 / l2), coherence, angle of the dominant gradient to `e1` in degrees).
fn structure(method: Method, p0: V3, n: V3, up: V3, e1: V3, e2: V3, w: W, count: usize, seed: u64) -> (f64, f64, f64) {
    let (h, foot) = (0.0005, 0.001);
    let mut rng = Rng(seed);
    let (mut a, mut b, mut c) = (0.0, 0.0, 0.0);
    for _ in 0..count {
        let (u, v) = (rng.next() * 64.0 - 32.0, rng.next() * 64.0 - 32.0);
        let p = add(p0, add(mul(e1, u), mul(e2, v)));
        let at = |q: V3| luma(pattern(method, q, n, up, w, foot, p0, e1, e2).0);
        let gx = (at(add(p, mul(e1, h))) - at(sub(p, mul(e1, h)))) / (2.0 * h);
        let gy = (at(add(p, mul(e2, h))) - at(sub(p, mul(e2, h)))) / (2.0 * h);
        a += gx * gx;
        b += gx * gy;
        c += gy * gy;
    }
    let tr = a + c;
    let det = a * c - b * b;
    let disc = (tr * tr / 4.0 - det).max(0.0).sqrt();
    let (l1, l2) = (tr / 2.0 + disc, (tr / 2.0 - disc).max(1e-30));
    let angle = 0.5 * (2.0 * b).atan2(a - c);
    ((l1 / l2).sqrt(), (l1 - l2) / (l1 + l2), angle.to_degrees().abs().min(180.0 - angle.to_degrees().abs()))
}

/// REQ-1 white-box: the stretch of each projection plane on the surface, `1 / |n . e_axis|` (the singular values of a planar projection restricted
/// to the tangent plane are 1 and `|n . e_axis|`), the largest over the planes that weigh more than 0.05, and the weights' mean.
fn stretch_planes() {
    println!("## REQ-1 white-box stretch: the largest 1 / |n . e| over the planes weighing over 0.05, and the weights' mean (12 azimuths)");
    println!("place,slope_deg,max_plane_stretch_p99,max_plane_stretch_max,mean_stretch_max,planes_in_use_max");
    for (pname, d) in places() {
        for slope in [0.0, 15.0, 30.0, 45.0, 60.0, 75.0, 90.0f64] {
            let (mut mx, mut mean, mut used) = (Vec::new(), 0.0f64, 0usize);
            for k in 0..72 {
                let az = (k as f64) * 5.0f64.to_radians();
                let (n, _, _) = tilted(d, slope.to_radians(), az);
                let ax = axes(n, Frame::Blend);
                let st = [n[0].abs(), n[1].abs(), n[2].abs()].map(|c| 1.0 / c.max(1e-9));
                let m = (0..3).filter(|&i| ax[i] > 0.05).map(|i| st[i]).fold(0.0, f64::max);
                mx.push(m);
                mean = mean.max((0..3).map(|i| ax[i] * st[i]).sum::<f64>());
                used = used.max((0..3).filter(|&i| ax[i] > 0.05).count());
            }
            println!("{pname},{slope},{:.3},{:.3},{mean:.3},{used}", pct(&mut mx.clone(), 0.99), pct(&mut mx, 1.0));
        }
    }
}

fn stretch(points: usize) {
    println!("## REQ-1 stretch: S = sqrt(l_max / l_min) of the pattern's surface-gradient structure tensor ({points} points a case, 64 m patch, footprint 1 mm)");
    println!("method,material,place,slope_deg,S_p50,S_p99,S_max");
    for (method, mname) in [(Method::Today(Frame::Blend), "today"), (Method::Bedded, "control-anisotropic")] {
        for (w, wname) in [(ROCK, "rock"), (GRASS, "grass")] {
            if method == Method::Bedded && wname == "grass" {
                continue;
            }
            for (pname, d) in places() {
                for slope in [0.0, 15.0, 30.0, 45.0, 60.0, 75.0, 90.0f64] {
                    let mut s: Vec<f64> = Vec::new();
                    for k in 0..12 {
                        let az = (k as f64) * 30.0f64.to_radians();
                        let (n, e1, e2) = tilted(d, slope.to_radians(), az);
                        s.push(structure(method, mul(d, R), n, d, e1, e2, w, points, 7 + k).0);
                    }
                    println!(
                        "{mname},{wname},{pname},{slope},{:.3},{:.3},{:.3}",
                        pct(&mut s.clone(), 0.5),
                        pct(&mut s.clone(), 0.99),
                        pct(&mut s, 1.0)
                    );
                }
            }
        }
    }
}

/// A radix-2 complex FFT in place (`inverse` without the 1/n scale).
fn fft(re: &mut [f64], im: &mut [f64], inverse: bool) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = std::f64::consts::TAU / len as f64 * if inverse { 1.0 } else { -1.0 };
        for s in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (wr, wi) = ((ang * k as f64).cos(), (ang * k as f64).sin());
                let (ur, ui) = (re[s + k], im[s + k]);
                let (xr, xi) = (re[s + k + len / 2], im[s + k + len / 2]);
                let (vr, vi) = (xr * wr - xi * wi, xr * wi + xi * wr);
                re[s + k] = ur + vr;
                im[s + k] = ui + vi;
                re[s + k + len / 2] = ur - vr;
                im[s + k + len / 2] = ui - vi;
            }
        }
        len <<= 1;
    }
}

/// The highest normalised circular autocorrelation outside the central lobe of an `n x n` field, and its lag in pixels.
fn secondary_peak(field: &[f64], n: usize) -> (f64, f64, f64) {
    let mean = field.iter().sum::<f64>() / field.len() as f64;
    let (mut re, mut im): (Vec<f64>, Vec<f64>) = (field.iter().map(|v| v - mean).collect(), vec![0.0; n * n]);
    let fft2 = |re: &mut Vec<f64>, im: &mut Vec<f64>, inv: bool| {
        for r in 0..n {
            fft(&mut re[r * n..(r + 1) * n], &mut im[r * n..(r + 1) * n], inv);
        }
        let (mut cr, mut ci) = (vec![0.0; n], vec![0.0; n]);
        for c in 0..n {
            for r in 0..n {
                cr[r] = re[r * n + c];
                ci[r] = im[r * n + c];
            }
            fft(&mut cr, &mut ci, inv);
            for r in 0..n {
                re[r * n + c] = cr[r];
                im[r * n + c] = ci[r];
            }
        }
    };
    fft2(&mut re, &mut im, false);
    for k in 0..n * n {
        re[k] = re[k] * re[k] + im[k] * im[k];
        im[k] = 0.0;
    }
    fft2(&mut re, &mut im, true);
    let r0 = re[0];
    let lag = |k: usize| -> f64 {
        let (r, c) = (k / n, k % n);
        let (dy, dx) = (if r > n / 2 { n - r } else { r } as f64, if c > n / 2 { n - c } else { c } as f64);
        (dx * dx + dy * dy).sqrt()
    };
    // the central lobe: the first radius whose ring mean falls under 0.1
    let mut ring = vec![(0.0, 0usize); n];
    for (k, v) in re.iter().enumerate() {
        let l = lag(k).round() as usize;
        if l < n {
            ring[l].0 += v / r0;
            ring[l].1 += 1;
        }
    }
    let lobe = (1..n).find(|&l| ring[l].1 > 0 && ring[l].0 / ring[l].1 as f64 <= 0.1).unwrap_or(n / 4) as f64;
    let mut best = (f64::MIN, 0.0);
    for (k, v) in re.iter().enumerate() {
        let l = lag(k);
        if l >= lobe && v / r0 > best.0 {
            best = (v / r0, l);
        }
    }
    (best.0, best.1, lobe)
}

fn repeat() {
    println!("## REQ-2 repetition: the highest normalised autocorrelation outside the central lobe of a flat 512 x 512 patch");
    println!("method,material,range,pitch_m,peak,peak_lag_m,lobe_m");
    let n = 512;
    for (method, mname) in
        [(Method::Today(Frame::Blend), "today"), (Method::Tiled(4.0), "control-tiled-4m"), (Method::Tiled(32.0), "control-tiled-32m")]
    {
        for (w, wname) in [(ROCK, "rock"), (GRASS, "grass")] {
            for (range, pitch, foot) in [("near", 0.125, 0.005), ("aerial", 4.0, 1.0)] {
                let (_, d) = places()[2];
                let (east, north) = frame_at(d);
                let p0 = mul(d, R);
                let field: Vec<f64> = (0..n * n)
                    .map(|k| {
                        let (r, c) = ((k / n) as f64, (k % n) as f64);
                        let p = add(p0, add(mul(east, c * pitch), mul(north, r * pitch)));
                        luma(pattern(method, p, d, d, w, foot, p0, east, north).0)
                    })
                    .collect();
                let (peak, lag, lobe) = secondary_peak(&field, n);
                println!("{mname},{wname},{range},{pitch},{peak:.3},{:.2},{:.2}", lag * pitch, lobe * pitch);
            }
        }
    }
}

fn edge() {
    println!("## REQ-3 rock/grass edge: a ramp whose slope rises 20 -> 50 degrees over 200 m (x), 400 m along it (y)");
    println!("patch,band_deg,band_m,x50_rms_m,x50_corr_len_m,lum_width_10_90_m");
    let (_, d) = places()[2];
    let (east, north) = frame_at(d);
    for patch in [0.0, 0.25, 0.5] {
        let (nx, ny, dx, dy) = (801usize, 201usize, 0.25, 2.0);
        let slope_at = |x: f64| (20.0 + 30.0 * x / 200.0f64).to_radians();
        let (mut x10, mut x90, mut x50) = (Vec::new(), Vec::new(), Vec::new());
        let mut lum = vec![0.0; nx];
        for j in 0..ny {
            let y = j as f64 * dy;
            let mut wr = vec![0.0; nx];
            for (i, wv) in wr.iter_mut().enumerate() {
                let x = i as f64 * dx;
                let th = slope_at(x);
                let n = unit(add(mul(d, th.cos()), mul(east, th.sin())));
                let p = add(mul(d, R), add(mul(east, x), mul(north, y)));
                let (m, _, w) = today(p, n, d, None, 0.005, Frame::Blend, patch);
                *wv = w[0];
                lum[i] += luma([tone(&w)[0] * m[0], tone(&w)[1] * m[1], tone(&w)[2] * m[2]]) / ny as f64;
            }
            let cross_at = |t: f64| (1..nx).find(|&i| wr[i - 1] < t && wr[i] >= t).map(|i| i as f64 * dx);
            if let (Some(a), Some(b), Some(c)) = (cross_at(0.1), cross_at(0.9), cross_at(0.5)) {
                x10.push(a);
                x90.push(b);
                x50.push(c);
            }
        }
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        let band_m = mean(&x90) - mean(&x10);
        let band_deg = (slope_at(mean(&x90)) - slope_at(mean(&x10))).to_degrees();
        let m50 = mean(&x50);
        let rms = (x50.iter().map(|x| (x - m50) * (x - m50)).sum::<f64>() / x50.len() as f64).sqrt();
        let corr = if rms < 1e-9 {
            f64::NAN
        } else {
            let var = rms * rms;
            (1..x50.len())
                .find(|&l| {
                    let c: f64 = (0..x50.len() - l).map(|i| (x50[i] - m50) * (x50[i + l] - m50)).sum::<f64>() / (x50.len() - l) as f64;
                    c / var < (-1.0f64).exp()
                })
                .map(|l| l as f64 * dy)
                .unwrap_or(f64::NAN)
        };
        let (lo, hi) = (lum[0], lum[nx - 1]);
        let at = |t: f64| (1..nx).find(|&i| (lum[i] - lo) / (hi - lo) >= t).map(|i| i as f64 * dx).unwrap_or(f64::NAN);
        println!("{patch},{band_deg:.1},{band_m:.1},{rms:.2},{corr:.1},{:.1}", at(0.9) - at(0.1));
    }
}

fn crest(lines: usize) {
    crest_with(&[(Method::Today(Frame::Blend), "today"), (Method::Today(Frame::Hard), "control-hard-switch")], lines, 0.002, 2.0, 1.5);
}

/// The crest statistic at `pitch` (and the same footprint) over `-half..half` metres across the crest, the flanks beyond `flank` metres.
fn crest_with(methods: &[(Method, &str)], lines: usize, pitch: f64, half: f64, flank_m: f64) {
    println!("## REQ-4 frame flips at crests: flanks of slope phi meeting in a 1 m zone; lit pairs at {pitch} m (the same footprint) over the zone, the flanks beyond {flank_m} m, and the contrast at the zone's middle over the flanks'");
    println!("method,place,phi_deg,crest_az_deg,zone_over2_pct,zone_max,flank_over2_pct,flank_max,contrast_mid_ratio");
    let climate = AlbedoParams::EARTH.albedo(8.0, 900.0, 0.5, 1500.0);
    for &(method, mname) in methods {
        let albedo = base_albedo(method, climate);
        let mut worst_by_place: Vec<String> = Vec::new();
        for (pname, d) in places() {
            let (east, north) = frame_at(d);
            for phi in [30.0, 45.0, 60.0, 80.0f64] {
                let (mut zo, mut zmax, mut fo, mut fmax, mut cmin) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, f64::MAX);
                let mut cases = 0;
                for k in 0..6 {
                    let az = (k as f64 * 30.0).to_radians();
                    let along = add(mul(east, az.cos()), mul(north, az.sin()));
                    let across = cross(d, along);
                    let ph = phi.to_radians();
                    let n_of = |s: f64| {
                        let t = ((s + 0.5) / 1.0).clamp(0.0, 1.0);
                        let a = unit(add(mul(d, ph.cos()), mul(across, -ph.sin())));
                        let b = unit(add(mul(d, ph.cos()), mul(across, ph.sin())));
                        unit(add(mul(a, 1.0 - t), mul(b, t)))
                    };
                    let steps: Vec<f64> = (0..(2.0 * half / pitch) as usize).map(|i| -half + i as f64 * pitch).collect();
                    let (mut zone, mut flank) = (Vec::new(), Vec::new());
                    let mut stds = vec![0.0; steps.len()];
                    let mut rng = Rng(99 + k);
                    for _ in 0..lines {
                        let t0 = rng.next() * 50.0;
                        let vals: Vec<(V3, f64)> = steps
                            .iter()
                            .map(|&s| {
                                let z = -(s.abs() - 0.5).max(0.0) * ph.tan();
                                let p = add(mul(d, R + z), add(mul(across, s), mul(along, t0)));
                                let n = n_of(s);
                                let (m, ns) = pattern(method, p, n, d, ROCK, pitch, p, along, across);
                                (lit(ns, d, east, albedo, m), luma(m))
                            })
                            .collect();
                        for i in 1..steps.len() - 2 {
                            let v = pair_stat([vals[i - 1].0, vals[i].0, vals[i + 1].0, vals[i + 2].0]);
                            if steps[i].abs() <= 0.6 {
                                zone.push(v);
                            } else if steps[i].abs() >= flank_m {
                                flank.push(v);
                            }
                        }
                        for (i, v) in vals.iter().enumerate() {
                            stds[i] += v.1 * v.1;
                        }
                        let _ = &vals;
                    }
                    // the contrast: the pattern's standard deviation over the lines at each step (recomputed with the mean)
                    let mut rng = Rng(99 + k);
                    let mut sum = vec![0.0; steps.len()];
                    for _ in 0..lines {
                        let t0 = rng.next() * 50.0;
                        for (i, &s) in steps.iter().enumerate() {
                            let z = -(s.abs() - 0.5).max(0.0) * ph.tan();
                            let p = add(mul(d, R + z), add(mul(across, s), mul(along, t0)));
                            sum[i] += luma(pattern(method, p, n_of(s), d, ROCK, pitch, p, along, across).0);
                        }
                    }
                    let sd: Vec<f64> =
                        (0..steps.len()).map(|i| (stds[i] / lines as f64 - (sum[i] / lines as f64).powi(2)).max(0.0).sqrt()).collect();
                    let far: f64 = (0..steps.len()).filter(|&i| steps[i].abs() >= flank_m).map(|i| sd[i]).sum::<f64>()
                        / steps.iter().filter(|s| s.abs() >= flank_m).count() as f64;
                    // the contrast in the middle of the zone (where the planes' weights cross, |s| < 0.1 m) over the far flanks', as means (a minimum of noisy estimates is biased low)
                    let mid: Vec<f64> = (0..steps.len()).filter(|&i| steps[i].abs() < 0.1).map(|i| sd[i]).collect();
                    let zmin = mid.iter().sum::<f64>() / mid.len() as f64;
                    let share = |v: &[f64]| 100.0 * v.iter().filter(|&&x| x > 2.0).count() as f64 / v.len() as f64;
                    zo = zo.max(share(&zone));
                    fo = fo.max(share(&flank));
                    zmax = zmax.max(zone.iter().copied().fold(0.0, f64::max));
                    fmax = fmax.max(flank.iter().copied().fold(0.0, f64::max));
                    cmin = cmin.min(zmin / far.max(1e-12));
                    cases += 1;
                }
                worst_by_place.push(format!("{mname},{pname},{phi},0-150,{zo:.2},{zmax:.2},{fo:.2},{fmax:.2},{cmin:.3}"));
                let _ = cases;
            }
        }
        for l in worst_by_place {
            println!("{l}");
        }
    }
}

fn bedding(points: usize) {
    bedding_with(&[(Method::Today(Frame::Blend), "today"), (Method::Bedded, "control-bedded")], points);
}

fn bedding_with(methods: &[(Method, &str)], points: usize) {
    println!("## REQ-5 bedded rock under rotation: coherence and the angle of the dominant gradient to the dip, over 12 azimuths");
    println!("method,place,dip_deg,coherence_p50,coherence_min,angle_p95_deg");
    for &(method, mname) in methods {
        for (pname, d) in places() {
            for dip in [45.0, 60.0, 75.0, 90.0f64] {
                let (mut coh, mut ang) = (Vec::new(), Vec::new());
                for k in 0..12 {
                    let az = (k as f64 * 30.0).to_radians();
                    let (n, e1, e2) = tilted(d, dip.to_radians(), az);
                    let (_, c, a) = structure(method, mul(d, R), n, d, e1, e2, ROCK, points, 31 + k);
                    coh.push(c);
                    ang.push(a);
                }
                println!("{mname},{pname},{dip},{:.3},{:.3},{:.1}", pct(&mut coh.clone(), 0.5), pct(&mut coh, 0.0), pct(&mut ang, 0.95));
            }
        }
    }
}

fn continuity() {
    println!(
        "## REQ-6 projection continuity: the pattern from the tiles of two faces (cube edges) and of two levels, at the same world point"
    );
    println!("case,points,max_abs_dP,max_lit_diff_8bit");
    let map = &TangentWarp;
    let albedo = AlbedoParams::EARTH.albedo(8.0, 900.0, 0.8, 1500.0);
    // the shader's anchor of a tile: the integer cell and fraction of the tile origin at 1/32 m, plus the tile-local offset
    let from_tile = |id: TileId, p: V3, n: V3, up: V3| -> (V3, V3) {
        let o = id.center_direction(map);
        let origin = mul([o.x, o.y, o.z], R);
        let (cell, frac) = anchor(origin);
        let local = sub(p, mul(add([cell[0] as f64, cell[1] as f64, cell[2] as f64], frac), 1.0 / 32.0));
        let coef = DetailCoefficients::EARTH;
        let ax = axes(n, Frame::Blend);
        let mut m = tint(&ROCK, [1.0, 1.0, 0.0, 1.0], [1.0, 1.0], [1.0; 3]);
        let mut slope = [0.0; 3];
        for (i, &(shift, k)) in [(9u32, 0u32), (6, 1), (3, 2), (0, 3)].iter().enumerate() {
            let o = octave(cell, frac, local, 0.002, shift, k, ax);
            let c = coef.octaves[i];
            m = add(m, mul(tint(&ROCK, [c.albedo[0], c.albedo[1], 0.0, c.albedo[2]], [c.scree[0], c.wet[0]], c.grass), o[3]));
            slope = add(slope, mul([o[0], o[1], o[2]], c.tilt[0]));
        }
        let mo = m.map(|x| 1.0 + STRENGTH * (x.max(0.2) - 1.0));
        let tang = sub(slope, mul(n, dot(slope, n)));
        let _ = up;
        (mo, unit(sub(n, mul(tang, STRENGTH))))
    };
    let mut rng = Rng(5);
    for (case, level_pair) in
        [("cube-edge, level 14", false), ("cube-edge, level 17", false), ("level 13 vs 14", true), ("level 16 vs 17", true)]
    {
        let (mut dp, mut dl) = (0.0f64, 0.0f64);
        let n_pts = 2000;
        for _ in 0..n_pts {
            let t = rng.next() * 1.6 - 0.8;
            let (dir, lv) = if level_pair {
                (unit([0.3 + 0.2 * t, 0.1, 1.0]), if case.starts_with("level 13") { 13u8 } else { 16u8 })
            } else {
                (unit([1.0, t, 1.0]), if case.ends_with("14") { 14u8 } else { 17u8 })
            };
            let dv = Vec3::new(dir[0], dir[1], dir[2]);
            let a = TileId::from_direction(map, dv, lv);
            let b = if level_pair {
                TileId::from_direction(map, dv, lv + 1)
            } else {
                // the tile across the face edge that holds the point's mirror: the neighbour of `a` on the other face
                let mut other = a;
                for side in planet_core::Side::ALL {
                    let nb = a.neighbor(map, side);
                    if nb.face() != a.face() {
                        other = nb;
                    }
                }
                other
            };
            let up = dir;
            let (east, _) = frame_at(up);
            let p = mul(dir, R);
            let (ma, na) = from_tile(a, p, up, up);
            let (mb, nb) = from_tile(b, p, up, up);
            dp = dp.max((luma(ma) - luma(mb)).abs());
            let (la, lb) = (lit(na, up, east, albedo, ma), lit(nb, up, east, albedo, mb));
            dl = dl.max((0..3).map(|k| (la[k] - lb[k]).abs()).fold(0.0, f64::max));
        }
        println!("{case},{n_pts},{dp:.3e},{dl:.3e}");
    }
}

fn drift(points: usize) {
    println!("## REQ-7 luminance drift over altitude: mean lit luminance (linear) at footprints 2 mm to 100 m, against 100 m");
    println!("material,slope_deg,max_rel_drift_pct,at_foot_m,near_2mm_rel_pct");
    let (_, d) = places()[2];
    for (w, wname, crack_off) in
        [(ROCK, "rock", false), (ROCK, "rock-no-crack", true), (GRASS, "grass", false), (SOIL, "soil", false), (SCREE, "scree", false)]
    {
        CRACK_OFF.store(crack_off, std::sync::atomic::Ordering::Relaxed);
        for slope in [0.0, 30.0f64] {
            let (n, e1, e2) = tilted(d, slope.to_radians(), 0.7);
            let (east, _) = frame_at(d);
            let sun = unit(add(mul(d, 0.5), mul(east, 0.866)));
            let base = AlbedoParams::EARTH.albedo(8.0, 900.0, n[0] * d[0] + n[1] * d[1] + n[2] * d[2], 1500.0);
            let feet: Vec<f64> = (0..17).map(|i| 0.002 * (100.0f64 / 0.002).powf(i as f64 / 16.0)).collect();
            let means: Vec<f64> = feet
                .iter()
                .map(|&foot| {
                    let mut rng = Rng(17);
                    let mut s = 0.0;
                    for _ in 0..points {
                        let p = add(mul(d, R), add(mul(e1, rng.next() * 64.0), mul(e2, rng.next() * 64.0)));
                        let (m, ns) = pattern(Method::Today(Frame::Blend), p, n, d, w, foot, p, e1, e2);
                        s += luma([base[0] * m[0], base[1] * m[1], base[2] * m[2]]) * dot(ns, sun).max(0.0);
                    }
                    s / points as f64
                })
                .collect();
            let far = *means.last().unwrap();
            let (mut worst, mut at) = (0.0f64, 0.0);
            for (i, m) in means.iter().enumerate() {
                let r = 100.0 * (m / far - 1.0);
                if r.abs() > worst.abs() {
                    worst = r;
                    at = feet[i];
                }
            }
            println!("{wname},{slope},{worst:.2},{at:.3},{:.2}", 100.0 * (means[0] / far - 1.0));
        }
    }
    CRACK_OFF.store(false, std::sync::atomic::Ordering::Relaxed);
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let what = a.first().map(String::as_str).unwrap_or("all").to_string();
    let points = a.iter().position(|x| x == "--points").map(|i| a[i + 1].parse().unwrap()).unwrap_or(4000usize);
    let all = what == "all";
    if all || what == "stretch" {
        stretch_planes();
        stretch(points);
    }
    if all || what == "repeat" {
        repeat();
    }
    if all || what == "edge" {
        edge();
    }
    if all || what == "crest" {
        crest(60);
    }
    if all || what == "bedding" {
        bedding(points);
    }
    if all || what == "continuity" {
        continuity();
    }
    if all || what == "drift" {
        drift(points);
    }
    if what == "e5" || what.starts_with("e5-") {
        e5m::run(&what, points);
    }
    if what == "e4" || what.starts_with("e4-") {
        e4::run(&what, points);
    }
}
