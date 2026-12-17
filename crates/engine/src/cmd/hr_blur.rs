//! fork(pixel-effects): one Blur effect with a type dropdown (UPSTREAM.md › One Blur effect;
//! docs/fork/pixel-effects.md).
//!
//! Every blur is a type of the one Blur effect. A stage keeps its type's own command id
//! (`filter.blur.motionBlur`, …), so each type renders, saves, goes to PSD and replays actions
//! exactly as that filter always did: Blur itself is only [`TYPES`] (which ids are blur types, in
//! the dropdown's order) and [`SET_TYPE`] (the switch between them), which keeps each type's own
//! settings in the stage under [`MEMORY`], so switching back finds them again.
//!
//! The fixed old blurs and Radial Blur's Spin method are not types: [`adopt`] turns them into
//! Gaussian and Spin when a file opens.

use photocraft_doc::{Document, Layer, LayerContent, LayerId, SmartFilter};
use serde_json::{Map, Value, json};

use crate::commands::{CommandSpec, layer_param};
use crate::{EngineError, Result, Session};

/// One type of the Blur effect.
pub struct BlurType {
    /// Stable key (stored in [`MEMORY`], passed to [`SET_TYPE`]).
    pub key: &'static str,
    /// The name in the dropdown ("Motion"); a Layers row shows "Motion Blur".
    pub label: &'static str,
    /// The filter command the type runs.
    pub command: &'static str,
    /// Its group in the dropdown (a line between groups): 0 Soft, 1 Motion, 2 Camera.
    pub group: u8,
    /// Params the type always sets (Zoom is Radial Blur's zoom method).
    pub fixed: &'static [(&'static str, &'static str)],
}

const fn t(key: &'static str, label: &'static str, command: &'static str, group: u8) -> BlurType {
    BlurType { key, label, command, group, fixed: &[] }
}

/// The Blur types in dropdown order (Magnus, 2026-12-17): Soft, Motion, Camera.
pub const TYPES: &[BlurType] = &[
    t("gaussian", "Gaussian", GAUSSIAN, 0),
    t("box", "Box", "filter.blur.boxBlur", 0),
    t("surface", "Surface", "filter.blur.surfaceBlur", 0),
    t("smart", "Smart", "filter.blur.smartBlur", 0),
    t("average", "Average", "filter.blur.average", 0),
    t("motion", "Motion", "filter.blur.motionBlur", 1),
    t("path", "Path", "filter.blurGallery.pathBlur", 1),
    t("spin", "Spin", SPIN, 1),
    BlurType { key: "zoom", label: "Zoom", command: RADIAL, group: 1, fixed: &[("method", "zoom")] },
    t("lens", "Lens", "filter.blur.lensBlur", 2),
    t("shape", "Shape", "filter.blur.shapeBlur", 2),
    t("field", "Field", "filter.blurGallery.fieldBlur", 2),
    t("iris", "Iris", "filter.blurGallery.irisBlur", 2),
    t("tiltShift", "Tilt-Shift", "filter.blurGallery.tiltShift", 2),
    t("progressive", "Progressive", crate::hr_looks_cmds::PROGRESSIVE, 2),
];

/// The type a new Blur starts as, and the id the Effects menu's one "Blur" row runs.
pub const GAUSSIAN: &str = "filter.blur.gaussianBlur";
const RADIAL: &str = "filter.blur.radialBlur";
const SPIN: &str = "filter.blurGallery.spinBlur";

/// Stage param holding the settings of the types it was before: `{type key: params}`.
pub const MEMORY: &str = "__hrBlurTypes";

/// `layer.liveEffects.setBlurType`: switch a Blur stage to another type.
pub const SET_TYPE: &str = "layer.liveEffects.setBlurType";

/// The Blur type of a stage running `command`.
pub fn type_of(command: &str) -> Option<&'static BlurType> {
    TYPES.iter().find(|t| t.command == command)
}

/// The Blur type with `key`.
pub fn by_key(key: &str) -> Option<&'static BlurType> {
    TYPES.iter().find(|t| t.key == key)
}

/// Whether `command` is a Blur type.
pub fn is_blur(command: &str) -> bool {
    type_of(command).is_some()
}

