//! fork(updater): the update system's UI: the round title-bar button, the Updates popover, its
//! toasts, the unsaved-work dialog and the restart overlay. The logic is in `mod.rs` (`Hr`) and
//! `engine.rs`; see docs/fork/updater.md.

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use egui::{Align2, Color32, CornerRadius, Rect, RichText, Sense, Stroke, Vec2, pos2, vec2};

use super::engine::{self, Change, Channel, Pending, Progress, short};
use super::{Hr, NoticeKind, ToastKind, hr, idx, now_unix};
use crate::PhotocraftApp;
use crate::theme::Tokens;

const POPOVER_W: f32 = 372.0;

// ------------------------------------------------------------------------------------- the button

/// The round button in the title bar, next to the window controls.
pub(crate) fn button(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let Some(h) = hr(app) else { return };
    let t = Tokens::get(ui.ctx());
    // fork(updater): the options bar's control height, with the progress ring on the button's own edge so
    // nothing reaches outside it (UPSTREAM.md › Title bar: layout menu and update button).
    let side = crate::widgets::bar::CONTROL_H;
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
    let busy = h.job.is_some();
    let name = if busy {
        "Updating"
    } else if h.dot {
        "Update available"
    } else {
        "Updates"
    };
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    let resp = resp.on_hover_text(name);
    let p = ui.painter();
    let c = rect.center();
    let r = side / 2.0 - 0.5;
    let fill = if h.open {
        t.pressed
    } else if resp.hovered() {
        t.hover
    } else {
        t.field
    };
    let edge = if h.open || resp.has_focus() { t.accent_border } else { t.field_border };
    p.circle(c, r, fill, Stroke::new(1.0, edge));
    crate::icons::paint(ui, rect, "rotate-cw", 14.0, if busy || h.open { t.accent } else { t.icon });
    if let Some(job) = &h.job {
        // The ring runs on the button's edge, inside its 26 pt.
        let frac = (job.progress.percent / 100.0).clamp(0.02, 1.0);
        let ring = r - 0.75;
        p.circle_stroke(c, ring, Stroke::new(1.5, t.accent_soft));
        let n = 48;
        let pts: Vec<egui::Pos2> = (0..=n)
            .map(|i| {
                let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * frac * i as f32 / n as f32;
                c + vec2(a.cos(), a.sin()) * ring
            })
            .collect();
        p.add(egui::Shape::line(pts, Stroke::new(2.0, t.accent)));
    } else if h.dot {
        let d = c + vec2(r * 0.68, -r * 0.68);
        p.circle_filled(d, 4.5, t.chrome);
        p.circle_filled(d, 3.25, t.accent);
    }
    if resp.clicked() {
        h.open = !h.open;
        if h.open {
            h.dot = false;
            if matches!(h.toast.as_ref().map(|t| t.kind), Some(ToastKind::NewChange)) {
                h.toast = None;
            }
        }
    }
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("hr-update-button"), rect));
}

// ------------------------------------------------------------------------------------ the popover

fn primary(ui: &mut egui::Ui, t: &Tokens, label: &str, width: f32, enabled: bool) -> bool {
    let b = egui::Button::new(RichText::new(label).color(t.primary_text).font(crate::theme::medium(13.0)))
        .fill(t.primary_bg)
        .corner_radius(t.radius)
        .min_size(vec2(width, 34.0));
    ui.add_enabled(enabled, b).clicked()
}

fn secondary(ui: &mut egui::Ui, t: &Tokens, label: &str, width: f32) -> bool {
    let b = egui::Button::new(RichText::new(label).color(t.text).font(crate::theme::medium(13.0)))
        .fill(t.field)
        .stroke(Stroke::new(1.0, t.field_border))
        .corner_radius(t.radius)
        .min_size(vec2(width, 34.0));
    ui.add(b).clicked()
}

fn ghost(ui: &mut egui::Ui, t: &Tokens, label: &str, width: f32) -> bool {
    let b = egui::Button::new(RichText::new(label).color(t.text_dim).font(crate::theme::medium(13.0))).frame(false).min_size(vec2(width, 30.0));
    ui.add(b).clicked()
}

