//! fork(vector-panels): Window › Stroke, Vector's Stroke panel on Photo's shape strokes (UPSTREAM.md › Stroke
//! panel). Weight (with Vector's preset list), Cap, Corner and Limit, Align Stroke, Dashed Line
//! with three dash/gap pairs, and arrowheads for line shapes. It edits the selected vector shapes
//! (and every shape in a selected Vector layer) through `shape.edit` (the shared
//! `hr_shape_paint::edit_each`, as the chips and options bar do), one History step per
//! gesture, and shows the top one's values. Profile (a varying width) is the menu the Width tool
//! has too (`hr_width_profiles`). There is no arrowhead library, so Vector's arrowhead picker is
//! left out.

use egui::Ui;
use photocraft_doc::{LayerContent, LayerId, LineCap, LineJoin, LiveShape, ShapeStroke, StrokeAlign};
use serde_json::{Value, json};

use crate::PhotocraftApp;
use crate::tools::hr_shape_paint::edit_each;

/// Vector's pixel weight presets (`panels/stroke.rs` PX_PRESETS).
const PRESETS: [f64; 16] = [0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 16.0, 24.0, 48.0];

/// The presets of a file measured in millimetres.
const MM_PRESETS: [f64; 12] = [0.1, 0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 10.0, 20.0];

const CAPS: [(LineCap, &str, &str, &str); 3] = [
    (LineCap::Butt, "butt", "dc-cap-butt", "Butt Cap"),
    (LineCap::Round, "round", "dc-cap-round", "Round Cap"),
    (LineCap::Square, "square", "dc-cap-square", "Projecting Cap"),
];

pub(crate) const JOINS: [(LineJoin, &str, &str, &str); 3] = [
    (LineJoin::Miter, "miter", "dc-join-miter", "Miter Join"),
    (LineJoin::Round, "round", "dc-join-round", "Round Join"),
    (LineJoin::Bevel, "bevel", "dc-join-bevel", "Bevel Join"),
];

pub(crate) const ALIGNS: [(StrokeAlign, &str, &str, &str); 3] = [
    (StrokeAlign::Center, "center", "dc-stroke-center", "Align Stroke to Center"),
    (StrokeAlign::Inside, "inside", "dc-stroke-inside", "Align Stroke to Inside"),
    (StrokeAlign::Outside, "outside", "dc-stroke-outside", "Align Stroke to Outside"),
];

/// One selected shape: its layer, stroke, and line parameters when it is a live line.
struct Target {
    id: LayerId,
    stroke: Option<ShapeStroke>,
    line: Option<LiveShape>,
}

fn targets(app: &PhotocraftApp) -> Vec<Target> {
    let Some(st) = app.session.active() else { return Vec::new() };
    crate::tools::hr_shape_paint::targets(app)
        .into_iter()
        .map(|(id, _, stroke)| {
            let line = st.doc.layer(id).and_then(|l| match &l.content {
                LayerContent::Shape(sh) => sh.live.clone().filter(|l| matches!(l, LiveShape::Line { .. } | LiveShape::ArrowLine { .. })),
                _ => None,
            });
            Target { id, stroke, line }
        })
        .collect()
}

/// A History key for one gesture on `field`: a new one each time a gesture starts.
fn gesture_key(ui: &Ui, field: &str, starts: bool) -> String {
    let id = egui::Id::unique(("hr-stroke-panel-gesture", field));
    let n = ui.ctx().data_mut(|d| {
        let n = d.get_temp_mut_or_default::<u64>(id);
        if starts {
            *n += 1;
        }
        *n
    });
    format!("hr-stroke-panel-{field}-{n}")
}

/// Whether `t` has a visible stroke.
fn stroked(t: &Target) -> bool {
    t.stroke.as_ref().is_some_and(|s| s.width > 0.0)
}

fn report<T>(app: &mut PhotocraftApp, r: Result<T, String>) {
    if let Err(e) = r {
        app.ui.status = e;
        app.ui.status_error = true;
    }
}

/// Sets `stroke` fields on every stroked target. A shape without a stroke stays without one
/// (Cap, Corner, Align and dashes would otherwise add a default stroke to it).
fn set_stroke(app: &mut PhotocraftApp, targets: &[Target], fields: Value, key: &str) {
    let r = edit_each(app, targets, key, |t| stroked(t).then(|| (t.id, json!({"stroke": fields.clone()}))));
    report(app, r);
}

