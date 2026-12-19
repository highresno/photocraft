//! fork(pixel-effects): Volumetric Light, Depth Fog and Rim Light drawn on the graphics card
//! (UPSTREAM.md › Light and retro effects › Light effects on the GPU). Glow, Light Leak, Bokeh,
//! Dust and Lens Flare go on to `hr_light_fx.rs`.
//!
//! The CPU works out each effect's small guide (`photocraft_algo::hr_looks::gpu`); this pass
//! uploads it, blurs Volumetric Light's beams toward the light in three passes at the guide's
//! fine size, then lights the picture in chunks of up to 4096 px a side and reads them back into
//! a copy of the surface. One fragment shader (`hr_looks.wgsl`) mirrors the CPU kernels. Built on
//! demand by the app; any GPU error is an `Err` and the app goes back to the CPU.

use photocraft_algo::hr_looks::GuideData;
use photocraft_algo::hr_looks::gpu::GpuLook;
use photocraft_color::SampleType;
use photocraft_geom::Rect;
use photocraft_raster::{Interrupt, Surface};

use crate::Unsupported;

/// The pass's WGSL source.
pub const HR_LOOKS_SHADER: &str = include_str!("hr_looks.wgsl");

/// `Params` in the shader: 8 rows of 16 bytes.
const PARAMS_SIZE: u64 = 8 * 16;

/// The texture the picture goes through the pass in: 8-bit pictures as they are, deeper ones as
/// floats.
pub(crate) fn pixel_format(sample: SampleType) -> wgpu::TextureFormat {
    match sample {
        SampleType::U8 => wgpu::TextureFormat::Rgba8Unorm,
        _ => wgpu::TextureFormat::Rgba32Float,
    }
}

pub(crate) fn texel_bytes(f: wgpu::TextureFormat) -> u32 {
    if f == wgpu::TextureFormat::Rgba8Unorm { 4 } else { 16 }
}

/// The longest chunk side: 64 MB per texture either way.
pub(crate) fn chunk_side(f: wgpu::TextureFormat, max: u32) -> u32 {
    (if f == wgpu::TextureFormat::Rgba8Unorm { 4096 } else { 2048 }).min(max).max(1)
}

struct Chunk {
    format: wgpu::TextureFormat,
    size: [u32; 2],
    src: wgpu::Texture,
    src_view: wgpu::TextureView,
    dst: wgpu::Texture,
    dst_view: wgpu::TextureView,
    readback: wgpu::Buffer,
    row: u32,
}

impl Chunk {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat, size: [u32; 2]) -> Self {
        let tex = |label, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let src = tex("pc_hr_looks_src", wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST);
        let dst = tex("pc_hr_looks_dst", wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC);
        let row = (size[0] * texel_bytes(format)).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pc_hr_looks_readback"),
            size: u64::from(row) * u64::from(size[1]),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Chunk { format, size, src_view: src.create_view(&Default::default()), src, dst_view: dst.create_view(&Default::default()), dst, readback, row }
    }
}

/// The light effects' pass and the chunk textures it keeps between runs.
pub struct LightLooks {
    fs: [wgpu::RenderPipeline; 2],
    beam: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    chunk: Option<Chunk>,
    /// fork(pixel-effects): Bokeh, Dust, Light Leak, Glow and Lens Flare (`hr_light_fx.rs`); `None`
    /// when the driver couldn't build them (they stay on the CPU, the others don't).
    fx: Option<crate::hr_light_fx::LightFx>,
}

impl LightLooks {
    /// Whether `adapter` can render the pass's `Rgba32Float` and `R32Float` targets.
    pub fn supported(adapter: &wgpu::Adapter) -> bool {
        [wgpu::TextureFormat::Rgba32Float, wgpu::TextureFormat::R32Float, wgpu::TextureFormat::Rgba8Unorm]
            .iter()
            .all(|f| adapter.get_texture_format_features(*f).allowed_usages.contains(wgpu::TextureUsages::RENDER_ATTACHMENT))
    }

    /// Builds the pipelines; one the driver can't build is an `Err` (the app keeps the CPU).
    pub fn new(device: &wgpu::Device) -> Result<Self, Unsupported> {
        match crate::first_error(device, || Self::build(device)) {
            (pass, None) => Ok(pass),
            (_, Some(e)) => Err(Unsupported(format!("couldn't build the light effects' GPU pipeline: {e}"))),
        }
    }