fn small(ui: &mut egui::Ui, t: &Tokens, label: &str) -> bool {
    crate::widgets::hr_toast::button(ui, t, label)
}

fn change_list(ui: &mut egui::Ui, t: &Tokens, p: &Pending, flagged: &[String], now: i64) {
    let mut list: Vec<&Change> = p.changes.iter().collect();
    if list.is_empty()
        && let Some(h) = &p.head_change
    {
        list.push(h);
    }
    for (i, ch) in list.iter().enumerate() {
        if i > 0 {
            ui.separator();
        }
        ui.label(RichText::new(&ch.message).color(t.text).font(crate::theme::medium(13.0)));
        let mut meta = format!("{} · {}", short(&ch.commit), engine::ago(ch.time, now));
        if p.older {
            meta.push_str(" · older than current");
        }
        if flagged.iter().any(|f| f == &ch.commit) {
            meta.push_str(" · crashed last time");
        }
        ui.label(RichText::new(meta).color(t.text_dim).size(12.0));
    }
    if p.count > list.len() {
        ui.label(RichText::new(format!("and {} older", p.count - list.len())).color(t.text_dim).size(12.0));
    }
}

fn toggle(ui: &mut egui::Ui, t: &Tokens, on: &mut bool, label: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(36.0, 20.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, label));
    let p = ui.painter();
    let (bg, border, knob) = if *on { (t.accent_soft, t.accent, t.accent) } else { (t.field, t.field_border, t.text_dim) };
    p.rect(rect, CornerRadius::same(10), bg, Stroke::new(1.0, border), egui::StrokeKind::Inside);
    let x = if *on { rect.right() - 10.0 } else { rect.left() + 10.0 };
    p.circle_filled(pos2(x, rect.center().y), 7.0, knob);
    if resp.clicked() {
        *on = !*on;
        return true;
    }
    false
}

fn progress_block(ui: &mut egui::Ui, t: &Tokens, p: &Progress) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(p.step).color(t.text).font(crate::theme::semibold(13.0)));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(format!("{:.0}%", p.percent)).color(t.text_dim));
        });
    });
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(3), t.field);
    let mut fill = rect;
    fill.set_width(rect.width() * (p.percent / 100.0).clamp(0.0, 1.0));
    ui.painter().rect_filled(fill, CornerRadius::same(3), t.accent);
    ui.horizontal(|ui| {
        ui.label(RichText::new(&p.detail).color(t.text_dim).size(12.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(format!("Step {} of {}", p.index, p.of)).color(t.text_dim).size(12.0));
        });
    });
}

enum Act {
    None,
    Update,
    Cancel,
    Check,
    Dismiss,
    Retry,
}

