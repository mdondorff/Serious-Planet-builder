//! REND-090: the ground's texture pack (BUILD-092, ADR 0140) as three `texture_2d_array`s and their sampler: binding 8 albedo + height
//! (BC7 sRGB), 9 the normal's direction (BC5), 12 roughness and L (BC5; AO out of g, owner 2026-12-11), 11 the sampler. On an adapter without
//! `TEXTURE_COMPRESSION_BC` the same pack is decoded at load (`bcdec_rs`) into `Rgba8UnormSrgb`, `Rg8Unorm` and `Rg8Unorm`; without a
//! pack the bindings hold one-layer 1 x 1 arrays and the material function stays off.
use std::path::Path;

/// One set of the pack, in layer order: what the material uniform's per-set region holds (REND-091).
#[derive(Clone, Debug, PartialEq)]
pub struct PackSet {
    pub name: String,
    pub period_m: f64,
    /// The period in 1/32 m, a multiple of 15 (M2's hex row spacing of 13/15 of a period is an integer).
    pub period_u: i32,
    /// No in-plane turn or rotation of the set's cells: its strata stay level.
    pub bedded: bool,
    pub mean_roughness: f64,
    pub mean_luminance: f64,
    /// The mean of g = L over mip 0.
    pub mean_g: f64,
    /// BUILD-092 v2: the mean displacement height in `[0, 1]` (REND-091 height blend).
    pub mean_height: f64,
    /// BUILD-092 v2: the 1 x 1 last mip's normal length `L` in `[0.01, 1.0]` (REND-091 far normaliser and `e5_far`).
    pub far_g: f64,
}

/// A loaded pack: its sets and the three block files' blocks (after their 32-byte headers).
pub struct GroundPack {
    pub size: u32,
    pub levels: u32,
    sets: Vec<PackSet>,
    blocks: [Vec<u8>; 3],
}

/// The block files and their format ids (BUILD-092's header word 2).
pub const FILES: [(&str, u32); 3] = [("albedo_height.bc", 7), ("normal.bc", 5), ("rough_ao.bc", 5)];

impl GroundPack {
    /// Read a pack folder: `pack.toml` and the three block files, each checked against its sha256 and size, and its header against the
    /// pack's size, layer and level counts.
    pub fn load(dir: &Path) -> Result<GroundPack, String> {
        let toml = std::fs::read_to_string(dir.join("pack.toml")).map_err(|e| format!("ground pack {}: pack.toml: {e}", dir.display()))?;
        let doc = parse_toml(&toml)?;
        let top =
            |k: &str| doc.top.iter().find(|(a, _)| a == k).map(|(_, v)| v.clone()).ok_or(format!("ground pack: pack.toml has no `{k}`"));
        let num = |s: String, k: &str| s.parse::<f64>().map_err(|_| format!("ground pack: pack.toml's `{k}` is not a number"));
        let ver = top("version")?;
        if ver != "2" {
            return Err(format!("ground pack: pack.toml's version is {ver}, expected 2 (repack with `cargo xtask pack-assets`)"));
        }
        let size = num(top("size")?, "size")? as u32;
        let levels = num(top("levels")?, "levels")? as u32;
        // numerics review F6: a texture this device can make (BC: a power of two of at least 4; at most the full chain)
        if !size.is_power_of_two() || size < 4 || levels == 0 || levels > size.trailing_zeros() + 1 {
            return Err(format!("ground pack: pack.toml's size {size} and levels {levels} are not a power of two of at least 4 with 1 to log2(size) + 1 levels"));
        }
        let mut sets = Vec::new();
        for s in &doc.sets {
            let get = |k: &str| s.iter().find(|(a, _)| a == k).map(|(_, v)| v.clone()).ok_or(format!("ground pack: a set has no `{k}`"));
            let period_m = num(get("period_m")?, "period_m")?;
            let period_u = num(get("period_u")?, "period_u")?;
            if period_u <= 0.0 || period_u != period_u.round() || period_u % 15.0 != 0.0 || period_u != period_m * 32.0 {
                return Err(format!("ground pack: a set's period_u {period_u} is not a positive multiple of 15 equal to period_m x 32"));
            }
            let bedded = match get("bedded")?.as_str() {
                "true" => true,
                "false" => false,
                other => return Err(format!("ground pack: a set's bedded is {other:?}, not true or false")),
            };
            let mean_height = num(get("mean_height")?, "mean_height")?;
            if !(0.0..=1.0).contains(&mean_height) {
                return Err(format!("ground pack: a set's mean_height {mean_height} is not in [0, 1]"));
            }
            let far_g = num(get("far_g")?, "far_g")?;
            if !(0.01..=1.0).contains(&far_g) {
                return Err(format!("ground pack: a set's far_g {far_g} is not in [0.01, 1.0]"));
            }
            sets.push(PackSet {
                name: get("name")?,
                period_m,
                period_u: period_u as i32,
                bedded,
                mean_roughness: num(get("mean_roughness")?, "mean_roughness")?,
                mean_luminance: num(get("mean_luminance")?, "mean_luminance")?,
                mean_g: num(get("mean_g")?, "mean_g")?,
                mean_height,
                far_g,
            });
        }
        if sets.is_empty() {
            return Err("ground pack: pack.toml names no set".into());
        }
        let mut blocks: [Vec<u8>; 3] = Default::default();
        for (i, (fname, format)) in FILES.iter().enumerate() {
            let entry = doc
                .files
                .iter()
                .find(|f| f.iter().any(|(a, v)| a == "name" && v == fname))
                .ok_or(format!("ground pack: pack.toml has no file {fname}"))?;
            let want = entry.iter().find(|(a, _)| a == "sha256").map(|(_, v)| v.as_str()).unwrap_or("");
            let data = std::fs::read(dir.join(fname)).map_err(|e| format!("ground pack: {fname}: {e}"))?;
            if sha256_hex(&data) != want {
                return Err(format!("ground pack: {fname} differs from pack.toml"));
            }
            let word = |k: usize| u32::from_le_bytes([data[4 * k], data[4 * k + 1], data[4 * k + 2], data[4 * k + 3]]);
            if data.len() < 32
                || &data[..4] != b"PBCK"
                || word(1) != 1
                || word(2) != *format
                || word(3) != size
                || word(4) != sets.len() as u32
                || word(5) != levels
            {
                return Err(format!("ground pack: {fname}'s header does not match pack.toml"));
            }
            let want_len: usize = (0..levels).map(|l| level_bytes(size, l)).sum::<usize>() * sets.len();
            if data.len() - 32 != want_len {
                return Err(format!("ground pack: {fname} holds {} block bytes, not {want_len}", data.len() - 32));
            }
            blocks[i] = data[32..].to_vec();
        }
        Ok(GroundPack { size, levels, sets, blocks })
    }

