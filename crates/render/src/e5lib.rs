//! S-GroundTex-3 E5 (spike code, never merged): the five library sets as two texture arrays for the methods' shader (`e5.wgsl`).
//! `PLANET_SPIKE_E5=m1|m2` turns the lit-with-atmosphere terrain shader into the method (a `MeasureVariant`); the sets come from
//! `PLANET_SPIKE_E5_LIB` (default `C:/DEV/SeriousPlanetData/library/assets/ambientcg`). Box mips in linear light on the CPU (the twin's), albedo
//! as `Rgba8UnormSrgb`, the normal (encoded `(n + 1) / 2`) and roughness as `Rgba8Unorm`. Without the switch the bindings hold 1 x 1 dummies.
use std::sync::OnceLock;

pub const SETS: [&str; 5] = ["Rock030", "Gravel026", "Snow006", "Grass004", "Ground037"];

pub(crate) struct E5Res {
    pub(crate) albedo: wgpu::TextureView,
    pub(crate) nr: wgpu::TextureView,
    pub(crate) sampler: wgpu::Sampler,
}

/// The method the switch asks for: 1 (M1), 2 (M2) or none.
pub fn method() -> Option<u32> {
    match std::env::var("PLANET_SPIKE_E5").ok().as_deref() {
        Some("m1") => Some(1),
        Some("m2") => Some(2),
        _ => None,
    }
}

/// S-GroundTex-4 E4 (spike/sgt4-e4, never merged): `PLANET_SPIKE_E4=1` (with `PLANET_SPIKE_E5=m2`) feeds M2 the surface material function's
/// top two (REND-080) in place of the legacy weights.
pub fn e4_on() -> bool {
    std::env::var("PLANET_SPIKE_E4").as_deref() == Ok("1")
}

/// M2's set of a material by name: rock 0 (Rock030), scree 1 (Gravel026), snow 2 (Snow006), grass 3 (Grass004), every other the soil set 4
/// (Ground037: soil, sand, shore, seabed and wet ground, as E5 mapped sand and wet ground).
pub fn e4_set_of(name: &str) -> u32 {
    match name {
        "rock" => 0,
        "scree" => 1,
        "snow" => 2,
        "grass" => 3,
        _ => 4,
    }
}

/// The sets of the Earth preset's material slots (the table's order, `pack_table`'s slots), three bits a slot, at most ten slots.
pub fn e4_sets_packed() -> u32 {
    let t = planet_frame::surface_material::SurfaceMaterialTable::earth();
    assert!(t.materials.len() <= 10, "E4's set map holds ten slots");
    t.materials.iter().enumerate().fold(0, |acc, (i, (_, name))| acc | (e4_set_of(name) << (3 * i)))
}

#[cfg(test)]
mod e4_tests {
    #[test]
    fn e4_sets_of_the_earth_presets_slots() {
        // rock, scree, soil, grass, sand, shore, seabed, wet, snow
        let p = super::e4_sets_packed();
        let v: Vec<u32> = (0..9).map(|i| (p >> (3 * i)) & 7).collect();
        assert_eq!(v, [0, 1, 4, 3, 4, 4, 4, 4, 2]);
    }
}

static RES: OnceLock<E5Res> = OnceLock::new();

/// What the GPU's last mip of each set holds, decoded as the sampler returns it (E3 level 5): the linear mean albedo and the normal-roughness
/// texel in [0, 1].
static CONSTS: OnceLock<Vec<([f32; 3], [f32; 4])>> = OnceLock::new();

fn wgsl_f(v: f32) -> String {
    format!("{v:.8}")
}

