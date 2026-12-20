// spec: GEN-235, GEN-239, TEST-244, TEST-251
// Test-only WGSL compute oracle twin of `planet_generators::local_relief` (ADR 0144 point 9).
// Reads the compiled `ReliefPlan` buffer verbatim (`plan_words`), uses integer lattice/hex anchors plus
// small f32 local offsets (CON-11: no planet-radius floats in the shader), and computes blend powers by
// repeated multiplication (no `pow`). Not part of any renderer pipeline (CON-07, CON-28).

const HEADER_WORDS: u32 = 8u;
const SLOT_WORDS: u32 = 512u;
const MAX_RECIPES: u32 = 8u;
const MAX_FAMILIES_PER_PACK: u32 = 16u;
const PERLIN_SCALE: f32 = 1.85;
const GULLY_TURN: f32 = 0.45;
const TAU: f32 = 6.283185307179586;
const RAD_TO_DEG: f32 = 57.29577951308232;
const SQRT3_HALF: f32 = 0.8660254037844386;

struct PointBase {
    // .xyz = unit up direction d, .w = slope_deg
    d_slope: vec4<f32>,
    // .xyz = tangent fall-line gradient, .w = curvature
    grad_curv: vec4<f32>,
    // lattice[0..4]
    lat0: vec4<f32>,
    // lattice[4..8]
    lat1: vec4<f32>,
    // .x = height_over_sea_m, .y = wf0, .z = wf1, .w = wf2
    meta_f: vec4<f32>,
    // .x = nfaces, .y = face0, .z = face1, .w = face2
    meta_u: vec4<u32>,
    // GEN-222 break-up cell anchor (floor(d * R * 32)) and fractional remainder (CON-11).
    breakup_c: vec4<i32>,
    breakup_f: vec4<f32>,
};

struct NoiseAnchor {
    // .xyz = floor(mat_mul(rot, p) / cell_m) as i32
    cell: vec4<i32>,
    // .xyz = fractional remainder in [0, 1)
    frac: vec4<f32>,
};

struct StampFaceAnchor {
    // .x = qi, .y = ri, .z = face, .w = 0
    qr_i: vec4<i32>,
    // .x = fq, .y = fr, .z = wf, .w = 0.0
    qr_f: vec4<f32>,
    // .xy = fall(qi, ri), .zw = fall(qi + 1, ri)
    fall01: vec4<f32>,
    // .xy = fall(qi, ri + 1), .zw = fall(qi + 1, ri + 1)
    fall23: vec4<f32>,
};

struct Params {
    point_count: u32,
    stride_noise: u32,
    stride_stamp: u32,
    _pad: u32,
    noise_base0: vec4<u32>,
    noise_base1: vec4<u32>,
    stamp_base0: vec4<u32>,
    stamp_base1: vec4<u32>,
};

struct ReliefOut {
    // .x = R (metres), .yzw = 0
    r_meta: vec4<f32>,
    // shares[0..4]
    shares0: vec4<f32>,
    // shares[4..8]
    shares1: vec4<f32>,
};

struct RotationsUniform {
    // 32 fixed 3x3 rotation matrices, 3 rows each (row in .xyz).
    rows: array<vec4<f32>, 96>,
};

@group(0) @binding(0) var<storage, read> plan_words: array<u32>;
@group(0) @binding(1) var<uniform> rotations: RotationsUniform;
@group(0) @binding(2) var<storage, read> pack_meta: array<vec4<u32>>;
@group(0) @binding(3) var<storage, read> pack_texels: array<f32>;
@group(0) @binding(4) var<storage, read> points: array<PointBase>;
@group(0) @binding(5) var<storage, read> noise_anchors: array<NoiseAnchor>;
@group(0) @binding(6) var<storage, read> stamp_anchors: array<StampFaceAnchor>;
@group(0) @binding(7) var<uniform> params: Params;
@group(0) @binding(8) var<storage, read_write> out_buf: array<ReliefOut>;

