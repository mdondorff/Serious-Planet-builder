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
        let alb = mips(n, col.iter().map(|c| [lin(c[0]), lin(c[1]), lin(c[2]), 1.0]).collect());
        let nr = mips(
            n,
            (0..n * n)
                .map(|k| {
                    let v = [2.0 * nor[k][0] - 1.0, 2.0 * nor[k][1] - 1.0, 2.0 * nor[k][2] - 1.0];
                    // the source's own length is kept (the twin's rule)
                    [v[0], v[1], v[2], rou[k][0]]
                })
                .collect(),
        );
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
