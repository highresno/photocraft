//! fork(vector-tools): UPSTREAM.md › Shapes follow point edits live
//!
//! While a shape's geometry is dragged (anchors, handles, segments, Live Corners, the Free
//! Transform Path box), the canvas shows the shape as it will be: fill, stroke and the Vector
//! layer's vector effects, re-rendered every move. Pixel effects (blur, shadow…) keep their last
//! result until release, when the real command runs. The old shape stays as a thin outline (drawn
//! by each tool's overlay with [`ghost`]). Nothing here touches the document or History: it is a
//! display-only copy, like the other canvas previews.

use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, PoisonError};

use egui::{Color32, Pos2};
use photocraft_doc::vector::Path;
use photocraft_doc::{DocId, Document, LayerContent, LayerId};

use crate::PhotocraftApp;
use crate::direct_select::{Drag, PathRef};

/// Marks the canvas cache key as this preview's (apart from revisions and other previews).
const TAG: u64 = 1 << 55;

struct Shown {
    document: DocId,
    revision: u64,
    hash: u64,
    doc: Arc<Document>,
}

static SHOWN: Mutex<Option<Shown>> = Mutex::new(None);

/// The paths being dragged now, per layer, as they will render (Live Corners rounded).
fn live_paths(app: &PhotocraftApp) -> Vec<(LayerId, Path)> {
    let mut out = Vec::new();
    let ds = &app.ui.direct_selection;
    if let Some(Drag::Edit { target, edit, start, end, preview, .. }) = &ds.drag
        && start != end
    {
        if let (PathRef::Layer(id), Some(p)) = (target, preview) {
            out.push((LayerId(*id), p.clone()));
        }
        // Anchors selected on other shapes move along (Edit::Anchors only).
        if matches!(edit, crate::direct_select::Edit::Anchors(_)) {
            for (r, anchors) in &ds.hr_more {
                let PathRef::Layer(id) = r else { continue };
                let Some(b) = crate::direct_select::path_of(app, r) else { continue };
                if let Some(p) = crate::direct_select::Edit::Anchors(anchors.clone()).preview(&b, *start, *end) {
                    out.push((LayerId(*id), p));
                }
            }
        }
    }
    if let Some((PathRef::Layer(id), p)) = crate::hr_live_corners::live_preview() {
        out.push((LayerId(id), p));
        return out; // already rounded
    }
    if let Some((id, p)) = crate::transform_tool::hr_live_path(app) {
        out.push((LayerId(id), p));
    }
    // Shapes with Live Corners render rounded from the sharp path being edited.
    let Some(st) = app.session.active() else { return Vec::new() };
    out.into_iter()
        .filter(|(id, _)| {
            let locks = st.doc.effective_locks(*id);
            !(locks.all || locks.pixels)
        })
        .map(|(id, p)| {
            let rounded = st.doc.layer(id).and_then(|l| photocraft_engine::hr_live_corners::rounded_like(l, &p));
            (id, rounded.unwrap_or(p))
        })
        .collect()
}

fn hash_paths(paths: &[(LayerId, Path)]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for (id, p) in paths {
        id.0.hash(&mut h);
        for sp in &p.subpaths {
            for k in &sp.knots {
                for v in [k.anchor.x, k.anchor.y, k.in_ctrl.x, k.in_ctrl.y, k.out_ctrl.x, k.out_ctrl.y] {
                    v.to_bits().hash(&mut h);
                }
            }
            sp.closed.hash(&mut h);
        }
    }
    h.finish()
}

/// The document the canvas shows while a shape is dragged: the shapes with their new paths.
pub(crate) fn display_doc(app: &mut PhotocraftApp, idx: usize) -> Option<(Arc<Document>, u64)> {
    let mut shown = SHOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if app.session.active_index() != Some(idx) {
        return None;
    }
    let paths = live_paths(app);
    if paths.is_empty() {
        *shown = None;
        return None;
    }
    let st = app.session.documents().get(idx)?;
    // The selected mask's overlay (hidden part tinted) stays on while its path is dragged.
    let overlay = crate::hr_vector_mask_view::ghost(app, idx, &st.doc, st.revision);
    let hash = hash_paths(&paths) ^ overlay.as_ref().map_or(0, |g| g.key);
    let key = TAG | (hash & ((1 << 50) - 1));
    if let Some(s) = shown.as_ref()
        && s.document == st.doc.id
        && s.revision == st.revision
        && s.hash == hash
    {
        return Some((s.doc.clone(), key));
    }
    let mut doc = (*st.doc).clone();
    let mut changed = false;
    for (id, path) in paths {
        let Some(l) = doc.layer_mut(id) else { continue };
        match &mut l.content {
            LayerContent::Shape(sh) => {
                // fork(vector-tools): width points stay where they were put (UPSTREAM.md › Width tool).
                if let Some(s) = sh.stroke.as_mut().filter(|s| s.has_widths()) {
                    let widths = photocraft_vector::hr_width::follow(&sh.path, &path, &s.widths);
                    s.set_widths(widths);
                }
                sh.path = path;
                sh.live = None;
                photocraft_engine::vector_cmds::refresh_shape(&st.doc, sh);
                changed = true;
            }
            _ => {
                if let Some(m) = l.vector_mask.as_mut() {
                    m.path = path;
                    changed = true;
                }
            }
        }
    }
    if !changed {
        return None;
    }
    // Vector effects follow live; pixel effects keep their result until release.
    photocraft_engine::cmd::hr_vector_fx::refresh(&mut doc);
    if let Some(shown) = overlay.and_then(|g| g.build(&doc)) {
        doc = shown;
    }
    let doc = Arc::new(photocraft_engine::mode_cmds::display_document(&doc).unwrap_or(doc));
    *shown = Some(Shown { document: st.doc.id, revision: st.revision, hash, doc: doc.clone() });
    Some((doc, key))
}

/// The old shape's outline left behind while it is dragged: thin, in a fainter accent.
pub(crate) fn ghost(painter: &egui::Painter, old: &Path, to_scr: &dyn Fn([f64; 2]) -> Pos2, accent: Color32) {
    crate::vector_ui::draw_outline(painter, old, to_scr, accent.gamma_multiply(0.55));
}

/// What a layer's shape looks like now (Live Corners rounded), for the ghost.
pub(crate) fn current_outline(app: &PhotocraftApp, target: PathRef) -> Option<Path> {
    let PathRef::Layer(id) = target else { return None };
    let l = app.session.active()?.doc.layer(LayerId(id))?;
    match &l.content {
        LayerContent::Shape(sh) => Some(sh.path.clone()),
        _ => l.vector_mask.as_ref().map(|m| m.path.clone()),
    }
}
