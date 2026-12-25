//! fork(live-effects): Free order (UPSTREAM.md › Live Effects)
//!
//! A layer effect (shadow, stroke, bevel...) can sit in the live stack between filters, as a stage
//! with command [`STYLE_STAGE`] and params `{"fx": <Effect JSON>}`. It renders on the stack's
//! result so far, like an After Effects effect: a blur above a stroke blurs the stroke too. The
//! compositor draws it alone on the current pixels (`style_stage_in`). Effects still in
//! `Effects::items` draw on top in Photoshop's fixed order, as before.

#[allow(unused_imports)]
use super::{Document, EngineError, Layer, LayerContent, LayerId, PixelFormat, Rect, Result, Session, SmartObject, Surface, Value, json, set_stage_id, stage_id, takes_live_filters, tidy_stages};

/// The command id of a layer effect stage in a live stack.
pub const STYLE_STAGE: &str = photocraft_doc::STYLE_STAGE;
pub(super) const STACK_STYLE: &str = "layer.liveEffects.stackStyle";
pub(super) const SET_STYLE: &str = "layer.liveEffects.setStyle";
pub(super) const DUPLICATE: &str = "layer.liveEffects.duplicate";
pub(super) const STAGE_MASK: &str = "layer.liveEffects.stageMask";

/// The effect of a stage, if it is one.
pub fn stage_effect(f: &photocraft_doc::SmartFilter) -> Option<photocraft_doc::Effect> {
    if f.command != STYLE_STAGE {
        return None;
    }
    serde_json::from_value(f.params.get("fx")?.clone()).ok()
}

pub(super) fn style_stage(fx: &photocraft_doc::Effect) -> photocraft_doc::SmartFilter {
    photocraft_doc::SmartFilter {
        command: STYLE_STAGE.into(),
        params: json!({"fx": serde_json::to_value(fx).unwrap_or(Value::Null)}),
        blend: photocraft_color::BlendMode::Normal,
        opacity: 1.0,
        visible: true,
    }
}

/// Stack position for effects moved in together, Photoshop's own painting order inside the layer
/// (Pattern under Gradient under Color Overlay, then satin, glow, shadow, bevel), then the stroke,
/// then what is drawn outside (so a shadow includes the stroke).
pub(super) fn stage_rank(fx: &photocraft_doc::Effect) -> u8 {
    use photocraft_doc::Effect;
    match fx {
        Effect::PatternOverlay { .. } => 0,
        Effect::GradientOverlay { .. } => 1,
        Effect::ColorOverlay { .. } => 2,
        Effect::Satin(_) => 3,
        Effect::InnerGlow(_) => 4,
        Effect::InnerShadow(_) => 5,
        Effect::BevelEmboss(_) => 6,
        Effect::Stroke(_) => 7,
        Effect::OuterGlow(_) => 8,
        Effect::DropShadow(_) => 9,
    }
}

/// Photoshop's list `items` (top first) as a stack: bottom first, each kind in its place.
pub(super) fn in_stack_order(mut items: Vec<photocraft_doc::Effect>) -> Vec<photocraft_doc::Effect> {
    items.reverse();
    items.sort_by_key(stage_rank);
    items
}

/// Move layer `l`'s effects (`index`, or all) to the top of its live stack, creating the stack.
pub(crate) fn stack_styles(l: &mut Layer, index: Option<usize>) {
    let moved: Vec<photocraft_doc::Effect> = match index {
        Some(i) if i < l.effects.items.len() => vec![l.effects.items.remove(i)],
        Some(_) => Vec::new(),
        None => std::mem::take(&mut l.effects.items),
    };
    if moved.is_empty() {
        return;
    }
    let moved = in_stack_order(moved);
    // fork(live-effects): Photoshop's raw block stays: PSD export writes it back verbatim while the stack still
    // holds exactly its effects (`psd_export/document.rs` `bake_live_filters`).
    // A smart object's own filter stack holds them too: one Effects list for every layer.
    let sm = match &mut l.content {
        LayerContent::Smart(sm) => sm,
        _ => l.effects.live.get_or_insert_with(|| Box::new(SmartObject::live())),
    };
    sm.smart_filters.extend(moved.iter().map(style_stage));
    tidy_stages(l);
}

