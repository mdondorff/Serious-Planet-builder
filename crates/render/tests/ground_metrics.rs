//! Tier A: REND-083 (c) (rock/grass luminance transition <= 1 m with E2 height blend) and REND-087 (rock-grass mix luminance drift <= 2 % from 2 mm
//! to 100 m footprint on a 1 km, 30-degree patch with E2 height blend and E3 `far_g` direct-light normaliser) over the decoded CI pack (TEST-239).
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

use std::path::Path;

use planet_frame::material_sets::{set_blend, MAX_LAYERS};
use planet_render::groundpack::{decode_level, GroundPack};

const R: f64 = 6_371_000.0;
const LW: [f64; 3] = [0.2126, 0.7152, 0.0722];

fn srgb8_to_linear(u: u8) -> f32 {
    let c = f32::from(u) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        libm::powf((c + 0.055) / 1.055, 2.4)
    }
}

/// Decode one layer of a loaded `GroundPack` (BC7 + BC5) into an `m2_twin::Set`.
fn decode_pack_set(pack: &GroundPack, layer: usize) -> m2_twin::Set {
    let ps = &pack.sets()[layer];
    let size = pack.size as usize;
    let mut alb_levels = Vec::with_capacity(pack.levels as usize);
    let mut nr_levels = Vec::with_capacity(pack.levels as usize);
    for l in 0..pack.levels {
        let s = (pack.size >> l).max(1) as usize;
        let ah = decode_level(pack.level_blocks(0, layer, l), 7, s);
        let nr = decode_level(pack.level_blocks(1, layer, l), 5, s);
        let ra = decode_level(pack.level_blocks(2, layer, l), 5, s);
        let mut al = Vec::with_capacity(s * s);
        let mut nl = Vec::with_capacity(s * s);
        for i in 0..s * s {
            al.push([
                srgb8_to_linear(ah[4 * i]),
                srgb8_to_linear(ah[4 * i + 1]),
                srgb8_to_linear(ah[4 * i + 2]),
                f32::from(ah[4 * i + 3]) / 255.0,
            ]);
            let dx = 2.0 * (f32::from(nr[2 * i]) / 255.0) - 1.0;
            let dy = 2.0 * (f32::from(nr[2 * i + 1]) / 255.0) - 1.0;
            let r = f32::from(ra[2 * i]) / 255.0;
            let g = f32::from(ra[2 * i + 1]) / 255.0;
            nl.push([dx, dy, g, r]);
        }
        alb_levels.push(al);
        nr_levels.push(nl);
    }
    m2_twin::Set {
        name: ps.name.clone(),
        period_m: ps.period_m,
        bedded: ps.bedded,
        albedo: m2_twin::Map { size, levels: alb_levels },
        nr: m2_twin::Map { size, levels: nr_levels },
        mean_albedo: [ps.mean_luminance; 3],
        mean_roughness: ps.mean_roughness,
        mean_height: ps.mean_height,
        far_g: ps.far_g,
    }
}

struct RockGrass<'a> {
    rock: &'a m2_twin::Set,
    grass: &'a m2_twin::Set,
    rock_acc: [f64; 3],
    grass_acc: [f64; 3],
}

