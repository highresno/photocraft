//! fork(vector-effects): settings and on-canvas grid of the more live vector effects (UPSTREAM.md › More live
//! vector effects). [`form`] draws a stage's settings from a small field table (numbers can be
//! keyframed in Animation mode); Lattice Warp has its own page with grid size, presets and Reset.
//! On the canvas Lattice Warp shows its grid while its settings are open, or with the Move,
//! Direct Selection and Path Selection tools; dragging a point bends the shapes (⇧ keeps it on
//! its row or column).

use std::sync::{Mutex, PoisonError};

use egui::{Color32, Pos2, RichText, Stroke};
use photocraft_doc::LayerId;
use photocraft_engine::cmd::hr_vector_fx::more::{self, Lattice};
use photocraft_engine::cmd::hr_vector_fx::{Op, op_of};
use serde_json::{Value, json};

use crate::PhotocraftApp;
use crate::canvas::ToolEvent;
use crate::panels::hr_vector_fx_ui::hint;
use crate::theme::Tokens;
use crate::widgets;

enum Kind {
    /// A number: range, unit, whole numbers only.
    Num(f32, f32, &'static str, bool),
    /// One number of a pair.
    NumAt(usize, f32, f32, &'static str),
    Pick(&'static [(&'static str, &'static str)]),
    Check,
    /// A button that picks another random pattern.
    Seed,
    /// fork(vector-effects): "Apply To" with a Fill and a Stroke checkbox (keys `fill`, `stroke`) (UPSTREAM.md ›
    /// Vector Effects test notes).
    Targets,
    /// fork(vector-effects): one number that sets both `min` and `max` (an Even ramp).
    Both(f32, f32, &'static str),
    /// fork(vector-effects): a shape layer of the document, picked by name (Copy Shape).
    Layer,
    /// fork(vector-effects): a shape of this Vector layer that guides the effect (Repeat › Along a Path, Blend's
    /// spine); the text is what 0 (none chosen) means.
    Guide(&'static str),
}

struct Field {
    key: &'static str,
    label: &'static str,
    kind: Kind,
    /// Shown only while this key has this value.
    when: Option<(&'static str, &'static str)>,
    /// Hidden while this key has this value.
    unless: Option<(&'static str, &'static str)>,
}

const fn f(key: &'static str, label: &'static str, kind: Kind) -> Field {
    Field { key, label, kind, when: None, unless: None }
}

const fn w(key: &'static str, label: &'static str, kind: Kind, when: (&'static str, &'static str)) -> Field {
    Field { key, label, kind, when: Some(when), unless: None }
}

const fn u(key: &'static str, label: &'static str, kind: Kind, unless: (&'static str, &'static str)) -> Field {
    Field { key, label, kind, when: None, unless: Some(unless) }
}

const RAMPS: &[(&str, &str)] = &[("linear", "Linear"), ("radial", "Radial"), ("gradient", "Fill's Gradient"), ("none", "Even")];

const TRIM: &[Field] = &[
    f("start", "Start", Kind::Num(0.0, 100.0, "%", false)),
    f("end", "End", Kind::Num(0.0, 100.0, "%", false)),
    f("offset", "Offset", Kind::Num(-100.0, 100.0, "%", false)),
    f("individually", "Each Path Separately", Kind::Check),
];
const ROUGHEN: &[Field] = &[
    f("size", "Size", Kind::Num(0.0, 100.0, "px", false)),
    f("detail", "Detail", Kind::Num(0.5, 100.0, "/100 px", false)),
    f("smooth", "Smooth", Kind::Check),
    f("seed", "", Kind::Seed),
];
const WAVE: &[Field] = &[
    f("size", "Size", Kind::Num(-100.0, 100.0, "px", false)),
    f("ridges", "Ridges", Kind::Num(0.0, 50.0, "", true)),
    f("smooth", "Smooth", Kind::Check),
];
const ROUND: &[Field] = &[f("radius", "Radius", Kind::Num(0.0, 500.0, "px", false))];
const PUCKER: &[Field] = &[f("amount", "Amount", Kind::Num(-200.0, 200.0, "%", false))];
const TWIST: &[Field] = &[f("angle", "Angle", Kind::Num(-720.0, 720.0, "°", false)), f("resolution", "Smoothness", Kind::Num(2.0, 200.0, "", true))];
const REPEAT: &[Field] = &[
    f("mode", "Type", Kind::Pick(&[("radial", "Radial"), ("grid", "Grid"), ("path", "Along a Path")])),
    w("count", "Copies", Kind::Num(1.0, 100.0, "", true), ("mode", "radial")), // as far as the engine goes (2026-12-12)
    w("count", "Copies", Kind::Num(1.0, 100.0, "", true), ("mode", "path")),
    w("guide", "Path", Kind::Guide("Top Shape"), ("mode", "path")),
    w("rotate", "Rotate Copies", Kind::Check, ("mode", "path")),
    w("radius", "Radius", Kind::Num(-2000.0, 2000.0, "px", false), ("mode", "radial")),
    w("rotate", "Rotate Copies", Kind::Check, ("mode", "radial")),
    w("cols", "Columns", Kind::Num(1.0, 50.0, "", true), ("mode", "grid")),
    w("rows", "Rows", Kind::Num(1.0, 50.0, "", true), ("mode", "grid")),
    w("spacing", "Spacing X", Kind::NumAt(0, -2000.0, 2000.0, "px"), ("mode", "grid")),
    w("spacing", "Spacing Y", Kind::NumAt(1, -2000.0, 2000.0, "px"), ("mode", "grid")),
];
const BLEND: &[Field] = &[f("steps", "Steps", Kind::Num(1.0, 500.0, "", true)), f("spine", "Path", Kind::Guide("Straight Line"))]; // as far as the engine goes (2026-12-12)
const HALFTONE: &[Field] = &[
    f("fill", "Apply To", Kind::Targets),
    f("pattern", "Pattern", Kind::Pick(&[("dots", "Dots"), ("squares", "Squares"), ("diamonds", "Diamonds")])),
    f("spacing", "Spacing", Kind::Num(2.0, 100.0, "px", false)),
    f("angle", "Angle", Kind::Num(-180.0, 180.0, "°", false)),
    f("ramp", "Ramp", Kind::Pick(RAMPS)),
    w("rampAngle", "Ramp Angle", Kind::Num(-180.0, 180.0, "°", false), ("ramp", "linear")),
    u("min", "Min Size", Kind::Num(0.0, 100.0, "%", false), ("ramp", "none")),
    u("max", "Max Size", Kind::Num(0.0, 100.0, "%", false), ("ramp", "none")),
    w("max", "Size", Kind::Both(0.0, 100.0, "%"), ("ramp", "none")),
    f("invert", "Invert", Kind::Check),
];
const LINES: &[Field] = &[
    f("fill", "Apply To", Kind::Targets),
    f("spacing", "Spacing", Kind::Num(2.0, 100.0, "px", false)),
    f("angle", "Angle", Kind::Num(-180.0, 180.0, "°", false)),
    f("wave", "Wave", Kind::Num(0.0, 100.0, "px", false)),
    f("wavelength", "Wavelength", Kind::Num(4.0, 500.0, "px", false)),
    f("ramp", "Ramp", Kind::Pick(RAMPS)),
    w("rampAngle", "Ramp Angle", Kind::Num(-180.0, 180.0, "°", false), ("ramp", "linear")),
    u("min", "Min Width", Kind::Num(0.0, 100.0, "%", false), ("ramp", "none")),
    u("max", "Max Width", Kind::Num(0.0, 100.0, "%", false), ("ramp", "none")),
    w("max", "Width", Kind::Both(0.0, 100.0, "%"), ("ramp", "none")),
    f("invert", "Invert", Kind::Check),
];
const SCRIBBLE: &[Field] = &[
    f("fill", "Apply To", Kind::Targets),
    f("spacing", "Spacing", Kind::Num(2.0, 100.0, "px", false)),
    f("angle", "Angle", Kind::Num(-180.0, 180.0, "°", false)),
    f("width", "Line Width", Kind::Num(0.1, 50.0, "px", false)),
    f("variation", "Variation", Kind::Num(0.0, 100.0, "%", false)),
    f("overshoot", "Overshoot", Kind::Num(0.0, 100.0, "px", false)),
    f("smooth", "Loops", Kind::Check),
    f("seed", "", Kind::Seed),
];

// fork(vector-effects): Copy Shape (UPSTREAM.md › Vector Effects test notes).
const COPY: &[Field] = &[
    f("source", "Shape", Kind::Layer),
    f("sample", "Sample", Kind::Pick(&[("both", "Fill and Stroke"), ("fill", "Fill"), ("stroke", "Stroke")])),
    f("appearance", "Source Appearance", Kind::Pick(&[("effects", "With Its Effects"), ("original", "Original Shape")])),
    f("position", "Position", Kind::Pick(&[("center", "Centered on Each Shape"), ("source", "Where the Shape Is")])),
];

fn fields(command: &str) -> &'static [Field] {
    match command {
        more::TRIM => TRIM,
        more::ROUGHEN => ROUGHEN,
        more::WAVE => WAVE,
        more::ROUND => ROUND,
        more::PUCKER => PUCKER,
        more::TWIST => TWIST,
        more::REPEAT => REPEAT,
        more::BLEND => BLEND,
        more::HALFTONE => HALFTONE,
        more::LINES => LINES,
        more::SCRIBBLE => SCRIBBLE,
        more::COPY => COPY,
        _ => &[],
    }
}

/// The settings of stage `command` (`params`, as the effect reads them) of `layer`; `stage` is
/// its id, for keyframes. Edits `params` in place.
pub(crate) fn form(app: &PhotocraftApp, ui: &mut egui::Ui, layer: u64, stage: Option<u64>, command: &str, params: &mut Value) {
    let ctx = ui.ctx().clone();
    if let Some(stage) = stage {
        let slots: Vec<u16> = photocraft_doc::hr_anim::VECTOR_FIELDS.iter().filter_map(|fd| photocraft_doc::hr_anim::vector_slot(fd.key)).collect();
        let mut slots = slots;
        if command == more::LATTICE {
            let n = params.get("points").and_then(Value::as_array).map_or(0, Vec::len);
            slots.extend((0..n).flat_map(|i| [photocraft_doc::hr_anim::lattice_slot(i, 0), photocraft_doc::hr_anim::lattice_slot(i, 1)]).flatten());
        }
        crate::panels::hr_anim::set_fx_tags(app, &ctx, LayerId(layer), stage, &slots);
    }
    if command == more::LATTICE {
        lattice_form(ui, params);
        return;
    }
    // fork(vector-effects): a double-click on a slider puts its default back (UPSTREAM.md › Vector Effects test notes).
    let defaults = more::parse(command, &json!({})).map(|f| f.to_value()).unwrap_or(Value::Null);
    let Some(o) = params.as_object_mut() else { return };
    for fd in fields(command) {
        if let Some((k, v)) = fd.when
            && o.get(k).and_then(Value::as_str) != Some(v)
        {
            continue;
        }
        if let Some((k, v)) = fd.unless
            && o.get(k).and_then(Value::as_str) == Some(v)
        {
            continue;
        }
        match fd.kind {
            Kind::Num(lo, hi, unit, whole) => {
                let mut v = o.get(fd.key).and_then(Value::as_f64).unwrap_or(0.0) as f32;
                if !whole && let Some(slot) = photocraft_doc::hr_anim::vector_slot(fd.key) {
                    crate::panels::hr_anim::tag_next(ui, crate::panels::hr_anim::fx_tag(&ctx, slot));
                }
                let g = widgets::RowGestures { reset: defaults.get(fd.key).and_then(Value::as_f64).map(|d| d as f32), ..Default::default() };
                if widgets::slider_row_with(ui, tl!(fd.label), &mut v, lo..=hi, unit, None, g).changed() {
                    o.insert(fd.key.into(), if whole { json!(v.round().max(0.0) as u32) } else { json!(f64::from(v)) });
                }
            }
            Kind::NumAt(i, lo, hi, unit) => {
                let mut v = o.get(fd.key).and_then(|a| a.get(i)).and_then(Value::as_f64).unwrap_or(0.0) as f32;
                let g = widgets::RowGestures { reset: defaults.get(fd.key).and_then(|a| a.get(i)).and_then(Value::as_f64).map(|d| d as f32), ..Default::default() };
                if widgets::slider_row_with(ui, tl!(fd.label), &mut v, lo..=hi, unit, None, g).changed()
                    && let Some(slot) = o.get_mut(fd.key).and_then(|a| a.get_mut(i))
                {
                    *slot = json!(f64::from(v));
                }
            }
            Kind::Pick(options) => {
                let mut cur = o.get(fd.key).and_then(Value::as_str).unwrap_or_default().to_string();
                let opts: Vec<(String, &str)> = options.iter().map(|(k, l)| (k.to_string(), tl!(l))).collect();
                if crate::panels::hr_vector_fx_ui::pick_row(ui, &format!("hr-vfx-{}", fd.key), tl!(fd.label), &mut cur, &opts) {
                    o.insert(fd.key.into(), json!(cur));
                }
            }
            Kind::Check => {
                let mut on = o.get(fd.key).and_then(Value::as_bool).unwrap_or(false);
                if widgets::checkbox(ui, &mut on, tl!(fd.label)).changed() {
                    o.insert(fd.key.into(), json!(on));
                }
            }
            Kind::Targets => {
                let t = Tokens::get(&ctx);
                let mut fill = o.get("fill").and_then(Value::as_bool).unwrap_or(true);
                let mut stroke = o.get("stroke").and_then(Value::as_bool).unwrap_or(false);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tl!(fd.label)).color(t.text_dim));
                    if widgets::checkbox(ui, &mut fill, tl!("Fill")).changed() {
                        o.insert("fill".into(), json!(fill));
                    }
                    if widgets::checkbox(ui, &mut stroke, tl!("Stroke")).changed() {
                        o.insert("stroke".into(), json!(stroke));
                    }
                });
            }
            Kind::Both(lo, hi, unit) => {
                let mut v = o.get("max").and_then(Value::as_f64).unwrap_or(0.0) as f32;
                let g = widgets::RowGestures { reset: defaults.get("max").and_then(Value::as_f64).map(|d| d as f32), ..Default::default() };
                if widgets::slider_row_with(ui, tl!(fd.label), &mut v, lo..=hi, unit, None, g).changed() {
                    o.insert("min".into(), json!(f64::from(v)));
                    o.insert("max".into(), json!(f64::from(v)));
                }
            }
            Kind::Layer => {
                let mut cur = o.get(fd.key).and_then(Value::as_u64).unwrap_or(0);
                let names: Vec<(u64, String)> = app
                    .session
                    .active()
                    .map(|st| {
                        st.doc
                            .walk()
                            .into_iter()
                            .filter(|(_, _, l)| matches!(l.content, photocraft_doc::LayerContent::Shape(_)) && !photocraft_engine::cmd::hr_vector_fx::is_generated(l))
                            .map(|(_, _, l)| (l.id.0, l.name.clone()))
                            .collect()
                    })
                    .unwrap_or_default();
                let mut opts: Vec<(u64, &str)> = vec![(0, tl!("Choose a shape…"))];
                opts.extend(names.iter().map(|(id, n)| (*id, n.as_str())));
                if crate::panels::hr_vector_fx_ui::pick_row(ui, "hr-vfx-copy-source", tl!(fd.label), &mut cur, &opts) {
                    o.insert(fd.key.into(), json!(cur));
                }
            }
            Kind::Guide(none) => {
                let mut cur = o.get(fd.key).and_then(Value::as_u64).unwrap_or(0);
                let names = app.session.active().map(|st| photocraft_engine::cmd::hr_vector_fx::guide_choices(&st.doc, LayerId(layer))).unwrap_or_default();
                let mut opts: Vec<(u64, &str)> = vec![(0, tl!(none))];
                opts.extend(names.iter().map(|(id, n)| (*id, n.as_str())));
                if !opts.iter().any(|(id, _)| *id == cur) {
                    cur = 0;
                }
                if crate::panels::hr_vector_fx_ui::pick_row(ui, &format!("hr-vfx-guide-{}", fd.key), tl!(fd.label), &mut cur, &opts) {
                    o.insert(fd.key.into(), json!(cur));
                }
            }
            Kind::Seed => {
                if widgets::secondary_button(ui, tl!("New Random Pattern"), 0.0).clicked() {
                    let s = o.get(fd.key).and_then(Value::as_u64).unwrap_or(1);
                    o.insert(fd.key.into(), json!((s + 1) % u64::from(u32::MAX)));
                }
            }
        }
    }
    if command == more::REPEAT && o.get("mode").and_then(Value::as_str) == Some("path") {
        hint(ui, tl!("The chosen shape is the path and only guides; the other shapes are spread along it."));
    }
    // fork(vector-effects): what the Trim checkbox does (UPSTREAM.md › Vector Effects test notes).
    if command == more::TRIM {
        let each = o.get("individually").and_then(Value::as_bool).unwrap_or(false);
        hint(ui, if each { tl!("Every path is trimmed on its own, from its own start.") } else { tl!("All paths in the layer are trimmed as one long path, one after the other.") });
    }
    if command == more::COPY {
        hint(ui, tl!("Each shape is drawn as a live copy of the picked shape; edit that shape and the copies follow."));
    }
    if command == more::BLEND {
        hint(ui, tl!("Each shape in the Vector layer blends into the next one above it, shape and colour. A chosen Path bends the steps along it and only guides."));
    }
    if matches!(command, more::HALFTONE | more::LINES | more::SCRIBBLE) {
        hint(ui, tl!("The pattern replaces the fill, the stroke or both, in their colour."));
    }
}


