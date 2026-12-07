//! fork: the Illustrator-style vector tools (UPSTREAM.md › Illustrator-style vector tools), each
//! a drag turned into one engine command (one History step):
//!
//! - Vector Pencil (N): `vector.pencil`, a smooth shape from a freehand drag; starting at an end
//!   of the selected open shape continues it, ending near the start closes it. ⌥ closes.
//! - Smooth: `vector.smoothAlong` over the selected shapes.
//! - Knife: `vector.knife` along the drag (⌥ a straight cut).
//! - Vector Eraser (⇧E): `vector.erase` under a round brush.
//! - Rotate (R), Reflect (O), Scale (S), Shear: `vector.transformTool` about a reference point.
//!   A click sets the point (it starts at the middle of the selection); a drag transforms (⇧
//!   45° steps or proportional, ⌥ at release a copy). The options bar types exact values.

use std::sync::{Mutex, PoisonError};

use egui::{Color32, Modifiers, Pos2, Stroke};
use photocraft_doc::LayerContent;
use serde_json::{Value, json};

use crate::PhotocraftApp;
use crate::canvas::ToolEvent;
use crate::state::Tool;

/// The transform tools' reference point, for one selection of one document.
struct Origin {
    key: String,
    at: [f64; 2],
    /// Set by a click (kept until the selection changes), else the middle of the selection.
    set: bool,
}

struct State {
    /// A freehand drag so far (document px).
    trail: Option<Vec<[f64; 2]>>,
    origin: Option<Origin>,
    /// A transform drag: where it began and where the pointer is.
    xf: Option<([f64; 2], [f64; 2])>,
    /// The options bar's values.
    angle: f32,
    axis: f32,
    scale_x: f32,
    scale_y: f32,
    uniform: bool,
    shear: f32,
}

static STATE: Mutex<State> =
    Mutex::new(State { trail: None, origin: None, xf: None, angle: 45.0, axis: 90.0, scale_x: 100.0, scale_y: 100.0, uniform: true, shear: 20.0 });

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether `tool` is one of this module's tools.
pub(crate) fn is_tool(tool: Tool) -> bool {
    matches!(tool, Tool::VectorPencil | Tool::VectorBrush | Tool::Smooth | Tool::Knife | Tool::VectorEraser) || is_transform(tool)
}

fn is_transform(tool: Tool) -> bool {
    matches!(tool, Tool::Rotate | Tool::Reflect | Tool::Scale | Tool::Shear)
}

fn zoom(app: &PhotocraftApp) -> f64 {
    f64::from(app.point_zoom().max(0.01))
}

fn report(app: &mut PhotocraftApp, r: Result<Value, String>) {
    if let Err(e) = r {
        app.ui.status = e;
        app.ui.status_error = true;
    }
}

/// The selected layers, with what is inside a selected group: shape outlines (document px), and
/// the bounds of everything else.
fn selected_outlines(app: &PhotocraftApp) -> Vec<Vec<[f64; 2]>> {
    let Some(st) = app.session.active() else { return Vec::new() };
    let sel = st.selected_layers();
    let canvas = st.doc.bounds();
    let mut out = Vec::new();
    for (_, _, l) in st.doc.walk() {
        let inside = sel.contains(&l.id)
            || st.doc.path_of(l.id).is_some_and(|p| (1..p.len()).any(|n| p.get(..n).and_then(|q| st.doc.layer_at(q)).is_some_and(|a| sel.contains(&a.id))));
        // fork: not a live vector effect's result (UPSTREAM.md › More live vector effects).
        if !inside || l.is_group() || photocraft_engine::cmd::hr_vector_fx::is_generated(l) {
            continue;
        }
        match &l.content {
            LayerContent::Shape(sh) => {
                for pl in photocraft_vector::flatten::flatten_path(&sh.path, 0.5) {
                    let mut ring: Vec<[f64; 2]> = pl.pts.iter().map(|q| [q.0, q.1]).collect();
                    if pl.closed
                        && let Some(f) = ring.first().copied()
                    {
                        ring.push(f);
                    }
                    out.push(ring);
                }
            }
            _ => {
                let r = photocraft_compose::layer_bounds(l, canvas);
                if !r.is_empty() {
                    let (x0, y0, x1, y1) = (f64::from(r.x0), f64::from(r.y0), f64::from(r.x1), f64::from(r.y1));
                    out.push(vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]]);
                }
            }
        }
    }
    out
}

