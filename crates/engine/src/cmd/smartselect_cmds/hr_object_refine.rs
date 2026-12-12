//! fork(ai-selection): Object Selection refine clicks (Magnus 2026-12-12, feature review Q14).
//!
//! Right after Object Selection picked an object with the AI model, and while nothing else has
//! changed, a ⇧-click near that object adds a "this belongs to it" point and an ⌥-click inside it
//! adds a "not this part" point: the model runs again with every click so far and the object is
//! replaced, instead of a whole other object being added or subtracted. Clicks elsewhere, other
//! modes, any edit in between, or no AI model keep the classic behaviour.

use std::sync::{Arc, Weak};

use photocraft_algo::segment::ai;
use photocraft_algo::selection::{Region, SelectionMode, combine_region};
use photocraft_doc::{Document, LayerId};
use photocraft_geom::Rect;
use photocraft_raster::Surface;
use serde_json::{Value, json};

use super::{sampled_target, with_doc_sampler};
use crate::{Result, Session};

/// Most clicks one object keeps (SAM is trained on a handful).
const MAX_POINTS: usize = 16;

/// The object Object Selection just picked, while it can still be refined.
#[derive(Default)]
pub struct ObjectRefine {
    /// The document right after the object went in: refining needs it unchanged (same `Arc`).
    doc: Weak<Document>,
    target: Option<LayerId>,
    all_layers: bool,
    /// The selection before the object went in, and how the object combined with it.
    before: Option<Surface>,
    mode: SelectionMode,
    points: Vec<(f32, f32, bool)>,
    rect: Option<Rect>,
    object: Option<Arc<Region>>,
}

impl std::fmt::Debug for ObjectRefine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ObjectRefine").field("points", &self.points.len()).field("rect", &self.rect).finish()
    }
}

/// What the current selection is before an Object Selection, for [`remember`].
pub(super) fn selection_before(s: &Session) -> Option<Surface> {
    s.active().and_then(|d| d.doc.selection.clone())
}

/// Keeps the object just applied (`out` from `apply`) refinable.
pub(super) fn remember(
    s: &mut Session,
    p: &Value,
    out: &Value,
    before: Option<Surface>,
    mode: SelectionMode,
    start: (Vec<(f32, f32, bool)>, Option<Rect>),
    object: Option<Arc<Region>>,
) {
    let all_layers = super::b(p, "sampleAllLayers", false);
    let changed = out.get("changed").and_then(Value::as_bool) == Some(true);
    s.object_refine = match (s.active(), object) {
        (Some(d), Some(object)) if changed && matches!(mode, SelectionMode::Replace | SelectionMode::Add | SelectionMode::Subtract) => ObjectRefine {
            doc: Arc::downgrade(&d.doc),
            target: sampled_target(&d.doc, d.active_layer, all_layers),
            all_layers,
            before,
            mode,
            points: start.0,
            rect: start.1,
            object: Some(object),
        },
        _ => ObjectRefine::default(),
    };
}

/// A ⇧/⌥ click at (`x`, `y`) that refines the object just picked: `Some(result)`, or `None` when
/// this click is an ordinary Object Selection click.
pub(super) fn refine(s: &mut Session, p: &Value, x: f32, y: f32, mode: SelectionMode) -> Result<Option<Value>> {
    let positive = match mode {
        SelectionMode::Add => true,
        SelectionMode::Subtract => false,
        _ => return Ok(None),
    };
    let Some(d) = s.active() else { return Ok(None) };
    let r = &s.object_refine;
    let all_layers = super::b(p, "sampleAllLayers", false);
    let same_doc = r.doc.upgrade().is_some_and(|doc| Arc::ptr_eq(&doc, &d.doc));
    let Some(object) = r.object.clone() else { return Ok(None) };
    if !same_doc || r.all_layers != all_layers || r.target != sampled_target(&d.doc, d.active_layer, all_layers) || r.points.len() >= MAX_POINTS {
        return Ok(None);
    }
    let (px, py) = (x.floor() as i32, y.floor() as i32);
    let hit = if positive {
        // A part the object missed lies next to it: within a quarter of its size.
        let b = object.bbox;
        b.inflate((b.width().max(b.height()) / 4).max(8) as i32).contains(px, py)
    } else {
        object.at(px, py) >= 0.5
    };
    if !hit {
        return Ok(None);
    }
    let mut points = r.points.clone();
    points.push((x, y, positive));
    let (rect, before, first_mode) = (r.rect, r.before.clone(), r.mode);
    let doc = Arc::clone(&d.doc);
    let found = with_doc_sampler(&doc, d.active_layer, all_layers, |smp, doc| ai::object_with_prompt(smp, crate::artboard_cmds::hr_canvas::at_point(doc, f64::from(x), f64::from(y)), &points, rect)); // fork(artboards): the board clicked on
    let Some(found) = found else { return Ok(None) }; // no AI model: the classic click
    let Some(region) = found else {
        // The model found nothing with this click: keep the object as it is.
        return Ok(Some(json!({"selected": d.doc.selection.is_some(), "changed": false, "refined": true})));
    };
    let bbox = region.bbox;
    let selected = s.edit("Object Selection", |doc, _| {
        doc.selection = combine_region(before.as_ref(), Some(&region), first_mode);
        Ok(doc.selection.is_some())
    })?;
    if let Some(d) = s.active() {
        let doc = Arc::downgrade(&d.doc);
        let r = &mut s.object_refine;
        r.doc = doc;
        r.points = points;
        r.object = Some(Arc::new(region));
    }
    Ok(Some(json!({
        "selected": selected,
        "changed": true,
        "refined": true,
        "bounds": [bbox.x0, bbox.y0, bbox.width() as i32, bbox.height() as i32],
    })))
}
