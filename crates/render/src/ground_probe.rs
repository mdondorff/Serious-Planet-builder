//! Compute-entry probes of the ground shading's functions (REND-074): the product module (`compact_terrain_shader`) is compiled with extra compute entries that call the
//! shader's own `material_weights`, `tile_drivers` and `tile_channels`, so a tier-B test compares the real code with its f64 twin (owner 2026-12-07, P3). The probes bind
//! the Globals uniform of the shader (the curve table of the look), one tile reference and one block slot, exactly as the draw does.

use crate::lit::read_buffer_bytes;
use crate::terrain::GLOBALS_BYTES;
use crate::GpuContext;
use planet_generators::compact::{SLOT_CHANNEL_OFFSET, SLOT_CLIMATE_OFFSET, SLOT_DRIVER_OFFSET, SLOT_TEXEL_OFFSET};

/// Texels of the driver block and of the channel block of a slot.
const TEXELS: usize = 81;
/// Byte offset of the material curve table in the globals (a drift of the layout is caught by the oracle itself: the weights would not match the twin; the module is not gated by a feature because the probes need the product crate's private shader text and cost nothing unless called) (view-projection, range, mode, extra, the albedo table and the detail vec4).
const MATERIALS_OFFSET: usize = 96 + 16 + 16 * planet_frame::look::shading::ALBEDO_VEC4S + 16;
/// f32 words of one probe record (five `vec4`).
const RECORD: usize = 20;
/// Inputs of one weights probe: `ia`, `ib` and `ic` of `material_weights` (the last as two lanes).
pub const WEIGHT_INPUTS: usize = 10;

const PROBE_SOURCE: &str = r#"
struct WProbe { a: vec4<f32>, b: vec4<f32>, c: vec4<f32>, d: vec4<f32>, e: vec4<f32> };
struct TProbe { uv: vec4<f32> };
@group(0) @binding(8) var<storage, read> w_probes: array<WProbe>;
@group(0) @binding(9) var<storage, read_write> results: array<vec4<f32>>;

@compute @workgroup_size(1)
fn probe_weights(@builtin(global_invocation_id) id: vec3<u32>) {
    let p = w_probes[id.x];
    let w = material_weights(p.a, p.b, p.c.xy);
    results[id.x * 2u] = w.a;
    results[id.x * 2u + 1u] = vec4<f32>(w.b, 0.0, 0.0);
}

fn probe_in(uv: vec2<f32>) -> VsOut {
    return VsOut(vec4<f32>(0.0), vec3<f32>(0.0, 0.0, 1.0), 0.0, 0.0, vec3<f32>(0.0), 0.0, 0u, uv);
}

@compute @workgroup_size(1)
fn probe_blend_normal(@builtin(global_invocation_id) id: vec3<u32>) {
    // the record: a the tile coordinates and the morph factor
    let p = w_probes[id.x];
    results[id.x * 2u] = vec4<f32>(blend_normal_at(0u, p.a.xy, p.a.z), 0.0);
    results[id.x * 2u + 1u] = vec4<f32>(0.0);
}

@compute @workgroup_size(1)
fn probe_octave(@builtin(global_invocation_id) id: vec3<u32>) {
    // the record: a the integer cell (an exact f32 number, |cell| < 2^24), b the fraction, c the tile-local offset, d the plane weights, e the footprint, the shift and the salt
    let p = w_probes[id.x];
    results[id.x * 2u] = gd_octave(vec3<i32>(p.a.xyz), p.b.xyz, p.c.xyz, p.e.x, u32(p.e.y), u32(p.e.z), p.d.xyz);
    results[id.x * 2u + 1u] = vec4<f32>(0.0);
}

@compute @workgroup_size(1)
fn probe_endpoint(@builtin(global_invocation_id) id: vec3<u32>) {
    // the record: a the weights of rock, sand, grass and soil, b the weights of scree and wet ground, the footprint and the view, c the normal
    let p = w_probes[id.x];
    results[id.x * 2u] = vec4<f32>(endpoint_colour(u32(p.b.w), p.a, p.b.xy, p.c.xyz, p.b.z), 1.0);
    results[id.x * 2u + 1u] = vec4<f32>(0.0);
}

@compute @workgroup_size(1)
fn probe_climate(@builtin(global_invocation_id) id: vec3<u32>) {
    // the record: a holds the tile coordinates and the fragment's height above the datum (the globals' water level extra.x is the caller's: it must not move the temperature)
    let p = w_probes[id.x];
    var f = probe_in(p.a.xy);
    f.height = p.a.z;
    let c = tile_climate(f);
    results[id.x * 2u] = vec4<f32>(c, 0.0, 0.0);
    results[id.x * 2u + 1u] = vec4<f32>(0.0);
}

@compute @workgroup_size(1)
fn probe_atlas(@builtin(global_invocation_id) id: vec3<u32>) {
    // the record: a the tile coordinates and the morph factor; the node is the record's own (its tile reference lane y holds the slot word)
    let p = w_probes[id.x];
    var f = probe_in(p.a.xy);
    f.node_index = id.x;
    f.morph = p.a.z;
    let c = atlas_cells(f);
    results[id.x * 2u] = c;
    results[id.x * 2u + 1u] = vec4<f32>(tile_channels(f, c), 0.0, 0.0);
}

// The atlas read of S-GroundTex-2 E4 as it was merged (#1941), frozen for the bit-equality oracle of the one-read form (REND-079): it read the own cells always and the quadrant whenever the node blends.
fn atlas_cells_e4(in: VsOut) -> vec4<f32> {
    let word = tile_refs[in.node_index].y;
    if ((word & 0x80000000u) == 0u) {
        return vec4<f32>(0.0);
    }
    let fine = atlas_read(word, in.aux);
    if (fine.w < 0.5) {
        return fine;
    }
    if ((word & 0x1000000u) != 0u) {
        let coarse = atlas_quadrant(word, in.aux);
        if (coarse.w > 0.5) {
            return vec4<f32>(mix(fine.xyz, coarse.xyz, in.morph), 1.0);
        }
    }
    return fine;
}

@compute @workgroup_size(1)
fn probe_atlas_e4(@builtin(global_invocation_id) id: vec3<u32>) {
    let p = w_probes[id.x];
    var f = probe_in(p.a.xy);
    f.node_index = id.x;
    f.morph = p.a.z;
    let c = atlas_cells_e4(f);
    results[id.x * 2u] = c;
    results[id.x * 2u + 1u] = vec4<f32>(tile_channels(f, c), 0.0, 0.0);
}

// An i32 sent as two exact f32 halves (the high 16 bits signed, the low 16 bits), so no bit pattern of the record is a NaN a load might change.
fn probe_i32(hi: f32, lo: f32) -> i32 {
    return (i32(hi) << 16u) | i32(lo);
}

@compute @workgroup_size(1)
fn probe_breakup_hash(@builtin(global_invocation_id) id: vec3<u32>) {
    // the record: a the cells (i, j) as halves, b.x the plane, b.y the salt; the hash comes back as two exact halves
    let p = w_probes[id.x];
    let x = breakup_hash(probe_i32(p.a.x, p.a.y), probe_i32(p.a.z, p.a.w), u32(p.b.x), u32(p.b.y));
    results[id.x * 2u] = vec4<f32>(f32(x >> 16u), f32(x & 0xffffu), 0.0, 0.0);
    results[id.x * 2u + 1u] = vec4<f32>(0.0);
}

