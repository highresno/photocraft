//! fork: live Symmetry and Offset Path in Properties and on the canvas (UPSTREAM.md › Live
//! Symmetry and Offset Path). The "Vector Effects" section shows for a Vector layer or a shape
//! in one; every change is one `vector.effects` step. On the canvas the Symmetry axis has a
//! centre handle (drag to move it; it snaps to the canvas middle and the shapes' middle) and a
//! turn handle at the end of the axis (drag to turn it; ⇧ 15° steps, near 0°/90° it snaps).
//! The handles answer the Move, Direct Selection and Path Selection tools.

use std::sync::{Mutex, PoisonError};

use egui::{Color32, Pos2, Stroke};
use photocraft_doc::LayerId;
use photocraft_engine::cmd::hr_vector_fx::{Offset, Symmetry, VectorFx, effects_of};
use serde_json::{Value, json};

use crate::PhotocraftApp;
use crate::canvas::ToolEvent;
use crate::state::Tool;
use crate::widgets;

/// The Vector layer the active layer is or is in, with its effects.
fn current(app: &PhotocraftApp) -> Option<(LayerId, VectorFx)> {
    let st = app.session.active()?;
    let id = st.active_layer?;
    let id = photocraft_engine::cmd::hr_vector_fx::source_of(&st.doc, id).unwrap_or(id);
    let v = photocraft_engine::hr_vector_layer::owner(&st.doc, id)?;
    Some((v, st.doc.layer(v).and_then(effects_of).unwrap_or_default()))
}

fn run(app: &mut PhotocraftApp, v: LayerId, mut p: Value) {
    p["layer"] = json!(v.0);
    if let Err(e) = app.run("vector.effects", p) {
        app.ui.status = e;
        app.ui.status_error = true;
    }
}

/// The Properties section.
pub(crate) fn properties(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let Some((v, fx)) = current(app) else { return };
    if !crate::panels::props_layout::section(ui, "hr-vector-fx", tl!("Vector Effects")) {
        return;
    }
    let mut change: Option<Value> = None;
    // Symmetry.
    match fx.symmetry.clone() {
        None => {
            if widgets::secondary_button(ui, tl!("Add Symmetry"), 0.0).on_hover_text(tl!("Mirror or repeat the shapes in this Vector layer, live")).clicked() {
                change = Some(json!({"symmetry": {}}));
            }
        }
        Some(mut s) => {
            let before = s.clone();
            ui.horizontal(|ui| {
                widgets::checkbox(ui, &mut s.enabled, tl!("Symmetry"));
                let modes = [
                    ("vertical".to_string(), tl!("Vertical")),
                    ("horizontal".to_string(), tl!("Horizontal")),
                    ("both".to_string(), tl!("Both")),
                    ("radial".to_string(), tl!("Radial")),
                ];
                widgets::dropdown(ui, "hr-sym-mode", tl!("Symmetry"), &mut s.mode, &modes, 100.0);
                if widgets::secondary_button(ui, tl!("Remove"), 0.0).clicked() {
                    change = Some(json!({"symmetry": null}));
                }
            });
            if s.mode == "radial" {
                ui.horizontal(|ui| {
                    ui.label(tl!("Copies"));
                    let mut n = s.copies as f32;
                    if widgets::value_field_named(ui, tl!("Copies"), &mut n, 2.0..=32.0, "", 44.0).changed() {
                        s.copies = n.round().clamp(2.0, 32.0) as u32;
                    }
                    widgets::checkbox(ui, &mut s.mirror, tl!("Mirror"));
                });
            }
            ui.horizontal(|ui| {
                ui.label(tl!("Angle"));
                let mut a = s.angle as f32;
                if widgets::value_field_named(ui, tl!("Axis angle"), &mut a, -360.0..=360.0, "°", 56.0).changed() {
                    s.angle = f64::from(a);
                }
                ui.label("X");
                let mut x = s.center[0] as f32;
                if widgets::value_field_named(ui, tl!("Centre X"), &mut x, -100_000.0..=100_000.0, "px", 64.0).changed() {
                    s.center[0] = f64::from(x);
                }
                ui.label("Y");
                let mut y = s.center[1] as f32;
                if widgets::value_field_named(ui, tl!("Centre Y"), &mut y, -100_000.0..=100_000.0, "px", 64.0).changed() {
                    s.center[1] = f64::from(y);
                }
            });
            ui.horizontal(|ui| {
                widgets::checkbox(ui, &mut s.weld, tl!("Weld")).on_hover_text(tl!("Join each shape with its mirror images into one shape"));
                widgets::checkbox(ui, &mut s.clip, tl!("Clip")).on_hover_text(tl!("Cut shapes at the axis, so only one side is mirrored"));
            });
            if s != before && change.is_none() {
                change = Some(json!({"symmetry": s}));
            }
        }
    }
    // Offset Path.
    match fx.offset.clone() {
        None => {
            if change.is_none()
                && widgets::secondary_button(ui, tl!("Add Offset Path"), 0.0)
                    .on_hover_text(tl!("Grow or shrink the shapes in this Vector layer, live"))
                    .clicked()
            {
                change = Some(json!({"offset": {}}));
            }
        }
        Some(mut o) => {
            let before = o.clone();
            ui.horizontal(|ui| {
                widgets::checkbox(ui, &mut o.enabled, tl!("Offset Path"));
                let dirs = [(false, tl!("Outside")), (true, tl!("Inside"))];
                widgets::dropdown(ui, "hr-off-dir", tl!("Direction"), &mut o.inside, &dirs, 84.0);
                if widgets::secondary_button(ui, tl!("Remove"), 0.0).clicked() {
                    change = Some(json!({"offset": null}));
                }
            });
            ui.horizontal(|ui| {
                ui.label(tl!("Distance"));
                let mut d = o.distance as f32;
                if widgets::value_field_named(ui, tl!("Distance"), &mut d, 0.0..=5000.0, "px", 60.0).changed() {
                    o.distance = f64::from(d);
                }
                let joins = [("round".to_string(), tl!("Round")), ("miter".to_string(), tl!("Miter")), ("bevel".to_string(), tl!("Bevel"))];
                widgets::dropdown(ui, "hr-off-join", tl!("Joins"), &mut o.join, &joins, 80.0);
            });
            if o.join == "miter" {
                ui.horizontal(|ui| {
                    ui.label(tl!("Miter Limit"));
                    let mut m = o.miter_limit as f32;
                    if widgets::value_field_named(ui, tl!("Miter Limit"), &mut m, 1.0..=500.0, "", 48.0).changed() {
                        o.miter_limit = f64::from(m);
                    }
                });
            }
            if o != before && change.is_none() {
                change = Some(json!({"offset": o}));
            }
        }
    }
    if (fx.symmetry.is_some() || fx.offset.is_some())
        && change.is_none()
        && widgets::secondary_button(ui, tl!("Expand"), 0.0).on_hover_text(tl!("Turn the result into ordinary shapes")).clicked()
    {
        change = Some(json!({"expand": true}));
    }
    if let Some(p) = change {
        run(app, v, p);
    }
}

