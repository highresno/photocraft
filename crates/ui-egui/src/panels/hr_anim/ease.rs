//! fork(animation): Animation mode's easing panel (UPSTREAM.md › Animation mode). In Animation mode it takes
//! the toolbar's place: a row of the tools animation needs (Move, Brush, Eraser, Hand), then a
//! curve editor for the selected keyframes with two handles, Out / In influence sliders, the
//! user's own named presets (none built in) and Apply. The curve is the segment from a key to the
//! next: the key's out handle and the next key's in handle, as `anim.setEasing` `custom` writes.

use egui::{Align2, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};
use serde_json::{Value, json};

use crate::PhotocraftApp;
use crate::state::Tool;
use crate::theme::{self, Tokens};

use super::KeyRef;

pub(crate) const W: f32 = 236.0;
const TOOLS: [Tool; 4] = [Tool::Move, Tool::Brush, Tool::Eraser, Tool::Hand];
/// Most presets kept, and longest name.
const MAX_PRESETS: usize = 200;
const MAX_NAME: usize = 40;

/// The easing panel, where the toolbar is in Pixel and Vector mode.
pub(crate) fn panel(app: &mut PhotocraftApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let right = app.ui.panels.toolbar_side.resolve() == crate::state::ToolbarSide::Right;
    let panel = if right { egui::Panel::right("hr-anim-ease") } else { egui::Panel::left("hr-anim-ease") };
    panel.resizable(false).exact_size(W).frame(egui::Frame::NONE.fill(t.dock)).show(ui, |ui| {
        let r = ui.max_rect();
        let x = if right { r.left() + 0.5 } else { r.right() - 0.5 };
        ui.painter().vline(x, r.y_range(), Stroke::new(1.0, t.separator));
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| body(app, ui));
    });
}

/// The curve of the first selected key's segment.
fn curve_of(app: &PhotocraftApp, k: &KeyRef) -> Option<[f32; 4]> {
    let tl = app.session.active()?.doc.timeline.as_ref()?;
    let tr = tl.hr_tracks.iter().find(|tr| tr.layer.0 == k.layer && tr.prop == k.prop)?;
    let i = tr.keys.iter().position(|x| x.frame == k.frame)?;
    let key = tr.keys.get(i)?;
    match tr.keys.get(i + 1) {
        Some(next) if !key.hold => Some([key.out[0], key.out[1], next.inn[0], next.inn[1]]),
        _ => {
            let prev = tr.keys.get(i.checked_sub(1)?)?;
            Some([prev.out[0], prev.out[1], key.inn[0], key.inn[1]])
        }
    }
}

fn apply(app: &mut PhotocraftApp, c: [f32; 4]) {
    let sel = app.ui.hr_anim.sel.clone();
    if sel.is_empty() {
        return;
    }
    let keys: Vec<Value> = sel.iter().map(|k| json!({"layer": k.layer, "prop": k.prop.id(), "frame": k.frame})).collect();
    if let Err(e) = app.run("anim.setEasing", json!({"keys": keys, "type": "custom", "out": [c[0], c[1]], "in": [c[2], c[3]]})) {
        app.ui.status = e;
        app.ui.status_error = true;
    }
}

/// A point on the easing curve at parameter `s` (x = time, y = value).
fn point(c: [f32; 4], s: f32) -> (f32, f32) {
    let u = 1.0 - s;
    let b1 = 3.0 * u * u * s;
    let b2 = 3.0 * u * s * s;
    let b3 = s * s * s;
    (b1 * c[0] + b2 * c[2] + b3, b1 * c[1] + b2 * c[3] + b3)
}

fn curve_line(c: [f32; 4], map: impl Fn(f32, f32) -> Pos2) -> Vec<Pos2> {
    (0..=48).map(|i| point(c, i as f32 / 48.0)).map(|(x, y)| map(x, y)).collect()
}

fn fmt2(v: f32) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_string() }
}

fn heading(ui: &mut Ui, text: &str, right: Option<String>) {
    let t = Tokens::get(ui.ctx());
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
    ui.painter().text(pos2(r.left() + 10.0, r.center().y + 2.0), Align2::LEFT_CENTER, crate::i18n::t(text), theme::medium(12.0), t.text);
    if let Some(s) = right {
        ui.painter().text(pos2(r.right() - 10.0, r.center().y + 2.0), Align2::RIGHT_CENTER, s, theme::medium(11.0), t.text_faint);
    }
}

