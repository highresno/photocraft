//! Layer › Smart Objects › Convert to Layers: unpacks a smart object's contents back into layers
//! at its placement. fork(smart-objects-io): the layers always land in a group named after the
//! smart object, which carries its opacity, blend mode and masks; its Effects move to an
//! Adjustment Layer clipped to the group (UPSTREAM.md › Convert to Layers keeps the Effects).

use std::sync::Arc;

use photocraft_algo::transform::Interp;
use photocraft_cms::Intent;
use photocraft_color::BlendMode;
use photocraft_doc::{Document, Group, Layer, LayerContent, LayerId, Metadata, SmartObject, SmartSource};
use serde_json::{Value, json};

use super::{authorize_source, authorized_source_bytes, decode_source, detach_psd, other, placement, shift_layer, smart};
use crate::commands::layer_param;
use crate::{EngineError, Result, Session};

/// The smart object's contents as layers in `doc`'s colour model, profile and depth, still in
/// source pixel coordinates. A Background becomes a normal layer (it can't sit above others).
fn contents(s: &Session, doc: &Document, sm: &SmartObject, intent: Intent, bpc: bool) -> Result<Vec<Layer>> {
    let (name, bytes) = authorized_source_bytes(s, "layer.smartObjects.convertToLayers", &doc.metadata, &sm.source)?
        .ok_or_else(|| other("the smart object's contents are unavailable (missing linked file?)"))?;
    let mut src = decode_source(&name, &bytes)?;
    let mode = doc.pixel_format().mode;
    if src.pixel_format().mode != mode || src.icc_profile != doc.icc_profile {
        crate::color_cmds::convert_document(&mut src, &crate::color_cmds::document_profile(doc), intent, bpc)?;
        if src.pixel_format().mode != mode {
            return Err(other(format!("can't convert the smart object's contents to the document's {:?} mode", doc.mode)));
        }
    }
    if src.depth != doc.depth {
        crate::image_cmds::convert_layers_depth(&mut src.layers, doc.depth);
    }
    let background_id = src.background().map(|l| l.id);
    let mut layers = std::mem::take(&mut src.layers);
    for l in &mut layers {
        if Some(l.id) == background_id {
            l.name = "Layer 0".into();
            l.locks = Default::default();
        }
        embed_nested(&src.metadata, l);
    }
    Ok(layers)
}

/// Nested PSD placed layers find their files in the contents' own global blocks, which stay
/// behind: embed those sources so the nested smart objects keep rendering in the document.
fn embed_nested(meta: &Metadata, l: &mut Layer) {
    let found = match &l.content {
        LayerContent::Smart(SmartObject { source: SmartSource::Linked { path }, .. }) => photocraft_io::linked::find_linked_file(meta, path),
        _ => None,
    };
    if let Some(f) = found {
        if let LayerContent::Smart(sm) = &mut l.content {
            sm.source = SmartSource::Embedded { file_name: f.file_name, bytes: Arc::new(f.bytes) };
        }
        detach_psd(l);
    }
    for c in l.children_mut().into_iter().flatten() {
        embed_nested(meta, c);
    }
}

