//! fork(vector-tools): Linked Duplicate, linked vector shapes (UPSTREAM.md › Linked Duplicate), like Blender's
//! linked data: several shape layers share ONE geometry (path and live shape settings) while each
//! keeps its own fill, stroke, effects, opacity and blending.
//!
//! A linked shape carries `hrphoto:linkedShape="N"` in its XMP (the group, unique in its
//! document). Copies share their position by default: moving, scaling or turning one moves them
//! all. A copy with Follow Position off carries `hrphoto:linkedFree="a b c d e f"`, the map from
//! the shared geometry to where it sits; it can be moved alone and still gets every point edit.
//!
//! The rule lives in ONE place, [`sync`], which `Session::edit_with` runs after every edit, so any
//! tool that changes points (Pen, Direct Selection, live shape settings, Transform…) updates every
//! copy in the same History step:
//! - The copy that changed drives. A reshape (not a whole-shape move, scale or turn) becomes the
//!   shared geometry; a move, scale or turn of a following copy moves the shared geometry, while
//!   copies with Follow Position off stay put; a move of a free copy only moves that copy.
//! - New layers that carry the mark (Duplicate, Copy and Paste, Duplicate to Artboard) are
//!   unlinked: only Linked Duplicate links.
//! - Commands that combine a copy with other shapes or bake its own effects (Pathfinder, Shape
//!   Builder, Apply Effects, Scissors, Knife) run in a [`Mode::Detach`] scope: the copies they
//!   change are unlinked instead of changing the others, and the status bar says so.
//! - A link with one copy left is no link: its mark goes.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::Arc;

use photocraft_doc::vector::LiveShape;
use photocraft_doc::{Document, Layer, LayerContent, LayerId, Path};
use photocraft_geom::{Affine, Point};
use serde_json::{Value, json};

use super::hr_pathfinder_cmds::targets_for;
use crate::commands::CommandSpec;
use crate::vector_cmds::bad;
use crate::{EngineError, Result, Session};

pub const DUPLICATE_ID: &str = "layer.hrLinkedDuplicate";
pub const UNLINK_ID: &str = "layer.hrUnlinkShape";
pub const FOLLOW_ID: &str = "layer.hrLinkFollow";

const LINK: &str = "hrphoto:linkedShape";
const FREE: &str = "hrphoto:linkedFree";

/// The packet a shape without XMP gets for the marks.
const PACKET: &str = concat!(
    "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">",
    "<rdf:Description rdf:about=\"\" xmlns:hrphoto=\"https://github.com/highresno/photocraft/ns/1.0/\"/>",
    "</rdf:RDF></x:xmpmeta>"
);

/// How [`sync`] treats the edit running now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    /// Changed copies update the others; new marked layers are unlinked.
    Normal,
    /// Linked Duplicate: new marked layers stay linked.
    Linking,
    /// Combining or baking: changed copies are unlinked.
    Detach,
    /// The command set the copies itself (Unlink, Follow Position): leave them.
    Skip,
}

thread_local! {
    static MODE: Cell<Mode> = const { Cell::new(Mode::Normal) };
    static UNLINKED: Cell<usize> = const { Cell::new(0) };
}

/// While alive, edits run in `mode`; the previous mode comes back on drop.
pub(crate) struct Scope(Mode);

impl Drop for Scope {
    fn drop(&mut self) {
        MODE.with(|m| m.set(self.0));
    }
}

/// Run the edits of the current command in `mode` until the returned guard drops.
pub(crate) fn scope(mode: Mode) -> Scope {
    Scope(MODE.with(|m| m.replace(mode)))
}

/// How many copies a command unlinked since the last call (for the status bar).
pub fn take_unlinked() -> usize {
    UNLINKED.with(|u| u.replace(0))
}

// ---- marks -----------------------------------------------------------------------------------

/// The link group of shape layer `l`, when it is a linked copy (never a live effect's result).
pub fn link_of(l: &Layer) -> Option<u64> {
    if !matches!(l.content, LayerContent::Shape(_)) || super::hr_vector_fx::is_generated(l) {
        return None;
    }
    super::hr_vector_fx::attr(l.xmp.as_deref()?, LINK)?.parse().ok()
}

