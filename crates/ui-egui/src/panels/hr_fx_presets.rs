//! fork(pixel-effects): an effect's Preset field (UPSTREAM.md › Camera and retro effects). Picking a preset
//! fills the fields it sets; changing one of those fields by hand turns the preset to Custom. One
//! rule for every dialog with presets: Image Trace (`hr_trace_ui`), Light Leak, Bokeh and Dust, and
//! the camera and retro effects.

use photocraft_engine::cmd::hr_fx_presets;
use photocraft_engine::hr_light_cmds;
use serde_json::{Map, Value, json};

/// The preset the fields were last filled from.
const LAST: &str = "__hrPreset";
/// The values that preset set, to notice a change by hand.
const VALUES: &str = "__hrPresetValues";

fn same(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => (x - y).abs() < 1e-3,
        _ => a == b,
    }
}

/// Remember `preset` as the one the fields came from, without filling them (a dialog opening on
/// fields that are already set).
pub(crate) fn remember(f: &mut Map<String, Value>, preset: &str, values: Option<Map<String, Value>>) {
    match values {
        Some(v) => {
            f.insert(VALUES.into(), Value::Object(v));
        }
        None => {
            f.remove(VALUES);
        }
    }
    f.insert(LAST.into(), json!(preset));
}

/// A newly picked preset fills the fields (`lookup` gives its values); a field changed by hand
/// makes the preset `custom`. `default` is the preset when the field is unset.
pub(crate) fn sync_with(f: &mut Map<String, Value>, default: &str, custom: &str, lookup: impl Fn(&str) -> Option<Map<String, Value>>) {
    let cur = f.get("preset").and_then(Value::as_str).unwrap_or(default).to_string();
    let last = f.get(LAST).and_then(Value::as_str).unwrap_or_default().to_string();
    if cur != last {
        let values = lookup(&cur);
        if let Some(values) = &values {
            for (k, v) in values {
                f.insert(k.clone(), v.clone());
            }
        }
        remember(f, &cur, values);
        return;
    }
    if cur == custom {
        return;
    }
    let changed = f.get(VALUES).and_then(Value::as_object).is_some_and(|values| values.iter().any(|(k, v)| f.get(k).is_some_and(|now| !same(now, v))));
    if changed {
        f.insert("preset".into(), json!(custom));
        remember(f, custom, None);
    }
}

/// The presets of the effects whose presets are in the engine: Light Leak, Bokeh and Dust
/// (`hr_light_cmds`) and the camera and retro effects (`hr_fx_presets`). The first time a dialog
/// sees its fields it only remembers the preset (a live effect's form is rebuilt from its params,
/// and a stage made by automation keeps its own values).
pub(crate) fn sync(command: &str, f: &mut Map<String, Value>) {
    // fork(pixel-effects): each Light Leak leak has its own preset (`sync_item`, from `hr_light_ui::sync`).
    if command == hr_light_cmds::LIGHT_LEAK {
        return;
    }
    sync_presets(command, f);
}

/// fork(pixel-effects): the preset rule for one item among several in the fields (a Light Leak
/// leak): its keys are the ones ending in `suffix` (`preset2`, `intensity2` …, and this rule's
/// own state), as if they were the whole form.
pub(crate) fn sync_item(command: &str, f: &mut Map<String, Value>, suffix: &str) {
    let base = |k: &str| k.strip_suffix(suffix).filter(|b| !b.is_empty() && !b.ends_with(|c: char| c.is_ascii_digit())).map(str::to_owned);
    let mut item: Map<String, Value> = f.iter().filter_map(|(k, v)| Some((base(k)?, v.clone()))).collect();
    let before: Vec<String> = item.keys().cloned().collect();
    sync_presets(command, &mut item);
    for k in before.iter().filter(|k| !item.contains_key(*k)) {
        f.remove(&format!("{k}{suffix}"));
    }
    for (k, v) in item {
        f.insert(format!("{k}{suffix}"), v);
    }
}

fn sync_presets(command: &str, f: &mut Map<String, Value>) {
    let light = hr_light_cmds::owns(command);
    if !light && !hr_fx_presets::has_presets(command) {
        return;
    }
    let lookup = |name: &str| if light { hr_light_cmds::preset_fields(command, name) } else { hr_fx_presets::values(command, name) };
    if !f.contains_key(LAST) {
        let cur = f.get("preset").and_then(Value::as_str).unwrap_or("Default").to_string();
        remember(f, &cur, lookup(&cur));
    }
    sync_with(f, "Default", hr_fx_presets::CUSTOM, lookup);
}
