//! fork(vector-effects): vector effects on one shape inside a Vector layer (UPSTREAM.md › Vector Effects test
//! notes).
//!
//! A drawn shape in a Vector layer (a *source*) can hold vector effect stages in its own Effects
//! list, as the Vector layer can. They run on that shape only, before the layer's own vector
//! effects (`hr_vector_fx::refresh`). The generated copies never carry them. Apply on a shape's
//! effect bakes it (and the shown ones below it in the shape's list) into that shape only; the
//! layer's effects stay live and run on the result.

use photocraft_doc::{Layer, LayerContent, LayerId};
use serde_json::{Value, json};

use super::{EngineError, Op, Result, Session, bad, is_generated, op_of, refresh, sources};

/// Whether `l` is a drawn shape inside a Vector layer (a shape a vector effect can go on).
pub fn is_source(l: &Layer) -> bool {
    matches!(l.content, LayerContent::Shape(_)) && !is_generated(l)
}

/// The vector effects shape `l` runs itself, bottom of its Effects list first: the shown ones,
/// while its list is on.
pub fn own_ops(l: &Layer) -> Vec<Op> {
    staged_own_ops(l).into_iter().map(|(_, op)| op).collect()
}

/// [`own_ops`] with the stage each comes from, for its effect mask (UPSTREAM.md › Effect masks on
/// Vector layers).
pub(super) fn staged_own_ops(l: &Layer) -> Vec<(&photocraft_doc::SmartFilter, Op)> {
    if !is_source(l) || !l.effects.enabled {
        return Vec::new();
    }
    let Some(sm) = l.effects.live.as_deref().filter(|sm| sm.filters_enabled) else { return Vec::new() };
    sm.smart_filters.iter().filter(|f| f.visible).filter_map(|f| op_of(f).map(|op| (f, op))).collect()
}

/// Whether a shape of Vector layer `v` has vector effects of its own that change something.
pub fn any_own(v: &Layer) -> bool {
    sources(v).iter().any(|l| own_ops(l).iter().any(Op::does_something))
}

/// `g` (a generated copy of a source) without the source's vector effect stages.
pub fn strip_vector(g: &mut Layer) {
    if let Some(sm) = g.effects.live.as_deref_mut() {
        sm.smart_filters.retain(|f| !photocraft_doc::is_vector_stage(&f.command));
    }
    crate::fx_layer_cmds::tidy_stages(g);
}

/// Apply shape `src`'s vector effect `upto` (and the shown ones below it; all of them with
/// `None`): its generated shapes become plain shapes in its place, keeping the shape's effects
/// above `upto` live; the layer's vector effects sit out meanwhile and stay live.
pub(crate) fn expand_shape(s: &mut Session, src: LayerId, upto: Option<usize>) -> Result<Value> {
    const CMD: &str = "vector.effects";
    let d = s.active().ok_or(EngineError::NoDocument)?;
    let l = d.doc.layer(src).ok_or(EngineError::NoLayer(src))?;
    let v = crate::hr_vector_layer::owner(&d.doc, src).ok_or_else(|| bad(CMD, "this shape is not in a Vector layer"))?;
    let stages: Vec<photocraft_doc::SmartFilter> = l.effects.live.as_deref().map(|sm| sm.smart_filters.clone()).unwrap_or_default();
    let applied = |k: usize, f: &photocraft_doc::SmartFilter| upto.is_none_or(|i| k <= i) && f.visible && photocraft_doc::is_vector_stage(&f.command);
    let does = stages.iter().enumerate().filter(|(k, f)| applied(*k, f)).filter_map(|(_, f)| op_of(f)).any(|op| op.does_something());
    if !does {
        return Err(bad(CMD, "this shape has no vector effect to apply"));
    }
    let label = if upto.is_some() { "Apply Vector Effect" } else { "Apply Vector Effects" };
    s.edit(label, |doc, active| {
        // Only this shape's applied effects run: the layer's vector effects and the shape's ones
        // above `upto` sit out.
        let mut resting_layer: Vec<usize> = Vec::new();
        if let Some(sm) = doc.layer_mut(v).and_then(|l| l.effects.live.as_deref_mut()) {
            for (k, f) in sm.smart_filters.iter_mut().enumerate() {
                if f.visible && photocraft_doc::is_vector_stage(&f.command) {
                    f.visible = false;
                    resting_layer.push(k);
                }
            }
        }
        if let Some(sm) = doc.layer_mut(src).and_then(|l| l.effects.live.as_deref_mut()) {
            for (k, f) in sm.smart_filters.iter_mut().enumerate() {
                if !applied(k, f) && photocraft_doc::is_vector_stage(&f.command) {
                    f.visible = false;
                }
            }
        }
        refresh(doc);
        let generated: Vec<LayerId> = doc.walk().into_iter().filter(|(_, _, g)| is_generated(g) && super::source_of(doc, g.id) == Some(src)).map(|(_, _, g)| g.id).collect();
        // What stays live on the results: the shape's effects above `upto`, as they were.
        let keep: Vec<photocraft_doc::SmartFilter> = stages.iter().enumerate().filter(|(k, f)| !applied(*k, f)).map(|(_, f)| f.clone()).collect();
        let mut first = None;
        for id in &generated {
            if let Some(g) = doc.layer_mut(*id) {
                g.xmp = None;
                g.name = g.name.trim_end_matches(" (Effect)").trim_end_matches(" (Copy)").trim_end_matches(" (Original)").to_string();
                g.mask = None;
                // fork(vector-effects): a group holding several results with the shape's pixel effects keeps only
                // those; its shapes take the vector effects that stay live (hr_vector_fx::finish_held).
                let shape_like = !g.is_group();
                if let Some(sm) = g.effects.live.as_deref_mut() {
                    sm.smart_filters.retain(|f| !photocraft_doc::is_vector_stage(&f.command));
                    if shape_like {
                        sm.smart_filters.extend(keep.iter().filter(|f| photocraft_doc::is_vector_stage(&f.command)).cloned());
                    }
                } else if shape_like && keep.iter().any(|f| photocraft_doc::is_vector_stage(&f.command)) {
                    let mut sm = photocraft_doc::SmartObject::live();
                    sm.smart_filters = keep.iter().filter(|f| photocraft_doc::is_vector_stage(&f.command)).cloned().collect();
                    g.effects.live = Some(Box::new(sm));
                    g.effects.enabled = true;
                }
                crate::fx_layer_cmds::tidy_stages(g);
                first.get_or_insert(*id);
            }
        }
        doc.remove(src);
        if let Some(sm) = doc.layer_mut(v).and_then(|l| l.effects.live.as_deref_mut()) {
            for k in resting_layer {
                if let Some(f) = sm.smart_filters.get_mut(k) {
                    f.visible = true;
                }
            }
        }
        *active = first.or(Some(v));
        Ok(())
    })?;
    Ok(json!({"layer": v.0, "expanded": true}))
}