fn lattice_form(ui: &mut egui::Ui, params: &mut Value) {
    let l: Lattice = more::lattice_safe(serde_json::from_value(params.clone()).unwrap_or_default());
    let mut next = l.clone();
    let (mut cols, mut rows) = (l.cols as f32, l.rows as f32);
    let d = Lattice::default();
    let reset = |n: u32| widgets::RowGestures { reset: Some(n as f32), ..Default::default() };
    let c = widgets::slider_row_with(ui, tl!("Columns"), &mut cols, 1.0..=16.0, "", None, reset(d.cols)).changed();
    let r = widgets::slider_row_with(ui, tl!("Rows"), &mut rows, 1.0..=16.0, "", None, reset(d.rows)).changed();
    if c || r {
        let (nc, nr) = (cols.round().clamp(1.0, 16.0) as u32, rows.round().clamp(1.0, 16.0) as u32);
        next.points = more::lattice_resampled(&l, nc, nr);
        next.cols = nc;
        next.rows = nr;
    }
    let modes = [("smooth".to_string(), tl!("Smooth")), ("linear".to_string(), tl!("Straight"))];
    crate::panels::hr_vector_fx_ui::pick_row(ui, "hr-lattice-mode", tl!("Bend"), &mut next.mode, &modes);
    ui.horizontal(|ui| {
        ui.label(RichText::new(tl!("Start From")).color(Tokens::get(ui.ctx()).text_dim));
        let mut pick = String::new();
        let mut opts: Vec<(String, &str)> = vec![(String::new(), tl!("Choose…"))];
        opts.extend(more::LATTICE_PRESETS.iter().map(|(k, lbl)| (k.to_string(), tl!(lbl))));
        if widgets::dropdown(ui, "hr-lattice-preset", tl!("Start From"), &mut pick, &opts, 110.0) && !pick.is_empty() {
            next.points = more::lattice_preset(&next, &pick, 0.5);
        }
        if widgets::secondary_button(ui, tl!("Reset"), 0.0).on_hover_text(tl!("Put every grid point back")).clicked() {
            next.points = vec![[0.0, 0.0]; next.points.len()];
        }
    });
    hint(ui, tl!("Drag the grid points on the image to bend the shapes. Shift keeps a point on its row or column."));
    if next != l
        && let Ok(v) = serde_json::to_value(&next)
    {
        *params = v;
    }
}

