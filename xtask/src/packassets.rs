//! BUILD-092: `cargo xtask pack-assets` packs library sets (ADR 0139) into the ground's block-compressed textures (REND-090) offline:
//! three arrays, BC7 albedo + height, BC5 normal direction, BC5 roughness + L, one layer per set, with `pack.toml` (ADR 0140).
use crate::fetchassets::sha256_hex;
use std::path::{Path, PathBuf};

pub type Res<T = ()> = Result<T, String>;

/// The maps a set must have (ambientCG's 1K PNG names).
pub const MAPS: [&str; 5] = ["Color", "NormalGL", "Roughness", "AmbientOcclusion", "Displacement"];
/// The block files of a pack, with their format ids (the header's word 2).
pub const FILES: [(&str, u32); 3] = [("albedo_height.bc", 7), ("normal.bc", 5), ("rough_ao.bc", 5)];
pub const PERIODS: &str = "docs/tools/library/periods.toml";

/// One set's source maps, decoded to f32 in [0, 1] (RGBA; grey and RGB widened), all of one power-of-two size.
pub struct SetSrc {
    pub name: String,
    pub size: usize,
    pub color: Vec<[f32; 4]>,
    pub normal: Vec<[f32; 4]>,
    pub rough: Vec<[f32; 4]>,
    pub ao: Vec<[f32; 4]>,
    pub disp: Vec<[f32; 4]>,
    pub archive_sha256: String,
}

/// One set's levels as the GPU holds them, before the encoder.
pub struct SetLevels {
    pub albedo_height: Vec<Vec<[u8; 4]>>,
    pub normal: Vec<Vec<[u8; 2]>>,
    pub rough_ao: Vec<Vec<[u8; 2]>>,
    pub mean_roughness: f64,
    pub mean_luminance: f64,
    /// The mean of g = L over mip 0 (numerics review F3: the sets' normal maps are not unit length, so a set's mean g darkens it as a whole).
    pub mean_g: f64,
    /// BUILD-092 v2: the mean of the displacement height map in `[0, 1]` (replaces load-time BC7 alpha decode for REND-091's height blend).
    pub mean_height: f64,
    /// BUILD-092 v2: the 1 x 1 last mip's normal length `L` in `(0, 1]` (replaces per-pixel last-mip fetches for REND-091's far tone normaliser and `e5_far`).
    pub far_g: f64,
}

pub fn run(root: &Path, args: &[String]) -> Res {
    let (mut sets, mut library, mut out, mut size) = (Vec::<String>::new(), None::<PathBuf>, None::<PathBuf>, 1024usize);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--sets" => sets.extend(it.next().ok_or("--sets needs names")?.split(',').map(str::to_string)),
            "--library" => library = Some(PathBuf::from(it.next().ok_or("--library needs a folder")?)),
            "--out" => out = Some(PathBuf::from(it.next().ok_or("--out needs a folder")?)),
            "--size" => size = it.next().ok_or("--size needs a number")?.parse().map_err(|_| "--size needs a number")?,
            other => return Err(format!("pack-assets: unknown argument {other:?} (--sets A,B,..., --library DIR, --out DIR, --size N)")),
        }
    }
    let data_root = || root.ancestors().map(|a| a.join("SeriousPlanetData")).find(|d| d.is_dir());
    let library = match library {
        Some(l) => l,
        None => data_root().map(|d| d.join("library")).ok_or("pack-assets: no data root SeriousPlanetData (ADR 0121) and no --library")?,
    };
    let out = match out {
        Some(o) => o,
        None => library.join("packs").join(format!("ground-{size}")),
    };
    let periods = read_periods(&std::fs::read_to_string(root.join(PERIODS)).map_err(|e| format!("pack-assets: {PERIODS}: {e}"))?)?;
    pack(&library, &sets, size, &periods, &out)?;
    println!("pack-assets: {} sets at {size} into {}", sets.len(), out.display());
    Ok(())
}

/// A set's authored facts (`docs/tools/library/periods.toml`): its period in 1/32 m and whether it is bedded.
#[derive(Clone, Debug, PartialEq)]
pub struct SetCfg {
    pub name: String,
    /// The period in 1/32 m, a multiple of 15: M2's hex row spacing (13/15 of a period) is then an integer (SPIKE-160).
    pub period_u: i32,
    /// Bedded: no in-plane turn or rotation of its cells, so its strata stay level (M2's rock).
    pub bedded: bool,
}

/// `Name = { period_m = M, bedded = true|false }` lines (`bedded` optional, false); `#` comments and blank lines ignored. A period
/// that is not a multiple of 15/32 m is refused.
pub fn read_periods(text: &str) -> Res<Vec<SetCfg>> {
    let mut v = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let l = line.split('#').next().unwrap_or("").trim();
        if l.is_empty() {
            continue;
        }
        let bad = || format!("{PERIODS} line {}: not `Name = {{ period_m = M, bedded = true|false }}`", i + 1);
        let (k, t) = l.split_once('=').ok_or_else(bad)?;
        let t = t.trim().strip_prefix('{').and_then(|t| t.strip_suffix('}')).ok_or_else(bad)?;
        let (mut period, mut bedded) = (None, false);
        for kv in t.split(',') {
            let (a, b) = kv.split_once('=').ok_or_else(bad)?;
            match (a.trim(), b.trim()) {
                ("period_m", m) => period = Some(m.parse::<f64>().map_err(|_| bad())?),
                ("bedded", "true") => bedded = true,
                ("bedded", "false") => bedded = false,
                _ => return Err(bad()),
            }
        }
        let m = period.ok_or_else(bad)?;
        let u = m * 32.0;
        if !(u > 0.0 && u == u.round() && (u as i64) % 15 == 0) {
            return Err(format!(
                "{PERIODS} line {}: period {m} m is not a positive multiple of 15/32 m (M2's row spacing, SPIKE-160)",
                i + 1
            ));
        }
        v.push(SetCfg { name: k.trim().to_string(), period_u: u as i32, bedded });
    }
    Ok(v)
}

