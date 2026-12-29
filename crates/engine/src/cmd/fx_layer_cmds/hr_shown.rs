//! fork(live-effects): which render a layer's Effects show, and what it was made from (UPSTREAM.md › Live
//! Effects › Effects that stopped showing).
//!
//! Effects used to count as up to date when the global source memo ([`super::LIVE_MEMOS`]) said
//! their pixels had been rendered. That memo is written when a render *starts*, so a background
//! render that was cancelled, dropped (another job was running) or never installed left it saying
//! "done" while the layer still showed an older render, or none: the effects went silently
//! inactive until an edit or Undo happened to change the layer's pixels again. It also looked only
//! at the layer's pixels and masks, so anything else that changed the result without an explicit
//! re-render (a setting, an effect switched on, an effect mask) went unseen.
//!
//! Now each installed render is recorded with the full [`stamp`] of what it was made from, next to
//! the identity of the render itself (its tiles by address). A stack is up to date only when the
//! render the layer shows right now is one recorded for the inputs it has right now
//! ([`shows_current`]); anything else re-renders (cheaply: the stage cache keeps finished stages).

use std::sync::{Mutex, PoisonError, Weak};

use photocraft_doc::{Document, Layer, LayerContent, LayerId, SmartContentsId};
use photocraft_raster::{Surface, Tile};

struct Shown {
    contents: SmartContentsId,
    stamp: [u8; 32],
    /// The list of Effects it was made with.
    list: [u8; 32],
    render: [u8; 32],
    /// The render's tiles, held weakly so no other tile can take their address while the entry
    /// lives (no pixels are kept).
    #[allow(dead_code)] // held, never read: see above
    pins: Vec<Weak<Tile>>,
}

static SHOWN: Mutex<Vec<Shown>> = Mutex::new(Vec::new());
/// Renders remembered per stack: the current one and a few that Undo can bring back.
const PER_STACK: usize = 6;
/// Renders remembered in all.
const ENTRIES: usize = 4096;

fn lock() -> std::sync::MutexGuard<'static, Vec<Shown>> {
    SHOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Everything layer `l`'s Effects render from: the filters and their settings, the stage and
/// Effects masks, the layer's masks, the depth a live Lens Blur reads, the canvas and format, and
/// its pixels (tiles by address, a group's children, a fill's settings).
pub(crate) fn stamp(doc: &Document, l: &Layer) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(&l.id.0.to_le_bytes());
    h.update(format!("{:?}|{:?}|{:?}", doc.pixel_format(), doc.bounds(), doc.global_light).as_bytes());
    if let Some(sm) = l.effects.live.as_deref() {
        h.update(&sm.contents_id.0.to_le_bytes());
        h.update(serde_json::to_string(&sm.smart_filters).unwrap_or_default().as_bytes());
        h.update(&[u8::from(sm.filters_enabled)]);
        if let Some(m) = &sm.filter_mask {
            h.update(&super::mask_fingerprint(m));
        }
    }
    for (id, m) in &l.effects.stage_masks {
        h.update(&id.to_le_bytes());
        h.update(&super::mask_fingerprint(m));
    }
    h.update(&super::masks_fingerprint(Some(l)));
    h.update(&crate::cmd::hr_live_depth::stack_key(doc, l.id));
    // fork(live-effects): Fill is applied inside the stack when an effect keeps its strength (hr_fill_split).
    if l.fill_in_stack() {
        h.update(format!("fill|{}|{}", l.fill_opacity.to_bits(), l.advanced.blend_interior).as_bytes());
    }
    match (&l.content, l.source_surface()) {
        (_, Some(s)) => h.update(&print(s).0),
        (LayerContent::Group(_), None) => h.update(&super::group_fingerprint(l).0),
        (LayerContent::Fill(_), None) => h.update(&super::fill_fingerprint(l, crate::artboard_cmds::hr_canvas::layer_rect(doc, l.id))),
        _ => h.update(b"none"),
    };
    *h.finalize().as_bytes()
}

/// `s` by its format and tiles' addresses (no pixel reads), with the tiles it names.
pub(super) fn print(s: &Surface) -> ([u8; 32], Vec<Weak<Tile>>) {
    let mut h = blake3::Hasher::new();
    h.update(format!("{:?}", s.format()).as_bytes());
    for v in s.default_pixel() {
        h.update(&v.to_bits().to_le_bytes());
    }
    let mut tiles: Vec<_> = s.tiles().collect();
    tiles.sort_by_key(|(c, _)| (c.ty, c.tx));
    let mut pins = Vec::with_capacity(tiles.len());
    for (c, t) in tiles {
        h.update(&c.tx.to_le_bytes());
        h.update(&c.ty.to_le_bytes());
        h.update(&(std::sync::Arc::as_ptr(t) as usize as u64).to_le_bytes());
        pins.push(std::sync::Arc::downgrade(t));
    }
    (*h.finalize().as_bytes(), pins)
}

