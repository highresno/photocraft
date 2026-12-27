//! fork(panels): Focus mode (UPSTREAM.md › Focus mode). `window.hrFocusMode` (Tab) slides the toolbar,
//! the dock and the title bar out to their own sides, leaving the canvas and the panels chosen
//! for the layout profile as floating windows (Layers on the right and Properties on the left by
//! default). Tools come from the Q wheel unless Tools is one of the chosen windows. Ctrl-click a
//! panel in the Window menu to add it to or remove it from the current profile's Focus mode.
//! Window places and sizes are kept per profile. Hovering the top edge brings the title bar back.
//!
//! While sliding, the toolbar and the dock column are drawn in children of the frame's UI that are
//! moved off their edge, and spacer panels the size of their visible part keep the canvas beside
//! them, so the canvas grows and shrinks with the slide instead of jumping at the end.

use egui::{Color32, Rect, UiBuilder, pos2, vec2};
use serde::{Deserialize, Serialize};

use super::{PhotocraftApp, Tokens};

/// The shell command (default key Tab).
pub const ID: &str = "window.hrFocusMode";
/// How long the slide takes, in seconds.
const SLIDE: f32 = 0.28;
/// The id Focus mode uses for the toolbar (`window.panel.tools` in the Window menu).
const TOOLBAR: &str = "toolbar";
/// Room between a window and the canvas edge it starts against.
const EDGE: f32 = 24.0;
/// The floating windows' header height.
const HEADER: f32 = 20.0;

/// One window of a profile's Focus mode: a dock panel id (or [`TOOLBAR`]) and, once it has been
/// shown, its place and content size (`[x, y, width, height]`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FocusWindow {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rect: Option<[f32; 4]>,
}

fn anim_id() -> egui::Id {
    egui::Id::unique("hr-focus-mode")
}

fn defaults() -> Vec<FocusWindow> {
    ["layers", "properties"].iter().map(|id| FocusWindow { id: (*id).into(), rect: None }).collect()
}

/// The current layout profile's Focus windows.
fn windows(app: &PhotocraftApp) -> Vec<FocusWindow> {
    app.ui.panels.hr_focus_windows.get(&app.ui.workspace).cloned().unwrap_or_else(defaults)
}

fn windows_mut(app: &mut PhotocraftApp) -> &mut Vec<FocusWindow> {
    let ws = app.ui.workspace.clone();
    app.ui.panels.hr_focus_windows.entry(ws).or_insert_with(defaults)
}

/// What a layout switch (or Revert to Saved) must not take from a saved layout: whether Focus
/// mode is on, every profile's Focus windows, the icon flyouts' widths and the task bar's
/// ⋯ choices (Bar actions, Icons only). A saved layout's copy of
/// `Panels` holds them only because it is the whole struct; the live values win.
pub(crate) struct Live {
    focus: bool,
    windows: std::collections::BTreeMap<String, Vec<FocusWindow>>,
    flyouts: std::collections::BTreeMap<String, f32>,
    // fork(menus-prompts): the task bar's ⋯ choices are preferences, not part of a layout.
    bar_actions: std::collections::BTreeMap<String, std::collections::BTreeMap<String, bool>>,
    bar_icons_only: bool,
    fx_blend_inline: bool,
    // The layout tabs' order and the layouts' unsaved panels (UPSTREAM.md › Layout tabs).
    layout_order: Vec<String>,
    layout_live: std::collections::BTreeMap<String, serde_json::Value>,
}

impl Live {
    pub(crate) fn take(app: &mut PhotocraftApp) -> Self {
        let p = &mut app.ui.panels;
        Self {
            focus: p.hr_focus,
            windows: std::mem::take(&mut p.hr_focus_windows),
            flyouts: std::mem::take(&mut p.hr_flyout_widths),
            bar_actions: std::mem::take(&mut p.hr_task_bar_actions),
            bar_icons_only: p.hr_task_bar_icons_only,
            fx_blend_inline: p.hr_fx_blend_inline,
            layout_order: std::mem::take(&mut p.hr_layout_order),
            layout_live: std::mem::take(&mut p.hr_layout_live),
        }
    }

    pub(crate) fn put_back(self, app: &mut PhotocraftApp) {
        let p = &mut app.ui.panels;
        (p.hr_focus, p.hr_focus_windows, p.hr_flyout_widths) = (self.focus, self.windows, self.flyouts);
        (p.hr_task_bar_actions, p.hr_task_bar_icons_only) = (self.bar_actions, self.bar_icons_only);
        p.hr_fx_blend_inline = self.fx_blend_inline; // fork(live-effects)
        (p.hr_layout_order, p.hr_layout_live) = (self.layout_order, self.layout_live);
    }