    fn build(device: &wgpu::Device) -> Self {
        let fx = match crate::first_error(device, || crate::hr_light_fx::LightFx::build(device)) {
            (fx, None) => Some(fx),
            (_, Some(e)) => {
                log::warn!("couldn't build the GPU pipeline for Glow, Light Leak, Bokeh, Dust and Lens Flare: {e}; they draw on the CPU");
                None
            }
        };
        let module =
            device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("pc_hr_looks"), source: wgpu::ShaderSource::Wgsl(HR_LOOKS_SHADER.into()) });
        let texture = |binding, view_dimension| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture { multisampled: false, sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("pc_hr_looks"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(PARAMS_SIZE),
                    },
                    count: None,
                },
                texture(1, wgpu::TextureViewDimension::D2),
                texture(2, wgpu::TextureViewDimension::D2Array),
                texture(3, wgpu::TextureViewDimension::D2),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("pc_hr_looks"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |entry: &str, format: wgpu::TextureFormat| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), buffers: &[], compilation_options: Default::default() },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(entry),
                    targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
                    compilation_options: Default::default(),
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        LightLooks {
            fs: [pipeline("fs", wgpu::TextureFormat::Rgba8Unorm), pipeline("fs", wgpu::TextureFormat::Rgba32Float)],
            beam: pipeline("fs_beam", wgpu::TextureFormat::R32Float),
            layout,
            chunk: None,
            fx,
        }
    }

    /// `look` drawn over `area` of `surface` (RGB; 8, 16 or 32 bits), on a copy. `Ok(None)` when
    /// cancelled; GPU errors and a lost device are `Err`.
    #[cfg(not(target_arch = "wasm32"))]
    #[allow(clippy::too_many_arguments)]
    pub fn apply(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        health: Option<&crate::DeviceHealth>,
        look: &GpuLook,
        surface: &Surface,
        area: Rect,
        ctl: &Interrupt,
    ) -> Result<Option<Surface>, Unsupported> {
        if let Some(f) = health.and_then(crate::DeviceHealth::fault) {
            return Err(Unsupported(f.to_string()));
        }
        let (result, error) = crate::first_error(device, || self.apply_inner(device, queue, health, look, surface, area, ctl));
        match error {
            Some(e) => {
                self.chunk = None;
                Err(Unsupported(format!("the light effects' GPU pass failed: {e}")))
            }
            None => result,
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[allow(clippy::too_many_arguments)]
    fn apply_inner(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        health: Option<&crate::DeviceHealth>,
        look: &GpuLook,
        surface: &Surface,
        area: Rect,
        ctl: &Interrupt,
    ) -> Result<Option<Surface>, Unsupported> {
        if crate::hr_light_fx::LightFx::handles(look) {
            return match &self.fx {
                Some(fx) => fx.apply(device, queue, health, look, surface, area, ctl),
                None => Ok(None),
            };
        }
        let mut out = surface.clone();
        if area.is_empty() {
            return Ok(Some(out));
        }
        let fmt = surface.format();
        let format = pixel_format(fmt.sample);
        let max = device.limits().max_texture_dimension_2d;
        let side = chunk_side(format, max);
        let (guide, color, kind, coarse) = match look {
            GpuLook::DepthFog { guide, color } => (guide, *color, 0.0, guide.planes.len().min(1)),
            GpuLook::RimLight { guide } => (guide, [0.0; 3], 1.0, guide.planes.len().min(3)),
            GpuLook::VolumetricLight(v) => (&v.coarse, v.color, 2.0, v.coarse.planes.len().min(3)),
            _ => return Ok(None),
        };
        let guide_tex = upload_planes(device, queue, guide, coarse)?;
        let guide_view = guide_tex.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        let vol = match look {
            GpuLook::VolumetricLight(v) => Some(v),
            _ => None,
        };
        let params = |origin: [f32; 2], beam: [f32; 4], amount_tail: [f32; 2]| -> Vec<u8> {
            let fine = vol.and_then(|v| v.open.as_deref());
            let rows: [[f32; 4]; 8] = [
                [origin[0], origin[1], kind, 0.0],
                [area.x0 as f32, area.y0 as f32, area.x1 as f32, area.y1 as f32],
                [guide.rect.x0 as f32, guide.rect.y0 as f32, guide.step.max(1e-6), 0.0],
                fine.map_or([0.0, 0.0, 1.0, 0.0], |f| [f.rect.x0 as f32, f.rect.y0 as f32, f.step.max(1e-6), 1.0]),
                vol.map_or([0.0, 0.0, 1.0, 1.0], |v| [v.light[0], v.light[1], v.core_r.max(1e-6), v.scatter_r.max(1e-6)]),
                [vol.map_or(0.0, |v| v.intensity), vol.map_or(0.0, |v| v.shafts), amount_tail[0], amount_tail[1]],
                [color[0], color[1], color[2], 1.0],
                beam,
            ];
            rows.iter().flatten().flat_map(|v| v.to_le_bytes()).collect()
        };
        let uniform = |bytes: &[u8]| {
            let b = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("pc_hr_looks_params"),
                size: PARAMS_SIZE,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&b, 0, bytes);
            b
        };
        let dummy = r32(device, [1, 1], "pc_hr_looks_dummy");
        let dummy_view = dummy.create_view(&Default::default());
        // A 1×1 stand-in for the picture in the beam passes.
        let dummy_src = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("pc_hr_looks_dummy_src"),
            size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let dummy_src_view = dummy_src.create_view(&Default::default());
        let group = |params: &wgpu::Buffer, src: &wgpu::TextureView, beam: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("pc_hr_looks"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: params.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(src) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&guide_view) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(beam) },
                ],
            })
        };
        // The beams: three radial passes at the fine size, as on the CPU (`beams` in volumetric.rs).
        let mut beams = None;
        if let Some((v, open)) = vol.and_then(|v| v.open.as_deref().map(|o| (v, o))) {
            let size = [u32::try_from(open.w).unwrap_or(0), u32::try_from(open.h).unwrap_or(0)];
            if size[0] == 0 || size[1] == 0 || size[0] > max || size[1] > max {
                return Err(Unsupported("the beams don't fit the GPU's textures".into()));
            }
            let first = r32(device, size, "pc_hr_looks_open");
            let plane = open.planes.first().ok_or_else(|| Unsupported("no beam plane".into()))?;
            if plane.len() < open.w * open.h {
                return Err(Unsupported("short beam plane".into()));
            }
            write_r32(queue, &first, size, plane);
            let ping = r32(device, size, "pc_hr_looks_beams_a");
            let pong = r32(device, size, "pc_hr_looks_beams_b");
            let step = open.step.max(1e-6);
            let light = [(v.light[0] - open.rect.x0 as f32) / step, (v.light[1] - open.rect.y0 as f32) / step, 0.0, 0.0];
            let taps = 8.0f32;
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("pc_hr_looks_beams") });
            let passes = [(&first, &ping, v.reach, 0.6), (&ping, &pong, v.reach / taps, 0.0), (&pong, &ping, v.reach / (taps * taps), 0.0)];
            for (from, to, span, decay) in passes {
                let p = uniform(&params([0.0, 0.0], light, [span, decay]));
                let from_view = from.create_view(&Default::default());
                let to_view = to.create_view(&Default::default());
                draw(&mut encoder, &self.beam, &group(&p, &dummy_src_view, &from_view), &to_view);
            }
            queue.submit([encoder.finish()]);
            beams = Some(ping);
        }
        let beam_view = beams.as_ref().map_or(dummy_view, |b| b.create_view(&Default::default()));
        let chunks = chunks_of(area, side);
        let fmt_pipeline = if format == wgpu::TextureFormat::Rgba8Unorm { &self.fs[0] } else { &self.fs[1] };
        for (i, c) in chunks.iter().enumerate() {
            if ctl.cancelled() {
                return Ok(None);
            }
            let size = [c.width(), c.height()];
            let chunk = match self.chunk.take() {
                Some(ch) if ch.format == format && ch.size == size => ch,
                _ => Chunk::new(device, format, size),
            };
            let chunk = self.chunk.insert(chunk);
            let bytes = surface.try_to_interleaved(*c).map_err(|e| Unsupported(format!("couldn't read the picture: {e:?}")))?;
            let upload = to_texels(&bytes, fmt.sample, fmt.alpha, fmt.channels());
            queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture: &chunk.src, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                &upload,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size[0] * texel_bytes(format)), rows_per_image: Some(size[1]) },
                wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
            );
            drop(upload);
            let p = uniform(&params([c.x0 as f32, c.y0 as f32], [0.0; 4], [0.0, 0.0]));
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("pc_hr_looks") });
            draw(&mut encoder, fmt_pipeline, &group(&p, &chunk.src_view, &beam_view), &chunk.dst_view);
            encoder.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo { texture: &chunk.dst, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                wgpu::TexelCopyBufferInfo {
                    buffer: &chunk.readback,
                    layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(chunk.row), rows_per_image: Some(size[1]) },
                },
                wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
            );
            let index = queue.submit([encoder.finish()]);
            chunk.readback.slice(..).map_async(wgpu::MapMode::Read, |_| {});
            match health {
                Some(h) => {
                    if !h.wait(device, Some(index)) {
                        return Err(Unsupported(h.fault().map_or_else(|| "GPU device lost".into(), |f| f.to_string())));
                    }
                }
                None => {
                    device
                        .poll(wgpu::PollType::Wait { submission_index: Some(index), timeout: None })
                        .map_err(|e| Unsupported(format!("GPU wait failed: {e}")))?;
                }
            }
            let written = {
                let data = chunk.readback.slice(..).get_mapped_range().map_err(|e| Unsupported(format!("GPU readback failed: {e:?}")))?;
                from_texels(&data, chunk.row as usize, size, fmt.sample, fmt.alpha, fmt.channels())
            };
            chunk.readback.unmap();
            let written = written.ok_or_else(|| Unsupported("short GPU readback".into()))?;
            out.try_write_interleaved(*c, &written).map_err(|e| Unsupported(format!("couldn't write the picture: {e:?}")))?;
            ctl.progress(0.98 * (i + 1) as f32 / chunks.len().max(1) as f32);
        }
        Ok(Some(out))
    }
}

