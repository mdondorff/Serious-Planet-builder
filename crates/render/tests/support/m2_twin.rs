//! TEST-232 (S-GroundTex-5 E1, REND-091): E5-O5's CPU twin of M2 at S-GroundTex-4 E3's level 11, moved from the spike (`spike/e5-methods`
//! f1c21f5bc, `crates/app/examples/ground_reqs/e5.rs`) into the render tests, on in-memory sets (no library read): the trilinear sampler, the cell
//! frames and planes, and M2 (the hex fetch with the variance-preserving blend, the level 8 to 10 rules and the fades). The set's mean albedo is the
//! grey of its mean luminance and its far roughness the manifest's mean, as the shader's `e5_mean` and `e5_nrtop` (REND-091).
use planet_core::cube::{direction_to_face, TangentWarp};
use planet_core::{Face, Vec3};

pub type V3 = [f64; 3];

/// A map's mip chain: `levels[l]` is `size >> l` square, RGBA in linear values (albedo: linear RGB; normal-roughness: REND-090's stereographic direction p,
/// g = the mip's mean normal length, roughness; see [`nr_texel`]).
pub struct Map {
    pub size: usize,
    pub levels: Vec<Vec<[f32; 4]>>,
}

/// A filtered normal-roughness texel of REND-090's layout `(px, py, g, roughness)` as the shader turns it into `(n, roughness)`: the filtered
/// stereographic projection decoded, `n = (2p, 1 - |p|^2) / (1 + |p|^2)`, times the filtered g (`m2.wgsl`'s `m2_nr`).
pub fn nr_texel(t: [f64; 4]) -> [f64; 4] {
    let q = t[0] * t[0] + t[1] * t[1];
    let k = t[2] / (1.0 + q);
    [2.0 * t[0] * k, 2.0 * t[1] * k, (1.0 - q) * k, t[3]]
}

pub struct Set {
    pub name: String,
    pub period_m: f64,
    pub bedded: bool,
    pub albedo: Map,
    pub nr: Map,
    pub mean_albedo: V3,
    pub mean_roughness: f64,
    pub mean_height: f64,
    pub far_g: f64,
}

// ------------------------------------------------------------------ the sampler (C7 CPU reference)

/// Bilinear at level `l` with wrap-around, `u`, `v` in periods.
fn bilinear(map: &Map, l: usize, u: f64, v: f64) -> [f64; 4] {
    let s = map.size >> l;
    let lev = &map.levels[l];
    let (x, y) = (u.rem_euclid(1.0) * s as f64 - 0.5, v.rem_euclid(1.0) * s as f64 - 0.5);
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let wrap = |i: f64| (i as i64).rem_euclid(s as i64) as usize;
    let (xa, xb, ya, yb) = (wrap(x0), wrap(x0 + 1.0), wrap(y0), wrap(y0 + 1.0));
    let t = |xx: usize, yy: usize| lev[yy * s + xx];
    let mut o = [0.0; 4];
    for (c, oc) in o.iter_mut().enumerate() {
        let a = f64::from(t(xa, ya)[c]) * (1.0 - fx) + f64::from(t(xb, ya)[c]) * fx;
        let b = f64::from(t(xa, yb)[c]) * (1.0 - fx) + f64::from(t(xb, yb)[c]) * fx;
        *oc = a * (1.0 - fy) + b * fy;
    }
    o
}

/// Trilinear at the LOD of a footprint `foot` metres for a map of `period` metres (LOD `log2(foot / texel)`, clamped to the chain).
pub fn sample(map: &Map, u: f64, v: f64, foot: f64, period: f64) -> [f64; 4] {
    let texel = period / map.size as f64;
    let top = (map.levels.len() - 1) as f64;
    let lod = (foot / texel).max(1e-12).log2().clamp(0.0, top);
    let l0 = lod.floor() as usize;
    let f = lod - l0 as f64;
    let a = bilinear(map, l0, u, v);
    if f <= 0.0 || l0 + 1 >= map.levels.len() {
        return a;
    }
    let b = bilinear(map, l0 + 1, u, v);
    [0, 1, 2, 3].map(|c| a[c] * (1.0 - f) + b[c] * f)
}

// ------------------------------------------------------------------ cells, frames and planes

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

