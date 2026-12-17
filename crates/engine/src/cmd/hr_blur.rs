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
    /// Params the type always sets, never shown: Zoom is Radial Blur's zoom method; Zoom and Smart
    /// always render at their best quality (a live effect previews fast anyway; Magnus 2026-12-17).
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
    BlurType { key: "smart", label: "Smart", command: "filter.blur.smartBlur", group: 0, fixed: &[("quality", "high")] },
    t("average", "Average", "filter.blur.average", 0),
    t("motion", "Motion", "filter.blur.motionBlur", 1),
    t("path", "Path", "filter.blurGallery.pathBlur", 1),
    t("spin", "Spin", SPIN, 1),
    BlurType { key: "zoom", label: "Zoom", command: RADIAL, group: 1, fixed: &[("method", "zoom"), ("quality", "best")] },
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
    let from = type_of(&f.command).ok_or_else(|| bad("this effect is not a Blur"))?;
    let stage = f.params.get(crate::fx_layer_cmds::STAGE_ID).and_then(Value::as_u64);
    if exact {
        let old = f.params.as_object().cloned().unwrap_or_default();
        let mut params = defaults.unwrap_or_default();
        if from.key != to.key {
            // As a switch would: the type left keeps its settings, the one back gets its keys.
            let saved = old.get(MEMORY).and_then(|m| m.get(to.key)).and_then(|t| t.get(KEYS)).cloned();
            let settings: Map<String, Value> = old.iter().filter(|(k, _)| !stage_key(k) && k.as_str() != MEMORY).map(|(k, v)| (k.clone(), v.clone())).collect();
            let memory = params.entry(MEMORY).or_insert_with(|| json!({}));
            if let Some(m) = memory.as_object_mut() {
                m.entry(from.key).or_insert(Value::Object(settings));
            }
            if let Some(keys) = saved {
                params.insert(KEYS.into(), keys);
            }
        }
        f.command = to.command.into();
        f.params = Value::Object(params);
    } else {
        switch(f, to, defaults.as_ref())?;
    }
    let moved = from.key != to.key;
    crate::smart_cmds::hr_replace_stack(s, p, "Blur Type", stack, move |doc| {
        if moved && let Some(stage) = stage {
            move_keys(doc, id, index, stage, from.key);
        }
    })?;
    Ok(json!({"layer": id.0, "index": index, "type": to.key}))
}

/// Where a type's keyframes wait while the effect is another type: `{"slot", "keys"}` per value,
/// in the type's entry in [`MEMORY`] (and, for one step, in the stage's params as it comes back).
const KEYS: &str = "__hrBlurKeys";

