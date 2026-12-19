//! fork(live-effects): adding an effect (Effects menu, Layers fx menu, Search) puts it on the layer at once
//! with the settings its dialog would open at, then shows it the way it is edited afterwards: its
//! page in Properties and its small settings window. The old dialog with its preview box, zoom and
//! OK/Cancel no longer shows for a live effect (UPSTREAM.md › Effects open live).
//!
//! The dialog is still built (never drawn) and confirmed at once, so the parameters and the run are
//! exactly what its OK would do. A filter that runs as a background job lands later: the new effect
//! is picked up when it appears ([`poll`]).

use std::collections::HashSet;

use serde_json::Value;

use crate::PhotocraftApp;
use photocraft_doc::{LayerId, SmartObject};

fn pending_id() -> egui::Id {
    egui::Id::unique("hr-fx-quick-add-pending")
}

/// The layer that is getting a new effect and the stage ids it had before.
#[derive(Clone)]
struct Pending {
    layer: u64,
    before: Vec<Value>,
    /// Frames left to wait for a background render to land.
    frames: u32,
}

fn stage_ids(sm: Option<&SmartObject>) -> Vec<Value> {
    sm.map(|sm| sm.smart_filters.iter().map(|f| f.params.get(photocraft_engine::fx_layer_cmds::STAGE_ID).cloned().unwrap_or(Value::Null)).collect())
        .unwrap_or_default()
}

/// Whether `command` run now from a menu would become a new live effect with a settings form.
fn adds_live(app: &PhotocraftApp, command: &str) -> bool {
    let adjust = crate::adjust_dialog::has_dialog(command);
    // fork(live-effects): Shadows/Highlights, HDR Toning, Match Color, Replace Color and Color
    // Lookup (schema forms) open live too (UPSTREAM.md › Adjustments cleanup).
    let filter = (command.starts_with("filter.") || command.starts_with("image.adjustments.")) && super::hr_fx_props::has_form(command);
    if !(adjust || filter) || photocraft_doc::is_vector_stage(command) {
        return false;
    }
    if app.layer_mask_targeted() || app.filter_mask_targeted() {
        return false;
    }
    let Some(st) = app.session.active() else { return false };
    if st.doc.quick_mask.is_some() || matches!(st.channel_view.target, photocraft_engine::channel_cmds::ChannelTarget::Alpha(_)) {
        return false;
    }
    st.active_layer.and_then(|id| st.doc.layer(id)).is_some_and(photocraft_engine::fx_layer_cmds::takes_effect_stack)
}

/// Run `command` (asked for with no params) as a new live effect, if it becomes one; `None` leaves
/// it to its dialog as before.
pub(crate) fn intercept(app: &mut PhotocraftApp, ctx: &egui::Context, command: &str, params: &Value) -> Option<Result<Value, String>> {
    intercept_as(app, ctx, command, params, None)
}

/// [`intercept`] for a new Blur that starts as type `blur_type` (Search's per-type rows).
pub(crate) fn intercept_as(
    app: &mut PhotocraftApp,
    ctx: &egui::Context,
    command: &str,
    params: &Value,
    blur_type: Option<&str>,
) -> Option<Result<Value, String>> {
    if !params.as_object().is_none_or(serde_json::Map::is_empty) || !adds_live(app, command) {
        return None;
    }
    let st = app.session.active()?;
    let layer = st.active_layer?;
    let before = stage_ids(st.doc.layer(layer).and_then(|l| l.filter_stack()));
    let dialog = if crate::adjust_dialog::has_dialog(command) { crate::adjust_dialog::open(app, command) } else { crate::filter_dialog::open(app, command) };
    let Some(dialog) = dialog else { return Some(Err("no document".into())) };
    if let Some(key) = blur_type {
        super::hr_blur_ui::preset_dialog(app, dialog, key); // fork(pixel-effects): UPSTREAM.md › One Blur effect
    }
    // The filter preview a dialog starts is never shown: the effect itself is live.
    let r = crate::dialogs::confirm(app, dialog);
    if r.is_ok() {
        ctx.data_mut(|d| d.insert_temp(pending_id(), Pending { layer: layer.0, before, frames: 600 }));
        poll(app, ctx);
    }
    Some(r)
}

/// Once the new effect is on the layer, select it, show its page in Properties and (when
/// Preferences says so) open its settings window. Called every frame.
pub(crate) fn poll(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let Some(mut p) = ctx.data(|d| d.get_temp::<Pending>(pending_id())) else { return };
    let Some(st) = app.session.active() else {
        ctx.data_mut(|d| d.remove::<Pending>(pending_id()));
        return;
    };
    let now = stage_ids(st.doc.layer(LayerId(p.layer)).and_then(|l| l.filter_stack()));
    let old: HashSet<String> = p.before.iter().map(Value::to_string).collect();
    let fresh = now.iter().enumerate().rev().find(|(_, id)| !id.is_null() && !old.contains(&id.to_string())).map(|(i, _)| i);
    let fresh = fresh.or_else(|| (now.len() > p.before.len()).then(|| now.len() - 1));
    let rendering = app.session.job_on(st.doc.id).is_some();
    match fresh {
        Some(index) => {
            ctx.data_mut(|d| d.remove::<Pending>(pending_id()));
            let doc = st.doc.id;
            crate::panels::hr_fx_select::click(ctx, doc, p.layer, Some(index), egui::Modifiers::NONE, now.len());
            super::hr_fx_props::reveal_filter(app, ctx, LayerId(p.layer), index);
            // fork(live-effects): only when Preferences asks for it (Magnus 2026-12-19).
            if app.session.prefs().general.open_effect_settings_when_added {
                super::hr_fx_props::open_overlay(app, ctx, LayerId(p.layer), index);
            }
        }
        None if rendering && p.frames > 0 => {
            p.frames -= 1;
            ctx.data_mut(|d| d.insert_temp(pending_id(), p));
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        None => ctx.data_mut(|d| d.remove::<Pending>(pending_id())),
    }
}
