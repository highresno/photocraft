//! fork(smart-objects-io): "Where should the effects go?" when a layer with effects is converted to a Smart Object
//! (UPSTREAM.md › Effects on Convert to Smart Object).
//!
//! Convert to Smart Object from a menu, the Layers panel, the task bar or a shortcut, on layers
//! with live effects, asks first: keep the effects on the Smart Object (applied outside, still
//! editable in its own Effects list) or move them inside its contents with the layer. "Don't ask
//! again" remembers the answer in Preferences › General › Effects When Converting to Smart
//! Object, where "Ask Every Time" brings the question back. Opened from the Layers panel's
//! right-click menu it hangs under the pointer, otherwise in the middle of the window. It is drawn
//! like the save prompt (`hr_menu_prompt`): Enter or K keeps, M moves inside, Esc cancels.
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
    /// fork(smart-objects-io): the default answer already took the keyboard focus.
    focused: bool,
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
            ctx.data_mut(|d| d.insert_temp(pending_id(), Pending { params: base, at, remember: false, many, focused: false }));
            Some(Ok(json!({"dialog": "smartObjectEffects"})))
        }
    }
}

/// fork(smart-objects-io): the prompt's width; it shares the save prompt's menu look (UPSTREAM.md › Save prompt as a menu).
const WIDTH: f32 = 300.0;

/// Draw the prompt while a conversion waits for it.
pub fn show(app: &mut PhotocraftApp, ctx: &egui::Context) {
    use crate::dialogs::hr_menu_prompt::{self as menu, Hint, Look};
    let Some(mut p) = ctx.data(|d| d.get_temp::<Pending>(pending_id())) else { return };
    if app.session.active().is_none() {
        ctx.data_mut(|d| d.remove::<Pending>(pending_id()));
        return;
    }
    let t = crate::theme::Tokens::get(ctx);
    // Some(true) = keep outside. K keeps them on the Smart Object, M moves them inside.
    let mut chosen: Option<bool> = ctx.input_mut(|i| {
        if i.consume_key(egui::Modifiers::NONE, egui::Key::K) {
            Some(true)
        } else if i.consume_key(egui::Modifiers::NONE, egui::Key::M) {
            Some(false)
        } else {
            None
        }
    });
    let mut area = egui::Area::new(egui::Id::unique("hr-smart-fx-prompt-area")).order(egui::Order::Foreground).constrain(true);
    area = match p.at {
        Some(at) => area.fixed_pos(menu::hang_pos(ctx, at, WIDTH)),
        None => area.anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO),
    };
    let focus = !p.focused;
    p.focused = true;
    let shown = area.show(ctx, |ui| {
        menu::frame(&t)
            .show(ui, |ui| {
                let w = WIDTH - 2.0 * menu::PAD;
                ui.set_width(w);
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                let q = if p.many { tl!("These layers have effects. Where should they go?") } else { tl!("This layer has effects. Where should they go?") };
                menu::header(ui, w, None, Some("layers"), tl!("Convert to Smart Object"), q, &t);
                let ids: Vec<egui::Id> = (0..3).map(|i| egui::Id::unique(("hr-smart-fx-row", i))).collect();
                let quiet = ui.memory(|m| m.focused()).is_some_and(|f| ids[1..].contains(&f));
                let keep = menu::row(
                    ui,
                    ids[0],
                    w,
                    "sparkles",
                    tl!("Keep on Smart Object"),
                    Some(tl!("Effects stay on top, still editable")),
                    Hint::Enter,
                    Look::Primary { danger: false },
                    quiet,
                    &t,
                );
                if focus {
                    keep.request_focus();
                }
                if keep.clicked() {
                    chosen = Some(true);
                }
                if menu::row(
                    ui,
                    ids[1],
                    w,
                    "square-dashed",
                    tl!("Move Inside"),
                    Some(tl!("Effects go into its contents with the layer")),
                    Hint::Text("M"),
                    Look::Plain,
                    quiet,
                    &t,
                )
                .clicked()
                {
                    chosen = Some(false);
                }
                menu::divider(ui, w, &t);
                ui.horizontal(|ui| {
                    ui.set_min_height(28.0);
                    ui.add_space(10.0);
                    ui.spacing_mut().item_spacing.x = 6.0;
                    crate::widgets::checkbox(ui, &mut p.remember, tl!("Don't ask again"))
                        .on_hover_text(tl!("Change it later in Preferences › General › Effects When Converting to Smart Object"));
                });
                if menu::row(ui, ids[2], w, "x", tl!("Cancel"), None, Hint::Text("Esc"), Look::Plain, quiet, &t).clicked() {
                    chosen = None;
                    ctx.data_mut(|d| d.remove::<Pending>(pending_id()));
                }
                ui.min_rect()
            })
            .inner
    });
    if let Some(at) = p.at {
        menu::paint_notch(ctx, shown.response.layer_id, shown.inner, at.x, &t);
    }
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
