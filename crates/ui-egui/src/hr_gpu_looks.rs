//! fork(pixel-effects): Volumetric Light, Depth Fog, Rim Light, Glow, Light Leak, Bokeh, Dust and Lens
//! Flare on the graphics card (UPSTREAM.md › Light and retro effects › Light effects on the GPU).
//!
//! [`tick`] installs the GPU pass (`photocraft_gpu::LightLooks`, built once on a thread) into
//! `photocraft_algo::hr_looks::gpu` while Preferences › Performance › Draw Effects on the Graphics
//! Card is on, the canvas runs on a real graphics card and nothing has failed. A failed GPU draw
//! removes the pass for the session and says so in the status bar; the effect is drawn on the
//! CPU at once. [`row_tag`] is the small CPU/GPU tag on every pixel effect's row in Layers.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use photocraft_algo::hr_looks::gpu::{self as looks_gpu, GpuLook, GpuLooks};
use photocraft_geom::Rect;
use photocraft_raster::{Interrupt, Surface};

use crate::PhotocraftApp;
use crate::theme::Tokens;

/// The pass on the canvas's device: unset while it builds, `None` when it can't run there.
static PASS: OnceLock<Option<Arc<Pass>>> = OnceLock::new();
static STARTED: AtomicBool = AtomicBool::new(false);
/// A GPU draw failed: the CPU draws for the rest of the session.
static FAILED: AtomicBool = AtomicBool::new(false);
static NOTICE: Mutex<Option<String>> = Mutex::new(None);

struct Pass {
    device: eframe::wgpu::Device,
    queue: eframe::wgpu::Queue,
    health: photocraft_gpu::DeviceHealth,
    pass: Mutex<photocraft_gpu::LightLooks>,
}

impl GpuLooks for Pass {
    fn apply(&self, look: &GpuLook, surface: &Surface, area: Rect, ctl: &Interrupt) -> Option<Surface> {
        if FAILED.load(Ordering::Relaxed) || !self.health.is_ok() {
            return None;
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (look, surface, area, ctl);
            None
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut pass = self.pass.lock().unwrap_or_else(PoisonError::into_inner);
            match pass.apply(&self.device, &self.queue, Some(&self.health), look, surface, area, ctl) {
                Ok(out) => out,
                Err(e) => {
                    log::warn!("{}; light effects draw on the CPU", e.0);
                    FAILED.store(true, Ordering::Relaxed);
                    looks_gpu::set_gpu(None);
                    *NOTICE.lock().unwrap_or_else(PoisonError::into_inner) =
                        Some("The graphics card couldn't draw an effect, so effects are drawn on the processor (CPU) until the app restarts.".into());
                    None
                }
            }
        }
    }
}

/// Builds the pass on `canvas`'s device, on a thread.
fn start(canvas: &crate::gpu_canvas::GpuCanvas) {
    let (adapter, device, queue, health) = canvas.hr_device();
    let usable =
        !cfg!(target_arch = "wasm32") && adapter.get_info().device_type != eframe::wgpu::DeviceType::Cpu && photocraft_gpu::LightLooks::supported(&adapter);
    if !usable {
        log::info!("light effects draw on the CPU: no usable graphics card");
        let _ = PASS.set(None);
        return;
    }
    let build = move || {
        let pass = match photocraft_gpu::LightLooks::new(&device) {
            Ok(p) => Some(Arc::new(Pass { device, queue, health, pass: Mutex::new(p) })),
            Err(e) => {
                log::warn!("{}; light effects draw on the CPU", e.0);
                None
            }
        };
        let _ = PASS.set(pass);
    };
    #[cfg(not(target_arch = "wasm32"))]
    if std::thread::Builder::new().name("light-effects-pipeline".into()).spawn(build).is_err() {
        let _ = PASS.set(None);
    }
    #[cfg(target_arch = "wasm32")]
    build();
}