/// Stage params that belong to the stage, not to a type: its id, mask channel, target and the
/// fork's other marks (`__hr…`, except the per-type memory itself).
fn stage_key(k: &str) -> bool {
    k == "target" || (k.starts_with("__") && k != MEMORY)
}

/// `f` switched to type `to`: the current type's settings go into [`MEMORY`], `to`'s come back
/// from it (or are `defaults` the first time), and the stage's own keys stay.
fn switch(f: &mut SmartFilter, to: &BlurType, defaults: Option<&Map<String, Value>>) -> Result<()> {
    let from = type_of(&f.command).ok_or_else(|| EngineError::Other("this effect is not a Blur".into()))?;
    if from.key == to.key {
        return Ok(());
    }
    let old = f.params.as_object().cloned().unwrap_or_default();
    let mut memory = old.get(MEMORY).and_then(Value::as_object).cloned().unwrap_or_default();
    let settings: Map<String, Value> = old.iter().filter(|(k, _)| !stage_key(k) && k.as_str() != MEMORY).map(|(k, v)| (k.clone(), v.clone())).collect();
    memory.insert(from.key.into(), Value::Object(settings));
    let mut params: Map<String, Value> = match memory.remove(to.key) {
        Some(Value::Object(saved)) => saved,
        _ => defaults.map(|d| d.iter().filter(|(k, _)| !stage_key(k)).map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default(),
    };
    for (k, v) in to.fixed {
        params.insert((*k).into(), json!(v));
    }
    params.extend(old.into_iter().filter(|(k, _)| stage_key(k)));
    params.insert(MEMORY.into(), Value::Object(memory));
    f.command = to.command.into();
    f.params = Value::Object(params);
    Ok(())
}

fn set_type_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let bad = |msg: &str| EngineError::BadParams { cmd: SET_TYPE.into(), msg: msg.into() };
    let id = layer_param(s, p)?;
    let index = p.get("index").and_then(Value::as_u64).map(|i| i as usize).ok_or_else(|| bad("pass `index`"))?;
    let key = p.get("type").and_then(Value::as_str).ok_or_else(|| bad("pass `type`"))?;
    let to = by_key(key).ok_or_else(|| bad("unknown Blur type"))?;
    let defaults = p.get("params").and_then(Value::as_object).cloned();
    // Cancel in the settings window: the stage exactly as it was, type and all.
    let exact = p.get("exact").and_then(Value::as_bool).unwrap_or(false);
    let mut stack = {
        let l = s.active().and_then(|d| d.doc.layer(id)).ok_or(EngineError::NoLayer(id))?;
        l.filter_stack().ok_or_else(|| bad("the layer has no effects"))?.clone()
    };
    let f = stack.smart_filters.get_mut(index).ok_or_else(|| bad("no effect at this index"))?;
    if exact {
        type_of(&f.command).ok_or_else(|| bad("this effect is not a Blur"))?;
        f.command = to.command.into();
        f.params = Value::Object(defaults.unwrap_or_default());
    } else {
        switch(f, to, defaults.as_ref())?;
    }
    crate::smart_cmds::hr_replace_stack(s, p, "Blur Type", stack)?;
    Ok(json!({"layer": id.0, "index": index, "type": to.key}))
}

fn has_blur(s: &Session) -> std::result::Result<(), String> {
    let l = s.active().and_then(|d| d.active_layer.and_then(|id| d.doc.layer(id))).ok_or("no active layer")?;
    let any = l.filter_stack().is_some_and(|sm| sm.smart_filters.iter().any(|f| is_blur(&f.command)));
    if any { Ok(()) } else { Err("the layer has no Blur effect".into()) }
}

pub(crate) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: SET_TYPE,
        label: "Blur Type",
        menu: &[],
        shortcut: None,
        params: r#"{"layer":id?,"index":u32,"type":"gaussian|box|surface|smart|average|motion|path|spin|zoom|lens|shape|field|iris|tiltShift|progressive","params":{…}? (the type's settings the first time it is picked; later it gets back its own),"exact":bool=false (params replace the stage's, for undoing a switch)}"#,
        enabled: has_blur,
        run: set_type_cmd,
        journal: true,
    }]
}

