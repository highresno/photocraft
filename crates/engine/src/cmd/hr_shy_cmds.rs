//! fork(layers-panel): shy layers (UPSTREAM.md › Shy layers). Shy is a Layers-panel flag only: the panel folds
//! a shy layer into a thin line in its Standard view. It never changes visibility or rendering,
//! and is allowed on locked layers (the lock guard ignores it).

use serde_json::{Value, json};

use crate::commands::CommandSpec;
use crate::{EngineError, Result, Session};

pub const ID: &str = "layer.setShy";

fn bad(message: impl Into<String>) -> EngineError {
    EngineError::BadParams { cmd: ID.into(), msg: message.into() }
}

fn enabled(s: &Session) -> std::result::Result<(), String> {
    let st = s.active().ok_or("no document open")?;
    if st.doc.layers.is_empty() { Err("no layers".into()) } else { Ok(()) }
}

/// Make an explicit layer (or the selected layers) shy, not shy, or toggle it (no `shy`).
fn set_shy(s: &mut Session, p: &Value) -> Result<Value> {
    p.as_object().ok_or_else(|| bad("expected an object"))?;
    let shy = match p.get("shy") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_bool().ok_or_else(|| bad("`shy` must be true or false"))?),
    };
    let st = s.active().ok_or(EngineError::NoDocument)?;
    let ids = match crate::commands::explicit_layer(s, p)? {
        Some(id) => vec![id],
        None => st.selected_layers(),
    };
    if ids.is_empty() {
        return Err(bad("no layer selected"));
    }
    let walk = st.doc.walk();
    let mut targets = Vec::with_capacity(ids.len());
    for id in &ids {
        let (path, _, l) = walk.iter().find(|(_, _, l)| l.id == *id).ok_or(EngineError::NoLayer(*id))?;
        targets.push((path.clone(), *id, l.hr_shy));
    }
    // Toggling several layers follows the first one, like a sweep down the eye column.
    let value = shy.unwrap_or_else(|| !targets.first().is_some_and(|t| t.2));
    let changed = targets.iter().any(|t| t.2 != value);
    if changed {
        s.edit(if value { "Shy Layer" } else { "Unshy Layer" }, |doc, _| {
            for (path, id, _) in &targets {
                doc.layer_at_mut(path).ok_or(EngineError::NoLayer(*id))?.hr_shy = value;
            }
            Ok(())
        })?;
        if let Some(st) = s.active_mut() {
            // Panel-only metadata: nothing on the canvas changes.
            st.last_damage = Some(photocraft_geom::Rect::EMPTY);
        }
    }
    Ok(json!({"shy": value, "layers": ids.iter().map(|id| id.0).collect::<Vec<_>>(), "changed": changed}))
}

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: ID,
        label: "Shy Layer",
        menu: &[],
        shortcut: None,
        params: r#"{"shy":bool?,"layer":id|name?} (no shy: toggle; no layer: selected layers). Folds the layer in the Layers panel only; never changes visibility."#,
        enabled,
        run: set_shy,
        journal: true,
    }]
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    fn session() -> (Session, u64) {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 8, "height": 8})).unwrap();
        let id = s
            .edit("Fixture", |doc, _| {
                let l = photocraft_doc::Layer::raster("A", doc.pixel_format());
                let id = l.id;
                doc.layers.push(l);
                Ok(id)
            })
            .unwrap();
        s.select_layer(id).unwrap();
        (s, id.0)
    }

    #[test]
    fn shy_toggles_without_hiding_and_undoes() {
        let (mut s, id) = session();
        s.execute("layer.setShy", json!({"layer": id})).unwrap();
        let l = s.active().unwrap().doc.layer(photocraft_doc::LayerId(id)).unwrap().clone();
        assert!(l.hr_shy);
        assert!(l.visible);
        s.execute("edit.undo", json!({})).unwrap();
        assert!(!s.active().unwrap().doc.layer(photocraft_doc::LayerId(id)).unwrap().hr_shy);
    }

    #[test]
    fn bad_params_are_errors() {
        let (mut s, _) = session();
        assert!(s.execute("layer.setShy", json!({"shy": "yes"})).is_err());
        assert!(s.execute("layer.setShy", json!([])).is_err());
        assert!(s.execute("layer.setShy", json!({"layer": 999_999})).is_err());
    }
}
