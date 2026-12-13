//! The depth complexity of the terrain pass (REND-089, TEST-230; from SPIKE-162). A measurement-only
//! counter view: the lit pass's own draws (the compact vertex stage, the plan's node order with the whole nodes first and the cut nodes after,
//! the reversed-Z depth test and clear) with a fragment stage that adds 1 into an R16Float target by additive blending. Three counts per pixel:
//! `shaded` with the pass's depth test and writes (the fragments early depth leaves to the fragment stage), `tied` the fragments at the
//! pixel's final depth (an `Equal` test against the shaded replay's depth, no writes; two or more is a pixel whose colour depends on the
//! draw order, REND-089's equal depths), `rasterized` without a depth attachment (the geometry's depth complexity); and the final depth. Read back after a [`TerrainRenderer::render`] of the same plan, in its own submission, so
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
    /// Per pixel, row-major: the shaded, the tied and the rasterized count.
    pub shaded: Vec<u16>,
    pub tied: Vec<u16>,
    pub rasterized: Vec<u16>,
    /// Per pixel, row-major: the final reversed-Z depth (0 where nothing is drawn).
    pub depth: Vec<f32>,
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

    /// Pixels where two or more fragments reach the final depth: the draw order picks their colour (REND-089's equal depths).
    pub fn tied_pixels(&self) -> usize {
        self.tied.iter().filter(|&&c| c >= 2).count()
    }

    pub fn shaded_stats(&self) -> CountStats {
        self.stats(&self.shaded)
    }

    pub fn rasterized_stats(&self) -> CountStats {
        self.stats(&self.rasterized)
    }

    /// One line for a log: the covered share, the tied pixels, then shaded and rasterized mean, p95 and max.
    pub fn line(&self) -> String {
        let (s, r) = (self.shaded_stats(), self.rasterized_stats());
        let all = (self.width as usize * self.height as usize).max(1);
        format!(
            "covered {:.1} %; tied pixels {}; shaded mean {:.3} p95 {} max {}; rasterized mean {:.3} p95 {} max {}",
            100.0 * self.covered() as f64 / all as f64,
            self.tied_pixels(),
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
        // The depth state of a replay: none (rasterized), the pass's test and writes (shaded), or equal to the final depth (tied).
        let make = |cut: bool, depth: Option<(wgpu::CompareFunction, bool)>| {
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
                depth_stencil: depth.map(|(compare, write)| wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(write),
                    depth_compare: Some(compare),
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
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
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
        let (shaded_tex, tied_tex, raster_tex) =
            (target("terrain-count-shaded"), target("terrain-count-tied"), target("terrain-count-rasterized"));
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("terrain-count") });
        // In this order: the shaded replay leaves the final depth, which the tied replay tests for equality (clear 0 first, then load).
        let replays = [
            (&shaded_tex, Some((DEPTH_COMPARE, true)), wgpu::LoadOp::Clear(0.0)),
            (&tied_tex, Some((wgpu::CompareFunction::Equal, false)), wgpu::LoadOp::Load),
            (&raster_tex, None, wgpu::LoadOp::Clear(0.0)),
        ];
        for (tex, depth_state, depth_load) in replays {
            let view = tex.create_view(&Default::default());
            let (whole, cut) = (make(false, depth_state), make(true, depth_state));
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("terrain-count"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: depth_state.map(|_| wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_view,
                    depth_ops: Some(wgpu::Operations { load: depth_load, store: wgpu::StoreOp::Store }),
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
        DepthComplexity {
            width: w,
            height: h,
            shaded: read_r16(ctx, &shaded_tex, w, h),
            tied: read_r16(ctx, &tied_tex, w, h),
            rasterized: read_r16(ctx, &raster_tex, w, h),
            depth: read_texels(ctx, &depth, wgpu::TextureAspect::DepthOnly, w, h).into_iter().map(f32::from_le_bytes).collect(),
        }
    }
}

/// The counts of an R16Float target as integers (exact: every count is an integer below 2048).
fn read_r16(ctx: &GpuContext, texture: &wgpu::Texture, w: u32, h: u32) -> Vec<u16> {
    read_texels::<2>(ctx, texture, wgpu::TextureAspect::All, w, h)
        .into_iter()
        .map(|px| crate::lit::f16_bits_to_f32(u16::from_le_bytes(px)).round() as u16)
        .collect()
}

/// The texels of one aspect of a texture of `N` bytes a texel, row-major.
fn read_texels<const N: usize>(ctx: &GpuContext, texture: &wgpu::Texture, aspect: wgpu::TextureAspect, w: u32, h: u32) -> Vec<[u8; N]> {
    let unpadded = w * N as u32;
    let padded = unpadded.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let readback = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("terrain-count-readback"),
        size: u64::from(padded * h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = ctx.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("terrain-count-readback") });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect },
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
        out.extend_from_slice(row[..unpadded as usize].as_chunks::<N>().0);
    }
    drop(data);
    readback.unmap();
    out
}