@compute @workgroup_size(1)
fn probe_breakup_octave(@builtin(global_invocation_id) id: vec3<u32>) {
    // the record: a the cells (cu, cv) as halves, b the fractions, the plane and the shift, c.x the salt; back: the value and the octave's cell (exact below 2^24)
    let p = w_probes[id.x];
    let o = breakup_octave(probe_i32(p.a.x, p.a.y), probe_i32(p.a.z, p.a.w), p.b.x, p.b.y, u32(p.b.z), u32(p.b.w), u32(p.c.x));
    results[id.x * 2u] = vec4<f32>(o.x, f32(bitcast<i32>(o.y)), f32(bitcast<i32>(o.z)), 0.0);
    results[id.x * 2u + 1u] = vec4<f32>(0.0);
}

@compute @workgroup_size(1)
fn probe_breakup(@builtin(global_invocation_id) id: vec3<u32>) {
    // the record: a the direction, b and c.xy the anchor cells as halves, d the offset in cells
    let p = w_probes[id.x];
    let c = vec3<i32>(probe_i32(p.b.x, p.b.y), probe_i32(p.b.z, p.b.w), probe_i32(p.c.x, p.c.y));
    results[id.x * 2u] = vec4<f32>(breakup_from_cells(p.a.xyz, c, p.d.xyz), 0.0, 0.0, 0.0);
    results[id.x * 2u + 1u] = vec4<f32>(0.0);
}

@compute @workgroup_size(1)
fn probe_surface_weights(@builtin(global_invocation_id) id: vec3<u32>) {
    // the record: a, b and c.xyz the driver vector, d.x the rule word, d.y the chunk of eight weights this invocation writes
    let p = w_probes[id.x];
    let v = array<f32, 11>(p.a.x, p.a.y, p.a.z, p.a.w, p.b.x, p.b.y, p.b.z, p.b.w, p.c.x, p.c.y, p.c.z);
    var w = material_weights_of(v, u32(p.d.x));
    let k = u32(p.d.y) * 8u;
    results[id.x * 2u] = vec4<f32>(w[k], w[k + 1u], w[k + 2u], w[k + 3u]);
    results[id.x * 2u + 1u] = vec4<f32>(w[k + 4u], w[k + 5u], w[k + 6u], w[k + 7u]);
}

@compute @workgroup_size(1)
fn probe_material_node(@builtin(global_invocation_id) id: vec3<u32>) {
    // the record: a.xyz the offset from the node's origin, a.w the fragment's height, b.xyz the fragment's up, b.w its fill depth, c.x a lake's level and c.y its cover (REND-092's lake
    // term, no atlas read); the node and its tile reference are the record's own
    let p = w_probes[id.x];
    let word = tile_refs[id.x].w;
    results[id.x * 2u] = vec4<f32>(material_offset(id.x, p.a.xyz), material_breakup(id.x, p.a.xyz, p.b.xyz));
    results[id.x * 2u + 1u] = vec4<f32>(material_liquid(word, p.a.w, p.b.w), f32(material_rule(word)), material_lake_depth(p.c.x, p.a.w, p.c.y), 0.0);
}

@compute @workgroup_size(1)
fn probe_material_shade(@builtin(global_invocation_id) id: vec3<u32>) {
    // the record: a, b and c.xyz the driver vector, d.x the rule word; back: the mean albedo and roughness, the three largest weights and the dominant slot
    let p = w_probes[id.x];
    let v = array<f32, 11>(p.a.x, p.a.y, p.a.z, p.a.w, p.b.x, p.b.y, p.b.z, p.b.w, p.c.x, p.c.y, p.c.z);
    let ms = material_shade(v, u32(p.d.x));
    results[id.x * 2u] = vec4<f32>(ms.albedo, ms.rough);
    results[id.x * 2u + 1u] = vec4<f32>(ms.top, f32(ms.dominant));
}

// spike/sm-spillfree (S-GroundTex-4 E1): the spill-free function's compute entries (SM-O4, SM-O5).
@compute @workgroup_size(1)
fn probe_sm_mean(@builtin(global_invocation_id) id: vec3<u32>) {
    // the record: a, b and c.xyz the driver vector (WDEF-021's order), d.x the rule word; back: the mean appearance, then the top two as (slot bits, weight)
    let p = w_probes[id.x];
    let m = sm_mean(p.a, p.b, vec4<f32>(p.c.xyz, 0.0), u32(p.d.x));
    results[id.x * 2u] = m.acc;
    results[id.x * 2u + 1u] = vec4<f32>(bitcast<f32>(m.id0), m.w0, bitcast<f32>(m.id1), m.w1);
}

@compute @workgroup_size(1)
fn probe_sm_trap(@builtin(global_invocation_id) id: vec3<u32>) {
    // the record: a the encoded trapezoid, b.x the input
    let p = w_probes[id.x];
    results[id.x * 2u] = vec4<f32>(sm_trap(p.a, p.b.x), 0.0, 0.0, 0.0);
    results[id.x * 2u + 1u] = vec4<f32>(0.0);
}

// REND-091 (TEST-232): the function's weights summed per layer, and the blend of the two largest sets.
@compute @workgroup_size(1)
fn probe_sm_sets(@builtin(global_invocation_id) id: vec3<u32>) {
    // the record as probe_sm_mean's; back: the layer sums 0 to 3 and 4 to 7
    let p = w_probes[id.x];
    let m = sm_mean(p.a, p.b, vec4<f32>(p.c.xyz, 0.0), u32(p.d.x));
    results[id.x * 2u] = m.l0;
    results[id.x * 2u + 1u] = m.l1;
}

@compute @workgroup_size(1)
fn probe_sm_blend(@builtin(global_invocation_id) id: vec3<u32>) {
    // the record: a and b the layer sums 0 to 3 and 4 to 7; back: the per-layer weights after the fade
    let p = w_probes[id.x];
    let b = sm_set_blend(p.a, p.b);
    results[id.x * 2u] = b.w0;
    results[id.x * 2u + 1u] = b.w1;
}

@compute @workgroup_size(1)
fn probe_drivers(@builtin(global_invocation_id) id: vec3<u32>) {
    let p = w_probes[id.x];
    let cells = atlas_cells(probe_in(p.a.xy));
    let d = tile_drivers(probe_in(p.a.xy), cells);
    let c = tile_channels(probe_in(p.a.xy), cells);
    results[id.x * 2u] = vec4<f32>(d, 0.0);
    results[id.x * 2u + 1u] = vec4<f32>(c, 0.0, 0.0);
}
"#;

