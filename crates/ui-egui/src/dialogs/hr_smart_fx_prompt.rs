//! fork: "Where should the effects go?" when a layer with effects is converted to a Smart Object
//! (UPSTREAM.md › Effects on Convert to Smart Object).
//!
//! Convert to Smart Object from a menu, the Layers panel, the task bar or a shortcut, on layers
//! with live effects, asks first: keep the effects on the Smart Object (applied outside, still
//! editable in its own Effects list) or move them inside its contents with the layer. "Don't ask
//! again" remembers the answer in Preferences › General › Effects When Converting to Smart
//! Object, where "Ask Every Time" brings the question back. Opened from the Layers panel's
//! right-click menu it appears at the pointer, otherwise in the middle of the window.
//! Automation and explicit `{"effects":"inside"|"outside"}` params never ask.

use photocraft_engine::prefs::SmartObjectEffects;
use serde_json::{Value, json};

use crate::PhotocraftApp;

const ID: &str = "layer.smartObjects.convertToSmartObject";

/// The conversion waiting for an answer.
#[derive(Clone)]
struct Pending {
    params: Value,
    at: Option<egui::Pos2>,
    remember: bool,
    many: bool,
}

fn pending_id() -> egui::Id {
    egui::Id::unique("hr-smart-fx-prompt")
}

fn anchor_id() -> egui::Id {
    egui::Id::unique("hr-smart-fx-prompt-anchor")
}

/// The Layers panel is about to run Convert to Smart Object from its right-click menu: the
/// prompt, if any, opens at the pointer.
pub fn anchor_at_pointer(ctx: &egui::Context) {
    if let Some(pos) = ctx.pointer_latest_pos() {
        ctx.data_mut(|d| d.insert_temp(anchor_id(), pos));
    }
}

/// Convert to Smart Object as the user chose it: run it with the remembered answer, or open the
/// prompt (`Some`), or leave it to the usual path (`None`).
pub fn intercept(app: &mut PhotocraftApp, ctx: &egui::Context, id: &str, params: &Value) -> Option<Result<Value, String>> {
    if id != ID {
        return None;
    }
    let at = ctx.data_mut(|d| d.remove_temp::<egui::Pos2>(anchor_id()));
    if app.automation_input || params.get("effects").is_some() || !photocraft_engine::smart_cmds::convert_has_effects(&app.session, params) {
        return None;
    }
    let base = if params.is_object() { params.clone() } else { json!({}) };
    let with = |effects: &str| {
        let mut p = base.clone();
        if let Some(o) = p.as_object_mut() {
            o.insert("effects".into(), json!(effects));
        }
        p
    };
    match app.session.prefs().general.smart_object_effects {
        SmartObjectEffects::Outside => Some(app.run(ID, with("outside"))),
        SmartObjectEffects::Inside => Some(app.run(ID, with("inside"))),
        SmartObjectEffects::Ask => {
            let many = app.session.active().is_some_and(|s| s.selected_layers().len() > 1) && base.get("layer").is_none();
            ctx.data_mut(|d| d.insert_temp(pending_id(), Pending { params: base, at, remember: false, many }));
            Some(Ok(json!({"dialog": "smartObjectEffects"})))
        }
    }
}

