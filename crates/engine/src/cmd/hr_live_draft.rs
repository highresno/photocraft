//! fork(live-effects): rough Effects while dragging (UPSTREAM.md › Effects work the same everywhere › Rough
//! preview while dragging).
//!
//! While the pointer is held down (a slider, a point, a shape being dragged), a stack of live
//! Effects that renders slowly ([`super::hr_live_async::defer`]) is rendered on a copy of the
//! document reduced by 2 or more, with its pixel-sized settings (blur radius, shadow distance…)
//! scaled with it, and the result is shown enlarged at once. The render is never recorded as
//! current (`hr_shown`), so as soon as the pointer is let go the full-quality render follows, in
//! the background as before.
//!
//! Which filter settings are pixel lengths is the filter dialogs' knowledge, in the UI crate: the
//! app registers it with [`register`]. Without it (CLI, scripts, tests) nothing changes.

use std::sync::{Mutex, OnceLock, PoisonError};
use std::sync::atomic::{AtomicBool, Ordering};

use photocraft_doc::{Document, LayerId, SmartContentsId};
use photocraft_raster::Surface;
use serde_json::Value;

use crate::fx_layer_cmds as fx;

/// How a filter's settings follow a reduced copy: the largest reduction (at most `k`) it can be
/// previewed at, and its params scaled down by a reduction.
#[derive(Clone, Copy)]
pub struct Scaler {
    pub factor: fn(&str, &Value, u32) -> u32,
    pub scale: fn(&str, &mut Value, u32),
    /// fork(live-effects): the params with their pixel lengths times `k` (any factor), for Scale
    /// Effects and Image Size (UPSTREAM.md › Effect fixes from the 2026-12-15 rating).
    pub scale_by: fn(&str, &mut Value, f64),
}

/// The pixel lengths of filter `command`'s `params` times `k`, when the app has said which they
/// are; `false` when it hasn't (CLI, scripts, tests).
pub(crate) fn scale_filter_params(command: &str, params: &mut Value, k: f64) -> bool {
    let Some(s) = SCALER.get() else { return false };
    (s.scale_by)(command, params, k);
    true
}

static SCALER: OnceLock<Scaler> = OnceLock::new();
static DRAGGING: AtomicBool = AtomicBool::new(false);

/// The app's knowledge of filter settings (once, at start).
pub fn register(s: Scaler) {
    let _ = SCALER.set(s);
}

/// Whether the pointer is held down now (the app tells every frame).
pub fn set_dragging(on: bool) {
    if DRAGGING.swap(on, Ordering::Relaxed) && !on {
        super::hr_live_gpu_drag::end(); // fork(pixel-effects): full-quality GPU renders while dragging
    }
}

pub fn dragging() -> bool {
    DRAGGING.load(Ordering::Relaxed)
}

/// The reduction for a document of `doc`'s size: about 2 MP to work on, at least 2.
fn base_factor(doc: &Document) -> u32 {
    let px = doc.size.area() as f64;
    ((px / 2_000_000.0).sqrt().ceil() as u32).clamp(2, 8)
}

/// A rough render of layer `id`'s Effects while dragging, at full size: `None` when not dragging,
/// when nothing is registered, or when the stack can't be reduced (a setting too small for it, a
/// filter that only looks right at full size).
pub(crate) fn render(doc: &Document, id: LayerId) -> Option<Surface> {
    if !dragging() {
        return None;
    }
    let l = doc.layer(id)?;
    // fork(pixel-effects): a stack the graphics card draws entirely shows at full quality instead
    // (hr_live_gpu_drag); until its first render lands, what shows stays.
    if let Some(full) = super::hr_live_gpu_drag::render(doc, id) {
        return full.or_else(|| match &l.content {
            photocraft_doc::LayerContent::Smart(sm) if fx::is_effect_layer(l) => sm.cache.clone(),
            _ => l.effects.live.as_deref().and_then(|sm| sm.cache.clone()),
        });
    }
    rough(doc, id)
}

