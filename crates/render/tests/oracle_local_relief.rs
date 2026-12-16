//! SPIKE-166 (spike/local-relief, never merged): the GPU twin of the local relief (`local_relief.wgsl`) against the CPU function
//! (`planet_generators::local_relief`) on identical inputs, through its compute entries. Bound declared before measuring: |GPU - CPU| <= 1 mm
//! (CON-14's height bound, abs 1 mm; its rel 1e-6 is below 1 mm at these amplitudes). Positions reach the GPU as an integer anchor split per
//! lattice term plus an f32 offset (CON-11). Prints max, p99 and the count over the bound per recipe and method.

use planet_core::Vec3;
use planet_generators::local_relief::{
    exemplars, hash3, noise_plan, noise_relief_plan, parse_recipes, rotation, salt, stamp_relief, unit, Basis, NoisePlan, PointIn, Recipe,
    EXEMPLAR_N, HEX_TURN_DEG,
};
use planet_render::{AdapterPolicy, GpuContext};

const BOUND_M: f64 = 1e-3;
const R: f64 = 6_371_000.0;
const SEED: u64 = 14;
const CASES: usize = 4000;
const SOURCE: &str = include_str!("../src/local_relief.wgsl");
const RECIPES: &str = include_str!("../../../spikes/local-relief/recipes.txt");

fn run(ctx: &GpuContext, entry: &str, params: &[u32], cases: &[u32], ex: &[f32], n: usize) -> Vec<f32> {
    use wgpu::util::DeviceExt;
    let (device, queue) = ctx.spike_device_queue();
    let module =
        device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("lr"), source: wgpu::ShaderSource::Wgsl(SOURCE.into()) });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("lr"),
        layout: None,
        module: &module,
        entry_point: Some(entry),
        compilation_options: Default::default(),
        cache: None,
    });
    let init = |label: &str, bytes: &[u8]| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: bytes,
            usage: wgpu::BufferUsages::STORAGE,
        })
    };
    let words = |w: &[u32]| w.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
    let rot: Vec<f32> = (0..32).flat_map(|k| rotation(k).map(|v| v as f32)).collect();
    let pb = init("lr-params", &words(params));
    let rb = init("lr-rot", &rot.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>());
    let cb = init("lr-cases", &words(cases));
    let exb = init("lr-ex", &ex.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>());
    let bytes = (n * 4) as u64;
    let out = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("lr-out"),
        size: bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let mut entries = vec![
        wgpu::BindGroupEntry { binding: 0, resource: pb.as_entire_binding() },
        wgpu::BindGroupEntry { binding: 1, resource: rb.as_entire_binding() },
        wgpu::BindGroupEntry { binding: 2, resource: cb.as_entire_binding() },
        wgpu::BindGroupEntry { binding: 3, resource: out.as_entire_binding() },
    ];
    if entry == "lr_stamp_probe" {
        entries.retain(|e| e.binding != 1);
        entries.push(wgpu::BindGroupEntry { binding: 4, resource: exb.as_entire_binding() });
    }
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("lr"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &entries,
    });
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("lr-readback"),
        size: bytes,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("lr") });
    {
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("lr"), timestamp_writes: None });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups(n as u32, 1, 1);
    }
    enc.copy_buffer_to_buffer(&out, 0, &readback, 0, bytes);
    queue.submit([enc.finish()]);
    let slice = readback.slice(..);
    slice.map_async(wgpu::MapMode::Read, |r| r.expect("map"));
    device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
    let data = slice.get_mapped_range().expect("range").to_vec();
    data.chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
}

fn f(v: f64) -> u32 {
    (v as f32).to_bits()
}

