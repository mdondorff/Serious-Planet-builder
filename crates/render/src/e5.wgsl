// S-GroundTex-3 E5 (spike code on spike/e5-methods, never merged): the rock and grass methods M1 (64 m cells) and M2 (hex fetch) as a
// replacement of `ground_detail` (a measurement variant, `MeasureVariant::E5`). The definitions are those of spikes/e5-methods/results/results.md;
// the CPU twin is crates/app/examples/ground_reqs/e5.rs (the same lattice, hash, planes, weights and blend).
@group(0) @binding(8) var e5_alb: texture_2d_array<f32>;
@group(0) @binding(9) var e5_nr: texture_2d_array<f32>;
@group(0) @binding(11) var e5_smp: sampler;

const E5_METHOD: u32 = E5_METHOD_VALUE;
const E5_SIZE: f32 = 1024.0;
const E5_TOP_LOD: f32 = 10.0;
// The in-plane turn of a hex cell, scaled (1 the definition; 0 the swirl experiment, PLANET_SPIKE_E5_ROT=0).
const E5_ROT_SCALE: f32 = E5_ROT_VALUE;
// The swirl experiments (GPU only, no twin): the cell frame's turn on (1) or off (0, PLANET_SPIKE_E5_TURN=0), and M2's hex cell in
// periods (1 the definition; PLANET_SPIKE_E5_CELLS=2 or 4).
const E5_TURN_SCALE: u32 = E5_TURN_VALUE;
const E5_M2_CELLS: i32 = E5_CELLS_VALUE;
// The mean colour: the world's material table (1: the set as detail, a ratio to its own mean; today's colours) or the set's own (0,
// PLANET_SPIKE_E5_COLOUR=set).
const E5_WORLD_COLOUR: u32 = E5_COLOUR_VALUE;
// The cost split (REND-088, measurement only; PLANET_SPIKE_E5_SPLIT, a bit mask, 0 the definition): 1 one tap (M2 the strongest, M1 the own
// cell), 2 the up plane only, 4 one set, 8 no break-up and no macro noise, 16 no normal map, 32 the sets' means as constants.
const E5_SPLIT: u32 = E5_SPLIT_VALUE;
// S-GroundTex-4 E3's cost ladder (M2; PLANET_SPIKE_E5_LADDER, cumulative levels, 0 = c2bbdb059's code; results.md's E3 table).
const E5_LADDER: u32 = E5_LADDER_VALUE;

// A set's mean albedo: its last mip, or (split bit 32) a constant.
fn e5_mean(k: u32) -> vec3<f32> {
    if ((E5_SPLIT & 32u) != 0u) {
        return vec3<f32>(0.2);
    }
    return textureSampleLevel(e5_alb, e5_smp, vec2<f32>(0.5), i32(k), E5_TOP_LOD).xyz;
}
// The break-up's octave cells in 1/32 m (set from the island counts of REND-083 (b)).
const E5_BREAKUP_C1: i32 = 768;
const E5_BREAKUP_C2: i32 = 192;

// The period of each set in 1/32 m (rock, scree, snow, grass, soil): a multiple of 15 so the hex row spacing (13/15) is an integer.
fn e5_period_u(k: u32) -> i32 {
    switch k {
        case 0u: { return 90; }
        case 1u: { return 60; }
        case 2u: { return 90; }
        case 3u: { return 45; }
        default: { return 60; }
    }
}

// The eight turns of 45 degrees as constants (cos, sin): the twin dir8, no transcendental (E5-O5, F2).
fn e5_dir8(i: u32) -> vec2<f32> {
    let c = 0.70710678;
    switch (i & 7u) {
        case 0u: { return vec2<f32>(1.0, 0.0); }
        case 1u: { return vec2<f32>(c, c); }
        case 2u: { return vec2<f32>(0.0, 1.0); }
        case 3u: { return vec2<f32>(-c, c); }
        case 4u: { return vec2<f32>(-1.0, 0.0); }
        case 5u: { return vec2<f32>(-c, -c); }
        case 6u: { return vec2<f32>(0.0, -1.0); }
        default: { return vec2<f32>(c, -c); }
    }
}

fn e5_turn8(h: f32) -> u32 {
    return min(u32(h * 8.0), 7u);
}

