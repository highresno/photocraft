//! fork(layers-panel): effect rows line up with their layer (UPSTREAM.md › Effect rows line up). In the Finder
//! layout the Effects list reads like a group inside its layer: the "Effects" row sits one level in, with its
//! own fold arrow, and its effects right under it, with a thin line under that arrow. Rows keep their own height; masks and
//! names stand in the same columns as a layer's thumbnail and name at that level; the eye is a small circle in
//! the layers' eye column (filled when on, outlined when off); every nesting line runs right under the arrow it
//! belongs to.

use egui::{Rect, Sense, Stroke, pos2, vec2};
use serde_json::{Value, json};

use crate::PhotocraftApp;
use crate::theme::Tokens;
use photocraft_doc::Layer;

/// Where an effect row of a layer at `depth` puts its parts.
#[derive(Clone, Copy)]
pub(crate) struct FxCols {
    /// The layer's own level.
    depth: usize,
    /// Width of the thumbnail column (0 with thumbnails off).
    thumb_w: f32,
    /// One level's indent, as the layer rows use it.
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
    let (ts, _) = super::layer_row::edge_to_edge_geometry(size, base, row_h);
    let tri = super::layer_tree_ui::TRIANGLE_W;
    let fixed = 6.0 + 28.0 + tri + super::hr_layers_finder::CLIP_W + ts + 6.0;
    let step = crate::layer_row_ui::indent(1, ui.available_width(), fixed).min(14.0);
    Some(FxCols { depth, thumb_w: ts, step })
}

impl FxCols {
    /// The level of a row's mask and name: one in from its layer. Effects stand right under the "Effects" row
    /// (Magnus 2026-12-17); the line under its arrow shows they are inside it.
    fn level(&self, _effect: bool) -> usize {
        self.depth + 1
    }

    /// Where a layer row at `level` puts its thumbnail, from the row's left: slot, nesting, clip column,
    /// triangle, 4 pt.
    fn thumb_x(&self, level: usize) -> f32 {
        super::hr_layers_finder::SLOT_X + level as f32 * self.step + super::hr_layers_finder::CLIP_W + super::layer_tree_ui::TRIANGLE_W + 4.0
    }

    /// A mask square of side `side`, centred in the thumbnail column of the row's level.
    pub(crate) fn mask_rect(&self, ctx: &egui::Context, rect: Rect, effect: bool, side: f32) -> Rect {
        let c = pos2(rect.left() + self.thumb_x(self.level(effect)) + self.thumb_w.max(side) / 2.0, rect.center().y);
        crate::mask_thumbs_ui::snap(ctx, Rect::from_center_size(c, vec2(side, side)))
    }

    /// Where the name starts in `rect`: where a layer's name starts at the row's level.
    pub(crate) fn name_left(&self, rect: Rect, effect: bool) -> f32 {
        let x = self.thumb_x(self.level(effect));
        rect.left() + if self.thumb_w > 0.0 { x + self.thumb_w + 6.0 } else { x }
    }

    /// The nesting lines of a row: one under each arrow it is inside. The "Effects" row is inside its layer's
    /// arrow; an effect is also inside the "Effects" row's own arrow.
    pub(crate) fn paint_lines(&self, ui: &egui::Ui, rect: Rect, effect: bool) {
        let t = Tokens::get(ui.ctx());
        for d in 0..self.depth + if effect { 2 } else { 1 } {
            let lx = super::hr_layers_finder::nest_line_x(rect.left(), d, self.step);
            ui.painter().line_segment([pos2(lx, rect.top()), pos2(lx, rect.bottom())], Stroke::new(1.0, t.separator));
        }
    }

    /// The "Effects" row's own fold arrow, one level in from its layer's: a click folds or unfolds the effects
    /// under it. Returns whether it was clicked.
    pub(crate) fn fold_arrow(&self, ui: &mut egui::Ui, rect: Rect, l: &Layer, folded: bool, actions: &mut Vec<(String, Value)>) -> bool {
        let t = Tokens::get(ui.ctx());
        let x = rect.left() + super::hr_layers_finder::SLOT_X + super::hr_layers_finder::CLIP_W + self.level(false) as f32 * self.step;
        let hit = super::layer_tree_ui::triangle_rect(rect, x);
        let resp = ui.interact(hit, ui.scope_id().with(("hr-fx-rows-fold", l.id.0)), Sense::click());
        let c = pos2(x + super::layer_tree_ui::TRIANGLE_W / 2.0 - 1.0, rect.center().y);
        super::layer_tree_ui::paint_disclosure(ui.painter(), c, !folded, if resp.hovered() { t.text } else { t.icon });
        let clicked = resp.clicked();
        if clicked {
            actions.push(("layer.setEffectsExpanded".into(), json!({"layer": l.id.0, "rows": true})));
        }
        let tip = if folded { tl!("Show the effects") } else { tl!("Hide the effects") };
        resp.on_hover_text(tip).widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
        clicked
    }
}

/// The lock slot and the kind column (PIX, GRP…) of a Finder row, from the right, as on a layer row.
pub(crate) fn right_columns(row: Rect, painter: &egui::Painter) -> (Rect, Rect) {
    use crate::layer_row_ui::{Indicator, LOCK_W, layout};
    let kind_w = super::hr_layers_finder::kind_column_width(painter);
    let (rects, _) = layout(row, row.left(), &[(Indicator::Lock, LOCK_W), (Indicator::Kind, kind_w)]);
    let lock = rects.first().map_or(row, |(_, r)| *r);
    let kind = rects.get(1).map_or(row, |(_, r)| *r);
    (lock, kind)
}

/// The lock of an effect row in `slot`, drawn like a layer's: `locked` of `lockable` effects (1 of 1 for one
/// effect, the whole list for the "Effects" row). A click toggles it with `layer.effects.setLocked`.
pub(crate) fn lock(ui: &mut egui::Ui, slot: Rect, (l, index): (&Layer, Option<usize>), (lockable, locked): (usize, usize), actions: &mut Vec<(String, Value)>) {
    if lockable == 0 {
        return;
    }
    let t = Tokens::get(ui.ctx());
    let resp = ui.interact(slot, ui.scope_id().with(("hr-fx-lock", l.id.0, index)), Sense::click());
    let icon = Rect::from_center_size(slot.center(), vec2(crate::layer_row_ui::LOCK_W, crate::layer_row_ui::LOCK_W));
    if locked == lockable {
        crate::layer_row_ui::paint_filled_lock(ui.painter(), slot.center(), 15.0, t.accent);
    } else if locked > 0 {
        crate::icons::paint(ui, icon, "lock", 15.0, t.accent);
    } else {
        crate::icons::paint(ui, icon, "lock-open", 15.0, if resp.hovered() { t.text_dim } else { t.text_faint.gamma_multiply(0.5) });
    }
    if resp.clicked() {
        let mut p = json!({"layer": l.id.0});
        if let Some(i) = index {
            p["index"] = json!(i);
        }
        actions.push(("layer.effects.setLocked".into(), p));
    }
    let tip = match (index, locked == lockable) {
        (Some(_), true) => tl!("Unlock effect"),
        (Some(_), false) => tl!("Lock effect: its settings, blending and place can't change"),
        (None, true) => tl!("Unlock all effects"),
        (None, false) => tl!("Lock all effects"),
    };
    resp.on_hover_text(tip).widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, locked == lockable, tip));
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
