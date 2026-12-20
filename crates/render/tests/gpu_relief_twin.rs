// spec: GEN-235, TEST-244
//! Tier C: WGSL compute oracle twin of the compiled `ReliefPlan` (ADR 0144 point 9).
//! Runs on the software adapter (WARP / llvmpipe, or hardware when `PLANET_ADAPTER=hardware`),
//! verifies that the GPU plan buffer matches the CPU's compiled plan bytes by SHA-256, and
//! compares `R` (<= 1 mm) and every recipe's share (<= 1e-5) against `LocalRelief::relief` over
//! one mixed noise + stamp plan at blend powers 1 and 3 across 10^5 random interior points,
//! all 12 cube edges (within 2 layer cells), all 8 cube corners, and far-from-origin face points.

use std::sync::Arc;

use planet_core::cube::{direction_to_face, face_to_direction, TangentWarp};
use planet_core::hash::SplitMix64;
use planet_core::{Face, Vec3};
use planet_generators::local_relief::noise::{self, hash3, rotation};
use planet_generators::local_relief::plan::{CompiledMethod, MAX_RECIPES};
use planet_generators::local_relief::sha256::sha256;
use planet_generators::local_relief::stamps::{self, ExParams, StampPack, HEX_TURN_DEG};
use planet_generators::local_relief::{LocalRelief, PointIn};
use planet_world_def::relief::{Basis, Method, NoiseTerms, Recipe, ReliefTable, StampTerms};

const TWIN_WGSL: &str = include_str!("relief_twin.wgsl");
const EARTH_R_M: f64 = 6_371_000.0;
const LAYER_CELLS: f64 = 65_536.0;
const EDGE_BLEND_CELLS: f64 = 2.0;
const MAX_FAMILIES_PER_PACK: usize = 16;
const BATCH_POINTS: usize = 16_384;
const SQRT3_HALF: f64 = 0.866_025_403_784_438_6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Region {
    Interior,
    Edge,
    Corner,
    Far,
}

impl Region {
    const ALL: [Region; 4] = [Region::Interior, Region::Edge, Region::Corner, Region::Far];

    fn name(self) -> &'static str {
        match self {
            Region::Interior => "interior",
            Region::Edge => "edge",
            Region::Corner => "corner",
            Region::Far => "far",
        }
    }
}

