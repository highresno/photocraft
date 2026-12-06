//! fork: Illustrator-style artboards (UPSTREAM.md › Illustrator-style artboards).
//!
//! In Magnus's Photo there is no Photoshop canvas any more: the work is always on an artboard.
//! While [`set_enabled`] is on (the desktop app turns it on; tests and the CLI leave it off):
//!
//! - File › New always makes an artboard document (no Artboards checkbox), and a file that opens
//!   without artboards (JPG, PNG, a plain PSD, an older .pcraft) is wrapped in "Artboard 1" the
//!   size of the canvas ([`ensure`]). No history step: the document opens that way.
//! - Image › Artboard Size (was Canvas Size) and the Crop tool change the active artboard
//!   ([`artboard_size`], [`crop`]). Pixels past the board are kept, only hidden.
//! - A flat export (PNG, JPG, …) of a one-board document is that board: layers outside it, on the
//!   pasteboard, are not exported ([`flat_view`]).
//!
//! Inside, an artboard is still the top-level group upstream uses (so PSD files keep Photoshop's
//! artboards and every upstream artboard feature keeps working); the Layers panel hides that
//! group and the Move tool moves layers between boards by where they land.

use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, Ordering};

use photocraft_doc::{Artboard, ArtboardBackground, Document, Layer, LayerId};
use photocraft_geom::Rect;
use serde_json::{Value, json};

use crate::{EngineError, Result, Session};

static ENABLED: AtomicBool = AtomicBool::new(false);

/// Turns the Illustrator-style artboard model on (the desktop app) or off (the default).
pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Wraps a document that has no artboard in "Artboard 1" over the whole canvas. A Background
/// layer becomes a normal layer on the board (as Photoshop does when the first board is made);
/// the board is white behind an opaque Background, else transparent, so a transparent PNG stays
/// transparent.
pub fn ensure(doc: &mut Document) {
    if doc.has_artboards() || doc.size.width == 0 || doc.size.height == 0 {
        return;
    }
    let background = if doc.background().is_some() { ArtboardBackground::White } else { ArtboardBackground::Transparent };
    if let Some(bg) = doc.background_mut() {
        crate::extra_cmds::unlock_background(bg);
    }
    let children = std::mem::take(&mut doc.layers);
    let mut board = Layer::group("Artboard 1", children);
    super::set_artboard(&mut board, Artboard { rect: doc.bounds(), background, preset: String::new() });
    doc.layers.push(board);
}

/// [`ensure`] while the model is on.
pub fn ensure_if_enabled(doc: &mut Document) {
    if enabled() {
        ensure(doc);
    }
}

/// The active artboard: the active layer's, else the top one. With its rect.
pub fn active_board(s: &Session) -> Option<(LayerId, Rect)> {
    let d = s.active()?;
    let id = d.active_layer.and_then(|a| d.doc.artboard_of(a)).or_else(|| d.doc.artboards().last().map(|b| b.0))?;
    Some((id, d.doc.layer(id)?.artboard()?.rect))
}

/// Image › Artboard Size: the active board gets the new size around `anchor` (0 = left/top,
/// 0.5 = centre, 1 = right/bottom); the layers stay where they are. `None` when the model is off
/// or the document has no artboards (Canvas Size then works as before).
pub fn artboard_size(s: &mut Session, (w, h): (u32, u32), (ax, ay): (f64, f64)) -> Option<Result<Value>> {
    if !enabled() {
        return None;
    }
    let (id, r) = active_board(s)?;
    let dx = ((f64::from(w) - f64::from(r.width())) * ax).round() as i64;
    let dy = ((f64::from(h) - f64::from(r.height())) * ay).round() as i64;
    let rect = [i64::from(r.x0) - dx, i64::from(r.y0) - dy, i64::from(w), i64::from(h)];
    let out = s.execute("layer.artboard.set", json!({"layer": id.0, "rect": rect, "moveContents": false}));
    Some(out.map(|v| json!({"width": w, "height": h, "artboard": id.0, "rect": v.get("rect")})))
}

/// The Crop tool's frame on a document with artboards that the canvas crop doesn't cover (several
/// boards, or one that no longer fills the canvas): the active board takes the frame. Pixels past
/// it stay, hidden. `None` when the model is off or there is no board.
pub fn crop(s: &mut Session, r: Rect) -> Option<Result<Value>> {
    if !enabled() || r.is_empty() {
        return None;
    }
    let (id, _) = active_board(s)?;
    let rect = [i64::from(r.x0), i64::from(r.y0), i64::from(r.width()), i64::from(r.height())];
    Some(s.execute("layer.artboard.set", json!({"layer": id.0, "rect": rect, "moveContents": false})))
}

/// What a flat export (PNG, JPG, TIFF…) writes: with the model on and exactly one artboard, that
/// board as its own document, so the pasteboard and layers outside the board stay out. Otherwise
/// the document as it is (several boards: Export › Artboards to Files).
pub fn flat_view(doc: &Document) -> Cow<'_, Document> {
    if !enabled() {
        return Cow::Borrowed(doc);
    }
    let boards = doc.artboards();
    let [(id, _, board)] = boards.as_slice() else { return Cow::Borrowed(doc) };
    let loose = doc.layers.iter().any(|l| l.artboard().is_none());
    if board.rect == doc.bounds() && !loose {
        return Cow::Borrowed(doc);
    }
    match super::artboard_document(doc, *id) {
        Ok(Some(one)) => {
            let mut one = one;
            one.name = doc.name.clone();
            Cow::Owned(one)
        }
        _ => Cow::Borrowed(doc),
    }
}

/// Layer › Delete Artboard, as in Illustrator: the board goes, its layers stay where they are
/// (now on the pasteboard, or on a board they lie on). The last board can't be deleted.
pub(super) fn delete_keep_layers(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "layer.artboard.delete";
    let id = crate::commands::explicit_layer(s, p)?.or_else(|| active_board(s).map(|b| b.0)).ok_or_else(|| super::bad(cmd, "no artboard selected"))?;
    let d = s.active().ok_or(EngineError::NoDocument)?;
    if d.doc.layer(id).and_then(Layer::artboard).is_none() || !d.doc.layers.iter().any(|l| l.id == id) {
        return Err(super::bad(cmd, "the layer is not an artboard"));
    }
    if enabled() && d.doc.artboards().len() <= 1 {
        return Err(super::bad(cmd, "a document always has at least one artboard"));
    }
    let kept = s.edit("Delete Artboard", |doc, active| {
        let i = doc.layers.iter().position(|l| l.id == id).ok_or(EngineError::NoLayer(id))?;
        let board = doc.layers.remove(i);
        let children = match board.content {
            photocraft_doc::LayerContent::Group(g) => g.children,
            _ => Vec::new(),
        };
        let n = children.len();
        let top = children.last().map(|l| l.id);
        for (k, c) in children.into_iter().enumerate() {
            doc.layers.insert(i + k, c);
        }
        *active = top.or_else(|| doc.layers.last().map(|l| l.id));
        Ok(n)
    })?;
    Ok(json!({"deleted": id.0, "layersKept": kept}))
}
