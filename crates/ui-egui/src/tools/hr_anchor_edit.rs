//! fork(vector-tools): anchor edits the way Vector does them (UPSTREAM.md › Vector-style path tools).
//!
//! * ⌫ / Delete with selected anchors (Direct Selection, the anchor tools, the idle Pen, or Path
//!   Selection's selected components) deletes them with their segments, as one History step; what
//!   is left stays selected, so a second press deletes it. With every anchor of a path selected,
//!   the whole path goes: the Work Path or a saved path, a shape layer, or a vector mask. Path
//!   Selection with nothing selected deletes the active shape layer.
//! * A double-click on an anchor with Direct Selection turns a corner into a smooth point (handles
//!   in line with its neighbours) and a smooth point into a corner.
//! * ⌘/Ctrl + double-click on a handle (Direct Selection, or ⌘/Ctrl held over a Pen or anchor
//!   tool) pulls just that handle back into its anchor, so the segment on that side runs straight
//!   in; the other handle keeps its curve. One History step.
//! * Make Smooth / Make Corner in the path right-click menu do that for every selected anchor.

use std::sync::{Mutex, PoisonError};

use photocraft_doc::vector::Path;
use photocraft_doc::{LayerContent, LayerId};
use photocraft_vector::edit::Handle;
use serde_json::{Value, json};

use crate::PhotocraftApp;
use crate::direct_select::{DirectSelection, PathRef};
use crate::state::Tool;

/// The right-click menu's rows (`canvas_tool_menu::PEN_MENU`).
pub(crate) const MAKE_SMOOTH: &str = "hr.anchors.smooth";
pub(crate) const MAKE_CORNER: &str = "hr.anchors.corner";
pub(crate) const SHAPE_TO_PATH: &str = "hr.shapeToPath";

/// Seconds between two presses on one anchor that make a double-click.
const DOUBLE_CLICK_S: f64 = 0.4;

/// The last press on an anchor: when, on which path, which anchor.
static LAST_PRESS: Mutex<Option<(f64, PathRef, [usize; 2])>> = Mutex::new(None);

/// The last ⌘/Ctrl press on a handle: when, on which path, which knot, which handle.
static LAST_HANDLE: Mutex<Option<(f64, PathRef, [usize; 2], Handle)>> = Mutex::new(None);

fn path_of(app: &PhotocraftApp, target: PathRef) -> Option<Path> {
    crate::direct_select::candidates(app).into_iter().find(|(r, _)| *r == target).map(|(_, p)| p)
}

fn all_anchors(path: &Path) -> Vec<[usize; 2]> {
    path.subpaths.iter().enumerate().flat_map(|(s, sp)| (0..sp.knots.len()).map(move |k| [s, k])).collect()
}

fn with_target(app: &PhotocraftApp, target: PathRef, mut params: Value) -> Value {
    if let (Some(p), Some(t)) = (params.as_object_mut(), target.params(app).as_object()) {
        p.extend(t.clone());
    }
    params
}

/// A key for one History step made of several commands.
fn step_key(app: &PhotocraftApp, what: &str) -> String {
    format!("hr-{what}-{}", app.last_frame_time.to_bits())
}

/// The selected anchors Delete and the menu rows act on, with their path; `None` without any.
fn selected(app: &PhotocraftApp) -> Option<(PathRef, Path, Vec<[usize; 2]>)> {
    let tool = app.ui.tool;
    let usable = matches!(tool, Tool::DirectSelection | Tool::PathSelection | Tool::Pen | Tool::AddAnchorPoint | Tool::DeleteAnchorPoint | Tool::ConvertPoint)
        && app.ui.pen.is_none()
        && app.ui.transform.is_none()
        && app.ui.view.shows(app.ui.view.show.target_path);
    let ds = &app.ui.direct_selection;
    let target = ds.target.filter(|_| usable && ds.drag.is_none() && !ds.anchors.is_empty())?;
    if target == PathRef::Pen || !crate::direct_select::still_valid(app, ds) || !crate::direct_select::writable(app, &target) {
        return None;
    }
    let path = path_of(app, target)?;
    let anchors: Vec<[usize; 2]> = ds.anchors.iter().copied().filter(|[s, k]| path.subpaths.get(*s).is_some_and(|sp| *k < sp.knots.len())).collect();
    (!anchors.is_empty()).then_some((target, path, anchors))
}

