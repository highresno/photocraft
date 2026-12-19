//! fork(colour): the Color Picker as a compact popover (UPSTREAM.md › Compact color picker).
//!
//! Every place that opens the Color Picker (foreground/background, type, layer styles, fills,
//! strokes, gradient stops, other dialogs' colour fields) shows this body instead of Photoshop's
//! large dialog. The state and OK/Cancel plumbing are the parent module's (`color` plus the kept
//! HSB/Lab/CMYK values), so every caller keeps working; only the face changes, in this one file.
//!
//! No title. Top to bottom: the foreground/background chips (only when the picker edits a tool
//! colour; click one to edit it, swap, black and white); tabs Square (field, H, S and B tracks)
//! and Values (a wheel over every number, without the value row and swatches), and the eyedropper icon (the image samples only while it is on);
//! a value field that cycles HEX, RGB, HSL and OKLCH with a copy button; the Swatches panel's
//! folders (the same open folder as the panel) with a + that adds the colour to that folder;
//! Cancel / OK. A press outside closes it and keeps the colour (`dialogs.rs`).
//! The face below the chips ([`face`]) is the same everywhere a colour is picked, not only in
//! this dialog: the Color panel, beside the brush picker and in a shape's Fill/Stroke box show it
//! live through [`super::hr_live`] (Magnus 2026-12-17: one colour picker, always, everywhere).

use egui::{Color32, Mesh, Rect, Sense, Stroke, StrokeKind, pos2, vec2};
use photocraft_color::convert::{hsb_to_rgb, linear_to_srgb, srgb_to_linear};
use serde_json::{Map, Value, json};

use super::{Keep, c32, current, field_color, grid_mesh, hex, locate, parse_hex, set_rgb, slider_color};
use crate::PhotocraftApp;
use crate::theme::Tokens;
use crate::widgets;

/// Inner width of the popover.
pub const WIDTH: f32 = 272.0;
const FIELD_H: f32 = 150.0;
const TRACK_H: f32 = 14.0;
const TILE: f32 = 22.0;
const GAP: f32 = 5.0;

const TABS: [(&str, &str); 2] = [("square", "Square"), ("values", "Values")];
const FORMATS: [&str; 4] = ["HEX", "RGB", "HSL", "OKLCH"];

fn tab_id() -> egui::Id {
    egui::Id::unique("hr-color-popover-tab")
}
fn format_id() -> egui::Id {
    egui::Id::unique("hr-color-popover-format")
}

/// The picker edits a tool colour (so the foreground/background chips apply).
fn tool_target(f: &Map<String, Value>) -> Option<&str> {
    f.get("__colorPicker").and_then(Value::as_str).filter(|t| *t == "foreground" || *t == "background")
}

fn other(target: &str) -> &'static str {
    if target == "foreground" { "background" } else { "foreground" }
}

fn tool_rgb(app: &PhotocraftApp, target: &str) -> [f32; 3] {
    let c = if target == "background" { app.session.tools.background } else { app.session.tools.foreground };
    [c[0], c[1], c[2]]
}

/// The pending colour of the tool colour the picker is not editing right now.
fn other_rgb(app: &PhotocraftApp, f: &Map<String, Value>, target: &str) -> [f32; 3] {
    f.get("__hrOther").and_then(Value::as_str).and_then(parse_hex).unwrap_or_else(|| tool_rgb(app, other(target)))
}

/// Edit the other tool colour: what was being edited waits in `__hrOther` until OK.
fn switch_target(app: &PhotocraftApp, f: &mut Map<String, Value>, to: &str) {
    let Some(from) = tool_target(f).map(str::to_string) else { return };
    if from == to {
        return;
    }
    let now = current(f).rgb;
    let next = other_rgb(app, f, &from);
    f.insert("__hrOther".into(), json!(hex(now)));
    f.insert("__colorPicker".into(), json!(to));
    let label = if to == "background" { "Color Picker (Background Color)" } else { "Color Picker (Foreground Color)" };
    f.insert("__label".into(), json!(label));
    f.insert("__orig".into(), json!(hex(tool_rgb(app, to))));
    f.remove("__origCmyk");
    set_rgb(f, next, Keep::Nothing);
}

/// What the swatch row asked for: take a colour (`alt`: as the other tool colour), or add the
/// current colour to the folder shown.
pub(crate) enum RowEvent {
    Take([f32; 3], bool),
    Add(String),
}

