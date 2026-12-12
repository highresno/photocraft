//! Non-destructive pixel-mask properties: density and feather leave the mask pixels intact.

use photocraft_doc::LayerId;
use serde_json::{Value, json};

use crate::commands::CommandSpec;
use crate::{EngineError, Result, Session};

pub const EDIT: &str = "layer.layerMask.edit";

fn bad(msg: impl Into<String>) -> EngineError {
    EngineError::BadParams { cmd: EDIT.into(), msg: msg.into() }
}

fn number(p: &Value, name: &str, max: f64) -> Result<Option<f32>> {
    p.get(name)
        .map(|v| {
            v.as_f64()
                .filter(|n| n.is_finite() && (0.0..=max).contains(n))
                .map(|n| n as f32)
                .ok_or_else(|| bad(format!("`{name}` must be a finite number within 0..{max}")))
        })
        .transpose()
}

fn edit(s: &mut Session, p: &Value) -> Result<Value> {
    if !p.is_object() {
        return Err(bad("params must be an object"));
    }
    let density = number(p, "density", 100.0)?.map(|d| d / 100.0);
    let feather = number(p, "feather", 1000.0)?;
    let expand = expand_param(p, EDIT)?; // fork(masks): UPSTREAM.md › Mask Expand
    if density.is_none() && feather.is_none() && expand.is_none() {
        return Err(bad("density, feather or expand is required"));
    }
    let st = s.active().ok_or(EngineError::NoDocument)?;
    if let Some(document) = p.get("document")
        && document.as_u64() != Some(st.doc.id.0)
    {
        return Err(bad("the target document is no longer active"));
    }
    let id = match p.get("layer") {
        Some(v) => LayerId(v.as_u64().ok_or_else(|| bad("`layer` must be an unsigned layer id"))?),
        None => st.active_layer.ok_or_else(|| bad("no layer given and no active layer"))?,
    };
    let layer = st.doc.layer(id).ok_or(EngineError::NoLayer(id))?;
    // fork(masks): `"mask":"effects"` edits the Effects list's own mask the same way (UPSTREAM.md › One mask system).
    if p.get("mask").and_then(Value::as_str) == Some("effects") {
        return crate::cmd::hr_mask_options::edit_effects_mask(s, id, (density, feather, expand));
    }
    let mask = layer.mask.as_ref().ok_or_else(|| bad("the target layer has no pixel mask"))?;
    let (density, feather, expand) = (density.unwrap_or(mask.density), feather.unwrap_or(mask.feather), expand.unwrap_or(mask.expand));
    if (density, feather, expand) != (mask.density, mask.feather, mask.expand) {
        s.edit("Edit Layer Mask", |doc, _| {
            let layer = doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
            let mask = layer.mask.as_mut().ok_or_else(|| bad("the target layer has no pixel mask"))?;
            (mask.density, mask.feather, mask.expand) = (density, feather, expand);
            Ok(())
        })?;
    }
    Ok(json!({"layer": id.0, "density": density * 100.0, "feather": feather, "expand": expand}))
}

/// fork(masks): a mask's `expand` param in px, within ±`MAX_EXPAND` (UPSTREAM.md › Mask Expand).
pub(crate) fn expand_param(p: &Value, cmd: &str) -> Result<Option<f32>> {
    let max = f64::from(photocraft_compose::masks::MAX_EXPAND);
    p.get("expand")
        .map(|v| {
            v.as_f64()
                .filter(|n| n.is_finite() && (-max..=max).contains(n))
                .map(|n| n as f32)
                .ok_or_else(|| EngineError::BadParams { cmd: cmd.into(), msg: format!("`expand` must be a finite number within -{max}..{max} (pixels)") })
        })
        .transpose()
}

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: EDIT,
        label: "Edit Layer Mask",
        menu: &[],
        shortcut: None,
        params: r##"{"layer":id? (default active),"document":id? (reject a stale dialog),"density":0..100?,"feather":0..1000? (pixels),"expand":-100..100? (pixels; grows or shrinks the mask's edge),"mask":"layer"|"effects"="layer" (fork: effects = the Effects list's own mask)} → {layer,density,feather,expand}; at least one property required; mask pixels are preserved"##,
        enabled: |s| s.active().map(|_| ()).ok_or_else(|| "no document open".into()),
        run: edit,
        journal: true,
    }]
}

#[cfg(test)]
mod tests;