    /// The pack's sets in layer order.
    pub fn sets(&self) -> &[PackSet] {
        &self.sets
    }

    /// Level `l` of layer `layer` of block file `file` (0 albedo_height, 1 normal, 2 rough_ao): its BC blocks.
    pub fn level_blocks(&self, file: usize, layer: usize, l: u32) -> &[u8] {
        let per_layer: usize = (0..self.levels).map(|k| level_bytes(self.size, k)).sum();
        let start = layer * per_layer + (0..l).map(|k| level_bytes(self.size, k)).sum::<usize>();
        &self.blocks[file][start..start + level_bytes(self.size, l)]
    }
}

/// A level's block bytes: 16 bytes a 4 x 4 block, a level under 4 texels one block.
pub fn level_bytes(size: u32, l: u32) -> usize {
    let nb = ((size >> l).max(1) as usize).div_ceil(4);
    nb * nb * 16
}

struct PackToml {
    top: Vec<(String, String)>,
    sets: Vec<Vec<(String, String)>>,
    files: Vec<Vec<(String, String)>>,
}

/// The subset of TOML `pack.toml` uses: `key = value` lines (strings in double quotes), `[[set]]` and `[[file]]` tables.
fn parse_toml(text: &str) -> Result<PackToml, String> {
    let mut doc = PackToml { top: vec![], sets: vec![], files: vec![] };
    let mut cur: Option<(bool, Vec<(String, String)>)> = None;
    let flush = |doc: &mut PackToml, cur: &mut Option<(bool, Vec<(String, String)>)>| {
        if let Some((is_set, t)) = cur.take() {
            if is_set {
                doc.sets.push(t);
            } else {
                doc.files.push(t);
            }
        }
    };
    for (i, line) in text.lines().enumerate() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        if l == "[[set]]" || l == "[[file]]" {
            flush(&mut doc, &mut cur);
            cur = Some((l == "[[set]]", vec![]));
            continue;
        }
        let (k, v) = l.split_once('=').ok_or(format!("ground pack: pack.toml line {}: not `key = value`", i + 1))?;
        let v = v.trim().trim_matches('"').to_string();
        match &mut cur {
            Some((_, t)) => t.push((k.trim().to_string(), v)),
            None => doc.top.push((k.trim().to_string(), v)),
        }
    }
    flush(&mut doc, &mut cur);
    Ok(doc)
}

