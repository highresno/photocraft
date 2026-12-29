//! fork(vector-tools): the Width tool (UPSTREAM.md › Width tool). Drag out from a stroke to make it wider
//! or narrower there; the stroke's edge follows the pointer. ⌥ changes one side only.
//!
//! The width points of the selected shapes show on the path with a handle on each side: drag a
//! handle for the width there, the point itself along the stroke (⌥ makes a copy), ⇧-click to
//! pick several and change them together, Delete to remove them, Esc to drop a drag. The tool
//! options hold the profile and the exact numbers of the picked points.
//!
//! Every change is `shape.edit {"stroke": {"widths": …}}`, so the real stroke changes live and a
//! drag is one History step. A Line tool line becomes a stroke first (`vector.lineToStroke`).

use std::sync::PoisonError;

use egui::{Color32, Modifiers, Pos2, Stroke};
use photocraft_doc::hr_width::{WidthPoint, WidthProfile};
use photocraft_doc::{LayerContent, LayerId, LiveShape, Path, ShapeLayer, ShapeStroke, Subpath};
use photocraft_vector::hr_width::edit::{Grip, Hold, Pick, Shape, moved};
use photocraft_vector::hr_width::{Place, Track};
use serde_json::json;

use crate::PhotocraftApp;
use crate::canvas::ToolEvent;
use crate::state::Tool;

/// Reach of the pointer on screen (points).
const GRAB: f64 = 8.0;
/// A press moves this far (points) before it is a drag.
const START: f64 = 3.0;
struct Drag {
    at: Pick,
    grip: Grip,
    from: [f64; 2],
    started: bool,
    /// The shapes in the drag as they were, with the points that change.
    base: Vec<Shape>,
    picks: Vec<Pick>,
    key: String,
    copy: bool,
}

#[derive(Default)]
pub(crate) struct State {
    drag: Option<Drag>,
    picks: Vec<Pick>,
}

fn state(app: &PhotocraftApp) -> std::sync::MutexGuard<'_, State> {
    app.hr_width.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A stroked shape layer as the tool sees it.
fn shape_of(id: LayerId, sh: &ShapeLayer) -> Option<Shape> {
    if photocraft_engine::cmd::hr_width_cmds::is_plain_line(sh)
        && let Some(LiveShape::Line { from, to, weight }) = &sh.live
    {
        let path = Path::new(vec![Subpath::polyline(&[(from[0], from[1]), (to[0], to[1])])]);
        return Some(Shape { id, path, stroke: ShapeStroke { width: *weight as f32, ..Default::default() }, line: true });
    }
    let stroke = sh.stroke.clone().filter(|s| s.width > 0.0)?;
    Some(Shape { id, path: sh.path.clone(), stroke, line: false })
}

/// The shapes the tool can work on, the selected ones first, each group top first.
fn shapes(app: &PhotocraftApp) -> (Vec<Shape>, Vec<Shape>) {
    let Some(st) = app.session.active() else { return Default::default() };
    let selected: Vec<LayerId> = crate::hr_shape_paint::targets(app).iter().map(|t| t.0).collect();
    let (mut own, mut other) = (Vec::new(), Vec::new());
    for (_, _, l) in st.doc.walk().into_iter().rev() {
        let LayerContent::Shape(sh) = &l.content else { continue };
        if photocraft_engine::cmd::hr_vector_fx::is_generated(l) {
            continue;
        }
        let Some(s) = shape_of(l.id, sh) else { continue };
        if selected.contains(&l.id) {
            own.push(s);
        } else if visible(&st.doc, l.id) && !(st.doc.effective_locks(l.id).all || st.doc.effective_locks(l.id).pixels) {
            other.push(s);
        }
    }
    (own, other)
}

fn visible(doc: &photocraft_doc::Document, id: LayerId) -> bool {
    doc.path_of(id).is_some_and(|p| (1..=p.len()).all(|n| p.get(..n).and_then(|q| doc.layer_at(q)).is_some_and(|l| l.visible)))
}

