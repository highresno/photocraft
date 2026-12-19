//! fork(pixel-effects): the Light Leak, Bokeh and Dust forms (UPSTREAM.md › Light Leak, Bokeh and Dust;
//! docs/fork/pixel-effects.md): which fields show. Presets fill the fields through the shared
//! preset rule (`hr_fx_presets`); the on-image handles are `hr_light_handles`.
//!
//! Light Leak's leaks are placed by hand (Magnus 2026-12-19): a click on the image adds one, and
//! the form shows the selected leak's own settings (the keys of `LEAK_KEYS` with its number, see
//! `hr_light_cmds`). The leak chips above the fields pick, add and remove leaks too. Which leak
//! is selected is the UI-only `__selected` (0-based), as for Lens Flare's flares.

use photocraft_engine::hr_light_cmds::{BOKEH, DUST, LEAK_KEYS, LIGHT_LEAK, MAX_LIGHT_LEAKS, SHARED_BEFORE};
use serde_json::{Map, Value, json};

/// The selected leak (0-based; UI only).
const SELECTED: &str = "__selected";
/// The shared preset rule's private keys (`hr_fx_presets`), kept per leak with its number.
const PRESET_STATE: [&str; 2] = ["__hrPreset", "__hrPresetValues"];

fn num(f: &Map<String, Value>, key: &str, d: f64) -> f64 {
    f.get(key).and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(d)
}

/// How many leaks there are.
pub(crate) fn count(f: &Map<String, Value>) -> usize {
    num(f, "leaks", 3.0).round().clamp(1.0, MAX_LIGHT_LEAKS as f64) as usize
}

/// The selected leak (0-based); the first when none is.
pub(crate) fn selected(f: &Map<String, Value>) -> usize {
    f.get(SELECTED).and_then(Value::as_u64).map_or(0, |i| i as usize).min(count(f) - 1)
}

pub(crate) fn select(f: &mut Map<String, Value>, i: usize) {
    let i = i.min(count(f) - 1);
    f.insert(SELECTED.into(), json!(i));
}

/// A leak's own key split into its setting and leak number (`size3` → `("size", 3)`).
fn leak_of(key: &str) -> Option<(&str, usize)> {
    let base = key.trim_end_matches(|c: char| c.is_ascii_digit());
    let n: usize = key.get(base.len()..)?.parse().ok()?;
    (LEAK_KEYS.contains(&base) && (1..=MAX_LIGHT_LEAKS).contains(&n)).then_some((base, n))
}

/// The setting a Light Leak field is for, without its leak number (its form label comes from it).
pub(crate) fn base_key<'a>(command: &str, key: &'a str) -> Option<&'a str> {
    (command == LIGHT_LEAK).then(|| leak_of(key).map(|(b, _)| b)).flatten()
}

/// Every key leak `n` (1-based) keeps in the fields: its settings and its preset state.
fn keys_of(n: usize) -> impl Iterator<Item = String> {
    LEAK_KEYS.iter().chain(PRESET_STATE.iter()).map(move |k| format!("{k}{n}"))
}

/// Whether the form leaves `key` out. Light Leak: the count and seed, the leaks not selected,
/// a leak's place (its handle sets it), its Prism values with its Prism off. Bokeh and Dust:
/// Threshold unless the marks come from Bright Areas, the area's centre (its handle sets it).
pub(crate) fn hidden(command: &str, key: &str, f: &Map<String, Value>) -> bool {
    match command {
        LIGHT_LEAK => {
            if matches!(key, "leaks" | "seed") {
                return true;
            }
            let Some((base, n)) = leak_of(key) else { return false };
            n != selected(f) + 1
                || matches!(base, "x" | "y")
                || (matches!(base, "prismStrength" | "prismWidth" | "prismAngle") && f.get(&format!("prism{n}")).and_then(Value::as_bool) == Some(false))
        }
        BOKEH | DUST => match key {
            "threshold" => f.get("source").and_then(Value::as_str) != Some("brightAreas"),
            "centerX" | "centerY" => true,
            _ => false,
        },
        _ => false,
    }
}

