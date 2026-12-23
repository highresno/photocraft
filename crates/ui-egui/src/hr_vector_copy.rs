//! fork(smart-objects-io): Edit › Copy of vector shapes puts them on the OS clipboard as vector art too (UPSTREAM.md
//! › Copy vector art).
//!
//! When the copied layers (no pixel selection; Copy Full Layers ignores one) are all vector shapes, Vector layers or groups of
//! shapes, the image Copy put on the clipboard gets their SVG and PDF next to it, the formats
//! Vector and Illustrator put there themselves. Pasting in Vector or Illustrator then gives
//! editable shapes; Photo's own Paste keeps pasting its internal copy.
//!
//! The same Copy adds the art as an After Effects shape plan (`Imagine.AEShapes`, see
//! `photocraft_engine::hr_ae_shapes`) for Magnus's Vector Paste panel (UPSTREAM.md › Copy vector
//! art for After Effects). Other apps ignore that format.

use std::sync::Arc;

use photocraft_doc::{Document, Layer, LayerContent};
use photocraft_engine::hr_ae_shapes::{self, Board};

use crate::PhotocraftApp;

/// Deepest group nesting looked into.
const MAX_DEPTH: usize = 32;

/// Is `l` a vector shape, or a group (a Vector layer too) holding only vector shapes?
fn is_vector(l: &Layer, depth: usize) -> bool {
    match &l.content {
        LayerContent::Shape(_) => true,
        LayerContent::Group(g) => depth < MAX_DEPTH && !g.children.is_empty() && g.children.iter().all(|c| is_vector(c, depth + 1)),
        _ => false,
    }
}

/// A document with only the copied vector layers, in their stacking order, and the artboard they
/// came from (the canvas when none), or `None` when the copy is not all vector. `full`: Copy Full
/// Layers, which ignores a pixel selection.
fn vector_document(app: &PhotocraftApp, full: bool) -> Option<(Document, Board)> {
    let st = app.session.active()?;
    if st.doc.selection.is_some() && !full {
        return None;
    }
    let mut ids = photocraft_engine::layer_multi_cmds::selected(&app.session);
    if ids.is_empty() {
        ids.extend(st.active_layer);
    }
    let mut picked: Vec<Vec<usize>> = Vec::new();
    let mut layers = Vec::new();
    let mut board = None;
    for (path, _, l) in st.doc.walk() {
        if !ids.contains(&l.id) || picked.iter().any(|p| path.starts_with(p)) {
            continue;
        }
        if !is_vector(l, 0) {
            return None;
        }
        let mut l = l.clone();
        l.visible = true;
        l.clipped = false;
        layers.push(l);
        board.get_or_insert_with(|| Board::of(&st.doc, &path));
        picked.push(path);
    }
    if layers.is_empty() {
        return None;
    }
    let mut doc = (*st.doc).clone();
    doc.layers = layers;
    doc.selection = None;
    let board = board.unwrap_or_else(|| Board::of(&doc, &[]));
    Some((doc, board))
}

/// After an Edit › Copy (or Copy Full Layers, `full`) that reached the OS clipboard: add the SVG
/// and PDF of copied vectors.
pub(crate) fn after_copy(app: &mut PhotocraftApp, full: bool) {
    if app.clip_unmirrored || app.services.clipboard_add_vector.is_none() {
        return;
    }
    let Some((doc, board)) = vector_document(app, full) else { return };
    add_document_on(app, &doc, &board);
}

/// Put `doc`'s vectors on the OS clipboard as SVG, PDF and an After Effects plan, next to the
/// image Copy put there (a copied path uses this too: `hr_path_clipboard`).
pub(crate) fn add_document(app: &mut PhotocraftApp, doc: &Document) {
    add_document_on(app, doc, &Board::of(doc, &[]));
}

/// [`add_document`] with the artboard whose centre is the After Effects comp centre.
fn add_document_on(app: &mut PhotocraftApp, doc: &Document, board: &Board) {
    if app.clip_unmirrored {
        return;
    }
    let Ok(svg) = photocraft_io::hr_vector_export::export_svg(doc) else { return };
    let Ok(pdf) = photocraft_io::hr_vector_export::export_ai(doc, &photocraft_raster::Interrupt::NONE) else { return };
    let baked = photocraft_io::hr_width_export::baked(doc); // fork(vector-tools): UPSTREAM.md › Width tool
    let ae = hr_ae_shapes::plan(&baked, &baked.layers, board);
    let Some(add) = app.services.clipboard_add_vector.as_mut() else { return };
    if add(&[("image/svg+xml", &svg.bytes), ("Portable Document Format", &pdf.bytes), (hr_ae_shapes::CLIPBOARD_FORMAT, &ae)]).is_ok() {
        // Ours: Photo's next Paste keeps its internal copy instead of offering this SVG back.
        app.os_clip_svg = Some(Arc::new(svg.bytes));
    }
}