fn zoom(app: &PhotocraftApp) -> f64 {
    f64::from(app.point_zoom().max(0.01))
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// What is at `p`: a point or handle of a selected shape, else the stroke of any shape.
fn hit(app: &PhotocraftApp, p: [f64; 2]) -> Option<(Shape, Pick, Grip)> {
    let grab = GRAB / zoom(app);
    let (own, other) = shapes(app);
    let mut best: Option<(f64, Shape, Pick, Grip)> = None;
    for s in &own {
        let tracks: Vec<Track> = s.path.subpaths.iter().map(Track::new).collect();
        for (pick, q) in s.points() {
            let Some(at) = tracks.get(pick.sub).and_then(|t| t.place(q.t)) else { continue };
            // The point wins over a handle that lies on it (no width there).
            let mut spots = vec![(Grip::Point, [at.point.0, at.point.1], 0.75)];
            spots.extend(s.handles(&at, (q.left, q.right)).into_iter().map(|(left, h)| (Grip::Side(left), h, 1.0)));
            for (grip, spot, k) in spots {
                let d = dist(spot, p) * k;
                if d <= grab * k && best.as_ref().is_none_or(|b| d < b.0) {
                    best = Some((d, s.clone(), pick, grip));
                }
            }
        }
    }
    if let Some((_, s, pick, grip)) = best {
        return Some((s, pick, grip));
    }
    own.into_iter().chain(other).find_map(|s| {
        let near = s.path.subpaths.iter().enumerate().filter_map(|(i, sp)| Some((i, Track::new(sp).nearest((p[0], p[1]))?)));
        let (sub, at) = near.min_by(|a, b| a.1.distance.total_cmp(&b.1.distance))?;
        let (l, r) = s.profiles().get(sub)?.curve(s.path.subpaths.get(sub)?.closed).at(at.t);
        // Anywhere on the drawn stroke, or close to its path.
        let reach = grab.max(if s.one_sided() { (l + r) * s.half() } else { l.max(r) * s.half() });
        (at.distance <= reach).then(|| {
            let pick = Pick { layer: s.id, sub, t: at.t };
            (s, pick, Grip::New)
        })
    })
}

fn fail(app: &mut PhotocraftApp, e: String) {
    app.ui.status = e;
    app.ui.status_error = true;
}

/// Write `profiles` to the shape `s` (its Line tool line made a stroke first) under step `key`.
fn write(app: &mut PhotocraftApp, s: &Shape, profiles: &[WidthProfile], key: &str) -> Result<(), String> {
    let still_line = s.line
        && app.session.active().and_then(|st| st.doc.layer(s.id)).is_some_and(|l| match &l.content {
            LayerContent::Shape(sh) => photocraft_engine::cmd::hr_width_cmds::is_plain_line(sh),
            _ => false,
        });
    if still_line {
        app.run("vector.lineToStroke", json!({"layer": s.id.0, "coalesce": key}))?;
    }
    let widths: Vec<&Vec<WidthPoint>> = profiles.iter().map(|p| &p.points).collect();
    app.run("shape.edit", json!({"layer": s.id.0, "stroke": {"widths": widths}, "coalesce": key})).map(|_| ())
}

/// Canvas pointer events.
pub(crate) fn pointer(app: &mut PhotocraftApp, ev: ToolEvent, mods: Modifiers) {
    match ev {
        ToolEvent::Down { x, y, .. } => {
            state(app).drag = None;
            let Some((shape, at, grip)) = hit(app, [x, y]) else {
                state(app).picks.clear();
                let text = app.session.active().and_then(|st| st.doc.layer(st.active_layer?)).is_some_and(|l| matches!(l.content, LayerContent::Text(_)));
                if text {
                    fail(app, tl!("Width: convert the text to vector first.").into());
                }
                return;
            };
            if !crate::hr_shape_paint::targets(app).iter().any(|t| t.0 == shape.id)
                && let Err(e) = app.run("layer.select", json!({"layer": shape.id.0}))
            {
                return fail(app, e);
            }
            let mut picks = state(app).picks.clone();
            let known = picks.iter().any(|p| p.is(&at));
            if mods.shift && grip != Grip::New {
                if known {
                    picks.retain(|p| !p.is(&at));
                } else {
                    picks.push(at);
                }
                state(app).picks = picks;
                return;
            }
            if !known {
                picks = vec![at];
            }
            // Points that are gone (undo, another edit) take no part.
            let (own, _) = shapes(app);
            let there: Vec<Pick> = own.iter().flat_map(Shape::points).map(|p| p.0).collect();
            picks.retain(|p| p.is(&at) || there.iter().any(|t| t.is(p)));
            let mut base: Vec<Shape> = own.into_iter().filter(|s| picks.iter().any(|p| p.layer == s.id)).collect();
            if !base.iter().any(|s| s.id == shape.id) {
                base.push(shape);
            }
            let key = format!("hr-width-{}", app.ui.alloc_id());
            let mut st = state(app);
            st.picks = if grip == Grip::New { Vec::new() } else { picks.clone() };
            st.drag = Some(Drag { at, grip, from: [x, y], started: false, base, picks, key, copy: false });
        }
        ToolEvent::Move { x, y, .. } => drag_to(app, [x, y], mods),
        ToolEvent::Up { x, y } => {
            drag_to(app, [x, y], mods);
            state(app).drag = None;
        }
    }
}

fn drag_to(app: &mut PhotocraftApp, to: [f64; 2], mods: Modifiers) {
    let z = zoom(app);
    let Some(mut d) = state(app).drag.take() else { return };
    if !d.started {
        if dist(to, d.from) * z < START {
            state(app).drag = Some(d);
            return;
        }
        d.started = true;
        d.copy = d.grip == Grip::Point && mods.alt;
    }
    if let Some((profiles, picks)) = moved(&d.base, &Hold { at: d.at, grip: d.grip, picks: &d.picks, copy: d.copy }, to, mods.alt) {
        for (s, p) in d.base.iter().zip(&profiles) {
            if let Err(e) = write(app, s, p, &d.key) {
                return fail(app, e);
            }
        }
        state(app).picks = picks;
    }
    state(app).drag = Some(d);
}

/// Delete removes the picked points; Esc drops a drag, else the picks. True when it took the key.
pub(crate) fn keys(app: &mut PhotocraftApp, ctx: &egui::Context, focus: crate::shortcut_dispatch::Focus) -> bool {
    use egui::Key;
    if app.ui.tool != Tool::Width {
        return false;
    }
    let (dragging, picked) = {
        let st = state(app);
        (st.drag.as_ref().map(|d| d.started), !st.picks.is_empty())
    };
    if (dragging.is_some() || picked) && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        state(app).drag = None;
        state(app).picks.clear();
        if dragging == Some(true) {
            let _ = app.run("edit.undo", json!({}));
        }
        return true;
    }
    if picked
        && dragging.is_none()
        && focus != crate::shortcut_dispatch::Focus::DeletingWidget
        && focus != crate::shortcut_dispatch::Focus::Text
        && !picked_points(app).is_empty()
        && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Delete) || i.consume_key(Modifiers::NONE, Key::Backspace))
    {
        remove_picked(app);
        return true;
    }
    false
}