/// A number field that accepts math (Magnus's rule for every number field). Returns the new
/// value and whether a gesture started this frame.
fn number(ui: &mut Ui, value: f64, range: std::ops::RangeInclusive<f64>, suffix: &str, speed: f64, enabled: bool) -> (Option<f64>, bool) {
    let mut v = value;
    let d = egui::DragValue::new(&mut v).range(range).suffix(suffix).speed(speed).max_decimals(2).custom_parser(crate::widgets::parse_num);
    let r = ui.add_enabled(enabled, d);
    let starts = r.drag_started() || r.gained_focus();
    (r.changed().then_some(v), starts)
}

/// [`number`] for a length in px, shown and typed in the file's px/mm (UPSTREAM.md › Pixels or
/// millimetres per file); "—" while `mixed` (the selected shapes differ), until it is changed.
fn length(ui: &mut Ui, px: f64, range: std::ops::RangeInclusive<f64>, suffix: bool, enabled: bool, mixed: bool) -> (Option<f64>, bool) {
    let u = crate::widgets::length_units(ui.ctx());
    let text = if suffix { format!(" {}", u.unit.suffix()) } else { String::new() };
    let speed = if u.unit == photocraft_engine::prefs::Unit::Pixels { 0.1 } else { 0.02 };
    let mut v = u.shown(px);
    let units = crate::numeric_expression::Units { unit: Some(u.unit), suffix: u.unit.suffix(), dpi: u.dpi, ppi: u.ppi, extent: None };
    let mut d = egui::DragValue::new(&mut v)
        .range(u.shown(*range.start())..=u.shown(*range.end()))
        .suffix(text)
        .speed(speed)
        .max_decimals(2)
        .custom_parser(move |s| crate::widgets::parse_num_in(s, units));
    if mixed {
        d = d.custom_formatter(|_, _| "—".to_string());
    }
    let r = ui.add_enabled(enabled, d);
    let starts = r.drag_started() || r.gained_focus();
    (r.changed().then(|| u.px(v)), starts)
}

fn toggle(ui: &mut Ui, icon: &str, on: bool, tip: &str, enabled: bool) -> bool {
    super::hr_vector_panels::icon_button(ui, icon, tip, on, enabled).clicked()
}

fn label(ui: &mut Ui, text: &str) {
    super::hr_vector_panels::hint(ui, text);
}

/// The dash pattern in pixels, padded to three dash/gap pairs.
fn dash_px(s: &ShapeStroke) -> [f64; 6] {
    let w = f64::from(s.width.max(0.01));
    let mut out = [0.0; 6];
    for (o, d) in out.iter_mut().zip(&s.dashes) {
        *o = f64::from(*d) * w;
    }
    // An odd pattern repeats (SVG and Photo): show the gap it implies.
    if s.dashes.len() % 2 == 1 && s.dashes.len() < 6 {
        out[s.dashes.len()] = out[s.dashes.len() - 1];
    }
    out
}

/// Vector's rule for the six fields: pairs up to the first empty dash; an empty gap repeats its
/// dash. Back in multiples of the weight, as Photo stores them.
fn dashes_from_px(px: &[f64; 6], width: f32) -> Vec<f64> {
    let w = f64::from(width.max(0.01));
    let mut out = Vec::new();
    for pair in px.chunks(2) {
        let (d, g) = (pair[0], pair.get(1).copied().unwrap_or(0.0));
        if d <= 0.0 && g <= 0.0 {
            break;
        }
        out.push(d.max(0.0) / w);
        out.push(if g > 0.0 { g / w } else { d / w });
    }
    out
}

