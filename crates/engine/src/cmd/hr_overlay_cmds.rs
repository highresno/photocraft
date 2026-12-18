//! fork(guides-fields-text): Grid's overlays (UPSTREAM.md › Grid overlays): composition guides, divided
//! grid, aspect-ratio frame, safe zones, social zones and a template image, saved per document.
//!
//! Overlays are a view aid: these commands change the document's `hr_overlays` without a history
//! step and without making it unsaved (Magnus 2026-12-18), and undo keeps them
//! (`session::history::carry_overlays`). The Grid popout in Properties drives them; each guide and
//! safe zone is also its own toggle, so Search finds it.

use std::sync::Arc;

use photocraft_doc::hr_overlays::{OverlayImage, Overlays, Social};
use serde_json::{Map, Value, json};

use crate::commands::CommandSpec;
use crate::{EngineError, Result, Session};

fn bad(cmd: &str, msg: impl Into<String>) -> EngineError {
    EngineError::BadParams { cmd: cmd.into(), msg: msg.into() }
}

fn has_doc(s: &Session) -> std::result::Result<(), String> {
    s.active().map(|_| ()).ok_or_else(|| "no document open".into())
}

/// The overlays as JSON (the image as its name and opacity, never its bytes).
pub fn to_json(o: &Overlays) -> Value {
    let mut v = serde_json::to_value(o).unwrap_or(Value::Null);
    if let (Some(obj), Some(img)) = (v.as_object_mut(), &o.image) {
        obj.insert("image".into(), json!({"name": img.name, "opacity": img.opacity, "bytes": img.bytes.len()}));
    }
    v
}

/// Replace the active document's overlays (sanitised) outside history, keeping it clean.
fn store(s: &mut Session, o: Overlays) -> Result<Value> {
    let st = s.active_mut().ok_or(EngineError::NoDocument)?;
    let o = o.sanitized();
    if st.doc.hr_overlays != o {
        Arc::make_mut(&mut st.doc).hr_overlays = o;
        st.view_revision += 1;
    }
    Ok(to_json(&st.doc.hr_overlays))
}

fn current(s: &Session) -> Result<Overlays> {
    Ok(s.active().ok_or(EngineError::NoDocument)?.doc.hr_overlays.clone())
}

/// `view.overlays.set`: merge the given fields into the overlays (the popout's edits). `image`
/// may only be `null` (remove it); `imageOpacity` sets its opacity.
fn set(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "view.overlays.set";
    let patch = p.as_object().ok_or_else(|| bad(ID, "expected an object"))?;
    let cur = current(s)?;
    let image = cur.image.clone();
    let mut v = serde_json::to_value(&cur).map_err(|e| EngineError::Other(e.to_string()))?;
    let obj = v.as_object_mut().ok_or_else(|| EngineError::Other("overlays are not an object".into()))?;
    let mut keep_image = true;
    for (k, val) in patch {
        match k.as_str() {
            "image" if val.is_null() => keep_image = false,
            "image" => return Err(bad(ID, "`image` can only be null here; use view.overlays.image to set one")),
            "imageOpacity" => {}
            _ if obj.contains_key(k) => {
                obj.insert(k.clone(), val.clone());
            }
            _ => return Err(bad(ID, format!("unknown field `{k}`"))),
        }
    }
    obj.remove("image");
    let mut o: Overlays = serde_json::from_value(v).map_err(|e| bad(ID, e.to_string()))?;
    o.image = if keep_image { image } else { None };
    if let (Some(img), Some(op)) = (&mut o.image, patch.get("imageOpacity")) {
        img.opacity = op.as_f64().ok_or_else(|| bad(ID, "`imageOpacity` must be a number"))? as f32;
    }
    store(s, o)
}

fn get(s: &mut Session, _p: &Value) -> Result<Value> {
    Ok(to_json(&current(s)?))
}

/// The optional `on` of a toggle: `None` flips it.
fn on_param(id: &str, p: &Value) -> Result<Option<bool>> {
    match p.get("on") {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_bool().map(Some).ok_or_else(|| bad(id, "`on` must be true or false")),
    }
}

/// One composition guide on or off (the ids are the Crop tool's overlay ids).
fn toggle_pick(s: &mut Session, p: &Value, id: &str, pick: &str) -> Result<Value> {
    let on = on_param(id, p)?;
    let mut o = current(s)?;
    o.set_pick(pick, on);
    store(s, o)
}

/// A safe zone on or off.
fn toggle_safe(s: &mut Session, p: &Value, id: &str, title: bool) -> Result<Value> {
    let on = on_param(id, p)?;
    let mut o = current(s)?;
    let flag = if title { &mut o.title_safe } else { &mut o.action_safe };
    *flag = on.unwrap_or(!*flag);
    store(s, o)
}

