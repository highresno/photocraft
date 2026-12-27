//! fork(pixel-effects): points an effect places on the image follow its layer (UPSTREAM.md › Lens Flare). Lens
//! Flare's flares and optical centre, Blur Gallery pins and the centres, lights and ends of other
//! live effects are stored as fractions of the canvas. When an edit moves, scales or turns the
//! layer, they are carried along by the same transform (sizes scale, angles turn) and the layer's
//! Effects are rendered again. The transform is read from the layer's non-destructive transform
//! when it has one (exact, rotation included), else from its content box: a move of the same size,
//! or (not for pixel layers, whose box also grows as you paint) a uniform scale.
//!
//! A Move (`layer.translate`) carries the points itself by its exact offset ([`translate`]), so a
//! flare on an empty layer (it has no content box) moves with it too. An edit that already
//! changed an effect's settings placed its points itself, so [`follow`] leaves that layer alone.
//!
//! A layer that joins another artboard takes its points along: they become fractions of the new
//! board and stay where they are on the image ([`rehome`]).

use photocraft_doc::{Document, Layer, LayerContent, LayerId, hr_pose};
use serde_json::{Value, json};

/// Points as fractions of the canvas, by param keys.
const PAIRS: [(&str, &str); 7] =
    [("pointX", "pointY"), ("centerX", "centerY"), ("lightX", "lightY"), ("targetX", "targetY"), ("startX", "startY"), ("endX", "endY"), ("opticalX", "opticalY")];

use crate::render_cmds::LIVE_PLACE;

/// The effects that draw something on the layer without a point to place it by. (Picture Frame
/// frames the canvas, so it stays.)
fn is_drawing(command: &str) -> bool {
    matches!(command, "filter.render.flame" | "filter.render.tree")
}

/// A transform of document points, with its scale and turn (degrees, clockwise on screen).
struct Delta {
    h: [f64; 9],
    scale: f64,
    turn: f64,
}

impl Delta {
    fn map(&self, p: [f64; 2]) -> [f64; 2] {
        let h = &self.h;
        let w = h[6] * p[0] + h[7] * p[1] + h[8];
        if w.abs() < 1e-12 {
            return p;
        }
        [(h[0] * p[0] + h[1] * p[1] + h[2]) / w, (h[3] * p[0] + h[4] * p[1] + h[5]) / w]
    }
}

fn mul(a: &[f64; 9], b: &[f64; 9]) -> [f64; 9] {
    let mut r = [0.0; 9];
    for i in 0..3 {
        for j in 0..3 {
            r[i * 3 + j] = (0..3).map(|k| a[i * 3 + k] * b[k * 3 + j]).sum();
        }
    }
    r
}

fn inverse(m: &[f64; 9]) -> Option<[f64; 9]> {
    let [a, b, c, d, e, f, g, h, i] = *m;
    let det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
    if det.abs() < 1e-12 || !det.is_finite() {
        return None;
    }
    let k = 1.0 / det;
    Some([
        (e * i - f * h) * k,
        (c * h - b * i) * k,
        (b * f - c * e) * k,
        (f * g - d * i) * k,
        (a * i - c * g) * k,
        (c * d - a * f) * k,
        (d * h - e * g) * k,
        (b * g - a * h) * k,
        (a * e - b * d) * k,
    ])
}

/// Where layer `l` of `doc` has content of its own: a Vector layer without what its effects draw
/// (Extrude's sides reach further and change with the point).
fn own_box(doc: &Document, l: &Layer) -> photocraft_geom::Rect {
    if crate::hr_vector_layer::is_vector_layer(l) { crate::hr_extrude_cmds::front_box(doc, l.id).unwrap_or(photocraft_geom::Rect::EMPTY) } else { hr_pose::content_box(l) }
}

fn delta((before_doc, before): (&Document, &Layer), (after_doc, after): (&Document, &Layer)) -> Option<Delta> {
    if let (Some(b), Some(a)) = (before.hr_xform.as_deref(), after.hr_xform.as_deref())
        && b.map != a.map
    {
        let h = mul(&a.map, &inverse(&b.map)?);
        let scale = (h[0] * h[4] - h[1] * h[3]).abs().sqrt();
        let turn = h[3].atan2(h[0]).to_degrees();
        return (scale.is_finite() && scale > 1e-6).then_some(Delta { h, scale, turn });
    }
    let (bb, ab) = (own_box(before_doc, before), own_box(after_doc, after));
    if bb.is_empty() || ab.is_empty() || bb == ab {
        return None;
    }
    let (bw, bh, aw, ah) = (f64::from(bb.width()), f64::from(bb.height()), f64::from(ab.width()), f64::from(ab.height()));
    let same = bb.width() == ab.width() && bb.height() == ab.height();
    let (sx, sy) = (aw / bw, ah / bh);
    let uniform = (sx - sy).abs() <= 0.01 * sx.max(sy);
    if !same && (matches!(after.content, LayerContent::Raster(_)) || !uniform) {
        return None;
    }
    let s = if same { 1.0 } else { (sx + sy) / 2.0 };
    let (tx, ty) = (f64::from(ab.x0) - f64::from(bb.x0) * s, f64::from(ab.y0) - f64::from(bb.y0) * s);
    Some(Delta { h: [s, 0.0, tx, 0.0, s, ty, 0.0, 0.0, 1.0], scale: s, turn: 0.0 })
}

