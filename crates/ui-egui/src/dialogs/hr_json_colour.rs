//! fork(pixel-effects): colours an effect keeps as a swatch (Clouds, Difference Clouds, Fibers,
//! Tiles: `foreground` and `background`; Pointillize: `background`) get a colour row in their
//! settings, like `color` params (UPSTREAM.md › Effect colours in their settings). They used to
//! be fixed to the swatches at the moment the effect was added.

use serde_json::{Map, Value, json};

use crate::theme::Tokens;

/// Whether `key` of a `json` param is one of these colours.
pub(crate) fn is_colour(key: &str) -> bool {
    matches!(key, "foreground" | "background")
}

/// The colour row for `key` (named `name`): a swatch that opens the Color Picker, and its hex.
pub(crate) fn row(ui: &mut egui::Ui, f: &mut Map<String, Value>, key: &str, name: &str) {
    let t = Tokens::get(ui.ctx());
    let fallback = if key == "foreground" { [0.0; 3] } else { [1.0; 3] };
    let rgb = f.get(key).and_then(read).unwrap_or(fallback);
    let bytes = rgb.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(name).color(t.text_dim));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            clicked = crate::widgets::color_swatch_button(ui, egui::Color32::from_rgb(bytes[0], bytes[1], bytes[2]), name).clicked();
            ui.label(egui::RichText::new(crate::color_picker_ui::hex(rgb)).color(t.text_dim).monospace());
        });
    });
    if clicked {
        // The Color Picker writes a hex string back; the engine reads both forms.
        f.insert(key.into(), json!(crate::color_picker_ui::hex(rgb)));
        crate::color_picker_ui::request_field(f, key, &crate::color_picker_ui::title_for(name));
    }
}

/// A colour stored as `[r, g, b(, a)]` (0–1) or `"#rrggbb"`.
fn read(v: &Value) -> Option<[f32; 3]> {
    match v {
        Value::String(s) => crate::color_picker_ui::parse_hex(s),
        Value::Array(a) if a.len() >= 3 => {
            let c = |i: usize| a.get(i).and_then(Value::as_f64).map(|v| v as f32);
            Some([c(0)?, c(1)?, c(2)?])
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_stored_forms_read_as_the_same_colour() {
        assert_eq!(read(&json!([1.0, 0.5, 0.0, 1.0])), Some([1.0, 0.5, 0.0]));
        assert_eq!(read(&json!("#ff8000")).map(|c| c.map(|v| (v * 255.0).round())), Some([255.0, 128.0, 0.0]));
        assert_eq!(read(&json!({"r": 1})), None);
    }
}