    /// Leaves them out of a layout being saved (the `panels` object of a workspace).
    pub(crate) fn strip(panels: &mut serde_json::Map<String, serde_json::Value>) {
        panels.remove("hr_focus_windows");
        panels.remove("hr_flyout_widths");
        panels.remove("hr_task_bar_actions");
        panels.remove("hr_task_bar_icons_only");
        panels.remove("hr_fx_blend_inline");
        panels.remove("hr_layout_order");
        panels.remove("hr_layout_live");
    }
}

/// A saved layout was renamed: its Focus windows go with it.
pub(crate) fn rename_profile(app: &mut PhotocraftApp, from: &str, to: &str) {
    if let Some(list) = app.ui.panels.hr_focus_windows.remove(from) {
        app.ui.panels.hr_focus_windows.insert(to.to_owned(), list);
    }
}

/// A layout was saved from `from` as `to`: a new `to` starts with `from`'s Focus windows.
pub(crate) fn copy_profile(app: &mut PhotocraftApp, from: &str, to: &str) {
    let map = &mut app.ui.panels.hr_focus_windows;
    if from != to && !map.contains_key(to)
        && let Some(list) = map.get(from).cloned()
    {
        map.insert(to.to_owned(), list);
    }
}

/// A saved layout was deleted: its Focus windows go too.
pub(crate) fn forget_profile(app: &mut PhotocraftApp, name: &str) {
    app.ui.panels.hr_focus_windows.remove(name);
}

/// Turn Focus mode on or off.
pub fn toggle(app: &mut PhotocraftApp) -> serde_json::Value {
    app.ui.panels.hr_focus = !app.ui.panels.hr_focus;
    serde_json::json!({ "focus": app.ui.panels.hr_focus })
}

/// How far into Focus mode the frame is: 0 shows everything, 1 is the canvas and the chosen
/// windows alone. Animated, so it moves between the two over [`SLIDE`]. Also tells the Window
/// menu which rows to mark this frame.
pub fn progress(app: &PhotocraftApp, ctx: &egui::Context) -> f32 {
    let marked: Vec<String> = windows(app).iter().map(|w| menu_id(&w.id)).collect();
    ctx.data_mut(|d| d.insert_temp(anim_id().with("menu-marks"), marked));
    let t = ctx.animate_bool_with_time_and_easing(anim_id(), app.ui.panels.hr_focus, SLIDE, egui::emath::easing::cubic_in_out);
    let opacity = if app.ui.panels.hr_focus { Some(window_opacity(app)) } else { None };
    ctx.data_mut(|d| d.insert_temp(anim_id().with("opacity"), opacity));
    if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 }
}

/// Preferences › Interface › Focus Mode Window Background Opacity, as 0.4–1.
fn window_opacity(app: &PhotocraftApp) -> f32 {
    let opacity = app.session.prefs().interface.focus_window_opacity;
    if opacity.is_finite() { (opacity / 100.0).clamp(0.4, 1.0) } else { 1.0 }
}

/// A floating bar's background in Focus mode: `fill` made solid, then faded by the Focus window
/// opacity; outside Focus mode `fill` as it is. For the contextual task bar, which has no app.
pub fn bar_fill(ctx: &egui::Context, fill: Color32) -> Color32 {
    match ctx.data(|d| d.get_temp::<Option<f32>>(anim_id().with("opacity"))).flatten() {
        Some(opacity) => Color32::from_rgb(fill.r(), fill.g(), fill.b()).gamma_multiply(opacity),
        None => fill,
    }
}

fn menu_id(id: &str) -> String {
    format!("window.panel.{}", if id == TOOLBAR { "tools" } else { id })
}

/// The Focus window a Window menu row stands for, if it can be one.
fn from_menu(menu: &str) -> Option<String> {
    let raw = menu.strip_prefix("window.panel.")?;
    if raw == "tools" {
        return Some(TOOLBAR.into());
    }
    crate::panel_docking::normalize(raw).map(str::to_owned)
}

