// SPIKE-166 (spike/local-relief, never merged): the GPU twin of `planet_generators::local_relief` (noise_relief_plan and stamp_relief).
// Positions reach it as an integer anchor split per lattice term (cell i32 x3 and fraction f32 x3, made by the CPU from the anchor in f64)
// plus an f32 offset of the point from the anchor (CON-11: no planet-radius value in the shader). The stamps' hex lattice reads a plane anchor the same way.
// The compute entries `lr_noise_probe` and `lr_stamp_probe` are the twin's oracle (oracle_local_relief.rs).

// --- inputs ---------------------------------------------------------------------------------------------------------------------------------

// The recipe's scalars (see the oracle's `params`): 0 amplitude, 1 erosion_k, 2 warp_m, 3 gully_m, 4 octaves, 5 gully octaves, 6 basis,
// 7..8 gully slope degrees, 9 inv_norm, 10 inv_gully_norm, 11 warp terms; per lattice term at 16 + 4 k: inv cell, weight a, rotation index, salt (bits).
// Terms in order: warp (warp terms), octaves, gully.
@group(0) @binding(0) var<storage, read> lr_params: array<u32>;
// 32 rotations, row-major 3x3, 9 floats each.
@group(0) @binding(1) var<storage, read> lr_rot: array<f32>;
// Per case: off.xyz, up.xyz, grad.xyz, pad (12 floats) then per term: cell i32 x3 (bits), fraction x3 (6 words).
@group(0) @binding(2) var<storage, read> lr_cases: array<u32>;
@group(0) @binding(3) var<storage, read_write> lr_out: array<f32>;
// Stamps: the exemplars of the recipe's family, N*N each.
@group(0) @binding(4) var<storage, read> lr_ex: array<f32>;

const LR_CASE_HEAD: u32 = 12u;
const LR_TAU: f32 = 6.283185307179586;

fn lr_hash(x: i32, y: i32, z: i32, salt: u32) -> u32 {
    var h = (bitcast<u32>(x) * 0x8da6b343u) ^ (bitcast<u32>(y) * 0xd8163841u) ^ (bitcast<u32>(z) * 0xcb1ab31fu) ^ (salt * 0x9e3779b9u);
    h = h ^ (h >> 16u);
    h = h * 0x7feb352du;
    h = h ^ (h >> 15u);
    h = h * 0x846ca68bu;
    h = h ^ (h >> 16u);
    return h;
}

fn lr_unit(h: u32) -> f32 {
    // the top 24 bits, exactly representable
    return f32(h >> 8u) / 16777216.0;
}

fn lr_grad(h: u32) -> vec3<f32> {
    switch (h & 15u) {
        case 0u, 12u: { return vec3<f32>(1.0, 1.0, 0.0); }
        case 1u, 13u: { return vec3<f32>(-1.0, 1.0, 0.0); }
        case 2u: { return vec3<f32>(1.0, -1.0, 0.0); }
        case 3u: { return vec3<f32>(-1.0, -1.0, 0.0); }
        case 4u: { return vec3<f32>(1.0, 0.0, 1.0); }
        case 5u: { return vec3<f32>(-1.0, 0.0, 1.0); }
        case 6u: { return vec3<f32>(1.0, 0.0, -1.0); }
        case 7u: { return vec3<f32>(-1.0, 0.0, -1.0); }
        case 8u: { return vec3<f32>(0.0, 1.0, 1.0); }
        case 9u, 14u: { return vec3<f32>(0.0, -1.0, 1.0); }
        case 10u: { return vec3<f32>(0.0, 1.0, -1.0); }
        default: { return vec3<f32>(0.0, -1.0, -1.0); }
    }
}

fn lr_fade(t: vec3<f32>) -> vec3<f32> {
    return t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
}

fn lr_dfade(t: vec3<f32>) -> vec3<f32> {
    return 30.0 * t * t * (t - 1.0) * (t - 1.0);
}

fn lr_rotation(k: u32) -> mat3x3<f32> {
    let b = k * 9u;
    // WGSL matrices are column-major: column c holds (m[0][c], m[1][c], m[2][c])
    return mat3x3<f32>(
        vec3<f32>(lr_rot[b + 0u], lr_rot[b + 3u], lr_rot[b + 6u]),
        vec3<f32>(lr_rot[b + 1u], lr_rot[b + 4u], lr_rot[b + 7u]),
        vec3<f32>(lr_rot[b + 2u], lr_rot[b + 5u], lr_rot[b + 8u]),
    );
}