/// SHA-256 (FIPS 180-4), lower-case hex: the pack's pins (BUILD-092).
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be,
        0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa,
        0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85,
        0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3,
        0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f,
        0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut msg = data.to_vec();
    let bits = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for t in 0..16 {
            w[t] = u32::from_be_bytes([chunk[4 * t], chunk[4 * t + 1], chunk[4 * t + 2], chunk[4 * t + 3]]);
        }
        for t in 16..64 {
            let s0 = w[t - 15].rotate_right(7) ^ w[t - 15].rotate_right(18) ^ (w[t - 15] >> 3);
            let s1 = w[t - 2].rotate_right(17) ^ w[t - 2].rotate_right(19) ^ (w[t - 2] >> 10);
            w[t] = w[t - 16].wrapping_add(s0).wrapping_add(w[t - 7]).wrapping_add(s1);
        }
        let mut v = h;
        for t in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[t]).wrapping_add(w[t]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [t1.wrapping_add(t2), v[0], v[1], v[2], v[3].wrapping_add(t1), v[4], v[5], v[6]];
        }
        for (a, b) in h.iter_mut().zip(v) {
            *a = a.wrapping_add(b);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

/// The texture formats of the three arrays on this device: BC where the device has it, else the decoded fallback.
pub(crate) fn formats(bc: bool) -> [wgpu::TextureFormat; 3] {
    if bc {
        [wgpu::TextureFormat::Bc7RgbaUnormSrgb, wgpu::TextureFormat::Bc5RgUnorm, wgpu::TextureFormat::Bc5RgUnorm]
    } else {
        [wgpu::TextureFormat::Rgba8UnormSrgb, wgpu::TextureFormat::Rg8Unorm, wgpu::TextureFormat::Rg8Unorm]
    }
}

/// Decode one level's BC blocks into tightly packed texels (4 bytes for BC7, 2 for BC5), `s` x `s`.
pub fn decode_level(blocks: &[u8], format: u32, s: usize) -> Vec<u8> {
    let ch = if format == 7 { 4 } else { 2 };
    let m = s.max(4);
    let nb = m / 4;
    let mut full = vec![0u8; m * m * ch];
    for by in 0..nb {
        for bx in 0..nb {
            let blk = &blocks[(by * nb + bx) * 16..(by * nb + bx + 1) * 16];
            let dst = &mut full[(by * 4 * m + bx * 4) * ch..];
            if format == 7 {
                bcdec_rs::bc7(blk, dst, m * ch);
            } else {
                bcdec_rs::bc5(blk, dst, m * ch, false);
            }
        }
    }
    let mut out = Vec::with_capacity(s * s * ch);
    for y in 0..s {
        out.extend_from_slice(&full[y * m * ch..(y * m + s) * ch]);
    }
    out
}

/// The three array views for bind group 0 (REND-090): the pack on BC where the device has it, else decoded; one-layer 1 x 1 arrays
/// without a pack.
pub(crate) fn views(device: &wgpu::Device, queue: &wgpu::Queue, pack: Option<&GroundPack>) -> [wgpu::TextureView; 3] {
    views_with(device, queue, pack, device.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC), false)
}

/// [`views`] on a chosen path: `bc` true needs `TEXTURE_COMPRESSION_BC` (the probe builds both paths on one device); `raw` views the albedo array
/// without its sRGB decode (the probe compares the block decode alone, numerics review F4).
pub(crate) fn views_with(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pack: Option<&GroundPack>,
    bc: bool,
    raw: bool,
) -> [wgpu::TextureView; 3] {
    let mut v: Vec<wgpu::TextureView> = arrays_with(device, queue, pack, bc, raw).into_iter().map(|(_, view)| view).collect();
    [v.remove(0), v.remove(0), v.remove(0)]
}