/// A Ctrl-click on a Window menu panel row: add it to or remove it from the current profile's
/// Focus mode. True when it was such a click (the menu then runs nothing else).
pub fn menu_click(app: &mut PhotocraftApp, ctx: &egui::Context, menu: &str) -> bool {
    if !ctx.input(|i| i.modifiers.command) {
        return false;
    }
    let Some(id) = from_menu(menu) else { return false };
    let list = windows_mut(app);
    let added = if let Some(at) = list.iter().position(|w| w.id == id) {
        list.remove(at);
        false
    } else {
        list.push(FocusWindow { id: id.clone(), rect: None });
        true
    };
    let name = title(&id).unwrap_or(id.as_str()).to_string();
    app.ui.status = if added { format!("{name} shows in Focus Mode") } else { format!("{name} no longer shows in Focus Mode") };
    app.ui.status_error = false;
    true
}

/// A Ctrl-click on a row [`menu_click`] takes: the menu stays open so several can be picked.
pub fn keeps_menu_open(ctx: &egui::Context, menu: &str) -> bool {
    ctx.input(|i| i.modifiers.command) && from_menu(menu).is_some()
}

/// The small mark on a Window menu row whose panel shows in Focus mode: at the row's right end,
/// before its shortcut, clear of the checkmark column.
pub fn menu_marker(ui: &egui::Ui, menu: &str, shortcut: Option<&str>, row: &egui::Response) {
    if !menu.starts_with("window.panel.") {
        return;
    }
    let marked = ui.ctx().data(|d| d.get_temp::<Vec<String>>(anim_id().with("menu-marks"))).unwrap_or_default();
    if marked.iter().any(|m| m == menu) {
        let tk = Tokens::get(ui.ctx());
        let font = egui::TextStyle::Button.resolve(ui.style());
        let keys = shortcut.map_or(0.0, |sc| ui.painter().layout_no_wrap(crate::shortcuts::pretty(sc), font, tk.text).size().x + 10.0);
        let x = row.rect.right() - ui.spacing().button_padding.x - keys - 3.0;
        ui.painter().circle_filled(pos2(x, row.rect.center().y), 3.0, tk.accent);
        row.clone().on_hover_text(tl!("Shown in Focus Mode (Ctrl-click to remove)"));
    }
}

fn title(id: &str) -> Option<&'static str> {
    if id == TOOLBAR { Some("Tools") } else { crate::panel_docking::hr_panel_title(id) }
}