/// Counts stay whole numbers (the slider moves in fractions). Light Leak: an effect from before
/// each leak had its own settings gives its shared ones to every leak; the leaks past the count
/// leave the fields; the selected leak's preset follows the shared preset rule.
pub(crate) fn sync(command: &str, f: &mut Map<String, Value>) {
    for key in ["leaks", "blades"] {
        if matches!(command, LIGHT_LEAK | BOKEH)
            && let Some(v) = f.get(key).and_then(Value::as_f64).filter(|v| v.is_finite() && v.fract() != 0.0)
        {
            f.insert(key.into(), json!(v.round()));
        }
    }
    if command != LIGHT_LEAK {
        return;
    }
    let n = count(f);
    for k in SHARED_BEFORE {
        if let Some(v) = f.remove(k) {
            for i in 1..=n {
                f.insert(format!("{k}{i}"), v.clone());
            }
        }
    }
    for i in n + 1..=MAX_LIGHT_LEAKS {
        for k in keys_of(i) {
            f.remove(&k);
        }
    }
    select(f, selected(f));
    let suffix = (selected(f) + 1).to_string();
    crate::panels::hr_fx_presets::sync_item(command, f, &suffix);
}

/// Add a leak at `(x, y)` (fractions of the bounds) with the selected leak's look, and select
/// it. False when there are as many as there can be.
pub(crate) fn add(f: &mut Map<String, Value>, x: f64, y: f64) -> bool {
    let n = count(f);
    if n >= MAX_LIGHT_LEAKS {
        return false;
    }
    let from = selected(f) + 1;
    for (src, dst) in keys_of(from).zip(keys_of(n + 1)) {
        match f.get(&src).cloned() {
            Some(v) => f.insert(dst, v),
            None => f.remove(&dst),
        };
    }
    let round = |v: f64| (v.clamp(0.0, 1.0) * 1000.0).round() / 1000.0;
    f.insert(format!("x{}", n + 1), json!(round(x)));
    f.insert(format!("y{}", n + 1), json!(round(y)));
    f.insert("leaks".into(), json!(n + 1));
    select(f, n);
    true
}

/// Add a leak beside the selected one (the + chip), so it shows at once.
fn add_beside(f: &mut Map<String, Value>) -> bool {
    let n = selected(f) + 1;
    let x = (num(f, &format!("x{n}"), 0.5) + 0.25) % 1.0;
    add(f, x, num(f, &format!("y{n}"), 0.5))
}

/// Remove leak `i` (0-based); the one before it is selected. The last leak stays.
pub(crate) fn remove(f: &mut Map<String, Value>, i: usize) -> bool {
    let n = count(f);
    if n <= 1 || i >= n {
        return false;
    }
    for m in i + 1..n {
        for (src, dst) in keys_of(m + 1).zip(keys_of(m)) {
            match f.remove(&src) {
                Some(v) => f.insert(dst, v),
                None => f.remove(&dst),
            };
        }
    }
    for k in keys_of(n) {
        f.remove(&k);
    }
    f.insert("leaks".into(), json!(n - 1));
    select(f, i.saturating_sub(1));
    true
}