// ---- The lattice on the canvas ----

/// The Lattice Warp the canvas shows: (Vector layer, stage index, settings), set by [`draw`].
static SHOWN: Mutex<Option<(LayerId, usize, Lattice)>> = Mutex::new(None);
/// A point being dragged: its index, where the pointer started (document), where it is now, and
/// where the point was when the drag started.
type Drag = (usize, [f64; 2], [f64; 2], [f64; 2]);
static GRAB: Mutex<Option<Drag>> = Mutex::new(None);

fn shown() -> std::sync::MutexGuard<'static, Option<(LayerId, usize, Lattice)>> {
    SHOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn grab() -> std::sync::MutexGuard<'static, Option<Drag>> {
    GRAB.lock().unwrap_or_else(PoisonError::into_inner)
}

fn lattices(l: &photocraft_doc::Layer) -> Vec<(usize, bool, Lattice)> {
    let Some(sm) = l.effects.live.as_deref() else { return Vec::new() };
    sm.smart_filters
        .iter()
        .enumerate()
        .filter_map(|(i, f)| match op_of(f)? {
            Op::More(more::Fx::Lattice(lat)) => Some((i, f.visible && sm.filters_enabled && l.effects.enabled, lat)),
            _ => None,
        })
        .collect()
}

/// The lattice to show: the one whose settings are open, else with a handle tool the first shown
/// one of the active Vector layer.
fn pick(app: &PhotocraftApp, ctx: &egui::Context) -> Option<(LayerId, usize, Lattice)> {
    let st = app.session.active()?;
    if let Some((layer, index)) = crate::panels::hr_fx_props::selected_filter(ctx)
        && st.active_layer.map(|l| l.0) == Some(layer)
        && let Some(l) = st.doc.layer(LayerId(layer))
        && let Some((i, on, lat)) = lattices(l).into_iter().find(|(i, _, _)| *i == index)
        && on
    {
        return Some((LayerId(layer), i, lat));
    }
    if !matches!(app.ui.tool, crate::state::Tool::Move | crate::state::Tool::DirectSelection | crate::state::Tool::PathSelection) {
        return None;
    }
    let id = st.active_layer?;
    let id = photocraft_engine::cmd::hr_vector_fx::source_of(&st.doc, id).unwrap_or(id);
    // fork(vector-effects): the selected shape's own lattice first (UPSTREAM.md › Vector Effects test notes).
    if let Some((i, _, lat)) = st.doc.layer(id).and_then(|l| lattices(l).into_iter().find(|(_, on, _)| *on)) {
        return Some((id, i, lat));
    }
    let v = photocraft_engine::hr_vector_layer::owner(&st.doc, id)?;
    let (i, _, lat) = lattices(st.doc.layer(v)?).into_iter().find(|(_, on, _)| *on)?;
    Some((v, i, lat))
}