fn push_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_i32(buf: &mut Vec<u8>, v: i32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_f32(buf: &mut Vec<u8>, v: f32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn mat_mul_f64(m: &[f64; 9], v: [f64; 3]) -> [f64; 3] {
    [m[0] * v[0] + m[1] * v[1] + m[2] * v[2], m[3] * v[0] + m[4] * v[1] + m[5] * v[2], m[6] * v[0] + m[7] * v[1] + m[8] * v[2]]
}

fn split_anchor_f32(q: [f64; 3]) -> ([i32; 3], [f32; 3]) {
    let mut cell = [0i32; 3];
    let mut frac = [0.0f32; 3];
    for a in 0..3 {
        let fl = libm::floor(q[a]);
        let mut ci = fl as i64;
        let mut fr = (q[a] - fl) as f32;
        if fr >= 1.0 {
            ci += 1;
            fr = 0.0;
        }
        cell[a] = i32::try_from(ci).expect("break-up/noise cell anchor fits in i32");
        frac[a] = fr;
    }
    (cell, frac)
}

fn face_coords(face: Face, dir: Vec3) -> Option<(f64, f64)> {
    let w = dir.dot(face.normal());
    if w <= 1e-12 {
        return None;
    }
    let u = dir.dot(face.u_axis()) / w;
    let v = dir.dot(face.v_axis()) / w;
    Some((libm::atan(u) / core::f64::consts::FRAC_PI_4, libm::atan(v) / core::f64::consts::FRAC_PI_4))
}

fn face_weights(dir: Vec3, cells: f64) -> ([(Face, f64); 3], usize) {
    let (face, s, t) = direction_to_face(&TangentWarp, dir);
    let (x, y) = ((s + 1.0) * 0.5 * cells, (t + 1.0) * 0.5 * cells);
    let beyond = 1.0 + 2.0 / cells;
    let neighbour = |so: f64, to: f64| direction_to_face(&TangentWarp, face_to_direction(&TangentWarp, face, so, to)).0;
    let q = |dist: f64| {
        let u = (dist / EDGE_BLEND_CELLS).min(1.0);
        1.0 - u * u * (3.0 - 2.0 * u)
    };
    let mut out = [(face, 1.0), (face, 0.0), (face, 0.0)];
    let mut n = 1usize;
    let (dx, dy) = (x.min(cells - x), y.min(cells - y));
    if dx < EDGE_BLEND_CELLS {
        out[n] = (neighbour(if x < cells - x { -beyond } else { beyond }, t), q(dx));
        n += 1;
    }
    if dy < EDGE_BLEND_CELLS {
        out[n] = (neighbour(s, if y < cells - y { -beyond } else { beyond }), q(dy));
        n += 1;
    }
    let total: f64 = out[..n].iter().map(|f| f.1).sum();
    for f in out[..n].iter_mut() {
        f.1 /= total;
    }
    (out, n)
}

/// Deterministic unit fall vector per hex vertex (matches CPU and GPU identically).
fn vertex_fall(face: u8, _cell_m: f64, vi: i64, vj: i64) -> [f64; 2] {
    let h = hash3(vi, vj, i64::from(face), 0xfa11_0001);
    let ang = noise::unit(h) * core::f64::consts::TAU;
    [libm::cos(ang), libm::sin(ang)]
}

fn build_test_pack() -> Arc<StampPack> {
    let rock_p = ExParams { steps: 12, ..ExParams::of(0) };
    let meadow_p = ExParams { steps: 10, ..ExParams::of(1) };
    let rock: Vec<_> = (0..3).map(|k| stamps::make_exemplar_with(14, 0, k, &rock_p, 64)).collect();
    let meadow: Vec<_> = (0..3).map(|k| stamps::make_exemplar_with(14, 1, k, &meadow_p, 64)).collect();
    Arc::new(StampPack::new(vec![("rock".to_string(), 2.0, rock), ("meadow".to_string(), 2.0, meadow)]).expect("test stamp pack"))
}

fn build_mixed_table(blend_power: u32) -> ReliefTable {
    ReliefTable {
        blend_power,
        recipes: vec![
            Recipe {
                name: "rock_perlin".into(),
                method: Method::Noise(NoiseTerms {
                    basis: Basis::Perlin,
                    wavelength_m: 64.0,
                    min_wavelength_m: 14.0,
                    lacunarity: 1.93,
                    gain: 0.55,
                    damping: 3.0,
                    warp_m: 18.0,
                    warp_wavelength_m: 140.0,
                    gully_m: 2.2,
                    gully_wavelength_m: 44.0,
                    gully_octaves: 2,
                    gully_slope_deg: [8.0, 30.0],
                }),
                fallback: false,
                when: vec![("slope_deg", [18.0, 32.0, 90.0, 91.0]), ("curvature", [-1.0, -1.0, 0.002, 0.006])],
                when_breakup: Vec::new(),
                response_slope_deg: Some([15.0, 42.0, 90.0, 91.0]),
                response_height_over_sea_m: None,
                response_slope_breakup: 0.0,
                response_height_breakup: 0.0,
                slope_floor: 0.5,
                amplitude_m: 3.0,
                slope_max_deg: 90.0,
            },
            Recipe {
                name: "rock_stamps".into(),
                method: Method::Stamps(StampTerms { stamp: "rock".into(), cell_m: 40.0, texel_m: 2.0 }),
                fallback: false,
                when: vec![("slope_deg", [14.0, 26.0, 50.0, 65.0]), ("hardness", [0.0, 0.3, 2.0, 3.0])],
                when_breakup: Vec::new(),
                response_slope_deg: Some([12.0, 35.0, 90.0, 91.0]),
                response_height_over_sea_m: Some([0.0, 150.0, 9000.0, 10000.0]),
                response_slope_breakup: 0.0,
                response_height_breakup: 0.0,
                slope_floor: 0.4,
                amplitude_m: 2.4,
                slope_max_deg: 90.0,
            },
            Recipe {
                name: "scree_billow".into(),
                method: Method::Noise(NoiseTerms {
                    basis: Basis::Billow,
                    wavelength_m: 56.0,
                    min_wavelength_m: 16.0,
                    lacunarity: 1.9,
                    gain: 0.5,
                    damping: 1.8,
                    warp_m: 12.0,
                    warp_wavelength_m: 110.0,
                    gully_m: 1.4,
                    gully_wavelength_m: 38.0,
                    gully_octaves: 1,
                    gully_slope_deg: [6.0, 24.0],
                }),
                fallback: false,
                when: vec![("slope_deg", [8.0, 18.0, 34.0, 46.0])],
                when_breakup: Vec::new(),
                response_slope_deg: Some([5.0, 25.0, 90.0, 91.0]),
                response_height_over_sea_m: None,
                response_slope_breakup: 0.0,
                response_height_breakup: 0.0,
                slope_floor: 0.6,
                amplitude_m: 1.7,
                slope_max_deg: 90.0,
            },
            Recipe {
                name: "ridge_crags".into(),
                method: Method::Noise(NoiseTerms {
                    basis: Basis::Ridged,
                    wavelength_m: 72.0,
                    min_wavelength_m: 18.0,
                    lacunarity: 2.0,
                    gain: 0.5,
                    damping: 2.2,
                    warp_m: 15.0,
                    warp_wavelength_m: 120.0,
                    gully_m: 0.0,
                    gully_wavelength_m: 48.0,
                    gully_octaves: 1,
                    gully_slope_deg: [8.0, 28.0],
                }),
                fallback: false,
                when: vec![("slope_deg", [25.0, 40.0, 90.0, 91.0]), ("curvature", [0.0005, 0.003, 1.0, 2.0])],
                when_breakup: Vec::new(),
                response_slope_deg: None,
                response_height_over_sea_m: Some([200.0, 600.0, 9000.0, 10000.0]),
                response_slope_breakup: 0.0,
                response_height_breakup: 0.0,
                slope_floor: 0.3,
                amplitude_m: 2.2,
                slope_max_deg: 90.0,
            },
            Recipe {
                name: "meadow_stamps".into(),
                method: Method::Stamps(StampTerms { stamp: "meadow".into(), cell_m: 36.0, texel_m: 2.0 }),
                fallback: true,
                when: Vec::new(),
                when_breakup: Vec::new(),
                response_slope_deg: Some([-1.0, 12.0, 90.0, 91.0]),
                response_height_over_sea_m: None,
                response_slope_breakup: 0.0,
                response_height_breakup: 0.0,
                slope_floor: 0.7,
                amplitude_m: 0.9,
                slope_max_deg: 90.0,
            },
        ],
    }
}

fn make_point_in(dir: Vec3, rng: &mut SplitMix64) -> PointIn {
    let d_unit = dir.normalized();
    let p = [d_unit.x * EARTH_R_M, d_unit.y * EARTH_R_M, d_unit.z * EARTH_R_M];

    // Build a random tangent gradient matching a broad range of slopes (0..55 deg).
    let slope_deg = rng.next_f64() * 55.0;
    let tan_s = libm::tan(slope_deg.to_radians());
    let raw = Vec3::new(rng.next_f64() * 2.0 - 1.0, rng.next_f64() * 2.0 - 1.0, rng.next_f64() * 2.0 - 1.0);
    let mut tang = raw - d_unit * raw.dot(d_unit);
    let tl = tang.length();
    if tl < 1e-6 {
        let alt = if d_unit.x.abs() < 0.9 { Vec3::new(1.0, 0.0, 0.0) } else { Vec3::new(0.0, 1.0, 0.0) };
        tang = alt - d_unit * alt.dot(d_unit);
    }
    let tang = tang.normalized() * tan_s;
    let curvature = (rng.next_f64() * 2.0 - 1.0) * 0.008;
    let height_over_sea_m = 5.0 + rng.next_f64() * 3000.0;

    let mut lattice = [0.0; MAX_RECIPES];
    for slot in lattice.iter_mut().take(5) {
        *slot = 0.25 + rng.next_f64() * 0.75;
    }
    lattice[4] = 1.0; // fallback node product

    let (faces_w, nfaces) = face_weights(d_unit, LAYER_CELLS);
    let k = EARTH_R_M * core::f64::consts::FRAC_PI_4;
    let turn = HEX_TURN_DEG.to_radians();
    let (cs, sn) = (libm::cos(turn), libm::sin(turn));
    let mut faces = [(0u8, [0.0; 2], 0.0); 3];
    for (m, &(face, w)) in faces_w[..nfaces].iter().enumerate() {
        let (s, t) = face_coords(face, d_unit).expect("cross-fade face in front");
        let (px, py) = (s * k, t * k);
        faces[m] = (face.0, [px * cs - py * sn, px * sn + py * cs], w);
    }

    let breakup = planet_generators::surface_material::breakup(d_unit, EARTH_R_M);

    PointIn {
        p,
        d: [d_unit.x, d_unit.y, d_unit.z],
        grad: [tang.x, tang.y, tang.z],
        slope_deg,
        curvature,
        height_over_sea_m,
        breakup,
        lattice,
        faces,
        nfaces,
    }
}

fn generate_test_points() -> Vec<(Region, PointIn)> {
    let mut rng = SplitMix64(0x2440_cafe);
    let mut out = Vec::with_capacity(106_144);
    let cell_st = 2.0 / LAYER_CELLS;

    // 1. 10^5 random interior points across all 6 faces.
    for _ in 0..100_000 {
        let f = Face((rng.next_u64() % 6) as u8);
        let s = (rng.next_f64() * 2.0 - 1.0) * 0.99;
        let t = (rng.next_f64() * 2.0 - 1.0) * 0.99;
        let dir = face_to_direction(&TangentWarp, f, s, t);
        out.push((Region::Interior, make_point_in(dir, &mut rng)));
    }

    // 2. Points within 2 layer cells of all 12 cube edges (256 per edge = 3,072).
    let mut edge_pts = 0usize;
    for axis_fixed_a in 0..3usize {
        for axis_fixed_b in (axis_fixed_a + 1)..3usize {
            let axis_free = 3 - axis_fixed_a - axis_fixed_b;
            for &sa in &[-1.0f64, 1.0] {
                for &sb in &[-1.0f64, 1.0] {
                    for _ in 0..256 {
                        let free_v = (rng.next_f64() * 2.0 - 1.0) * 0.96;
                        // Nudge slightly inside one face within (0.05..1.90) layer cells of the edge.
                        let eps = (0.05 + rng.next_f64() * 1.85) * cell_st;
                        let mut c = [0.0f64; 3];
                        c[axis_fixed_a] = sa;
                        c[axis_fixed_b] = sb * (1.0 - eps);
                        c[axis_free] = free_v;
                        let dir = Vec3::new(c[0], c[1], c[2]).normalized();
                        let pt = make_point_in(dir, &mut rng);
                        assert!(pt.nfaces >= 2, "edge point must sit inside 2-cell cross-fade band (nfaces={})", pt.nfaces);
                        out.push((Region::Edge, pt));
                        edge_pts += 1;
                    }
                }
            }
        }
    }
    assert_eq!(edge_pts, 12 * 256);

    // 3. Points within 2 layer cells of all 8 cube corners (128 per corner = 1,024).
    let mut corner_pts = 0usize;
    for &sx in &[-1.0f64, 1.0] {
        for &sy in &[-1.0f64, 1.0] {
            for &sz in &[-1.0f64, 1.0] {
                for _ in 0..128 {
                    let e1 = (0.05 + rng.next_f64() * 1.65) * cell_st;
                    let e2 = (0.05 + rng.next_f64() * 1.65) * cell_st;
                    let dir = Vec3::new(sx, sy * (1.0 - e1), sz * (1.0 - e2)).normalized();
                    let pt = make_point_in(dir, &mut rng);
                    assert_eq!(pt.nfaces, 3, "corner point must sit inside 3-face corner cross-fade band");
                    out.push((Region::Corner, pt));
                    corner_pts += 1;
                }
            }
        }
    }
    assert_eq!(corner_pts, 8 * 128);

    // 4. Far-from-origin face points on Earth radius (|s|, |t| near 0.99 -> |plane| ~ 5e6 m, CON-11).
    for k in 0..2048usize {
        let f = Face((k % 6) as u8);
        let sign_s = if rng.next_u64() & 1 == 0 { 1.0 } else { -1.0 };
        let sign_t = if rng.next_u64() & 1 == 0 { 1.0 } else { -1.0 };
        let s = sign_s * (0.95 + rng.next_f64() * 0.049);
        let t = sign_t * (0.95 + rng.next_f64() * 0.049);
        let dir = face_to_direction(&TangentWarp, f, s, t);
        let pt = make_point_in(dir, &mut rng);
        let plane = pt.faces[0].1;
        assert!(libm::hypot(plane[0], plane[1]) > 4.0e6, "far point must sit > 4e6 m from face origin");
        out.push((Region::Far, pt));
    }

    out
}

struct GpuTwin {
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter_label: String,
    pipeline: wgpu::ComputePipeline,
    bgl: wgpu::BindGroupLayout,
    rot_buf: wgpu::Buffer,
}

impl GpuTwin {
    fn new() -> Self {
        let use_hw = matches!(std::env::var("PLANET_ADAPTER").as_deref(), Ok("hardware") | Ok("high-performance"));
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: if use_hw { wgpu::PowerPreference::HighPerformance } else { wgpu::PowerPreference::None },
            force_fallback_adapter: !use_hw,
            compatible_surface: None,
            apply_limit_buckets: false,
        }))
        .expect("wgpu adapter for GEN-235 oracle twin");
        let info = adapter.get_info();
        let adapter_label = format!("{:?} {} ({:?})", info.backend, info.name, info.device_type);
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { label: Some("relief-twin-oracle"), ..Default::default() }))
                .expect("wgpu device for GEN-235 oracle twin");

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("relief_twin.wgsl"),
            source: wgpu::ShaderSource::Wgsl(TWIN_WGSL.into()),
        });

        let ro_storage = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let uniform = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let rw_storage = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: false },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("relief-twin-bgl"),
            entries: &[
                ro_storage(0), // plan_words
                uniform(1),    // rotations
                ro_storage(2), // pack_meta
                ro_storage(3), // pack_texels
                ro_storage(4), // points
                ro_storage(5), // noise_anchors
                ro_storage(6), // stamp_anchors
                uniform(7),    // params
                rw_storage(8), // out_buf
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("relief-twin-pl"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("relief-twin-pipe"),
            layout: Some(&pl),
            module: &shader,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });

        // Upload the 32 fixed 3x3 rotation matrices (96 vec4<f32>).
        let mut rot_bytes = Vec::with_capacity(32 * 3 * 16);
        for k in 0..32 {
            let m = rotation(k);
            for r in 0..3 {
                push_f32(&mut rot_bytes, m[r * 3] as f32);
                push_f32(&mut rot_bytes, m[r * 3 + 1] as f32);
                push_f32(&mut rot_bytes, m[r * 3 + 2] as f32);
                push_f32(&mut rot_bytes, 0.0);
            }
        }
        let rot_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("relief-twin-rotations"),
            size: rot_bytes.len() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&rot_buf, 0, &rot_bytes);

        Self { device, queue, adapter_label, pipeline, bgl, rot_buf }
    }

    fn read_buffer(&self, src: &wgpu::Buffer, size: u64) -> Vec<u8> {
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("relief-twin-readback"),
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("readback") });
        enc.copy_buffer_to_buffer(src, 0, &staging, 0, size);
        self.queue.submit(Some(enc.finish()));
        let slice = staging.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        rx.recv().expect("map_async channel").expect("map_async ok");
        let data = slice.get_mapped_range().expect("mapped range").to_vec();
        staging.unmap();
        data
    }

    fn eval_plan(&self, lr: &LocalRelief, packs: &[Arc<StampPack>], pts: &[(Region, PointIn)]) -> Vec<(f32, [f32; MAX_RECIPES])> {
        let plan = lr.plan();
        let plan_bytes = plan.bytes();
        let cpu_plan_hash = sha256(&plan_bytes);

        // Upload the exact compiled plan bytes and assert readback SHA-256 matches CPU (TEST-244).
        let plan_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("relief-twin-plan"),
            size: plan_bytes.len() as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&plan_buf, 0, &plan_bytes);
        let gpu_plan_bytes = self.read_buffer(&plan_buf, plan_bytes.len() as u64);
        let gpu_plan_hash = sha256(&gpu_plan_bytes);
        assert_eq!(gpu_plan_hash, cpu_plan_hash, "GPU plan buffer SHA-256 must equal CPU compiled plan bytes (TEST-244)");

        // Pack exemplar metadata + flat texels.
        let mut meta_bytes = Vec::new();
        let mut texel_bytes = Vec::new();
        let mut texel_cursor = 0u32;
        for pack in packs {
            assert!(pack.families().len() <= MAX_FAMILIES_PER_PACK);
            for f_idx in 0..MAX_FAMILIES_PER_PACK {
                if let Some(fam) = pack.families().get(f_idx) {
                    let ex_n = fam.exemplars[0].n;
                    for e in &fam.exemplars {
                        assert_eq!(e.n, ex_n, "all exemplars in a family share one side length");
                        for &v in &e.h {
                            push_f32(&mut texel_bytes, v);
                        }
                    }
                    push_u32(&mut meta_bytes, fam.exemplars.len() as u32);
                    push_u32(&mut meta_bytes, ex_n as u32);
                    push_u32(&mut meta_bytes, texel_cursor);
                    push_u32(&mut meta_bytes, 0);
                    texel_cursor += (fam.exemplars.len() * ex_n * ex_n) as u32;
                } else {
                    for _ in 0..4 {
                        push_u32(&mut meta_bytes, 0);
                    }
                }
            }
        }
        if meta_bytes.is_empty() {
            meta_bytes.resize(16, 0);
        }
        if texel_bytes.is_empty() {
            texel_bytes.resize(16, 0);
        }
        let meta_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("relief-twin-pack-meta"),
            size: meta_bytes.len() as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&meta_buf, 0, &meta_bytes);
        let texel_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("relief-twin-pack-texels"),
            size: texel_bytes.len() as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&texel_buf, 0, &texel_bytes);

        // Compute per-recipe noise/stamp anchor offsets.
        let mut noise_base = [0u32; MAX_RECIPES];
        let mut stamp_base = [0u32; MAX_RECIPES];
        let mut stride_noise = 0u32;
        let mut stride_stamp = 0u32;
        for (i, r) in plan.recipes().iter().enumerate() {
            match &r.method {
                CompiledMethod::Noise(nr) => {
                    noise_base[i] = stride_noise;
                    stride_noise += (nr.warp.len() + nr.octaves.len() + nr.gully.len()) as u32;
                }
                CompiledMethod::Stamps { .. } => {
                    stamp_base[i] = stride_stamp;
                    stride_stamp += 3; // up to 3 cross-fade faces per point
                }
            }
        }

        let mut all_out = Vec::with_capacity(pts.len());
        for chunk in pts.chunks(BATCH_POINTS) {
            let n_pts = chunk.len();
            let mut pt_bytes = Vec::with_capacity(n_pts * 128);
            let mut noise_bytes = Vec::with_capacity(n_pts * (stride_noise as usize).max(1) * 32);
            let mut stamp_bytes = Vec::with_capacity(n_pts * (stride_stamp as usize).max(1) * 64);

            for (_, pt) in chunk {
                // PointBase (128 bytes = 8 vec4).
                push_f32(&mut pt_bytes, pt.d[0] as f32);
                push_f32(&mut pt_bytes, pt.d[1] as f32);
                push_f32(&mut pt_bytes, pt.d[2] as f32);
                push_f32(&mut pt_bytes, pt.slope_deg as f32);

                push_f32(&mut pt_bytes, pt.grad[0] as f32);
                push_f32(&mut pt_bytes, pt.grad[1] as f32);
                push_f32(&mut pt_bytes, pt.grad[2] as f32);
                push_f32(&mut pt_bytes, pt.curvature as f32);

                for k in 0..8 {
                    push_f32(&mut pt_bytes, pt.lattice[k] as f32);
                }

                push_f32(&mut pt_bytes, pt.height_over_sea_m as f32);
                for fs in 0..3 {
                    push_f32(&mut pt_bytes, if fs < pt.nfaces { pt.faces[fs].2 as f32 } else { 0.0 });
                }

                push_u32(&mut pt_bytes, pt.nfaces as u32);
                for fs in 0..3 {
                    push_u32(&mut pt_bytes, if fs < pt.nfaces { u32::from(pt.faces[fs].0) } else { 0 });
                }

                let (bc, bf) = split_anchor_f32([pt.p[0] * 32.0, pt.p[1] * 32.0, pt.p[2] * 32.0]);
                push_i32(&mut pt_bytes, bc[0]);
                push_i32(&mut pt_bytes, bc[1]);
                push_i32(&mut pt_bytes, bc[2]);
                push_i32(&mut pt_bytes, 0);
                push_f32(&mut pt_bytes, bf[0]);
                push_f32(&mut pt_bytes, bf[1]);
                push_f32(&mut pt_bytes, bf[2]);
                push_f32(&mut pt_bytes, 0.0);

                // Per-term integer anchor + f32 offset (CON-11: no planet-radius floats in WGSL).
                for r in plan.recipes() {
                    match &r.method {
                        CompiledMethod::Noise(nr) => {
                            for t in nr.warp.iter().chain(&nr.octaves).chain(&nr.gully) {
                                let m = rotation(t.rot as usize);
                                let rot_p = mat_mul_f64(&m, pt.p);
                                let (cell, frac) = split_anchor_f32([rot_p[0] / t.cell_m, rot_p[1] / t.cell_m, rot_p[2] / t.cell_m]);
                                push_i32(&mut noise_bytes, cell[0]);
                                push_i32(&mut noise_bytes, cell[1]);
                                push_i32(&mut noise_bytes, cell[2]);
                                push_i32(&mut noise_bytes, 0);
                                push_f32(&mut noise_bytes, frac[0]);
                                push_f32(&mut noise_bytes, frac[1]);
                                push_f32(&mut noise_bytes, frac[2]);
                                push_f32(&mut noise_bytes, 0.0);
                            }
                        }
                        CompiledMethod::Stamps { cell_m, .. } => {
                            let hh = *cell_m * SQRT3_HALF;
                            for fs in 0..3 {
                                if fs < pt.nfaces {
                                    let (face, plane, wf) = pt.faces[fs];
                                    let r_ax = plane[1] / hh;
                                    let q_ax = plane[0] / *cell_m - r_ax * 0.5;
                                    let (mut qi, mut ri) = (libm::floor(q_ax) as i64, libm::floor(r_ax) as i64);
                                    let mut fq = (q_ax - qi as f64) as f32;
                                    let mut fr = (r_ax - ri as f64) as f32;
                                    if fq >= 1.0 {
                                        qi += 1;
                                        fq = 0.0;
                                    }
                                    if fr >= 1.0 {
                                        ri += 1;
                                        fr = 0.0;
                                    }
                                    let f00 = vertex_fall(face, *cell_m, qi, ri);
                                    let f10 = vertex_fall(face, *cell_m, qi + 1, ri);
                                    let f01 = vertex_fall(face, *cell_m, qi, ri + 1);
                                    let f11 = vertex_fall(face, *cell_m, qi + 1, ri + 1);
                                    push_i32(&mut stamp_bytes, qi as i32);
                                    push_i32(&mut stamp_bytes, ri as i32);
                                    push_i32(&mut stamp_bytes, i32::from(face));
                                    push_i32(&mut stamp_bytes, 0);
                                    push_f32(&mut stamp_bytes, fq);
                                    push_f32(&mut stamp_bytes, fr);
                                    push_f32(&mut stamp_bytes, wf as f32);
                                    push_f32(&mut stamp_bytes, 0.0);
                                    push_f32(&mut stamp_bytes, f00[0] as f32);
                                    push_f32(&mut stamp_bytes, f00[1] as f32);
                                    push_f32(&mut stamp_bytes, f10[0] as f32);
                                    push_f32(&mut stamp_bytes, f10[1] as f32);
                                    push_f32(&mut stamp_bytes, f01[0] as f32);
                                    push_f32(&mut stamp_bytes, f01[1] as f32);
                                    push_f32(&mut stamp_bytes, f11[0] as f32);
                                    push_f32(&mut stamp_bytes, f11[1] as f32);
                                } else {
                                    stamp_bytes.extend_from_slice(&[0u8; 64]);
                                }
                            }
                        }
                    }
                }
            }

            if noise_bytes.is_empty() {
                noise_bytes.resize(32, 0);
            }
            if stamp_bytes.is_empty() {
                stamp_bytes.resize(64, 0);
            }

            let mut params_bytes = Vec::with_capacity(80);
            push_u32(&mut params_bytes, n_pts as u32);
            push_u32(&mut params_bytes, stride_noise);
            push_u32(&mut params_bytes, stride_stamp);
            push_u32(&mut params_bytes, 0);
            for &v in &noise_base {
                push_u32(&mut params_bytes, v);
            }
            for &v in &stamp_base {
                push_u32(&mut params_bytes, v);
            }

            let pts_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("relief-twin-pts"),
                size: pt_bytes.len() as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.queue.write_buffer(&pts_buf, 0, &pt_bytes);

            let noise_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("relief-twin-noise-anchors"),
                size: noise_bytes.len() as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.queue.write_buffer(&noise_buf, 0, &noise_bytes);

            let stamp_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("relief-twin-stamp-anchors"),
                size: stamp_bytes.len() as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.queue.write_buffer(&stamp_buf, 0, &stamp_bytes);

            let params_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("relief-twin-params"),
                size: params_bytes.len() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.queue.write_buffer(&params_buf, 0, &params_bytes);

            let out_size = (n_pts * 48) as u64;
            let out_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("relief-twin-out"),
                size: out_size,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });

            let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("relief-twin-bg"),
                layout: &self.bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: plan_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: self.rot_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: meta_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 3, resource: texel_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 4, resource: pts_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 5, resource: noise_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 6, resource: stamp_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 7, resource: params_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 8, resource: out_buf.as_entire_binding() },
                ],
            });

            let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("twin-dispatch") });
            {
                let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("twin-pass"), timestamp_writes: None });
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &bg, &[]);
                pass.dispatch_workgroups((n_pts as u32).div_ceil(64), 1, 1);
            }
            self.queue.submit(Some(enc.finish()));

            let raw = self.read_buffer(&out_buf, out_size);
            for k in 0..n_pts {
                let off = k * 48;
                let read_f = |byte_off: usize| f32::from_le_bytes(raw[off + byte_off..off + byte_off + 4].try_into().unwrap());
                let r_val = read_f(0);
                let mut sh = [0.0f32; MAX_RECIPES];
                for s_i in 0..4 {
                    sh[s_i] = read_f(16 + s_i * 4);
                    sh[4 + s_i] = read_f(32 + s_i * 4);
                }
                all_out.push((r_val, sh));
            }
        }
        all_out
    }
}

