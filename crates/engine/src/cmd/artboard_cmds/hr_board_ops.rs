//! fork(artboards): Image › Image Rotation, Trim and Reveal All work on the active artboard, as they would
//! on a canvas (UPSTREAM.md › The active artboard is the canvas). Other boards are left alone.
//! Each returns `None` when upstream's whole-document command already does the same thing: the
//! model is off, there is no board, or the only board covers the whole document.

use photocraft_doc::{Document, Layer, LayerId};
use photocraft_geom::Rect;
use serde_json::{Value, json};

use super::hr_canvas;
use crate::{EngineError, Result, Session};

/// The active board and its rect, when it is not the whole document.
fn own_board(s: &Session) -> Option<(LayerId, Rect)> {
    let d = s.active()?;
    let id = hr_canvas::board(&d.doc, d.active_layer)?;
    let r = d.doc.layer(id)?.artboard()?.rect;
    let alone = d.doc.artboards().len() == 1 && r == d.doc.bounds() && d.doc.layers.iter().all(|l| l.artboard().is_some());
    (!alone && !r.is_empty()).then_some((id, r))
}

/// Image › Image Rotation (90°, 180°, flips) on the active board: the board and everything on it
/// turn about the board's centre; a 90° turn swaps its width and height there.
pub(crate) fn turn(s: &mut Session, label: &str, t: crate::canvas_geom::Turn) -> Option<Result<Value>> {
    let (id, _) = own_board(s)?;
    Some(
        s.edit(label, |doc, _| {
            turn_in(doc, id, t)?;
            let _shift = super::fit_canvas(doc);
            Ok(())
        })
        .map(|_| Value::Null),
    )
}

fn turn_in(doc: &mut Document, id: LayerId, t: crate::canvas_geom::Turn) -> Result<()> {
    let r = doc.layer(id).and_then(Layer::artboard).map(|a| a.rect).ok_or_else(|| EngineError::Other("no artboard".into()))?;
    let mut one = super::artboard_document(doc, id)?.ok_or_else(|| EngineError::Other("no artboard".into()))?;
    crate::canvas_geom::turn_canvas(&mut one, t);
    let (w, h) = (one.size.width, one.size.height);
    // The turned board keeps its centre.
    let x0 = i32::try_from((i64::from(r.x0) + i64::from(r.x1) - i64::from(w)) / 2).map_err(|_| EngineError::Other("the artboard is too far out".into()))?;
    let y0 = i32::try_from((i64::from(r.y0) + i64::from(r.y1) - i64::from(h)) / 2).map_err(|_| EngineError::Other("the artboard is too far out".into()))?;
    let mut group = one.layers.into_iter().find(|l| l.id == id).ok_or_else(|| EngineError::Other("no artboard".into()))?;
    crate::commands::translate_layer(doc, &mut group, x0, y0);
    crate::vector_cmds::translate_vectors(doc, &mut group, f64::from(x0), f64::from(y0));
    if let Some(a) = group.artboard_mut() {
        a.rect = Rect::from_xywh(x0, y0, w, h);
    }
    let slot = doc.layers.iter_mut().find(|l| l.id == id).ok_or_else(|| EngineError::Other("no artboard".into()))?;
    *slot = group;
    Ok(())
}

/// Image › Trim on the active board: the board shrinks to its own content (pixels past it stay,
/// hidden), judged as upstream's Trim judges a canvas.
pub(crate) fn trim(s: &mut Session, p: &Value) -> Option<Result<Value>> {
    let (id, r) = own_board(s)?;
    Some((|| {
        let doc = s.active().ok_or(EngineError::NoDocument)?.doc.clone();
        let one = super::artboard_document(&doc, id)?.ok_or_else(|| EngineError::Other("no artboard".into()))?;
        // Upstream's Trim on the board alone, as its own document (a board covering its whole
        // document: no recursion back here).
        let mut t = Session::new();
        t.add_document(one, None);
        let got = t.execute("image.trim", p.clone())?;
        let num = |k: &str| got.get(k).and_then(Value::as_i64).and_then(|v| i32::try_from(v).ok()).unwrap_or(0);
        let rect = Rect::from_xywh(r.x0 + num("x"), r.y0 + num("y"), num("width").max(1) as u32, num("height").max(1) as u32);
        resize(s, id, rect, "Trim")?;
        Ok(json!({"x": rect.x0, "y": rect.y0, "width": rect.width(), "height": rect.height()}))
    })())
}

/// Image › Reveal All on the active board: the board grows to every pixel of its layers.
pub(crate) fn reveal_all(s: &mut Session) -> Option<Result<Value>> {
    let (id, r) = own_board(s)?;
    let doc = &s.active()?.doc;
    let board = doc.layer(id)?;
    let mut all = r;
    let mut stack: Vec<&Layer> = board.children().unwrap_or_default().iter().collect();
    while let Some(l) = stack.pop() {
        if let Some(src) = l.source_surface() {
            all = all.union(&crate::extra_cmds::visible_bounds(src, r));
        }
        stack.extend(l.children().unwrap_or_default().iter());
    }
    if all == r {
        return Some(Ok(json!({"changed": false})));
    }
    Some(resize(s, id, all, "Reveal All").map(|_| json!({"changed": true})))
}

/// Sets board `id` to `rect` without moving its layers, as one history step named `label`.
fn resize(s: &mut Session, id: LayerId, rect: Rect, label: &str) -> Result<()> {
    let r = [i64::from(rect.x0), i64::from(rect.y0), i64::from(rect.width()), i64::from(rect.height())];
    crate::analysis_cmds::compound(s, label, |s| s.execute("layer.artboard.set", json!({"layer": id.0, "rect": r, "moveContents": false})).map(|_| ()))?;
    Ok(())
}