/// Pack `sets` (by name, found under `<library>/assets/*/`) at `size` into `out`; nothing is written for a refused run.
pub fn pack(library: &Path, sets: &[String], size: usize, periods: &[SetCfg], out: &Path) -> Res {
    if sets.is_empty() {
        return Err("pack-assets: no --sets".into());
    }
    if !size.is_power_of_two() || size < 4 {
        return Err(format!("pack-assets: --size {size} is not a power of two of at least 4"));
    }
    for (i, s) in sets.iter().enumerate() {
        if sets[..i].contains(s) {
            return Err(format!("pack-assets: set {s} named twice"));
        }
    }
    let mut srcs = Vec::new();
    for s in sets {
        let dir = find_set(library, s)?;
        srcs.push(read_set(&dir, s)?);
    }
    let mut meta = Vec::new();
    let mut levels = Vec::new();
    for src in &srcs {
        let cfg = periods.iter().find(|c| c.name == src.name).ok_or(format!("pack-assets: {}: no period in {PERIODS}", src.name))?;
        let lv = process(src, size)?;
        meta.push((cfg.clone(), lv.mean_roughness, lv.mean_luminance, lv.mean_g, lv.mean_height, lv.far_g, src.archive_sha256.clone()));
        levels.push(lv);
    }
    let files = encode(&levels, size);
    let tmp = out.with_extension("partial");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| format!("pack-assets: {}: {e}", tmp.display()))?;
    let mut toml = format!("version = 2\nsize = {size}\nlevels = {}\n", levels[0].normal.len());
    for (cfg, rough, lum, mean_g, mean_height, far_g, sha) in &meta {
        let (name, period_u, bedded) = (&cfg.name, cfg.period_u, cfg.bedded);
        let period = f64::from(period_u) / 32.0;
        toml.push_str(&format!(
            "\n[[set]]\nname = \"{name}\"\nperiod_m = {period}\nperiod_u = {period_u}\nbedded = {bedded}\nmean_roughness = {rough:.6}\nmean_luminance = {lum:.6}\nmean_g = {mean_g:.6}\nmean_height = {mean_height:.6}\nfar_g = {far_g:.6}\nsource_sha256 = \"{sha}\"\n"
        ));
    }
    for ((fname, _), bytes) in FILES.iter().zip(&files) {
        std::fs::write(tmp.join(fname), bytes).map_err(|e| format!("pack-assets: {fname}: {e}"))?;
        toml.push_str(&format!("\n[[file]]\nname = \"{fname}\"\nsha256 = \"{}\"\nbytes = {}\n", sha256_hex(bytes), bytes.len()));
    }
    std::fs::write(tmp.join("pack.toml"), toml).map_err(|e| format!("pack-assets: pack.toml: {e}"))?;
    let _ = std::fs::remove_dir_all(out);
    std::fs::rename(&tmp, out).map_err(|e| format!("pack-assets: {}: {e}", out.display()))?;
    Ok(())
}

fn find_set(library: &Path, name: &str) -> Res<PathBuf> {
    let assets = library.join("assets");
    let mut found = Vec::new();
    for src in std::fs::read_dir(&assets).map_err(|e| format!("pack-assets: {}: {e}", assets.display()))?.flatten() {
        let d = src.path().join(name);
        if d.join("manifest.txt").is_file() {
            found.push(d);
        }
    }
    match found.len() {
        1 => Ok(found.remove(0)),
        0 => Err(format!("pack-assets: set {name}: not in the library ({})", assets.display())),
        _ => Err(format!("pack-assets: set {name}: in more than one source")),
    }
}

/// Read a set through its manifest: CC0 1.0 only; every map present and equal to its manifest line (sha256 and size).
pub fn read_set(dir: &Path, name: &str) -> Res<SetSrc> {
    let text = std::fs::read_to_string(dir.join("manifest.txt")).map_err(|e| format!("pack-assets: {name}: manifest.txt: {e}"))?;
    let field = |k: &str| text.lines().find_map(|l| l.strip_prefix(&format!("{k} ")).map(str::to_string));
    let licence = field("licence").unwrap_or_default();
    if licence != "CC0 1.0" {
        return Err(format!("pack-assets: {name}: the licence is {licence:?}, not CC0 1.0"));
    }
    let archive_sha256 = field("archive_sha256").unwrap_or_default();
    let mut maps: Vec<Vec<[f32; 4]>> = Vec::new();
    let mut size = 0usize;
    for m in MAPS {
        let fname = format!("{name}_1K-PNG_{m}.png");
        let line = text
            .lines()
            .find(|l| l.starts_with("file ") && l.ends_with(&format!(" {fname}")))
            .ok_or(format!("pack-assets: {name}: {fname}: not in the manifest"))?;
        let mut f = line.splitn(4, ' ').skip(1);
        let (sha, bytes) = (f.next().unwrap_or(""), f.next().unwrap_or(""));
        let data = std::fs::read(dir.join(&fname)).map_err(|e| format!("pack-assets: {name}: {fname}: {e}"))?;
        if data.len().to_string() != bytes || sha256_hex(&data) != sha {
            return Err(format!("pack-assets: {name}: {fname} differs from its manifest"));
        }
        let (w, h, px) = decode_png(&data).map_err(|e| format!("pack-assets: {name}: {fname}: {e}"))?;
        if w != h || !w.is_power_of_two() || (size != 0 && w != size) {
            return Err(format!("pack-assets: {name}: {fname} is {w} x {h}, not a square power of two equal to the others"));
        }
        size = w;
        maps.push(px);
    }
    let disp = maps.pop().unwrap();
    let ao = maps.pop().unwrap();
    let rough = maps.pop().unwrap();
    let normal = maps.pop().unwrap();
    let color = maps.pop().unwrap();
    Ok(SetSrc { name: name.to_string(), size, color, normal, rough, ao, disp, archive_sha256 })
}