/// The face every colour picker shows, in a dialog or not ([`super::hr_live`]): the tabs, then
/// Square (field, tracks, value field, swatch row) or Values (wheel and every number).
pub(crate) struct Face<'a> {
    /// The swatch library the row shows.
    pub lib: &'a crate::paint_picker::Library,
    /// The Swatches panel's open folder, shown first.
    pub open: &'a str,
    pub width: f32,
    /// The image-eyedropper icon (only a dialog can sample the image).
    pub pipette: bool,
    /// The swatch row's + tile.
    pub can_add: bool,
}

/// Draw [`Face`] on picker state `f`, editing it in place.
pub(crate) fn face(ui: &mut egui::Ui, f: &mut Map<String, Value>, face: &Face) -> Option<RowEvent> {
    let t = Tokens::get(ui.ctx());
    let tab = mode_row(ui, f, face.pipette, face.width);
    if tab == "values" {
        // A wheel on top and every number under it; no value row or swatches (the grid has #).
        values(ui, f, face.width);
        return None;
    }
    square(ui, f, face.width);
    value_row(ui, f, face.width);
    crate::widgets::hairline(ui);
    swatch_row(ui, f, &t, face)
}

/// Add the picker's colour (with its inks when picked as CMYK) to swatch folder `folder`.
pub(crate) fn add_swatch(app: &mut PhotocraftApp, f: &Map<String, Value>, folder: &str) {
    let color = if let Some(c) = super::picked_cmyk(f) { json!({"model": "cmyk", "values": c.map(|v| v * 100.0)}) } else { json!(hex(current(f).rgb)) };
    if let Some(r) = crate::preset_panels::run(app, "swatches.add", json!({"color": color, "group": folder})) {
        let name = r["name"].as_str().unwrap_or_default().to_string();
        app.ui.presets_ui.hr_swatch_open = folder.to_string();
        app.ui.status_error = false;
        app.ui.status = crate::i18n::fmt(tl!("Added swatch {name}"), &[("name", &name)]);
    }
}

/// The popover's body. `Some(true)` confirms, `Some(false)` cancels.
pub fn body(app: &mut PhotocraftApp, ui: &mut egui::Ui, f: &mut Map<String, Value>) -> Option<bool> {
    ui.set_width(WIDTH);
    ui.spacing_mut().item_spacing = vec2(6.0, 10.0);
    let t = Tokens::get(ui.ctx());
    top_row(app, ui, f, &t);
    let lib = crate::paint_picker::library(&app.session, ui.ctx());
    let open = app.ui.presets_ui.hr_swatch_open.clone();
    super::hr_live::remember_folder(ui.ctx(), &open);
    match face(ui, f, &Face { lib: &lib, open: &open, width: WIDTH, pipette: true, can_add: true }) {
        // Alt/Ctrl-click sets the background, as in the Swatches panel.
        Some(RowEvent::Take(rgb, true)) if tool_target(f) == Some("foreground") => {
            f.insert("__hrOther".into(), json!(hex(rgb)));
        }
        Some(RowEvent::Take(rgb, _)) => set_rgb(f, rgb, Keep::Nothing),
        Some(RowEvent::Add(folder)) => add_swatch(app, f, &folder),
        None => {}
    }
    let mut outcome = None;
    ui.add_space(2.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if widgets::primary_button(ui, tl!("OK"), 72.0).clicked() {
            outcome = Some(true);
        }
        if widgets::secondary_button(ui, tl!("Cancel"), 72.0).clicked() {
            outcome = Some(false);
        }
    });
    outcome
}

/// The foreground/background chips (background behind, to the lower right), the one being edited
/// ringed. Returns the chip clicked.
pub(crate) fn chip_pair(ui: &mut egui::Ui, t: &Tokens, fg: [f32; 3], bg: [f32; 3], editing_bg: bool) -> Option<&'static str> {
    let (area, _) = ui.allocate_exact_size(vec2(46.0, 44.0), Sense::hover());
    let back = Rect::from_min_size(area.min + vec2(16.0, 14.0), vec2(30.0, 30.0));
    let front = Rect::from_min_size(area.min, vec2(30.0, 30.0));
    let mut chosen = None;
    for (r, c, which, label) in [(back, bg, "background", tl!("Background color")), (front, fg, "foreground", tl!("Foreground color"))] {
        let on = editing_bg == (which == "background");
        let resp = ui.interact(r, ui.scope_id().with(("hr-chip", which)), Sense::click());
        let p = ui.painter();
        p.rect_filled(r.expand(2.0), t.radius, t.card);
        p.rect_filled(r, t.radius, c32(c));
        let ring = if on { Stroke::new(2.0, t.accent) } else { Stroke::new(1.0, t.field_border) };
        p.rect_stroke(r, t.radius, ring, StrokeKind::Outside);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, label));
        if resp.on_hover_text(tl!("Click to edit this color")).clicked() {
            chosen = Some(which);
        }
    }
    chosen
}

