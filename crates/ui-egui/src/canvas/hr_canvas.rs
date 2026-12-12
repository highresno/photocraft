//! fork(artboards): the shell's view of "the canvas" (UPSTREAM.md › The active artboard is the canvas): the
//! active artboard of a document, from the engine's `artboard_cmds::hr_canvas`. Rulers, grid,
//! guides, Info and Properties ask here instead of reading `doc.size`.

use photocraft_doc::{Document, LayerId};
use photocraft_engine::artboard_cmds::hr_canvas;
use photocraft_geom::Rect;

use crate::PhotocraftApp;

/// The active layer of `doc`'s open document (it may not be the active document: a split view).
fn active_layer(app: &PhotocraftApp, doc: &Document) -> Option<LayerId> {
    app.session.documents().iter().find(|d| d.doc.id == doc.id).and_then(|d| d.active_layer)
}

/// The canvas rect of `doc` in document pixels: its active artboard, else the document.
pub fn rect(app: &PhotocraftApp, doc: &Document) -> Rect {
    hr_canvas::rect(doc, active_layer(app, doc))
}

/// The canvas rect of the active document.
pub fn active_rect(app: &PhotocraftApp) -> Option<Rect> {
    hr_canvas::rect_of(&app.session)
}

/// The rulers' zero point of `doc` in document pixels.
pub fn ruler_zero(app: &PhotocraftApp, doc: &Document) -> [f64; 2] {
    hr_canvas::ruler_zero(doc, active_layer(app, doc))
}

/// The canvas's top-left corner of `doc`: where X/Y fields count from.
pub fn corner(app: &PhotocraftApp, doc: &Document) -> [f64; 2] {
    hr_canvas::corner(doc, active_layer(app, doc))
}

/// Whether document point `p` lies on the pasteboard: off every artboard while the model is on,
/// else outside the document's canvas (upstream). Right-click menus, the Magic Wand's deselect
/// click and Free Transform's outside click ask this (fix round J1b, 2026-12-12).
pub fn on_pasteboard(doc: &Document, p: [f64; 2]) -> bool {
    if !p.iter().all(|v| v.is_finite()) {
        return false;
    }
    if photocraft_engine::artboard_cmds::hr_model::enabled() && doc.has_artboards() {
        return photocraft_engine::artboard_cmds::hr_model::board_at(doc, p[0], p[1]).is_none();
    }
    let b = doc.bounds();
    !(p[0] >= f64::from(b.x0) && p[1] >= f64::from(b.y0) && p[0] < f64::from(b.x1) && p[1] < f64::from(b.y1))
}

/// The canvas size `[w, h]` of `doc` in pixels.
pub fn size(app: &PhotocraftApp, doc: &Document) -> [f64; 2] {
    hr_canvas::size(doc, active_layer(app, doc))
}