/// Carry the stage's points by `d`: fractions of canvas `c` ([x0, y0, w, h]) before, of `to` after;
/// `true` when anything changed.
fn follow_params(command: &str, p: &mut Value, d: &Delta, c: [f64; 4], to: [f64; 4]) -> bool {
    // Upstream's Lens Flare and the render filters place points in the layer's own pixels.
    if matches!(command, "filter.render.lensFlare" | "filter.render.clouds" | "filter.render.differenceClouds" | "filter.render.fibers") {
        return false;
    }
    let Some(o) = p.as_object_mut() else { return false };
    if is_drawing(command) {
        // Flame and Tree have no points of their own: the whole drawing is carried.
        let m: Vec<f64> = o.get(LIVE_PLACE).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_f64).collect()).unwrap_or_default();
        let [a, b, cc, dd, tx, ty] = m[..].try_into().unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        let at = d.map([c[0] + tx * c[2], c[1] + ty * c[3]]);
        let h = &d.h;
        let new = [
            h[0] * a + h[1] * cc,
            h[0] * b + h[1] * dd,
            h[3] * a + h[4] * cc,
            h[3] * b + h[4] * dd,
            (at[0] - to[0]) / to[2],
            (at[1] - to[1]) / to[3],
        ];
        if new.iter().any(|v| !v.is_finite()) {
            return false;
        }
        o.insert(LIVE_PLACE.into(), json!(new));
        return true;
    }
    let mut changed = false;
    let mut point = |obj: &mut serde_json::Map<String, Value>, kx: &str, ky: &str| {
        let (Some(x), Some(y)) = (obj.get(kx).and_then(Value::as_f64), obj.get(ky).and_then(Value::as_f64)) else { return };
        let q = d.map([c[0] + x * c[2], c[1] + y * c[3]]);
        let (nx, ny) = ((q[0] - to[0]) / to[2], (q[1] - to[1]) / to[3]);
        if nx.is_finite() && ny.is_finite() {
            obj.insert(kx.into(), json!((nx * 10000.0).round() / 10000.0));
            obj.insert(ky.into(), json!((ny * 10000.0).round() / 10000.0));
            changed = true;
        }
    };
    // fork(pixel-effects): Extrude's Lock to Image keeps its vanishing point where it is (UPSTREAM.md › Extrude).
    let locked = command == crate::hr_extrude_cmds::EXTRUDE && o.get("lockToImage").and_then(Value::as_bool) == Some(true)
        && c == to;
    for (kx, ky) in PAIRS.into_iter().filter(|(kx, _)| !(locked && *kx == "pointX")) {
        point(o, kx, ky);
    }
    // fork(pixel-effects): Light Leak's leaks follow too (UPSTREAM.md › Light Leak, Bokeh and Dust).
    if command == crate::hr_light_cmds::LIGHT_LEAK {
        for i in 1..=5 {
            point(o, &format!("x{i}"), &format!("y{i}"));
        }
    }
    let scale = |obj: &mut serde_json::Map<String, Value>, k: &str, lo: f64, hi: f64| {
        if let Some(v) = obj.get(k).and_then(Value::as_f64) {
            obj.insert(k.into(), json!((v * d.scale).clamp(lo, hi)));
        }
    };
    // A centred distortion's ellipse (hr_fx_centre) scales with its layer (Iris Blur's radii are
    // fractions, below).
    if crate::cmd::hr_fx_centre::is_centred(command) {
        scale(o, "radiusX", 1.0, 30_000.0);
        scale(o, "radiusY", 1.0, 30_000.0);
    }
    let mut depth_scaled = false;
    if command == crate::hr_extrude_cmds::EXTRUDE && (d.scale - 1.0).abs() > 1e-6 && o.get("depth").is_some() {
        scale(o, "depth", 0.0, 2000.0);
        depth_scaled = true;
    }
    let turned = |v: f64| ((v + d.turn + 180.0).rem_euclid(360.0) - 180.0) * 10.0;
    for key in ["flares", "pins"] {
        if let Some(list) = o.get_mut(key).and_then(Value::as_array_mut) {
            for item in list {
                let Some(obj) = item.as_object_mut() else { continue };
                point(obj, "x", "y");
                if key == "flares" {
                    scale(obj, "size", 10.0, 400.0);
                } else {
                    scale(obj, "blur", 0.0, 500.0);
                    scale(obj, "radiusX", 0.001, 4.0);
                    scale(obj, "radiusY", 0.001, 4.0);
                }
                if let Some(a) = obj.get("angle").and_then(Value::as_f64) {
                    obj.insert("angle".into(), json!(turned(a).round() / 10.0));
                }
            }
        }
    }
    changed || depth_scaled
}