macro_rules! pick_cmd {
    ($f:ident, $id:literal, $pick:literal) => {
        fn $f(s: &mut Session, p: &Value) -> Result<Value> {
            toggle_pick(s, p, $id, $pick)
        }
    };
}
pick_cmd!(thirds, "view.overlay.thirds", "thirds");
pick_cmd!(center, "view.overlay.center", "center");
pick_cmd!(center_diagonal, "view.overlay.centerDiagonal", "centerDiagonal");
pick_cmd!(diagonal, "view.overlay.diagonal", "diagonal");
pick_cmd!(triangle, "view.overlay.triangle", "triangle");
pick_cmd!(golden_ratio, "view.overlay.goldenRatio", "goldenRatio");
pick_cmd!(golden_spiral, "view.overlay.goldenSpiral", "goldenSpiral");

fn action_safe(s: &mut Session, p: &Value) -> Result<Value> {
    toggle_safe(s, p, "view.overlay.actionSafe", false)
}
fn title_safe(s: &mut Session, p: &Value) -> Result<Value> {
    toggle_safe(s, p, "view.overlay.titleSafe", true)
}

/// `view.overlays.frame`: `{"ratio": [w, h]}` or `"16:9"`, or null for none.
fn frame(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "view.overlays.frame";
    let ratio = match p.get("ratio") {
        None | Some(Value::Null) => None,
        Some(Value::String(t)) => {
            let (a, b) = t.split_once(':').ok_or_else(|| bad(ID, "`ratio` text must look like 16:9"))?;
            let num = |x: &str| x.trim().parse::<f32>().map_err(|_| bad(ID, format!("`{x}` is not a number")));
            Some([num(a)?, num(b)?])
        }
        Some(Value::Array(a)) if a.len() == 2 => {
            let num = |v: &Value| v.as_f64().map(|f| f as f32).ok_or_else(|| bad(ID, "`ratio` must be two numbers"));
            Some([num(&a[0])?, num(&a[1])?])
        }
        Some(_) => return Err(bad(ID, "`ratio` must be [w, h], \"w:h\" or null")),
    };
    if let Some([w, h]) = ratio
        && !(w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 && w / h > 0.05 && w / h < 20.0)
    {
        return Err(bad(ID, "the ratio must be two positive numbers, at most 20:1"));
    }
    let mut o = current(s)?;
    o.frame = ratio;
    store(s, o)
}

/// `view.overlays.social`: `{"platform": "tikTok" | "reels" | "shorts" | null}`; picking one sets
/// its approximate margins.
fn social(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "view.overlays.social";
    let platform: Option<Social> = match p.get("platform") {
        None | Some(Value::Null) => None,
        Some(v) => Some(serde_json::from_value(v.clone()).map_err(|_| bad(ID, "`platform` must be tikTok, reels, shorts or null"))?),
    };
    let mut o = current(s)?;
    if o.social != platform {
        o.social_margins = platform.map_or([0.0; 4], Social::margins);
    }
    o.social = platform;
    store(s, o)
}

#[cfg(not(target_arch = "wasm32"))]
fn read(path: &str) -> Result<Vec<u8>> {
    let len = std::fs::metadata(path).map_err(|e| EngineError::Other(format!("{path}: {e}")))?.len();
    if len > photocraft_doc::hr_overlays::MAX_IMAGE_BYTES as u64 {
        return Err(EngineError::Other(format!("{path} is larger than {} MB", photocraft_doc::hr_overlays::MAX_IMAGE_BYTES >> 20)));
    }
    std::fs::read(path).map_err(|e| EngineError::Other(format!("{path}: {e}")))
}
#[cfg(target_arch = "wasm32")]
fn read(path: &str) -> Result<Vec<u8>> {
    Err(EngineError::Other(format!("cannot read {path}: no file system on the web")))
}

/// `view.overlays.image`: `{"path": "…png"}` lays that image over the frame, `{"path": null}`
/// removes it. The file is checked to decode and kept inside the document.
fn image(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "view.overlays.image";
    let mut o = current(s)?;
    match p.get("path") {
        None | Some(Value::Null) => o.image = None,
        Some(Value::String(path)) => {
            let bytes = read(path)?;
            let img = photocraft_codecs::decode(&bytes).map_err(|e| EngineError::Other(format!("{path}: {e}")))?;
            if img.width() == 0 || img.height() == 0 || img.width() > 8192 || img.height() > 8192 {
                return Err(bad(ID, "the image must be at most 8192 pixels on each side"));
            }
            let name = std::path::Path::new(path).file_name().map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned());
            let opacity = o.image.as_ref().map_or(OverlayImage::default().opacity, |i| i.opacity);
            o.image = Some(OverlayImage { name, opacity, bytes: Arc::new(bytes) });
        }
        Some(_) => return Err(bad(ID, "`path` must be a file path or null")),
    }
    store(s, o)
}

/// Overlays a New Document preset starts with: `{"overlays": {…}}` as `view.overlays.set` takes.
/// Applied right after `file.new` by the New Document dialog and Home.
fn preset(s: &mut Session, p: &Value) -> Result<Value> {
    let fields = p.get("overlays").cloned().unwrap_or_else(|| Value::Object(Map::new()));
    set(s, &fields)
}