/// The cell hash: a function of the face and the cell's integer coordinates only (E5-O4), in [0, 1): u32 arithmetic, the WGSL's `e5_hash` bit for bit.
pub fn hash01(face: u8, i: i64, j: i64, salt: u32) -> f64 {
    let mut h = (i as i32 as u32).wrapping_mul(0x8da6_b343)
        ^ (j as i32 as u32).wrapping_mul(0xd816_3841)
        ^ u32::from(face).wrapping_mul(0xcb1a_b31f)
        ^ salt.wrapping_mul(0x9e37_79b1);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    f64::from(h >> 8) / 16_777_216.0
}

/// The lattice plane of a world point: its face (the dominant axis), the two world coordinates in that face's plane (metres, planet-fixed:
/// exact on the GPU through per-node integer anchors, CON-11) and the plane's axes and normal axis.
pub fn face_plane(p: V3) -> (Face, f64, f64, V3, V3, V3) {
    let (face, _, _) = direction_to_face(&TangentWarp, Vec3::new(p[0], p[1], p[2]).normalized());
    let axis = (face.0 / 2) as usize; // faces 0/1 +-x, 2/3 +-y, 4/5 +-z
    let unit_axis = |i: usize| {
        let mut v = [0.0; 3];
        v[i] = 1.0;
        v
    };
    let (ia, ib) = match axis {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    };
    (face, p[ia], p[ib], unit_axis(ia), unit_axis(ib), unit_axis(axis))
}

/// The lattice plane of the face whose axis is `axis` (0 x, 1 y, 2 z), on the side of `p`.
pub fn face_plane_axis(p: V3, axis: usize) -> (Face, f64, f64, V3, V3, V3) {
    let unit_axis = |i: usize| {
        let mut v = [0.0; 3];
        v[i] = 1.0;
        v
    };
    let (ia, ib) = match axis {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    };
    let face = Face((2 * axis + usize::from(p[axis] < 0.0)) as u8);
    (face, p[ia], p[ib], unit_axis(ia), unit_axis(ib), unit_axis(axis))
}

/// The two faces a point may take its lattice from and their weights: the dominant axis `a`, the second `b`, and the weight of `a`,
/// `0.5 + 0.5 smoothstep(0, band, d)` with `d = (|p_a| - |p_b|) / sqrt 2` the point's distance from the cube edge between them (metres).
pub fn face_weights(p: V3, band: f64) -> (usize, usize, f64) {
    let a3 = [p[0].abs(), p[1].abs(), p[2].abs()];
    let a = if a3[0] >= a3[1] && a3[0] >= a3[2] {
        0
    } else if a3[1] >= a3[2] {
        1
    } else {
        2
    };
    let b = (0..3).filter(|&i| i != a).max_by(|&i, &j| a3[i].partial_cmp(&a3[j]).unwrap().then(j.cmp(&i))).unwrap();
    let d = (a3[a] - a3[b]) / std::f64::consts::SQRT_2;
    let t = (d / band).clamp(0.0, 1.0);
    (a, b, 0.5 + 0.5 * t * t * (3.0 - 2.0 * t))
}

/// A method across the cube edges: the face's lattice, cross-faded with the neighbouring face's within `band` metres of the edge (twice the samples there).
fn across_faces(p: V3, band: f64, f: &dyn Fn((Face, f64, f64, V3, V3, V3)) -> (V3, V3, f64, f64)) -> (V3, V3, f64, f64) {
    let (a, b, wa) = face_weights(p, band);
    let sa = f(face_plane_axis(p, a));
    if wa >= 1.0 {
        return sa;
    }
    let sb = f(face_plane_axis(p, b));
    (
        add(mul(sa.0, wa), mul(sb.0, 1.0 - wa)),
        add(mul(sa.1, wa), mul(sb.1, 1.0 - wa)),
        sa.2 * wa + sb.2 * (1.0 - wa),
        sa.3 * wa + sb.3 * (1.0 - wa),
    )
}

/// The tangent-plane offset from a lattice point `(xc, yc)` of the face plane to the point `p`: the vector `d` with the plane components
/// `(x - xc, y - yc)` and `d . up = 0` (the projection along the local up).
pub fn tangent_offset(p: V3, up: V3, x: f64, y: f64, xc: f64, yc: f64, ax: V3, ay: V3, an: V3) -> V3 {
    let (a, b) = (x - xc, y - yc);
    let c = -(a * dot(ax, up) + b * dot(ay, up)) / dot(an, up);
    let _ = p;
    add(add(mul(ax, a), mul(ay, b)), mul(an, c))
}

