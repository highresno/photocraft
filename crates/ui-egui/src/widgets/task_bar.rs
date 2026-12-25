//! The contextual task bar (#10890): a small floating bar on the canvas that offers the next steps
//! for what is being edited, as in the reference application. A context (today the Crop tool,
//! `crop_task_bar`) supplies only the controls in the middle; this module owns the rest, so other
//! contexts (Remove Background #2815, selections #2708, #7633, #8106) can reuse it:
//!
//! - the **position rule**: centred under the context's anchor (the crop frame's screen bounds)
//!   with its top [`GAP`] points below the anchor's bottom edge, following the anchor while it
//!   changes; dragged by its grip (or pinned), it stays where it is, its left edge fixed while it
//!   grows; always clamped inside the canvas area;
//! - the **grip**: two columns of three dots on the left, drawn in code;
//! - the **⋯ menu**: Hide bar, Reset bar position, Pin bar position (the reference's Watch quick
//!   video entry is left out);
//! - the **state**: [`TaskBarPlace`] in `Panels` (kept across restarts with the panel layout,
//!   read and set over the control channel), and Hide bar clears Window › Contextual Task Bar.
//!
//! As in the reference application its buttons have no tooltips, only a hover highlight; they
//! still carry accessible names.

use egui::{Color32, CursorIcon, Id, Pos2, Rect, Sense, Stroke, Ui, Vec2, pos2, vec2};

use crate::state::TaskBarPlace;
use crate::theme::Tokens;

/// The bar's top below its anchor's bottom edge, in points (measured: 11 screen px at 100%).
pub const GAP: f32 = 11.0;

/// Height of the bar's buttons, in points.
pub const BUTTON: f32 = 26.0;

/// The bar's one area: only one context shows a bar at a time.
fn area_id() -> Id {
    Id::unique("pc-context-task-bar")
}

/// The bar's ⋯ button, handed to the contents so they place it: the Crop tool shows Cancel and
/// Done after it. Contents that never call [`Self::show`] get it at the end.
pub struct MoreMenu {
    place: TaskBarPlace,
    shown: bool,
    hide: bool,
    picked: Option<TaskBarPlace>,
    /// fork(menus-prompts): extra rows the contents add to the menu (UPSTREAM.md › Contextual task bar).
    pub hr_rows: Vec<HrRow>,
    /// fork(menus-prompts): the key of the extra row picked this frame.
    pub hr_picked: Option<String>,
}

/// fork(menus-prompts): an extra row of the ⋯ menu: a checkbox, at the top level or in the Bar actions submenu,
/// or (`checked: None`) a plain item.
pub struct HrRow {
    pub key: String,
    pub label: String,
    pub checked: Option<bool>,
    pub in_actions: bool,
}

impl MoreMenu {
    /// Draws the ⋯ button (and its menu while open) here.
    pub fn show(&mut self, ui: &mut Ui) {
        if std::mem::replace(&mut self.shown, true) {
            return;
        }
        let (hide, picked, hr) = more_menu(ui, &self.place, &self.hr_rows);
        self.hide |= hide;
        self.picked = picked.or(self.picked);
        self.hr_picked = hr.or(self.hr_picked.take());
    }
}

/// What the bar did this frame.
pub struct Shown<R> {
    /// The bar's screen rect.
    pub rect: Rect,
    /// Hide bar was picked: the caller turns Window › Contextual Task Bar off.
    pub hide: bool,
    /// What the context's contents returned.
    pub inner: R,
    /// fork(menus-prompts): the key of the extra ⋯ menu row picked this frame ([`MoreMenu::hr_rows`]).
    pub hr_picked: Option<String>,
}

/// The size the bar had when it was last drawn (its contents decide it), or a guess before.
fn last_size(ctx: &egui::Context) -> Vec2 {
    ctx.memory(|m| m.area_rect(area_id())).map_or(vec2(300.0, BUTTON + 8.0), |r| r.size())
}

/// fork(menus-prompts): the bar's left edge before it is dragged sits this far left of the canvas area's centre,
/// so the bar starts near the middle and its left edge never moves when its width changes.
pub const HR_HOME_LEFT: f32 = 220.0;

/// fork(menus-prompts): the bar's bottom edge before it is dragged, this far above the canvas area's bottom:
/// clear of the canvas info pill, which grows under it while it shows a message.
pub const HR_HOME_BOTTOM: f32 = 46.0;

