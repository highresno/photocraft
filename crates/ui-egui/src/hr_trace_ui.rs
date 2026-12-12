//! fork(image-trace): the Image Trace and Simplify dialogs' own rules (UPSTREAM.md › Image Trace, Simplify and
//! Smooth). The dialogs themselves are the generated command dialogs with live canvas preview
//! (`filter_dialog`); this picks the fields a trace preset sets, switches the preset to Custom when
//! a field is changed by hand, hides the fields the chosen mode doesn't use, and opens Simplify at
//! Auto-Simplify's level for the selection.

use photocraft_engine::cmd::hr_trace_cmds::{CUSTOM, auto_simplify_level, preset_fields};
use serde_json::{Map, Value, json};

use crate::PhotocraftApp;

const TRACE: &str = "image.trace";
const SIMPLIFY: &str = "vector.simplify";
const LAST: &str = "__hrPreset";
const VALUES: &str = "__hrPresetValues";

/// Defaults when a dialog opens.
pub(crate) fn defaults(app: &PhotocraftApp, command: &str, f: &mut Map<String, Value>) {
    if command == SIMPLIFY {
        f.insert("level".into(), json!(auto_simplify_level(&app.session)));
    }
    if command == TRACE {
        let preset = f.get("preset").and_then(Value::as_str).unwrap_or("Default").to_string();
        if let Some(values) = preset_fields(&preset) {
            f.insert(VALUES.into(), Value::Object(values));
        }
        f.insert(LAST.into(), json!(preset));
    }
}

fn same(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => (x - y).abs() < 1e-3,
        _ => a == b,
    }
}

/// A newly picked preset fills the fields; a field changed by hand makes the preset Custom.
pub(crate) fn sync_preset(command: &str, f: &mut Map<String, Value>) {
    if command != TRACE {
        return;
    }
    let cur = f.get("preset").and_then(Value::as_str).unwrap_or("Default").to_string();
    let last = f.get(LAST).and_then(Value::as_str).unwrap_or_default().to_string();
    if cur != last {
        if let Some(values) = preset_fields(&cur) {
            for (k, v) in &values {
                f.insert(k.clone(), v.clone());
            }
            f.insert(VALUES.into(), Value::Object(values));
        } else {
            f.remove(VALUES);
        }
        f.insert(LAST.into(), json!(cur));
        return;
    }
    if cur == CUSTOM {
        return;
    }
    let changed = f.get(VALUES).and_then(Value::as_object).is_some_and(|values| values.iter().any(|(k, v)| f.get(k).is_some_and(|now| !same(now, v))));
    if changed {
        f.insert("preset".into(), json!(CUSTOM));
        f.insert(LAST.into(), json!(CUSTOM));
        f.remove(VALUES);
    }
}

/// Whether the trace dialog leaves out field `key` for the chosen mode and options.
pub(crate) fn hidden(command: &str, key: &str, f: &Map<String, Value>) -> bool {
    if command != TRACE {
        return false;
    }
    let mode = f.get("mode").and_then(Value::as_str).unwrap_or("Black and White");
    let on = |k: &str| f.get(k).and_then(Value::as_bool).unwrap_or(false);
    match key {
        "threshold" => mode != "Black and White",
        "palette" => mode != "Color",
        "colors" => mode == "Black and White",
        "method" => mode == "Flat Logo",
        "strokeWidth" => !on("strokes"),
        "ignoreWhite" => mode != "Black and White",
        "gradients" => mode == "Black and White" || mode == "Flat Logo",
        _ => false,
    }
}