fn bytes_of(words: &[f32]) -> Vec<u8> {
    words.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// Dispatch the entry `entry` once per record of `records` (20 f32 each), over `globals` (the shader's Globals uniform) and the block `block` (one slot as words, the tile reference
/// naming its first word), and read the two `vec4` results of each record.
fn run(ctx: &GpuContext, entry: &str, globals: &[u8], block: &[u32], records: &[f32], count: usize) -> Vec<[[f32; 4]; 2]> {
    run_with(ctx, 32, entry, globals, block, records, count, &Extra::default())
}

/// What a probe may bring beyond the globals, the block and the records: the tile references (four words each, lane y the atlas slot word; one entry of zeros when empty) and the atlas texture (`width` x `height` Rgba8 texels; a
/// 1 x 1 zero texel when empty).
#[derive(Default)]
struct Extra {
    refs: Vec<u32>,
    atlas: Option<(Vec<u8>, u32, u32)>,
    /// The surface material table's uniform (REND-080, `material::pack_table`); zeros when absent.
    material: Option<Vec<u8>>,
    /// The node records (`terrain::node_record_bytes`), one per probe record for the probes that read their node; one zero record when absent.
    nodes: Option<Vec<u8>>,
    /// The rain map (REND-097): its cells and its codes, uploaded as the renderer does; one zero node a face when absent.
    rain: Option<(u32, Vec<u16>)>,
    /// SPIKE-161 (b): the module's `sm_mean` generated from this packed table.
    gen_table: Option<Vec<u8>>,
}

/// [`run`] with the product module built for tiles of `cells` cells and the extras.
#[allow(clippy::too_many_arguments)]
fn run_with(
    ctx: &GpuContext,
    cells: u32,
    entry: &str,
    globals: &[u8],
    block: &[u32],
    records: &[f32],
    count: usize,
    extra: &Extra,
) -> Vec<[[f32; 4]; 2]> {
    use wgpu::util::DeviceExt;
    let device = &ctx.device;
    let init = |label: &str, contents: &[u8], usage| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents, usage })
    };
    let globals_buffer = init("ground-probe-globals", globals, wgpu::BufferUsages::UNIFORM);
    let probes = init("ground-probe-records", &bytes_of(records), wgpu::BufferUsages::STORAGE);
    let refs: Vec<u8> =
        if extra.refs.is_empty() { vec![0u32; 4] } else { extra.refs.clone() }.iter().flat_map(|v| v.to_le_bytes()).collect();
    let refs_buffer = init("ground-probe-tile-refs", &refs, wgpu::BufferUsages::STORAGE);
    let block_bytes: Vec<u8> = block.iter().flat_map(|v| v.to_le_bytes()).collect();
    let block_buffer = init("ground-probe-block", &block_bytes, wgpu::BufferUsages::STORAGE);
    let out_bytes = (count * 32) as u64;
    let results = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ground-probe-results"),
        size: out_bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let mut source = format!("{}\n{PROBE_SOURCE}", crate::compact_terrain_shader(cells));
    if let Some(t) = &extra.gen_table {
        source = crate::material::with_generated_sm_mean(&source, t);
    }
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("ground-probe"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let entry_layout = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::COMPUTE, ty, count: None };
    let storage = |read_only| wgpu::BindingType::Buffer {
        ty: wgpu::BufferBindingType::Storage { read_only },
        has_dynamic_offset: false,
        min_binding_size: None,
    };
    let bgl0 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("ground-probe-0"),
        entries: &[
            entry_layout(
                0,
                wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            ),
            entry_layout(
                7,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            entry_layout(
                16,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2Array,
                    multisampled: false,
                },
            ),
            entry_layout(1, storage(true)),
            entry_layout(8, storage(true)),
            entry_layout(9, storage(false)),
            entry_layout(
                10,
                wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            ),
        ],
    });
    let bgl1 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("ground-probe-1"),
        entries: &[entry_layout(0, storage(true))],
    });
    let bgl2 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("ground-probe-2"),
        entries: &[entry_layout(0, storage(true))],
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("ground-probe"),
        bind_group_layouts: &[Some(&bgl0), Some(&bgl1), Some(&bgl2)],
        immediate_size: 0,
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("ground-probe"),
        layout: Some(&layout),
        module: &module,
        entry_point: Some(entry),
        // The surface material function is compiled in (REND-080: the product pipelines leave it out unless the plan carries the part).
        compilation_options: wgpu::PipelineCompilationOptions { constants: &[("SURFACE_MATERIAL", 1.0)], ..Default::default() },
        cache: None,
    });
    let bind = |label, layout: &wgpu::BindGroupLayout, entries: &[wgpu::BindGroupEntry]| {
        device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(label), layout, entries })
    };
    let (atlas_bytes, atlas_w, atlas_h) = extra.atlas.clone().unwrap_or((vec![0u8; 4], 1, 1));
    let atlas = device.create_texture_with_data(
        &ctx.queue,
        &wgpu::TextureDescriptor {
            label: Some("ground-probe-atlas"),
            size: wgpu::Extent3d { width: atlas_w, height: atlas_h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        &atlas_bytes,
    );
    let atlas_view = atlas.create_view(&wgpu::TextureViewDescriptor::default());
    let (rain_edge, rain_codes) = extra.rain.as_ref().map_or((1, vec![0u16; 6]), |(cells, codes)| (cells + 1, codes.clone()));
    let rain = device.create_texture_with_data(
        &ctx.queue,
        &wgpu::TextureDescriptor {
            label: Some("ground-probe-rain-map"),
            size: wgpu::Extent3d { width: rain_edge, height: rain_edge, depth_or_array_layers: 6 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        &rain_codes.iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<u8>>(),
    );
    let rain_view =
        rain.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
    let material_bytes = extra.material.clone().unwrap_or_else(|| vec![0u8; crate::material::MATERIAL_TABLE_BYTES]);
    let material_buffer = init("ground-probe-material", &material_bytes, wgpu::BufferUsages::UNIFORM);
    let node_bytes = extra.nodes.clone().unwrap_or_else(|| vec![0u8; crate::terrain::NODE_BYTES as usize]);
    let nodes_buffer = init("ground-probe-nodes", &node_bytes, wgpu::BufferUsages::STORAGE);
    let bind0 = bind(
        "ground-probe-0",
        &bgl0,
        &[
            wgpu::BindGroupEntry { binding: 0, resource: globals_buffer.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: nodes_buffer.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(&atlas_view) },
            wgpu::BindGroupEntry { binding: 16, resource: wgpu::BindingResource::TextureView(&rain_view) },
            wgpu::BindGroupEntry { binding: 8, resource: probes.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 9, resource: results.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 10, resource: material_buffer.as_entire_binding() },
        ],
    );
    let bind1 = bind("ground-probe-1", &bgl1, &[wgpu::BindGroupEntry { binding: 0, resource: refs_buffer.as_entire_binding() }]);
    let bind2 = bind("ground-probe-2", &bgl2, &[wgpu::BindGroupEntry { binding: 0, resource: block_buffer.as_entire_binding() }]);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("ground-probe") });
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("ground-probe"), timestamp_writes: None });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bind0, &[]);
        pass.set_bind_group(1, &bind1, &[]);
        pass.set_bind_group(2, &bind2, &[]);
        pass.dispatch_workgroups(count as u32, 1, 1);
    }
    ctx.queue.submit([encoder.finish()]);
    let data = read_buffer_bytes(ctx, &results, out_bytes);
    let f = |c: &[u8; 32], i: usize| f32::from_le_bytes([c[4 * i], c[4 * i + 1], c[4 * i + 2], c[4 * i + 3]]);
    data.as_chunks::<32>().0.iter().map(|c| [[f(c, 0), f(c, 1), f(c, 2), f(c, 3)], [f(c, 4), f(c, 5), f(c, 6), f(c, 7)]]).collect()
}

/// Evaluate the terrain shader's `material_weights` at `inputs` (the ten inputs of `look::materials::Input`, as f32) over `table` (the curve table, `MaterialParams::to_words`):
/// the six weights of each, in the order of the table (rock, sand, grass, soil, scree, wet).
pub fn probe_look_material_weights(ctx: &GpuContext, table: &[f32], inputs: &[[f32; WEIGHT_INPUTS]]) -> Vec<[f32; 6]> {
    assert_eq!(table.len(), planet_frame::look::materials::MATERIAL_VEC4S * 4, "the curve table is MATERIAL_VEC4S words");
    let mut globals = vec![0u8; GLOBALS_BYTES as usize];
    globals[MATERIALS_OFFSET..MATERIALS_OFFSET + table.len() * 4].copy_from_slice(&bytes_of(table));
    let mut records: Vec<f32> = Vec::with_capacity(inputs.len() * RECORD);
    for i in inputs {
        // ia: slope cosine, height, temperature, precipitation; ib: surface type and the three driver slots; ic: fill and erosion depth.
        records.extend([i[0], i[1], i[2], i[3], i[4], i[5], i[6], i[7], i[8], i[9], 0.0, 0.0]);
        records.resize(records.len() + RECORD - 12, 0.0);
    }
    run(ctx, "probe_weights", &globals, &[0u32; 4], &records, inputs.len())
        .into_iter()
        .map(|r| [r[0][0], r[0][1], r[0][2], r[0][3], r[1][0], r[1][1]])
        .collect()
}