/// Render stage `f` (an effect) on `cur`: the effect drawn by the compositor around and on the
/// pixels, with the document's mode, depth, light and patterns.
pub(crate) fn style_stage_in(doc: &Document, f: &photocraft_doc::SmartFilter, cur: &Surface) -> Result<Option<Surface>> {
    let Some(fx) = stage_effect(f) else { return Ok(None) };
    if !fx.enabled() {
        return Ok(Some(cur.clone()));
    }
    let mut alone = Layer::new("live effect", LayerContent::Raster(cur.clone()));
    alone.effects.items = vec![fx];
    let area = cur.content_bounds().inflate(photocraft_compose::effects::margin(&alone).max(0));
    render_scratch(doc, vec![alone], area).map(Some)
}

/// `layers` composited alone over `area` (transparent beneath), with the document's mode, depth,
/// light and patterns, as a surface in the document's format.
pub(crate) fn render_scratch(doc: &Document, layers: Vec<Layer>, area: Rect) -> Result<Surface> {
    let fmt = doc.pixel_format();
    let mut out = Surface::new(fmt);
    if area.is_empty() {
        return Ok(out);
    }
    // fork(live-effects): the effect is drawn into dense buffers over its area: refuse a huge one up front.
    crate::allocation::check_dense(area, 16u64.saturating_add(4u64.saturating_mul(fmt.channels() as u64)), "the live effect")?;
    let mut scratch = doc.clone();
    scratch.layers = layers;
    let buf = photocraft_compose::render(&scratch, area);
    let n = fmt.channels();
    let mut data = vec![0.0f32; buf.px.len().saturating_mul(n)];
    photocraft_color::convert::with_cmyk_space(photocraft_compose::cmyk_space(doc).as_ref(), || {
        for (p, o) in buf.px.iter().zip(data.chunks_exact_mut(n)) {
            photocraft_raster::from_rgba_into(&fmt, *p, o);
        }
    });
    out.write_region(area, &data);
    out.prune();
    Ok(out)
}

pub(super) fn has_live_stack(s: &Session) -> std::result::Result<(), String> {
    let d = s.active().ok_or("no document open")?;
    let l = d.active_layer.and_then(|id| d.doc.layer(id)).ok_or("no active layer")?;
    if takes_effect_stack(l) { Ok(()) } else { Err("the layer can't take live effects".into()) }
}

/// Whether `l` keeps its effects in one Effects list (its filter stack): pixel, type, shape and
/// smart object layers.
pub fn takes_effect_stack(l: &Layer) -> bool {
    takes_live_filters(l) || matches!(l.content, LayerContent::Smart(_))
}

/// Re-render `id`'s filter stack (live effects or a smart object's).
pub(super) fn refresh_stack(doc: &mut Document, id: LayerId) -> Result<()> {
    crate::smart_cmds::refresh(doc, id).map(|_| ())
}

pub(super) fn stack_style_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let id = crate::commands::layer_param(s, p)?;
    let index = p.get("index").and_then(Value::as_u64).map(|i| i as usize);
    {
        let l = s.active().and_then(|d| d.doc.layer(id)).ok_or(EngineError::NoLayer(id))?;
        if !takes_effect_stack(l) {
            return Err(EngineError::Other("the layer can't take live effects".into()));
        }
        match index {
            Some(i) if i >= l.effects.items.len() => return Err(EngineError::Other("no effect at this index".into())),
            None if l.effects.items.is_empty() => return Err(EngineError::Other("the layer has no effects".into())),
            _ => {}
        }
    }
    s.edit("Move Effect", |doc, _| {
        let l = doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
        stack_styles(l, index);
        refresh_stack(doc, id)?;
        Ok(())
    })?;
    let n = s.active().and_then(|d| d.doc.layer(id)).and_then(|l| l.filter_stack()).map_or(0, |sm| sm.smart_filters.len());
    Ok(json!({"layer": id.0, "index": n.saturating_sub(1)}))
}

