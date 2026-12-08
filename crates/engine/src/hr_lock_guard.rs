//! fork: locked layers stay locked (UPSTREAM.md › Locked layers stay locked).
//!
//! Upstream checks locks inside each command. Many of our own commands and tools (Illustrator-
//! style Move, Direct Selection, anchor edits, live Effects, Align, Pathfinder, Shape Builder,
//! Vector-layer paint, Delete…) never learned to, so a layer locked with the padlock (Lock All)
//! could still be moved, edited and deleted. Instead of a check in every command, this guard looks
//! at the result of every command: when a layer that was fully locked before (itself or through a
//! group around it) is gone, or anything it draws has changed, the step is taken back and the
//! command fails with Photoshop's message. Renaming, showing or hiding, the lock buttons, the
//! label colour and moving it in the Layers panel stay allowed, as in Illustrator and Photoshop.
//! Document-wide commands (Image Size, Crop, mode changes, Flatten, Undo, history, opening and
//! saving) change every layer by design and are not checked.

use std::sync::{Mutex, PoisonError};

use photocraft_doc::{Document, Layer, LayerContent};

/// Commands allowed to change a fully locked layer: they work on the whole document.
const EXEMPT_PREFIXES: &[&str] = &["image.", "file.", "history.", "actions.", "layerComp.", "document.", "view.", "edit.undo", "edit.redo", "edit.purge", "timeline."];
// fork: moving the playhead plays every layer's animation, locked ones too; a new frame rate
// retimes all keys (UPSTREAM.md › Animation mode). Convert to Smart Object puts locked layers
// inside the new Smart Object unchanged, as Photoshop does.
const EXEMPT: &[&str] = &["layer.flattenImage", "anim.setFps", "layer.smartObjects.convertToSmartObject"];

/// The last refusal, for the status bar (the shell takes it once per frame).
static LAST_REFUSAL: Mutex<Option<String>> = Mutex::new(None);

/// The message of the last refused command, once.
pub fn take_refusal() -> Option<String> {
    LAST_REFUSAL.lock().unwrap_or_else(PoisonError::into_inner).take()
}

pub(crate) fn note_refusal(why: &str) {
    *LAST_REFUSAL.lock().unwrap_or_else(PoisonError::into_inner) = Some(why.to_string());
}

/// Whether command `id` is checked.
fn checked(id: &str) -> bool {
    !EXEMPT.contains(&id) && !EXEMPT_PREFIXES.iter().any(|p| id.starts_with(p))
}

/// Why command `id`, which turned `before` into `after`, must be taken back: a layer locked with
/// Lock All (on itself or a group around it) in both documents changed, or a locked layer was
/// deleted. `None` when nothing locked changed.
pub(crate) fn violation(id: &str, before: &Document, after: &Document) -> Option<String> {
    if before.id != after.id || !checked(id) {
        return None;
    }
    // fork: an artboard placed above or left of the canvas origin moves the whole document
    // right/down (UPSTREAM.md › Artboards past the top and left). That isn't an edit of the
    // locked layers: compare them with the same shift applied.
    let shifted;
    let before = match origin_shift(before, after) {
        Some((dx, dy)) if before.walk().iter().any(|(path, _, _)| before.locks_at(path).all) => {
            let mut d = before.clone();
            if crate::image_cmds::translate_doc(&mut d, id, dx, dy).is_err() {
                return None;
            }
            d.hr_origin = after.hr_origin;
            shifted = d;
            &shifted
        }
        _ => before,
    };
    for (path, _, old) in before.walk() {
        if !before.locks_at(&path).all {
            continue;
        }
        let refuse = || Some(format!("Could not complete your request because the layer \"{}\" is locked.", old.name));
        let Some(new) = after.layer(old.id) else { return refuse() };
        // Unlocked by this command (the lock buttons): allowed.
        if !after.effective_locks(old.id).all {
            continue;
        }
        if !same(old, new) {
            return refuse();
        }
    }
    None
}

/// fork: the whole-document shift between `before` and `after` ([`Document::hr_origin`]).
fn origin_shift(before: &Document, after: &Document) -> Option<(i32, i32)> {
    let d = [after.hr_origin[0].checked_sub(before.hr_origin[0])?, after.hr_origin[1].checked_sub(before.hr_origin[1])?];
    if d == [0, 0] {
        return None;
    }
    Some((i32::try_from(d[0]).ok()?, i32::try_from(d[1]).ok()?))
}