/// `area` cut into chunks of at most `side` px a side.
pub(crate) fn chunks_of(area: Rect, side: u32) -> Vec<Rect> {
    let side = i32::try_from(side).unwrap_or(2048).max(1);
    let mut out = Vec::new();
    let mut y = area.y0;
    while y < area.y1 {
        let mut x = area.x0;
        let y1 = y.saturating_add(side).min(area.y1);
        while x < area.x1 {
            let x1 = x.saturating_add(side).min(area.x1);
            out.push(Rect::new(x, y, x1, y1));
            x = x1;
        }
        y = y1;
    }
    out
}

fn r32(device: &wgpu::Device, size: [u32; 2], label: &str) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: size[0].max(1), height: size[1].max(1), depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R32Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    })
}

fn write_r32(queue: &wgpu::Queue, tex: &wgpu::Texture, size: [u32; 2], plane: &[f32]) {
    let n = size[0] as usize * size[1] as usize;
    queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        bytemuck::cast_slice(plane.get(..n).unwrap_or(plane)),
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size[0] * 4), rows_per_image: Some(size[1]) },
        wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
    );
}

/// The guide's first `layers` planes as an `R32Float` array (at least one layer).
fn upload_planes(device: &wgpu::Device, queue: &wgpu::Queue, g: &GuideData, layers: usize) -> Result<wgpu::Texture, Unsupported> {
    let (w, h) = (u32::try_from(g.w).unwrap_or(0), u32::try_from(g.h).unwrap_or(0));
    let max = device.limits().max_texture_dimension_2d;
    if w == 0 || h == 0 || w > max || h > max {
        return Err(Unsupported(format!("a {w}×{h} guide doesn't fit the GPU's textures")));
    }
    let layers = layers.max(1);
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("pc_hr_looks_guide"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: layers as u32 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R32Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let n = g.w * g.h;
    let zero = vec![0.0f32; n];
    for k in 0..layers {
        let plane = g.planes.get(k).filter(|p| p.len() >= n).map_or(zero.as_slice(), |p| &p[..n]);
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: 0, origin: wgpu::Origin3d { x: 0, y: 0, z: k as u32 }, aspect: wgpu::TextureAspect::All },
            bytemuck::cast_slice(plane),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
    }
    Ok(tex)
}