/// Draw the window's content area in Focus mode, or on the way in or out of it (`t` > 0): the
/// title bar too, which the frame leaves to this. `toolbar_shown` and `docking` are what the
/// normal layout would show.
pub fn show(app: &mut PhotocraftApp, ui: &mut egui::Ui, t: f32, toolbar_shown: bool, docking: bool, backdrop: Color32) {
    let ctx = ui.ctx().clone();
    let tk = Tokens::get(&ctx);
    let sliding = t < 1.0;
    let chosen = windows(app);
    let keep_toolbar = toolbar_shown && chosen.iter().any(|w| w.id == TOOLBAR);

    // The title bar slides up; at the top edge a hover brings it back over the canvas.
    let outer = ui.available_rect_before_wrap();
    let title_h = if app.ui.panels.menu_bar { crate::titlebar::bar_height(app, &ctx, if tk.pro { 32.0 } else { 38.0 }) } else { 0.0 };
    let shown_id = anim_id().with("title-shown");
    let was_shown = ctx.data(|d| d.get_temp::<bool>(shown_id)).unwrap_or(false);
    let pointer = ctx.input(|i| i.pointer.hover_pos());
    let near_top = pointer.is_some_and(|p| outer.x_range().contains(p.x) && p.y <= outer.top() + 4.0);
    let over_bar = pointer.is_some_and(|p| p.y <= outer.top() + title_h + 8.0);
    let reveal = !sliding && title_h > 0.0 && (near_top || (was_shown && (over_bar || egui::Popup::is_any_open(&ctx) || crate::menu_nav::is_open(&ctx))));
    ctx.data_mut(|d| d.insert_temp(shown_id, reveal));
    let r = ctx.animate_bool_with_time(anim_id().with("title"), reveal, 0.15);
    let hidden = t * (1.0 - r);
    let title_gap = (1.0 - t) * title_h;
    if title_gap >= 0.5 {
        egui::Panel::top("hr-focus-gap-top").resizable(false).show_separator_line(false).exact_size(title_gap).frame(egui::Frame::NONE).show(ui, |_| {});
    }

    let full = ui.available_rect_before_wrap();
    let toolbar_right = app.ui.panels.toolbar_side.resolve() == crate::state::ToolbarSide::Right;
    let dock_right = !crate::direction::is_rtl();
    // The dock column can only be drawn apart from the canvas while nothing else is docked beside
    // the canvas (the same rule as the dock-edge layout); otherwise it just goes at once.
    let dock_slides = sliding && docking && crate::panel_docking::canvas_alone(app);
    let toolbar_w = if toolbar_shown { super::toolbar::toolbar_width(tk.pro, false) } else { 0.0 };
    let dock_w_id = anim_id().with("dock-width");
    let dock_w: f32 = if dock_slides { ctx.data(|d| d.get_temp(dock_w_id)).unwrap_or(320.0) } else { 0.0 };

    // A chosen toolbar stays where it is; otherwise it is moved off its edge by the part gone.
    if keep_toolbar {
        super::toolbar(app, ui);
    } else if sliding && toolbar_shown {
        let dx = t * toolbar_w;
        let rect = full.translate(vec2(if toolbar_right { dx } else { -dx }, 0.0));
        let mut child = ui.new_child(UiBuilder::new().max_rect(rect).id_salt("hr-focus-toolbar"));
        super::toolbar(app, &mut child);
    }
    // The dock column (and its icon rail), the same way.
    if dock_slides {
        let dx = t * dock_w;
        let rect = full.translate(vec2(if dock_right { dx } else { -dx }, 0.0));
        let mut child = ui.new_child(UiBuilder::new().max_rect(rect).id_salt("hr-focus-dock"));
        super::dock_panel(app, &mut child);
        let used = rect.width() - child.available_rect_before_wrap().width();
        if used.is_finite() && used > 0.0 {
            ctx.data_mut(|d| d.insert_temp(dock_w_id, used));
        }
    }

    // Spacers as wide as the visible part of each, so the canvas fills exactly what is left.
    let keep = 1.0 - t;
    let (mut left, mut right) = (0.0_f32, 0.0_f32);
    let toolbar_gap = if sliding && !keep_toolbar { toolbar_w * keep } else { 0.0 };
    let dock_gap = dock_w * keep;
    if toolbar_right {
        right += toolbar_gap
    } else {
        left += toolbar_gap
    }
    if dock_right {
        right += dock_gap
    } else {
        left += dock_gap
    }
    for (id, size, is_left) in [("hr-focus-gap-left", left, true), ("hr-focus-gap-right", right, false)] {
        if size >= 0.5 {
            let panel = if is_left { egui::Panel::left(id) } else { egui::Panel::right(id) };
            panel.resizable(false).show_separator_line(false).exact_size(size).frame(egui::Frame::NONE).show(ui, |_| {});
        }
    }
    egui::CentralPanel::default().frame(egui::Frame::NONE.fill(backdrop)).show(ui, |ui| {
        crate::canvas::document_area(app, ui);
    });

    // The title bar over the canvas, moved up by the hidden part, and the mark that says it's there.
    if title_h > 0.0 {
        if hidden < 0.999 {
            let rect = Rect::from_min_max(pos2(outer.left(), outer.top() - hidden * title_h), outer.max);
            let mut child = ui.new_child(UiBuilder::new().max_rect(rect).id_salt("hr-focus-title"));
            super::title_bar(app, &mut child);
        }
        let mark = t * (1.0 - r);
        if mark > 0.01 {
            let pill = Rect::from_center_size(pos2(outer.center().x, outer.top() + 4.0), vec2(44.0, 4.0));
            ui.painter().rect_filled(pill, 2.0, tk.text_dim.gamma_multiply(0.7 * mark));
        }
    }

    if !sliding && app.session.active().is_some() {
        floating_windows(app, &ctx, &tk, &chosen);
    }
}

/// Where a window starts the first time: against its side of the canvas, centred on its height.
fn default_rect(id: &str, canvas: Rect, index: usize) -> Rect {
    let size = match id {
        "layers" => vec2(300.0, 520.0),
        "properties" => vec2(300.0, 440.0),
        _ => vec2(280.0, 380.0),
    };
    let size = vec2(size.x, size.y.min((canvas.height() - 2.0 * EDGE).max(160.0)));
    let step = index.saturating_sub(1) as f32 * 28.0;
    let y = canvas.center().y - size.y / 2.0 + step;
    let x = if id == "properties" { canvas.left() + EDGE } else { canvas.right() - size.x - EDGE - step };
    Rect::from_min_size(pos2(x, y.max(canvas.top() + 8.0)), size)
}

