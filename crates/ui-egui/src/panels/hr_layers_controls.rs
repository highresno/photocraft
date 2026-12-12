//! fork(layers-panel): the Layers panel's two views and shy layers (UPSTREAM.md › Shy layers).
//!
//! A button beside the Finder's type menu switches the list between **Standard** (the normal
//! rows) and **Controls**: rows keep only the layer itself (thumbnail and name), the right side
//! (lock, kind, effects, blend icon) and the effects lists go away, and the eye column holds
//! per-layer switches instead. Today that is Shy; later switches go in [`switch_column`].
//!
//! Shy only changes the stack, never what the canvas shows: in Standard view a shy layer (with
//! everything inside it) folds into a thin line, consecutive shy layers share one line, and a
//! click on the line unfolds them until it is clicked again. While searching or filtering, shy
//! layers show as usual. The view lives in `LayersPanelOptions::hr_controls` (saved), so the
//! control channel can read and set it; the shy flag is `layer.setShy`, saved in the file.

use std::collections::HashSet;

use egui::{Color32, Painter, Rect, Response, Sense, Stroke, pos2, vec2};
use photocraft_doc::Layer;
use serde_json::{Value, json};

use crate::PhotocraftApp;
use crate::theme::Tokens;

/// Whether the list shows the Controls view.
pub(crate) fn on(app: &PhotocraftApp) -> bool {
    app.ui.layers_panel_options.hr_controls
}

/// The Standard / Controls switch on the Finder line: a square button, lit while Controls is on.
pub(crate) fn view_button(app: &mut PhotocraftApp, ui: &mut egui::Ui, t: &Tokens, side: f32) {
    let controls = on(app);
    let (rect, resp) = ui.allocate_exact_size(vec2(side, side), Sense::click());
    super::hr_layers_finder::field_box(ui, t, rect, resp.hovered());
    if controls {
        ui.painter().rect_filled(rect.shrink(1.0), t.radius_sm, t.accent.gamma_multiply(0.3));
    }
    let tint = if controls || resp.hovered() { t.text } else { t.text_dim };
    crate::icons::paint(ui, rect, "sliders-horizontal", 14.0, tint);
    let tip = if controls { tl!("Controls view: click for Standard view") } else { tl!("Standard view: click for Controls view (shy layers)") };
    let resp = resp.on_hover_text(tip);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, controls, tl!("Controls view")));
    if resp.clicked() {
        app.ui.layers_panel_options.hr_controls = !controls;
        crate::layers_panel_ui::persist_options(app);
    }
}

/// Width the view button takes on the Finder line (with its gap), so the count makes room.
pub(crate) fn view_button_width(side: f32, gap: f32) -> f32 {
    side + gap
}

/// The Controls view's eye column: the row's switches (today only Shy). Takes the whole column's
/// clicks, like the eye, so a click never selects the row.
pub(crate) fn switch_column(ui: &mut egui::Ui, l: &Layer, cell: Rect, actions: &mut Vec<(String, Value)>) -> Response {
    let t = Tokens::get(ui.ctx());
    let resp = ui.interact(cell, ui.scope_id().with(("hr-shy", l.id.0)), Sense::click());
    let color = if l.hr_shy {
        t.accent
    } else if resp.hovered() {
        t.text_dim
    } else {
        t.text_faint.gamma_multiply(0.7)
    };
    paint_shy(ui.painter(), cell.center(), l.hr_shy, color);
    let tip = if l.hr_shy { tl!("Shy: folded in the Standard view. Click to unshy") } else { tl!("Click to make shy (folds in the Standard view)") };
    let resp = resp.on_hover_text(tip);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, l.hr_shy, tl!("Shy")));
    if resp.clicked() {
        actions.push((photocraft_engine::cmd::hr_shy_cmds::ID.into(), json!({"layer": l.id.0, "shy": !l.hr_shy})));
    }
    resp
}

