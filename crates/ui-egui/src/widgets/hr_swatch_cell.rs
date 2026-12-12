//! fork(colour): one swatch tile, shared by the Swatches panel's grid (`panels/swatches_ui/hr_view.rs`)
//! and the colour picker's swatch row (`dialogs/color_picker_ui/hr_popover.rs`) (UPSTREAM.md ›
//! Swatches by folder). The tile's click area, its accessible name, its fill, edge and selection
//! ring are drawn here; each place keeps its own layout, tooltip and what a click does.

use egui::{Color32, CornerRadius, Id, Rect, Sense, Stroke, StrokeKind};

use crate::theme::Tokens;

/// Where the tile sits, which sets its edge and rings.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Place {
    /// The Swatches panel: a faint inner edge, a ring on hover, a wider ring when selected.
    Panel,
    /// The colour picker's row: a grey edge, the accent ring on the current colour.
    Row,
}

/// One tile: `tile` is the colour square, `hit` the clickable area (the square, or with its name
/// under it). `hovered` adds the hover ring (besides the pointer being on it) where `place` has
/// one. Returns the click response, named `name` for the accessibility tree.
#[allow(clippy::too_many_arguments)]
pub(crate) fn cell(
    ui: &egui::Ui,
    id: Id,
    tile: Rect,
    hit: Rect,
    color: Color32,
    name: &str,
    radius: f32,
    selected: bool,
    hovered: bool,
    place: Place,
) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let resp = ui.interact(hit, id, Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    let p = ui.painter();
    match place {
        Place::Panel => {
            if selected {
                p.rect_stroke(tile.expand(3.0), CornerRadius::same((radius + 3.0) as u8), Stroke::new(2.0, t.accent), StrokeKind::Inside);
            } else if resp.hovered() || hovered {
                p.rect_stroke(tile.expand(2.0), CornerRadius::same((radius + 2.0) as u8), Stroke::new(1.0, t.text_dim), StrokeKind::Inside);
            }
            p.rect_filled(tile, radius, color);
            // A faint inner edge so dark colours keep their shape on the dark panel.
            p.rect_stroke(tile, radius, Stroke::new(1.0, Color32::from_white_alpha(20)), StrokeKind::Inside);
        }
        Place::Row => {
            p.rect_filled(tile, radius, color);
            let (ring, kind) = if selected {
                (Stroke::new(2.0, t.accent), StrokeKind::Outside)
            } else {
                (Stroke::new(1.0, Color32::from_gray(128).gamma_multiply(0.5)), StrokeKind::Inside)
            };
            p.rect_stroke(tile, radius, ring, kind);
        }
    }
    resp
}