/// Window › Stroke.
pub(crate) fn stroke_panel(app: &mut PhotocraftApp, ui: &mut Ui) {
    let targets = targets(app);
    let enabled = !targets.is_empty();
    let shown = targets.first().and_then(|t| t.stroke.clone()).filter(|s| s.width > 0.0);
    let s = shown.clone().unwrap_or_else(|| ShapeStroke { width: 0.0, ..ShapeStroke::default() });
    // fork(vector-panels): with several shapes, a value shows only when they all share it, as in Vector:
    // a toggle lights when every shape has it, a differing Weight shows "—".
    let all = |f: &dyn Fn(&ShapeStroke) -> bool| targets.iter().all(|t| t.stroke.as_ref().filter(|s| s.width > 0.0).is_some_and(f));
    let mixed_weight = targets.iter().any(|t| t.stroke.as_ref().map_or(0.0, |s| s.width) != s.width);
    // Cap, Corner, Align and Limit change strokes only: off while no selected shape has one.
    let any_stroked = targets.iter().any(stroked);
    ui.spacing_mut().item_spacing = egui::vec2(4.0, 6.0);

    egui::Grid::new("hr-stroke-panel").num_columns(2).spacing(egui::vec2(8.0, 6.0)).show(ui, |ui| {
        // Weight with Vector's preset list.
        label(ui, tl!("Weight:"));
        ui.horizontal(|ui| {
            let (v, starts) = length(ui, f64::from(s.width), 0.0..=1000.0, true, enabled, mixed_weight);
            let key = gesture_key(ui, "weight", starts);
            let mut picked = v;
            ui.add_enabled_ui(enabled, |ui| {
                ui.menu_button("▾", |ui| {
                    let u = crate::widgets::length_units(ui.ctx());
                    let list = if u.unit == photocraft_engine::prefs::Unit::Millimeters { &MM_PRESETS[..] } else { &PRESETS[..] };
                    // Any other unit keeps the pixel list.
                    let u = if u.unit == photocraft_engine::prefs::Unit::Millimeters { u } else { crate::widgets::FieldUnits { unit: photocraft_engine::prefs::Unit::Pixels, ..u } };
                    for p in list {
                        if ui.button(format!("{p} {}", u.unit.suffix())).clicked() {
                            picked = Some(u.px(*p));
                            ui.close();
                        }
                    }
                })
            });
            if let Some(w) = picked {
                let key = if v.is_some() { key } else { gesture_key(ui, "weight", true) };
                set_weight(app, &targets, w, &key);
            }
        });
        ui.end_row();

        label(ui, tl!("Cap:"));
        ui.horizontal(|ui| {
            for (cap, name, icon, tip) in CAPS {
                if toggle(ui, icon, all(&|x| x.cap == cap), tl!(tip), any_stroked) {
                    let key = gesture_key(ui, "cap", true);
                    set_stroke(app, &targets, json!({"cap": name}), &key);
                }
            }
        });
        ui.end_row();

        label(ui, tl!("Corner:"));
        ui.horizontal(|ui| {
            for (join, name, icon, tip) in JOINS {
                if toggle(ui, icon, all(&|x| x.join == join), tl!(tip), any_stroked) {
                    let key = gesture_key(ui, "join", true);
                    set_stroke(app, &targets, json!({"join": name}), &key);
                }
            }
            ui.add_space(6.0);
            label(ui, tl!("Limit:"));
            let miter = any_stroked && s.join == LineJoin::Miter;
            let (v, starts) = number(ui, f64::from(s.miter_limit), 1.0..=500.0, " x", 0.1, miter);
            let key = gesture_key(ui, "limit", starts);
            if let Some(m) = v {
                set_stroke(app, &targets, json!({"miterLimit": m}), &key);
            }
        });
        ui.end_row();

        // The width profile (UPSTREAM.md › Width tool).
        label(ui, tl!("Profile:"));
        super::hr_width_profiles::menu(app, ui, "hr-stroke-profile", 130.0);
        ui.end_row();
        label(ui, tl!("Align Stroke:"));
        ui.horizontal(|ui| {
            for (align, name, icon, tip) in ALIGNS {
                if toggle(ui, icon, all(&|x| x.align == align), tl!(tip), any_stroked) {
                    let key = gesture_key(ui, "align", true);
                    set_stroke(app, &targets, json!({"align": name}), &key);
                }
            }
        });
        ui.end_row();
    });

    ui.add_space(2.0);
    crate::widgets::hairline(ui);
    let dashed = shown.as_ref().is_some_and(|s| !s.dashes.is_empty());
    let mut on = dashed;
    if ui.add_enabled(enabled && shown.is_some(), egui::Checkbox::new(&mut on, tl!("Dashed Line"))).changed() {
        let key = gesture_key(ui, "dashed", true);
        // Vector's default dash: 12 px dashes and gaps.
        let dashes = if on { dashes_from_px(&[12.0, 0.0, 0.0, 0.0, 0.0, 0.0], s.width) } else { Vec::new() };
        set_stroke(app, &targets, json!({"dashes": dashes, "dashOffset": 0.0}), &key);
    }
    if dashed {
        let mut px = dash_px(&s);
        let mut changed = false;
        let mut starts = false;
        egui::Grid::new("hr-stroke-dashes").num_columns(6).spacing(egui::vec2(4.0, 2.0)).show(ui, |ui| {
            for (i, v) in px.iter_mut().enumerate() {
                ui.vertical(|ui| {
                    let (n, st) = length(ui, *v, 0.0..=10000.0, false, enabled, false);
                    starts |= st;
                    if let Some(n) = n {
                        *v = n;
                        changed = true;
                    }
                    label(ui, if i % 2 == 0 { tl!("dash") } else { tl!("gap") });
                });
            }
            ui.end_row();
        });
        let key = gesture_key(ui, "dashes", starts);
        if changed {
            let dashes = dashes_from_px(&px, s.width);
            if dashes.is_empty() {
                set_stroke(app, &targets, json!({"dashes": [], "dashOffset": 0.0}), &key);
            } else {
                set_stroke(app, &targets, json!({"dashes": dashes}), &key);
            }
        }
    }

    arrowheads(app, ui, &targets);

}