/// The leak chips: pick the leak the fields edit, add one, remove the selected one. Call before
/// the fields are drawn.
pub(crate) fn chooser(ui: &mut egui::Ui, f: &mut Map<String, Value>) {
    let (n, cur) = (count(f), selected(f));
    let hover = crate::dialogs::hr_lights::ChipHover { pick: tl!("Edit this leak"), add: tl!("Add a leak"), remove: tl!("Remove this leak") };
    match crate::dialogs::hr_lights::chips(ui, tl!("Leak"), n, cur, MAX_LIGHT_LEAKS, &hover) {
        Some(crate::dialogs::hr_lights::Chip::Pick(i)) => select(f, i),
        Some(crate::dialogs::hr_lights::Chip::Add) => {
            add_beside(f);
        }
        Some(crate::dialogs::hr_lights::Chip::Remove) => {
            remove(f, cur);
        }
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leak_form(n: usize) -> Map<String, Value> {
        let mut f = Map::new();
        f.insert("leaks".into(), json!(n));
        for i in 1..=n {
            f.insert(format!("x{i}"), json!(i as f64 / 10.0));
            f.insert(format!("intensity{i}"), json!(i * 10));
        }
        f
    }

    /// A picked preset fills its values in the same frame, so the form rebuilt from the applied
    /// params still shows it (it jumped back to Custom when the values came a frame later).
    #[test]
    fn a_picked_preset_stays_picked_after_the_form_is_rebuilt() {
        let mut f = photocraft_engine::hr_light_cmds::preset_fields(BOKEH, "Night City").unwrap();
        f.insert("preset".into(), json!("Night City"));
        crate::panels::hr_fx_presets::sync(BOKEH, &mut f); // the form opens
        f.insert("preset".into(), json!("Glitter")); // the dropdown, this frame
        crate::panels::hr_fx_presets::sync(BOKEH, &mut f); // end of the form
        assert_eq!(f["amount"], json!(70));
        // Applied, then rebuilt from the params (no private keys).
        f.retain(|k, _| !k.starts_with("__"));
        crate::panels::hr_fx_presets::sync(BOKEH, &mut f);
        crate::panels::hr_fx_presets::sync(BOKEH, &mut f);
        assert_eq!(f["preset"], json!("Glitter"));
    }

    #[test]
    fn counts_stay_whole() {
        let mut f = Map::new();
        f.insert("leaks".into(), json!(2.66));
        sync(LIGHT_LEAK, &mut f);
        assert_eq!(f["leaks"], json!(3.0));
    }

    #[test]
    fn only_the_selected_leak_shows() {
        let mut f = leak_form(2);
        assert!(!hidden(LIGHT_LEAK, "size1", &f));
        assert!(hidden(LIGHT_LEAK, "size2", &f));
        assert!(hidden(LIGHT_LEAK, "x1", &f));
        assert!(hidden(LIGHT_LEAK, "leaks", &f));
        select(&mut f, 1);
        assert!(!hidden(LIGHT_LEAK, "intensity2", &f));
        f.insert("prism2".into(), json!(false));
        assert!(hidden(LIGHT_LEAK, "prismWidth2", &f));
        assert_eq!(base_key(LIGHT_LEAK, "imageColor12"), Some("imageColor"));
        assert_eq!(base_key(LIGHT_LEAK, "imageColor17"), None);
    }

    #[test]
    fn a_new_leak_copies_the_selected_one_and_is_selected() {
        let mut f = leak_form(2);
        select(&mut f, 0);
        assert!(add(&mut f, 0.7, 0.2));
        assert_eq!(f["leaks"], json!(3));
        assert_eq!(selected(&f), 2);
        assert_eq!(f["intensity3"], json!(10));
        assert_eq!(f["x3"], json!(0.7));
    }

    #[test]
    fn removing_a_leak_moves_the_later_ones_up() {
        let mut f = leak_form(3);
        select(&mut f, 1);
        assert!(remove(&mut f, 1));
        assert_eq!(f["leaks"], json!(2));
        assert_eq!(f["intensity2"], json!(30));
        assert!(!f.contains_key("intensity3"));
        assert_eq!(selected(&f), 0);
        let mut one = leak_form(1);
        assert!(!remove(&mut one, 0), "the last leak stays");
    }

    #[test]
    fn an_old_effect_gives_its_shared_settings_to_every_leak() {
        let mut f = leak_form(2);
        f.insert("tint".into(), json!("#ff0000"));
        f.insert("intensity".into(), json!(150));
        f.insert("x5".into(), json!(0.4));
        sync(LIGHT_LEAK, &mut f);
        assert_eq!(f["tint1"], json!("#ff0000"));
        assert_eq!(f["intensity2"], json!(150));
        assert!(!f.contains_key("tint") && !f.contains_key("x5"));
    }

    #[test]
    fn a_preset_fills_only_the_selected_leak() {
        let mut f = leak_form(2);
        select(&mut f, 1);
        sync(LIGHT_LEAK, &mut f); // the form opens
        f.insert("preset2".into(), json!("Warm Film"));
        sync(LIGHT_LEAK, &mut f);
        assert_eq!(f["intensity2"], json!(120));
        assert_eq!(f["intensity1"], json!(10));
    }
}
