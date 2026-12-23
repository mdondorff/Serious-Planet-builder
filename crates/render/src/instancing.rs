//! GPU-driven instance culling, compaction, indirect/per-draw rendering, depth prepass, overdraw
//! measurement, DebugKind view, GPU timestamps, and IC8 backlit grass / shadow-upsample harness
//! (REND-008, REND-095, `docs/epics/instancing.md` O2, `docs/design/instancing-testability.md`).
//!
//! Precision & determinism:
//! - CON-11 / REND-005: all shaders operate strictly in cell-local / camera-relative f32; zero
//!   planet-scale constants or identifiers appear in any WGSL source.
//! - CON-12: reversed-Z `Depth32Float` (`clear 0.0`, `GreaterEqual` for opaque/prepass, `Equal` for
//!   prepassed lit shading).
//! - REND-053 / CON-14: the three-pass compute cull (`cull_mark` -> `scan_groups` -> `scatter`)
//!   uses a workgroup prefix sum and per-kind exclusive scan with zero atomics, guaranteeing
//!   deterministic ascending input index order and repeat-run pixel identity.

use crate::lit::f16_bits_to_f32;
use crate::{read_rgba8, GpuContext, RgbaFrame};
use planet_core::Vec3;
use planet_frame::instances::{
    bench_ground_height, CullParamsF32, GrassRenderMode, IndirectArgs, InstanceCell, InstanceDrawMode, InstanceKind, InstancePathCounters,
    InstanceVertex, InstanceView, MeshLibrary, DEFAULT_FADE_END_M, DEFAULT_FADE_START_M, INSTANCE_KIND_COUNT,
};
use planet_frame::Camera;
use wgpu::util::DeviceExt;

pub(crate) const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const COUNT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R16Float;
pub(crate) const WG_SIZE: u32 = 256;

/// WGSL source of the three-pass deterministic compute cull and prefix-sum compaction (zero atomics, REND-053).
pub const INSTANCING_CULL_SHADER: &str = r#"
struct GpuInstance {
    pos_scale: vec4<f32>,
    rot_bound: vec4<f32>,
    color_pad: vec4<f32>,
    ground_normal: vec3<f32>,
    kind_id: u32,
};

struct CullUniform {
    cell_rel_cam: vec4<f32>,
    planes: array<vec4<f32>, 4>,
    fade_start: vec4<f32>,
    fade_end: vec4<f32>,
    kind_base: vec4<u32>,
    mesh_indices: vec4<u32>,
    counts: vec4<u32>,
};

@group(0) @binding(0) var<uniform> u: CullUniform;
@group(0) @binding(1) var<storage, read> instances: array<GpuInstance>;
@group(0) @binding(2) var<storage, read_write> marks: array<u32>;
@group(0) @binding(3) var<storage, read_write> group_counts: array<u32>;
@group(0) @binding(4) var<storage, read_write> visible_indices: array<u32>;
@group(0) @binding(5) var<storage, read_write> indirect_args: array<u32>;

var<workgroup> wg_scan: array<vec4<u32>, 256>;

fn lane4f(v: vec4<f32>, k: u32) -> f32 {
    if (k == 0u) { return v.x; }
    if (k == 1u) { return v.y; }
    if (k == 2u) { return v.z; }
    return v.w;
}

fn lane4u(v: vec4<u32>, k: u32) -> u32 {
    if (k == 0u) { return v.x; }
    if (k == 1u) { return v.y; }
    if (k == 2u) { return v.z; }
    return v.w;
}

fn distance_keep_fraction(dist_m: f32, fade_start_m: f32, fade_end_m: f32) -> f32 {
    if (dist_m <= fade_start_m) {
        return 1.0;
    }
    if (dist_m >= fade_end_m || fade_end_m <= fade_start_m) {
        return 0.0;
    }
    let t = (dist_m - fade_start_m) / (fade_end_m - fade_start_m);
    return 1.0 - t * t * (3.0 - 2.0 * t);
}

@compute @workgroup_size(256, 1, 1)
fn cull_mark(
    @builtin(workgroup_id) wid: vec3<u32>,
    @builtin(local_invocation_id) lid_v: vec3<u32>,
) {
    let lid = lid_v.x;
    let gid = wid.x * 256u + lid;
    var vis = 0u;
    var kind = 0u;
    if (gid < u.counts.x) {
        let inst = instances[gid];
        kind = inst.kind_id;
        let rel = u.cell_rel_cam.xyz + inst.pos_scale.xyz;
        let dist = sqrt(rel.x * rel.x + rel.y * rel.y + rel.z * rel.z);
        let bound_r = inst.rot_bound.y;
        var ok = true;
        for (var p = 0u; p < 4u; p = p + 1u) {
            let n = u.planes[p].xyz;
            let signed_d = rel.x * n.x + rel.y * n.y + rel.z * n.z + bound_r;
            if (signed_d < 0.0) {
                ok = false;
            }
        }
        let keep = distance_keep_fraction(dist, lane4f(u.fade_start, kind), lane4f(u.fade_end, kind));
        if (inst.rot_bound.z >= keep) {
            ok = false;
        }
        if (ok) {
            vis = 1u;
        }
    }

    let my_vec = vec4<u32>(
        select(0u, vis, kind == 0u),
        select(0u, vis, kind == 1u),
        select(0u, vis, kind == 2u),
        select(0u, vis, kind == 3u),
    );
    wg_scan[lid] = my_vec;
    workgroupBarrier();

    for (var off = 1u; off < 256u; off = off * 2u) {
        var val = wg_scan[lid];
        if (lid >= off) {
            val = val + wg_scan[lid - off];
        }
        workgroupBarrier();
        wg_scan[lid] = val;
        workgroupBarrier();
    }

    let excl = wg_scan[lid] - my_vec;
    if (gid < u.counts.x) {
        let local_off = lane4u(excl, kind);
        marks[gid] = (vis << 31u) | local_off;
    }
    if (lid == 255u) {
        let total = wg_scan[255u];
        let base = wid.x * 4u;
        group_counts[base + 0u] = total.x;
        group_counts[base + 1u] = total.y;
        group_counts[base + 2u] = total.z;
        group_counts[base + 3u] = total.w;
    }
}

@compute @workgroup_size(4, 1, 1)
fn scan_groups(@builtin(global_invocation_id) gid: vec3<u32>) {
    let k = gid.x;
    if (k >= 4u) {
        return;
    }
    var running = 0u;
    let num_groups = u.counts.y;
    for (var wg = 0u; wg < num_groups; wg = wg + 1u) {
        let idx = wg * 4u + k;
        let c = group_counts[idx];
        group_counts[idx] = running;
        running = running + c;
    }
    let out_base = k * 5u;
    indirect_args[out_base + 0u] = lane4u(u.mesh_indices, k);
    indirect_args[out_base + 1u] = running;
    indirect_args[out_base + 2u] = 0u;
    indirect_args[out_base + 3u] = 0u;
    indirect_args[out_base + 4u] = 0u;
}

@compute @workgroup_size(256, 1, 1)
fn scatter(
    @builtin(workgroup_id) wid: vec3<u32>,
    @builtin(local_invocation_id) lid_v: vec3<u32>,
) {
    let gid = wid.x * 256u + lid_v.x;
    if (gid >= u.counts.x) {
        return;
    }
    let m = marks[gid];
    if ((m >> 31u) == 0u) {
        return;
    }
    let local_off = m & 0x7fffffffu;
    let k = instances[gid].kind_id;
    let dst = lane4u(u.kind_base, k) + group_counts[wid.x * 4u + k] + local_off;
    visible_indices[dst] = gid;
}
"#;

/// WGSL source for instance rendering (depth prepass, lit shading with IC8 backlit transmission,
/// DebugKind view, alpha-tested grass cards, and R16Float additive overdraw counter).
pub const INSTANCING_DRAW_SHADER: &str = r#"
struct GpuInstance {
    pos_scale: vec4<f32>,
    rot_bound: vec4<f32>,
    color_pad: vec4<f32>,
    ground_normal: vec3<f32>,
    kind_id: u32,
};

struct DrawUniform {
    view_proj: mat4x4<f32>,
    cell_rel_cam: vec4<f32>,
    east: vec4<f32>,
    north: vec4<f32>,
    up: vec4<f32>,
    sun_dir: vec4<f32>,
    cam_fwd: vec4<f32>,
    debug_colors: array<vec4<f32>, 4>,
    // x: view_mode (0 Lit, 1 DebugKind); y: transmission_on (0/1); z: unused; w: unused
    flags: vec4<u32>,
    // rgb: scene-unit radiance of the direct sun / the sky ambient (`fs_scene`); zero in the bench.
    light_sun: vec4<f32>,
    light_sky: vec4<f32>,
};

struct KindUniform {
    kind_base: u32,
    alpha_tested: u32,
    is_grass: u32,
    _pad: u32,
};

