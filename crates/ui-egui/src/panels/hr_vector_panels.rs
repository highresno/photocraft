//! fork: the Align and Merge Shapes panels (UPSTREAM.md › Merge Shapes panel). Ordinary dockable
//! panels (Window › Align, Window › Merge Shapes), in Pixel and Vector mode alike. Align runs the
//! existing `layer.align.*` / `layer.distribute.*` commands; Merge Shapes runs
//! `vector.pathfinder` (Vector's Pathfinder) on the selected vector shapes or Vector layer.

use photocraft_doc::LayerContent;
use serde_json::json;

use crate::theme::Tokens;
use crate::{PhotocraftApp, icons};

/// (op, icon, label) of the Shape Modes row.
const SHAPE_MODES: [(&str, &str, &str); 4] = [
    ("unite", "path-op-combine", "Unite"),
    ("minusFront", "path-op-subtract", "Minus Front"),
    ("intersect", "path-op-intersect", "Intersect"),
    ("exclude", "path-op-exclude", "Exclude"),
];

/// (op, icon, label) of the Pathfinders row.
const PATHFINDERS: [(&str, &str, &str); 6] = [
    ("divide", "path-op-divide", "Divide"),
    ("trim", "path-op-trim", "Trim"),
    ("merge", "path-op-merge", "Merge"),
    ("crop", "path-op-crop", "Crop"),
    ("outline", "path-op-outline", "Outline"),
    ("minusBack", "path-op-minus-back", "Minus Back"),
];

/// How many vector shapes Merge Shapes would take: the selected ones, and those inside a selected
/// Vector layer.
fn shape_count(app: &PhotocraftApp) -> usize {
    let Some(d) = app.session.active() else { return 0 };
    let sel = d.selected_layers();
    d.doc
        .walk()
        .into_iter()
        .filter(|(_, _, l)| matches!(l.content, LayerContent::Shape(_)))
        .filter(|(_, _, l)| sel.contains(&l.id) || photocraft_engine::hr_vector_layer::owner(&d.doc, l.id).is_some_and(|v| sel.contains(&v)))
        .count()
}

fn run(app: &mut PhotocraftApp, id: &str, params: serde_json::Value) {
    if let Err(e) = app.run(id, params) {
        app.ui.status = e;
        app.ui.status_error = true;
    }
}

fn row(app: &mut PhotocraftApp, ui: &mut egui::Ui, items: &[(&str, &str, &str)], enabled: bool) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
        for (op, icon, label) in items {
            let tip = tl!(label);
            if ui.add_enabled_ui(enabled, |ui| icons::button_with_icon_size(ui, icon, 30.0, 20.0, false, tip)).inner.clicked() {
                run(app, "vector.pathfinder", json!({ "op": op }));
            }
        }
    });
}

/// Window › Merge Shapes.
pub(crate) fn merge_shapes_panel(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let t = Tokens::get(ui.ctx());
    let enabled = shape_count(app) >= 2;
    crate::widgets::section_label(ui, tl!("Shape Modes"));
    row(app, ui, &SHAPE_MODES, enabled);
    ui.add_space(4.0);
    crate::widgets::section_label(ui, tl!("Pathfinders"));
    row(app, ui, &PATHFINDERS, enabled);
    if !enabled {
        ui.add_space(4.0);
        ui.label(egui::RichText::new(tl!("Select two or more vector shapes, or a Vector layer.")).size(11.5).color(t.text_dim));
    }
}

/// Window › Align.
pub(crate) fn align_panel(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    for (title, items) in [(tl!("Align"), &crate::tools::align_bar::ALIGN), (tl!("Distribute"), &crate::tools::align_bar::DISTRIBUTE)] {
        crate::widgets::section_label(ui, title);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
            for (cmd, icon, label) in items.iter() {
                let tip = format!("{title}: {}", tl!(label));
                let on = app.session.is_enabled(cmd);
                if ui.add_enabled_ui(on, |ui| icons::button_with_icon_size(ui, icon, 30.0, 20.0, false, &tip)).inner.clicked() {
                    run(app, cmd, json!({}));
                }
            }
        });
        ui.add_space(4.0);
    }
}
