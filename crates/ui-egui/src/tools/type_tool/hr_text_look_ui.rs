//! fork(guides-fields-text): text Weight and Stroke in Properties › Character (UPSTREAM.md › Text
//! Weight and Stroke). Weight is there for every font: one with a Weight axis has the axis itself
//! (`fonts::axis_sliders`), any other gets its glyph shapes made thinner or thicker. Stroke always
//! shows its width; the rest of it only once there is a stroke. Weight, width and colour belong to
//! the selected letters, position and corners to the layer.

use photocraft_doc::text::{CharStyle, TextStroke};
use photocraft_engine::hr_text_look::{CORNERS, POSITIONS, apply_layer};

use super::defaults::{apply, shown_scale};
use super::fonts::slider_row;
use super::{PhotocraftApp, formatting_params, hex, json, target_text, type_unit};
use crate::panels::hr_stroke_panel::{ALIGNS, JOINS};

/// The Weight slider's range.
const WEIGHT: (f32, f32, f32) = (100.0, 900.0, 900.0);
/// How far the Stroke slider goes, as a share of the type size; the number goes on to `STROKE_MOST`.
const STROKE_SLIDER: f32 = 0.25;
/// The widest stroke that can be typed, in points as shown.
const STROKE_MOST: f32 = 1000.0;

/// Weight for a font without a Weight axis; it starts at the font's own weight.
pub(super) fn weight_row(app: &mut PhotocraftApp, ui: &mut egui::Ui, c: &CharStyle) {
    let mut v = c.thickness.unwrap_or(f32::from(c.weight)).clamp(WEIGHT.0, WEIGHT.1);
    if slider_row(ui, "wght", tl!("Weight"), &mut v, WEIGHT, "") {
        apply(app, ui.ctx(), json!({"thickness": v.round()}));
    }
}

/// The stroke's position and corners as shown: the layer's, else those the next layer will get.
fn layer_stroke(app: &PhotocraftApp) -> TextStroke {
    target_text(app).map_or_else(
        || {
            let mut s = TextStroke::default();
            apply_layer(&mut s, &serde_json::Value::Object(app.ui.tool_options.type_style_defaults.clone().into_iter().collect()));
            s
        },
        |t| t.stroke,
    )
}

/// Stroke: width, then colour, position and corners while there is one.
pub(super) fn stroke_rows(app: &mut PhotocraftApp, ui: &mut egui::Ui, c: &CharStyle) {
    let (u, unit) = type_unit(app);
    let k = shown_scale(app) * u;
    let mut v = c.stroke_width_pt * k;
    let most = STROKE_MOST * u;
    let end = (c.size_pt * k * STROKE_SLIDER).max(v).clamp(0.1, most);
    if slider_row(ui, "stroke", tl!("Stroke"), &mut v, (0.0, end, most), unit) {
        let mut p = json!({"strokeWidth": f64::from(v / u).clamp(0.0, f64::from(STROKE_MOST)), "metricsAsShown": true});
        // A new stroke takes the foreground colour: the background one is most often white, so the
        // stroke looked missing on white (UPSTREAM.md › Fixes from the full app test).
        if c.stroke_width_pt <= 0.0 && c.stroke_color == photocraft_doc::Color::BLACK {
            p["strokeColor"] = json!(hex(app.session.tools.foreground));
        }
        apply(app, ui.ctx(), p);
    }
    if c.stroke_width_pt <= 0.0 {
        return;
    }
    row(ui, tl!("Stroke Color"), |ui| color_well(app, ui, c));
    let now = layer_stroke(app);
    row(ui, tl!("Position"), |ui| {
        for (align, key) in POSITIONS.into_iter().rev() {
            let Some((_, _, icon, tip)) = ALIGNS.into_iter().find(|a| a.0 == align) else { continue };
            if crate::panels::hr_vector_panels::icon_button(ui, icon, tl!(tip), now.align == align, true).clicked() {
                apply(app, ui.ctx(), json!({"strokePosition": key}));
            }
        }
    });
    row(ui, tl!("Corners"), |ui| {
        for (join, key) in CORNERS.into_iter().rev() {
            let Some((_, _, icon, tip)) = JOINS.into_iter().find(|j| j.0 == join) else { continue };
            if crate::panels::hr_vector_panels::icon_button(ui, icon, tl!(tip), now.join == join, true).clicked() {
                apply(app, ui.ctx(), json!({"strokeCorners": key}));
            }
        }
    });
}

/// A label on the left with its controls on the right edge, laid out from the right.
fn row(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    let t = crate::theme::Tokens::get(ui.ctx());
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).color(t.text_dim));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add);
    });
    ui.add_space(crate::theme::ROW_GAP);
}

/// The stroke's colour; a click opens the Color Picker on it, for the text it was opened on.
fn color_well(app: &mut PhotocraftApp, ui: &mut egui::Ui, c: &CharStyle) {
    let rgb = c.stroke_color.to_rgb();
    let [r, g, b] = rgb.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    // Without a type layer these are the next layer's settings: no text to recolour.
    let target = formatting_params(app);
    let clicked = ui
        .add_enabled_ui(target.is_some(), |ui| crate::widgets::color_swatch_button(ui, egui::Color32::from_rgb(r, g, b), tl!("Stroke Color")).clicked())
        .inner;
    if clicked && let Some(mut params) = target {
        params["colorTarget"] = json!("stroke");
        crate::color_picker_ui::open_for_command(app, "Color Picker (Stroke Color)", rgb, "type.setStyle", params);
    }
}
