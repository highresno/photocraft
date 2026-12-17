//! fork(colour): the colour box beside the brush picker (right-click with a painting tool), for
//! quick colour changes while painting (UPSTREAM.md › Compact color picker, › One colour picker
//! everywhere). It is the Color Picker's own face, applied live ([`tool_colours`]): the
//! foreground/background chips with Switch and Default (Magnus 2026-12-12: the brush picker's
//! Colors row is gone and these live here), then the same field, tracks and swatches as every
//! other colour picker (Magnus 2026-12-17: one colour picker everywhere; it was a wheel before).

use egui::{Rect, pos2};

use crate::PhotocraftApp;
use crate::color_picker_ui::hr_live::tool_colours;
use crate::color_picker_ui::hr_popover::WIDTH;

/// Room between the picker and the box.
const GAP: f32 = 8.0;

/// Draw the box beside `picker` (right of it, or left when there is no room).
pub fn show(app: &mut PhotocraftApp, ctx: &egui::Context, picker: Rect) {
    let screen = ctx.content_rect();
    let outer = WIDTH + 28.0; // with the popup frame
    let x = if picker.right() + GAP + outer <= screen.right() { picker.right() + GAP } else { (picker.left() - GAP - outer).max(screen.left()) };
    egui::Area::new(egui::Id::unique("hr-brush-wheel")).order(egui::Order::Foreground).fixed_pos(pos2(x, picker.top())).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.set_width(WIDTH);
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 10.0);
            tool_colours(app, ui, egui::Id::unique("hr-brush-colours"), WIDTH);
        });
    });
}