pub(super) fn set_style_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    crate::commands::check_f32_values(SET_STYLE, p)?;
    let id = crate::commands::layer_param(s, p)?;
    let index = p.get("index").and_then(Value::as_u64).map(|i| i as usize).ok_or_else(|| EngineError::Other("pass `index`".into()))?;
    let entry = p.get("effect").ok_or_else(|| EngineError::Other("pass `effect`".into()))?;
    let (fx, pat) = crate::layer_style::build_entry(s, entry, SET_STYLE)?;
    {
        let sm = s
            .active()
            .and_then(|d| d.doc.layer(id))
            .and_then(|l| l.filter_stack())
            .ok_or_else(|| EngineError::Other("the layer has no live effects".into()))?;
        if sm.smart_filters.get(index).is_none_or(|f| f.command != STYLE_STAGE) {
            return Err(EngineError::Other("no live effect at this index".into()));
        }
    }
    s.edit("Edit Live Effect", |doc, _| {
        if let Some(pat) = &pat {
            crate::pattern_cmds::ensure_in_doc(doc, pat);
        }
        let fx = fx.in_mode(doc.mode);
        let sm = doc.layer_mut(id).and_then(|l| l.filter_stack_mut()).ok_or(EngineError::NoLayer(id))?;
        let f = sm.smart_filters.get_mut(index).ok_or_else(|| EngineError::Other("no live effect at this index".into()))?;
        let keep = stage_id(f);
        f.params = json!({"fx": serde_json::to_value(&fx).unwrap_or(Value::Null)});
        if let Some(k) = keep {
            set_stage_id(f, k);
        }
        refresh_stack(doc, id)?;
        Ok(())
    })?;
    Ok(json!({"layer": id.0, "index": index}))
}

pub(super) fn duplicate_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let id = crate::commands::layer_param(s, p)?;
    let index = p.get("index").and_then(Value::as_u64).map(|i| i as usize).ok_or_else(|| EngineError::Other("pass `index`".into()))?;
    let ok = s.active().and_then(|d| d.doc.layer(id)).and_then(|l| l.filter_stack()).is_some_and(|sm| index < sm.smart_filters.len());
    if !ok {
        return Err(EngineError::Other("no live effect at this index".into()));
    }
    s.edit("Duplicate Live Effect", |doc, _| {
        let sm = doc.layer_mut(id).and_then(|l| l.filter_stack_mut()).ok_or(EngineError::NoLayer(id))?;
        let f = sm.smart_filters.get(index).cloned().ok_or_else(|| EngineError::Other("no live effect at this index".into()))?;
        sm.smart_filters.insert(index + 1, f);
        if let Some(l) = doc.layer_mut(id) {
            tidy_stages(l);
        }
        refresh_stack(doc, id)?;
        Ok(())
    })?;
    Ok(json!({"layer": id.0, "index": index + 1}))
}

