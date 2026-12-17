//! fork(layers-panel): effect rows line up with their layer (UPSTREAM.md › Effect rows line up). In the Finder
//! layout the "Effects" row and each effect sit in their layer's columns: a small circle in the eye column
//! (filled when on, outlined when off), the mask in the layer's thumbnail column, the name where the layer's
//! name starts, one nesting line per level, and the same height as a layer row.

use egui::{Rect, Stroke, pos2, vec2};

use crate::PhotocraftApp;
use crate::theme::Tokens;

/// Where an effect row of a layer at `depth` puts its parts.
#[derive(Clone, Copy)]
pub(crate) struct FxCols {
    /// Height of the row: the same as a layer row.
    pub row_h: f32,
    /// Left edge (from the row's left) and width of the layer's thumbnail column (width 0 with thumbnails off).
    thumb_x: f32,
    thumb_w: f32,
    /// Side of an effect's mask square, centred in the thumbnail column (0 with thumbnails off).
    pub mask: f32,
    /// Where the layer's name starts, from the row's left.
    name_x: f32,
    step: f32,
}

/// The columns of an effect row under a layer at `depth`, or `None` outside the Finder layout.
pub(crate) fn cols(app: &PhotocraftApp, ui: &egui::Ui, depth: usize) -> Option<FxCols> {
    if !super::hr_layers_finder::compact(ui.ctx()) {
        return None;
    }
    let t = Tokens::get(ui.ctx());
    let size = app.ui.layers_panel_options.thumbnail_size;
    let (base, row_h) = super::layers_panel_ui::thumbnail_geometry(size, t.pro);
    let (ts, row_h) = super::layer_row::edge_to_edge_geometry(size, base, row_h);
    let tri = super::layer_tree_ui::TRIANGLE_W;
    let fixed = 6.0 + 28.0 + tri + super::hr_layers_finder::CLIP_W + ts + 6.0;
    let step = crate::layer_row_ui::indent(1, ui.available_width(), fixed).min(14.0);
    // As a layer row: slot, nesting, clip column, triangle, 4 pt, thumbnail, 6 pt, name.
    let thumb_x = super::hr_layers_finder::SLOT_X + depth as f32 * step + super::hr_layers_finder::CLIP_W + tri + 4.0;
    let name_x = if ts > 0.0 { thumb_x + ts + 6.0 } else { thumb_x };
    let mask = if ts > 0.0 { (ts - 6.0).max(14.0).min(ts) } else { 0.0 };
    Some(FxCols { row_h, thumb_x, thumb_w: ts, mask, name_x, step })
}

impl FxCols {
    /// The mask square of a row, centred in the thumbnail column.
    pub(crate) fn mask_rect(&self, ctx: &egui::Context, rect: Rect) -> Rect {
        let c = pos2(rect.left() + self.thumb_x + self.thumb_w / 2.0, rect.center().y);
        crate::mask_thumbs_ui::snap(ctx, Rect::from_center_size(c, vec2(self.mask, self.mask)))
    }

    /// Where the name starts in `rect`.
    pub(crate) fn name_left(&self, rect: Rect) -> f32 {
        rect.left() + self.name_x
    }

    /// One nesting line per level the row is in: its layer's levels and the layer itself (`depth` + 1).
    pub(crate) fn paint_lines(&self, ui: &egui::Ui, rect: Rect, depth: usize) {
        let t = Tokens::get(ui.ctx());
        let x = rect.left() + super::hr_layers_finder::SLOT_X;
        for d in 0..=depth {
            let lx = (x + d as f32 * self.step + super::layer_tree_ui::TRIANGLE_W / 2.0 - 1.0).round() + 0.5;
            ui.painter().line_segment([pos2(lx, rect.top()), pos2(lx, rect.bottom())], Stroke::new(1.0, t.separator));
        }
    }
}

/// The eye column's cell of a row (the same 30 pt as a layer's eye).
pub(crate) fn eye_cell(rect: Rect) -> Rect {
    Rect::from_min_max(rect.left_top(), pos2((rect.left() + 30.0).min(rect.right()), rect.bottom()))
}

/// An effect's visibility in the eye column: a filled circle when shown, an outlined one when hidden.
pub(crate) fn paint_dot(ui: &egui::Ui, cell: Rect, shown: bool, on: bool) {
    let t = Tokens::get(ui.ctx());
    let c = cell.center();
    if shown {
        ui.painter().circle_filled(c, 3.5, if on { t.icon } else { t.text_faint });
    } else {
        ui.painter().circle_stroke(c, 3.25, Stroke::new(1.25, t.text_faint));
    }
}