fn popover(h: &mut Hr, ctx: &egui::Context, t: &Tokens, unsaved: bool) {
    let Some(btn) = ctx.data(|d| d.get_temp::<Rect>(egui::Id::unique("hr-update-button"))) else { return };
    let pos = pos2((btn.right() - POPOVER_W).max(8.0), btn.bottom() + 8.0);
    let now = now_unix();
    let mut act = Act::None;
    let area = egui::Area::new(egui::Id::unique("hr-update-popover")).order(egui::Order::Foreground).fixed_pos(pos).show(ctx, |ui| {
        egui::Frame::NONE
            .fill(t.card)
            .stroke(Stroke::new(1.0, t.card_border))
            .corner_radius(t.radius_lg + 4.0)
            .shadow(egui::Shadow { offset: [0, 12], blur: 32, spread: 0, color: t.shadow })
            .inner_margin(16)
            .show(ui, |ui| {
                ui.set_width(POPOVER_W - 32.0);
                ui.spacing_mut().item_spacing.y = 10.0;
                let w = ui.available_width();
                // Header.
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Updates").color(t.text).font(crate::theme::semibold(15.0)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let checked = if h.check.is_some() {
                            "Checking".to_string()
                        } else {
                            match h.checked_at {
                                Some(at) if at.elapsed() < Duration::from_secs(45) && at.elapsed() >= Duration::from_secs(5) => {
                                    format!("Checked {} s ago", at.elapsed().as_secs())
                                }
                                Some(at) if at.elapsed() >= Duration::from_secs(45) => format!("Checked {} min ago", (at.elapsed().as_secs() / 60).max(1)),
                                _ => "Checked just now".to_string(),
                            }
                        };
                        ui.label(RichText::new(checked).color(t.text_dim).size(12.0));
                    });
                });
                // Channel selector.
                let busy = h.job.is_some();
                egui::Frame::NONE.fill(t.field).stroke(Stroke::new(1.0, t.field_border)).corner_radius(t.radius).inner_margin(3).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        let half = (ui.available_width() - 2.0) / 2.0;
                        for c in [Channel::Stable, Channel::Experimental] {
                            let on = h.state.selected == c;
                            let b = egui::Button::new(RichText::new(c.label()).color(if on { t.text } else { t.text_dim }).font(crate::theme::medium(13.0)))
                                .fill(if on { t.card } else { Color32::TRANSPARENT })
                                .stroke(if on { Stroke::new(1.0, t.accent) } else { Stroke::NONE })
                                .corner_radius(t.radius_sm)
                                .min_size(vec2(half, 28.0));
                            let r = ui.add_enabled(!busy, b);
                            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, !busy, on, c.label()));
                            if r.clicked() && !on {
                                h.state.selected = c;
                                h.save();
                                if h.pending[idx(c)].is_none() {
                                    h.next_check[idx(c)] = Instant::now();
                                }
                            }
                        }
                    });
                });
                // Notice.
                if let Some(n) = &mut h.notice {
                    let color = if n.kind == NoticeKind::Offline { t.warning } else { t.danger };
                    let inner = egui::Frame::NONE
                        .fill(t.field)
                        .corner_radius(t.radius)
                        .inner_margin(egui::Margin { left: 13, right: 10, top: 9, bottom: 9 })
                        .show(ui, |ui| {
                            ui.set_width(w - 23.0);
                            ui.label(RichText::new(&n.title).color(t.text).font(crate::theme::semibold(13.0)));
                            if !n.message.is_empty() {
                                ui.label(RichText::new(&n.message).color(t.text_dim).size(13.0));
                            }
                            if n.show_log
                                && let Some(log) = &n.log
                            {
                                egui::ScrollArea::vertical().max_height(160.0).show(ui, |ui| {
                                    ui.label(RichText::new(log).font(crate::theme::mono(11.0)).color(t.text_dim));
                                });
                            }
                            ui.horizontal(|ui| match n.kind {
                                NoticeKind::BuildFailed => {
                                    if small(ui, t, "Try again") {
                                        act = Act::Retry;
                                    }
                                    if n.log.is_some() && small(ui, t, if n.show_log { "Hide log" } else { "Show log" }) {
                                        n.show_log = !n.show_log;
                                    }
                                    if small(ui, t, "Dismiss") {
                                        act = Act::Dismiss;
                                    }
                                }
                                NoticeKind::Offline => {
                                    if small(ui, t, "Try again") {
                                        act = Act::Retry;
                                    }
                                }
                                NoticeKind::Crashed => {
                                    if small(ui, t, "Dismiss") {
                                        act = Act::Dismiss;
                                    }
                                }
                            });
                        });
                    let r = inner.response.rect;
                    ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(3.0, r.height())), CornerRadius { nw: 4, sw: 4, ne: 0, se: 0 }, color);
                }
                // Body.
                if let Some(job) = &h.job {
                    ui.label(RichText::new(format!("Updating to {}", short(&job.target))).color(t.text).font(crate::theme::semibold(13.0)));
                    if !job.message.is_empty() {
                        ui.label(RichText::new(&job.message).color(t.text_dim).size(13.0));
                    }
                    progress_block(ui, t, &job.progress);
                    let can_cancel = job.progress.step != engine::RESTART;
                    let b = egui::Button::new(RichText::new("Cancel").color(t.text).font(crate::theme::medium(13.0)))
                        .fill(t.field)
                        .stroke(Stroke::new(1.0, t.field_border))
                        .corner_radius(t.radius)
                        .min_size(vec2(w, 34.0));
                    if ui.add_enabled(can_cancel, b).clicked() {
                        act = Act::Cancel;
                    }
                } else if let Some(p) = h.shown_pending().cloned() {
                    let switch = h.state.selected != h.installed_channel();
                    if !switch {
                        let title = if p.count == 1 { "1 new change".to_string() } else { format!("{} new changes", p.count) };
                        ui.label(RichText::new(title).color(t.text).font(crate::theme::semibold(13.0)));
                    }
                    change_list(ui, t, &p, &h.state.flagged, now);
                    if primary(ui, t, if switch { "Switch and restart" } else { "Update and restart" }, w, true) {
                        act = Act::Update;
                    }
                    if ghost(ui, t, "Not now", w) {
                        h.open = false;
                    }
                } else if h.state.selected != h.installed_channel() || h.pending[idx(h.state.selected)].is_none() && h.check.is_some() {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(14.0).color(t.accent));
                        ui.label(RichText::new("Checking").color(t.text_dim));
                    });
                } else {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                        ui.painter().circle_stroke(r.center(), 13.0, Stroke::new(1.5, t.accent));
                        crate::icons::paint(ui, r, "check", 15.0, t.accent);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(RichText::new("You're up to date").color(t.text).font(crate::theme::semibold(13.0)));
                            if let Some(ch) = h.pending[idx(h.state.selected)].as_ref().and_then(|p| p.head_change.clone()) {
                                ui.label(RichText::new(&ch.message).color(t.text_dim).size(13.0));
                                ui.label(RichText::new(format!("{} · {}", short(&ch.commit), engine::ago(ch.time, now))).color(t.text_dim).size(12.0));
                            } else {
                                ui.label(RichText::new(short(&h.running)).color(t.text_dim).size(12.0));
                            }
                        });
                    });
                    if secondary(ui, t, "Check for updates", w) {
                        act = Act::Check;
                    }
                }
                // Installed updates, newest first: read-only, folded by default.
                if !h.state.history.is_empty() {
                    ui.separator();
                    let (row, resp) = ui.allocate_exact_size(vec2(w, 22.0), Sense::click());
                    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, h.history_open, "Update history"));
                    let tint = if resp.hovered() { t.text } else { t.text_dim };
                    ui.painter().text(row.left_center(), Align2::LEFT_CENTER, "Update history", crate::theme::medium(13.0), tint);
                    let chevron = Rect::from_center_size(pos2(row.right() - 8.0, row.center().y), Vec2::splat(16.0));
                    crate::icons::paint(ui, chevron, if h.history_open { "chevron-up" } else { "chevron-down" }, 14.0, tint);
                    if resp.clicked() {
                        h.history_open = !h.history_open;
                    }
                    if h.history_open {
                        egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            for (i, e) in h.state.history.iter().enumerate() {
                                if i > 0 {
                                    ui.add_space(8.0);
                                }
                                ui.label(
                                    RichText::new(format!("{} · {} · {}", engine::ago(e.time, now), e.channel.label(), short(&e.commit)))
                                        .color(t.text_dim)
                                        .size(12.0),
                                );
                                for ch in e.changes.iter().take(5) {
                                    ui.label(RichText::new(&ch.message).color(t.text).size(13.0));
                                }
                                if e.changes.len() > 5 {
                                    ui.label(RichText::new(format!("and {} more", e.changes.len() - 5)).color(t.text_dim).size(12.0));
                                }
                            }
                        });
                    }
                }
                // Footer: Experimental only.
                if h.state.selected == Channel::Experimental {
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Update automatically").color(t.text).font(crate::theme::medium(13.0)));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let mut on = h.state.auto_update;
                            if toggle(ui, t, &mut on, "Update automatically") {
                                h.state.auto_update = on;
                                h.save();
                            }
                        });
                    });
                }
            });
    });
    match act {
        Act::None => {}
        Act::Update => h.press_update(ctx, unsaved),
        Act::Cancel => {
            if let Some(j) = &h.job {
                j.cancel.store(true, Ordering::Relaxed);
            }
        }
        Act::Check => {
            h.check_requested = true;
            let c = h.state.selected;
            h.pending[idx(c)] = None;
            h.start_check(c, ctx);
        }
        Act::Dismiss => h.notice = None,
        Act::Retry => {
            let kind = h.notice.as_ref().map(|n| n.kind.clone());
            h.notice = None;
            if kind == Some(NoticeKind::Offline) {
                h.check_requested = true;
                let c = h.state.selected;
                h.start_check(c, ctx);
            } else {
                h.press_update(ctx, unsaved);
            }
        }
    }
    // Escape or a click outside closes it.
    let popup = area.response.rect;
    let (esc, clicked_outside) = ctx.input(|i| {
        let outside = i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !popup.contains(p) && !btn.contains(p));
        (i.key_pressed(egui::Key::Escape), outside)
    });
    if esc || clicked_outside {
        h.open = false;
    }
}

