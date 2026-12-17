//! fork(live-effects): Stage ids and masks (UPSTREAM.md › Live Effects)
//!
//! Every live stage carries an id (`"__hrId"` in its params, so it travels with the stage through
//! moves, deletes and copies) and has its own mask in `Effects::stage_masks`, white (Reveal All)
//! from the start. A stage's result shows where its mask is white, over the stack's pixels before it.

#[allow(unused_imports)]
use super::{Document, EngineError, Layer, LayerContent, LayerId, Mutex, PixelFormat, PoisonError, Rect, Result, STYLE_STAGE, SmartObject, Surface, Value, json, refresh_stack, stack_styles, stage_effect, takes_effect_stack, upstream_test};

/// The params key of a live stage's id.
pub const STAGE_ID: &str = "__hrId";

/// The params key of the colour channels a live filter is limited to (bits of
/// `color_channels::ColorChannels`); absent means every channel.
pub const STAGE_CHANNELS: &str = "__hrChannels";

/// A live stage's id.
pub fn stage_id(f: &photocraft_doc::SmartFilter) -> Option<u64> {
    f.params.get(STAGE_ID).and_then(Value::as_u64)
}

/// `params` without the fork's private keys, for running the filter itself.
pub(crate) fn run_params(params: &Value) -> std::borrow::Cow<'_, Value> {
    match params {
        Value::Object(o) if o.keys().any(|k| k.starts_with("__hr")) => {
            std::borrow::Cow::Owned(Value::Object(o.iter().filter(|(k, _)| !k.starts_with("__hr")).map(|(k, v)| (k.clone(), v.clone())).collect()))
        }
        _ => std::borrow::Cow::Borrowed(params),
    }
}

pub(super) fn set_stage_id(f: &mut photocraft_doc::SmartFilter, id: u64) {
    if !f.params.is_object() {
        f.params = json!({});
    }
    if let Some(o) = f.params.as_object_mut() {
        o.insert(STAGE_ID.into(), json!(id));
    }
}

/// Give every stage of `l`'s live stack an id and a mask (white), give a copied stage (an id
/// seen before) a new id with a copy of the mask, and drop masks of stages that are gone.
pub(crate) fn tidy_stages(l: &mut Layer) {
    if upstream_test() {
        return;
    }
    let stack = match &mut l.content {
        LayerContent::Smart(sm) => Some(sm),
        _ => l.effects.live.as_deref_mut(),
    };
    let Some(sm) = stack else {
        l.effects.stage_masks.clear();
        return;
    };
    let mut next = sm.smart_filters.iter().filter_map(stage_id).max().unwrap_or(0).max(l.effects.stage_masks.iter().map(|(id, _)| *id).max().unwrap_or(0));
    let mut seen = std::collections::HashSet::new();
    for f in &mut sm.smart_filters {
        match stage_id(f) {
            Some(id) if seen.insert(id) => {
                if !l.effects.stage_masks.iter().any(|(m, _)| *m == id) {
                    l.effects.stage_masks.push((id, photocraft_doc::LayerMask::reveal_all()));
                }
            }
            old => {
                next += 1;
                let mask = old.and_then(|o| l.effects.stage_masks.iter().find(|(m, _)| *m == o).map(|(_, m)| m.clone()));
                set_stage_id(f, next);
                seen.insert(next);
                l.effects.stage_masks.push((next, mask.unwrap_or_else(photocraft_doc::LayerMask::reveal_all)));
            }
        }
    }
    l.effects.stage_masks.retain(|(id, _)| seen.contains(id));
    super::hr_look_group::tidy(sm, true); // fork(live-effects): Looks stay whole (UPSTREAM.md › Looks)
}

/// The mask of stage `f` of the live stack `sm` in `doc`, unless it shows everything.
pub(crate) fn stage_mask<'a>(doc: &'a Document, sm: &SmartObject, f: &photocraft_doc::SmartFilter) -> Option<&'a photocraft_doc::LayerMask> {
    layer_stage_mask(stack_owner(&doc.layers, sm)?, f)
}

/// fork(live-effects, masks): the mask of stage `f` in layer `l`'s own Effects list, unless it shows everything. The
/// one lookup every effect uses, drawn in pixels or as vectors (`hr_vector_fx_masks`), so an
/// effect mask works the same on every layer kind (UPSTREAM.md › Effect masks on Vector layers).
pub(crate) fn layer_stage_mask<'a>(l: &'a Layer, f: &photocraft_doc::SmartFilter) -> Option<&'a photocraft_doc::LayerMask> {
    let id = stage_id(f)?;
    let m = l.effects.stage_masks.iter().find(|(m, _)| *m == id).map(|(_, m)| m)?;
    hides_somewhere(m).then_some(m)
}