/// A PNG as f32 per channel in [0, 1], RGBA (grey and RGB widened, alpha 1 when absent); 8 or 16 bits.
pub fn decode_png(bytes: &[u8]) -> Res<(usize, usize, Vec<[f32; 4]>)> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND);
    let mut r = dec.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; r.output_buffer_size().ok_or("no buffer size")?];
    let info = r.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let ch = info.color_type.samples();
    let wide = info.bit_depth == png::BitDepth::Sixteen;
    let at = |i: usize| -> f32 {
        if wide {
            f32::from(u16::from_be_bytes([buf[2 * i], buf[2 * i + 1]])) / 65535.0
        } else {
            f32::from(buf[i]) / 255.0
        }
    };
    let (w, h) = (info.width as usize, info.height as usize);
    let px = (0..w * h)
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
    Ok((w, h, px))
}

pub fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        libm::powf((c + 0.055) / 1.055, 2.4)
    }
}

pub fn linear_to_srgb8(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 { 12.92 * c } else { 1.055 * libm::powf(c, 1.0 / 2.4) - 0.055 };
    (s * 255.0 + 0.5) as u8
}

pub fn unorm8(x: f32) -> u8 {
    (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

pub fn luma(p: &[f32; 4]) -> f32 {
    0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]
}

/// The box mean of 2 x 2 texels: the next level of an `n` x `n` level.
pub fn box_down(n: usize, px: &[[f32; 4]]) -> Vec<[f32; 4]> {
    let m = n / 2;
    let mut out = vec![[0f32; 4]; m * m];
    for y in 0..m {
        for x in 0..m {
            for c in 0..4 {
                out[y * m + x][c] = 0.25
                    * (px[2 * y * n + 2 * x][c]
                        + px[2 * y * n + 2 * x + 1][c]
                        + px[(2 * y + 1) * n + 2 * x][c]
                        + px[(2 * y + 1) * n + 2 * x + 1][c]);
            }
        }
    }
    out
}

/// SPIKE-160 (F): the luminance divided by its periodic blur (three box passes of radius n / 16), the mean luminance kept, the hue kept.
pub fn flatten_low(n: usize, px: &mut [[f32; 4]]) {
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

/// The CPU processing of BUILD-092: to `size`, flatten, mean tilt, mips, and the GPU's 8-bit levels per map.
/// The normal's direction in BC5's two channels (REND-090, stereographic; lead 2026-12-10 after TEST-231's measurement, design 5a): the unit
/// direction (z clamped to at least 0) projected from (0, 0, -1) onto the unit disc, p = (x, y) / (1 + z), stored as p / 2 + 1/2.
pub fn enc_normal(d: [f32; 3]) -> [f32; 2] {
    let z = d[2].max(0.0);
    let l = (d[0] * d[0] + d[1] * d[1] + z * z).sqrt().max(1e-9);
    let (x, y, z) = (d[0] / l, d[1] / l, z / l);
    [x / (1.0 + z) * 0.5 + 0.5, y / (1.0 + z) * 0.5 + 0.5]
}

/// The stored channels (each in [0, 1]) back to the unit direction: p = 2c - 1, n = (2p, 1 - |p|^2) / (1 + |p|^2), the shader's decode.
#[cfg(test)]
pub fn dec_normal(c: [f64; 2]) -> [f64; 3] {
    let (u, v) = (c[0] * 2.0 - 1.0, c[1] * 2.0 - 1.0);
    let q = u * u + v * v;
    [2.0 * u / (1.0 + q), 2.0 * v / (1.0 + q), (1.0 - q) / (1.0 + q)]
}

pub fn process(src: &SetSrc, size: usize) -> Res<SetLevels> {
    if src.size < size {
        return Err(format!("pack-assets: {}: the maps are {} wide, under --size {size}", src.name, src.size));
    }
    let reduce = |mut px: Vec<[f32; 4]>| {
        let mut n = src.size;
        while n > size {
            px = box_down(n, &px);
            n /= 2;
        }
        px
    };
    let mut alb: Vec<[f32; 4]> =
        reduce(src.color.iter().map(|c| [srgb_to_linear(c[0]), srgb_to_linear(c[1]), srgb_to_linear(c[2]), 1.0]).collect());
    flatten_low(size, &mut alb);
    let mean_luminance = alb.iter().map(|p| f64::from(luma(p))).sum::<f64>() / alb.len() as f64;
    let mut nrm: Vec<[f32; 4]> = reduce(src.normal.iter().map(|c| [2.0 * c[0] - 1.0, 2.0 * c[1] - 1.0, 2.0 * c[2] - 1.0, 0.0]).collect());
    // T0: the mean tilt removed
    let k = nrm.len() as f64;
    let mx = (nrm.iter().map(|p| f64::from(p[0])).sum::<f64>() / k) as f32;
    let my = (nrm.iter().map(|p| f64::from(p[1])).sum::<f64>() / k) as f32;
    for p in nrm.iter_mut() {
        p[0] -= mx;
        p[1] -= my;
    }
    // numerics review F2: mip 0's vectors at most unit length, so its stored L and the chain's averaging see the same vectors (no step in g between
    // mip 0 and mip 1)
    for p in nrm.iter_mut() {
        let l = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
        if l > 1.0 {
            p[0] /= l;
            p[1] /= l;
            p[2] /= l;
        }
    }
    // roughness, AO and height in one level: r, ao, height
    let rah: Vec<[f32; 4]> = reduce(src.rough.iter().zip(&src.ao).zip(&src.disp).map(|((r, a), d)| [r[0], a[0], d[0], 0.0]).collect());
    let mean_roughness = rah.iter().map(|p| f64::from(p[0])).sum::<f64>() / rah.len() as f64;
    let mean_height = rah.iter().map(|p| f64::from(p[2])).sum::<f64>() / rah.len() as f64;
    // g = L, the normal's own length (owner, 2026-12-11: AO out of g; g = AO_mip x L made REND-087's rock +2.76 % and scree +5.33 % at 1 km;
    // AO stays in the source library for a later re-pack: a linear BC7 with AO doubled the roughness and L errors)
    let mean_g = nrm.iter().map(|v| f64::from((v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().min(1.0))).sum::<f64>() / nrm.len() as f64;
    let mut out = SetLevels {
        albedo_height: vec![],
        normal: vec![],
        rough_ao: vec![],
        mean_roughness,
        mean_luminance,
        mean_g,
        mean_height,
        far_g: 0.0,
    };
    let (mut a, mut nv, mut r, mut n) = (alb, nrm, rah, size);
    loop {
        out.albedo_height.push(
            a.iter().zip(&r).map(|(p, q)| [linear_to_srgb8(p[0]), linear_to_srgb8(p[1]), linear_to_srgb8(p[2]), unorm8(q[2])]).collect(),
        );
        let mut nl = Vec::with_capacity(n * n);
        let mut rl = Vec::with_capacity(n * n);
        for (v, q) in nv.iter().zip(&r) {
            let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            let d = if len > 1e-6 { [v[0] / len, v[1] / len, v[2] / len] } else { [0.0, 0.0, 1.0] };
            let e = enc_normal(d);
            nl.push([unorm8(e[0]), unorm8(e[1])]);
            rl.push([unorm8(q[0]), unorm8(len.min(1.0))]);
        }
        out.normal.push(nl);
        out.rough_ao.push(rl);
        if n == 1 {
            let v = nv[0];
            out.far_g = f64::from((v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().min(1.0));
            break;
        }
        a = box_down(n, &a);
        nv = box_down(n, &nv);
        r = box_down(n, &r);
        n /= 2;
    }
    Ok(out)
}

/// A level padded to at least 4 x 4 by its edge texels (BC's block).
fn padded<const C: usize>(n: usize, px: &[[u8; C]]) -> (usize, Vec<u8>) {
    let m = n.max(4);
    let mut v = Vec::with_capacity(m * m * C);
    for y in 0..m {
        for x in 0..m {
            v.extend_from_slice(&px[y.min(n - 1) * n + x.min(n - 1)]);
        }
    }
    (m, v)
}

fn header(format: u32, size: usize, layers: usize, levels: usize) -> Vec<u8> {
    let mut h = b"PBCK".to_vec();
    for w in [1u32, format, size as u32, layers as u32, levels as u32, 0, 0] {
        h.extend_from_slice(&w.to_le_bytes());
    }
    h
}

/// The three block files: a 32-byte header, then the blocks layer by layer, level by level.
pub fn encode(sets: &[SetLevels], size: usize) -> [Vec<u8>; 3] {
    let levels = sets[0].normal.len();
    let mut files = [header(7, size, sets.len(), levels), header(5, size, sets.len(), levels), header(5, size, sets.len(), levels)];
    let settings = intel_tex_2::bc7::alpha_slow_settings();
    for s in sets {
        for l in 0..levels {
            let n = (size >> l).max(1);
            let (m, ah) = padded(n, &s.albedo_height[l]);
            let surf = intel_tex_2::RgbaSurface { data: &ah, width: m as u32, height: m as u32, stride: 4 * m as u32 };
            files[0].extend(intel_tex_2::bc7::compress_blocks(&settings, &surf));
            for (fi, lv) in [(1usize, &s.normal[l]), (2, &s.rough_ao[l])] {
                let (m, rg) = padded(n, lv);
                let surf = intel_tex_2::RgSurface { data: &rg, width: m as u32, height: m as u32, stride: 2 * m as u32 };
                files[fi].extend(intel_tex_2::bc5::compress_blocks(&surf));
            }
        }
    }
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("xtask-packassets-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn png_bytes(n: usize, ch: usize, px: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut e = png::Encoder::new(&mut out, n as u32, n as u32);
            e.set_color(if ch == 1 { png::ColorType::Grayscale } else { png::ColorType::Rgb });
            e.set_depth(png::BitDepth::Eight);
            e.write_header().unwrap().write_image_data(px).unwrap();
        }
        out
    }

    /// A fixture set of `n` x `n` tiling maps with `kind` 0 a gradient, 1 a checker, 2 noise; a bumpy normal map.
    fn make_set(lib: &Path, name: &str, n: usize, kind: u32, licence: &str, skip: Option<&str>) {
        let dir = lib.join("assets").join("fixture").join(name);
        std::fs::create_dir_all(&dir).unwrap();
        let mut seed = 0x9e37_79b9u32 ^ kind;
        let mut rnd = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed >> 24) as u8
        };
        let mut color = Vec::new();
        let mut normal = Vec::new();
        let (mut rough, mut ao, mut disp) = (Vec::new(), Vec::new(), Vec::new());
        for y in 0..n {
            for x in 0..n {
                let (fx, fy) = (x as f32 / n as f32, y as f32 / n as f32);
                let c = match kind {
                    // a tiling gradient (a cosine ramp): the library's sets tile, and a ramp with a jump at the wrap becomes a seam under the
                    // periodic flatten that no tiling set has
                    // (within 40-200, an albedo's range: no channel saturates at 1 after the flatten)
                    0 => [
                        (120.0 - 80.0 * libm::cosf(std::f32::consts::TAU * fx)) as u8,
                        (120.0 - 80.0 * libm::cosf(std::f32::consts::TAU * fy)) as u8,
                        120,
                    ],
                    1 => {
                        let v: u8 = if (x / 4 + y / 4) % 2 == 0 { 40 } else { 210 };
                        [v, v / 2 + 30, v / 3]
                    }
                    _ => [rnd(), rnd(), rnd()],
                };
                color.extend_from_slice(&c);
                let (sx, sy) = (libm::sinf(fx * 25.13) * 0.35, libm::cosf(fy * 18.85) * 0.35);
                let z = (1.0 - sx * sx - sy * sy).max(0.0).sqrt();
                normal.extend_from_slice(&[unorm8(sx * 0.5 + 0.5), unorm8(sy * 0.5 + 0.5), unorm8(z * 0.5 + 0.5)]);
                rough.push(150u8.wrapping_add(rnd() / 8));
                ao.push(200u8.wrapping_add(rnd() / 8));
                disp.push(((fx + fy) * 120.0) as u8);
            }
        }
        let maps: [(&str, usize, &Vec<u8>); 5] = [
            ("Color", 3, &color),
            ("NormalGL", 3, &normal),
            ("Roughness", 1, &rough),
            ("AmbientOcclusion", 1, &ao),
            ("Displacement", 1, &disp),
        ];
        let mut manifest =
            format!("source fixture\nset {name}\nurl -\narchive_sha256 {}\nlicence {licence}\nfetched 2026-12-10\n", "0".repeat(64));
        for (m, ch, px) in maps {
            if skip == Some(m) {
                continue;
            }
            let bytes = png_bytes(n, ch, px);
            let fname = format!("{name}_1K-PNG_{m}.png");
            manifest.push_str(&format!("file {} {} {fname}\n", sha256_hex(&bytes), bytes.len()));
            std::fs::write(dir.join(fname), bytes).unwrap();
        }
        std::fs::write(dir.join("manifest.txt"), manifest).unwrap();
    }

    fn periods(names: &[&str]) -> Vec<SetCfg> {
        names.iter().map(|n| SetCfg { name: n.to_string(), period_u: 60, bedded: false }).collect()
    }

    // spec: BUILD-092
    #[test]
    fn the_periods_file_gives_integer_periods_and_bedded_flags_and_refuses_an_odd_period() {
        let v = read_periods("# c\nRock030 = { period_m = 2.8125, bedded = true }\nGrass004 = { period_m = 1.40625 }\n").unwrap();
        assert_eq!(v[0], SetCfg { name: "Rock030".into(), period_u: 90, bedded: true });
        assert_eq!(v[1], SetCfg { name: "Grass004".into(), period_u: 45, bedded: false });
        let e = read_periods("Odd = { period_m = 2.0 }\n").unwrap_err();
        assert!(e.contains("not a positive multiple of 15/32 m"), "{e}");
        assert!(read_periods("Old = 1.875\n").is_err());
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
        let lib = read_periods(&std::fs::read_to_string(root.join(PERIODS)).unwrap()).unwrap();
        let got: Vec<(&str, i32, bool)> = lib.iter().map(|c| (c.name.as_str(), c.period_u, c.bedded)).collect();
        assert_eq!(
            got,
            [("Rock030", 90, true), ("Gravel026", 60, false), ("Snow006", 90, false), ("Grass004", 45, false), ("Ground037", 60, false)]
        );
    }

    // spec: BUILD-092
    // spec: TEST-231
    #[test]
    fn the_pack_command_refuses_a_changed_byte_a_licence_a_missing_map_and_a_set_twice() {
        let lib = tmp("refuse");
        make_set(&lib, "Good", 16, 0, "CC0 1.0", None);
        make_set(&lib, "Byline", 16, 0, "CC-BY 4.0", None);
        make_set(&lib, "NoRough", 16, 0, "CC0 1.0", Some("Roughness"));
        make_set(&lib, "Changed", 16, 0, "CC0 1.0", None);
        let f = lib.join("assets/fixture/Changed/Changed_1K-PNG_Color.png");
        let mut b = std::fs::read(&f).unwrap();
        let last = b.len() - 1;
        b[last] ^= 1;
        std::fs::write(&f, b).unwrap();
        let p = periods(&["Good", "Byline", "NoRough", "Changed"]);
        let out = lib.join("out");
        let cases: [(&[&str], &str); 4] = [
            (&["Changed"], "Changed_1K-PNG_Color.png differs from its manifest"),
            (&["Byline"], "not CC0 1.0"),
            (&["NoRough"], "NoRough_1K-PNG_Roughness.png: not in the manifest"),
            (&["Good", "Good"], "named twice"),
        ];
        for (sets, want) in cases {
            let sets: Vec<String> = sets.iter().map(|s| s.to_string()).collect();
            let e = pack(&lib, &sets, 16, &p, &out).unwrap_err();
            assert!(e.contains(want), "{e}");
            assert!(!out.exists(), "a refused run wrote {}", out.display());
        }
        let _ = std::fs::remove_dir_all(&lib);
    }

    // spec: REND-090
    // spec: BUILD-092
    #[test]
    fn the_mip_chain_averages_the_vectors_mip_0_stores() {
        // numerics review F2: a checker of normals longer than 1, (+-0.9, 0, 0.9); mip 0 stores them at unit length, so mip 1's L is the length of
        // the mean of the unit vectors (0.707), not of the unclamped ones (0.9)
        let lib = tmp("f2");
        make_set(&lib, "Grad", 16, 0, "CC0 1.0", None);
        let mut src = read_set(&lib.join("assets/fixture/Grad"), "Grad").unwrap();
        let n = src.size;
        for (i, px) in src.normal.iter_mut().enumerate() {
            let sx = if (i % n + i / n).is_multiple_of(2) { 0.9 } else { -0.9 };
            *px = [sx * 0.5 + 0.5, 0.5, 0.9 * 0.5 + 0.5, 1.0];
        }
        // AO 0.5 everywhere: g = L ignores it (owner, 2026-12-11, AO out of g); g = AO x L would halve every level's g
        for px in src.ao.iter_mut() {
            *px = [0.5, 0.5, 0.5, 1.0];
        }
        let lv = process(&src, n).unwrap();
        let mean_g = |l: usize| lv.rough_ao[l].iter().map(|p| f64::from(p[1])).sum::<f64>() / lv.rough_ao[l].len() as f64 / 255.0;
        assert!((mean_g(0) - 1.0).abs() < 1.5 / 255.0, "mip 0 g {}", mean_g(0));
        assert!((mean_g(1) - core::f64::consts::FRAC_1_SQRT_2).abs() < 1.5 / 255.0, "mip 1 g {}", mean_g(1));
        assert!((lv.mean_g - 1.0).abs() < 1e-3, "mean_g {}", lv.mean_g);
        let _ = std::fs::remove_dir_all(&lib);
    }

    // spec: TEST-231
    #[test]
    fn the_stereographic_normal_round_trips() {
        for (x, y) in [(0.0f32, 0.0f32), (0.3, -0.2), (-0.6, 0.5), (0.9, 0.1), (0.0, -0.99), (1.0, 0.0)] {
            let z = (1.0 - x * x - y * y).max(0.0).sqrt();
            let e = enc_normal([x, y, z]);
            assert!(e.iter().all(|c| (0.0..=1.0).contains(c)), "{e:?}");
            let d = dec_normal([f64::from(e[0]), f64::from(e[1])]);
            let dot = d[0] * f64::from(x) + d[1] * f64::from(y) + d[2] * f64::from(z);
            assert!(dot > 1.0 - 1e-6, "({x}, {y}): {d:?}");
        }
        // straight up is the middle code
        assert_eq!(enc_normal([0.0, 0.0, 1.0]), [0.5, 0.5]);
    }

    // spec: BUILD-092
    #[test]
    fn the_processing_keeps_the_means_removes_the_tilt_and_stores_the_normal_length() {
        let lib = tmp("process");
        make_set(&lib, "Grad", 32, 0, "CC0 1.0", None);
        let src = read_set(&lib.join("assets/fixture/Grad"), "Grad").unwrap();
        // the flatten keeps the mean luminance
        let mut alb: Vec<[f32; 4]> =
            src.color.iter().map(|c| [srgb_to_linear(c[0]), srgb_to_linear(c[1]), srgb_to_linear(c[2]), 1.0]).collect();
        let before = alb.iter().map(|p| f64::from(luma(p))).sum::<f64>() / alb.len() as f64;
        flatten_low(32, &mut alb);
        let after = alb.iter().map(|p| f64::from(luma(p))).sum::<f64>() / alb.len() as f64;
        assert!((before - after).abs() < 2e-3, "mean luminance {before} -> {after}");
        // the box mean of four texels
        let q = box_down(2, &[[0.0, 1.0, 0.0, 0.0], [1.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [1.0, 0.0, 1.0, 0.0]]);
        assert_eq!(q, vec![[0.5, 0.5, 0.5, 0.0]]);
        let lv = process(&src, 16).unwrap();
        assert_eq!(lv.normal.len(), 5, "16 -> 1: five levels");
        // the mean tilt removed: the last level's direction is straight up (x, y at the middle code)
        let top = lv.normal[4][0];
        assert!((i32::from(top[0]) - 128).abs() <= 1 && (i32::from(top[1]) - 128).abs() <= 1, "{top:?}");
        // g = L: L shrinks up the chain (the bumps average out), so the last level's g is below mip 0's mean
        let g0 = lv.rough_ao[0].iter().map(|p| f64::from(p[1])).sum::<f64>() / lv.rough_ao[0].len() as f64;
        assert!(f64::from(lv.rough_ao[4][0][1]) < g0, "g {} against {g0}", lv.rough_ao[4][0][1]);
        assert!((lv.mean_roughness - 0.62).abs() < 0.05, "{}", lv.mean_roughness);
        // BUILD-092 v2: mean_height and far_g match the mip-0 displacement mean and the 1x1 last mip's g
        assert!((0.0..=1.0).contains(&lv.mean_height), "mean_height {}", lv.mean_height);
        assert!((lv.far_g - f64::from(lv.rough_ao[4][0][1]) / 255.0).abs() <= 1.0 / 255.0, "far_g {} vs last mip", lv.far_g);
        assert!(lv.far_g < lv.mean_g, "far_g {} < mean_g {}", lv.far_g, lv.mean_g);
        let _ = std::fs::remove_dir_all(&lib);
    }

    fn decode_level(bytes: &[u8], format: u32, n: usize) -> Vec<[u8; 4]> {
        let m = n.max(4);
        let nb = m / 4;
        let mut out = vec![[0u8; 4]; m * m];
        for by in 0..nb {
            for bx in 0..nb {
                let blk = &bytes[(by * nb + bx) * 16..(by * nb + bx + 1) * 16];
                let mut d = [0u8; 64];
                if format == 7 {
                    bcdec_rs::bc7(blk, &mut d, 16);
                } else {
                    let mut rg = [0u8; 32];
                    bcdec_rs::bc5(blk, &mut rg, 8, false);
                    for t in 0..16 {
                        d[t * 4] = rg[t * 2];
                        d[t * 4 + 1] = rg[t * 2 + 1];
                    }
                }
                for y in 0..4 {
                    for x in 0..4 {
                        out[(by * 4 + y) * m + bx * 4 + x].copy_from_slice(&d[(y * 4 + x) * 4..(y * 4 + x) * 4 + 4]);
                    }
                }
            }
        }
        let mut v = Vec::with_capacity(n * n);
        for y in 0..n {
            for x in 0..n {
                v.push(out[y * m + x]);
            }
        }
        v
    }

    fn rms_p99(e: &mut [f64]) -> (f64, f64) {
        let rms = (e.iter().map(|x| x * x).sum::<f64>() / e.len().max(1) as f64).sqrt();
        e.sort_by(|a, b| a.partial_cmp(b).unwrap());
        (rms, e[((e.len() - 1) as f64 * 0.99) as usize])
    }

    fn dir3(p: [u8; 4]) -> [f64; 3] {
        dec_normal([f64::from(p[0]) / 255.0, f64::from(p[1]) / 255.0])
    }

    /// Pack `names` from `lib` at `size` into `out` and return, per set, the worst level's (BC7 RMS, BC7 p99, normal RMS deg, normal p99 deg,
    /// rough_ao RMS, rough_ao p99) of the decode against the pre-encode levels (TEST-231).
    fn decode_errors(lib: &Path, names: &[&str], size: usize, periods: &[SetCfg], out: &Path) -> Vec<(String, [f64; 6])> {
        let sets: Vec<String> = names.iter().map(|s| s.to_string()).collect();
        pack(lib, &sets, size, periods, out).unwrap();
        let files: Vec<Vec<u8>> = FILES.iter().map(|(f, _)| std::fs::read(out.join(f)).unwrap()).collect();
        let toml = std::fs::read_to_string(out.join("pack.toml")).unwrap();
        assert!(toml.starts_with("version = 2\n"), "BUILD-092 v2 manifest: {toml}");
        assert!(toml.contains("mean_height = ") && toml.contains("far_g = "), "v2 fields in pack.toml: {toml}");
        for ((f, _), bytes) in FILES.iter().zip(&files) {
            assert!(toml.contains(&format!("name = \"{f}\"\nsha256 = \"{}\"", sha256_hex(bytes))), "the sha256 of {f} in pack.toml");
        }
        let mut off = [32usize; 3];
        let mut res = Vec::new();
        for n in names {
            let dir = find_set(lib, n).unwrap();
            let src = read_set(&dir, n).unwrap();
            let lv = process(&src, size).unwrap();
            let mut worst = [0f64; 6];
            for l in 0..lv.normal.len() {
                let s = (size >> l).max(1);
                let nb = s.max(4) / 4;
                let len = nb * nb * 16;
                let ah = decode_level(&files[0][off[0]..off[0] + len], 7, s);
                let nr = decode_level(&files[1][off[1]..off[1] + len], 5, s);
                let ra = decode_level(&files[2][off[2]..off[2] + len], 5, s);
                for o in off.iter_mut() {
                    *o += len;
                }
                let mut e7: Vec<f64> = Vec::new();
                for (d, r) in ah.iter().zip(&lv.albedo_height[l]) {
                    for c in 0..4 {
                        e7.push((f64::from(d[c]) - f64::from(r[c])).abs());
                    }
                }
                let mut ang: Vec<f64> = Vec::new();
                for (d, r) in nr.iter().zip(&lv.normal[l]) {
                    let (a, b) = (dir3(*d), dir3([r[0], r[1], 0, 0]));
                    let la = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
                    let lb = (b[0] * b[0] + b[1] * b[1] + b[2] * b[2]).sqrt();
                    let dot = (a[0] * b[0] + a[1] * b[1] + a[2] * b[2]) / (la * lb).max(1e-12);
                    ang.push(libm::acos(dot.clamp(-1.0, 1.0)).to_degrees());
                }
                let mut e5: Vec<f64> = Vec::new();
                for (d, r) in ra.iter().zip(&lv.rough_ao[l]) {
                    for c in 0..2 {
                        e5.push((f64::from(d[c]) - f64::from(r[c])).abs());
                    }
                }
                if std::env::var("PACK_DEBUG").is_ok() {
                    let ch: Vec<String> = (0..4)
                        .map(|c| {
                            format!(
                                "{:.2}",
                                (ah.iter()
                                    .zip(&lv.albedo_height[l])
                                    .map(|(d, r)| {
                                        let e = f64::from(d[c]) - f64::from(r[c]);
                                        e * e
                                    })
                                    .sum::<f64>()
                                    / ah.len() as f64)
                                    .sqrt()
                            )
                        })
                        .collect();
                    eprintln!("{n} level {l} ({s} px): BC7 RMS per channel r g b a = {}", ch.join(" "));
                }
                let (r7, p7) = rms_p99(&mut e7);
                let (rn, pn) = rms_p99(&mut ang);
                let (r5, p5) = rms_p99(&mut e5);
                for (w, v) in worst.iter_mut().zip([r7, p7, rn, pn, r5, p5]) {
                    *w = w.max(v);
                }
            }
            res.push((n.to_string(), worst));
        }
        res
    }

    /// TEST-231's references (lead 2026-12-10: the decode bounds set before data were proxies; the measured decode is the reference and a
    /// set fails when any figure is more than 10 % worse): per set and size the worst level's BC7 RMS and p99 (/255), the normal's angle
    /// RMS and p99 (degrees), rough_ao's RMS and p99 (/255), intel_tex_2 0.5.0 on Rasierklinge, 2026-12-10, the stereographic normal and mip 0 at most unit length (numerics review F2); rough_ao with g = L (AO out, owner 2026-12-11).
    const REFERENCE: [(&str, usize, [f64; 6]); 13] = [
        ("Rock030", 128, [2.65, 7.0, 3.01, 7.40, 2.19, 7.0]),
        ("Gravel026", 128, [4.84, 13.0, 2.54, 5.05, 2.23, 5.0]),
        ("Snow006", 128, [1.20, 3.0, 0.58, 1.79, 0.71, 2.0]),
        ("Grass004", 128, [4.18, 11.0, 1.05, 2.01, 1.50, 4.0]),
        ("Ground037", 128, [3.18, 9.0, 0.73, 1.27, 1.13, 3.0]),
        ("Rock030", 1024, [2.66, 7.0, 3.67, 9.31, 2.38, 8.0]),
        ("Gravel026", 1024, [4.84, 13.0, 3.48, 8.08, 2.60, 8.0]),
        ("Snow006", 1024, [1.20, 3.0, 1.51, 3.96, 0.96, 3.0]),
        ("Grass004", 1024, [6.24, 17.0, 2.87, 5.94, 3.56, 9.0]),
        ("Ground037", 1024, [5.09, 15.0, 2.94, 6.21, 2.19, 7.0]),
        // the synthetic fixtures at 64: structure (layout, mips, channels, rim); their BC7 figures are the encoder's worst cases (an
        // independent gradient per channel, white noise), recorded, not quality targets
        ("Grad", 64, [20.37, 54.0, 1.14, 1.99, 0.79, 2.0]),
        ("Check", 64, [1.77, 5.0, 1.14, 1.99, 0.82, 2.0]),
        ("Noise", 64, [29.25, 99.0, 1.14, 1.99, 0.81, 2.0]),
    ];

    /// The figures of `name` at `size` that are more than 10 % worse than the reference;
    /// a set or size without a reference is itself a failure.
    fn worse_than_reference(name: &str, size: usize, w: &[f64; 6]) -> Vec<String> {
        let Some((_, _, r)) = REFERENCE.iter().find(|(n, s, _)| *n == name && *s == size) else {
            return vec![format!("{name} at {size}: no reference")];
        };
        let what = ["BC7 RMS", "BC7 p99", "normal RMS deg", "normal p99 deg", "rough_ao RMS", "rough_ao p99"];
        // the p99s in /255 are whole codes: 10 % of a small one is under a code, which would pin one CPU's ISPC kernel (numerics review F1), so they
        // also get one code
        let limit = |i: usize| if i == 1 || i == 5 { (r[i] * 1.1).max(r[i] + 1.0) } else { r[i] * 1.1 };
        (0..6)
            .filter(|&i| w[i] > limit(i) + 1e-9)
            .map(|i| format!("{name} at {size}: {} {:.2} > reference {:.2} x 1.1", what[i], w[i], r[i]))
            .collect()
    }

    fn report(res: &[(String, [f64; 6])]) {
        for (n, w) in res {
            println!(
                "TEST-231 {n}: BC7 RMS {:.2} p99 {:.1} /255; BC5 normal RMS {:.2} p99 {:.2} deg; BC5 rough_ao RMS {:.2} p99 {:.1} /255",
                w[0], w[1], w[2], w[3], w[4], w[5]
            );
        }
    }

    // spec: TEST-231
    // spec: BUILD-092
    #[test]
    fn a_pack_of_fixtures_is_pinned_and_packs_the_same_twice() {
        let lib = tmp("twice");
        let names = ["Grad", "Check", "Noise"];
        for (k, n) in names.iter().enumerate() {
            make_set(&lib, n, 64, k as u32, "CC0 1.0", None);
        }
        let res = decode_errors(&lib, &names, 64, &periods(&names), &lib.join("pack"));
        report(&res);
        let worse: Vec<String> = res.iter().flat_map(|(n, w)| worse_than_reference(n, 64, w)).collect();
        assert!(worse.is_empty(), "{}", worse.join("; "));
        let sets: Vec<String> = names.iter().map(|s| s.to_string()).collect();
        pack(&lib, &sets, 64, &periods(&names), &lib.join("pack2")).unwrap();
        for (f, _) in FILES {
            assert_eq!(
                std::fs::read(lib.join("pack").join(f)).unwrap(),
                std::fs::read(lib.join("pack2").join(f)).unwrap(),
                "{f} differs between two runs"
            );
        }
        let _ = std::fs::remove_dir_all(&lib);
    }

    // spec: TEST-231
    // spec: REND-090
    /// The bounds on the library's own sets (needs `SeriousPlanetData/library`; size from `PACK_SIZE`, default 128).
    #[test]
    #[ignore = "reads the local library (ADR 0139)"]
    fn the_library_sets_decode_within_the_bounds() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
        let lib = root.ancestors().map(|a| a.join("SeriousPlanetData")).find(|d| d.is_dir()).expect("a data root").join("library");
        let size: usize = std::env::var("PACK_SIZE").ok().and_then(|v| v.parse().ok()).unwrap_or(128);
        let periods = read_periods(&std::fs::read_to_string(root.join(PERIODS)).unwrap()).unwrap();
        let names = ["Rock030", "Gravel026", "Snow006", "Grass004", "Ground037"];
        let out = tmp("library");
        let res = decode_errors(&lib, &names, size, &periods, &out.join("pack"));
        report(&res);
        for (n, w) in &res {
            let worse = worse_than_reference(n, size, w);
            assert!(worse.is_empty(), "{}", worse.join("; "));
        }
        let _ = std::fs::remove_dir_all(&out);
    }
}
