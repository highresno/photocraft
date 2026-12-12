//! fork(pixel-effects): Lens Flare's flares, placed and tuned on the image like Field Blur's pins (UPSTREAM.md ›
//! Lens Flare). While the filter's dialog or the live effect's settings window is open:
//!
//! - a click on the image adds a flare (with the selected one's look), and selects it;
//! - drag a flare's dot to move it (Alt-drag moves a copy);
//! - the selected flare shows its size as a dashed circle (an oval when stretched): drag it to
//!   resize; the handles at the ends of its axes stretch it along the angle or across it;
//! - the small ring round its dot is its intensity: drag around it (one turn = 300 %);
//! - the square on a line out of the circle turns its rays, streak and ghost shapes;
//! - the diamond is the optical centre: the ghosts of every flare line up through it;
//! - Delete or Backspace removes the selected flare.
//!
//! [`blur_pins`](super::blur_pins) hands this module its dialog and canvas calls for Lens Flare,
//! so every place that hosts the Blur Gallery pins (the filter dialog, the live effect's window,
//! the Properties panel) hosts these too. Everything lives in the fields, as the command takes
//! them: `flares` (see `photocraft_algo::hr_flare::HrFlare`), `opticalX`, `opticalY`, and the
//! UI-only `__selected`, `__drag` and `__bounds`.

use egui::{Color32, Pos2, Stroke, vec2};
use photocraft_algo::hr_flare::{HrCoating, HrDirt, HrFlare, HrFlareLens, HrFlarePart, HrImageLight, MAX_FLARES};
use photocraft_doc::hr_anim::{FLARE_FIELDS, FLARE_MORE, FX_OPTICAL_X, FX_OPTICAL_Y, IMAGE_FIELDS, flare_slot, image_slot};
use serde_json::{Map, Value, json};

use crate::PhotocraftApp;
use crate::canvas::ViewXform;

pub const COMMAND: &str = "filter.render.hrLensFlare";
/// Screen sizes (points): a flare's dot, how near a press must be to grab something, the
/// intensity ring, the smallest the size circle is drawn, and the rotation handle.
const DOT: f32 = 5.0;
const GRAB: f32 = 9.0;
const RING: f32 = 17.0;
const RING_BAND: f32 = 4.0;
const MIN_CIRCLE: f32 = 34.0;
const HANDLE: f32 = 4.5;
/// How near (points) a press must be to the dashed size circle to scale the flare.
const SIZE_BAND: f32 = 9.0;
/// The intensity range, in %.
const MAX_INTENSITY: f64 = 300.0;

pub fn owns(fields: &Map<String, Value>) -> bool {
    fields.get("__command").and_then(Value::as_str) == Some(COMMAND)
}

pub fn handles(command: &str) -> bool {
    command == COMMAND
}

/// The flares in `fields`, cleaned.
pub fn flares(fields: &Map<String, Value>) -> Vec<HrFlare> {
    let Some(list) = fields.get("flares").and_then(Value::as_array) else { return Vec::new() };
    list.iter().take(MAX_FLARES).filter_map(|v| serde_json::from_value::<HrFlare>(v.clone()).ok()).map(|f| f.clean()).collect()
}

fn set_flares(fields: &mut Map<String, Value>, list: &[HrFlare]) {
    let v: Vec<Value> = list.iter().filter_map(|f| serde_json::to_value(round(f)).ok()).collect();
    fields.insert("flares".into(), Value::Array(v));
}

/// Values rounded as the fields show them, so the params (and the effect's history) stay short.
fn round(f: &HrFlare) -> HrFlare {
    let r = |v: f32, k: f32| (v * k).round() / k;
    HrFlare {
        x: r(f.x, 10000.0),
        y: r(f.y, 10000.0),
        size: r(f.size, 10.0),
        stretch: r(f.stretch, 10.0),
        intensity: r(f.intensity, 10.0),
        angle: r(f.angle, 10.0),
        tint: f.tint.map(|c| r(c, 1000.0)),
        ..f.clone()
    }
}

fn optical(fields: &Map<String, Value>) -> (f64, f64) {
    let n = |k: &str| fields.get(k).and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(0.5).clamp(-4.0, 5.0);
    (n("opticalX"), n("opticalY"))
}

pub fn selected(fields: &Map<String, Value>) -> Option<usize> {
    let n = flares(fields).len();
    fields.get("__selected").and_then(Value::as_u64).map(|i| i as usize).filter(|i| *i < n)
}

fn select(fields: &mut Map<String, Value>, i: Option<usize>) {
    fields.insert("__selected".into(), i.map_or(Value::Null, |i| json!(i)));
}

fn bounds(fields: &Map<String, Value>) -> Option<[f64; 4]> {
    let b = fields.get("__bounds")?.as_array()?;
    let v = |i: usize| b.get(i).and_then(Value::as_f64);
    let r = [v(0)?, v(1)?, v(2)?, v(3)?];
    (r[2] > r[0] && r[3] > r[1]).then_some(r)
}