// The set's luminance as a ratio to its own mean times the world's colour (E5_WORLD_COLOUR), or the set as it is. A ratio per channel
// inflated a set's hue where its mean is low in a channel (Ground037's blue of 0.11 under the sand colour: pink specks, 2026-12-09).
fn e5_colour(k: u32, alb: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    if (E5_WORLD_COLOUR == 0u) {
        return alb;
    }
    let lw = vec3<f32>(0.2126, 0.7152, 0.0722);
    let mean = e5_mean(k);
    return clamp(world * (dot(alb, lw) / max(dot(mean, lw), 1e-3)), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn e5_bedded(k: u32) -> bool {
    return k == 0u;
}

// The cell hash in [0, 1) (u32 arithmetic, the twin's `hash01` bit for bit).
fn e5_hash(face: u32, i: i32, j: i32, salt: u32) -> f32 {
    var h = (bitcast<u32>(i) * 0x8da6b343u) ^ (bitcast<u32>(j) * 0xd8163841u) ^ (face * 0xcb1ab31fu) ^ (salt * 0x9e3779b1u);
    h = h ^ (h >> 16u);
    h = h * 0x7feb352du;
    h = h ^ (h >> 15u);
    h = h * 0x846ca68bu;
    h = h ^ (h >> 16u);
    return f32(h >> 8u) * (1.0 / 16777216.0);
}

fn e5_fdiv(a: i32, b: i32) -> i32 {
    let q = a / b;
    return select(q, q - 1, (a % b != 0) && ((a < 0) != (b < 0)));
}

// The fragment on its face plane: the face, the two plane coordinates in 1/32 m as an integer part and a float part, and the plane's axes.
struct E5Pos {
    face: u32,
    xi: i32,
    yi: i32,
    xf: f32,
    yf: f32,
    ax: vec3<f32>,
    ay: vec3<f32>,
    an: vec3<f32>,
};

// The fragment's anchor: the integer 1/32 m cell of the tile origin and the float part (its fraction plus the tile-local offset, in cells).
fn e5_cells(node_index: u32, local: vec3<f32>) -> array<vec3<f32>, 2> {
    let cell = vec3<i32>(bitcast<i32>(nodes[node_index].phase[0].w), bitcast<i32>(nodes[node_index].phase[1].w), bitcast<i32>(nodes[node_index].phase[2].w));
    let frac = vec3<f32>(nodes[node_index].phase[3].w, nodes[node_index].phase[4].w, nodes[node_index].phase[5].w) + local * 32.0;
    return array<vec3<f32>, 2>(bitcast<vec3<f32>>(cell), frac);
}

// The fragment on the face plane of axis `axis` (0 x, 1 y, 2 z), on the side of `up`.
fn e5_pos_axis(node_index: u32, local: vec3<f32>, up: vec3<f32>, axis: u32) -> E5Pos {
    let c = e5_cells(node_index, local);
    let cell = bitcast<vec3<i32>>(c[0]);
    let frac = c[1];
    var p: E5Pos;
    if (axis == 0u) {
        p.face = select(1u, 0u, up.x >= 0.0);
        p.xi = cell.y;
        p.yi = cell.z;
        p.xf = frac.y;
        p.yf = frac.z;
        p.ax = vec3<f32>(0.0, 1.0, 0.0);
        p.ay = vec3<f32>(0.0, 0.0, 1.0);
        p.an = vec3<f32>(1.0, 0.0, 0.0);
    } else if (axis == 1u) {
        p.face = select(3u, 2u, up.y >= 0.0);
        p.xi = cell.x;
        p.yi = cell.z;
        p.xf = frac.x;
        p.yf = frac.z;
        p.ax = vec3<f32>(1.0, 0.0, 0.0);
        p.ay = vec3<f32>(0.0, 0.0, 1.0);
        p.an = vec3<f32>(0.0, 1.0, 0.0);
    } else {
        p.face = select(5u, 4u, up.z >= 0.0);
        p.xi = cell.x;
        p.yi = cell.y;
        p.xf = frac.x;
        p.yf = frac.y;
        p.ax = vec3<f32>(1.0, 0.0, 0.0);
        p.ay = vec3<f32>(0.0, 1.0, 0.0);
        p.an = vec3<f32>(0.0, 0.0, 1.0);
    }
    return p;
}

fn e5_dominant(up: vec3<f32>) -> u32 {
    let a = abs(up);
    if (a.x >= a.y && a.x >= a.z) {
        return 0u;
    }
    return select(2u, 1u, a.y >= a.z);
}

fn e5_pos(node_index: u32, local: vec3<f32>, up: vec3<f32>) -> E5Pos {
    return e5_pos_axis(node_index, local, up, e5_dominant(up));
}

// `x / d` of a plane coordinate (1/32 m) as an exact integer part and a fraction.
fn e5_split(xi: i32, xf: f32, d: i32) -> vec2<f32> {
    var q: i32;
    if (E5_LADDER >= 2u) {
        q = e5_fdiv2(xi, d);
    } else {
        q = e5_fdiv(xi, d);
    }
    let f = (f32(xi - q * d) + xf) / f32(d);
    let fl = floor(f);
    return vec2<f32>(bitcast<f32>(q + i32(fl)), f - fl);
}

struct E5Sample {
    alb: vec3<f32>,
    n: vec3<f32>,
    rough: f32,
};

// One cell of a set: the up plane and four vertical planes, weights max(0, |n.a| - (best - 0.10))^2, trilinear at `lod`.
fn e5_cell(k: u32, nrm: vec3<f32>, up: vec3<f32>, d: vec3<f32>, height: f32, e: vec3<f32>, n: vec3<f32>, offs: vec2<f32>, rot: u32, lod: f32, l: f32) -> E5Sample {
    var normals: array<vec3<f32>, 5>;
    var axu: array<vec3<f32>, 5>;
    normals[0] = up;
    axu[0] = e;
    for (var q = 1u; q < 5u; q = q + 1u) {
        let cs = e5_dir8(q - 1u);
        normals[q] = e * cs.x + n * cs.y;
        axu[q] = cross(up, normals[q]);
    }
    var best = 0.0;
    for (var q = 0u; q < 5u; q = q + 1u) {
        best = max(best, abs(dot(nrm, normals[q])));
    }
    var w: array<f32, 5>;
    var ws = 0.0;
    for (var q = 0u; q < 5u; q = q + 1u) {
        let x = max(abs(dot(nrm, normals[q])) - (best - 0.10), 0.0);
        w[q] = select(x * x, select(0.0, 1.0, q == 0u), (E5_SPLIT & 2u) != 0u);
        ws = ws + w[q];
    }
    var out: E5Sample;
    out.alb = vec3<f32>(0.0);
    out.n = vec3<f32>(0.0);
    out.rough = 0.0;
    let mean = e5_mean(k);
    var w2 = 0.0;
    for (var q = 0u; q < 5u; q = q + 1u) {
        let wq = w[q] / ws;
        if (wq <= 0.0) {
            continue;
        }
        let ay = select(up, n, q == 0u);
        // the in-plane turn applies to the up plane only (the twin rule; a vertical plane keeps v on the height)
        let rc = e5_dir8(select(0u, rot, q == 0u));
        let cr = rc.x;
        let sr = rc.y;
        let u0 = dot(d, axu[q]) / l;
        let v0 = select(height, dot(d, ay), q == 0u) / l;
        let uv = vec2<f32>(cr * u0 - sr * v0 + offs.x, sr * u0 + cr * v0 + offs.y);
        let a = textureSampleLevel(e5_alb, e5_smp, uv, i32(k), lod).xyz;
        out.alb = out.alb + (a - mean) * wq;
        if ((E5_SPLIT & 16u) != 0u) {
            out.n = out.n + nrm * wq;
            out.rough = out.rough + 0.8 * wq;
        } else {
            let t = textureSampleLevel(e5_nr, e5_smp, uv, i32(k), lod);
            let tv = t.xyz * 2.0 - vec3<f32>(1.0);
            // reoriented on the surface (the twin rule): the plane's axes projected on the tangent plane, z along the surface normal
            // the texture's axes in the world: the gradients of u and v (F0: the twin's rule)
            let tx0 = axu[q] * cr - ay * sr;
            let ty0 = axu[q] * sr + ay * cr;
            let tx = normalize(tx0 - nrm * dot(tx0, nrm));
            let ty1 = ty0 - nrm * dot(ty0, nrm);
            let ty = normalize(ty1 - tx * dot(ty1, tx));
            out.n = out.n + (tx * tv.x + ty * tv.y + nrm * tv.z) * wq;
            out.rough = out.rough + t.w * wq;
        }
        w2 = w2 + wq * wq;
    }
    // the variance-preserving blend over the planes (as over the hex taps)
    out.alb = mean + out.alb / sqrt(w2);
    return out;
}

// The cell frame at the local up: the face plane's first axis on the tangent plane, turned.
fn e5_frame(up: vec3<f32>, ax: vec3<f32>, turn: u32) -> array<vec3<f32>, 2> {
    let e0 = normalize(ax - dot(ax, up) * up);
    let n0 = cross(up, e0);
    let t = e5_dir8(turn);
    let e = e0 * t.x + n0 * t.y;
    return array<vec3<f32>, 2>(e, cross(up, e));
}

// The tangent offset from a lattice point `(dx, dy)` metres away in the plane: `d . up = 0`.
fn e5_tangent(up: vec3<f32>, p: E5Pos, dx: f32, dy: f32) -> vec3<f32> {
    let c = -(dx * dot(p.ax, up) + dy * dot(p.ay, up)) / dot(p.an, up);
    return p.ax * dx + p.ay * dy + p.an * c;
}

// M2 for set `k`: the three hex cells around the fragment, weights b^4, the variance-preserving blend around the set's mean.
fn e5_m2(k: u32, p: E5Pos, nrm: vec3<f32>, up: vec3<f32>, height: f32, foot: f32) -> E5Sample {
    let l = f32(e5_period_u(k)) / 32.0;
    // the hex lattice's cell (the texture keeps its period l)
    let lu = e5_period_u(k) * E5_M2_CELLS;
    let hu = lu * 13 / 15;
    let lc = f32(lu) / 32.0;
    let lod = clamp(log2(max(foot, 1e-9) / (l / E5_SIZE)), 0.0, E5_TOP_LOD);
    let qx = e5_split(p.xi, p.xf, lu);
    let qy2 = e5_split(p.yi, p.yf, 2 * hu);
    let r = e5_split(p.yi, p.yf, hu);
    // q = x / L - y / (2h): its integer part and fraction
    let qf0 = qx.y - qy2.y;
    let qi = bitcast<i32>(qx.x) - bitcast<i32>(qy2.x) + i32(floor(qf0));
    let fq = qf0 - floor(qf0);
    let ri = bitcast<i32>(r.x);
    let fr = r.y;
    var tri: array<vec3<f32>, 3>;
    if (fq + fr < 1.0) {
        tri = array<vec3<f32>, 3>(vec3<f32>(0.0, 0.0, 1.0 - fq - fr), vec3<f32>(1.0, 0.0, fq), vec3<f32>(0.0, 1.0, fr));
    } else {
        tri = array<vec3<f32>, 3>(vec3<f32>(1.0, 1.0, fq + fr - 1.0), vec3<f32>(0.0, 1.0, 1.0 - fq), vec3<f32>(1.0, 0.0, 1.0 - fr));
    }
    var wsum = 0.0;
    var w: array<f32, 3>;
    var tbest = 0u;
    for (var t = 0u; t < 3u; t = t + 1u) {
        let b = max(tri[t].z, 0.0);
        w[t] = b * b * b * b;
        if (w[t] > w[tbest]) {
            tbest = t;
        }
    }
    for (var t = 0u; t < 3u; t = t + 1u) {
        if ((E5_SPLIT & 1u) != 0u && t != tbest) {
            w[t] = 0.0;
        }
        wsum = wsum + w[t];
    }
    let mean = e5_mean(k);
    var out: E5Sample;
    out.alb = vec3<f32>(0.0);
    out.n = vec3<f32>(0.0);
    out.rough = 0.0;
    var w2 = 0.0;
    let hm = f32(hu) / 32.0;
    for (var t = 0u; t < 3u; t = t + 1u) {
        let wt = w[t] / wsum;
        if (wt <= 0.0) {
            continue;
        }
        let i = qi + i32(tri[t].x);
        let j = ri + i32(tri[t].y);
        // the point's offset from the vertex (i, j) in metres: x = (q + r / 2) L, y = r h
        let dqv = fq - tri[t].x;
        let drv = fr - tri[t].y;
        let dx = (dqv + 0.5 * drv) * lc;
        let dy = drv * hm;
        let bedded = e5_bedded(k);
        let turn = select(e5_turn8(e5_hash(p.face, i, j, 11u)) * E5_TURN_SCALE, 0u, bedded);
        let rot = select(e5_turn8(e5_hash(p.face, i, j, 12u)) * u32(E5_ROT_SCALE), 0u, bedded);
        let fr2 = e5_frame(up, p.ax, turn);
        let d = e5_tangent(up, p, dx, dy);
        let offs = vec2<f32>(e5_hash(p.face, i, j, 13u), e5_hash(p.face, i, j, 14u));
        let s = e5_cell(k, nrm, up, d, height, fr2[0], fr2[1], offs, rot, lod, l);
        out.alb = out.alb + (s.alb - mean) * wt;
        out.n = out.n + s.n * wt;
        out.rough = out.rough + s.rough * wt;
        w2 = w2 + wt * wt;
    }
    out.alb = clamp(mean + out.alb / sqrt(w2), vec3<f32>(0.0), vec3<f32>(1.0));
    // the normal stays un-normalised: its length (the mips' averaging) scales the diffuse cosine, so the mean holds over the footprints
    return out;
}

// M1 for set `k`: cells of 64 m (2048 / 32 m) with a 4 m cross-fade, up to four cells.
fn e5_m1(k: u32, p: E5Pos, nrm: vec3<f32>, up: vec3<f32>, height: f32, foot: f32) -> E5Sample {
    let l = f32(e5_period_u(k)) / 32.0;
    let lod = clamp(log2(max(foot, 1e-9) / (l / E5_SIZE)), 0.0, E5_TOP_LOD);
    let cx = e5_split(p.xi, p.xf, 2048);
    let cy = e5_split(p.yi, p.yf, 2048);
    var out: E5Sample;
    out.alb = vec3<f32>(0.0);
    out.n = vec3<f32>(0.0);
    out.rough = 0.0;
    var wsum = 0.0;
    for (var di = -1; di <= 1; di = di + 1) {
        for (var dj = -1; dj <= 1; dj = dj + 1) {
            // the cell centre's offset in metres along each plane axis
            let ox = (cx.y - 0.5 - f32(di)) * 64.0;
            let oy = (cy.y - 0.5 - f32(dj)) * 64.0;
            let tx = clamp((32.0 + 2.0 - abs(ox)) / 4.0, 0.0, 1.0);
            let ty = clamp((32.0 + 2.0 - abs(oy)) / 4.0, 0.0, 1.0);
            let w0 = tx * tx * (3.0 - 2.0 * tx) * ty * ty * (3.0 - 2.0 * ty);
            let w = select(w0, select(0.0, 1.0, di == 0 && dj == 0), (E5_SPLIT & 1u) != 0u);
            if (w <= 0.0) {
                continue;
            }
            let i = bitcast<i32>(cx.x) + di;
            let j = bitcast<i32>(cy.x) + dj;
            let turn = select(e5_turn8(e5_hash(p.face, i, j, 1u)), 0u, e5_bedded(k));
            let fr2 = e5_frame(up, p.ax, turn);
            let d = e5_tangent(up, p, ox, oy);
            let offs = vec2<f32>(e5_hash(p.face, i, j, 2u), e5_hash(p.face, i, j, 3u));
            let s = e5_cell(k, nrm, up, d, height, fr2[0], fr2[1], offs, 0u, lod, l);
            out.alb = out.alb + s.alb * w;
            out.n = out.n + s.n * w;
            out.rough = out.rough + s.rough * w;
            wsum = wsum + w;
        }
    }
    out.alb = out.alb / wsum;
    out.n = out.n / wsum;
    out.rough = out.rough / wsum;
    return out;
}

// Two value-noise octaves on the face plane (cells `cu` in 1/32 m), in [-1, 1], faded by the footprint between 0.06 and 0.25 of the cell.
fn e5_noise(p: E5Pos, cu: i32, salt: u32, foot: f32) -> f32 {
    let f = 1.0 - smoothstep(0.06, 0.25, foot / (f32(cu) / 32.0));
    if (f <= 0.0) {
        return 0.0;
    }
    let gx = e5_split(p.xi, p.xf, cu);
    let gy = e5_split(p.yi, p.yf, cu);
    let i = bitcast<i32>(gx.x);
    let j = bitcast<i32>(gy.x);
    let sx = gx.y * gx.y * (3.0 - 2.0 * gx.y);
    let sy = gy.y * gy.y * (3.0 - 2.0 * gy.y);
    let c00 = 2.0 * e5_hash(p.face, i, j, salt) - 1.0;
    let c10 = 2.0 * e5_hash(p.face, i + 1, j, salt) - 1.0;
    let c01 = 2.0 * e5_hash(p.face, i, j + 1, salt) - 1.0;
    let c11 = 2.0 * e5_hash(p.face, i + 1, j + 1, salt) - 1.0;
    return mix(mix(c00, c10, sx), mix(c01, c11, sx), sy) * f;
}

fn e5_sample_on(k: u32, p: E5Pos, nrm: vec3<f32>, up: vec3<f32>, height: f32, foot: f32) -> E5Sample {
    if (E5_METHOD == 1u) {
        return e5_m1(k, p, nrm, up, height, foot);
    }
    return e5_m2(k, p, nrm, up, height, foot);
}

// ---- S-GroundTex-4 E3, ladder level 1 (M2): the projection and frame once per fragment for both sets. The cell turns are multiples of
// 45 degrees, so a tap's five plane normals are the fragment's five (the up and rot(e0, k 45 deg), k = 0..3) up to order and sign: the
// weights, their gain, the reoriented tangent axes and the tap offset's projection depend on the fragment only.
struct E5Frag {
    p: E5Pos,
    // (dx, dy) metres on the face plane -> the tangent offset along e0 and n0: de = m.x dx + m.y dy, dn = m.z dx + m.w dy
    m: vec4<f32>,
    // the normalised plane weights: the up plane, and the vertical planes of normal rot(e0, k 45 deg)
    wup: f32,
    wv: vec4<f32>,
    // the plane blend's variance-preserving gain, 1 / sqrt(sum of the squared weights)
    gain: f32,
    // e0 and n0 projected on the surface's tangent plane (the up plane's turned axes are their combinations)
    pe: vec3<f32>,
    pn: vec3<f32>,
    // the vertical planes' reoriented axes: x for the plane of normal +rot(e0, k 45 deg) (its negative for -), y for both
    tvx: array<vec3<f32>, 4>,
    tvy: array<vec3<f32>, 4>,
};

fn e5_frag(p: E5Pos, nrm: vec3<f32>, up: vec3<f32>) -> E5Frag {
    var f: E5Frag;
    f.p = p;
    let e0 = normalize(p.ax - dot(p.ax, up) * up);
    let n0 = cross(up, e0);
    // the tangent offset d = ax dx + ay dy + an c with d . up = 0 (e5_tangent), as two vectors
    let anu = dot(p.an, up);
    let gx = p.ax - p.an * (dot(p.ax, up) / anu);
    let gy = p.ay - p.an * (dot(p.ay, up) / anu);
    f.m = vec4<f32>(dot(gx, e0), dot(gy, e0), dot(gx, n0), dot(gy, n0));
    var x: array<f32, 5>;
    x[0] = abs(dot(nrm, up));
    for (var k = 0u; k < 4u; k = k + 1u) {
        let cs = e5_dir8(k);
        x[k + 1u] = abs(dot(nrm, e0 * cs.x + n0 * cs.y));
    }
    var best = 0.0;
    for (var k = 0u; k < 5u; k = k + 1u) {
        best = max(best, x[k]);
    }
    var w: array<f32, 5>;
    var ws = 0.0;
    for (var k = 0u; k < 5u; k = k + 1u) {
        let y = max(x[k] - (best - 0.10), 0.0);
        w[k] = y * y;
        ws = ws + w[k];
    }
    var w2 = 0.0;
    for (var k = 0u; k < 5u; k = k + 1u) {
        w[k] = w[k] / ws;
        w2 = w2 + w[k] * w[k];
    }
    f.wup = w[0];
    f.wv = vec4<f32>(w[1], w[2], w[3], w[4]);
    f.gain = 1.0 / sqrt(w2);
    f.pe = e0 - nrm * dot(e0, nrm);
    f.pn = n0 - nrm * dot(n0, nrm);
    let pu = up - nrm * dot(up, nrm);
    for (var k = 0u; k < 4u; k = k + 1u) {
        // the plane's horizontal axis cross(up, rot(e0, k 45 deg)) = cos n0 - sin e0, projected
        let cs = e5_dir8(k);
        let tx = normalize(f.pn * cs.x - f.pe * cs.y);
        f.tvx[k] = tx;
        f.tvy[k] = normalize(pu - tx * dot(pu, tx));
    }
    return f;
}

// One hex tap of set `k` from the fragment's frame: (dx, dy) the point's offset from the tap's vertex (metres on the face plane).
fn e5_cell_f(k: u32, f: E5Frag, nrm: vec3<f32>, dx: f32, dy: f32, height: f32, turn: u32, rot: u32, offs: vec2<f32>, lod: f32, l: f32, mean: vec3<f32>) -> E5Sample {
    let de = f.m.x * dx + f.m.y * dy;
    let dn = f.m.z * dx + f.m.w * dy;
    var out: E5Sample;
    out.alb = vec3<f32>(0.0);
    out.n = vec3<f32>(0.0);
    out.rough = 0.0;
    if (f.wup > 0.0) {
        // the up plane's uv and axes along rot(e0, (turn - rot) 45 deg) (the cell's turn and its in-plane turn)
        let cs = e5_dir8((turn + 8u - rot) & 7u);
        let uv = vec2<f32>((cs.x * de + cs.y * dn) / l + offs.x, (cs.x * dn - cs.y * de) / l + offs.y);
        let a = textureSampleLevel(e5_alb, e5_smp, uv, i32(k), lod).xyz;
        out.alb = out.alb + (a - mean) * f.wup;
        if ((E5_SPLIT & 16u) != 0u) {
            out.n = out.n + nrm * f.wup;
            out.rough = out.rough + 0.8 * f.wup;
        } else {
            let t = textureSampleLevel(e5_nr, e5_smp, uv, i32(k), lod);
            let tv = t.xyz * 2.0 - vec3<f32>(1.0);
            let tx = normalize(f.pe * cs.x + f.pn * cs.y);
            let ty1 = f.pn * cs.x - f.pe * cs.y;
            let ty = normalize(ty1 - tx * dot(ty1, tx));
            out.n = out.n + (tx * tv.x + ty * tv.y + nrm * tv.z) * f.wup;
            out.rough = out.rough + t.w * f.wup;
        }
    }
    for (var q = 1u; q < 5u; q = q + 1u) {
        // the tap's plane q has the normal rot(e0, (turn + q - 1) 45 deg): the fragment's plane m, with the sign s
        let j = (turn + q - 1u) & 7u;
        let m = j & 3u;
        var w: f32;
        if (E5_LADDER >= 2u) {
            w = e5_pick4s(f.wv, m);
        } else {
            w = f.wv[m];
        }
        if (w <= 0.0) {
            continue;
        }
        let s = select(1.0, -1.0, j >= 4u);
        let cs = e5_dir8(m);
        let uv = vec2<f32>(s * (cs.x * dn - cs.y * de) / l + offs.x, height / l + offs.y);
        let a = textureSampleLevel(e5_alb, e5_smp, uv, i32(k), lod).xyz;
        out.alb = out.alb + (a - mean) * w;
        if ((E5_SPLIT & 16u) != 0u) {
            out.n = out.n + nrm * w;
            out.rough = out.rough + 0.8 * w;
        } else {
            let t = textureSampleLevel(e5_nr, e5_smp, uv, i32(k), lod);
            let tv = t.xyz * 2.0 - vec3<f32>(1.0);
            var tvx: vec3<f32>;
            var tvy: vec3<f32>;
            if (E5_LADDER >= 2u) {
                tvx = e5_pick4v(f.tvx[0], f.tvx[1], f.tvx[2], f.tvx[3], m);
                tvy = e5_pick4v(f.tvy[0], f.tvy[1], f.tvy[2], f.tvy[3], m);
            } else {
                tvx = f.tvx[m];
                tvy = f.tvy[m];
            }
            out.n = out.n + (tvx * (s * tv.x) + tvy * tv.y + nrm * tv.z) * w;
            out.rough = out.rough + t.w * w;
        }
    }
    out.alb = mean + out.alb * f.gain;
    return out;
}

// M2 for set `k` from the fragment's frame (e5_m2's lattice, taps and blend).
fn e5_m2_f(k: u32, f: E5Frag, nrm: vec3<f32>, height: f32, foot: f32) -> E5Sample {
    let p = f.p;
    let l = f32(e5_period_u(k)) / 32.0;
    let lu = e5_period_u(k) * E5_M2_CELLS;
    let hu = lu * 13 / 15;
    let lc = f32(lu) / 32.0;
    let lod = clamp(log2(max(foot, 1e-9) / (l / E5_SIZE)), 0.0, E5_TOP_LOD);
    let qx = e5_split(p.xi, p.xf, lu);
    let qy2 = e5_split(p.yi, p.yf, 2 * hu);
    let r = e5_split(p.yi, p.yf, hu);
    let qf0 = qx.y - qy2.y;
    let qi = bitcast<i32>(qx.x) - bitcast<i32>(qy2.x) + i32(floor(qf0));
    let fq = qf0 - floor(qf0);
    let ri = bitcast<i32>(r.x);
    let fr = r.y;
    var tri: array<vec3<f32>, 3>;
    if (fq + fr < 1.0) {
        tri = array<vec3<f32>, 3>(vec3<f32>(0.0, 0.0, 1.0 - fq - fr), vec3<f32>(1.0, 0.0, fq), vec3<f32>(0.0, 1.0, fr));
    } else {
        tri = array<vec3<f32>, 3>(vec3<f32>(1.0, 1.0, fq + fr - 1.0), vec3<f32>(0.0, 1.0, 1.0 - fq), vec3<f32>(1.0, 0.0, 1.0 - fr));
    }
    var tbest = 0u;
    var w: array<f32, 3>;
    for (var t = 0u; t < 3u; t = t + 1u) {
        let b = max(tri[t].z, 0.0);
        w[t] = b * b * b * b;
        if (w[t] > w[tbest]) {
            tbest = t;
        }
    }
    var wsum = 0.0;
    for (var t = 0u; t < 3u; t = t + 1u) {
        if ((E5_SPLIT & 1u) != 0u && t != tbest) {
            w[t] = 0.0;
        }
        wsum = wsum + w[t];
    }
    let mean = e5_mean(k);
    var out: E5Sample;
    out.alb = vec3<f32>(0.0);
    out.n = vec3<f32>(0.0);
    out.rough = 0.0;
    var w2 = 0.0;
    let hm = f32(hu) / 32.0;
    let bedded = e5_bedded(k);
    for (var t = 0u; t < 3u; t = t + 1u) {
        let wt = w[t] / wsum;
        if (wt <= 0.0) {
            continue;
        }
        let i = qi + i32(tri[t].x);
        let j = ri + i32(tri[t].y);
        let dqv = fq - tri[t].x;
        let drv = fr - tri[t].y;
        let dx = (dqv + 0.5 * drv) * lc;
        let dy = drv * hm;
        let turn = select(e5_turn8(e5_hash(p.face, i, j, 11u)) * E5_TURN_SCALE, 0u, bedded);
        let rot = select(e5_turn8(e5_hash(p.face, i, j, 12u)) * u32(E5_ROT_SCALE), 0u, bedded);
        let offs = vec2<f32>(e5_hash(p.face, i, j, 13u), e5_hash(p.face, i, j, 14u));
        let s = e5_cell_f(k, f, nrm, dx, dy, height, turn, rot, offs, lod, l, mean);
        out.alb = out.alb + (s.alb - mean) * wt;
        out.n = out.n + s.n * wt;
        out.rough = out.rough + s.rough * wt;
        w2 = w2 + wt * wt;
    }
    out.alb = clamp(mean + out.alb / sqrt(w2), vec3<f32>(0.0), vec3<f32>(1.0));
    return out;
}

// ---- S-GroundTex-4 E3, ladder level 2 (M2): no indexed local arrays, no integer division.
// floor(a / b) without the integer divide: the f32 quotient is within 1 of it for |a| < 2^31 and b >= 39 (f32(a) is within |a| 2^-24 of a,
// so the quotient's error is under (2^31 2^-24 / 39) + 1 ulp < 1); one remainder test corrects it.
fn e5_fdiv2(a: i32, b: i32) -> i32 {
    var q = i32(floor(f32(a) / f32(b)));
    let r = a - q * b;
    q = q + select(0, -1, r < 0) + select(0, 1, r >= b);
    return q;
}

fn e5_pick4s(v: vec4<f32>, m: u32) -> f32 {
    return select(select(v.x, v.y, m == 1u), select(v.z, v.w, m == 3u), m >= 2u);
}

fn e5_pick4v(a: vec3<f32>, b: vec3<f32>, c: vec3<f32>, d: vec3<f32>, m: u32) -> vec3<f32> {
    return select(select(a, b, m == 1u), select(c, d, m == 3u), m >= 2u);
}

fn e5_pick5s(k: u32, a: f32, b: f32, c: f32, d: f32, e: f32) -> f32 {
    return select(select(select(select(a, b, k == 1u), c, k == 2u), d, k == 3u), e, k == 4u);
}

fn e5_pick5v(k: u32, a: vec3<f32>, b: vec3<f32>, c: vec3<f32>, d: vec3<f32>, e: vec3<f32>) -> vec3<f32> {
    return select(select(select(select(a, b, k == 1u), c, k == 2u), d, k == 3u), e, k == 4u);
}

// M2 for set `k` from the fragment's frame, level 2: the three taps as scalars (no `tri` or `w` array), the mean passed in.
fn e5_m2_f2(k: u32, f: E5Frag, nrm: vec3<f32>, height: f32, foot: f32, mean: vec3<f32>) -> E5Sample {
    let p = f.p;
    let l = f32(e5_period_u(k)) / 32.0;
    let lu = e5_period_u(k) * E5_M2_CELLS;
    let hu = lu * 13 / 15;
    let lc = f32(lu) / 32.0;
    let lod = clamp(log2(max(foot, 1e-9) / (l / E5_SIZE)), 0.0, E5_TOP_LOD);
    let qx = e5_split(p.xi, p.xf, lu);
    let qy2 = e5_split(p.yi, p.yf, 2 * hu);
    let r = e5_split(p.yi, p.yf, hu);
    let qf0 = qx.y - qy2.y;
    let qi = bitcast<i32>(qx.x) - bitcast<i32>(qy2.x) + i32(floor(qf0));
    let fq = qf0 - floor(qf0);
    let ri = bitcast<i32>(r.x);
    let fr = r.y;
    let lo = fq + fr < 1.0;
    let t0 = select(vec3<f32>(1.0, 1.0, fq + fr - 1.0), vec3<f32>(0.0, 0.0, 1.0 - fq - fr), lo);
    let t1 = select(vec3<f32>(0.0, 1.0, 1.0 - fq), vec3<f32>(1.0, 0.0, fq), lo);
    let t2 = select(vec3<f32>(1.0, 0.0, 1.0 - fr), vec3<f32>(0.0, 1.0, fr), lo);
    let b0 = max(t0.z, 0.0);
    let b1 = max(t1.z, 0.0);
    let b2 = max(t2.z, 0.0);
    var w0 = b0 * b0 * b0 * b0;
    var w1 = b1 * b1 * b1 * b1;
    var w2 = b2 * b2 * b2 * b2;
    if ((E5_SPLIT & 1u) != 0u) {
        // the strongest tap only (the first of equals, as level 1)
        let k0 = w0 >= w1 && w0 >= w2;
        let k1 = !k0 && w1 >= w2;
        w0 = select(0.0, w0, k0);
        w1 = select(0.0, w1, k1);
        w2 = select(0.0, w2, !k0 && !k1);
    }
    let wsum = w0 + w1 + w2;
    var out: E5Sample;
    out.alb = vec3<f32>(0.0);
    out.n = vec3<f32>(0.0);
    out.rough = 0.0;
    var wq = 0.0;
    let hm = f32(hu) / 32.0;
    let bedded = e5_bedded(k);
    for (var t = 0u; t < 3u; t = t + 1u) {
        let wt = select(select(w0, w1, t == 1u), w2, t == 2u) / wsum;
        if (wt <= 0.0) {
            continue;
        }
        let tv = select(select(t0, t1, t == 1u), t2, t == 2u);
        let i = qi + i32(tv.x);
        let j = ri + i32(tv.y);
        let dqv = fq - tv.x;
        let drv = fr - tv.y;
        let dx = (dqv + 0.5 * drv) * lc;
        let dy = drv * hm;
        let turn = select(e5_turn8(e5_hash(p.face, i, j, 11u)) * E5_TURN_SCALE, 0u, bedded);
        let rot = select(e5_turn8(e5_hash(p.face, i, j, 12u)) * u32(E5_ROT_SCALE), 0u, bedded);
        let offs = vec2<f32>(e5_hash(p.face, i, j, 13u), e5_hash(p.face, i, j, 14u));
        let s = e5_cell_f(k, f, nrm, dx, dy, height, turn, rot, offs, lod, l, mean);
        out.alb = out.alb + (s.alb - mean) * wt;
        out.n = out.n + s.n * wt;
        out.rough = out.rough + s.rough * wt;
        wq = wq + wt * wt;
    }
    out.alb = clamp(mean + out.alb / sqrt(wq), vec3<f32>(0.0), vec3<f32>(1.0));
    return out;
}

// The cube edge for a fragment: the dominant axis a, the second axis b and the distance from the edge (metres).
struct E5Edge {
    a: u32,
    b: u32,
    dist: f32,
};

fn e5_edge(node_index: u32, local: vec3<f32>, up: vec3<f32>) -> E5Edge {
    var ed: E5Edge;
    ed.a = e5_dominant(up);
    let au = abs(up);
    ed.b = select(0u, 1u, ed.a == 0u);
    for (var i = 0u; i < 3u; i = i + 1u) {
        if (i != ed.a && au[i] > au[ed.b]) {
            ed.b = i;
        }
    }
    let c = e5_cells(node_index, local);
    let cell = bitcast<vec3<i32>>(c[0]);
    let sa = select(-1, 1, cell[ed.a] >= 0);
    let sb = select(-1, 1, cell[ed.b] >= 0);
    let di = sa * cell[ed.a] - sb * cell[ed.b];
    ed.dist = (f32(di) + f32(sa) * c[1][ed.a] - f32(sb) * c[1][ed.b]) / (32.0 * 1.41421356);
    return ed;
}

fn e5_band(k: u32) -> f32 {
    return 2.0 * f32(e5_period_u(k) * E5_M2_CELLS) / 32.0;
}

// M2 for set `k` with the cube-edge cross-fade, from the fragment's frames on the two faces (fb is read only inside the band).
fn e5_sample_f(k: u32, ed: E5Edge, fa: E5Frag, fb: E5Frag, nrm: vec3<f32>, height: f32, foot: f32) -> E5Sample {
    let t = clamp(ed.dist / e5_band(k), 0.0, 1.0);
    let wa = 0.5 + 0.5 * t * t * (3.0 - 2.0 * t);
    var s_a: E5Sample;
    if (E5_LADDER >= 2u) {
        s_a = e5_m2_f2(k, fa, nrm, height, foot, e5_mean(k));
    } else {
        s_a = e5_m2_f(k, fa, nrm, height, foot);
    }
    if (wa >= 1.0) {
        return s_a;
    }
    var s_b: E5Sample;
    if (E5_LADDER >= 2u) {
        s_b = e5_m2_f2(k, fb, nrm, height, foot, e5_mean(k));
    } else {
        s_b = e5_m2_f(k, fb, nrm, height, foot);
    }
    var out: E5Sample;
    out.alb = mix(s_b.alb, s_a.alb, wa);
    out.n = mix(s_b.n, s_a.n, wa);
    out.rough = mix(s_b.rough, s_a.rough, wa);
    return out;
}

// Across the cube edges: within the band of the edge the neighbouring face's lattice is sampled too and the two are cross-faded by the
// distance from the edge, `(|p_a| - |p_b|) / sqrt 2`, exact from the integer anchors (|cell| ~ 2e8 fits an i32 difference).
fn e5_sample(k: u32, node_index: u32, local: vec3<f32>, nrm: vec3<f32>, up: vec3<f32>, height: f32, foot: f32) -> E5Sample {
    if (E5_LADDER >= 1u && E5_METHOD == 2u) {
        let ed = e5_edge(node_index, local, up);
        let fa = e5_frag(e5_pos_axis(node_index, local, up, ed.a), nrm, up);
        var fb = fa;
        if (ed.dist < e5_band(k)) {
            fb = e5_frag(e5_pos_axis(node_index, local, up, ed.b), nrm, up);
        }
        return e5_sample_f(k, ed, fa, fb, nrm, height, foot);
    }
    let a = e5_dominant(up);
    let au = abs(up);
    var b = select(0u, 1u, a == 0u);
    for (var i = 0u; i < 3u; i = i + 1u) {
        if (i != a && au[i] > au[b]) {
            b = i;
        }
    }
    let c = e5_cells(node_index, local);
    let cell = bitcast<vec3<i32>>(c[0]);
    let sa = select(-1, 1, cell[a] >= 0);
    let sb = select(-1, 1, cell[b] >= 0);
    let di = sa * cell[a] - sb * cell[b];
    let dist = (f32(di) + f32(sa) * c[1][a] - f32(sb) * c[1][b]) / (32.0 * 1.41421356);
    let band = select(2.0 * f32(e5_period_u(k) * E5_M2_CELLS) / 32.0, 4.0, E5_METHOD == 1u);
    let t = clamp(dist / band, 0.0, 1.0);
    let wa = 0.5 + 0.5 * t * t * (3.0 - 2.0 * t);
    let s_a = e5_sample_on(k, e5_pos_axis(node_index, local, up, a), nrm, up, height, foot);
    if (wa >= 1.0) {
        return s_a;
    }
    let s_b = e5_sample_on(k, e5_pos_axis(node_index, local, up, b), nrm, up, height, foot);
    var out: E5Sample;
    out.alb = mix(s_b.alb, s_a.alb, wa);
    out.n = mix(s_b.n, s_a.n, wa);
    out.rough = mix(s_b.rough, s_a.rough, wa);
    return out;
}

// The replacement of the ground detail: today's material weights (with the methods' break-up) mapped to the five sets, the two strongest sets
// sampled and mixed, the macro tint from moisture, insolation and noise, the roughness from moisture.
fn ground_detail(node_index: u32, local: vec3<f32>, normal: vec3<f32>, up: vec3<f32>, t: f32, p: f32, h: f32, drv: vec3<f32>, chn: vec2<f32>) -> GroundDetail {
    var out: GroundDetail;
    out.mul = vec3<f32>(1.0);
    out.normal = normal;
    out.rough = -1.0;
    out.tone = vec3<f32>(0.0);
    out.w = vec4<f32>(0.0);
    out.w2 = vec2<f32>(0.0);
    let foot = max(abs(fwidth(local.x)), max(abs(fwidth(local.y)), abs(fwidth(local.z))));
    out.foot = foot;
    let strength = g.detail.x;
    if (strength <= 0.0 && g.mode.x < 11u) {
        return out;
    }
    let n = normalize(normal);
    let pos = e5_pos(node_index, local, up);
    let cs = clamp(dot(n, up), 0.0, 1.0);
    var bu = 0.0;
    if ((E5_SPLIT & 8u) == 0u) {
        bu = 0.65 * e5_noise(pos, E5_BREAKUP_C1, 21u, foot) + 0.35 * e5_noise(pos, E5_BREAKUP_C2, 22u, foot);
    }
    let cs_w = clamp(cs + 0.08 * bu, 0.0, 1.0);
    let mw = material_weights(vec4<f32>(cs_w, h, t, p), vec4<f32>(0.0, drv.x, drv.y, drv.z), chn);
    out.w = mw.a;
    out.w2 = mw.b;
    // rock, sand, grass, soil, scree, wet -> rock 0, scree 1, snow 2, grass 3, soil 4 (sand and wet ground take the soil set)
    // level 2: the five set weights as scalars (rock, scree, snow, grass, soil) and the top two by comparisons
    let s0 = mw.a.x;
    let s1 = mw.b.x;
    let s2 = 0.0;
    let s3 = mw.a.z;
    let s4 = mw.a.y + mw.a.w + mw.b.y;
    var sw = array<f32, 5>(s0, s1, s2, s3, s4);
    var k1 = 0u;
    var k2 = 1u;
    if (E5_LADDER < 2u) {
        for (var k = 1u; k < 5u; k = k + 1u) {
            if (sw[k] > sw[k1]) {
                k1 = k;
            }
        }
        k2 = select(0u, 1u, k1 == 0u);
        for (var k = 0u; k < 5u; k = k + 1u) {
            if (k != k1 && sw[k] > sw[k2]) {
                k2 = k;
            }
        }
    }
    if (E5_LADDER >= 2u) {
        // the first strongest (the lowest index among equals) and the strongest other, as the loops above choose
        k1 = 0u;
        var best1 = s0;
        for (var k = 1u; k < 5u; k = k + 1u) {
            let v = e5_pick5s(k, s0, s1, s2, s3, s4);
            if (v > best1) {
                k1 = k;
                best1 = v;
            }
        }
        k2 = select(0u, 1u, k1 == 0u);
        var best2 = e5_pick5s(k2, s0, s1, s2, s3, s4);
        for (var k = 0u; k < 5u; k = k + 1u) {
            let v = e5_pick5s(k, s0, s1, s2, s3, s4);
            if (k != k1 && v > best2) {
                k2 = k;
                best2 = v;
            }
        }
    }
    var sk1: f32;
    var sk2: f32;
    if (E5_LADDER >= 2u) {
        sk1 = e5_pick5s(k1, s0, s1, s2, s3, s4);
        sk2 = e5_pick5s(k2, s0, s1, s2, s3, s4);
    } else {
        sk1 = sw[k1];
        sk2 = sw[k2];
    }
    let wsum = sk1 + sk2;
    if (wsum <= 0.0) {
        return out;
    }
    let height = h;
    // the world's colour per set (today's material table, terrain.rs): the soil set takes sand, soil and wet ground by their weights
    let wsoil = max(mw.a.y + mw.a.w + mw.b.y, 1e-6);
    let soil_c = (mw.a.y * vec3<f32>(0.58, 0.50, 0.36) + mw.a.w * vec3<f32>(0.12, 0.08, 0.05) + mw.b.y * vec3<f32>(0.07, 0.06, 0.05)) / wsoil;
    let c_rock = vec3<f32>(0.285, 0.275, 0.265);
    let c_scree = vec3<f32>(0.33, 0.31, 0.29);
    let c_snow = vec3<f32>(0.8, 0.8, 0.8);
    let c_grass = vec3<f32>(0.10, 0.20, 0.045);
    let world_c = array<vec3<f32>, 5>(c_rock, c_scree, c_snow, c_grass, soil_c);
    var wc1: vec3<f32>;
    var wc2: vec3<f32>;
    if (E5_LADDER >= 2u) {
        wc1 = e5_pick5v(k1, c_rock, c_scree, c_snow, c_grass, soil_c);
        wc2 = e5_pick5v(k2, c_rock, c_scree, c_snow, c_grass, soil_c);
    } else {
        wc1 = world_c[k1];
        wc2 = world_c[k2];
    }
    var a: E5Sample;
    var ed: E5Edge;
    var fa: E5Frag;
    var fb: E5Frag;
    let ladder = E5_LADDER >= 1u && E5_METHOD == 2u;
    if (ladder) {
        // level 1: the frames once per fragment for both sets (the second face's only inside the wider band of the two)
        ed = e5_edge(node_index, local, up);
        fa = e5_frag(e5_pos_axis(node_index, local, up, ed.a), n, up);
        fb = fa;
        if (ed.dist < max(e5_band(k1), e5_band(k2))) {
            fb = e5_frag(e5_pos_axis(node_index, local, up, ed.b), n, up);
        }
        if (E5_LADDER < 3u) {
            a = e5_sample_f(k1, ed, fa, fb, n, height, foot);
        }
    } else {
        a = e5_sample(k1, node_index, local, n, up, height, foot);
    }
    var alb: vec3<f32>;
    var nn: vec3<f32>;
    var rough: f32;
    let two = sk2 > 0.0 && (E5_SPLIT & 4u) == 0u;
    if (E5_LADDER >= 3u && ladder) {
        // level 3: one M2 call site over the (set, face) pairs: (k1, a), (k1, b), then (k2, a), (k2, b); a run-time count keeps the loop
        // from being unrolled into four inlined copies
        var acc1: E5Sample;
        acc1.alb = vec3<f32>(0.0);
        acc1.n = vec3<f32>(0.0);
        acc1.rough = 0.0;
        var acc2 = acc1;
        let count = select(2u, 4u, two);
        for (var i = 0u; i < count; i = i + 1u) {
            let second = i >= 2u;
            let onb = (i & 1u) == 1u;
            let k = select(k1, k2, second);
            let tb = clamp(ed.dist / e5_band(k), 0.0, 1.0);
            let wa = 0.5 + 0.5 * tb * tb * (3.0 - 2.0 * tb);
            let wf = select(wa, 1.0 - wa, onb);
            if (wf <= 0.0) {
                continue;
            }
            var f = fa;
            if (onb) {
                f = fb;
            }
            let s = e5_m2_f2(k, f, n, height, foot, e5_mean(k));
            if (second) {
                acc2.alb = acc2.alb + s.alb * wf;
                acc2.n = acc2.n + s.n * wf;
                acc2.rough = acc2.rough + s.rough * wf;
            } else {
                acc1.alb = acc1.alb + s.alb * wf;
                acc1.n = acc1.n + s.n * wf;
                acc1.rough = acc1.rough + s.rough * wf;
            }
        }
        alb = e5_colour(k1, acc1.alb, wc1);
        nn = acc1.n;
        rough = acc1.rough;
        if (two) {
            let w1 = sk1 / wsum;
            alb = mix(e5_colour(k2, acc2.alb, wc2), alb, w1);
            nn = mix(acc2.n, acc1.n, w1);
            rough = mix(acc2.rough, acc1.rough, w1);
        }
    } else {
        alb = e5_colour(k1, a.alb, wc1);
        nn = a.n;
        rough = a.rough;
        if (two) {
            var b: E5Sample;
            if (ladder) {
                b = e5_sample_f(k2, ed, fa, fb, n, height, foot);
            } else {
                b = e5_sample(k2, node_index, local, n, up, height, foot);
            }
            let w1 = sk1 / wsum;
            alb = mix(e5_colour(k2, b.alb, wc2), alb, w1);
            nn = mix(b.n, a.n, w1);
            rough = mix(b.rough, a.rough, w1);
        }
    }
    var b64 = 0.0;
    if ((E5_SPLIT & 8u) == 0u) {
        b64 = 0.65 * e5_noise(pos, 2048, 31u, 0.0) + 0.35 * e5_noise(pos, 512, 32u, 0.0);
    }
    let tint = 1.0 + 0.12 * (drv.y - 0.5) - 0.08 * (drv.z - 0.5) + 0.06 * b64;
    // the length-preserving shading: the albedo takes the blended normal's length, the shading normal its direction
    let len = max(length(nn), 1e-4);
    out.tone = clamp(alb * tint * mix(1.0, len, strength), vec3<f32>(0.0), vec3<f32>(1.0));
    out.rough = rough * (1.0 - 0.3 * clamp(drv.y, 0.0, 1.0));
    out.normal = normalize(mix(n, nn / len, strength));
    return out;
}