fn f64_to_f32(lo: u32, hi: u32) -> f32 {
    let sign: u32 = (hi >> 31u) & 1u;
    let exp64: u32 = (hi >> 20u) & 0x7ffu;
    if (exp64 == 0u) {
        return 0.0;
    }
    let exp32: i32 = i32(exp64) - 1023 + 127;
    if (exp32 <= 0) {
        return 0.0;
    }
    if (exp32 >= 255) {
        return select(3.4028235e38, -3.4028235e38, sign != 0u);
    }
    let mant_hi: u32 = hi & 0xfffffu;
    let mant23: u32 = (mant_hi << 3u) | (lo >> 29u);
    let round_bit: u32 = (lo >> 28u) & 1u;
    let sticky: u32 = lo & 0x0fffffffu;
    let round_up: u32 = select(0u, 1u, (round_bit != 0u) && ((sticky != 0u) || ((mant23 & 1u) != 0u)));
    let packed: u32 = ((u32(exp32) << 23u) | mant23) + round_up;
    if ((packed >> 23u) >= 255u) {
        return select(3.4028235e38, -3.4028235e38, sign != 0u);
    }
    return bitcast<f32>((sign << 31u) | packed);
}

fn read_f64(idx: u32) -> f32 {
    return f64_to_f32(plan_words[idx], plan_words[idx + 1u]);
}

fn eval_trapezoid(a: f32, b: f32, c: f32, d: f32, x: f32) -> f32 {
    if (b <= x && x <= c) {
        return 1.0;
    }
    if (a < x && x < b) {
        return (x - a) / (b - a);
    }
    if (c < x && x < d) {
        return (d - x) / (d - c);
    }
    return 0.0;
}

fn read_trap(idx: u32, x: f32) -> f32 {
    if (plan_words[idx] == 0u) {
        return 1.0;
    }
    let a = read_f64(idx + 1u);
    let b = read_f64(idx + 3u);
    let c = read_f64(idx + 5u);
    let d = read_f64(idx + 7u);
    return eval_trapezoid(a, b, c, d, x);
}