@group(0) @binding(0) var<uniform> d: DrawUniform;
@group(0) @binding(1) var<storage, read> instances: array<GpuInstance>;
@group(0) @binding(2) var<storage, read> visible_indices: array<u32>;
@group(0) @binding(3) var alpha_tex: texture_2d<f32>;
@group(0) @binding(4) var alpha_samp: sampler;

@group(1) @binding(0) var<uniform> k_u: KindUniform;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) tip_factor: f32,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_normal: vec3<f32>,
    @location(1) rel_pos: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec3<f32>,
    @location(4) tip_factor: f32,
    @location(5) @interpolate(flat) kind_id: u32,
};

@vertex
fn vs_instance(v: VsIn, @builtin(instance_index) inst_idx: u32) -> VsOut {
    let gid = visible_indices[k_u.kind_base + inst_idx];
    let inst = instances[gid];
    let s = inst.pos_scale.w;
    let yaw = inst.rot_bound.x;
    let cy = cos(yaw);
    let sy = sin(yaw);

    // Right-handed local-to-world basis (east x up = -north, det = +1) preserving outward CCW triangle winding.
    let rx = v.pos.x * cy - v.pos.z * sy;
    let rz = v.pos.x * sy + v.pos.z * cy;
    let ry = v.pos.y;
    let world_off = (d.east.xyz * rx + d.up.xyz * ry - d.north.xyz * rz) * s;

    let nx = v.normal.x * cy - v.normal.z * sy;
    let nz = v.normal.x * sy + v.normal.z * cy;
    let ny = v.normal.y;
    let mesh_n = normalize(d.east.xyz * nx + d.up.xyz * ny - d.north.xyz * nz);
    // Blend grass base normals smoothly toward ground_normal for grounded contact lighting.
    let blended_n = select(
        mesh_n,
        normalize(mix(inst.ground_normal, mesh_n, clamp(v.tip_factor * 1.15, 0.0, 1.0))),
        k_u.is_grass != 0u,
    );

    let rel_pos = d.cell_rel_cam.xyz + inst.pos_scale.xyz + world_off;
    var out: VsOut;
    out.clip_pos = d.view_proj * vec4<f32>(rel_pos, 1.0);
    out.world_normal = blended_n;
    out.rel_pos = rel_pos;
    out.uv = v.uv;
    out.color = inst.color_pad.xyz;
    out.tip_factor = v.tip_factor;
    out.kind_id = inst.kind_id;
    return out;
}

@fragment
fn fs_depth(in: VsOut) {
    if (k_u.alpha_tested != 0u) {
        let texel = textureSample(alpha_tex, alpha_samp, in.uv);
        if (texel.a < 0.5) {
            discard;
        }
    }
}

@fragment
fn fs_count(in: VsOut) -> @location(0) vec4<f32> {
    if (k_u.alpha_tested != 0u) {
        let texel = textureSample(alpha_tex, alpha_samp, in.uv);
        if (texel.a < 0.5) {
            discard;
        }
    }
    return vec4<f32>(1.0, 0.0, 0.0, 0.0);
}

fn srgb_encode(c: vec3<f32>) -> vec3<f32> {
    let clamped = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    return pow(clamped, vec3<f32>(1.0 / 2.2));
}

@fragment
fn fs_lit(in: VsOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    var albedo = in.color;
    if (k_u.alpha_tested != 0u) {
        let texel = textureSample(alpha_tex, alpha_samp, in.uv);
        if (texel.a < 0.5) {
            discard;
        }
        albedo = albedo * (0.65 + 0.55 * texel.rgb);
    }

    if (d.flags.x == 1u) {
        let dbg = d.debug_colors[min(in.kind_id, 3u)].rgb;
        return vec4<f32>(dbg, 1.0);
    }

    var n = normalize(in.world_normal);
    if (!front) {
        if (k_u.alpha_tested != 0u) {
            // Preserve upward sky bias on crossed alpha cards while flipping the horizontal face normal.
            let up_c = dot(n, d.up.xyz);
            let horiz = n - d.up.xyz * up_c;
            n = normalize(d.up.xyz * up_c - horiz);
        } else {
            n = -n;
        }
    }
    let sun = normalize(d.sun_dir.xyz);
    let view_to_frag = normalize(in.rel_pos);
    let ndl = max(dot(n, sun), 0.0);
    let sky = 0.22 + 0.16 * max(dot(n, d.up.xyz), 0.0);
    // Subtle base ambient occlusion along the bottom 15% of grass blades and rock skirts.
    let contact_ao = mix(0.62, 1.0, clamp(in.tip_factor * 1.4, 0.0, 1.0));
    var radiance = albedo * (ndl * 1.45 + sky) * contact_ao;

    // IC8 backlit grass subsurface transmission term (view looking toward sun through blade tips).
    if (k_u.is_grass != 0u && d.flags.y != 0u) {
        let back_align = clamp(dot(view_to_frag, sun), 0.0, 1.0);
        let trans = pow(back_align, 3.0) * d.sun_dir.w * (0.25 + 0.75 * in.tip_factor);
        let warm_sun = vec3<f32>(1.25, 1.08, 0.62);
        radiance = radiance + albedo * warm_sun * trans * 1.8;
    }

    let mapped = radiance / (vec3<f32>(1.0) + radiance);
    return vec4<f32>(srgb_encode(mapped), 1.0);
}

// The production fragment (S-Instancing-2 X2): linear scene-unit radiance for the lit frame's HDR target, no tone map (the lit path's post chain does it). The sun and
// sky terms come from the frame plan's cover part; shadows and the atmosphere's haze are the frame's (a later row).
@fragment
fn fs_scene(in: VsOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    var albedo = in.color;
    if (k_u.alpha_tested != 0u) {
        let texel = textureSample(alpha_tex, alpha_samp, in.uv);
        if (texel.a < 0.5) {
            discard;
        }
        albedo = albedo * (0.65 + 0.55 * texel.rgb);
    }
    var n = normalize(in.world_normal);
    if (!front) {
        if (k_u.alpha_tested != 0u) {
            let up_c = dot(n, d.up.xyz);
            let horiz = n - d.up.xyz * up_c;
            n = normalize(d.up.xyz * up_c - horiz);
        } else {
            n = -n;
        }
    }
    let sun = normalize(d.sun_dir.xyz);
    let ndl = max(dot(n, sun), 0.0);
    let sky = 0.5 + 0.5 * dot(n, d.up.xyz);
    let contact_ao = mix(0.62, 1.0, clamp(in.tip_factor * 1.4, 0.0, 1.0));
    // Clamped to the f16 scene target's range as the terrain's fragment is, so a very low pre-exposure cannot write an infinity.
    let radiance = min(albedo * (d.light_sun.xyz * ndl + d.light_sky.xyz * sky) * contact_ao, vec3<f32>(60000.0));
    return vec4<f32>(radiance, 1.0);
}
"#;

/// WGSL source for the simple synthetic ground plane under `instancing-bench` (CON-11 camera-relative f32).
pub const INSTANCING_GROUND_SHADER: &str = r#"
struct GroundUniform {
    view_proj: mat4x4<f32>,
    cell_rel_cam: vec4<f32>,
    sun_dir: vec4<f32>,
    up: vec4<f32>,
    flags: vec4<u32>,
};

@group(0) @binding(0) var<uniform> g: GroundUniform;

struct GVsIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
};

struct GVsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) normal: vec3<f32>,
};

@vertex
fn vs_ground(v: GVsIn) -> GVsOut {
    let rel = g.cell_rel_cam.xyz + v.pos;
    var out: GVsOut;
    out.clip_pos = g.view_proj * vec4<f32>(rel, 1.0);
    out.normal = v.normal;
    return out;
}

@fragment
fn fs_ground(in: GVsOut) -> @location(0) vec4<f32> {
    if (g.flags.x == 1u) {
        return vec4<f32>(0.12, 0.13, 0.14, 1.0);
    }
    let n = normalize(in.normal);
    let sun = normalize(g.sun_dir.xyz);
    let ndl = max(dot(n, sun), 0.0);
    let sky = 0.20 + 0.12 * max(dot(n, g.up.xyz), 0.0);
    let soil = vec3<f32>(0.14, 0.13, 0.09);
    let rad = soil * (ndl * 1.35 + sky);
    let mapped = rad / (vec3<f32>(1.0) + rad);
    return vec4<f32>(pow(clamp(mapped, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2)), 1.0);
}
"#;

/// All WGSL shaders of the instancing module for REND-005 / REND-053 static scans.
pub fn instancing_shaders() -> [(&'static str, &'static str); 3] {
    [
        ("instancing-cull", INSTANCING_CULL_SHADER),
        ("instancing-draw", INSTANCING_DRAW_SHADER),
        ("instancing-ground", INSTANCING_GROUND_SHADER),
    ]
}

