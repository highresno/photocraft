//! fork(pixel-effects): on-image handles of the live Puppet Warp and Perspective Warp effects (Magnus,
//! 2026-12-19; UPSTREAM.md › Puppet and Perspective Warp effects). They show while the effect is
//! selected in Layers (`hr_fx_window::canvas_fields`) and follow the shared point rule
//! (`hr_fx_handles::POINT_REACH`): a press near a point takes it, a press clearly away adds one,
//! Delete or Backspace removes the selected one (never the effect), Alt-click removes one.
//!
//! - Puppet Warp: pins on the layer's mesh. A press on the mesh away from every pin adds a pin
//!   there; drag a pin to bend. The mesh is drawn while Show Mesh is on.
//! - Perspective Warp: planes. Layout (where a newly selected one starts) drags the planes
//!   themselves, draws a new plane where you drag away from them, and joins a corner dropped on
//!   another plane's corner; Warp drags the corners. Delete or Alt-click removes a plane.
//!
//! Handles sit where the effect shows them, at its Intensity: a dragged point is stored so that it
//! lands under the pointer at that Intensity.

use std::sync::Arc;

use egui::Pos2;
use photocraft_algo::perspective::Plane;
use photocraft_algo::puppet::{ITERATIONS, PuppetDensity, PuppetMesh, PuppetMode, PuppetPin, PuppetSolver, build_mesh};
use photocraft_engine::cmd::hr_warp_fx::{self as warp, PERSPECTIVE, PUPPET};
use serde_json::{Map, Value, json};

use super::hr_fx_handles::{self as handles, POINT_REACH};
use crate::canvas::ViewXform;

/// The dragged point between frames: a pin index, or plane * 4 + corner.
const HELD: &str = "__hrWarpHeld";
/// The point last taken (as [`HELD`]), which Delete removes (its plane, for Perspective Warp).
const PICKED: &str = "__hrWarpPicked";
/// Perspective Warp: where a new plane is being drawn from (document pixels).
const DRAWING: &str = "__hrWarpDrawing";
/// Perspective Warp: Layout (true, the default) or Warp (false). A view switch, not a setting.
pub(crate) const LAYOUT: &str = "__hrWarpLayout";
/// The most planes a Perspective Warp keeps (as upstream's command).
const MAX_PLANES: usize = 8;

fn command(f: &Map<String, Value>) -> &str {
    f.get("__command").and_then(Value::as_str).unwrap_or_default()
}

pub(crate) fn owns(f: &Map<String, Value>) -> bool {
    matches!(command(f), PUPPET | PERSPECTIVE)
}

fn k(f: &Map<String, Value>) -> f64 {
    warp::intensity(&Value::Object(f.clone()))
}

fn lerp(a: [f64; 2], b: [f64; 2], t: f64) -> [f64; 2] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

/// Where a point that starts at `src` must be stored so it shows at `at` at intensity `k`.
fn stored_for(src: [f64; 2], at: [f64; 2], k: f64) -> [f64; 2] {
    if k < 0.01 { at } else { [src[0] + (at[0] - src[0]) / k, src[1] + (at[1] - src[1]) / k] }
}

fn held(f: &Map<String, Value>, key: &str) -> Option<usize> {
    f.get(key).and_then(Value::as_u64).map(|i| i as usize)
}

// ---- Puppet Warp ----

fn pins(f: &Map<String, Value>) -> Vec<PuppetPin> {
    f.get("pins").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
}

fn set_pins(f: &mut Map<String, Value>, pins: &[PuppetPin]) {
    f.insert("pins".into(), serde_json::to_value(pins).unwrap_or(Value::Null));
}

/// Where each pin shows (its intensity applied).
fn pin_spots(f: &Map<String, Value>) -> Vec<[f64; 2]> {
    let k = k(f);
    pins(f).iter().map(|p| lerp(p.src, p.dst, k)).collect()
}

/// The layer's mesh, solved for the pins as they show; made by [`prepare`] where the document is
/// at hand, read by the pointer and the drawing.
#[derive(Clone)]
struct Mesh {
    key: String,
    mesh: Arc<PuppetMesh>,
    solver: Option<(String, Arc<PuppetSolver>)>,
    solved: Option<(String, Arc<Vec<[f64; 2]>>)>,
}

fn mesh_id() -> egui::Id {
    egui::Id::unique("hr-warp-puppet-mesh")
}

