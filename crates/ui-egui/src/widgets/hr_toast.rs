//! fork(locks): the toast card at the bottom right (UPSTREAM.md › Locked layers stay locked): a title,
//! an optional line of text and small buttons. The Updates button's toasts and the locked-layer
//! toast use the same look.

use egui::{Align2, RichText, Stroke, vec2};

use crate::theme::Tokens;

/// Distance from the window's bottom-right corner (above the status bar).
const OFFSET: egui::Vec2 = vec2(-16.0, -42.0);
const WIDTH: f32 = 292.0;
/// Space between two toasts shown at once.
const GAP: f32 = 8.0;

/// Shows a toast `id` with `title`, `text` (skipped when empty) and the buttons `buttons` adds.
/// Toasts shown in the same frame stack upwards instead of covering each other (an update toast
/// and a locked-layer toast, say). The response is the whole card, for hover.
pub fn show(ctx: &egui::Context, id: egui::Id, t: &Tokens, title: &str, text: &str, buttons: impl FnOnce(&mut egui::Ui)) -> egui::Response {
    let stack = egui::Id::unique("hr-toast-stack");
    let pass = ctx.cumulative_pass_nr();
    let below = ctx.data(|d| d.get_temp::<(u64, f32)>(stack)).filter(|(p, _)| *p == pass).map_or(0.0, |(_, h)| h);
    let shown = egui::Area::new(id).order(egui::Order::Foreground).anchor(Align2::RIGHT_BOTTOM, OFFSET - vec2(0.0, below)).show(ctx, |ui| {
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
    ctx.data_mut(|d| d.insert_temp(stack, (pass, below + shown.response.rect.height() + GAP)));
    shown.response
}

/// A toast's small button.
pub fn button(ui: &mut egui::Ui, t: &Tokens, label: &str) -> bool {
    let b = egui::Button::new(RichText::new(label).color(t.text).size(12.0)).fill(t.field).stroke(Stroke::new(1.0, t.field_border)).corner_radius(t.radius_sm);
    ui.add(b).clicked()
}
