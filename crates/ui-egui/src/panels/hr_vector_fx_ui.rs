//! fork: live Symmetry and Offset Path as entries of a Vector layer's Effects list (UPSTREAM.md ›
//! Live Symmetry and Offset Path). Clicking one in Layers shows its settings in Properties
//! ([`stage_page`], called by `hr_fx_props::show_filter`), double-click opens them in the
//! settings window, and every change is one History step (`layer.smartFilter.setParams`). On the
//! canvas a Symmetry axis has a centre handle (drag to move it; it snaps to the canvas middle) and
//! a turn handle at the end of the axis (drag to turn it; ⇧ 15° steps, near 0° it snaps). The
//! handles show while the Symmetry's settings are open, or with the Move, Direct Selection and
//! Path Selection tools. The Effects menu's Vector Effects tab adds them (`menus/hr_effects_tabs.rs`).

use std::sync::{Mutex, PoisonError};

use egui::{Color32, Pos2, RichText, Stroke, vec2};
use photocraft_doc::{LayerId, SmartFilter};
use photocraft_engine::cmd::hr_vector_fx::{OFFSET, Offset, Op, SYMMETRY, Symmetry, op_of, symmetry_stages};
use serde_json::{Value, json};

use crate::PhotocraftApp;
use crate::canvas::ToolEvent;
use crate::state::Tool;
use crate::theme::Tokens;
use crate::widgets;

/// The vector effects offered in the menus: (command, label, icon).
pub(crate) const VECTOR_EFFECTS: &[(&str, &str, &str)] = &[(SYMMETRY, "Symmetry", "symmetry-vertical"), (OFFSET, "Offset Path", "path-op-outline")];

/// The icon of vector effect stage `command`.
pub(crate) fn icon(command: &str) -> &'static str {
    VECTOR_EFFECTS.iter().chain(crate::panels::hr_vector_fx_more_ui::EFFECTS).find(|(c, _, _)| *c == command).map_or("vector-shape", |(_, _, i)| i)
}

/// The Vector layer the active layer is or is in.
fn vector_layer(app: &PhotocraftApp) -> Option<LayerId> {
    let st = app.session.active()?;
    let id = st.active_layer?;
    let id = photocraft_engine::cmd::hr_vector_fx::source_of(&st.doc, id).unwrap_or(id);
    photocraft_engine::hr_vector_layer::owner(&st.doc, id)
}

fn report(app: &mut PhotocraftApp, r: Result<Value, String>) {
    if let Err(e) = r {
        app.ui.status = e;
        app.ui.status_error = true;
    }
}

/// Add vector effect `command` to the Vector layer `layer` is or is in (the active layer when
/// `None`) and show its settings in Properties.
pub(crate) fn add(app: &mut PhotocraftApp, ctx: &egui::Context, layer: Option<LayerId>, command: &str) {
    let mut p = json!({});
    if let Some(l) = layer {
        p["layer"] = json!(l.0);
    }
    match app.run(command, p) {
        Ok(r) => {
            if let (Some(l), Some(i)) = (r.get("layer").and_then(Value::as_u64), r.get("index").and_then(Value::as_u64)) {
                crate::panels::hr_fx_props::reveal_filter(app, ctx, LayerId(l), i as usize);
            }
        }
        Err(e) => {
            app.ui.status = e;
            app.ui.status_error = true;
        }
    }
}

/// Whether `layer` (or the active layer when `None`) is or is in a Vector layer.
pub(crate) fn applies(app: &PhotocraftApp, layer: Option<LayerId>) -> bool {
    let Some(st) = app.session.active() else { return false };
    let Some(id) = layer.or(st.active_layer) else { return false };
    let id = photocraft_engine::cmd::hr_vector_fx::source_of(&st.doc, id).unwrap_or(id);
    photocraft_engine::hr_vector_layer::owner(&st.doc, id).is_some()
}

/// Edit-step bookkeeping for [`stage_page`]: a change after the pointer was released starts a
/// new History step.
#[derive(Clone, Copy, Default)]
struct Steps {
    step: u64,
    fresh: bool,
}

fn steps_id() -> egui::Id {
    egui::Id::unique("hr-vector-fx-steps")
}