/// The WGSL of `e5_mean_c(k)` and `e5_nrtop_c(k)` (E3 level 5): the sets' last-mip values as constants once the library is loaded, the reads
/// otherwise.
pub(crate) fn consts_wgsl() -> String {
    let Some(c) = CONSTS.get() else {
        return "fn e5_mean_c(k: u32) -> vec3<f32> {
    return textureSampleLevel(e5_alb, e5_smp, vec2<f32>(0.5), i32(k), E5_TOP_LOD).xyz;
}
fn e5_nrtop_c(k: u32) -> vec4<f32> {
    return textureSampleLevel(e5_nr, e5_smp, vec2<f32>(0.5), i32(k), E5_TOP_LOD);
}
"
        .into();
    };
    let mut m = String::from(
        "fn e5_mean_c(k: u32) -> vec3<f32> {
    switch k {
",
    );
    let mut n = String::from(
        "fn e5_nrtop_c(k: u32) -> vec4<f32> {
    switch k {
",
    );
    for (k, (a, t)) in c.iter().enumerate() {
        let case = if k + 1 == c.len() { "default".to_string() } else { format!("case {k}u") };
        m.push_str(&format!(
            "        {case}: {{ return vec3<f32>({}, {}, {}); }}
",
            wgsl_f(a[0]),
            wgsl_f(a[1]),
            wgsl_f(a[2])
        ));
        n.push_str(&format!(
            "        {case}: {{ return vec4<f32>({}, {}, {}, {}); }}
",
            wgsl_f(t[0]),
            wgsl_f(t[1]),
            wgsl_f(t[2]),
            wgsl_f(t[3])
        ));
    }
    m.push_str(
        "    }
}
",
    );
    n.push_str(
        "    }
}
",
    );
    m + &n
}

/// The import's low-frequency flattening (on unless `PLANET_SPIKE_E5_FLAT=0`): a tile's own luminance structure above about 1/8 of its
/// period repeats as a pattern under any lattice (the swirl and rows of Grass004's streaks, 2026-12-09), so the luminance is divided by its
/// periodic blur (three box passes of radius `n / 16`, sigma about n / 16) and the set's mean kept; the hue stays. Linear light, the twin's.
pub fn flatten_on() -> bool {
    std::env::var("PLANET_SPIKE_E5_FLAT").as_deref() != Ok("0")
}

/// The import's mean-tilt removal (T0; on unless `PLANET_SPIKE_E5_TILT=keep`): a normal map whose mean x and y are not zero tilts every cell
/// the same way, and the cell turns then show the cells at a low sun (M1's squares) and bias the clamped cosine (REND-087's rock drift).
pub fn tilt_on() -> bool {
    std::env::var("PLANET_SPIKE_E5_TILT").as_deref() != Ok("keep")
}

/// Subtract the mean x and y of a decoded normal map (`[x, y, z, roughness]`, x and y in [-1, 1]) from every texel; z and the lengths'
/// other parts stay (the map's mean then points along its plane's normal).
pub fn remove_mean_tilt(px: &mut [[f32; 4]]) {
    let n = px.len().max(1) as f64;
    let mx = px.iter().map(|p| f64::from(p[0])).sum::<f64>() / n;
    let my = px.iter().map(|p| f64::from(p[1])).sum::<f64>() / n;
    for p in px.iter_mut() {
        p[0] -= mx as f32;
        p[1] -= my as f32;
    }
}

/// Flatten the luminance of an `n` x `n` linear-light tile in place (see `flatten_on`).
pub fn flatten_low(n: usize, px: &mut [[f32; 4]]) {
    let luma = |p: &[f32; 4]| 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2];
    let mut l: Vec<f32> = px.iter().map(luma).collect();
    let mean = l.iter().map(|&v| f64::from(v)).sum::<f64>() / (n * n) as f64;
    let r = (n / 16).max(1);
    let mut tmp = vec![0.0f32; n * n];
    for _ in 0..3 {
        for pass in 0..2 {
            for a in 0..n {
                let at = |b: usize| if pass == 0 { a * n + b } else { b * n + a };
                let mut s = 0.0f64;
                for o in 0..=2 * r {
                    s += f64::from(l[at((o + n - r) % n)]);
                }
                for b in 0..n {
                    tmp[at(b)] = (s / (2 * r + 1) as f64) as f32;
                    s += f64::from(l[at((b + r + 1) % n)]) - f64::from(l[at((b + n - r) % n)]);
                }
            }
            std::mem::swap(&mut l, &mut tmp);
        }
    }
    let mut out_mean = 0.0f64;
    for (p, &b) in px.iter_mut().zip(&l) {
        let g = (mean as f32) / b.max(1e-6);
        for v in p.iter_mut().take(3) {
            *v *= g;
        }
        out_mean += f64::from(luma(p));
    }
    let k = (mean / (out_mean / (n * n) as f64).max(1e-12)) as f32;
    for p in px.iter_mut() {
        for v in p.iter_mut().take(3) {
            *v = (*v * k).min(1.0);
        }
    }
}