fn body(app: &mut PhotocraftApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
    // Tools.
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.spacing_mut().item_spacing.x = 2.0;
        let current = crate::tool_memory::selected(app);
        for tool in TOOLS {
            let tip = format!("{} ({})", crate::i18n::t(tool.label()), tool.key());
            if crate::icons::tool_button_tip(ui, crate::icons::tool_icon(tool), 30.0, 18.0, current == tool, &tip, true).clicked() {
                crate::tool_memory::select(app, tool);
                app.ui.remember_group_tool(tool);
            }
        }
    });
    ui.add_space(6.0);
    let full = ui.available_width();
    let (sep, _) = ui.allocate_exact_size(vec2(full, 1.0), Sense::hover());
    ui.painter().hline(sep.x_range(), sep.center().y, Stroke::new(1.0, t.separator));

    // Follow the selection: its first key's curve.
    let sel = app.ui.hr_anim.sel.clone();
    if sel != app.ui.hr_anim.curve_for {
        if let Some(c) = sel.first().and_then(|k| curve_of(app, k)) {
            app.ui.hr_anim.curve = c;
        }
        app.ui.hr_anim.curve_for = sel.clone();
    }
    let n = sel.len();
    let count = match n {
        0 => tl!("No keys selected").to_string(),
        1 => tl!("1 key selected").to_string(),
        _ => crate::i18n::fmt(crate::i18n::t("{n} keys selected"), &[("n", &n.to_string())]),
    };
    heading(ui, "Easing", Some(count));

    // The curve: a unit square with room above and below for overshoot.
    let mut c = app.ui.hr_anim.curve;
    let gw = full - 20.0;
    let k = gw / 228.0;
    let (outer, _) = ui.allocate_exact_size(vec2(full, 292.0 * k), Sense::hover());
    let box_r = Rect::from_min_size(pos2(outer.left() + 10.0, outer.top()), vec2(gw, 292.0 * k));
    ui.painter().rect(box_r, t.radius_lg, t.canvas, Stroke::new(1.0, t.card_border), StrokeKind::Inside);
    let sq = Rect::from_min_size(box_r.min + vec2(14.0 * k, 46.0 * k), vec2(200.0 * k, 200.0 * k));
    let to = |x: f32, y: f32| pos2(sq.left() + x * sq.width(), sq.bottom() - y * sq.height());
    let from = |p: Pos2| (((p.x - sq.left()) / sq.width()).clamp(0.0, 1.0), ((sq.bottom() - p.y) / sq.height()).clamp(-0.7, 1.7));
    let grid = crate::hr_tokens::anim::ease_grid();
    for i in 1..4 {
        let f = i as f32 / 4.0;
        ui.painter().hline(sq.x_range(), sq.top() + f * sq.height(), Stroke::new(1.0, grid));
        ui.painter().vline(sq.left() + f * sq.width(), sq.y_range(), Stroke::new(1.0, grid));
    }
    ui.painter().rect_stroke(sq, 0.0, Stroke::new(1.0, crate::hr_tokens::anim::ease_frame()), StrokeKind::Middle);
    let mut apply_now = false;
    for (h, anchor) in [(0usize, (0.0, 0.0)), (1, (1.0, 1.0))] {
        let p = to(c[h * 2], c[h * 2 + 1]);
        ui.painter().line_segment([to(anchor.0, anchor.1), p], Stroke::new(1.2, t.accent));
        let resp = ui.interact(Rect::from_center_size(p, vec2(22.0, 22.0)), egui::Id::unique(("hr-ease-handle", h)), Sense::drag());
        let resp = resp.on_hover_text(if h == 0 { tl!("Out handle") } else { tl!("In handle") });
        if let Some(q) = resp.interact_pointer_pos().filter(|_| resp.dragged()) {
            let (x, y) = from(q);
            c[h * 2] = x;
            c[h * 2 + 1] = y;
        }
        if resp.drag_stopped() {
            apply_now = true;
        }
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
    }
    ui.painter().add(Shape::line(curve_line(c, to), Stroke::new(2.2, t.text)));
    for h in 0..2 {
        let p = to(c[h * 2], c[h * 2 + 1]);
        ui.painter().circle(p, 5.5, t.accent, Stroke::new(1.5, crate::hr_tokens::anim::ON_ACCENT));
    }

    // Numbers, copyable as CSS.
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        let text = format!("{}, {}, {}, {}", fmt2(c[0]), fmt2(c[1]), fmt2(c[2]), fmt2(c[3]));
        ui.label(egui::RichText::new(&text).font(theme::mono(11.0)).color(t.text_dim));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(8.0);
            if crate::icons::button(ui, "copy", 24.0, false, tl!("Copy values")).clicked() {
                ui.ctx().copy_text(format!("cubic-bezier({text})"));
            }
        });
    });

    // Influence: how far each handle reaches.
    let mut out_v = (c[0] * 100.0).round();
    let r = crate::widgets::slider_row(ui, tl!("Out"), &mut out_v, 0.0..=100.0, "%", None);
    if r.changed() {
        c[0] = (out_v / 100.0).clamp(0.0, 1.0);
    }
    apply_now |= r.drag_stopped() || (r.changed() && !r.dragged());
    let mut in_v = ((1.0 - c[2]) * 100.0).round();
    let r = crate::widgets::slider_row(ui, tl!("In"), &mut in_v, 0.0..=100.0, "%", None);
    if r.changed() {
        c[2] = (1.0 - in_v / 100.0).clamp(0.0, 1.0);
    }
    apply_now |= r.drag_stopped() || (r.changed() && !r.dragged());
    app.ui.hr_anim.curve = c;
    if apply_now {
        apply(app, c);
    }

    presets(app, ui, c);

    // Apply / Save preset.
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        let half = (full - 24.0) / 2.0;
        if ui
            .add_enabled_ui(n > 0, |ui| crate::widgets::primary_button(ui, tl!("Apply"), half))
            .inner
            .on_hover_text(tl!("Apply this curve to the selected keys"))
            .clicked()
        {
            apply(app, c);
        }
        if crate::widgets::secondary_button(ui, tl!("Save preset"), half).on_hover_text(tl!("Save this curve as a preset")).clicked() {
            let name = format!("{} {}", crate::i18n::t("Preset"), app.ui.tool_options.hr_anim_presets.len() + 1);
            app.ui.hr_anim.naming = Some((None, name));
        }
    });
    ui.add_space(8.0);
    let hint = tl!(
        "Select keys in the timeline (Shift-click or drag a box), then pick a preset or drag the handles. F9 Easy Ease, Shift+F9 ease in, Ctrl+Shift+F9 ease out, Ctrl-click a key for linear, Ctrl+Alt+H hold."
    );
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        ui.add_sized(vec2(full - 20.0, 0.0), egui::Label::new(egui::RichText::new(hint).size(11.0).color(t.text_faint)).wrap());
    });
    ui.add_space(12.0);
}

