//! fork(vector-tools): Live Corners on any path, as in Vector / Illustrator (UPSTREAM.md › Live corners on paths).
//!
//! With Direct Selection, every selected corner anchor (not a smooth point, not an open end) shows a
//! round widget just inside the corner. Dragging one rounds all selected corners together with one
//! radius (each capped at what its segments allow), previewed live and committed on release as one
//! `path.roundCorners` (one History step). The arc's new anchors stay selected and remember the
//! sharp path they came from, so the widget can be dragged again (smaller, back to sharp, or larger)
//! for as long as that path is unchanged. The options bar shows the same radius as a field.
//!
//! On a shape layer the corners are kept for good (engine `hr_live_corners`): Direct Selection
//! edits the sharp path, each corner keeps its own radius through later edits, moves and
//! transforms, and the widgets stay at the sharp corners, draggable at any time.

use std::sync::{Mutex, PoisonError};

use egui::{Color32, Modifiers, Pos2, Stroke};
use photocraft_doc::vector::Path;
use photocraft_vector::hr_round;
use serde_json::{Value, json};

use crate::PhotocraftApp;
use crate::canvas::ToolEvent;
use crate::direct_select::{DirectSelection, PathRef};
use crate::state::Tool;

/// A widget sits this many screen points inside a sharp corner.
const INSET: f64 = 14.0;
/// Grab distance in screen points.
const GRAB: f64 = 7.0;

/// Corners rounded here, remembered so they stay editable.
#[derive(Clone, Debug)]
struct Record {
    target: PathRef,
    /// The path before rounding, the corners rounded (its anchor indices) and the radius.
    original: Path,
    corners: Vec<[usize; 2]>,
    radius: f64,
    /// What rounding made, and the arc anchors in it.
    result: Path,
    result_anchors: Vec<[usize; 2]>,
    /// Field edits on the same corners join one History step.
    key: String,
}

/// The corners the widgets act on now.
#[derive(Clone, Debug)]
struct Active {
    target: PathRef,
    /// The sharp path the corners are rounded from.
    base: Path,
    corners: Vec<[usize; 2]>,
    radius: f64,
    /// Rounded before ([`Record`]): `base` is not the current path.
    live: bool,
    /// A shape layer's lasting corners: each corner's radius now (`radius` is unused), and the
    /// other corners' radii, for the preview.
    shape: Option<(Vec<f64>, photocraft_engine::hr_live_corners::Radii)>,
}

impl Active {
    fn corner(&self, i: usize) -> Option<hr_round::Corner> {
        // A shape's other rounded corners share their segments too, so the cap knows them.
        let set: Vec<[usize; 2]> = match &self.shape {
            Some((_, others)) => self.corners.iter().copied().chain(others.iter().filter(|(_, r)| *r > 0.0).map(|(a, _)| *a)).collect(),
            None => self.corners.clone(),
        };
        hr_round::corner(&self.base, *self.corners.get(i)?, &set)
    }
    /// Corner `i`'s radius before any drag.
    fn radius_of(&self, i: usize) -> f64 {
        match &self.shape {
            Some((r, _)) => r.get(i).copied().unwrap_or(0.0),
            None => self.radius,
        }
    }
    /// The outline with every corner at radius `r`.
    fn preview(&self, r: f64) -> Option<Path> {
        match &self.shape {
            Some((_, others)) => {
                let mut radii: Vec<([usize; 2], f64)> = others.iter().filter(|(a, _)| !self.corners.contains(a)).copied().collect();
                radii.extend(self.corners.iter().map(|a| (*a, r)));
                hr_round::round_each(&self.base, &radii).ok().map(|(p, _)| p)
            }
            None => hr_round::round(&self.base, &self.corners, r).ok().map(|(p, _)| p),
        }
    }
    /// Where corner `i`'s widget is for radius `r`.
    fn widget(&self, i: usize, r: f64, zoom: f64) -> Option<[f64; 2]> {
        let c = self.corner(i)?;
        let inset = INSET / zoom;
        let d = (c.radius(r) * c.centre_step()).max(inset);
        Some([c.vertex[0] + c.bisector[0] * d, c.vertex[1] + c.bisector[1] * d])
    }
}

#[derive(Clone, Debug)]
struct Drag {
    active: Active,
    grabbed: usize,
    start: [f64; 2],
    now: f64,
}

#[derive(Default)]
struct State {
    record: Option<Record>,
    drag: Option<Drag>,
}

static STATE: Mutex<State> = Mutex::new(State { record: None, drag: None });

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn zoom(app: &PhotocraftApp) -> f64 {
    f64::from(app.point_zoom().max(0.01))
}

fn shows(app: &PhotocraftApp) -> bool {
    app.ui.tool == Tool::DirectSelection
        && app.ui.pen.is_none()
        && app.ui.transform.is_none()
        && app.ui.view.shows(app.ui.view.show.target_path)
        && app.ui.direct_selection.drag.is_none()
}

