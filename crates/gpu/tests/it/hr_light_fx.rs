//! fork(pixel-effects): Bokeh, Dust, Light Leak, Glow and Lens Flare on the GPU against their CPU
//! kernels (the oracle), at 8 bits with and without alpha and at 16 bits (UPSTREAM.md › Light and
//! retro effects › Light effects on the GPU). Skips without an adapter.

use photocraft_algo::FilterParams;
use photocraft_algo::hr_flare::{HrDirt, HrFlare, HrFlareLens, HrImageLight};
use photocraft_algo::hr_looks::gpu::{GpuLook, cpu_reference, cpu_reference_of, flare_job, job_for};
use photocraft_algo::hr_looks::{Look, bokeh, dust, glow, light_leak};
use photocraft_color::SampleType;
use photocraft_geom::Rect;
use photocraft_raster::{Interrupt, Surface};

use crate::hr_looks::{Gpu, diff, gpu, picture};

#[test]
fn the_shader_validates_without_a_gpu() {
    let src = photocraft_gpu::HR_LIGHT_FX_SHADER;
    let module = wgpu::naga::front::wgsl::parse_str(src).unwrap_or_else(|e| panic!("{}", e.emit_to_string(src)));
    wgpu::naga::valid::Validator::new(wgpu::naga::valid::ValidationFlags::all(), wgpu::naga::valid::Capabilities::empty())
        .validate(&module)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(src)));
}

/// DirectX's shader compiler refuses a vector written by a loop's index (X3500: "array reference
/// cannot be used as an l-value"), which put all five effects on the CPU on Windows.
#[test]
fn no_vector_is_written_by_index() {
    for (n, line) in photocraft_gpu::HR_LIGHT_FX_SHADER.lines().enumerate() {
        let code = line.split("//").next().unwrap_or("").trim_start();
        let target = code.split_once("= ").map_or("", |(t, _)| t);
        assert!(!target.trim_end_matches([' ', '+', '-', '*', '/']).ends_with(']') || target.contains("let ") || target.contains("var"), "line {}: {line}", n + 1);
    }
}

fn run(g: &mut Gpu, job: &GpuLook, s: &Surface, area: Rect) -> Surface {
    g.pass.apply(&g.device, &g.queue, None, job, s, area, &Interrupt::NONE).expect("the GPU pass ran").expect("drawn on the GPU")
}

fn flare(flares: Vec<HrFlare>, image: HrImageLight) -> FilterParams {
    FilterParams::HrLensFlare { flares, optical_x: 0.5, optical_y: 0.5, image }
}

/// Every effect, by name (Lens Flare as its filter params). The tolerances in the test: marks add
/// up in half floats on the card, so a disc's light can land a step apart.
#[allow(clippy::type_complexity)]
fn cases() -> Vec<(&'static str, Result<Look, FilterParams>)> {
    let leak = light_leak::Settings {
        leaks: vec![
            light_leak::Leak { x: 0.3, y: 0.4, size: 35.0, angle: 20.0, ..Default::default() },
            light_leak::Leak { x: 1.0, y: 0.6, size: 30.0, angle: 180.0, kind: light_leak::Kind::Edge, intensity: 150.0, ..Default::default() },
        ],
        ..Default::default()
    };
    let mut ana = HrFlare::preset(HrFlareLens::Anamorphic, 0.3, 0.3);
    ana.dirt_type = HrDirt::Mixed;
    ana.rays = 12.0;
    ana.stretch = 140.0;
    vec![
        ("Bokeh", Ok(Look::Bokeh(bokeh::Settings { amount: 60.0, ..Default::default() }))),
        (
            "Bokeh bright areas",
            Ok(Look::Bokeh(bokeh::Settings { source: photocraft_algo::hr_looks::Source::BrightAreas, threshold: 60.0, ..Default::default() })),
        ),
        ("Dust", Ok(Look::Dust(dust::Settings { amount: 70.0, hairs: 60.0, ..Default::default() }))),
        ("Light Leak", Ok(Look::LightLeak(leak))),
        ("Glow", Ok(Look::SmartGlow(glow::Settings::default()))),
        ("Glow shape behind", Ok(Look::SmartGlow(glow::Settings { source: glow::Source::Shape, over_shape: false, size: 30.0, ..Default::default() }))),
        ("Glow streaks", Ok(Look::SmartGlow(glow::Settings { style: glow::Style::Streaks, ..Default::default() }))),
        ("Glow diffusion", Ok(Look::SmartGlow(glow::Settings { style: glow::Style::Diffusion, ..Default::default() }))),
        ("Glow film halo", Ok(Look::SmartGlow(glow::Settings { style: glow::Style::Halo, tint: 30.0, ..Default::default() }))),
        ("Lens Flare", Err(flare(vec![HrFlare::preset(HrFlareLens::Zoom, 0.7, 0.25)], HrImageLight::default()))),
        (
            "Lens Flare two, image light",
            Err(flare(vec![HrFlare::preset(HrFlareLens::Prime35, 0.7, 0.25), ana], HrImageLight { on: true, ..Default::default() })),
        ),
    ]
}

#[test]
fn the_light_effects_match_the_cpu() {
    let Some(mut g) = gpu() else { return };
    let b = Rect::new(0, 0, 1200, 800);
    let mut failed = Vec::new();
    for (sample, alpha) in [(SampleType::U8, true), (SampleType::U8, false), (SampleType::U16, true)] {
        let s = picture(sample, alpha, b);
        for (name, case) in cases() {
            let (cpu, job) = match &case {
                Ok(look) => (cpu_reference(look, &s, b, b), job_for(look, &s, b).expect("a GPU job")),
                Err(params) => (cpu_reference_of(params, &s, b, b), GpuLook::LensFlare(flare_job(params, &s, b, b).expect("a GPU job"))),
            };
            let out = run(&mut g, &job, &s, b);
            let (mean, max, off) = diff(&cpu, &out, b);
            eprintln!("{name} {sample:?} alpha {alpha}: mean {mean:.5} max {max:.5} off {off:.5}");
            if !(mean <= 1.0 / 255.0 && max <= 3.0 / 255.0 && off <= 0.002) {
                failed.push(format!("{name} {sample:?} alpha {alpha}: mean {mean} max {max} off {off}"));
            }
            // (A glow behind an opaque picture changes nothing, on either side.)
            if diff(&s, &cpu, b).0 > 0.0005 {
                assert!(diff(&s, &out, b).0 > 0.0005, "{name} changed the picture");
            }
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

#[test]
fn chunks_and_the_area_change_nothing_else() {
    let Some(mut g) = gpu() else { return };
    let b = Rect::new(0, 0, 900, 500);
    let s = picture(SampleType::U8, true, b);
    let area = Rect::new(100, 50, 600, 400);
    for (name, case) in cases() {
        let job = match &case {
            Ok(look) => job_for(look, &s, b).expect("a GPU job"),
            Err(params) => GpuLook::LensFlare(flare_job(params, &s, area, b).expect("a GPU job")),
        };
        let out = run(&mut g, &job, &s, area);
        assert_eq!(diff(&s, &out, Rect::new(0, 0, 900, 50)).1, 0.0, "{name}: above the area");
        assert_eq!(diff(&s, &out, Rect::new(600, 0, 900, 500)).1, 0.0, "{name}: right of the area");
    }
}