// ---- GPU Pod structs ----

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct GpuInstance {
    pub(crate) pos_scale: [f32; 4],
    pub(crate) rot_bound: [f32; 4],
    pub(crate) color_pad: [f32; 4],
    pub(crate) ground_normal: [f32; 3],
    pub(crate) kind_id: u32,
}
const _: () = assert!(std::mem::size_of::<GpuInstance>() == 64);

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct CullUniform {
    pub(crate) cell_rel_cam: [f32; 4],
    pub(crate) planes: [[f32; 4]; 4],
    pub(crate) fade_start: [f32; 4],
    pub(crate) fade_end: [f32; 4],
    pub(crate) kind_base: [u32; 4],
    pub(crate) mesh_indices: [u32; 4],
    pub(crate) counts: [u32; 4],
}
const _: () = assert!(std::mem::size_of::<CullUniform>() == 160);

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct DrawUniform {
    pub(crate) view_proj: [f32; 16],
    pub(crate) cell_rel_cam: [f32; 4],
    pub(crate) east: [f32; 4],
    pub(crate) north: [f32; 4],
    pub(crate) up: [f32; 4],
    pub(crate) sun_dir: [f32; 4],
    pub(crate) cam_fwd: [f32; 4],
    pub(crate) debug_colors: [[f32; 4]; 4],
    pub(crate) flags: [u32; 4],
    /// Scene-unit radiance of the direct sun (rgb) and of the sky ambient (rgb) for [`fs_scene`](INSTANCING_DRAW_SHADER); zero in the bench.
    pub(crate) light_sun: [f32; 4],
    pub(crate) light_sky: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<DrawUniform>() == 272);

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct KindUniform {
    pub(crate) kind_base: u32,
    pub(crate) alpha_tested: u32,
    pub(crate) is_grass: u32,
    pub(crate) _pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct GroundUniform {
    view_proj: [f32; 16],
    cell_rel_cam: [f32; 4],
    sun_dir: [f32; 4],
    up: [f32; 4],
    flags: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct GroundVertex {
    pos: [f32; 3],
    normal: [f32; 3],
}

pub(crate) fn as_bytes<T: Copy>(v: &T) -> &[u8] {
    unsafe { std::slice::from_raw_parts((v as *const T).cast::<u8>(), std::mem::size_of::<T>()) }
}

pub(crate) fn slice_as_bytes<T: Copy>(s: &[T]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(s.as_ptr().cast::<u8>(), std::mem::size_of_val(s)) }
}

/// Configuration for one `InstancingRenderer::render` call.
#[derive(Clone, Copy, Debug)]
pub struct InstancingRenderConfig {
    pub grass_mode: GrassRenderMode,
    pub draw_mode: InstanceDrawMode,
    pub view: InstanceView,
    pub prepass: bool,
    pub transmission_on: bool,
    pub draw_ground: bool,
    pub sun_dir: Vec3,
    pub fade_start_m: [f32; INSTANCE_KIND_COUNT],
    pub fade_end_m: [f32; INSTANCE_KIND_COUNT],
    /// Measure exact `R16Float` overdraw counts in a follow-up counter pass (never changes the lit frame).
    pub measure_overdraw: bool,
    /// Query GPU timestamps when supported.
    pub measure_gpu_time: bool,
}

impl Default for InstancingRenderConfig {
    fn default() -> Self {
        Self {
            grass_mode: GrassRenderMode::Geometry,
            draw_mode: InstanceDrawMode::Indirect,
            view: InstanceView::Lit,
            prepass: true,
            transmission_on: true,
            draw_ground: true,
            sun_dir: Vec3::new(0.45, 0.55, 0.70).normalized(),
            fade_start_m: DEFAULT_FADE_START_M,
            fade_end_m: DEFAULT_FADE_END_M,
            measure_overdraw: false,
            measure_gpu_time: false,
        }
    }
}

/// Result of reading back the GPU compute cull pass (for REND-008 differential verification).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GpuCullReadback {
    pub visible_by_kind: [Vec<u32>; INSTANCE_KIND_COUNT],
    pub indirect: [IndirectArgs; INSTANCE_KIND_COUNT],
}

/// Overdraw statistics measured by the `R16Float` additive counter pass.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InstanceOverdrawStats {
    pub covered_pixels: u64,
    pub total_shaded_fragments: u64,
    pub total_rasterized_fragments: u64,
    pub shaded_mean: f64,
    pub shaded_p95: u16,
    pub shaded_max: u16,
    pub rasterized_mean: f64,
    pub rasterized_p95: u16,
    pub rasterized_max: u16,
}

impl InstanceOverdrawStats {
    pub fn shaded_m_fragments(&self) -> f64 {
        self.total_shaded_fragments as f64 / 1.0e6
    }

    pub fn rasterized_m_fragments(&self) -> f64 {
        self.total_rasterized_fragments as f64 / 1.0e6
    }
}

/// Complete outcome of one rendered frame of `InstancingRenderer`.
#[derive(Clone, Debug)]
pub struct InstancingFrameResult {
    pub counters: InstancePathCounters,
    pub overdraw: Option<InstanceOverdrawStats>,
    pub indirect: [IndirectArgs; INSTANCE_KIND_COUNT],
}

/// IC8 layer-1 shadow upsample flicker metrics at one march scale (`2` half-res or `4` quarter-res).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ic8UpsampleScaleStats {
    pub march_scale: u32,
    pub grass_pixels: usize,
    pub silhouette_pixels: usize,
    pub fallback_pixels: usize,
    pub flicker_mean: f64,
    pub flicker_p95: f64,
    pub flicker_p99: f64,
    pub flicker_max: f64,
}

/// Combined IC8 report (half-res and quarter-res layer-1 shadow upsample on dense grass silhouettes).
#[derive(Clone, Debug, PartialEq)]
pub struct Ic8ShadowUpsampleReport {
    pub half_res: Ic8UpsampleScaleStats,
    pub quarter_res: Ic8UpsampleScaleStats,
}

pub(crate) struct GpuMesh {
    pub(crate) vb: wgpu::Buffer,
    pub(crate) ib: wgpu::Buffer,
    pub(crate) index_count: u32,
    pub(crate) alpha_tested: bool,
}

/// Persistent GPU renderer for `instancing-bench` and O2 draw-path verification.
pub struct InstancingRenderer {
    size: (u32, u32),
    // Compute cull pipelines
    cull_bgl: wgpu::BindGroupLayout,
    cull_mark_pipe: wgpu::ComputePipeline,
    scan_groups_pipe: wgpu::ComputePipeline,
    scatter_pipe: wgpu::ComputePipeline,
    // Draw pipelines
    draw_bgl0: wgpu::BindGroupLayout,
    prepass_pipe: wgpu::RenderPipeline,
    lit_no_prepass_pipe: wgpu::RenderPipeline,
    lit_prepass_pipe: wgpu::RenderPipeline,
    count_no_prepass_pipe: wgpu::RenderPipeline,
    count_prepass_pipe: wgpu::RenderPipeline,
    count_raster_pipe: wgpu::RenderPipeline,
    // Ground pipeline
    ground_pipe: wgpu::RenderPipeline,
    ground_depth_pipe: wgpu::RenderPipeline,
    ground_vb: Option<wgpu::Buffer>,
    ground_ib: Option<wgpu::Buffer>,
    ground_indices: u32,
    // Meshes (geometry mode and alpha-card mode)
    meshes_geom: [GpuMesh; INSTANCE_KIND_COUNT],
    meshes_cards: [GpuMesh; INSTANCE_KIND_COUNT],
    // Alpha card texture & sampler
    _alpha_tex: wgpu::Texture,
    alpha_view: wgpu::TextureView,
    alpha_samp: wgpu::Sampler,
    // Render targets
    color_tex: wgpu::Texture,
    color_view: wgpu::TextureView,
    depth_tex: wgpu::Texture,
    depth_view: wgpu::TextureView,
    count_shaded_tex: wgpu::Texture,
    count_shaded_view: wgpu::TextureView,
    count_raster_tex: wgpu::Texture,
    count_raster_view: wgpu::TextureView,
    // Uploaded cell buffers
    instance_count: u32,
    num_groups: u32,
    kind_bases: [u32; INSTANCE_KIND_COUNT],
    cull_uniform_buf: wgpu::Buffer,
    draw_uniform_buf: wgpu::Buffer,
    ground_uniform_buf: wgpu::Buffer,
    kind_uniform_bufs: [wgpu::Buffer; INSTANCE_KIND_COUNT],
    kind_bgs: [wgpu::BindGroup; INSTANCE_KIND_COUNT],
    instances_buf: Option<wgpu::Buffer>,
    marks_buf: Option<wgpu::Buffer>,
    group_counts_buf: Option<wgpu::Buffer>,
    visible_indices_buf: Option<wgpu::Buffer>,
    indirect_buf: wgpu::Buffer,
    cull_bg: Option<wgpu::BindGroup>,
    draw_bg0: Option<wgpu::BindGroup>,
    ground_bg: wgpu::BindGroup,
    // Timestamp query resources (optional)
    query_set: Option<wgpu::QuerySet>,
    query_resolve_buf: Option<wgpu::Buffer>,
    query_read_buf: Option<wgpu::Buffer>,
}

