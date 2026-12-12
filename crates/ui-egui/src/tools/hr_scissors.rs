//! fork(vector-tools): the Scissors tool, as in Vector / Illustrator (UPSTREAM.md › Scissors tool). A click on a
//! segment or an anchor of the active path (the selected vector shape, vector mask or Work Path)
//! cuts it there with `path.cut`: a closed path opens, an open one splits in two. Hover shows
//! where the cut goes.

use egui::{Color32, Pos2};
use photocraft_vector::edit::Hit;
use serde_json::json;

use crate::PhotocraftApp;
use crate::canvas::ToolEvent;
use crate::direct_select::DirectSelection;
use crate::state::Tool;

pub(crate) fn pointer(app: &mut PhotocraftApp, ev: ToolEvent) {
    let ToolEvent::Down { x, y, .. } = ev else { return };
    let Some((r, _, hit)) = crate::direct_select::hit_active(app, [x, y]) else {
        app.ui.status = tl!("Scissors: click on a segment or anchor of the selected vector shape or path.").into();
        app.ui.status_error = true;
        return;
    };
    let mut params = match hit {
        Hit::Segment([s, k], t) => json!({"subpath": s, "knot": k, "t": t}),
        Hit::Anchor([s, k]) => json!({"subpath": s, "knot": k}),
        Hit::Handle(..) => {
            app.ui.status = tl!("Scissors: click on a segment or anchor, not a handle.").into();
            app.ui.status_error = true;
            return;
        }
    };
    if let (Some(o), Some(t)) = (params.as_object_mut(), r.params(app).as_object()) {
        o.extend(t.clone());
    }
    match app.run("path.cut", params) {
        // The anchors shift: a Direct Selection on this path would point at the wrong ones.
        Ok(_) => app.ui.direct_selection = DirectSelection { target: Some(r), ..Default::default() },
        Err(e) => {
            app.ui.status = e;
            app.ui.status_error = true;
        }
    }
}

pub(crate) fn draw(app: &PhotocraftApp, painter: &egui::Painter, to_scr: &dyn Fn([f64; 2]) -> Pos2, accent: Color32) {
    if app.ui.tool != Tool::Scissors {
        return;
    }
    let Some(p) = app.hover_doc else { return };
    if let Some((_, path, hit)) = crate::direct_select::hit_active(app, p)
        && !matches!(hit, Hit::Handle(..))
    {
        crate::anchor_tools::draw_hit(painter, to_scr, accent, &path, hit);
    }
}