fn toast_ui(h: &mut Hr, ctx: &egui::Context, t: &Tokens, unsaved: bool) {
    let Some(toast) = &h.toast else { return };
    let kind = toast.kind;
    let mut close = false;
    let mut view = false;
    let mut update = false;
    let mut stop = false;
    crate::widgets::hr_toast::show(ctx, egui::Id::unique("hr-update-toast"), t, &toast.title, &toast.text, |ui| match kind {
        ToastKind::NewChange => {
            if small(ui, t, "View") {
                view = true;
            }
            if small(ui, t, "Not now") {
                close = true;
            }
        }
        ToastKind::AutoCountdown => {
            if small(ui, t, "Stop") {
                stop = true;
            }
        }
        ToastKind::Waiting => {
            if small(ui, t, "Save and update") {
                update = true;
            }
            if small(ui, t, "Not now") {
                close = true;
            }
        }
        ToastKind::Info => {}
    });
    if view {
        h.toast = None;
        h.open = true;
        h.dot = false;
    }
    if close {
        h.toast = None;
    }
    if stop {
        h.toast = None;
        h.countdown = None;
    }
    if update {
        h.toast = None;
        // "Save and update": the app's own close prompt saves the documents before the restart.
        let _ = unsaved;
        h.start_job(ctx);
    }
}