/// The driver and channel reads of the compact tile's shader at tile coordinates: `(soil depth m, moisture, insolation)` and `(fill depth m, erosion depth m)`.
pub type TileReads = ([f32; 3], [f32; 2]);

/// Evaluate the shader's `tile_drivers` and `tile_channels` over a slot whose driver block holds `drivers` and whose channel block holds `channels` (the words of GEN-074 and
/// GEN-126), at each `(u, v)` of `positions` (the vertex output `aux`).
pub fn probe_tile_reads(ctx: &GpuContext, drivers: &[u32; TEXELS], channels: &[u32; TEXELS], positions: &[[f32; 2]]) -> Vec<TileReads> {
    let mut block = vec![0u32; (SLOT_TEXEL_OFFSET / 4) as usize];
    let (d0, c0) = ((SLOT_DRIVER_OFFSET / 4) as usize, (SLOT_CHANNEL_OFFSET / 4) as usize);
    block[d0..d0 + TEXELS].copy_from_slice(drivers);
    block[c0..c0 + TEXELS].copy_from_slice(channels);
    let mut records: Vec<f32> = Vec::with_capacity(positions.len() * RECORD);
    for p in positions {
        records.extend([p[0], p[1], 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        records.resize(records.len() + RECORD - 12, 0.0);
    }
    let globals = vec![0u8; GLOBALS_BYTES as usize];
    run(ctx, "probe_drivers", &globals, &block, &records, positions.len())
        .into_iter()
        .map(|r| ([r[0][0], r[0][1], r[0][2]], [r[1][0], r[1][1]]))
        .collect()
}

/// Evaluate the shader's `blend_normal_at` (REND-078) for tiles of `cells` cells over the slot `slot` (the words of GEN-025, `CompactTile::slot_data`) at each `(u, v, morph)` of `cases`: the blended unit normal.
pub fn probe_blend_normal(ctx: &GpuContext, cells: u32, slot: &[u32], cases: &[[f32; 3]]) -> Vec<[f32; 3]> {
    let mut records: Vec<f32> = Vec::with_capacity(cases.len() * RECORD);
    for c in cases {
        records.extend([c[0], c[1], c[2], 0.0]);
        records.resize(records.len() + RECORD - 4, 0.0);
    }
    let globals = vec![0u8; GLOBALS_BYTES as usize];
    run_with(ctx, cells, "probe_blend_normal", &globals, slot, &records, cases.len(), &Extra::default())
        .into_iter()
        .map(|r| [r[0][0], r[0][1], r[0][2]])
        .collect()
}

/// Evaluate the shader's `tile_climate` (GEN-220) over a slot whose climate block holds `words` (GEN-021: the temperature f16 low, the precipitation f16 high), at each `(u, v, height above the
/// datum in metres)` of `cases`, with the water level `water_level_m` in the globals: `(temperature, precipitation)` of each.
pub fn probe_tile_climate(ctx: &GpuContext, words: &[u32; TEXELS], water_level_m: f32, cases: &[[f32; 3]]) -> Vec<[f32; 2]> {
    let mut block = vec![0u32; (SLOT_TEXEL_OFFSET / 4) as usize];
    let c0 = (SLOT_CLIMATE_OFFSET / 4) as usize;
    block[c0..c0 + TEXELS].copy_from_slice(words);
    let mut records: Vec<f32> = Vec::with_capacity(cases.len() * RECORD);
    for c in cases {
        records.extend([c[0], c[1], c[2], 0.0]);
        records.resize(records.len() + RECORD - 4, 0.0);
    }
    // The water level W sits in extra.x (byte 96, after the view-projection, range and mode): the climate's lapse starts at the datum, so W must not move the temperature.
    let mut globals = vec![0u8; GLOBALS_BYTES as usize];
    globals[96..100].copy_from_slice(&water_level_m.to_le_bytes());
    run(ctx, "probe_climate", &globals, &block, &records, cases.len()).into_iter().map(|r| [r[0][0], r[0][1]]).collect()
}

/// Evaluate the shader's `tile_climate` for a node with the rain word `word` (REND-097, `RainMapPart::word`) over the map `map` and a slot whose climate block is zero, at each `(u, v)` of
/// `cases`: the precipitation in millimetres a year.
pub fn probe_rain_map(ctx: &GpuContext, map: &planet_generators::rain_map::RainMap, word: u32, cases: &[[f32; 2]]) -> Vec<f32> {
    let block = vec![0u32; (SLOT_TEXEL_OFFSET / 4) as usize];
    let mut records: Vec<f32> = Vec::with_capacity(cases.len() * RECORD);
    for c in cases {
        records.extend([c[0], c[1]]);
        records.resize(records.len() + RECORD - 2, 0.0);
    }
    let extra = Extra { refs: vec![0, 0, word, 0], rain: Some((map.cells(), map.codes().to_vec())), ..Extra::default() };
    let globals = vec![0u8; GLOBALS_BYTES as usize];
    run_with(ctx, 32, "probe_climate", &globals, &block, &records, cases.len(), &extra).into_iter().map(|r| r[0][1]).collect()
}

/// One read of the fine-channel atlas (STRM-090): the slot word of the node (lane y of its tile reference), the tile coordinates and the morph factor.
#[derive(Clone, Copy, Debug)]
pub struct AtlasCase {
    pub word: u32,
    pub uv: [f32; 2],
    pub morph: f32,
}

/// Evaluate the shader's `atlas_cells` and `tile_channels` over the atlas texture `texels` (`width` x `height` Rgba8, the slots in the renderer's grid): for each case `((deposit, fill, erosion depth, present), (fill, erosion depth of tile_channels))` in metres.
pub fn probe_atlas_read(ctx: &GpuContext, texels: &[u8], size: (u32, u32), cases: &[AtlasCase]) -> Vec<([f32; 4], [f32; 2])> {
    probe_atlas_entry(ctx, "probe_atlas", texels, size, cases)
}

/// The same over the atlas read of S-GroundTex-2 E4 as merged (`atlas_cells_e4`, frozen in the probe module): the reference of the one-read form's bit-equality oracle (REND-079).
pub fn probe_atlas_read_e4(ctx: &GpuContext, texels: &[u8], size: (u32, u32), cases: &[AtlasCase]) -> Vec<([f32; 4], [f32; 2])> {
    probe_atlas_entry(ctx, "probe_atlas_e4", texels, size, cases)
}

fn probe_atlas_entry(ctx: &GpuContext, entry: &str, texels: &[u8], size: (u32, u32), cases: &[AtlasCase]) -> Vec<([f32; 4], [f32; 2])> {
    let mut records: Vec<f32> = Vec::with_capacity(cases.len() * RECORD);
    let mut refs: Vec<u32> = Vec::with_capacity(cases.len() * 4);
    for c in cases {
        records.extend([c.uv[0], c.uv[1], c.morph, 0.0]);
        records.resize(records.len() + RECORD - 4, 0.0);
        refs.extend([0u32, c.word, 0, 0]);
    }
    let block = vec![0u32; (SLOT_TEXEL_OFFSET / 4) as usize];
    let globals = vec![0u8; GLOBALS_BYTES as usize];
    let extra = Extra { refs, atlas: Some((texels.to_vec(), size.0, size.1)), ..Extra::default() };
    run_with(ctx, 32, entry, &globals, &block, &records, cases.len(), &extra).into_iter().map(|r| (r[0], [r[1][0], r[1][1]])).collect()
}

/// One call of the shader's `gd_octave` (REND-076): the integer cell of the tile origin at 1/32 m, its fraction in cells, the tile-local offset in metres, the plane weights, the footprint in metres, the octave's shift and salt.
#[derive(Clone, Copy, Debug)]
pub struct OctaveCase {
    pub cell: [i32; 3],
    pub frac: [f32; 3],
    pub local: [f32; 3],
    pub ax: [f32; 3],
    pub foot: f32,
    pub shift: u32,
    pub k: u32,
}

/// Evaluate the terrain shader's `gd_octave` (the gradient in xyz and the value in w) for each case: the tier-B oracle of one octave of the ground detail, against `look::detail::octave`.
pub fn probe_detail_octave(ctx: &GpuContext, cases: &[OctaveCase]) -> Vec<[f32; 4]> {
    let mut records: Vec<f32> = Vec::with_capacity(cases.len() * RECORD);
    for c in cases {
        assert!(c.cell.iter().all(|v| v.abs() < (1 << 24)), "a cell of the probe is an exact f32 number: {c:?}");
        records.extend([c.cell[0] as f32, c.cell[1] as f32, c.cell[2] as f32, 0.0]);
        records.extend([c.frac[0], c.frac[1], c.frac[2], 0.0]);
        records.extend([c.local[0], c.local[1], c.local[2], 0.0]);
        records.extend([c.ax[0], c.ax[1], c.ax[2], 0.0]);
        records.extend([c.foot, c.shift as f32, c.k as f32, 0.0]);
    }
    let globals = vec![0u8; GLOBALS_BYTES as usize];
    run(ctx, "probe_octave", &globals, &[0u32; 4], &records, cases.len()).into_iter().map(|r| r[0]).collect()
}

/// One call of the shader's `endpoint_colour` (REND-075): the view (11 material, 12 shading normal, 13 footprint), the six material weights, the normal and the footprint in metres.
#[derive(Clone, Copy, Debug)]
pub struct EndpointCase {
    pub view: u32,
    pub weights: [f32; 6],
    pub normal: [f32; 3],
    pub footprint_m: f32,
}

/// Evaluate the terrain shader's `endpoint_colour` for each case: the tier-B oracle of the endpoint views' colours, against `look::shading::endpoint_view_colour`.
pub fn probe_endpoint_colour(ctx: &GpuContext, cases: &[EndpointCase]) -> Vec<[f32; 3]> {
    let mut records: Vec<f32> = Vec::with_capacity(cases.len() * RECORD);
    for c in cases {
        records.extend([c.weights[0], c.weights[1], c.weights[2], c.weights[3]]);
        records.extend([c.weights[4], c.weights[5], c.footprint_m, c.view as f32]);
        records.extend([c.normal[0], c.normal[1], c.normal[2], 0.0]);
        records.resize(records.len() + RECORD - 12, 0.0);
    }
    let globals = vec![0u8; GLOBALS_BYTES as usize];
    run(ctx, "probe_endpoint", &globals, &[0u32; 4], &records, cases.len()).into_iter().map(|r| [r[0][0], r[0][1], r[0][2]]).collect()
}

/// An i32 as two exact f32 halves (the high 16 bits signed, the low 16 bits): the shader's `probe_i32` puts it back together.
fn halves(i: i32) -> [f32; 2] {
    [(i >> 16) as f32, (i & 0xffff) as f32]
}

/// Evaluate the shader's break-up hash (GEN-222, REND-080) for each `(i, j, plane, salt)`.
pub fn probe_breakup_hash(ctx: &GpuContext, cases: &[(i32, i32, u32, u32)]) -> Vec<u32> {
    let mut records: Vec<f32> = Vec::with_capacity(cases.len() * RECORD);
    for &(i, j, plane, salt) in cases {
        records.extend(halves(i));
        records.extend(halves(j));
        records.extend([plane as f32, salt as f32]);
        records.resize(records.len() + RECORD - 6, 0.0);
    }
    let globals = vec![0u8; GLOBALS_BYTES as usize];
    run(ctx, "probe_breakup_hash", &globals, &[0u32; 4], &records, cases.len())
        .into_iter()
        .map(|r| ((r[0][0] as u32) << 16) | r[0][1] as u32)
        .collect()
}

/// One octave of the break-up on one plane (GEN-222): the cells `(cu, cv)` in 1/32 m, their fractions, the plane, the octave's shift and salt.
#[derive(Clone, Copy, Debug)]
pub struct BreakupOctaveCase {
    pub cu: i32,
    pub cv: i32,
    pub fu: f32,
    pub fv: f32,
    pub plane: u32,
    pub shift: u32,
    pub salt: u32,
}

/// Evaluate the shader's octave of the break-up: its value and the octave's cell `(cu >> shift, cv >> shift)`.
pub fn probe_breakup_octave(ctx: &GpuContext, cases: &[BreakupOctaveCase]) -> Vec<(f32, [i32; 2])> {
    let mut records: Vec<f32> = Vec::with_capacity(cases.len() * RECORD);
    for c in cases {
        records.extend(halves(c.cu));
        records.extend(halves(c.cv));
        records.extend([c.fu, c.fv, c.plane as f32, c.shift as f32, c.salt as f32]);
        records.resize(records.len() + RECORD - 9, 0.0);
    }
    let globals = vec![0u8; GLOBALS_BYTES as usize];
    run(ctx, "probe_breakup_octave", &globals, &[0u32; 4], &records, cases.len())
        .into_iter()
        .map(|r| (r[0][0], [r[0][1] as i32, r[0][2] as i32]))
        .collect()
}

/// The break-up at a direction from an anchor's cells (1/32 m) and an offset in cells, which may lie outside `[0, 1)` (GEN-222).
#[derive(Clone, Copy, Debug)]
pub struct BreakupCase {
    pub d: [f32; 3],
    pub cell: [i32; 3],
    pub frac: [f32; 3],
}

/// Evaluate the shader's break-up from cells.
pub fn probe_breakup(ctx: &GpuContext, cases: &[BreakupCase]) -> Vec<f32> {
    let mut records: Vec<f32> = Vec::with_capacity(cases.len() * RECORD);
    for c in cases {
        records.extend([c.d[0], c.d[1], c.d[2], 0.0]);
        records.extend(halves(c.cell[0]));
        records.extend(halves(c.cell[1]));
        records.extend(halves(c.cell[2]));
        records.extend([0.0, 0.0]);
        records.extend([c.frac[0], c.frac[1], c.frac[2], 0.0]);
        records.resize(records.len() + RECORD - 16, 0.0);
    }
    let globals = vec![0u8; GLOBALS_BYTES as usize];
    run(ctx, "probe_breakup", &globals, &[0u32; 4], &records, cases.len()).into_iter().map(|r| r[0][0]).collect()
}

/// Evaluate the shader's surface material weights (GEN-221, REND-080) over `table` (packed here, with a neutral appearance) for each driver vector and
/// surface-type rule (a surface type of WDEF-012, `None` for no region): the weight of every material of the table, in the table's material order. A table
/// beyond the GPU's room is an `Err` naming it.
#[allow(clippy::type_complexity)]
pub fn probe_material_weights(
    ctx: &GpuContext,
    table: &planet_frame::surface_material::SurfaceMaterialTable,
    cases: &[([f32; 11], Option<usize>)],
) -> Result<Vec<Vec<(u16, f32)>>, String> {
    let appearance = vec![[0.18f32, 0.18, 0.18, 0.8]; table.materials.len()];
    let (bytes, rule_slots) = planet_frame::surface_material::pack_table(table, &appearance, false)?;
    let chunks = table.materials.len().div_ceil(8).max(1);
    let mut records: Vec<f32> = Vec::with_capacity(cases.len() * chunks * RECORD);
    for (v, rule) in cases {
        for k in 0..chunks {
            records.extend(v);
            records.push(0.0);
            records.extend([planet_frame::surface_material::rule_word(&rule_slots, *rule) as f32, k as f32]);
            records.resize(records.len() + RECORD - 14, 0.0);
        }
    }
    let globals = vec![0u8; GLOBALS_BYTES as usize];
    let extra = Extra { material: Some(bytes), ..Extra::default() };
    let out = run_with(ctx, 32, "probe_surface_weights", &globals, &[0u32; 4], &records, cases.len() * chunks, &extra);
    Ok(out
        .chunks(chunks)
        .map(|c| {
            let w: Vec<f32> = c.iter().flat_map(|r| r[0].iter().chain(r[1].iter()).copied().collect::<Vec<f32>>()).collect();
            table.materials.iter().enumerate().map(|(m, (id, _))| (*id, w[m])).collect()
        })
        .collect())
}

/// One fragment of a node for [`probe_material_node`]: its offset `l` from the node's origin (m), its height above the datum, its up direction (as the
/// fragment forms it) and its fill depth (m, the channel block's read, REND-092).
#[derive(Clone, Copy, Debug)]
pub struct MaterialNodeCase {
    pub l: [f32; 3],
    pub height: f32,
    pub up: [f32; 3],
    pub fill: f32,
    /// The lake term's inputs (REND-092): a lake's level and its cover at the fragment.
    pub lake: [f32; 2],
}

/// What the shader makes of a node's record and word at one fragment (REND-080): the break-up's offset in cells from the anchor's fraction, the break-up,
/// the liquid depth and the rule word.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaterialNodeOut {
    pub offset: [f32; 3],
    pub breakup: f32,
    pub liquid: f32,
    pub rule: u32,
    /// `material_lake_depth` of the case's lake level, height and cover.
    pub lake: f32,
}

/// Evaluate the shader's `material_offset`, `material_breakup`, `material_liquid` and `material_rule` on the real node records and words of `plan` (its
/// surface material part; one case per node, in the plan's order), as the draw uploads them.
pub fn probe_material_node(
    ctx: &GpuContext,
    plan: &planet_frame::TerrainPlan,
    cases: &[MaterialNodeCase],
) -> Result<Vec<MaterialNodeOut>, String> {
    let part = plan.surface_material.as_ref().ok_or("the plan has no surface material part")?;
    if cases.len() != plan.nodes.len() || part.node_words.len() != plan.nodes.len() {
        return Err(format!("{} cases and {} node words for {} nodes", cases.len(), part.node_words.len(), plan.nodes.len()));
    }
    let mut records: Vec<f32> = Vec::with_capacity(cases.len() * RECORD);
    for c in cases {
        records.extend([c.l[0], c.l[1], c.l[2], c.height, c.up[0], c.up[1], c.up[2], c.fill, c.lake[0], c.lake[1]]);
        records.resize(records.len() + RECORD - 10, 0.0);
    }
    let refs: Vec<u32> = part.node_words.iter().flat_map(|w| [0, 0, 0, *w]).collect();
    let extra =
        Extra { refs, material: Some(part.table.clone()), nodes: Some(crate::terrain::node_record_bytes(plan)), ..Extra::default() };
    let globals = vec![0u8; GLOBALS_BYTES as usize];
    let out = run_with(ctx, 32, "probe_material_node", &globals, &[0u32; 4], &records, cases.len(), &extra);
    Ok(out
        .iter()
        .map(|r| MaterialNodeOut {
            offset: [r[0][0], r[0][1], r[0][2]],
            breakup: r[0][3],
            liquid: r[1][0],
            rule: r[1][1] as u32,
            lake: r[1][2],
        })
        .collect())
}

/// What the shader's `material_shade` gives for one driver vector (REND-080): the weights' mean albedo and roughness, the three largest weights in the order
/// of their size and the dominant material's slot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaterialShadeOut {
    pub albedo: [f32; 3],
    pub rough: f32,
    pub top: [f32; 3],
    pub dominant: u32,
}