fn decode(path: &std::path::Path) -> (usize, Vec<[f32; 4]>) {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("E5: {}: {e}", path.display()));
    let mut dec = png::Decoder::new(std::io::Cursor::new(&bytes[..]));
    dec.set_transformations(png::Transformations::EXPAND);
    let mut r = dec.read_info().expect("E5: png");
    let mut buf = vec![0; r.output_buffer_size().expect("E5: png size")];
    let info = r.next_frame(&mut buf).expect("E5: png frame");
    let ch = info.color_type.samples();
    let wide = info.bit_depth == png::BitDepth::Sixteen;
    let at = |i: usize| -> f32 {
        if wide {
            f32::from(u16::from_be_bytes([buf[2 * i], buf[2 * i + 1]])) / 65535.0
        } else {
            f32::from(buf[i]) / 255.0
        }
    };
    let n = info.width as usize;
    let px = (0..n * n)
        .map(|k| {
            let b = k * ch;
            match ch {
                1 => [at(b), at(b), at(b), 1.0],
                2 => [at(b), at(b), at(b), at(b + 1)],
                3 => [at(b), at(b + 1), at(b + 2), 1.0],
                _ => [at(b), at(b + 1), at(b + 2), at(b + 3)],
            }
        })
        .collect();
    (n, px)
}

fn mips(size: usize, base: Vec<[f32; 4]>) -> Vec<Vec<[f32; 4]>> {
    let mut levels = vec![base];
    let mut s = size;
    while s > 1 {
        let prev = levels.last().unwrap();
        let n = s / 2;
        let mut next = vec![[0.0f32; 4]; n * n];
        for y in 0..n {
            for x in 0..n {
                for c in 0..4 {
                    next[y * n + x][c] = 0.25
                        * (prev[2 * y * s + 2 * x][c]
                            + prev[2 * y * s + 2 * x + 1][c]
                            + prev[(2 * y + 1) * s + 2 * x][c]
                            + prev[(2 * y + 1) * s + 2 * x + 1][c]);
                }
            }
        }
        levels.push(next);
        s = n;
    }
    levels
}

fn to_srgb(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let s = if c <= 0.0031308 { 12.92 * c } else { 1.055 * libm::powf(c, 1.0 / 2.4) - 0.055 };
    (s * 255.0 + 0.5) as u8
}

fn lin(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        libm::powf((c + 0.055) / 1.055, 2.4)
    }
}

fn array_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    format: wgpu::TextureFormat,
    size: u32,
    layers: &[Vec<Vec<[u8; 4]>>],
) -> wgpu::TextureView {
    let levels = layers[0].len() as u32;
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: size, height: size, depth_or_array_layers: layers.len() as u32 },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (layer, chain) in layers.iter().enumerate() {
        for (l, data) in chain.iter().enumerate() {
            let s = (size >> l).max(1);
            let bytes: Vec<u8> = data.iter().flat_map(|p| *p).collect();
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &tex,
                    mip_level: l as u32,
                    origin: wgpu::Origin3d { x: 0, y: 0, z: layer as u32 },
                    aspect: wgpu::TextureAspect::All,
                },
                &bytes,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * s), rows_per_image: Some(s) },
                wgpu::Extent3d { width: s, height: s, depth_or_array_layers: 1 },
            );
        }
    }
    tex.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() })
}

// ---- S-GroundTex-4 E3 level 7: BC7 sets (mode 6 only: one subset, RGBA endpoints of 7 bits plus a p-bit, 4-bit indices). One encoder and
// one decoder on the CPU: the GPU decodes the same blocks in hardware (BC7's decode is exact in integers), the twin and E5-O5 decode them
// here, so all read the same texels.

/// The E3 ladder level (`PLANET_SPIKE_E5_LADDER`, 0 when unset).
pub fn ladder() -> u32 {
    std::env::var("PLANET_SPIKE_E5_LADDER").ok().and_then(|v| v.parse::<u32>().ok()).unwrap_or(0)
}

/// Whether the sets are BC7: level 7 and above, unless `PLANET_SPIKE_E5_BC=0` (the levels 8 to 11 measured with and without it).
pub fn bc7_on() -> bool {
    ladder() >= 7 && std::env::var("PLANET_SPIKE_E5_BC").as_deref() != Ok("0")
}