/// Keeps the selected Puppet Warp's mesh ready (the layer's own pixels, before its effects).
/// Called each frame the image is painted.
pub(crate) fn prepare(app: &crate::PhotocraftApp, ctx: &egui::Context) {
    let Some(f) = super::hr_fx_window::canvas_fields(ctx).filter(|f| command(f) == PUPPET) else { return };
    let Some(st) = app.session.active() else { return };
    let Some(l) = st.active_layer.and_then(|id| st.doc.layer(id)) else { return };
    let Some(surf) = l.source_surface() else { return };
    let b = surf.content_bounds();
    let density = f.get("density").and_then(Value::as_str).and_then(PuppetDensity::parse).unwrap_or(PuppetDensity::Normal);
    let expansion = f.get("expansion").and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(2.0).clamp(-200.0, 200.0);
    let key = format!("{}:{}:{b:?}:{density:?}:{expansion}", st.doc.id.0, l.id.0);
    let mut m = match ctx.data(|d| d.get_temp::<Mesh>(mesh_id())) {
        Some(m) if m.key == key => m,
        _ if b.is_empty() => return,
        _ => Mesh { key, mesh: Arc::new(build_mesh(surf, b, density, expansion)), solver: None, solved: None },
    };
    if m.mesh.tris.is_empty() {
        ctx.data_mut(|d| d.insert_temp(mesh_id(), m));
        return;
    }
    let list = pins(&f);
    let src: Vec<[f64; 2]> = list.iter().map(|p| p.src).collect();
    let fixed: Vec<bool> = list.iter().map(|p| p.rotate.is_some()).collect();
    let skey = format!("{src:?}{fixed:?}");
    if m.solver.as_ref().is_none_or(|(k, _)| *k != skey) {
        m.solver = Some((skey, Arc::new(PuppetSolver::new((*m.mesh).clone(), &src, &fixed))));
        m.solved = None;
    }
    let shown = warp::puppet(&Value::Object(f.clone())).ok();
    let mode = shown.as_ref().map_or(PuppetMode::Normal, |w| w.mode);
    let dst: Vec<[f64; 2]> = shown.as_ref().map(|w| w.pins.iter().map(|p| p.dst).collect()).unwrap_or_default();
    let rot: Vec<Option<f64>> = shown.as_ref().map(|w| w.pins.iter().map(|p| p.rotate).collect()).unwrap_or_default();
    let dkey = format!("{dst:?}{rot:?}{mode:?}");
    if m.solved.as_ref().is_none_or(|(k, _)| *k != dkey)
        && let Some((_, solver)) = &m.solver
    {
        let v = if dst.is_empty() { m.mesh.verts.clone() } else { solver.solve(&dst, &rot, mode, ITERATIONS, None).0 };
        m.solved = Some((dkey, Arc::new(v)));
    }
    ctx.data_mut(|d| d.insert_temp(mesh_id(), m));
}

/// The mesh and its vertices as they show, when [`prepare`] made them.
fn shown_mesh(ctx: &egui::Context) -> Option<(Arc<PuppetMesh>, Arc<Vec<[f64; 2]>>)> {
    let m = ctx.data(|d| d.get_temp::<Mesh>(mesh_id()))?;
    let (_, v) = m.solved?;
    (v.len() == m.mesh.verts.len()).then_some((m.mesh, v))
}

