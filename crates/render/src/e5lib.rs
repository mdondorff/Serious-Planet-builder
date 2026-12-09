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
    let albedo = array_texture(device, queue, "e5-albedo", wgpu::TextureFormat::Rgba8UnormSrgb, size as u32, &alb_layers);
    let nr = array_texture(device, queue, "e5-nr", wgpu::TextureFormat::Rgba8Unorm, size as u32, &nr_layers);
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
