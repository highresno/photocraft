//! fork(animation): the Animation timeline panel at the bottom of the window (UPSTREAM.md › Animation
//! mode): its header (transport, frame, frame rate, Start/End, Auto Key, New drawing, Onion skin,
//! Export video) and the actions its parts ask for. The rows below are `tracks`.

use egui::{Align2, Color32, Pos2, Rect, Sense, Shape, Stroke, Ui, pos2, vec2};
use photocraft_doc::LayerId;
use serde_json::{Value, json};

use super::export::export_button;
use super::rows::{Row, collect};
use super::tracks::tracks;
use super::{active, ensure_timeline, jump_key, run, set_range, toggle_play};
use crate::PhotocraftApp;
use crate::hr_tokens::anim::REC;
use crate::hr_tokens::{anim, with_alpha};
use crate::theme::{self, Tokens};

/// Height of the header.
const HEAD_H: f32 = 34.0;

pub(super) struct Snap {
    pub(super) doc: u64,
    pub(super) fps: f32,
    pub(super) duration: usize,
    pub(super) current: usize,
    pub(super) ws: usize,
    pub(super) we: usize,
    pub(super) rows: Vec<Row>,
    pub(super) active: Option<LayerId>,
    pub(super) size: (u32, u32),
}

fn snapshot(app: &PhotocraftApp) -> Option<Snap> {
    let st = app.session.active()?;
    let t = st.doc.timeline.as_ref()?;
    let mut rows = Vec::new();
    collect(&st.doc, &st.doc.layers, 0, &mut rows);
    Some(Snap {
        doc: st.doc.id.0,
        fps: t.fps,
        duration: t.duration.max(1),
        current: t.current,
        ws: t.work_start,
        we: t.work_end.max(t.work_start + 1),
        rows,
        active: st.active_layer,
        size: (st.doc.size.width, st.doc.size.height),
    })
}

/// The bottom timeline, shown in Animation mode.
pub(crate) fn panel(app: &mut PhotocraftApp, ui: &mut Ui) {
    if !active(app) || app.session.active().is_none() {
        return;
    }
    let t = Tokens::get(ui.ctx());
    egui::Panel::bottom("hr-anim-timeline")
        .resizable(true)
        .default_size(250.0)
        .size_range(120.0..=720.0)
        .frame(egui::Frame::NONE.fill(t.dock))
        .show(ui, |ui| body(app, ui));
}

fn body(app: &mut PhotocraftApp, ui: &mut Ui) {
    ensure_timeline(app);
    let t = Tokens::get(ui.ctx());
    let full = ui.max_rect();
    ui.allocate_rect(full, Sense::hover());
    let Some(snap) = snapshot(app) else {
        ui.painter().text(full.center(), Align2::CENTER_CENTER, tl!("Open a document to animate it."), theme::medium(12.0), t.text_faint);
        return;
    };
    let ctx = ui.ctx().clone();
    // Hover and focus for the timeline's keys (Space, arrows, Delete).
    let pointer_in = ui.rect_contains_pointer(full);
    app.ui.hr_anim.hovered = pointer_in;
    if ctx.input(|i| i.pointer.any_pressed()) {
        app.ui.hr_anim.focused = pointer_in;
    }
    let head = Rect::from_min_size(full.min, vec2(full.width(), HEAD_H));
    ui.painter().hline(full.x_range(), full.top() + 0.5, Stroke::new(1.0, t.separator));
    ui.painter().hline(full.x_range(), head.bottom() - 0.5, Stroke::new(1.0, t.separator));
    let mut acts: Vec<(String, Value)> = Vec::new();
    header(app, ui, &snap, head, &mut acts);
    let area = Rect::from_min_max(pos2(full.left(), head.bottom()), full.max);
    tracks(app, ui, &snap, area, &mut acts);
    for (id, p) in acts {
        if id == "hr.play" {
            toggle_play(app, &ctx);
        } else if id == "hr.prevKey" {
            jump_key(app, false);
        } else if id == "hr.nextKey" {
            jump_key(app, true);
        } else if id == "hr.range" {
            set_range(app, p.get("start").and_then(Value::as_i64), p.get("end").and_then(Value::as_i64));
        } else if id == "ui.maskTarget" {
            crate::panels::hr_mask_kit::set_layer_mask_target(app, p.as_bool().unwrap_or(false));
        } else {
            if id == "timeline.setFrame" {
                app.ui.hr_anim.playing = false;
            }
            run(app, &id, p);
        }
    }
}

#[derive(Clone, Copy)]
enum Glyph {
    Start,
    PrevKey,
    Play,
    Pause,
    NextKey,
    End,
}