// Gradient noise at cell c and fraction f: (n, dn/dq).
fn lr_perlin(c: vec3<i32>, f: vec3<f32>, salt: u32) -> vec4<f32> {
    let u = lr_fade(f);
    let du = lr_dfade(f);
    var n = 0.0;
    var d = vec3<f32>(0.0);
    for (var k = 0u; k < 8u; k = k + 1u) {
        let o = vec3<u32>(k & 1u, (k >> 1u) & 1u, (k >> 2u) & 1u);
        let oi = vec3<i32>(o);
        let g = lr_grad(lr_hash(c.x + oi.x, c.y + oi.y, c.z + oi.z, salt));
        let p = f - vec3<f32>(o);
        let v = dot(g, p);
        let w = select(1.0 - u, u, o == vec3<u32>(1u));
        let dw = select(-du, du, o == vec3<u32>(1u));
        n = n + w.x * w.y * w.z * v;
        d = d + vec3<f32>(dw.x * w.y * w.z, w.x * dw.y * w.z, w.x * w.y * dw.z) * v + w.x * w.y * w.z * g;
    }
    return vec4<f32>(d, n) * 1.85;
}

// The term t's lattice point of the case: the anchor's cell and fraction plus the rotated, scaled offset.
struct LrLattice {
    c: vec3<i32>,
    f: vec3<f32>,
}

fn lr_term_lattice(case_base: u32, t: u32, off: vec3<f32>) -> LrLattice {
    let b = case_base + LR_CASE_HEAD + 6u * t;
    let ca = vec3<i32>(bitcast<i32>(lr_cases[b]), bitcast<i32>(lr_cases[b + 1u]), bitcast<i32>(lr_cases[b + 2u]));
    let fa = vec3<f32>(bitcast<f32>(lr_cases[b + 3u]), bitcast<f32>(lr_cases[b + 4u]), bitcast<f32>(lr_cases[b + 5u]));
    let inv = bitcast<f32>(lr_params[16u + 4u * t]);
    let m = lr_rotation(lr_params[16u + 4u * t + 2u]);
    let q = fa + (m * off) * inv;
    let fl = floor(q);
    var out: LrLattice;
    out.c = ca + vec3<i32>(fl);
    out.f = q - fl;
    return out;
}

fn lr_tangent(v: vec3<f32>, d: vec3<f32>) -> vec3<f32> {
    return v - d * dot(v, d);
}

fn lr_case_words() -> u32 {
    let terms = lr_params[11] + lr_params[4] + lr_params[5];
    return LR_CASE_HEAD + 6u * terms;
}