/// The selected corners Direct Selection shows widgets for, if any.
fn active(app: &PhotocraftApp) -> Option<Active> {
    if !shows(app) {
        return None;
    }
    let ds = &app.ui.direct_selection;
    let target = ds.target.filter(|t| *t != PathRef::Pen && !ds.anchors.is_empty())?;
    if !crate::direct_select::still_valid(app, ds) || !crate::direct_select::writable(app, &target) {
        return None;
    }
    let path = crate::direct_select::path_of(app, &target)?;
    // A shape layer: its sharp path and lasting radii.
    if let PathRef::Layer(id) = target
        && let Some(l) = app.session.active().and_then(|st| st.doc.layer(photocraft_doc::LayerId(id)))
        && matches!(l.content, photocraft_doc::LayerContent::Shape(_))
    {
        let radii = photocraft_engine::hr_live_corners::source(l).map(|(_, r)| r).unwrap_or_default();
        let corners: Vec<[usize; 2]> = ds.anchors.iter().copied().filter(|k| hr_round::corner(&path, *k, &ds.anchors).is_some()).collect();
        let now = corners.iter().map(|a| radii.iter().find(|(x, _)| x == a).map_or(0.0, |(_, r)| *r)).collect();
        return (!corners.is_empty()).then(|| Active { target, base: path.into_owned(), corners, radius: 0.0, live: false, shape: Some((now, radii)) });
    }
    if let Some(r) = state().record.as_ref()
        && r.target == target
        && r.result == *path
        && ds.anchors.iter().any(|a| r.result_anchors.contains(a))
    {
        return Some(Active { target, base: r.original.clone(), corners: r.corners.clone(), radius: r.radius, live: true, shape: None });
    }
    let corners: Vec<[usize; 2]> = ds.anchors.iter().copied().filter(|k| hr_round::corner(&path, *k, &ds.anchors).is_some()).collect();
    (!corners.is_empty()).then(|| Active { target, base: path.into_owned(), corners, radius: 0.0, live: false, shape: None })
}

fn hit(app: &PhotocraftApp, a: &Active, p: [f64; 2]) -> Option<usize> {
    let z = zoom(app);
    (0..a.corners.len())
        .filter_map(|i| a.widget(i, a.radius_of(i), z).map(|w| (i, (w[0] - p[0]).hypot(w[1] - p[1]))))
        .filter(|(_, d)| *d <= GRAB / z)
        .min_by(|x, y| x.1.total_cmp(&y.1))
        .map(|(i, _)| i)
}

/// Is a widget under document point `p`, or being dragged?
pub(crate) fn hovers(app: &PhotocraftApp, p: [f64; 2]) -> bool {
    let dragging = state().drag.is_some();
    dragging || active(app).is_some_and(|a| hit(app, &a, p).is_some())
}

/// Rounds `a`'s corners with radius `r`: one command, the arc anchors selected after it.
fn commit(app: &mut PhotocraftApp, a: &Active, r: f64, key: Option<String>) -> Result<(), String> {
    let mut params = json!({"anchors": a.corners, "radius": r});
    if a.live {
        params["from"] = photocraft_engine::vector_cmds::path_json(&a.base);
    }
    if let Some(k) = &key {
        params["coalesce"] = json!(k);
    }
    if let (Some(p), Some(t)) = (params.as_object_mut(), a.target.params(app).as_object()) {
        p.extend(t.clone());
    }
    let owner = app.ui.direct_selection.owner.clone();
    let before = std::mem::take(&mut app.ui.direct_selection);
    let out = match app.run("path.roundCorners", params) {
        Ok(v) => v,
        Err(e) => {
            app.ui.direct_selection = before;
            return Err(e);
        }
    };
    let anchors: Vec<[usize; 2]> = serde_json::from_value(out.get("anchors").cloned().unwrap_or(Value::Null)).unwrap_or_default();
    crate::direct_select::keep_after_command(app, DirectSelection { target: Some(a.target), anchors: anchors.clone(), owner, ..Default::default() });
    if a.shape.is_some() {
        // The shape keeps the corners itself.
        return Ok(());
    }
    let result = crate::direct_select::path_of(app, &a.target).map(|p| p.into_owned());
    let mut st = state();
    let key = key.unwrap_or_else(|| format!("hr-live-corners-{}", app.ui.alloc_id()));
    st.record =
        result.map(|result| Record { target: a.target, original: a.base.clone(), corners: a.corners.clone(), radius: r, result, result_anchors: anchors, key });
    Ok(())
}