/// Evaluate the shader's `material_shade` over `table` with the appearances `appearance` (the table's material order) for each driver vector and rule
/// (a surface type of WDEF-012, `None` for no region).
pub fn probe_material_shade(
    ctx: &GpuContext,
    table: &planet_frame::surface_material::SurfaceMaterialTable,
    appearance: &[[f32; 4]],
    cases: &[([f32; 11], Option<usize>)],
) -> Result<Vec<MaterialShadeOut>, String> {
    let (bytes, rule_slots) = planet_frame::surface_material::pack_table(table, appearance, true)?;
    let mut records: Vec<f32> = Vec::with_capacity(cases.len() * RECORD);
    for (v, rule) in cases {
        records.extend(v);
        records.push(0.0);
        records.push(planet_frame::surface_material::rule_word(&rule_slots, *rule) as f32);
        records.resize(records.len() + RECORD - 13, 0.0);
    }
    let globals = vec![0u8; GLOBALS_BYTES as usize];
    let extra = Extra { material: Some(bytes), ..Extra::default() };
    let out = run_with(ctx, 32, "probe_material_shade", &globals, &[0u32; 4], &records, cases.len(), &extra);
    Ok(out
        .iter()
        .map(|r| MaterialShadeOut {
            albedo: [r[0][0], r[0][1], r[0][2]],
            rough: r[0][3],
            top: [r[1][0], r[1][1], r[1][2]],
            dominant: r[1][3] as u32,
        })
        .collect())
}