fn to_doc(b: [f64; 4], x: f64, y: f64) -> [f64; 2] {
    [b[0] + x * (b[2] - b[0]), b[1] + y * (b[3] - b[1])]
}

fn from_doc(b: [f64; 4], d: [f64; 2]) -> (f64, f64) {
    ((d[0] - b[0]) / (b[2] - b[0]), (d[1] - b[1]) / (b[3] - b[1]))
}

/// A flare's size unit in document pixels (as the renderer: a quarter of the shorter side at 100 %).
fn unit(b: [f64; 4], f: &HrFlare) -> f64 {
    (b[2] - b[0]).min(b[3] - b[1]).max(1.0) * 0.25 * f64::from(f.size) / 100.0
}

/// The size circle's screen radius: the flare's halo radius, at least [`MIN_CIRCLE`].
fn circle_radius(b: [f64; 4], f: &HrFlare, xf: &ViewXform) -> f32 {
    ((unit(b, f) * 1.15) as f32 * xf.zoom_x()).max(MIN_CIRCLE)
}

/// fork(pixel-effects): the size oval's screen half-axes: along the flare's angle (the stretch) and across it.
fn oval(b: [f64; 4], f: &HrFlare, xf: &ViewXform) -> (f32, f32) {
    let r = circle_radius(b, f, xf);
    (r * f.stretch / 100.0, r)
}

/// The flare's axes on screen: along its angle and across it.
fn axes(angle: f32) -> (egui::Vec2, egui::Vec2) {
    let (s, co) = angle.to_radians().sin_cos();
    (vec2(co, s), vec2(-s, co))
}

/// How far (points) `at` is from the oval with half-axes `a` (along) and `bb` (across).
fn oval_distance(c: Pos2, a: f32, bb: f32, angle: f32, at: Pos2) -> f32 {
    let (u, v) = axes(angle);
    let q = at - c;
    let (lu, lv) = (q.dot(u), q.dot(v));
    let d = lu.hypot(lv);
    if d < 1e-3 {
        return a.min(bb);
    }
    // The oval's radius in that direction.
    let rho = a * bb / (bb * lu / d).hypot(a * lv / d).max(1e-6);
    (d - rho).abs()
}

/// The stretch handles: the ends of the oval's axes, along the angle (`true`) and across it.
fn stretch_handles(c: Pos2, a: f32, bb: f32, angle: f32) -> [(Pos2, bool); 4] {
    let (u, v) = axes(angle);
    [(c + u * a, true), (c - u * a, true), (c + v * bb, false), (c - v * bb, false)]
}

/// The rotation handle, on a line out of the size oval along the flare's angle.
fn turn_handle(c: Pos2, a: f32, angle: f32) -> Pos2 {
    let (s, co) = angle.to_radians().sin_cos();
    c + vec2(co, s) * (a + 22.0)
}

/// The animatable value slots of the flares in `fields` (see `photocraft_doc::hr_anim::fx_value`).
pub(crate) fn slots(fields: &Map<String, Value>) -> Vec<u16> {
    let n = flares(fields).len();
    let mut v: Vec<u16> = (0..n).flat_map(|i| FLARE_FIELDS.iter().chain(FLARE_MORE.iter()).filter_map(move |f| flare_slot(i, f.key))).collect();
    v.extend([FX_OPTICAL_X, FX_OPTICAL_Y]);
    v.extend(IMAGE_FIELDS.iter().filter_map(|f| image_slot(f.key)));
    v
}

/// A new flare dialog: one Zoom flare up and left of the centre, selected.
pub fn init(app: &mut PhotocraftApp, fields: &mut Map<String, Value>) {
    // fork(artboards): the active artboard is the canvas (UPSTREAM.md › The active artboard is the canvas).
    let bounds = app.session.active().map(|st| (st.doc.id, crate::canvas::hr_canvas::rect(app, &st.doc), st.doc.selection.clone()));
    if let Some((doc, canvas, selection)) = bounds {
        let b = selection.map(|s| app.cached_bounds(u64::MAX - doc.0, &s)).filter(|b| !b.is_empty()).unwrap_or(canvas);
        fields.insert("__bounds".into(), json!([b.x0, b.y0, b.x1, b.y1]));
    }
    if flares(fields).is_empty() {
        reset(fields);
    }
    select(fields, Some(0));
}

/// One Zoom flare, the optical centre in the middle.
pub fn reset(fields: &mut Map<String, Value>) {
    set_flares(fields, &[HrFlare::preset(HrFlareLens::Zoom, 0.3, 0.3)]);
    fields.insert("opticalX".into(), json!(0.5));
    fields.insert("opticalY".into(), json!(0.5));
    select(fields, Some(0));
}

