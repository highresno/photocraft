//! fork(colour): one swatch tile, shared by the Swatches panel's grid (`panels/swatches_ui/hr_view.rs`)
//! and the colour picker's swatch row (`dialogs/color_picker_ui/hr_popover.rs`) (UPSTREAM.md ›
//! Swatches by folder). The tile looks the same everywhere (Magnus 2026-12-17: one colour picker
//! look everywhere): its click area, accessible name, fill, edge, hover and selection rings, its
//! tooltip, its corner radius and the "+" tile are drawn here; each place keeps its own layout and
//! what a click does.

use egui::{Color32, CornerRadius, Id, Rect, Sense, Stroke, StrokeKind};

use crate::theme::Tokens;

/// The corner radius of a tile `side` points wide: rounder as it grows, within the theme's radii.
pub(crate) fn radius(side: f32) -> f32 {
    (side * 0.16).clamp(4.0, 9.0)
}

/// One tile: `tile` is the colour square, `hit` the clickable area (the square, or with its name
/// under it). `hovered` adds the hover ring besides the pointer being on it (the Swatches panel
/// reads the pointer itself while a Color Picker is open). Returns the click response, named
/// `name` for the accessibility tree.
#[allow(clippy::too_many_arguments)]
pub(crate) fn cell(ui: &egui::Ui, id: Id, tile: Rect, hit: Rect, color: Color32, name: &str, radius: f32, selected: bool, hovered: bool) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let resp = ui.interact(hit, id, Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    let p = ui.painter();
    let ring = |grow: f32| CornerRadius::same((radius + grow).round().clamp(0.0, 255.0) as u8);
    if selected {
        p.rect_stroke(tile.expand(3.0), ring(3.0), Stroke::new(2.0, t.accent), StrokeKind::Inside);
    } else if resp.hovered() || hovered {
        p.rect_stroke(tile.expand(2.0), ring(2.0), Stroke::new(1.0, t.text_dim), StrokeKind::Inside);
    }
    p.rect_filled(tile, radius, color);
    // A faint inner edge so dark colours keep their shape on the dark panel.
    p.rect_stroke(tile, radius, Stroke::new(1.0, crate::hr_tokens::swatch::edge()), StrokeKind::Inside);
    resp
}

/// The tile's tooltip: the swatch's name and its hex value.
pub(crate) fn tip(resp: egui::Response, name: &str, hex: &str) -> egui::Response {
    let t = Tokens::get(&resp.ctx);
    let hex = hex.to_uppercase();
    resp.on_hover_ui(|ui| {
        ui.label(egui::RichText::new(name).color(t.text).size(12.0));
        ui.label(egui::RichText::new(&hex).font(crate::theme::mono(11.0)).color(t.text_dim));
    })
}

/// The "+" tile that adds a colour, `tip` its name and tooltip.
pub(crate) fn add_tile(ui: &egui::Ui, id: Id, r: Rect, tip: &str) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let resp = ui.interact(r, id, Sense::click());
    let ink = if resp.hovered() { t.text } else { t.text_dim };
    let p = ui.painter();
    p.rect_stroke(r.shrink(0.5), radius(r.width()), Stroke::new(1.0, ink), StrokeKind::Inside);
    p.text(r.center(), egui::Align2::CENTER_CENTER, "+", egui::FontId::proportional(15.0), ink);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
    resp.on_hover_text(tip)
}
