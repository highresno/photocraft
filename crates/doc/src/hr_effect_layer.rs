//! fork(live-effects): what the compositor needs to know about an After Effects-style Adjustment
//! Layer ("effect layer" in code; UPSTREAM.md › Adjustment Layers replace what is below).
//!
//! An Adjustment Layer is a smart object marked by an embedded source named [`MARKER`] with no
//! bytes. The engine renders its Effects over the picture below; the compositor then mixes that
//! render with the picture below by the layer's mask and opacity, instead of drawing it on top,
//! so transparency below is not counted twice. When every Effect is a plain colour adjustment
//! (Curves, Levels, Hue/Saturation…) the engine registers a [`Pointwise`] resolver and the
//! compositor and the GPU apply those adjustments per tile, as for an adjustment layer, with no
//! render to wait for.

use std::sync::{Arc, OnceLock};

use crate::{Adjustment, ColorMode, Layer, LayerContent, SmartObject, SmartSource};

/// The embedded "file name" that marks a smart object as an Adjustment Layer. Its bytes are empty.
pub const MARKER: &str = "photocraft-effect-layer";

/// Whether `sm` is an Adjustment Layer's smart object.
pub fn is_effect(sm: &SmartObject) -> bool {
    matches!(&sm.source, SmartSource::Embedded { file_name, bytes } if file_name == MARKER && bytes.is_empty())
}

/// Whether `l` is an Adjustment Layer.
pub fn is_effect_layer(l: &Layer) -> bool {
    matches!(&l.content, LayerContent::Smart(sm) if is_effect(sm))
}

/// The colour adjustments an Adjustment Layer's Effects come down to, in order, when they all are
/// plain per-pixel adjustments at full strength with no masks of their own; `None` otherwise.
pub type Pointwise = fn(&Layer, ColorMode) -> Option<Arc<[Adjustment]>>;

static POINTWISE: OnceLock<Pointwise> = OnceLock::new();

/// The engine's resolver (once).
pub fn register_pointwise(f: Pointwise) {
    let _ = POINTWISE.set(f);
}

/// [`Pointwise`] for Adjustment Layer `l`, or no adjustments at all while it has no render to show
/// (a render always has a tile). `None` for any other layer, and when its render is what shows.
pub fn pointwise(l: &Layer, mode: ColorMode) -> Option<Arc<[Adjustment]>> {
    if !is_effect_layer(l) {
        return None;
    }
    let resolved = POINTWISE.get().and_then(|resolve| resolve(l, mode));
    // Not rendered yet, or it couldn't be: the picture below shows as it is, instead of being
    // replaced by nothing (UPSTREAM.md › Adjustment Layers never freeze the app).
    if resolved.is_none() && matches!(&l.content, LayerContent::Smart(sm) if sm.cache.as_ref().is_none_or(|c| c.tile_count() == 0)) {
        return Some(Arc::from([]));
    }
    resolved
}

/// Whether `l` is an Adjustment Layer of plain colour adjustments only: like an adjustment layer,
/// it changes only pixels already drawn below it (damage bounds treat it as one). Its adjustments
/// change only existing pixels in every colour mode, so the mode is not needed here.
pub fn acts_as_adjustment(l: &Layer) -> bool {
    pointwise(l, ColorMode::Rgb).is_some()
}