/// ⌫ / Delete: true when it was ours (the key is then consumed by the caller).
pub(crate) fn delete_applies(app: &PhotocraftApp) -> bool {
    selected(app).is_some() || shape_layer_to_delete(app).is_some()
}

/// Path Selection with nothing selected on the active shape layer: that layer.
fn shape_layer_to_delete(app: &PhotocraftApp) -> Option<LayerId> {
    if app.ui.tool != Tool::PathSelection || app.ui.pen.is_some() || app.ui.transform.is_some() || !app.ui.direct_selection.anchors.is_empty() {
        return None;
    }
    let st = app.session.active()?;
    let id = st.active_layer?;
    matches!(st.doc.layer(id)?.content, LayerContent::Shape(_)).then_some(id)
}

/// Delete what ⌫ / Delete deletes ([`delete_applies`]).
pub(crate) fn delete(app: &mut PhotocraftApp) -> Result<(), String> {
    if let Some(id) = shape_layer_to_delete(app) {
        app.run("layer.delete", json!({"layer": id.0}))?;
        return Ok(());
    }
    let Some((target, path, anchors)) = selected(app) else { return Ok(()) };
    let owner = app.ui.direct_selection.owner.clone();
    if anchors.len() >= all_anchors(&path).len() {
        app.ui.direct_selection = DirectSelection::default();
        return delete_whole(app, target).map(|_| ());
    }
    // By position, not index: each deletion renumbers the anchors after it (a closed subpath
    // opens there, an open one splits).
    let at = |p: &Path, [s, k]: [usize; 2]| p.subpaths.get(s).and_then(|sp| sp.knots.get(k)).map(|kn| [kn.anchor.x, kn.anchor.y]);
    let points: Vec<[f64; 2]> = anchors.iter().filter_map(|r| at(&path, *r)).collect();
    let key = step_key(app, "delete");
    let mut current = path;
    for q in points {
        let Some(r) = all_anchors(&current).into_iter().find(|r| at(&current, *r) == Some(q)) else { continue };
        let params = with_target(app, target, json!({"subpath": r[0], "knot": r[1], "segments": true, "coalesce": key}));
        app.run("path.deleteAnchor", params)?;
        match path_of(app, target) {
            Some(p) => current = p,
            None => break,
        }
    }
    // What is left stays selected, so a second Delete removes it, as in Vector.
    let left = all_anchors(&current);
    app.ui.direct_selection = DirectSelection::default();
    if !left.is_empty() {
        crate::direct_select::keep_after_command(app, DirectSelection { target: Some(target), anchors: left, owner, ..Default::default() });
    }
    Ok(())
}

/// The whole path goes: the Work Path or a saved path, a shape layer, or a vector mask.
fn delete_whole(app: &mut PhotocraftApp, target: PathRef) -> Result<Value, String> {
    match target {
        PathRef::Work => app.run("path.delete", json!({"name": "work"})),
        PathRef::Saved(_) => {
            let name = target.params(app).get("name").cloned().unwrap_or(Value::Null);
            app.run("path.delete", json!({"name": name}))
        }
        PathRef::Layer(id) => {
            let shape = app.session.active().and_then(|st| st.doc.layer(LayerId(id))).is_some_and(|l| matches!(l.content, LayerContent::Shape(_)));
            if shape { app.run("layer.delete", json!({"layer": id})) } else { app.run("layer.vectorMask.delete", json!({"layer": id})) }
        }
        PathRef::TypePath(_) | PathRef::Pen => Err(tl!("This path can't be deleted here").to_string()),
    }
}

/// Is knot `k` of `path` smooth now: does it have a handle out?
fn has_handles(path: &Path, [s, k]: [usize; 2]) -> bool {
    path.subpaths.get(s).and_then(|sp| sp.knots.get(k)).is_some_and(|kn| {
        let off = |c: photocraft_geom::Point| (c.x - kn.anchor.x).hypot(c.y - kn.anchor.y) > 1e-9;
        off(kn.in_ctrl) || off(kn.out_ctrl)
    })
}

