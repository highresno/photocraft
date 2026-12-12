//! fork(vector-tools): Linked Duplicate in the UI (UPSTREAM.md › Linked Duplicate): the link badge on a linked
//! shape's Layers row, the faint outline of the other copies on the canvas, and Properties ›
//! Transform's Follow Position and Reset Position. The rule itself is the engine's
//! (`photocraft_engine::cmd::hr_linked`).

use egui::{Rect, Stroke, pos2};
use photocraft_doc::{Document, Layer, LayerContent, LayerId};
use photocraft_engine::cmd::hr_linked;
use serde_json::{Value, json};

use crate::PhotocraftApp;
use crate::canvas::ViewXform;
use crate::theme::{ROW_GAP, Tokens};

/// How many copies share `l`'s geometry (0 when it is not linked).
pub(crate) fn count(doc: &Document, l: &Layer) -> usize {
    if hr_linked::link_of(l).is_none() { 0 } else { hr_linked::copies(doc, l.id).len() }
}

/// The row's link icon and "×N" just right of the name, when the shape is linked.
pub(crate) fn row_badge(ui: &egui::Ui, painter: &egui::Painter, doc: &Document, l: &Layer, (name, name_right, row): (Option<Rect>, f32, Rect)) {
    let n = count(doc, l);
    if n < 2 {
        return;
    }
    let t = Tokens::get(ui.ctx());
    let size = crate::layer_row_ui::ICON_W;
    let x = name.map_or(row.left(), |r| r.right()) + 4.0;
    let text = painter.layout_no_wrap(format!("×{n}"), egui::FontId::proportional(11.0), t.text_faint);
    if x + size + 2.0 + text.size().x > name_right {
        return;
    }
    let icon = Rect::from_center_size(pos2(x + size / 2.0, row.center().y), egui::vec2(size, size));
    crate::icons::paint(ui, icon, "link", 12.0, t.text_faint);
    painter.galley(pos2(icon.right() + 2.0, row.center().y - text.size().y / 2.0), text, t.text_faint);
}

/// The shapes the selection holds: selected shapes, and the shapes in selected Vector layers.
fn selected_shapes(app: &PhotocraftApp) -> Vec<LayerId> {
    let Some(st) = app.session.active() else { return Vec::new() };
    let sel = st.selected_layers();
    st.doc
        .walk()
        .into_iter()
        .filter(|(_, _, l)| matches!(l.content, LayerContent::Shape(_)))
        .filter(|(_, _, l)| sel.contains(&l.id) || photocraft_engine::hr_vector_layer::owner(&st.doc, l.id).is_some_and(|v| sel.contains(&v)))
        .map(|(_, _, l)| l.id)
        .collect()
}

/// The other copies of the selected linked shapes, outlined faintly on the canvas: an edit here
/// changes them too.
pub(crate) fn draw_siblings(app: &PhotocraftApp, painter: &egui::Painter, xf: &ViewXform, idx: usize) {
    if app.session.active_index() != Some(idx) {
        return;
    }
    let Some(st) = app.session.active() else { return };
    let picked = selected_shapes(app);
    let mut others: Vec<LayerId> = Vec::new();
    for id in &picked {
        for c in hr_linked::copies(&st.doc, *id) {
            if !picked.contains(&c) && !others.contains(&c) {
                others.push(c);
            }
        }
    }
    if others.is_empty() {
        return;
    }
    let t = Tokens::get(painter.ctx());
    let stroke = Stroke::new(1.0, t.accent.gamma_multiply(0.5));
    let tol = 0.5 / f64::from(app.point_zoom().max(0.01));
    for id in others {
        let Some(l) = st.doc.layer(id) else { continue };
        let LayerContent::Shape(sh) = &l.content else { continue };
        for pl in photocraft_vector::flatten::flatten_path(&sh.path, tol) {
            let pts: Vec<egui::Pos2> = pl.pts.iter().map(|(x, y)| xf.to_screen(*x as f32, *y as f32)).collect();
            painter.add(if pl.closed { egui::Shape::closed_line(pts, stroke) } else { egui::Shape::line(pts, stroke) });
        }
    }
}

/// Properties › Transform rows for a linked shape: Follow Position and Reset Position.
pub(crate) fn rows(app: &PhotocraftApp, ui: &mut egui::Ui, layer: &Layer, run: &mut Vec<(String, Value)>) {
    let Some(st) = app.session.active() else { return };
    let n = count(&st.doc, layer);
    if n < 2 {
        return;
    }
    let free = hr_linked::free_of(layer).is_some();
    let mut follow = !free;
    ui.horizontal(|ui| {
        let r = crate::widgets::toggle(ui, &mut follow, tl!("Follow Position"));
        if r.on_hover_text(tl!("Moves, scales and turns with its linked copies. Off: move this copy alone; its points stay shared.")).changed() {
            run.push((hr_linked::FOLLOW_ID.into(), json!({"layer": layer.id.0, "follow": follow})));
        }
        let reset = ui.add_enabled_ui(free, |ui| crate::widgets::secondary_button(ui, tl!("Reset Position"), 0.0)).inner;
        if reset.on_hover_text(tl!("Back onto its linked copies, following them again")).clicked() {
            run.push((hr_linked::FOLLOW_ID.into(), json!({"layer": layer.id.0, "follow": true})));
        }
    });
    crate::panels::hr_vector_panels::hint(ui, &format!("{} ×{n}", tl!("Linked shape: editing its points changes every copy")));
    ui.add_space(ROW_GAP);
}