/// The "Editing foreground/background" label and the colour's hex under it.
pub(crate) fn editing_label(ui: &mut egui::Ui, t: &Tokens, editing_bg: bool, rgb: [f32; 3]) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let who = if editing_bg { tl!("Editing background") } else { tl!("Editing foreground") };
        ui.label(egui::RichText::new(who).size(11.5).color(t.text_dim));
        ui.label(egui::RichText::new(hex(rgb).to_uppercase()).monospace().size(12.5).color(t.text));
    });
}

/// Swap and default black/white at the right end of a row: (swap clicked, default clicked).
pub(crate) fn swap_default(ui: &mut egui::Ui, t: &Tokens) -> (bool, bool) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let swap = crate::icons::button(ui, "arrow-left-right", 26.0, false, tl!("Switch Foreground and Background Colors (X)")).clicked();
        let default = default_colors_button(ui, t).clicked();
        (swap, default)
    })
    .inner
}

/// Foreground/background chips (tool colours only), the editing label and the new/current chip.
fn top_row(app: &PhotocraftApp, ui: &mut egui::Ui, f: &mut Map<String, Value>, t: &Tokens) {
    let rgb = current(f).rgb;
    let target = tool_target(f).map(str::to_string);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let Some(target) = &target else {
            ui.label(egui::RichText::new(hex(rgb).to_uppercase()).monospace().size(12.5).color(t.text));
            return;
        };
        let (fg, bg) = if target == "foreground" { (rgb, other_rgb(app, f, target)) } else { (other_rgb(app, f, target), rgb) };
        if let Some(to) = chip_pair(ui, t, fg, bg, target == "background") {
            switch_target(app, f, to);
        }
        editing_label(ui, t, tool_target(f) == Some("background"), current(f).rgb);
        let (swap, default) = swap_default(ui, t);
        // fork(colour): D and X work while the picker is open too (UPSTREAM.md › Compact color picker).
        let (swap, default) = (swap || key_pressed(app, ui.ctx(), "tools.swapColors"), default || key_pressed(app, ui.ctx(), "tools.defaultColors"));
        let target = tool_target(f).unwrap_or("foreground").to_string();
        if swap {
            let now = current(f).rgb;
            let o = other_rgb(app, f, &target);
            f.insert("__hrOther".into(), json!(hex(now)));
            set_rgb(f, o, Keep::Nothing);
        }
        if default {
            let (mine, theirs) = if target == "foreground" { ([0.0; 3], [1.0; 3]) } else { ([1.0; 3], [0.0; 3]) };
            f.insert("__hrOther".into(), json!(hex(theirs)));
            set_rgb(f, mine, Keep::Nothing);
        }
    });
}

/// The shortcut of `id` (D / X, or what Keyboard Shortcuts set) pressed, outside a text field.
fn key_pressed(app: &PhotocraftApp, ctx: &egui::Context, id: &str) -> bool {
    if ctx.text_edit_focused() {
        return false;
    }
    crate::shortcuts::effective_shortcut(app, id, crate::shortcuts::default_shortcut(id).as_deref())
        .and_then(|s| crate::shortcuts::parse(&s))
        .is_some_and(|sc| crate::shortcuts::consume(ctx, &sc))
}

/// Black and white: two small overlapping squares.
fn default_colors_button(ui: &mut egui::Ui, t: &Tokens) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r, t.radius_sm, t.hover);
    }
    let a = Rect::from_min_size(r.center() - vec2(7.0, 7.0), vec2(9.0, 9.0));
    let b = Rect::from_min_size(r.center() - vec2(2.0, 2.0), vec2(9.0, 9.0));
    let p = ui.painter();
    p.rect_filled(b, 2.0, Color32::WHITE);
    p.rect_stroke(b, 2.0, Stroke::new(1.0, t.icon), StrokeKind::Inside);
    p.rect_filled(a, 2.0, Color32::BLACK);
    p.rect_stroke(a, 2.0, Stroke::new(1.0, t.icon), StrokeKind::Inside);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tl!("Default Foreground and Background Colors (D)")));
    resp.on_hover_text(tl!("Default Foreground and Background Colors (D)"))
}