/// The picked points that still exist, with their shapes.
fn picked_points(app: &PhotocraftApp) -> Vec<(Shape, Pick, WidthPoint)> {
    let picks = state(app).picks.clone();
    if picks.is_empty() {
        return Vec::new();
    }
    let (own, _) = shapes(app);
    picks.iter().filter_map(|p| own.iter().find_map(|s| s.points().into_iter().find(|(q, _)| q.is(p)).map(|(q, w)| (s.clone(), q, w)))).collect()
}

/// Change the picked points (`None` removes one), one History step `key`.
fn edit_picked(app: &mut PhotocraftApp, key: &str, f: impl Fn(&Shape, WidthPoint) -> Option<WidthPoint>) {
    let list = picked_points(app);
    let mut done: Vec<LayerId> = Vec::new();
    let mut picks = Vec::new();
    for (s, ..) in &list {
        if done.contains(&s.id) {
            continue;
        }
        done.push(s.id);
        let mut profiles = s.profiles();
        for (_, pick, q) in list.iter().filter(|(o, ..)| o.id == s.id) {
            let Some(p) = profiles.get_mut(pick.sub) else { continue };
            p.points.retain(|w| (w.t - pick.t).abs() >= 1e-6);
            if let Some(n) = f(s, *q) {
                p.points.retain(|w| (w.t - n.t).abs() >= 1e-6);
                p.points.push(n);
                p.sort();
                picks.push(Pick { t: n.t, ..*pick });
            }
            // Only the hidden helper is left: an even stroke again.
            if p.points.iter().all(|w| w.auto) {
                p.points.clear();
            }
        }
        if let Err(e) = write(app, s, &profiles, key) {
            return fail(app, e);
        }
    }
    state(app).picks = picks;
}