/// Where copy `l` sits relative to the shared geometry when its Follow Position is off.
pub fn free_of(l: &Layer) -> Option<Affine> {
    let s = super::hr_vector_fx::attr(l.xmp.as_deref()?, FREE)?;
    let v: Vec<f64> = s.split_whitespace().filter_map(|t| t.parse().ok()).collect();
    let m: [f64; 6] = v.try_into().ok()?;
    m.iter().all(|x| x.is_finite()).then_some(Affine { m })
}

fn set_attr(l: &mut Layer, name: &str, value: Option<&str>) {
    let x = l.xmp.as_deref().unwrap_or(PACKET).to_string();
    l.xmp = Some(Arc::from(super::hr_vector_fx::with_attr(&x, name, value)));
}

fn set_free(l: &mut Layer, m: Option<Affine>) {
    let s = m.map(|a| a.m.iter().map(|v| format!("{v}")).collect::<Vec<_>>().join(" "));
    set_attr(l, FREE, s.as_deref());
}

/// Remove both marks: `l` becomes an ordinary shape where it is.
pub fn unlink(l: &mut Layer) {
    if l.xmp.as_deref().is_some_and(|x| x.contains(LINK) || x.contains(FREE)) {
        set_attr(l, LINK, None);
        set_attr(l, FREE, None);
    }
}

/// Every linked copy in `doc`, by group, in document order (bottom first).
fn groups(doc: &Document) -> BTreeMap<u64, Vec<LayerId>> {
    let mut out: BTreeMap<u64, Vec<LayerId>> = BTreeMap::new();
    for (_, _, l) in doc.walk() {
        if let Some(k) = link_of(l) {
            out.entry(k).or_default().push(l.id);
        }
    }
    out
}

/// The copies `id` is linked with, itself included (empty when it is not linked).
pub fn copies(doc: &Document, id: LayerId) -> Vec<LayerId> {
    let Some(k) = doc.layer(id).and_then(link_of) else { return Vec::new() };
    doc.walk().into_iter().filter(|(_, _, l)| link_of(l) == Some(k)).map(|(_, _, l)| l.id).collect()
}

/// Whether `l` is a linked copy, or a Vector layer (group) holding one.
pub fn holds_link(l: &Layer) -> bool {
    link_of(l).is_some() || l.children().is_some_and(|c| c.iter().any(holds_link))
}

fn any_mark(doc: &Document) -> bool {
    doc.walk().iter().any(|(_, _, l)| l.xmp.as_deref().is_some_and(|x| x.contains(LINK)))
}

// ---- geometry --------------------------------------------------------------------------------

fn shape(l: &Layer) -> Option<(&Path, Option<&LiveShape>)> {
    match &l.content {
        LayerContent::Shape(sh) => Some((&sh.path, sh.live.as_ref())),
        _ => None,
    }
}

fn points(p: &Path) -> Vec<Point> {
    p.subpaths.iter().flat_map(|s| s.knots.iter().flat_map(|k| [k.anchor, k.in_ctrl, k.out_ctrl])).collect()
}

fn same_structure(a: &Path, b: &Path) -> bool {
    a.subpaths.len() == b.subpaths.len() && a.subpaths.iter().zip(&b.subpaths).all(|(x, y)| x.knots.len() == y.knots.len() && x.closed == y.closed)
}