/// A live effect's recorded settings, as the window edits them.
pub(crate) fn adopt_live(fields: &mut Map<String, Value>, b: [f64; 4]) {
    fields.insert("__bounds".into(), json!(b));
    if flares(fields).is_empty() && !fields.get("flares").is_some_and(Value::is_array) {
        reset(fields);
    }
    if selected(fields).is_none() {
        select(fields, (!flares(fields).is_empty()).then_some(0));
    }
}

pub fn remove_selected(fields: &mut Map<String, Value>) -> bool {
    let Some(i) = selected(fields) else { return false };
    let mut list = flares(fields);
    list.remove(i);
    set_flares(fields, &list);
    select(fields, if list.is_empty() { None } else { Some(i.saturating_sub(1)) });
    true
}

/// The dialog body: the selected flare's settings, the flare buttons, the hints and Preview.
pub fn body(ui: &mut egui::Ui, f: &mut Map<String, Value>) {
    let t = crate::theme::Tokens::get(ui.ctx());
    let mut list = flares(f);
    let sel = selected(f);
    ui.horizontal(|ui| {
        let w = crate::widgets::button_width(ui, &["Add Flare", "Duplicate", "Delete"]);
        if crate::widgets::secondary_button(ui, tl!("Add Flare"), w).clicked() && list.len() < MAX_FLARES {
            let base = sel.and_then(|i| list.get(i).cloned()).unwrap_or_default();
            let n = list.len() as f32;
            list.push(HrFlare { x: 0.25 + (n * 0.17).rem_euclid(0.5), y: 0.25 + (n * 0.29).rem_euclid(0.5), ..base });
            set_flares(f, &list);
            select(f, Some(list.len() - 1));
        }
        if crate::widgets::secondary_button(ui, tl!("Duplicate"), w).clicked()
            && let Some(i) = sel
            && let Some(src) = list.get(i).cloned()
            && list.len() < MAX_FLARES
        {
            list.push(HrFlare { x: src.x + 0.05, y: src.y + 0.05, ..src });
            set_flares(f, &list);
            select(f, Some(list.len() - 1));
        }
        if crate::widgets::secondary_button(ui, tl!("Delete"), w).clicked() {
            remove_selected(f);
        }
    });
    ui.add_space(6.0);
    let mut list = flares(f);
    match selected(f).and_then(|i| list.get_mut(i).map(|fl| (i, fl))) {
        Some((i, fl)) => {
            let before = fl.clone();
            let mut lens = fl.lens;
            let options: Vec<(HrFlareLens, &str)> = HrFlareLens::ALL.iter().map(|l| (*l, l.label())).collect();
            ui.horizontal(|ui| {
                ui.label(tl!("Lens"));
                if crate::widgets::dropdown(ui, "hr-flare-lens", tl!("Lens"), &mut lens, &options, 150.0) {
                    // A lens is a preset: its look, keeping where the flare is and how big and bright.
                    *fl = HrFlare {
                        x: fl.x,
                        y: fl.y,
                        size: fl.size,
                        stretch: fl.stretch,
                        intensity: fl.intensity,
                        angle: fl.angle,
                        ..HrFlare::preset(lens, 0.0, 0.0)
                    };
                }
            });
            ui.horizontal(|ui| {
                ui.label(tl!("Tint"));
                let mut srgb = fl.tint.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
                if crate::widgets::color_edit_button_srgb(ui, &mut srgb, &crate::color_picker_ui::title_for(tl!("Flare Tint"))).changed() {
                    fl.tint = srgb.map(|c| f32::from(c) / 255.0);
                }
            });
            let rows: [(&str, &str, &mut f32, std::ops::RangeInclusive<f32>, &str); 4] = [
                ("Size", "size", &mut fl.size, 10.0..=400.0, "%"),
                ("Stretch", "stretch", &mut fl.stretch, 25.0..=400.0, "%"),
                ("Intensity", "intensity", &mut fl.intensity, 0.0..=300.0, "%"),
                ("Angle", "angle", &mut fl.angle, -180.0..=180.0, "°"),
            ];
            for (label, key, v, range, unit) in rows {
                value_row(ui, label, flare_slot(i, key), v, range, unit, false);
            }
            // fork(pixel-effects): each part of the flare is a group its header's box turns off (UPSTREAM.md ›
            // Section headers with on/off); a setting sits in the group it changes most.
            part_section(ui, fl, HrFlarePart::Core, "hr-flare-core", tl!("Core"), false, |ui, fl| {
                value_row(ui, "Core Brightness", flare_slot(i, "core"), &mut fl.core, 0.0..=300.0, "%", false);
                value_row(ui, "Core Size", flare_slot(i, "coreSize"), &mut fl.core_size, 10.0..=400.0, "%", false);
            });
            part_section(ui, fl, HrFlarePart::Glow, "hr-flare-glow", tl!("Glow"), true, |ui, fl| {
                value_row(ui, "Glow", flare_slot(i, "glow"), &mut fl.glow, 0.0..=100.0, "", false);
                value_row(ui, "Halo", flare_slot(i, "halo"), &mut fl.halo, 0.0..=100.0, "", false);
                value_row(ui, "Softness", flare_slot(i, "softness"), &mut fl.softness, 0.0..=100.0, "", false);
            });
            part_section(ui, fl, HrFlarePart::Starburst, "hr-flare-star", tl!("Starburst"), false, |ui, fl| {
                value_row(ui, "Starburst", flare_slot(i, "starburst"), &mut fl.starburst, 0.0..=100.0, "", false);
                value_row(ui, "Starburst Size", flare_slot(i, "starSize"), &mut fl.star_size, 10.0..=400.0, "%", false);
                value_row(ui, "Rays", flare_slot(i, "rays"), &mut fl.rays, 0.0..=48.0, "", true);
                value_row(ui, "Irregularity", flare_slot(i, "irregular"), &mut fl.irregular, 0.0..=100.0, "", false);
            });
            part_section(ui, fl, HrFlarePart::Ghosts, "hr-flare-ghosts", tl!("Ghosts"), false, |ui, fl| {
                value_row(ui, "Ghosts", flare_slot(i, "ghosts"), &mut fl.ghosts, 0.0..=100.0, "", false);
                value_row(ui, "Ghost Count", None, &mut fl.ghost_count, 1.0..=32.0, "", true);
                value_row(ui, "Ghost Size", flare_slot(i, "ghostSize"), &mut fl.ghost_size, 25.0..=400.0, "%", false);
                let options: Vec<(HrCoating, &str)> = HrCoating::ALL.iter().map(|c| (*c, c.label())).collect();
                ui.horizontal(|ui| {
                    ui.label(tl!("Coating"));
                    crate::widgets::dropdown(ui, "hr-flare-coating", tl!("Coating"), &mut fl.coating, &options, 150.0);
                });
                value_row(ui, "Coating Shift", flare_slot(i, "coatingShift"), &mut fl.coating_shift, -100.0..=100.0, "", false);
                value_row(ui, "Chromatic Aberration", flare_slot(i, "chroma"), &mut fl.chroma, 0.0..=100.0, "", false);
            });
            part_section(ui, fl, HrFlarePart::Streak, "hr-flare-streak", tl!("Streak"), false, |ui, fl| {
                value_row(ui, "Streak", flare_slot(i, "streak"), &mut fl.streak, 0.0..=100.0, "", false);
            });
            part_section(ui, fl, HrFlarePart::Aperture, "hr-flare-aperture", tl!("Aperture"), false, |ui, fl| {
                if value_row(ui, "Aperture Blades", None, &mut fl.blades, 0.0..=16.0, "", true) && fl.blades > 0.0 && fl.blades < 3.0 {
                    fl.blades = 3.0;
                }
                value_row(ui, "Blade Roundness", flare_slot(i, "roundness"), &mut fl.roundness, 0.0..=100.0, "", false);
            });
            part_section(ui, fl, HrFlarePart::Dirt, "hr-flare-dirt", tl!("Lens Dirt"), false, |ui, fl| {
                value_row(ui, "Lens Dirt", flare_slot(i, "dirt"), &mut fl.dirt, 0.0..=100.0, "", false);
                let options: Vec<(HrDirt, &str)> = HrDirt::ALL.iter().map(|c| (*c, c.label())).collect();
                ui.horizontal(|ui| {
                    ui.label(tl!("Dirt Type"));
                    crate::widgets::dropdown(ui, "hr-flare-dirt-type", tl!("Dirt Type"), &mut fl.dirt_type, &options, 150.0);
                });
                value_row(ui, "Dirt Scale", flare_slot(i, "dirtScale"), &mut fl.dirt_scale, 25.0..=400.0, "%", false);
                value_row(ui, "Dirt Spread", flare_slot(i, "dirtSpread"), &mut fl.dirt_spread, 0.0..=100.0, "", false);
                value_row(ui, "Variation", None, &mut fl.seed, 0.0..=999.0, "", true);
            });
            if *fl != before {
                set_flares(f, &list);
                select(f, Some(i));
            }
        }
        None => {
            ui.label(egui::RichText::new(tl!("No flare selected")).color(t.text_dim));
        }
    }
    image_light(ui, f);
    ui.add_space(4.0);
    let hint = |ui: &mut egui::Ui, text: &str| ui.add(egui::Label::new(egui::RichText::new(text).color(t.text_dim).size(11.5)).wrap());
    hint(
        ui,
        tl!(
            "Click the image to add a flare. Drag a flare to move it (Alt-drag copies it), the dashed circle to scale it, its round handles to stretch it into an oval along or across its angle (Shift: 10 % steps), the small ring around it to change its intensity, and the square to turn it. Drag the diamond to move the optical centre the ghosts line up with. Delete removes the selected flare."
        ),
    );
    let typing = ui.ctx().memory(|m| m.focused().is_some());
    if !typing && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Delete) || i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace)) {
        remove_selected(f);
        ui.ctx().request_repaint();
    }
    if let Some(mut preview) = f.get("__preview").and_then(Value::as_bool) {
        ui.add_space(4.0);
        crate::widgets::checkbox(ui, &mut preview, tl!("Preview"));
        f.insert("__preview".into(), json!(preview));
    }
}