const BC7_W4: [u32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];

fn bc7_interp(e0: [u8; 4], e1: [u8; 4], i: usize) -> [u8; 4] {
    let w = BC7_W4[i];
    [0, 1, 2, 3].map(|c| (((64 - w) * u32::from(e0[c]) + w * u32::from(e1[c]) + 32) >> 6) as u8)
}

fn bc7_err(a: [u8; 4], b: [u8; 4]) -> u32 {
    (0..4).map(|c| (i32::from(a[c]) - i32::from(b[c])).pow(2) as u32).sum()
}

/// One endpoint to 7 bits a channel and a shared p-bit (the value is `q << 1 | p`), the p-bit of the smaller error.
fn bc7_quant(v: [f32; 4]) -> ([u8; 4], u8) {
    let mut best = ([0u8; 4], 0u8, f32::MAX);
    for p in 0..2u8 {
        let q = v.map(|x| (((x - f32::from(p)) / 2.0).round()).clamp(0.0, 127.0) as u8);
        let e: f32 = (0..4)
            .map(|c| {
                let d = f32::from((q[c] << 1) | p) - v[c];
                d * d
            })
            .sum();
        if e < best.2 {
            best = (q, p, e);
        }
    }
    (best.0, best.1)
}

fn bc7_full(q: [u8; 4], p: u8) -> [u8; 4] {
    q.map(|x| (x << 1) | p)
}

/// The best indices for two endpoints and their total error.
fn bc7_indices(px: &[[u8; 4]; 16], e0: [u8; 4], e1: [u8; 4]) -> ([u8; 16], u32) {
    let pal: Vec<[u8; 4]> = (0..16).map(|i| bc7_interp(e0, e1, i)).collect();
    let mut idx = [0u8; 16];
    let mut total = 0;
    for (t, c) in px.iter().enumerate() {
        let (mut bi, mut be) = (0usize, u32::MAX);
        for (i, q) in pal.iter().enumerate() {
            let e = bc7_err(*c, *q);
            if e < be {
                bi = i;
                be = e;
            }
        }
        idx[t] = bi as u8;
        total += be;
    }
    (idx, total)
}