/// What the spill-free `sm_mean` gives for one driver vector (spike/sm-spillfree, S-GroundTex-4 E1): the mean appearance and the top two `(slot, weight)`
/// (`u32::MAX` for none).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SmMeanOut {
    pub acc: [f32; 4],
    pub top: [(u32, f32); 2],
}

/// Evaluate the shader's `sm_mean` over `table` with the appearances `appearance` for each driver vector and rule (a surface type, `None` for none).
pub fn probe_sm_mean(
    ctx: &GpuContext,
    table: &planet_frame::surface_material::SurfaceMaterialTable,
    appearance: &[[f32; 4]],
    cases: &[([f32; 11], Option<usize>)],
) -> Result<Vec<SmMeanOut>, String> {
    probe_sm_mean_with(ctx, table, appearance, cases, false)
}

/// [`probe_sm_mean`] with `sm_mean` generated from the table (SPIKE-161 (b)) when `generated`.
pub fn probe_sm_mean_with(
    ctx: &GpuContext,
    table: &planet_frame::surface_material::SurfaceMaterialTable,
    appearance: &[[f32; 4]],
    cases: &[([f32; 11], Option<usize>)],
    generated: bool,
) -> Result<Vec<SmMeanOut>, String> {
    let (bytes, rule_slots) = planet_frame::surface_material::pack_table(table, appearance, true)?;
    let mut records: Vec<f32> = Vec::with_capacity(cases.len() * RECORD);
    for (v, rule) in cases {
        records.extend(v);
        records.push(0.0);
        records.push(planet_frame::surface_material::rule_word(&rule_slots, *rule) as f32);
        records.resize(records.len() + RECORD - 13, 0.0);
    }
    let globals = vec![0u8; GLOBALS_BYTES as usize];
    let gen_table = generated.then(|| bytes.clone());
    let extra = Extra { material: Some(bytes), gen_table, ..Extra::default() };
    let out = run_with(ctx, 32, "probe_sm_mean", &globals, &[0u32; 4], &records, cases.len(), &extra);
    Ok(out.iter().map(|r| SmMeanOut { acc: r[0], top: [(r[1][0].to_bits(), r[1][1]), (r[1][2].to_bits(), r[1][3])] }).collect())
}