/// The affine map that takes `a` onto `b` (a move, scale, turn or skew of the whole shape), or
/// `None` when `b` is reshaped.
fn fit(a: &Path, b: &Path) -> Option<Affine> {
    if !same_structure(a, b) || a.fill_rule != b.fill_rule || a.inverted != b.inverted {
        return None;
    }
    let (pa, pb) = (points(a), points(b));
    if pa.is_empty() {
        return Some(Affine::IDENTITY);
    }
    let n = pa.len() as f64;
    let (mut cx, mut cy, mut dx, mut dy) = (0.0, 0.0, 0.0, 0.0);
    for (p, q) in pa.iter().zip(&pb) {
        cx += p.x;
        cy += p.y;
        dx += q.x;
        dy += q.y;
    }
    let (cx, cy, dx, dy) = (cx / n, cy / n, dx / n, dy / n);
    // Least squares on centred points: [a c; b d] from the 2×2 normal equations.
    let (mut sxx, mut sxy, mut syy) = (0.0, 0.0, 0.0);
    let (mut ux, mut uy, mut vx, mut vy) = (0.0, 0.0, 0.0, 0.0);
    let mut extent: f64 = 0.0;
    for (p, q) in pa.iter().zip(&pb) {
        let (x, y, u, v) = (p.x - cx, p.y - cy, q.x - dx, q.y - dy);
        sxx += x * x;
        sxy += x * y;
        syy += y * y;
        ux += u * x;
        uy += u * y;
        vx += v * x;
        vy += v * y;
        extent = extent.max(x.abs()).max(y.abs());
    }
    let det = sxx * syy - sxy * sxy;
    let lin = if det.abs() > 1e-9 * (sxx + syy).max(1e-12).powi(2) {
        let (ia, ib, ic) = (syy / det, -sxy / det, sxx / det);
        // a = ux*ia + uy*ib ; c = ux*ib + uy*ic ; b = vx*ia + vy*ib ; d = vx*ib + vy*ic
        [ux * ia + uy * ib, vx * ia + vy * ib, ux * ib + uy * ic, vx * ib + vy * ic]
    } else {
        // All points on one line (or one point): a move, uniform scale and turn of that line.
        let (ox, oy) = pa
            .iter()
            .zip(&pb)
            .map(|(p, q)| (p.x - cx, p.y - cy, q.x - dx, q.y - dy))
            .fold((0.0, 0.0), |(r, i), (x, y, u, v)| (r + x * u + y * v, i + x * v - y * u));
        let s2 = sxx + syy;
        if s2 > 1e-12 { [ox / s2, oy / s2, -oy / s2, ox / s2] } else { [1.0, 0.0, 0.0, 1.0] }
    };
    let [a2, b2, c2, d2] = lin;
    // fork: with three spots or fewer (a corner triangle), moving one anchor is itself an affine
    // map, so only a move, uniform scale or turn counts as the whole shape; anything else is a
    // reshape every copy gets (Magnus, 2026-12-10: a dragged point must land where it is dropped).
    if few_spots(&pa) && !similar([a2, b2, c2, d2]) {
        return None;
    }
    let m = Affine { m: [a2, b2, c2, d2, dx - (a2 * cx + c2 * cy), dy - (b2 * cx + d2 * cy)] };
    let tol = 1e-3 + 1e-6 * extent;
    pa.iter()
        .zip(&pb)
        .all(|(p, q)| {
            let r = m.apply(*p);
            (r.x - q.x).abs() <= tol && (r.y - q.y).abs() <= tol
        })
        .then_some(m)
        .filter(|m| m.m.iter().all(|v| v.is_finite()))
}

/// Whether `pts` sit on three spots or fewer (a handle on its anchor is the anchor's spot).
fn few_spots(pts: &[Point]) -> bool {
    let mut spots: Vec<Point> = Vec::with_capacity(4);
    for p in pts {
        if !spots.iter().any(|q| (q.x - p.x).abs() < 1e-6 && (q.y - p.y).abs() < 1e-6) {
            if spots.len() == 3 {
                return false;
            }
            spots.push(*p);
        }
    }
    true
}

/// Whether the linear map `[a b c d]` is a turn with a uniform scale (or its mirror image).
fn similar([a, b, c, d]: [f64; 4]) -> bool {
    let tol = 1e-6 * (a.abs() + b.abs() + c.abs() + d.abs()).max(1.0);
    ((a - d).abs() <= tol && (b + c).abs() <= tol) || ((a + d).abs() <= tol && (b - c).abs() <= tol)
}

fn near(a: &Affine, b: &Affine) -> bool {
    a.m.iter().zip(&b.m).all(|(x, y)| (x - y).abs() < 1e-9)
}

/// The move `m` makes when it is only a move.
fn as_move(m: &Affine) -> Option<(f64, f64)> {
    near(&Affine { m: [m.m[0], m.m[1], m.m[2], m.m[3], 0.0, 0.0] }, &Affine::IDENTITY).then_some((m.m[4], m.m[5]))
}

/// Live shape settings `l` moved by `(dx, dy)`.
fn moved_live(l: &LiveShape, dx: f64, dy: f64) -> LiveShape {
    let mut l = l.clone();
    match &mut l {
        LiveShape::Rect { rect, .. } | LiveShape::Ellipse { rect } | LiveShape::Polygon { rect, .. } => {
            rect[0] += dx;
            rect[1] += dy;
        }
        LiveShape::Line { from, to, .. } | LiveShape::ArrowLine { from, to, .. } => {
            for p in [from, to] {
                p[0] += dx;
                p[1] += dy;
            }
        }
    }
    l
}