/// Segmented mode tabs and (with `pipette`) the image eyedropper. Returns the active tab
/// (remembered).
fn mode_row(ui: &mut egui::Ui, f: &mut Map<String, Value>, pipette: bool, w: f32) -> String {
    let t = Tokens::get(ui.ctx());
    let mut tab: String = ui.ctx().data_mut(|d| d.get_persisted::<String>(tab_id())).unwrap_or_else(|| "square".into());
    ui.allocate_ui_with_layout(vec2(w, 28.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        let (bar, _) = ui.allocate_exact_size(vec2(TABS.len() as f32 * 32.0 + 4.0, 28.0), Sense::hover());
        ui.painter().rect_filled(bar, 14.0, t.field);
        for (i, (key, label)) in TABS.iter().enumerate() {
            let r = Rect::from_min_size(bar.min + vec2(2.0 + i as f32 * 32.0, 2.0), vec2(32.0, 24.0));
            let resp = ui.interact(r, ui.scope_id().with(("hr-tab", *key)), Sense::click());
            let on = tab == *key;
            if on {
                ui.painter().rect_filled(r, 12.0, t.card);
            } else if resp.hovered() {
                ui.painter().rect_filled(r, 12.0, t.hover);
            }
            let ink = if on { t.text } else { t.text_dim };
            match *key {
                "square" => crate::icons::paint(ui, r, "square", 15.0, ink),
                _ => {
                    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, "#", egui::FontId::monospace(14.0), ink);
                }
            }
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, tl!(label)));
            if resp.on_hover_text(tl!(label)).clicked() {
                tab = (*key).to_string();
                ui.ctx().data_mut(|d| d.insert_persisted(tab_id(), tab.clone()));
            }
        }
        if !pipette {
            return;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // The image is the eyedropper only after this is clicked (one sample, then off).
            let armed = eyedrop_armed(f);
            if crate::icons::button(ui, "pipette", 26.0, armed, tl!("Pick a color from the image")).clicked() {
                f.insert("__hrEyedrop".into(), json!(!armed));
            }
        });
    });
    tab
}

/// A horizontal track painted by `color(x)`, with a round thumb at `value`. Returns a new value
/// while pressed or dragged.
fn track(ui: &mut egui::Ui, id: egui::Id, width: f32, value: f32, color: impl Fn(f32) -> [f32; 3]) -> Option<f32> {
    let t = Tokens::get(ui.ctx());
    let (r, _) = ui.allocate_exact_size(vec2(width, TRACK_H + 4.0), Sense::hover());
    let bar = Rect::from_center_size(r.center(), vec2(width - TRACK_H, TRACK_H));
    let resp = ui.interact(r, id, Sense::click_and_drag());
    let p = ui.painter();
    p.circle_filled(bar.left_center(), TRACK_H / 2.0, c32(color(0.0)));
    p.circle_filled(bar.right_center(), TRACK_H / 2.0, c32(color(1.0)));
    p.add(grid_mesh(bar, 48, |x, _| color(x)));
    let x = bar.left() + value.clamp(0.0, 1.0) * bar.width();
    p.circle_filled(pos2(x, bar.center().y), 8.0, c32(color(value)));
    p.circle_stroke(pos2(x, bar.center().y), 8.0, Stroke::new(2.0, Color32::WHITE));
    p.circle_stroke(pos2(x, bar.center().y), 9.0, Stroke::new(1.0, t.shadow));
    widgets::pick_pos(&resp).map(|pt| ((pt.x - bar.left()) / bar.width()).clamp(0.0, 1.0))
}

fn marker(p: &egui::Painter, at: egui::Pos2, fill: [f32; 3]) {
    p.circle_filled(at, 6.0, c32(fill));
    p.circle_stroke(at, 6.0, Stroke::new(2.0, Color32::WHITE));
    p.circle_stroke(at, 7.0, Stroke::new(1.0, Color32::from_black_alpha(150)));
}