/// After a switch from type `from`: the stage's keyframes go to `from`'s memory, and the keys the
/// type switched to had come back from it. Keys follow their type, so a Gaussian's animated
/// radius never drives a Box's.
fn move_keys(doc: &mut Document, layer: LayerId, index: usize, stage: u64, from: &str) {
    use photocraft_doc::hr_anim::{HrProp, HrTrack};
    use photocraft_doc::hr_anim_params::is_param_slot;
    let ours = |t: &HrTrack| t.layer == layer && matches!(t.prop, HrProp::Fx { stage: s, slot } if s == stage && is_param_slot(slot));
    let mut taken = Vec::new();
    if let Some(tl) = doc.timeline.as_mut() {
        let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut tl.hr_tracks).into_iter().partition(|t| ours(t));
        tl.hr_tracks = rest;
        taken = mine;
    }
    let Some(f) = doc.layer_mut(layer).and_then(|l| l.filter_stack_mut()).and_then(|sm| sm.smart_filters.get_mut(index)) else { return };
    let Some(params) = f.params.as_object_mut() else { return };
    let back = params.remove(KEYS);
    if !taken.is_empty() {
        let saved: Vec<Value> = taken
            .iter()
            .filter_map(|t| match t.prop {
                HrProp::Fx { slot, .. } => Some(json!({"slot": slot, "keys": serde_json::to_value(&t.keys).ok()?})),
                _ => None,
            })
            .collect();
        if let Some(entry) = params.get_mut(MEMORY).and_then(|m| m.get_mut(from)).and_then(Value::as_object_mut) {
            entry.insert(KEYS.into(), Value::Array(saved));
        }
    }
    let Some(tl) = doc.timeline.as_mut() else { return };
    for v in back.as_ref().and_then(Value::as_array).into_iter().flatten() {
        let slot = v.get("slot").and_then(Value::as_u64).and_then(|s| u16::try_from(s).ok());
        let keys = v.get("keys").cloned().and_then(|k| serde_json::from_value(k).ok());
        if let (Some(slot), Some(keys)) = (slot, keys) {
            tl.hr_tracks.push(HrTrack { layer, prop: HrProp::Fx { stage, slot }, keys });
        }
    }
    // The keys back show their value at the playhead at once (the render follows this step).
    let frame = tl.current as f64;
    let now: Vec<(HrProp, f64)> = tl.hr_tracks.iter().filter(|t| ours(t)).filter_map(|t| Some((t.prop, t.eval(frame)?))).collect();
    if let Some(l) = doc.layer_mut(layer) {
        for (prop, v) in now {
            prop.write(l, v);
        }
    }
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
        _ => return fix(f),
    };
    if let Some(o) = params.as_object_mut() {
        o.extend(keep(&f.params));
    }
    f.command = command.into();
    f.params = params;
    true
}

/// A Blur stage's fixed params set (old files: Zoom and Smart at a lower quality).
fn fix(f: &mut SmartFilter) -> bool {
    let Some(t) = type_of(&f.command) else { return false };
    let Some(o) = f.params.as_object_mut() else { return false };
    let mut changed = false;
    for (k, v) in t.fixed {
        // Radial Blur's Spin is handled above; only a zooming one is the Zoom type.
        if o.get(*k).and_then(Value::as_str) != Some(*v) {
            o.insert((*k).into(), json!(v));
            changed = true;
        }
    }
    changed
}

/// Old blur stages of an opened document become Blur types (live stacks re-render right after,
/// in `refresh_live`; a smart object's own filters re-render here).
pub fn adopt(doc: &mut Document) {
    adopt_with(doc, convert);
}

