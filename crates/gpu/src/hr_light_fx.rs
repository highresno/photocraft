//! fork(pixel-effects): Bokeh, Dust, Light Leak, Glow and Lens Flare drawn on the graphics card
//! (UPSTREAM.md › Light and retro effects › Light effects on the GPU).
//!
//! The CPU prepares each effect (`photocraft_algo::hr_looks::gpu`): the marks, leaks, flares and
//! their ghosts, the starburst pattern, Glow's wide levels. This pass uploads that once, then per
//! chunk of the picture (up to 4096 px a side) draws the light and screens or adds it over the
//! pixels (`hr_light_fx.wgsl`), and reads the chunk back into a copy of the surface:
//!
//! - Bokeh and Dust: each mark is a quad whose fragments add its light into a half-float target;
//!   a second pass screens the sum over the picture.
//! - Light Leak and Lens Flare: one pass, every leak or flare per pixel.
//! - Glow: each pixel's light over the chunk and its halo, the finest blur in six box passes, then
//!   the wide levels added and the light laid over the picture.
//!
//! Lives beside `hr_looks.rs` (Volumetric Light, Depth Fog, Rim Light), which hands the new
//! effects here. A pipeline the driver can't build leaves these effects on the CPU only.

use photocraft_algo::hr_looks::gpu::{FlaresJob, GlowJob, GpuLook, LeakJob, LeakLook, mark_rows};
use photocraft_geom::Rect;
use photocraft_raster::{Interrupt, Surface};

use crate::Unsupported;
use crate::hr_looks::{chunk_side, chunks_of, from_texels, pixel_format, texel_bytes, to_texels};

/// The pass's WGSL source.
pub const HR_LIGHT_FX_SHADER: &str = include_str!("hr_light_fx.wgsl");

/// `Params` in the shader: 16 rows of 16 bytes.
const ROWS: usize = 16;
const PARAMS_SIZE: u64 = (ROWS * 16) as u64;
/// The marks' light adds up in half floats (blendable on every card).
const ACC: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// Glow's light and its blur.
const WORK: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;

type Rows = [[f32; 4]; ROWS];

fn bits(v: u32) -> f32 {
    f32::from_bits(v)
}

/// One output pipeline per pixel texture format (8-bit, float).
/// A pipeline, or `None` where the driver could not build it: the effects that need it draw on the
/// CPU, the others stay on the GPU.
type Pipe = Option<wgpu::RenderPipeline>;

struct Out {
    screen: Pipe,
    leak: Pipe,
    glow: Pipe,
    flare: Pipe,
}

pub(crate) struct LightFx {
    layout: wgpu::BindGroupLayout,
    mark: Pipe,
    emit: Pipe,
    box_pass: Pipe,
    out: [Out; 2],
}

/// What one effect needs on the card, uploaded once per run.
struct Upload {
    recs: wgpu::Buffer,
    ghosts: wgpu::Buffer,
    stars: wgpu::Buffer,
    guide: wgpu::TextureView,
    /// Rows shared by every chunk.
    rows: Rows,
    /// Marks to draw (Bokeh, Dust).
    marks: u32,
    halo: i32,
}