// spec: GEN-235, TEST-244
#[test]
fn wgsl_oracle_twin_matches_cpu_across_regions_and_blend_powers() {
    let twin = GpuTwin::new();
    let pack = build_test_pack();
    let packs = [Arc::clone(&pack)];
    let pts = generate_test_points();

    for blend_power in [1u32, 3u32] {
        let table = build_mixed_table(blend_power);
        let lr = LocalRelief::compile(&table, "0", 14, EARTH_R_M, &packs).expect("mixed plan compiles");
        let gpu_out = twin.eval_plan(&lr, &packs, &pts);
        assert_eq!(gpu_out.len(), pts.len());

        let mut worst_r = [0.0f64; 4];
        let mut worst_s = [0.0f64; 4];
        let mut counts = [0usize; 4];
        let mut active_r_nonzero = 0usize;
        let mut recipe_active = [0usize; MAX_RECIPES];

        for ((region, pt), (gpu_r, gpu_sh)) in pts.iter().zip(&gpu_out) {
            let cpu = lr.relief(pt, &vertex_fall);
            let ri = match region {
                Region::Interior => 0,
                Region::Edge => 1,
                Region::Corner => 2,
                Region::Far => 3,
            };
            counts[ri] += 1;
            if cpu.r.abs() > 1e-3 {
                active_r_nonzero += 1;
            }
            assert!(gpu_r.is_finite(), "GPU produced non-finite R at {region:?}");
            let dr = (f64::from(*gpu_r) - cpu.r).abs();
            worst_r[ri] = worst_r[ri].max(dr);
            for k in 0..MAX_RECIPES {
                assert!(gpu_sh[k].is_finite(), "GPU produced non-finite share[{k}] at {region:?}");
                if cpu.shares[k] > 0.05 {
                    recipe_active[k] += 1;
                }
                let ds = (f64::from(gpu_sh[k]) - cpu.shares[k]).abs();
                worst_s[ri] = worst_s[ri].max(ds);
            }
        }

        assert!(active_r_nonzero > pts.len() / 2, "expected most test points to have non-trivial relief (got {active_r_nonzero})");
        for (k, r) in table.recipes.iter().enumerate() {
            assert!(
                recipe_active[k] >= 1000,
                "blend_power={blend_power}: recipe `{}` only active (>0.05 share) on {} points",
                r.name,
                recipe_active[k]
            );
        }
        eprintln!("TEST-244 [{}] blend_power={blend_power} ({} pts):", twin.adapter_label, pts.len());
        for (ri, region) in Region::ALL.iter().enumerate() {
            eprintln!(
                "  {:8} ({:6} pts): worst |dR| = {:.6} m ({:.4} mm, gate <= 1.0 mm), worst |dShare| = {:.3e} (gate <= 1e-5)",
                region.name(),
                counts[ri],
                worst_r[ri],
                worst_r[ri] * 1000.0,
                worst_s[ri]
            );
            assert!(
                worst_r[ri] <= 1e-3,
                "blend_power={blend_power} {}: worst |dR| = {:.6} m ({:.4} mm) exceeds 1 mm",
                region.name(),
                worst_r[ri],
                worst_r[ri] * 1000.0
            );
            assert!(worst_s[ri] <= 1e-5, "blend_power={blend_power} {}: worst |dShare| = {:.3e} exceeds 1e-5", region.name(), worst_s[ri]);
        }
    }

    // Boundary-clamping check: cell_m = 80 m, texel_m = 2 m on n = 64 exemplars forces u_in/v_in past [0, n - 1]
    // (including the last exemplar in the pack), verifying integer index clamping matches CPU Exemplar::at.
    let clamp_table = ReliefTable {
        blend_power: 1,
        recipes: vec![Recipe {
            name: "clamp_stamps".into(),
            method: Method::Stamps(StampTerms { stamp: "meadow".into(), cell_m: 80.0, texel_m: 2.0 }),
            fallback: true,
            when: Vec::new(),
            when_breakup: Vec::new(),
            response_slope_deg: None,
            response_height_over_sea_m: None,
            response_slope_breakup: 0.0,
            response_height_breakup: 0.0,
            slope_floor: 1.0,
            amplitude_m: 2.0,
            slope_max_deg: 90.0,
        }],
    };
    let clamp_lr = LocalRelief::compile(&clamp_table, "0", 14, EARTH_R_M, &packs).expect("clamp plan compiles");
    let clamp_pts = &pts[..2048];
    let clamp_gpu = twin.eval_plan(&clamp_lr, &packs, clamp_pts);
    let mut clamp_worst_r = 0.0f64;
    for ((_, pt), (gpu_r, _)) in clamp_pts.iter().zip(&clamp_gpu) {
        let cpu = clamp_lr.relief(pt, &vertex_fall);
        assert!(gpu_r.is_finite(), "GPU produced non-finite R on boundary-clamped stamp");
        clamp_worst_r = clamp_worst_r.max((f64::from(*gpu_r) - cpu.r).abs());
    }
    eprintln!(
        "TEST-244 stamp texel-clamp boundary (2048 pts, cell=80 m on n=64): worst |dR| = {:.6} m ({:.4} mm)",
        clamp_worst_r,
        clamp_worst_r * 1000.0
    );
    assert!(clamp_worst_r <= 1e-3, "stamp boundary clamp worst |dR| = {clamp_worst_r:.6} m exceeds 1 mm");
}