/// A drag of the axis: the centre or the turn handle.
#[derive(Clone, Copy)]
enum Grab {
    Centre { at: [f64; 2] },
    Turn { angle: f64 },
}

static GRAB: Mutex<Option<Grab>> = Mutex::new(None);

fn grab() -> std::sync::MutexGuard<'static, Option<Grab>> {
    GRAB.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How far (screen px) the turn handle sits from the centre.
const ARM: f64 = 70.0;

fn zoom(app: &PhotocraftApp) -> f64 {
    f64::from(app.point_zoom().max(0.01))
}

fn shown(app: &PhotocraftApp) -> Option<(LayerId, Symmetry)> {
    if !matches!(app.ui.tool, Tool::Move | Tool::DirectSelection | Tool::PathSelection) {
        return None;
    }
    let (v, fx) = current(app)?;
    Some((v, fx.symmetry.filter(|s| s.enabled)?))
}

fn knob(s: &Symmetry, angle: f64, z: f64) -> [f64; 2] {
    // The axis' own direction: up for Vertical and Radial, right for Horizontal.
    let base = if s.mode == "horizontal" { 0.0 } else { -90.0 };
    let t = (base + angle).to_radians();
    [s.center[0] + ARM / z * t.cos(), s.center[1] + ARM / z * t.sin()]
}

/// Canvas pointer events: true when the axis handles took the event.
pub(crate) fn pointer(app: &mut PhotocraftApp, ev: ToolEvent, mods: egui::Modifiers) -> bool {
    let Some((v, s)) = shown(app) else {
        *grab() = None;
        return false;
    };
    let z = zoom(app);
    let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) * z <= 9.0;
    match ev {
        ToolEvent::Down { x, y, .. } => {
            let p = [x, y];
            if near(p, s.center) {
                *grab() = Some(Grab::Centre { at: s.center });
                return true;
            }
            if near(p, knob(&s, s.angle, z)) {
                *grab() = Some(Grab::Turn { angle: s.angle });
                return true;
            }
            false
        }
        ToolEvent::Move { x, y, .. } => {
            let mut g = grab();
            match g.as_mut() {
                Some(Grab::Centre { at }) => {
                    *at = snap_centre(app, [x, y], z);
                    true
                }
                Some(Grab::Turn { angle }) => {
                    let base = if s.mode == "horizontal" { 0.0 } else { -90.0 };
                    let mut a = (y - s.center[1]).atan2(x - s.center[0]).to_degrees() - base;
                    a = ((a + 180.0).rem_euclid(360.0)) - 180.0;
                    if mods.shift {
                        a = (a / 15.0).round() * 15.0;
                    } else if a.abs() < 3.0 {
                        a = 0.0;
                    }
                    *angle = a;
                    true
                }
                None => false,
            }
        }
        ToolEvent::Up { .. } => {
            let Some(g) = grab().take() else { return false };
            let p = match g {
                Grab::Centre { at } => json!({"symmetry": {"center": at}}),
                Grab::Turn { angle } => json!({"symmetry": {"angle": angle}}),
            };
            run(app, v, p);
            true
        }
    }
}