/// One full-target pass of `pipeline` into `target`.
fn draw(encoder: &mut wgpu::CommandEncoder, pipeline: &wgpu::RenderPipeline, group: &wgpu::BindGroup, target: &wgpu::TextureView) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("pc_hr_looks"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, group, &[]);
    pass.draw(0..3, 0..1);
}

/// A surface's encoded RGB(A) samples as the pass's texels (alpha 1 where there is none).
pub(crate) fn to_texels(bytes: &[u8], sample: SampleType, alpha: bool, channels: usize) -> Vec<u8> {
    let ch = channels.max(1);
    match sample {
        SampleType::U8 if alpha && ch == 4 => bytes.to_vec(),
        SampleType::U8 => {
            bytes.chunks_exact(ch).flat_map(|p| [p.first(), p.get(1), p.get(2)].map(|v| v.copied().unwrap_or(0)).into_iter().chain([255])).collect()
        }
        SampleType::U16 | SampleType::F32 => {
            let size = if sample == SampleType::U16 { 2 } else { 4 };
            let read = |b: &[u8]| -> f32 {
                match b {
                    [a, b2] => f32::from(u16::from_ne_bytes([*a, *b2])) / 65535.0,
                    [a, b2, c, d] => f32::from_ne_bytes([*a, *b2, *c, *d]),
                    _ => 0.0,
                }
            };
            let mut out = Vec::with_capacity(bytes.len() / (ch * size) * 16);
            for p in bytes.chunks_exact(ch * size) {
                let s = |k: usize| p.get(k * size..(k + 1) * size).map_or(0.0, read);
                let a = if alpha { s(3) } else { 1.0 };
                for v in [s(0), s(1), s(2), a] {
                    out.extend_from_slice(&v.to_ne_bytes());
                }
            }
            out
        }
    }
}