/// Moves unpacked layers from source pixels to where the smart object placed them: an exact
/// shift for whole-pixel moves, else its transform (type, shapes and nested smart objects stay
/// live; Distort and Perspective need them rasterized, as Free Transform does).
fn place(s: &Session, doc: &Document, sm: &SmartObject, layers: &mut [Layer]) -> Result<()> {
    if sm.warp.as_ref().is_some_and(|w| !w.is_identity()) {
        return Err(other("a warped smart object can't be converted to layers; rasterize it instead (Layer › Smart Objects › Rasterize)"));
    }
    let [a, b, c, d, e, f] = sm.transform.m;
    let whole = |v: f64| (v - v.round()).abs() < 1e-9;
    if sm.perspective.is_none() && [a - 1.0, b, c, d - 1.0].iter().all(|v| v.abs() < 1e-9) && whole(e) && whole(f) {
        // Saturating casts: a placement that far out moves the layers off any canvas either way.
        layers.iter_mut().for_each(|l| shift_layer(l, e.round() as i32, f.round() as i32));
        return Ok(());
    }
    // Unlike a whole-pixel shift, this path re-renders nested smart objects from their sources.
    // Check every read before transforming anything; refresh_text keeps errors as fallback pixels.
    if s.authorize.is_some() {
        let mut pending: Vec<&Layer> = layers.iter().collect();
        while let Some(l) = pending.pop() {
            if let LayerContent::Smart(sm) = &l.content {
                authorize_source(s, "layer.smartObjects.convertToLayers", doc, &sm.source)?;
            }
            pending.extend(l.children().into_iter().flatten());
        }
    }
    let h = placement(sm);
    let affine = sm.perspective.is_none().then_some(sm.transform);
    if let SmartSource::Embedded { bytes, .. } = &sm.source
        && photocraft_io::svg::is_svg(bytes)
        && let Some(transform) = affine
    {
        check_destination_shapes(layers, transform, doc.size, doc.pixel_format().bytes_per_pixel()).map_err(other)?;
    }
    for l in layers {
        released(l, |l| crate::transform_cmds::transform_layer(None, photocraft_doc::Locks::default(), l, &h, affine, Interp::Bicubic))?;
        crate::transform_cmds::refresh_text(doc, l);
    }
    Ok(())
}

/// Runs `f` with every lock and mask link in `l`'s tree released, so a transform moves all of
/// it (the contents move as one, whatever their locks), then restores them.
fn released(l: &mut Layer, f: impl FnOnce(&mut Layer) -> Result<()>) -> Result<()> {
    let mut saved = Vec::new();
    crate::image_cmds::for_each_layer(std::slice::from_mut(l), &mut |x| {
        saved.push((x.locks, x.mask.as_ref().map(|m| m.linked), x.vector_mask.as_ref().map(|m| m.linked)));
        x.locks = Default::default();
        x.mask.iter_mut().for_each(|m| m.linked = true);
        x.vector_mask.iter_mut().for_each(|m| m.linked = true);
    });
    let r = f(l);
    // A transform keeps the tree's shape, so the walk meets the layers in the same order.
    let mut saved = saved.into_iter();
    crate::image_cmds::for_each_layer(std::slice::from_mut(l), &mut |x| {
        let Some((locks, mask, vector)) = saved.next() else { return };
        x.locks = locks;
        if let (Some(m), Some(linked)) = (x.mask.as_mut(), mask) {
            m.linked = linked;
        }
        if let (Some(m), Some(linked)) = (x.vector_mask.as_mut(), vector) {
            m.linked = linked;
        }
    });
    r
}

/// fork(smart-objects-io): what replaces smart layer `so` (UPSTREAM.md › Convert to Layers keeps
/// the Effects): always a group named after it that carries its visibility, opacity, blend mode,
/// masks and locks (isolated like the smart object, never pass-through), even for one layer, so
/// the result is the same every time. The smart object's own Effects (filters, layer effects,
/// their masks and the overall Effects mask) are not lost: they move to an Adjustment Layer
/// clipped to the group, returned second, so they still apply to the contents only.
fn unpacked(doc: &Document, so: &Layer, sm: &SmartObject, layers: Vec<Layer>) -> (Layer, Option<Layer>) {
    let blend = if so.blend == BlendMode::PassThrough { BlendMode::Normal } else { so.blend };
    let mut g = so.clone();
    g.id = LayerId::fresh();
    g.psd_id = None;
    g.blend = blend;
    g.effects = Default::default();
    g.content = LayerContent::Group(Group { children: layers, expanded: true, artboard: None, frame_stroke: None });
    detach_psd(&mut g);
    let has_effects = !sm.smart_filters.is_empty() || !so.effects.items.is_empty();
    if !has_effects {
        return (g, None);
    }
    let mut fx = crate::fx_layer_cmds::effect_layer(doc, &format!("{} Effects", so.name));
    if let LayerContent::Smart(dst) = &mut fx.content {
        dst.smart_filters = sm.smart_filters.clone();
        dst.filter_mask = sm.filter_mask.clone();
        dst.filters_enabled = sm.filters_enabled;
    }
    fx.effects.stage_masks = so.effects.stage_masks.clone();
    fx.effects.items = so.effects.items.clone();
    fx.effects.enabled = so.effects.enabled;
    // Layer effects (shadow, glow, stroke…) run as stages on top of the filters, as on any
    // Adjustment Layer, where they act on the group's pixels.
    crate::fx_layer_cmds::stack_styles(&mut fx, None);
    fx.clipped = true;
    fx.visible = so.visible;
    fx.label = so.label;
    (g, Some(fx))
}