/// Encode a 4 x 4 block (texels row-major) as BC7 mode 6: the endpoints on the principal axis, then one least-squares refinement.
pub fn bc7_encode_block(px: &[[u8; 4]; 16]) -> [u8; 16] {
    let f: Vec<[f32; 4]> = px.iter().map(|p| p.map(f32::from)).collect();
    let mut mean = [0f32; 4];
    for p in &f {
        for c in 0..4 {
            mean[c] += p[c] / 16.0;
        }
    }
    let mut cov = [[0f32; 4]; 4];
    for p in &f {
        for a in 0..4 {
            for b in 0..4 {
                cov[a][b] += (p[a] - mean[a]) * (p[b] - mean[b]);
            }
        }
    }
    let mut axis = [1f32, 1.0, 1.0, 1.0];
    for _ in 0..8 {
        let mut n = [0f32; 4];
        for a in 0..4 {
            for b in 0..4 {
                n[a] += cov[a][b] * axis[b];
            }
        }
        let len = n.iter().map(|x| x * x).sum::<f32>().sqrt();
        if len < 1e-12 {
            break;
        }
        axis = n.map(|x| x / len);
    }
    let ts: Vec<f32> = f.iter().map(|p| (0..4).map(|c| (p[c] - mean[c]) * axis[c]).sum()).collect();
    let tmin = ts.iter().cloned().fold(f32::MAX, f32::min);
    let tmax = ts.iter().cloned().fold(f32::MIN, f32::max);
    let ep = |t: f32| [0, 1, 2, 3].map(|c| (mean[c] + axis[c] * t).clamp(0.0, 255.0));
    let (mut q0, mut p0) = bc7_quant(ep(tmin));
    let (mut q1, mut p1) = bc7_quant(ep(tmax));
    let (mut idx, mut err) = bc7_indices(px, bc7_full(q0, p0), bc7_full(q1, p1));
    // one least-squares refinement of the endpoints for the chosen indices
    let (mut s00, mut s01, mut s11) = (0f32, 0f32, 0f32);
    let mut r0 = [0f32; 4];
    let mut r1 = [0f32; 4];
    for (t, p) in f.iter().enumerate() {
        let w = BC7_W4[idx[t] as usize] as f32 / 64.0;
        let a = 1.0 - w;
        s00 += a * a;
        s01 += a * w;
        s11 += w * w;
        for c in 0..4 {
            r0[c] += a * p[c];
            r1[c] += w * p[c];
        }
    }
    let det = s00 * s11 - s01 * s01;
    if det.abs() > 1e-6 {
        let e0 = [0, 1, 2, 3].map(|c| ((s11 * r0[c] - s01 * r1[c]) / det).clamp(0.0, 255.0));
        let e1 = [0, 1, 2, 3].map(|c| ((s00 * r1[c] - s01 * r0[c]) / det).clamp(0.0, 255.0));
        let (a0, b0) = bc7_quant(e0);
        let (a1, b1) = bc7_quant(e1);
        let (i2, e2) = bc7_indices(px, bc7_full(a0, b0), bc7_full(a1, b1));
        if e2 < err {
            (q0, p0, q1, p1, idx, err) = (a0, b0, a1, b1, i2, e2);
        }
    }
    let _ = err;
    // the anchor texel's index has its top bit implied zero
    if idx[0] >= 8 {
        std::mem::swap(&mut q0, &mut q1);
        std::mem::swap(&mut p0, &mut p1);
        for i in idx.iter_mut() {
            *i = 15 - *i;
        }
    }
    let mut bits: u128 = 1 << 6;
    let mut pos = 7u32;
    let mut put = |v: u32, n: u32| {
        bits |= u128::from(v) << pos;
        pos += n;
    };
    for c in 0..4 {
        put(u32::from(q0[c]), 7);
        put(u32::from(q1[c]), 7);
    }
    put(u32::from(p0), 1);
    put(u32::from(p1), 1);
    put(u32::from(idx[0]), 3);
    for i in idx.iter().skip(1) {
        put(u32::from(*i), 4);
    }
    bits.to_le_bytes()
}

/// Decode a BC7 mode-6 block (the only mode `bc7_encode_block` writes).
pub fn bc7_decode_block(b: &[u8; 16]) -> [[u8; 4]; 16] {
    let bits = u128::from_le_bytes(*b);
    assert_eq!(bits & 0x7f, 1 << 6, "E3: a BC7 block other than mode 6");
    let mut pos = 7u32;
    let mut get = |n: u32| -> u32 {
        let v = ((bits >> pos) & ((1u128 << n) - 1)) as u32;
        pos += n;
        v
    };
    let mut q0 = [0u8; 4];
    let mut q1 = [0u8; 4];
    for c in 0..4 {
        q0[c] = get(7) as u8;
        q1[c] = get(7) as u8;
    }
    let p0 = get(1) as u8;
    let p1 = get(1) as u8;
    let e0 = bc7_full(q0, p0);
    let e1 = bc7_full(q1, p1);
    let mut out = [[0u8; 4]; 16];
    for (t, o) in out.iter_mut().enumerate() {
        let i = get(if t == 0 { 3 } else { 4 }) as usize;
        *o = bc7_interp(e0, e1, i);
    }
    out
}

fn bc7_block_of(size: usize, px: &[[u8; 4]], bx: usize, by: usize) -> [[u8; 4]; 16] {
    let mut blk = [[0u8; 4]; 16];
    for y in 0..4 {
        for x in 0..4 {
            let sx = (bx * 4 + x).min(size - 1);
            let sy = (by * 4 + y).min(size - 1);
            blk[y * 4 + x] = px[sy * size + sx];
        }
    }
    blk
}

/// A `size` x `size` level as BC7 blocks, row-major (levels under 4 texels padded by their edge texels).
pub fn bc7_level(size: usize, px: &[[u8; 4]]) -> Vec<u8> {
    let nb = size.div_ceil(4);
    let mut out = Vec::with_capacity(nb * nb * 16);
    for by in 0..nb {
        for bx in 0..nb {
            out.extend_from_slice(&bc7_encode_block(&bc7_block_of(size, px, bx, by)));
        }
    }
    out
}