/// The three arrays and their views (REND-090).
fn arrays_with(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pack: Option<&GroundPack>,
    bc: bool,
    raw: bool,
) -> Vec<(wgpu::Texture, wgpu::TextureView)> {
    let fmts = formats(bc);
    let mut out: Vec<(wgpu::Texture, wgpu::TextureView)> = Vec::new();
    for (i, fmt) in fmts.iter().enumerate() {
        let (size, layers, levels) = match pack {
            Some(p) => (p.size, p.sets.len() as u32, p.levels),
            None => (1, 1, 1),
        };
        // a 1 x 1 BC texture cannot exist (blocks are 4 x 4): the dummy takes the fallback's format, which the BGL accepts as the same
        // sample type (float, filterable)
        let fmt = if pack.is_none() { formats(false)[i] } else { *fmt };
        let raw_fmt = fmt.remove_srgb_suffix();
        let raw = raw && raw_fmt != fmt;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(["ground-albedo-height", "ground-normal", "ground-rough-ao"][i]),
            size: wgpu::Extent3d { width: size, height: size, depth_or_array_layers: layers },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: fmt,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: if raw { std::slice::from_ref(&raw_fmt) } else { &[] },
        });
        if let Some(p) = pack {
            let format_id = FILES[i].1;
            for layer in 0..layers {
                for l in 0..levels {
                    let blocks = p.level_blocks(i, layer as usize, l);
                    let s = (size >> l).max(1);
                    let origin = wgpu::TexelCopyTextureInfo {
                        texture: &tex,
                        mip_level: l,
                        origin: wgpu::Origin3d { x: 0, y: 0, z: layer },
                        aspect: wgpu::TextureAspect::All,
                    };
                    if bc {
                        let nb = s.div_ceil(4);
                        queue.write_texture(
                            origin,
                            blocks,
                            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(16 * nb), rows_per_image: Some(nb) },
                            wgpu::Extent3d { width: 4 * nb, height: 4 * nb, depth_or_array_layers: 1 },
                        );
                    } else {
                        let texels = decode_level(blocks, format_id, s as usize);
                        let ch = if format_id == 7 { 4 } else { 2 };
                        queue.write_texture(
                            origin,
                            &texels,
                            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(ch * s), rows_per_image: Some(s) },
                            wgpu::Extent3d { width: s, height: s, depth_or_array_layers: 1 },
                        );
                    }
                }
            }
        }
        let view = tex.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            format: raw.then_some(raw_fmt),
            ..Default::default()
        });
        out.push((tex, view));
    }
    out
}

/// One bound array as the device made it (REND-090's layout scenario): its format's name, size, layers and levels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArrayLayout {
    pub format: String,
    pub size: u32,
    pub layers: u32,
    pub levels: u32,
}

/// The three arrays the terrain binds for `pack` on this device (BC where it has it), as made: albedo_height, normal, rough_ao.
pub fn layout(ctx: &crate::GpuContext, pack: Option<&GroundPack>) -> Vec<ArrayLayout> {
    let bc = ctx.device.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC);
    arrays_with(&ctx.device, &ctx.queue, pack, bc, false)
        .iter()
        .map(|(t, _)| ArrayLayout {
            format: format!("{:?}", t.format()),
            size: t.width(),
            layers: t.depth_or_array_layers(),
            levels: t.mip_level_count(),
        })
        .collect()
}

/// The pack layer of each material's set (LOOK-016), by name: none for a material without a set; a set the pack does not hold is refused naming it.
pub fn resolve_sets(pack: &GroundPack, names: &[Option<&str>]) -> Result<Vec<Option<u32>>, String> {
    names
        .iter()
        .map(|n| match n {
            None => Ok(None),
            Some(name) => pack.sets.iter().position(|s| s.name == *name).map(|i| Some(i as u32)).ok_or_else(|| {
                format!(
                    "look: the set {name:?} is not in the bound ground pack (its sets: {})",
                    pack.sets.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(", ")
                )
            }),
        })
        .collect()
}

/// The ground textures as bind group 0 holds them (REND-090): the three array views and the sampler.
/// Crate-private (ADR 0004): it holds wgpu types.
pub(crate) struct GroundTex {
    pub(crate) views: [wgpu::TextureView; 3],
    pub(crate) sampler: wgpu::Sampler,
    /// REND-091: the bound pack's size and sets (layer order), none with the 1 x 1 dummies.
    pub(crate) pack: Option<(u32, Vec<PackSet>)>,
}

impl GroundTex {
    pub(crate) fn new(device: &wgpu::Device, queue: &wgpu::Queue, pack: Option<&GroundPack>) -> GroundTex {
        GroundTex { views: views(device, queue, pack), sampler: sampler(device), pack: pack.map(|p| (p.size, p.sets().to_vec())) }
    }
}