pub(super) fn convert_to_layers(s: &mut Session, p: &Value) -> Result<Value> {
    let id = layer_param(s, p)?;
    let (intent, bpc) = (s.color.settings.intent(), s.color.settings.bpc);
    let st = s.active().ok_or(EngineError::NoDocument)?;
    let doc = &st.doc;
    let so = doc.layer(id).ok_or(EngineError::NoLayer(id))?;
    let sm = smart(doc, id)?;
    let mut layers = contents(s, doc, sm, intent, bpc)?;
    place(s, doc, sm, &mut layers)?;
    // fork(smart-objects-io): contents copied from layers still in the document (Merged Copy as
    // Smart Layer) come back under ids already in use; those get fresh ones.
    let taken: std::collections::HashSet<LayerId> = doc.walk().into_iter().map(|(_, _, l)| l.id).collect();
    crate::image_cmds::for_each_layer(&mut layers, &mut |l| {
        if taken.contains(&l.id) {
            l.id = LayerId::fresh();
            l.psd_id = None;
        }
    });
    let (group, fx) = unpacked(doc, so, sm, layers);
    let (group_id, fx_id) = (group.id, fx.as_ref().map(|l| l.id));
    s.edit("Convert to Layers", |doc, active| {
        let path = doc.path_of(id).ok_or(EngineError::NoLayer(id))?;
        *doc.layer_at_mut(&path).ok_or(EngineError::NoLayer(id))? = group;
        if let Some(fx) = fx {
            let fx_id = doc.insert_above(Some(group_id), fx);
            super::refresh(doc, fx_id)?;
        }
        *active = Some(group_id);
        Ok(())
    })?;
    Ok(json!({"layer": group_id.0, "group": true, "effectsLayer": fx_id.map(|i| i.0)}))
}

/// Preflight transformed SVG shape caches before an operation refreshes their raster caches:
/// together they may take 1 GiB in the document's pixel format, the budget the SVG import
/// itself keeps its layer caches under (several full-canvas shapes in a 24 MP document fit).
fn check_destination_shapes(
    layers: &[Layer],
    transform: photocraft_geom::Affine,
    size: photocraft_geom::Size,
    bytes_per_pixel: usize,
) -> std::result::Result<(), String> {
    const MAX_CACHE_BYTES: u64 = 1 << 30;
    let max_pixels = MAX_CACHE_BYTES / u64::try_from(bytes_per_pixel.max(1)).unwrap_or(u64::MAX);
    let canvas = photocraft_geom::Rect::from_size(size);
    let mut pixels = 0u64;
    let mut pending: Vec<&Layer> = layers.iter().collect();
    while let Some(layer) = pending.pop() {
        pending.extend(layer.children().into_iter().flatten());
        let LayerContent::Shape(shape) = &layer.content else { continue };
        let mut shape = shape.clone();
        crate::vector_cmds::transform_shape(&mut shape, &transform);
        let compiled = photocraft_vector::CompiledShape::new(&shape, photocraft_vector::DEFAULT_TOLERANCE, canvas);
        let area = compiled.bounds().map_or(0, |bounds| bounds.intersect(&canvas).size().area());
        pixels = pixels.checked_add(area).ok_or("The unpacked shape caches exceed the smart-object cache budget")?;
        if pixels > max_pixels {
            return Err("The unpacked shape caches exceed the smart-object cache budget".into());
        }
    }
    Ok(())
}
