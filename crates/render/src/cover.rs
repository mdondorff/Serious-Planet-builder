//! The cover pass of the lit frame (ADR 0145 point 11, S-Instancing-2 X2, REND-096): resident placement cells drawn through the bench's GPU cull and indirect path
//! (REND-008, REND-095) into the lit frame's HDR scene target, depth-tested against the terrain's reversed-Z depth.
//!
//! The renderer executes the plan (CON-03): [`CoverPlan`] names the resident cells; the instances are uploaded under a cell key like a tile and evicted by key. A cell the plan
//! names that is not resident (or is resident with another count) is not drawn and is counted. Each cell holds its own buffers and uniforms, so one frame draws many cells.
//! Positions are cell-local f32 and the cell's origin is rounded once from f64 camera-relative (CON-11). Nothing here runs unless the plan has the cover part.

use std::collections::HashMap;

use planet_frame::cover::CoverPlan;
use planet_frame::instances::{CullParamsF32, GrassRenderMode, InstanceCell, InstanceKind, MeshLibrary, INSTANCE_KIND_COUNT};
use planet_frame::Camera;
use wgpu::util::DeviceExt;

use crate::instancing::{
    as_bytes, slice_as_bytes, CullUniform, DrawUniform, GpuInstance, GpuMesh, KindUniform, DEPTH_FORMAT, INSTANCING_CULL_SHADER,
    INSTANCING_DRAW_SHADER, WG_SIZE,
};
use crate::GpuContext;

/// What the cover pass did in one frame (zero when the plan has no cover part).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CoverFrameStats {
    /// Cells the plan named that were drawn.
    pub cells_drawn: u32,
    /// Cells the plan named that were not resident or whose resident count differs: not drawn.
    pub cells_missing: u32,
    /// Instances in the drawn cells before the GPU cull.
    pub instances_in: u64,
    /// Indirect draws recorded (one per kind per drawn cell).
    pub indirect_draws: u32,
}

/// What the resident cells cost: counts and bytes (REND-096), never a gate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CoverResident {
    pub cells: u32,
    pub instances: u64,
    pub gpu_bytes: u64,
    /// Cell uploads and evictions since the renderer was made.
    pub uploads: u64,
    pub evictions: u64,
}

struct CellGpu {
    count: u32,
    num_groups: u32,
    kind_bases: [u32; INSTANCE_KIND_COUNT],
    east: [f32; 4],
    north: [f32; 4],
    up: [f32; 4],
    bytes: u64,
    cull_uniform: wgpu::Buffer,
    draw_uniform: wgpu::Buffer,
    kind_uniforms: [wgpu::Buffer; INSTANCE_KIND_COUNT],
    kind_bgs: [wgpu::BindGroup; INSTANCE_KIND_COUNT],
    indirect: wgpu::Buffer,
    cull_bg: wgpu::BindGroup,
    draw_bg0: wgpu::BindGroup,
    // Kept alive for the bind groups.
    _instances: wgpu::Buffer,
    _marks: wgpu::Buffer,
    _group_counts: wgpu::Buffer,
    _visible: wgpu::Buffer,
}

/// The cover renderer: the pipelines of the cull and of the scene-unit draw, the meshes, and the resident cells by key.
pub struct CoverRenderer {
    cull_bgl: wgpu::BindGroupLayout,
    cull_mark: wgpu::ComputePipeline,
    scan_groups: wgpu::ComputePipeline,
    scatter: wgpu::ComputePipeline,
    draw_bgl0: wgpu::BindGroupLayout,
    draw_bgl1: wgpu::BindGroupLayout,
    scene_pipe: wgpu::RenderPipeline,
    meshes_geom: [GpuMesh; INSTANCE_KIND_COUNT],
    meshes_cards: [GpuMesh; INSTANCE_KIND_COUNT],
    _alpha_tex: wgpu::Texture,
    alpha_view: wgpu::TextureView,
    alpha_samp: wgpu::Sampler,
    cells: HashMap<u64, CellGpu>,
    uploads: u64,
    evictions: u64,
}