impl LightFx {
    pub(crate) fn build(device: &wgpu::Device) -> Self {
        let module = device
            .create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("pc_hr_light_fx"), source: wgpu::ShaderSource::Wgsl(HR_LIGHT_FX_SHADER.into()) });
        let both = wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT;
        let texture = |binding, view_dimension| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture { multisampled: false, sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension },
            count: None,
        };
        let storage = |binding, visibility| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("pc_hr_light_fx"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: both,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(PARAMS_SIZE),
                    },
                    count: None,
                },
                texture(1, wgpu::TextureViewDimension::D2),
                texture(2, wgpu::TextureViewDimension::D2),
                texture(3, wgpu::TextureViewDimension::D2Array),
                storage(4, both),
                storage(5, wgpu::ShaderStages::FRAGMENT),
                storage(6, wgpu::ShaderStages::FRAGMENT),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("pc_hr_light_fx"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |vs: &str, fs: &str, format: wgpu::TextureFormat, blend: Option<wgpu::BlendState>| {
            let (built, error) = crate::first_error(device, || device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fs),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState { module: &module, entry_point: Some(vs), buffers: &[], compilation_options: Default::default() },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(fs),
                    targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
                    compilation_options: Default::default(),
                }),
                multiview_mask: None,
                cache: None,
            }));
            match error {
                None => Some(built),
                Some(e) => {
                    log::warn!("couldn't build the GPU pipeline {fs}: {e}; the effects that use it draw on the CPU");
                    None
                }
            }
        };
        let add = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
        let out = |format| Out {
            screen: pipeline("vs", "fs_screen", format, None),
            leak: pipeline("vs", "fs_leak", format, None),
            glow: pipeline("vs", "fs_glow", format, None),
            flare: pipeline("vs", "fs_flare", format, None),
        };
        LightFx {
            mark: pipeline("vs_mark", "fs_mark", ACC, Some(wgpu::BlendState { color: add, alpha: add })),
            emit: pipeline("vs", "fs_emit", WORK, None),
            box_pass: pipeline("vs", "fs_box", WORK, None),
            out: [out(wgpu::TextureFormat::Rgba8Unorm), out(wgpu::TextureFormat::Rgba32Float)],
            layout,
        }
    }

    /// Whether this pass draws `look`.
    pub(crate) fn handles(look: &GpuLook) -> bool {
        matches!(look, GpuLook::Marks(_) | GpuLook::LightLeak { .. } | GpuLook::Glow(_) | GpuLook::LensFlare(_))
    }

    /// `look` drawn over `area` of `surface` on a copy. `Ok(None)`: cancelled, or the effect is
    /// too big for this card (the CPU draws it).
    #[cfg(not(target_arch = "wasm32"))]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn apply(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        health: Option<&crate::DeviceHealth>,
        look: &GpuLook,
        surface: &Surface,
        area: Rect,
        ctl: &Interrupt,
    ) -> Result<Option<Surface>, Unsupported> {
        let mut out = surface.clone();
        if area.is_empty() {
            return Ok(Some(out));
        }
        let fmt = surface.format();
        let format = pixel_format(fmt.sample);
        let fi = usize::from(format != wgpu::TextureFormat::Rgba8Unorm);
        let outs = &self.out[fi];
        let out_pipe = match look {
            GpuLook::Marks(_) => &outs.screen,
            GpuLook::LightLeak { .. } => &outs.leak,
            GpuLook::Glow(_) => &outs.glow,
            _ => &outs.flare,
        };
        let Some(out_pipe) = out_pipe.as_ref() else { return Ok(None) };
        if (matches!(look, GpuLook::Marks(_)) && self.mark.is_none()) || (matches!(look, GpuLook::Glow(_)) && (self.emit.is_none() || self.box_pass.is_none())) {
            return Ok(None);
        }
        let Some(up) = self.upload(device, queue, look)? else { return Ok(None) };
        let max = device.limits().max_texture_dimension_2d;
        let side = chunk_side(format, max).saturating_sub(2 * up.halo.max(0) as u32).max(64);
        let chunks = chunks_of(area, side);
        let uniform = |rows: &Rows| {
            let b = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("pc_hr_light_fx_params"),
                size: PARAMS_SIZE,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let bytes: Vec<u8> = rows.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
            queue.write_buffer(&b, 0, &bytes);
            b
        };
        let group = |params: &wgpu::Buffer, src: &wgpu::TextureView, light: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("pc_hr_light_fx"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: params.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(src) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(light) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&up.guide) },
                    wgpu::BindGroupEntry { binding: 4, resource: up.recs.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 5, resource: up.ghosts.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 6, resource: up.stars.as_entire_binding() },
                ],
            })
        };
        let usage_src = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST;
        let usage_work = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT;
        let dummy = tex(device, "pc_hr_light_fx_dummy", [1, 1], ACC, usage_work).create_view(&Default::default());
        let mut cache = Textures::default();
        for (i, c) in chunks.iter().enumerate() {
            if ctl.cancelled() {
                return Ok(None);
            }
            let region = c.inflate(up.halo.max(0));
            let rsize = [region.width(), region.height()];
            let size = [c.width(), c.height()];
            if rsize[0] > max || rsize[1] > max {
                return Ok(None);
            }
            let src = cache.get(device, 0, rsize, format, usage_src);
            let bytes = surface.try_to_interleaved(region).map_err(|e| Unsupported(format!("couldn't read the picture: {e:?}")))?;
            let upload = to_texels(&bytes, fmt.sample, fmt.alpha, fmt.channels());
            drop(bytes);
            queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture: &src, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                &upload,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(rsize[0] * texel_bytes(format)), rows_per_image: Some(rsize[1]) },
                wgpu::Extent3d { width: rsize[0], height: rsize[1], depth_or_array_layers: 1 },
            );
            drop(upload);
            let src_view = src.create_view(&Default::default());
            let mut rows = up.rows;
            rows[0] = [c.x0 as f32, c.y0 as f32, size[0] as f32, size[1] as f32];
            rows[1] = [area.x0 as f32, area.y0 as f32, area.x1 as f32, area.y1 as f32];
            rows[2][0] = up.halo.max(0) as f32;
            rows[2][1] = up.halo.max(0) as f32;
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("pc_hr_light_fx") });
            // The light, where the effect draws it in passes of its own.
            let light_view = match (look, &self.mark, &self.emit, &self.box_pass) {
                (GpuLook::Marks(_), Some(mark), _, _) => {
                    let acc = cache.get(device, 1, size, ACC, usage_work);
                    let view = acc.create_view(&Default::default());
                    let p = uniform(&rows);
                    let mut pass = begin(&mut encoder, &view);
                    pass.set_pipeline(mark);
                    pass.set_bind_group(0, &group(&p, &dummy, &dummy), &[]);
                    pass.draw(0..6, 0..up.marks);
                    drop(pass);
                    view
                }
                (GpuLook::Glow(g), _, Some(emit), Some(box_pass)) => {
                    let a = cache.get(device, 2, rsize, WORK, usage_work).create_view(&Default::default());
                    let b = cache.get(device, 3, rsize, WORK, usage_work).create_view(&Default::default());
                    let mut emit_rows = rows;
                    emit_rows[0] = [region.x0 as f32, region.y0 as f32, rsize[0] as f32, rsize[1] as f32];
                    let p = uniform(&emit_rows);
                    draw(&mut encoder, emit, &group(&p, &src_view, &dummy), &a);
                    // Three box passes across, then three down, as on the CPU.
                    let (mut from, mut to) = (a, b);
                    for dir in [0.0, 1.0] {
                        for r in g.radii.iter().filter(|r| **r > 0) {
                            let mut box_rows = emit_rows;
                            box_rows[4][0] = *r as f32;
                            box_rows[4][1] = dir;
                            let p = uniform(&box_rows);
                            draw(&mut encoder, box_pass, &group(&p, &dummy, &from), &to);
                            std::mem::swap(&mut from, &mut to);
                        }
                    }
                    from
                }
                _ => dummy.clone(),
            };
            let dst = cache.get(device, 4, size, format, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC);
            let dst_view = dst.create_view(&Default::default());
            let p = uniform(&rows);
            draw(&mut encoder, out_pipe, &group(&p, &src_view, &light_view), &dst_view);
            let row = (size[0] * texel_bytes(format)).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
            let readback = cache.readback(device, u64::from(row) * u64::from(size[1]));
            encoder.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo { texture: &dst, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                wgpu::TexelCopyBufferInfo {
                    buffer: &readback,
                    layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(size[1]) },
                },
                wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
            );
            let index = queue.submit([encoder.finish()]);
            readback.slice(..).map_async(wgpu::MapMode::Read, |_| {});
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
                let data = readback.slice(..).get_mapped_range().map_err(|e| Unsupported(format!("GPU readback failed: {e:?}")))?;
                from_texels(&data, row as usize, size, fmt.sample, fmt.alpha, fmt.channels())
            };
            readback.unmap();
            let written = written.ok_or_else(|| Unsupported("short GPU readback".into()))?;
            out.try_write_interleaved(*c, &written).map_err(|e| Unsupported(format!("couldn't write the picture: {e:?}")))?;
            ctl.progress(0.98 * (i + 1) as f32 / chunks.len().max(1) as f32);
        }
        Ok(Some(out))
    }

    /// The effect's records, ghosts, starbursts and guide on the card. `Ok(None)` when they don't
    /// fit its buffers.
    fn upload(&self, device: &wgpu::Device, queue: &wgpu::Queue, look: &GpuLook) -> Result<Option<Upload>, Unsupported> {
        let mut rows: Rows = [[0.0; 4]; ROWS];
        let mut recs: Vec<[f32; 4]> = Vec::new();
        let mut ghost_rows: Vec<[f32; 4]> = Vec::new();
        let mut star_data: Vec<f32> = Vec::new();
        let mut planes: Option<(u32, u32, Vec<Vec<f32>>)> = None;
        let (mut marks, mut halo) = (0u32, 0i32);
        match look {
            GpuLook::Marks(m) => {
                recs.extend(m.iter().flat_map(mark_rows));
                marks = m.len() as u32;
            }
            GpuLook::LightLeak { leaks, look } => leak_rows(&mut rows, &mut recs, leaks, look),
            GpuLook::Glow(g) => {
                halo = g.halo;
                glow_rows(&mut rows, g);
                if let Some(gd) = g.guide.as_deref() {
                    rows[7][0] = 1.0;
                    rows[10] = [gd.rect.x0 as f32, gd.rect.y0 as f32, gd.step.max(1e-6), 0.0];
                    planes = Some((gd.w as u32, gd.h as u32, gd.planes.iter().take(3).cloned().collect()));
                }
            }
            GpuLook::LensFlare(f) => {
                let Some(stars) = flare_rows(&mut recs, &mut ghost_rows, f) else { return Ok(None) };
                star_data = stars;
                rows[2][2] = f.flares.len() as f32;
                if let Some(img) = &f.image {
                    rows[7][1] = 1.0;
                    rows[10] = [img.origin[0], img.origin[1], img.step.max(1e-6), 0.0];
                    planes = Some((img.w, img.h, (0..3).map(|k| img.rgb.iter().map(|c| c[k]).collect()).collect()));
                }
            }
            _ => return Ok(None),
        }
        let limits = device.limits();
        let fits = |n: usize| (n as u64).saturating_mul(4) <= limits.max_storage_buffer_binding_size.min(limits.max_buffer_size);
        if !fits(recs.len() * 4) || !fits(ghost_rows.len() * 4) || !fits(star_data.len()) {
            return Ok(None);
        }
        let buffer = |label: &str, data: &[u8]| {
            let b = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: (data.len() as u64).max(16).next_multiple_of(4),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            if !data.is_empty() {
                queue.write_buffer(&b, 0, data);
            }
            b
        };
        let guide = match planes {
            Some((w, h, p)) if w > 0 && h > 0 => {
                if w > limits.max_texture_dimension_2d || h > limits.max_texture_dimension_2d {
                    return Ok(None);
                }
                upload_planes(device, queue, w, h, &p)
            }
            _ => upload_planes(device, queue, 1, 1, &[]),
        };
        Ok(Some(Upload {
            recs: buffer("pc_hr_light_fx_recs", bytemuck::cast_slice(&recs)),
            ghosts: buffer("pc_hr_light_fx_ghosts", bytemuck::cast_slice(&ghost_rows)),
            stars: buffer("pc_hr_light_fx_stars", bytemuck::cast_slice(&star_data)),
            guide: guide.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() }),
            rows,
            marks,
            halo,
        }))
    }
}