/// One of the two choice buttons: icon, title and a line on what it does.
fn choice(ui: &mut egui::Ui, icon: &str, title: &str, detail: &str, default: bool) -> egui::Response {
    let t = crate::theme::Tokens::get(ui.ctx());
    let size = egui::vec2(150.0, 104.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{title}. {detail}")));
    let hovered = response.hovered() || response.has_focus();
    let (fill, border) = match (hovered, default) {
        (true, _) => (t.hover, t.accent),
        (false, true) => (t.field, t.accent_border),
        (false, false) => (t.field, t.field_border),
    };
    let painter = ui.painter_at(rect.expand(2.0));
    painter.rect(rect, t.radius_lg, fill, egui::Stroke::new(if hovered { 1.5 } else { 1.0 }, border), egui::StrokeKind::Inside);
    let icon_rect = egui::Rect::from_center_size(egui::pos2(rect.center().x, rect.top() + 24.0), egui::Vec2::splat(22.0));
    crate::icons::paint(ui, icon_rect, icon, 22.0, t.icon);
    painter.text(egui::pos2(rect.center().x, rect.top() + 50.0), egui::Align2::CENTER_CENTER, title, crate::theme::semibold(12.5), t.text);
    let galley = painter.layout(detail.to_string(), egui::FontId::proportional(11.0), t.text_dim, size.x - 18.0);
    let pos = egui::pos2(rect.center().x - galley.size().x / 2.0, rect.top() + 62.0);
    painter.galley(pos, galley, t.text_dim);
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// Draw the prompt while a conversion waits for it.
pub fn show(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let Some(mut p) = ctx.data(|d| d.get_temp::<Pending>(pending_id())) else { return };
    if app.session.active().is_none() {
        ctx.data_mut(|d| d.remove::<Pending>(pending_id()));
        return;
    }
    let t = crate::theme::Tokens::get(ctx);
    let mut chosen: Option<bool> = None; // Some(true) = keep outside
    let mut area = egui::Area::new(egui::Id::unique("hr-smart-fx-prompt-area")).order(egui::Order::Foreground).constrain(true);
    area = match p.at {
        Some(at) => area.fixed_pos(at + egui::vec2(4.0, 4.0)),
        None => area.anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO),
    };
    let shown = area.show(ctx, |ui| {
        egui::Frame::popup(ui.style())
            .fill(t.card)
            .stroke(egui::Stroke::new(1.0, t.card_border))
            .corner_radius(t.radius_lg)
            .inner_margin(egui::Margin::same(14))
            .show(ui, |ui| {
                ui.label(egui::RichText::new(tl!("Convert to Smart Object")).font(crate::theme::semibold(13.5)).color(t.text));
                ui.add_space(2.0);
                let q = if p.many { tl!("These layers have effects. Where should they go?") } else { tl!("This layer has effects. Where should they go?") };
                ui.label(egui::RichText::new(q).size(11.5).color(t.text_dim));
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    if choice(ui, "sparkles", tl!("Keep on Smart Object"), tl!("Effects apply on top of the Smart Object and stay editable."), true).clicked() {
                        chosen = Some(true);
                    }
                    if choice(ui, "square-dashed", tl!("Move Inside"), tl!("Effects go into the Smart Object's contents with the layer."), false).clicked() {
                        chosen = Some(false);
                    }
                });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    crate::widgets::checkbox(ui, &mut p.remember, tl!("Don't ask again"))
                        .on_hover_text(tl!("Change it later in Preferences › General › Effects When Converting to Smart Object"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if crate::widgets::secondary_button(ui, tl!("Cancel"), 72.0).clicked() {
                            chosen = None;
                            ctx.data_mut(|d| d.remove::<Pending>(pending_id()));
                        }
                    });
                });
            });
    });
    // Still open: keep the checkbox state; Escape or a click elsewhere cancels.
    let open = ctx.data(|d| d.get_temp::<Pending>(pending_id()).is_some());
    if !open {
        return;
    }
    let clicked_outside = ctx.input(|i| i.pointer.any_pressed())
        && !shown.response.contains_pointer()
        && ctx.input(|i| i.pointer.press_origin().is_some_and(|o| !shown.response.rect.contains(o)));
    let escape = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    if chosen.is_none() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) {
        chosen = Some(true);
    }
    let Some(outside) = chosen else {
        if escape || clicked_outside {
            ctx.data_mut(|d| d.remove::<Pending>(pending_id()));
        } else {
            ctx.data_mut(|d| d.insert_temp(pending_id(), p));
        }
        return;
    };
    ctx.data_mut(|d| d.remove::<Pending>(pending_id()));
    if p.remember {
        let pick = if outside { SmartObjectEffects::Outside } else { SmartObjectEffects::Inside };
        app.session.edit_prefs(|prefs| prefs.general.smart_object_effects = pick);
    }
    let mut params = p.params;
    if let Some(o) = params.as_object_mut() {
        o.insert("effects".into(), json!(if outside { "outside" } else { "inside" }));
    }
    if let Err(e) = app.run(ID, params) {
        app.ui.status = e;
        app.ui.status_error = true;
    }
}
