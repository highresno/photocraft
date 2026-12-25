//! fork(artboards): Image › Image Rotation (90°, 180°, flips and Arbitrary), Trim and Reveal All work on
//! the active artboard, as they would on a canvas (UPSTREAM.md › The active artboard is the canvas).
//! Other boards are left alone. The board's guides turn with a 90°/180° turn or flip, and go (as on
//! upstream's canvas) with an Arbitrary angle.
//! Each returns `None` when upstream's whole-document command already does the same thing: the
//! model is off, there is no board, or the only board covers the whole document.

use photocraft_doc::{Document, Layer, LayerContent, LayerId};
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
    one.timeline = None; // the keys follow below, once the board is back
    let poses = stored_poses(doc, id);
    crate::canvas_geom::turn_canvas(&mut one, t);
    let [x0, y0] = put_back(doc, id, r, one)?;
    // The board's guides turn with it: the turn about the board's own corner, then to where the
    // turned board now sits.
    let local = t.affine(f64::from(r.width()), f64::from(r.height())).m;
    let (ox, oy) = (f64::from(r.x0), f64::from(r.y0));
    let m = [
        local[0],
        local[1],
        local[2],
        local[3],
        local[4] - local[0] * ox - local[2] * oy + f64::from(x0),
        local[5] - local[1] * ox - local[3] * oy + f64::from(y0),
    ];
    turn_guides(&mut doc.guides, id, m);
    follow(doc, id, poses, &photocraft_geom::Affine { m });
    Ok(())
}

/// fork(animation): the remembered poses of the layers on board `id`.
fn stored_poses(doc: &Document, id: LayerId) -> Vec<(LayerId, [f64; 4])> {
    crate::cmd::hr_anim_map::inside(doc, id).into_iter().filter_map(|i| Some((i, photocraft_doc::hr_anim::stored_pose(doc.layer(i)?)?))).collect()
}

/// fork(animation): the board's layers turned by `a`: from the `poses` they had, their poses and keys
/// follow in one step (the turn itself happened in the board's own document).
fn follow(doc: &mut Document, id: LayerId, poses: Vec<(LayerId, [f64; 4])>, a: &photocraft_geom::Affine) {
    for (i, p) in poses {
        if let Some(l) = doc.layer_mut(i) {
            photocraft_doc::hr_anim::set_stored_pose(l, p);
        }
    }
    let ids = crate::cmd::hr_anim_map::inside(doc, id);
    crate::cmd::hr_anim_map::follow(doc, a, Some(&ids));
}

/// Maps the guides of `board` by the axis-aligned affine `m` (`[a, b, c, d, e, f]`: (x, y) →
/// (a·x + c·y + e, b·x + d·y + f)); a 90° map turns a vertical guide into a horizontal one. Their
/// colours and board go along.
fn turn_guides(g: &mut photocraft_doc::Guides, board: LayerId, m: [f64; 6]) {
    let swaps = m[0].abs() < 1e-12 && m[3].abs() < 1e-12;
    let owned: Vec<(bool, f64)> = g.hr_boards.iter().filter(|b| b.board == board).map(|b| (b.vertical, b.position)).collect();
    let mut moved = Vec::new();
    for (vertical, pos) in owned {
        let list = if vertical { &mut g.vertical } else { &mut g.horizontal };
        let Some(i) = list.iter().position(|p| *p == pos) else { continue };
        list.remove(i);
        let colour = g.color(vertical, pos);
        g.colors.retain(|c| !(c.vertical == vertical && c.position == pos));
        g.hr_boards.retain(|b| !(b.vertical == vertical && b.position == pos && b.board == board));
        // A vertical guide is the line x = pos; a horizontal one y = pos.
        let (to_vertical, to) = match (vertical, swaps) {
            (true, false) => (true, m[0] * pos + m[4]),
            (false, false) => (false, m[3] * pos + m[5]),
            (true, true) => (false, m[1] * pos + m[5]),
            (false, true) => (true, m[2] * pos + m[4]),
        };
        moved.push((to_vertical, to, colour));
    }
    for (vertical, to, colour) in moved {
        if !to.is_finite() {
            continue;
        }
        if vertical { g.vertical.push(to) } else { g.horizontal.push(to) }
        if colour.is_some() {
            g.set_color(vertical, to, colour);
        }
        g.set_board(vertical, to, board);
    }
}

