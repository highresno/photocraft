//! fork(smart-objects-io): Edit › Copy with a path selected copies the path as a vector shape, and Paste lands it
//! in place inside the active Vector layer, as in Illustrator (UPSTREAM.md › Copy and paste
//! paths as vector shapes).
//!
//! With a path tool (Pen, Path Selection, Direct Selection) and a path selected (anchors or
//! components on the Work Path, a saved path or a vector mask, or a Work/saved path selected in
//! the Paths panel), ⌘C runs `path.hrCopy`: the selected components (the whole path when no
//! anchors are picked) go on the clipboard as one shape layer, painted with the Pen's Fill and
//! Stroke. Paste is the ordinary layer paste. A shape layer's own path is left to the ordinary
//! Copy, which copies the shape itself.

use photocraft_doc::{LayerContent, Path};
use serde_json::{Value, json};

use crate::PhotocraftApp;
use crate::direct_select::PathRef;
use crate::state::Tool;

/// The engine command that copies a path.
pub(crate) const COMMAND: &str = "path.hrCopy";

/// The selected subpaths' components of `path` (all of it when nothing is picked).
fn picked(path: Path, anchors: &[[usize; 2]]) -> Path {
    if anchors.is_empty() {
        return path;
    }
    let keep: Vec<std::ops::Range<usize>> = path.components().into_iter().filter(|c| anchors.iter().any(|[s, _]| c.contains(s))).collect();
    if keep.is_empty() {
        return path;
    }
    let mut out = path.clone();
    out.subpaths = path.subpaths.into_iter().enumerate().filter(|(i, _)| keep.iter().any(|c| c.contains(i))).map(|(_, sp)| sp).collect();
    out
}

/// The path ⌘C copies now, if any.
fn source(app: &PhotocraftApp) -> Option<Path> {
    if !matches!(app.ui.tool, Tool::Pen | Tool::FreeformPen | Tool::CurvaturePen | Tool::PathSelection | Tool::DirectSelection) {
        return None;
    }
    let st = app.session.active()?;
    let ds = &app.ui.direct_selection;
    if let Some(target) = ds.target.filter(|_| crate::direct_select::still_valid(app, ds)) {
        let shape = |id: u64| st.doc.layer(photocraft_doc::LayerId(id)).is_some_and(|l| matches!(l.content, LayerContent::Shape(_)));
        return match target {
            PathRef::Pen | PathRef::TypePath(_) => None,
            PathRef::Layer(id) if shape(id) => None,
            _ => Some(picked(crate::direct_select::path_of(app, &target)?.into_owned(), &ds.anchors)),
        };
    }
    if st.doc.selection.is_some() {
        return None;
    }
    let name = crate::vector_ui::selected_document_path(app)?;
    if name == "work" { st.doc.work_path.clone() } else { st.doc.paths.iter().find(|p| p.name == name).map(|p| p.path.clone()) }
}

/// Edit › Copy (no params) with a path selected: copy the path instead of pixels or layers.
pub(crate) fn intercept(app: &mut PhotocraftApp, id: &str, params: &Value) -> Option<Result<Value, String>> {
    if id != "edit.copy" || params.as_object().is_some_and(|o| !o.is_empty()) {
        return None;
    }
    let path = source(app)?;
    let mut p = json!({"path": photocraft_engine::vector_cmds::path_json(&path)});
    let (fill, stroke) = (crate::vector_ui::fill_param(app), crate::vector_ui::stroke_param(app));
    // With neither the Pen's Fill nor its Stroke on, the engine's default (foreground fill)
    // keeps the pasted shape visible.
    if !(fill.is_null() && stroke.is_null()) {
        p["fill"] = fill;
        p["stroke"] = stroke;
    }
    Some(app.run_command(COMMAND, p))
}

/// After the copy reached the OS clipboard: the path as SVG and PDF too, for Vector and Illustrator.
pub(crate) fn after_copy(app: &mut PhotocraftApp) {
    let Some(doc) = app.session.clipboard.as_ref().and_then(|c| c.layers.as_deref()).cloned() else { return };
    crate::hr_vector_copy::add_document(app, &doc);
}