// spec: GEN-235, GEN-239, TEST-244, TEST-251
#[test]
fn wgsl_oracle_twin_matches_cpu_with_relief_edge_breakup() {
    let twin = GpuTwin::new();
    let pack = build_test_pack();
    let packs = [Arc::clone(&pack)];
    let pts = generate_test_points();

    let mut table = build_mixed_table(3);
    table.recipes[0].when_breakup = vec![("slope_deg", 8.0), ("curvature", 0.002)];
    table.recipes[0].response_slope_breakup = 6.0;
    table.recipes[1].when_breakup = vec![("slope_deg", 7.0)];
    table.recipes[1].response_height_breakup = 120.0;
    table.recipes[2].when_breakup = vec![("slope_deg", 5.0)];
    table.recipes[3].response_height_breakup = 150.0;

    let lr = LocalRelief::compile(&table, "0", 14, EARTH_R_M, &packs).expect("breakup plan compiles");
    assert!(lr.plan().has_point_breakup());
    let gpu_out = twin.eval_plan(&lr, &packs, &pts);

    let mut worst_r = [0.0f64; 4];
    let mut worst_s = [0.0f64; 4];
    for ((region, pt), (gpu_r, gpu_sh)) in pts.iter().zip(&gpu_out) {
        let cpu = lr.relief(pt, &vertex_fall);
        let ri = match region {
            Region::Interior => 0,
            Region::Edge => 1,
            Region::Corner => 2,
            Region::Far => 3,
        };
        assert!(gpu_r.is_finite());
        worst_r[ri] = worst_r[ri].max((f64::from(*gpu_r) - cpu.r).abs());
        for (k, &gs) in gpu_sh.iter().enumerate().take(MAX_RECIPES) {
            assert!(gs.is_finite());
            worst_s[ri] = worst_s[ri].max((f64::from(gs) - cpu.shares[k]).abs());
        }
    }
    eprintln!("TEST-251 [{}] breakup ({} pts):", twin.adapter_label, pts.len());
    for (ri, region) in Region::ALL.iter().enumerate() {
        eprintln!(
            "  {:8}: worst |dR| = {:.6} m ({:.4} mm, gate <= 1.0 mm), worst |dShare| = {:.3e} (gate <= 1e-5)",
            region.name(),
            worst_r[ri],
            worst_r[ri] * 1000.0,
            worst_s[ri]
        );
        assert!(worst_r[ri] <= 1e-3, "breakup {}: worst |dR| = {:.6} m exceeds 1 mm", region.name(), worst_r[ri]);
        assert!(worst_s[ri] <= 1e-5, "breakup {}: worst |dShare| = {:.3e} exceeds 1e-5", region.name(), worst_s[ri]);
    }
}
