//! fork(colour): a small colour wheel beside the brush picker (right-click with a painting tool), for
//! quick foreground changes while painting (UPSTREAM.md › Compact color picker). It edits the
//! foreground live; the wheel itself is the Color Picker's [`wheel_hsv`]. Under it: Switch
//! Foreground and Background Colors (X) and Default Colors (D) (Magnus 2026-12-12: the brush
//! picker's Colors row is gone; these two moved here).

use egui::{Rect, pos2};
use photocraft_color::convert::{hsb_to_rgb, rgb_to_hsb};
use serde_json::json;

use crate::PhotocraftApp;
use crate::color_picker_ui::hex;
use crate::color_picker_ui::hr_popover::wheel_hsv;
use crate::hr_brush_popup::ColorPick;

/// Wheel width (and the brightness track's).
const SIDE: f32 = 150.0;
/// Room between the picker and the wheel.
const GAP: f32 = 8.0;

/// Draw the wheel beside `picker` (right of it, or left when there is no room).
pub fn show(app: &mut PhotocraftApp, ctx: &egui::Context, picker: Rect) {
    let screen = ctx.content_rect();
    let outer = SIDE + 28.0; // with the popup frame
    let x = if picker.right() + GAP + outer <= screen.right() { picker.right() + GAP } else { (picker.left() - GAP - outer).max(screen.left()) };
    let fg = app.session.tools.foreground;
    let rgb = [fg[0], fg[1], fg[2]];
    let key = egui::Id::unique("hr-brush-wheel-hsv");
    // Hue survives greys while the colour is still the one the wheel set.
    let stored: Option<([f32; 3], String)> = ctx.data(|d| d.get_temp(key));
    let hsv = stored.filter(|(_, h)| *h == hex(rgb)).map_or_else(|| rgb_to_hsb(rgb), |(v, _)| v);
    let mut button = None;
    let picked = egui::Area::new(egui::Id::unique("hr-brush-wheel"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos2(x, picker.top()))
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style())
                .show(ui, |ui| {
                    let picked = wheel_hsv(ui, key, hsv, SIDE, SIDE);
                    button = buttons(ui);
                    picked
                })
                .inner
        })
        .inner;
    if let Some(pick) = button {
        crate::hr_brush_popup::apply(app, pick);
        return;
    }
    if let Some(n) = picked {
        let c = hsb_to_rgb(n);
        ctx.data_mut(|d| d.insert_temp(key, (n, hex(c))));
        if let Err(e) = app.run("tools.setColors", json!({"foreground": hex(c)})) {
            app.ui.status_error = true;
            app.ui.status = e;
        }
    }
}

/// Switch and Default under the wheel, centred: the toolbar chips' icons and names.
fn buttons(ui: &mut egui::Ui) -> Option<ColorPick> {
    let size = crate::icons::FOOTER_SIZE;
    let mut pick = None;
    ui.add_space(4.0);
    ui.allocate_ui_with_layout(egui::vec2(SIDE, size), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        let gap = ui.spacing().item_spacing.x;
        ui.add_space(((SIDE - 2.0 * size - gap) / 2.0).max(0.0));
        let swap = crate::brush_picker::named(
            crate::icons::button(ui, "arrow-left-right", size, false, tl!("Switch Foreground and Background Colors (X)")),
            tl!("Switch Foreground and Background Colors"),
        );
        if swap.clicked() {
            pick = Some(ColorPick::Swap);
        }
        let defaults = crate::brush_picker::named(
            crate::icons::button(ui, "rotate-ccw", size, false, tl!("Default Foreground and Background Colors (D)")),
            tl!("Default Foreground and Background Colors"),
        );
        if defaults.clicked() {
            pick = Some(ColorPick::Defaults);
        }
    });
    pick
}