/// The eight turns of 45 degrees as exact constants (cos, sin): no transcendental, the WGSL `e5_dir8` (E5-O5, F2).
pub fn dir8(i: u32) -> (f64, f64) {
    const C: f64 = 0.707_106_781_186_547_6;
    match i & 7 {
        0 => (1.0, 0.0),
        1 => (C, C),
        2 => (0.0, 1.0),
        3 => (-C, C),
        4 => (-1.0, 0.0),
        5 => (-C, -C),
        6 => (0.0, -1.0),
        _ => (C, -C),
    }
}

/// A turn index from a cell hash in [0, 1).
pub fn turn8(h: f64) -> u32 {
    ((h * 8.0) as u32).min(7)
}

/// A cell frame at the local up: the face plane first axis projected on the tangent plane, turned by `turn` x 45 degrees about the up.
pub fn cell_frame(up: V3, ax: V3, turn: u32) -> (V3, V3) {
    let e0 = unit(sub(ax, mul(up, dot(ax, up))));
    let n0 = cross(up, e0);
    let (c, s) = dir8(turn);
    let e = add(mul(e0, c), mul(n0, s));
    (e, cross(up, e))
}

/// The five planes of a cell (the up plane, then four vertical planes at 45-degree steps): each plane's normal and in-plane axes (u, v).
pub fn planes(up: V3, e: V3, n: V3) -> [(V3, V3, V3); 5] {
    let mut out = [(up, e, n); 5];
    for k in 0..4 {
        let (c, s) = dir8(k as u32);
        let normal = add(mul(e, c), mul(n, s));
        let h = cross(up, normal);
        out[k + 1] = (normal, h, up);
    }
    out
}

/// The plane weights: `max(0, |n . a_k| - (best - 0.10))^2`, normalised (E5-O3).
pub fn plane_weights(nrm: V3, pl: &[(V3, V3, V3); 5]) -> [f64; 5] {
    let c: Vec<f64> = pl.iter().map(|p| dot(nrm, p.0).abs()).collect();
    let best = c.iter().copied().fold(0.0, f64::max);
    let mut w = [0.0; 5];
    for k in 0..5 {
        w[k] = (c[k] - (best - 0.10)).max(0.0).powi(2);
    }
    let s: f64 = w.iter().sum();
    w.map(|x| x / s)
}

/// The stretch of each plane on a surface of normal `nrm` (`1 / |n . a_k|`), for REND-081's white-box metric.
pub fn plane_stretch(nrm: V3, pl: &[(V3, V3, V3); 5]) -> [f64; 5] {
    let mut s = [0.0; 5];
    for k in 0..5 {
        s[k] = 1.0 / dot(nrm, pl[k].0).abs().max(1e-9);
    }
    s
}

/// One cell's sample of a set: the planes' albedo (linear RGB), the tangent-space normal turned into world space and the roughness, blended by the plane weights.
fn cell_sample(
    set: &Set,
    nrm: V3,
    foot: f64,
    d: V3,
    height: f64,
    up: V3,
    e: V3,
    n: V3,
    offs: [f64; 2],
    rot: u32,
    udn: bool,
) -> (V3, V3, f64, f64) {
    let pl = planes(up, e, n);
    let w = plane_weights(nrm, &pl);
    let (mut alb, mut wn, mut rough, mut h_acc) = ([0.0; 3], [0.0; 3], 0.0, 0.0);
    for k in 0..5 {
        if w[k] <= 0.0 {
            continue;
        }
        // the in-plane turn applies to the up plane only: a vertical plane keeps its v on the height (offsets only; E5-O5, F1)
        let (cr, sr) = dir8(if k == 0 { rot } else { 0 });
        let (_, ax, ay) = pl[k];
        // the up plane reads the tangent offset on (e, n); a vertical plane its horizontal axis and the height (layers level, REND-085)
        let (u0, v0) = if k == 0 {
            (dot(d, ax) / set.period_m, dot(d, ay) / set.period_m)
        } else {
            (dot(d, ax) / set.period_m, height / set.period_m)
        };
        let (u, v) = (cr * u0 - sr * v0 + offs[0], sr * u0 + cr * v0 + offs[1]);
        let a = sample(&set.albedo, u, v, foot, set.period_m);
        // REND-090's layout: the direction's stereographic projection and g filtered apart, decoded after the filter, the tangent normal the direction times g
        let t = nr_texel(sample(&set.nr, u, v, foot, set.period_m));
        // the tangent-space normal reoriented on the surface: the plane's axes (turned by rot) projected on the surface's tangent plane
        // (Gram-Schmidt), z along the surface normal; on the plane's normal the macro slope was lost (2026-12-09)
        // the texture's axes in the world: the gradients of u and v (F0, 2026-12-09: the axes turned by +r while the uv turned by -r)
        let tx0 = sub(mul(ax, cr), mul(ay, sr));
        let ty0 = add(mul(ax, sr), mul(ay, cr));
        let (tx, ty) = if udn {
            // E3 level 10 (UDN-like): the axes projected on the tangent plane, neither normalised nor made orthogonal
            (sub(tx0, mul(nrm, dot(tx0, nrm))), sub(ty0, mul(nrm, dot(ty0, nrm))))
        } else {
            let tx = unit(sub(tx0, mul(nrm, dot(tx0, nrm))));
            (tx, unit(sub(sub(ty0, mul(nrm, dot(ty0, nrm))), mul(tx, dot(ty0, tx)))))
        };
        let tn = add(add(mul(tx, t[0]), mul(ty, t[1])), mul(nrm, t[2]));
        alb = add(alb, mul(sub([a[0], a[1], a[2]], set.mean_albedo), w[k]));
        h_acc += (a[3] - set.mean_height) * w[k];
        wn = add(wn, mul(tn, w[k]));
        rough += w[k] * t[3];
    }
    // the variance-preserving blend over the planes (as over the hex taps): a two-plane mix keeps the contrast of one plane
    let w2: f64 = w.iter().map(|x| x * x).sum();
    let gain = 1.0 / w2.sqrt();
    (add(set.mean_albedo, mul(alb, gain)), wn, rough, set.mean_height + h_acc * gain)
}