/// Live settings for a copy at `m` from the shared ones: only a moved copy keeps them (a turned
/// or scaled one is plain points).
fn live_at(shared: Option<&LiveShape>, m: &Affine) -> Option<LiveShape> {
    let (dx, dy) = as_move(m)?;
    shared.map(|l| if dx == 0.0 && dy == 0.0 { l.clone() } else { moved_live(l, dx, dy) })
}

/// The shared live settings, read from a copy at `m` with live settings `live`.
fn live_shared(live: Option<&LiveShape>, m: &Affine) -> Option<LiveShape> {
    let (dx, dy) = as_move(m)?;
    live.map(|l| if dx == 0.0 && dy == 0.0 { l.clone() } else { moved_live(l, -dx, -dy) })
}

/// Give copy `id` geometry `path` and live settings `live` (re-rendered), when they differ.
fn put(doc: &mut Document, id: LayerId, path: Path, live: Option<LiveShape>) {
    let (fmt, bounds) = (doc.pixel_format(), doc.bounds());
    let Some(l) = doc.layer_mut(id) else { return };
    let LayerContent::Shape(sh) = &mut l.content else { return };
    if sh.path == path && sh.live == live {
        return;
    }
    sh.path = path;
    sh.live = live;
    sh.psd_raw = None;
    sh.cache = Some(photocraft_vector::render_shape(sh, fmt, bounds));
}

// ---- the rule --------------------------------------------------------------------------------

/// Keep linked copies one shape after an edit (`before` → `doc`). See the module docs.
pub(crate) fn sync(before: &Document, doc: &mut Document) {
    if !any_mark(doc) {
        return;
    }
    let mode = MODE.with(Cell::get);
    // New layers with the mark are copies of a copy: unlinked unless Linked Duplicate made them.
    if mode != Mode::Linking {
        let fresh: Vec<LayerId> =
            doc.walk().into_iter().filter(|(_, _, l)| link_of(l).is_some() && before.layer(l.id).is_none()).map(|(_, _, l)| l.id).collect();
        for id in fresh {
            if let Some(l) = doc.layer_mut(id) {
                unlink(l);
            }
        }
    }
    let changed = |doc: &Document, id: LayerId| {
        let now = doc.layer(id).and_then(shape);
        let was = before.layer(id).and_then(shape);
        matches!((now, was), (Some(a), Some(b)) if a != b)
    };
    if mode == Mode::Detach {
        let mut n = 0;
        for (_, ids) in groups(before) {
            for id in ids {
                if doc.layer(id).is_none() || changed(doc, id) {
                    if let Some(l) = doc.layer_mut(id) {
                        unlink(l);
                    }
                    n += 1;
                }
            }
        }
        UNLINKED.with(|u| u.set(u.get() + n));
    }
    for (_, ids) in groups(doc) {
        if ids.len() < 2 {
            for id in ids {
                if let Some(l) = doc.layer_mut(id) {
                    unlink(l);
                }
            }
            continue;
        }
        if mode == Mode::Normal || mode == Mode::Linking {
            follow(before, doc, &ids);
        }
    }
}

