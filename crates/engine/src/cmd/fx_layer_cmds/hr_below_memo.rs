//! fork(live-effects): the picture under an Adjustment Layer, redrawn only where the layers below
//! changed (UPSTREAM.md › Live Effects › Fast edits under Effects).
//!
//! An Adjustment Layer's Effects start from the composite of every layer below it. A brush dab on
//! one of those layers used to composite them all again over the whole board. The last few
//! composites are remembered with the layers they were made from; the next one asks the
//! document's own damage walk ([`crate::layer_multi_cmds::step_damage`], what the canvas uses to
//! redraw after an edit) what changed, and composites only that rectangle into the remembered
//! picture. The Effects on top then re-run only around it (`smart_cmds::hr_incremental`).

use std::sync::{Mutex, PoisonError};

use photocraft_doc::{Document, Layer, SmartContentsId};
use photocraft_geom::Rect;
use photocraft_raster::Surface;

struct Below {
    /// fork(live-effects): the Adjustment Layer it was made for: each keeps its own, so two stacked ones
    /// don't take each other's (they did, and every dab composited the whole board twice).
    contents: SmartContentsId,
    doc: Document,
    area: Rect,
    surface: Surface,
}

static BELOW: Mutex<Vec<Below>> = Mutex::new(Vec::new());
/// At most this many pictures, within `smart_cmds::hr_budget::below` bytes (sized by the RAM).
const KEPT: usize = 16;

/// `below` composited over `area` in `doc`'s pixel format, as `photocraft_compose::composite_to_surface`.
pub(super) fn composite(doc: &Document, below: &[Layer], area: Rect, contents: SmartContentsId) -> Surface {
    let fmt = doc.pixel_format();
    let mut d = doc.clone();
    d.layers = below.to_vec();
    let found = {
        let kept = BELOW.lock().unwrap_or_else(PoisonError::into_inner);
        // Its own picture first (the usual case: something below it changed a little), else the
        // nearest other one (a new or duplicated Adjustment Layer). Shared tiles: no copy.
        let own = kept.iter().find(|m| m.contents == contents && m.area == area && m.surface.format() == fmt);
        let near = |m: &Below| Some((m.surface.clone(), crate::layer_multi_cmds::step_damage(&m.doc, &d)?.intersect(&area)));
        own.and_then(near).or_else(|| {
            kept.iter().filter(|m| m.contents != contents && m.area == area && m.surface.format() == fmt).filter_map(near).min_by_key(|(_, r)| r.size().area())
        })
    };
    let surface = match found {
        // Most of the picture changed: composite it whole.
        Some((_, r)) if r.size().area().saturating_mul(3) > area.size().area() => photocraft_compose::composite_to_surface(&d, area, fmt, None),
        Some((old, r)) if r.is_empty() => old,
        Some((mut old, r)) => {
            let part = photocraft_compose::composite_to_surface(&d, r, fmt, None);
            old.write_region(r, &part.read_region(r));
            old
        }
        None => photocraft_compose::composite_to_surface(&d, area, fmt, None),
    };
    let mut kept = BELOW.lock().unwrap_or_else(PoisonError::into_inner);
    kept.retain(|m| m.contents != contents);
    kept.push(Below { contents, doc: d, area, surface: surface.clone() });
    let bytes = |m: &Below| m.surface.tile_count().saturating_mul(m.surface.format().bytes_per_pixel()).saturating_mul(photocraft_geom::TILE_SIZE as usize * photocraft_geom::TILE_SIZE as usize);
    while kept.len() > 1 && (kept.len() > KEPT || kept.iter().map(bytes).sum::<usize>() > crate::smart_cmds::hr_budget::below()) {
        kept.remove(0);
    }
    surface
}

/// How much of `area` changed below Adjustment Layer `contents` since its last render, 0 to 1. All of
/// it when that isn't known.
pub(super) fn changed_share(doc: &Document, below: &[Layer], area: Rect, contents: SmartContentsId) -> f64 {
    let mut d = doc.clone();
    d.layers = below.to_vec();
    let kept = BELOW.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(m) = kept.iter().find(|m| m.contents == contents && m.area == area) else { return 1.0 };
    let Some(r) = crate::layer_multi_cmds::step_damage(&m.doc, &d) else { return 1.0 };
    r.intersect(&area).size().area() as f64 / (area.size().area() as f64).max(1.0)
}

/// Forget every remembered picture (Edit › Purge).
pub(crate) fn purge() {
    BELOW.lock().unwrap_or_else(PoisonError::into_inner).clear();
}

/// `f` with no remembered picture to start from.
#[cfg(test)]
pub(super) fn without<R>(f: impl FnOnce() -> R) -> R {
    let kept = std::mem::take(&mut *BELOW.lock().unwrap_or_else(PoisonError::into_inner));
    let r = f();
    *BELOW.lock().unwrap_or_else(PoisonError::into_inner) = kept;
    r
}