fn remove_picked(app: &mut PhotocraftApp) {
    let key = format!("hr-width-{}", app.ui.alloc_id());
    edit_picked(app, &key, |_, _| None);
}

/// The width at a point as text: one number, or both sides when they differ.
fn width_text(ctx: &egui::Context, s: &Shape, (l, r): (f64, f64)) -> String {
    // fork(guides-fields-text): in the file's px/mm.
    let text = |v: f64| crate::widgets::length_text(ctx, v, 1);
    if s.one_sided() || (l - r).abs() * s.half() < 0.05 {
        text((l + r) * s.half())
    } else {
        format!("{} | {}", text(l * s.half()), text(r * s.half()))
    }
}

/// The width points of the selected shapes, and what a press at the pointer would take.
pub(crate) fn draw(app: &PhotocraftApp, painter: &egui::Painter, to_scr: &dyn Fn([f64; 2]) -> Pos2, accent: Color32) {
    if app.ui.tool != Tool::Width {
        return;
    }
    let picks = state(app).picks.clone();
    let dragging = state(app).drag.as_ref().filter(|d| d.started).map(|d| d.key.clone()).is_some();
    let halo = Stroke::new(3.0, Color32::from_black_alpha(90));
    let line = |a: Pos2, b: Pos2| {
        painter.line_segment([a, b], halo);
        painter.line_segment([a, b], Stroke::new(1.0, accent));
    };
    let dot = |c: Pos2, r: f32, full: bool| {
        painter.circle(c, r, if full { accent } else { Color32::WHITE }, Stroke::new(1.25, accent));
    };
    let outline = |s: &Shape| {
        for sp in &s.path.subpaths {
            let pts: Vec<Pos2> = Track::new(sp).points().iter().map(|p| to_scr([p.0, p.1])).collect();
            painter.add(egui::Shape::line(pts, Stroke::new(1.0, accent)));
        }
    };
    let point = |s: &Shape, at: &Place, w: (f64, f64), full: bool| {
        let c = to_scr([at.point.0, at.point.1]);
        let ends: Vec<Pos2> = s.handles(at, w).into_iter().map(|h| to_scr(h.1)).collect();
        for e in &ends {
            line(c, *e);
        }
        for e in &ends {
            dot(*e, 3.0, full);
        }
        dot(c, 4.0, full);
    };
    let (own, _) = shapes(app);
    for s in &own {
        outline(s);
        let tracks: Vec<Track> = s.path.subpaths.iter().map(Track::new).collect();
        for (pick, q) in s.points() {
            if let Some(at) = tracks.get(pick.sub).and_then(|t| t.place(q.t)) {
                point(s, &at, (q.left, q.right), picks.iter().any(|p| p.is(&pick)));
            }
        }
    }
    let Some(p) = app.hover_doc else { return };
    let shown: Option<(Shape, Pick)> = if dragging {
        // The point under the drag: the picked one nearest to the pointer.
        let near = |q: &Pick| {
            own.iter()
                .find(|s| s.id == q.layer)
                .and_then(|s| Track::new(s.path.subpaths.get(q.sub)?).place(q.t))
                .map_or(f64::MAX, |a| dist([a.point.0, a.point.1], p))
        };
        picks.iter().min_by(|a, b| near(a).total_cmp(&near(b))).and_then(|q| Some((own.iter().find(|s| s.id == q.layer)?.clone(), *q)))
    } else {
        hit(app, p).map(|(s, pick, grip)| {
            if grip == Grip::New {
                if !own.iter().any(|o| o.id == s.id) {
                    outline(&s);
                }
                if let Some(at) = s.path.subpaths.get(pick.sub).and_then(|sp| Track::new(sp).place(pick.t)) {
                    let c = to_scr([at.point.0, at.point.1]);
                    painter.circle(c, 4.0, Color32::from_white_alpha(120), Stroke::new(1.25, accent));
                }
            }
            (s, pick)
        })
    };
    if let Some((s, pick)) = shown
        && let Some(sp) = s.path.subpaths.get(pick.sub)
        && let Some(profile) = s.profiles().get(pick.sub)
    {
        let w = width_text(painter.ctx(), &s, profile.curve(sp.closed).at(pick.t));
        crate::canvas::draw_value_readout(app, painter.ctx(), "hr-width-readout", to_scr(p), ["Width:"], [w]);
    }
}