/// The out handle a smooth point at `[s, k]` gets: in line with its neighbours, a third of the
/// way to the next one. `None` for a lone anchor.
fn smooth_out(path: &Path, [s, k]: [usize; 2]) -> Option<[f64; 2]> {
    let sp = path.subpaths.get(s)?;
    let n = sp.knots.len();
    let a = sp.knots.get(k)?.anchor;
    let prev = k.checked_sub(1).or((sp.closed && n > 1).then(|| n - 1)).and_then(|j| sp.knots.get(j)).map(|kn| kn.anchor);
    let next = Some(k + 1).filter(|j| *j < n).or((sp.closed && n > 1).then_some(0)).and_then(|j| sp.knots.get(j)).map(|kn| kn.anchor);
    let (dir, len) = match (prev, next) {
        (Some(p), Some(q)) => ([q.x - p.x, q.y - p.y], (q.x - a.x).hypot(q.y - a.y) / 3.0),
        (None, Some(q)) => ([q.x - a.x, q.y - a.y], (q.x - a.x).hypot(q.y - a.y) / 3.0),
        (Some(p), None) => ([a.x - p.x, a.y - p.y], (a.x - p.x).hypot(a.y - p.y) / 3.0),
        (None, None) => return None,
    };
    let d = dir[0].hypot(dir[1]);
    (d > 1e-9 && len > 1e-9).then(|| [a.x + dir[0] / d * len, a.y + dir[1] / d * len])
}

/// Make `anchors` of `target` smooth or corner, as one History step.
fn convert(app: &mut PhotocraftApp, target: PathRef, path: &Path, anchors: &[[usize; 2]], smooth: bool) -> Result<(), String> {
    let key = step_key(app, "convert");
    for &[s, k] in anchors {
        let mut params = json!({"subpath": s, "knot": k, "coalesce": key});
        if smooth {
            if has_handles(path, [s, k]) {
                continue;
            }
            let Some(out) = smooth_out(path, [s, k]) else { continue };
            params["out"] = json!(out);
        } else if !has_handles(path, [s, k]) {
            continue;
        }
        app.run("path.convertPoint", with_target(app, target, params))?;
    }
    Ok(())
}

/// Is a Make Smooth / Make Corner row enabled: are anchors selected that it would change?
pub(crate) fn convert_enabled(app: &PhotocraftApp, smooth: bool) -> bool {
    selected(app).is_some_and(|(_, path, anchors)| anchors.iter().any(|r| has_handles(&path, *r) != smooth))
}

/// Make Smooth / Make Corner: every selected anchor, keeping the selection.
pub(crate) fn convert_selected(app: &mut PhotocraftApp, smooth: bool) -> Result<(), String> {
    let Some((target, path, anchors)) = selected(app) else { return Ok(()) };
    let selection = app.ui.direct_selection.clone();
    convert(app, target, &path, &anchors, smooth)?;
    app.ui.direct_selection = DirectSelection::default();
    crate::direct_select::keep_after_command(app, selection);
    Ok(())
}

/// A plain press on anchor `k` of `target` with Direct Selection: the second of a double-click
/// turns it from corner to smooth or back. True when it did (the press then does nothing more).
pub(crate) fn press_anchor(app: &mut PhotocraftApp, target: PathRef, k: [usize; 2]) -> bool {
    let now = app.last_frame_time;
    let mut last = LAST_PRESS.lock().unwrap_or_else(PoisonError::into_inner);
    let double = last.is_some_and(|(t, r, a)| r == target && a == k && (now - t).abs() <= DOUBLE_CLICK_S && now != t);
    *last = if double { None } else { Some((now, target, k)) };
    drop(last);
    if !double || target == PathRef::Pen || app.ui.tool != Tool::DirectSelection {
        return false;
    }
    let Some(path) = path_of(app, target) else { return false };
    let smooth = !has_handles(&path, k);
    let selection = DirectSelection { target: Some(target), anchors: vec![k], owner: app.ui.direct_selection.owner.clone(), ..Default::default() };
    if let Err(e) = convert(app, target, &path, &[k], smooth) {
        app.ui.status = e;
        app.ui.status_error = true;
    }
    app.ui.direct_selection = DirectSelection::default();
    crate::direct_select::keep_after_command(app, selection);
    true
}

