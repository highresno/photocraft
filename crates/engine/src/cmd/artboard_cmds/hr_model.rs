//! fork(artboards): Illustrator-style artboards (UPSTREAM.md › Illustrator-style artboards).
//!
//! In Magnus's Photo there is no Photoshop canvas any more: the work is always on an artboard.
//! While [`set_enabled`] is on (the desktop app turns it on; tests and the CLI leave it off):
//!
//! - File › New always makes an artboard document (no Artboards checkbox), and a file that opens
//!   without artboards (JPG, PNG, a plain PSD, an older .pcraft) is wrapped in "Artboard 1" the
//!   size of the canvas ([`ensure`]). No history step: the document opens that way.
//! - Image › Artboard Size (was Canvas Size) and the Crop tool change the active artboard
//!   ([`artboard_size`], [`crop`]). Pixels past the board are kept, only hidden.
//! - A flat export (PNG, JPG, …) is the active board ([`flat_view`]).
//! - Every layer belongs to a board ([`settle_if_enabled`]); only a Move drag released over
//!   another board takes it there ([`drop_board`]).
//!
//! Inside, an artboard is still the top-level group upstream uses (so PSD files keep Photoshop's
//! artboards and every upstream artboard feature keeps working); the Layers panel hides that
//! group. "The canvas" a feature means is the active board: ask `hr_canvas`, never
//! `doc.bounds()`.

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

// Edit Artboards (UPSTREAM.md › Edit Artboards toggle). Off: boards can't be picked, moved
// or resized on the canvas. On: canvas picks reach only boards. The shell sets it (the Artboard
// tool turns it on, other tools off).
static EDITING: AtomicBool = AtomicBool::new(false);

/// Turns Edit Artboards on or off.
pub fn set_editing(on: bool) {
    EDITING.store(on, Ordering::Relaxed);
}

/// Edit Artboards is on (and the Illustrator-style model is in use).
pub fn editing() -> bool {
    enabled() && EDITING.load(Ordering::Relaxed)
}

/// The boards are locked on the canvas: the model is in use and Edit Artboards is off.
pub fn boards_locked() -> bool {
    enabled() && !EDITING.load(Ordering::Relaxed)
}

/// fork(artboards): the document was moved by (`dx`, `dy`) to keep every board right of and below the canvas
/// origin; the canvas follows [`Document::hr_origin`] so nothing jumps on screen.
pub(crate) fn note_shift(doc: &mut Document, dx: i32, dy: i32) {
    doc.hr_origin = [doc.hr_origin[0].saturating_add(i64::from(dx)), doc.hr_origin[1].saturating_add(i64::from(dy))];
}

/// Wraps a document that has no artboard in "Artboard 1" over the whole canvas. A Background
/// layer becomes a normal layer on the board (as Photoshop does when the first board is made);
/// the board is white behind an opaque Background, else transparent, so a transparent PNG stays
/// transparent.
pub fn ensure(doc: &mut Document) {
    if doc.has_artboards() {
        transparent_boards(doc);
        // Nothing lives outside a board: a file with layers on the pasteboard gives each one to
        // the board it lies on, overlaps most or is nearest to (they don't move).
        adopt_loose(doc, None);
        // Pasteboard work past the canvas shows at once.
        let _ = super::fit_canvas(doc);
        super::hr_canvas::adopt(doc); // guides belong to boards
        return;
    }
    if doc.size.width == 0 || doc.size.height == 0 {
        return;
    }
    // Always transparent: a Background stays as a normal layer at the bottom.
    let background = ArtboardBackground::Transparent;
    if let Some(bg) = doc.background_mut() {
        crate::extra_cmds::unlock_background(bg);
    }
    let children = std::mem::take(&mut doc.layers);
    let mut board = Layer::group("Artboard 1", children);
    super::set_artboard(&mut board, Artboard { rect: doc.bounds(), background, preset: String::new() });
    doc.layers.push(board);
    super::hr_canvas::adopt(doc); // guides belong to boards
}

/// [`ensure`] while the model is on.
pub fn ensure_if_enabled(doc: &mut Document) {
    if enabled() {
        ensure(doc);
    }
}

/// The active artboard: the active layer's, else the top one. With its rect. The same rule as
/// `hr_canvas::board`, but also with the model off (upstream's artboard commands).
pub fn active_board(s: &Session) -> Option<(LayerId, Rect)> {
    let d = s.active()?;
    let id = super::hr_canvas::board_of(&d.doc, d.active_layer)?;
    Some((id, d.doc.layer(id)?.artboard()?.rect))
}