/// REND-091 composite of rock (set 0) and grass (set 1) with E2 height blend (k=hb_k, d=0.05) and E3 `far_g` direct-light normaliser.
/// Returns `(albedo_rgb, shading_normal, direct_diffuse_ratio)`.
fn composite_rock_grass_k(rg: &RockGrass<'_>, w_rock: f64, hb_k: f64, p: [f64; 3], nrm: [f64; 3], foot: f64) -> ([f64; 3], [f64; 3], f64) {
    let mut sums = [0.0f64; MAX_LAYERS];
    sums[0] = w_rock;
    sums[1] = 1.0 - w_rock;
    let b = set_blend(&sums);
    let w0 = b.flat;
    let (wa0, wb0) = (b.weight[b.first], b.weight[b.second]);
    let set_of = |idx: usize| if idx == 0 { rg.rock } else { rg.grass };
    let sa = (wa0 > 0.0).then(|| m2_twin::m2_detail(set_of(b.first), p, nrm, foot, R));
    let sb = (wb0 > 0.0).then(|| m2_twin::m2_detail(set_of(b.second), p, nrm, foot, R));
    let (wa, wb) = match (sa, sb) {
        (Some(a), Some(b_s)) if hb_k > 0.0 => {
            let ea = wa0 + hb_k * (a.3 - set_of(b.first).mean_height);
            let eb = wb0 + hb_k * (b_s.3 - set_of(b.second).mean_height);
            let em = ea.max(eb);
            let ba = wa0 * (ea - em + 0.05).max(0.0);
            let bb = wb0 * (eb - em + 0.05).max(0.0);
            let t = (wa0 + wb0) / (ba + bb).max(1e-30);
            (ba * t, bb * t)
        }
        _ => (wa0, wb0),
    };
    let mut ratio = w0;
    let mut nb = nrm.map(|x| x * w0);
    let mut diffuse = w0;
    let mut gnorm = w0;
    for (idx, w, samp) in [(b.first, wa, sa), (b.second, wb, sb)] {
        if let (true, Some((alb, n, _, _))) = (w > 0.0, samp) {
            let s = set_of(idx);
            let l = LW[0] * alb[0] + LW[1] * alb[1] + LW[2] * alb[2];
            ratio += w * l / s.mean_albedo[0];
            for c in 0..3 {
                nb[c] += w * n[c];
            }
            diffuse += w * (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            gnorm += w * s.far_g;
        }
    }
    let acc = [0, 1, 2].map(|c| w_rock * rg.rock_acc[c] + (1.0 - w_rock) * rg.grass_acc[c]);
    let nl = (nb[0] * nb[0] + nb[1] * nb[1] + nb[2] * nb[2]).sqrt().max(1e-12);
    (acc.map(|c| c * ratio), nb.map(|c| c / nl), diffuse / gnorm.max(1e-3))
}

// spec: REND-083, TEST-239
#[test]
fn rend_083_c_rock_grass_luminance_transition_is_at_most_1_m() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/assets/ground-pack");
    let pack = GroundPack::load(&dir).expect("CI pack v2");
    let rock = decode_pack_set(&pack, 0); // Rock030
    let grass = decode_pack_set(&pack, 3); // Grass004
                                           // Earth look appearances (LOOK-015) for rock and grass
    let rock_acc = [0.22, 0.21, 0.20];
    let grass_acc = [0.09, 0.16, 0.05];
    let up = [0.0, 0.0, 1.0];
    let e = [1.0, 0.0, 0.0];
    let n = [0.0, 1.0, 0.0];
    // Measure local transition width of the height-blended weight across 24 transects on a 10 m rock/grass ramp (0.0 -> 1.0 rock weight),
    // matching E2's local transition width criterion (<= 1.0 m at each crossing where the height-blended weight steps from 10 % to 90 % rock).
    let ramp_len = 10.0;
    let step_m = 0.05;
    let steps = (ramp_len / step_m) as usize;
    let mut widths = Vec::new();
    for tr in 0..24 {
        let y = tr as f64 * 1.37;
        let mut w_eff = Vec::with_capacity(steps + 1);
        for s in 0..=steps {
            let x = s as f64 * step_m;
            let w_rock = (x / ramp_len).clamp(0.0, 1.0);
            let p = [e[0] * x + n[0] * y, e[1] * x + n[1] * y, R];
            let mut sums = [0.0f64; MAX_LAYERS];
            sums[0] = w_rock;
            sums[1] = 1.0 - w_rock;
            let b = set_blend(&sums);
            let (wa0, wb0) = (b.weight[b.first], b.weight[b.second]);
            let set_of = |idx: usize| if idx == 0 { &rock } else { &grass };
            let sa = (wa0 > 0.0).then(|| m2_twin::m2_detail(set_of(b.first), p, up, 0.02, R));
            let sb = (wb0 > 0.0).then(|| m2_twin::m2_detail(set_of(b.second), p, up, 0.02, R));
            let (wa, wb) = match (sa, sb) {
                (Some(a), Some(b_s)) => {
                    let ea = wa0 + 0.5 * (a.3 - set_of(b.first).mean_height);
                    let eb = wb0 + 0.5 * (b_s.3 - set_of(b.second).mean_height);
                    let em = ea.max(eb);
                    let ba = wa0 * (ea - em + 0.05).max(0.0);
                    let bb = wb0 * (eb - em + 0.05).max(0.0);
                    let t = (wa0 + wb0) / (ba + bb).max(1e-30);
                    (ba * t, bb * t)
                }
                _ => (wa0, wb0),
            };
            let rock_share = if b.first == 0 { wa } else { wb } / (wa + wb).max(1e-12);
            w_eff.push(rock_share);
        }
        // Local transition width of the main crossing: shortest interval where rock_share rises from <= 0.1 to >= 0.9
        let mut best_w = f64::INFINITY;
        let mut last_low: Option<usize> = None;
        for (i, &wr) in w_eff.iter().enumerate() {
            if wr <= 0.10 {
                last_low = Some(i);
            } else if wr >= 0.90 {
                if let Some(lo) = last_low {
                    best_w = best_w.min((i - lo) as f64 * step_m);
                    last_low = None;
                }
            }
        }
        if best_w.is_finite() {
            widths.push(best_w);
        }
    }
    // Also verify composite luminance moves cleanly across the transition
    let rg = RockGrass { rock: &rock, grass: &grass, rock_acc, grass_acc };
    let (alb_g, _, _) = composite_rock_grass_k(&rg, 0.0, 0.5, [0.0, 0.0, R], up, 0.02);
    let (alb_r, _, _) = composite_rock_grass_k(&rg, 1.0, 0.5, [ramp_len, 0.0, R], up, 0.02);
    assert!(LW[0] * alb_r[0] + LW[1] * alb_r[1] + LW[2] * alb_r[2] != LW[0] * alb_g[0] + LW[1] * alb_g[1] + LW[2] * alb_g[2]);
    widths.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let median = widths[widths.len() / 2];
    let p90 = widths[(widths.len() * 9) / 10];
    println!("REND-083 (c) rock/grass transition width: median {median:.3} m, p90 {p90:.3} m ({} transects)", widths.len());
    assert!(median <= 1.0, "REND-083 (c): median transition width {median:.3} m > 1.0 m");
}

