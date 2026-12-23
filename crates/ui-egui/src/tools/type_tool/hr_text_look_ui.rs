//! fork(guides-fields-text): text Weight in Properties › Character (UPSTREAM.md › Text Weight and
//! Stroke). Weight is there for every font: one with a Weight axis has the axis itself
//! (`fonts::axis_sliders`), any other gets its glyph shapes made thinner or thicker.

use photocraft_doc::text::CharStyle;

use super::defaults::apply;
use super::fonts::slider_row;
use super::{PhotocraftApp, json};

/// The Weight slider's range.
const WEIGHT: (f32, f32) = (100.0, 900.0);

/// Weight for a font without a Weight axis; it starts at the font's own weight.
pub(super) fn weight_row(app: &mut PhotocraftApp, ui: &mut egui::Ui, c: &CharStyle) {
    let mut v = c.thickness.unwrap_or(f32::from(c.weight)).clamp(WEIGHT.0, WEIGHT.1);
    if slider_row(ui, "wght", tl!("Weight"), &mut v, WEIGHT, "") {
        apply(app, ui.ctx(), json!({"thickness": v.round()}));
    }
}
