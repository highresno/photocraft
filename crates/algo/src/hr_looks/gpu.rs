//! fork(pixel-effects): Volumetric Light, Depth Fog, Rim Light, Glow, Light Leak, Bokeh, Dust and
//! Lens Flare drawn by the graphics card (UPSTREAM.md › Light and retro effects › Light effects on
//! the GPU).
//!
//! The CPU still works out the small whole-picture guide (depth, subject, haze; cached), and the
//! app registers a [`GpuLooks`] that lights every pixel from it on the graphics card: the per-pixel
//! part that took about a second on a 24 MP picture. Nothing here knows wgpu: the `gpu` crate
//! implements the pass, the app installs it with [`set_gpu`] and removes it when the card fails,
//! and [`try_apply`] falls back to the CPU kernel whenever no pass is installed or it declines.

use std::sync::{Arc, PoisonError, RwLock};

use photocraft_color::{ColorMode, SampleType};
use photocraft_geom::Rect;
use photocraft_raster::{Interrupt, Surface};

use super::{GuideData, Look};

pub use super::gpu_jobs::*;

/// Volumetric Light's GPU inputs (see `volumetric::prepare_gpu`). Positions and radii are in
/// document pixels.
#[derive(Clone, Debug)]
pub struct Volumetric {
    /// Planes: haze amount, the picture's luma (edge-aware enlargement), its bloomed highlights.
    pub coarse: Arc<GuideData>,
    /// The open, bright parts the beams come from, at twice the coarse size; `None`: no beams.
    pub open: Option<Arc<GuideData>>,
    pub light: [f32; 2],
    pub core_r: f32,
    pub scatter_r: f32,
    /// `0..=1` each.
    pub intensity: f32,
    pub shafts: f32,
    /// How far the beams reach, a fraction of the way to the light.
    pub reach: f32,
    pub color: [f32; 3],
}

/// One light effect, ready for the GPU.
#[derive(Clone, Debug)]
pub enum GpuLook {
    /// Plane 0: the fog amount; `color` the fog's colour.
    DepthFog {
        guide: Arc<GuideData>,
        color: [f32; 3],
    },
    /// Planes 0–2: the light added (screened) per channel.
    RimLight {
        guide: Arc<GuideData>,
    },
    VolumetricLight(Volumetric),
    /// Bokeh and Dust: their placed marks, added up and screened over the picture.
    Marks(Arc<Vec<super::sprites::Sprite>>),
    LightLeak {
        leaks: Vec<LeakJob>,
        look: LeakLook,
    },
    Glow(GlowJob),
    LensFlare(FlaresJob),
}

/// A pass that draws a [`GpuLook`] over `area` of an RGB surface. `None` when it can't (the
/// caller then runs the CPU kernel) or was cancelled.
pub trait GpuLooks: Send + Sync {
    fn apply(&self, look: &GpuLook, surface: &Surface, area: Rect, ctl: &Interrupt) -> Option<Surface>;
}

static GPU: RwLock<Option<Arc<dyn GpuLooks>>> = RwLock::new(None);

/// Installs (or with `None` removes) the GPU pass.
pub fn set_gpu(gpu: Option<Arc<dyn GpuLooks>>) {
    *GPU.write().unwrap_or_else(PoisonError::into_inner) = gpu;
}

/// Whether a GPU pass is installed.
pub fn has_gpu() -> bool {
    GPU.read().unwrap_or_else(PoisonError::into_inner).is_some()
}

