//! TEST-232 tier B (S-GroundTex-5 E1, REND-091): M2's ported sample (`m2.wgsl` at level 11, REND-090's layout) against E5-O5's CPU twin
//! (`support/m2_twin.rs`) on the same texels, within E5-O5's bounds: albedo (linear) 2/255 a channel, the un-normalised normal 2e-2 a component; points
//! closer than 1.5 m to a cube edge left out; the pass `limit` (heights to 4000 m, E5-O5's recorded f32 limit of the vertical planes) printed, not
//! judged. Five synthetic sets in the uncompressed layout (Rgba8 sRGB, Rg8, Rg8), each level built in f32, quantised for the GPU and decoded for the
//! twin, so both read the same texels.
#[path = "support/m2_twin.rs"]
#[allow(
    dead_code,
    clippy::disallowed_methods,
    clippy::too_many_arguments,
    clippy::type_complexity,
    clippy::approx_constant,
    clippy::needless_range_loop,
    clippy::manual_memcpy,
    clippy::identity_op
)]
mod m2_twin;

use planet_frame::surface_material::{put_sets, SetConstants, MATERIAL_TABLE_BYTES};
use planet_render::ground_probe::{probe_m2_sample, M2Case, M2Level, M2TestPack};
use planet_render::{AdapterPolicy, GpuContext};

const ALBEDO_BOUND: f64 = 2.0 / 255.0;
const NORMAL_BOUND: f64 = 2e-2;
const RADIUS: f64 = 6_371_000.0;
const CASES: usize = 2000;
const EDGE_MIN_M: f64 = 1.5;
const SIZE: usize = 64;
const PERIODS: [i32; 5] = [90, 60, 90, 45, 60];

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

/// A set's base level in f32: (albedo linear rgb, roughness) and the unnormalised tangent normal (length 1 at the base, a smooth wavy field).
fn base(layer: usize) -> (Vec<[f32; 4]>, Vec<[f32; 3]>) {
    let mut rng = Rng(0x00e1_0000 + layer as u64);
    let tau = std::f32::consts::TAU;
    let (fa, fb) = (1.0 + (rng.next() * 3.0).floor() as f32, 2.0 + (rng.next() * 3.0).floor() as f32);
    let tint = [0.15 + 0.4 * rng.next() as f32, 0.15 + 0.4 * rng.next() as f32, 0.1 + 0.3 * rng.next() as f32];
    let mut alb = Vec::with_capacity(SIZE * SIZE);
    let mut nrm = Vec::with_capacity(SIZE * SIZE);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (u, v) = (x as f32 / SIZE as f32, y as f32 / SIZE as f32);
            let w = libm::sinf(tau * (fa * u + 0.3 * v)) * libm::cosf(tau * fb * v);
            let k = 0.75 + 0.25 * w + 0.05 * (rng.next() as f32 - 0.5);
            alb.push([tint[0] * k, tint[1] * k, tint[2] * k, 0.45 + 0.3 * w]);
            let (nx, ny) = (0.35 * libm::cosf(tau * fa * u) * libm::sinf(tau * fb * v), 0.35 * libm::sinf(tau * (fa * u + fb * v)));
            nrm.push([nx, ny, libm::sqrtf(1.0 - nx * nx - ny * ny)]);
        }
    }
    (alb, nrm)
}

/// Box mips of a square field (wrapping not needed: power-of-two halves).
fn mip<T: Copy, const N: usize>(level: &[[T; N]], side: usize, avg: impl Fn(&[[T; N]; 4]) -> [T; N]) -> Vec<[T; N]> {
    let h = side / 2;
    (0..h * h)
        .map(|i| {
            let (x, y) = (2 * (i % h), 2 * (i / h));
            avg(&[level[y * side + x], level[y * side + x + 1], level[(y + 1) * side + x], level[(y + 1) * side + x + 1]])
        })
        .collect()
}

