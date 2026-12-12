//! fork(smart-objects-io): pasting vector art copied in another app (SVG code, Vector, Illustrator, Figma).
//!
//! Edit › Paste puts SVG straight in as Vector: editable shapes in one Vector layer (Magnus,
//! 2026-12-07: no question, always Vector). Art with no shapes, or PDF-only art (Illustrator),
//! goes in as a Smart Object. Edit › Paste Special › Paste as Smart Object ([`COMMAND`]) places
//! the art as an embedded Smart Object, which stays sharp at any size; double-clicking it edits
//! the contents in a new tab (`smart_svg_ui`). `edit.paste {"as":"smartObject"}` does the same for
//! automation.

use std::sync::Arc;

use serde_json::{Value, json};

use crate::PhotocraftApp;

/// Largest clipboard vector source taken (the same limit as external SVG editing).
const MAX_BYTES: usize = 16 * 1024 * 1024;

/// Edit › Paste Special › Paste as Smart Object.
pub(crate) const COMMAND: &str = "edit.pasteSpecial.hrPasteAsSmartObject";

/// The SVG and PDF on the OS clipboard right now (read errors count as none).
fn clipboard_vectors(app: &mut PhotocraftApp) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
    let svg = app.services.clipboard_get_svg.as_mut().and_then(|get| get().ok().flatten()).filter(|b| !b.is_empty() && b.len() <= MAX_BYTES);
    let pdf = app.services.clipboard_get_pdf.as_mut().and_then(|get| get().ok().flatten()).filter(|b| b.starts_with(b"%PDF-") && b.len() <= MAX_BYTES);
    (svg, pdf)
}

/// Called by the interactive Edit › Paste after the OS clipboard was read: when it holds vector
/// art from another app (and no newer copy made in Photo), paste it as Vector (SVG with shapes)
/// or as a Smart Object (anything else) and return the result (`None`: paste as usual).
pub(crate) fn offer(app: &mut PhotocraftApp) -> Option<Result<Value, String>> {
    if app.automation_input || app.session.active().is_none() || app.ui.text_edit.is_some() {
        return None;
    }
    // A copy made in Photo after the vector art was copied elsewhere is the newer one.
    if !app.clip_external && app.session.clipboard.is_some() {
        return None;
    }
    let (svg, pdf) = clipboard_vectors(app);
    if svg.is_none() && pdf.is_none() {
        return None;
    }
    let (svg, pdf) = (svg.map(Arc::new), pdf.map(Arc::new));
    let result = match &svg {
        Some(_) => paste_vector(app).or_else(|error| {
            // No shapes to make a Vector layer from (only images): keep it whole as a Smart Object.
            if !error.contains("no vector shapes") {
                return Err(error);
            }
            app.ui.status.clear();
            app.ui.status_error = false;
            place_smart(app, svg.clone(), pdf.clone())
        }),
        None => place_smart(app, None, pdf),
    };
    if let Err(error) = &result {
        app.ui.status = error.clone();
        app.ui.status_error = true;
    }
    Some(result)
}

/// Paste the clipboard's SVG as Vector: one Vector layer of shapes, one undo step.
fn paste_vector(app: &mut PhotocraftApp) -> Result<Value, String> {
    app.clip_read_for_paste = true;
    let mut params = json!({"as": "vector"});
    if let Some(center) = vector_center(app) {
        params["center"] = json!(center);
    }
    app.run("edit.paste", params)
}

/// Edit › Paste Special › Paste as Smart Object.
pub(crate) fn paste_as_smart_object(app: &mut PhotocraftApp) -> Result<Value, String> {
    let result = app.run("edit.paste", json!({"as": "smartObject"}));
    if let Err(error) = &result {
        app.ui.status = error.clone();
        app.ui.status_error = true;
    }
    result
}

/// `edit.paste {"as":"smartObject"}`: place the clipboard's vector art as an embedded smart object.
pub(crate) fn intercept(app: &mut PhotocraftApp, id: &str, params: &Value) -> Option<Result<Value, String>> {
    if id != "edit.paste" || params.get("as").and_then(Value::as_str) != Some("smartObject") {
        return None;
    }
    let (svg, pdf) = clipboard_vectors(app);
    Some(place_smart(app, svg.map(Arc::new), pdf.map(Arc::new)))
}

fn place_smart(app: &mut PhotocraftApp, svg: Option<Arc<Vec<u8>>>, pdf: Option<Arc<Vec<u8>>>) -> Result<Value, String> {
    let (name, bytes) = match (svg, pdf) {
        (Some(svg), _) => ("Vector Smart Object.svg", svg),
        (None, Some(pdf)) => ("Vector Smart Object.pdf", pdf),
        (None, None) => return Err(tl!("The clipboard holds no vector art to paste as a Smart Object").into()),
    };
    app.place_bytes_with(name, bytes.as_ref().clone(), None, &json!({"smartObject": true, "frame": false}))
}

/// Where pasted Vector art is centred: on the active layer's artboard, else in the view.
fn vector_center(app: &PhotocraftApp) -> Option<[f64; 2]> {
    let index = app.session.active_index()?;
    let state = app.session.active()?;
    let board = state.active_layer.and_then(|id| state.doc.artboard_of(id)).and_then(|id| state.doc.layer(id)).and_then(|layer| layer.artboard());
    if let Some(board) = board {
        let r = board.rect;
        return Some([(f64::from(r.x0) + f64::from(r.x1)) / 2.0, (f64::from(r.y0) + f64::from(r.y1)) / 2.0]);
    }
    app.ui.views.get(index).map(|view| [f64::from(view.center[0]), f64::from(view.center[1])])
}
