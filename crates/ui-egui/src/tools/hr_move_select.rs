//! fork: Move tool like Vector's Selection tool (UPSTREAM.md › Move tool transform box, and
//! › Move tool like Vector's Selection tool).
//!
//! Auto-Select picks the outermost group by default, as a click in Vector or Illustrator selects
//! the whole group. A double-click on a layer inside a group then selects that layer by itself,
//! the way a double-click enters the group there.
//!
//! The Move tool is Vector's Selection tool on every layer and in both toolbar modes (Magnus,
//! 2026-12-05, like Affinity): a click always picks what is under it, as a whole object (a group
//! as a whole; Auto-Select and its target are gone from the options bar, ⌘/Ctrl does not turn
//! picking off), objects inside a Vector layer are picked one by one, a thin stroke is hit a few
//! pixels around its path, and hovering outlines a shape's own path. Selected pixels still float
//! and move on a raster layer in Pixel mode; with the Vector toolbar or a vector active they never
//! do.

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
        app.run("layer.pickAt", json!({"x": d[0], "y": d[1], "target": target, "select": false, "moveAutoSelect": true, "tolerance": tol}))
            .ok()
            .and_then(|v| v["layer"].as_u64())
    };
    // fork: Illustrator's isolation mode (UPSTREAM.md › Select behind and isolation mode): a
    // double-click on a group isolates it (everything else dims and can't be picked) and picks
    // the object clicked inside; a double-click on nothing leaves isolation.
    let Some(group) = probe(app, "group") else {
        return isolation::exit(app);
    };
    let is_group = app.session.active().and_then(|st| st.doc.layer(LayerId(group))).is_some_and(|l| l.is_group());
    if is_group {
        isolation::enter(app, LayerId(group));
        return app.run("layer.pickAt", json!({"x": d[0], "y": d[1], "target": "group", "mode": "replace", "moveAutoSelect": true, "tolerance": tol})).is_ok();
    }
    let Some(layer) = probe(app, "layer") else { return false };
    if layer == group {
        return false;
    }
    app.run("layer.pickAt", json!({"x": d[0], "y": d[1], "target": "layer", "mode": "replace", "moveAutoSelect": true, "tolerance": tol})).is_ok()
}

/// fork: isolation mode (UPSTREAM.md › Select behind and isolation mode). The isolated group is
/// kept by the engine (`pick_cmds::set_isolation`), so picks and marquees stay inside it.
pub(crate) mod isolation {
    use egui::{Color32, Pos2, Rect, Stroke};
    use photocraft_doc::{Document, LayerId};

    use crate::PhotocraftApp;

    pub(crate) fn enter(app: &mut PhotocraftApp, group: LayerId) {
        if let Some(st) = app.session.active() {
            photocraft_engine::pick_cmds::set_isolation(st.doc.id, Some(group));
        }
    }

    /// Leaves isolation mode. True when it was on.
    pub(crate) fn exit(app: &mut PhotocraftApp) -> bool {
        let Some(st) = app.session.active() else { return false };
        let on = photocraft_engine::pick_cmds::isolated(&st.doc).is_some();
        photocraft_engine::pick_cmds::set_isolation(st.doc.id, None);
        on
    }

    /// The isolated group's name, while isolation mode is on in the active document.
    pub(crate) fn name(app: &PhotocraftApp) -> Option<String> {
        let st = app.session.active()?;
        let g = photocraft_engine::pick_cmds::isolated(&st.doc)?;
        st.doc.layer(g).map(|l| l.name.clone())
    }

    /// Dims everything outside the isolated group's bounds, as Illustrator dims what is not
    /// isolated, and frames the group.
    pub(crate) fn draw(painter: &egui::Painter, to_scr: &dyn Fn([f64; 2]) -> Pos2, doc: &Document, accent: Color32) {
        let Some(g) = photocraft_engine::pick_cmds::isolated(doc).and_then(|g| doc.layer(g)) else { return };
        let canvas = doc.bounds();
        let r = photocraft_compose::layer_bounds(g, canvas);
        let scr = |x: i32, y: i32| to_scr([f64::from(x), f64::from(y)]);
        let page = Rect::from_two_pos(scr(canvas.x0, canvas.y0), scr(canvas.x1, canvas.y1));
        let veil = Color32::from_rgba_unmultiplied(255, 255, 255, 140);
        if r.is_empty() {
            painter.rect_filled(page, 0.0, veil);
            return;
        }
        let inner = Rect::from_two_pos(scr(r.x0, r.y0), scr(r.x1, r.y1));
        for part in [
            Rect::from_min_max(page.min, Pos2::new(page.max.x, inner.min.y)),
            Rect::from_min_max(Pos2::new(page.min.x, inner.max.y), page.max),
            Rect::from_min_max(Pos2::new(page.min.x, inner.min.y), Pos2::new(inner.min.x, inner.max.y)),
            Rect::from_min_max(Pos2::new(inner.max.x, inner.min.y), Pos2::new(page.max.x, inner.max.y)),
        ] {
            let part = part.intersect(page);
            if part.is_positive() {
                painter.rect_filled(part, 0.0, veil);
            }
        }
        painter.rect_stroke(inner, 0.0, Stroke::new(1.0, accent.gamma_multiply(0.7)), egui::StrokeKind::Outside);
    }
}

/// Is the work vector now (selected pixels never float): the Vector toolbar is shown, or the active
/// layer is a vector shape, a Vector layer or inside one.
pub(crate) fn vector_like(app: &PhotocraftApp) -> bool {
    if app.ui.tool_options.hr_vector_toolbar {
        return true;
    }
    let Some(st) = app.session.active() else { return false };
    st.active_layer
        .and_then(|id| st.doc.layer(id).map(|l| (id, l)))
        .is_some_and(|(id, l)| matches!(l.content, LayerContent::Shape(_)) || photocraft_engine::hr_vector_layer::owner(&st.doc, id).is_some())
}

/// Does a Move-tool press pick the layer under it (`command`: ⌘/Ctrl held)? Always, as Vector's
/// Selection tool does; upstream's Auto-Select option is not asked.
pub(crate) fn auto_selects(_app: &PhotocraftApp, _command: bool) -> bool {
    true
}

/// What a pick selects: always the object ("group": a group as a whole, a shape in a Vector
/// layer by itself), as in Vector.
pub(crate) fn target(_app: &PhotocraftApp) -> String {
    "group".into()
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
            // fork: the drawn shapes, not a live vector effect's result (UPSTREAM.md › More live vector effects).
            LayerContent::Shape(_) if photocraft_engine::cmd::hr_vector_fx::is_generated(l) => {}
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