/// fork(pixel-effects): every Effects stage of an opened document through `convert` (true = changed); a
/// smart object whose own filters changed re-renders. Shared by every "old effect opens as the new
/// one" step (Blur types; Dither's ASCII as Text Art, `hr_text_art`).
pub(crate) fn adopt_with(doc: &mut Document, convert: fn(&mut SmartFilter) -> bool) {
    fn walk(layers: &mut [Layer], smart: &mut Vec<LayerId>, convert: fn(&mut SmartFilter) -> bool) {
        for l in layers {
            if let Some(ch) = l.children_mut() {
                walk(ch, smart, convert);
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
    walk(&mut doc.layers, &mut smart, convert);
    for id in smart {
        let _ = crate::smart_cmds::refresh(doc, id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_geom::Rect;

    /// A blue square on an opaque grey pixel layer.
    fn square() -> (Session, LayerId) {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 120, "height": 120, "background": "#808080"})).unwrap();
        s.execute("layer.new.layer", json!({})).unwrap();
        let id = s.active().unwrap().active_layer.unwrap();
        s.edit("square", |doc, _| {
            let surf = doc.layer_mut(id).unwrap().surface_mut().unwrap();
            let fmt = surf.format();
            // Opaque, with fine grey stripes: Surface and Smart Blur keep strong edges (and edges
            // against transparency) and smooth only low-contrast detail, as they should.
            let all = Rect::new(0, 0, 120, 120);
            let grey: Vec<f32> = (0..all.width() * all.height())
                .flat_map(|i| photocraft_raster::from_rgba(&fmt, if (i / 2) % 2 == 0 { [0.5, 0.5, 0.5, 1.0] } else { [0.56, 0.56, 0.56, 1.0] }))
                .collect();
            surf.write_region(all, &grey);
            let r = Rect::new(40, 30, 80, 90);
            let px: Vec<f32> = (0..r.width() * r.height()).flat_map(|_| photocraft_raster::from_rgba(&fmt, [0.1, 0.3, 0.8, 1.0])).collect();
            surf.write_region(r, &px);
            Ok(())
        })
        .unwrap();
        (s, id)
    }

    fn picture(s: &Session) -> Vec<[f32; 4]> {
        let b = photocraft_compose::flatten(&s.active().unwrap().doc);
        (0..120).flat_map(|y| (0..120).map(move |x| (x, y))).map(|(x, y)| b.get(x, y)).map(|p| [p[0], p[1], p[2], p[3]]).collect()
    }

    fn changed(a: &[[f32; 4]], b: &[[f32; 4]]) -> usize {
        a.iter().zip(b).filter(|(p, q)| p.iter().zip(q.iter()).any(|(x, y)| (x - y).abs() > 1.0 / 255.0)).count()
    }

    fn first_settings(t: &BlurType) -> Value {
        let mut p: Map<String, Value> = t.fixed.iter().map(|(k, v)| ((*k).to_string(), json!(v))).collect();
        // A visible amount for the types whose default is small.
        match t.key {
            "gaussian" | "box" => p.insert("radius".into(), json!(6)),
            "surface" => p.insert("threshold".into(), json!(200)),
            "smart" => p.insert("threshold".into(), json!(100)),
            _ => None,
        };
        Value::Object(p)
    }

    #[test]
    fn every_type_shows_as_a_live_effect() {
        let mut silent = Vec::new();
        for t in TYPES {
            let (mut s, id) = square();
            let before = picture(&s);
            s.execute(t.command, first_settings(t)).unwrap_or_else(|e| panic!("{}: {e}", t.key));
            let sm = s.active().unwrap().doc.layer(id).unwrap().filter_stack().cloned();
            assert!(sm.is_some_and(|sm| sm.smart_filters.iter().any(|f| f.command == t.command)), "{} is a live effect", t.key);
            if changed(&before, &picture(&s)) == 0 {
                silent.push(t.key);
            }
        }
        assert!(silent.is_empty(), "Blur types that changed nothing: {silent:?}");
    }

    #[test]
    fn switching_type_changes_the_picture_and_back_restores_it() {
        let mut same = Vec::new();
        for t in TYPES.iter().skip(1) {
            let (mut s, id) = square();
            s.execute(GAUSSIAN, json!({"radius": 6})).unwrap();
            let gaussian = picture(&s);
            s.execute(SET_TYPE, json!({"layer": id.0, "index": 0, "type": t.key, "params": first_settings(t)})).unwrap_or_else(|e| panic!("{}: {e}", t.key));
            let f = s.active().unwrap().doc.layer(id).unwrap().filter_stack().unwrap().smart_filters[0].clone();
            assert_eq!(f.command, t.command);
            if changed(&gaussian, &picture(&s)) == 0 {
                same.push(t.key);
            }
            s.execute(SET_TYPE, json!({"layer": id.0, "index": 0, "type": "gaussian"})).unwrap();
            assert_eq!(changed(&gaussian, &picture(&s)), 0, "back to Gaussian from {} looks as before", t.key);
            s.execute("edit.undo", json!({})).unwrap();
            assert_eq!(s.active().unwrap().doc.layer(id).unwrap().filter_stack().unwrap().smart_filters[0].command, t.command, "undo steps back one switch");
        }
        assert!(same.is_empty(), "types that looked like Gaussian 6 px: {same:?}");
    }

    /// Keyframes follow their type: Gaussian's animated radius does not drive Box's, and comes
    /// back with Gaussian (also after undo).
    #[test]
    fn keyframes_stay_with_their_type() {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 32, "height": 32, "background": "white"})).unwrap();
        let l = s.execute("layer.new.layer", json!({})).unwrap()["layer"].as_u64().unwrap();
        s.execute("timeline.create", json!({"duration": 48, "fps": 24.0})).unwrap();
        s.execute(GAUSSIAN, json!({"layer": l, "radius": 3})).unwrap();
        let stage_of = |s: &Session| s.active().unwrap().doc.layer(LayerId(l)).unwrap().filter_stack().unwrap().smart_filters[0].clone();
        let id = stage_of(&s).params["__hrId"].as_u64().unwrap();
        let prop = format!("fx:{id}:{}", photocraft_doc::hr_anim_params::slot_of("/radius"));
        s.execute("anim.setKey", json!({"layer": l, "prop": prop, "frame": 0, "value": 2.0})).unwrap();
        s.execute("anim.setKey", json!({"layer": l, "prop": prop, "frame": 20, "value": 10.0})).unwrap();
        let tracks = |s: &Session| s.active().unwrap().doc.timeline.as_ref().unwrap().hr_tracks.len();
        assert_eq!(tracks(&s), 1);
        s.execute(SET_TYPE, json!({"layer": l, "index": 0, "type": "box", "params": {"radius": 4.0}})).unwrap();
        assert_eq!(tracks(&s), 0, "Box has no keys of its own");
        s.execute("timeline.setFrame", json!({"frame": 10})).unwrap();
        assert_eq!(stage_of(&s).params["radius"].as_f64(), Some(4.0), "Box's radius is not driven by Gaussian's keys");
        s.execute(SET_TYPE, json!({"layer": l, "index": 0, "type": "gaussian"})).unwrap();
        assert_eq!(tracks(&s), 1, "Gaussian's keys come back");
        let mid = stage_of(&s).params["radius"].as_f64().unwrap();
        assert!(mid > 2.0 && mid < 10.0, "they animate again: {mid}");
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(tracks(&s), 0, "undo steps back to Box without them");
    }

    #[test]
    fn old_blurs_open_as_blur_types() {
        let (mut s, id) = square();
        s.execute(RADIAL, json!({"amount": 20, "method": "spin"})).unwrap();
        s.execute("filter.blur.blurMore", json!({})).unwrap();
        let mut doc = (*s.active().unwrap().doc).clone();
        adopt(&mut doc);
        let stages: Vec<String> = doc.layer(id).unwrap().filter_stack().unwrap().smart_filters.iter().map(|f| f.command.clone()).collect();
        assert_eq!(stages, [SPIN.to_string(), GAUSSIAN.to_string()]);
    }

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

    /// Look check, not a gate: writes each type's default look on a test picture as PPMs to
    /// `$HR_BLUR_SHEET` (run with `--ignored`).
    #[test]
    #[ignore]
    fn sheet() {
        let Ok(dir) = std::env::var("HR_BLUR_SHEET") else { return };
        for t in TYPES {
            let (mut s, _) = square();
            let defaults: Value = t.fixed.iter().map(|(k, v)| ((*k).to_string(), json!(v))).collect::<Map<String, Value>>().into();
            s.execute(t.command, defaults).unwrap();
            let b = photocraft_compose::flatten(&s.active().unwrap().doc);
            let mut out = format!("P6 120 120 255\n").into_bytes();
            for y in 0..120 {
                for x in 0..120 {
                    let p = b.get(x, y);
                    out.extend((0..3).map(|c| (p[c].clamp(0.0, 1.0) * 255.0).round() as u8));
                }
            }
            std::fs::write(format!("{dir}/{:02}-{}.ppm", TYPES.iter().position(|o| o.key == t.key).unwrap_or(0), t.key), out).unwrap();
        }
    }
}