/// One link group after an edit: the changed copy drives the others.
fn follow(before: &Document, doc: &mut Document, ids: &[LayerId]) {
    struct Copy {
        id: LayerId,
        old_m: Option<Affine>,
        old: Option<(Path, Option<LiveShape>)>,
        new: (Path, Option<LiveShape>),
        /// `Some(Some(t))` moved, scaled or turned as a whole by `t`; `Some(None)` reshaped.
        change: Option<Option<Affine>>,
    }
    let mut copies = Vec::with_capacity(ids.len());
    for &id in ids {
        let Some(l) = doc.layer(id) else { continue };
        let Some((p, live)) = shape(l) else { continue };
        let was = before.layer(id);
        let old = was.and_then(shape).map(|(p, l)| (p.clone(), l.cloned()));
        let change = old.as_ref().filter(|(op, ol)| op != p || ol.as_ref() != live).map(|(op, _)| fit(op, p));
        copies.push(Copy { id, old_m: was.map_or_else(|| free_of(l), free_of), old, new: (p.clone(), live.cloned()), change });
    }
    if copies.iter().all(|c| c.change.is_none()) {
        return;
    }
    // The shared geometry before the edit, from any copy that was there.
    let Some((shared_old, live_old)) = copies.iter().find_map(|c| {
        let (p, live) = c.old.as_ref()?;
        let m = c.old_m.unwrap_or(Affine::IDENTITY);
        Some((p.transform(&m.inverse()?), live_shared(live.as_ref(), &m)))
    }) else {
        return;
    };
    let reshaped = copies.iter().find(|c| matches!(c.change, Some(None)));
    let moved_following = copies.iter().find_map(|c| match c.change {
        Some(Some(t)) if c.old_m.is_none() => Some((t, c.new.1.clone())),
        _ => None,
    });
    // `shift`: how the shared geometry moved as a whole (free copies stay put against it).
    let (shared, live, shift) = if let Some(c) = reshaped {
        let m = c.old_m.unwrap_or(Affine::IDENTITY);
        let Some(inv) = m.inverse() else { return };
        (c.new.0.transform(&inv), live_shared(c.new.1.as_ref(), &m), None)
    } else if let Some((t, live)) = moved_following {
        (shared_old.transform(&t), live, Some(t))
    } else {
        (shared_old, live_old, None)
    };
    let inv_shift = shift.and_then(|t| t.inverse());
    for c in &copies {
        let Some(m_old) = c.old_m else {
            put(doc, c.id, shared.clone(), live.clone());
            continue;
        };
        let own = match c.change {
            Some(Some(t)) => t,
            _ => Affine::IDENTITY,
        };
        let mut m = own.mul(&m_old);
        if let Some(inv) = inv_shift {
            m = m.mul(&inv);
        }
        if !m.m.iter().all(|v| v.is_finite()) {
            continue;
        }
        if let Some(l) = doc.layer_mut(c.id) {
            set_free(l, Some(m));
        }
        put(doc, c.id, shared.transform(&m), live_at(live.as_ref(), &m));
    }
}

// ---- commands --------------------------------------------------------------------------------

/// The shapes a command acts on: the selected ones, or those in a selected Vector layer.
fn targets(s: &Session, cmd: &str) -> Result<Vec<LayerId>> {
    let ids = targets_for(s, cmd)?;
    if ids.is_empty() {
        return Err(bad(cmd, "select a vector shape, or a Vector layer holding shapes"));
    }
    Ok(ids)
}

fn linked_targets(s: &Session, cmd: &str, p: &Value) -> Result<Vec<LayerId>> {
    let d = s.active().ok_or(EngineError::NoDocument)?;
    let ids = match p.get("layer").and_then(Value::as_u64) {
        Some(id) => vec![LayerId(id)],
        None => targets(s, cmd)?,
    };
    let ids: Vec<LayerId> = ids.into_iter().filter(|id| d.doc.layer(*id).and_then(link_of).is_some()).collect();
    if ids.is_empty() {
        return Err(bad(cmd, "the selected shapes are not linked"));
    }
    Ok(ids)
}

fn linked_duplicate(s: &mut Session, _p: &Value) -> Result<Value> {
    let ids = targets(s, DUPLICATE_ID)?;
    let _mode = scope(Mode::Linking);
    let (layer, made) = s.edit("Linked Duplicate", |doc, active| {
        let mut next = groups(doc).keys().max().map_or(1, |k| k + 1);
        // Above the Vector layer of the topmost shape (or the shape itself outside one).
        let top = *ids.last().ok_or_else(|| bad(DUPLICATE_ID, "nothing selected"))?;
        let anchor = crate::hr_vector_layer::owner(doc, top).unwrap_or(top);
        let name = doc.layer(anchor).map_or_else(|| "Vector".to_string(), |l| l.name.clone());
        let mut holder = crate::hr_vector_layer::new_layer(format!("{name} Linked"));
        let mut made = Vec::new();
        for id in &ids {
            let k = match doc.layer(*id).and_then(link_of) {
                Some(k) => k,
                None => {
                    let k = next;
                    next += 1;
                    if let Some(l) = doc.layer_mut(*id) {
                        set_attr(l, LINK, Some(&k.to_string()));
                    }
                    k
                }
            };
            let Some(src) = doc.layer(*id) else { continue };
            let mut copy = src.duplicate();
            set_attr(&mut copy, LINK, Some(&k.to_string()));
            made.push(copy.id);
            if let Some(ch) = holder.children_mut() {
                ch.push(copy);
            }
        }
        let id = doc.insert_above(Some(anchor), holder);
        *active = Some(id);
        Ok((id, made))
    })?;
    crate::layer_multi_cmds::reselect(s, vec![layer], Some(layer));
    Ok(json!({"layer": layer.0, "shapes": made.iter().map(|id| id.0).collect::<Vec<_>>()}))
}

