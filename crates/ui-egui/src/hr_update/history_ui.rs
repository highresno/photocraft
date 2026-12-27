//! fork(updater): the Update history popover, opened from the Updates popover's "Update history"
//! row and shown beside it: every stored update, grouped by day, newest first. Each update lists
//! its first commit lines; "and N more" unfolds the rest, "Show less" folds them again.

use egui::{Align2, Rect, RichText, Sense, Stroke, Vec2, pos2, vec2};

use super::engine::{HistoryEntry, short};
use super::{
    Hr,
    ui::{Place, more_link},
};
use crate::theme::Tokens;

/// Commit lines an update shows before "and N more".
const LINES: usize = 5;
const WIDTH: f32 = 380.0;
const GAP: f32 = 8.0;

/// The day heading an update sits under: "Today", "Yesterday" or the weekday and date.
fn day_label(time: i64, today: chrono::NaiveDate) -> String {
    let Some(day) = chrono::DateTime::from_timestamp(time, 0).map(|t| t.with_timezone(&chrono::Local).date_naive()) else {
        return "Earlier".into();
    };
    match today.signed_duration_since(day).num_days() {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        _ => day.format("%A %-d %B").to_string(),
    }
}

/// Local clock time of an update ("14:05").
fn clock(time: i64) -> String {
    chrono::DateTime::from_timestamp(time, 0).map(|t| t.with_timezone(&chrono::Local).format("%H:%M").to_string()).unwrap_or_default()
}

/// Draws the popover next to `beside` (the Updates popover), on the side with room, and returns its rect.
pub(super) fn popover(h: &mut Hr, ctx: &egui::Context, t: &Tokens, beside: Rect, place: Place) -> Option<Rect> {
    let screen = ctx.content_rect();
    let left = (beside.left() - GAP - WIDTH).max(GAP);
    let (pivot, pos) = match place {
        Place::Below => (Align2::LEFT_TOP, pos2(left, beside.top())),
        Place::RightOf => (Align2::LEFT_BOTTOM, pos2(beside.right() + GAP, beside.bottom())),
        Place::LeftOf => (Align2::LEFT_BOTTOM, pos2(left, beside.bottom())),
    };
    let room = if place == Place::Below { screen.bottom() - pos.y } else { pos.y - screen.top() };
    let max_h = (room - 16.0 - 80.0).max(160.0);
    let today = chrono::Local::now().date_naive();
    let mut toggle: Option<String> = None;
    let mut close = false;
    let area = egui::Area::new(egui::Id::unique("hr-update-history")).order(egui::Order::Foreground).pivot(pivot).fixed_pos(pos).show(ctx, |ui| {
        egui::Frame::NONE
            .fill(t.card)
            .stroke(Stroke::new(1.0, t.card_border))
            .corner_radius(t.radius_lg + 4.0)
            .shadow(egui::Shadow { offset: [0, 12], blur: 32, spread: 0, color: t.shadow })
            .inner_margin(16)
            .show(ui, |ui| {
                ui.set_width(WIDTH - 32.0);
                ui.spacing_mut().item_spacing.y = 10.0;
                // Header: title and close.
                let w = ui.available_width();
                let (row, _) = ui.allocate_exact_size(vec2(w, 22.0), Sense::hover());
                ui.painter().text(row.left_center(), Align2::LEFT_CENTER, "Update history", crate::theme::semibold(15.0), t.text);
                let x = Rect::from_center_size(pos2(row.right() - 9.0, row.center().y), Vec2::splat(18.0));
                let resp = ui.interact(x, ui.scope_id().with("close"), Sense::click());
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Close"));
                crate::icons::paint(ui, x, "x", 14.0, if resp.hovered() { t.text } else { t.text_dim });
                if resp.clicked() {
                    close = true;
                }
                egui::ScrollArea::vertical().max_height(max_h).auto_shrink([false, true]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let mut last_day = String::new();
                    for e in &h.state.history {
                        let day = day_label(e.time, today);
                        if day != last_day {
                            if !last_day.is_empty() {
                                ui.add_space(10.0);
                                ui.separator();
                            }
                            ui.add_space(4.0);
                            ui.label(RichText::new(&day).color(t.text).font(crate::theme::semibold(13.0)));
                            last_day = day;
                        }
                        ui.add_space(6.0);
                        if entry(ui, t, e, h.history_expanded.contains(&e.commit)) {
                            toggle = Some(e.commit.clone());
                        }
                    }
                });
            });
    });
    if let Some(commit) = toggle {
        if let Some(at) = h.history_expanded.iter().position(|c| *c == commit) {
            h.history_expanded.remove(at);
        } else {
            h.history_expanded.push(commit);
        }
    }
    if close {
        h.history_open = false;
    }
    Some(area.response.rect)
}

/// One update: time, channel and commit, then its lines. True when "and N more" / "Show less" was clicked.
fn entry(ui: &mut egui::Ui, t: &Tokens, e: &HistoryEntry, open: bool) -> bool {
    ui.label(RichText::new(format!("{} · {} · {}", clock(e.time), e.channel.label(), short(&e.commit))).color(t.text_dim).size(12.0));
    for ch in e.changes.iter().take(if open { usize::MAX } else { LINES }) {
        ui.label(RichText::new(&ch.message).color(t.text).size(13.0));
    }
    if e.changes.len() > LINES {
        let text = if open { "Show less".to_owned() } else { format!("and {} more", e.changes.len() - LINES) };
        return more_link(ui, t, &text);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_group_as_today_yesterday_then_dates() {
        let now = chrono::Local::now();
        let today = now.date_naive();
        let at = |days: i64| (now - chrono::Duration::days(days)).timestamp();
        assert_eq!(day_label(at(0), today), "Today");
        assert_eq!(day_label(at(1), today), "Yesterday");
        assert_ne!(day_label(at(5), today), day_label(at(6), today));
    }
}