/// The rest position of `p` on the mesh as it shows (where a new pin attaches); `None` off it.
fn rest_of(mesh: &PuppetMesh, shown: &[[f64; 2]], p: [f64; 2]) -> Option<[f64; 2]> {
    for tri in mesh.tris.iter().rev() {
        let [a, b, c] = tri.map(|i| shown.get(i).copied().unwrap_or_default());
        let det = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
        if det.abs() < 1e-12 {
            continue;
        }
        let l1 = ((p[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (p[1] - a[1])) / det;
        let l2 = ((b[0] - a[0]) * (p[1] - a[1]) - (p[0] - a[0]) * (b[1] - a[1])) / det;
        let l0 = 1.0 - l1 - l2;
        if l0 >= 0.0 && l1 >= 0.0 && l2 >= 0.0 {
            let [ra, rb, rc] = tri.map(|i| mesh.verts.get(i).copied().unwrap_or_default());
            return Some([l0 * ra[0] + l1 * rb[0] + l2 * rc[0], l0 * ra[1] + l1 * rb[1] + l2 * rc[1]]);
        }
    }
    None
}

fn on_mesh(ctx: &egui::Context, d: [f64; 2]) -> Option<[f64; 2]> {
    let (mesh, shown) = shown_mesh(ctx)?;
    rest_of(&mesh, &shown, d)
}

// ---- Perspective Warp ----

fn planes(f: &Map<String, Value>) -> Vec<Plane> {
    warp::stored_planes(&Value::Object(f.clone()))
}

fn set_planes(f: &mut Map<String, Value>, planes: &[Plane]) {
    f.insert("planes".into(), serde_json::to_value(planes).unwrap_or(Value::Null));
}

fn layout(f: &Map<String, Value>) -> bool {
    f.get(LAYOUT).and_then(Value::as_bool).unwrap_or(true)
}

/// The same Perspective Warp re-read (a render landing, undo) keeps its Layout or Warp; any other
/// starts in Layout.
pub(crate) fn keep_mode(prev: Option<&Map<String, Value>>, f: &mut Map<String, Value>) {
    if command(f) != PERSPECTIVE {
        return;
    }
    let lay = prev.is_none_or(layout);
    f.insert(LAYOUT.into(), json!(lay));
}

/// Every corner as it shows: the layout's in Layout, else the warped one at the intensity.
fn corners(f: &Map<String, Value>) -> Vec<[f64; 2]> {
    let (k, lay) = (k(f), layout(f));
    planes(f).iter().flat_map(|q| (0..4).map(move |c| if lay { q.src[c] } else { lerp(q.src[c], q.dst[c], k) })).collect()
}

fn same(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6
}

// ---- Shared ----

/// Every point in document pixels, as it shows.
fn spots(f: &Map<String, Value>) -> Vec<[f64; 2]> {
    if command(f) == PUPPET { pin_spots(f) } else { corners(f) }
}

fn nearest(f: &Map<String, Value>, xf: &ViewXform, at: Pos2) -> Option<usize> {
    spots(f)
        .iter()
        .enumerate()
        .map(|(i, p)| (i, handles::screen(xf, *p).distance(at)))
        .filter(|(_, d)| *d <= POINT_REACH)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// Whether a press at screen point `at` does something: on a point, on the Puppet's mesh, or
/// anywhere in Perspective Warp's Layout (a new plane).
pub(crate) fn hits(f: &Map<String, Value>, xf: &ViewXform, at: Pos2, ctx: &egui::Context) -> bool {
    nearest(f, xf, at).is_some() || (command(f) == PUPPET && on_mesh(ctx, xf.to_doc(at)).is_some()) || (command(f) == PERSPECTIVE && layout(f))
}

/// Whether a point (a pin, or a plane's corner) is selected for Delete.
pub(crate) fn point_selected(f: &Map<String, Value>) -> bool {
    owns(f) && held(f, PICKED).is_some_and(|i| i < spots(f).len())
}

/// Removes the selected pin, or the plane of the selected corner. Returns whether one went.
pub(crate) fn delete_selected(f: &mut Map<String, Value>) -> bool {
    if !point_selected(f) {
        return false;
    }
    let Some(i) = held(f, PICKED) else { return false };
    remove(f, i);
    true
}

fn remove(f: &mut Map<String, Value>, i: usize) {
    if command(f) == PUPPET {
        let mut list = pins(f);
        if i < list.len() {
            list.remove(i);
            set_pins(f, &list);
        }
    } else {
        let mut list = planes(f);
        if i / 4 < list.len() {
            list.remove(i / 4);
            set_planes(f, &list);
        }
    }
    f.remove(PICKED);
    f.remove(HELD);
}

/// The pointer on the image (see `hr_fx_handles::canvas_on`).
pub(crate) fn canvas_on(f: &mut Map<String, Value>, ctx: &egui::Context, xf: &ViewXform, over: Pos2, press: Option<Pos2>) -> bool {
    let hovering = nearest(f, xf, over).is_some();
    let (start, down) = ctx.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down()));
    let cursor = if hovering || f.contains_key(HELD) { egui::CursorIcon::Grab } else { egui::CursorIcon::Crosshair };
    ctx.set_cursor_icon(cursor);
    if !down && press.is_none() {
        finish_drawing(f, xf);
        f.remove(HELD);
        return true;
    }
    let Some(at) = press else { return true };
    let d = xf.to_doc(at);
    if start {
        match nearest(f, xf, at) {
            Some(i) if handles::removing(ctx) => remove(f, i),
            Some(i) => {
                f.insert(HELD.into(), json!(i));
                f.insert(PICKED.into(), json!(i));
            }
            None => {
                f.remove(PICKED);
                f.remove(HELD);
                add_at(f, ctx, d);
            }
        }
        ctx.request_repaint();
    }
    let Some(i) = held(f, HELD) else { return true };
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    if command(f) == PUPPET {
        let k = k(f);
        let mut list = pins(f);
        if let Some(p) = list.get_mut(i) {
            p.dst = stored_for(p.src, d, k);
            set_pins(f, &list);
        }
    } else {
        drag_corner(f, xf, i, d);
    }
    ctx.request_repaint();
    true
}

/// A press away from every point: a pin on the mesh, or a new plane in Layout.
fn add_at(f: &mut Map<String, Value>, ctx: &egui::Context, d: [f64; 2]) {
    if command(f) == PUPPET {
        // Without a mesh yet (a layer without its own pixels) the pin starts where it is put.
        let src = match ctx.data(|m| m.get_temp::<Mesh>(mesh_id())) {
            Some(_) => match on_mesh(ctx, d) {
                Some(src) => src,
                None => return,
            },
            None => d,
        };
        let mut list = pins(f);
        list.push(PuppetPin { src, dst: stored_for(src, d, k(f)), rotate: None, depth: 0 });
        set_pins(f, &list);
        let i = list.len() - 1;
        f.insert(HELD.into(), json!(i));
        f.insert(PICKED.into(), json!(i));
    } else if layout(f) {
        let mut list = planes(f);
        if list.len() >= MAX_PLANES {
            return;
        }
        list.push(Plane::identity([d, d, d, d]));
        set_planes(f, &list);
        let i = (list.len() - 1) * 4 + 2;
        f.insert(DRAWING.into(), json!(d));
        f.insert(HELD.into(), json!(i));
        f.insert(PICKED.into(), json!(i));
    }
}

/// Drags corner `i` (plane * 4 + corner) to `d`, with the corners joined to it.
fn drag_corner(f: &mut Map<String, Value>, xf: &ViewXform, i: usize, d: [f64; 2]) {
    let mut list = planes(f);
    let (p, c) = (i / 4, i % 4);
    let Some(q) = list.get(p).cloned() else { return };
    // A new plane being drawn: a rectangle from where the drag began.
    if let Some(a) = f.get(DRAWING).and_then(|v| serde_json::from_value::<[f64; 2]>(v.clone()).ok()) {
        let (x0, x1) = (a[0].min(d[0]), a[0].max(d[0]));
        let (y0, y1) = (a[1].min(d[1]), a[1].max(d[1]));
        if let Some(slot) = list.get_mut(p) {
            *slot = Plane::identity([[x0, y0], [x1, y0], [x1, y1], [x0, y1]]);
        }
        set_planes(f, &list);
        return;
    }
    let from = q.src[c];
    if layout(f) {
        // A corner dropped on another plane's corner joins it.
        let snap = list
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != p)
            .flat_map(|(_, o)| o.src)
            .filter(|s| !same(*s, from))
            .find(|s| handles::screen(xf, *s).distance(handles::screen(xf, d)) <= POINT_REACH * 0.5);
        let to = snap.unwrap_or(d);
        let shift = [to[0] - from[0], to[1] - from[1]];
        for o in &mut list {
            for n in 0..4 {
                if same(o.src[n], from) {
                    o.src[n] = to;
                    o.dst[n] = [o.dst[n][0] + shift[0], o.dst[n][1] + shift[1]];
                }
            }
        }
    } else {
        let to = stored_for(from, d, k(f));
        for o in &mut list {
            for n in 0..4 {
                if same(o.src[n], from) {
                    o.dst[n] = to;
                }
            }
        }
    }
    set_planes(f, &list);
}