/// The pass's texels (rows `row` bytes apart) back in the surface's encoding. `None` when short.
pub(crate) fn from_texels(data: &[u8], row: usize, size: [u32; 2], sample: SampleType, alpha: bool, channels: usize) -> Option<Vec<u8>> {
    let (w, h) = (size[0] as usize, size[1] as usize);
    let texel = if sample == SampleType::U8 { 4 } else { 16 };
    let ch = channels.max(1);
    let keep = if alpha { 4 } else { 3 }.min(ch);
    let bytes = match sample {
        SampleType::U8 => 1,
        SampleType::U16 => 2,
        SampleType::F32 => 4,
    };
    let mut out = Vec::with_capacity(w * h * ch * bytes);
    for y in 0..h {
        let line = data.get(y * row..y * row + w * texel)?;
        match sample {
            SampleType::U8 if keep == 4 && ch == 4 => out.extend_from_slice(line),
            SampleType::U8 => {
                for p in line.chunks_exact(4) {
                    out.extend_from_slice(p.get(..keep)?);
                    out.extend(std::iter::repeat_n(0u8, ch - keep));
                }
            }
            _ => {
                for p in line.chunks_exact(16) {
                    for k in 0..ch {
                        let v = if k < keep { p.get(k * 4..k * 4 + 4).map_or(0.0, |b| f32::from_ne_bytes([b[0], b[1], b[2], b[3]])) } else { 0.0 };
                        if sample == SampleType::U16 {
                            out.extend_from_slice(&((v.clamp(0.0, 1.0) * 65535.0 + 0.5) as u16).to_ne_bytes());
                        } else {
                            out.extend_from_slice(&v.to_ne_bytes());
                        }
                    }
                }
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunks_cover_the_area_once() {
        let area = Rect::new(-10, 5, 5000, 4100);
        let cs = chunks_of(area, 2048);
        let total: u64 = cs.iter().map(|c| u64::from(c.width()) * u64::from(c.height())).sum();
        assert_eq!(total, u64::from(area.width()) * u64::from(area.height()));
        assert!(cs.iter().all(|c| c.width() <= 2048 && c.height() <= 2048 && area.contains_rect(c)));
    }
}