/// The 2D field for the chosen component (`__mode`, H by default: saturation across, brightness
/// up) with its component as a horizontal track below.
fn square(ui: &mut egui::Ui, f: &mut Map<String, Value>, w: f32) {
    let t = Tokens::get(ui.ctx());
    let mode = f.get("__mode").and_then(Value::as_str).unwrap_or("h").to_string();
    let now = current(f);
    let (rgb, hsv, lab) = (now.rgb, now.hsv, now.lab);
    let (fx, fy, fz) = locate(&mode, hsv, rgb, lab);
    let (field, resp) = ui.allocate_exact_size(vec2(w, FIELD_H), Sense::click_and_drag());
    ui.painter().add(grid_mesh(field, 32, |x, y| field_color(&mode, fz, x, y)));
    ui.painter().rect_stroke(field, 4.0, Stroke::new(1.0, t.field_border), StrokeKind::Inside);
    let at = pos2(field.left() + fx * field.width(), field.top() + fy * field.height());
    marker(&ui.painter().with_clip_rect(field.expand(1.0)), at, rgb);
    if let Some(p) = widgets::pick_pos(&resp) {
        let (x, y) = (((p.x - field.left()) / field.width()).clamp(0.0, 1.0), ((p.y - field.top()) / field.height()).clamp(0.0, 1.0));
        let c = field_color(&mode, fz, x, y);
        let keep = match mode.as_str() {
            "h" => Keep::Hsv([fz * 360.0, x, 1.0 - y]),
            "s" => Keep::Hsv([x * 360.0, fz, 1.0 - y]),
            "v" => Keep::Hsv([x * 360.0, 1.0 - y, fz]),
            m => super::field_lab(m, fz, x, y).map_or(Keep::Nothing, Keep::Lab),
        };
        set_rgb(f, c, keep);
    }
    if let Some(z) = track(ui, ui.scope_id().with("hr-square-track"), w, fz, |z| slider_color(&mode, z, hsv, rgb, lab)) {
        let h = match mode.as_str() {
            "h" => Some([z * 360.0, hsv[1], hsv[2]]),
            "s" => Some([hsv[0], z, hsv[2]]),
            "v" => Some([hsv[0], hsv[1], z]),
            _ => None,
        };
        match (h, super::slider_lab(&mode, z, lab)) {
            (Some(h), _) => set_rgb(f, hsb_to_rgb(h), Keep::Hsv(h)),
            (None, Some(l)) => set_rgb(f, super::lab_rgb(l), Keep::Lab(l)),
            (None, None) => set_rgb(f, slider_color(&mode, z, hsv, rgb, lab), Keep::Nothing),
        }
    }
    // With hue on the track, saturation and brightness get their own tracks below it.
    if mode == "h" {
        let hsv = current(f).hsv;
        for i in 1..3 {
            let with = |z: f32| {
                let mut h = hsv;
                if let Some(c) = h.get_mut(i) {
                    *c = z;
                }
                h
            };
            let v = hsv.get(i).copied().unwrap_or(0.0);
            if let Some(z) = track(ui, ui.scope_id().with(("hr-square-sb", i)), w, v, |z| hsb_to_rgb(with(z))) {
                let h = with(z);
                set_rgb(f, hsb_to_rgb(h), Keep::Hsv(h));
            }
        }
    }
}

/// The picker's eyedropper icon is on: a press on the image samples it.
pub fn eyedrop_armed(f: &Map<String, Value>) -> bool {
    f.get("__hrEyedrop").and_then(Value::as_bool) == Some(true)
}