impl CoverRenderer {
    /// Builds the pipelines for a scene target of `color_format` (the lit path's `Rgba16Float`) and the terrain's reversed-Z `Depth32Float`.
    pub(crate) fn new(ctx: &GpuContext, library: &dyn MeshLibrary, color_format: wgpu::TextureFormat) -> Self {
        let device = &ctx.device;
        // ---- the cull: the bench's three passes ----
        let cull_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cover-cull"),
            source: wgpu::ShaderSource::Wgsl(INSTANCING_CULL_SHADER.into()),
        });
        let storage = |binding, read_only| wgpu::BindGroupLayoutEntry {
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
            label: Some("cover-cull-bgl"),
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
                storage(1, true),
                storage(2, false),
                storage(3, false),
                storage(4, false),
                storage(5, false),
            ],
        });
        let cull_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("cover-cull-layout"),
            bind_group_layouts: &[Some(&cull_bgl)],
            immediate_size: 0,
        });
        let compute = |entry| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&cull_layout),
                module: &cull_module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let (cull_mark, scan_groups, scatter) = (compute("cull_mark"), compute("scan_groups"), compute("scatter"));

        // ---- the draw: the bench's layouts, the scene-unit fragment ----
        let draw_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cover-draw"),
            source: wgpu::ShaderSource::Wgsl(INSTANCING_DRAW_SHADER.into()),
        });
        let buf = |binding, vis, uniform: bool| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: vis,
            ty: wgpu::BindingType::Buffer {
                ty: if uniform { wgpu::BufferBindingType::Uniform } else { wgpu::BufferBindingType::Storage { read_only: true } },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let draw_bgl0 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cover-draw-bgl0"),
            entries: &[
                buf(0, wgpu::ShaderStages::VERTEX_FRAGMENT, true),
                buf(1, wgpu::ShaderStages::VERTEX, false),
                buf(2, wgpu::ShaderStages::VERTEX, false),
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
            label: Some("cover-draw-bgl1"),
            entries: &[buf(0, wgpu::ShaderStages::VERTEX_FRAGMENT, true)],
        });
        let draw_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("cover-draw-layout"),
            bind_group_layouts: &[Some(&draw_bgl0), Some(&draw_bgl1)],
            immediate_size: 0,
        });
        let vbuf = Some(wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<planet_frame::instances::InstanceVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 1 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 24, shader_location: 2 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32, offset: 32, shader_location: 3 },
            ],
        });
        let scene_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("cover-scene"),
            layout: Some(&draw_layout),
            vertex: wgpu::VertexState {
                module: &draw_module,
                entry_point: Some("vs_instance"),
                compilation_options: Default::default(),
                buffers: std::slice::from_ref(&vbuf),
            },
            fragment: Some(wgpu::FragmentState {
                module: &draw_module,
                entry_point: Some("fs_scene"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: color_format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });

        // ---- meshes and the alpha card ----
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
        let card = library.alpha_card_texture();
        let alpha_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cover-alpha-card"),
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
            label: Some("cover-alpha-samp"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            cull_bgl,
            cull_mark,
            scan_groups,
            scatter,
            draw_bgl0,
            draw_bgl1,
            scene_pipe,
            meshes_geom,
            meshes_cards,
            _alpha_tex: alpha_tex,
            alpha_view,
            alpha_samp,
            cells: HashMap::new(),
            uploads: 0,
            evictions: 0,
        }
    }

    /// Uploads `cell` under `key` (replacing a resident cell of that key) and returns the GPU bytes it holds.
    pub fn upload_cell(&mut self, ctx: &GpuContext, key: u64, cell: &InstanceCell) -> u64 {
        let device = &ctx.device;
        let n = cell.instances.len() as u32;
        let num_groups = n.div_ceil(WG_SIZE).max(1);
        let kind_bases = cell.kind_bases();
        let gpu: Vec<GpuInstance> = if cell.instances.is_empty() {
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
        let storage = |label, size: u64, extra: wgpu::BufferUsages| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::STORAGE | extra,
                mapped_at_creation: false,
            })
        };
        let instances = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("cover-instances"),
            contents: slice_as_bytes(&gpu),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let elems = u64::from(n.max(1));
        let marks = storage("cover-marks", elems * 4, wgpu::BufferUsages::empty());
        let group_counts = storage("cover-group-counts", u64::from(num_groups) * 16, wgpu::BufferUsages::empty());
        let visible = storage("cover-visible", elems * 4, wgpu::BufferUsages::empty());
        let indirect = storage("cover-indirect", (INSTANCE_KIND_COUNT * 20) as u64, wgpu::BufferUsages::INDIRECT);
        let uniform = |label, size: usize| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let cull_uniform = uniform("cover-cull-u", std::mem::size_of::<CullUniform>());
        let draw_uniform = uniform("cover-draw-u", std::mem::size_of::<DrawUniform>());
        let kind_uniforms: [wgpu::Buffer; INSTANCE_KIND_COUNT] =
            std::array::from_fn(|k| uniform(InstanceKind::ALL[k].name(), std::mem::size_of::<KindUniform>()));
        let kind_bgs: [wgpu::BindGroup; INSTANCE_KIND_COUNT] = std::array::from_fn(|k| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(InstanceKind::ALL[k].name()),
                layout: &self.draw_bgl1,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: kind_uniforms[k].as_entire_binding() }],
            })
        });
        let cull_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cover-cull-bg"),
            layout: &self.cull_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: cull_uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: instances.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: marks.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: group_counts.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: visible.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 5, resource: indirect.as_entire_binding() },
            ],
        });
        let draw_bg0 = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cover-draw-bg0"),
            layout: &self.draw_bgl0,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: draw_uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: instances.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: visible.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&self.alpha_view) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&self.alpha_samp) },
            ],
        });
        let f4 = |v: planet_core::Vec3| [v.x as f32, v.y as f32, v.z as f32, 0.0];
        let bytes = (std::mem::size_of_val(gpu.as_slice()) as u64)
            + elems * 8
            + u64::from(num_groups) * 16
            + (INSTANCE_KIND_COUNT * 20) as u64
            + (std::mem::size_of::<CullUniform>()
                + std::mem::size_of::<DrawUniform>()
                + INSTANCE_KIND_COUNT * std::mem::size_of::<KindUniform>()) as u64;
        self.cells.insert(
            key,
            CellGpu {
                count: n,
                num_groups,
                kind_bases,
                east: f4(cell.east),
                north: f4(cell.north),
                up: f4(cell.up),
                bytes,
                cull_uniform,
                draw_uniform,
                kind_uniforms,
                kind_bgs,
                indirect,
                cull_bg,
                draw_bg0,
                _instances: instances,
                _marks: marks,
                _group_counts: group_counts,
                _visible: visible,
            },
        );
        self.uploads += 1;
        bytes
    }

    /// Drops the resident cell of `key`; true when there was one.
    pub fn evict_cell(&mut self, key: u64) -> bool {
        let had = self.cells.remove(&key).is_some();
        self.evictions += u64::from(had);
        had
    }

    pub fn is_resident(&self, key: u64) -> bool {
        self.cells.contains_key(&key)
    }

    /// The resident cells' keys, in ascending order.
    pub fn resident_keys(&self) -> Vec<u64> {
        let mut k: Vec<u64> = self.cells.keys().copied().collect();
        k.sort_unstable();
        k
    }

    pub fn resident(&self) -> CoverResident {
        CoverResident {
            cells: self.cells.len() as u32,
            instances: self.cells.values().map(|c| u64::from(c.count)).sum(),
            gpu_bytes: self.cells.values().map(|c| c.bytes).sum(),
            uploads: self.uploads,
            evictions: self.evictions,
        }
    }

    fn meshes(&self, mode: GrassRenderMode) -> &[GpuMesh; INSTANCE_KIND_COUNT] {
        match mode {
            GrassRenderMode::Geometry => &self.meshes_geom,
            GrassRenderMode::AlphaCards => &self.meshes_cards,
        }
    }

    /// Records the frame's cover into `encoder`: one compute pass of the cull over the drawn cells, then one render pass over `color` and `depth`
    /// (both loaded, the depth kept) with an indirect draw per kind per cell. Writes the cells' uniforms first (each cell has its own).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record(
        &self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        plan: &CoverPlan,
        lit: &planet_frame::look::LitPlan,
        camera: &Camera,
        view_projection: [f32; 16],
        color: &wgpu::TextureView,
        depth: &wgpu::TextureView,
    ) -> CoverFrameStats {
        let mut stats = CoverFrameStats::default();
        let meshes = self.meshes(plan.grass_mode);
        let sun_dir = lit.sun_dir;
        let sun = planet_core::Vec3::new(f64::from(sun_dir[0]), f64::from(sun_dir[1]), f64::from(sun_dir[2])).normalized();
        // The scene units carry the pre-exposure the terrain's shader applies (REND-044's factor): the cover's light is scaled the same, so the post chain sees one scene.
        let pre = planet_frame::look::pre_exposure_factor_with(&lit.units, f64::from(lit.exposure.pre_ev100())) as f32;
        // The sky's ambient goes with the sun's elevation at the camera (zero with the sun 3 degrees below the horizon, full above 15): the terrain has no ambient of its own without the atmosphere.
        let sky_k = ((sun.dot(camera.position.0.normalized()) + 0.05) / 0.31).clamp(0.0, 1.0) as f32;
        let mut drawn: Vec<&CellGpu> = Vec::new();
        for d in &plan.draws {
            let Some(cell) = self.cells.get(&d.key).filter(|c| c.count == d.count) else {
                stats.cells_missing += 1;
                continue;
            };
            let params = CullParamsF32::from_camera(d.origin, camera, plan.fade_start_m, plan.fade_end_m);
            ctx.queue.write_buffer(
                &cell.cull_uniform,
                0,
                as_bytes(&CullUniform {
                    cell_rel_cam: [params.cell_rel_cam[0], params.cell_rel_cam[1], params.cell_rel_cam[2], 0.0],
                    planes: params.planes.map(|p| [p[0], p[1], p[2], 0.0]),
                    fade_start: params.fade_start_m,
                    fade_end: params.fade_end_m,
                    kind_base: cell.kind_bases,
                    mesh_indices: std::array::from_fn(|k| meshes[k].index_count),
                    counts: [cell.count, cell.num_groups, 0, 0],
                }),
            );
            let rel = d.origin.0 - camera.position.0;
            let fwd = camera.forward.normalized();
            ctx.queue.write_buffer(
                &cell.draw_uniform,
                0,
                as_bytes(&DrawUniform {
                    view_proj: view_projection,
                    cell_rel_cam: [rel.x as f32, rel.y as f32, rel.z as f32, 0.0],
                    east: cell.east,
                    north: cell.north,
                    up: cell.up,
                    sun_dir: [sun.x as f32, sun.y as f32, sun.z as f32, 0.0],
                    cam_fwd: [fwd.x as f32, fwd.y as f32, fwd.z as f32, 0.0],
                    debug_colors: [[0.0; 4]; 4],
                    flags: [0, 0, 0, 0],
                    light_sun: [plan.sun_rgb[0] * pre, plan.sun_rgb[1] * pre, plan.sun_rgb[2] * pre, 0.0],
                    light_sky: [plan.sky_rgb[0] * pre * sky_k, plan.sky_rgb[1] * pre * sky_k, plan.sky_rgb[2] * pre * sky_k, 0.0],
                }),
            );
            for (k, mesh) in meshes.iter().enumerate() {
                ctx.queue.write_buffer(
                    &cell.kind_uniforms[k],
                    0,
                    as_bytes(&KindUniform {
                        kind_base: cell.kind_bases[k],
                        alpha_tested: u32::from(mesh.alpha_tested),
                        is_grass: u32::from(InstanceKind::ALL[k].is_grass()),
                        _pad: 0,
                    }),
                );
            }
            stats.cells_drawn += 1;
            stats.instances_in += u64::from(cell.count);
            drawn.push(cell);
        }
        if drawn.is_empty() {
            return stats;
        }
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("cover-cull"), timestamp_writes: None });
            for cell in &drawn {
                pass.set_bind_group(0, &cell.cull_bg, &[]);
                pass.set_pipeline(&self.cull_mark);
                pass.dispatch_workgroups(cell.num_groups, 1, 1);
                pass.set_pipeline(&self.scan_groups);
                pass.dispatch_workgroups(1, 1, 1);
                pass.set_pipeline(&self.scatter);
                pass.dispatch_workgroups(cell.num_groups, 1, 1);
            }
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("cover-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.scene_pipe);
        for cell in &drawn {
            pass.set_bind_group(0, &cell.draw_bg0, &[]);
            for (k, mesh) in meshes.iter().enumerate() {
                pass.set_bind_group(1, &cell.kind_bgs[k], &[]);
                pass.set_vertex_buffer(0, mesh.vb.slice(..));
                pass.set_index_buffer(mesh.ib.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed_indirect(&cell.indirect, (k * 20) as u64);
                stats.indirect_draws += 1;
            }
        }
        stats
    }
}

/// One change to the resident cover cells, queued by the app and applied by the renderer before it records the next frame (like a tile upload: the data is resident, the plan names it).
pub enum CoverOp {
    Upload(u64, std::sync::Arc<InstanceCell>),
    Evict(u64),
}

/// The queue of resident-cell changes between the app and the renderer. Cloning gives another handle to the same queue.
#[derive(Clone, Default)]
pub struct CoverInbox(std::sync::Arc<std::sync::Mutex<Vec<CoverOp>>>);

impl CoverInbox {
    pub fn upload(&self, key: u64, cell: std::sync::Arc<InstanceCell>) {
        self.0.lock().expect("cover inbox").push(CoverOp::Upload(key, cell));
    }

    pub fn evict(&self, key: u64) {
        self.0.lock().expect("cover inbox").push(CoverOp::Evict(key));
    }

    /// Operations waiting for the renderer.
    pub fn pending(&self) -> usize {
        self.0.lock().expect("cover inbox").len()
    }

    pub(crate) fn drain(&self) -> Vec<CoverOp> {
        std::mem::take(&mut *self.0.lock().expect("cover inbox"))
    }
}
