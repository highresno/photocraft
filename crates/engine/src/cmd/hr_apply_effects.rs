//! fork(vector-effects): Apply All Effects (a layer's right-click menu): make every effect on a layer permanent
//! (UPSTREAM.md › Vector-native effects).
//!
//! On a Vector layer the vector effects (and Stroke / Color Overlay, drawn as vectors there) are
//! baked into its shapes; pixel effects need pixels, so the layer is then merged into one pixel
//! layer with them. With `"vectorOnly": true` (Apply Vector Effects) the shapes stay vectors and
//! pixel effects stay live. Any other layer bakes its effects into its pixels
//! (`layer.rasterize.layerStyle`).

use photocraft_doc::{Layer, LayerId};
use serde_json::{Value, json};

use crate::commands::CommandSpec;
use crate::vector_cmds::bad;
use crate::{EngineError, Result, Session};

pub const ID: &str = "layer.effects.applyAll";
pub const VECTOR_ID: &str = "layer.effects.applyVector";

/// Whether `l` shows effects that draw pixels.
fn pixel_effects(l: &Layer) -> bool {
    l.effects.items.iter().any(photocraft_doc::Effect::enabled)
        || l.effects.live.as_deref().is_some_and(|sm| sm.smart_filters.iter().any(|f| !photocraft_doc::is_vector_filter(f)))
}

/// Whether `l` has vector effects (or effects drawn as vectors).
pub fn vector_effects(l: &Layer) -> bool {
    l.effects.live.as_deref().is_some_and(|sm| sm.smart_filters.iter().any(photocraft_doc::is_vector_filter))
}

/// Whether `l` has any effect to apply.
pub fn applies(l: &Layer) -> bool {
    pixel_effects(l) || vector_effects(l)
}

/// Whether applying `l`'s effects bakes only its vector effects into the shape itself (a shape in a
/// Vector layer with vector effects of its own; [`run`]'s first case). Menus then name it "Apply
/// Vector Effects", since its pixel effects stay live (Magnus 2026-12-12).
pub fn bakes_shape_only(doc: &photocraft_doc::Document, l: &Layer) -> bool {
    super::hr_vector_fx::shape::is_source(l) && crate::hr_vector_layer::owner(doc, l.id).is_some() && vector_effects(l)
}

fn target(s: &Session, p: &Value) -> Result<LayerId> {
    let d = s.active().ok_or(EngineError::NoDocument)?;
    match p.get("layer") {
        None | Some(Value::Null) => d.active_layer.ok_or_else(|| bad(ID, "select a layer")),
        Some(v) => Ok(LayerId(v.as_u64().ok_or_else(|| bad(ID, "`layer` must be a layer id"))?)),
    }
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let _linked = super::hr_linked::scope(super::hr_linked::Mode::Detach); // fork(vector-tools): UPSTREAM.md › Linked Duplicate
    let id = target(s, p)?;
    let vector_only = p.get("vectorOnly").and_then(Value::as_bool).unwrap_or(false);
    let d = s.active().ok_or(EngineError::NoDocument)?;
    let l = d.doc.layer(id).ok_or(EngineError::NoLayer(id))?;
    if !applies(l) {
        return Err(bad(ID, "this layer has no effects to apply"));
    }
    // fork(vector-effects): a shape in a Vector layer with vector effects of its own bakes them into itself
    // (UPSTREAM.md › Vector Effects test notes).
    if super::hr_vector_fx::shape::is_source(l) && crate::hr_vector_layer::owner(&d.doc, id).is_some() && vector_effects(l) {
        return super::hr_vector_fx::shape::expand_shape(s, id, None);
    }
    if !crate::hr_vector_layer::is_vector_layer(l) {
        if vector_only {
            return Err(bad(ID, "vector effects go on a Vector layer"));
        }
        return s.execute("layer.rasterize.layerStyle", json!({"layer": id.0}));
    }
    // fork(vector-effects): only pixel effects that show merge the layer into pixels; hidden ones stay in the
    // list, hidden, and never turn the shapes to pixels.
    let (vector, pixel) = (vector_effects(l), super::hr_vector_fx::has_pixel_effects(l));
    if vector {
        super::hr_vector_fx::expand(s, id, None)?;
    }
    if pixel && !vector_only {
        return s.execute("layer.mergeGroup", json!({"layer": id.0}));
    }
    Ok(json!({"layer": id.0}))
}

fn enabled(s: &Session) -> std::result::Result<(), String> {
    let d = s.active().ok_or("no document")?;
    let l = d.active_layer.and_then(|id| d.doc.layer(id)).ok_or("no active layer")?;
    if applies(l) { Ok(()) } else { Err("the layer has no effects".into()) }
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: ID,
            label: "Apply All Effects",
            menu: &[],
            shortcut: None,
            params: r##"{"layer":id?,"vectorOnly":bool=false} (makes the layer's effects permanent: on a Vector layer its vector effects become its shapes, then pixel effects merge it into pixels unless vectorOnly; elsewhere the effects are baked into the pixels) → {layer}"##,
            enabled,
            run,
            journal: true,
        },
        CommandSpec {
            id: VECTOR_ID,
            label: "Apply Vector Effects",
            menu: &[],
            shortcut: None,
            params: r##"{"layer":id?} (a Vector layer's vector effects, and Stroke / Color Overlay drawn as vectors, become its shapes; pixel effects stay live) → {layer}"##,
            enabled: |s| {
                let d = s.active().ok_or("no document")?;
                let l = d.active_layer.and_then(|id| d.doc.layer(id)).ok_or("no active layer")?;
                let in_vector = crate::hr_vector_layer::is_vector_layer(l) || d.active_layer.is_some_and(|id| crate::hr_vector_layer::owner(&d.doc, id).is_some());
                if in_vector && vector_effects(l) { Ok(()) } else { Err("the layer has no vector effects".into()) }
            },
            run: |s, p| {
                let mut p = if p.is_object() { p.clone() } else { json!({}) };
                if let Some(o) = p.as_object_mut() {
                    o.insert("vectorOnly".into(), json!(true));
                }
                run(s, &p)
            },
            journal: true,
        },
    ]
}