/// An HSB disc (hue around, saturation outwards) `side` points wide with brightness as a track
/// below, `width` wide. Returns the new HSB while pressed or dragged.
pub fn wheel_hsv(ui: &mut egui::Ui, id: egui::Id, hsv: [f32; 3], side: f32, width: f32) -> Option<[f32; 3]> {
    let (row, _) = ui.allocate_exact_size(vec2(width, side), Sense::hover());
    let disc = Rect::from_center_size(row.center(), vec2(side, side));
    let resp = ui.interact(disc, id.with("disc"), Sense::click_and_drag());
    let (c, rad) = (disc.center(), side / 2.0);
    let mut m = Mesh::default();
    const SEG: usize = 72;
    const RINGS: usize = 8;
    for k in 0..=RINGS {
        let s = k as f32 / RINGS as f32;
        for i in 0..=SEG {
            let a = i as f32 / SEG as f32 * std::f32::consts::TAU;
            m.colored_vertex(c + vec2(a.sin(), -a.cos()) * rad * s, c32(hsb_to_rgb([a.to_degrees(), s, hsv[2]])));
        }
    }
    let w = (SEG + 1) as u32;
    for k in 0..RINGS as u32 {
        for i in 0..SEG as u32 {
            let a = k * w + i;
            m.add_triangle(a, a + 1, a + w + 1);
            m.add_triangle(a, a + w + 1, a + w);
        }
    }
    ui.painter().add(m);
    let ang = hsv[0].to_radians();
    marker(ui.painter(), c + vec2(ang.sin(), -ang.cos()) * rad * hsv[1].clamp(0.0, 1.0), hsb_to_rgb(hsv));
    let mut out = None;
    if let Some(p) = widgets::pick_pos(&resp) {
        let d = p - c;
        out = Some([d.x.atan2(-d.y).to_degrees().rem_euclid(360.0), (d.length() / rad).clamp(0.0, 1.0), hsv[2]]);
    }
    if let Some(z) = track(ui, id.with("v"), width, hsv[2], |z| hsb_to_rgb([hsv[0], hsv[1], z])) {
        out = Some([hsv[0], hsv[1], z]);
    }
    out
}

/// Every number at once (HSB, RGB, Lab, CMYK, hex), as in Photoshop's dialog; the radio picks
/// what the square shows. Only Web Colors lives here too.
fn values(ui: &mut egui::Ui, f: &mut Map<String, Value>, w: f32) {
    let mode = f.get("__mode").and_then(Value::as_str).unwrap_or("h").to_string();
    // The dialog's own fields focus the hex box the first time they show; in a popover that
    // would steal the keyboard every time this tab opens.
    f.insert("__focused".into(), json!(true));
    let hsv = current(f).hsv;
    if let Some(n) = wheel_hsv(ui, ui.scope_id().with("hr-values-wheel"), hsv, 140.0, w) {
        set_rgb(f, hsb_to_rgb(n), Keep::Hsv(n));
    }
    let now = current(f);
    super::fields(ui, f, &mode, &now);
    ui.horizontal(|ui| {
        let mut web = f.get("__webOnly").and_then(Value::as_bool).unwrap_or(false);
        if widgets::checkbox(ui, &mut web, tl!("Only Web Colors")).changed() {
            f.insert("__webOnly".into(), json!(web));
            set_rgb(f, current(f).rgb, Keep::Nothing);
        }
        if let Some(near) = super::out_of_gamut(current(f).rgb) {
            let t = Tokens::get(ui.ctx());
            let r = ui.add(egui::Button::new(egui::RichText::new(tl!("Out of print gamut")).size(11.5).color(t.warning)).frame(false));
            if r.on_hover_text(tl!("Out of gamut for printing: click for the nearest printable color")).clicked() {
                set_rgb(f, near, Keep::Nothing);
            }
        }
    });
}

// ------------------------------------------------------------------ value field

fn oklch(rgb: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = rgb.map(|c| srgb_to_linear(c.clamp(0.0, 1.0)));
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    let ll = 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s;
    let a = 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s;
    let bb = 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s;
    [ll, a.hypot(bb), bb.atan2(a).to_degrees().rem_euclid(360.0)]
}

