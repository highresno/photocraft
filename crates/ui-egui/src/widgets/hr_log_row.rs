//! fork(pixel-effects): `Label ...... [field]` over a log-scaled slider, for a wide range that may
//! start at 0 (the Blur effect's strength, 0–1000 px: UPSTREAM.md › One Blur effect). The slider
//! moves on ln(1 + value), so the small values a picture mostly needs get most of its length.

use super::{Tokens, Ui};

/// True when the value changed.
pub fn log_row(ui: &mut Ui, label: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>, unit: &str) -> bool {
    let t = Tokens::get(ui.ctx());
    let (lo, hi) = (range.start().max(0.0), range.end().max(range.start().max(0.0)));
    let before = *value;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).color(t.text_dim));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            super::value_field(ui, value, lo..=hi, unit, 74.0).accessible_name(label);
        });
    });
    let mut lv = value.max(lo).min(hi).ln_1p();
    if super::slider(ui, &mut lv, lo.ln_1p()..=hi.ln_1p(), None).changed() {
        *value = lv.exp_m1().max(lo).min(hi);
    }
    ui.add_space(4.0);
    *value != before
}