fn gpu() -> Option<Arc<dyn GpuLooks>> {
    if OFF.with(std::cell::Cell::get) {
        return None;
    }
    GPU.read().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Whether the GPU may draw `look` on `surface`: one of the light effects, on RGB pixels.
pub fn takes(look: &Look, surface: &Surface) -> bool {
    matches!(look, Look::VolumetricLight(_) | Look::DepthFog(_) | Look::RimLight(_) | Look::SmartGlow(_) | Look::LightLeak(_) | Look::Bokeh(_) | Look::Dust(_))
        && rgb(surface)
}

fn rgb(surface: &Surface) -> bool {
    let f = surface.format();
    f.mode == ColorMode::Rgb && matches!(f.sample, SampleType::U8 | SampleType::U16 | SampleType::F32)
}

/// Where each of the three light effects was last drawn: `(label, on the GPU)`. Read by the
/// Layers panel's CPU/GPU tag, so a fall back to the CPU shows.
static LAST: std::sync::Mutex<Vec<(&'static str, bool)>> = std::sync::Mutex::new(Vec::new());

fn note(look: &Look, on_gpu: bool, ctl: &Interrupt) {
    note_label(look.label(), on_gpu, ctl);
}

fn note_label(label: &'static str, on_gpu: bool, ctl: &Interrupt) {
    if ctl.cancelled() {
        return;
    }
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    match last.iter_mut().find(|(l, _)| *l == label) {
        Some(e) => e.1 = on_gpu,
        None => last.push((label, on_gpu)),
    }
}

/// Whether the effect labelled `label` (`Look::label`) was last drawn on the GPU; `None` when it
/// hasn't been drawn since the app started.
pub fn last_on_gpu(label: &str) -> Option<bool> {
    LAST.lock().unwrap_or_else(PoisonError::into_inner).iter().find(|(l, _)| *l == label).map(|(_, g)| *g)
}

/// The effects the GPU can draw, by label.
pub const GPU_LOOKS: [&str; 8] = ["Volumetric Light", "Depth Fog", "Rim Light", "Glow", "Light Leak", "Bokeh", "Dust", LENS_FLARE];

/// Lens Flare's label (it is a filter of its own, not a [`Look`]).
pub const LENS_FLARE: &str = "Lens Flare";

/// The filter tiler's entry: `params` drawn on the GPU (`Ok`), or for the CPU its prepared params
/// (`Err(Some)`: a look that reads the whole picture first) or nothing to prepare (`Err(None)`).
/// The GPU only draws without a selection.
#[allow(clippy::too_many_arguments)]
pub(crate) fn run(
    params: &crate::FilterParams,
    surface: &Surface,
    area: Rect,
    bounds: Rect,
    unselected: bool,
    extent: Option<Rect>,
    ctl: &Interrupt,
) -> Result<Surface, Option<crate::FilterParams>> {
    if unselected && let Some(out) = try_unprepared(params, surface, area, bounds, ctl) {
        return Ok(out);
    }
    let crate::FilterParams::HrLook(l) = params else { return Err(None) };
    let Some(prepared) = super::prepare(l, surface, bounds, ctl) else { return Err(None) };
    if unselected && let Some(out) = try_prepared(&prepared, surface, area, bounds, extent, ctl) {
        return Ok(out);
    }
    Err(Some(crate::FilterParams::HrLook(prepared)))
}

/// Volumetric Light or Lens Flare on the GPU, before any CPU preparation. `None`: neither, or
/// run it on the CPU.
pub(crate) fn try_unprepared(params: &crate::FilterParams, surface: &Surface, area: Rect, bounds: Rect, ctl: &Interrupt) -> Option<Surface> {
    match params {
        crate::FilterParams::HrLook(l) => try_volumetric(l, surface, area, bounds, ctl),
        _ => try_flare(params, surface, area, bounds, ctl),
    }
}

/// Volumetric Light on the GPU, preparing its own guide. `None`: run it on the CPU.
pub(crate) fn try_volumetric(look: &Look, surface: &Surface, area: Rect, bounds: Rect, ctl: &Interrupt) -> Option<Surface> {
    let Look::VolumetricLight(s) = look else { return None };
    let out = (|| {
        if !takes(look, surface) {
            return None;
        }
        let gpu = gpu()?;
        let job = super::volumetric::prepare_gpu(s, surface, bounds, ctl)?;
        gpu.apply(&GpuLook::VolumetricLight(job), surface, area, ctl)
    })();
    note(look, out.is_some(), ctl);
    out
}

/// Depth Fog, Rim Light, Glow, Light Leak, Bokeh or Dust on the GPU from their prepared data
/// (`prepared` is the look after `prepare`; `bounds` the effect's bounds; `extent` where Glow's
/// reads stop, as on the CPU). `None`: run the CPU kernel with the same data.
pub(crate) fn try_prepared(prepared: &Look, surface: &Surface, area: Rect, bounds: Rect, extent: Option<Rect>, ctl: &Interrupt) -> Option<Surface> {
    if !matches!(prepared, Look::DepthFog(_) | Look::RimLight(_) | Look::SmartGlow(_) | Look::LightLeak(_) | Look::Bokeh(_) | Look::Dust(_)) {
        return None;
    }
    let out = (|| {
        if !takes(prepared, surface) {
            return None;
        }
        let gpu = gpu()?;
        let job = prepared_job(prepared, bounds, extent)?;
        gpu.apply(&job, surface, area, ctl)
    })();
    note(prepared, out.is_some(), ctl);
    out
}

/// The GPU job of a prepared look. `None`: it has none (or nothing was prepared).
fn prepared_job(prepared: &Look, bounds: Rect, extent: Option<Rect>) -> Option<GpuLook> {
    Some(match prepared {
        Look::DepthFog(s) => {
            let g = s.guide.0.clone()?;
            let color = g.planes.get(1).filter(|c| c.len() == 3).map_or(s.color, |c| [c[0], c[1], c[2]]);
            GpuLook::DepthFog { guide: g, color }
        }
        Look::RimLight(s) => GpuLook::RimLight { guide: s.guide.0.clone()? },
        Look::Bokeh(s) => GpuLook::Marks(s.sprites.0.clone()?),
        Look::Dust(s) => GpuLook::Marks(s.sprites.0.clone()?),
        Look::LightLeak(s) => {
            let (leaks, look) = super::light_leak::gpu_job(s, bounds);
            GpuLook::LightLeak { leaks, look }
        }
        Look::SmartGlow(s) => GpuLook::Glow(super::glow::gpu_job(s, extent)),
        _ => return None,
    })
}

/// Lens Flare on the GPU. `None`: not a Lens Flare, or run it on the CPU.
pub(crate) fn try_flare(params: &crate::FilterParams, surface: &Surface, area: Rect, bounds: Rect, ctl: &Interrupt) -> Option<Surface> {
    let crate::FilterParams::HrLensFlare { .. } = params else { return None };
    let out = (|| {
        if !rgb(surface) {
            return None;
        }
        let gpu = gpu()?;
        let job = flare_job(params, surface, area, bounds)?;
        gpu.apply(&GpuLook::LensFlare(job), surface, area, ctl)
    })();
    note_label(LENS_FLARE, out.is_some(), ctl);
    out
}

/// Lens Flare's GPU job (what a parity test hands the pass). `None` for other filters.
pub fn flare_job(params: &crate::FilterParams, surface: &Surface, area: Rect, bounds: Rect) -> Option<FlaresJob> {
    let crate::FilterParams::HrLensFlare { flares, optical_x, optical_y, image } = params else { return None };
    let fmt = surface.format();
    let ctx = crate::Ctx { bounds, mode: fmt.mode, alpha: fmt.alpha };
    Some(crate::hr_flare::gpu_job(surface, area, &ctx, flares, (*optical_x, *optical_y), image))
}

/// Whether the GPU draws filter `params` now (an installed pass, an effect it has, and no fall
/// back to the CPU the last time it was drawn). The live preview uses it to show full quality
/// while dragging.
pub fn draws(params: &crate::FilterParams) -> bool {
    if !has_gpu() {
        return false;
    }
    let label = match params {
        crate::FilterParams::HrLensFlare { .. } => LENS_FLARE,
        crate::FilterParams::HrLook(l)
            if matches!(
                l,
                Look::VolumetricLight(_) | Look::DepthFog(_) | Look::RimLight(_) | Look::SmartGlow(_) | Look::LightLeak(_) | Look::Bokeh(_) | Look::Dust(_)
            ) =>
        {
            l.label()
        }
        _ => return false,
    };
    last_on_gpu(label) != Some(false)
}

/// The CPU's own answer for a look the GPU would draw, prepared as the CPU path does: what a
/// GPU-vs-CPU parity test compares with.
pub fn cpu_reference(look: &Look, surface: &Surface, area: Rect, bounds: Rect) -> Surface {
    cpu_reference_of(&crate::FilterParams::HrLook(look.clone()), surface, area, bounds)
}

/// [`cpu_reference`] for any filter (Lens Flare).
pub fn cpu_reference_of(params: &crate::FilterParams, surface: &Surface, area: Rect, bounds: Rect) -> Surface {
    without_gpu(|| crate::apply_tiled(surface, params, area, bounds, None, crate::auto_tile(params, bounds), None))
}

/// What the GPU is given for `look` (the parity test's input). `None` when it takes no GPU path.
pub fn job_for(look: &Look, surface: &Surface, bounds: Rect) -> Option<GpuLook> {
    if !takes(look, surface) {
        return None;
    }
    match look {
        Look::VolumetricLight(s) => super::volumetric::prepare_gpu(s, surface, bounds, &Interrupt::NONE).map(GpuLook::VolumetricLight),
        _ => prepared_job(&super::prepare(look, surface, bounds, &Interrupt::NONE)?, bounds, None),
    }
}

std::thread_local! {
    static OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `f` with the GPU pass ignored on this thread.
pub fn without_gpu<R>(f: impl FnOnce() -> R) -> R {
    let was = OFF.with(|c| c.replace(true));
    let out = f();
    OFF.with(|c| c.set(was));
    out
}
