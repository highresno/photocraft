//! fork(pixel-effects): the Light Leak, Bokeh and Dust forms (UPSTREAM.md › Light Leak, Bokeh and Dust;
//! docs/fork/pixel-effects.md): which fields show, and what a new seed does. Presets fill the
//! fields through the shared preset rule (`hr_trace_ui::sync_preset`); the on-image handles are
//! `hr_light_handles`.

use photocraft_engine::hr_light_cmds::{BOKEH, DUST, LIGHT_LEAK, leak_fields};
use serde_json::{Map, Value, json};

/// The seed the leaks were last placed from.
const LAST_SEED: &str = "__hrLeakSeed";

fn num(f: &Map<String, Value>, key: &str, d: f64) -> f64 {
    f.get(key).and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(d)
}

/// A field's trailing leak number (`size3` → 3).
fn leak_of(key: &str) -> Option<usize> {
    let base = key.trim_end_matches(|c: char| c.is_ascii_digit());
    matches!(base, "type" | "size" | "angle" | "x" | "y").then(|| key[base.len()..].parse().ok()).flatten()
}

/// Whether the form leaves `key` out: a leak's place (its handle sets it) and the leaks past
/// Leaks; the Prism values with Prism off; Threshold unless the marks come from Bright Areas; the
/// area's centre (its handle sets it).
pub(crate) fn hidden(command: &str, key: &str, f: &Map<String, Value>) -> bool {
    match command {
        LIGHT_LEAK => {
            if let Some(n) = leak_of(key) {
                return key.starts_with('x') || key.starts_with('y') || n as f64 > num(f, "leaks", 3.0).round();
            }
            matches!(key, "prismStrength" | "prismWidth" | "prismAngle") && f.get("prism").and_then(Value::as_bool) == Some(false)
        }
        BOKEH | DUST => match key {
            "threshold" => f.get("source").and_then(Value::as_str) != Some("brightAreas"),
            "centerX" | "centerY" => true,
            _ => false,
        },
        _ => false,
    }
}

/// A new seed (the Random button) places all five leaks anew.
pub(crate) fn sync(command: &str, f: &mut Map<String, Value>) {
    if command != LIGHT_LEAK {
        return;
    }
    let seed = num(f, "seed", 0.0).clamp(0.0, f64::from(u32::MAX)) as u32;
    match f.get(LAST_SEED).and_then(Value::as_u64) {
        Some(last) if last == u64::from(seed) => {}
        // The form just opened: the leaks are where the effect has them.
        None => {
            f.insert(LAST_SEED.into(), json!(seed));
        }
        Some(_) => {
            f.extend(leak_fields(seed));
            f.insert(LAST_SEED.into(), json!(seed));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_seed_moves_the_leaks_and_opening_the_form_does_not() {
        let mut f = Map::new();
        f.insert("seed".into(), json!(4));
        f.insert("x1".into(), json!(0.123));
        sync(LIGHT_LEAK, &mut f);
        assert_eq!(f["x1"], json!(0.123));
        f.insert("seed".into(), json!(9));
        sync(LIGHT_LEAK, &mut f);
        assert_ne!(f["x1"], json!(0.123));
    }

    #[test]
    fn only_the_leaks_in_use_show() {
        let mut f = Map::new();
        f.insert("leaks".into(), json!(2));
        assert!(!hidden(LIGHT_LEAK, "size2", &f));
        assert!(hidden(LIGHT_LEAK, "size3", &f));
        assert!(hidden(LIGHT_LEAK, "x1", &f));
        assert!(!hidden(LIGHT_LEAK, "softness", &f));
    }
}