fn from_oklch([ll, c, h]: [f32; 3]) -> [f32; 3] {
    let (a, b) = (c * h.to_radians().cos(), c * h.to_radians().sin());
    let l = (ll + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m = (ll - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s = (ll - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    let lin = [
        4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
        -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
        -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
    ];
    lin.map(|v| linear_to_srgb(v.clamp(0.0, 1.0)).clamp(0.0, 1.0))
}

fn hsl(rgb: [f32; 3]) -> [f32; 3] {
    let (mx, mn) = (rgb[0].max(rgb[1]).max(rgb[2]), rgb[0].min(rgb[1]).min(rgb[2]));
    let l = (mx + mn) / 2.0;
    let d = mx - mn;
    let s = if d <= f32::EPSILON { 0.0 } else { d / (1.0 - (2.0 * l - 1.0).abs()).max(f32::EPSILON) };
    [photocraft_color::convert::rgb_to_hsb(rgb)[0], s.clamp(0.0, 1.0), l]
}

fn from_hsl([h, s, l]: [f32; 3]) -> [f32; 3] {
    let v = l + s * l.min(1.0 - l);
    let sv = if v <= f32::EPSILON { 0.0 } else { 2.0 * (1.0 - l / v) };
    hsb_to_rgb([h, sv.clamp(0.0, 1.0), v.clamp(0.0, 1.0)])
}

fn format(rgb: [f32; 3], fmt: usize) -> String {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    match fmt {
        1 => format!("{}, {}, {}", q(rgb[0]), q(rgb[1]), q(rgb[2])),
        2 => {
            let [h, s, l] = hsl(rgb);
            format!("{:.0}, {:.0}%, {:.0}%", h, s * 100.0, l * 100.0)
        }
        3 => {
            let [l, c, h] = oklch(rgb);
            format!("{l:.2} {c:.3} {h:.0}")
        }
        _ => hex(rgb).to_uppercase(),
    }
}

/// Parse typed text in format `fmt`; `None` keeps the last good colour.
fn parse(text: &str, fmt: usize) -> Option<[f32; 3]> {
    if fmt == 0 {
        let h = text.trim().trim_start_matches('#');
        let six: String = if h.len() == 3 { h.chars().flat_map(|c| [c, c]).collect() } else { h.to_string() };
        return parse_hex(&six);
    }
    let n: Vec<f32> = text
        .split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<f32>().ok())
        .filter(|v| v.is_finite())
        .collect();
    let (a, b, c) = (*n.first()?, *n.get(1)?, *n.get(2)?);
    Some(match fmt {
        1 => [a, b, c].map(|v| (v / 255.0).clamp(0.0, 1.0)),
        2 => from_hsl([a.rem_euclid(360.0), (b / 100.0).clamp(0.0, 1.0), (c / 100.0).clamp(0.0, 1.0)]),
        _ => from_oklch([if a > 1.0 { a / 100.0 } else { a }.clamp(0.0, 1.0), b.clamp(0.0, 0.5), c.rem_euclid(360.0)]),
    })
}

/// Format button (cycles HEX, RGB, HSL, OKLCH), the value, and Copy.
fn value_row(ui: &mut egui::Ui, f: &mut Map<String, Value>, w: f32) {
    let t = Tokens::get(ui.ctx());
    let mut fmt: usize = ui.ctx().data_mut(|d| d.get_persisted::<usize>(format_id())).unwrap_or(0).min(FORMATS.len() - 1);
    let rgb = current(f).rgb;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let name = FORMATS.get(fmt).copied().unwrap_or("HEX");
        let b = ui.add_sized(vec2(56.0, 26.0), egui::Button::new(egui::RichText::new(name).size(11.5).strong()).fill(t.field).corner_radius(t.radius_sm));
        if b.on_hover_text(tl!("Click to change the format")).clicked() {
            fmt = (fmt + 1) % FORMATS.len();
            ui.ctx().data_mut(|d| d.insert_persisted(format_id(), fmt));
        }
        let id = ui.scope_id().with(("hr-value", fmt));
        let focused = ui.memory(|m| m.has_focus(id));
        let shown = format(rgb, fmt);
        let mut text = if focused { ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| shown.clone()) } else { shown.clone() };
        let r = widgets::text_field_ex(ui, id, &mut text, "", w - 56.0 - 26.0 - 12.0, true, Some(32)).accessible_name(tl!("Color value"));
        if r.has_focus() {
            ui.data_mut(|d| d.insert_temp(id, text.clone()));
        } else {
            ui.data_mut(|d| d.remove::<String>(id));
        }
        if r.changed()
            && let Some(c) = parse(&text, fmt)
            && hex(c) != hex(rgb)
        {
            set_rgb(f, c, Keep::Nothing);
        }
        if crate::icons::button(ui, "copy", 26.0, false, tl!("Copy value")).clicked() {
            ui.ctx().copy_text(shown);
        }
    });
}

// ------------------------------------------------------------------ swatches