/// Where the bar's top-left goes: dragged at `place.at`, else its home near the bottom centre of
/// the canvas area; clamped so a bar of `size` stays inside `area`. A non-finite saved place (a
/// hand-edited preferences file, `ui.set`) counts as not placed.
// fork(menus-prompts): the bar always stands in one place and no longer follows `anchor` (UPSTREAM.md ›
// Contextual task bar): Magnus found a bar that jumps from object to object distracting.
pub fn position(place: &TaskBarPlace, _anchor: Rect, area: Rect, size: Vec2) -> Pos2 {
    let at = place.at.filter(|p| p.iter().all(|v| v.is_finite())).map(|[x, y]| area.min + vec2(x, y));
    let p = at.unwrap_or_else(|| pos2(area.center().x - HR_HOME_LEFT, area.bottom() - HR_HOME_BOTTOM - size.y));
    clamp_into(p, size, area)
}

/// `p` moved so a rect of `size` at it lies inside `area` (its left/top edge wins when it can't fit).
fn clamp_into(p: Pos2, size: Vec2, area: Rect) -> Pos2 {
    let fit = |v: f32, lo: f32, hi: f32| if v.is_finite() { v.min(hi).max(lo) } else { lo };
    pos2(fit(p.x, area.left(), area.right() - size.x), fit(p.y, area.top(), area.bottom() - size.y))
}

/// Draws the bar for `anchor` (screen rect) inside the canvas `area`: grip, then `contents`, which
/// place the ⋯ button with [`MoreMenu::show`]. `place` is updated by a drag on the grip and by the
/// menu; `None` when `area` is degenerate.
pub fn show<R>(
    ctx: &egui::Context,
    place: &mut TaskBarPlace,
    anchor: Rect,
    area: Rect,
    contents: impl FnOnce(&mut Ui, &mut MoreMenu) -> R,
) -> Option<Shown<R>> {
    if !(anchor.is_finite() && area.is_finite() && area.is_positive()) {
        return None;
    }
    let size = last_size(ctx);
    let at = position(place, anchor, area, size);
    // Pin bar position, or a pin set over the control channel: the bar freezes where it is now.
    if place.pinned && place.at.is_none() {
        place.at = Some((at - area.min).into());
    }
    let t = Tokens::get(ctx);
    let mut moved = None;
    let mut menu = MoreMenu { place: *place, shown: false, hide: false, picked: None, hr_rows: Vec::new(), hr_picked: None };
    let out = egui::Area::new(area_id()).order(egui::Order::Middle).fixed_pos(at).constrain(false).show(ctx, |ui| {
        egui::Frame::NONE
            .fill(crate::panels::hr_focus_mode::bar_fill(ctx, t.card)) // fork(panels): UPSTREAM.md › Focus mode
            .stroke(Stroke::new(1.0, t.field_border))
            .corner_radius(t.radius)
            .inner_margin(egui::Margin::symmetric(4, 4))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if let Some(d) = grip(ui, t) {
                        moved = Some(d);
                    }
                    let inner = contents(ui, &mut menu);
                    menu.show(ui);
                    inner
                })
                .inner
            })
            .inner
    });
    let rect = out.response.rect;
    if let Some(d) = moved {
        // A dragged bar stays where it is dropped and no longer follows the frame.
        let p = clamp_into(at + d, rect.size(), area);
        place.at = Some((p - area.min).into());
    }
    if let Some(p) = menu.picked {
        *place = p;
        if place.pinned {
            place.at = Some((at - area.min).into());
        }
    }
    // The first frame only measures the contents: draw again at the measured size.
    if rect.size() != size {
        ctx.request_repaint();
    }
    Some(Shown { rect, hide: menu.hide, inner: out.inner, hr_picked: menu.hr_picked })
}

/// The grip: two columns of three dots. Returns the drag's movement this frame.
fn grip(ui: &mut Ui, t: Tokens) -> Option<Vec2> {
    let (rect, resp) = ui.allocate_exact_size(vec2(12.0, BUTTON), Sense::drag());
    let resp = resp.on_hover_cursor(CursorIcon::Grab);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tl!("Move bar")));
    let dot: Color32 = if resp.hovered() || resp.dragged() { t.text } else { t.icon };
    for col in [-2.0, 2.0] {
        for row in [-4.0, 0.0, 4.0] {
            ui.painter().circle_filled(rect.center() + vec2(col, row), 1.1, dot);
        }
    }
    if resp.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        return Some(resp.drag_delta()).filter(|d| *d != Vec2::ZERO);
    }
    None
}

