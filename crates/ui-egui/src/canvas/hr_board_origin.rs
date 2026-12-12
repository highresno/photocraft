//! fork(artboards): artboards past the top and left (UPSTREAM.md › Artboards past the top and left).
//!
//! The canvas starts at (0, 0), so an artboard moved or added above or left of it moves the whole
//! document right/down (`artboard_cmds::fit_canvas`) and adds the shift to
//! `Document::hr_origin`. The view keeps showing the same spot by moving its centre by the same
//! amount, also when undo or redo brings the old coordinates back. Without this the boards
//! seemed stuck: a board dragged up or left landed back where it was on screen while everything
//! else jumped.

use photocraft_doc::Document;

use crate::state::View;

/// Move `view` with any change of `doc`'s origin since this viewport last showed it.
pub(crate) fn follow(ctx: &egui::Context, view: &mut View, doc: &Document) {
    let id = egui::Id::unique(("hr-board-origin", ctx.viewport_id(), doc.id.0));
    let now = doc.hr_origin;
    let before = ctx.data(|d| d.get_temp::<[i64; 2]>(id));
    ctx.data_mut(|d| d.insert_temp(id, now));
    // First sight of the document in this viewport: nothing to follow yet.
    let Some(before) = before.filter(|b| *b != now) else { return };
    let (dx, dy) = ((now[0] - before[0]) as f32, (now[1] - before[1]) as f32);
    let shift = |c: &mut [f32; 2]| {
        c[0] += dx;
        c[1] += dy;
    };
    shift(&mut view.center);
    if let Some((_, c)) = view.display_camera.as_mut() {
        shift(c);
    }
    if let Some(t) = view.zoom_transition.as_mut() {
        shift(&mut t.from.1);
        shift(&mut t.target.1);
    }
    if let Some((d, _)) = view.zoom_anchor.as_mut() {
        d[0] += f64::from(dx);
        d[1] += f64::from(dy);
    }
}

/// An artboard document never re-centres when its canvas grows or shrinks: the canvas is only
/// the area round the boards, and [`follow`] keeps the view on the same spot.
pub(crate) fn keeps_centre(doc: &Document) -> bool {
    photocraft_engine::artboard_cmds::hr_model::enabled() && doc.has_artboards()
}