@compute @workgroup_size(1)
fn lr_noise_probe(@builtin(global_invocation_id) gid: vec3<u32>) {
    let base = gid.x * lr_case_words();
    let off0 = vec3<f32>(bitcast<f32>(lr_cases[base]), bitcast<f32>(lr_cases[base + 1u]), bitcast<f32>(lr_cases[base + 2u]));
    let up = vec3<f32>(bitcast<f32>(lr_cases[base + 3u]), bitcast<f32>(lr_cases[base + 4u]), bitcast<f32>(lr_cases[base + 5u]));
    let grad = vec3<f32>(bitcast<f32>(lr_cases[base + 6u]), bitcast<f32>(lr_cases[base + 7u]), bitcast<f32>(lr_cases[base + 8u]));
    let amp = bitcast<f32>(lr_params[0]);
    let ek = bitcast<f32>(lr_params[1]);
    let warp_m = bitcast<f32>(lr_params[2]);
    let gully_m = bitcast<f32>(lr_params[3]);
    let n_oct = lr_params[4];
    let n_gully = lr_params[5];
    let basis = lr_params[6];
    let n_warp = lr_params[11];
    var off = off0;
    if (n_warp > 0u) {
        var w = vec3<f32>(0.0);
        for (var a = 0u; a < 3u; a = a + 1u) {
            let l = lr_term_lattice(base, a, off0);
            w[a] = lr_perlin(l.c, l.f, lr_params[16u + 4u * a + 3u]).w;
        }
        off = off0 + warp_m * lr_tangent(w, up);
    }
    var sum = 0.0;
    var slope = vec3<f32>(0.0);
    for (var o = 0u; o < n_oct; o = o + 1u) {
        let t = n_warp + o;
        let l = lr_term_lattice(base, t, off);
        let r = lr_perlin(l.c, l.f, lr_params[16u + 4u * t + 3u]);
        let inv = bitcast<f32>(lr_params[16u + 4u * t]);
        let m = lr_rotation(lr_params[16u + 4u * t + 2u]);
        // the derivative to the world frame: M^T dq / cell
        let dn = transpose(m) * r.xyz * inv;
        var v = r.w;
        var dv = dn;
        if (basis == 1u) {
            let s = sqrt(r.w * r.w + 0.01);
            v = 2.0 * s - 0.9;
            dv = 2.0 * r.w / s * dn;
        } else if (basis == 2u) {
            let s = sqrt(r.w * r.w + 0.01);
            v = 0.9 - 2.0 * s;
            dv = -2.0 * r.w / s * dn;
        }
        dv = lr_tangent(dv, up);
        let damp = 1.0 / (1.0 + ek * dot(slope, slope));
        let a = bitcast<f32>(lr_params[16u + 4u * t + 1u]);
        sum = sum + a * v * damp;
        slope = slope + amp * a * dv * damp;
    }
    let fbm = 2.0 * sum * bitcast<f32>(lr_params[9]);
    var gully = 0.0;
    let gl = length(grad);
    if (n_gully > 0u && gl > 1e-9) {
        let fall = -grad / gl;
        let across = cross(up, fall);
        for (var go = 0u; go < n_gully; go = go + 1u) {
            let t = n_warp + n_oct + go;
            let l = lr_term_lattice(base, t, off);
            let m = lr_rotation(lr_params[16u + 4u * t + 2u]);
            let ac = m * across;
            let af = m * fall;
            let salt = lr_params[16u + 4u * t + 3u];
            let u = lr_fade(l.f);
            var wave = 0.0;
            for (var k = 0u; k < 8u; k = k + 1u) {
                let o = vec3<u32>(k & 1u, (k >> 1u) & 1u, (k >> 2u) & 1u);
                let oi = vec3<i32>(o);
                let h = lr_hash(l.c.x + oi.x, l.c.y + oi.y, l.c.z + oi.z, salt);
                let ha = lr_hash(l.c.x + oi.x, l.c.y + oi.y, l.c.z + oi.z, salt ^ 0x5151u);
                let ang = (lr_unit(ha) * 2.0 - 1.0) * 0.45;
                let freq = 0.75 + 0.55 * lr_unit(lr_hash(l.c.x + oi.x, l.c.y + oi.y, l.c.z + oi.z, salt ^ 0xa3a3u));
                let dirk = ac * cos(ang) + af * sin(ang);
                let along = dot(l.f - vec3<f32>(o), dirk) * freq;
                let w = select(1.0 - u, u, o == vec3<u32>(1u));
                // the phase's fraction of a turn: the CPU's unit(h) in f64, here the top 24 bits (2^-24 of a turn at most apart)
                wave = wave + w.x * w.y * w.z * cos(LR_TAU * (along + lr_unit(h)));
            }
            let tt = (1.0 + wave) * 0.5;
            gully = gully + bitcast<f32>(lr_params[16u + 4u * t + 1u]) * (2.0 * sqrt(tt + 0.03) / sqrt(1.03) - 1.0);
        }
        let sd = degrees(atan(gl));
        gully = gully * bitcast<f32>(lr_params[10]) * gully_m * smoothstep(bitcast<f32>(lr_params[7]), bitcast<f32>(lr_params[8]), sd);
    }
    lr_out[gid.x] = amp * fbm + gully;
}

// --- stamps ---------------------------------------------------------------------------------------------------------------------------------
// Stamp params: 0 amplitude, 1 cell_m, 2 texel_m, 3 family size, 4 exemplar N, 5 reach (texels), 6 salt (bits), 7 face.
// Per case (16 words): hex anchor qi, ri (i32), fq, fr (f32), plane offset x, y (f32); then the fall vectors of the vertices
// (qi + di, ri + dj), di, dj in -2..=2 (25 x 2 floats).
const LR_STAMP_WORDS: u32 = 56u;