/// The canvas a layer's effect points are fractions of: its artboard ([x0, y0, w, h]).
fn canvas(doc: &Document, id: LayerId) -> [f64; 4] {
    // The layer's artboard is its canvas (UPSTREAM.md › The active artboard is the canvas).
    let b = crate::artboard_cmds::hr_canvas::rect(doc, Some(id));
    [f64::from(b.x0), f64::from(b.y0), f64::from(b.width().max(1)), f64::from(b.height().max(1))]
}

/// Carry the effect points of every layer in `ids` by (`dx`, `dy`) pixels and render their Effects
/// again: the Move of those layers. Measured from `before`'s canvas, as the points were placed.
pub(crate) fn translate(before: &Document, doc: &mut Document, ids: &[LayerId], dx: i32, dy: i32) {
    let d = Delta { h: [1.0, 0.0, f64::from(dx), 0.0, 1.0, f64::from(dy), 0.0, 0.0, 1.0], scale: 1.0, turn: 0.0 };
    // A moved group takes the layers in it along.
    // A moved artboard needs nothing: the points are fractions of it and ride along.
    fn subtree(l: &Layer, out: &mut Vec<LayerId>, depth: usize) {
        if l.artboard().is_some() {
            return;
        }
        out.push(l.id);
        if depth < 64 {
            for c in l.children().into_iter().flatten() {
                subtree(c, out, depth + 1);
            }
        }
    }
    let mut all = Vec::new();
    for &id in ids {
        if let Some(l) = doc.layer(id) {
            subtree(l, &mut all, 0);
        }
    }
    for id in all {
        let c = if before.layer(id).is_some() { canvas(before, id) } else { canvas(doc, id) };
        let mut changed = false;
        if let Some(sm) = doc.layer_mut(id).and_then(Layer::filter_stack_mut) {
            for f in &mut sm.smart_filters {
                changed |= follow_params(&f.command, &mut f.params, &d, c, c);
            }
        }
        // fork(live-effects): a slow stack is left stale: the background render picks it up (hr_live_async).
        if changed {
            crate::cmd::hr_live_async::quick(doc, id);
        }
    }
}

/// Whether the layer's effect settings differ between `old` and `new`.
fn params_changed(old: &Layer, new: &Layer) -> bool {
    match (old.filter_stack(), new.filter_stack()) {
        (Some(a), Some(b)) => a.smart_filters.len() != b.smart_filters.len() || a.smart_filters.iter().zip(&b.smart_filters).any(|(x, y)| x.params != y.params),
        (None, None) => false,
        _ => true,
    }
}

/// Follow every layer's moves, scales and turns this edit made (see the module docs).
pub(crate) fn follow(before: &Document, doc: &mut Document) {
    let b = doc.bounds();
    if before.bounds() != b {
        // A canvas change (crop, canvas size, image size) is its own matter.
        return;
    }
    let mut todo: Vec<(LayerId, Delta)> = Vec::new();
    for (_, _, l) in doc.walk() {
        let Some(sm) = l.filter_stack() else { continue };
        if !sm
            .smart_filters
            .iter()
            .any(|f| is_drawing(&f.command) || PAIRS.iter().any(|(x, _)| f.params.get(x).is_some()) || f.params.get("flares").is_some() || f.params.get("pins").is_some())
        {
            continue;
        }
        // fork(live-effects): an Adjustment Layer has no place of its own: its box is the picture below,
        // which changes with every layer hidden there. Its effects stay where they were put
        // (UPSTREAM.md › Adjustment Layers never freeze the app).
        if crate::fx_layer_cmds::is_effect_layer(l) {
            continue;
        }
        let Some(old) = before.layer(l.id) else { continue };
        // Already placed by the edit itself (a Move, or the effect's own settings).
        if params_changed(old, l) {
            continue;
        }
        // Its artboard moved with it: the points, fractions of the board, already ride along.
        // (On another board by now: `rehome` comes after this.)
        if before.artboard_of(l.id) == doc.artboard_of(l.id) && canvas(before, l.id) != canvas(doc, l.id) {
            continue;
        }
        if let Some(d) = delta((before, old), (doc, l)) {
            todo.push((l.id, d));
        }
    }
    let mut changed = Vec::new();
    for (id, d) in todo {
        let c = canvas(before, id);
        if follow_layer(doc, id, &d, c, c) {
            changed.push(id);
        }
    }
    for id in rehome(before, doc) {
        if !changed.contains(&id) {
            changed.push(id);
        }
    }
    if changed.iter().any(|id| doc.layer(*id).is_some_and(crate::hr_vector_layer::is_vector_layer)) {
        // Extrude's sides are shapes: draw them from where the point is now.
        crate::cmd::hr_vector_fx::refresh(doc);
    }
    for id in changed {
        // fork(live-effects): a slow stack is left stale: the background render picks it up (hr_live_async).
        crate::cmd::hr_live_async::quick(doc, id);
    }
}