/// A level through BC7 and back, in place: the texels the GPU reads.
pub fn bc7_roundtrip(size: usize, px: &mut [[u8; 4]]) {
    let nb = size.div_ceil(4);
    for by in 0..nb {
        for bx in 0..nb {
            let d = bc7_decode_block(&bc7_encode_block(&bc7_block_of(size, px, bx, by)));
            for y in 0..4 {
                for x in 0..4 {
                    let (sx, sy) = (bx * 4 + x, by * 4 + y);
                    if sx < size && sy < size {
                        px[sy * size + sx] = d[y * 4 + x];
                    }
                }
            }
        }
    }
}

fn array_texture_bc7(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    format: wgpu::TextureFormat,
    size: u32,
    layers: &[Vec<Vec<[u8; 4]>>],
) -> wgpu::TextureView {
    let levels = layers[0].len() as u32;
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: size, height: size, depth_or_array_layers: layers.len() as u32 },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (layer, chain) in layers.iter().enumerate() {
        for (l, data) in chain.iter().enumerate() {
            let s = (size >> l).max(1) as usize;
            let nb = s.div_ceil(4) as u32;
            let bytes = bc7_level(s, data);
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &tex,
                    mip_level: l as u32,
                    origin: wgpu::Origin3d { x: 0, y: 0, z: layer as u32 },
                    aspect: wgpu::TextureAspect::All,
                },
                &bytes,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(16 * nb), rows_per_image: Some(nb) },
                wgpu::Extent3d { width: 4 * nb, height: 4 * nb, depth_or_array_layers: 1 },
            );
        }
    }
    tex.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() })
}

fn sampler(device: &wgpu::Device) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("e5-sampler"),
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        address_mode_w: wgpu::AddressMode::Repeat,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    })
}

/// Load the library once (with the switch on) for this device.
pub(crate) fn init(device: &wgpu::Device, queue: &wgpu::Queue) {
    if method().is_none() || RES.get().is_some() {
        return;
    }
    let dir = std::env::var("PLANET_SPIKE_E5_LIB").unwrap_or_else(|_| "C:/DEV/SeriousPlanetData/library/assets/ambientcg".into());
    let mut alb_layers = Vec::new();
    let mut nr_layers = Vec::new();
    let mut size = 0usize;
    for name in SETS {
        let d = std::path::Path::new(&dir).join(name);
        let (n, col) = decode(&d.join(format!("{name}_1K-PNG_Color.png")));
        let (_, nor) = decode(&d.join(format!("{name}_1K-PNG_NormalGL.png")));
        let (_, rou) = decode(&d.join(format!("{name}_1K-PNG_Roughness.png")));
        size = n;
        let mut base: Vec<[f32; 4]> = col.iter().map(|c| [lin(c[0]), lin(c[1]), lin(c[2]), 1.0]).collect();
        if flatten_on() {
            flatten_low(n, &mut base);
        }
        let alb = mips(n, base);
        let mut nbase: Vec<[f32; 4]> = (0..n * n)
            .map(|k| {
                let v = [2.0 * nor[k][0] - 1.0, 2.0 * nor[k][1] - 1.0, 2.0 * nor[k][2] - 1.0];
                // the source's own length is kept (the twin's rule)
                [v[0], v[1], v[2], rou[k][0]]
            })
            .collect();
        if tilt_on() {
            remove_mean_tilt(&mut nbase);
        }
        let nr = mips(n, nbase);
        alb_layers.push(
            alb.iter()
                .map(|lv| lv.iter().map(|p| [to_srgb(p[0]), to_srgb(p[1]), to_srgb(p[2]), 255]).collect())
                .collect::<Vec<Vec<[u8; 4]>>>(),
        );
        nr_layers.push(
            nr.iter()
                .map(|lv| {
                    lv.iter()
                        .map(|p| {
                            let e = |x: f32| ((x * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                            [e(p[0]), e(p[1]), e(p[2]), (p[3].clamp(0.0, 1.0) * 255.0 + 0.5) as u8]
                        })
                        .collect()
                })
                .collect::<Vec<Vec<[u8; 4]>>>(),
        );
    }
    let consts = alb_layers
        .iter()
        .zip(&nr_layers)
        .map(|(a, t)| {
            let a = a.last().expect("E5: a mip chain")[0];
            let t = t.last().expect("E5: a mip chain")[0];
            let lin8 = |u: u8| lin(f32::from(u) / 255.0);
            ([lin8(a[0]), lin8(a[1]), lin8(a[2])], [0, 1, 2, 3].map(|c| f32::from(t[c]) / 255.0))
        })
        .collect();
    let _ = CONSTS.set(consts);
    let (albedo, nr) = if bc7_on() && device.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC) {
        // E3 level 7: both maps as BC7 (mode 6); the consts above are the uncompressed last mips, the shader reads the compressed ones
        (
            array_texture_bc7(device, queue, "e5-albedo-bc7", wgpu::TextureFormat::Bc7RgbaUnormSrgb, size as u32, &alb_layers),
            array_texture_bc7(device, queue, "e5-nr-bc7", wgpu::TextureFormat::Bc7RgbaUnorm, size as u32, &nr_layers),
        )
    } else {
        (
            array_texture(device, queue, "e5-albedo", wgpu::TextureFormat::Rgba8UnormSrgb, size as u32, &alb_layers),
            array_texture(device, queue, "e5-nr", wgpu::TextureFormat::Rgba8Unorm, size as u32, &nr_layers),
        )
    };
    let _ = RES.set(E5Res { albedo, nr, sampler: sampler(device) });
}

/// The views for the bind group: the library's, or 1 x 1 dummies when the switch is off.
pub(crate) fn views(device: &wgpu::Device) -> (wgpu::TextureView, wgpu::TextureView, wgpu::Sampler) {
    if let Some(r) = RES.get() {
        return (r.albedo.clone(), r.nr.clone(), r.sampler.clone());
    }
    let dummy = |label| {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() })
    };
    (dummy("e5-dummy-albedo"), dummy("e5-dummy-nr"), sampler(device))
}