fn lr_ex_at(k: u32, u: f32, v: f32) -> f32 {
    let n = lr_params[4];
    let nf = f32(n);
    let uu = clamp(u, 0.0, nf - 1.000001);
    let vv = clamp(v, 0.0, nf - 1.000001);
    let i = u32(floor(uu));
    let j = u32(floor(vv));
    let fu = uu - f32(i);
    let fv = vv - f32(j);
    let b = k * n * n;
    let g00 = lr_ex[b + j * n + i];
    let g10 = lr_ex[b + j * n + i + 1u];
    let g01 = lr_ex[b + (j + 1u) * n + i];
    let g11 = lr_ex[b + (j + 1u) * n + i + 1u];
    let r0 = g00 + fu * (g10 - g00);
    let r1 = g01 + fu * (g11 - g01);
    return r0 + fv * (r1 - r0);
}

@compute @workgroup_size(1)
fn lr_stamp_probe(@builtin(global_invocation_id) gid: vec3<u32>) {
    let base = gid.x * LR_STAMP_WORDS;
    let cell = bitcast<f32>(lr_params[1]);
    let texel = bitcast<f32>(lr_params[2]);
    let fam = lr_params[3];
    let half = f32(lr_params[4]) * 0.5;
    let reach = bitcast<f32>(lr_params[5]);
    let s = lr_params[6];
    let face = bitcast<i32>(lr_params[7]);
    let hh = cell * 0.8660254037844386;
    let qa = bitcast<i32>(lr_cases[base]);
    let ra = bitcast<i32>(lr_cases[base + 1u]);
    let fqa = bitcast<f32>(lr_cases[base + 2u]);
    let fra = bitcast<f32>(lr_cases[base + 3u]);
    let ox = bitcast<f32>(lr_cases[base + 4u]);
    let oy = bitcast<f32>(lr_cases[base + 5u]);
    // the point's hex coordinates: the anchor's plus the offset's
    let rr = fra + oy / hh;
    let qq = fqa + ox / cell - (oy / hh) * 0.5;
    let fl_q = floor(qq);
    let fl_r = floor(rr);
    let qi = qa + i32(fl_q);
    let ri = ra + i32(fl_r);
    let fq = qq - fl_q;
    let fr = rr - fl_r;
    var tri: array<vec3<f32>, 3>;
    if (fq + fr < 1.0) {
        tri = array<vec3<f32>, 3>(vec3<f32>(0.0, 0.0, 1.0 - fq - fr), vec3<f32>(1.0, 0.0, fq), vec3<f32>(0.0, 1.0, fr));
    } else {
        tri = array<vec3<f32>, 3>(vec3<f32>(1.0, 1.0, fq + fr - 1.0), vec3<f32>(0.0, 1.0, 1.0 - fq), vec3<f32>(1.0, 0.0, 1.0 - fr));
    }
    var w: array<f32, 3>;
    var wsum = 0.0;
    for (var t = 0u; t < 3u; t = t + 1u) {
        let b = max(tri[t].z, 0.0);
        w[t] = b * b * b * b;
        wsum = wsum + w[t];
    }
    var acc = 0.0;
    var w2 = 0.0;
    for (var t = 0u; t < 3u; t = t + 1u) {
        let wt = w[t] / wsum;
        if (wt <= 0.0) {
            continue;
        }
        let vi = qi + i32(tri[t].x);
        let vj = ri + i32(tri[t].y);
        let dq = fq - tri[t].x;
        let dr = fr - tri[t].y;
        let dx = (dq + 0.5 * dr) * cell;
        let dy = dr * hh;
        let h = lr_hash(vi, vj, face, s);
        let pick = h % fam;
        let di = vi - qa + 2;
        let dj = vj - ra + 2;
        let fb = base + 6u + 2u * u32(dj * 5 + di);
        let f = vec2<f32>(bitcast<f32>(lr_cases[fb]), bitcast<f32>(lr_cases[fb + 1u]));
        let right = vec2<f32>(f.y, -f.x);
        let u = (dx * right.x + dy * right.y) / texel;
        let v = (dx * f.x + dy * f.y) / texel;
        let ou = (lr_unit(lr_hash(vi, vj, face, s ^ 0x55u)) * 2.0 - 1.0) * reach;
        let ov = (lr_unit(lr_hash(vi, vj, face, s ^ 0xaau)) * 2.0 - 1.0) * reach;
        acc = acc + wt * lr_ex_at(pick, half + ou + u, half + ov + v);
        w2 = w2 + wt * wt;
    }
    lr_out[gid.x] = bitcast<f32>(lr_params[0]) * acc / sqrt(w2);
}