/// A ⌘/Ctrl press on handle `h` of knot `k`: the second of a double-click retracts that handle
/// into its anchor (the knot becomes a corner, its other handle stays where it is). True when it
/// did (the press then does nothing more).
pub(crate) fn press_handle(app: &mut PhotocraftApp, target: PathRef, k: [usize; 2], h: Handle) -> bool {
    let now = app.last_frame_time;
    let mut last = LAST_HANDLE.lock().unwrap_or_else(PoisonError::into_inner);
    let double = last.is_some_and(|(t, r, a, lh)| r == target && a == k && lh == h && (now - t).abs() <= DOUBLE_CLICK_S && now != t);
    *last = if double { None } else { Some((now, target, k, h)) };
    drop(last);
    if !double || target == PathRef::Pen {
        return false;
    }
    let Some(anchor) = path_of(app, target).and_then(|p| p.subpaths.get(k[0]).and_then(|sp| sp.knots.get(k[1])).map(|kn| kn.anchor)) else { return false };
    let selection = DirectSelection { target: Some(target), anchors: vec![k], owner: app.ui.direct_selection.owner.clone(), ..Default::default() };
    let params = json!({"subpath": k[0], "knot": k[1], "handle": h.name(), "to": [anchor.x, anchor.y], "independent": true});
    if let Err(e) = app.run("path.moveHandle", with_target(app, target, params)) {
        app.ui.status = e;
        app.ui.status_error = true;
    }
    app.ui.direct_selection = DirectSelection::default();
    crate::direct_select::keep_after_command(app, selection);
    true
}

/// Shape to Path: the active shape layer's path becomes the Work Path (replacing it) and the
/// layer goes, as one History step. The path stays selected in the Paths panel.
pub(crate) fn shape_to_path_enabled(app: &PhotocraftApp) -> bool {
    app.ui.pen.as_ref().is_none_or(|p| p.knots.len() < 2) && selected_shapes(app).is_some()
}

/// The shapes Shape to Path turns into the Work Path: the selected shape layers and every shape
/// inside a selected Vector layer or group (UPSTREAM.md › One vector layer type), bottom to top,
/// with their outlines as one path. Locked shapes are left out. `None` without any.
fn selected_shapes(app: &PhotocraftApp) -> Option<(Vec<LayerId>, Value)> {
    let st = app.session.active()?;
    let picked = st.selected_layers();
    let mut ids = Vec::new();
    let mut path: Option<Path> = None;
    for (_, _, l) in st.doc.walk() {
        let LayerContent::Shape(sh) = &l.content else { continue };
        // fork(vector-effects): not a live vector effect's result (UPSTREAM.md › More live vector effects).
        if photocraft_engine::cmd::hr_vector_fx::is_generated(l) {
            continue;
        }
        let chosen = picked.contains(&l.id)
            || st.doc.path_of(l.id).is_some_and(|p| (1..p.len()).any(|n| p.get(..n).and_then(|q| st.doc.layer_at(q)).is_some_and(|g| picked.contains(&g.id))));
        if !chosen || st.doc.effective_locks(l.id).all {
            continue;
        }
        ids.push(l.id);
        match &mut path {
            Some(p) => p.subpaths.extend(sh.path.subpaths.iter().cloned()),
            None => path = Some(sh.path.clone()),
        }
    }
    Some((ids, photocraft_engine::vector_cmds::path_json(&path?)))
}

pub(crate) fn shape_to_path(app: &mut PhotocraftApp) -> Result<(), String> {
    let Some((ids, path)) = selected_shapes(app) else { return Ok(()) };
    let owners: Vec<LayerId> =
        app.session.active().map(|st| ids.iter().filter_map(|id| photocraft_engine::hr_vector_layer::owner(&st.doc, *id)).collect()).unwrap_or_default();
    let key = step_key(app, "shape-to-path");
    app.run("path.set", json!({"name": "work", "path": path, "coalesce": key}))?;
    for id in ids {
        if app.session.active().is_some_and(|st| st.doc.layer(id).is_some()) {
            app.run("layer.delete", json!({"layer": id.0, "coalesce": key}))?;
        }
    }
    // A Vector layer left empty goes too: the outlines are the Work Path now.
    for id in owners {
        let empty = app.session.active().and_then(|st| st.doc.layer(id)).and_then(|l| l.children()).is_some_and(<[_]>::is_empty);
        if empty {
            app.run("layer.delete", json!({"layer": id.0, "coalesce": key}))?;
        }
    }
    app.ui.selected_path = Some("work".into());
    app.ui.direct_selection = DirectSelection::default();
    Ok(())
}

/// Vector Mask from the Work Path: the path becomes the mask, as Path to Shape makes it the
/// shape, so it is not left on the canvas as a second outline. Returns the params with a shared
/// undo key and that key, for [`drop_work_path`] after the command.
pub(crate) fn mask_uses_work_path(app: &PhotocraftApp, id: &str, params: Value) -> (Value, Option<String>) {
    let from_path = matches!(id, "layer.vectorMask.fromPath" | "layer.vectorMask.currentPath");
    let is_work = params.get("name").and_then(Value::as_str).unwrap_or("work") == "work";
    let has_work = app.session.active().is_some_and(|st| st.doc.work_path.is_some());
    let Value::Object(mut m) = params else { return (params, None) };
    if !from_path || !is_work || m.contains_key("path") || !has_work || app.run_depth > 1 {
        return (Value::Object(m), None);
    }
    let key = step_key(app, "mask-from-path");
    m.insert("coalesce".into(), json!(key));
    (Value::Object(m), Some(key))
}

