//! fork(artboards): the active artboard is the canvas (UPSTREAM.md › The active artboard is the canvas).
//!
//! With the Illustrator-style model on ([`super::hr_model::enabled`]) the document's own canvas
//! (`Document::bounds`, `Document::size`) is only the hidden area that holds every board. What
//! the person works on is the active artboard: the board of the active layer (picked in Layers or
//! on the canvas), else the top board. Everything that means "the canvas" (rulers, grid, Select
//! All, Align to Canvas, Fit on Screen, Properties and Info, flat exports, filter centres, Image
//! Rotation, Trim, Reveal All) asks this module, never `doc.bounds()`. With the model off (tests,
//! the CLI) it is the document's canvas, so upstream's behaviour is unchanged.

use photocraft_doc::{Document, Layer, LayerId};
use photocraft_geom::Rect;

use super::hr_model::enabled;
use crate::Session;

/// The artboard that is the canvas: the board of `active` (the active layer), else the top board.
/// `None` with the model off or no board.
pub fn board(doc: &Document, active: Option<LayerId>) -> Option<LayerId> {
    if !enabled() {
        return None;
    }
    board_of(doc, active)
}

/// The one rule for "the active board", model on or off: the board of `active`, else the top
/// board.
pub fn board_of(doc: &Document, active: Option<LayerId>) -> Option<LayerId> {
    active.and_then(|a| doc.artboard_of(a)).or_else(|| doc.artboards().last().map(|b| b.0))
}

/// The canvas rect in document pixels: the active artboard, else the document's canvas.
pub fn rect(doc: &Document, active: Option<LayerId>) -> Rect {
    board(doc, active).and_then(|id| doc.layer(id)?.artboard().map(|a| a.rect)).filter(|r| !r.is_empty()).unwrap_or_else(|| doc.bounds())
}

/// [`rect`] kept inside the document's storage (a board never lies past it; this guards odd
/// files): what selection and sampling code reads pixels over.
pub fn rect_in(doc: &Document, active: Option<LayerId>) -> Rect {
    rect(doc, active).intersect(&doc.bounds()).non_empty_or(doc.bounds())
}

/// The area layer `id` lives in: its own artboard while the model is on, else the document's
/// canvas. Whatever is rendered over "the whole canvas" for one layer (an After Effects-style
/// Adjustment Layer's picture of the layers below, a fill layer's fill, a live effect's edge)
/// and what Copy lifts from it stays inside this, so nothing shows past the board when the layer
/// is copied, exported or framed (UPSTREAM.md › Layers render only inside their artboard).
pub fn layer_rect(doc: &Document, id: LayerId) -> Rect {
    if !enabled() {
        return doc.bounds();
    }
    doc.artboard_of(id)
        .and_then(|b| doc.layer(b))
        .and_then(Layer::artboard)
        .map(|a| a.rect.intersect(&doc.bounds()))
        .filter(|r| !r.is_empty())
        .unwrap_or_else(|| doc.bounds())
}

/// The canvas for code that has only a `Document` (inside an edit, on a worker): [`rect`] of the
/// active layer recorded at the start of the command ([`noted_active`]), kept inside the
/// document. The document's canvas with the model off. Part of the hidden-canvas clean-up (fix
/// round J1, 2026-12-12): whole-canvas analyses (Select Subject, Focus Area, Color Range) and
/// Slices From Guides look at the active board through this.
pub fn area(doc: &Document) -> Rect {
    rect(doc, noted_active(doc)).intersect(&doc.bounds()).non_empty_or(doc.bounds())
}