fn leak_rows(rows: &mut Rows, recs: &mut Vec<[f32; 4]>, leaks: &[LeakJob], look: &LeakLook) {
    // Four rows a leak (see `leak_light` in the shader): place, colour, look, prism turn.
    for l in leaks {
        recs.push([l.center[0], l.center[1], l.radius, l.angle]);
        recs.push([l.color[0], l.color[1], l.color[2], if l.edge { 1.0 } else { 0.0 }]);
        recs.push([l.intensity, l.soft, l.prism, l.width]);
        recs.push([l.turn, 0.0, 0.0, 0.0]);
    }
    rows[2][2] = leaks.len() as f32;
    rows[12] = [0.0, bits(look.seed), 0.0, 0.0];
}

fn glow_rows(rows: &mut Rows, g: &GlowJob) {
    if let Some(e) = g.extent {
        rows[2][3] = 1.0;
        rows[3] = [e.x0 as f32, e.y0 as f32, e.x1 as f32, e.y1 as f32];
    }
    rows[4] = [0.0, 0.0, g.w_fine, g.gain];
    let on = |b: bool| if b { 1.0 } else { 0.0 };
    rows[5] = [g.source as f32, on(g.halo_style), on(g.diffuse), on(g.over)];
    rows[6] = [g.tint, g.t, g.threshold, g.knee];
    rows[8] = [g.color[0], g.color[1], g.color[2], 0.0];
    rows[9] = [g.red[0], g.red[1], g.red[2], 0.0];
}