/// Vector effect stage `index` of `layer` in Properties (and the settings window): header with
/// show/hide, duplicate and delete, then its settings and Apply. False when `filter` is not one.
pub(crate) fn stage_page(app: &mut PhotocraftApp, ui: &mut egui::Ui, layer: u64, index: usize, filter: &SmartFilter) -> bool {
    let Some(op) = op_of(filter) else { return false };
    let ctx = ui.ctx().clone();
    let t = Tokens::get(&ctx);
    let label = crate::smart_ui::filter_label(filter);
    let mut action: Option<&str> = None;
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), egui::Sense::hover());
        crate::icons::paint(ui, r, icon(&filter.command), 14.0, t.icon);
        ui.label(RichText::new(&label).strong().color(t.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if crate::icons::button(ui, "trash", 24.0, false, tl!("Delete effect")).clicked() {
                action = Some("delete");
            }
            if crate::icons::button(ui, "copy", 24.0, false, tl!("Duplicate effect")).clicked() {
                action = Some("duplicate");
            }
            let eye = if filter.visible { "eye" } else { "eye-off" };
            if crate::icons::button(ui, eye, 24.0, false, tl!("Show or hide this effect")).clicked() {
                action = Some("visible");
            }
        });
    });
    ui.add_space(4.0);
    widgets::hairline(ui);
    ui.add_space(6.0);
    if let Some(what) = action {
        let r = match what {
            "visible" => app.run("layer.smartFilter.setVisible", json!({"layer": layer, "index": index})),
            "duplicate" => {
                let r = app.run("layer.liveEffects.duplicate", json!({"layer": layer, "index": index}));
                if r.is_ok() {
                    crate::panels::hr_fx_props::reveal_filter(app, &ctx, LayerId(layer), index + 1);
                }
                r
            }
            _ => {
                let r = app.run("layer.smartFilter.delete", json!({"layer": layer, "index": index}));
                crate::panels::hr_fx_props::clear(&ctx);
                r
            }
        };
        report(app, r);
        return true;
    }
    let before = serde_json::to_value(
        match &op {
            Op::Symmetry(s) => serde_json::to_value(s),
            Op::Offset(o) => serde_json::to_value(o),
            Op::More(fx) => Ok(fx.to_value()),
        }
        .unwrap_or(Value::Null),
    )
    .unwrap_or(Value::Null);
    let after = match op {
        Op::Symmetry(mut s) => {
            symmetry_form(ui, &mut s);
            serde_json::to_value(s).unwrap_or(Value::Null)
        }
        Op::Offset(mut o) => {
            offset_form(ui, &mut o);
            serde_json::to_value(o).unwrap_or(Value::Null)
        }
        Op::More(fx) => {
            let mut v = fx.to_value();
            let stage = filter.params.get(photocraft_engine::fx_layer_cmds::STAGE_ID).and_then(Value::as_u64);
            crate::panels::hr_vector_fx_more_ui::form(app, ui, layer, stage, &filter.command, &mut v);
            v
        }
    };
    ui.add_space(6.0);
    // fork: Apply bakes this effect (and the shown vector effects below it) into the shapes, like
    // applying a modifier; until then the drawn shapes stay as drawn (UPSTREAM.md › More live
    // vector effects).
    let expand = widgets::secondary_button(ui, tl!("Apply"), 0.0)
        .on_hover_text(tl!("Make this effect permanent: your shapes become its result. Vector effects below it are applied too; the ones above stay live."))
        .clicked();
    let mut steps = ctx.data(|d| d.get_temp::<Steps>(steps_id())).unwrap_or(Steps { step: 0, fresh: true });
    if after != before {
        if steps.fresh {
            steps.step = steps.step.wrapping_add(1);
            steps.fresh = false;
        }
        let key = format!("hr-vector-fx:{layer}:{index}:{}", steps.step);
        let r = app.run("layer.smartFilter.setParams", json!({"layer": layer, "index": index, "params": after, "coalesce": key}));
        report(app, r);
    }
    if !ctx.input(|i| i.pointer.any_down()) {
        steps.fresh = true;
    }
    ctx.data_mut(|d| d.insert_temp(steps_id(), steps));
    if expand {
        crate::panels::hr_fx_props::clear(&ctx);
        let r = app.run("vector.effects", json!({"layer": layer, "apply": index}));
        report(app, r);
    }
    true
}