const TOGGLE_PARAMS: &str = r#"{"on":bool?} (no on: toggle). A view aid saved with the document; no history step."#;

macro_rules! spec {
    ($id:literal, $label:literal, $params:expr, $run:expr) => {
        CommandSpec { id: $id, label: $label, menu: &[], shortcut: None, params: $params, enabled: has_doc, run: $run, journal: true }
    };
}

pub fn specs() -> Vec<CommandSpec> {
    let mut get_spec = spec!("view.overlays.get", "Grid Overlays", "{} → the active document's overlays", get);
    get_spec.journal = false;
    vec![
        spec!(
            "view.overlays.set",
            "Set Grid Overlays",
            r#"{grid?: "spacing"|"divided"|"off", columns?, rows?, composition?: [{id, orient}], frame?: [w,h]|null, dim?: 0-0.95, actionSafe?, titleSafe?, safeStandard?: "classic"|"ebu"|"custom", safeCustom?: [action%, title%], social?: "tikTok"|"reels"|"shorts"|null, socialMargins?: [top,right,bottom,left]%, compositionColor?/safeColor?/frameColor?: [r,g,b], opacity?: 0.1-1, dashed?, image?: null, imageOpacity?}"#,
            set
        ),
        get_spec,
        spec!("view.overlays.preset", "Grid Overlays of a Preset", r#"{"overlays": {…as view.overlays.set}}"#, preset),
        spec!("view.overlay.thirds", "Rule of Thirds Overlay", TOGGLE_PARAMS, thirds),
        spec!("view.overlay.center", "Center Cross Overlay", TOGGLE_PARAMS, center),
        spec!("view.overlay.centerDiagonal", "Corner Diagonals Overlay", TOGGLE_PARAMS, center_diagonal),
        spec!("view.overlay.diagonal", "Diagonal Overlay", TOGGLE_PARAMS, diagonal),
        spec!("view.overlay.triangle", "Golden Triangle Overlay", TOGGLE_PARAMS, triangle),
        spec!("view.overlay.goldenRatio", "Golden Ratio Overlay", TOGGLE_PARAMS, golden_ratio),
        spec!("view.overlay.goldenSpiral", "Golden Spiral Overlay", TOGGLE_PARAMS, golden_spiral),
        spec!("view.overlay.actionSafe", "Action Safe Zone", TOGGLE_PARAMS, action_safe),
        spec!("view.overlay.titleSafe", "Title Safe Zone", TOGGLE_PARAMS, title_safe),
        spec!("view.overlays.frame", "Aspect Ratio Frame", r#"{"ratio": [w,h] | "16:9" | null}"#, frame),
        spec!("view.overlays.social", "Social Media Safe Zone", r#"{"platform": "tikTok"|"reels"|"shorts"|null}"#, social),
        spec!("view.overlays.image", "Overlay Image", r#"{"path": "file.png" | null}"#, image),
    ]
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    fn session() -> Session {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 64, "height": 36})).unwrap();
        s
    }

    #[test]
    fn overlays_stay_through_undo_and_keep_the_document_clean() {
        let mut s = session();
        s.execute("layer.new.layer", json!({})).unwrap();
        let clean_before = s.active().unwrap().is_dirty();
        s.execute("view.overlay.thirds", json!({})).unwrap();
        s.execute("view.overlays.frame", json!({"ratio": "9:16"})).unwrap();
        assert_eq!(s.active().unwrap().is_dirty(), clean_before);
        s.undo();
        let o = &s.active().unwrap().doc.hr_overlays;
        assert!(o.pick("thirds").is_some() && o.frame.is_some(), "undo must not take the overlays back");
    }

    #[test]
    fn bad_params_are_errors_not_panics() {
        let mut s = session();
        for (id, p) in [
            ("view.overlays.set", json!({"columns": "many"})),
            ("view.overlays.set", json!({"nope": 1})),
            ("view.overlays.set", json!({"image": "x"})),
            ("view.overlays.frame", json!({"ratio": "0:0"})),
            ("view.overlays.frame", json!({"ratio": [1]})),
            ("view.overlays.social", json!({"platform": "myspace"})),
            ("view.overlay.thirds", json!({"on": 3})),
            ("view.overlays.image", json!({"path": "/no/such/file.png"})),
        ] {
            assert!(s.execute(id, p).is_err(), "{id} took bad params");
        }
    }

    #[test]
    fn hostile_numbers_are_clamped() {
        let mut s = session();
        s.execute("view.overlays.set", json!({"columns": 255, "dim": 4.0, "opacity": -1})).unwrap();
        let o = &s.active().unwrap().doc.hr_overlays;
        assert!(o.columns <= photocraft_doc::hr_overlays::DIVISIONS[1] && o.dim < 1.0 && o.opacity > 0.0);
    }
}