/// The flares' and ghosts' rows (11 and 3 each, see `shade` in the shader) and the starbursts'
/// samples. `None` when a pattern is malformed.
fn flare_rows(recs: &mut Vec<[f32; 4]>, ghosts: &mut Vec<[f32; 4]>, f: &FlaresJob) -> Option<Vec<f32>> {
    let mut stars = Vec::new();
    let mut offsets = Vec::with_capacity(f.stars.len());
    for s in &f.stars {
        let n = s.n as usize;
        if s.rgb.len() < n * n {
            return None;
        }
        offsets.push(u32::try_from(stars.len()).ok()?);
        stars.extend(s.rgb.iter().take(n * n).flatten());
    }
    for g in &f.ghosts {
        ghosts.push([g.pos[0], g.pos[1], g.r, 0.0]);
        ghosts.push([g.rgb[0], g.rgb[1], g.rgb[2], 0.0]);
        ghosts.push([bits(g.seed), bits(g.oct), 0.0, 0.0]);
    }
    for p in &f.flares {
        let star = p.star.and_then(|(i, amount, reach)| Some([amount, reach, bits(f.stars.get(i as usize)?.n), bits(*offsets.get(i as usize)?)]));
        let (dirt_a, dirt_b) = match p.dirt {
            Some((kind, amount, scale, spread, seed)) => ([amount, scale, spread, bits(kind)], [bits(seed), 0.0, 0.0, 0.0]),
            None => ([0.0; 4], [0.0; 4]),
        };
        recs.extend([
            [p.c[0], p.c[1], p.u, p.gain],
            [p.cos, p.sin, p.glow, p.core],
            [p.core_r, p.stretch, p.rays, p.ray_sharp],
            [p.streak, p.soft, p.halo, p.chroma],
            [p.tint[0], p.tint[1], p.tint[2], p.sides as f32],
            [p.streak_rgb[0], p.streak_rgb[1], p.streak_rgb[2], p.roundness],
            [p.aspect, p.reach, p.short, 0.0],
            [p.origin[0], p.origin[1], bits(p.ghost_first), bits(p.ghost_count)],
            star.unwrap_or([0.0; 4]),
            dirt_a,
            dirt_b,
        ]);
    }
    Some(stars)
}

