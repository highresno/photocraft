//! fork: Focus mode (UPSTREAM.md › Focus mode). `window.hrFocusMode` (N) slides the toolbar and
//! the dock out to their own sides of the window, leaving the canvas and a floating Layers card
//! on the right; pressing it again slides them back.
//!
//! While sliding, the toolbar and the dock column are drawn in children of the frame's UI that are
//! moved off their edge, and spacer panels the width of their visible part keep the canvas beside
//! them, so the canvas grows and shrinks with the slide instead of jumping at the end.

use egui::{Color32, CornerRadius, Rect, Stroke, UiBuilder, pos2, vec2};

use super::{PhotocraftApp, Tokens};

/// The shell command (default key N).
pub const ID: &str = "window.hrFocusMode";
/// How long the slide takes, in seconds.
const SLIDE: f32 = 0.28;
/// The floating Layers card's width.
const CARD_W: f32 = 300.0;

fn anim_id() -> egui::Id {
    egui::Id::unique("hr-focus-mode")
}

/// Turn focus mode on or off.
pub fn toggle(app: &mut PhotocraftApp) -> serde_json::Value {
    app.ui.panels.hr_focus = !app.ui.panels.hr_focus;
    serde_json::json!({ "focus": app.ui.panels.hr_focus })
}

/// How far into focus mode the frame is: 0 shows everything, 1 is the canvas and the Layers card
/// alone. Animated, so it moves between the two over [`SLIDE`].
pub fn progress(app: &PhotocraftApp, ctx: &egui::Context) -> f32 {
    let t = ctx.animate_bool_with_time_and_easing(anim_id(), app.ui.panels.hr_focus, SLIDE, egui::emath::easing::cubic_in_out);
    if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 }
}

/// Draw the area under the title bar in focus mode, or on the way in or out of it (`t` > 0).
/// `toolbar_shown` and `docking` are what the normal layout would show.
pub fn show(app: &mut PhotocraftApp, ui: &mut egui::Ui, t: f32, toolbar_shown: bool, docking: bool, backdrop: Color32) {
    let ctx = ui.ctx().clone();
    let tk = Tokens::get(&ctx);
    let full = ui.available_rect_before_wrap();
    let sliding = t < 1.0;
    let toolbar_right = app.ui.panels.toolbar_side.resolve() == crate::state::ToolbarSide::Right;
    let dock_right = !crate::direction::is_rtl();
    // The dock column can only be drawn apart from the canvas while nothing else is docked beside
    // the canvas (the same rule as the dock-edge layout); otherwise it just goes at once.
    let dock_slides = sliding && docking && crate::panel_docking::canvas_alone(app);
    let toolbar_w = if toolbar_shown { super::toolbar::toolbar_width(tk.pro, false) } else { 0.0 };
    let dock_w_id = anim_id().with("dock-width");
    let dock_w: f32 = if dock_slides { ctx.data(|d| d.get_temp(dock_w_id)).unwrap_or(320.0) } else { 0.0 };

    // The toolbar, moved off its edge by the part already gone.
    if sliding && toolbar_shown {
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
    let toolbar_gap = if sliding { toolbar_w * keep } else { 0.0 };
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
    if app.session.active().is_some() {
        layers_card(app, &ctx, &tk, t);
    }
}

/// The floating Layers card at the canvas's right edge; it slides in from the right as the dock
/// goes.
fn layers_card(app: &mut PhotocraftApp, ctx: &egui::Context, tk: &Tokens, t: f32) {
    let canvas = app.last_canvas_rect;
    let margin = 12.0;
    let height = (canvas.height() - 2.0 * margin).clamp(160.0, 720.0);
    let slide = (1.0 - t) * (CARD_W + 2.0 * margin);
    let pos = pos2(canvas.right() - CARD_W - margin + slide, canvas.top() + margin);
    let frame = egui::Frame::NONE
        .fill(tk.card)
        .stroke(Stroke::new(1.0, tk.card_border))
        .corner_radius(CornerRadius::same(tk.radius_lg as u8))
        .shadow(egui::Shadow { offset: [0, 12], blur: 36, spread: 0, color: tk.shadow })
        .inner_margin(egui::Margin::same(10));
    egui::Area::new(anim_id().with("layers-card")).order(egui::Order::Middle).fixed_pos(pos).show(ctx, |ui| {
        ui.set_opacity(t);
        frame.show(ui, |ui| {
            let inner = vec2(CARD_W - 20.0, height - 20.0);
            ui.set_width(inner.x);
            ui.label(egui::RichText::new(tl!("Layers")).strong().color(tk.text));
            ui.add_space(4.0);
            let body = Rect::from_min_size(ui.cursor().min, vec2(inner.x, (inner.y - 24.0).max(80.0)));
            let mut body_ui = ui.new_child(UiBuilder::new().max_rect(body).id_salt("hr-focus-layers-body"));
            body_ui.set_clip_rect(body.intersect(ui.clip_rect()));
            body_ui.set_min_height(body.height());
            super::dock_body(app, &mut body_ui, crate::dock::Group::Layers, 0);
            ui.allocate_rect(body, egui::Sense::hover());
        });
    });
}
