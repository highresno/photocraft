//! fork(pixel-effects): Volumetric Light, Depth Fog and Rim Light on the GPU against their CPU
//! kernels (the oracle), at 8 bits with and without alpha and at 16 bits (UPSTREAM.md › Light and
//! retro effects › Light effects on the GPU). Skips without an adapter, like `camera_raw.rs`.

use photocraft_algo::hr_looks::gpu::{cpu_reference, job_for};
use photocraft_algo::hr_looks::{Look, fog, rim, volumetric};
use photocraft_color::{ColorMode, PixelFormat, SampleType};
use photocraft_geom::Rect;
use photocraft_gpu::LightLooks;
use photocraft_raster::{Interrupt, Surface};

pub(crate) struct Gpu {
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    pub(crate) pass: LightLooks,
    _lock: std::sync::MutexGuard<'static, ()>,
}

pub(crate) fn gpu() -> Option<Gpu> {
    let lock = crate::GPU_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let required = std::env::var_os("WGPU_BACKEND").is_some();
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = match pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())) {
        Ok(a) => a,
        Err(e) => {
            assert!(!required, "WGPU_BACKEND is set but has no adapter: {e}");
            eprintln!("skipping light effect GPU tests: no adapter ({e})");
            return None;
        }
    };
    if !LightLooks::supported(&adapter) {
        eprintln!("skipping light effect GPU tests: the adapter can't render the pass's targets");
        return None;
    }
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()?;
    let pass = LightLooks::new(&device).unwrap_or_else(|e| panic!("the light effects' pipeline didn't build: {}", e.0));
    Some(Gpu { device, queue, pass, _lock: lock })
}

#[test]
fn the_shader_validates_without_a_gpu() {
    let src = photocraft_gpu::HR_LOOKS_SHADER;
    let module = wgpu::naga::front::wgsl::parse_str(src).unwrap_or_else(|e| panic!("{}", e.emit_to_string(src)));
    wgpu::naga::valid::Validator::new(wgpu::naga::valid::ValidationFlags::all(), wgpu::naga::valid::Capabilities::empty())
        .validate(&module)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(src)));
}

/// A sky-to-ground gradient with a bright patch, and (with alpha) a cut-out subject on the left.
pub(crate) fn picture(sample: SampleType, alpha: bool, b: Rect) -> Surface {
    let (w, h) = (b.width() as usize, b.height() as usize);
    let n = if alpha { 4 } else { 3 };
    let mut px = vec![0.0f32; w * h * n];
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) * n;
            let t = y as f32 / h as f32;
            let bright = (x as f32 - w as f32 * 0.7).hypot(y as f32 - h as f32 * 0.25) < h as f32 * 0.12;
            let c = if bright { [0.98, 0.95, 0.9] } else { [0.3 + 0.5 * (1.0 - t), 0.35 + 0.4 * (1.0 - t), 0.5 + 0.3 * (1.0 - t)] };
            px[i..i + 3].copy_from_slice(&c);
            if alpha {
                // Transparent right of a wavy edge: the subject is the left part.
                px[i + 3] = if (x as f32) < w as f32 * 0.55 + (y as f32 * 0.05).sin() * 20.0 { 1.0 } else { 0.0 };
            }
        }
    }
    let mut s = Surface::new(PixelFormat::new(ColorMode::Rgb, sample, alpha));
    s.write_region(b, &px);
    s
}

/// Mean difference, largest difference and the share of samples more than 8/255 apart over `r`,
/// colours premultiplied (a colour under almost
/// no coverage doesn't show).
pub(crate) fn diff(a: &Surface, b: &Surface, r: Rect) -> (f32, f32, f32) {
    let pm = |s: &Surface| -> Vec<f32> {
        let n = s.channels();
        let v = s.read_region(r);
        if n < 4 {
            return v;
        }
        v.chunks_exact(n).flat_map(|p| [p[0] * p[3], p[1] * p[3], p[2] * p[3], p[3]]).collect()
    };
    let (x, y) = (pm(a), pm(b));
    let max = x.iter().zip(&y).map(|(p, q)| (p - q).abs()).fold(0.0f32, f32::max);
    let mean = x.iter().zip(&y).map(|(p, q)| (p - q).abs()).sum::<f32>() / x.len().max(1) as f32;
    let off = x.iter().zip(&y).filter(|(p, q)| (*p - *q).abs() > 8.0 / 255.0).count() as f32 / x.len().max(1) as f32;
    (mean, max, off)
}

fn run(g: &mut Gpu, look: &Look, s: &Surface, area: Rect, bounds: Rect) -> Surface {
    let job = job_for(look, s, bounds).expect("a GPU job");
    g.pass.apply(&g.device, &g.queue, None, &job, s, area, &Interrupt::NONE).expect("the GPU pass ran").expect("not cancelled")
}

#[test]
fn the_light_effects_match_the_cpu() {
    let Some(mut g) = gpu() else { return };
    let b = Rect::new(0, 0, 1600, 1000);
    let fog = Look::DepthFog(fog::Settings { source: fog::Source::Gradient, ..Default::default() });
    let rim = Look::RimLight(rim::Settings { lamps: vec![rim::Lamp { angle: 0.0, ..Default::default() }], ..Default::default() });
    let vol = Look::VolumetricLight(volumetric::Settings { center_x: 0.7, center_y: 0.25, shafts: 40.0, ..Default::default() });
    for (sample, alpha) in [(SampleType::U8, true), (SampleType::U8, false), (SampleType::U16, true)] {
        let s = picture(sample, alpha, b);
        // Depth Fog and Rim Light read the same guide the same way: within a step. Volumetric
        // Light works out the light per pixel and its beams at twice the CPU's size, so the
        // shafts' edges are sharper: close on average, a few pixels further apart.
        for (look, mean_tol, max_tol, off_tol) in [(&fog, 1.0 / 255.0, 2.5 / 255.0, 0.0), (&rim, 1.0 / 255.0, 3.0 / 255.0, 0.0), (&vol, 0.005, 1.0, 0.01)] {
            if matches!(look, Look::RimLight(_)) && !alpha {
                // Rim Light needs a subject: a cut-out's shape here (no model in tests).
                continue;
            }
            let cpu = cpu_reference(look, &s, b, b);
            let gpu = run(&mut g, look, &s, b, b);
            let (mean, max, off) = diff(&cpu, &gpu, b);
            eprintln!("{} {sample:?} alpha {alpha}: mean {mean:.5} max {max:.5} off {off:.5}", look.label());
            assert!(mean <= mean_tol && max <= max_tol && off <= off_tol, "{} {sample:?} alpha {alpha}: mean {mean} max {max} off {off}", look.label());
            assert!(diff(&s, &gpu, b).0 > 0.002, "{} changed the picture", look.label());
        }
    }
}

#[test]
fn pixels_outside_the_area_stay_as_they_are() {
    let Some(mut g) = gpu() else { return };
    let b = Rect::new(0, 0, 900, 500);
    let s = picture(SampleType::U8, true, b);
    let vol = Look::VolumetricLight(volumetric::Settings::default());
    let area = Rect::new(100, 50, 600, 400);
    let out = run(&mut g, &vol, &s, area, b);
    assert_eq!(diff(&s, &out, Rect::new(0, 0, 900, 50)).1, 0.0, "above the area");
    assert_eq!(diff(&s, &out, Rect::new(600, 0, 900, 500)).1, 0.0, "right of the area");
    assert!(diff(&s, &out, area).0 > 0.002, "inside the area lit");
}