/// The swatch folder shown (picked in the row's menu, else the Swatches panel's open one, else the
/// first), as a row of tiles: a click takes the colour (Alt/Ctrl: as the other tool colour), +
/// adds the colour to this folder. The folder picked here is kept in `__hrFolder`.
fn swatch_row(ui: &mut egui::Ui, f: &mut Map<String, Value>, t: &Tokens, face: &Face) -> Option<RowEvent> {
    let groups = &face.lib.swatches;
    if groups.is_empty() {
        return None;
    }
    let has = |n: &str| groups.iter().any(|g| g.name == n);
    let picked = f.get("__hrFolder").and_then(Value::as_str).filter(|n| has(n)).map(str::to_string);
    let mut folder = picked.or_else(|| has(face.open).then(|| face.open.to_string())).or_else(|| groups.first().map(|g| g.name.clone())).unwrap_or_default();
    let w = face.width;
    ui.allocate_ui_with_layout(vec2(w, 26.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (icon, _) = ui.allocate_exact_size(vec2(16.0, 26.0), Sense::hover());
        crate::icons::paint(ui, icon, "folder", 15.0, t.text_dim);
        let options: Vec<(String, &str)> = groups.iter().map(|g| (g.name.clone(), g.name.as_str())).collect();
        if widgets::dropdown(ui, "hr-cp-folder", tl!("Swatch folder"), &mut folder, &options, w - 22.0 - 70.0) {
            f.insert("__hrFolder".into(), json!(folder));
        }
        let count = groups.iter().find(|g| g.name == folder).map_or(0, |g| g.items.len());
        let n = crate::i18n::trn(crate::i18n::current(), count as u64, "{n} color", "{n} colors");
        ui.label(egui::RichText::new(crate::i18n::fmt(&n, &[("n", &count.to_string())])).size(11.5).color(t.text_dim));
    });
    let items: &[(String, Color32, [f32; 3])] = groups.iter().find(|g| g.name == folder).map_or(&[], |g| g.items.as_slice());
    let now = hex(current(f).rgb);
    let per_row = ((w + GAP) / (TILE + GAP)).floor().max(1.0) as usize;
    let total = items.len() + usize::from(face.can_add);
    let rows = total.div_ceil(per_row).max(1);
    let (area, _) = ui.allocate_exact_size(vec2(w, rows as f32 * (TILE + GAP) - GAP), Sense::hover());
    let mut out = None;
    for k in 0..total {
        let (x, y) = ((k % per_row) as f32, (k / per_row) as f32);
        let r = Rect::from_min_size(area.min + vec2(x * (TILE + GAP), y * (TILE + GAP)), vec2(TILE, TILE));
        let id = ui.scope_id().with(("hr-tile", k));
        match items.get(k) {
            Some((name, c, rgb)) => {
                let resp = crate::widgets::hr_swatch_cell::cell(ui, id, r, r, *c, name, crate::widgets::hr_swatch_cell::radius(TILE), hex(*rgb) == now, false);
                let alt = ui.input(|i| i.modifiers.alt || i.modifiers.command);
                if crate::widgets::hr_swatch_cell::tip(resp, name, &hex(*rgb)).clicked() {
                    out = Some(RowEvent::Take(*rgb, alt));
                }
            }
            None => {
                if crate::widgets::hr_swatch_cell::add_tile(ui, id, r, tl!("Add this color to the folder")).clicked() {
                    out = Some(RowEvent::Add(folder.clone()));
                }
            }
        }
    }
    out
}

/// OK with the foreground/background chips: the other tool colour the person changed in the
/// popover goes into the same `tools.setColors` call.
pub fn other_param(app: &PhotocraftApp, f: &Map<String, Value>, params: &mut Value) -> Option<&'static str> {
    let target = tool_target(f)?;
    let o = f.get("__hrOther").and_then(Value::as_str).and_then(parse_hex)?;
    let which = other(target);
    if hex(o) == hex(tool_rgb(app, which)) {
        return None;
    }
    params[which] = json!(hex(o));
    Some(which)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_round_trip_through_every_format() {
        let c = [0.4, 0.07, 0.47];
        for fmt in 0..FORMATS.len() {
            let back = parse(&format(c, fmt), fmt).expect("parses its own text");
            for (a, b) in back.iter().zip(c) {
                assert!((a - b).abs() < 0.02, "format {fmt}: {back:?} vs {c:?}");
            }
        }
    }

    #[test]
    fn junk_is_rejected_not_a_crash() {
        for fmt in 0..FORMATS.len() {
            for s in ["", "abc", "1,2", "#12", "NaN, inf, -", "999999999999999999999 1 1"] {
                let _ = parse(s, fmt);
            }
        }
        assert!(parse("zz", 0).is_none());
    }
}
