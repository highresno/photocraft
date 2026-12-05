//! fork: Move tool like Vector's Selection tool (UPSTREAM.md › Move tool transform box, and
//! › Move tool like Vector's Selection tool).
//!
//! Auto-Select picks the outermost group by default, as a click in Vector or Illustrator selects
//! the whole group. A double-click on a layer inside a group then selects that layer by itself,
//! the way a double-click enters the group there.
//!
//! With the Vector toolbar shown, or a vector shape or Vector layer active, the Move tool is
//! Vector's Selection tool outright: a click always picks what is under it (Auto-Select and its
//! target are not asked; ⌘/Ctrl does not turn it off), objects inside a Vector layer are picked one
//! by one (a group in it as a whole), a thin stroke is hit a few pixels around its path, hovering
//! outlines a shape's own path, and selected pixels never float. Pixel mode on raster layers keeps
//! the Move tool as it was.

use photocraft_doc::{LayerContent, LayerId};
use serde_json::json;

use crate::PhotocraftApp;

/// A Move-tool double-click at document point `d`: when Auto-Select picks groups and the layer
/// under the pointer sits in one, select that layer alone. True when it did.
pub(crate) fn double_click(app: &mut PhotocraftApp, d: [f64; 2]) -> bool {
    if !auto_selects(app, false) || target(app) != "group" {
        return false;
    }
    let tol = tolerance(app);
    let probe = |app: &mut PhotocraftApp, target: &str| {
        app.run("layer.pickAt", json!({"x": d[0], "y": d[1], "target": target, "select": false, "moveAutoSelect": true, "tolerance": tol})).ok().and_then(|v| v["layer"].as_u64())
    };
    let (Some(layer), Some(group)) = (probe(app, "layer"), probe(app, "group")) else { return false };
    if layer == group {
        return false;
    }
    app.run("layer.pickAt", json!({"x": d[0], "y": d[1], "target": "layer", "mode": "replace", "moveAutoSelect": true, "tolerance": tol})).is_ok()
}

/// Is the Move tool Vector's Selection tool now: the Vector toolbar is shown, or the active layer
/// is a vector shape, a Vector layer or inside one.
pub(crate) fn vector_like(app: &PhotocraftApp) -> bool {
    if app.ui.tool_options.hr_vector_toolbar {
        return true;
    }
    let Some(st) = app.session.active() else { return false };
    st.active_layer.and_then(|id| st.doc.layer(id).map(|l| (id, l))).is_some_and(|(id, l)| {
        matches!(l.content, LayerContent::Shape(_)) || photocraft_engine::hr_vector_layer::owner(&st.doc, id).is_some()
    })
}

/// Does a Move-tool press pick the layer under it (`command`: ⌘/Ctrl held)? Always when
/// [`vector_like`]; else Auto-Select, which ⌘ reverses.
pub(crate) fn auto_selects(app: &PhotocraftApp, command: bool) -> bool {
    vector_like(app) || app.ui.tool_options.move_auto_select != command
}

/// What a pick selects: "group" (the object) when [`vector_like`], else the Auto-Select target.
pub(crate) fn target(app: &PhotocraftApp) -> String {
    if vector_like(app) { "group".into() } else { app.ui.tool_options.move_target.clone() }
}

/// How near (document px) a shape's path a press still picks it: 4 screen points, as Vector.
pub(crate) fn tolerance(app: &PhotocraftApp) -> f64 {
    4.0 / f64::from(app.point_zoom().max(0.01))
}

/// Outline the shapes of hovered layer `id` along their own paths instead of a box, as Vector
/// highlights the object under the pointer. False (draw the box) when `id` holds anything but
/// vector shapes.
pub(crate) fn draw_hover_paths(app: &PhotocraftApp, painter: &egui::Painter, xf: &crate::canvas::ViewXform, id: LayerId, color: egui::Color32) -> bool {
    let Some(st) = app.session.active() else { return false };
    let Some(prefix) = st.doc.path_of(id) else { return false };
    let rows = st.doc.walk();
    let mut paths = Vec::new();
    for (at, _, l) in rows.iter().filter(|(at, _, _)| at.starts_with(&prefix)) {
        if !st.doc.shown_at(at) {
            continue;
        }
        match &l.content {
            LayerContent::Shape(sh) => paths.push(&sh.path),
            LayerContent::Group(_) => {}
            _ => return false,
        }
    }
    if paths.is_empty() {
        return false;
    }
    let tol = 0.5 / f64::from(app.point_zoom().max(0.01));
    let stroke = egui::Stroke::new(1.5, color);
    for path in paths {
        for pl in photocraft_vector::flatten::flatten_path(path, tol) {
            let pts: Vec<egui::Pos2> = pl.pts.iter().map(|(x, y)| xf.to_screen(*x as f32, *y as f32)).collect();
            if pl.closed {
                painter.add(egui::Shape::closed_line(pts, stroke));
            } else {
                painter.add(egui::Shape::line(pts, stroke));
            }
        }
    }
    true
}