#[cfg(test)]
mod tests {
    use super::*;

    // spike: S-GroundTex-4 E3 level 7 (the BC7 mode-6 encoder and decoder; bounds set before the code: a constant block within 1 a channel,
    // a two-colour line within 2, a line with noise of +-8 an RMS error under 12 of 255 a channel, the anchor's top index bit zero)
    #[test]
    fn bc7_mode6_round_trips_within_its_bounds() {
        let worst = |a: &[[u8; 4]; 16], b: &[[u8; 4]; 16]| {
            a.iter().zip(b).flat_map(|(x, y)| (0..4).map(move |c| (i32::from(x[c]) - i32::from(y[c])).abs())).max().unwrap()
        };
        let flat = [[37u8, 200, 91, 255]; 16];
        assert!(worst(&flat, &bc7_decode_block(&bc7_encode_block(&flat))) <= 1);
        let mut line = [[0u8; 4]; 16];
        for (i, p) in line.iter_mut().enumerate() {
            let t = i as u32 * 15;
            *p = [(10 + t / 2) as u8, (240 - t) as u8, (60 + t / 4) as u8, 255];
        }
        assert!(worst(&line, &bc7_decode_block(&bc7_encode_block(&line))) <= 2);
        let mut seed = 12345u32;
        let mut rnd = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 24) as u8
        };
        let mut noisy = [[0u8; 4]; 16];
        for (i, p) in noisy.iter_mut().enumerate() {
            let t = i as i32 * 12;
            let mut n = || i32::from(rnd() % 17) - 8;
            *p = [30 + t + n(), 220 - t + n(), 90 + t / 3 + n(), 128 + t / 2 + n()].map(|v| v.clamp(0, 255) as u8);
        }
        let enc = bc7_encode_block(&noisy);
        let dec = bc7_decode_block(&enc);
        let se: f64 = noisy
            .iter()
            .zip(&dec)
            .flat_map(|(x, y)| (0..4).map(move |c| (f64::from(x[c]) - f64::from(y[c])) * (f64::from(x[c]) - f64::from(y[c]))))
            .sum();
        let rms = (se / 64.0).sqrt();
        assert!(rms < 12.0, "a noisy line's RMS {rms}");
        // the anchor texel's index is stored in 3 bits: its top bit is zero, so the block decodes the same after the swap rule
        let bits = u128::from_le_bytes(enc);
        assert_eq!(bits & 0x7f, 1 << 6);
    }
}