/// fork(live-effects, masks): the overall Effects mask of live stack `sm` (the "Effects" row's mask), unless it shows
/// everything. Pixel and vector effects both read it here.
pub(crate) fn effects_mask(sm: &SmartObject) -> Option<&photocraft_doc::LayerMask> {
    sm.filter_mask.as_ref().filter(|m| hides_somewhere(m))
}

/// fork(live-effects, masks): whether mask `m` is on and hides something somewhere (not plain white at full density).
pub(crate) fn hides_somewhere(m: &photocraft_doc::LayerMask) -> bool {
    let white = m.surface.tile_count() == 0 && m.surface.default_pixel().first().is_some_and(|v| *v >= 1.0);
    m.enabled && !(white && m.density >= 1.0)
}

/// fork(live-effects, masks): an effect mask as the mix uses it: its Feather blurred in (Density is read by
/// `LayerMask::values_into` itself).
pub(crate) fn effective_stage_mask<'a>(m: &'a photocraft_doc::LayerMask, canvas: Rect) -> std::borrow::Cow<'a, photocraft_doc::LayerMask> {
    if m.feather <= 0.0 && m.expand == 0.0 {
        return std::borrow::Cow::Borrowed(m);
    }
    let mut probe = Layer::raster("effect mask", PixelFormat::GRAY8);
    probe.mask = Some(m.clone());
    match photocraft_compose::masks::layer_masks(&probe, canvas) {
        Some(surface) => std::borrow::Cow::Owned(photocraft_doc::LayerMask { surface, enabled: true, linked: true, density: 1.0, feather: 0.0, expand: 0.0 }),
        None => std::borrow::Cow::Borrowed(m),
    }
}

/// Fingerprint of a mask for the stage cache: changes whenever a tile is painted. It hashes the
/// pixels, not tile addresses: a tile painted in place keeps its address, and a freed tile's
/// address is reused by the next one, so an address key could show a stale render.
pub(crate) fn mask_fingerprint(m: &photocraft_doc::LayerMask) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(m.surface.default_bytes());
    let mut tiles: Vec<_> = m.surface.tiles().collect();
    tiles.sort_by_key(|(c, _)| (c.ty, c.tx));
    for (c, t) in tiles {
        h.update(&c.tx.to_le_bytes());
        h.update(&c.ty.to_le_bytes());
        h.update(&t.bytes());
    }
    h.update(&[u8::from(m.enabled)]);
    h.update(&m.density.to_bits().to_le_bytes());
    h.update(&m.feather.to_bits().to_le_bytes());
    h.update(&m.expand.to_bits().to_le_bytes());
    *h.finalize().as_bytes()
}

pub(super) static MASK_TARGET: Mutex<Option<(u64, u64)>> = Mutex::new(None);

/// Paint into stage `stage`'s mask on layer `layer` (with the filter mask targeted), or into the
/// stack's shared filter mask with `None`.
pub fn set_stage_mask_target(layer: LayerId, stage: Option<u64>) {
    *MASK_TARGET.lock().unwrap_or_else(PoisonError::into_inner) = stage.map(|s| (layer.0, s));
}

/// fork(live-effects, masks): replaces effect mask `stage` on layer `id` with `sel`'s values (black outside), keeping
/// its options, and re-renders the stack (UPSTREAM.md › Select and Mask on effect masks).
pub(crate) fn write_stage_mask(doc: &mut Document, id: LayerId, stage: u64, sel: &Surface) -> Result<()> {
    let l = doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
    let m = l.effects.stage_masks.iter_mut().find(|(m, _)| *m == stage).map(|(_, m)| m).ok_or_else(|| EngineError::Other("that effect has no mask".into()))?;
    let area = sel.content_bounds();
    let mut v = Vec::new();
    sel.read_region_into(area, &mut v);
    let ch = sel.channels().max(1);
    let vals: Vec<f32> = v.chunks_exact(ch).map(|px| px[0]).collect();
    let mut surface = photocraft_doc::LayerMask::hide_all().surface;
    if !area.is_empty() {
        surface.write_region(area, &vals);
    }
    m.surface = surface;
    refresh_stack(doc, id)
}

/// The stage whose mask is painted on `layer`, if any.
pub fn stage_mask_target(layer: LayerId) -> Option<u64> {
    MASK_TARGET.lock().unwrap_or_else(PoisonError::into_inner).filter(|(l, _)| *l == layer.0).map(|(_, s)| s)
}

/// The targeted stage mask's surface on layer `l`, for painting.
pub(crate) fn stage_mask_surface(l: &mut Layer) -> Option<&mut Surface> {
    let id = stage_mask_target(l.id)?;
    l.effects.stage_masks.iter_mut().find(|(m, _)| *m == id).map(|(_, m)| &mut m.surface)
}