/// The shy mark: a small head peeking over a wall. Shy sinks it, so only the top of the head
/// and the eyes show above the wall.
fn paint_shy(p: &Painter, c: egui::Pos2, shy: bool, color: Color32) {
    let stroke = Stroke::new(1.4, color);
    let wall = c.y + 3.5;
    let r = 4.5;
    let head = if shy { pos2(c.x, wall + 1.0) } else { pos2(c.x, wall - 2.5) };
    // The head's arc above the wall, as a short polyline.
    let pts: Vec<_> = (0..=12)
        .map(|i| {
            let a = std::f32::consts::PI * (i as f32 / 12.0);
            pos2(head.x - r * a.cos(), head.y - r * a.sin())
        })
        .filter(|q| q.y <= wall)
        .collect();
    p.add(egui::Shape::line(pts, stroke));
    let eye_y = head.y - r * 0.45;
    for dx in [-1.7f32, 1.7] {
        p.circle_filled(pos2(c.x + dx, eye_y.min(wall - 1.2)), 0.9, color);
    }
    p.line_segment([pos2(c.x - 7.0, wall), pos2(c.x + 7.0, wall)], stroke);
    // Hands on the wall.
    for dx in [-5.5f32, 5.5] {
        p.line_segment([pos2(c.x + dx, wall - 1.6), pos2(c.x + dx, wall)], stroke);
    }
}

/// Whether shy layers fold in this frame: Standard view, not searching or filtering.
pub(crate) fn folding(app: &PhotocraftApp) -> bool {
    !on(app) && !super::hr_layers_finder::active(app)
}

/// For each row, whether it folds away as shy: it is shy or inside a shy group. All false when
/// nothing folds. `rows` are in panel order with their depths.
pub(crate) fn shy_rows(app: &PhotocraftApp, rows: &[(usize, &Layer)]) -> Vec<bool> {
    if !folding(app) {
        return vec![false; rows.len()];
    }
    let mut stack: Vec<(usize, bool)> = Vec::new();
    rows.iter()
        .map(|&(depth, l)| {
            while stack.last().is_some_and(|&(d, _)| d >= depth) {
                stack.pop();
            }
            let inside = stack.iter().any(|&(_, s)| s);
            let shy = l.hr_shy || inside;
            stack.push((depth, shy));
            shy
        })
        .collect()
}

fn open_id() -> egui::Id {
    egui::Id::unique("hr-shy-open-runs")
}

/// Height of a folded shy line.
const LINE_H: f32 = 7.0;

/// The line a run of shy layers folds into, keyed by the run's first layer. `count` is how many
/// shy layers it holds. Returns whether the run is unfolded (a click toggles it, for this session).
pub(crate) fn shy_line(ui: &mut egui::Ui, first: u64, count: usize) -> bool {
    let ctx = ui.ctx().clone();
    let mut open: HashSet<u64> = ctx.data(|d| d.get_temp(open_id())).unwrap_or_default();
    let is_open = open.contains(&first);
    let t = Tokens::get(&ctx);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), LINE_H), Sense::click());
    let hovered = resp.hovered();
    let color = if hovered || is_open { t.accent } else { t.text_faint.gamma_multiply(0.8) };
    let y = rect.center().y;
    let x0 = rect.left() + 6.0;
    let x1 = rect.right() - 6.0;
    let w = if hovered { 2.0 } else { 1.5 };
    ui.painter().line_segment([pos2(x0, y), pos2(x1, y)], Stroke::new(w, color));
    let n = count.to_string();
    let tip = if is_open {
        crate::i18n::fmt(tl!("{n} shy layers shown. Click to fold them"), &[("n", &n)])
    } else {
        crate::i18n::fmt(tl!("{n} shy layers. Click to show them"), &[("n", &n)])
    };
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip.clone());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, is_open, tip.clone()));
    if resp.clicked() {
        if is_open {
            open.remove(&first);
        } else {
            open.insert(first);
        }
        ctx.data_mut(|d| d.insert_temp(open_id(), open));
        return !is_open;
    }
    is_open
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_doc::LayerContent;

    fn raster(name: &str, shy: bool) -> Layer {
        let mut l = Layer::raster(name, photocraft_color::PixelFormat::GRAY8);
        l.hr_shy = shy;
        l
    }

    #[test]
    fn a_shy_group_folds_its_contents_and_controls_view_folds_nothing() {
        let mut app = PhotocraftApp::new(photocraft_engine::Session::new(), crate::Services::default());
        let g = {
            let mut g = Layer::group("G", vec![]);
            g.hr_shy = true;
            g
        };
        assert!(matches!(g.content, LayerContent::Group(_)));
        let (a, b, c) = (raster("in group", false), raster("after", false), raster("shy", true));
        let rows = vec![(0, &g), (1, &a), (0, &b), (0, &c)];
        assert_eq!(shy_rows(&app, &rows), vec![true, true, false, true]);
        app.ui.layers_panel_options.hr_controls = true;
        assert_eq!(shy_rows(&app, &rows), vec![false; 4]);
    }
}