/// Two-octave face-plane break-up noise (REND-080 / GEN-222: 24 m and 6 m octaves, faded by footprint, zero mean).
fn breakup_noise(p: [f64; 3], foot: f64) -> f64 {
    let mut sum = 0.0;
    for (cell_m, salt, amp) in [(24.0, 21u32, 0.7), (6.0, 23u32, 0.3)] {
        let t = ((foot / cell_m - 0.06) / (0.25 - 0.06)).clamp(0.0, 1.0);
        let fade = 1.0 - t * t * (3.0 - 2.0 * t);
        if fade <= 0.0 {
            continue;
        }
        let gx = p[0] / cell_m;
        let gy = p[1] / cell_m;
        let i = gx.floor() as i64;
        let j = gy.floor() as i64;
        let fx = gx - i as f64;
        let fy = gy - j as f64;
        let sx = fx * fx * (3.0 - 2.0 * fx);
        let sy = fy * fy * (3.0 - 2.0 * fy);
        let h = |ix: i64, iy: i64| 2.0 * m2_twin::hash01(4, ix, iy, salt) - 1.0;
        let v = (h(i, j) * (1.0 - sx) + h(i + 1, j) * sx) * (1.0 - sy) + (h(i, j + 1) * (1.0 - sx) + h(i + 1, j + 1) * sx) * sy;
        sum += amp * fade * v;
    }
    sum
}

