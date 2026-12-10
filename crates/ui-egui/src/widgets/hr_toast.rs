//! fork: the toast card at the bottom right (UPSTREAM.md › Locked layers stay locked): a title,
//! an optional line of text and small buttons. The Updates button's toasts and the locked-layer
//! toast use the same look.

use egui::{Align2, RichText, Stroke, vec2};

use crate::theme::Tokens;

/// Distance from the window's bottom-right corner (above the status bar).
const OFFSET: egui::Vec2 = vec2(-16.0, -42.0);
const WIDTH: f32 = 292.0;

/// Shows a toast `id` with `title`, `text` (skipped when empty) and the buttons `buttons` adds.
pub fn show(ctx: &egui::Context, id: egui::Id, t: &Tokens, title: &str, text: &str, buttons: impl FnOnce(&mut egui::Ui)) {
    egui::Area::new(id).order(egui::Order::Foreground).anchor(Align2::RIGHT_BOTTOM, OFFSET).show(ctx, |ui| {
        egui::Frame::NONE
            .fill(t.card)
            .stroke(Stroke::new(1.0, t.card_border))
            .corner_radius(t.radius_lg)
            .shadow(egui::Shadow { offset: [0, 12], blur: 32, spread: 0, color: t.shadow })
            .inner_margin(egui::Margin::symmetric(14, 12))
            .show(ui, |ui| {
                ui.set_width(WIDTH);
                ui.label(RichText::new(title).color(t.text).font(crate::theme::semibold(13.0)));
                if !text.is_empty() {
                    ui.label(RichText::new(text).color(t.text_dim).size(13.0));
                }
                ui.horizontal(buttons);
            });
    });
}

/// A toast's small button.
pub fn button(ui: &mut egui::Ui, t: &Tokens, label: &str) -> bool {
    let b = egui::Button::new(RichText::new(label).color(t.text).size(12.0)).fill(t.field).stroke(Stroke::new(1.0, t.field_border)).corner_radius(t.radius_sm);
    ui.add(b).clicked()
}