/// Image › Image Size while the model is on: the active artboard, whose size the dialog shows and
/// the command's `width`/`height` mean. The whole document scales by the factor that gives that
/// board the new size, so the board and everything on it scale together, and other boards keep
/// their proportions to it. Before, the sizes were the hidden canvas's (every board side by side
/// and the gaps between them): typing the board's own size squeezed every board.
pub(crate) fn image_size_board(s: &Session) -> Option<(LayerId, Rect)> {
    if !enabled() {
        return None;
    }
    active_board(s).filter(|(_, r)| !r.is_empty())
}

/// After Image Size resampled the document from `old` to `new` px: the board `id` (`r` before)
/// gets exactly the size typed (each side, else its scaled size), not one rounded a pixel off.
pub(crate) fn snap_board_size(doc: &mut Document, id: LayerId, r: Rect, old: (u32, u32), new: (u32, u32), typed: (Option<f64>, Option<f64>)) {
    let scaled = |len: u32, o: u32, n: u32| (f64::from(len) * f64::from(n) / f64::from(o.max(1))).round();
    let w = typed.0.map_or_else(|| scaled(r.width(), old.0, new.0), f64::round).clamp(1.0, 300_000.0) as u32;
    let h = typed.1.map_or_else(|| scaled(r.height(), old.1, new.1), f64::round).clamp(1.0, 300_000.0) as u32;
    if let Some(a) = doc.layer_mut(id).and_then(Layer::artboard_mut) {
        a.rect = Rect::from_xywh(a.rect.x0, a.rect.y0, w, h);
    }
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
pub fn crop(s: &mut Session, r: Rect, delete: bool) -> Option<Result<Value>> {
    if !enabled() || r.is_empty() {
        return None;
    }
    let (id, _) = active_board(s)?;
    let rect = [i64::from(r.x0), i64::from(r.y0), i64::from(r.width()), i64::from(r.height())];
    let set = json!({"layer": id.0, "rect": rect, "moveContents": false});
    if !delete {
        return Some(s.execute("layer.artboard.set", set));
    }
    // Delete Cropped Pixels (UPSTREAM.md › The active artboard is the canvas): the board's pixel
    // layers lose what lies past the new board, in the same undo step.
    Some(crate::analysis_cmds::compound(s, "Crop", |s| {
        let out = s.execute("layer.artboard.set", set)?;
        s.edit("Crop", |doc, _| {
            if let Some(children) = doc.layer_mut(id).and_then(Layer::children_mut) {
                crate::image_cmds::delete_cropped_pixels(children, r);
            }
            Ok(())
        })?;
        Ok(out)
    }))
}

/// What a flat export (PNG, JPG, TIFF…) writes: the active artboard
/// (`hr_canvas::flat_board`, UPSTREAM.md › The active artboard is the canvas). Export ›
/// Artboards to Files writes every board.
pub fn flat_view(doc: &Document) -> Cow<'_, Document> {
    super::hr_canvas::flat_board(doc)
}

/// Layer › Delete Artboard. With the model on, an artboard is a canvas: it goes with all its
/// layers, in one undo step (UPSTREAM.md › Artboards work like canvases). With it off (tests, the
/// CLI) the board goes and its layers stay where they are. The last board can't be deleted.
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
    let with_layers = enabled();
    let n = s.edit("Delete Artboard", |doc, active| {
        let i = doc.layers.iter().position(|l| l.id == id).ok_or(EngineError::NoLayer(id))?;
        let board = doc.layers.remove(i);
        let children = match board.content {
            photocraft_doc::LayerContent::Group(g) => g.children,
            _ => Vec::new(),
        };
        let n = children.len();
        if with_layers {
            // The top layer of the board that is now on top, else the top layer.
            let next = doc.layers.iter().rev().find(|l| l.artboard().is_some());
            *active = next.and_then(|b| b.children().and_then(|c| c.last()).map(|l| l.id).or(Some(b.id))).or_else(|| doc.layers.last().map(|l| l.id));
            return Ok(n);
        }
        let top = children.last().map(|l| l.id);
        for (k, c) in children.into_iter().enumerate() {
            doc.layers.insert(i + k, c);
        }
        *active = top.or_else(|| doc.layers.last().map(|l| l.id));
        Ok(n)
    })?;
    if with_layers {
        return Ok(json!({"deleted": id.0, "layersDeleted": n}));
    }
    Ok(json!({"deleted": id.0, "layersKept": n}))
}