fn symmetry_form(ui: &mut egui::Ui, s: &mut Symmetry) {
    ui.horizontal(|ui| {
        ui.label(tl!("Mode"));
        let modes = [
            ("vertical".to_string(), tl!("Vertical")),
            ("horizontal".to_string(), tl!("Horizontal")),
            ("both".to_string(), tl!("Both")),
            ("radial".to_string(), tl!("Radial")),
        ];
        widgets::dropdown(ui, "hr-sym-mode", tl!("Symmetry"), &mut s.mode, &modes, 110.0);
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
    });
    ui.horizontal(|ui| {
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
    ui.add_space(2.0);
    let t = Tokens::get(ui.ctx());
    ui.add(egui::Label::new(RichText::new(tl!("Drag the axis handles on the image to move or turn it.")).color(t.text_dim).size(11.5)).wrap());
}

fn offset_form(ui: &mut egui::Ui, o: &mut Offset) {
    ui.horizontal(|ui| {
        ui.label(tl!("Direction"));
        let dirs = [(false, tl!("Outside")), (true, tl!("Inside"))];
        widgets::dropdown(ui, "hr-off-dir", tl!("Direction"), &mut o.inside, &dirs, 90.0);
    });
    ui.horizontal(|ui| {
        ui.label(tl!("Distance"));
        let mut d = o.distance as f32;
        if widgets::value_field_named(ui, tl!("Distance"), &mut d, 0.0..=5000.0, "px", 60.0).changed() {
            o.distance = f64::from(d);
        }
    });
    ui.horizontal(|ui| {
        ui.label(tl!("Joins"));
        let joins = [("round".to_string(), tl!("Round")), ("miter".to_string(), tl!("Miter")), ("bevel".to_string(), tl!("Bevel"))];
        widgets::dropdown(ui, "hr-off-join", tl!("Joins"), &mut o.join, &joins, 90.0);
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
}

// ---- The Symmetry axis on the canvas ----

/// A drag of the axis: the centre or the turn handle.
#[derive(Clone, Copy)]
enum Grab {
    /// `off`: from the pointer to the centre when it was grabbed, so the centre doesn't jump.
    Centre { at: [f64; 2], off: [f64; 2] },
    Turn { angle: f64 },
}

static GRAB: Mutex<Option<Grab>> = Mutex::new(None);
/// fork: counts axis drags, so each drag is one History step while the shapes follow it live
/// (UPSTREAM.md › Vector Effects test notes).
static DRAG_NO: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The Symmetry whose axis the canvas shows: (Vector layer, stage index, settings), set each
/// frame by [`draw`] for [`pointer`].
static SHOWN: Mutex<Option<(LayerId, usize, Symmetry)>> = Mutex::new(None);

fn grab() -> std::sync::MutexGuard<'static, Option<Grab>> {
    GRAB.lock().unwrap_or_else(PoisonError::into_inner)
}

fn shown_now() -> std::sync::MutexGuard<'static, Option<(LayerId, usize, Symmetry)>> {
    SHOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How far (screen px) the turn handle sits from the centre.
const ARM: f64 = 70.0;

fn zoom(app: &PhotocraftApp) -> f64 {
    f64::from(app.point_zoom().max(0.01))
}

fn handle_tool(app: &PhotocraftApp) -> bool {
    matches!(app.ui.tool, Tool::Move | Tool::DirectSelection | Tool::PathSelection)
}

/// The Symmetry to show: the one whose settings are open (Properties or the settings window),
/// else, with a handle tool, the first shown one of the active Vector layer.
fn pick(app: &PhotocraftApp, ctx: &egui::Context) -> Option<(LayerId, usize, Symmetry, bool)> {
    let st = app.session.active()?;
    if let Some((layer, index)) = crate::panels::hr_fx_props::selected_filter(ctx)
        && st.active_layer.map(|l| l.0) == Some(layer)
        && let Some(l) = st.doc.layer(LayerId(layer))
        && let Some((i, on, s)) = symmetry_stages(l).into_iter().find(|(i, _, _)| *i == index)
        && on
    {
        return Some((LayerId(layer), i, s, true));
    }
    if !handle_tool(app) {
        return None;
    }
    let v = vector_layer(app)?;
    let l = st.doc.layer(v)?;
    let (i, _, s) = symmetry_stages(l).into_iter().find(|(_, on, _)| *on)?;
    Some((v, i, s, false))
}

fn knob(s: &Symmetry, angle: f64, z: f64) -> [f64; 2] {
    // The axis' own direction: up for Vertical and Radial, right for Horizontal.
    let base = if s.mode == "horizontal" { 0.0 } else { -90.0 };
    let t = (base + angle).to_radians();
    [s.center[0] + ARM / z * t.cos(), s.center[1] + ARM / z * t.sin()]
}

/// Canvas pointer events: true when the axis handles took the event.
pub(crate) fn pointer(app: &mut PhotocraftApp, ev: ToolEvent, mods: egui::Modifiers) -> bool {
    if crate::panels::hr_vector_fx_more_ui::pointer(app, ev, mods) {
        return true;
    }
    let Some((v, index, s)) = shown_now().clone() else {
        *grab() = None;
        return false;
    };
    let z = zoom(app);
    let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) * z <= 9.0;
    match ev {
        ToolEvent::Down { x, y, .. } => {
            let p = [x, y];
            if near(p, s.center) {
                DRAG_NO.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                *grab() = Some(Grab::Centre { at: s.center, off: [s.center[0] - x, s.center[1] - y] });
                return true;
            }
            if near(p, knob(&s, s.angle, z)) {
                DRAG_NO.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                *grab() = Some(Grab::Turn { angle: s.angle });
                return true;
            }
            false
        }
        ToolEvent::Move { x, y, .. } => {
            let mut g = grab();
            let params = match g.as_mut() {
                Some(Grab::Centre { at, off }) => {
                    *at = snap_centre(app, [x + off[0], y + off[1]], z);
                    json!({"center": *at})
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
                    json!({"angle": a})
                }
                None => return false,
            };
            drop(g);
            // fork: the shapes follow the axis while it is dragged (one History step per drag),
            // instead of jumping when the mouse is let go (UPSTREAM.md › Vector Effects test notes).
            let key = format!("hr-sym-axis:{}:{index}:{}", v.0, DRAG_NO.load(std::sync::atomic::Ordering::Relaxed));
            let r = app.run("layer.smartFilter.setParams", json!({"layer": v.0, "index": index, "params": params, "coalesce": key}));
            report(app, r);
            true
        }
        ToolEvent::Up { .. } => {
            let Some(g) = grab().take() else { return false };
            let params = match g {
                Grab::Centre { at, .. } => json!({"center": at}),
                Grab::Turn { angle } => json!({"angle": angle}),
            };
            let key = format!("hr-sym-axis:{}:{index}:{}", v.0, DRAG_NO.load(std::sync::atomic::Ordering::Relaxed));
            let r = app.run("layer.smartFilter.setParams", json!({"layer": v.0, "index": index, "params": params, "coalesce": key}));
            report(app, r);
            true
        }
    }
}

/// Snaps a dragged centre to the canvas middle within 8 screen px.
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
    crate::panels::hr_vector_fx_more_ui::draw(app, painter, to_scr);
    let picked = pick(app, painter.ctx());
    *shown_now() = picked.as_ref().map(|(v, i, s, _)| (*v, *i, s.clone()));
    let Some((_, _, mut s, _)) = picked else { return };
    let z = zoom(app);
    if let Some(g) = *grab() {
        match g {
            Grab::Centre { at, .. } => s.center = at,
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
    let c = to_scr(s.center);
    painter.circle_filled(c, 5.0, Color32::WHITE);
    painter.circle_stroke(c, 5.0, Stroke::new(1.5, axis_color));
    let k = to_scr(knob(&s, s.angle, z));
    painter.line_segment([c, k], Stroke::new(1.0, axis_color));
    painter.circle_filled(k, 4.0, axis_color);
    painter.circle_stroke(k, 4.0, Stroke::new(1.0, Color32::WHITE));
    // A Pen path being drawn, mirrored, so the symmetry shows while drawing.
    if let Some(pen) = app.ui.pen.as_ref() {
        let pts: Vec<[f64; 2]> = pen.knots.iter().map(|k| k[0]).collect();
        for m in preview_copies(&s) {
            let ring: Vec<Pos2> = pts.iter().map(|q| to_scr([m[0] * q[0] + m[2] * q[1] + m[4], m[1] * q[0] + m[3] * q[1] + m[5]])).collect();
            if ring.len() >= 2 {
                painter.add(egui::Shape::line(ring, Stroke::new(1.0, accent.gamma_multiply(0.7))));
            }
        }
    }
}

/// The copies' affines for a preview (the engine's formulas).
fn preview_copies(s: &Symmetry) -> Vec<[f64; 6]> {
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