/// M1: cells of 64 m with a 4 m cross-fade (a partition of unity of smoothstep ramps; up to four cells at a corner), on the face plane's coordinates.
/// M2: the hex fetch: the three hex cells around the point (centres on a triangle lattice of one period in the face plane), weights `b_i^4`
/// normalised, the albedo blended with the variance-preserving rule around the set's mean, a random turn and in-plane rotation (none for a bedded set)
/// and an offset per cell.
pub fn m2_sample(set: &Set, p: V3, nrm: V3, foot: f64, radius: f64) -> (V3, V3, f64, f64) {
    across_faces(p, 2.0 * set.period_m, &|pl| m2_on(set, p, nrm, foot, radius, pl))
}

/// M2 as the shader's ground detail uses it per set: `m2_sample` (the twin of `e5_sample`), and from E3's ladder level 4 the distance fade.
pub fn m2_detail(set: &Set, p: V3, nrm: V3, foot: f64, radius: f64) -> (V3, V3, f64, f64) {
    let ladder = 11u32;
    if ladder < 4 {
        return m2_sample(set, p, nrm, foot, radius);
    }
    // S-GroundTex-4 E3 level 4: the distance fade over the texture LOD (8.5 to 9.5) to the manifest's far value (`e5_far`)
    let texel = set.period_m / set.albedo.size as f64;
    let top = (set.albedo.levels.len() - 1) as f64;
    let lod = (foot / texel).max(1e-12).log2().clamp(0.0, top);
    let x = ((lod - 8.5) / 1.0).clamp(0.0, 1.0);
    let tf = x * x * (3.0 - 2.0 * x);
    let far = (set.mean_albedo, mul(nrm, set.far_g), set.mean_roughness, set.mean_height);
    if tf >= 1.0 {
        return far;
    }
    let m = across_faces(p, 2.0 * set.period_m, &|pl| m2_on(set, p, nrm, foot, radius, pl));
    if tf <= 0.0 {
        return m;
    }
    (
        add(mul(m.0, 1.0 - tf), mul(far.0, tf)),
        add(mul(m.1, 1.0 - tf), mul(far.1, tf)),
        m.2 * (1.0 - tf) + far.2 * tf,
        m.3 * (1.0 - tf) + far.3 * tf,
    )
}