/// A new plane too small to work with goes again when the button is let go.
fn finish_drawing(f: &mut Map<String, Value>, xf: &ViewXform) {
    if f.remove(DRAWING).is_none() {
        return;
    }
    let mut list = planes(f);
    if let Some(q) = list.last() {
        let (a, b) = (handles::screen(xf, q.src[0]), handles::screen(xf, q.src[2]));
        if (b.x - a.x).abs() < 8.0 || (b.y - a.y).abs() < 8.0 {
            list.pop();
            set_planes(f, &list);
            f.remove(PICKED);
        }
    }
}

/// Draw the handles over the image.
pub(crate) fn draw(f: &Map<String, Value>, painter: &egui::Painter, xf: &ViewXform) {
    let ctx = painter.ctx().clone();
    let pick = held(f, HELD).or_else(|| held(f, PICKED));
    let (dark, light) = handles::strokes();
    if command(f) == PUPPET {
        if f.get("showMesh").and_then(Value::as_bool).unwrap_or(true)
            && let Some((mesh, shown)) = shown_mesh(&ctx)
        {
            let line = egui::Stroke::new(0.6, crate::hr_tokens::handle::SHADOW);
            let mut seen = std::collections::HashSet::new();
            for tri in &mesh.tris {
                for e in 0..3 {
                    let (i, j) = (tri[e].min(tri[(e + 1) % 3]), tri[e].max(tri[(e + 1) % 3]));
                    if seen.insert((i, j))
                        && let (Some(p), Some(q)) = (shown.get(i), shown.get(j))
                    {
                        painter.line_segment([handles::screen(xf, *p), handles::screen(xf, *q)], line);
                    }
                }
            }
        }
        for (i, p) in pin_spots(f).iter().enumerate() {
            handles::dot(painter, handles::screen(xf, *p), pick == Some(i));
        }
        return;
    }
    let pts = corners(f);
    for quad in pts.chunks(4) {
        let mut line: Vec<Pos2> = quad.iter().map(|p| handles::screen(xf, *p)).collect();
        if let Some(first) = line.first().copied() {
            line.push(first);
        }
        painter.add(egui::Shape::line(line.clone(), dark));
        painter.add(egui::Shape::line(line, light));
    }
    let plane = pick.map(|i| i / 4);
    for (i, p) in pts.iter().enumerate() {
        handles::dot(painter, handles::screen(xf, *p), plane == Some(i / 4));
    }
}

