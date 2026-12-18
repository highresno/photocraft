//! fork(pixel-effects): Volumetric Light, Depth Fog and Rim Light drawn by the graphics card
//! (UPSTREAM.md › Light and retro effects › Light effects on the GPU).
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

/// Whether the GPU may draw `look` on `surface`: one of the three light effects, on RGB pixels.
pub fn takes(look: &Look, surface: &Surface) -> bool {
    let f = surface.format();
    matches!(look, Look::VolumetricLight(_) | Look::DepthFog(_) | Look::RimLight(_))
        && f.mode == ColorMode::Rgb
        && matches!(f.sample, SampleType::U8 | SampleType::U16 | SampleType::F32)
}

/// Where each of the three light effects was last drawn: `(label, on the GPU)`. Read by the
/// Layers panel's CPU/GPU tag, so a fall back to the CPU shows.
static LAST: std::sync::Mutex<Vec<(&'static str, bool)>> = std::sync::Mutex::new(Vec::new());

fn note(look: &Look, on_gpu: bool, ctl: &Interrupt) {
    if ctl.cancelled() {
        return;
    }
    let label = look.label();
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
pub const GPU_LOOKS: [&str; 3] = ["Volumetric Light", "Depth Fog", "Rim Light"];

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

/// Depth Fog or Rim Light on the GPU from their prepared guide (`prepared` is the look after
/// `prepare`). `None`: run the CPU kernel with the same guide.
pub(crate) fn try_prepared(prepared: &Look, surface: &Surface, area: Rect, ctl: &Interrupt) -> Option<Surface> {
    if !matches!(prepared, Look::DepthFog(_) | Look::RimLight(_)) {
        return None;
    }
    let out = prepared_on_gpu(prepared, surface, area, ctl);
    note(prepared, out.is_some(), ctl);
    out
}

fn prepared_on_gpu(prepared: &Look, surface: &Surface, area: Rect, ctl: &Interrupt) -> Option<Surface> {
    if !takes(prepared, surface) {
        return None;
    }
    let gpu = gpu()?;
    let job = match prepared {
        Look::DepthFog(s) => {
            let g = s.guide.0.clone()?;
            let color = g.planes.get(1).filter(|c| c.len() == 3).map_or(s.color, |c| [c[0], c[1], c[2]]);
            GpuLook::DepthFog { guide: g, color }
        }
        Look::RimLight(s) => GpuLook::RimLight { guide: s.guide.0.clone()? },
        _ => return None,
    };
    gpu.apply(&job, surface, area, ctl)
}

/// The CPU's own answer for a look the GPU would draw, prepared as the CPU path does: what a
/// GPU-vs-CPU parity test compares with.
pub fn cpu_reference(look: &Look, surface: &Surface, area: Rect, bounds: Rect) -> Surface {
    let params = crate::FilterParams::HrLook(look.clone());
    without_gpu(|| crate::apply_tiled(surface, &params, area, bounds, None, crate::auto_tile(&params, bounds), None))
}

/// What the GPU is given for `look` (the parity test's input). `None` when it takes no GPU path.
pub fn job_for(look: &Look, surface: &Surface, bounds: Rect) -> Option<GpuLook> {
    if !takes(look, surface) {
        return None;
    }
    match look {
        Look::VolumetricLight(s) => super::volumetric::prepare_gpu(s, surface, bounds, &Interrupt::NONE).map(GpuLook::VolumetricLight),
        _ => match super::prepare(look, surface, bounds, &Interrupt::NONE)? {
            Look::DepthFog(s) => {
                let g = s.guide.0.clone()?;
                let color = g.planes.get(1).filter(|c| c.len() == 3).map_or(s.color, |c| [c[0], c[1], c[2]]);
                Some(GpuLook::DepthFog { guide: g, color })
            }
            Look::RimLight(s) => Some(GpuLook::RimLight { guide: s.guide.0.clone()? }),
            _ => None,
        },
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