fn noise_params(r: &Recipe, plan: &NoisePlan) -> Vec<u32> {
    let mut p = vec![0u32; 16];
    p[0] = f(r.amplitude_m);
    p[1] = f(r.erosion_k);
    p[2] = f(r.warp_m);
    p[3] = f(r.gully_m);
    p[4] = plan.octaves.len() as u32;
    p[5] = plan.gully.len() as u32;
    p[6] = match r.basis {
        Basis::Perlin => 0,
        Basis::Billow => 1,
        Basis::Ridged => 2,
    };
    p[7] = f(r.gully_slope_deg[0]);
    p[8] = f(r.gully_slope_deg[1]);
    p[9] = f(plan.inv_norm);
    p[10] = f(plan.inv_gully_norm);
    p[11] = plan.warp.len() as u32;
    for t in plan.warp.iter().chain(&plan.octaves).chain(&plan.gully) {
        p.extend([f(1.0 / t.cell_m), f(t.a), t.rot as u32, t.salt]);
    }
    p
}

/// Deterministic cases: points on the sphere, a tangent gradient up to slope 1.3.
fn points(n: usize) -> Vec<(Vec3, [f64; 3])> {
    (0..n)
        .map(|k| {
            let k = k as i64;
            let lat = (unit(hash3(k, 1, 0, 9)) * 120.0 - 60.0).to_radians();
            let lon = (unit(hash3(k, 2, 0, 9)) * 360.0 - 180.0).to_radians();
            let d = Vec3::from_lat_lon(lat, lon);
            let (e1, e2) = d.tangent_basis();
            let (ga, gm) = (unit(hash3(k, 3, 0, 9)) * core::f64::consts::TAU, unit(hash3(k, 4, 0, 9)) * 1.3);
            let g = e1 * (gm * libm::cos(ga)) + e2 * (gm * libm::sin(ga));
            (d, [g.x, g.y, g.z])
        })
        .collect()
}

fn stats(name: &str, cpu: &[f64], gpu: &[f32]) -> (f64, usize) {
    let mut d: Vec<f64> = cpu.iter().zip(gpu).map(|(c, g)| (c - f64::from(*g)).abs()).collect();
    let over = d.iter().filter(|x| **x > BOUND_M).count();
    d.sort_by(f64::total_cmp);
    let rms = libm::sqrt(cpu.iter().map(|v| v * v).sum::<f64>() / cpu.len() as f64);
    println!(
        "SPIKE-166 twin {name}: {} cases, value RMS {rms:.3} m, |GPU - CPU| max {:.3e} m, p99 {:.3e} m, over the 1 mm bound {over}",
        cpu.len(),
        d[d.len() - 1],
        d[d.len() * 99 / 100]
    );
    (d[d.len() - 1], over)
}

// spec: SPIKE-166 (twin bound, declared 2026-12-16 before measuring)
#[test]
fn the_noise_twin_agrees_with_the_cpu_within_a_millimetre() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let file = parse_recipes(RECIPES).unwrap();
    let pts = points(CASES);
    let mut worst = 0.0f64;
    let mut over = 0;
    for (i, r) in file.recipes.iter().enumerate() {
        for (label, min) in [("", None), (" sub-12 m", Some((file.sub12_min_wavelength_m, file.sub12_gain)))] {
            let plan = noise_plan(SEED, i, r, min);
            let terms: Vec<_> = plan.warp.iter().chain(&plan.octaves).chain(&plan.gully).copied().collect();
            let mut cases: Vec<u32> = Vec::new();
            let mut cpu = Vec::new();
            for (d, g) in &pts {
                let p = [d.x * R, d.y * R, d.z * R];
                // the anchor: the point on a 512 m lattice (a node's anchor in a GPU path)
                let a = p.map(|v| libm::round(v / 512.0) * 512.0);
                let off = [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
                cases.extend(off.map(f));
                cases.extend([d.x, d.y, d.z].map(f));
                cases.extend(g.map(f));
                cases.extend([0, 0, 0]);
                for t in &terms {
                    let m = rotation(t.rot);
                    let q = [
                        (m[0] * a[0] + m[1] * a[1] + m[2] * a[2]) / t.cell_m,
                        (m[3] * a[0] + m[4] * a[1] + m[5] * a[2]) / t.cell_m,
                        (m[6] * a[0] + m[7] * a[1] + m[8] * a[2]) / t.cell_m,
                    ];
                    let c = q.map(libm::floor);
                    cases.extend(c.map(|v| v as i64 as i32 as u32));
                    cases.extend([q[0] - c[0], q[1] - c[1], q[2] - c[2]].map(f));
                }
                let pt = PointIn { p, d: *d, grad: *g, height_over_sea_m: 100.0, recipe_weights: vec![1.0], face: 0, plane: [0.0, 0.0] };
                cpu.push(noise_relief_plan(r, &plan, &pt));
            }
            let gpu = run(&ctx, "lr_noise_probe", &noise_params(r, &plan), &cases, &[0.0], pts.len());
            let (w, o) = stats(&format!("noise {}{label}", r.name), &cpu, &gpu);
            worst = worst.max(w);
            over += o;
        }
    }
    assert_eq!(over, 0, "noise twin: {over} cases over the 1 mm bound (worst {worst:.3e} m)");
}