/// A rough render of layer `id`'s Effects at full size, from a reduced copy: `None` when the stack
/// can't be reduced. Also what shows after a click while the full render is made (hr_live_preview).
pub(crate) fn rough(doc: &Document, id: LayerId) -> Option<Surface> {
    let l = doc.layer(id)?;
    let scaler = SCALER.get()?;
    // fork(live-effects): an Adjustment Layer's own list too (UPSTREAM.md › Adjustment Layers render in the background).
    let effect_layer = fx::is_effect_layer(l);
    let sm = match &l.content {
        photocraft_doc::LayerContent::Smart(sm) if effect_layer => sm,
        _ => l.effects.live.as_deref()?,
    };
    let shown = |f: &&photocraft_doc::SmartFilter| sm.filters_enabled && f.visible && !photocraft_doc::is_vector_filter(f);
    let k = sm
        .smart_filters
        .iter()
        .filter(shown)
        .filter(|f| fx::stage_effect(f).is_none())
        .fold(base_factor(doc), |k, f| (scaler.factor)(&f.command, &fx::run_params(&f.params), k));
    if k < 2 {
        return None;
    }
    let mut proxy = photocraft_compose::proxy::proxy_document(doc, k);
    {
        let pl = proxy.layer_mut(id)?;
        for (_, m) in pl.effects.stage_masks.iter_mut() {
            m.surface = photocraft_compose::proxy::downsample(&m.surface, k);
        }
        fx::scale_stage_effects(pl, 1.0 / k as f32);
        let live = match &mut pl.content {
            photocraft_doc::LayerContent::Smart(sm) if effect_layer => sm,
            _ => pl.effects.live.as_deref_mut()?,
        };
        if let Some(m) = live.filter_mask.as_mut() {
            m.surface = photocraft_compose::proxy::downsample(&m.surface, k);
        }
        for f in live.smart_filters.iter_mut().filter(|f| f.command != photocraft_doc::STYLE_STAGE && !photocraft_doc::is_vector_stage(&f.command)) {
            (scaler.scale)(&f.command, &mut f.params, k);
        }
    }
    // The reduced copy is a stack of its own to the caches: with the layer's id it pushed out the
    // full-size pictures the next real render starts from.
    let mine = draft_contents(sm.contents_id);
    {
        let pl = proxy.layer_mut(id)?;
        match &mut pl.content {
            photocraft_doc::LayerContent::Smart(sm) if effect_layer => sm.contents_id = mine,
            _ => pl.effects.live.as_deref_mut()?.contents_id = mine,
        }
    }
    let sm = match &proxy.layer(id)?.content {
        photocraft_doc::LayerContent::Smart(sm) if effect_layer => sm.clone(),
        _ => proxy.layer(id)?.effects.live.as_deref()?.clone(),
    };
    // fork(pixel-effects): this runs on the app's own thread: the AI models (depth, subject) are not run here,
    // only the answers the full render keeps (UPSTREAM.md › Light and retro effects › Volumetric
    // Light speed).
    let small = photocraft_algo::hr_looks::without_models(|| crate::smart_cmds::render_in_ctx(&proxy, &sm, &crate::jobs::JobCtx::new())).ok()??;
    let k = f64::from(k);
    Some(photocraft_algo::resample::resize_surface(&small, k, k, photocraft_algo::resample::Resample::Bilinear))
}

/// The contents id the rough renders of stack `contents` go by, the same for a whole drag.
fn draft_contents(contents: SmartContentsId) -> SmartContentsId {
    static IDS: Mutex<Vec<(SmartContentsId, SmartContentsId)>> = Mutex::new(Vec::new());
    let mut ids = IDS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, d)) = ids.iter().find(|(c, _)| *c == contents) {
        return *d;
    }
    let d = SmartContentsId::fresh();
    ids.push((contents, d));
    let over = ids.len().saturating_sub(64);
    ids.drain(..over);
    d
}
