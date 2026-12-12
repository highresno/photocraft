//! fork(smart-objects-io): "Where should the effects go?" when a layer with effects is converted to a Smart Object
//! (UPSTREAM.md › Effects on Convert to Smart Object).
//!
//! Convert to Smart Object from a menu, the Layers panel, the task bar or a shortcut, on layers
//! with live effects, asks first: keep the effects on the Smart Object (applied outside, still
//! editable in its own Effects list) or move them inside its contents with the layer. "Don't ask
//! again" remembers the answer in Preferences › General › Effects When Converting to Smart
//! Object, where "Ask Every Time" brings the question back. Opened from the Layers panel's
//! right-click menu it hangs under the pointer, otherwise in the middle of the window. It is the
//! shared prompt card (`hr_menu_prompt::card`): Enter or K keeps, M moves inside, Esc or a click
//! outside cancels.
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
    use crate::dialogs::hr_menu_prompt::{self as menu, CardCheck, CardPlace, CardRow, Hint, Look};
    let Some(mut p) = ctx.data(|d| d.get_temp::<Pending>(pending_id())) else { return };
    if app.session.active().is_none() {
        ctx.data_mut(|d| d.remove::<Pending>(pending_id()));
        return;
    }
    let t = crate::theme::Tokens::get(ctx);
    // Row 0 keeps the effects outside (Enter or K), row 1 moves them inside (M), row 2 cancels.
    let rows = [
        CardRow::new("sparkles", tl!("Keep on Smart Object"), Hint::Enter, Look::Primary { danger: false })
            .detail(tl!("Effects stay on top, still editable"))
            .key(egui::Key::K),
        CardRow::new("square-dashed", tl!("Move Inside"), Hint::Text("M"), Look::Plain)
            .detail(tl!("Effects go into its contents with the layer"))
            .key(egui::Key::M),
        CardRow::new("x", tl!("Cancel"), Hint::Text("Esc"), Look::Plain).divider(),
    ];
    let focus = !p.focused;
    p.focused = true;
    let place = CardPlace { id: egui::Id::unique("hr-smart-fx-prompt-area"), width: WIDTH, at: p.at, dim: false, interactive: true, focus };
    let check = CardCheck {
        value: &mut p.remember,
        label: tl!("Don't ask again"),
        hover: Some(tl!("Change it later in Preferences › General › Effects When Converting to Smart Object")),
    };
    let q = if p.many { tl!("These layers have effects. Where should they go?") } else { tl!("This layer has effects. Where should they go?") };
    let answer = menu::card(ctx, &place, &rows, Some(check), |ui, w| menu::header(ui, w, None, Some("layers"), tl!("Convert to Smart Object"), q, &t));
    let outside = match answer.row {
        _ if answer.cancel => None,
        Some(0) => Some(true),
        Some(1) => Some(false),
        Some(_) => None,
        None => {
            // Still open: keep the checkbox state.
            ctx.data_mut(|d| d.insert_temp(pending_id(), p));
            return;
        }
    };
    ctx.data_mut(|d| d.remove::<Pending>(pending_id()));
    let Some(outside) = outside else { return };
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