impl InstancingRenderer {
    pub fn new(ctx: &GpuContext, size: (u32, u32), library: &dyn MeshLibrary) -> Self {
        let device = &ctx.device;
        let (w, h) = (size.0.max(1), size.1.max(1));

        // ---- Compute cull pipelines ----
        let cull_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("instancing-cull"),
            source: wgpu::ShaderSource::Wgsl(INSTANCING_CULL_SHADER.into()),
        });
        let storage_entry = |binding, read_only| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let cull_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("instancing-cull-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                storage_entry(1, true),
                storage_entry(2, false),
                storage_entry(3, false),
                storage_entry(4, false),
                storage_entry(5, false),
            ],
        });
        let cull_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("instancing-cull-layout"),
            bind_group_layouts: &[Some(&cull_bgl)],
            immediate_size: 0,
        });
        let make_compute = |entry| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&cull_layout),
                module: &cull_module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let cull_mark_pipe = make_compute("cull_mark");
        let scan_groups_pipe = make_compute("scan_groups");
        let scatter_pipe = make_compute("scatter");

        // ---- Draw pipelines ----
        let draw_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("instancing-draw"),
            source: wgpu::ShaderSource::Wgsl(INSTANCING_DRAW_SHADER.into()),
        });
        let draw_bgl0 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("instancing-draw-bgl0"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let draw_bgl1 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("instancing-draw-bgl1"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let draw_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("instancing-draw-layout"),
            bind_group_layouts: &[Some(&draw_bgl0), Some(&draw_bgl1)],
            immediate_size: 0,
        });

        let vbuf_layout = Some(wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<InstanceVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 1 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 24, shader_location: 2 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32, offset: 32, shader_location: 3 },
            ],
        });

        let make_depth_stencil = |compare: wgpu::CompareFunction, write: bool| wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(write),
            depth_compare: Some(compare),
            stencil: Default::default(),
            bias: Default::default(),
        };

        let prepass_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("instancing-prepass"),
            layout: Some(&draw_layout),
            vertex: wgpu::VertexState {
                module: &draw_module,
                entry_point: Some("vs_instance"),
                compilation_options: Default::default(),
                buffers: std::slice::from_ref(&vbuf_layout),
            },
            fragment: Some(wgpu::FragmentState {
                module: &draw_module,
                entry_point: Some("fs_depth"),
                compilation_options: Default::default(),
                targets: &[],
            }),
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(make_depth_stencil(wgpu::CompareFunction::GreaterEqual, true)),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });

        let make_lit = |label, compare, write| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&draw_layout),
                vertex: wgpu::VertexState {
                    module: &draw_module,
                    entry_point: Some("vs_instance"),
                    compilation_options: Default::default(),
                    buffers: std::slice::from_ref(&vbuf_layout),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &draw_module,
                    entry_point: Some("fs_lit"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format: COLOR_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL })],
                }),
                primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
                depth_stencil: Some(make_depth_stencil(compare, write)),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let lit_no_prepass_pipe = make_lit("instancing-lit-direct", wgpu::CompareFunction::GreaterEqual, true);
        let lit_prepass_pipe = make_lit("instancing-lit-prepassed", wgpu::CompareFunction::Equal, false);

        let add_blend = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        let make_count = |label, depth: Option<(wgpu::CompareFunction, bool)>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&draw_layout),
                vertex: wgpu::VertexState {
                    module: &draw_module,
                    entry_point: Some("vs_instance"),
                    compilation_options: Default::default(),
                    buffers: std::slice::from_ref(&vbuf_layout),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &draw_module,
                    entry_point: Some("fs_count"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: COUNT_FORMAT,
                        blend: Some(wgpu::BlendState { color: add_blend, alpha: add_blend }),
                        write_mask: wgpu::ColorWrites::RED,
                    })],
                }),
                primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
                depth_stencil: depth.map(|(c, w)| make_depth_stencil(c, w)),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let count_no_prepass_pipe = make_count("instancing-count-direct", Some((wgpu::CompareFunction::GreaterEqual, true)));
        let count_prepass_pipe = make_count("instancing-count-prepassed", Some((wgpu::CompareFunction::Equal, false)));
        let count_raster_pipe = make_count("instancing-count-raster", None);

        // ---- Ground pipeline ----
        let ground_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("instancing-ground"),
            source: wgpu::ShaderSource::Wgsl(INSTANCING_GROUND_SHADER.into()),
        });
        let ground_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("instancing-ground-bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let ground_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("instancing-ground-layout"),
            bind_group_layouts: &[Some(&ground_bgl)],
            immediate_size: 0,
        });
        let ground_vbuf = Some(wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<GroundVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 1 },
            ],
        });
        let ground_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("instancing-ground"),
            layout: Some(&ground_layout),
            vertex: wgpu::VertexState {
                module: &ground_module,
                entry_point: Some("vs_ground"),
                compilation_options: Default::default(),
                buffers: std::slice::from_ref(&ground_vbuf),
            },
            fragment: Some(wgpu::FragmentState {
                module: &ground_module,
                entry_point: Some("fs_ground"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: COLOR_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(make_depth_stencil(wgpu::CompareFunction::GreaterEqual, true)),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let ground_depth_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("instancing-ground-depth"),
            layout: Some(&ground_layout),
            vertex: wgpu::VertexState {
                module: &ground_module,
                entry_point: Some("vs_ground"),
                compilation_options: Default::default(),
                buffers: std::slice::from_ref(&ground_vbuf),
            },
            fragment: None,
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(make_depth_stencil(wgpu::CompareFunction::GreaterEqual, true)),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });

        // ---- Upload procedural meshes ----
        let upload_mesh = |kind: InstanceKind, mode: GrassRenderMode| {
            let m = library.mesh(kind, mode);
            let vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(kind.name()),
                contents: slice_as_bytes(&m.vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
            let ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(kind.name()),
                contents: slice_as_bytes(&m.indices),
                usage: wgpu::BufferUsages::INDEX,
            });
            GpuMesh { vb, ib, index_count: m.indices.len() as u32, alpha_tested: m.alpha_tested }
        };
        let meshes_geom = std::array::from_fn(|k| upload_mesh(InstanceKind::ALL[k], GrassRenderMode::Geometry));
        let meshes_cards = std::array::from_fn(|k| upload_mesh(InstanceKind::ALL[k], GrassRenderMode::AlphaCards));

        // ---- Upload alpha card texture ----
        let card = library.alpha_card_texture();
        let alpha_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("instancing-alpha-card"),
            size: wgpu::Extent3d { width: card.width, height: card.height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        ctx.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &alpha_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &card.rgba,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(card.width * 4), rows_per_image: Some(card.height) },
            wgpu::Extent3d { width: card.width, height: card.height, depth_or_array_layers: 1 },
        );
        let alpha_view = alpha_tex.create_view(&Default::default());
        let alpha_samp = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("instancing-alpha-samp"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        // ---- Render targets ----
        let color_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("instancing-color"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COLOR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let color_view = color_tex.create_view(&Default::default());

        let depth_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("instancing-depth"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let depth_view = depth_tex.create_view(&Default::default());

        let make_count_tex = |label| {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: COUNT_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = tex.create_view(&Default::default());
            (tex, view)
        };
        let (count_shaded_tex, count_shaded_view) = make_count_tex("instancing-count-shaded");
        let (count_raster_tex, count_raster_view) = make_count_tex("instancing-count-raster");

        // ---- Uniform & indirect buffers ----
        let cull_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("instancing-cull-u"),
            size: std::mem::size_of::<CullUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let draw_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("instancing-draw-u"),
            size: std::mem::size_of::<DrawUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let ground_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("instancing-ground-u"),
            size: std::mem::size_of::<GroundUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let ground_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("instancing-ground-bg"),
            layout: &ground_bgl,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: ground_uniform_buf.as_entire_binding() }],
        });
        let kind_uniform_bufs: [wgpu::Buffer; INSTANCE_KIND_COUNT] = std::array::from_fn(|k| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(InstanceKind::ALL[k].name()),
                size: std::mem::size_of::<KindUniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        let kind_bgs: [wgpu::BindGroup; INSTANCE_KIND_COUNT] = std::array::from_fn(|k| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(InstanceKind::ALL[k].name()),
                layout: &draw_bgl1,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: kind_uniform_bufs[k].as_entire_binding() }],
            })
        });
        let indirect_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("instancing-indirect"),
            size: (INSTANCE_KIND_COUNT * 20) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });

        let (query_set, query_resolve_buf, query_read_buf) = if device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            let qs = device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("instancing-timestamps"),
                ty: wgpu::QueryType::Timestamp,
                count: 6,
            });
            let res = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("instancing-ts-resolve"),
                size: 6 * 8,
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            let read = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("instancing-ts-read"),
                size: 6 * 8,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            (Some(qs), Some(res), Some(read))
        } else {
            (None, None, None)
        };

        Self {
            size: (w, h),
            cull_bgl,
            cull_mark_pipe,
            scan_groups_pipe,
            scatter_pipe,
            draw_bgl0,
            prepass_pipe,
            lit_no_prepass_pipe,
            lit_prepass_pipe,
            count_no_prepass_pipe,
            count_prepass_pipe,
            count_raster_pipe,
            ground_pipe,
            ground_depth_pipe,
            ground_vb: None,
            ground_ib: None,
            ground_indices: 0,
            meshes_geom,
            meshes_cards,
            _alpha_tex: alpha_tex,
            alpha_view,
            alpha_samp,
            color_tex,
            color_view,
            depth_tex,
            depth_view,
            count_shaded_tex,
            count_shaded_view,
            count_raster_tex,
            count_raster_view,
            instance_count: 0,
            num_groups: 0,
            kind_bases: [0; INSTANCE_KIND_COUNT],
            cull_uniform_buf,
            draw_uniform_buf,
            ground_uniform_buf,
            kind_uniform_bufs,
            kind_bgs,
            instances_buf: None,
            marks_buf: None,
            group_counts_buf: None,
            visible_indices_buf: None,
            indirect_buf,
            cull_bg: None,
            draw_bg0: None,
            ground_bg,
            query_set,
            query_resolve_buf,
            query_read_buf,
        }
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Upload an `InstanceCell` and build its matching synthetic ground mesh.
    pub fn upload_cell(&mut self, ctx: &GpuContext, cell: &InstanceCell, ground_half_m: f32) {
        let device = &ctx.device;
        let n = cell.instances.len() as u32;
        let num_groups = n.div_ceil(WG_SIZE).max(1);
        self.instance_count = n;
        self.num_groups = num_groups;
        self.kind_bases = cell.kind_bases();

        let gpu_inst: Vec<GpuInstance> = if cell.instances.is_empty() {
            vec![GpuInstance { pos_scale: [0.0; 4], rot_bound: [0.0; 4], color_pad: [0.0; 4], ground_normal: [0.0, 1.0, 0.0], kind_id: 0 }]
        } else {
            cell.instances
                .iter()
                .map(|i| GpuInstance {
                    pos_scale: [i.local_pos[0], i.local_pos[1], i.local_pos[2], i.scale],
                    rot_bound: [i.yaw_rad, i.bound_r_m, i.rank_q, 0.0],
                    color_pad: [i.base_color[0], i.base_color[1], i.base_color[2], 0.0],
                    ground_normal: i.ground_normal,
                    kind_id: i.kind as u32,
                })
                .collect()
        };
        let instances_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("instancing-instances"),
            contents: slice_as_bytes(&gpu_inst),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let elem_count = n.max(1) as u64;
        let marks_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("instancing-marks"),
            size: elem_count * 4,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let group_counts_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("instancing-group-counts"),
            size: u64::from(num_groups) * 4 * 4,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let visible_indices_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("instancing-visible-indices"),
            size: elem_count * 4,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });

        let cull_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("instancing-cull-bg"),
            layout: &self.cull_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.cull_uniform_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: instances_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: marks_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: group_counts_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: visible_indices_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 5, resource: self.indirect_buf.as_entire_binding() },
            ],
        });
        let draw_bg0 = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("instancing-draw-bg0"),
            layout: &self.draw_bgl0,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.draw_uniform_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: instances_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: visible_indices_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&self.alpha_view) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&self.alpha_samp) },
            ],
        });

        self.instances_buf = Some(instances_buf);
        self.marks_buf = Some(marks_buf);
        self.group_counts_buf = Some(group_counts_buf);
        self.visible_indices_buf = Some(visible_indices_buf);
        self.cull_bg = Some(cull_bg);
        self.draw_bg0 = Some(draw_bg0);

        self.upload_ground_mesh(ctx, cell, ground_half_m);
    }

    fn upload_ground_mesh(&mut self, ctx: &GpuContext, cell: &InstanceCell, half_m: f32) {
        let cells_n = 48u32;
        let w = cells_n + 1;
        let span = f64::from(half_m.max(10.0));
        let mut verts = Vec::with_capacity((w * w) as usize);
        let mut indices = Vec::with_capacity((cells_n * cells_n * 6) as usize);
        let eps = 0.25;
        for j in 0..=cells_n {
            let fy = j as f64 / f64::from(cells_n);
            let y = -span * 0.4 + fy * span * 2.2;
            for i in 0..=cells_n {
                let fx = i as f64 / f64::from(cells_n);
                let x = (fx * 2.0 - 1.0) * span * 1.25;
                let h = bench_ground_height(x, y);
                let p = cell.east * x + cell.north * y + cell.up * h;
                let dx = (bench_ground_height(x + eps, y) - bench_ground_height(x - eps, y)) / (2.0 * eps);
                let dy = (bench_ground_height(x, y + eps) - bench_ground_height(x, y - eps)) / (2.0 * eps);
                let n = (cell.up - cell.east * dx - cell.north * dy).normalized();
                verts.push(GroundVertex { pos: [p.x as f32, p.y as f32, p.z as f32], normal: [n.x as f32, n.y as f32, n.z as f32] });
            }
        }
        for j in 0..cells_n {
            for i in 0..cells_n {
                let a = j * w + i;
                let b = a + 1;
                let c = a + w + 1;
                let d = a + w;
                indices.extend_from_slice(&[a, b, c, a, c, d]);
            }
        }
        self.ground_vb = Some(ctx.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("instancing-ground-vb"),
            contents: slice_as_bytes(&verts),
            usage: wgpu::BufferUsages::VERTEX,
        }));
        self.ground_ib = Some(ctx.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("instancing-ground-ib"),
            contents: slice_as_bytes(&indices),
            usage: wgpu::BufferUsages::INDEX,
        }));
        self.ground_indices = indices.len() as u32;
    }

    fn meshes(&self, grass_mode: GrassRenderMode) -> &[GpuMesh; INSTANCE_KIND_COUNT] {
        match grass_mode {
            GrassRenderMode::Geometry => &self.meshes_geom,
            GrassRenderMode::AlphaCards => &self.meshes_cards,
        }
    }

    fn write_cull_uniform(&self, ctx: &GpuContext, params: &CullParamsF32, grass_mode: GrassRenderMode) {
        let meshes = self.meshes(grass_mode);
        let u = CullUniform {
            cell_rel_cam: [params.cell_rel_cam[0], params.cell_rel_cam[1], params.cell_rel_cam[2], 0.0],
            planes: params.planes.map(|p| [p[0], p[1], p[2], 0.0]),
            fade_start: params.fade_start_m,
            fade_end: params.fade_end_m,
            kind_base: self.kind_bases,
            mesh_indices: std::array::from_fn(|k| meshes[k].index_count),
            counts: [self.instance_count, self.num_groups, 0, 0],
        };
        ctx.queue.write_buffer(&self.cull_uniform_buf, 0, as_bytes(&u));
    }

    fn write_draw_uniforms(&self, ctx: &GpuContext, cell: &InstanceCell, camera: &Camera, cfg: &InstancingRenderConfig) {
        let rel = cell.origin.0 - camera.position.0;
        let cell_rel_cam = [rel.x as f32, rel.y as f32, rel.z as f32, 0.0];
        let vp = camera.view_projection();
        let sun = cfg.sun_dir.normalized();
        let fwd = camera.forward.normalized();
        let du = DrawUniform {
            view_proj: vp,
            cell_rel_cam,
            east: [cell.east.x as f32, cell.east.y as f32, cell.east.z as f32, 0.0],
            north: [cell.north.x as f32, cell.north.y as f32, cell.north.z as f32, 0.0],
            up: [cell.up.x as f32, cell.up.y as f32, cell.up.z as f32, 0.0],
            sun_dir: [sun.x as f32, sun.y as f32, sun.z as f32, if cfg.transmission_on { 0.85 } else { 0.0 }],
            cam_fwd: [fwd.x as f32, fwd.y as f32, fwd.z as f32, 0.15],
            debug_colors: std::array::from_fn(|k| {
                let c = InstanceKind::ALL[k].debug_color();
                [c[0], c[1], c[2], 1.0]
            }),
            flags: [
                match cfg.view {
                    InstanceView::Lit => 0,
                    InstanceView::DebugKind => 1,
                },
                u32::from(cfg.transmission_on),
                0,
                0,
            ],
            light_sun: [0.0; 4],
            light_sky: [0.0; 4],
        };
        ctx.queue.write_buffer(&self.draw_uniform_buf, 0, as_bytes(&du));

        let gu = GroundUniform {
            view_proj: vp,
            cell_rel_cam,
            sun_dir: [sun.x as f32, sun.y as f32, sun.z as f32, 0.0],
            up: [cell.up.x as f32, cell.up.y as f32, cell.up.z as f32, 0.0],
            flags: [du.flags[0], 0, 0, 0],
        };
        ctx.queue.write_buffer(&self.ground_uniform_buf, 0, as_bytes(&gu));

        let meshes = self.meshes(cfg.grass_mode);
        for (k, mesh) in meshes.iter().enumerate() {
            let ku = KindUniform {
                kind_base: self.kind_bases[k],
                alpha_tested: u32::from(mesh.alpha_tested),
                is_grass: u32::from(InstanceKind::ALL[k].is_grass()),
                _pad: 0,
            };
            ctx.queue.write_buffer(&self.kind_uniform_bufs[k], 0, as_bytes(&ku));
        }
    }

    fn encode_cull(&self, encoder: &mut wgpu::CommandEncoder, timestamp: Option<wgpu::ComputePassTimestampWrites<'_>>) {
        let Some(cull_bg) = &self.cull_bg else { return };
        let mut pass =
            encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("instancing-cull"), timestamp_writes: timestamp });
        pass.set_bind_group(0, cull_bg, &[]);
        pass.set_pipeline(&self.cull_mark_pipe);
        pass.dispatch_workgroups(self.num_groups, 1, 1);
        pass.set_pipeline(&self.scan_groups_pipe);
        pass.dispatch_workgroups(1, 1, 1);
        pass.set_pipeline(&self.scatter_pipe);
        pass.dispatch_workgroups(self.num_groups, 1, 1);
    }

    /// Execute the GPU compute cull pass alone and read back the compacted visible indices and indirect args (REND-008).
    pub fn run_gpu_cull_readback(&self, ctx: &GpuContext, params: &CullParamsF32, grass_mode: GrassRenderMode) -> GpuCullReadback {
        self.write_cull_uniform(ctx, params, grass_mode);
        let mut encoder = ctx.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("instancing-cull-only") });
        self.encode_cull(&mut encoder, None);
        ctx.queue.submit([encoder.finish()]);

        let indirect = self.read_indirect_args(ctx);
        let all_vis =
            self.read_u32_buffer(ctx, self.visible_indices_buf.as_ref().expect("cell uploaded"), self.instance_count.max(1) as usize);
        let visible_by_kind = std::array::from_fn(|k| {
            let base = self.kind_bases[k] as usize;
            let count = indirect[k].instance_count as usize;
            all_vis[base..base + count].to_vec()
        });
        GpuCullReadback { visible_by_kind, indirect }
    }

    fn read_indirect_args(&self, ctx: &GpuContext) -> [IndirectArgs; INSTANCE_KIND_COUNT] {
        let words = self.read_u32_buffer(ctx, &self.indirect_buf, INSTANCE_KIND_COUNT * 5);
        std::array::from_fn(|k| {
            let b = k * 5;
            IndirectArgs {
                index_count: words[b],
                instance_count: words[b + 1],
                first_index: words[b + 2],
                base_vertex: words[b + 3] as i32,
                first_instance: words[b + 4],
            }
        })
    }

    fn read_u32_buffer(&self, ctx: &GpuContext, src: &wgpu::Buffer, count: usize) -> Vec<u32> {
        let bytes = (count * 4) as u64;
        let staging = ctx.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("instancing-read-u32"),
            size: bytes,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = ctx.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("instancing-read-u32") });
        encoder.copy_buffer_to_buffer(src, 0, &staging, 0, bytes);
        ctx.queue.submit([encoder.finish()]);
        let slice = staging.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
        rx.recv().unwrap().unwrap();
        let data = slice.get_mapped_range().expect("mapped buffer range");
        let out: Vec<u32> = data.as_chunks::<4>().0.iter().map(|&c| u32::from_le_bytes(c)).collect();
        drop(data);
        staging.unmap();
        out
    }

    /// Render one frame of the uploaded `InstanceCell`, returning counters, indirect args, and optional overdraw.
    pub fn render(&self, ctx: &GpuContext, cell: &InstanceCell, camera: &Camera, cfg: &InstancingRenderConfig) -> InstancingFrameResult {
        let cull_params = CullParamsF32::from_camera(cell.origin, camera, cfg.fade_start_m, cfg.fade_end_m);
        self.write_cull_uniform(ctx, &cull_params, cfg.grass_mode);
        self.write_draw_uniforms(ctx, cell, camera, cfg);

        let meshes = self.meshes(cfg.grass_mode);
        let draw_bg0 = self.draw_bg0.as_ref().expect("upload_cell must be called before render");

        // For PerDraw mode, run cull first and read back indirect counts so PerDraw submits explicit `draw_indexed` calls.
        let per_draw_indirect = if cfg.draw_mode == InstanceDrawMode::PerDraw {
            let mut enc = ctx.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("instancing-perdraw-cull") });
            self.encode_cull(&mut enc, None);
            ctx.queue.submit([enc.finish()]);
            Some(self.read_indirect_args(ctx))
        } else {
            None
        };

        let use_ts = cfg.measure_gpu_time && self.query_set.is_some();
        let mut encoder = ctx.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("instancing-frame") });

        // 1. GPU Compute Cull (for Indirect mode, happens inside the single timed submission).
        if cfg.draw_mode == InstanceDrawMode::Indirect {
            let ts = use_ts.then(|| wgpu::ComputePassTimestampWrites {
                query_set: self.query_set.as_ref().unwrap(),
                beginning_of_pass_write_index: Some(0),
                end_of_pass_write_index: Some(1),
            });
            self.encode_cull(&mut encoder, ts);
        }

        // 2. Ground pass (clears colour to sky + reversed-Z depth to 0.0, draws ground plane if enabled).
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("instancing-ground-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.color_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(match cfg.view {
                            InstanceView::Lit => wgpu::Color { r: 0.42, g: 0.62, b: 0.85, a: 1.0 },
                            InstanceView::DebugKind => wgpu::Color { r: 0.04, g: 0.05, b: 0.06, a: 1.0 },
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if cfg.draw_ground {
                if let (Some(vb), Some(ib)) = (&self.ground_vb, &self.ground_ib) {
                    pass.set_pipeline(&self.ground_pipe);
                    pass.set_bind_group(0, &self.ground_bg, &[]);
                    pass.set_vertex_buffer(0, vb.slice(..));
                    pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..self.ground_indices, 0, 0..1);
                }
            }
        }

        // 3. Optional depth prepass for instances (writes reversed-Z depth with GreaterEqual).
        if cfg.prepass {
            let ts = use_ts.then(|| wgpu::RenderPassTimestampWrites {
                query_set: self.query_set.as_ref().unwrap(),
                beginning_of_pass_write_index: Some(2),
                end_of_pass_write_index: Some(3),
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("instancing-prepass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: ts,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.prepass_pipe);
            pass.set_bind_group(0, draw_bg0, &[]);
            self.encode_instance_draws(&mut pass, meshes, cfg.draw_mode, per_draw_indirect.as_ref());
        }

        // 4. Lit / DebugKind pass (Equal depth test if prepass ran, GreaterEqual + write if not).
        {
            let ts = use_ts.then(|| wgpu::RenderPassTimestampWrites {
                query_set: self.query_set.as_ref().unwrap(),
                beginning_of_pass_write_index: Some(4),
                end_of_pass_write_index: Some(5),
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("instancing-lit-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.color_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: ts,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(if cfg.prepass { &self.lit_prepass_pipe } else { &self.lit_no_prepass_pipe });
            pass.set_bind_group(0, draw_bg0, &[]);
            self.encode_instance_draws(&mut pass, meshes, cfg.draw_mode, per_draw_indirect.as_ref());
        }

        if use_ts {
            let qs = self.query_set.as_ref().unwrap();
            let res = self.query_resolve_buf.as_ref().unwrap();
            let read = self.query_read_buf.as_ref().unwrap();
            encoder.resolve_query_set(qs, 0..6, res, 0);
            encoder.copy_buffer_to_buffer(res, 0, read, 0, 6 * 8);
        }

        ctx.queue.submit([encoder.finish()]);

        // Read back timestamps if enabled.
        let (gpu_cull_ms, gpu_prepass_ms, gpu_draw_ms) = if use_ts {
            let ticks = self.read_timestamps(ctx);
            let period = f64::from(ctx.queue.get_timestamp_period());
            let delta = |a: u64, b: u64| {
                let d = b.saturating_sub(a);
                (d > 0).then(|| d as f64 * period / 1.0e6)
            };
            let cull_ms = if cfg.draw_mode == InstanceDrawMode::Indirect { delta(ticks[0], ticks[1]) } else { None };
            let pre_ms = if cfg.prepass { delta(ticks[2], ticks[3]) } else { None };
            let draw_ms = delta(ticks[4], ticks[5]);
            (cull_ms, pre_ms, draw_ms)
        } else {
            (None, None, None)
        };

        let indirect = per_draw_indirect.unwrap_or_else(|| self.read_indirect_args(ctx));
        let visible_instances: u64 = indirect.iter().map(|a| u64::from(a.instance_count)).sum();
        let triangles_drawn: u64 = indirect.iter().map(|a| u64::from(a.instance_count) * u64::from(a.index_count / 3)).sum();

        let overdraw = if cfg.measure_overdraw { Some(self.measure_overdraw(ctx, cfg, &indirect)) } else { None };

        let counters = InstancePathCounters {
            submitted_instances: u64::from(self.instance_count),
            visible_instances,
            culled_instances: u64::from(self.instance_count).saturating_sub(visible_instances),
            indirect_draws: if cfg.draw_mode == InstanceDrawMode::Indirect { INSTANCE_KIND_COUNT as u64 } else { 0 },
            prepass_draws: if cfg.prepass { INSTANCE_KIND_COUNT as u64 } else { 0 },
            triangles_drawn,
            overdraw_fragments: overdraw.map_or(0, |o| o.total_shaded_fragments),
            covered_pixels: overdraw.map_or(0, |o| o.covered_pixels),
            gpu_cull_ms,
            gpu_prepass_ms,
            gpu_draw_ms,
        };

        InstancingFrameResult { counters, overdraw, indirect }
    }

    fn encode_instance_draws<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        meshes: &'a [GpuMesh; INSTANCE_KIND_COUNT],
        draw_mode: InstanceDrawMode,
        per_draw_indirect: Option<&[IndirectArgs; INSTANCE_KIND_COUNT]>,
    ) {
        for (k, mesh) in meshes.iter().enumerate() {
            pass.set_bind_group(1, &self.kind_bgs[k], &[]);
            pass.set_vertex_buffer(0, mesh.vb.slice(..));
            pass.set_index_buffer(mesh.ib.slice(..), wgpu::IndexFormat::Uint32);
            match draw_mode {
                InstanceDrawMode::Indirect => {
                    pass.draw_indexed_indirect(&self.indirect_buf, (k * 20) as u64);
                }
                InstanceDrawMode::PerDraw => {
                    let args = per_draw_indirect.expect("per-draw args")[k];
                    if args.instance_count > 0 {
                        // Submit per-instance explicit draws so PerDraw exercises the exact non-indirect reference path.
                        for i in 0..args.instance_count {
                            pass.draw_indexed(0..args.index_count, 0, i..i + 1);
                        }
                    }
                }
            }
        }
    }

    /// Measure exact `R16Float` additive shaded and rasterized overdraw for the last culled frame (never alters color_tex).
    fn measure_overdraw(
        &self,
        ctx: &GpuContext,
        cfg: &InstancingRenderConfig,
        indirect: &[IndirectArgs; INSTANCE_KIND_COUNT],
    ) -> InstanceOverdrawStats {
        let meshes = self.meshes(cfg.grass_mode);
        let draw_bg0 = self.draw_bg0.as_ref().expect("cell uploaded");
        let (w, h) = self.size;
        let tmp_depth = ctx.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("instancing-count-depth"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let tmp_depth_view = tmp_depth.create_view(&Default::default());

        let mut encoder = ctx.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("instancing-overdraw") });
        // Clear depth to 0.0 and seed with ground-plane depth when `cfg.draw_ground` is enabled,
        // matching `render()` so underground embed skirts and terrain-occluded instances are excluded.
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("instancing-overdraw-ground"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &tmp_depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if cfg.draw_ground {
                if let (Some(vb), Some(ib)) = (&self.ground_vb, &self.ground_ib) {
                    pass.set_pipeline(&self.ground_depth_pipe);
                    pass.set_bind_group(0, &self.ground_bg, &[]);
                    pass.set_vertex_buffer(0, vb.slice(..));
                    pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..self.ground_indices, 0, 0..1);
                }
            }
        }
        if cfg.prepass {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("instancing-overdraw-prepass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &tmp_depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.prepass_pipe);
            pass.set_bind_group(0, draw_bg0, &[]);
            self.encode_instance_draws(&mut pass, meshes, InstanceDrawMode::Indirect, Some(indirect));
        }

        // Shaded fragment count (with Equal if prepass ran, GreaterEqual+write if not).
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("instancing-overdraw-shaded"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.count_shaded_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &tmp_depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(if cfg.prepass { &self.count_prepass_pipe } else { &self.count_no_prepass_pipe });
            pass.set_bind_group(0, draw_bg0, &[]);
            self.encode_instance_draws(&mut pass, meshes, InstanceDrawMode::Indirect, Some(indirect));
        }

        // Rasterized fragment count (no depth test).
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("instancing-overdraw-raster"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.count_raster_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.count_raster_pipe);
            pass.set_bind_group(0, draw_bg0, &[]);
            self.encode_instance_draws(&mut pass, meshes, InstanceDrawMode::Indirect, Some(indirect));
        }

        ctx.queue.submit([encoder.finish()]);

        let shaded = read_r16(ctx, &self.count_shaded_tex, w, h);
        let raster = read_r16(ctx, &self.count_raster_tex, w, h);
        summarize_overdraw(&shaded, &raster)
    }

    fn read_timestamps(&self, ctx: &GpuContext) -> [u64; 6] {
        let read = self.query_read_buf.as_ref().unwrap();
        let slice = read.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
        rx.recv().unwrap().unwrap();
        let data = slice.get_mapped_range().expect("mapped buffer range");
        let mut out = [0u64; 6];
        for (i, &chunk) in data.as_chunks::<8>().0.iter().take(6).enumerate() {
            out[i] = u64::from_le_bytes(chunk);
        }
        drop(data);
        read.unmap();
        out
    }

    /// Read back the rendered RGBA8 colour target.
    pub fn read_color(&self, ctx: &GpuContext) -> RgbaFrame {
        read_rgba8(ctx, &self.color_tex, self.size.0, self.size.1)
    }

    /// Read back the rendered reversed-Z `Depth32Float` buffer.
    pub fn read_depth(&self, ctx: &GpuContext) -> Vec<f32> {
        read_texels::<4>(ctx, &self.depth_tex, wgpu::TextureAspect::DepthOnly, self.size.0, self.size.1)
            .into_iter()
            .map(f32::from_le_bytes)
            .collect()
    }

    /// IC8 layer-1 shadow half- and quarter-resolution depth-aware upsample silhouette edge-flicker check:
    /// runs the production `resolve::upsample_shader()` on dense grass depth across two sub-pixel shifted frames.
    pub fn run_ic8_shadow_upsample_check(
        &self,
        ctx: &GpuContext,
        cell: &InstanceCell,
        camera: &Camera,
        sun_dir: Vec3,
        grass_mode: GrassRenderMode,
    ) -> Ic8ShadowUpsampleReport {
        let cfg = InstancingRenderConfig {
            grass_mode,
            draw_mode: InstanceDrawMode::Indirect,
            view: InstanceView::Lit,
            prepass: true,
            transmission_on: true,
            draw_ground: true,
            sun_dir,
            fade_start_m: DEFAULT_FADE_START_M,
            fade_end_m: DEFAULT_FADE_END_M,
            measure_overdraw: false,
            measure_gpu_time: false,
        };
        // Frame 0: base camera. Frame 1: subtle 2 cm lateral step (~sub-pixel shift at grass bed) simulating flight motion.
        let mut cam1 = *camera;
        cam1.position.0 = cam1.position.0 + cell.east * 0.02;

        self.render(ctx, cell, camera, &cfg);
        let depth0 = self.read_depth(ctx);
        let half0 = self.run_upsample_pass(ctx, camera, crate::resolve::HALF_RES_SCALE);
        let quarter0 = self.run_upsample_pass(ctx, camera, crate::resolve::QUARTER_RES_SCALE);

        self.render(ctx, cell, &cam1, &cfg);
        let depth1 = self.read_depth(ctx);
        let half1 = self.run_upsample_pass(ctx, &cam1, crate::resolve::HALF_RES_SCALE);
        let quarter1 = self.run_upsample_pass(ctx, &cam1, crate::resolve::QUARTER_RES_SCALE);

        Ic8ShadowUpsampleReport {
            half_res: evaluate_upsample_flicker(
                crate::resolve::HALF_RES_SCALE,
                self.size,
                camera.near_m as f32,
                &depth0,
                &depth1,
                &half0,
                &half1,
            ),
            quarter_res: evaluate_upsample_flicker(
                crate::resolve::QUARTER_RES_SCALE,
                self.size,
                camera.near_m as f32,
                &depth0,
                &depth1,
                &quarter0,
                &quarter1,
            ),
        }
    }

    /// Execute the production layer-1 `resolve::upsample_shader()` against `self.depth_tex` at `march_scale` (`2` or `4`).
    fn run_upsample_pass(&self, ctx: &GpuContext, camera: &Camera, march_scale: u32) -> Vec<f32> {
        let device = &ctx.device;
        let (w, h) = self.size;
        let hw = w.div_ceil(march_scale).max(1);
        let hh = h.div_ceil(march_scale).max(1);
        let near_m = camera.near_m as f32;
        let depth_full = self.read_depth(ctx);

        // Build coarse receiver depth (max reversed-Z depth per scale x scale block) and a synthetic grazing shadow edge.
        let mut half_depth = vec![0.0f32; (hw * hh) as usize];
        let mut half_vis = vec![-1.0f32; (hw * hh) as usize];
        let half_steps = vec![0u32; (hw * hh) as usize];
        for hy in 0..hh {
            for hx in 0..hw {
                let mut best = 0.0f32;
                for j in 0..march_scale {
                    for i in 0..march_scale {
                        let fx = (hx * march_scale + i).min(w - 1);
                        let fy = (hy * march_scale + j).min(h - 1);
                        best = best.max(depth_full[(fy * w + fx) as usize]);
                    }
                }
                let idx = (hy * hw + hx) as usize;
                if best > 0.0 {
                    let z = near_m / best;
                    half_depth[idx] = z;
                    // Grazing 2-degree shadow boundary crossing the grass field at z = 5.5 m with soft 0.6 m penumbra.
                    let edge = ((z - 5.5) / 0.6).clamp(0.0, 1.0);
                    half_vis[idx] = edge;
                }
            }
        }

        let make_tex_f32 = |label, tw, th, data: &[f32]| {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: tw, height: th, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::R32Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            ctx.queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                slice_as_bytes(data),
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(tw * 4), rows_per_image: Some(th) },
                wgpu::Extent3d { width: tw, height: th, depth_or_array_layers: 1 },
            );
            tex
        };
        let half_vis_tex = make_tex_f32("ic8-half-vis", hw, hh, &half_vis);
        let half_depth_tex = make_tex_f32("ic8-half-depth", hw, hh, &half_depth);
        let half_steps_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ic8-half-steps"),
            size: wgpu::Extent3d { width: hw, height: hh, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R32Uint,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        ctx.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &half_steps_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            slice_as_bytes(&half_steps),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(hw * 4), rows_per_image: Some(hh) },
            wgpu::Extent3d { width: hw, height: hh, depth_or_array_layers: 1 },
        );
        let out_up_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ic8-out-up"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rg32Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });

        // Match `resolve::Resolve` uniform layout exactly (2 * Cam(80B) + dims(16B) + mode(16B) + blend(16B) = 208B).
        #[repr(C)]
        #[derive(Clone, Copy)]
        struct CamU {
            pos: [f32; 4],
            fwd: [f32; 4],
            right: [f32; 4],
            up: [f32; 4],
            k: [f32; 4],
        }
        #[repr(C)]
        #[derive(Clone, Copy)]
        struct ResolveU {
            cur: CamU,
            prev: CamU,
            dims: [u32; 4],
            mode: [u32; 4],
            blend: [f32; 4],
        }
        let cam_u = CamU {
            pos: [0.0; 4],
            fwd: [0.0, 0.0, -1.0, 0.0],
            right: [1.0, 0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0, 0.0],
            k: [1.0, 1.0, near_m, 0.0],
        };
        let ru = ResolveU {
            cur: cam_u,
            prev: cam_u,
            dims: [w, h, hw, hh],
            mode: [0, 0, 1, march_scale],
            blend: [0.0, 0.0, 1.0 / march_scale as f32, 0.0],
        };
        let ru_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ic8-resolve-u"),
            contents: as_bytes(&ru),
            usage: wgpu::BufferUsages::UNIFORM,
        });

        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ic8-upsample"),
            source: wgpu::ShaderSource::Wgsl(crate::resolve::upsample_shader().into()),
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ic8-upsample-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rg32Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ic8-upsample-layout"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let pipe = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("ic8-upsample"),
            layout: Some(&layout),
            module: &module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ic8-upsample-bg"),
            layout: &bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: ru_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.depth_view) },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&half_vis_tex.create_view(&Default::default())),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&half_depth_tex.create_view(&Default::default())),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&half_steps_tex.create_view(&Default::default())),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(&out_up_tex.create_view(&Default::default())),
                },
            ],
        });

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("ic8-upsample") });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("ic8-upsample"), timestamp_writes: None });
            pass.set_pipeline(&pipe);
            pass.set_bind_group(0, &bg, &[]);
            pass.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
        }
        ctx.queue.submit([encoder.finish()]);

        read_texels::<8>(ctx, &out_up_tex, wgpu::TextureAspect::All, w, h)
            .into_iter()
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect()
    }
}