/// Removes the Work Path a vector mask was just made from, in the mask's undo step.
pub(crate) fn drop_work_path(app: &mut PhotocraftApp, key: &str) {
    if let Err(error) = app.run("path.delete", json!({"name": "work", "coalesce": key})) {
        log::warn!("Vector mask from path: the Work Path stays: {error}");
    }
    app.ui.selected_path = Some("layer".into());
}

// fork(vector-tools): Join and Cut at Selected Anchor Points (UPSTREAM.md › Contextual task bar).

/// Layer › Vector › Join: two selected end points connect, else the selected open paths close.
pub(crate) const JOIN: &str = "hr.path.join";
/// Layer › Vector › Cut Path at Selected Anchor Points.
pub(crate) const CUT: &str = "hr.path.cutAtAnchors";

/// The active layer when it is an unlocked shape.
fn active_shape(app: &PhotocraftApp) -> Option<(LayerId, ())> {
    let st = app.session.active()?;
    let id = st.active_layer?;
    (matches!(st.doc.layer(id)?.content, LayerContent::Shape(_)) && !st.doc.effective_locks(id).all).then_some((id, ()))
}

/// What Join acts on: the selected anchors and their path, or the active shape layer's whole path.
fn join_target(app: &PhotocraftApp) -> Option<(PathRef, Option<Vec<[usize; 2]>>)> {
    if let Some((target, _, anchors)) = selected(app) {
        return Some((target, Some(anchors)));
    }
    let (id, _) = active_shape(app)?;
    let open = app.session.active()?.doc.layer(id).is_some_and(|l| match &l.content {
        LayerContent::Shape(sh) => sh.path.subpaths.iter().any(|sp| !sp.closed && sp.knots.len() >= 2),
        _ => false,
    });
    open.then_some((PathRef::Layer(id.0), None))
}

/// Is `[s, k]` an end point of an open subpath of `path`?
fn is_end(path: &Path, [s, k]: [usize; 2]) -> bool {
    path.subpaths.get(s).is_some_and(|sp| !sp.closed && sp.knots.len() >= 2 && (k == 0 || k + 1 == sp.knots.len()))
}

/// Two end points selected on two different shape layers (Direct Selection across shapes, as
/// in Vector): the upper shape `(layer, its end point)` that keeps the joined path, then the lower
/// one `(layer, its path, its end point)` that goes into it.
type CrossJoin = ((u64, [usize; 2]), (u64, Path, [usize; 2]));

fn cross_join(app: &PhotocraftApp) -> Option<CrossJoin> {
    let (target, _, anchors) = selected(app)?;
    let ds = &app.ui.direct_selection;
    let mut ends: Vec<(u64, Path, [usize; 2])> = Vec::new();
    for (r, list) in std::iter::once((target, anchors)).chain(ds.hr_more.iter().cloned()) {
        let PathRef::Layer(id) = r else { return None };
        if !crate::direct_select::writable(app, &r) {
            return None;
        }
        let path = path_of(app, r)?;
        for a in list {
            // Any other selected anchor makes it not a two-end-point Join.
            if !is_end(&path, a) {
                return None;
            }
            ends.push((id, path.clone(), a));
        }
    }
    let [(a, pa, ka), (b, pb, kb)]: [(u64, Path, [usize; 2]); 2] = ends.try_into().ok()?;
    if a == b {
        return None;
    }
    let st = app.session.active()?;
    let is_shape = |id: u64| st.doc.layer(LayerId(id)).is_some_and(|l| matches!(l.content, LayerContent::Shape(_)));
    if !is_shape(a) || !is_shape(b) {
        return None;
    }
    // `walk` runs bottom to top: the later one is the upper shape.
    let order: Vec<LayerId> = st.doc.walk().iter().map(|(_, _, l)| l.id).collect();
    let pos = |id: u64| order.iter().position(|l| l.0 == id);
    if pos(a) > pos(b) { Some(((a, ka), (b, pb, kb))) } else { Some(((b, kb), (a, pa, ka))) }
}