/// Evaluate the shader's `sm_trap` at each `(encoded trapezoid, input)`.
/// REND-091 (TEST-232): the shader's per-layer sums of the function's weights for each driver vector and rule, over `table` with `slots`' layers and
/// `sets`' constants (`put_sets`); `generated` takes the `sm_mean` generated from the table.
pub fn probe_sm_sets(
    ctx: &GpuContext,
    table: &planet_frame::surface_material::SurfaceMaterialTable,
    appearance: &[[f32; 4]],
    slots: &[(f32, f32, Option<usize>)],
    sets: &[planet_frame::surface_material::SetConstants],
    cases: &[([f32; 11], Option<usize>)],
    generated: bool,
) -> Result<Vec<[f32; 8]>, String> {
    let (mut bytes, rule_slots) = planet_frame::surface_material::pack_table(table, appearance, true)?;
    planet_frame::surface_material::put_sets(&mut bytes, slots, sets)?;
    let mut records: Vec<f32> = Vec::with_capacity(cases.len() * RECORD);
    for (v, rule) in cases {
        records.extend(v);
        records.push(0.0);
        records.push(planet_frame::surface_material::rule_word(&rule_slots, *rule) as f32);
        records.resize(records.len() + RECORD - 13, 0.0);
    }
    let globals = vec![0u8; GLOBALS_BYTES as usize];
    let gen_table = generated.then(|| bytes.clone());
    let extra = Extra { material: Some(bytes), gen_table, ..Extra::default() };
    let out = run_with(ctx, 32, "probe_sm_sets", &globals, &[0u32; 4], &records, cases.len(), &extra);
    Ok(out.iter().map(|r| [r[0][0], r[0][1], r[0][2], r[0][3], r[1][0], r[1][1], r[1][2], r[1][3]]).collect())
}

/// REND-091 (TEST-232): the shader's blend weights per layer for each eight layer sums.
pub fn probe_sm_blend(ctx: &GpuContext, sums: &[[f32; 8]]) -> Vec<[f32; 8]> {
    let mut records: Vec<f32> = Vec::with_capacity(sums.len() * RECORD);
    for s in sums {
        records.extend(s);
        records.resize(records.len() + RECORD - 8, 0.0);
    }
    let globals = vec![0u8; GLOBALS_BYTES as usize];
    run(ctx, "probe_sm_blend", &globals, &[0u32; 4], &records, sums.len())
        .iter()
        .map(|r| [r[0][0], r[0][1], r[0][2], r[0][3], r[1][0], r[1][1], r[1][2], r[1][3]])
        .collect()
}

pub fn probe_sm_trap(ctx: &GpuContext, cases: &[([f32; 4], f32)]) -> Vec<f32> {
    let mut records: Vec<f32> = Vec::with_capacity(cases.len() * RECORD);
    for (t, x) in cases {
        records.extend(t);
        records.extend([*x, 0.0, 0.0, 0.0]);
        records.resize(records.len() + RECORD - 8, 0.0);
    }
    let globals = vec![0u8; GLOBALS_BYTES as usize];
    run(ctx, "probe_sm_trap", &globals, &[0u32; 4], &records, cases.len()).into_iter().map(|r| r[0][0]).collect()
}

// ------------------------------------------------------------------ REND-091 (TEST-232): M2's sample against E5-O5's twin

/// The probe of M2's `e5_sample` at level 11 (`m2.wgsl`) on REND-090's layout: its own storage bindings (13, 14), since 8, 9, 11 and 12 are the
/// pack's arrays and sampler and 10 the material uniform (`set_aux`). Each case has a node record of its own whose anchor lanes hold the case's point;
/// the fragment is the node's origin (`local = 0`).
const M2_PROBE_SOURCE: &str = r#"
struct M2Probe { a: vec4<u32>, b: vec4<f32>, c: vec4<f32>, d: vec4<f32> };
@group(0) @binding(13) var<storage, read> m2_probes: array<M2Probe>;
@group(0) @binding(14) var<storage, read_write> m2_results: array<vec4<f32>>;

@compute @workgroup_size(1)
fn probe_m2(@builtin(global_invocation_id) id: vec3<u32>) {
    // the record: a.x the layer; b the height and the footprint; c the up; d the surface normal
    let r = m2_probes[id.x];
    let s = e5_sample(r.a.x, id.x, vec3<f32>(0.0), r.d.xyz, r.c.xyz, r.b.x, r.b.y);
    m2_results[id.x * 2u] = vec4<f32>(s.alb, s.rough);
    m2_results[id.x * 2u + 1u] = vec4<f32>(s.n, s.h);
}

struct M2CProbe { l0: vec4<f32>, l1: vec4<f32>, acc: vec4<f32>, b: vec4<f32>, c: vec4<f32>, d: vec4<f32> };
@group(0) @binding(15) var<storage, read> m2c_probes: array<M2CProbe>;

@compute @workgroup_size(1)
fn probe_m2_composite(@builtin(global_invocation_id) id: vec3<u32>) {
    // the record: the layer sums, the function's mean, b the height and the footprint, c the up, d the surface normal
    let r = m2c_probes[id.x];
    let g = ground_sets(id.x, vec3<f32>(0.0), r.d.xyz, r.c.xyz, r.b.x, r.b.y, r.acc, r.l0, r.l1);
    m2_results[id.x * 2u] = vec4<f32>(g.albedo, g.rough);
    m2_results[id.x * 2u + 1u] = vec4<f32>(g.normal, g.diffuse / max(g.gnorm, 1e-3));
}
"#;

/// One mip level of a test pack in REND-090's uncompressed layout, every layer in order: `albedo` RGBA8 sRGB (a the height), `normal` RG8 (the
/// direction's stereographic projection), `rough_ao` RG8 (roughness, g).
pub struct M2Level {
    pub albedo: Vec<u8>,
    pub normal: Vec<u8>,
    pub rough_ao: Vec<u8>,
}

/// A test pack in REND-090's uncompressed layout (the fallback's formats), until `groundpack` loads the real ones: square `size`, `layers` sets, the
/// mip chain from `size` down to 1.
pub struct M2TestPack {
    pub size: u32,
    pub layers: u32,
    pub levels: Vec<M2Level>,
}

/// One call of M2's `e5_sample` (REND-091): the layer, the point as an integer cell at 1/32 m per world axis and its fraction, the height, the
/// footprint in metres, the up and the surface normal.
#[derive(Clone, Copy, Debug)]
pub struct M2Case {
    pub layer: u32,
    pub cell: [i32; 3],
    pub frac: [f32; 3],
    pub height: f32,
    pub foot: f32,
    pub up: [f32; 3],
    pub nrm: [f32; 3],
}

/// What M2 returns: linear albedo, roughness, un-normalised normal, and displacement height.
#[derive(Clone, Copy, Debug)]
pub struct M2Out {
    pub alb: [f32; 3],
    pub rough: f32,
    pub n: [f32; 3],
    pub h: f32,
}

/// Evaluate M2's `e5_sample` at each case over `pack`, the material uniform `table` (its `set_aux` and `flags.y` = the pack's size, `put_sets`).
pub fn probe_m2_sample(ctx: &GpuContext, pack: &M2TestPack, table: &[u8], cases: &[M2Case]) -> Vec<M2Out> {
    let mut words: Vec<u32> = Vec::with_capacity(cases.len() * 16);
    let node_bytes = crate::terrain::NODE_BYTES as usize;
    let mut nodes = vec![0u8; cases.len() * node_bytes];
    for (i, c) in cases.iter().enumerate() {
        words.extend([c.layer, 0, 0, 0]);
        words.extend([c.height, c.foot, 0.0, 0.0].map(f32::to_bits));
        words.extend([c.up[0], c.up[1], c.up[2], 0.0].map(f32::to_bits));
        words.extend([c.nrm[0], c.nrm[1], c.nrm[2], 0.0].map(f32::to_bits));
        let lanes = [c.cell[0] as u32, c.cell[1] as u32, c.cell[2] as u32, c.frac[0].to_bits(), c.frac[1].to_bits(), c.frac[2].to_bits()];
        for (k, w) in lanes.iter().enumerate() {
            // the anchor lanes: the fourth lane of phase[0..6] (after origin_rel, color and morph: 48 bytes)
            let at = i * node_bytes + 48 + 16 * k + 12;
            nodes[at..at + 4].copy_from_slice(&w.to_le_bytes());
        }
    }
    let bytes: Vec<u8> = words.iter().flat_map(|v| v.to_le_bytes()).collect();
    run_m2(ctx, pack, table, "probe_m2", &bytes, &nodes, cases.len())
        .iter()
        .map(|r| M2Out { alb: [r[0][0], r[0][1], r[0][2]], rough: r[0][3], n: [r[1][0], r[1][1], r[1][2]], h: r[1][3] })
        .collect()
}

