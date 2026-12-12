//! fork(transform): the box of a turned layer follows its own edges (UPSTREAM.md › Reset Transform and turned
//! box).
//!
//! A pixel layer that remembers its original, or a smart object, opens Free Transform (and the
//! Move tool's box) along the original's edges: the session's `rect` is then the original's frame
//! in its own pixels and `quad` where its corners are in the document, so the options bar reads W,
//! H and the angle relative to the original, as Photoshop does for smart objects. [`HrSpace`]
//! (kept on the preview) maps that frame to the document; everything that needs the box in
//! document space (the preview texture, the styled preview, the commit) goes through
//! [`doc_box`]. Warp first turns the box back into document space ([`flatten`]).

use super::{Homography, TransformPreview, TransformSession, corners};

/// How the session's frame maps to the document, while its box follows a turned layer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct HrSpace {
    /// The frame (`TransformSession::rect`) → document map the box opened with.
    pub map: [f64; 9],
    /// The document area the preview texture covers (the layer's frame as Free Transform reads it).
    pub doc_rect: [f64; 4],
}

/// The box in document space: the document frame the texture covers and where the box puts its
/// corners. The session's own `rect` and `quad` when the box is upright.
pub(crate) fn doc_box(t: &TransformSession, pv: &TransformPreview) -> ([f64; 4], [[f64; 2]; 4]) {
    let Some(s) = pv.hr_space else { return (t.rect, t.quad) };
    let to_doc = Homography::rect_to_quad(t.rect, t.quad).zip(Homography(s.map).inverse()).map(|(box_map, back)| box_map.mul(&back));
    let Some(h) = to_doc else { return (t.rect, t.quad) };
    let q = corners(s.doc_rect).map(|[x, y]| {
        let (a, b) = h.apply(x, y);
        [a, b]
    });
    if q.iter().flatten().all(|v| v.is_finite()) { (s.doc_rect, q) } else { (t.rect, t.quad) }
}

/// Whether the box is where it opened (nothing to commit).
pub(crate) fn untouched(t: &TransformSession, pv: Option<&TransformPreview>) -> bool {
    match pv.filter(|pv| pv.hr_space.is_some()) {
        None => t.quad == corners(t.rect),
        Some(pv) => {
            let (r, q) = doc_box(t, pv);
            corners(r).iter().zip(q.iter()).all(|(a, b)| (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6)
        }
    }
}

/// Back to an upright document-space box with the same corners (for Warp, which works on document
/// areas). The session's own Undo steps were in the other space, so they start again from here.
pub(crate) fn flatten(t: &mut TransformSession, pv: &mut TransformPreview) {
    if pv.hr_space.is_none() {
        return;
    }
    let (r, q) = doc_box(t, pv);
    let centre = [q.iter().map(|p| p[0]).sum::<f64>() / 4.0, q.iter().map(|p| p[1]).sum::<f64>() / 4.0];
    (t.rect, t.quad) = (r, q);
    if t.pivot.iter().any(|v| !v.is_finite()) {
        t.pivot = centre;
    }
    pv.hr_space = None;
    pv.steps = super::Steps::default();
    pv.steps.settled = Some(super::Step::of(t));
}

/// The box a layer's session opens with when the layer is turned: its original's frame, where its
/// corners are, and the map between. `None` for an upright layer (the ordinary box).
pub(crate) fn open(doc: &photocraft_doc::Document, layer: &photocraft_doc::Layer, doc_rect: [f64; 4]) -> Option<([f64; 4], [[f64; 2]; 4], HrSpace)> {
    let o = photocraft_engine::cmd::hr_orient_cmds::of(doc, layer).filter(|o| o.turned())?;
    Some((o.rect, o.quad(), HrSpace { map: o.map, doc_rect }))
}