fn summarize_overdraw(shaded: &[u16], raster: &[u16]) -> InstanceOverdrawStats {
    let mut s_cov: Vec<u16> = Vec::new();
    let mut r_cov: Vec<u16> = Vec::new();
    let mut total_s = 0u64;
    let mut total_r = 0u64;
    let mut vis_r = 0u64;
    for (&s, &r) in shaded.iter().zip(raster) {
        total_s += u64::from(s);
        total_r += u64::from(r);
        if s > 0 {
            s_cov.push(s);
            r_cov.push(r);
            vis_r += u64::from(r);
        }
    }
    if s_cov.is_empty() {
        return InstanceOverdrawStats { total_shaded_fragments: total_s, total_rasterized_fragments: total_r, ..Default::default() };
    }
    s_cov.sort_unstable();
    r_cov.sort_unstable();
    let n = s_cov.len();
    InstanceOverdrawStats {
        covered_pixels: n as u64,
        total_shaded_fragments: total_s,
        total_rasterized_fragments: total_r,
        shaded_mean: total_s as f64 / n as f64,
        shaded_p95: s_cov[(n - 1) * 95 / 100],
        shaded_max: *s_cov.last().unwrap(),
        rasterized_mean: vis_r as f64 / n as f64,
        rasterized_p95: r_cov[(n - 1) * 95 / 100],
        rasterized_max: *r_cov.last().unwrap(),
    }
}