/// The canvas a click at document point `(x, y)` works in: the artboard under the point while the
/// model is on (a press on another board makes that board active before the tool acts, and the
/// Object Finder hovers boards that aren't active yet), else [`area`]. Point-based selections
/// (Quick Selection, Object Selection, Select and Mask's Quick brush) look only here. Fix round
/// J1b, 2026-12-12.
pub fn at_point(doc: &Document, x: f64, y: f64) -> Rect {
    if !enabled() {
        return doc.bounds();
    }
    super::hr_model::board_at(doc, x.floor(), y.floor())
        .and_then(|id| doc.layer(id)?.artboard().map(|a| a.rect.intersect(&doc.bounds())))
        .filter(|r| !r.is_empty())
        .unwrap_or_else(|| area(doc))
}

/// [`rect`] for the session's active document (`None` without one).
pub fn rect_of(s: &Session) -> Option<Rect> {
    let d = s.active()?;
    Some(rect(&d.doc, d.active_layer))
}

/// The canvas's top-left corner in document pixels: where X/Y fields and the rulers count from.
pub fn corner(doc: &Document, active: Option<LayerId>) -> [f64; 2] {
    let r = rect(doc, active);
    [f64::from(r.x0), f64::from(r.y0)]
}

/// The rulers' zero point in document pixels. `Document::ruler_origin` is kept relative to the
/// active board's corner while the model is on, so every board starts at 0,0 and a dragged zero
/// point moves with the board you work on.
pub fn ruler_zero(doc: &Document, active: Option<LayerId>) -> [f64; 2] {
    let c = corner(doc, active);
    [c[0] + doc.ruler_origin[0], c[1] + doc.ruler_origin[1]]
}

/// fork(artboards): where typed guide positions count from (New Guide, Edit Selected Guides): the
/// rulers' zero point of the active board while the model is on, so "100 px" lands 100 px from
/// the ruler's 0 on the board you work on; the document's top-left with the model off, as
/// upstream. Guides themselves stay stored in document pixels.
pub fn guide_zero(doc: &Document, active: Option<LayerId>) -> [f64; 2] {
    if enabled() { ruler_zero(doc, active) } else { [0.0, 0.0] }
}

/// The canvas size `[w, h]` in pixels (for percent units and size readouts).
pub fn size(doc: &Document, active: Option<LayerId>) -> [f64; 2] {
    let r = rect(doc, active);
    [f64::from(r.width()), f64::from(r.height())]
}

/// After every edit while the model is on: each guide belongs to one artboard (UPSTREAM.md › The
/// active artboard is the canvas).
///
/// - A board that moved (same size, not the whole document shifting) takes its guides along.
/// - A deleted board's guides go with it.
/// - A guide with no board (new, moved, from an older file or a PSD) joins the active board when
///   it crosses it, else the first board it crosses, else the nearest board.
pub(crate) fn settle_guides(before: &Document, doc: &mut Document, active: Option<LayerId>) {
    if !enabled() || !doc.has_artboards() {
        return;
    }
    let shift = [(doc.hr_origin[0] - before.hr_origin[0]) as f64, (doc.hr_origin[1] - before.hr_origin[1]) as f64];
    let boards: Vec<(LayerId, Rect)> = doc.artboards().iter().map(|b| (b.0, b.2.rect)).collect();
    for (id, r) in &boards {
        let Some(old) = before.layer(*id).and_then(|l| l.artboard()).map(|a| a.rect) else { continue };
        if old.width() != r.width() || old.height() != r.height() {
            continue;
        }
        let d = [f64::from(r.x0 - old.x0) - shift[0], f64::from(r.y0 - old.y0) - shift[1]];
        if d != [0.0, 0.0] {
            move_guides(&mut doc.guides, *id, d);
        }
    }
    // A board that is gone takes its guides with it.
    let gone: Vec<(bool, f64)> =
        doc.guides.hr_boards.iter().filter(|b| !boards.iter().any(|(id, _)| *id == b.board)).map(|b| (b.vertical, b.position)).collect();
    if !gone.is_empty() && before.artboards().len() > boards.len() {
        for (vertical, pos) in &gone {
            let list = if *vertical { &mut doc.guides.vertical } else { &mut doc.guides.horizontal };
            list.retain(|p| p != pos);
        }
    }
    doc.guides.prune_colors();
    adopt_guides(doc, active, &boards);
}