/// The bounds of the layers on no board (the pasteboard work), while the model is on and the
/// document has boards. Shapes are measured over everything they draw, past the canvas too.
pub(crate) fn loose_bounds(doc: &Document) -> Vec<Rect> {
    if !enabled() || !doc.has_artboards() {
        return Vec::new();
    }
    let canvas = doc.bounds();
    let sample = doc.pixel_format().sample;
    doc.layers
        .iter()
        .filter(|l| l.visible && l.artboard().is_none() && !doc.is_background(l.id))
        .filter_map(|l| crate::layer_multi_cmds::align_bounds(l, canvas, sample))
        .filter(|r| !r.is_empty())
        .collect()
}

/// Where the running paste goes, kept on the session (`Session::hr_boards`) for [`settle_if_enabled`]:
/// the centre of the view in document pixels ([`note_view_centre`]) and whether Edit › Paste in
/// Place is running (its layer keeps its spot even off every board).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BoardHints {
    pub(crate) view_centre: Option<(f64, f64)>,
    pub(crate) paste_in_place: bool,
}

/// Edit › Paste in Place is running (its layer keeps its spot even off every board).
pub(crate) fn note_paste_in_place(s: &mut Session, on: bool) {
    s.hr_boards.paste_in_place = on;
}

/// Where a layer sits, for which board it belongs to: its own content, never what it shows of
/// others. An effect layer (After Effects-style Adjustment Layer) renders the layers below it, so
/// its pixels cover whatever they cover and change whenever they change: it has no place of its
/// own and stays where it is put, as adjustment and fill layers do. A group is where its
/// contents are, without its effect layers.
pub(crate) fn nest_bounds(l: &Layer) -> Option<Rect> {
    if crate::fx_layer_cmds::is_effect_layer(l) {
        return None;
    }
    match l.children() {
        Some(children) => {
            let r = children.iter().filter_map(nest_bounds).fold(Rect::EMPTY, |a, b| a.union(&b));
            (!r.is_empty()).then_some(r)
        }
        None => crate::layer_multi_cmds::layer_bounds(l),
    }
}

/// After every edit, while the model is on: an artboard is a canvas (UPSTREAM.md › Artboards work
/// like canvases).
///
/// - A layer belongs to its board. Moving, transforming or nudging it never changes that, however
///   far it hangs past the edge (the board clips it). Only a Move-tool drag released with the
///   pointer over another board takes it there (`layer.translate`'s `at`, [`drop_board`]).
/// - A paste goes to the board in view ([`note_view_centre`]): it keeps its spot when it lies on
///   that board, else it is centred on it. Paste in Place keeps its spot and joins the board it
///   lies on. A placed file goes to the active board the same way.
/// - Nothing lives outside a board: a layer that ends up on the top level (from the Layers panel,
///   an older file, a command) joins the board it lies on, overlaps most or is nearest to.
///
/// True when a layer changed board (effect layers then need their composite below again).
pub(crate) fn settle_if_enabled(before: &Document, doc: &mut Document, label: &str, active: &mut Option<LayerId>, hints: BoardHints) -> bool {
    if !enabled() || !doc.has_artboards() {
        return false;
    }
    let mut changed = false;
    let mut fresh: Vec<LayerId> = Vec::new();
    if label.contains("Paste") || label.contains("Place") {
        fresh = board_layers(doc).into_iter().filter(|id| before.layer(*id).is_none()).collect();
        changed |= into_board(doc, &fresh, *active, hints);
    }
    let fallback = view_board(doc, *active, hints.view_centre);
    changed |= adopt_loose(doc, fallback);
    super::hr_canvas::settle_guides(before, doc, *active); // guides belong to boards
    if changed {
        // The canvas grows to hold every board and what hangs past them (shapes re-render uncut).
        let _ = super::fit_canvas(doc);
    }
    if let Some(a) = *active
        && doc.layer(a).is_none()
    {
        *active = fresh.last().copied();
    }
    changed
}

/// The layers directly on a board or on the top level, boards left out.
fn board_layers(doc: &Document) -> Vec<LayerId> {
    doc.layers
        .iter()
        .flat_map(|t| if t.artboard().is_some() { t.children().unwrap_or(&[]).iter().collect::<Vec<_>>() } else { vec![t] })
        .filter(|l| l.artboard().is_none())
        .map(|l| l.id)
        .collect()
}

