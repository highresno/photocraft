//! fork: the Vector Brush tool (UPSTREAM.md › Vector Brush tool). A drag paints a stroke whose
//! width follows the pen's pressure; on release it becomes one filled vector shape
//! (`vector.brush`) in the active Vector layer, or a new one. The options bar sets the brush; while
//! strokes drawn earlier are selected (with the Selection tool, say), changing a value redraws
//! them with it (`vector.brushEdit`).
//!
//! Animation Mode's Frame layers can route their events here with [`pointer_into`], naming the
//! group each stroke goes into.

use std::sync::{Mutex, PoisonError};

use egui::{Color32, Pos2, Stroke};
use photocraft_engine::cmd::hr_vector_brush_cmds::{self as engine, Settings};
use serde_json::{Value, json};

use crate::PhotocraftApp;
use crate::canvas::ToolEvent;

struct State {
    /// The stroke so far: x, y (document px), pressure.
    trail: Option<Vec<[f64; 3]>>,
    /// The stroke this tool just drew (selected afterwards): the options bar doesn't redraw it.
    fresh: Option<u64>,
}

static STATE: Mutex<State> = Mutex::new(State { trail: None, fresh: None });

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn settings(app: &PhotocraftApp) -> Settings {
    let o = &app.ui.tool_options;
    Settings {
        size: f64::from(o.hr_vbrush_size),
        pressure: f64::from(o.hr_vbrush_pressure),
        smooth: f64::from(o.hr_vbrush_smooth),
        taper_start: f64::from(o.hr_vbrush_taper_start),
        taper_end: f64::from(o.hr_vbrush_taper_end),
    }
}

/// Canvas pointer events: a stroke into the active Vector layer (or a new one).
pub(crate) fn pointer(app: &mut PhotocraftApp, ev: ToolEvent) {
    pointer_into(app, ev, None);
}

/// Canvas pointer events, each stroke into group `into` when given (Animation Mode's drawings).
pub(crate) fn pointer_into(app: &mut PhotocraftApp, ev: ToolEvent, into: Option<u64>) {
    match ev {
        ToolEvent::Down { x, y, pressure } => state().trail = Some(vec![[x, y, f64::from(pressure)]]),
        ToolEvent::Move { x, y, pressure } => {
            if let Some(t) = state().trail.as_mut() {
                t.push([x, y, f64::from(pressure)]);
            }
        }
        ToolEvent::Up { x, y } => {
            let Some(mut pts) = state().trail.take() else { return };
            let p = pts.last().map_or(1.0, |q| q[2]);
            pts.push([x, y, p]);
            let st = settings(app);
            let fg = app.session.tools.foreground;
            let params = json!({
                "points": pts.iter().map(|q| json!([q[0], q[1], q[2]])).collect::<Vec<_>>(),
                "size": st.size, "pressure": st.pressure, "smoothness": st.smooth,
                "taperStart": st.taper_start, "taperEnd": st.taper_end,
                "color": fg, "into": into,
            });
            match app.run("vector.brush", params) {
                Ok(v) => state().fresh = v.get("layer").and_then(Value::as_u64),
                Err(e) => {
                    app.ui.status = e;
                    app.ui.status_error = true;
                }
            }
        }
    }
}