fn m2_on(set: &Set, p: V3, nrm: V3, foot: f64, radius: f64, pl: (Face, f64, f64, V3, V3, V3)) -> (V3, V3, f64, f64) {
    let l = set.period_m;
    let (face, x, y, ax, ay, an) = pl;
    let up = unit(p);
    let height = dot(p, up) - radius;
    // the row spacing is 13/15 of the period (0.8667 for sqrt(3)/2 = 0.8660): an integer in 1/32 m for periods of a multiple of 15/32 m
    let h = l * 13.0 / 15.0;
    let (q, r) = (x / l - 0.5 * y / h, y / h);
    let (qi, ri) = (q.floor(), r.floor());
    let (fq, fr) = (q - qi, r - ri);
    let tri: [(i64, i64, f64); 3] = if fq + fr < 1.0 {
        [(0, 0, 1.0 - fq - fr), (1, 0, fq), (0, 1, fr)]
    } else {
        [(1, 1, fq + fr - 1.0), (0, 1, 1.0 - fq), (1, 0, 1.0 - fr)]
    };
    let mut ws: Vec<f64> = tri.iter().map(|t| t.2.max(0.0).powi(4)).collect();
    if true {
        // E3 level 8: two taps, warp-uniform: the weakest tap (the first of equals) drops out continuously, w = (b - b_min)^4 (+1e-12)
        let (b0, b1, b2) = (tri[0].2, tri[1].2, tri[2].2);
        let m = if b0 <= b1 && b0 <= b2 {
            0
        } else if b1 <= b2 {
            1
        } else {
            2
        };
        let bmin = tri[m].2;
        ws = tri.iter().enumerate().map(|(k, t)| if k == m { 0.0 } else { (t.2 - bmin).max(0.0).powi(4) + 1e-12 }).collect();
    }
    let wsum: f64 = ws.iter().sum();
    // E3 level 9: the two-stage fade over the set's lod (e5.wgsl's rule): the taps -> the strongest over 4 to 6, the strongest -> the far
    // value over 6.5 to 8
    let l9 = true;
    let lod = (foot / (l / set.albedo.size as f64)).max(1e-12).log2().clamp(0.0, (set.albedo.levels.len() - 1) as f64);
    let sm = |a: f64, b: f64, x: f64| {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let (ta, tb) = if l9 { (sm(4.0, 6.0, lod), sm(6.5, 8.0, lod)) } else { (0.0, 0.0) };
    let far = (set.mean_albedo, mul(nrm, set.far_g), set.mean_roughness, set.mean_height);
    if tb >= 1.0 {
        return far;
    }
    let tbest = if ws[0] >= ws[1] && ws[0] >= ws[2] {
        0
    } else if ws[1] >= ws[2] {
        1
    } else {
        2
    };
    let one = ta >= 1.0;
    let mut sbest = ([0.0; 3], [0.0; 3], 0.0, 0.0);
    let (mut alb, mut wn, mut rough, mut h_acc, mut w2) = ([0.0; 3], [0.0; 3], 0.0, 0.0, 0.0);
    for (k, &(dq, dr, _)) in tri.iter().enumerate() {
        let w = ws[k] / wsum;
        if w <= 0.0 || (one && k != tbest) {
            continue;
        }
        let (i, j) = (qi as i64 + dq, ri as i64 + dr);
        let (cx, cy) = (l * (i as f64 + 0.5 * j as f64), h * j as f64);
        let turn = if set.bedded { 0 } else { turn8(hash01(face.0, i, j, 11)) };
        let rot = if set.bedded { 0 } else { turn8(hash01(face.0, i, j, 12)) };
        let (e, n) = cell_frame(up, ax, turn);
        let d = tangent_offset(p, up, x, y, cx, cy, ax, ay, an);
        let offs = [hash01(face.0, i, j, 13), hash01(face.0, i, j, 14)];
        // E3 level 10 (UDN-like axes) is M2's only
        let (a, nn, rr, hh) = cell_sample(set, nrm, foot, d, height, up, e, n, offs, rot, true);
        if k == tbest {
            sbest = (a.map(|c| c.clamp(0.0, 1.0)), nn, rr, hh);
        }
        alb = add(alb, mul(sub(a, set.mean_albedo), w));
        wn = add(wn, mul(nn, w));
        rough += rr * w;
        h_acc += (hh - set.mean_height) * w;
        w2 += w * w;
    }
    let gain = 1.0 / w2.sqrt();
    let out = [0, 1, 2].map(|c| (set.mean_albedo[c] + alb[c] * gain).clamp(0.0, 1.0));
    let out_h = set.mean_height + h_acc * gain;
    if !l9 {
        return (out, wn, rough, out_h);
    }
    let mix3 = |a: V3, b: V3, t: f64| add(mul(a, 1.0 - t), mul(b, t));
    let mut r = if one {
        sbest
    } else {
        (mix3(out, sbest.0, ta), mix3(wn, sbest.1, ta), rough * (1.0 - ta) + sbest.2 * ta, out_h * (1.0 - ta) + sbest.3 * ta)
    };
    if tb > 0.0 {
        r = (mix3(r.0, far.0, tb), mix3(r.1, far.1, tb), r.2 * (1.0 - tb) + far.2 * tb, r.3 * (1.0 - tb) + far.3 * tb);
    }
    r
}
