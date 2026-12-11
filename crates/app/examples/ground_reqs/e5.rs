//! S-GroundTex-3 E5 (spike code, never merged): the two rock and grass methods' CPU twins (the C7 CPU reference sampling) on the library's sets.
//! The loader and validator, the mip chains, the trilinear sampler, the per-cell frames (an up plane and four vertical planes), M1 (64 m cells
//! with a 4 m cross-fade) and M2 (a hex fetch of three taps with the variance-preserving blend), the macro tint, the roughness and the break-up.
//! Every definition is the one of `spikes/e5-methods/results/results.md` (set before the code).
use std::path::Path;
use std::sync::OnceLock;

use planet_core::cube::{direction_to_face, TangentWarp};
use planet_core::{Face, Vec3};

pub type V3 = [f64; 3];
pub const LIBRARY: &str = "C:/DEV/SeriousPlanetData/library/assets/ambientcg";

// ------------------------------------------------------------------ sha256 (the xtask's, FIPS 180-4)

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be,
    0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa,
    0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85,
    0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3,
    0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f,
    0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub fn sha256_hex(data: &[u8]) -> String {
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    let mut w = [0u32; 64];
    for chunk in msg.chunks(64) {
        for (i, word) in w.iter_mut().take(16).enumerate() {
            *word = u32::from_be_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            v = [t1.wrapping_add(s0.wrapping_add(maj)), v[0], v[1], v[2], v[3].wrapping_add(t1), v[4], v[5], v[6]];
        }
        for (a, b) in h.iter_mut().zip(v) {
            *a = a.wrapping_add(b);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

// ------------------------------------------------------------------ the loader and validator

/// A map's mip chain: `levels[l]` is `size >> l` square, RGBA in linear values (albedo: linear RGB; normal-roughness: x, y, z, roughness).
pub struct Map {
    pub size: usize,
    pub levels: Vec<Vec<[f32; 4]>>,
}

pub struct Set {
    pub name: String,
    pub period_m: f64,
    pub bedded: bool,
    pub albedo: Map,
    pub nr: Map,
    pub mean_albedo: V3,
    pub normal_len_p99_dev: f64,
    pub normal_neg_z_share: f64,
}

fn to_srgb8(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 { 12.92 * c } else { 1.055 * libm::powf(c, 1.0 / 2.4) - 0.055 };
    (s * 255.0 + 0.5) as u8
}

fn unorm8(x: f32) -> u8 {
    (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// E3 level 7: a map's levels through 8 bits and BC7 and back, as the GPU decodes them (`srgb`: the albedo; else the signed normal and
/// the roughness).
pub fn bc7_map(map: &mut Map, srgb: bool) {
    for (l, lv) in map.levels.iter_mut().enumerate() {
        let s = (map.size >> l).max(1);
        let mut px: Vec<[u8; 4]> = lv
            .iter()
            .map(|p| {
                if srgb {
                    [to_srgb8(p[0]), to_srgb8(p[1]), to_srgb8(p[2]), 255]
                } else {
                    [unorm8(p[0] * 0.5 + 0.5), unorm8(p[1] * 0.5 + 0.5), unorm8(p[2] * 0.5 + 0.5), unorm8(p[3])]
                }
            })
            .collect();
        planet_render::e5lib::bc7_roundtrip(s, &mut px);
        for (o, q) in lv.iter_mut().zip(&px) {
            *o = if srgb {
                [
                    srgb_to_linear(f32::from(q[0]) / 255.0),
                    srgb_to_linear(f32::from(q[1]) / 255.0),
                    srgb_to_linear(f32::from(q[2]) / 255.0),
                    1.0,
                ]
            } else {
                let n = |u: u8| 2.0 * (f32::from(u) / 255.0) - 1.0;
                [n(q[0]), n(q[1]), n(q[2]), f32::from(q[3]) / 255.0]
            };
        }
    }
}

/// The decoded pixels of a PNG as f32 per channel in [0, 1] (RGBA; grey and RGB are widened).
fn decode_png(bytes: &[u8]) -> Result<(usize, usize, Vec<[f32; 4]>), String> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND);
    let mut reader = dec.read_info().map_err(|e| format!("png: {e}"))?;
    let mut buf = vec![0; reader.output_buffer_size().ok_or("png: no buffer size")?];
    let info = reader.next_frame(&mut buf).map_err(|e| format!("png: {e}"))?;
    let (w, h) = (info.width as usize, info.height as usize);
    let ch = match info.color_type {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        other => return Err(format!("png: colour type {other:?}")),
    };
    let wide = info.bit_depth == png::BitDepth::Sixteen;
    let at = |i: usize| -> f32 {
        if wide {
            f32::from(u16::from_be_bytes([buf[2 * i], buf[2 * i + 1]])) / 65535.0
        } else {
            f32::from(buf[i]) / 255.0
        }
    };
    let mut px = Vec::with_capacity(w * h);
    for k in 0..w * h {
        let b = k * ch;
        px.push(match ch {
            1 => [at(b), at(b), at(b), 1.0],
            2 => [at(b), at(b), at(b), at(b + 1)],
            3 => [at(b), at(b + 1), at(b + 2), 1.0],
            _ => [at(b), at(b + 1), at(b + 2), at(b + 3)],
        });
    }
    Ok((w, h, px))
}

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// The box mips of a square power-of-two image, in the values given (already linear).
fn mips(size: usize, base: Vec<[f32; 4]>) -> Map {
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
    Map { size, levels }
}

/// The manifest's `file` entries (name -> (sha256, size)) and its licence.
fn read_manifest(dir: &Path) -> Result<(String, Vec<(String, String, usize)>), String> {
    let text = std::fs::read_to_string(dir.join("manifest.txt")).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut licence = String::new();
    let mut files = Vec::new();
    for line in text.lines() {
        if let Some(l) = line.strip_prefix("licence ") {
            licence = l.to_string();
        } else if let Some(rest) = line.strip_prefix("file ") {
            let mut f = rest.splitn(3, ' ');
            let (sha, size, name) = (f.next().unwrap_or(""), f.next().unwrap_or("0"), f.next().unwrap_or(""));
            files.push((name.to_string(), sha.to_string(), size.parse().unwrap_or(0)));
        }
    }
    Ok((licence, files))
}

/// Load and validate one set (E5-O1): licence CC0 1.0, each map's sha256 and size against the manifest, the normals' lengths and signs.
pub fn load_set(dir: &Path, name: &str, period_m: f64, bedded: bool) -> Result<Set, String> {
    let (licence, files) = read_manifest(dir)?;
    if licence != "CC0 1.0" {
        return Err(format!("{name}: the licence is {licence:?}, not CC0 1.0"));
    }
    let read = |suffix: &str| -> Result<Vec<u8>, String> {
        let file = format!("{name}_1K-PNG_{suffix}.png");
        let (_, sha, size) = files.iter().find(|f| f.0 == file).ok_or_else(|| format!("{name}: the manifest names no {file}"))?;
        let bytes = std::fs::read(dir.join(&file)).map_err(|e| format!("{file}: {e}"))?;
        if bytes.len() != *size || &sha256_hex(&bytes) != sha {
            return Err(format!("{file}: differs from its manifest"));
        }
        Ok(bytes)
    };
    let (w, h, col) = decode_png(&read("Color")?)?;
    let (wn, hn, nor) = decode_png(&read("NormalGL")?)?;
    let (wr, hr, rou) = decode_png(&read("Roughness")?)?;
    if w != h || !w.is_power_of_two() || (wn, hn) != (w, h) || (wr, hr) != (w, h) {
        return Err(format!("{name}: the maps are {w}x{h}, {wn}x{hn}, {wr}x{hr}, not one square power of two"));
    }
    let mut dev: Vec<f64> = Vec::with_capacity(w * h);
    let mut neg = 0usize;
    let mut nr = Vec::with_capacity(w * h);
    for k in 0..w * h {
        let n = [2.0 * nor[k][0] - 1.0, 2.0 * nor[k][1] - 1.0, 2.0 * nor[k][2] - 1.0];
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        dev.push(f64::from((len - 1.0).abs()));
        if n[2] < 0.0 {
            neg += 1;
        }
        // the source's own length is kept (its shortening is the sub-texel spread; the shading takes the length, so the mean holds over the mips)
        nr.push([n[0], n[1], n[2], rou[k][0]]);
    }
    dev.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p99 = dev[(dev.len() - 1) * 99 / 100];
    let neg_share = neg as f64 / (w * h) as f64;
    // Revised after the first run (2026-12-09): the library's 1K normals are shortened by their downsampling (median length 0.68 to 0.96), so the
    // length is recorded and each texel renormalised; a map is refused only when it points down (over 1 % of texels with z < 0, or a median z
    // under 0.5: a flipped or a swapped map).
    let mut zs: Vec<f32> = nr.iter().map(|t| t[2]).collect();
    zs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let z_med = f64::from(zs[zs.len() / 2]);
    if neg_share > 0.01 || z_med < 0.5 {
        return Err(format!("{name}: the normal map points down ({:.3} % of texels with z < 0, median z {z_med:.3})", 100.0 * neg_share));
    }
    let mut alb: Vec<[f32; 4]> = col.iter().map(|c| [srgb_to_linear(c[0]), srgb_to_linear(c[1]), srgb_to_linear(c[2]), 1.0]).collect();
    // the import's low-frequency flattening (the loader's, shared with the GPU path: one CPU function)
    if planet_render::e5lib::flatten_on() {
        planet_render::e5lib::flatten_low(w, &mut alb);
    }
    let albedo = mips(w, alb);
    // the import's mean-tilt removal (T0; the loader's, shared with the GPU path)
    if planet_render::e5lib::tilt_on() {
        planet_render::e5lib::remove_mean_tilt(&mut nr);
    }
    // S-GroundTex-5 E3's REND-087 attribution (spike): the pack's mip-0 unit clamp (PLANET_SPIKE_E5_CLAMP=1, numerics review F2) and its AO folded
    // into the normal's length (PLANET_SPIKE_E5_AO=1, g = AO x L; here AO x n at mip 0, then box mips)
    if std::env::var("PLANET_SPIKE_E5_CLAMP").as_deref() == Ok("1") {
        for t in nr.iter_mut() {
            let l = (t[0] * t[0] + t[1] * t[1] + t[2] * t[2]).sqrt();
            if l > 1.0 {
                t[0] /= l;
                t[1] /= l;
                t[2] /= l;
            }
        }
    }
    let ao_mode = std::env::var("PLANET_SPIKE_E5_AO").unwrap_or_default();
    let ao_levels = if ao_mode == "2" {
        // the pack's formula (BUILD-092): AO box-mipped on its own, each level's vector the unit of the box-mipped normals times |n| x AO (g = AO x L)
        let (wa, ha, ao) = decode_png(&read("AmbientOcclusion")?)?;
        if (wa, ha) != (w, h) {
            return Err(format!("{name}: AO is {wa}x{ha}"));
        }
        Some(mips(w, ao.iter().map(|a| [a[0], 0.0, 0.0, 0.0]).collect()))
    } else {
        None
    };
    if ao_mode == "1" {
        let (wa, ha, ao) = decode_png(&read("AmbientOcclusion")?)?;
        if (wa, ha) != (w, h) {
            return Err(format!("{name}: AO is {wa}x{ha}"));
        }
        for (t, a) in nr.iter_mut().zip(&ao) {
            t[0] *= a[0];
            t[1] *= a[0];
            t[2] *= a[0];
        }
    }
    let mut nrm = mips(w, nr);
    if let Some(ao) = &ao_levels {
        for (lv, al) in nrm.levels.iter_mut().zip(&ao.levels) {
            for (t, a) in lv.iter_mut().zip(al) {
                // |n| x AO along n: the box-mipped vector keeps its direction and length L, times the level's AO
                t[0] *= a[0];
                t[1] *= a[0];
                t[2] *= a[0];
            }
        }
    }
    let mut albedo = albedo;
    if planet_render::e5lib::bc7_on() {
        // E3 level 7: every level as the GPU holds it, through BC7 and back (sRGB8 albedo, (n + 1) / 2 normals, 8-bit roughness)
        bc7_map(&mut albedo, true);
        bc7_map(&mut nrm, false);
    }
    let top = albedo.levels.last().unwrap()[0];
    Ok(Set {
        name: name.to_string(),
        period_m,
        bedded,
        albedo,
        nr: nrm,
        mean_albedo: [f64::from(top[0]), f64::from(top[1]), f64::from(top[2])],
        normal_len_p99_dev: p99,
        normal_neg_z_share: neg_share,
    })
}

/// S-GroundTex-5 E3's REND-087 check: one set of a BUILD-092 pack (REND-090), every level decoded as the GPU reads it: the albedo from BC7 sRGB to
/// linear, the tangent normal the stereographic direction times g (AO x L), the roughness from `rough_ao`'s r. The pack's own processing (flatten,
/// T0, mip 0 at most unit length) is in its texels, so none is applied here.
pub fn load_pack_set(dir: &Path, name: &str) -> Result<Set, String> {
    let toml = std::fs::read_to_string(dir.join("pack.toml")).map_err(|e| format!("{}: {e}", dir.display()))?;
    let top = |k: &str| -> usize {
        toml.lines().find_map(|l| l.strip_prefix(&format!("{k} = ")).and_then(|v| v.trim().parse().ok())).expect("a pack.toml key")
    };
    let (size, levels) = (top("size"), top("levels"));
    // the sets in layer order: each `[[set]]` block's keys
    let sets: Vec<Vec<(String, String)>> = toml
        .split("[[set]]")
        .skip(1)
        .map(|b| {
            b.split("[[file]]")
                .next()
                .unwrap_or("")
                .lines()
                .filter_map(|l| l.split_once(" = "))
                .map(|(k, v)| (k.trim().to_string(), v.trim().trim_matches('"').to_string()))
                .collect()
        })
        .collect();
    let layer =
        sets.iter().position(|s| s.iter().any(|(k, v)| k == "name" && v == name)).ok_or_else(|| format!("{name}: not in the pack"))?;
    let get = |k: &str| sets[layer].iter().find(|(a, _)| a == k).map(|(_, v)| v.clone()).unwrap_or_default();
    let period_m = get("period_u").parse::<f64>().map_err(|_| "period_u")? / 32.0;
    let bedded = get("bedded") == "true";
    let level_bytes = |l: usize| {
        let nb = (size >> l).max(1).div_ceil(4);
        nb * nb * 16
    };
    let per_layer: usize = (0..levels).map(level_bytes).sum();
    let file = |f: &str| std::fs::read(dir.join(f)).map_err(|e| format!("{f}: {e}"));
    let (ah, nm, ra) = (file("albedo_height.bc")?, file("normal.bc")?, file("rough_ao.bc")?);
    // one level of a block file, decoded to `s` x `s` texels of `ch` bytes
    let decode = |data: &[u8], l: usize, bc7: bool| -> Vec<u8> {
        let s = (size >> l).max(1);
        let m = s.max(4);
        let nb = m / 4;
        let ch = if bc7 { 4 } else { 2 };
        let start = 32 + layer * per_layer + (0..l).map(level_bytes).sum::<usize>();
        let mut full = vec![0u8; m * m * ch];
        for by in 0..nb {
            for bx in 0..nb {
                let blk = &data[start + (by * nb + bx) * 16..start + (by * nb + bx + 1) * 16];
                let dst = &mut full[(by * 4 * m + bx * 4) * ch..];
                if bc7 {
                    bcdec_rs::bc7(blk, dst, m * ch);
                } else {
                    bcdec_rs::bc5(blk, dst, m * ch, false);
                }
            }
        }
        (0..s).flat_map(|y| full[y * m * ch..(y * m + s) * ch].to_vec()).collect()
    };
    let (mut alb_levels, mut nr_levels) = (Vec::new(), Vec::new());
    for l in 0..levels {
        let (a, n, r) = (decode(&ah, l, true), decode(&nm, l, false), decode(&ra, l, false));
        let s = (size >> l).max(1);
        let mut al = Vec::with_capacity(s * s);
        let mut nl = Vec::with_capacity(s * s);
        for t in 0..s * s {
            let c = |v: u8| f32::from(v) / 255.0;
            al.push([srgb_to_linear(c(a[4 * t])), srgb_to_linear(c(a[4 * t + 1])), srgb_to_linear(c(a[4 * t + 2])), c(a[4 * t + 3])]); // E4: the height in alpha, linear (REND-090)
            let (u, v) = (c(n[2 * t]) * 2.0 - 1.0, c(n[2 * t + 1]) * 2.0 - 1.0);
            let q = u * u + v * v;
            let g = c(r[2 * t + 1]);
            nl.push([2.0 * u / (1.0 + q) * g, 2.0 * v / (1.0 + q) * g, (1.0 - q) / (1.0 + q) * g, c(r[2 * t])]);
        }
        alb_levels.push(al);
        nr_levels.push(nl);
    }
    let topa = alb_levels.last().unwrap()[0];
    Ok(Set {
        name: name.to_string(),
        period_m,
        bedded,
        albedo: Map { size, levels: alb_levels },
        nr: Map { size, levels: nr_levels },
        mean_albedo: [f64::from(topa[0]), f64::from(topa[1]), f64::from(topa[2])],
        normal_len_p99_dev: 0.0,
        normal_neg_z_share: 0.0,
    })
}

/// The five sets of the methods (rock, scree, snow, grass, soil), loaded once; from a pack when `PLANET_SPIKE_E5_PACK` names one.
pub fn library() -> &'static Vec<Set> {
    static LIB: OnceLock<Vec<Set>> = OnceLock::new();
    LIB.get_or_init(|| {
        [
            ("Rock030", 90.0 / 32.0, true),
            ("Gravel026", 60.0 / 32.0, false),
            ("Snow006", 90.0 / 32.0, false),
            ("Grass004", 45.0 / 32.0, false),
            ("Ground037", 60.0 / 32.0, false),
        ]
        .iter()
        .map(|&(n, p, b)| match std::env::var("PLANET_SPIKE_E5_PACK") {
            Ok(pack) => load_pack_set(Path::new(&pack), n).unwrap_or_else(|e| panic!("the pack: {e}")),
            Err(_) => load_set(&Path::new(LIBRARY).join(n), n, p, b).unwrap_or_else(|e| panic!("the library: {e}")),
        })
        .collect()
    })
}

pub const ROCK: usize = 0;
pub const SCREE: usize = 1;
pub const SNOW: usize = 2;
pub const GRASS: usize = 3;
pub const SOIL: usize = 4;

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
fn across_faces(p: V3, band: f64, f: &dyn Fn((Face, f64, f64, V3, V3, V3)) -> (V3, V3, f64)) -> (V3, V3, f64) {
    let (a, b, wa) = face_weights(p, band);
    let sa = f(face_plane_axis(p, a));
    if wa >= 1.0 {
        return sa;
    }
    let sb = f(face_plane_axis(p, b));
    (add(mul(sa.0, wa), mul(sb.0, 1.0 - wa)), add(mul(sa.1, wa), mul(sb.1, 1.0 - wa)), sa.2 * wa + sb.2 * (1.0 - wa))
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
/// S-GroundTex-5 E5: M2's cuts on the twin, `PLANET_SPIKE_E5_CUT` = a comma list of `tap2` (one tap on a set under weight 0.5), `biplanar`
/// (at most two planes) and `tile1` (a per-tile one-material flag; exact by construction, its share reported by `e5-cuts`).
pub fn cut_on(name: &str) -> bool {
    static CUTS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    CUTS.get_or_init(|| std::env::var("PLANET_SPIKE_E5_CUT").unwrap_or_default().split(',').map(|c| c.trim().to_string()).collect())
        .iter()
        .any(|c| c == name)
}

thread_local! {
    /// E4 (look layers): the height (E3's albedo alpha, 0 to 1) of the last `m2_detail`, blended like the albedo over planes and taps; the
    /// far value's is the top mip's.
    pub static LAST_H: std::cell::Cell<f64> = const { std::cell::Cell::new(0.5) };
    static CELL_H: std::cell::Cell<f64> = const { std::cell::Cell::new(0.5) };
    /// The weight of the set being sampled in a two-set blend (1 when alone): `tap2` reads it.
    pub static SET_W: std::cell::Cell<f64> = const { std::cell::Cell::new(1.0) };
}

/// Run `f` with the sampled set's blend weight `w` (the `tap2` cut).
pub fn with_set_w<T>(w: f64, f: impl FnOnce() -> T) -> T {
    let old = SET_W.with(|c| c.replace(w));
    let r = f();
    SET_W.with(|c| c.set(old));
    r
}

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
    // E5 cut `biplanar`: the third plane's cosine becomes the floor, so at most two planes stay and each fades out continuously
    let floor = if cut_on("biplanar") {
        let mut s = c.clone();
        s.sort_by(|a, b| b.partial_cmp(a).unwrap());
        (best - 0.10).max(s[2])
    } else {
        best - 0.10
    };
    let mut w = [0.0; 5];
    for k in 0..5 {
        w[k] = (c[k] - floor).max(0.0).powi(2);
    }
    let s: f64 = w.iter().sum();
    if s <= 0.0 {
        // three planes tied at the best: the best one alone
        let k = (0..5).find(|&k| c[k] == best).unwrap_or(0);
        let mut one = [0.0; 5];
        one[k] = 1.0;
        return one;
    }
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
) -> (V3, V3, f64) {
    let pl = planes(up, e, n);
    let w = plane_weights(nrm, &pl);
    let (mut alb, mut wn, mut rough) = ([0.0; 3], [0.0; 3], 0.0);
    let (mut hsum, mut hw) = (0.0, 0.0);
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
        let t = sample(&set.nr, u, v, foot, set.period_m);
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
        wn = add(wn, mul(tn, w[k]));
        rough += w[k] * t[3];
        hsum += w[k] * a[3];
        hw += w[k];
    }
    CELL_H.with(|c| c.set(if hw > 0.0 { hsum / hw } else { 0.5 }));
    // the variance-preserving blend over the planes (as over the hex taps): a two-plane mix keeps the contrast of one plane
    let w2: f64 = w.iter().map(|x| x * x).sum();
    let gain = 1.0 / w2.sqrt();
    (add(set.mean_albedo, mul(alb, gain)), wn, rough)
}

/// M1: cells of 64 m with a 4 m cross-fade (a partition of unity of smoothstep ramps; up to four cells at a corner), on the face plane's coordinates.
pub fn m1_sample(set: &Set, p: V3, nrm: V3, foot: f64, radius: f64) -> (V3, V3, f64) {
    across_faces(p, 4.0, &|pl| m1_on(set, p, nrm, foot, radius, pl))
}

fn m1_on(set: &Set, p: V3, nrm: V3, foot: f64, radius: f64, pl: (Face, f64, f64, V3, V3, V3)) -> (V3, V3, f64) {
    const C: f64 = 64.0;
    const B: f64 = 4.0;
    let (face, x, y, ax, ay, an) = pl;
    let up = unit(p);
    let height = dot(p, up) - radius;
    let (ci, cj) = ((x / C).floor() as i64, (y / C).floor() as i64);
    let ramp = |u: f64| {
        let t = ((C / 2.0 + B / 2.0 - u.abs()) / B).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let (mut alb, mut wn, mut rough, mut wsum) = ([0.0; 3], [0.0; 3], 0.0, 0.0);
    for di in -1..=1 {
        for dj in -1..=1 {
            let (i, j) = (ci + di, cj + dj);
            let (cx, cy) = ((i as f64 + 0.5) * C, (j as f64 + 0.5) * C);
            let w = ramp(x - cx) * ramp(y - cy);
            if w <= 0.0 {
                continue;
            }
            let turn = if set.bedded { 0 } else { turn8(hash01(face.0, i, j, 1)) };
            let (e, n) = cell_frame(up, ax, turn);
            let d = tangent_offset(p, up, x, y, cx, cy, ax, ay, an);
            let offs = [hash01(face.0, i, j, 2), hash01(face.0, i, j, 3)];
            let (a, nn, r) = cell_sample(set, nrm, foot, d, height, up, e, n, offs, 0, false);
            alb = add(alb, mul(a, w));
            wn = add(wn, mul(nn, w));
            rough += r * w;
            wsum += w;
        }
    }
    (mul(alb, 1.0 / wsum), mul(wn, 1.0 / wsum), rough / wsum)
}

/// M2: the hex fetch: the three hex cells around the point (centres on a triangle lattice of one period in the face plane), weights `b_i^4`
/// normalised, the albedo blended with the variance-preserving rule around the set's mean, a random turn and in-plane rotation (none for a bedded set)
/// and an offset per cell.
pub fn m2_sample(set: &Set, p: V3, nrm: V3, foot: f64, radius: f64) -> (V3, V3, f64) {
    across_faces(p, 2.0 * set.period_m, &|pl| m2_on(set, p, nrm, foot, radius, pl))
}

/// M2 as the shader's ground detail uses it per set: `m2_sample` (the twin of `e5_sample`), and from E3's ladder level 4 the distance fade.
pub fn m2_detail(set: &Set, p: V3, nrm: V3, foot: f64, radius: f64) -> (V3, V3, f64) {
    let ladder = std::env::var("PLANET_SPIKE_E5_LADDER").ok().and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
    if ladder < 4 {
        return m2_sample(set, p, nrm, foot, radius);
    }
    // S-GroundTex-4 E3 level 4: the distance fade over the texture LOD (8.5 to 9.5) to the last mip's value (e5.wgsl's e5_far)
    let texel = set.period_m / set.albedo.size as f64;
    let top = (set.albedo.levels.len() - 1) as f64;
    let lod = (foot / texel).max(1e-12).log2().clamp(0.0, top);
    let x = ((lod - 8.5) / 1.0).clamp(0.0, 1.0);
    let tf = x * x * (3.0 - 2.0 * x);
    let t = set.nr.levels.last().expect("a mip chain")[0];
    let far = (set.mean_albedo, mul(nrm, f64::from(t[2])), f64::from(t[3]));
    if tf >= 1.0 {
        LAST_H.with(|c| c.set(f64::from(set.albedo.levels.last().expect("a mip chain")[0][3])));
        return far;
    }
    let m = across_faces(p, 2.0 * set.period_m, &|pl| m2_on(set, p, nrm, foot, radius, pl));
    if tf <= 0.0 {
        return m;
    }
    (add(mul(m.0, 1.0 - tf), mul(far.0, tf)), add(mul(m.1, 1.0 - tf), mul(far.1, tf)), m.2 * (1.0 - tf) + far.2 * tf)
}

fn m2_on(set: &Set, p: V3, nrm: V3, foot: f64, radius: f64, pl: (Face, f64, f64, V3, V3, V3)) -> (V3, V3, f64) {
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
    if planet_render::e5lib::ladder() >= 8 {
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
    let l9 = planet_render::e5lib::ladder() >= 9;
    let lod = (foot / (l / set.albedo.size as f64)).max(1e-12).log2().clamp(0.0, (set.albedo.levels.len() - 1) as f64);
    let sm = |a: f64, b: f64, x: f64| {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let (ta, tb) = if l9 { (sm(4.0, 6.0, lod), sm(6.5, 8.0, lod)) } else { (0.0, 0.0) };
    // E5 cut `tap2`: a set under weight 0.5 takes its strongest tap alone, faded in over its weight 0.5 -> 0.4 (no step where two sets cross)
    let ta = if cut_on("tap2") { ta.max(sm(0.5, 0.4, SET_W.with(|c| c.get()))) } else { ta };
    let top = set.nr.levels.last().expect("a mip chain")[0];
    let far = (set.mean_albedo, mul(nrm, f64::from(top[2])), f64::from(top[3]));
    if tb >= 1.0 {
        LAST_H.with(|c| c.set(f64::from(set.albedo.levels.last().expect("a mip chain")[0][3])));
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
    let mut sbest = ([0.0; 3], [0.0; 3], 0.0);
    let (mut alb, mut wn, mut rough, mut w2) = ([0.0; 3], [0.0; 3], 0.0, 0.0);
    let (mut hsum, mut hbest) = (0.0, 0.5);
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
        let (a, nn, rr) = cell_sample(set, nrm, foot, d, height, up, e, n, offs, rot, planet_render::e5lib::ladder() >= 10);
        let hk = CELL_H.with(|c| c.get());
        hsum += hk * w;
        if k == tbest {
            sbest = (a.map(|c| c.clamp(0.0, 1.0)), nn, rr);
            hbest = hk;
        }
        alb = add(alb, mul(sub(a, set.mean_albedo), w));
        wn = add(wn, mul(nn, w));
        rough += rr * w;
        w2 += w * w;
    }
    let gain = 1.0 / w2.sqrt();
    let out = [0, 1, 2].map(|c| (set.mean_albedo[c] + alb[c] * gain).clamp(0.0, 1.0));
    let hfar = f64::from(set.albedo.levels.last().expect("a mip chain")[0][3]);
    let hm = if one { hbest } else { hsum * (1.0 - ta) + hbest * ta };
    LAST_H.with(|c| c.set(hm * (1.0 - tb) + hfar * tb));
    if !l9 {
        return (out, wn, rough);
    }
    let mix3 = |a: V3, b: V3, t: f64| add(mul(a, 1.0 - t), mul(b, t));
    let mut r = if one { sbest } else { (mix3(out, sbest.0, ta), mix3(wn, sbest.1, ta), rough * (1.0 - ta) + sbest.2 * ta) };
    if tb > 0.0 {
        r = (mix3(r.0, far.0, tb), mix3(r.1, far.1, tb), r.2 * (1.0 - tb) + far.2 * tb);
    }
    r
}
