//! fork(live-effects): what shows between a click and the render it needs (UPSTREAM.md › Adjustment
//! Layers show the change at once).
//!
//! An Adjustment Layer covers everything below it with its render. Hiding a layer under it left the
//! old render on screen until the new one was done: seconds on a very large artboard, which looks
//! as if nothing happened. So before the full renders ([`super::hr_live_job`]) the worker makes
//! rough ones from a reduced copy ([`super::hr_live_draft::rough`]), every outdated layer bottom to
//! top, and they go in together. An Adjustment Layer that can't be rendered reduced (grain is
//! about single pixels) shows the picture below without its Effects meanwhile.
//!
//! Only for a change that is worth it ([`crate::fx_layer_cmds::shows_far_off`]): after a brush dab
//! the old render is right nearly everywhere. A rough render is never recorded as current, so the
//! full one always follows.

use std::sync::Arc;

use photocraft_doc::{Document, LayerContent, LayerId};
use photocraft_raster::Surface;

use crate::fx_layer_cmds as fx;

/// Rough pictures for some layers of the document state they were made from.
pub(crate) struct Preview {
    of: Arc<Document>,
    renders: Vec<(LayerId, Option<Surface>)>,
}

impl Preview {
    /// Shows it in `doc`, when that is still the state it was made for.
    pub(crate) fn put(self, doc: &mut Document) -> bool {
        if !crate::layer_multi_cmds::same_pixels(&self.of, doc) {
            return false;
        }
        for (id, px) in self.renders {
            fx::set_render(doc, id, px);
        }
        true
    }
}

/// Rough pictures for the outdated layers of `doc` (all but `skip`), or `None` when none is worth
/// it. Gives up as soon as `newer` says another state waits.
pub(crate) fn make(doc: &Arc<Document>, skip: &[LayerId], newer: &dyn Fn() -> bool) -> Option<Preview> {
    let mut d = (**doc).clone();
    let mut renders: Vec<(LayerId, Option<Surface>)> = Vec::new();
    let mut looked: Vec<LayerId> = skip.to_vec();
    let mut keys = Vec::new();
    // The lowest first; each one decides what the layers above it are made from.
    while let Some(id) = super::hr_live_job::stale(&d).into_iter().find(|id| !looked.contains(id)) {
        if newer() {
            return None;
        }
        looked.push(id);
        let Some(l) = d.layer(id) else { continue };
        let effect_layer = fx::is_effect_layer(l);
        if !renders.is_empty()
            && let Some(k) = fx::below_key(&d, l)
        {
            keys.push(k);
        }
        let known = fx::hr_effect_shown::remembered(&d, l);
        let area = fx::below_area(&d, l).unwrap_or(d.bounds()).size().area() as i64;
        let slow = match &l.content {
            LayerContent::Smart(sm) if effect_layer => super::hr_live_async::maybe_slow(sm, area),
            _ => l.effects.live.as_deref().is_some_and(|sm| super::hr_live_async::maybe_slow(sm, area)),
        };
        if known.is_none() && !(slow && fx::shows_far_off(&d, l)) {
            continue;
        }
        let px = known.or_else(|| super::hr_live_draft::rough(&d, id));
        // Only for a long wait: a short one would flash.
        let bare = matches!(&l.content, LayerContent::Smart(sm) if effect_layer && super::hr_live_async::takes_long(sm, area));
        if px.is_none() && !bare {
            continue;
        }
        fx::set_render(&mut d, id, px.clone());
        renders.push((id, px));
    }
    // The rough pictures below were looked up once: their pixels are not held on to.
    fx::forget_sources(&keys);
    (!renders.is_empty() && !newer()).then(|| Preview { of: doc.clone(), renders })
}
