//! fork(live-effects): drag effects between layers in the Layers panel (UPSTREAM.md › Live Effects › Drag
//! effects between layers). `layer.liveEffects.transfer` moves one effect, or the whole Effects
//! list, from one layer to another that takes an Effects list (pixel, type, vector, group, fill,
//! smart object, Adjustment Layer), or copies it (⌥-drag). Each effect keeps its own mask; the
//! whole list also brings the overall Effects mask when the target has none. One undo step.
//! Vector effects (Roughen, Symmetry…) move too, but only between Vector layers and the drawn
//! shapes inside them, where they can run (UPSTREAM.md › Effects work the same everywhere); a
//! whole list dropped on any other layer leaves them where they are.

use photocraft_doc::{Document, Layer, LayerId, LayerMask, SmartFilter, SmartObject};
use serde_json::{Value, json};

use super::{refresh_stack, set_stage_id, stage_id, takes_effect_stack, tidy_stages};
use crate::{EngineError, Result, Session};

pub(super) const TRANSFER: &str = "layer.liveEffects.transfer";

fn bad(msg: impl Into<String>) -> EngineError {
    EngineError::BadParams { cmd: TRANSFER.into(), msg: msg.into() }
}

/// The Effects list of `l`, created empty on a layer that takes one but has none yet.
fn stack_mut(l: &mut Layer) -> Option<&mut SmartObject> {
    if !takes_effect_stack(l) {
        return None;
    }
    if l.filter_stack().is_none() {
        l.effects.live = Some(Box::new(SmartObject::live()));
    }
    l.filter_stack_mut()
}

/// fork(live-effects): whether vector effects can run on layer `id`: a Vector layer, or a drawn shape inside
/// one.
pub(crate) fn takes_vector_effects(doc: &Document, id: LayerId) -> bool {
    doc.layer(id).is_some_and(|l| {
        crate::hr_vector_layer::is_vector_layer(l) || (crate::cmd::hr_vector_fx::shape::is_source(l) && crate::hr_vector_layer::owner(doc, id).is_some())
    })
}

/// The effects `index` (all with `None`) of layer `l`, each with its own mask; the whole list
/// brings its vector effects only when `vector` (the target can run them).
fn take_out(l: &Layer, index: Option<usize>, vector: bool) -> Vec<(SmartFilter, Option<LayerMask>)> {
    let Some(sm) = l.filter_stack() else { return Vec::new() };
    let mask_of = |f: &SmartFilter| stage_id(f).and_then(|id| l.effects.stage_masks.iter().find(|(m, _)| *m == id).map(|(_, m)| m.clone()));
    match index {
        Some(i) => sm.smart_filters.get(i).map(|f| vec![(f.clone(), mask_of(f))]).unwrap_or_default(),
        // Vector effects stay unless the target can run them.
        None => sm.smart_filters.iter().filter(|f| vector || !photocraft_doc::is_vector_stage(&f.command)).map(|f| (f.clone(), mask_of(f))).collect(),
    }
}

/// Put `moved` into `l`'s Effects list at `at` (stack index, 0 = bottom; `None` = on top), each
/// with a new id that can't clash with the target's own, and its mask under that id.
fn put_in(l: &mut Layer, moved: Vec<(SmartFilter, Option<LayerMask>)>, at: Option<usize>, filter_mask: Option<LayerMask>) -> Result<()> {
    let mut next = {
        let sm = stack_mut(l).ok_or_else(|| bad("that layer can't take effects"))?;
        let used = sm.smart_filters.iter().filter_map(stage_id).max().unwrap_or(0);
        used.max(l.effects.stage_masks.iter().map(|(id, _)| *id).max().unwrap_or(0))
    };
    let mut entries = Vec::with_capacity(moved.len());
    for (mut f, mask) in moved {
        next = next.saturating_add(1);
        set_stage_id(&mut f, next);
        l.effects.stage_masks.push((next, mask.unwrap_or_else(LayerMask::reveal_all)));
        entries.push(f);
    }
    let sm = stack_mut(l).ok_or_else(|| bad("that layer can't take effects"))?;
    let at = at.unwrap_or(sm.smart_filters.len()).min(sm.smart_filters.len());
    sm.smart_filters.splice(at..at, entries);
    if sm.filter_mask.is_none() {
        sm.filter_mask = filter_mask;
    }
    tidy_stages(l);
    Ok(())
}