/// Whether the app wants effects on the GPU now.
fn wanted(app: &PhotocraftApp) -> bool {
    let p = &app.session.prefs().performance;
    p.effects_on_gpu
        && p.effective_rendering_mode() != photocraft_engine::prefs::RenderingMode::Cpu
        && std::env::var_os("PHOTOCRAFT_CPU_EFFECTS").is_none()
        && !FAILED.load(Ordering::Relaxed)
        && app.gpu.as_ref().is_some_and(|c| c.fault().is_none())
}

/// Each frame: installs or removes the pass to match Preferences, and shows a failure once.
pub(crate) fn tick(app: &mut PhotocraftApp) {
    if let Some(msg) = NOTICE.lock().unwrap_or_else(PoisonError::into_inner).take() {
        app.ui.status = msg;
        app.ui.status_error = true;
    }
    if !wanted(app) {
        if looks_gpu::has_gpu() {
            looks_gpu::set_gpu(None);
        }
        return;
    }
    if !STARTED.swap(true, Ordering::AcqRel)
        && let Some(canvas) = app.gpu.as_ref()
    {
        start(canvas);
    }
    if !looks_gpu::has_gpu()
        && let Some(Some(pass)) = PASS.get()
    {
        looks_gpu::set_gpu(Some(pass.clone() as Arc<dyn GpuLooks>));
    }
}

/// The light effect a command draws, by its label, when it has a GPU version.
fn gpu_label(command: &str) -> Option<&'static str> {
    match command {
        "filter.render.hrVolumetricLight" => Some("Volumetric Light"),
        "filter.render.hrDepthFog" => Some("Depth Fog"),
        "filter.render.hrRimLight" => Some("Rim Light"),
        "filter.stylize.hrSmartGlow" => Some("Glow"),
        "filter.render.hrLightLeak" => Some("Light Leak"),
        "filter.render.hrBokeh" => Some("Bokeh"),
        "filter.render.hrDust" => Some("Dust"),
        "filter.render.hrLensFlare" => Some(looks_gpu::LENS_FLARE),
        _ => None,
    }
}

/// Paints the CPU/GPU tag at the right end of a pixel effect's row (`command` its filter) and
/// returns where the name must stop. Other rows (layer styles, vector effects) get none.
pub(crate) fn row_tag(ui: &egui::Ui, rect: egui::Rect, right: f32, command: Option<&str>) -> f32 {
    let Some(command) = command.filter(|c| c.starts_with("filter.")) else { return right };
    let t = Tokens::get(ui.ctx());
    let (gpu, tip) = match gpu_label(command) {
        Some(label) if looks_gpu::has_gpu() && looks_gpu::last_on_gpu(label) != Some(false) => (true, "Drawn on the graphics card (GPU)"),
        Some(_) => (false, "Drawn on the processor (CPU): the graphics card isn't in use for effects (Preferences › Performance, or it failed)"),
        None => (false, "Drawn on the processor (CPU): this effect has no graphics card version yet"),
    };
    let text = if gpu { "GPU" } else { "CPU" };
    let font = egui::FontId::monospace(8.5);
    let galley = ui.painter().layout_no_wrap(text.into(), font, if gpu { t.accent_text } else { t.text_faint });
    let size = galley.size() + egui::vec2(6.0, 2.0);
    let r = egui::Rect::from_center_size(egui::pos2(right - size.x / 2.0, rect.center().y), size);
    if gpu {
        ui.painter().rect_filled(r, t.radius_sm, t.accent_soft);
    } else {
        ui.painter().rect_stroke(r, t.radius_sm, egui::Stroke::new(1.0, t.separator), egui::StrokeKind::Inside);
    }
    ui.painter().galley(r.center() - galley.size() / 2.0, galley, t.text_faint);
    let id = ui.scope_id().with(("hr-gpu-tag", rect.top().to_bits()));
    ui.interact(r, id, egui::Sense::hover()).on_hover_text(tl!(tip));
    r.left() - 4.0
}