/// Turn old blur stages into Blur types: Blur and Blur More are a small Gaussian Blur, Radial
/// Blur's Spin method is the Spin type (one turn over the whole picture, as Radial Blur spun it).
fn convert(f: &mut SmartFilter) -> bool {
    let keep = |p: &Value| -> Map<String, Value> {
        p.as_object().map(|o| o.iter().filter(|(k, _)| stage_key(k)).map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default()
    };
    let num = |k: &str, d: f64| f.params.get(k).and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(d);
    let (command, mut params) = match f.command.as_str() {
        "filter.blur.blur" => (GAUSSIAN, json!({"radius": 0.6})),
        "filter.blur.blurMore" => (GAUSSIAN, json!({"radius": 1.0})),
        RADIAL if f.params.get("method").and_then(Value::as_str) != Some("zoom") => (
            SPIN,
            json!({"blurAngle": num("amount", 10.0).clamp(0.0, 360.0), "centerX": num("centerX", 0.5), "centerY": num("centerY", 0.5), "radiusX": 1.0, "radiusY": 1.0, "angle": 0.0}),
        ),
        _ => return false,
    };
    if let Some(o) = params.as_object_mut() {
        o.extend(keep(&f.params));
    }
    f.command = command.into();
    f.params = params;
    true
}

/// Old blur stages of an opened document become Blur types (live stacks re-render right after,
/// in `refresh_live`; a smart object's own filters re-render here).
pub fn adopt(doc: &mut Document) {
    fn walk(layers: &mut [Layer], smart: &mut Vec<LayerId>) {
        for l in layers {
            if let Some(ch) = l.children_mut() {
                walk(ch, smart);
            }
            let is_smart = matches!(l.content, LayerContent::Smart(_));
            let Some(sm) = l.filter_stack_mut() else { continue };
            let mut changed = false;
            for f in &mut sm.smart_filters {
                changed |= convert(f);
            }
            if changed && is_smart {
                smart.push(l.id);
            }
        }
    }
    let mut smart = Vec::new();
    walk(&mut doc.layers, &mut smart);
    for id in smart {
        let _ = crate::smart_cmds::refresh(doc, id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stage(command: &str, params: Value) -> SmartFilter {
        SmartFilter { command: command.into(), params, blend: photocraft_color::BlendMode::Normal, opacity: 1.0, visible: true }
    }

    #[test]
    fn each_type_gets_its_own_settings_back() {
        let mut f = stage(GAUSSIAN, json!({"radius": 7.0, "__hrId": 3}));
        let motion = by_key("motion").unwrap();
        switch(&mut f, motion, Some(&json!({"distance": 40.0}).as_object().unwrap().clone())).unwrap();
        assert_eq!(f.command, motion.command);
        assert_eq!(f.params.get("distance"), Some(&json!(40.0)));
        assert!(f.params.get("radius").is_none(), "Gaussian's radius is not Motion's");
        assert_eq!(f.params.get("__hrId"), Some(&json!(3)), "the stage keeps its id (and so its mask)");
        f.params.as_object_mut().unwrap().insert("distance".into(), json!(55.0));
        switch(&mut f, by_key("gaussian").unwrap(), None).unwrap();
        assert_eq!(f.params.get("radius"), Some(&json!(7.0)));
        switch(&mut f, motion, None).unwrap();
        assert_eq!(f.params.get("distance"), Some(&json!(55.0)), "Motion's edit was kept");
    }

    #[test]
    fn zoom_is_radial_blur_zooming_and_old_spins_become_spin() {
        let mut f = stage(GAUSSIAN, json!({}));
        switch(&mut f, by_key("zoom").unwrap(), None).unwrap();
        assert_eq!(f.params.get("method"), Some(&json!("zoom")));
        let mut spin = stage(RADIAL, json!({"amount": 30.0, "method": "spin", "__hrId": 9}));
        assert!(convert(&mut spin));
        assert_eq!(type_of(&spin.command).map(|t| t.key), Some("spin"));
        assert_eq!(spin.params.get("__hrId"), Some(&json!(9)));
        assert!(!convert(&mut f), "a zoom stays as it is");
    }
}