/// Binding 11: filtering, repeat in u and v, trilinear, no anisotropy (REND-090).
pub(crate) fn sampler(device: &wgpu::Device) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("ground-material-sampler"),
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        address_mode_w: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    })
}

/// TEST-231's tier-C probe: what the GPU reads from the pack on the BC path against the decoded fallback, through a compute entry
/// (`textureLoad`) over every layer at the first, a middle and the last level. On an adapter without BC only the fallback is built.
#[derive(Clone, Debug)]
pub struct PackProbe {
    /// Whether the adapter has `TEXTURE_COMPRESSION_BC` (both paths compared).
    pub bc: bool,
    /// The largest difference of a texel's channel between the two paths, per block file (albedo_height, normal, rough_ao), in [0, 1].
    pub max_diff: [f32; 3],
    /// The texels compared per block file.
    pub texels: [usize; 3],
}

const PROBE_WGSL: &str = r#"
struct P { layer: i32, level: i32, size: u32, pad: u32 };
@group(0) @binding(0) var ta: texture_2d_array<f32>;
@group(0) @binding(1) var tb: texture_2d_array<f32>;
@group(0) @binding(2) var<storage, read_write> outv: array<vec4<f32>>;
@group(0) @binding(3) var<uniform> p: P;
@compute @workgroup_size(8, 8)
fn probe_ground_pack(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= p.size || id.y >= p.size) {
        return;
    }
    let i = (id.y * p.size + id.x) * 2u;
    outv[i] = textureLoad(ta, vec2<i32>(id.xy), p.layer, p.level);
    outv[i + 1u] = textureLoad(tb, vec2<i32>(id.xy), p.layer, p.level);
}
"#;

