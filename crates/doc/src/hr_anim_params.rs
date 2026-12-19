//! fork(animation, live-effects): every number of every Effect can be keyed (UPSTREAM.md › Keyframes for every
//! Effect). Lens Flare and the vector effects have their own slot tables in [`crate::hr_anim`];
//! every other stage (pixel effects, adjustments, layer effects) gets its numbers from its
//! params: each number, each part of a colour, wherever it sits in the params (`"radius"`, a
//! layer effect's `"fx"/"DropShadow"/"distance"`, its colour's channels), is one animatable value.
//!
//! A value is named by its path in the params (a JSON pointer; a `"#rrggbb"` colour adds `#0`,
//! `#1`, `#2` for its channels) and keyed by slot [`FX_PARAM`] + a stable 14-bit hash of the path,
//! so saved keys keep their meaning whatever else the effect holds. On/off switches, choices and
//! lists of points (contours, gradients) are not animated.

use serde_json::Value;

/// First slot of the params block (below the vector effects' slots, above any flare's).
pub const FX_PARAM: u16 = 0x2000;
/// Slots in the block.
const SPAN: u16 = 0x4000;
/// Most values one stage lists (a layer effect has about 20; Light Leak's sixteen leaks have 13
/// each).
const MAX_VALUES: usize = 256;

/// Whether `slot` is in the params block.
pub fn is_param_slot(slot: u16) -> bool {
    (FX_PARAM..FX_PARAM + SPAN).contains(&slot)
}

/// The slot of the value at `path`.
pub fn slot_of(path: &str) -> u16 {
    // FNV-1a: stable across builds and platforms.
    let mut h: u32 = 0x811c_9dc5;
    for b in path.bytes() {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x0100_0193);
    }
    FX_PARAM + (h % u32::from(SPAN)) as u16
}

/// Every animatable value's path in a stage's params, in order (the first of two paths that
/// share a slot wins).
pub fn paths(params: &Value) -> Vec<String> {
    let mut out = Vec::new();
    walk(params, String::new(), 0, &mut out);
    let mut seen = std::collections::HashSet::new();
    out.retain(|p| seen.insert(slot_of(p)));
    out.truncate(MAX_VALUES);
    out
}

fn walk(v: &Value, at: String, depth: usize, out: &mut Vec<String>) {
    if depth > 6 || out.len() >= MAX_VALUES * 2 {
        return;
    }
    match v {
        Value::Object(o) => {
            for (k, x) in o {
                // Ids, masks and the like are ours, not settings.
                if k.starts_with("__") {
                    continue;
                }
                walk(x, format!("{at}/{}", escape(k)), depth + 1, out);
            }
        }
        // A short list of numbers is one value with parts (a colour's channels); longer lists
        // and lists of points (contours, gradient stops, pins) are not animated here.
        Value::Array(a) if a.len() <= 4 && a.iter().all(Value::is_number) => {
            out.extend((0..a.len()).map(|i| format!("{at}/{i}")));
        }
        Value::Number(n) if n.as_f64().is_some_and(f64::is_finite) && !at.is_empty() => out.push(at),
        Value::String(s) if is_hex(s) => out.extend((0..3).map(|i| format!("{at}#{i}"))),
        _ => {}
    }
}

fn escape(k: &str) -> String {
    k.replace('~', "~0").replace('/', "~1")
}

