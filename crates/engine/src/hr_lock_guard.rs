//! fork(locks): locked layers stay locked (UPSTREAM.md › Locked layers stay locked).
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

use std::cell::RefCell;

use photocraft_doc::{Document, Layer, LayerContent, LayerId};

/// Commands allowed to change a fully locked layer: they work on the whole document.
const EXEMPT_PREFIXES: &[&str] =
    &["image.", "file.", "history.", "actions.", "layerComp.", "document.", "view.", "edit.undo", "edit.redo", "edit.purge", "timeline."];
// fork(locks, animation): moving the playhead plays every layer's animation, locked ones too; a new frame rate
// retimes all keys (UPSTREAM.md › Animation mode). Convert to Smart Object puts locked layers
// inside the new Smart Object unchanged, as Photoshop does.
const EXEMPT: &[&str] = &["layer.flattenImage", "anim.setFps", "layer.smartObjects.convertToSmartObject"];

/// Commands that erase to transparency on a layer with Lock Transparent Pixels, as the reference
/// application's Background Eraser does (#11905; the command keeps the lock on).
const TRANSPARENCY_FREE: &[&str] = &["paint.backgroundEraser"];

/// A refused change: the message and the locked layers that stopped it (the shell's toast offers
/// to unlock them).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Refusal {
    pub why: String,
    pub layers: Vec<LayerId>,
}

thread_local! {
    /// The last refusal, for the shell's toast (it takes it once per frame). Per thread: commands
    /// run on the thread that owns the session (the app's UI thread), and two sessions on two
    /// threads (parallel tests) don't see each other's refusals.
    static LAST_REFUSAL: RefCell<Option<Refusal>> = const { RefCell::new(None) };
}

/// The last refused change, once.
pub fn take_refusal() -> Option<Refusal> {
    LAST_REFUSAL.with(|r| r.borrow_mut().take())
}

/// Notes a refused change, naming the locked layers so the toast's Unlock reaches them.
pub fn note_refusal_for(why: &str, layers: Vec<LayerId>) {
    LAST_REFUSAL.with(|r| *r.borrow_mut() = Some(Refusal { why: why.to_string(), layers }));
}

/// The message for a change refused because `name` is locked.
pub fn locked_message(name: &str) -> String {
    format!("Layer \"{name}\" is locked")
}

/// Refuses a change to `id` before it starts when the layer (or a group around it) is fully
/// locked: the toast says so and offers Unlock. Commands that can check up front use this.
pub(crate) fn refuse_if_locked(cmd: &str, doc: &Document, id: LayerId) -> crate::Result<()> {
    let l = doc.layer(id).ok_or_else(|| crate::EngineError::BadParams { cmd: cmd.into(), msg: format!("no layer {}", id.0) })?;
    if doc.effective_locks(id).all {
        let path = doc.path_of(id).unwrap_or_default();
        let why = locked_message(&l.name);
        note_refusal_for(&why, vec![lock_owner(doc, &path)]);
        return Err(crate::EngineError::Other(why));
    }
    Ok(())
}

/// With locked and unlocked layers selected: drops the locked ones (Lock All, on themselves or a
/// group around them) from the selection and says so. False when there is nothing to drop or
/// nothing would be left.
pub fn narrow_selection(s: &mut crate::Session) -> bool {
    let Some(st) = s.active() else { return false };
    let selected = st.selected_layers();
    let (locked, free): (Vec<LayerId>, Vec<LayerId>) = selected.iter().partition(|id| st.doc.effective_locks(**id).all);
    if locked.is_empty() || free.is_empty() {
        return false;
    }
    let active = st.active_layer.filter(|a| free.contains(a)).or_else(|| free.last().copied());
    crate::layer_multi_cmds::set_selection(s, free, active, None).is_ok()
}

/// Whether command `id` is checked.
fn checked(id: &str) -> bool {
    !EXEMPT.contains(&id) && !EXEMPT_PREFIXES.iter().any(|p| id.starts_with(p))
}