/// Canvas pointer events for the widgets; false when the event is not theirs.
pub(crate) fn pointer(app: &mut PhotocraftApp, ev: ToolEvent, mods: Modifiers) -> bool {
    match ev {
        ToolEvent::Down { x, y, .. } => {
            if mods.command || mods.shift || mods.alt {
                return false;
            }
            let Some(a) = active(app) else { return false };
            let Some(grabbed) = hit(app, &a, [x, y]) else { return false };
            let now = a.corner(grabbed).map_or(0.0, |c| c.radius(a.radius_of(grabbed)));
            state().drag = Some(Drag { active: a, grabbed, start: [x, y], now });
            true
        }
        ToolEvent::Move { x, y, .. } => {
            let mut st = state();
            let Some(d) = st.drag.as_mut() else { return false };
            let Some(c) = d.active.corner(d.grabbed) else { return true };
            // The radius at the press plus the move along the bisector, at the rate the arc's
            // centre moves: relative, so a click changes nothing.
            let from = c.radius(d.active.radius_of(d.grabbed));
            let along = (x - d.start[0]) * c.bisector[0] + (y - d.start[1]) * c.bisector[1];
            let r = from + along / c.centre_step();
            let most = (0..d.active.corners.len()).filter_map(|i| d.active.corner(i)).map(|c| c.max_radius).fold(0.0, f64::max);
            d.now = if r.is_finite() { r.clamp(0.0, most) } else { from };
            true
        }
        ToolEvent::Up { x, y } => {
            if state().drag.is_none() {
                return false;
            }
            pointer(app, ToolEvent::Move { x, y, pressure: 1.0 }, mods);
            let Some(d) = state().drag.take() else { return true };
            let moved = (x - d.start[0]).hypot(y - d.start[1]) * zoom(app) >= 1.0;
            if moved
                && (d.now - d.active.radius_of(d.grabbed)).abs() > 1e-9
                && let Err(e) = commit(app, &d.active, d.now, None)
            {
                app.ui.status = e;
                app.ui.status_error = true;
            }
            true
        }
    }
}

/// The outline a corner drag makes now, for the canvas to render live (UPSTREAM.md › Shapes
/// follow point edits live).
pub(crate) fn live_preview() -> Option<(PathRef, Path)> {
    let d = state().drag.clone()?;
    Some((d.active.target, d.active.preview(d.now)?))
}

/// The widgets, and while one is dragged the new outline and the radius beside the pointer.
pub(crate) fn draw(app: &PhotocraftApp, painter: &egui::Painter, to_scr: &dyn Fn([f64; 2]) -> Pos2, accent: Color32) {
    let dragging = state().drag.clone();
    let (a, r) = match &dragging {
        Some(d) => (d.active.clone(), Some(d.now)),
        None => match active(app) {
            Some(a) => (a, None),
            None => return,
        },
    };
    if let Some(r) = r {
        // fork(vector-tools): the old outline stays behind (UPSTREAM.md › Shapes follow point edits live).
        if let Some(old) = crate::hr_live_shape::current_outline(app, a.target) {
            crate::hr_live_shape::ghost(painter, &old, to_scr, accent);
        }
        if let Some(p) = a.preview(r) {
            crate::vector_ui::draw_outline(painter, &p, to_scr, accent);
        }
        if let Some(at) = painter.ctx().input(|i| i.pointer.hover_pos()) {
            crate::canvas::draw_value_readout(app, painter.ctx(), "hr-live-corners-readout", at, ["R:"], [crate::widgets::length_text(painter.ctx(), r, 1)]);
        }
    }
    let z = zoom(app);
    for i in 0..a.corners.len() {
        if let Some(w) = a.widget(i, r.unwrap_or_else(|| a.radius_of(i)), z) {
            let p = to_scr(w);
            painter.circle(p, 4.5, Color32::WHITE, Stroke::new(1.5, accent));
            painter.circle_filled(p, 1.8, accent);
        }
    }
}

/// The options bar's Corner radius field, while Direct Selection has corners selected.
pub(crate) fn options_field(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let Some(a) = active(app) else { return };
    crate::widgets::vline(ui, 22.0);
    crate::panels::opt_label(ui, tl!("Corner:"));
    let shown = (0..a.corners.len()).filter_map(|i| a.corner(i).map(|c| c.radius(a.radius_of(i)))).fold(0.0, f64::max);
    let mut v = shown as f32;
    if crate::widgets::length_field(ui, &mut v, 0.0..=10000.0, 62.0).accessible_name(tl!("Corner radius")).changed() {
        let key = state()
            .record
            .as_ref()
            .filter(|_| a.live)
            .map(|r| r.key.clone())
            .or_else(|| a.shape.as_ref().map(|_| format!("hr-live-corners-field-{:?}", a.target)));
        if let Err(e) = commit(app, &a, f64::from(v).max(0.0), key) {
            app.ui.status = e;
            app.ui.status_error = true;
        }
    }
}