/// Remove effect `index` (all with `None`; vector effects too when `vector`) from `l`'s list.
fn remove(l: &mut Layer, index: Option<usize>, vector: bool) {
    if let Some(sm) = l.filter_stack_mut() {
        match index {
            Some(i) if i < sm.smart_filters.len() => {
                sm.smart_filters.remove(i);
            }
            Some(_) => {}
            None => sm.smart_filters.retain(|f| !vector && photocraft_doc::is_vector_stage(&f.command)),
        }
        if sm.smart_filters.is_empty() {
            sm.filter_mask = None;
        }
    }
    tidy_stages(l);
}

fn layer(doc: &Document, id: LayerId) -> Result<&Layer> {
    doc.layer(id).ok_or(EngineError::NoLayer(id))
}

pub(super) fn transfer_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let id_of = |key: &str| p.get(key).and_then(Value::as_u64).map(LayerId).ok_or_else(|| bad(format!("`{key}` must be a layer id")));
    let (from, to) = (id_of("from")?, id_of("to")?);
    if from == to {
        return Err(bad("the effects are already on that layer (reorder with layer.smartFilter.move)"));
    }
    let copy = p.get("copy").and_then(Value::as_bool).unwrap_or(false);
    let doc = &s.active().ok_or(EngineError::NoDocument)?.doc;
    let src = layer(doc, from)?;
    let n = src.filter_stack().map_or(0, |sm| sm.smart_filters.len());
    if n == 0 {
        return Err(bad("the layer has no effects"));
    }
    let index = match p.get("filter") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_u64().map(|i| i as usize).filter(|i| *i < n).ok_or_else(|| bad(format!("`filter` must be 0..{n} (0 = bottom effect)")))?),
    };
    let dst = layer(doc, to)?;
    if !takes_effect_stack(dst) {
        return Err(bad(format!("{} \"{}\" can't take effects", dst.content.kind_name(), dst.name)));
    }
    let at = match p.get("at") {
        None | Some(Value::Null) => None,
        Some(v) => {
            let m = dst.filter_stack().map_or(0, |sm| sm.smart_filters.len());
            Some(v.as_u64().map(|i| i as usize).filter(|i| *i <= m).ok_or_else(|| bad(format!("`at` must be 0..={m}")))?)
        }
    };
    let vector = takes_vector_effects(doc, to);
    if !vector && index.and_then(|i| src.filter_stack()?.smart_filters.get(i)).is_some_and(|f| photocraft_doc::is_vector_stage(&f.command)) {
        return Err(bad("vector effects only go on a Vector layer or a shape inside one"));
    }
    let moved = take_out(src, index, vector);
    if moved.is_empty() {
        return Err(bad("no effects that can move to another layer"));
    }
    let filter_mask = if index.is_none() { src.filter_stack().and_then(|sm| sm.filter_mask.clone()) } else { None };
    let label = match (copy, index.is_some()) {
        (true, true) => "Copy Effect",
        (true, false) => "Copy Effects",
        (false, true) => "Move Effect",
        (false, false) => "Move Effects",
    };
    let count = moved.len();
    s.edit(label, |doc, _| {
        put_in(doc.layer_mut(to).ok_or(EngineError::NoLayer(to))?, moved, at, filter_mask)?;
        refresh_stack(doc, to)?;
        if !copy {
            remove(doc.layer_mut(from).ok_or(EngineError::NoLayer(from))?, index, vector);
            refresh_stack(doc, from)?;
        }
        Ok(())
    })?;
    Ok(json!({"from": from.0, "to": to.0, "count": count, "copy": copy}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc_with_two_layers() -> (Session, LayerId, LayerId) {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 64, "height": 64, "depth": 8})).unwrap();
        s.execute("layer.new.layer", json!({})).unwrap();
        let a = s.active().unwrap().active_layer.unwrap();
        s.edit("setup", |doc, active| {
            let surf = doc.layer_mut(active.unwrap()).unwrap().surface_mut().unwrap();
            let fmt = surf.format();
            let r = photocraft_geom::Rect::new(8, 8, 40, 40);
            let px = photocraft_raster::from_rgba(&fmt, [1.0, 0.0, 0.0, 1.0]);
            let data: Vec<f32> = (0..(32 * 32)).flat_map(|_| px.iter().copied()).collect();
            surf.write_region(r, &data);
            Ok(())
        })
        .unwrap();
        s.execute("layer.new.layer", json!({})).unwrap();
        let b = s.active().unwrap().active_layer.unwrap();
        (s, a, b)
    }

    fn effects(s: &Session, id: LayerId) -> Vec<String> {
        let l = s.active().unwrap().doc.layer(id).unwrap();
        l.filter_stack().map(|sm| sm.smart_filters.iter().map(|f| f.command.clone()).collect()).unwrap_or_default()
    }

    #[test]
    fn moves_and_copies_an_effect_with_its_mask_in_one_undo_step() {
        let (mut s, a, b) = doc_with_two_layers();
        s.execute("layer.select", json!({"layer": a.0})).unwrap();
        s.execute("filter.blur.gaussianBlur", json!({"radius": 2})).unwrap();
        assert_eq!(effects(&s, a).len(), 1, "the blur is a live effect on the pixel layer");
        let stage = stage_id(&s.active().unwrap().doc.layer(a).unwrap().filter_stack().unwrap().smart_filters[0]).unwrap();
        s.execute("layer.liveEffects.stageMask", json!({"layer": a.0, "stage": stage, "action": "invert"})).unwrap();

        s.execute(TRANSFER, json!({"from": a.0, "to": b.0, "filter": 0, "copy": true})).unwrap();
        assert_eq!(effects(&s, a).len(), 1, "a copy leaves the source alone");
        assert_eq!(effects(&s, b), effects(&s, a));

        s.execute(TRANSFER, json!({"from": a.0, "to": b.0})).unwrap();
        assert!(effects(&s, a).is_empty(), "moved away");
        assert_eq!(effects(&s, b).len(), 2);
        let lb = s.active().unwrap().doc.layer(b).unwrap().clone();
        let ids: Vec<u64> = lb.filter_stack().unwrap().smart_filters.iter().filter_map(stage_id).collect();
        assert_ne!(ids[0], ids[1], "each effect keeps its own id on the target");
        for id in ids {
            let m = lb.effects.stage_masks.iter().find(|(m, _)| *m == id).map(|(_, m)| m).unwrap();
            assert!(m.value(0, 0) < 0.5, "the inverted mask came along");
        }

        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(effects(&s, a).len(), 1, "one undo brings the move back");
        assert_eq!(effects(&s, b).len(), 1);
    }

    #[test]
    fn refuses_bad_params() {
        let (mut s, a, b) = doc_with_two_layers();
        assert!(s.execute(TRANSFER, json!({"from": a.0, "to": b.0})).is_err(), "no effects to move");
        s.execute("layer.select", json!({"layer": a.0})).unwrap();
        s.execute("filter.blur.gaussianBlur", json!({"radius": 2})).unwrap();
        for p in [
            json!({"from": a.0, "to": a.0}),
            json!({"from": a.0, "to": 9999}),
            json!({"from": a.0, "to": b.0, "filter": 5}),
            json!({"from": a.0, "to": b.0, "at": 7}),
            json!({"from": "x", "to": b.0}),
            json!({}),
        ] {
            assert!(s.execute(TRANSFER, p.clone()).is_err(), "{p}");
        }
        assert_eq!(effects(&s, a).len(), 1);
    }
}