fn unsaved_dialog(h: &mut Hr, ctx: &egui::Context, t: &Tokens) {
    if !h.unsaved_dialog {
        return;
    }
    let mut go = false;
    let mut cancel = false;
    egui::Modal::new(egui::Id::unique("hr-unsaved")).show(ctx, |ui| {
        ui.set_width(360.0);
        ui.label(RichText::new("You have unsaved work").color(t.text).font(crate::theme::semibold(15.0)));
        ui.add_space(12.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if primary(ui, t, "Save and update", 140.0, true) {
                go = true;
            }
            if secondary(ui, t, "Cancel", 90.0) {
                cancel = true;
            }
        });
    });
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        cancel = true;
    }
    if go {
        h.unsaved_dialog = false;
        h.start_job(ctx);
    }
    if cancel {
        h.unsaved_dialog = false;
    }
}

fn overlay(h: &Hr, ctx: &egui::Context, t: &Tokens) {
    let Some(o) = &h.overlay else { return };
    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::unique("hr-update-overlay")).order(egui::Order::Tooltip).fixed_pos(screen.min).show(ctx, |ui| {
        let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click());
        ui.painter().rect_filled(rect, 0.0, t.chrome.gamma_multiply(0.96));
        let mut child = ui.new_child(
            egui::UiBuilder::new().max_rect(Rect::from_center_size(rect.center(), vec2(320.0, 120.0))).layout(egui::Layout::top_down(egui::Align::Center)),
        );
        if o.bad {
            let (r, _) = child.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
            child.painter().circle_stroke(r.center(), 14.0, Stroke::new(3.0, t.danger));
        } else {
            child.add(egui::Spinner::new().size(32.0).color(t.accent));
        }
        child.label(RichText::new(&o.title).color(t.text).font(crate::theme::semibold(15.0)));
        child.label(RichText::new(&o.detail).color(t.text_dim).size(13.0));
    });
}

/// The popover, toasts, the unsaved-work dialog and the restart overlay.
pub(crate) fn show(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let unsaved = app.has_unsaved_work();
    let Some(h) = hr(app) else { return };
    let t = Tokens::get(ctx);
    if h.open {
        popover(h, ctx, &t, unsaved);
    }
    toast_ui(h, ctx, &t, unsaved);
    unsaved_dialog(h, ctx, &t);
    overlay(h, ctx, &t);
}