/// Whether a locked layer still draws the same: everything but its name, visibility, locks,
/// label, place in the stack and cached renders (effects and live filters re-render those when the
/// layers below change). Pixels compare by their copy-on-write tiles, without reading them.
fn same(a: &Layer, b: &Layer) -> bool {
    let props = a.blend == b.blend
        && a.opacity == b.opacity
        && a.fill_opacity == b.fill_opacity
        && a.clipped == b.clipped
        && a.vector_mask == b.vector_mask
        && a.frame == b.frame
        && a.effects == b.effects
        && a.excluded_channels == b.excluded_channels
        && a.blend_if == b.blend_if
        && a.advanced == b.advanced;
    if !props {
        return false;
    }
    let masks = match (&a.mask, &b.mask) {
        (None, None) => true,
        (Some(x), Some(y)) => {
            x.enabled == y.enabled
                && x.linked == y.linked
                && x.density == y.density
                && x.feather == y.feather
                && x.expand == y.expand
                && crate::layer_multi_cmds::surfaces_same(&x.surface, &y.surface)
        }
        _ => false,
    };
    masks && content_same(&a.content, &b.content)
}

fn content_same(a: &LayerContent, b: &LayerContent) -> bool {
    match (a, b) {
        (LayerContent::Raster(x), LayerContent::Raster(y)) => crate::layer_multi_cmds::surfaces_same(x, y),
        // Children are checked one by one (they inherit the lock); only the group's own frame counts.
        (LayerContent::Group(x), LayerContent::Group(y)) => x.artboard == y.artboard && x.frame_stroke == y.frame_stroke,
        (LayerContent::Fill(x), LayerContent::Fill(y)) => x == y,
        (LayerContent::Adjustment(x), LayerContent::Adjustment(y)) => x == y,
        (LayerContent::Text(x), LayerContent::Text(y)) => {
            let (mut x, mut y) = (x.clone(), y.clone());
            (x.cache, y.cache, x.psd_raw, y.psd_raw) = (None, None, None, None);
            x == y
        }
        (LayerContent::Shape(x), LayerContent::Shape(y)) => {
            let (mut x, mut y) = (x.clone(), y.clone());
            (x.cache, y.cache, x.psd_raw, y.psd_raw) = (None, None, None, None);
            x == y
        }
        (LayerContent::Smart(x), LayerContent::Smart(y)) => {
            let (mut x, mut y) = (x.clone(), y.clone());
            (x.cache, y.cache, x.psd_raw, y.psd_raw, x.vector_preview, y.vector_preview) = (None, None, None, None, None, None);
            x == y
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    fn locked_layer() -> (Session, u64) {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 64, "height": 64, "background": "white"})).unwrap();
        let id = s.execute("layer.new.layer", json!({})).unwrap()["layer"].as_u64().unwrap();
        s.execute("paint.stroke", json!({"points": [[10, 10], [20, 20]], "color": "#ff0000", "size": 9})).unwrap();
        s.execute("layer.setProps", json!({"layer": id, "locks": {"all": true}})).unwrap();
        (s, id)
    }

    #[test]
    fn a_fully_locked_layer_cannot_be_moved_deleted_or_dimmed() {
        let (mut s, id) = locked_layer();
        let steps = s.active().unwrap().history.entries().len();
        for (cmd, p) in [
            ("layer.translate", json!({"layer": id, "dx": 5, "dy": 0})),
            ("layer.delete", json!({"layer": id})),
            ("layer.setProps", json!({"layer": id, "opacity": 0.5})),
        ] {
            let e = s.execute(cmd, p).unwrap_err().to_string();
            assert!(e.contains("locked"), "{cmd}: {e}");
        }
        assert!(s.active().unwrap().doc.layer(photocraft_doc::LayerId(id)).is_some());
        assert_eq!(s.active().unwrap().history.entries().len(), steps, "nothing changed");
    }

    #[test]
    fn rename_hide_and_unlock_stay_allowed() {
        let (mut s, id) = locked_layer();
        s.execute("layer.setProps", json!({"layer": id, "name": "Kept", "visible": false})).unwrap();
        s.execute("layer.setProps", json!({"layer": id, "locks": {"all": false}, "visible": true})).unwrap();
        s.execute("layer.translate", json!({"layer": id, "dx": 5, "dy": 0})).unwrap();
    }
}