fn floating_windows(app: &mut PhotocraftApp, ctx: &egui::Context, tk: &Tokens, chosen: &[FocusWindow]) {
    let canvas = app.last_canvas_rect;
    let ws = app.ui.workspace.clone();
    // Preferences › Interface: only the background fades; the content stays opaque.
    let opacity = window_opacity(app);
    let frame = egui::Frame::window(&ctx.global_style())
        .fill(Color32::from_rgb(tk.card.r(), tk.card.g(), tk.card.b()).gamma_multiply(opacity))
        .shadow(egui::Shadow::NONE)
        .stroke(egui::Stroke::new(1.0, tk.card_border))
        .corner_radius(egui::CornerRadius::same(tk.radius_lg as u8))
        .inner_margin(egui::Margin { left: 8, right: 4, top: 2, bottom: 6 });
    let mut updates: Vec<(String, [f32; 4])> = Vec::new();
    let mut closed: Vec<String> = Vec::new();
    for (index, win) in chosen.iter().enumerate() {
        if win.id == TOOLBAR {
            continue;
        }
        let Some(name) = title(&win.id) else { continue };
        let start = win
            .rect
            .filter(|r| r.iter().all(|v| v.is_finite()) && r[2] > 40.0 && r[3] > 40.0)
            .map_or_else(|| default_rect(&win.id, canvas, index), |[x, y, w, h]| Rect::from_min_size(pos2(x, y), vec2(w, h)));
        let mut open = true;
        let mut close = false;
        let mut moved = egui::Vec2::ZERO;
        let mut content = start.size();
        let shown = egui::Window::new(tl!(name))
            .id(egui::Id::unique(("hr-focus-window", ws.as_str(), win.id.as_str())))
            // Only the header moves it (below): a drag in the body or in a popup opened from it
            // must never move the window.
            .current_pos(start.min)
            .movable(false)
            .default_size(start.size())
            .min_size(vec2(180.0, 120.0))
            .resizable(true)
            .collapsible(false)
            .constrain(true)
            .frame(frame)
            .title_bar(false)
            .open(&mut open)
            .show(ctx, |ui| {
                // The window's size is the user's (or the saved one): draw into exactly that box,
                // so content that fills its width can't widen the window frame by frame.
                content = ui.available_size();
                let rect = Rect::from_min_size(ui.cursor().min, content);
                ui.advance_cursor_after_rect(rect);
                let mut ui = ui.new_child(UiBuilder::new().max_rect(rect).id_salt("hr-focus-window-body"));
                ui.set_clip_rect(rect.intersect(ui.clip_rect()));
                // A slim header: small title, small close button; the empty part drags the window.
                let head = Rect::from_min_size(rect.min, vec2(rect.width(), HEADER));
                let grip = Rect::from_min_max(head.min, pos2(head.right() - 22.0, head.bottom()));
                let drag = ui.interact(grip, ui.scope_id().with("hr-focus-grip"), egui::Sense::drag());
                if drag.dragged() {
                    moved = drag.drag_delta();
                }
                if drag.hovered() || drag.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                }
                ui.painter().text(head.left_center(), egui::Align2::LEFT_CENTER, tl!(name), egui::FontId::proportional(11.5), tk.text_dim);
                let x = Rect::from_center_size(pos2(head.right() - 9.0, head.center().y), vec2(18.0, 18.0));
                if crate::icons::button(&mut ui.new_child(UiBuilder::new().max_rect(x)), "x", 18.0, false, tl!("Close")).clicked() {
                    close = true;
                }
                let body = Rect::from_min_max(pos2(rect.left(), head.bottom() + 2.0), rect.max);
                let mut body_ui = ui.new_child(UiBuilder::new().max_rect(body).id_salt("hr-focus-window-panel"));
                body_ui.set_clip_rect(body.intersect(ui.clip_rect()));
                crate::panel_docking::hr_panel_body(app, &mut body_ui, &win.id);
            });
        if !open || close {
            closed.push(win.id.clone());
        } else if let Some(shown) = shown {
            let at = shown.response.rect.min + moved;
            let now = [at.x, at.y, content.x, content.y];
            if now.iter().all(|v| v.is_finite()) && win.rect.is_none_or(|old| old.iter().zip(now).any(|(a, b)| (a - b).abs() > 0.5)) {
                updates.push((win.id.clone(), now));
            }
        }
    }
    if updates.is_empty() && closed.is_empty() {
        return;
    }
    let list = windows_mut(app);
    list.retain(|w| !closed.contains(&w.id));
    for (id, rect) in updates {
        if let Some(w) = list.iter_mut().find(|w| w.id == id) {
            w.rect = Some(rect);
        }
    }
}