/// Up to three planes as an `R32Float` array (missing ones zero).
fn upload_planes(device: &wgpu::Device, queue: &wgpu::Queue, w: u32, h: u32, planes: &[Vec<f32>]) -> wgpu::Texture {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("pc_hr_light_fx_guide"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 3 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R32Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let n = w as usize * h as usize;
    let zero = vec![0.0f32; n];
    for k in 0..3u32 {
        let plane = planes.get(k as usize).filter(|p| p.len() >= n).map_or(zero.as_slice(), |p| &p[..n]);
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: 0, origin: wgpu::Origin3d { x: 0, y: 0, z: k }, aspect: wgpu::TextureAspect::All },
            bytemuck::cast_slice(plane),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
    }
    tex
}

fn tex(device: &wgpu::Device, label: &str, size: [u32; 2], format: wgpu::TextureFormat, usage: wgpu::TextureUsages) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: size[0].max(1), height: size[1].max(1), depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

/// Textures and the readback buffer of one run, kept from chunk to chunk while the size holds.
#[derive(Default)]
struct Textures {
    slots: Vec<(u8, [u32; 2], wgpu::TextureFormat, wgpu::Texture)>,
    readback: Option<(u64, wgpu::Buffer)>,
}

impl Textures {
    fn get(&mut self, device: &wgpu::Device, slot: u8, size: [u32; 2], format: wgpu::TextureFormat, usage: wgpu::TextureUsages) -> wgpu::Texture {
        if let Some((_, _, _, t)) = self.slots.iter().find(|(s, z, f, _)| *s == slot && *z == size && *f == format) {
            return t.clone();
        }
        self.slots.retain(|(s, ..)| *s != slot);
        let t = tex(device, "pc_hr_light_fx_work", size, format, usage);
        self.slots.push((slot, size, format, t.clone()));
        t
    }

    fn readback(&mut self, device: &wgpu::Device, size: u64) -> wgpu::Buffer {
        if let Some((s, b)) = &self.readback
            && *s == size
        {
            return b.clone();
        }
        let b = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pc_hr_light_fx_readback"),
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        self.readback = Some((size, b.clone()));
        b
    }
}

fn begin<'a>(encoder: &'a mut wgpu::CommandEncoder, target: &'a wgpu::TextureView) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("pc_hr_light_fx"),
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
    })
}

fn draw(encoder: &mut wgpu::CommandEncoder, pipeline: &wgpu::RenderPipeline, group: &wgpu::BindGroup, target: &wgpu::TextureView) {
    let mut pass = begin(encoder, target);
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, group, &[]);
    pass.draw(0..3, 0..1);
}
