//! fork(pixel-effects): `Label ...... [field]` over a log-scaled slider, for a wide range that may
//! start at 0 (the Blur effect's strength, 0–1000 px: UPSTREAM.md › One Blur effect). The slider
//! moves on ln(1 + value), so the small values a picture mostly needs get most of its length.

use super::{Tokens, Ui};

/// Where `value` sits along a log row's slider for `0..=hi`, 0–1. The Blur pins' ring arc uses
/// the same rule, so the ring and the slider show the same place (UPSTREAM.md › One Blur effect).
pub fn log_fraction(value: f64, hi: f64) -> f64 {
    let top = hi.max(0.0).ln_1p();
    if top <= 0.0 || !value.is_finite() { 0.0 } else { (value.clamp(0.0, hi).ln_1p() / top).clamp(0.0, 1.0) }
}

/// The value at fraction `t` (0–1) along a log row's slider for `0..=hi`: the inverse of [`log_fraction`].
pub fn log_value(t: f64, hi: f64) -> f64 {
    let hi = hi.max(0.0);
    if !t.is_finite() { 0.0 } else { (t.clamp(0.0, 1.0) * hi.ln_1p()).exp_m1().clamp(0.0, hi) }
}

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