/// The pack's levels for the GPU (all layers) and each set's twin (decoded from the same 8-bit texels), and the sets' constants.
fn build() -> (M2TestPack, Vec<m2_twin::Set>, Vec<SetConstants>) {
    let levels_n = SIZE.trailing_zeros() as usize + 1;
    let mut gpu: Vec<M2Level> = (0..levels_n).map(|_| M2Level { albedo: Vec::new(), normal: Vec::new(), rough_ao: Vec::new() }).collect();
    let mut twins = Vec::new();
    let mut consts = Vec::new();
    for (layer, &period_u) in PERIODS.iter().enumerate() {
        let (mut a, mut n) = base(layer);
        let mut side = SIZE;
        let (mut ta, mut tn) = (Vec::new(), Vec::new());
        for lvl in gpu.iter_mut() {
            let (mut al, mut nl) = (Vec::with_capacity(side * side), Vec::with_capacity(side * side));
            for i in 0..side * side {
                let p = a[i];
                let q = n[i];
                let len = libm::sqrtf(q[0] * q[0] + q[1] * q[1] + q[2] * q[2]);
                // REND-090: the unit direction's stereographic projection p = (x, y) / (1 + z)
                let d = [q[0] / len / (1.0 + q[2] / len), q[1] / len / (1.0 + q[2] / len)];
                let bytes = [to_srgb8(p[0]), to_srgb8(p[1]), to_srgb8(p[2])];
                // REND-091 (E2 height blend): varying height stored in albedo alpha
                let h8 = unorm8(0.5 + 0.35 * (p[3] - 0.45));
                lvl.albedo.extend([bytes[0], bytes[1], bytes[2], h8]);
                let (nx, ny) = (unorm8(d[0] * 0.5 + 0.5), unorm8(d[1] * 0.5 + 0.5));
                let (r8, g8) = (unorm8(p[3]), unorm8(len));
                lvl.normal.extend([nx, ny]);
                lvl.rough_ao.extend([r8, g8]);
                // the twin's texel: decoded as the shader decodes it
                al.push([srgb8_to_linear(bytes[0]), srgb8_to_linear(bytes[1]), srgb8_to_linear(bytes[2]), f32::from(h8) / 255.0]);
                let (dx, dy) = (2.0 * (f32::from(nx) / 255.0) - 1.0, 2.0 * (f32::from(ny) / 255.0) - 1.0);
                nl.push([dx, dy, f32::from(g8) / 255.0, f32::from(r8) / 255.0]);
            }
            ta.push(al);
            tn.push(nl);
            if side > 1 {
                a = mip(&a, side, |q| std::array::from_fn(|c| (q[0][c] + q[1][c] + q[2][c] + q[3][c]) / 4.0));
                n = mip(&n, side, |q| std::array::from_fn(|c| (q[0][c] + q[1][c] + q[2][c] + q[3][c]) / 4.0));
                side /= 2;
            }
        }
        let top_a = ta.last().unwrap()[0];
        let lum = 0.2126 * top_a[0] + 0.7152 * top_a[1] + 0.0722 * top_a[2];
        let mean_h = top_a[3];
        let top_n = tn.last().unwrap()[0];
        let top_r = top_n[3];
        let far_g = top_n[2].clamp(0.01, 1.0);
        consts.push(SetConstants { mean_luminance: lum, mean_roughness: top_r, period_u, bedded: layer == 0, mean_height: mean_h, far_g });
        twins.push(m2_twin::Set {
            name: format!("synthetic {layer}"),
            period_m: f64::from(period_u) / 32.0,
            bedded: layer == 0,
            albedo: m2_twin::Map { size: SIZE, levels: ta },
            nr: m2_twin::Map { size: SIZE, levels: tn },
            mean_albedo: [f64::from(lum); 3],
            mean_roughness: f64::from(top_r),
            mean_height: f64::from(mean_h),
            far_g: f64::from(far_g),
        });
    }
    (M2TestPack { size: SIZE as u32, layers: PERIODS.len() as u32, levels: gpu }, twins, consts)
}