/// The lattice with the dragged point where the pointer is.
/// One undo step per drag: the key names this drag (its point and where it began).
fn drag_key() -> String {
    grab().map_or_else(String::new, |(i, from, _, _)| format!("hr-lattice-drag:{i}:{:.3}:{:.3}", from[0], from[1]))
}

fn live(lat: &Lattice) -> Lattice {
    let mut lat = lat.clone();
    // From where the point started, so a lattice the shapes already follow (live drag) doesn't
    // move twice.
    if let Some((i, from, to, start)) = *grab()
        && let Some(p) = lat.points.get_mut(i)
    {
        p[0] = start[0] + to[0] - from[0];
        p[1] = start[1] + to[1] - from[1];
    }
    lat
}

/// Canvas pointer events: true when a grid point took the event.
pub(crate) fn pointer(app: &mut PhotocraftApp, ev: ToolEvent, mods: egui::Modifiers) -> bool {
    let Some((v, index, lat)) = shown().clone() else {
        *grab() = None;
        return false;
    };
    let z = f64::from(app.point_zoom().max(0.01));
    match ev {
        ToolEvent::Down { x, y, .. } => {
            let grid = more::lattice_grid(&lat);
            let hit = grid.iter().enumerate().map(|(i, q)| (i, (q[0] - x).hypot(q[1] - y) * z)).filter(|(_, d)| *d <= 8.0).min_by(|a, b| a.1.total_cmp(&b.1));
            match hit {
                Some((i, _)) => {
                    let start = lat.points.get(i).copied().unwrap_or([x, y]);
                    *grab() = Some((i, [x, y], [x, y], start));
                    true
                }
                None => false,
            }
        }
        ToolEvent::Move { x, y, .. } => {
            {
                let mut g = grab();
                let Some((_, from, to, _)) = g.as_mut() else { return false };
                *to = [x, y];
                if mods.shift {
                    if (x - from[0]).abs() > (y - from[1]).abs() {
                        to[1] = from[1];
                    } else {
                        to[0] = from[0];
                    }
                }
            }
            // fork(vector-effects): the shapes follow while the point is dragged, as one undo step
            // with the release (UPSTREAM.md › Effect fixes from the 2026-12-15 rating).
            let moved = live(&lat);
            let _ = app.run("layer.smartFilter.setParams", json!({"layer": v.0, "index": index, "params": {"points": moved.points}, "coalesce": drag_key()}));
            true
        }
        ToolEvent::Up { .. } => {
            if grab().is_none() {
                return false;
            }
            let moved = live(&lat);
            let key = drag_key();
            *grab() = None;
            let r = app.run("layer.smartFilter.setParams", json!({"layer": v.0, "index": index, "params": {"points": moved.points}, "coalesce": key}));
            if let Err(e) = r {
                app.ui.status = e;
                app.ui.status_error = true;
            }
            true
        }
    }
}