/// Pasted or placed layers `ids` join the board in view (`in_place`: the board they lie on). One
/// that doesn't touch that board is centred on it first.
fn into_board(doc: &mut Document, ids: &[LayerId], active: Option<LayerId>, hints: BoardHints) -> bool {
    let in_place = hints.paste_in_place;
    let mut changed = false;
    let mut groups: Vec<(LayerId, Vec<LayerId>)> = Vec::new();
    let view = view_board(doc, active, hints.view_centre);
    for id in ids {
        let bounds = doc.layer(*id).and_then(nest_bounds).filter(|b| !b.is_empty());
        let target = if in_place { owner_for(doc, bounds, view) } else { view };
        let Some(target) = target else { continue };
        let Some(rect) = doc.layer(target).and_then(Layer::artboard).map(|a| a.rect) else { continue };
        if let Some(b) = bounds
            && b.intersect(&rect).is_empty()
        {
            let (cx, cy) = crate::layer_place::centre(b);
            let (bx, by) = crate::layer_place::centre(rect);
            let (dx, dy) = (i64::from(bx) - i64::from(cx), i64::from(by) - i64::from(cy));
            if let (Ok(dx), Ok(dy)) = (i32::try_from(dx), i32::try_from(dy)) {
                let snapshot = doc.clone();
                if let Some(l) = doc.layer_mut(*id) {
                    crate::commands::translate_layer(&snapshot, l, dx, dy);
                    crate::vector_cmds::translate_vectors(&snapshot, l, f64::from(dx), f64::from(dy));
                    changed = true;
                }
            }
        }
        match groups.iter_mut().find(|(b, _)| *b == target) {
            Some((_, g)) => g.push(*id),
            None => groups.push((target, vec![*id])),
        }
    }
    for (board, ids) in groups {
        changed |= !crate::layer_multi_cmds::nest_into(doc, &ids, board).is_empty();
    }
    changed
}

/// Gives every layer on the top level (on no board) to a board: the one it lies on, overlaps most
/// or is nearest to; a layer with no place of its own (empty, adjustment, effect layer) goes to
/// `fallback`, else the top board. Layers keep their position. True when one moved.
pub(crate) fn adopt_loose(doc: &mut Document, fallback: Option<LayerId>) -> bool {
    if !doc.has_artboards() {
        return false;
    }
    let loose: Vec<LayerId> = doc.layers.iter().filter(|l| l.artboard().is_none() && !doc.is_background(l.id)).map(|l| l.id).collect();
    if loose.is_empty() {
        return false;
    }
    let mut groups: Vec<(LayerId, Vec<LayerId>)> = Vec::new();
    for id in loose {
        let bounds = doc.layer(id).and_then(nest_bounds).filter(|b| !b.is_empty());
        let Some(to) = owner_for(doc, bounds, fallback) else { continue };
        match groups.iter_mut().find(|(b, _)| *b == to) {
            Some((_, g)) => g.push(id),
            None => groups.push((to, vec![id])),
        }
    }
    let mut changed = false;
    for (board, ids) in groups {
        changed |= !crate::layer_multi_cmds::nest_into(doc, &ids, board).is_empty();
    }
    changed
}

/// The board content at `bounds` belongs to when it has none yet: the topmost board holding its
/// centre, else the one it overlaps most, else the nearest. Without bounds: `fallback`, else the
/// top board.
pub fn owner_for(doc: &Document, bounds: Option<Rect>, fallback: Option<LayerId>) -> Option<LayerId> {
    let boards = doc.artboards();
    let top = boards.last().map(|b| b.0);
    let Some(b) = bounds else { return fallback.or(top) };
    let (cx, cy) = (f64::from(b.x0) / 2.0 + f64::from(b.x1) / 2.0, f64::from(b.y0) / 2.0 + f64::from(b.y1) / 2.0);
    if let Some(on) = board_at(doc, cx, cy) {
        return Some(on);
    }
    let area = |r: Rect| u64::from(r.width()) * u64::from(r.height());
    let most = boards.iter().map(|(id, _, a)| (*id, area(a.rect.intersect(&b)))).filter(|(_, n)| *n > 0).max_by_key(|(_, n)| *n).map(|(id, _)| id);
    most.or_else(|| nearest_board(doc, cx, cy)).or(fallback).or(top)
}

/// The topmost board holding document point (`x`, `y`).
pub fn board_at(doc: &Document, x: f64, y: f64) -> Option<LayerId> {
    if !x.is_finite() || !y.is_finite() {
        return None;
    }
    doc.artboards()
        .into_iter()
        .rev()
        .find(|(_, _, a)| x >= f64::from(a.rect.x0) && x < f64::from(a.rect.x1) && y >= f64::from(a.rect.y0) && y < f64::from(a.rect.y1))
        .map(|b| b.0)
}