/// [`follow_params`] on every effect of layer `id`.
fn follow_layer(doc: &mut Document, id: LayerId, d: &Delta, c: [f64; 4], to: [f64; 4]) -> bool {
    let mut changed = false;
    if let Some(sm) = doc.layer_mut(id).and_then(Layer::filter_stack_mut) {
        for f in &mut sm.smart_filters {
            changed |= follow_params(&f.command, &mut f.params, d, c, to);
        }
    }
    changed
}

/// The points of layers this edit put on another artboard, from fractions of the board they left to
/// fractions of the one they joined, so they stay where they are on the image. A layer without a
/// place of its own (an Adjustment Layer, an empty layer) that wasn't dragged there keeps its
/// fractions: the effect sits on the new board as it did on the old. Returns the changed layers.
fn rehome(before: &Document, doc: &mut Document) -> Vec<LayerId> {
    let mut todo = Vec::new();
    for (_, _, l) in doc.walk() {
        let Some(sm) = l.filter_stack().filter(|sm| !sm.smart_filters.is_empty()) else { continue };
        let Some(old) = before.layer(l.id) else { continue };
        if before.artboard_of(l.id) == doc.artboard_of(l.id) {
            continue;
        }
        let placeless = crate::fx_layer_cmds::is_effect(sm) || own_box(doc, l).is_empty();
        if placeless && !params_changed(old, l) {
            continue;
        }
        let (c, to) = (canvas(before, l.id), canvas(doc, l.id));
        if c != to {
            todo.push((l.id, c, to));
        }
    }
    let still = Delta { h: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0], scale: 1.0, turn: 0.0 };
    todo.retain(|(id, c, to)| follow_layer(doc, *id, &still, *c, *to));
    todo.into_iter().map(|(id, ..)| id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flare_moves_scales_and_turns_with_its_layer() {
        let d = Delta { h: [2.0, 0.0, 10.0, 0.0, 2.0, 20.0, 0.0, 0.0, 1.0], scale: 2.0, turn: 30.0 };
        let mut p = json!({"flares": [{"x": 0.5, "y": 0.5, "size": 100.0, "angle": 170.0}], "opticalX": 0.0, "opticalY": 0.0});
        assert!(follow_params("filter.render.hrLensFlare", &mut p, &d, [0.0, 0.0, 100.0, 100.0], [0.0, 0.0, 100.0, 100.0]));
        let f = &p["flares"][0];
        assert!((f["x"].as_f64().unwrap() - 1.1).abs() < 1e-6 && (f["y"].as_f64().unwrap() - 1.2).abs() < 1e-6);
        assert!((f["size"].as_f64().unwrap() - 200.0).abs() < 1e-6);
        assert!((f["angle"].as_f64().unwrap() + 160.0).abs() < 1e-6, "turns past 180 and wraps");
        assert!((p["opticalX"].as_f64().unwrap() - 0.1).abs() < 1e-6);
    }

    /// A Flame or Tree stayed where it was drawn when its layer moved.
    #[test]
    fn a_flame_and_a_tree_move_with_their_layer() {
        for cmd in ["filter.render.flame", "filter.render.tree"] {
            let mut s = crate::Session::new();
            s.execute("file.new", json!({"width": 200, "height": 200, "background": "transparent"})).unwrap();
            s.execute("layer.new.layer", json!({})).unwrap();
            s.execute(cmd, json!({"length": 40, "width": 12, "branchesHeight": 40, "leavesAmount": 20})).unwrap();
            let id = s.active().unwrap().active_layer.unwrap();
            let box_of = |s: &crate::Session| {
                let l = s.active().unwrap().doc.layer(id).unwrap().clone();
                l.surface().map(photocraft_raster::Surface::content_bounds).unwrap()
            };
            let was = box_of(&s);
            assert!(!was.is_empty(), "{cmd} drew");
            s.execute("layer.translate", json!({"dx": 25, "dy": -10})).unwrap();
            let now = box_of(&s);
            // Measured by the top: the tree is as wide as the canvas, which cuts its sides.
            let off = now.y0 - was.y0;
            assert!((-13..=-7).contains(&off), "{cmd}: moved {off} px, not -10 ({was:?} to {now:?})");
        }
    }
}