pub fn probe_pack(ctx: &crate::GpuContext, pack: &GroundPack) -> PackProbe {
    let device = &ctx.device;
    let bc = device.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC);
    let fallback = views_with(device, &ctx.queue, Some(pack), false, true);
    let primary = views_with(device, &ctx.queue, Some(pack), bc, true);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("ground-pack-probe"),
        source: wgpu::ShaderSource::Wgsl(PROBE_WGSL.into()),
    });
    let tex_entry = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2Array,
            multisampled: false,
        },
        count: None,
    };
    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("ground-pack-probe"),
        entries: &[
            tex_entry(0),
            tex_entry(1),
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            },
        ],
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("ground-pack-probe"),
        bind_group_layouts: &[Some(&bgl)],
        immediate_size: 0,
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("ground-pack-probe"),
        layout: Some(&layout),
        module: &module,
        entry_point: Some("probe_ground_pack"),
        compilation_options: Default::default(),
        cache: None,
    });
    let mut out = PackProbe { bc, max_diff: [0.0; 3], texels: [0; 3] };
    let n_max = pack.size as u64;
    let storage = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ground-pack-probe-out"),
        size: n_max * n_max * 32,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let uniform = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ground-pack-probe-p"),
        size: 16,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let levels = [0, pack.levels / 2, pack.levels - 1];
    for f in 0..3 {
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ground-pack-probe"),
            layout: &bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&primary[f]) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&fallback[f]) },
                wgpu::BindGroupEntry { binding: 2, resource: storage.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: uniform.as_entire_binding() },
            ],
        });
        for layer in 0..pack.sets.len() as i32 {
            for &l in &levels {
                let s = (pack.size >> l).max(1);
                let words: [u32; 4] = [layer as u32, l, s, 0];
                ctx.queue.write_buffer(&uniform, 0, &words.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<u8>>());
                let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("ground-pack-probe") });
                {
                    let mut pass =
                        enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("ground-pack-probe"), timestamp_writes: None });
                    pass.set_pipeline(&pipeline);
                    pass.set_bind_group(0, &bind, &[]);
                    pass.dispatch_workgroups(s.div_ceil(8), s.div_ceil(8), 1);
                }
                ctx.queue.submit([enc.finish()]);
                let bytes = crate::lit::read_buffer_bytes(ctx, &storage, u64::from(s) * u64::from(s) * 32);
                let v: Vec<f32> = bytes.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect();
                for t in 0..(s * s) as usize {
                    for c in 0..4 {
                        out.max_diff[f] = out.max_diff[f].max((v[t * 8 + c] - v[t * 8 + 4 + c]).abs());
                    }
                }
                out.texels[f] += (s * s) as usize;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // spec: REND-090
    #[test]
    fn sha256_gives_the_fips_answers() {
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(sha256_hex(&[b'a'; 1_000]), "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3");
    }

    // spec: REND-090
    // spec: BUILD-092
    // spec: TEST-231
    #[test]
    fn the_ci_pack_loads_and_refuses_a_changed_byte() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/assets/ground-pack");
        let pack = GroundPack::load(&dir).expect("the CI pack loads");
        let total: u64 = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().metadata().unwrap().len()).sum();
        assert!(total < 1 << 20, "the CI pack is {total} bytes, not under 1 MB (ADR 0139)");
        let names: Vec<&str> = pack.sets().iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Rock030", "Gravel026", "Snow006", "Grass004", "Ground037"]);
        assert_eq!((pack.size, pack.levels), (128, 8));
        let pu: Vec<(i32, bool)> = pack.sets().iter().map(|s| (s.period_u, s.bedded)).collect();
        assert_eq!(pu, [(90, true), (60, false), (90, false), (45, false), (60, false)]);
        for s in pack.sets() {
            assert!(
                s.period_m > 0.0
                    && [s.mean_roughness, s.mean_luminance, s.mean_g, s.mean_height].iter().all(|v| (0.0..=1.0).contains(v))
                    && (0.01..=1.0).contains(&s.far_g),
                "{s:?}"
            );
        }
        assert_eq!(pack.level_blocks(1, 4, 7).len(), 16);
        let tmp = std::env::temp_dir().join(format!("planet-groundpack-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        for e in std::fs::read_dir(&dir).unwrap() {
            let e = e.unwrap();
            std::fs::copy(e.path(), tmp.join(e.file_name())).unwrap();
        }
        let f = tmp.join("normal.bc");
        let mut b = std::fs::read(&f).unwrap();
        b[100] ^= 1;
        std::fs::write(&f, &b).unwrap();
        let err = GroundPack::load(&tmp).err().expect("a changed byte is refused");
        assert!(err.contains("normal.bc differs from pack.toml"), "{err}");
        // LOOK-016: a set name resolves to its layer; one the pack lacks is refused naming it
        assert_eq!(resolve_sets(&pack, &[Some("Snow006"), None, Some("Rock030")]).unwrap(), [Some(2), None, Some(0)]);
        let e = resolve_sets(&pack, &[Some("Marble001")]).unwrap_err();
        assert!(e.contains("\"Marble001\" is not in the bound ground pack"), "{e}");
        // numerics review F6: a size or level count no texture can have is refused before any GPU call
        std::fs::write(&f, std::fs::read(dir.join("normal.bc")).unwrap()).unwrap();
        let toml = std::fs::read_to_string(dir.join("pack.toml")).unwrap();
        for (from, to) in [("levels = 8", "levels = 9"), ("size = 128", "size = 96")] {
            std::fs::write(tmp.join("pack.toml"), toml.replacen(from, to, 1)).unwrap();
            let err = GroundPack::load(&tmp).err().expect("refused");
            assert!(err.contains("not a power of two of at least 4 with 1 to log2(size) + 1 levels"), "{to}: {err}");
        }
        // BUILD-092 v2: version 1 is refused naming pack-assets; out-of-range mean_height and far_g are refused
        std::fs::write(tmp.join("pack.toml"), toml.replacen("version = 2", "version = 1", 1)).unwrap();
        let err = GroundPack::load(&tmp).err().expect("version 1 refused");
        assert!(err.contains("pack-assets"), "{err}");
        let bad_h =
            toml.lines().map(|l| if l.starts_with("mean_height =") { "mean_height = 1.5" } else { l }).collect::<Vec<_>>().join("\n");
        std::fs::write(tmp.join("pack.toml"), bad_h).unwrap();
        assert!(GroundPack::load(&tmp).err().expect("bad mean_height refused").contains("mean_height"));
        let bad_fg = toml.lines().map(|l| if l.starts_with("far_g =") { "far_g = 0.0" } else { l }).collect::<Vec<_>>().join("\n");
        std::fs::write(tmp.join("pack.toml"), bad_fg).unwrap();
        assert!(GroundPack::load(&tmp).err().expect("bad far_g refused").contains("far_g"));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // spec: REND-090
    #[test]
    fn the_level_sizes_pad_small_levels_to_one_block() {
        assert_eq!(level_bytes(16, 0), 256);
        assert_eq!(level_bytes(16, 2), 16);
        assert_eq!(level_bytes(16, 4), 16);
        assert_eq!(formats(false)[0], wgpu::TextureFormat::Rgba8UnormSrgb);
    }
}