/// The board whose edge is nearest to document point (`x`, `y`).
fn nearest_board(doc: &Document, x: f64, y: f64) -> Option<LayerId> {
    let dist = |r: Rect| {
        let dx = (f64::from(r.x0) - x).max(0.0).max(x - f64::from(r.x1));
        let dy = (f64::from(r.y0) - y).max(0.0).max(y - f64::from(r.y1));
        dx * dx + dy * dy
    };
    doc.artboards().into_iter().map(|(id, _, a)| (id, dist(a.rect))).filter(|(_, d)| d.is_finite()).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(id, _)| id)
}

/// Where a Move release (`layer.translate` with `nest`) takes the layers: `None` when the model is
/// off (upstream's auto-nesting by centre), else the board under the pointer at release (`at`),
/// or `Some(None)` (stay on their board) without a pointer or with the pointer off every board.
pub(crate) fn drop_board(doc: &Document, p: &Value) -> Option<Option<LayerId>> {
    if !enabled() || !doc.has_artboards() {
        return None;
    }
    let at = p.get("at").and_then(Value::as_array).filter(|a| a.len() == 2).and_then(|a| Some((a[0].as_f64()?, a[1].as_f64()?)));
    Some(at.and_then(|(x, y)| board_at(doc, x, y)))
}

/// The UI notes the centre of the view, in document pixels, before a paste (`None` after it): the
/// paste goes to the board there.
pub fn note_view_centre(s: &mut Session, c: Option<[f64; 2]>) {
    s.hr_boards.view_centre = c.map(|[x, y]| (x, y));
}

/// The board a paste or place goes to: the selected (active) board, as the active layer was when
/// the command started (UPSTREAM.md › The active artboard is the canvas); else the one at the
/// view centre (or nearest to it), else the active layer's board, else the top board.
fn view_board(doc: &Document, active: Option<LayerId>, centre: Option<(f64, f64)>) -> Option<LayerId> {
    if let Some(b) = super::hr_canvas::noted_active(doc).and_then(|a| doc.artboard_of(a)) {
        return Some(b);
    }
    centre
        .and_then(|(x, y)| board_at(doc, x, y).or_else(|| nearest_board(doc, x, y)))
        .or_else(|| active.and_then(|a| doc.artboard_of(a)))
        .or_else(|| doc.artboards().last().map(|b| b.0))
}

/// The area a dialog previews for `layer`: its artboard while the model is on (an adjustment
/// layer's composite or a loose layer's pixels would otherwise bring the whole hidden canvas,
/// pasteboard and other boards along), else the canvas.
pub fn preview_bounds(doc: &Document, layer: LayerId) -> Rect {
    super::hr_canvas::layer_rect(doc, layer)
}

/// Artboards are always transparent, as in Illustrator: a board that paints a colour (white from
/// File › New or Photoshop, a background picked later) gets that colour as a Solid Color fill
/// layer "Background" at the bottom of its layers instead, and the board itself turns transparent.
/// It looks the same, and a PNG of a board without that layer keeps its alpha.
pub(crate) fn transparent_boards(doc: &mut Document) {
    for l in &mut doc.layers {
        let colour = match l.artboard().map(|a| a.background) {
            Some(ArtboardBackground::White) => photocraft_color::Color::WHITE,
            Some(ArtboardBackground::Black) => photocraft_color::Color::BLACK,
            Some(ArtboardBackground::Custom(c)) => c,
            _ => continue,
        };
        if let Some(a) = l.artboard_mut() {
            a.background = ArtboardBackground::Transparent;
        }
        if let Some(children) = l.children_mut() {
            children.insert(0, locked_background(colour));
        }
    }
}

/// fork(artboards): a new board's "Background" Solid Color fill layer, fully locked so clicks on the canvas
/// reach the layers above it (Magnus 2026-12-10; UPSTREAM.md › Locked layers stay locked). The
/// padlock on its row unlocks it.
pub(crate) fn locked_background(colour: photocraft_color::Color) -> Layer {
    let mut l = Layer::new("Background", photocraft_doc::LayerContent::Fill(photocraft_doc::Fill::Solid(colour)));
    l.locks.all = true;
    l
}

/// [`transparent_boards`] while the model is on (after every edit).
pub(crate) fn transparent_boards_if_enabled(doc: &mut Document) {
    if enabled() && doc.layers.iter().any(|l| l.artboard().is_some_and(|a| a.background != ArtboardBackground::Transparent)) {
        transparent_boards(doc);
    }
}
