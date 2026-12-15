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

use photocraft_doc::{Document, Layer};
use photocraft_geom::Rect;
use photocraft_raster::Surface;

struct Below {
    doc: Document,
    area: Rect,
    surface: Surface,
}

static BELOW: Mutex<Vec<Below>> = Mutex::new(Vec::new());
const KEPT: usize = 4;

/// `below` composited over `area` in `doc`'s pixel format, as `photocraft_compose::composite_to_surface`.
pub(super) fn composite(doc: &Document, below: &[Layer], area: Rect) -> Surface {
    let fmt = doc.pixel_format();
    let mut d = doc.clone();
    d.layers = below.to_vec();
    let found = {
        let mut kept = BELOW.lock().unwrap_or_else(PoisonError::into_inner);
        let best = kept
            .iter()
            .enumerate()
            .filter(|(_, m)| m.area == area && m.surface.format() == fmt)
            .filter_map(|(i, m)| Some((i, crate::layer_multi_cmds::step_damage(&m.doc, &d)?.intersect(&area))))
            .min_by_key(|(_, r)| r.size().area());
        best.map(|(i, r)| (kept.remove(i).surface, r))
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
    kept.push(Below { doc: d, area, surface: surface.clone() });
    while kept.len() > KEPT {
        kept.remove(0);
    }
    surface
}

/// Forget every remembered picture (Edit › Purge).
pub(crate) fn purge() {
    BELOW.lock().unwrap_or_else(PoisonError::into_inner).clear();
}