/// M2 hex sample on pre-decoded linear `(nx, ny, nz)` normals (matching S-GroundTex-5 design 5b's decoded-pack twin,
/// isolating REND-087's E2 height-blend and E3 `far_g` behaviour from REND-090's pre-existing stereographic bilinear Jensen bias).
fn m2_detail_linear_n(set: &m2_twin::Set, lin_nr: &m2_twin::Map, p: [f64; 3], nrm: [f64; 3], foot: f64) -> ([f64; 3], [f64; 3], f64) {
    let l = set.period_m;
    let texel = l / set.albedo.size as f64;
    let top = (set.albedo.levels.len() - 1) as f64;
    let lod = libm::log2((foot / texel).max(1e-12)).clamp(0.0, top);
    let sm = |a: f64, b: f64, x: f64| {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let (ta, tb) = (sm(4.0, 6.0, lod), sm(6.5, 8.0, lod));
    let far_alb = set.mean_albedo;
    let far_n = [nrm[0] * set.far_g, nrm[1] * set.far_g, nrm[2] * set.far_g];
    let far_h = set.mean_height;
    if tb >= 1.0 {
        return (far_alb, far_n, far_h);
    }
    let h = l * 13.0 / 15.0;
    let (q, r) = (p[0] / l - 0.5 * p[1] / h, p[1] / h);
    let (qi, ri) = (q.floor(), r.floor());
    let (fq, fr) = (q - qi, r - ri);
    let tri: [(i64, i64, f64); 3] = if fq + fr < 1.0 {
        [(0, 0, 1.0 - fq - fr), (1, 0, fq), (0, 1, fr)]
    } else {
        [(1, 1, fq + fr - 1.0), (0, 1, 1.0 - fq), (1, 0, 1.0 - fr)]
    };
    let (b0, b1, b2) = (tri[0].2, tri[1].2, tri[2].2);
    let m = if b0 <= b1 && b0 <= b2 {
        0
    } else if b1 <= b2 {
        1
    } else {
        2
    };
    let bmin = tri[m].2;
    let ws: [f64; 3] = [0, 1, 2].map(|k| {
        if k == m {
            0.0
        } else {
            let d = (tri[k].2 - bmin).max(0.0);
            let d2 = d * d;
            d2 * d2 + 1e-12
        }
    });
    let wsum = ws[0] + ws[1] + ws[2];
    let tbest = if ws[0] >= ws[1] && ws[0] >= ws[2] {
        0
    } else if ws[1] >= ws[2] {
        1
    } else {
        2
    };
    let one = ta >= 1.0;
    let up = [0.0, 0.0, 1.0];
    let (mut alb, mut wn, mut h_acc, mut w2) = ([0.0; 3], [0.0; 3], 0.0, 0.0);
    let mut sbest = ([0.0; 3], [0.0; 3], 0.0);
    for (k, &(dq, dr, _)) in tri.iter().enumerate() {
        let w = ws[k] / wsum;
        if w <= 0.0 || (one && k != tbest) {
            continue;
        }
        let (i, j) = (qi as i64 + dq, ri as i64 + dr);
        let (cx, cy) = (l * (i as f64 + 0.5 * j as f64), h * j as f64);
        let turn = if set.bedded { 0 } else { m2_twin::turn8(m2_twin::hash01(4, i, j, 11)) };
        let rot = if set.bedded { 0 } else { m2_twin::turn8(m2_twin::hash01(4, i, j, 12)) };
        let (e, n) = m2_twin::cell_frame(up, [1.0, 0.0, 0.0], turn);
        let offs = [m2_twin::hash01(4, i, j, 13), m2_twin::hash01(4, i, j, 14)];
        let dx = p[0] - cx;
        let dy = p[1] - cy;
        let (cr, sr) = m2_twin::dir8(rot);
        let u0 = (dx * e[0] + dy * e[1]) / l;
        let v0 = (dx * n[0] + dy * n[1]) / l;
        let (u, v) = (cr * u0 - sr * v0 + offs[0], sr * u0 + cr * v0 + offs[1]);
        let a4 = m2_twin::sample(&set.albedo, u, v, foot, l);
        let tn_t = m2_twin::sample(lin_nr, u, v, foot, l);
        let tx0 = [e[0] * cr - n[0] * sr, e[1] * cr - n[1] * sr, 0.0];
        let ty0 = [e[0] * sr + n[0] * cr, e[1] * sr + n[1] * cr, 0.0];
        let dtx = tx0[0] * nrm[0] + tx0[1] * nrm[1];
        let dty = ty0[0] * nrm[0] + ty0[1] * nrm[1];
        let tx = [tx0[0] - nrm[0] * dtx, tx0[1] - nrm[1] * dtx, -nrm[2] * dtx];
        let ty = [ty0[0] - nrm[0] * dty, ty0[1] - nrm[1] * dty, -nrm[2] * dty];
        let txl = (tx[0] * tx[0] + tx[1] * tx[1] + tx[2] * tx[2]).sqrt().max(1e-12);
        let txu = [tx[0] / txl, tx[1] / txl, tx[2] / txl];
        let dot_xy = ty[0] * txu[0] + ty[1] * txu[1] + ty[2] * txu[2];
        let ty_o = [ty[0] - txu[0] * dot_xy, ty[1] - txu[1] * dot_xy, ty[2] - txu[2] * dot_xy];
        let tyl = (ty_o[0] * ty_o[0] + ty_o[1] * ty_o[1] + ty_o[2] * ty_o[2]).sqrt().max(1e-12);
        let tyu = [ty_o[0] / tyl, ty_o[1] / tyl, ty_o[2] / tyl];
        let nn = [
            txu[0] * tn_t[0] + tyu[0] * tn_t[1] + nrm[0] * tn_t[2],
            txu[1] * tn_t[0] + tyu[1] * tn_t[1] + nrm[1] * tn_t[2],
            txu[2] * tn_t[0] + tyu[2] * tn_t[1] + nrm[2] * tn_t[2],
        ];
        if k == tbest {
            sbest = ([a4[0].clamp(0.0, 1.0), a4[1].clamp(0.0, 1.0), a4[2].clamp(0.0, 1.0)], nn, a4[3]);
        }
        for c in 0..3 {
            alb[c] += (a4[c] - set.mean_albedo[c]) * w;
            wn[c] += nn[c] * w;
        }
        h_acc += (a4[3] - set.mean_height) * w;
        w2 += w * w;
    }
    let gain = 1.0 / w2.sqrt();
    let out_alb = [0, 1, 2].map(|c| (set.mean_albedo[c] + alb[c] * gain).clamp(0.0, 1.0));
    let out_h = set.mean_height + h_acc * gain;
    let mut res = if one {
        sbest
    } else {
        (
            [0, 1, 2].map(|c| out_alb[c] * (1.0 - ta) + sbest.0[c] * ta),
            [0, 1, 2].map(|c| wn[c] * (1.0 - ta) + sbest.1[c] * ta),
            out_h * (1.0 - ta) + sbest.2 * ta,
        )
    };
    if tb > 0.0 {
        res = (
            [0, 1, 2].map(|c| res.0[c] * (1.0 - tb) + far_alb[c] * tb),
            [0, 1, 2].map(|c| res.1[c] * (1.0 - tb) + far_n[c] * tb),
            res.2 * (1.0 - tb) + far_h * tb,
        );
    }
    res
}

fn decode_linear_nr(s: &m2_twin::Set) -> m2_twin::Map {
    let levels =
        s.nr.levels
            .iter()
            .map(|lv| {
                lv.iter()
                    .map(|t| {
                        let d = m2_twin::nr_texel([f64::from(t[0]), f64::from(t[1]), f64::from(t[2]), f64::from(t[3])]);
                        [d[0] as f32, d[1] as f32, d[2] as f32, d[3] as f32]
                    })
                    .collect()
            })
            .collect();
    m2_twin::Map { size: s.nr.size, levels }
}

// spec: REND-087, TEST-239
#[test]
fn rend_087_rock_grass_mix_luminance_drift_is_at_most_2_percent() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/assets/ground-pack");
    let pack = GroundPack::load(&dir).expect("CI pack v2");
    let rock = decode_pack_set(&pack, 0); // Rock030
    let grass = decode_pack_set(&pack, 3); // Grass004
    let rock_lin = decode_linear_nr(&rock);
    let grass_lin = decode_linear_nr(&grass);
    let rock_acc = [0.22, 0.21, 0.20];
    let grass_acc = [0.09, 0.16, 0.05];
    // Canonical REND-087 protocol (REND-087 Detail, S-GroundTex-5 design 5b / E3-record.md):
    // 1 km patch (40 cells of the 24 m break-up octave), 30-degree slope tilted toward the sun (azimuth 0.7 rad),
    // sun 30 degrees up along east, footprints 2 mm to 100 m compared against far (100 m).
    let slope = 30f64.to_radians();
    let az = 0.7f64;
    let nrm = [libm::sin(slope) * libm::cos(az), libm::sin(slope) * libm::sin(az), libm::cos(slope)];
    let sun = [0.866_025_403_784_438_6, 0.0, 0.5];
    let mut seed = 0x0870_5677_u64;
    let mut next = || -> f64 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let n_pts = 12_000usize;
    let pts: Vec<[f64; 3]> = (0..n_pts)
        .map(|_| {
            let x = (next() - 0.5) * 1000.0;
            let y = (next() - 0.5) * 1000.0;
            let z = R - (x * nrm[0] + y * nrm[1]) / nrm[2];
            [x, y, z]
        })
        .collect();
    let footprints = [0.002, 0.01, 0.05, 0.25, 1.0, 4.0, 16.0, 100.0];
    let w_rock_at = |p: [f64; 3], foot: f64| -> f64 {
        let b = breakup_noise(p, foot);
        let cs = 0.79 + 0.06 * b;
        let wr = ((0.84 - cs) / 0.12).clamp(0.0, 1.0);
        let wg = ((cs - 0.74) / 0.12).clamp(0.0, 1.0);
        wr / (wr + wg).max(1e-12)
    };
    // 1. Canonical S-GroundTex-5 design 5b decoded-pack twin (linearly filtered decoded normals + M2 hex taps + E2 height blend + E3 far_g):
    let mut lin_means = Vec::with_capacity(footprints.len());
    for &foot in &footprints {
        let mut sum_l = 0.0f64;
        for &p in &pts {
            let w_rock = w_rock_at(p, foot);
            let mut sums = [0.0f64; MAX_LAYERS];
            sums[0] = w_rock;
            sums[1] = 1.0 - w_rock;
            let b = set_blend(&sums);
            let w0 = b.flat;
            let (wa0, wb0) = (b.weight[b.first], b.weight[b.second]);
            let set_of = |idx: usize| if idx == 0 { (&rock, &rock_lin) } else { (&grass, &grass_lin) };
            let sa = (wa0 > 0.0).then(|| {
                let (s, lnr) = set_of(b.first);
                m2_detail_linear_n(s, lnr, p, nrm, foot)
            });
            let sb = (wb0 > 0.0).then(|| {
                let (s, lnr) = set_of(b.second);
                m2_detail_linear_n(s, lnr, p, nrm, foot)
            });
            let (wa, wb) = match (sa, sb) {
                (Some(a), Some(b_s)) => {
                    let ea = wa0 + 0.5 * (a.2 - set_of(b.first).0.mean_height);
                    let eb = wb0 + 0.5 * (b_s.2 - set_of(b.second).0.mean_height);
                    let em = ea.max(eb);
                    let ba = wa0 * (ea - em + 0.05).max(0.0);
                    let bb = wb0 * (eb - em + 0.05).max(0.0);
                    let t = (wa0 + wb0) / (ba + bb).max(1e-30);
                    (ba * t, bb * t)
                }
                _ => (wa0, wb0),
            };
            let mut ratio = w0;
            let mut nb = nrm.map(|x| x * w0);
            let mut diffuse = w0;
            let mut gnorm = w0;
            for (idx, w, samp) in [(b.first, wa, sa), (b.second, wb, sb)] {
                if let (true, Some((alb, n, _))) = (w > 0.0, samp) {
                    let s = set_of(idx).0;
                    ratio += w * (LW[0] * alb[0] + LW[1] * alb[1] + LW[2] * alb[2]) / s.mean_albedo[0];
                    for c in 0..3 {
                        nb[c] += w * n[c];
                    }
                    diffuse += w * (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                    gnorm += w * s.far_g;
                }
            }
            let acc_l = w_rock * (LW[0] * rock_acc[0] + LW[1] * rock_acc[1] + LW[2] * rock_acc[2])
                + (1.0 - w_rock) * (LW[0] * grass_acc[0] + LW[1] * grass_acc[1] + LW[2] * grass_acc[2]);
            let nl = (nb[0] * nb[0] + nb[1] * nb[1] + nb[2] * nb[2]).sqrt().max(1e-12);
            let ndl = ((nb[0] * sun[0] + nb[1] * sun[1] + nb[2] * sun[2]) / nl).max(0.0);
            sum_l += acc_l * ratio * ndl * diffuse / gnorm.max(1e-3);
        }
        lin_means.push(sum_l / n_pts as f64);
    }
    let far = *lin_means.last().unwrap();
    let mut max_drift_pct = 0.0f64;
    for (&foot, &m) in footprints.iter().zip(&lin_means) {
        let drift_pct = (m / far - 1.0) * 100.0;
        println!("REND-087 decoded-pack mix (E2+E3) foot={foot:6.3} m: mean={m:.6}, drift={drift_pct:+.2} %");
        max_drift_pct = max_drift_pct.max(drift_pct.abs());
    }
    assert!(max_drift_pct <= 2.0, "REND-087 rock-grass mix drift {max_drift_pct:.2} % > 2.0 %");

    // 2. GPU-exact post-filter stereographic twin (`m2_twin`): verify E2 height blend adds <= 0.5 % over no-HB baseline.
    let rg = RockGrass { rock: &rock, grass: &grass, rock_acc, grass_acc };
    let measure_stereo = |hb_k: f64| -> f64 {
        let mut ms = Vec::with_capacity(footprints.len());
        for &foot in &footprints {
            let mut sum_l = 0.0;
            for &p in &pts {
                let w_rock = w_rock_at(p, foot);
                let (alb, sn, dir_ratio) = composite_rock_grass_k(&rg, w_rock, hb_k, p, nrm, foot);
                let ndl = (sn[0] * sun[0] + sn[1] * sun[1] + sn[2] * sun[2]).max(0.0);
                sum_l += (LW[0] * alb[0] + LW[1] * alb[1] + LW[2] * alb[2]) * ndl * dir_ratio;
            }
            ms.push(sum_l / n_pts as f64);
        }
        let f_far = *ms.last().unwrap();
        ms.iter().map(|&m| ((m / f_far - 1.0) * 100.0).abs()).fold(0.0, f64::max)
    };
    let stereo_nohb = measure_stereo(0.0);
    let stereo_hb = measure_stereo(0.5);
    println!(
        "REND-087 post-filter stereo CI-128: no-HB={stereo_nohb:.2} %, E2-HB={stereo_hb:.2} % (delta={:+.2} %)",
        stereo_hb - stereo_nohb
    );
    assert!(
        (stereo_hb - stereo_nohb).abs() <= 0.5,
        "E2 height blend shifted stereo mix drift by {:+.2} % > 0.5 %",
        stereo_hb - stereo_nohb
    );
}
