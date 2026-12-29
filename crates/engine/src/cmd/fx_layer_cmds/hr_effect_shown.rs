//! fork(live-effects): which render each Adjustment Layer shows, and the last few it showed
//! (UPSTREAM.md › Adjustment Layers never freeze the app).
//!
//! An Adjustment Layer covers everything below it with its render, so an outdated one that counts
//! as current hides a layer pasted below. It used to be enough that *some* render had been made
//! from the layer's inputs; Undo brings back a document that holds an older render, and nothing
//! rendered it again. Now, as for the other Effects ([`super::hr_shown`]), a layer is up to date
//! only when the very render it holds is one recorded for the inputs it has now.
//!
//! The renders of the last few states are kept too (within `smart_cmds::hr_budget::renders`): an
//! eye switched off and on again, or an Undo, gets its picture back at once instead of rendering
//! the same thing again.

use std::sync::{Mutex, PoisonError, Weak};

use photocraft_doc::{Document, Layer, LayerContent, LayerId, SmartContentsId};
use photocraft_raster::{Surface, Tile};

struct Shown {
    contents: SmartContentsId,
    /// The picture below it was made from ([`super::source`]'s key).
    source: [u8; 32],
    stamp: [u8; 32],
    /// The list of Effects it was made with.
    list: [u8; 32],
    render: [u8; 32],
    /// Keeps the tiles' addresses from being reused while the entry lives (no pixels are kept).
    #[allow(dead_code)] // held, never read: see above
    pins: Vec<Weak<Tile>>,
    /// The render itself, while the budget allows.
    surface: Option<Surface>,
    bytes: usize,
}

/// Most recently shown last.
static SHOWN: Mutex<Vec<Shown>> = Mutex::new(Vec::new());
/// States remembered per layer: on and off, and one more on each side.
pub(super) const PER_LAYER: usize = 4;
const ENTRIES: usize = 512;

fn lock() -> std::sync::MutexGuard<'static, Vec<Shown>> {
    SHOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Adjustment Layer `id` of `doc` shows a render of its current inputs now. Nothing for any other
/// layer, or one without a render.
pub(crate) fn note(doc: &Document, id: LayerId) {
    let Some(l) = doc.layer(id) else { return };
    let LayerContent::Smart(sm) = &l.content else { return };
    let Some((source, stamp)) = super::effect_stamps(doc, l) else { return };
    let Some(cache) = sm.cache.as_ref().filter(|c| c.tile_count() > 0) else { return };
    let (render, pins) = super::hr_shown::print(cache);
    let bytes = cache.tiles().fold(0usize, |n, (_, t)| n.saturating_add(t.len()));
    let entry = Shown { contents: sm.contents_id, source, stamp, list: super::list_print(sm), render, pins, surface: Some(cache.clone()), bytes };
    let forgotten = {
        let mut shown = lock();
        shown.retain(|s| !(s.contents == entry.contents && s.stamp == entry.stamp));
        shown.push(entry);
        trim(&mut shown, crate::smart_cmds::hr_budget::renders())
    };
    super::forget_sources(&forgotten);
}

/// Drops the oldest states past the limits. The newest state of each layer is always kept, without
/// its pixels when they don't fit. Returns the pictures below no entry needs any more.
fn trim(shown: &mut Vec<Shown>, budget: usize) -> Vec<[u8; 32]> {
    let mut gone = Vec::new();
    let mut kept: Vec<Shown> = Vec::with_capacity(shown.len());
    let mut held = 0usize;
    for mut s in shown.drain(..).rev() {
        let mine = kept.iter().filter(|k| k.contents == s.contents).count();
        let fits = held.saturating_add(s.bytes) <= budget;
        if kept.len() >= ENTRIES || mine >= PER_LAYER || (mine > 0 && !(fits && s.surface.is_some())) {
            gone.push(s.source);
            continue;
        }
        if fits && s.surface.is_some() {
            held += s.bytes;
        } else {
            s.surface = None;
        }
        kept.push(s);
    }
    kept.reverse();
    gone.retain(|g| !kept.iter().any(|k| k.source == *g));
    *shown = kept;
    gone
}

/// The list of Effects the render stack `sm` shows was made with; `None` when that isn't known.
pub(super) fn list_of(sm: &photocraft_doc::SmartObject) -> Option<[u8; 32]> {
    let render = super::hr_shown::print(sm.cache.as_ref()?).0;
    lock().iter().rev().find(|s| s.contents == sm.contents_id && s.render == render).map(|s| s.list)
}

/// Whether Adjustment Layer `l` shows a render of exactly its current inputs. `true` for any other
/// layer.
pub(super) fn shows_current(doc: &Document, l: &Layer) -> bool {
    let LayerContent::Smart(sm) = &l.content else { return true };
    let Some((_, stamp)) = super::effect_stamps(doc, l) else { return true };
    let Some(cache) = sm.cache.as_ref().filter(|c| c.tile_count() > 0) else { return false };
    let render = super::hr_shown::print(cache).0;
    lock().iter().any(|s| s.contents == sm.contents_id && s.stamp == stamp && s.render == render)
}

/// The render Adjustment Layer `l` showed the last time its inputs were what they are now.
pub(crate) fn remembered(doc: &Document, l: &Layer) -> Option<Surface> {
    let LayerContent::Smart(sm) = &l.content else { return None };
    let (_, stamp) = super::effect_stamps(doc, l)?;
    lock().iter().rev().find(|s| s.contents == sm.contents_id && s.stamp == stamp)?.surface.clone()
}

/// Forget every remembered render (Edit › Purge, or memory ran short). Returns the bytes released.
pub(crate) fn purge() -> usize {
    lock().iter_mut().filter_map(|s| s.surface.take().map(|_| s.bytes)).sum()
}