fn smoothstep_clamp(a: f32, b: f32, x: f32) -> f32 {
    let t = clamp((x - a) / (b - a), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn hash3(x: i32, y: i32, z: i32, salt: u32) -> u32 {
    var h: u32 = (bitcast<u32>(x) * 0x8da6b343u)
        ^ (bitcast<u32>(y) * 0xd8163841u)
        ^ (bitcast<u32>(z) * 0xcb1ab31fu)
        ^ (salt * 0x9e3779b9u);
    h = h ^ (h >> 16u);
    h = h * 0x7feb352du;
    h = h ^ (h >> 15u);
    h = h * 0x846ca68bu;
    h = h ^ (h >> 16u);
    return h;
}

fn unit_u32(h: u32) -> f32 {
    return f32(h >> 8u) * (1.0 / 16777216.0);
}

fn rot_mul(rot: u32, v: vec3<f32>) -> vec3<f32> {
    let base = (rot & 31u) * 3u;
    let r0 = rotations.rows[base].xyz;
    let r1 = rotations.rows[base + 1u].xyz;
    let r2 = rotations.rows[base + 2u].xyz;
    return vec3<f32>(dot(r0, v), dot(r1, v), dot(r2, v));
}

fn rot_t_mul(rot: u32, v: vec3<f32>) -> vec3<f32> {
    let base = (rot & 31u) * 3u;
    let r0 = rotations.rows[base].xyz;
    let r1 = rotations.rows[base + 1u].xyz;
    let r2 = rotations.rows[base + 2u].xyz;
    return r0 * v.x + r1 * v.y + r2 * v.z;
}

fn tangent_proj(v: vec3<f32>, d: vec3<f32>) -> vec3<f32> {
    return v - dot(v, d) * d;
}

fn grad_table(idx: u32) -> vec3<f32> {
    switch (idx & 15u) {
        case 0u: { return vec3<f32>(1.0, 1.0, 0.0); }
        case 1u: { return vec3<f32>(-1.0, 1.0, 0.0); }
        case 2u: { return vec3<f32>(1.0, -1.0, 0.0); }
        case 3u: { return vec3<f32>(-1.0, -1.0, 0.0); }
        case 4u: { return vec3<f32>(1.0, 0.0, 1.0); }
        case 5u: { return vec3<f32>(-1.0, 0.0, 1.0); }
        case 6u: { return vec3<f32>(1.0, 0.0, -1.0); }
        case 7u: { return vec3<f32>(-1.0, 0.0, -1.0); }
        case 8u: { return vec3<f32>(0.0, 1.0, 1.0); }
        case 9u: { return vec3<f32>(0.0, -1.0, 1.0); }
        case 10u: { return vec3<f32>(0.0, 1.0, -1.0); }
        case 11u: { return vec3<f32>(0.0, -1.0, -1.0); }
        case 12u: { return vec3<f32>(1.0, 1.0, 0.0); }
        case 13u: { return vec3<f32>(-1.0, 1.0, 0.0); }
        case 14u: { return vec3<f32>(0.0, -1.0, 1.0); }
        default: { return vec3<f32>(0.0, -1.0, -1.0); }
    }
}

fn fade3(t: vec3<f32>) -> vec3<f32> {
    return t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
}

fn dfade3(t: vec3<f32>) -> vec3<f32> {
    let tm1 = t - 1.0;
    return 30.0 * t * t * tm1 * tm1;
}

fn perlin_cf(c: vec3<i32>, f: vec3<f32>, salt: u32) -> vec4<f32> {
    let u = fade3(f);
    let du = dfade3(f);
    var n: f32 = 0.0;
    var d = vec3<f32>(0.0, 0.0, 0.0);
    for (var k: u32 = 0u; k < 8u; k = k + 1u) {
        let ox = i32(k & 1u);
        let oy = i32((k >> 1u) & 1u);
        let oz = i32((k >> 2u) & 1u);
        let g = grad_table(hash3(c.x + ox, c.y + oy, c.z + oz, salt) & 15u);
        let p = f - vec3<f32>(f32(ox), f32(oy), f32(oz));
        let v = dot(g, p);
        let w0 = select(1.0 - u.x, u.x, ox == 1);
        let w1 = select(1.0 - u.y, u.y, oy == 1);
        let w2 = select(1.0 - u.z, u.z, oz == 1);
        let dw0 = select(-du.x, du.x, ox == 1);
        let dw1 = select(-du.y, du.y, oy == 1);
        let dw2 = select(-du.z, du.z, oz == 1);
        let www = w0 * w1 * w2;
        n = n + www * v;
        d.x = d.x + dw0 * w1 * w2 * v + www * g.x;
        d.y = d.y + w0 * dw1 * w2 * v + www * g.y;
        d.z = d.z + w0 * w1 * dw2 * v + www * g.z;
    }
    return vec4<f32>(n * PERLIN_SCALE, d * PERLIN_SCALE);
}

fn gully_profile(wave: f32) -> f32 {
    let t = (1.0 + wave) * 0.5;
    return 2.0 * sqrt(t + 0.03) / sqrt(1.03) - 1.0;
}

fn get_noise_base(i: u32) -> u32 {
    switch (i) {
        case 0u: { return params.noise_base0.x; }
        case 1u: { return params.noise_base0.y; }
        case 2u: { return params.noise_base0.z; }
        case 3u: { return params.noise_base0.w; }
        case 4u: { return params.noise_base1.x; }
        case 5u: { return params.noise_base1.y; }
        case 6u: { return params.noise_base1.z; }
        default: { return params.noise_base1.w; }
    }
}

fn get_stamp_base(i: u32) -> u32 {
    switch (i) {
        case 0u: { return params.stamp_base0.x; }
        case 1u: { return params.stamp_base0.y; }
        case 2u: { return params.stamp_base0.z; }
        case 3u: { return params.stamp_base0.w; }
        case 4u: { return params.stamp_base1.x; }
        case 5u: { return params.stamp_base1.y; }
        case 6u: { return params.stamp_base1.z; }
        default: { return params.stamp_base1.w; }
    }
}

fn eval_noise_recipe(
    slot_base: u32,
    basis: u32,
    pt_noise_base: u32,
    d: vec3<f32>,
    grad: vec3<f32>,
) -> f32 {
    let amplitude = read_f64(slot_base + 132u);
    let damping = read_f64(slot_base + 134u);
    let warp_m = read_f64(slot_base + 136u);
    let inv_norm = read_f64(slot_base + 138u);
    let gully_m = read_f64(slot_base + 140u);
    let gs0 = read_f64(slot_base + 142u);
    let gs1 = read_f64(slot_base + 144u);
    let inv_gully_norm = read_f64(slot_base + 146u);
    let nw = plan_words[slot_base + 148u];
    let no = plan_words[slot_base + 149u];
    let ng = plan_words[slot_base + 150u];
    let terms_base = slot_base + 151u;

    // Domain warp (small tangent displacement in metres).
    var warp_disp = vec3<f32>(0.0, 0.0, 0.0);
    if (nw > 0u) {
        var w_raw = vec3<f32>(0.0, 0.0, 0.0);
        for (var a: u32 = 0u; a < nw; a = a + 1u) {
            let tw = terms_base + a * 6u;
            let salt = plan_words[tw + 5u];
            let anc = noise_anchors[pt_noise_base + a];
            let val = perlin_cf(anc.cell.xyz, anc.frac.xyz, salt).x;
            if (a == 0u) {
                w_raw.x = val;
            } else if (a == 1u) {
                w_raw.y = val;
            } else {
                w_raw.z = val;
            }
        }
        warp_disp = warp_m * tangent_proj(w_raw, d);
    }

    // fBm with derivative damping.
    var sum: f32 = 0.0;
    var slope = vec3<f32>(0.0, 0.0, 0.0);
    for (var o: u32 = 0u; o < no; o = o + 1u) {
        let tw = terms_base + (nw + o) * 6u;
        let cell_m = read_f64(tw);
        let weight = read_f64(tw + 2u);
        let rot = plan_words[tw + 4u];
        let salt = plan_words[tw + 5u];
        let anc = noise_anchors[pt_noise_base + nw + o];
        let dw = rot_mul(rot, warp_disp) / cell_m;
        let f_raw = anc.frac.xyz + dw;
        let ci = vec3<i32>(floor(f_raw));
        let c = anc.cell.xyz + ci;
        let f = f_raw - vec3<f32>(ci);
        let res = perlin_cf(c, f, salt);
        let dn = rot_t_mul(rot, res.yzw) / cell_m;
        var v: f32 = res.x;
        var dv = dn;
        if (basis == 1u) {
            let s = sqrt(res.x * res.x + 0.01);
            v = 2.0 * s - 0.9;
            dv = (2.0 * res.x / s) * dn;
        } else if (basis == 2u) {
            let s = sqrt(res.x * res.x + 0.01);
            v = 0.9 - 2.0 * s;
            dv = (-2.0 * res.x / s) * dn;
        }
        dv = tangent_proj(dv, d);
        let damp = 1.0 / (1.0 + damping * dot(slope, slope));
        sum = sum + weight * v * damp;
        slope = slope + (amplitude * weight * damp) * dv;
    }
    let fbm = 2.0 * sum * inv_norm;

    // Gullies along the fall line.
    var gully: f32 = 0.0;
    let gl = length(grad);
    var gully_share: f32 = 0.0;
    if (ng > 0u && gl > 1e-9) {
        gully_share = smoothstep_clamp(gs0, gs1, atan(gl) * RAD_TO_DEG);
    }
    if (gully_share > 0.0) {
        let fall = -grad / gl;
        let across = cross(d, fall);
        for (var go: u32 = 0u; go < ng; go = go + 1u) {
            let tw = terms_base + (nw + no + go) * 6u;
            let cell_m = read_f64(tw);
            let weight = read_f64(tw + 2u);
            let rot = plan_words[tw + 4u];
            let salt = plan_words[tw + 5u];
            let anc = noise_anchors[pt_noise_base + nw + no + go];
            let dw = rot_mul(rot, warp_disp) / cell_m;
            let f_raw = anc.frac.xyz + dw;
            let ci = vec3<i32>(floor(f_raw));
            let c = anc.cell.xyz + ci;
            let f = f_raw - vec3<f32>(ci);
            let ac = rot_mul(rot, across);
            let af = rot_mul(rot, fall);
            let u = fade3(f);
            var wave: f32 = 0.0;
            for (var k: u32 = 0u; k < 8u; k = k + 1u) {
                let ox = i32(k & 1u);
                let oy = i32((k >> 1u) & 1u);
                let oz = i32((k >> 2u) & 1u);
                let h = hash3(c.x + ox, c.y + oy, c.z + oz, salt);
                let ha = hash3(c.x + ox, c.y + oy, c.z + oz, salt ^ 0x5151u);
                let ang = (f32(ha & 0xffffu) / 65536.0 * 2.0 - 1.0) * GULLY_TURN;
                let freq = 0.75 + 0.55 * (f32(ha >> 16u) / 65536.0);
                let ca = cos(ang);
                let sa = sin(ang);
                let dirk = ac * ca + af * sa;
                let off = f - vec3<f32>(f32(ox), f32(oy), f32(oz));
                let along = dot(off, dirk) * freq;
                let phase = unit_u32(h) * TAU;
                let w0 = select(1.0 - u.x, u.x, ox == 1);
                let w1 = select(1.0 - u.y, u.y, oy == 1);
                let w2 = select(1.0 - u.z, u.z, oz == 1);
                wave = wave + w0 * w1 * w2 * cos(TAU * along + phase);
            }
            gully = gully + weight * gully_profile(wave);
        }
        gully = gully * inv_gully_norm * gully_m * gully_share;
    }

    return amplitude * fbm + gully;
}

fn sample_exemplar(tex_base: u32, n: u32, u_in: f32, v_in: f32) -> f32 {
    let nf = f32(n);
    let u = clamp(u_in, 0.0, nf - 1.0);
    let v = clamp(v_in, 0.0, nf - 1.0);
    let i0 = min(u32(floor(u)), n - 1u);
    let j0 = min(u32(floor(v)), n - 1u);
    let i1 = min(i0 + 1u, n - 1u);
    let j1 = min(j0 + 1u, n - 1u);
    let fu = u - f32(i0);
    let fv = v - f32(j0);
    let g00 = pack_texels[tex_base + j0 * n + i0];
    let g10 = pack_texels[tex_base + j0 * n + i1];
    let g01 = pack_texels[tex_base + j1 * n + i0];
    let g11 = pack_texels[tex_base + j1 * n + i1];
    let r0 = g00 + fu * (g10 - g00);
    let r1 = g01 + fu * (g11 - g01);
    return r0 + fv * (r1 - r0);
}

fn eval_stamp_recipe(
    slot_base: u32,
    pt_stamp_base: u32,
    nfaces: u32,
) -> f32 {
    let amplitude_m = read_f64(slot_base + 122u);
    let pack = plan_words[slot_base + 132u];
    let family = plan_words[slot_base + 133u];
    let cell_m = read_f64(slot_base + 134u);
    let texel_m = read_f64(slot_base + 136u);
    let salt = plan_words[slot_base + 138u];
    let fmeta = pack_meta[pack * MAX_FAMILIES_PER_PACK + family];
    let ex_count = fmeta.x;
    let ex_n = fmeta.y;
    let family_tex_base = fmeta.z;
    let hh = cell_m * SQRT3_HALF;
    let half = f32(ex_n) * 0.5;
    let reach = max(half - cell_m / texel_m - 1.0, 0.0);

    var face_acc: f32 = 0.0;
    var face_w2: f32 = 0.0;
    for (var fs: u32 = 0u; fs < nfaces; fs = fs + 1u) {
        let sa = stamp_anchors[pt_stamp_base + fs];
        let wf = sa.qr_f.z;
        if (wf <= 0.0) {
            continue;
        }
        let qi = sa.qr_i.x;
        let ri = sa.qr_i.y;
        let face = sa.qr_i.z;
        let fq = sa.qr_f.x;
        let fr = sa.qr_f.y;

        var oa: array<i32, 3>;
        var ob: array<i32, 3>;
        var bary: array<f32, 3>;
        var falls: array<vec2<f32>, 3>;
        if (fq + fr < 1.0) {
            oa = array<i32, 3>(0, 1, 0);
            ob = array<i32, 3>(0, 0, 1);
            bary = array<f32, 3>(1.0 - fq - fr, fq, fr);
            falls = array<vec2<f32>, 3>(sa.fall01.xy, sa.fall01.zw, sa.fall23.xy);
        } else {
            oa = array<i32, 3>(1, 0, 1);
            ob = array<i32, 3>(1, 1, 0);
            bary = array<f32, 3>(fq + fr - 1.0, 1.0 - fq, 1.0 - fr);
            falls = array<vec2<f32>, 3>(sa.fall23.zw, sa.fall23.xy, sa.fall01.zw);
        }

        var wtap: array<f32, 3>;
        var wsum: f32 = 0.0;
        for (var t: u32 = 0u; t < 3u; t = t + 1u) {
            let bpos = max(bary[t], 0.0);
            let b2 = bpos * bpos;
            wtap[t] = b2 * b2;
            wsum = wsum + wtap[t];
        }

        var acc: f32 = 0.0;
        var w2: f32 = 0.0;
        for (var t: u32 = 0u; t < 3u; t = t + 1u) {
            let wt = wtap[t] / wsum;
            if (wt <= 0.0) {
                continue;
            }
            let vi = qi + oa[t];
            let vj = ri + ob[t];
            let dq = fq - f32(oa[t]);
            let dr = fr - f32(ob[t]);
            let dx = (dq + 0.5 * dr) * cell_m;
            let dy = dr * hh;
            let h = hash3(vi, vj, face, salt);
            let ex_idx = h % ex_count;
            let fvec = falls[t];
            let right = vec2<f32>(fvec.y, -fvec.x);
            let u = (dx * right.x + dy * right.y) / texel_m;
            let v = (dx * fvec.x + dy * fvec.y) / texel_m;
            let ou = (unit_u32(hash3(vi, vj, face, salt ^ 0x55u)) * 2.0 - 1.0) * reach;
            let ov = (unit_u32(hash3(vi, vj, face, salt ^ 0xaau)) * 2.0 - 1.0) * reach;
            let tex_base = family_tex_base + ex_idx * ex_n * ex_n;
            let sample_v = sample_exemplar(tex_base, ex_n, half + ou + u, half + ov + v);
            acc = acc + wt * sample_v;
            w2 = w2 + wt * wt;
        }
        let x_face = acc / sqrt(w2);
        face_acc = face_acc + wf * x_face;
        face_w2 = face_w2 + wf * wf;
    }
    return amplitude_m * face_acc / sqrt(face_w2);
}

const BREAKUP_SLOT_OFFSET: u32 = 486u;

fn breakup_hash(i: i32, j: i32, plane: u32, salt: u32) -> u32 {
    var x: u32 = (bitcast<u32>(i) * 0x8da6b343u)
        ^ (bitcast<u32>(j) * 0xd8163841u)
        ^ ((16u * plane + salt) * 0xcb1ab31fu);
    x = x ^ (x >> 16u);
    x = x * 0x7feb352du;
    x = x ^ (x >> 15u);
    x = x * 0x846ca68bu;
    x = x ^ (x >> 16u);
    return x;
}

fn breakup_octave(cu: i32, cv: i32, fu: f32, fv: f32, plane: u32, shift: u32, salt: u32) -> f32 {
    let i: i32 = cu >> shift;
    let j: i32 = cv >> shift;
    let scale: f32 = f32(1u << shift);
    let tu: f32 = (f32(cu - (i << shift)) + fu) / scale;
    let tv: f32 = (f32(cv - (j << shift)) + fv) / scale;
    let su: f32 = tu * tu * (3.0 - 2.0 * tu);
    let sv: f32 = tv * tv * (3.0 - 2.0 * tv);
    let inv: f32 = 1.0 / 4294967296.0;
    let v00: f32 = f32(breakup_hash(i, j, plane, salt)) * inv;
    let v10: f32 = f32(breakup_hash(i + 1, j, plane, salt)) * inv;
    let v01: f32 = f32(breakup_hash(i, j + 1, plane, salt)) * inv;
    let v11: f32 = f32(breakup_hash(i + 1, j + 1, plane, salt)) * inv;
    let a: f32 = v00 + (v10 - v00) * su;
    let b: f32 = v01 + (v11 - v01) * su;
    return a + (b - a) * sv;
}

fn eval_breakup(d: vec3<f32>, c: vec3<i32>, f: vec3<f32>) -> f32 {
    let rx: f32 = max(abs(d.x) - 0.5, 0.0);
    let ry: f32 = max(abs(d.y) - 0.5, 0.0);
    let rz: f32 = max(abs(d.z) - 0.5, 0.0);
    let wx: f32 = rx * rx;
    let wy: f32 = ry * ry;
    let wz: f32 = rz * rz;
    let wsum: f32 = wx + wy + wz;
    var b: f32 = 0.0;
    if (wx > 0.0) {
        let v = 0.65 * breakup_octave(c.y, c.z, f.y, f.z, 0u, 10u, 4u)
            + 0.35 * breakup_octave(c.y, c.z, f.y, f.z, 0u, 8u, 5u);
        b = b + (wx / wsum) * v;
    }
    if (wy > 0.0) {
        let v = 0.65 * breakup_octave(c.z, c.x, f.z, f.x, 1u, 10u, 4u)
            + 0.35 * breakup_octave(c.z, c.x, f.z, f.x, 1u, 8u, 5u);
        b = b + (wy / wsum) * v;
    }
    if (wz > 0.0) {
        let v = 0.65 * breakup_octave(c.x, c.y, f.x, f.y, 2u, 10u, 4u)
            + 0.35 * breakup_octave(c.x, c.y, f.x, f.y, 2u, 8u, 5u);
        b = b + (wz / wsum) * v;
    }
    return b;
}

fn perturb_breakup(x: f32, k: f32, b: f32) -> f32 {
    if (k > 0.0) {
        return x + k * (b - 0.5);
    }
    return x;
}

@compute @workgroup_size(64, 1, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    if (idx >= params.point_count) {
        return;
    }

    let count = plan_words[2u];
    let blend_power = plan_words[3u];
    let fb = plan_words[4u];
    let pt = points[idx];
    let d = pt.d_slope.xyz;
    let slope_deg = pt.d_slope.w;
    let grad = pt.grad_curv.xyz;
    let curvature = pt.grad_curv.w;
    let height_over_sea_m = pt.meta_f.x;
    let nfaces = pt.meta_u.x;

    var lat: array<f32, 8>;
    lat[0] = pt.lat0.x;
    lat[1] = pt.lat0.y;
    lat[2] = pt.lat0.z;
    lat[3] = pt.lat0.w;
    lat[4] = pt.lat1.x;
    lat[5] = pt.lat1.y;
    lat[6] = pt.lat1.z;
    lat[7] = pt.lat1.w;

    // 0. Evaluate GEN-222 break-up once per point only when any recipe uses point break-up (GEN-239).
    var need_breakup: bool = false;
    for (var i: u32 = 0u; i < count; i = i + 1u) {
        let slot_base = HEADER_WORDS + i * SLOT_WORDS;
        let kb = BREAKUP_SLOT_OFFSET + slot_base;
        if (read_f64(kb) > 0.0 || read_f64(kb + 2u) > 0.0 || read_f64(kb + 22u) > 0.0 || read_f64(kb + 24u) > 0.0) {
            need_breakup = true;
        }
    }
    var b_val: f32 = 0.5;
    if (need_breakup) {
        b_val = eval_breakup(d, pt.breakup_c.xyz, pt.breakup_f.xyz);
    }

    // 1. Recipe weights (GEN-232, GEN-239).
    var w: array<f32, 8>;
    var non_fb_sum: f32 = 0.0;
    for (var i: u32 = 0u; i < MAX_RECIPES; i = i + 1u) {
        w[i] = 0.0;
    }
    for (var i: u32 = 0u; i < count; i = i + 1u) {
        let slot_base = HEADER_WORDS + i * SLOT_WORDS;
        let kb = BREAKUP_SLOT_OFFSET + slot_base;
        let s_in = perturb_breakup(slope_deg, read_f64(kb), b_val);
        let c_in = perturb_breakup(curvature, read_f64(kb + 2u), b_val);
        let t_slope = read_trap(slot_base + 3u, s_in);
        let t_curv = read_trap(slot_base + 12u, c_in);
        w[i] = lat[i] * t_slope * t_curv;
        if (i != fb) {
            non_fb_sum = non_fb_sum + w[i];
        }
    }
    if (non_fb_sum > 1.0) {
        for (var i: u32 = 0u; i < count; i = i + 1u) {
            if (i != fb) {
                w[i] = w[i] / non_fb_sum;
            }
        }
    }
    w[fb] = w[fb] * max(1.0 - non_fb_sum, 0.0);

    // 2. Shares by repeated multiplication (no `pow`, GEN-232 / GEN-235).
    var m: f32 = 0.0;
    var total_w: f32 = 0.0;
    for (var i: u32 = 0u; i < count; i = i + 1u) {
        m = max(m, w[i]);
        total_w = total_w + w[i];
    }
    var shares: array<f32, 8>;
    for (var i: u32 = 0u; i < MAX_RECIPES; i = i + 1u) {
        shares[i] = 0.0;
    }
    if (m > 0.0) {
        let big_w = min(total_w, 1.0);
        var sum_p: f32 = 0.0;
        for (var i: u32 = 0u; i < count; i = i + 1u) {
            let q = w[i] / m;
            var v: f32 = q;
            for (var p_step: u32 = 1u; p_step < blend_power; p_step = p_step + 1u) {
                v = v * q;
            }
            shares[i] = v;
            sum_p = sum_p + v;
        }
        for (var i: u32 = 0u; i < count; i = i + 1u) {
            shares[i] = big_w * shares[i] / sum_p;
        }
    }

    // 3. Blended relief R = sum_i s_i r_i v_i.
    var r_total: f32 = 0.0;
    for (var i: u32 = 0u; i < count; i = i + 1u) {
        let s = shares[i];
        if (s <= 0.0) {
            continue;
        }
        let slot_base = HEADER_WORDS + i * SLOT_WORDS;
        let slope_floor = read_f64(slot_base + 120u);
        let kb = BREAKUP_SLOT_OFFSET + slot_base;
        var resp_s: f32 = 1.0;
        if (plan_words[slot_base + 102u] != 0u) {
            let rs_in = perturb_breakup(slope_deg, read_f64(kb + 22u), b_val);
            resp_s = slope_floor + (1.0 - slope_floor) * read_trap(slot_base + 102u, rs_in);
        }
        let rh_in = perturb_breakup(height_over_sea_m, read_f64(kb + 24u), b_val);
        let resp_h = read_trap(slot_base + 111u, rh_in);
        let k = s * resp_s * resp_h;
        if (k <= 0.0) {
            continue;
        }
        let method_word = plan_words[slot_base];
        var vi: f32 = 0.0;
        if (method_word == 0u) {
            let basis = plan_words[slot_base + 1u];
            let pt_nb = idx * params.stride_noise + get_noise_base(i);
            vi = eval_noise_recipe(slot_base, basis, pt_nb, d, grad);
        } else {
            let pt_sb = idx * params.stride_stamp + get_stamp_base(i);
            vi = eval_stamp_recipe(slot_base, pt_sb, nfaces);
        }
        r_total = r_total + k * vi;
    }

    out_buf[idx] = ReliefOut(
        vec4<f32>(r_total, 0.0, 0.0, 0.0),
        vec4<f32>(shares[0], shares[1], shares[2], shares[3]),
        vec4<f32>(shares[4], shares[5], shares[6], shares[7]),
    );
}