/// Moves the guides of `board` by `d` (document pixels), with their colours.
fn move_guides(g: &mut photocraft_doc::Guides, board: LayerId, d: [f64; 2]) {
    let owned: Vec<(bool, f64)> = g.hr_boards.iter().filter(|b| b.board == board).map(|b| (b.vertical, b.position)).collect();
    for (vertical, pos) in owned {
        let to = pos + if vertical { d[0] } else { d[1] };
        let list = if vertical { &mut g.vertical } else { &mut g.horizontal };
        if let Some(p) = list.iter_mut().find(|p| **p == pos) {
            *p = to;
        }
        for c in g.colors.iter_mut().filter(|c| c.vertical == vertical && c.position == pos) {
            c.position = to;
        }
        for b in g.hr_boards.iter_mut().filter(|b| b.vertical == vertical && b.position == pos && b.board == board) {
            b.position = to;
        }
    }
}

/// Gives every guide with no board one (a document that opens).
pub(crate) fn adopt(doc: &mut Document) {
    if !enabled() {
        return;
    }
    let boards: Vec<(LayerId, Rect)> = doc.artboards().iter().map(|b| (b.0, b.2.rect)).collect();
    adopt_guides(doc, None, &boards);
}

/// Gives every guide with no (living) board one.
fn adopt_guides(doc: &mut Document, active: Option<LayerId>, boards: &[(LayerId, Rect)]) {
    let act = board(doc, active);
    let g = &mut doc.guides;
    g.hr_boards.retain(|b| boards.iter().any(|(id, _)| *id == b.board));
    let mut add = Vec::new();
    for (vertical, list) in [(true, &g.vertical), (false, &g.horizontal)] {
        for &pos in list {
            if g.hr_boards.iter().any(|b| b.vertical == vertical && b.position == pos) {
                continue;
            }
            if let Some(id) = owner_for(boards, act, vertical, pos) {
                add.push(photocraft_doc::GuideBoard { vertical, position: pos, board: id, bleed: false });
            }
        }
    }
    g.hr_boards.extend(add);
}

/// The board a guide at `pos` joins: the active one when it crosses it, else the first it
/// crosses, else the nearest.
fn owner_for(boards: &[(LayerId, Rect)], act: Option<LayerId>, vertical: bool, pos: f64) -> Option<LayerId> {
    let span = |r: &Rect| if vertical { (f64::from(r.x0), f64::from(r.x1)) } else { (f64::from(r.y0), f64::from(r.y1)) };
    let dist = |r: &Rect| {
        let (a, b) = span(r);
        if pos < a {
            a - pos
        } else if pos > b {
            pos - b
        } else {
            0.0
        }
    };
    if let Some((id, _)) = boards.iter().find(|(id, r)| Some(*id) == act && dist(r) == 0.0) {
        return Some(*id);
    }
    boards.iter().min_by(|a, b| dist(&a.1).total_cmp(&dist(&b.1))).map(|(id, _)| *id)
}

/// The board rect a guide is drawn across: its own board's (`None` = the whole view).
pub fn guide_extent(doc: &Document, vertical: bool, pos: f64) -> Option<Rect> {
    if !enabled() {
        return None;
    }
    let id = doc.guides.board(vertical, pos)?;
    doc.layer(id)?.artboard().map(|a| a.rect)
}

/// The active layer of each open document as of its last command, for code that gets only a
/// `Document` (file exports, Print, jobs on another thread). [`note_active`] keeps it current.
static ACTIVE: std::sync::Mutex<Vec<(photocraft_doc::DocId, LayerId)>> = std::sync::Mutex::new(Vec::new());