fn evaluate_upsample_flicker(
    march_scale: u32,
    size: (u32, u32),
    near_m: f32,
    depth0: &[f32],
    depth1: &[f32],
    vis0: &[f32],
    vis1: &[f32],
) -> Ic8UpsampleScaleStats {
    let (w, h) = (size.0 as usize, size.1 as usize);
    let mut grass_pixels = 0usize;
    let mut fallback_pixels = 0usize;
    let mut diffs: Vec<f64> = Vec::new();
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let idx = y * w + x;
            let d0 = depth0[idx];
            let d1 = depth1[idx];
            if d0 <= 0.0 || d1 <= 0.0 {
                continue;
            }
            let z0 = near_m / d0;
            // Foreground grass bed region (1.5 m .. 16 m).
            if !(1.5..=16.0).contains(&z0) {
                continue;
            }
            grass_pixels += 1;
            let v0 = vis0[idx];
            let v1 = vis1[idx];
            if v0 < 0.0 || v1 < 0.0 {
                fallback_pixels += 1;
                continue;
            }
            // Silhouette edge: strong depth jump against any 4-neighbour.
            let is_edge = [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)].iter().any(|&(nx, ny)| {
                let dn = depth0[ny * w + nx];
                dn <= 0.0 || ((near_m / dn) - z0).abs() > 0.12 * z0
            });
            if is_edge {
                diffs.push(f64::from((v0 - v1).abs()));
            }
        }
    }
    if diffs.is_empty() {
        return Ic8UpsampleScaleStats { march_scale, grass_pixels, fallback_pixels, ..Default::default() };
    }
    diffs.sort_by(|a, b| a.total_cmp(b));
    let n = diffs.len();
    let mean = diffs.iter().sum::<f64>() / n as f64;
    Ic8UpsampleScaleStats {
        march_scale,
        grass_pixels,
        silhouette_pixels: n,
        fallback_pixels,
        flicker_mean: mean,
        flicker_p95: diffs[(n - 1) * 95 / 100],
        flicker_p99: diffs[(n - 1) * 99 / 100],
        flicker_max: diffs[n - 1],
    }
}