/// The grid: its lines bent as the shapes are, and its points.
pub(crate) fn draw(app: &PhotocraftApp, painter: &egui::Painter, to_scr: &dyn Fn([f64; 2]) -> Pos2) {
    let picked = pick(app, painter.ctx());
    *shown() = picked.clone();
    let Some((_, _, lat)) = picked else { return };
    let lat = live(&lat);
    let color = crate::hr_tokens::EFFECT_GUIDE;
    let (x0, y0, x1, y1) = (lat.rect[0], lat.rect[1], lat.rect[2], lat.rect[3]);
    // Grid lines, through the warp, 8 steps per cell.
    let steps = 8;
    for j in 0..=lat.rows {
        let y = y0 + (y1 - y0) * f64::from(j) / f64::from(lat.rows);
        let n = lat.cols * steps;
        let pts: Vec<Pos2> = (0..=n).map(|k| to_scr(more::lattice_point(&lat, [x0 + (x1 - x0) * f64::from(k) / f64::from(n), y]))).collect();
        painter.add(egui::Shape::line(pts, Stroke::new(1.0, color.gamma_multiply(0.8))));
    }
    for i in 0..=lat.cols {
        let x = x0 + (x1 - x0) * f64::from(i) / f64::from(lat.cols);
        let n = lat.rows * steps;
        let pts: Vec<Pos2> = (0..=n).map(|k| to_scr(more::lattice_point(&lat, [x, y0 + (y1 - y0) * f64::from(k) / f64::from(n)]))).collect();
        painter.add(egui::Shape::line(pts, Stroke::new(1.0, color.gamma_multiply(0.8))));
    }
    let dragged = grab().map(|(i, _, _, _)| i);
    for (i, q) in more::lattice_grid(&lat).iter().enumerate() {
        let c = to_scr(*q);
        let fill = if Some(i) == dragged { color } else { Color32::WHITE };
        painter.rect_filled(egui::Rect::from_center_size(c, egui::vec2(7.0, 7.0)), 1.0, fill);
        painter.rect_stroke(egui::Rect::from_center_size(c, egui::vec2(7.0, 7.0)), 1.0, Stroke::new(1.0, color), egui::StrokeKind::Middle);
    }
}
