//! fork(pixel-effects): Lighting Effects with more than one light (UPSTREAM.md › Effect fixes from
//! the 2026-12-15 rating). The filter has always read a `lights` list, but its settings showed
//! one light. A row of light chips above the settings picks which light the fields (and the
//! handles on the image) edit; + adds a light, − removes the picked one. The fields stay the
//! filter's single-light keys (`lightType`, `lightX`…): they mirror the picked entry of `lights`.

use serde_json::{Map, Value, json};

use crate::theme::Tokens;

pub(crate) const LIGHTING: &str = "filter.render.lightingEffects";
/// Most lights a filter keeps (as Photoshop's 16).
const MAX_LIGHTS: usize = 16;
/// Which light the fields edit (UI only; `__` keys are never saved).
const PICKED: &str = "__hrLight";

/// The single-light fields and the key each has in a `lights` entry.
const KEYS: [(&str, &str); 12] = [
    ("lightType", "kind"),
    ("lightX", "x"),
    ("lightY", "y"),
    ("lightZ", "z"),
    ("targetX", "targetX"),
    ("targetY", "targetY"),
    ("angle", "angle"),
    ("elevation", "elevation"),
    ("intensity", "intensity"),
    ("cone", "cone"),
    ("hotspot", "hotspot"),
    ("radius", "radius"),
];

fn lights(f: &Map<String, Value>) -> Vec<Value> {
    f.get("lights").and_then(Value::as_array).cloned().unwrap_or_default()
}

fn picked(f: &Map<String, Value>, n: usize) -> usize {
    f.get(PICKED).and_then(Value::as_u64).map_or(0, |i| i as usize).min(n.saturating_sub(1))
}

/// The fields as one `lights` entry, over `base` (keeps its colour).
fn entry_from_fields(f: &Map<String, Value>, base: &Value) -> Value {
    let mut e = base.as_object().cloned().unwrap_or_default();
    for (field, key) in KEYS {
        if let Some(v) = f.get(field) {
            e.insert(key.into(), v.clone());
        }
    }
    Value::Object(e)
}

fn fields_from_entry(f: &mut Map<String, Value>, e: &Value) {
    for (field, key) in KEYS {
        if let Some(v) = e.get(key) {
            f.insert(field.into(), v.clone());
        }
    }
}

/// What a row of item chips was asked to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Chip {
    Pick(usize),
    Add,
    Remove,
}

/// The tooltips of a row of item chips.
pub(crate) struct ChipHover<'a> {
    pub pick: &'a str,
    pub add: &'a str,
    pub remove: &'a str,
}

/// fork(pixel-effects): one row of numbered chips for an effect with several items (Lighting
/// Effects' lights, Light Leak's leaks): `label`, a chip per item (`cur` shown picked), + while
/// there are fewer than `max`, − while there is more than one.
pub(crate) fn chips(ui: &mut egui::Ui, label: &str, n: usize, cur: usize, max: usize, hover: &ChipHover) -> Option<Chip> {
    let t = Tokens::get(ui.ctx());
    let mut out = None;
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new(label).color(t.text_dim));
        for i in 0..n {
            if ui.selectable_label(i == cur, format!("{}", i + 1)).on_hover_text(hover.pick).clicked() {
                out = Some(Chip::Pick(i));
            }
        }
        if n < max && ui.button("+").on_hover_text(hover.add).clicked() {
            out = Some(Chip::Add);
        }
        if n > 1 && ui.button("−").on_hover_text(hover.remove).clicked() {
            out = Some(Chip::Remove);
        }
    });
    out
}

/// The light chips. Call before the fields are drawn.
pub(crate) fn chooser(ui: &mut egui::Ui, f: &mut Map<String, Value>) {
    let mut list = lights(f);
    let n = list.len().max(1);
    let cur = picked(f, n);
    let hover = ChipHover { pick: tl!("Edit this light"), add: tl!("Add a light"), remove: tl!("Remove this light") };
    let chip = chips(ui, tl!("Light"), n, cur, MAX_LIGHTS, &hover);
    let pick = match chip {
        Some(Chip::Pick(i)) => Some(i),
        _ => None,
    };
    let (add, remove) = (chip == Some(Chip::Add), chip == Some(Chip::Remove));
    if list.is_empty() && (add || pick.is_some()) {
        list.push(entry_from_fields(f, &json!({})));
    }
    // The picked light keeps what the fields show before another one is picked.
    if let Some(e) = list.get_mut(cur) {
        *e = entry_from_fields(f, e);
    }
    let next = if add {
        // A new light starts as a copy of the picked one, moved a little, so it shows at once.
        let mut e = list.get(cur).cloned().unwrap_or_else(|| json!({}));
        for k in ["x", "targetX"] {
            let v = e.get(k).and_then(Value::as_f64).unwrap_or(0.5);
            e[k] = json!(((v + 0.25) % 1.0 * 1000.0).round() / 1000.0);
        }
        list.push(e);
        Some(list.len() - 1)
    } else if remove && list.len() > 1 {
        list.remove(cur);
        Some(cur.min(list.len() - 1))
    } else {
        pick
    };
    let Some(next) = next else { return };
    if let Some(e) = list.get(next) {
        fields_from_entry(f, e);
    }
    f.insert(PICKED.into(), json!(next));
    f.insert("lights".into(), Value::Array(list));
}

/// Write the fields back into the picked light. Call after the fields are drawn.
pub(crate) fn sync(f: &mut Map<String, Value>) {
    let mut list = lights(f);
    if list.is_empty() {
        return;
    }
    let cur = picked(f, list.len());
    if let Some(e) = list.get_mut(cur) {
        let next = entry_from_fields(f, e);
        if *e == next {
            return;
        }
        *e = next;
    }
    f.insert("lights".into(), Value::Array(list));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_edit_the_picked_light_and_keep_its_colour() {
        let mut f = Map::new();
        f.insert("lights".into(), json!([{"x": 0.1, "color": [1, 0, 0]}, {"x": 0.9, "color": [0, 0, 1]}]));
        f.insert(PICKED.into(), json!(1));
        f.insert("lightX".into(), json!(0.7));
        sync(&mut f);
        assert_eq!(f["lights"][1]["x"], json!(0.7));
        assert_eq!(f["lights"][1]["color"], json!([0, 0, 1]));
        assert_eq!(f["lights"][0]["x"], json!(0.1), "the other light stays");
    }
}