fn is_hex(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s.get(1..).is_some_and(|h| h.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// The path of `slot` in `params`.
pub fn path_of(params: &Value, slot: u16) -> Option<String> {
    paths(params).into_iter().find(|p| slot_of(p) == slot)
}

/// The number at `path` (a hex colour's channel as 0–1).
pub fn read(params: &Value, path: &str) -> Option<f64> {
    match path.split_once('#') {
        Some((at, ch)) => {
            let s = params.pointer(at)?.as_str().filter(|s| is_hex(s))?;
            let i: usize = ch.parse().ok().filter(|i| *i < 3)?;
            let byte = u8::from_str_radix(s.get(1 + 2 * i..3 + 2 * i)?, 16).ok()?;
            Some(f64::from(byte) / 255.0)
        }
        None => params.pointer(path)?.as_f64().filter(|v| v.is_finite()),
    }
}

/// Set the number at `path`; `true` when it changed. Whole-number settings stay whole.
pub fn write(params: &mut Value, path: &str, v: f64) -> bool {
    if !v.is_finite() {
        return false;
    }
    match path.split_once('#') {
        Some((at, ch)) => {
            let Some(slot) = params.pointer_mut(at) else { return false };
            let Some(s) = slot.as_str().filter(|s| is_hex(s)).map(str::to_owned) else { return false };
            let Ok(i) = ch.parse::<usize>() else { return false };
            if i >= 3 {
                return false;
            }
            let byte = format!("{:02x}", (v.clamp(0.0, 1.0) * 255.0).round() as u8);
            let next = format!("{}{byte}{}", s.get(..1 + 2 * i).unwrap_or("#"), s.get(3 + 2 * i..).unwrap_or(""));
            let changed = !next.eq_ignore_ascii_case(&s);
            *slot = Value::String(next);
            changed
        }
        None => {
            let Some(slot) = params.pointer_mut(path) else { return false };
            let next = match slot.as_i64() {
                Some(_) if slot.is_i64() || slot.is_u64() => serde_json::json!(v.round() as i64),
                _ => serde_json::json!(v),
            };
            let changed = *slot != next;
            *slot = next;
            changed
        }
    }
}

/// A readable name for `path`: `"/radius"` → `Radius`, a layer effect's
/// `"/fx/DropShadow/common/opacity"` → `Opacity`, a colour channel → `Color R`.
pub fn label(path: &str) -> String {
    let (at, ch) = match path.split_once('#') {
        Some((a, c)) => (a, Some(c)),
        None => (path, None),
    };
    let parts: Vec<&str> = at.split('/').filter(|p| !p.is_empty()).collect();
    // A layer effect's own wrapping ("fx", the kind, "common") says nothing.
    let parts: Vec<&str> = match parts.as_slice() {
        ["fx", _kind, rest @ ..] => rest.iter().copied().filter(|p| *p != "common").collect(),
        all => all.to_vec(),
    };
    let channel = |i: &str| match i {
        "0" => "R",
        "1" => "G",
        "2" => "B",
        _ => "A",
    };
    let mut words: Vec<String> = Vec::new();
    for (n, p) in parts.iter().enumerate() {
        // A colour's components: `color/c/0` → Color R.
        if *p == "c" || (p.chars().all(|c| c.is_ascii_digit()) && n > 0) {
            if p.chars().all(|c| c.is_ascii_digit()) {
                words.push(channel(p).into());
            }
            continue;
        }
        words.push(title(p));
    }
    if let Some(c) = ch {
        words.push(channel(c).into());
    }
    if words.is_empty() { "Effect".into() } else { words.join(" ") }
}

/// `"maxOffset"` → `"Max Offset"`, `"use_global_light"` → `"Use Global Light"`.
fn title(key: &str) -> String {
    let mut out = String::new();
    let mut up = true;
    for c in key.chars() {
        if c == '_' || c == '-' {
            out.push(' ');
            up = true;
            continue;
        }
        if c.is_ascii_uppercase() && !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
        if up {
            out.extend(c.to_uppercase());
            up = false;
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn numbers_colours_and_layer_effect_values_are_found_and_written() {
        let mut p = json!({
            "__hrId": 7, "radius": 4.5, "count": 10, "on": true, "mode": "spin",
            "background": "#ff8000",
            "fx": {"DropShadow": {"common": {"opacity": 0.75}, "color": {"c": [0.0, 0.0, 0.0, 0.0]}, "contour": {"points": [[0, 0], [255, 255]]}}}
        });
        let found = paths(&p);
        for want in ["/radius", "/count", "/background#1", "/fx/DropShadow/common/opacity", "/fx/DropShadow/color/c/2"] {
            assert!(found.iter().any(|f| f == want), "{want} in {found:?}");
        }
        assert!(!found.iter().any(|f| f.contains("__hrId") || f.contains("points") || f == "/on"), "{found:?}");
        assert!(write(&mut p, "/count", 12.6));
        assert_eq!(p["count"], json!(13), "a whole number stays whole");
        assert!(write(&mut p, "/background#2", 1.0));
        assert_eq!(p["background"], json!("#ff80ff"));
        assert_eq!(read(&p, "/background#0"), Some(1.0));
        assert_eq!(label("/fx/DropShadow/common/opacity"), "Opacity");
        assert_eq!(label("/fx/DropShadow/color/c/0"), "Color R");
        assert_eq!(label("/maxOffset"), "Max Offset");
        assert_eq!(path_of(&p, slot_of("/radius")).as_deref(), Some("/radius"));
    }

    #[test]
    fn slots_stay_in_their_block() {
        for p in ["/a", "/radius", "/fx/Stroke/size", "/x#2"] {
            assert!(is_param_slot(slot_of(p)), "{p}");
        }
        assert!(slot_of("/radius") < crate::hr_anim::FX_VECTOR);
    }
}