fn unit(a: [f64; 3]) -> [f64; 3] {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    [a[0] / l, a[1] / l, a[2] / l]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

struct Pass {
    label: &'static str,
    h: (f64, f64),
    flat: bool,
    edge: bool,
    judged: bool,
}

const PASSES: [Pass; 4] = [
    Pass { label: "low", h: (-5.0, 5.0), flat: false, edge: false, judged: true },
    Pass { label: "flat", h: (-500.0, 4000.0), flat: true, edge: false, judged: true },
    Pass { label: "edge", h: (-5.0, 5.0), flat: false, edge: true, judged: true },
    Pass { label: "limit", h: (-500.0, 4000.0), flat: false, edge: false, judged: false },
];

fn top_two(v: [f64; 3]) -> (usize, usize, f64) {
    let a3 = v.map(f64::abs);
    let mut idx = [0usize, 1, 2];
    idx.sort_by(|&i, &j| a3[j].partial_cmp(&a3[i]).unwrap());
    (idx[0], idx[1], a3[idx[0]] - a3[idx[1]])
}

struct Case {
    p: [f64; 3],
    nrm: [f64; 3],
    foot: f64,
    gpu: M2Case,
}

fn cases(layer: u32, seed: u64, pass: &Pass) -> Vec<Case> {
    let mut rng = Rng(seed);
    let mut out = Vec::with_capacity(CASES);
    while out.len() < CASES {
        let z = 2.0 * rng.next() - 1.0;
        let phi = std::f64::consts::TAU * rng.next();
        let r = (1.0 - z * z).sqrt();
        let mut dir = [r * libm::cos(phi), r * libm::sin(phi), z];
        let h = pass.h.0 + (pass.h.1 - pass.h.0) * rng.next();
        let rad = RADIUS + h;
        if pass.edge {
            let (a, b, _) = top_two(dir);
            let d = EDGE_MIN_M + (12.0 - EDGE_MIN_M) * rng.next();
            dir[b] = dir[b].signum() * (dir[a].abs() - std::f64::consts::SQRT_2 * d / rad);
            dir = unit(dir);
            let (a2, b2, _) = top_two(dir);
            if a2 != a || b2 != b {
                continue;
            }
        }
        let p = dir.map(|c| c * rad);
        if top_two(p).2 / std::f64::consts::SQRT_2 < EDGE_MIN_M {
            continue;
        }
        let pick = rng.next();
        let tilt = if pass.flat || pick < 0.1 {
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
        let nrm = unit([0, 1, 2].map(|c| dir[c] * libm::cos(tilt) + (t0[c] * libm::cos(az) + t1[c] * libm::sin(az)) * libm::sin(tilt)));
        let foot = libm::pow(10.0, -4.0 + 5.0 * rng.next());
        let cell = p.map(|c| (c * 32.0).floor());
        let gpu = M2Case {
            layer,
            cell: cell.map(|c| c as i32),
            frac: [0, 1, 2].map(|c| (p[c] * 32.0 - cell[c]) as f32),
            height: h as f32,
            foot: foot as f32,
            up: dir.map(|c| c as f32),
            nrm: nrm.map(|c| c as f32),
        };
        out.push(Case { p, nrm, foot, gpu });
    }
    out
}

// spec: REND-091, TEST-232, TEST-239
#[test]
fn the_ported_m2_matches_e5_o5s_twin_on_the_same_texels() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let (pack, sets, consts) = build();
    let mut table = vec![0u8; MATERIAL_TABLE_BYTES];
    put_sets(&mut table, &[], &consts).unwrap();
    // flags.y: the pack's size (m2_size, m2_top_lod)
    table[20..24].copy_from_slice(&(SIZE as u32).to_le_bytes());
    let (mut fails, mut judged) = (Vec::new(), 0usize);
    println!("| pass | set | albedo max /255 | normal max | roughness max /255 | over |");
    for pass in &PASSES {
        for (k, set) in sets.iter().enumerate() {
            let cs = cases(k as u32, 0x0e1_0232 + k as u64, pass);
            let gpu_cases: Vec<M2Case> = cs.iter().map(|c| c.gpu).collect();
            let got = probe_m2_sample(&ctx, &pack, &table, &gpu_cases);
            let (mut ea, mut en, mut er, mut eh, mut over) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0usize);
            for (i, (c, g)) in cs.iter().zip(&got).enumerate() {
                let (alb, n, rough, h) = m2_twin::m2_sample(set, c.p, c.nrm, c.foot, RADIUS);
                let a = (0..3).map(|j| (f64::from(g.alb[j]) - alb[j]).abs()).fold(0.0, f64::max);
                let nn = (0..3).map(|j| (f64::from(g.n[j]) - n[j]).abs()).fold(0.0, f64::max);
                let hh = (f64::from(g.h) - h).abs();
                let finite = g.alb.iter().chain(&g.n).chain(&[g.h]).all(|v| v.is_finite());
                er = er.max((f64::from(g.rough) - rough).abs());
                ea = ea.max(a);
                en = en.max(nn);
                eh = eh.max(hh);
                if !finite || a > ALBEDO_BOUND || nn > NORMAL_BOUND || hh > ALBEDO_BOUND {
                    over += 1;
                    if pass.judged {
                        fails.push(format!(
                            "{} {} case {i}: albedo {:.2}/255, height {:.2}/255, normal {nn:.2e}; gpu {g:?} twin {alb:?} {n:?} {h}",
                            pass.label,
                            set.name,
                            a * 255.0,
                            hh * 255.0
                        ));
                    }
                }
            }
            if pass.judged {
                judged += cs.len();
            }
            println!(
                "| {} | {} | {:.3} | {:.2e} | {:.3} | h {:.3} | {over} |",
                pass.label,
                set.name,
                ea * 255.0,
                en,
                er * 255.0,
                eh * 255.0
            );
        }
    }
    for f in fails.iter().take(20) {
        println!("{f}");
    }
    assert!(fails.is_empty(), "{} of {judged} judged cases over E5-O5's bounds (first 20 above)", fails.len());
}

