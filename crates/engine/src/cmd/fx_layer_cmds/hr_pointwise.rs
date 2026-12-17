//! fork(live-effects): Adjustment Layers of plain colour adjustments draw like Photoshop's
//! adjustment layers: the compositor (and the GPU, through its LUT passes) applies them per tile
//! to the picture below, so nothing is rendered ahead and a change below redraws only where it is
//! (UPSTREAM.md › Fast Adjustment Layers for colour adjustments).
//!
//! [`resolve`] says which adjustments an Adjustment Layer's Effects come down to: every visible
//! effect must be one of the adjustments Photoshop has as adjustment layers, at Normal and full
//! strength, without its own mask or channel limit, and the Effects mask must show everything.
//! Anything else (a blur, a mask painted on one effect…) keeps the rendered path.

use std::sync::{Arc, Mutex, PoisonError};

use photocraft_color::{BlendMode, ColorMode};
use photocraft_doc::{Adjustment, Layer, LayerContent, SmartContentsId, SmartFilter};

/// One resolved list: re-used while the Effects are exactly these.
struct Memo {
    contents: SmartContentsId,
    mode: ColorMode,
    enabled: bool,
    filters: Vec<SmartFilter>,
    adjs: Option<Arc<[Adjustment]>>,
}

/// The compositor asks for every tile it draws; parsing a Curves or a Color Lookup each time would
/// cost more than applying it. Most recently used last.
static MEMO: Mutex<Vec<Memo>> = Mutex::new(Vec::new());
const KEPT: usize = 64;

/// Tell the compositor how to read Adjustment Layers (once per process; [`crate::Session::new`]).
pub(crate) fn register() {
    photocraft_doc::hr_effect_layer::register_pointwise(resolve);
}

/// The adjustment of one effect, when it is a plain one.
fn adjustment(f: &SmartFilter, mode: ColorMode) -> Option<Adjustment> {
    let kind = f.command.strip_prefix("image.adjustments.")?;
    if !super::hr_adjust_layers::LAYER_KINDS.contains(&kind) || f.blend != BlendMode::Normal || f.opacity.is_nan() || f.opacity < 1.0 || f.params.get(super::STAGE_CHANNELS).is_some() {
        return None;
    }
    crate::adjust_params::from_params(kind, &super::run_params(&f.params), None, mode).ok()
}

/// The colour adjustments Adjustment Layer `l` comes down to, bottom to top; `None` when it needs
/// its rendered path. An Adjustment Layer with no effect shown comes down to none.
pub(crate) fn resolve(l: &Layer, mode: ColorMode) -> Option<Arc<[Adjustment]>> {
    let LayerContent::Smart(sm) = &l.content else { return None };
    // Dissolve picks whole pixels from the render; the per-tile path mixes colours.
    if l.blend == BlendMode::Dissolve || super::effects_mask(sm).is_some() {
        return None;
    }
    let shown = |f: &&SmartFilter| sm.filters_enabled && f.visible;
    // Masks change by painting without the list changing: looked at every time.
    if sm.smart_filters.iter().filter(shown).any(|f| super::layer_stage_mask(l, f).is_some()) {
        return None;
    }
    {
        let mut memo = MEMO.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(i) = memo.iter().position(|m| m.contents == sm.contents_id && m.mode == mode && m.enabled == sm.filters_enabled && m.filters == sm.smart_filters) {
            let m = memo.remove(i);
            let adjs = m.adjs.clone();
            memo.push(m);
            return adjs;
        }
    }
    let adjs: Option<Vec<Adjustment>> = sm.smart_filters.iter().filter(shown).map(|f| adjustment(f, mode)).collect();
    let adjs: Option<Arc<[Adjustment]>> = adjs.map(Arc::from);
    let mut memo = MEMO.lock().unwrap_or_else(PoisonError::into_inner);
    memo.push(Memo { contents: sm.contents_id, mode, enabled: sm.filters_enabled, filters: sm.smart_filters.clone(), adjs: adjs.clone() });
    let over = memo.len().saturating_sub(KEPT);
    memo.drain(..over);
    adjs
}