fn glyph_button(ui: &mut Ui, g: Glyph, tip: &str) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
    let resp = resp.on_hover_text(crate::i18n::t(tip));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, crate::i18n::t(tip)));
    if resp.hovered() {
        ui.painter().rect_filled(rect, t.radius_sm, t.hover);
    }
    let c = rect.center();
    let ink = if resp.hovered() { t.text } else { t.icon };
    let p = ui.painter();
    let tri = |pts: Vec<Pos2>| Shape::convex_polygon(pts, ink, Stroke::NONE);
    let stroke = Stroke::new(1.5, ink);
    match g {
        Glyph::Start => {
            p.line_segment([c + vec2(-5.0, -6.0), c + vec2(-5.0, 6.0)], stroke);
            p.add(tri(vec![c + vec2(5.0, -6.0), c + vec2(5.0, 6.0), c + vec2(-3.0, 0.0)]));
        }
        Glyph::End => {
            p.line_segment([c + vec2(5.0, -6.0), c + vec2(5.0, 6.0)], stroke);
            p.add(tri(vec![c + vec2(-5.0, -6.0), c + vec2(3.0, 0.0), c + vec2(-5.0, 6.0)]));
        }
        Glyph::PrevKey => {
            p.line_segment([c + vec2(2.0, -5.0), c + vec2(-3.0, 0.0)], stroke);
            p.line_segment([c + vec2(-3.0, 0.0), c + vec2(2.0, 5.0)], stroke);
        }
        Glyph::NextKey => {
            p.line_segment([c + vec2(-2.0, -5.0), c + vec2(3.0, 0.0)], stroke);
            p.line_segment([c + vec2(3.0, 0.0), c + vec2(-2.0, 5.0)], stroke);
        }
        Glyph::Play => {
            p.add(tri(vec![c + vec2(-4.0, -6.0), c + vec2(6.0, 0.0), c + vec2(-4.0, 6.0)]));
        }
        Glyph::Pause => {
            p.rect_filled(Rect::from_center_size(c + vec2(-3.0, 0.0), vec2(3.0, 11.0)), 1.0, ink);
            p.rect_filled(Rect::from_center_size(c + vec2(3.0, 0.0), vec2(3.0, 11.0)), 1.0, ink);
        }
    }
    resp
}

fn vsep(ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let (r, _) = ui.allocate_exact_size(vec2(9.0, 18.0), Sense::hover());
    ui.painter().vline(r.center().x, r.y_range(), Stroke::new(1.0, t.separator));
}

/// Frames as `mm:ss:ff`.
fn timecode(frame: usize, fps: f32) -> String {
    let fps_i = (fps.round() as usize).max(1);
    let secs = frame / fps_i;
    format!("{:02}:{:02}:{:02}", secs / 60, secs % 60, frame % fps_i)
}

const FPS_CHOICES: [f32; 9] = [12.0, 15.0, 23.976, 24.0, 25.0, 29.97, 30.0, 50.0, 60.0];

fn fps_label(f: f32) -> String {
    if (f - f.round()).abs() < 1e-3 { format!("{} fps", f.round()) } else { format!("{f:.3} fps").replace("0 fps", " fps") }
}