fn presets(app: &mut PhotocraftApp, ui: &mut Ui, c: [f32; 4]) {
    let t = Tokens::get(ui.ctx());
    heading(ui, "Presets", None);
    let full = ui.available_width();
    let list = app.ui.tool_options.hr_anim_presets.clone();
    let mut pick = None;
    let mut delete = None;
    let mut update = None;
    if list.is_empty() {
        let (r, _) = ui.allocate_exact_size(vec2(full, 52.0), Sense::hover());
        let b = r.shrink2(vec2(10.0, 4.0));
        dashed(ui.painter(), b, Stroke::new(1.0, t.field_border));
        ui.painter().text(
            b.center(),
            Align2::CENTER_CENTER,
            tl!("No presets yet. Shape a curve, then press\nSave preset to keep it here."),
            theme::medium(11.0),
            t.text_faint,
        );
    } else {
        let cols = 3usize;
        let gap = 4.0;
        let cw = (full - 20.0 - gap * (cols as f32 - 1.0)) / cols as f32;
        let ch = 52.0;
        for (row_i, chunk) in list.chunks(cols).enumerate() {
            let (row, _) = ui.allocate_exact_size(vec2(full, ch + gap), Sense::hover());
            for (j, (name, pc)) in chunk.iter().enumerate() {
                let i = row_i * cols + j;
                let r = Rect::from_min_size(pos2(row.left() + 10.0 + j as f32 * (cw + gap), row.top()), vec2(cw, ch));
                let resp = ui.interact(r, egui::Id::unique(("hr-ease-preset", i)), Sense::click());
                let tip = format!(
                    "{name}: {}, {}, {}, {}. {}",
                    fmt2(pc[0]),
                    fmt2(pc[1]),
                    fmt2(pc[2]),
                    fmt2(pc[3]),
                    crate::i18n::t("Right-click to rename or delete.")
                );
                let resp = resp.on_hover_text(tip);
                let on = pc.iter().zip(c.iter()).all(|(a, b)| (a - b).abs() < 0.005);
                let (fill, border, ink) = if on {
                    (t.accent_soft, t.accent_border, t.accent_text)
                } else if resp.hovered() {
                    (t.hover, t.card_border, t.text)
                } else {
                    (t.card, t.card_border, t.text_dim)
                };
                ui.painter().rect(r, t.radius, fill, Stroke::new(1.0, border), StrokeKind::Inside);
                let g = Rect::from_min_size(pos2(r.center().x - 20.0, r.top() + 6.0), vec2(40.0, 26.0));
                ui.painter().hline(g.x_range(), g.bottom(), Stroke::new(1.0, t.hover));
                ui.painter().add(Shape::line(curve_line(*pc, |x, y| pos2(g.left() + x * g.width(), g.bottom() - y * g.height())), Stroke::new(1.6, ink)));
                let label = ui.painter().layout(name.clone(), theme::medium(10.5), ink, cw - 6.0);
                ui.painter().with_clip_rect(r.shrink(2.0)).galley(pos2(r.center().x - label.size().x.min(cw - 6.0) / 2.0, r.bottom() - 15.0), label, ink);
                // × on hover deletes.
                if resp.hovered() || ui.rect_contains_pointer(r) {
                    let x = Rect::from_center_size(pos2(r.right() - 11.0, r.top() + 11.0), vec2(18.0, 18.0));
                    let xr = ui.interact(x, egui::Id::unique(("hr-ease-preset-x", i)), Sense::click()).on_hover_text(tl!("Delete"));
                    ui.painter().circle_filled(x.center(), 9.0, if xr.hovered() { t.danger } else { t.field });
                    ui.painter().text(x.center(), Align2::CENTER_CENTER, "×", theme::medium(13.0), if xr.hovered() { crate::hr_tokens::anim::DELETE_HOT } else { t.text_dim });
                    if xr.clicked() {
                        delete = Some(i);
                    }
                }
                if resp.clicked() && delete.is_none() {
                    pick = Some(*pc);
                }
                resp.context_menu(|ui| {
                    if ui.button(tl!("Rename")).clicked() {
                        app.ui.hr_anim.naming = Some((Some(i), name.clone()));
                        ui.close();
                    }
                    if ui.button(tl!("Update to current curve")).clicked() {
                        update = Some(i);
                        ui.close();
                    }
                    ui.separator();
                    if ui.button(tl!("Delete")).clicked() {
                        delete = Some(i);
                        ui.close();
                    }
                });
            }
        }
    }
    // Naming a new preset, or renaming one.
    if let Some((idx, mut name)) = app.ui.hr_anim.naming.clone() {
        let mut done = None;
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            let id = egui::Id::unique("hr-ease-preset-name");
            let resp = crate::widgets::text_field_ex(ui, id, &mut name, tl!("Preset name"), full - 130.0, false, Some(MAX_NAME));
            if !resp.has_focus() && !resp.lost_focus() && app.ui.hr_anim.naming_focus {
                resp.request_focus();
            }
            app.ui.hr_anim.naming_focus = false;
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
            if crate::widgets::primary_button(ui, if idx.is_some() { tl!("Rename") } else { tl!("Save") }, 56.0).clicked() || enter {
                done = Some(true);
            } else if crate::widgets::secondary_button(ui, tl!("Cancel"), 56.0).clicked() || esc {
                done = Some(false);
            }
        });
        match done {
            Some(true) => {
                let clean: String = name.trim().chars().take(MAX_NAME).collect();
                if clean.is_empty() {
                    app.ui.status = tl!("Give the preset a name.").to_string();
                    app.ui.status_error = true;
                    app.ui.hr_anim.naming = Some((idx, name));
                } else {
                    let p = &mut app.ui.tool_options.hr_anim_presets;
                    let full_list = p.len() >= MAX_PRESETS;
                    match idx.and_then(|i| p.get_mut(i)) {
                        Some(entry) => entry.0 = clean,
                        None if !full_list => p.push((clean, c)),
                        None => {}
                    }
                    app.ui.hr_anim.naming = None;
                }
            }
            Some(false) => app.ui.hr_anim.naming = None,
            None => app.ui.hr_anim.naming = Some((idx, name)),
        }
    } else {
        app.ui.hr_anim.naming_focus = true;
    }
    let p = &mut app.ui.tool_options.hr_anim_presets;
    if let Some(i) = update
        && let Some(entry) = p.get_mut(i)
    {
        entry.1 = c;
    }
    if let Some(i) = delete
        && i < p.len()
    {
        p.remove(i);
    }
    if let Some(pc) = pick {
        app.ui.hr_anim.curve = pc;
        apply(app, pc);
    }
}

fn dashed(p: &egui::Painter, r: Rect, stroke: Stroke) {
    let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
    for w in pts.windows(2) {
        p.add(Shape::dashed_line(&[w[0], w[1]], stroke, 4.0, 3.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curve_runs_from_start_to_end() {
        let c = [0.33, 0.0, 0.67, 1.0];
        let (x0, y0) = point(c, 0.0);
        let (x1, y1) = point(c, 1.0);
        assert!(x0.abs() < 1e-6 && y0.abs() < 1e-6);
        assert!((x1 - 1.0).abs() < 1e-6 && (y1 - 1.0).abs() < 1e-6);
    }
}
