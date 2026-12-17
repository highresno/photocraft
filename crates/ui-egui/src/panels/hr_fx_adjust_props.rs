//! fork(live-effects): the Properties page of a live adjustment (Curves, Levels, Hue/Saturation…) and of an
//! effect with no settings form, so every effect shows a page when its row is clicked
//! (UPSTREAM.md › Adjustments are live effects).
//!
//! An adjustment's page is its own editor (the one its settings window shows), under the same
//! header as every other effect. Every change applies at once (a drag is one History step).

use egui::RichText;
use serde_json::{Value, json};

use super::hr_fx_props::{FilterState, filter_header, filter_state_id, wait_for_render};
use crate::PhotocraftApp;
use crate::theme::Tokens;
use photocraft_doc::{LayerId, SmartFilter};

/// Draw live adjustment `index` of `layer_id`. Returns false when it can't (Properties then shows
/// the layer).
pub(super) fn page(app: &mut PhotocraftApp, ui: &mut egui::Ui, layer_id: u64, index: usize, filter: &SmartFilter) -> bool {
    let ctx = ui.ctx().clone();
    let mut new = false;
    let mut state = match ctx.data(|d| d.get_temp::<FilterState>(filter_state_id())) {
        Some(s) if s.layer == layer_id && s.index == index && s.synced == filter.params => s,
        // An edit's render landing mid-drag must not reset the editor under the pointer.
        Some(mut s) if s.layer == layer_id && s.index == index && ctx.input(|i| i.pointer.any_down()) => {
            s.synced = filter.params.clone();
            s
        }
        prev => {
            new = true;
            let Some(fields) = crate::adjust_dialog::live_stage_fields(app, &filter.command, &filter.params, layer_id) else { return false };
            let applied = crate::filter_dialog::params_of(&fields);
            let step = prev.map_or(0, |p| p.step);
            FilterState { layer: layer_id, index, synced: filter.params.clone(), fields, applied, step, fresh: true }
        }
    };
    if filter_header(app, ui, layer_id, index, filter) {
        return true;
    }
    // Every number of the adjustment can be keyframed, as for the other effects.
    if let Some(stage) = filter.params.get(photocraft_engine::fx_layer_cmds::STAGE_ID).and_then(Value::as_u64) {
        crate::panels::hr_anim::set_fx_param_tags(app, &ctx, LayerId(layer_id), stage, &filter.params);
    }
    crate::adjust_dialog::editor_body(app, ui, &mut state.fields, false);
    let now = crate::filter_dialog::params_of(&state.fields);
    // The editor may fill in a value on its first frame: that is not an edit.
    if new {
        state.applied = now.clone();
    }
    if now != state.applied && !wait_for_render(app, &ctx) {
        if state.fresh {
            state.step = state.step.wrapping_add(1);
            state.fresh = false;
        }
        let key = format!("hr-fx-props-filter:{layer_id}:{index}:{}", state.step);
        match apply(app, layer_id, index, filter, &state.fields, &key) {
            Ok(_) => {
                state.synced = app
                    .session
                    .active()
                    .and_then(|s| s.doc.layer(LayerId(layer_id)))
                    .and_then(|l| l.filter_stack())
                    .and_then(|sm| sm.smart_filters.get(index))
                    .map_or(Value::Null, |f| f.params.clone());
            }
            Err(e) => {
                app.ui.status = e;
                app.ui.status_error = true;
            }
        }
        state.applied = now;
    }
    if !ctx.input(|i| i.pointer.any_down()) {
        state.fresh = true;
    }
    ctx.data_mut(|d| d.insert_temp(filter_state_id(), state));
    true
}

/// Write the editor's settings over the stage's, as the settings window's OK does (an editor may
/// remove a key), keeping the stage's private keys (its id, keyframes).
fn apply(app: &mut PhotocraftApp, layer: u64, index: usize, filter: &SmartFilter, fields: &serde_json::Map<String, Value>, key: &str) -> Result<Value, String> {
    let mut params = crate::adjust_dialog::smart_filter_params(app, fields)?;
    if let (Some(p), Some(old)) = (params.as_object_mut(), filter.params.as_object()) {
        p.extend(old.iter().filter(|(k, _)| k.starts_with("__")).map(|(k, v)| (k.clone(), v.clone())));
    }
    app.run("layer.smartFilter.setParams", json!({"layer": layer, "index": index, "params": params, "replace": true, "coalesce": key}))
}

/// Effects with their own big window (Camera Raw, Filter Gallery, Liquify, Adaptive Wide Angle).
fn has_window(command: &str) -> bool {
    command == photocraft_engine::lens_cmds::RAW
        || command == photocraft_engine::distort_cmds::LIQUIFY
        || command == "filter.filterGallery"
        || command == "filter.adaptiveWideAngle"
}

/// An effect without a settings form: the same header, then a button to its own window or a note
/// that it has no settings.
pub(super) fn plain_page(app: &mut PhotocraftApp, ui: &mut egui::Ui, layer_id: u64, index: usize, filter: &SmartFilter) -> bool {
    if filter_header(app, ui, layer_id, index, filter) {
        return true;
    }
    let t = Tokens::get(ui.ctx());
    if has_window(&filter.command) {
        if crate::widgets::secondary_button(ui, tl!("Open Settings…"), ui.available_width()).clicked() {
            let ctx = ui.ctx().clone();
            let sm = app.session.active().and_then(|s| s.doc.layer(LayerId(layer_id))).and_then(|l| l.filter_stack()).cloned();
            if let Some(sm) = sm {
                crate::smart_ui::open_editor(app, &ctx, layer_id, &sm, index);
            }
        }
    } else {
        ui.label(RichText::new(tl!("This effect has no settings.")).color(t.text_dim));
    }
    true
}