fn unlink_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let ids = linked_targets(s, UNLINK_ID, p)?;
    let _mode = scope(Mode::Skip);
    s.edit("Unlink", |doc, _| {
        for id in &ids {
            if let Some(l) = doc.layer_mut(*id) {
                unlink(l);
            }
        }
        Ok(())
    })?;
    Ok(json!({"layers": ids.iter().map(|id| id.0).collect::<Vec<_>>()}))
}

fn follow_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let on = p.get("follow").map_or(Ok(true), |v| v.as_bool().ok_or_else(|| bad(FOLLOW_ID, "`follow` must be true or false")))?;
    let ids = linked_targets(s, FOLLOW_ID, p)?;
    let _mode = scope(Mode::Skip);
    s.edit(if on { "Reset Position" } else { "Follow Position Off" }, |doc, _| {
        for id in &ids {
            let Some(l) = doc.layer(*id) else { continue };
            let Some(m) = free_of(l) else {
                // Following now: off pins it where it is.
                if !on && let Some(l) = doc.layer_mut(*id) {
                    set_free(l, Some(Affine::IDENTITY));
                }
                continue;
            };
            if !on {
                continue;
            }
            // Back onto the shared geometry: a following copy's, else this one's own.
            let following = copies(doc, *id).into_iter().find(|c| doc.layer(*c).is_some_and(|l| free_of(l).is_none()));
            let geometry = match following.and_then(|c| doc.layer(c)).and_then(shape) {
                Some((p, live)) => Some((p.clone(), live.cloned())),
                None => {
                    let (p, live) = shape(l).ok_or(EngineError::NoLayer(*id))?;
                    m.inverse().map(|inv| (p.transform(&inv), live_shared(live, &m)))
                }
            };
            let Some((path, live)) = geometry else { continue };
            if let Some(l) = doc.layer_mut(*id) {
                set_free(l, None);
            }
            put(doc, *id, path, live);
        }
        Ok(())
    })?;
    Ok(json!({"layers": ids.iter().map(|id| id.0).collect::<Vec<_>>(), "follow": on}))
}

fn has_doc(s: &Session) -> std::result::Result<(), String> {
    s.active().map(|_| ()).ok_or_else(|| "no document".to_string())
}

fn any_linked(s: &Session) -> std::result::Result<(), String> {
    let d = s.active().ok_or("no document")?;
    let sel = d.selected_layers();
    if sel.iter().filter_map(|id| d.doc.layer(*id)).any(holds_link) { Ok(()) } else { Err("the selected shapes are not linked".into()) }
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: DUPLICATE_ID,
            label: "Linked Duplicate",
            menu: &[],
            shortcut: None,
            params: r#"{} (the selected vector shapes, or the shapes of a selected Vector layer, copied into a new Vector layer just above, linked: they share one geometry, editing the points of any copy changes them all, while fill, stroke and effects stay each copy's own) → {layer,shapes:[ids]}"#,
            enabled: has_doc,
            run: linked_duplicate,
            journal: true,
        },
        CommandSpec {
            id: UNLINK_ID,
            label: "Unlink",
            menu: &[],
            shortcut: None,
            params: r#"{"layer":id?} (the linked shape, or the selected ones / those in a selected Vector layer, become ordinary shapes where they are) → {layers}"#,
            enabled: any_linked,
            run: unlink_cmd,
            journal: true,
        },
        CommandSpec {
            id: FOLLOW_ID,
            label: "Follow Position",
            menu: &[],
            shortcut: None,
            params: r#"{"layer":id?,"follow":bool=true} (a linked shape follows the other copies' position (true: Reset Position puts it back onto them) or can be moved, scaled and turned alone (false); its points stay shared either way) → {layers,follow}"#,
            enabled: any_linked,
            run: follow_cmd,
            journal: true,
        },
    ]
}

#[cfg(test)]
#[path = "hr_linked_tests.rs"]
mod tests;