/// `layer.liveEffects.stageMask`: one effect's own mask, as a layer mask's right-click menu edits it.
pub(super) fn stage_mask_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let id = crate::commands::layer_param(s, p)?;
    let stage = p.get("stage").and_then(Value::as_u64).ok_or_else(|| EngineError::Other("pass the effect's `stage` id".into()))?;
    let action = p.get("action").and_then(Value::as_str).ok_or_else(|| EngineError::Other("pass `action`".into()))?.to_string();
    let d = s.active().ok_or(EngineError::NoDocument)?;
    let l = d.doc.layer(id).ok_or(EngineError::NoLayer(id))?;
    let mask =
        l.effects.stage_masks.iter().find(|(m, _)| *m == stage).map(|(_, m)| m.clone()).ok_or_else(|| EngineError::Other("that effect has no mask".into()))?;
    if action == "toSelection" {
        let mode = match p.get("operation").and_then(Value::as_str).unwrap_or("new") {
            "new" | "replace" => photocraft_algo::selection::SelectionMode::Replace,
            "add" => photocraft_algo::selection::SelectionMode::Add,
            "subtract" => photocraft_algo::selection::SelectionMode::Subtract,
            "intersect" => photocraft_algo::selection::SelectionMode::Intersect,
            other => return Err(EngineError::Other(format!("unknown operation `{other}`"))),
        };
        let mut vals = Vec::new();
        let area = d.doc.bounds();
        let on = photocraft_doc::LayerMask { enabled: true, ..mask };
        on.values_into(area, &mut vals);
        let selected = s.edit("Load Layer Mask", |doc, _| {
            doc.selection = photocraft_algo::selection::combine(doc.selection.as_ref(), &vals, doc.bounds(), mode);
            Ok(doc.selection.is_some())
        })?;
        return Ok(json!({"selected": selected}));
    }
    // fork(live-effects, masks): Mask Options for an effect's mask: Density (percent) and Feather (px), applied when
    // the effect is mixed, the pixels stay as painted.
    if action == "options" {
        let num = |k: &str, max: f64| -> Result<Option<f32>> {
            p.get(k)
                .map(|v| {
                    v.as_f64()
                        .filter(|n| n.is_finite() && (0.0..=max).contains(n))
                        .map(|n| n as f32)
                        .ok_or_else(|| EngineError::Other(format!("`{k}` must be a number within 0..{max}")))
                })
                .transpose()
        };
        let density = num("density", 100.0)?.map(|d| d / 100.0).unwrap_or(mask.density);
        let feather = num("feather", 1000.0)?.unwrap_or(mask.feather);
        let expand = crate::layer_mask_props_cmds::expand_param(p, STAGE_MASK)?.unwrap_or(mask.expand); // fork(live-effects, masks): Mask Expand
        if (density, feather, expand) != (mask.density, mask.feather, mask.expand) {
            s.edit("Layer Mask Options", |doc, _| {
                let l = doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
                let m = l
                    .effects
                    .stage_masks
                    .iter_mut()
                    .find(|(m, _)| *m == stage)
                    .map(|(_, m)| m)
                    .ok_or_else(|| EngineError::Other("that effect has no mask".into()))?;
                (m.density, m.feather, m.expand) = (density, feather, expand);
                refresh_stack(doc, id)?;
                Ok(())
            })?;
        }
        return Ok(json!({"layer": id.0, "stage": stage, "density": density * 100.0, "feather": feather, "expand": expand}));
    }
    let selection = d.doc.selection.clone();
    let label = match action.as_str() {
        "enable" => "Enable Layer Mask",
        "disable" => "Disable Layer Mask",
        "toggle" if mask.enabled => "Disable Layer Mask",
        "toggle" => "Enable Layer Mask",
        "delete" => "Delete Layer Mask",
        "clear" => "Clear Layer Mask", // fork(live-effects, masks): all white, as for a layer mask
        "invert" => "Invert Layer Mask",
        "fromSelection" if selection.is_some() => "Layer Mask from Selection",
        "fromSelection" => return Err(EngineError::Other("there is no selection".into())),
        other => return Err(EngineError::Other(format!("unknown action `{other}`"))),
    };
    s.edit(label, |doc, _| {
        let l = doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
        let m =
            l.effects.stage_masks.iter_mut().find(|(m, _)| *m == stage).map(|(_, m)| m).ok_or_else(|| EngineError::Other("that effect has no mask".into()))?;
        match action.as_str() {
            "enable" => m.enabled = true,
            "disable" => m.enabled = false,
            "toggle" => m.enabled = !m.enabled,
            "delete" | "clear" => *m = photocraft_doc::LayerMask::reveal_all(),
            "invert" => {
                let area = doc_bounds_hint(&m.surface);
                let mut inv = photocraft_doc::LayerMask::hide_all();
                inv.enabled = m.enabled;
                let mut v = Vec::new();
                m.surface.read_region_into(area, &mut v);
                let ch = m.surface.channels().max(1);
                let vals: Vec<f32> = v.chunks_exact(ch).map(|px| 1.0 - px[0]).collect();
                let default = 1.0 - m.surface.default_pixel().first().copied().unwrap_or(1.0);
                inv.surface = Surface::with_default(PixelFormat::GRAY8, &[default]);
                if !area.is_empty() {
                    inv.surface.write_region(area, &vals);
                }
                inv.surface.prune();
                *m = inv;
            }
            _ => {
                if let Some(sel) = &selection {
                    let area = sel.content_bounds();
                    let mut v = Vec::new();
                    sel.read_region_into(area, &mut v);
                    let ch = sel.channels().max(1);
                    let vals: Vec<f32> = v.chunks_exact(ch).map(|px| px[0]).collect();
                    let mut out = photocraft_doc::LayerMask::hide_all();
                    if !area.is_empty() {
                        out.surface.write_region(area, &vals);
                    }
                    *m = out;
                }
            }
        }
        refresh_stack(doc, id)?;
        Ok(())
    })?;
    Ok(Value::Null)
}

/// The area a mask surface holds pixels in (its tiles); empty for a plain white or black mask.
pub(super) fn doc_bounds_hint(s: &Surface) -> Rect {
    s.tiles().fold(Rect::EMPTY, |r, (c, _)| if r.is_empty() { c.rect() } else { r.union(&c.rect()) })
}