// spec: SPIKE-166 (twin bound, declared 2026-12-16 before measuring)
#[test]
fn the_stamp_twin_agrees_with_the_cpu_within_a_millimetre() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let file = parse_recipes(RECIPES).unwrap();
    let ex = exemplars(SEED);
    let mut over = 0;
    for (i, r) in file.recipes.iter().enumerate() {
        let family = &ex[r.stamp_kind as usize];
        let flat: Vec<f32> = family.iter().flat_map(|e| e.h.iter().copied()).collect();
        let s = salt(SEED, i, 300);
        let face = 1u8;
        let reach = EXEMPLAR_N as f64 * 0.5 - r.stamp_cell_m / r.stamp_texel_m - 1.0;
        let params = vec![
            f(r.amplitude_m),
            f(r.stamp_cell_m),
            f(r.stamp_texel_m),
            family.len() as u32,
            EXEMPLAR_N as u32,
            f(reach),
            s,
            u32::from(face),
        ];
        // the fall table: a fixed function of the vertex (the field gives the fall line there)
        let fall = |vi: i64, vj: i64| {
            let a = unit(hash3(vi, vj, 5, 77)) * core::f64::consts::TAU;
            [libm::cos(a), libm::sin(a)]
        };
        let (hh, l) = (r.stamp_cell_m * 0.866_025_403_784_438_6, r.stamp_cell_m);
        let mut cases: Vec<u32> = Vec::new();
        let mut cpu = Vec::new();
        for k in 0..CASES as i64 {
            // face-plane points within +-5,000 km of the face centre, turned
            let plane = [(unit(hash3(k, 1, 1, 3)) * 2.0 - 1.0) * 5.0e6, (unit(hash3(k, 2, 1, 3)) * 2.0 - 1.0) * 5.0e6];
            let a = plane.map(|v| libm::round(v / 64.0) * 64.0);
            let ra = a[1] / hh;
            let qa = a[0] / l - ra * 0.5;
            let (qi, ri) = (libm::floor(qa), libm::floor(ra));
            cases.extend([
                qi as i64 as i32 as u32,
                ri as i64 as i32 as u32,
                f(qa - qi),
                f(ra - ri),
                f(plane[0] - a[0]),
                f(plane[1] - a[1]),
            ]);
            for dj in -2..=2i64 {
                for di in -2..=2i64 {
                    let fv = fall(qi as i64 + di, ri as i64 + dj);
                    cases.extend([f(fv[0]), f(fv[1])]);
                }
            }
            let pt = PointIn {
                p: [0.0; 3],
                d: Vec3::new(0.0, 0.0, 1.0),
                grad: [0.0; 3],
                height_over_sea_m: 100.0,
                recipe_weights: vec![1.0],
                face,
                plane,
            };
            cpu.push(stamp_relief(SEED, i, r, &ex, &pt, &|_, vi, vj| fall(vi, vj)));
        }
        let gpu = run(&ctx, "lr_stamp_probe", &params, &cases, &flat, CASES);
        over += stats(&format!("stamps {}", r.name), &cpu, &gpu).1;
    }
    let _ = HEX_TURN_DEG;
    assert_eq!(over, 0, "stamp twin: {over} cases over the 1 mm bound");
}