fn selection_key(app: &PhotocraftApp) -> String {
    app.session.active().map(|st| format!("{:?}/{:?}", st.doc.id, st.selected_layers())).unwrap_or_default()
}

/// The reference point for the current selection: a clicked one, else the selection's middle.
fn origin(app: &PhotocraftApp) -> Option<[f64; 2]> {
    let key = selection_key(app);
    if let Some(o) = state().origin.as_ref().filter(|o| o.key == key && o.set) {
        return Some(o.at);
    }
    let pts: Vec<[f64; 2]> = selected_outlines(app).into_iter().flatten().collect();
    if pts.is_empty() {
        return None;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for q in &pts {
        x0 = x0.min(q[0]);
        y0 = y0.min(q[1]);
        x1 = x1.max(q[0]);
        y1 = y1.max(q[1]);
    }
    let at = [(x0 + x1) / 2.0, (y0 + y1) / 2.0];
    state().origin = Some(Origin { key, at, set: false });
    Some(at)
}

fn snap45(a: f64) -> f64 {
    (a / 45.0).round() * 45.0
}

/// The transform a drag from `a` to `b` about `o` makes, as `vector.transformTool` params.
fn drag_params(tool: Tool, o: [f64; 2], a: [f64; 2], b: [f64; 2], shift: bool) -> Value {
    let ang = |q: [f64; 2]| (q[1] - o[1]).atan2(q[0] - o[0]).to_degrees();
    match tool {
        Tool::Rotate => {
            let mut d = ang(b) - ang(a);
            if shift {
                d = snap45(d);
            }
            json!({"kind": "rotate", "origin": o, "angle": d})
        }
        Tool::Reflect => {
            // The drag points along the mirror line.
            let mut axis = -ang(b);
            if shift {
                axis = snap45(axis);
            }
            json!({"kind": "reflect", "origin": o, "axis": -axis})
        }
        Tool::Scale => {
            let f = |i: usize| {
                let d0 = a[i] - o[i];
                if d0.abs() < 1.0 { 1.0 } else { (b[i] - o[i]) / d0 }
            };
            let (mut sx, mut sy) = (f(0), f(1));
            if shift {
                let u = if (sx - 1.0).abs() > (sy - 1.0).abs() { sx } else { sy };
                (sx, sy) = (u, u);
            }
            let clamp = |v: f64| if v.abs() < 0.01 { 0.01_f64.copysign(v) } else { v };
            json!({"kind": "scale", "origin": o, "scaleX": clamp(sx) * 100.0, "scaleY": clamp(sy) * 100.0})
        }
        _ => {
            // Horizontal shear by how far the drag moved sideways for its height above the point.
            let h = a[1] - o[1];
            let k = if h.abs() < 1.0 { 0.0 } else { -(b[0] - a[0]) / h };
            let angle = k.atan().to_degrees().clamp(-85.0, 85.0);
            json!({"kind": "shear", "origin": o, "angle": angle, "axis": 0})
        }
    }
}

/// The affine `vector.transformTool` makes of `p` (same formulas), for the preview.
fn preview_matrix(p: &Value) -> Option<[f64; 6]> {
    let o = p.get("origin")?.as_array()?;
    let o = [o.first()?.as_f64()?, o.get(1)?.as_f64()?];
    let num = |k: &str, d: f64| p.get(k).and_then(Value::as_f64).unwrap_or(d);
    let (a, b, c, d) = match p.get("kind")?.as_str()? {
        "rotate" => {
            let t = num("angle", 0.0).to_radians();
            (t.cos(), t.sin(), -t.sin(), t.cos())
        }
        "reflect" => {
            let t = (2.0 * num("axis", 90.0)).to_radians();
            (t.cos(), t.sin(), t.sin(), -t.cos())
        }
        "scale" => {
            let sx = num("scaleX", 100.0) / 100.0;
            (sx, 0.0, 0.0, num("scaleY", sx * 100.0) / 100.0)
        }
        _ => (1.0, 0.0, num("angle", 0.0).to_radians().tan(), 1.0),
    };
    Some([a, b, c, d, o[0] - (a * o[0] + c * o[1]), o[1] - (b * o[0] + d * o[1])])
}

fn run_transform(app: &mut PhotocraftApp, mut p: Value, copy: bool) {
    p["copy"] = json!(copy);
    let r = app.run("vector.transformTool", p);
    report(app, r);
}

/// Canvas pointer events for the tools.
pub(crate) fn pointer(app: &mut PhotocraftApp, ev: ToolEvent, mods: Modifiers) {
    let tool = app.active_tool();
    if is_transform(tool) {
        return transform_pointer(app, tool, ev, mods);
    }
    if tool == Tool::VectorBrush {
        return super::hr_vector_brush::pointer(app, ev); // UPSTREAM.md › Vector Brush tool
    }
    match ev {
        ToolEvent::Down { x, y, .. } => state().trail = Some(vec![[x, y]]),
        ToolEvent::Move { x, y, .. } => {
            let mut st = state();
            if let Some(t) = st.trail.as_mut() {
                // The Knife with ⌥ cuts straight from where it began.
                if tool == Tool::Knife && mods.alt {
                    t.truncate(1);
                }
                t.push([x, y]);
            }
        }
        ToolEvent::Up { x, y } => {
            let Some(mut pts) = state().trail.take() else { return };
            if tool == Tool::Knife && mods.alt {
                pts.truncate(1);
            }
            pts.push([x, y]);
            let points: Vec<Value> = pts.iter().map(|q| json!(q)).collect();
            let o = &app.ui.tool_options;
            let r = match tool {
                Tool::VectorPencil => {
                    let mut stroke = crate::vector_ui::stroke_param(app);
                    if stroke.is_null() {
                        let fg = app.session.tools.foreground;
                        stroke = json!({"width": 1, "color": fg});
                    }
                    let fill = if o.shape_fill && o.hr_pencil_fill { crate::vector_ui::fill_param(app) } else { Value::Null };
                    let p = json!({"points": points, "fidelity": o.hr_pencil_fidelity, "closeWithin": 15.0 / zoom(app), "close": mods.alt, "fill": fill, "stroke": stroke});
                    app.run("vector.pencil", p)
                }
                Tool::Smooth => {
                    let p = json!({"points": points, "size": f64::from(o.hr_vtool_size) / zoom(app), "strength": o.hr_smooth_strength});
                    app.run("vector.smoothAlong", p)
                }
                Tool::Knife => app.run("vector.knife", json!({"points": points})),
                _ => app.run("vector.erase", json!({"points": points, "size": o.hr_vtool_size})),
            };
            report(app, r);
        }
    }
}

fn transform_pointer(app: &mut PhotocraftApp, tool: Tool, ev: ToolEvent, mods: Modifiers) {
    match ev {
        ToolEvent::Down { x, y, .. } => {
            if app.session.active().is_none_or(|st| st.selected_layers().is_empty()) {
                app.ui.status = tl!("Select what to transform first.").into();
                app.ui.status_error = true;
                return;
            }
            state().xf = Some(([x, y], [x, y]));
        }
        ToolEvent::Move { x, y, .. } => {
            if let Some((_, b)) = state().xf.as_mut() {
                *b = [x, y];
            }
        }
        ToolEvent::Up { x, y } => {
            let Some((a, _)) = state().xf.take() else { return };
            let moved = (x - a[0]).hypot(y - a[1]) * zoom(app);
            if moved < 3.0 {
                // A click: the new reference point.
                state().origin = Some(Origin { key: selection_key(app), at: [x, y], set: true });
                return;
            }
            let Some(o) = origin(app) else { return };
            let p = drag_params(tool, o, a, [x, y], mods.shift);
            run_transform(app, p, mods.alt);
        }
    }
}

/// The tools' marks on the canvas: the drag, the eraser's brush, the reference point and the
/// transform's preview.
pub(crate) fn draw(app: &PhotocraftApp, painter: &egui::Painter, to_scr: &dyn Fn([f64; 2]) -> Pos2, accent: Color32) {
    let tool = app.ui.tool;
    if !is_tool(tool) {
        return;
    }
    if tool == Tool::VectorBrush {
        return super::hr_vector_brush::draw(app, painter, to_scr);
    }
    let z = zoom(app) as f32;
    let alt = painter.ctx().input(|i| i.modifiers.alt);
    let shift = painter.ctx().input(|i| i.modifiers.shift);
    if is_transform(tool) {
        let Some(o) = origin(app) else { return };
        let c = to_scr(o);
        painter.circle_stroke(c, 5.0, Stroke::new(1.5, accent));
        painter.line_segment([c - egui::vec2(9.0, 0.0), c + egui::vec2(9.0, 0.0)], Stroke::new(1.0, accent));
        painter.line_segment([c - egui::vec2(0.0, 9.0), c + egui::vec2(0.0, 9.0)], Stroke::new(1.0, accent));
        let xf = state().xf;
        if let Some((a, b)) = xf
            && (b[0] - a[0]).hypot(b[1] - a[1]) * f64::from(z) >= 3.0
            && let Some(m) = preview_matrix(&drag_params(tool, o, a, b, shift))
        {
            let apply = |q: [f64; 2]| [m[0] * q[0] + m[2] * q[1] + m[4], m[1] * q[0] + m[3] * q[1] + m[5]];
            for ring in selected_outlines(app) {
                let line: Vec<Pos2> = ring.iter().map(|q| to_scr(apply(*q))).collect();
                painter.add(egui::Shape::line(line, Stroke::new(1.0, accent)));
            }
            if tool == Tool::Reflect {
                let d = [b[0] - o[0], b[1] - o[1]];
                painter.line_segment(
                    [to_scr([o[0] - d[0] * 50.0, o[1] - d[1] * 50.0]), to_scr([o[0] + d[0] * 50.0, o[1] + d[1] * 50.0])],
                    Stroke::new(1.0, accent.gamma_multiply(0.6)),
                );
            }
            if alt {
                painter.text(to_scr(b) + egui::vec2(12.0, 12.0), egui::Align2::LEFT_TOP, "+", egui::FontId::proportional(14.0), accent);
            }
        }
        return;
    }
    let trail = state().trail.clone();
    if tool == Tool::VectorEraser {
        let r = app.ui.tool_options.hr_vtool_size * z / 2.0;
        if let Some(h) = app.hover_doc {
            painter.circle_stroke(to_scr(h), r, Stroke::new(1.0, Color32::from_white_alpha(200)));
            painter.circle_stroke(to_scr(h), r + 1.0, Stroke::new(1.0, Color32::from_black_alpha(120)));
        }
        if let Some(t) = &trail {
            let line: Vec<Pos2> = t.iter().map(|q| to_scr(*q)).collect();
            painter.add(egui::Shape::line(line, Stroke::new((2.0 * r).max(1.0), Color32::from_rgba_unmultiplied(230, 70, 70, 70))));
        }
        return;
    }
    if tool == Tool::Smooth
        && let Some(h) = app.hover_doc
    {
        painter.circle_stroke(to_scr(h), app.ui.tool_options.hr_vtool_size / 2.0, Stroke::new(1.0, accent.gamma_multiply(0.6)));
    }
    if let Some(t) = trail {
        let color = if tool == Tool::Knife { Color32::from_rgb(230, 70, 70) } else { accent };
        let mut pts = t;
        if tool == Tool::Knife
            && alt
            && let (Some(first), Some(h)) = (pts.first().copied(), app.hover_doc)
        {
            pts = vec![first, h];
        }
        let line: Vec<Pos2> = pts.iter().map(|q| to_scr(*q)).collect();
        painter.add(egui::Shape::line(line, Stroke::new(1.5, color)));
    }
}

/// The options bar for the tools.
pub(crate) fn options(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let tool = app.ui.tool;
    let o = &mut app.ui.tool_options;
    match tool {
        Tool::VectorBrush => super::hr_vector_brush::options(app, ui),
        Tool::VectorPencil => {
            ui.label(tl!("Fidelity"));
            crate::widgets::value_field_named(ui, tl!("Fidelity"), &mut o.hr_pencil_fidelity, 0.0..=100.0, "", 46.0)
                .on_hover_text(tl!("Low: follows your hand closely. High: smoother curves with fewer points."));
            crate::widgets::checkbox(ui, &mut o.hr_pencil_fill, tl!("Fill new pencil strokes"));
            ui.label(egui::RichText::new(tl!("Start at an end of the selected path to continue it. Alt closes the path.")).weak());
        }
        Tool::Smooth => {
            ui.label(tl!("Strength"));
            crate::widgets::value_field_named(ui, tl!("Strength"), &mut o.hr_smooth_strength, 0.0..=100.0, "%", 52.0);
            ui.label(tl!("Size"));
            crate::widgets::value_field_named(ui, tl!("Size"), &mut o.hr_vtool_size, 2.0..=500.0, "px", 56.0);
        }
        Tool::VectorEraser => {
            ui.label(tl!("Size"));
            crate::widgets::value_field_named(ui, tl!("Size"), &mut o.hr_vtool_size, 1.0..=2000.0, "px", 60.0);
            ui.label(egui::RichText::new(tl!("Works on the selected shapes, or on every shape when none is selected.")).weak());
        }
        Tool::Knife => {
            ui.label(egui::RichText::new(tl!("Drag across filled shapes to cut them apart. Alt cuts in a straight line.")).weak());
        }
        _ if is_transform(tool) => transform_options(app, ui, tool),
        _ => {}
    }
}

fn transform_options(app: &mut PhotocraftApp, ui: &mut egui::Ui, tool: Tool) {
    let mut st = state();
    let params = match tool {
        Tool::Rotate => {
            ui.label(tl!("Angle"));
            crate::widgets::value_field_named(ui, tl!("Angle"), &mut st.angle, -360.0..=360.0, "°", 56.0);
            json!({"kind": "rotate", "angle": st.angle})
        }
        Tool::Reflect => {
            for (label, v) in [(tl!("Vertical"), 90.0), (tl!("Horizontal"), 0.0)] {
                let mut on = (st.axis - v).abs() < 0.01;
                if crate::widgets::toggle(ui, &mut on, label).clicked() {
                    st.axis = v;
                }
            }
            ui.label(tl!("Angle"));
            crate::widgets::value_field_named(ui, tl!("Axis angle"), &mut st.axis, -360.0..=360.0, "°", 56.0);
            json!({"kind": "reflect", "axis": st.axis})
        }
        Tool::Scale => {
            crate::widgets::checkbox(ui, &mut st.uniform, tl!("Uniform"));
            ui.label(if st.uniform { tl!("Scale") } else { tl!("Horizontal") });
            crate::widgets::value_field_named(ui, tl!("Horizontal scale"), &mut st.scale_x, -10_000.0..=10_000.0, "%", 64.0);
            if !st.uniform {
                ui.label(tl!("Vertical"));
                crate::widgets::value_field_named(ui, tl!("Vertical scale"), &mut st.scale_y, -10_000.0..=10_000.0, "%", 64.0);
            }
            let sy = if st.uniform { st.scale_x } else { st.scale_y };
            json!({"kind": "scale", "scaleX": st.scale_x, "scaleY": sy})
        }
        _ => {
            ui.label(tl!("Shear Angle"));
            crate::widgets::value_field_named(ui, tl!("Shear angle"), &mut st.shear, -85.0..=85.0, "°", 56.0);
            for (label, v) in [(tl!("Horizontal"), 0.0), (tl!("Vertical"), 90.0)] {
                let mut on = (st.axis - v).abs() < 0.01;
                if crate::widgets::toggle(ui, &mut on, label).clicked() {
                    st.axis = v;
                }
            }
            json!({"kind": "shear", "angle": st.shear, "axis": st.axis})
        }
    };
    drop(st);
    crate::widgets::vline(ui, 22.0);
    let apply = crate::widgets::secondary_button(ui, tl!("Apply"), 0.0).on_hover_text(tl!("Transform the selection about the reference point"));
    let copy = crate::widgets::secondary_button(ui, tl!("Copy"), 0.0).on_hover_text(tl!("Transform a copy of the selection"));
    if apply.clicked() || copy.clicked() {
        match origin(app) {
            Some(o) => {
                let mut p = params;
                p["origin"] = json!(o);
                run_transform(app, p, copy.clicked());
            }
            None => {
                app.ui.status = tl!("Select what to transform first.").into();
                app.ui.status_error = true;
            }
        }
    }
    ui.label(egui::RichText::new(tl!("Click to set the reference point, drag to transform. Alt copies.")).weak());
}
