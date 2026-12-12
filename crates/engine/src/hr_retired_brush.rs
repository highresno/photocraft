//! fork(vector-tools): the Vector Brush tool is gone (UPSTREAM.md › Vector Brush tool removed). Magnus chose
//! (2026-12-09) that strokes it drew leave a document quietly when it opens: no message, no undo
//! step. A Vector layer left empty by that goes too. The file on disk changes only on save.

use photocraft_doc::{Document, LayerContent, LayerId};

/// The XMP attribute the Vector Brush wrote on each stroke.
const MARK: &str = "hrphoto:vectorBrush=\"";

/// Remove every Vector Brush stroke (and the Vector layers that held nothing else). Whether
/// anything went.
pub fn drop_strokes(doc: &mut Document) -> bool {
    let ids: Vec<LayerId> = doc
        .walk()
        .into_iter()
        .map(|(_, _, l)| l)
        .filter(|l| matches!(l.content, LayerContent::Shape(_)) && l.xmp.as_deref().is_some_and(|x| x.contains(MARK)))
        .map(|l| l.id)
        .collect();
    if ids.is_empty() {
        return false;
    }
    let before = doc.clone();
    for id in ids {
        doc.remove(id);
    }
    let mut active: Option<LayerId> = None;
    crate::hr_vector_layer::drop_emptied(&before, doc, &mut active);
    true
}