/// Why command `id`, which turned `before` into `after`, must be taken back, with the layer that
/// stopped it. `None` when nothing locked changed. In both documents (itself or a group around it):
/// - Lock All: the layer changed, or was deleted on its own (deleting the unlocked group or
///   artboard that holds it takes it along, as in Illustrator);
/// - Lock Image Pixels: what it draws changed (its pixels, path, text or Smart Object);
/// - Lock Position: its content moved (same size, another place).
pub(crate) fn violation(id: &str, before: &Document, after: &Document) -> Option<Refusal> {
    if before.id != after.id || !checked(id) {
        return None;
    }
    // fork(artboards): an artboard placed above or left of the canvas origin moves the whole document
    // right/down (UPSTREAM.md › Artboards past the top and left). That isn't an edit of the
    // locked layers: compare them with the same shift applied.
    let shifted;
    let before = match origin_shift(before, after) {
        Some((dx, dy)) if before.walk().iter().any(|(path, _, _)| locked(before.locks_at(path))) => {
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
        let was = before.locks_at(&path);
        if !locked(was) {
            continue;
        }
        let refuse = || Some(Refusal { why: locked_message(&old.name), layers: vec![lock_owner(before, &path)] });
        let Some(new) = after.layer(old.id) else {
            if was.all && !container_gone(before, after, &path) {
                return refuse();
            }
            continue;
        };
        // Unlocked by this command (the lock buttons): allowed.
        let now = after.effective_locks(old.id);
        if was.all && now.all {
            if !same(old, new) {
                return refuse();
            }
        } else if (was.pixels && now.pixels && !draws_same(old, new))
            || (was.position && now.position && moved(old, new))
            || (was.transparency && now.transparency && !TRANSPARENCY_FREE.contains(&id) && !transparency_kept(old, new))
        {
            return refuse();
        }
    }
    // fork(live-effects): a locked effect keeps its settings and place (UPSTREAM.md › Effect locks).
    crate::smart_cmds::hr_fx_lock::violation(before, after).map(|(why, _)| Refusal { why, layers: Vec::new() })
}

/// The layer whose lock covers `id` (the outermost locked group around it, else itself): what an
/// Unlock button unlocks.
pub fn lock_owner_of(doc: &Document, id: LayerId) -> LayerId {
    doc.path_of(id).map_or(id, |p| lock_owner(doc, &p))
}

/// The locks the guard checks.
fn locked(l: photocraft_doc::Locks) -> bool {
    l.all || l.pixels || l.position || l.transparency
}

/// Lock Transparent Pixels: a pixel layer's see-through areas stay as they were (painting lands
/// only on the pixels already there). Moving and transforming the layer stay allowed, as in
/// Photoshop: a changed transform map, or content that sits elsewhere (neither inside nor around
/// its old bounds), is a move, not paint.
fn transparency_kept(a: &Layer, b: &Layer) -> bool {
    let (LayerContent::Raster(x), LayerContent::Raster(y)) = (&a.content, &b.content) else { return true };
    if a.hr_xform.as_ref().map(|t| t.map) != b.hr_xform.as_ref().map(|t| t.map) {
        return true;
    }
    let (bx, by) = (x.content_bounds(), y.content_bounds());
    let contains = |o: photocraft_geom::Rect, i: photocraft_geom::Rect| i.is_empty() || (o.x0 <= i.x0 && o.y0 <= i.y0 && o.x1 >= i.x1 && o.y1 >= i.y1);
    if !contains(bx, by) && !contains(by, bx) {
        return true;
    }
    alpha_same(x, y)
}

/// Whether two surfaces have the same alpha everywhere (tiles shared by both are skipped unread).
fn alpha_same(x: &photocraft_raster::Surface, y: &photocraft_raster::Surface) -> bool {
    if x.format() != y.format() {
        return true;
    }
    let n = x.channels();
    let Some(ai) = x.format().alpha.then(|| n.saturating_sub(1)) else { return true };
    // Half a level of an 8-bit alpha: what a round trip through the paint engine may move.
    const TOLERANCE: f32 = 0.5 / 255.0;
    let mut coords: Vec<photocraft_geom::TileCoord> = Vec::new();
    for (c, t) in y.tiles() {
        if x.tile(*c).is_none_or(|o| !std::sync::Arc::ptr_eq(t, o)) {
            coords.push(*c);
        }
    }
    coords.extend(x.tiles().map(|(c, _)| *c).filter(|c| y.tile(*c).is_none()));
    coords.into_iter().all(|c| {
        let r = c.rect();
        let (old, new) = (x.read_region(r), y.read_region(r));
        old.chunks_exact(n).zip(new.chunks_exact(n)).all(|(o, p)| match (o.get(ai), p.get(ai)) {
            (Some(o), Some(p)) => (o - p).abs() <= TOLERANCE,
            _ => true,
        })
    })
}

/// The layer whose lock covers the layer at `path`: the outermost locked one around it, else itself.
fn lock_owner(doc: &Document, path: &[usize]) -> LayerId {
    (1..=path.len()).filter_map(|n| doc.layer_at(path.get(..n)?)).find(|l| locked(l.locks)).or_else(|| doc.layer_at(path)).map_or(LayerId(0), |l| l.id)
}

/// Whether a group or artboard around the layer at `path` was deleted too.
fn container_gone(before: &Document, after: &Document, path: &[usize]) -> bool {
    (1..path.len()).filter_map(|n| before.layer_at(path.get(..n)?)).any(|g| after.layer(g.id).is_none())
}

/// Lock Image Pixels: the layer still draws the same content (also its original pixels behind a
/// non-destructive transform).
fn draws_same(a: &Layer, b: &Layer) -> bool {
    content_same(&a.content, &b.content) && xform_same(a, b)
}

/// Lock Position: the content has the same size but sits elsewhere. Groups, fill and adjustment
/// layers have no place of their own.
fn moved(a: &Layer, b: &Layer) -> bool {
    if matches!(a.content, LayerContent::Group(_) | LayerContent::Fill(_) | LayerContent::Adjustment(_)) {
        return a.hr_xform.as_ref().map(|x| x.map) != b.hr_xform.as_ref().map(|x| x.map);
    }
    if a.hr_xform.as_ref().map(|x| x.map) != b.hr_xform.as_ref().map(|x| x.map) {
        return true;
    }
    // A Smart Object's place is its placement: its smart filters (Liquify, Puppet Warp…) may move
    // what it shows, as filters may on any position-locked layer.
    if let (LayerContent::Smart(x), LayerContent::Smart(y)) = (&a.content, &b.content) {
        return x.transform != y.transform || x.perspective != y.perspective || x.warp != y.warp;
    }
    match (crate::layer_multi_cmds::layer_bounds(a), crate::layer_multi_cmds::layer_bounds(b)) {
        (Some(x), Some(y)) => x != y && x.width() == y.width() && x.height() == y.height(),
        _ => false,
    }
}

fn xform_same(a: &Layer, b: &Layer) -> bool {
    match (&a.hr_xform, &b.hr_xform) {
        (None, None) => true,
        (Some(x), Some(y)) => x.map == y.map && crate::layer_multi_cmds::surfaces_same(&x.source, &y.source),
        _ => false,
    }
}

/// fork(artboards): the whole-document shift between `before` and `after` ([`Document::hr_origin`]).
fn origin_shift(before: &Document, after: &Document) -> Option<(i32, i32)> {
    let d = [after.hr_origin[0].checked_sub(before.hr_origin[0])?, after.hr_origin[1].checked_sub(before.hr_origin[1])?];
    if d == [0, 0] {
        return None;
    }
    Some((i32::try_from(d[0]).ok()?, i32::try_from(d[1]).ok()?))
}

/// Whether a locked layer still draws the same: everything (its per-frame masks too) but its name, visibility, locks,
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
        && a.hr_mask_frames == b.hr_mask_frames
        && a.blend_if == b.blend_if
        && a.advanced == b.advanced
        && xform_same(a, b);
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
            // The filter mask is a mask, not the layer's pixels: Lock Image Pixels leaves it
            // editable, as it does the layer mask.
            (x.filter_mask, y.filter_mask) = (None, None);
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

    /// with a locked and an unlocked layer selected, the command runs on the unlocked one
    /// and the locked one leaves the selection (Magnus 2026-12-10).
    #[test]
    fn locked_layers_drop_out_of_a_mixed_selection() {
        let (mut s, locked) = locked_layer();
        let free = s.execute("layer.new.layer", json!({})).unwrap()["layer"].as_u64().unwrap();
        s.execute("paint.stroke", json!({"points": [[30, 30], [40, 40]], "color": "#00ff00", "size": 9})).unwrap();
        s.execute("layer.select", json!({"layer": locked, "mode": "add"})).unwrap();
        s.execute("layer.delete", json!({})).unwrap();
        let d = &s.active().unwrap().doc;
        assert!(d.layer(photocraft_doc::LayerId(locked)).is_some(), "the locked layer stays");
        assert!(d.layer(photocraft_doc::LayerId(free)).is_none(), "the unlocked one went");
    }

    /// Deleting the unlocked group around a locked layer takes it along (Illustrator).
    #[test]
    fn deleting_the_group_around_a_locked_layer_is_allowed() {
        let (mut s, id) = locked_layer();
        let g = s.execute("layer.groupLayers", json!({"layer": id})).unwrap()["layer"].as_u64().unwrap();
        s.execute("layer.delete", json!({"layer": g})).unwrap();
        assert!(s.active().unwrap().doc.layer(photocraft_doc::LayerId(id)).is_none());
    }

    #[test]
    fn select_all_layers_leaves_locked_ones_out() {
        let (mut s, locked) = locked_layer();
        let free = s.execute("layer.new.layer", json!({})).unwrap()["layer"].as_u64().unwrap();
        s.execute("select.allLayers", json!({})).unwrap();
        let sel = s.active().unwrap().selected_layers();
        assert!(sel.contains(&photocraft_doc::LayerId(free)) && !sel.contains(&photocraft_doc::LayerId(locked)));
    }

    /// The refusal names the locked layer, so the toast's Unlock reaches it.
    #[test]
    fn a_refusal_names_the_locked_layer() {
        let (mut s, id) = locked_layer();
        let _ = super::take_refusal();
        // A change the guard refuses (upstream's own position lock already stops layer.translate
        // before the guard runs, with its own error).
        assert!(s.execute("layer.setProps", json!({"layer": id, "opacity": 0.5})).is_err());
        let r = super::take_refusal().unwrap();
        assert_eq!(r.layers, [photocraft_doc::LayerId(id)]);
    }

    /// New documents' Solid Color Background comes fully locked (Magnus 2026-12-10).
    #[test]
    fn a_new_documents_fill_background_is_locked() {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 16, "height": 16, "background": "white", "backgroundLayer": "fill"})).unwrap();
        let d = &s.active().unwrap().doc;
        assert!(d.layers.iter().any(|l| l.name == "Background" && l.locks.all));
    }

    #[test]
    fn rename_hide_and_unlock_stay_allowed() {
        let (mut s, id) = locked_layer();
        s.execute("layer.setProps", json!({"layer": id, "name": "Kept", "visible": false})).unwrap();
        s.execute("layer.setProps", json!({"layer": id, "locks": {"all": false}, "visible": true})).unwrap();
        s.execute("layer.translate", json!({"layer": id, "dx": 5, "dy": 0})).unwrap();
    }

    /// Lock Transparent Pixels: paint landing on see-through pixels is refused, a move is not.
    #[test]
    fn lock_transparency_refuses_paint_outside_but_allows_a_move() {
        let (mut s, id) = locked_layer();
        s.execute("layer.setProps", json!({"layer": id, "locks": {"all": false, "transparency": true}})).unwrap();
        let lid = photocraft_doc::LayerId(id);
        let before = (*s.active().unwrap().doc).clone();
        let mut painted = before.clone();
        if let Some(surf) = painted.layer_mut(lid).and_then(|l| l.surface_mut()) {
            let px = vec![0.0f32; surf.channels()].into_iter().enumerate().map(|(i, _)| if i + 1 == surf.channels() { 1.0 } else { 0.5 }).collect::<Vec<_>>();
            surf.write_pixel(50, 50, &px);
        }
        assert!(super::violation("paint.stroke", &before, &painted).is_some(), "paint outside the pixels is refused");
        s.execute("layer.translate", json!({"layer": id, "dx": 5, "dy": 0})).unwrap();
    }
}