/// One value slider; `slot` gives it Animation mode's colours and K. `true` when it changed.
fn value_row(ui: &mut egui::Ui, label: &str, slot: Option<u16>, v: &mut f32, range: std::ops::RangeInclusive<f32>, unit: &str, whole: bool) -> bool {
    if let Some(slot) = slot {
        crate::panels::hr_anim::tag_next(ui, crate::panels::hr_anim::fx_tag(ui.ctx(), slot));
    }
    let changed = crate::widgets::slider_row(ui, tl!(label), v, range, unit, None).changed();
    if changed && whole {
        *v = v.round();
    }
    changed
}

/// One of a flare's folding groups, with the header's box turning the group on and off.
fn part_section(ui: &mut egui::Ui, fl: &mut HrFlare, part: HrFlarePart, id: &str, title: &str, open: bool, add: impl FnOnce(&mut egui::Ui, &mut HrFlare)) {
    let mut on = fl.is_on(part);
    if crate::widgets::toggle_section(ui, id, title, Some(&mut on), open, |ui| add(ui, fl)) {
        fl.set_on(part, on);
    }
}

/// Light from Image: flares from the image's own highlights, settings for the whole effect.
fn image_light(ui: &mut egui::Ui, f: &mut Map<String, Value>) {
    let d = HrImageLight::default();
    let num = |f: &Map<String, Value>, k: &str, dv: f32| f.get(k).and_then(Value::as_f64).map_or(dv, |v| v as f32);
    let mut on = f.get("fromImage").and_then(Value::as_bool).unwrap_or(false);
    let was = on;
    // The header's box is the old "Flares from bright parts of the image" check box.
    crate::widgets::toggle_section(ui, "hr-flare-image", tl!("Light from Image"), Some(&mut on), false, |ui| {
        let rows: [(&str, &str, f32); 6] = [
            ("Threshold", "imageThreshold", d.threshold),
            ("Amount", "imageAmount", d.amount),
            ("Bloom", "imageBloom", d.bloom),
            ("Ghosts", "imageGhosts", d.ghosts),
            ("Streak", "imageStreak", d.streak),
            ("Softness", "imageSoftness", d.softness),
        ];
        for (label, key, dv) in rows {
            let mut v = num(f, key, dv);
            if value_row(ui, label, image_slot(key), &mut v, 0.0..=100.0, "", false) {
                f.insert(key.into(), json!((v * 10.0).round() / 10.0));
            }
        }
        let mut lens = f.get("imageLens").and_then(|v| serde_json::from_value::<HrFlareLens>(v.clone()).ok()).unwrap_or(d.lens);
        let lenses: Vec<(HrFlareLens, &str)> = HrFlareLens::ALL.iter().map(|l| (*l, l.label())).collect();
        ui.horizontal(|ui| {
            ui.label(tl!("Lens"));
            if crate::widgets::dropdown(ui, "hr-flare-image-lens", tl!("Lens"), &mut lens, &lenses, 150.0)
                && let Ok(v) = serde_json::to_value(lens)
            {
                f.insert("imageLens".into(), v);
            }
        });
        let mut coating = f.get("imageCoating").and_then(|v| serde_json::from_value::<HrCoating>(v.clone()).ok()).unwrap_or(d.coating);
        let coatings: Vec<(HrCoating, &str)> = HrCoating::ALL.iter().map(|c| (*c, c.label())).collect();
        ui.horizontal(|ui| {
            ui.label(tl!("Coating"));
            if crate::widgets::dropdown(ui, "hr-flare-image-coating", tl!("Coating"), &mut coating, &coatings, 150.0)
                && let Ok(v) = serde_json::to_value(coating)
            {
                f.insert("imageCoating".into(), v);
            }
        });
    });
    if on != was {
        f.insert("fromImage".into(), json!(on));
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Grab {
    Turn(usize),
    Intensity(usize),
    Size(usize),
    /// A stretch handle: along the angle (`true`) or across it.
    Stretch(usize, bool),
    Flare(usize),
    Optical,
    New,
}

fn grab(fields: &Map<String, Value>, xf: &ViewXform, at: Pos2) -> Grab {
    let Some(b) = bounds(fields) else { return Grab::New };
    let list = flares(fields);
    let screen = |d: [f64; 2]| xf.to_screen(d[0] as f32, d[1] as f32);
    let centre = |fl: &HrFlare| screen(to_doc(b, f64::from(fl.x), f64::from(fl.y)));
    if let Some(i) = selected(fields)
        && let Some(fl) = list.get(i)
    {
        let c = centre(fl);
        let (a, r) = oval(b, fl, xf);
        if turn_handle(c, a, fl.angle).distance(at) <= GRAB {
            return Grab::Turn(i);
        }
        if let Some((_, along)) = stretch_handles(c, a, r, fl.angle).into_iter().find(|(h, _)| h.distance(at) <= GRAB) {
            return Grab::Stretch(i, along);
        }
        let d = c.distance(at);
        if d > DOT + 2.0 && (d - RING).abs() <= RING_BAND {
            return Grab::Intensity(i);
        }
        // The dashed oval scales the flare: anywhere on it, a generous band either side.
        if oval_distance(c, a, r, fl.angle, at) <= SIZE_BAND {
            return Grab::Size(i);
        }
    }
    let (ox, oy) = optical(fields);
    let near_flare = list.iter().enumerate().map(|(i, fl)| (i, centre(fl).distance(at))).filter(|(_, d)| *d <= GRAB).min_by(|a, c| a.1.total_cmp(&c.1));
    if let Some((i, _)) = near_flare {
        return Grab::Flare(i);
    }
    if screen(to_doc(b, ox, oy)).distance(at) <= GRAB {
        return Grab::Optical;
    }
    Grab::New
}

/// The pointer on the free image: `over` is where it is, `press` where the primary button is held.
pub(crate) fn canvas_on(f: &mut Map<String, Value>, ctx: &egui::Context, xf: &ViewXform, over: Pos2, press: Option<Pos2>) -> bool {
    let Some(b) = bounds(f) else { return false };
    let (start, down, alt) = ctx.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.modifiers.alt));
    ctx.set_cursor_icon(match grab(f, xf, over) {
        Grab::Turn(_) | Grab::Intensity(_) => egui::CursorIcon::Alias,
        Grab::Size(_) => egui::CursorIcon::ResizeNeSw,
        Grab::Stretch(i, along) => {
            // The resize arrow nearest the axis the handle drags.
            let angle = flares(f).get(i).map_or(0.0, |fl| fl.angle) + if along { 0.0 } else { 90.0 };
            let a = angle.rem_euclid(180.0);
            if !(22.5..157.5).contains(&a) {
                egui::CursorIcon::ResizeHorizontal
            } else if (67.5..112.5).contains(&a) {
                egui::CursorIcon::ResizeVertical
            } else if a < 90.0 {
                egui::CursorIcon::ResizeNwSe
            } else {
                egui::CursorIcon::ResizeNeSw
            }
        }
        Grab::Flare(_) if alt => egui::CursorIcon::Copy,
        Grab::Flare(_) | Grab::Optical => egui::CursorIcon::Grab,
        Grab::New => egui::CursorIcon::Crosshair,
    });
    if !down && press.is_none() {
        f.remove("__drag");
        return true;
    }
    let Some(at) = press else { return true };
    let doc = xf.to_doc(at);
    let mut list = flares(f);
    if start {
        let drag = match grab(f, xf, at) {
            Grab::Turn(i) => json!({"turn": i}),
            Grab::Intensity(i) => {
                let c = list.get(i).map(|fl| to_doc(b, f64::from(fl.x), f64::from(fl.y))).unwrap_or(doc);
                json!({"intensity": i, "angle": (doc[1] - c[1]).atan2(doc[0] - c[0])})
            }
            Grab::Size(i) => {
                // Scale from where the circle was grabbed, so it never jumps.
                let fl = list.get(i).cloned().unwrap_or_default();
                let c = to_doc(b, f64::from(fl.x), f64::from(fl.y));
                json!({"size": i, "d0": (doc[0] - c[0]).hypot(doc[1] - c[1]).max(1e-6), "s0": fl.size})
            }
            Grab::Stretch(i, along) => {
                // Stretch from where the handle was grabbed, so it never jumps.
                let fl = list.get(i).cloned().unwrap_or_default();
                let c = to_doc(b, f64::from(fl.x), f64::from(fl.y));
                json!({"stretch": i, "along": along, "d0": axis_reach(&fl, c, doc, along).max(1e-6), "s0": fl.size, "t0": fl.stretch})
            }
            Grab::Flare(mut i) => {
                if alt
                    && list.len() < MAX_FLARES
                    && let Some(copy) = list.get(i).cloned()
                {
                    list.push(copy);
                    set_flares(f, &list);
                    i = list.len() - 1;
                }
                select(f, Some(i));
                let c = list.get(i).map(|fl| to_doc(b, f64::from(fl.x), f64::from(fl.y))).unwrap_or(doc);
                json!({"flare": i, "dx": c[0] - doc[0], "dy": c[1] - doc[1]})
            }
            Grab::Optical => {
                let (ox, oy) = optical(f);
                let c = to_doc(b, ox, oy);
                json!({"optical": true, "dx": c[0] - doc[0], "dy": c[1] - doc[1]})
            }
            Grab::New if list.len() < MAX_FLARES && (b[0]..=b[2]).contains(&doc[0]) && (b[1]..=b[3]).contains(&doc[1]) => {
                // A new flare takes the selected one's look.
                let base = selected(f).and_then(|i| list.get(i).cloned()).unwrap_or_default();
                let (x, y) = from_doc(b, doc);
                list.push(HrFlare { x: x as f32, y: y as f32, ..base });
                set_flares(f, &list);
                select(f, Some(list.len() - 1));
                json!({"flare": list.len() - 1, "dx": 0.0, "dy": 0.0})
            }
            Grab::New => return true,
        };
        f.insert("__drag".into(), drag);
        ctx.request_repaint();
        return true;
    }
    let Some(drag) = f.get("__drag").cloned() else { return true };
    let index = |key: &str| drag.get(key).and_then(Value::as_u64).map(|i| i as usize);
    let num = |key: &str| drag.get(key).and_then(Value::as_f64).unwrap_or(0.0);
    if drag.get("optical").is_some() {
        let (x, y) = from_doc(b, [doc[0] + num("dx"), doc[1] + num("dy")]);
        let r = |v: f64| ((v * 10000.0).round() / 10000.0).clamp(-4.0, 5.0);
        f.insert("opticalX".into(), json!(r(x)));
        f.insert("opticalY".into(), json!(r(y)));
        ctx.request_repaint();
        return true;
    }
    if let Some(i) = index("flare")
        && let Some(fl) = list.get_mut(i)
    {
        let (x, y) = from_doc(b, [doc[0] + num("dx"), doc[1] + num("dy")]);
        (fl.x, fl.y) = (x as f32, y as f32);
    } else if let Some(i) = index("size")
        && let Some(fl) = list.get_mut(i)
    {
        // The size follows the pointer's distance, in proportion to where the drag began.
        let c = to_doc(b, f64::from(fl.x), f64::from(fl.y));
        let d = (doc[0] - c[0]).hypot(doc[1] - c[1]);
        let (d0, s0) = (num("d0").max(1e-6), drag.get("s0").and_then(Value::as_f64).unwrap_or(f64::from(fl.size)));
        let mut size = s0 * d / d0;
        // Shift scales in steps of 10 %.
        if ctx.input(|i| i.modifiers.shift) {
            size = (size / 10.0).round() * 10.0;
        }
        fl.size = (size as f32).clamp(10.0, 400.0);
    } else if let Some(i) = index("stretch")
        && let Some(fl) = list.get_mut(i)
    {
        // Along the angle: the width (the stretch) follows the pointer, the height stays. Across
        // it: the height (the size) follows, and the stretch makes up so the width stays.
        let c = to_doc(b, f64::from(fl.x), f64::from(fl.y));
        let along = drag.get("along").and_then(Value::as_bool).unwrap_or(true);
        let k = axis_reach(fl, c, doc, along) / num("d0").max(1e-6);
        let (s0, t0) = (num("s0").max(1.0), num("t0").max(1.0));
        let shift = ctx.input(|i| i.modifiers.shift);
        let step = |v: f64| if shift { (v / 10.0).round() * 10.0 } else { v };
        if along {
            fl.stretch = (step(t0 * k) as f32).clamp(25.0, 400.0);
        } else {
            let size = (step(s0 * k) as f32).clamp(10.0, 400.0);
            fl.stretch = ((t0 * s0 / f64::from(size)) as f32).clamp(25.0, 400.0);
            fl.size = size;
        }
    } else if let Some(i) = index("intensity")
        && let Some(fl) = list.get_mut(i)
    {
        // Clockwise raises it; one turn is the whole range.
        let c = to_doc(b, f64::from(fl.x), f64::from(fl.y));
        let a = (doc[1] - c[1]).atan2(doc[0] - c[0]);
        let last = drag.get("angle").and_then(Value::as_f64).unwrap_or(a);
        let turn = (a - last + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
        fl.intensity = (f64::from(fl.intensity) + turn / std::f64::consts::TAU * MAX_INTENSITY).clamp(0.0, MAX_INTENSITY) as f32;
        f.insert("__drag".into(), json!({"intensity": i, "angle": a}));
    } else if let Some(i) = index("turn")
        && let Some(fl) = list.get_mut(i)
    {
        let c = to_doc(b, f64::from(fl.x), f64::from(fl.y));
        let (dx, dy) = (doc[0] - c[0], doc[1] - c[1]);
        if dx.hypot(dy) > 1e-9 {
            let mut a = dy.atan2(dx).to_degrees() as f32;
            // Shift snaps to 15°.
            if ctx.input(|i| i.modifiers.shift) {
                a = (a / 15.0).round() * 15.0;
            }
            fl.angle = a;
        }
    }
    set_flares(f, &list);
    if let Some(i) = ["flare", "size", "stretch", "intensity", "turn"].into_iter().find_map(index) {
        select(f, Some(i));
    }
    ctx.request_repaint();
    true
}

/// How far `doc` lies from the flare's centre `c` along its angle (`along`) or across it, in
/// document pixels.
fn axis_reach(fl: &HrFlare, c: [f64; 2], doc: [f64; 2], along: bool) -> f64 {
    let (s, co) = f64::from(fl.angle).to_radians().sin_cos();
    let (dx, dy) = (doc[0] - c[0], doc[1] - c[1]);
    if along { (dx * co + dy * s).abs() } else { (-dx * s + dy * co).abs() }
}

/// Draw the flares' handles over the image.
pub(crate) fn draw_fields(fields: &Map<String, Value>, painter: &egui::Painter, xf: &ViewXform) {
    let Some(b) = bounds(fields) else { return };
    let sel = selected(fields);
    let (dark, light) = (Stroke::new(3.0, Color32::from_black_alpha(150)), Stroke::new(1.5, Color32::from_white_alpha(235)));
    let handle_stroke = Stroke::new(1.0, Color32::from_black_alpha(180));
    let screen = |d: [f64; 2]| xf.to_screen(d[0] as f32, d[1] as f32);
    let list = flares(fields);
    // The optical centre, with faint lines to each flare (the axis its ghosts lie on).
    let (ox, oy) = optical(fields);
    let o = screen(to_doc(b, ox, oy));
    for fl in &list {
        let c = screen(to_doc(b, f64::from(fl.x), f64::from(fl.y)));
        painter.extend(egui::Shape::dashed_line(&[c, o], Stroke::new(1.0, Color32::from_white_alpha(70)), 4.0, 5.0));
    }
    let diamond = vec![o + vec2(0.0, -7.0), o + vec2(7.0, 0.0), o + vec2(0.0, 7.0), o + vec2(-7.0, 0.0)];
    painter.add(egui::Shape::convex_polygon(diamond.clone(), Color32::from_black_alpha(90), dark));
    painter.add(egui::Shape::closed_line(diamond, light));
    for (i, fl) in list.iter().enumerate() {
        let c = screen(to_doc(b, f64::from(fl.x), f64::from(fl.y)));
        if sel != Some(i) {
            painter.circle_stroke(c, DOT, dark);
            painter.circle_stroke(c, DOT, light);
            continue;
        }
        let (a, r) = oval(b, fl, xf);
        let (u, v) = axes(fl.angle);
        let ring: Vec<Pos2> = (0..=96)
            .map(|n| {
                let t = n as f32 / 96.0 * std::f32::consts::TAU;
                c + u * (a * t.cos()) + v * (r * t.sin())
            })
            .collect();
        painter.add(egui::Shape::closed_line(ring.clone(), dark));
        painter.extend(egui::Shape::dashed_line(&ring, light, 6.0, 4.0));
        // Round handles at the ends of the axes stretch it along or across its angle.
        for (h, _) in stretch_handles(c, a, r, fl.angle) {
            painter.circle(h, HANDLE, Color32::WHITE, handle_stroke);
        }
        // Rotation: a line out of the oval and a square at its end.
        let h = turn_handle(c, a, fl.angle);
        let from = c + u * (a + HANDLE);
        painter.line_segment([from, h], dark);
        painter.line_segment([from, h], light);
        painter.rect(egui::Rect::from_center_size(h, vec2(HANDLE * 2.0, HANDLE * 2.0)), 1.0, Color32::WHITE, handle_stroke, egui::StrokeKind::Middle);
        // Intensity: the arc on the small ring, from the top.
        painter.circle_stroke(c, RING, dark);
        painter.circle_stroke(c, RING, Stroke::new(1.0, Color32::from_white_alpha(140)));
        let frac = (f64::from(fl.intensity) / MAX_INTENSITY) as f32;
        if frac > 0.0 {
            let steps = (frac * 64.0).ceil().max(1.0) as usize;
            let arc: Vec<Pos2> = (0..=steps)
                .map(|n| {
                    let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * frac * n as f32 / steps as f32;
                    c + vec2(a.cos(), a.sin()) * RING
                })
                .collect();
            painter.add(egui::Shape::line(arc.clone(), Stroke::new(4.5, Color32::from_black_alpha(150))));
            painter.add(egui::Shape::line(arc, Stroke::new(2.5, Color32::WHITE)));
        }
        painter.circle(c, DOT, Color32::WHITE, handle_stroke);
    }
}
