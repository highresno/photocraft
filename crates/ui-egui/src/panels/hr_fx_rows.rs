//! fork(live-effects): the painting shared by every effect row in the Layers panel (UPSTREAM.md › Live
//! Effects): the one Effects list (`smart_ui::filter_rows`) and the fixed Photoshop list some groups and
//! older files still have (`layer_drag::effect_rows`). Each drawer keeps its own data and clicks; what a
//! row looks like lives here once.

use egui::{Rect, Sense};

use crate::theme::Tokens;
use crate::{PhotocraftApp, icons};
use photocraft_doc::Layer;

/// The row's background: the selected effect's highlight, or a faint hover tint.
pub(crate) fn paint_background(ui: &egui::Ui, rect: Rect, selected: bool, hovered: bool) {
    let t = Tokens::get(ui.ctx());
    if selected {
        // fork(layers-panel): a selected effect gets the same accent tint as a selected layer, so several selected
        // effects are easy to see.
        if !t.pro {
            ui.painter().rect_filled(rect, 0.0, t.hover);
        }
        ui.painter().rect_filled(rect, 0.0, t.row_selected);
    } else if hovered {
        ui.painter().rect_filled(rect, 0.0, t.hover.gamma_multiply(0.35));
    }
}

/// An effect's (or the "Effects" row's) name from `x` up to `right`, dimmed when it is switched off.
pub(crate) fn paint_name(ui: &egui::Ui, rect: Rect, x: f32, right: f32, name: &str, on: bool) {
    let t = Tokens::get(ui.ctx());
    crate::layer_row_ui::label(ui.painter(), x, rect.center().y, right, name, egui::FontId::proportional(11.5), if on { t.text_dim } else { t.text_faint });
}

/// The plus at the end of the "Effects" row, in `plus`: a click opens the Add Effect menu for `l`.
pub(crate) fn add_effect_plus(app: &mut PhotocraftApp, ui: &mut egui::Ui, l: &Layer, plus: Rect, salt: &str) {
    let t = Tokens::get(ui.ctx());
    let plus_resp = ui.interact(plus, ui.scope_id().with((salt, l.id.0)), Sense::click());
    if plus_resp.hovered() {
        ui.painter().rect_filled(plus, t.radius_sm, t.hover);
    }
    icons::paint(ui, plus, "plus", 12.0, if plus_resp.hovered() { t.icon } else { t.text_dim });
    let plus_resp = plus_resp.on_hover_text(tl!("Add an effect"));
    plus_resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tl!("Add an effect")));
    crate::layer_style::show_add_effect_menu(&plus_resp, app, Some(l.id)); // fork(live-effects): UPSTREAM.md › Effects menu layout
}