fn join_enabled(app: &PhotocraftApp) -> bool {
    if cross_join(app).is_some() {
        return true;
    }
    if !app.ui.direct_selection.hr_more.is_empty() && selected(app).is_some() {
        return false;
    }
    match join_target(app) {
        Some((_, None)) => true,
        // Two end points (connect, or close when they end the same path), or every anchor of an
        // open path (it closes), as in Vector.
        Some((target, Some(anchors))) => path_of(app, target).is_some_and(|p| {
            let ends = anchors.iter().filter(|a| is_end(&p, **a)).count();
            (ends == 2 && anchors.len() == 2)
                || p.subpaths.iter().enumerate().any(|(s, sp)| !sp.closed && sp.knots.len() >= 2 && (0..sp.knots.len()).all(|k| anchors.contains(&[s, k])))
        }),
        None => false,
    }
}

/// Join across two shapes: the lower shape's path goes into the upper one, its two end points
/// joined, and the lower shape layer goes (with its Vector layer when that is left empty), as
/// one History step.
fn join_across(app: &mut PhotocraftApp, ((upper, ku), (lower, path, kl)): CrossJoin) -> Result<(), String> {
    let n = path_of(app, PathRef::Layer(upper)).map_or(0, |p| p.subpaths.len());
    let key = step_key(app, "join");
    let anchors = json!([ku, [n + kl[0], kl[1]]]);
    let params = json!({"anchors": anchors, "append": photocraft_engine::vector_cmds::path_json(&path), "appendLayer": lower, "coalesce": key});
    app.run("path.join", with_target(app, PathRef::Layer(upper), params))?;
    let owner = app.session.active().and_then(|st| photocraft_engine::hr_vector_layer::owner(&st.doc, LayerId(lower)));
    app.run("layer.delete", json!({"layer": lower, "coalesce": key}))?;
    if let Some(id) = owner {
        let empty = app.session.active().and_then(|st| st.doc.layer(id)).and_then(|l| l.children()).is_some_and(<[_]>::is_empty);
        if empty {
            app.run("layer.delete", json!({"layer": id.0, "coalesce": key}))?;
        }
    }
    let _ = app.run("layer.select", json!({"layer": upper}));
    Ok(())
}

fn join(app: &mut PhotocraftApp) -> Result<(), String> {
    if let Some(plan) = cross_join(app) {
        join_across(app, plan)?;
        app.ui.direct_selection = DirectSelection::default();
        return Ok(());
    }
    let Some((target, anchors)) = join_target(app) else { return Ok(()) };
    let mut params = json!({});
    if let Some(a) = &anchors {
        params["anchors"] = json!(a);
    }
    app.run("path.join", with_target(app, target, params))?;
    app.ui.direct_selection = DirectSelection::default();
    Ok(())
}

fn cut_enabled(app: &PhotocraftApp) -> bool {
    selected(app)
        .is_some_and(|(_, path, anchors)| anchors.iter().any(|[s, k]| path.subpaths.get(*s).is_some_and(|sp| sp.closed || (*k > 0 && *k + 1 < sp.knots.len()))))
}

fn cut(app: &mut PhotocraftApp) -> Result<(), String> {
    let Some((target, _, anchors)) = selected(app) else { return Ok(()) };
    app.run("path.cutAtAnchors", with_target(app, target, json!({"anchors": anchors})))?;
    app.ui.direct_selection = DirectSelection::default();
    Ok(())
}

/// Whether one of this module's commands can run now; `None` for other commands.
pub(crate) fn enabled(app: &PhotocraftApp, id: &str) -> Option<bool> {
    Some(match id {
        MAKE_SMOOTH => convert_enabled(app, true),
        MAKE_CORNER => convert_enabled(app, false),
        SHAPE_TO_PATH => shape_to_path_enabled(app),
        JOIN => join_enabled(app),
        CUT => cut_enabled(app),
        _ => return None,
    })
}

/// Runs one of this module's commands from a menu or the task bar; `None` for other commands.
pub(crate) fn invoke(app: &mut PhotocraftApp, id: &str) -> Option<Result<Value, String>> {
    let r = match id {
        MAKE_SMOOTH => convert_selected(app, true),
        MAKE_CORNER => convert_selected(app, false),
        SHAPE_TO_PATH => shape_to_path(app),
        JOIN => join(app),
        CUT => cut(app),
        _ => return None,
    };
    Some(r.map(|_| Value::Null))
}