/// Weight: the stroke width, and a live line's own weight (a line is drawn as a filled shape).
/// A shape without a stroke gets one in the Stroke chip's colour (the background colour), not
/// in the fill's.
fn set_weight(app: &mut PhotocraftApp, targets: &[Target], w: f64, key: &str) {
    let chip = app.session.tools.background;
    let r = edit_each(app, targets, key, |t| {
        let p = match (&t.line, &t.stroke) {
            (Some(_), None) => json!({"weight": w}),
            (None, None) => json!({"stroke": {"width": w, "color": chip}}),
            _ => json!({"stroke": {"width": w}}),
        };
        Some((t.id, p))
    });
    report(app, r);
}

/// Arrowheads for line shapes: start and end on or off, swap, and the head's width and length (px, whatever the weight).
fn arrowheads(app: &mut PhotocraftApp, ui: &mut Ui, targets: &[Target]) {
    let lines: Vec<&Target> = targets.iter().filter(|t| t.line.is_some()).collect();
    if lines.is_empty() {
        return;
    }
    let (start, end, width, head) = match lines.first().and_then(|t| t.line.as_ref()) {
        Some(LiveShape::ArrowLine { start, end, width, length, .. }) => (*start, *end, *width, *length),
        _ => (false, false, 52.0, 50.0),
    };
    ui.add_space(2.0);
    crate::widgets::hairline(ui);
    egui::Grid::new("hr-stroke-arrows").num_columns(2).spacing(egui::vec2(8.0, 6.0)).show(ui, |ui| {
        label(ui, tl!("Arrowheads:"));
        ui.horizontal(|ui| {
            let mut set: Option<Value> = None;
            if toggle(ui, "chevron-left", start, tl!("Start arrowhead"), true) {
                set = Some(json!({"arrowStart": !start}));
            }
            if toggle(ui, "chevron-right", end, tl!("End arrowhead"), true) {
                set = Some(json!({"arrowEnd": !end}));
            }
            if toggle(ui, "arrow-left-right", false, tl!("Swap start and end arrowheads"), start != end) {
                set = Some(json!({"arrowStart": end, "arrowEnd": start}));
            }
            if let Some(fields) = set {
                let key = gesture_key(ui, "arrows", true);
                edit_lines(app, &lines, fields, &key);
            }
        });
        ui.end_row();
        label(ui, tl!("Size:"));
        ui.horizontal(|ui| {
            let on = start || end;
            let (w, s1) = length(ui, width, 1.0..=4096.0, true, on, false);
            let (l, s2) = length(ui, head, 1.0..=4096.0, true, on, false);
            let key = gesture_key(ui, "arrowScale", s1 || s2);
            if let Some(w) = w {
                edit_lines(app, &lines, json!({"arrowWidth": w}), &key);
            }
            if let Some(l) = l {
                edit_lines(app, &lines, json!({"arrowLength": l}), &key);
            }
        });
        ui.end_row();
    });
}

fn edit_lines(app: &mut PhotocraftApp, lines: &[&Target], fields: Value, key: &str) {
    let r = edit_each(app, lines, key, |t| {
        let mut p = fields.clone();
        p["kind"] = json!("line");
        Some((t.id, p))
    });
    report(app, r);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cap on a fill-only shape leaves it without a stroke; Weight gives it one in the Stroke
    /// chip's colour.
    #[test]
    fn stroke_options_leave_unstroked_shapes_alone() {
        let mut app = PhotocraftApp::new(photocraft_engine::Session::new(), crate::Services::default());
        app.session.execute("file.new", json!({"width": 64, "height": 48})).unwrap();
        let id = LayerId(app.run("shape.create", json!({"rect": [8, 8, 40, 30], "fill": "#ff0000"})).unwrap()["layer"].as_u64().unwrap());
        let stroke = |app: &PhotocraftApp| match &app.session.active().unwrap().doc.layer(id).unwrap().content {
            LayerContent::Shape(sh) => sh.stroke.clone(),
            _ => panic!("not a shape"),
        };
        let ts = targets(&app);
        set_stroke(&mut app, &ts, json!({"cap": "round"}), "t1");
        assert!(stroke(&app).is_none_or(|s| s.width <= 0.0), "no stroke added");
        app.session.tools.background = [0.0, 0.0, 1.0, 1.0];
        let ts = targets(&app);
        set_weight(&mut app, &ts, 4.0, "t2");
        let s = stroke(&app).expect("a stroke");
        assert!(s.width > 0.0);
        assert_eq!(s.paint, photocraft_doc::Fill::Solid(photocraft_doc::Color::rgba(0.0, 0.0, 1.0, 1.0)));
    }
}