/// Puts board `id`, worked on as its own document `one` (from [`super::artboard_document`]), back
/// into `doc` centred where its old rect `r` was, at `one`'s size. Returns the new top-left.
fn put_back(doc: &mut Document, id: LayerId, r: Rect, one: Document) -> Result<[i32; 2]> {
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
    Ok([x0, y0])
}

/// Image › Image Rotation › Arbitrary on the active board: upstream's rotation on the board alone,
/// as its own document (no recursion back here), put back centred where the board was and grown
/// to the rotated size. Its guides go, as upstream's canvas loses them at an arbitrary angle.
pub(crate) fn rotate_arbitrary(s: &mut Session, p: &Value) -> Option<Result<Value>> {
    // A whole turn (or a bad angle) is upstream's to answer: it changes nothing.
    let angle = p.get("angle").and_then(Value::as_f64).filter(|a| a.is_finite() && a.abs() <= 3600.0)?;
    if angle.rem_euclid(360.0).abs() < 1e-9 {
        return None;
    }
    let (id, r) = own_board(s)?;
    Some((|| {
        let doc = s.active().ok_or(EngineError::NoDocument)?.doc.clone();
        let one = super::artboard_document(&doc, id)?.ok_or_else(|| EngineError::Other("no artboard".into()))?;
        let mut t = Session::new();
        t.tools.background = s.tools.background;
        t.add_document(one, None);
        let got = crate::mode_cmds::rotate_arbitrary(&mut t, p)?;
        let turned = (*t.active().ok_or(EngineError::NoDocument)?.doc).clone();
        s.edit("Rotate Canvas", |doc, _| {
            put_back(doc, id, r, turned)?;
            let owned: Vec<(bool, f64)> = doc.guides.hr_boards.iter().filter(|b| b.board == id).map(|b| (b.vertical, b.position)).collect();
            for (vertical, pos) in owned {
                (if vertical { &mut doc.guides.vertical } else { &mut doc.guides.horizontal }).retain(|g| *g != pos);
            }
            doc.guides.prune_colors();
            let _shift = super::fit_canvas(doc);
            Ok(())
        })?;
        Ok(got)
    })())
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

/// Image › Reveal All on the active board: the board grows to everything its layers draw: pixels,
/// and shapes, type and Smart Objects past the edge. Also on a lone board that is the canvas.
pub(crate) fn reveal_all(s: &mut Session) -> Option<Result<Value>> {
    let (id, r) = if super::hr_model::enabled() { super::hr_model::active_board(s) } else { own_board(s) }?;
    let doc = &s.active()?.doc;
    let board = doc.layer(id)?;
    let mut all = r;
    let mut stack: Vec<&Layer> = board.children().unwrap_or_default().iter().collect();
    while let Some(l) = stack.pop() {
        if crate::fx_layer_cmds::is_effect_layer(l) {
            // An Adjustment Layer draws what is below it, nothing of its own.
        } else if let Some(px) = l.surface() {
            all = all.union(&crate::extra_cmds::visible_bounds(px, r));
            // A shape's kept pixels stop at the canvas edge: its real extent.
            if matches!(l.content, LayerContent::Shape(_))
                && let Some(b) = crate::layer_multi_cmds::align_bounds(l, doc.bounds(), doc.depth)
            {
                all = all.union(&b);
            }
        } else if l.children().is_none()
            && let Some(b) = crate::layer_multi_cmds::align_bounds(l, doc.bounds(), doc.depth)
        {
            all = all.union(&b);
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