/// Record that layer `id` of `doc` now shows a render made from its current inputs. Call right
/// after putting a finished render in its stack's cache.
pub(crate) fn note(doc: &Document, id: LayerId) {
    let Some(l) = doc.layer(id) else { return };
    let Some(sm) = l.effects.live.as_deref() else { return };
    let Some(cache) = sm.cache.as_ref() else { return };
    let (render, pins) = print(cache);
    let entry = Shown { contents: sm.contents_id, stamp: stamp(doc, l), list: super::list_print(sm), render, pins };
    let mut shown = lock();
    shown.retain(|s| !(s.contents == entry.contents && s.stamp == entry.stamp));
    let mine = shown.iter().filter(|s| s.contents == entry.contents).count();
    if mine >= PER_STACK
        && let Some(i) = shown.iter().position(|s| s.contents == entry.contents)
    {
        shown.remove(i);
    }
    shown.push(entry);
    let over = shown.len().saturating_sub(ENTRIES);
    shown.drain(..over);
}

/// The list of Effects the render stack `sm` shows was made with; `None` when that isn't known.
pub(super) fn list_of(sm: &photocraft_doc::SmartObject) -> Option<[u8; 32]> {
    let render = print(sm.cache.as_ref()?).0;
    lock().iter().rev().find(|s| s.contents == sm.contents_id && s.render == render).map(|s| s.list)
}

/// Whether layer `l` of `doc` shows a render of its Effects made from exactly the inputs it has
/// now. `false` with no render at all.
pub(crate) fn shows_current(doc: &Document, l: &Layer) -> bool {
    let Some(sm) = l.effects.live.as_deref() else { return true };
    let Some(cache) = sm.cache.as_ref() else { return false };
    let st = stamp(doc, l);
    let render = print(cache).0;
    lock().iter().any(|s| s.contents == sm.contents_id && s.stamp == st && s.render == render)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::Session;

    fn blurred_layer() -> (Document, LayerId) {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 48, "height": 48, "background": "transparent"})).unwrap();
        s.execute("layer.new.layer", json!({})).unwrap();
        let id = s.active().unwrap().active_layer.unwrap();
        s.edit("pixels", |doc, _| {
            let surf = doc.layer_mut(id).unwrap().surface_mut().unwrap();
            let fmt = surf.format();
            let r = photocraft_geom::Rect::new(16, 16, 32, 32);
            let px: Vec<f32> = (0..r.width() * r.height()).flat_map(|_| photocraft_raster::from_rgba(&fmt, [1.0, 0.0, 0.0, 1.0])).collect();
            surf.write_region(r, &px);
            Ok(())
        })
        .unwrap();
        s.execute("filter.blur.gaussianBlur", json!({"radius": 3})).unwrap();
        ((*s.active().unwrap().doc).clone(), id)
    }

    /// A render that was started but never shown (a dropped background render) left the stack
    /// counted as rendered, and its effects went missing until the pixels changed again.
    #[test]
    fn a_render_that_never_showed_is_rendered_again() {
        let (mut doc, id) = blurred_layer();
        assert!(shows_current(&doc, doc.layer(id).unwrap()), "the first render shows");
        let shown = doc.layer(id).unwrap().effects.live.as_ref().unwrap().cache.clone().unwrap();
        // The layer loses its render without the pixels changing.
        doc.layer_mut(id).unwrap().effects.live.as_mut().unwrap().cache = Some(Surface::new(shown.format()));
        assert!(!shows_current(&doc, doc.layer(id).unwrap()));
        crate::fx_layer_cmds::refresh_live(&mut doc);
        let back = doc.layer(id).unwrap().effects.live.as_ref().unwrap().cache.clone().unwrap();
        assert!(back.content_bounds().width() > 16, "the blur shows again, wider than the square");
    }

    /// A setting changed without an explicit re-render is seen by the next edit.
    #[test]
    fn a_changed_setting_is_rendered_by_the_next_edit() {
        let (mut doc, id) = blurred_layer();
        let before = doc.layer(id).unwrap().effects.live.as_ref().unwrap().cache.clone().unwrap().content_bounds();
        let sm = doc.layer_mut(id).unwrap().effects.live.as_mut().unwrap();
        sm.smart_filters[0].params["radius"] = json!(10);
        crate::fx_layer_cmds::refresh_live(&mut doc);
        let after = doc.layer(id).unwrap().effects.live.as_ref().unwrap().cache.clone().unwrap().content_bounds();
        assert!(after.width() > before.width(), "the larger radius spreads further");
    }
}