/// Snaps a dragged centre to the canvas middle or the selection's middle within 8 screen px.
fn snap_centre(app: &PhotocraftApp, p: [f64; 2], z: f64) -> [f64; 2] {
    let Some(st) = app.session.active() else { return p };
    let c = st.doc.bounds();
    let canvas = [f64::from(c.x0 + c.x1) / 2.0, f64::from(c.y0 + c.y1) / 2.0];
    let mut out = p;
    for i in 0..2 {
        if (p[i] - canvas[i]).abs() * z <= 8.0 {
            out[i] = canvas[i];
        }
    }
    out
}

/// The axis, its centre and turn handles, and a mirrored preview of a Pen path being drawn.
pub(crate) fn draw(app: &PhotocraftApp, painter: &egui::Painter, to_scr: &dyn Fn([f64; 2]) -> Pos2, accent: Color32) {
    let Some((_, fx)) = current(app) else { return };
    let Some(mut s) = fx.symmetry.filter(|s| s.enabled) else { return };
    let z = zoom(app);
    if let Some(g) = *grab() {
        match g {
            Grab::Centre { at } => s.center = at,
            Grab::Turn { angle } => s.angle = angle,
        }
    }
    let axis_color = Color32::from_rgb(0, 190, 255);
    let line = |deg: f64| {
        let t = deg.to_radians();
        let d = 100_000.0;
        let a = [s.center[0] - d * t.cos(), s.center[1] - d * t.sin()];
        let b = [s.center[0] + d * t.cos(), s.center[1] + d * t.sin()];
        painter.line_segment([to_scr(a), to_scr(b)], Stroke::new(1.0, axis_color.gamma_multiply(0.8)));
    };
    match s.mode.as_str() {
        "horizontal" => line(s.angle),
        "both" => {
            line(s.angle);
            line(90.0 + s.angle);
        }
        "radial" => {
            let n = s.copies.clamp(2, 32);
            for k in 0..n {
                let t = (s.angle - 90.0 + 360.0 * f64::from(k) / f64::from(n)).to_radians();
                let b = [s.center[0] + 100_000.0 * t.cos(), s.center[1] + 100_000.0 * t.sin()];
                painter.line_segment([to_scr(s.center), to_scr(b)], Stroke::new(1.0, axis_color.gamma_multiply(0.6)));
            }
        }
        _ => line(90.0 + s.angle),
    }
    if matches!(app.ui.tool, Tool::Move | Tool::DirectSelection | Tool::PathSelection) {
        let c = to_scr(s.center);
        painter.circle_filled(c, 5.0, Color32::WHITE);
        painter.circle_stroke(c, 5.0, Stroke::new(1.5, axis_color));
        let k = to_scr(knob(&s, s.angle, z));
        painter.line_segment([c, k], Stroke::new(1.0, axis_color));
        painter.circle_filled(k, 4.0, axis_color);
        painter.circle_stroke(k, 4.0, Stroke::new(1.0, Color32::WHITE));
    }
    // A Pen path being drawn, mirrored, so the symmetry shows while drawing.
    if let Some(pen) = app.ui.pen.as_ref() {
        let pts: Vec<[f64; 2]> = pen.knots.iter().map(|k| k[0]).collect();
        let s2 = s.clone();
        let fx = VectorFx { symmetry: Some(s2), offset: None::<Offset> };
        for m in preview_copies(&fx) {
            let ring: Vec<Pos2> = pts.iter().map(|q| to_scr([m[0] * q[0] + m[2] * q[1] + m[4], m[1] * q[0] + m[3] * q[1] + m[5]])).collect();
            if ring.len() >= 2 {
                painter.add(egui::Shape::line(ring, Stroke::new(1.0, accent.gamma_multiply(0.7))));
            }
        }
    }
}

/// The copies' affines for a preview (the engine's formulas).
fn preview_copies(fx: &VectorFx) -> Vec<[f64; 6]> {
    let Some(s) = fx.symmetry.as_ref() else { return Vec::new() };
    let c = s.center;
    let about = |(a, b, cc, d): (f64, f64, f64, f64)| [a, b, cc, d, c[0] - (a * c[0] + cc * c[1]), c[1] - (b * c[0] + d * c[1])];
    let reflect = |axis: f64| {
        let t = (2.0 * axis).to_radians();
        about((t.cos(), t.sin(), t.sin(), -t.cos()))
    };
    let rotate = |deg: f64| {
        let t = deg.to_radians();
        about((t.cos(), t.sin(), -t.sin(), t.cos()))
    };
    match s.mode.as_str() {
        "horizontal" => vec![reflect(s.angle)],
        "both" => vec![reflect(90.0 + s.angle), reflect(s.angle), rotate(180.0)],
        "radial" => {
            let n = s.copies.clamp(2, 32);
            let span = 360.0 / f64::from(n);
            let mut out: Vec<[f64; 6]> = (1..n).map(|k| rotate(span * f64::from(k))).collect();
            if s.mirror {
                out.extend((0..n).map(|k| reflect(s.angle + 90.0 + span * f64::from(k) / 2.0)));
            }
            out
        }
        _ => vec![reflect(90.0 + s.angle)],
    }
}