/// The ⋯ button and its menu. Returns whether Hide bar was picked, the place Reset asks for and
/// the key of a picked extra row.
fn more_menu(ui: &mut Ui, _place: &TaskBarPlace, hr_rows: &[HrRow]) -> (bool, Option<TaskBarPlace>, Option<String>) {
    let r = crate::icons::button_with_icon_size_tip(ui, "ellipsis", BUTTON, 14.0, false, tl!("More options"), true);
    let mut out = (false, None, None);
    egui::Popup::menu(&r).show(|ui| {
        ui.set_min_width(190.0);
        let item = |ui: &mut Ui, icon: &str, label: &str| {
            let mut atoms = egui::Atoms::default();
            atoms.push_right(crate::icons::image(icon, 14.0, Tokens::get(ui.ctx()).icon));
            atoms.push_right(label.to_owned());
            ui.add(egui::Button::new(atoms)).clicked()
        };
        if item(ui, "eye-off", tl!("Hide bar")) {
            out.0 = true;
            ui.close();
        }
        if item(ui, "rotate-ccw", tl!("Reset bar position")) {
            out.1 = Some(TaskBarPlace::default());
            ui.close();
        }
        // fork(menus-prompts): no Pin bar position: the bar always stays where it is (UPSTREAM.md › Contextual
        // task bar). The extra rows the contents asked for follow.
        if !hr_rows.is_empty() {
            ui.separator();
        }
        for row in hr_rows.iter().filter(|r| !r.in_actions) {
            if hr_row(ui, row) {
                out.2 = Some(row.key.clone());
            }
        }
        let actions: Vec<&HrRow> = hr_rows.iter().filter(|r| r.in_actions).collect();
        if !actions.is_empty() {
            ui.menu_button(tl!("Bar actions"), |ui| {
                for row in actions {
                    if hr_row(ui, row) {
                        out.2 = Some(row.key.clone());
                    }
                }
            });
        }
        // The reference's Watch quick video entry opens a tutorial video: not offered.
    });
    out
}

/// fork(menus-prompts): one extra ⋯ menu row; whether it was clicked. A checkbox row leaves the menu open.
fn hr_row(ui: &mut Ui, row: &HrRow) -> bool {
    match row.checked {
        Some(on) => {
            let mut v = on;
            ui.checkbox(&mut v, row.label.as_str()).clicked()
        }
        None => {
            let clicked = ui.button(row.label.as_str()).clicked();
            if clicked {
                ui.close();
            }
            clicked
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect { min: pos2(0.0, 40.0), max: pos2(800.0, 640.0) };
    const SIZE: Vec2 = vec2(300.0, 34.0);

    // fork(menus-prompts): the bar has one home and ignores its anchor (UPSTREAM.md › Contextual task bar).
    #[test]
    fn stands_at_its_home_whatever_the_anchor() {
        let a = Rect::from_min_max(pos2(100.0, 100.0), pos2(500.0, 400.0));
        let home = position(&TaskBarPlace::default(), a, AREA, SIZE);
        assert!(home.x < AREA.center().x && home.y + SIZE.y < AREA.bottom(), "near the bottom centre: {home:?}");
        let moved = a.translate(vec2(250.0, -60.0));
        assert_eq!(position(&TaskBarPlace::default(), moved, AREA, SIZE), home);
        assert_eq!(position(&TaskBarPlace::default(), a, AREA, vec2(520.0, 34.0)).x, home.x, "its left edge stays when it grows");
    }

    #[test]
    fn a_placed_bar_keeps_its_place_and_its_left_edge() {
        let anchor = Rect::from_min_max(pos2(100.0, 100.0), pos2(500.0, 400.0));
        let place = TaskBarPlace { pinned: false, at: Some([20.0, 30.0]) };
        assert_eq!(position(&place, anchor, AREA, SIZE), pos2(20.0, 70.0));
        let moved = anchor.translate(vec2(90.0, 50.0));
        assert_eq!(position(&place, moved, AREA, vec2(420.0, 34.0)), pos2(20.0, 70.0), "grows to the right, stays put");
    }

    #[test]
    fn hostile_places_never_leave_the_area() {
        let anchor = Rect::from_min_max(pos2(100.0, 100.0), pos2(500.0, 400.0));
        for at in [[f32::NAN, 0.0], [f32::INFINITY, 1.0], [1e30, -1e30]] {
            let p = position(&TaskBarPlace { pinned: true, at: Some(at) }, anchor, AREA, SIZE);
            assert!(AREA.contains(p), "{at:?} -> {p:?}");
        }
        // A bar wider than the area keeps its left edge on the area's.
        assert_eq!(position(&TaskBarPlace::default(), anchor, AREA, vec2(1200.0, 34.0)).x, 0.0);
    }
}