/// fork(live-effects): the layer effects shown from `l`'s filter stack (visible stages, effect on), in order.
pub fn stage_effects(l: &Layer) -> Vec<photocraft_doc::Effect> {
    let Some(sm) = l.filter_stack() else { return Vec::new() };
    if !sm.filters_enabled {
        return Vec::new();
    }
    sm.smart_filters.iter().filter(|f| f.visible).filter_map(stage_effect).filter(photocraft_doc::Effect::enabled).collect()
}

/// fork(live-effects): whether `l` has layer effects anywhere: its own list or its filter stack (Hide All
/// Effects, Scale Effects and Create Layer see both).
pub fn has_any_effects(l: &Layer) -> bool {
    !l.effects.items.is_empty() || l.filter_stack().is_some_and(|sm| sm.smart_filters.iter().any(|f| f.command == STYLE_STAGE))
}

/// fork(live-effects): take the layer effects out of `l`'s filter stack (their masks go with them).
pub(crate) fn remove_style_stages(l: &mut Layer) {
    let Some(sm) = l.filter_stack_mut() else { return };
    let gone: Vec<u64> = sm.smart_filters.iter().filter(|f| f.command == STYLE_STAGE).filter_map(stage_id).collect();
    sm.smart_filters.retain(|f| f.command != STYLE_STAGE);
    l.effects.stage_masks.retain(|(id, _)| !gone.contains(id));
}

/// fork(live-effects): scale the layer effects in `l`'s filter stack by `k`, as Scale Effects and Image Size
/// scale the layer's own list. True when there was one (the stack then needs a re-render).
pub(crate) fn scale_stage_effects(l: &mut Layer, k: f32) -> bool {
    let Some(sm) = l.filter_stack_mut() else { return false };
    let mut any = false;
    for f in sm.smart_filters.iter_mut() {
        let Some(fx) = stage_effect(f) else { continue };
        let mut one = photocraft_doc::Effects { items: vec![fx], ..Default::default() };
        crate::image_cmds::scale_effects(&mut one, k);
        if let (Some(fx), Some(o)) = (one.items.pop(), f.params.as_object_mut()) {
            o.insert("fx".into(), serde_json::to_value(&fx).unwrap_or(Value::Null));
            any = true;
        }
    }
    any
}

/// fork(live-effects): [`scale_stage_effects`] and the pixel effects' own sizes (blur radius, distance…)
/// too, for Scale Effects and Image Size › Scale Styles. True when anything changed.
pub(crate) fn scale_live_effects(l: &mut Layer, k: f32) -> bool {
    let mut any = scale_stage_effects(l, k);
    let Some(sm) = l.filter_stack_mut() else { return any };
    for f in sm.smart_filters.iter_mut().filter(|f| f.command != STYLE_STAGE && !photocraft_doc::is_vector_stage(&f.command)) {
        let before = f.params.clone();
        if crate::cmd::hr_live_draft::scale_filter_params(&f.command, &mut f.params, f64::from(k)) {
            any |= f.params != before;
        }
    }
    any
}

/// Free order from the start: move the effects of every pixel, type and shape layer of `doc` (an
/// opened file, a pasted style) into its live stack, and render it.
pub fn adopt_styles(doc: &mut Document) {
    fn collect(layers: &[Layer], out: &mut Vec<LayerId>) {
        for l in layers {
            if let Some(ch) = l.children() {
                collect(ch, out);
            }
            if takes_effect_stack(l) && !l.effects.items.is_empty() {
                out.push(l.id);
            }
        }
    }
    let mut ids = Vec::new();
    collect(&doc.layers, &mut ids);
    // A smart object that can't render (source missing, a filter Photo doesn't run) keeps its
    // effects where they are: in its stack they would vanish with the render.
    ids.retain(|id| match doc.layer(*id).map(|l| &l.content) {
        Some(LayerContent::Smart(sm)) => {
            crate::smart_cmds::source_bytes(&doc.metadata, &sm.source).is_some() && !sm.smart_filters.iter().any(|f| f.command.starts_with("psd."))
        }
        _ => true,
    });
    for id in ids {
        if let Some(l) = doc.layer_mut(id) {
            stack_styles(l, None);
        }
        let _ = refresh_stack(doc, id);
    }
}

/// The layer whose filter stack is `sm` (live effects, or a smart object's own).
pub(crate) fn stack_owner<'a>(layers: &'a [Layer], sm: &SmartObject) -> Option<&'a Layer> {
    for l in layers {
        let own = match &l.content {
            LayerContent::Smart(o) => o.contents_id == sm.contents_id && o.smart_filters == sm.smart_filters,
            _ => l.effects.live.as_ref().is_some_and(|o| o.contents_id == sm.contents_id),
        };
        if own {
            return Some(l);
        }
        if let Some(found) = l.children().and_then(|ch| stack_owner(ch, sm)) {
            return Some(found);
        }
    }
    None
}