/// The stroke being painted, in the foreground colour, and the brush's size at the pointer.
pub(crate) fn draw(app: &PhotocraftApp, painter: &egui::Painter, to_scr: &dyn Fn([f64; 2]) -> Pos2) {
    let z = app.point_zoom().max(0.01);
    let st = settings(app);
    if let Some(h) = app.hover_doc {
        let r = (st.size as f32 / 2.0 * z).max(1.0);
        painter.circle_stroke(to_scr(h), r, Stroke::new(1.0, Color32::from_white_alpha(200)));
        painter.circle_stroke(to_scr(h), r + 1.0, Stroke::new(1.0, Color32::from_black_alpha(120)));
    }
    let Some(trail) = state().trail.clone() else { return };
    let fg = app.session.tools.foreground;
    let to8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let color = Color32::from_rgb(to8(fg[0]), to8(fg[1]), to8(fg[2]));
    let mut along = 0.0;
    let mut prev: Option<(Pos2, f32, [f64; 3])> = None;
    for q in &trail {
        if let Some((_, _, pq)) = prev {
            along += (q[0] - pq[0]).hypot(q[1] - pq[1]);
        }
        let taper = if st.taper_start > 0.0 { (along / st.taper_start).clamp(0.0, 1.0) } else { 1.0 };
        let r = (st.radius(q[2]) * taper * (2.0 - taper)) as f32 * z;
        let c = to_scr([q[0], q[1]]);
        painter.circle_filled(c, r.max(0.5), color);
        if let Some((pc, pr, _)) = prev {
            painter.line_segment([pc, c], Stroke::new((r + pr).max(1.0), color));
        }
        prev = Some((c, r, *q));
    }
}

/// The options bar: the brush, and what it does to selected strokes.
pub(crate) fn options(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let before = settings(app);
    let o = &mut app.ui.tool_options;
    ui.label(tl!("Size"));
    crate::widgets::value_field_named(ui, tl!("Size"), &mut o.hr_vbrush_size, 0.5..=engine::MAX_SIZE as f32, "px", 60.0)
        .on_hover_text(tl!("Width of the stroke at full pressure"));
    ui.label(tl!("Pressure"));
    crate::widgets::value_field_named(ui, tl!("Pressure"), &mut o.hr_vbrush_pressure, 0.0..=100.0, "%", 52.0)
        .on_hover_text(tl!("How much a light touch thins the stroke. 0% always paints at full size."));
    ui.label(tl!("Smoothness"));
    crate::widgets::value_field_named(ui, tl!("Smoothness"), &mut o.hr_vbrush_smooth, 0.0..=100.0, "%", 52.0)
        .on_hover_text(tl!("Low follows your hand closely. High smooths away the wobble."));
    ui.label(tl!("Taper"));
    crate::widgets::value_field_named(ui, tl!("Taper start"), &mut o.hr_vbrush_taper_start, 0.0..=2000.0, "px", 56.0)
        .on_hover_text(tl!("The stroke starts as a point and reaches full width over this length"));
    crate::widgets::value_field_named(ui, tl!("Taper end"), &mut o.hr_vbrush_taper_end, 0.0..=2000.0, "px", 56.0)
        .on_hover_text(tl!("The stroke narrows to a point over this length at its end"));
    let after = settings(app);
    // Strokes the user selected (not just the one this tool drew) take the changed value.
    let strokes: Vec<u64> = engine::selected_strokes(&app.session).iter().map(|l| l.0).collect();
    let fresh = state().fresh;
    let picked = !strokes.is_empty() && !(strokes.len() == 1 && strokes.first().copied() == fresh);
    if picked {
        let mut p = json!({"coalesce": "vector-brush-edit"});
        let pairs = [
            ("size", before.size, after.size),
            ("pressure", before.pressure, after.pressure),
            ("smoothness", before.smooth, after.smooth),
            ("taperStart", before.taper_start, after.taper_start),
            ("taperEnd", before.taper_end, after.taper_end),
        ];
        let mut any = false;
        for (key, a, b) in pairs {
            if (a - b).abs() > 1e-6 {
                p[key] = json!(b);
                any = true;
            }
        }
        if any && let Err(e) = app.run("vector.brushEdit", p) {
            app.ui.status = e;
            app.ui.status_error = true;
        }
        let n = strokes.len();
        let hint = if n == 1 {
            tl!("Changes apply to the selected stroke too.").to_string()
        } else {
            tl!("Changes apply to the {n} selected strokes too.").replace("{n}", &n.to_string())
        };
        ui.label(egui::RichText::new(hint).weak());
    } else {
        ui.label(egui::RichText::new(tl!("Paints with the foreground color. Select strokes to change them later.")).weak());
    }
}