fn header(app: &mut PhotocraftApp, ui: &mut Ui, snap: &Snap, rect: Rect, acts: &mut Vec<(String, Value)>) {
    let t = Tokens::get(ui.ctx());
    let inner = rect.shrink2(vec2(8.0, 4.0));
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let ui = &mut ui;
    ui.spacing_mut().item_spacing.x = 4.0;
    let playing = app.ui.hr_anim.playing;
    if glyph_button(ui, Glyph::Start, "First frame (Shift+Left)").clicked() {
        acts.push(("timeline.setFrame".into(), json!({"frame": snap.ws})));
    }
    if glyph_button(ui, Glyph::PrevKey, "Previous keyframe (Down, or Ctrl+Shift+scroll)").clicked() {
        acts.push(("hr.prevKey".into(), Value::Null));
    }
    if glyph_button(ui, if playing { Glyph::Pause } else { Glyph::Play }, if playing { "Pause (Space)" } else { "Play (Space)" }).clicked() {
        acts.push(("hr.play".into(), Value::Null));
    }
    if glyph_button(ui, Glyph::NextKey, "Next keyframe (Up, or Ctrl+Shift+scroll)").clicked() {
        acts.push(("hr.nextKey".into(), Value::Null));
    }
    if glyph_button(ui, Glyph::End, "Last frame (Shift+Right)").clicked() {
        acts.push(("timeline.setFrame".into(), json!({"frame": snap.we.saturating_sub(1)})));
    }
    // Frame number and time.
    let (r, _) = ui.allocate_exact_size(vec2(150.0, 26.0), Sense::hover());
    let g = ui.painter().layout_no_wrap(format!("{:04}", snap.current), theme::mono(13.0), t.text);
    let gw = g.size().x;
    ui.painter().galley(pos2(r.left() + 8.0, r.center().y - g.size().y / 2.0), g, t.text);
    ui.painter().text(pos2(r.left() + 14.0 + gw, r.center().y), Align2::LEFT_CENTER, timecode(snap.current, snap.fps), theme::mono(11.0), t.text_faint);
    vsep(ui);
    // Frame rate (per document).
    let mut choices: Vec<f32> = FPS_CHOICES.to_vec();
    if !choices.iter().any(|f| (f - snap.fps).abs() < 1e-3) {
        choices.push(snap.fps);
    }
    let labels: Vec<String> = choices.iter().map(|f| fps_label(*f)).collect();
    let options: Vec<(usize, &str)> = labels.iter().enumerate().map(|(i, l)| (i, l.as_str())).collect();
    let mut pick = choices.iter().position(|f| (f - snap.fps).abs() < 1e-3).unwrap_or(0);
    if crate::widgets::dropdown(ui, "hr-anim-fps", tl!("Frame rate"), &mut pick, &options, 92.0)
        && let Some(f) = choices.get(pick)
    {
        acts.push(("anim.setFps".into(), json!({"fps": f})));
    }
    vsep(ui);
    // Start and End, inclusive like Blender's.
    ui.label(egui::RichText::new(tl!("Start")).color(t.text_dim)).on_hover_text(tl!("First frame of the animation (Ctrl+Home sets it to the playhead)"));
    let mut s = snap.ws as f32;
    if crate::widgets::value_field(ui, &mut s, 0.0..=999_999.0, "", 60.0).changed() {
        acts.push(("hr.range".into(), json!({"start": s.round() as i64})));
    }
    ui.label(egui::RichText::new(tl!("End")).color(t.text_dim)).on_hover_text(tl!("Last frame of the animation (Ctrl+End sets it to the playhead)"));
    let mut e = snap.we.saturating_sub(1) as f32;
    if crate::widgets::value_field(ui, &mut e, 0.0..=999_999.0, "", 60.0).changed() {
        acts.push(("hr.range".into(), json!({"end": e.round() as i64})));
    }
    vsep(ui);
    auto_key_button(app, ui);
    // New drawing at the playhead, on the Drawing layer the active layer is or is a drawing of.
    let in_frames = app.session.active().and_then(|st| st.active_layer.map(|id| (st, id))).is_some_and(|(st, id)| {
        let doc = &st.doc;
        doc.layer(id).is_some_and(|l| photocraft_doc::hr_anim::is_frames(l) || photocraft_doc::hr_anim::cell(l).is_some())
    });
    if in_frames
        && ui
            .add(egui::Button::new(egui::RichText::new(tl!("New drawing")).color(t.text_dim)).frame(false).min_size(vec2(0.0, 26.0)))
            .on_hover_text(tl!("New drawing at the playhead on the selected layer drawn per frame"))
            .clicked()
    {
        acts.push(("anim.drawing".into(), json!({"auto": true})));
    }
    if snap.rows.iter().any(|r| r.cells.is_some()) {
        let on = app.ui.tool_options.hr_anim_onion;
        let ink = if on { t.accent_text } else { t.text_dim };
        let mut b = egui::Button::new(egui::RichText::new(tl!("Onion skin")).color(ink)).min_size(vec2(0.0, 26.0));
        b = if on { b.fill(t.accent_soft) } else { b.frame(false) };
        let r = ui.add(b).on_hover_text(tl!("Show the drawings before and after"));
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, tl!("Onion skin")));
        if r.clicked() {
            app.ui.tool_options.hr_anim_onion = !on;
        }
    }
    export_button(app, ui, snap);
    let more = glyph_more(ui);
    egui::Popup::menu(&more).show(|ui| {
        let mut koc = app.ui.tool_options.hr_anim_key_on_change;
        if ui.checkbox(&mut koc, tl!("Animated values key on change")).changed() {
            app.ui.tool_options.hr_anim_key_on_change = koc;
        }
    });
}

fn glyph_more(ui: &mut Ui) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
    let resp = resp.on_hover_text(tl!("Keyframe options"));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tl!("Keyframe options")));
    if resp.hovered() {
        ui.painter().rect_filled(rect, t.radius_sm, t.hover);
    }
    for dx in [-6.0, 0.0, 6.0] {
        ui.painter().circle_filled(rect.center() + vec2(dx, 0.0), 1.4, t.icon);
    }
    resp
}

fn auto_key_button(app: &mut PhotocraftApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let on = app.ui.hr_anim.auto_key;
    let label = tl!("Auto Key");
    let g = ui.painter().layout_no_wrap(label.to_string(), theme::medium(12.0), t.text);
    let w = 10.0 + 10.0 + 6.0 + g.size().x + 10.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 26.0), Sense::click());
    let resp = resp.on_hover_text(tl!("Auto Key: every value you change gets a keyframe"));
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, label));
    let bg = if on {
        with_alpha(REC, 40)
    } else if resp.hovered() {
        t.hover
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, t.radius_sm, bg);
    let dot = pos2(rect.left() + 15.0, rect.center().y);
    if on {
        ui.painter().circle_filled(dot, 7.0, with_alpha(REC, 50));
        ui.painter().circle_filled(dot, 5.0, REC);
    } else {
        ui.painter().circle_stroke(dot, 4.5, Stroke::new(1.5, t.text_dim));
    }
    let ink = if on {
        anim::REC_TEXT
    } else if resp.hovered() {
        t.text
    } else {
        t.text_dim
    };
    ui.painter().galley_with_override_text_color(pos2(rect.left() + 26.0, rect.center().y - g.size().y / 2.0), g, ink);
    if resp.clicked() {
        app.ui.hr_anim.auto_key = !on;
    }
}
