//! The depth complexity of the terrain pass (REND-089, TEST-230; from SPIKE-162). A measurement-only
//! counter view: the lit pass's own draws (the compact vertex stage, the plan's node order with the whole nodes first and the cut nodes after,
//! the reversed-Z depth test and clear) with a fragment stage that adds 1 into an R16Float target by additive blending. Two counts per pixel:
//! `shaded` with the pass's depth test and writes (the fragments early depth leaves to the fragment stage), `rasterized` without a depth
//! attachment (the geometry's depth complexity). Read back after a [`TerrainRenderer::render`] of the same plan, in its own submission, so
//! no timed pass and no pixel of the frame changes.
use super::{buffer_of, TerrainRenderer, DEPTH_COMPARE, DEPTH_FORMAT};
use crate::GpuContext;

/// The counter target's format: blendable, its integers exact up to 2048.
const COUNT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R16Float;

const COUNT_SOURCE: &str = r#"
@fragment
fn fs_count(in: VsOut) -> @location(0) vec4<f32> {
    if (CUT_QUADRANTS && quadrant_cut(in)) {
        discard;
    }
    return vec4<f32>(1.0, 0.0, 0.0, 0.0);
}
"#;

/// The depth complexity of one frame: per pixel counts, and their statistics over the covered pixels (a rasterized count of at least 1).
#[derive(Clone, Debug, Default)]
pub struct DepthComplexity {
    pub width: u32,
    pub height: u32,
    /// Per pixel, row-major: the shaded and the rasterized count.
    pub shaded: Vec<u16>,
    pub rasterized: Vec<u16>,
}

/// Mean, p95 and max of a count over the covered pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CountStats {
    pub mean: f64,
    pub p95: u16,
    pub max: u16,
}

impl DepthComplexity {
    /// Pixels with at least one rasterized fragment.
    pub fn covered(&self) -> usize {
        self.rasterized.iter().filter(|&&c| c > 0).count()
    }

    fn stats(&self, counts: &[u16]) -> CountStats {
        let mut v: Vec<u16> = counts.iter().zip(&self.rasterized).filter(|(_, &r)| r > 0).map(|(&c, _)| c).collect();
        if v.is_empty() {
            return CountStats::default();
        }
        v.sort_unstable();
        let mean = v.iter().map(|&c| f64::from(c)).sum::<f64>() / v.len() as f64;
        CountStats { mean, p95: v[(v.len() - 1) * 95 / 100], max: *v.last().expect("not empty") }
    }

    pub fn shaded_stats(&self) -> CountStats {
        self.stats(&self.shaded)
    }

    pub fn rasterized_stats(&self) -> CountStats {
        self.stats(&self.rasterized)
    }

    /// One line for a log: the covered share, then shaded and rasterized mean, p95 and max.
    pub fn line(&self) -> String {
        let (s, r) = (self.shaded_stats(), self.rasterized_stats());
        let all = (self.width as usize * self.height as usize).max(1);
        format!(
            "covered {:.1} %; shaded mean {:.3} p95 {} max {}; rasterized mean {:.3} p95 {} max {}",
            100.0 * self.covered() as f64 / all as f64,
            s.mean,
            s.p95,
            s.max,
            r.mean,
            r.p95,
            r.max
        )
    }
}