/// Perspective Warp's row in its form: Layout or Warp.
pub(crate) fn mode_row(ui: &mut egui::Ui, f: &mut Map<String, Value>, col: f32) {
    let mut lay = layout(f);
    ui.horizontal(|ui| {
        crate::widgets::column_label(ui, tl!("Mode"), col);
        crate::widgets::hr_segmented::segmented(ui, "hr-warp-mode", tl!("Mode"), &mut lay, &[(true, tl!("Layout")), (false, tl!("Warp"))], None);
    });
    f.insert(LAYOUT.into(), json!(lay));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A point dragged at a lower Intensity is stored so it shows under the pointer.
    #[test]
    fn dragged_points_land_under_the_pointer_at_any_intensity() {
        for k in [1.0, 0.5, 0.2] {
            let to = stored_for([10.0, 10.0], [20.0, 30.0], k);
            let shown = lerp([10.0, 10.0], to, k);
            assert!((shown[0] - 20.0).abs() < 1e-9 && (shown[1] - 30.0).abs() < 1e-9, "{k}: {shown:?}");
        }
    }

    /// Dragging a corner in Warp moves the corners joined to it too.
    #[test]
    fn joined_corners_move_together() {
        let a = Plane::identity([[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]]);
        let b = Plane::identity([[10.0, 0.0], [20.0, 0.0], [20.0, 10.0], [10.0, 10.0]]);
        let mut f = Map::new();
        f.insert("__command".into(), json!(PERSPECTIVE));
        f.insert(LAYOUT.into(), json!(false));
        set_planes(&mut f, &[a, b]);
        let xf = ViewXform { rect: egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(100.0, 100.0)), zoom: 1.0, center: [50.0, 50.0], flip: false, rotation: 0.0, aspect: 1.0 };
        drag_corner(&mut f, &xf, 1, [12.0, -3.0]);
        let q = planes(&f);
        assert_eq!(q[0].dst[1], [12.0, -3.0]);
        assert_eq!(q[1].dst[0], [12.0, -3.0]);
    }

    /// A newly selected Perspective Warp starts in Layout; the same one re-read keeps its mode.
    #[test]
    fn starts_in_layout_and_keeps_the_mode_on_reread() {
        let fresh = || Map::from_iter([("__command".to_string(), json!(PERSPECTIVE))]);
        let mut f = fresh();
        keep_mode(None, &mut f);
        assert!(layout(&f));
        let mut prev = fresh();
        prev.insert(LAYOUT.into(), json!(false));
        let mut f = fresh();
        keep_mode(Some(&prev), &mut f);
        assert!(!layout(&f), "the same effect re-read stays in Warp");
        let mut puppet = Map::from_iter([("__command".to_string(), json!(PUPPET))]);
        keep_mode(None, &mut puppet);
        assert!(!puppet.contains_key(LAYOUT));
    }
}