/// Records the session's active document and layer: at the start of every command, and again when
/// the active layer changed. Without the second, picking another board and saving at once wrote
/// the board picked before.
pub(crate) fn note_active(s: &Session) {
    if !enabled() {
        return;
    }
    let Some(d) = s.active() else { return };
    let mut a = ACTIVE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    a.retain(|(id, _)| *id != d.doc.id);
    if let Some(l) = d.active_layer {
        a.push((d.doc.id, l));
    }
    // Only the latest few documents matter; keep the list short.
    let n = a.len();
    if n > 64 {
        a.drain(..n - 64);
    }
}

/// The active layer recorded for `doc` ([`note_active`]).
pub fn noted_active(doc: &Document) -> Option<LayerId> {
    let a = ACTIVE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    a.iter().rev().find(|(id, _)| *id == doc.id).map(|(_, l)| *l).filter(|l| doc.layer(*l).is_some())
}

/// The active artboard of `doc` as its own flat document, for every flat output (PNG, JPG, TIFF…,
/// Quick Export, Save for Web, Print, Render Video): the board and what lies on it, nothing from
/// other boards or past its edges. The document itself with the model off or without boards.
pub fn flat_board(doc: &Document) -> std::borrow::Cow<'_, Document> {
    use std::borrow::Cow;
    match board(doc, noted_active(doc)) {
        Some(id) => one_board(doc, id),
        None => Cow::Borrowed(doc),
    }
}

/// Whether a flat file of `doc` leaves artboards out ([`flat_board`] writes only the active one),
/// so it can never be the document's own file.
pub fn flat_drops_boards(doc: &Document) -> bool {
    enabled() && doc.artboards().len() > 1
}

/// Artboard `id` of `doc` as its own flat document (see [`flat_board`]); the document itself when
/// that board is all there is, or `id` is no board.
pub fn one_board(doc: &Document, id: LayerId) -> std::borrow::Cow<'_, Document> {
    use std::borrow::Cow;
    let boards = doc.artboards();
    let loose = doc.layers.iter().any(|l| l.artboard().is_none());
    if let [(only, _, b)] = boards.as_slice()
        && *only == id
        && b.rect == doc.bounds()
        && !loose
    {
        return Cow::Borrowed(doc);
    }
    match super::artboard_document(doc, id) {
        Ok(Some(mut one)) => {
            one.name = doc.name.clone();
            // The board's own document keeps the source's id, so later lookups still find it.
            one.id = doc.id;
            Cow::Owned(one)
        }
        _ => Cow::Borrowed(doc),
    }
}

/// The bounds of layer `id` when they lie wholly outside its own board (dragged off it), so the
/// board hides it: the shell then shows it faintly while it is selected, and a Move press there
/// picks it so it can be dragged back. `None` with the model off or while any of it shows.
pub fn off_board(doc: &Document, id: LayerId) -> Option<Rect> {
    if !super::hr_model::enabled() {
        return None;
    }
    let board = doc.artboard_of(id).and_then(|b| doc.layer(b)).and_then(Layer::artboard)?.rect;
    let b = doc.layer(id).and_then(super::hr_model::nest_bounds).filter(|b| !b.is_empty())?;
    b.intersect(&board).is_empty().then_some(b)
}

/// The selected layer that lies wholly off its board at document point (`x`, `y`) (see
/// [`off_board`]), topmost first.
pub fn off_board_at(s: &Session, x: i32, y: i32) -> Option<LayerId> {
    let st = s.active()?;
    let doc = &st.doc;
    let selected = st.selected_layers();
    doc.walk().iter().rev().map(|(_, _, l)| l.id).filter(|id| selected.contains(id)).find(|id| off_board(doc, *id).is_some_and(|b| b.contains(x, y)))
}

/// `r`, or `fallback` when `r` is empty.
trait NonEmptyOr {
    fn non_empty_or(self, fallback: Rect) -> Rect;
}

impl NonEmptyOr for Rect {
    fn non_empty_or(self, fallback: Rect) -> Rect {
        if self.is_empty() { fallback } else { self }
    }
}