fn read_r16(ctx: &GpuContext, texture: &wgpu::Texture, w: u32, h: u32) -> Vec<u16> {
    read_texels::<2>(ctx, texture, wgpu::TextureAspect::All, w, h)
        .into_iter()
        .map(|px| f16_bits_to_f32(u16::from_le_bytes(px)).round() as u16)
        .collect()
}

fn read_texels<const N: usize>(ctx: &GpuContext, texture: &wgpu::Texture, aspect: wgpu::TextureAspect, w: u32, h: u32) -> Vec<[u8; N]> {
    let unpadded = w * N as u32;
    let padded = unpadded.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let staging = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("instancing-read-texels"),
        size: u64::from(padded) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = ctx.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("instancing-read-texels") });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect },
        wgpu::TexelCopyBufferInfo {
            buffer: &staging,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded), rows_per_image: Some(h) },
        },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    ctx.queue.submit([encoder.finish()]);
    let slice = staging.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
    rx.recv().unwrap().unwrap();
    let data = slice.get_mapped_range().expect("mapped texels range");
    let mut out = Vec::with_capacity((w * h) as usize);
    for row in 0..h as usize {
        let row_bytes = &data[row * padded as usize..row * padded as usize + unpadded as usize];
        for &px in row_bytes.as_chunks::<N>().0 {
            out.push(px);
        }
    }
    drop(data);
    staging.unmap();
    out
}