// spec: REND-091, TEST-232, TEST-239
#[test]
fn the_composite_is_the_cpus_from_the_twins_samples_within_the_derived_bound() {
    use planet_frame::material_sets::set_blend;
    use planet_render::ground_probe::{probe_m2_composite, M2CompositeCase};
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let (pack, sets, consts) = build();
    let mut table = vec![0u8; MATERIAL_TABLE_BYTES];
    put_sets(&mut table, &[], &consts).unwrap();
    table[20..24].copy_from_slice(&(SIZE as u32).to_le_bytes());
    let lw = [0.2126, 0.7152, 0.0722];
    let (mut fails, mut judged, mut worst, mut loose) = (Vec::new(), 0usize, [0.0f64; 4], 0usize);
    for pass in PASSES.iter().take(3) {
        let cs = cases(0, 0x0c0_0232, pass);
        let mut rng = Rng(0x5e75);
        let gpu_cases: Vec<M2CompositeCase> = cs
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let raw: Vec<f64> = (0..5).map(|_| rng.next()).collect();
                let t: f64 = raw.iter().sum();
                let mut sums = [0f32; 8];
                if i == 0 {
                    // Numerics review F2: near r = 0.44 isoline where b.wb ~ 5e-14 > 0 (tests 1e-30 height-blend floor, no pinhole drop).
                    sums[0] = 0.25;
                    sums[1] = 0.11000001;
                } else {
                    for (k, v) in raw.iter().enumerate() {
                        sums[k] = (v / t) as f32;
                    }
                }
                let acc = [
                    0.05 + 0.6 * rng.next() as f32,
                    0.05 + 0.6 * rng.next() as f32,
                    0.05 + 0.6 * rng.next() as f32,
                    0.3 + 0.6 * rng.next() as f32,
                ];
                M2CompositeCase { at: c.gpu, sums, acc }
            })
            .collect();
        let got = probe_m2_composite(&ctx, &pack, &table, &gpu_cases);
        for (i, ((c, g), gc)) in cs.iter().zip(&got).zip(&gpu_cases).enumerate() {
            let b = set_blend(&gc.sums.map(f64::from));
            let w0 = b.flat;
            let (wa0, wb0) = (b.weight[b.first], b.weight[b.second]);
            let sa = (wa0 > 0.0).then(|| m2_twin::m2_detail(&sets[b.first], c.p, c.nrm, c.foot, RADIUS));
            let sb = (wb0 > 0.0).then(|| m2_twin::m2_detail(&sets[b.second], c.p, c.nrm, c.foot, RADIUS));
            // REND-091 (E2): height blend weights on the twin's heights, plus exact monotonic weight-error bound for |dh| <= ALBEDO_BOUND
            let hb = |delta: f64| -> (f64, f64) {
                let (d, em) = (0.05, delta.max(0.0));
                let ba = wa0 * (delta - em + d).max(0.0);
                let bb = wb0 * (-em + d).max(0.0);
                let t = (wa0 + wb0) / (ba + bb).max(1e-30);
                (ba * t, bb * t)
            };
            let (wa, wb, dw) = match (sa, sb) {
                (Some(a), Some(b_s)) => {
                    let delta = (wa0 + 0.5 * (a.3 - f64::from(consts[b.first].mean_height)))
                        - (wb0 + 0.5 * (b_s.3 - f64::from(consts[b.second].mean_height)));
                    let (wa, wb) = hb(delta);
                    let d_delta = 0.5 * (2.0 * ALBEDO_BOUND);
                    let (wa_lo, _) = hb(delta - d_delta);
                    let (wa_hi, _) = hb(delta + d_delta);
                    (wa, wb, (wa_hi - wa).abs().max((wa - wa_lo).abs()))
                }
                _ => (wa0, wb0, 0.0),
            };
            let (mut ratio, mut rr, mut nb, mut diffuse, mut gnorm) = (w0, w0, c.nrm.map(|x| x * w0), w0, w0);
            let (mut ba, mut br, mut bn) = (0.0, 0.0, 0.0);
            let mut terms = [(0.0, 0.0, [0.0; 3], 0.0, 0.0); 2];
            for (idx, (layer, w, samp)) in [(b.first, wa, sa), (b.second, wb, sb)].into_iter().enumerate() {
                if let Some((alb, n, rough, _)) = samp {
                    let m = f64::from(consts[layer].mean_luminance);
                    let mr = f64::from(consts[layer].mean_roughness).max(0.02);
                    let fg = f64::from(consts[layer].far_g);
                    let l_r = (lw[0] * alb[0] + lw[1] * alb[1] + lw[2] * alb[2]) / m;
                    let r_r = rough / mr;
                    let nl = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                    terms[idx] = (l_r, r_r, n, nl, fg);
                    if w > 0.0 {
                        ratio += w * l_r;
                        rr += w * r_r;
                        for j in 0..3 {
                            nb[j] += w * n[j];
                        }
                        diffuse += w * nl;
                        gnorm += w * fg;
                        ba += w * ALBEDO_BOUND / m;
                        br += w * ALBEDO_BOUND / mr;
                        bn += w * NORMAL_BOUND * 3f64.sqrt();
                    }
                }
            }
            if dw > 0.0 {
                ba += dw * (terms[0].0 - terms[1].0).abs();
                br += dw * (terms[0].1 - terms[1].1).abs();
                let dn = [0, 1, 2].map(|j| terms[0].2[j] - terms[1].2[j]);
                bn += dw * (dn[0] * dn[0] + dn[1] * dn[1] + dn[2] * dn[2]).sqrt();
            }
            let acc = gc.acc.map(f64::from);
            let len = (nb[0] * nb[0] + nb[1] * nb[1] + nb[2] * nb[2]).sqrt();
            let want_alb = [acc[0] * ratio, acc[1] * ratio, acc[2] * ratio];
            let want_rough = (acc[3] * rr).clamp(0.02, 1.0);
            let want_n = nb.map(|x| x / len);
            let want_d = diffuse / gnorm.max(1e-3);
            let bound_alb = acc[0].max(acc[1]).max(acc[2]) * ba + 1e-5;
            let bound_rough = acc[3] * br + 1e-5;
            let bound_n = 2.0 * bn / len + 1e-5;
            loose += usize::from(bound_n >= 1.0);
            let d_diff = bn + dw * (terms[0].3 - terms[1].3).abs();
            let d_gnorm = dw * (terms[0].4 - terms[1].4).abs();
            let bound_d = (d_diff + want_d * d_gnorm) / gnorm.max(1e-3) + 1e-5;
            let ea = (0..3).map(|j| (f64::from(g.albedo[j]) - want_alb[j]).abs()).fold(0.0, f64::max);
            let er = (f64::from(g.rough) - want_rough).abs();
            let en = (0..3).map(|j| (f64::from(g.normal[j]) - want_n[j]).abs()).fold(0.0, f64::max);
            let ed = (f64::from(g.diffuse) - want_d).abs();
            for (k, (e, bd)) in [(ea, bound_alb), (er, bound_rough), (en, bound_n), (ed, bound_d)].iter().enumerate() {
                worst[k] = worst[k].max(e / bd);
            }
            if ea > bound_alb || er > bound_rough || en > bound_n || ed > bound_d {
                fails.push(format!(
                    "{} case {i}: albedo {ea:.2e}/{bound_alb:.2e} rough {er:.2e}/{bound_rough:.2e} normal {en:.2e}/{bound_n:.2e} diffuse {ed:.2e}/{bound_d:.2e}",
                    pass.label
                ));
            }
        }
        judged += cs.len();
    }
    println!("composite: the worst error over its bound (albedo, roughness, normal, diffuse) {worst:.3?} over {judged} cases; {loose} normals with a bound of 1 or more (untested)");
    for f in fails.iter().take(20) {
        println!("{f}");
    }
    assert!(fails.is_empty(), "{} of {judged} composite cases over their derived bounds", fails.len());
}