fn run_m2(
    ctx: &GpuContext,
    pack: &M2TestPack,
    table: &[u8],
    entry_point: &str,
    records: &[u8],
    nodes: &[u8],
    n: usize,
) -> Vec<[[f32; 4]; 2]> {
    use wgpu::util::DeviceExt;
    assert!(n <= 65535, "at most 65535 cases a call");
    let device = &ctx.device;
    let source = format!("{}\n{}\n{M2_PROBE_SOURCE}", crate::compact_terrain_shader(32), include_str!("m2.wgsl"));
    let module = device
        .create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("m2-probe"), source: wgpu::ShaderSource::Wgsl(source.into()) });
    let array = |label: &str, format: wgpu::TextureFormat, bpp: u32, data: &dyn Fn(&M2Level) -> &Vec<u8>| {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: pack.size, height: pack.size, depth_or_array_layers: pack.layers },
            mip_level_count: pack.levels.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (l, level) in pack.levels.iter().enumerate() {
            let side = (pack.size >> l).max(1);
            ctx.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &tex,
                    mip_level: l as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                data(level),
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(side * bpp), rows_per_image: Some(side) },
                wgpu::Extent3d { width: side, height: side, depth_or_array_layers: pack.layers },
            );
        }
        tex.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() })
    };
    let alb = array("m2-albedo-height", wgpu::TextureFormat::Rgba8UnormSrgb, 4, &|l| &l.albedo);
    let nrm = array("m2-normal", wgpu::TextureFormat::Rg8Unorm, 2, &|l| &l.normal);
    let rao = array("m2-rough-ao", wgpu::TextureFormat::Rg8Unorm, 2, &|l| &l.rough_ao);
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("m2-sampler"),
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    });
    let init = |label: &str, contents: &[u8], usage| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents, usage })
    };
    let probes = init("m2-probe-records", records, wgpu::BufferUsages::STORAGE);
    let node_buffer = init("m2-probe-nodes", nodes, wgpu::BufferUsages::STORAGE);
    let material = init("m2-probe-material", table, wgpu::BufferUsages::UNIFORM);
    let out_bytes = (n * 32) as u64;
    let results = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("m2-probe-results"),
        size: out_bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::COMPUTE, ty, count: None };
    let tex = wgpu::BindingType::Texture {
        sample_type: wgpu::TextureSampleType::Float { filterable: true },
        view_dimension: wgpu::TextureViewDimension::D2Array,
        multisampled: false,
    };
    let storage = |read_only| wgpu::BindingType::Buffer {
        ty: wgpu::BufferBindingType::Storage { read_only },
        has_dynamic_offset: false,
        min_binding_size: None,
    };
    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("m2-probe"),
        entries: &[
            entry(1, storage(true)),
            entry(8, tex),
            entry(9, tex),
            entry(
                10,
                wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            ),
            entry(11, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
            entry(12, tex),
            entry(13, storage(true)),
            entry(14, storage(false)),
            entry(15, storage(true)),
        ],
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("m2-probe"),
        bind_group_layouts: &[Some(&bgl)],
        immediate_size: 0,
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("m2-probe"),
        layout: Some(&layout),
        module: &module,
        entry_point: Some(entry_point),
        compilation_options: Default::default(),
        cache: None,
    });
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("m2-probe"),
        layout: &bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 1, resource: node_buffer.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(&alb) },
            wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::TextureView(&nrm) },
            wgpu::BindGroupEntry { binding: 10, resource: material.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 11, resource: wgpu::BindingResource::Sampler(&sampler) },
            wgpu::BindGroupEntry { binding: 12, resource: wgpu::BindingResource::TextureView(&rao) },
            wgpu::BindGroupEntry { binding: 13, resource: probes.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 14, resource: results.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 15, resource: probes.as_entire_binding() },
        ],
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("m2-probe") });
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("m2-probe"), timestamp_writes: None });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups(n as u32, 1, 1);
    }
    ctx.queue.submit([encoder.finish()]);
    let data = read_buffer_bytes(ctx, &results, out_bytes);
    let f = |c: &[u8; 32], i: usize| f32::from_le_bytes([c[4 * i], c[4 * i + 1], c[4 * i + 2], c[4 * i + 3]]);
    data.as_chunks::<32>().0.iter().map(|c| [[f(c, 0), f(c, 1), f(c, 2), f(c, 3)], [f(c, 4), f(c, 5), f(c, 6), f(c, 7)]]).collect()
}

/// One fragment of REND-091's composite (TEST-232): the point and its frame as [`M2Case`] (its layer unused), the per-layer sums and the function's mean.
#[derive(Clone, Copy, Debug)]
pub struct M2CompositeCase {
    pub at: M2Case,
    pub sums: [f32; 8],
    pub acc: [f32; 4],
}

/// What REND-091's composite gives: the albedo, roughness, shading normal and diffuse factor.
#[derive(Clone, Copy, Debug)]
pub struct M2CompositeOut {
    pub albedo: [f32; 3],
    pub rough: f32,
    pub normal: [f32; 3],
    pub diffuse: f32,
}

/// Evaluate `ground_sets` (REND-091's composite) at each case over `pack` and the material uniform `table`.
pub fn probe_m2_composite(ctx: &GpuContext, pack: &M2TestPack, table: &[u8], cases: &[M2CompositeCase]) -> Vec<M2CompositeOut> {
    let node_bytes = crate::terrain::NODE_BYTES as usize;
    let mut nodes = vec![0u8; cases.len() * node_bytes];
    let mut words: Vec<f32> = Vec::with_capacity(cases.len() * 24);
    for (i, c) in cases.iter().enumerate() {
        words.extend(c.sums);
        words.extend(c.acc);
        words.extend([c.at.height, c.at.foot, 0.0, 0.0]);
        words.extend([c.at.up[0], c.at.up[1], c.at.up[2], 0.0]);
        words.extend([c.at.nrm[0], c.at.nrm[1], c.at.nrm[2], 0.0]);
        let lanes = [
            c.at.cell[0] as u32,
            c.at.cell[1] as u32,
            c.at.cell[2] as u32,
            c.at.frac[0].to_bits(),
            c.at.frac[1].to_bits(),
            c.at.frac[2].to_bits(),
        ];
        for (k, w) in lanes.iter().enumerate() {
            let at = i * node_bytes + 48 + 16 * k + 12;
            nodes[at..at + 4].copy_from_slice(&w.to_le_bytes());
        }
    }
    let bytes: Vec<u8> = words.iter().flat_map(|v| v.to_le_bytes()).collect();
    run_m2(ctx, pack, table, "probe_m2_composite", &bytes, &nodes, cases.len())
        .iter()
        .map(|r| M2CompositeOut {
            albedo: [r[0][0], r[0][1], r[0][2]],
            rough: r[0][3],
            normal: [r[1][0], r[1][1], r[1][2]],
            diffuse: r[1][3],
        })
        .collect()
}