impl TerrainRenderer {
    /// Count the fragments of the last rendered frame's terrain draws per pixel (see the module). Call right after
    /// [`render`](TerrainRenderer::render) of `plan`: the frame's ring set (globals, node records, tile references) is still the one it wrote.
    pub fn depth_complexity(&self, ctx: &GpuContext, plan: &planet_frame::TerrainPlan) -> DepthComplexity {
        let device = &ctx.device;
        let (w, h) = self.size;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("terrain-count"),
            source: wgpu::ShaderSource::Wgsl(format!("{}\n{COUNT_SOURCE}", crate::compact_terrain_shader(self.cells)).into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("terrain-count"),
            bind_group_layouts: &[Some(&self.bgl), Some(&self.compact.bgl_frame), Some(&self.compact.bgl_block)],
            immediate_size: 0,
        });
        let add = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        let make = |cut: bool, depth: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("terrain-count"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs_count"),
                    compilation_options: super::fragment_options(cut),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: COUNT_FORMAT,
                        blend: Some(wgpu::BlendState { color: add, alpha: add }),
                        write_mask: wgpu::ColorWrites::RED,
                    })],
                }),
                primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
                depth_stencil: depth.then(|| wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(DEPTH_COMPARE),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let target = |label| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: COUNT_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            })
        };
        let depth = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("terrain-count-depth"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let depth_view = depth.create_view(&Default::default());
        let set = &self.ring[(self.frame % super::RING as u64) as usize];
        let masked: Vec<bool> = plan.nodes.iter().map(|d| d.quadrants != planet_frame::ALL_QUADRANTS).collect();
        let grouped = planet_frame::draw::build_draw_list_grouped(
            &plan
                .nodes
                .iter()
                .zip(&masked)
                .map(|(d, &m)| (buffer_of(self.tiles[&d.tile].slot, self.pool.block_slots), m))
                .collect::<Vec<_>>(),
            self.index_count,
        );
        let (shaded_tex, raster_tex) = (target("terrain-count-shaded"), target("terrain-count-rasterized"));
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("terrain-count") });
        for (tex, with_depth) in [(&shaded_tex, true), (&raster_tex, false)] {
            let view = tex.create_view(&Default::default());
            let (whole, cut) = (make(false, with_depth), make(true, with_depth));
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("terrain-count"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: with_depth.then_some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.set_bind_group(0, &set.bind, &[]);
            pass.set_bind_group(1, &set.frame_bind, &[]);
            // The lit pass's order (REND-015, REND-089): grouped by class and block, the plan's order within each group.
            let mut bound: Option<u32> = None;
            for run in &grouped.runs {
                let first = grouped.records[run.first as usize].first_instance as usize;
                pass.set_pipeline(if masked[first] { &cut } else { &whole });
                let b = run.buffer.0;
                if bound != Some(b) {
                    pass.set_bind_group(2, &self.compact.blocks[b as usize].as_ref().expect("block of a resident tile").bind, &[]);
                    bound = Some(b);
                }
                for r in &grouped.records[run.first as usize..(run.first + run.count) as usize] {
                    pass.draw_indexed(0..self.index_count, 0, r.first_instance..r.first_instance + 1);
                }
            }
        }
        ctx.queue.submit([encoder.finish()]);
        DepthComplexity { width: w, height: h, shaded: read_r16(ctx, &shaded_tex, w, h), rasterized: read_r16(ctx, &raster_tex, w, h) }
    }
}

/// The counts of an R16Float target as integers (exact: every count is an integer below 2048).
fn read_r16(ctx: &GpuContext, texture: &wgpu::Texture, w: u32, h: u32) -> Vec<u16> {
    let unpadded = w * 2;
    let padded = unpadded.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let readback = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("terrain-count-readback"),
        size: u64::from(padded * h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = ctx.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("terrain-count-readback") });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded), rows_per_image: Some(h) },
        },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    ctx.queue.submit([encoder.finish()]);
    let slice = readback.slice(..);
    slice.map_async(wgpu::MapMode::Read, |r| r.expect("readback map failed"));
    ctx.device.poll(wgpu::PollType::wait_indefinitely()).expect("device poll failed");
    let data = slice.get_mapped_range().expect("readback range");
    let mut out = Vec::with_capacity((w * h) as usize);
    for row in data.chunks_exact(padded as usize) {
        for px in row[..unpadded as usize].as_chunks::<2>().0 {
            let v = crate::lit::f16_bits_to_f32(u16::from_le_bytes(*px));
            out.push(v.round() as u16);
        }
    }
    drop(data);
    readback.unmap();
    out
}