/// The tool options: the profile, then the picked points' exact numbers.
pub(crate) fn options(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    ui.label(tl!("Profile"));
    crate::panels::hr_width_profiles::menu(app, ui, "hr-width-tool-profile", 120.0);
    crate::widgets::vline(ui, 22.0);
    let list = picked_points(app);
    let first = list.first().cloned();
    ui.add_enabled_ui(first.is_some(), |ui| {
        let (l, r, t, one_sided) = first.as_ref().map_or((0.0, 0.0, 0.0, false), |(s, _, q)| (q.left * s.half(), q.right * s.half(), q.t, s.one_sided()));
        let mut set: Option<(&str, f64)> = None;
        let mut field = |ui: &mut egui::Ui, label: &'static str, name: &'static str, value: f64, max: f32, suffix: &str| {
            ui.label(tl!(label));
            let mut v = value as f32;
            let resp = if suffix == "px" {
                crate::widgets::length_field_named(ui, tl!(name), &mut v, 0.0..=max, 60.0) // the file's px/mm
            } else {
                crate::widgets::value_field_named(ui, tl!(name), &mut v, 0.0..=max, suffix, 60.0)
            };
            if resp.drag_started() || resp.gained_focus() {
                let id = egui::Id::unique("hr-width-options-step");
                ui.data_mut(|d| *d.get_temp_mut_or_default::<u64>(id) += 1);
            }
            if resp.changed() {
                set = Some((label, f64::from(v)));
            }
        };
        field(ui, "Width", "Point width", l + r, 10_000.0, "px");
        if !one_sided {
            field(ui, "Left", "Left side", l, 10_000.0, "px");
            field(ui, "Right", "Right side", r, 10_000.0, "px");
        }
        if list.len() <= 1 {
            field(ui, "Position", "Position", t * 100.0, 100.0, "%");
        }
        let step = ui.data(|d| d.get_temp::<u64>(egui::Id::unique("hr-width-options-step"))).unwrap_or(0);
        if let Some((what, v)) = set {
            edit_picked(app, &format!("hr-width-options-{what}-{step}"), |s, q| {
                let f = v / s.half().max(1e-6);
                let sum = q.left + q.right;
                Some(match what {
                    "Width" if sum > 1e-9 => WidthPoint { left: q.left * f / sum, right: q.right * f / sum, ..q },
                    "Width" => WidthPoint { left: f / 2.0, right: f / 2.0, ..q },
                    "Left" => WidthPoint { left: f, ..q },
                    "Right" => WidthPoint { right: f, ..q },
                    _ => WidthPoint { t: (v / 100.0).clamp(0.0, 1.0), ..q },
                })
            });
        }
        if crate::icons::button(ui, "trash", 24.0, false, tl!("Delete Width Point")).clicked() {
            remove_picked(app);
        }
    });
}
