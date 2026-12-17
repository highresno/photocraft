//! fork(pixel-effects): the one Blur effect's Type dropdown and on-image handles (UPSTREAM.md › One Blur
//! effect; docs/fork/pixel-effects.md). The types are `photocraft_engine::cmd::hr_blur::TYPES`.
//!
//! The dropdown sits at the top of every blur's settings (the new-effect dialog, Properties and
//! the settings window). Picking a type leaves a request in the fields ([`REQUEST`]); the code
//! that owns them carries it out: a dialog swaps to the type's fields ([`apply_dialog`]), an
//! existing effect switches type in one History step ([`apply_stage`]), each type keeping its own
//! settings.

use photocraft_doc::LayerId;
use photocraft_engine::cmd::hr_blur::{self, BlurType, TYPES};
use serde_json::{Map, Value, json};

use crate::PhotocraftApp;

/// Field holding the type picked in the dropdown until the owner of the fields switches to it.
const REQUEST: &str = "__hrBlurTo";

/// The Blur type of `fields` (by their command).
fn current(fields: &Map<String, Value>) -> Option<&'static BlurType> {
    fields.get("__command").and_then(Value::as_str).and_then(hr_blur::type_of)
}

/// Whether `fields` are a Blur's settings.
pub(crate) fn owns(fields: &Map<String, Value>) -> bool {
    current(fields).is_some()
}

/// The name of a Blur stage running `command` in Layers and Properties ("Motion Blur").
pub(crate) fn row_label(command: &str) -> Option<String> {
    hr_blur::type_of(command).map(|t| format!("{} {}", crate::i18n::t(t.label), crate::i18n::t("Blur")))
}

/// Fields the Blur form leaves out: Zoom is Radial Blur's zoom method, so its Method choice goes.
pub(crate) fn hidden(command: &str, key: &str, fields: &Map<String, Value>) -> bool {
    hr_blur::type_of(command).is_some_and(|t| t.fixed.iter().any(|(k, v)| *k == key && fields.get(key).and_then(Value::as_str) == Some(*v)))
}

/// The Type dropdown, at the top of a Blur's settings.
pub(crate) fn type_row(ui: &mut egui::Ui, fields: &mut Map<String, Value>) {
    let Some(cur) = current(fields) else { return };
    let t = crate::theme::Tokens::get(ui.ctx());
    let mut key = cur.key.to_string();
    let options: Vec<(String, &str)> = TYPES.iter().map(|b| (b.key.to_string(), b.label)).collect();
    let starts = |k: &String| {
        let i = TYPES.iter().position(|b| b.key == k.as_str()).unwrap_or(0);
        i > 0 && TYPES.get(i - 1).zip(TYPES.get(i)).is_some_and(|(a, b)| a.group != b.group)
    };
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(tl!("Type")).color(t.text_dim));
        crate::widgets::dropdown_grouped(ui, "hr-blur-type", tl!("Type"), &mut key, &options, 170.0, starts);
    });
    ui.add_space(4.0);
    if key != cur.key {
        fields.insert(REQUEST.into(), json!(key));
    }
}

fn take_request(fields: &mut Map<String, Value>) -> Option<&'static BlurType> {
    fields.remove(REQUEST).and_then(|v| v.as_str().and_then(hr_blur::by_key))
}

/// A Blur's new-effect dialog after its Type changed: the fields become that type's (as its own
/// dialog would open, with its remembered settings), still titled Blur.
pub(crate) fn apply_dialog(app: &mut PhotocraftApp, fields: &mut Map<String, Value>) {
    let Some(to) = take_request(fields) else { return };
    let Some(mut new) = crate::filter_dialog::fields_for(app, to.command) else { return };
    for (k, v) in to.fixed {
        new.insert((*k).into(), json!(v));
    }
    if let Some(preview) = fields.get("__preview").cloned() {
        new.insert("__preview".into(), preview);
    }
    *fields = new;
}

/// An existing Blur effect after its Type changed in Properties or its window: switch the stage.
/// The first time a type is picked it starts from its defaults; later it gets back its settings.
pub(crate) fn apply_stage(app: &mut PhotocraftApp, layer: u64, index: usize, fields: &mut Map<String, Value>) {
    let Some(to) = take_request(fields) else { return };
    let defaults = crate::filter_dialog::schema_defaults(app, to.command, Some(LayerId(layer))).unwrap_or_default();
    let r = app.run(hr_blur::SET_TYPE, json!({"layer": layer, "index": index, "type": to.key, "params": defaults}));
    if let Err(e) = r {
        app.ui.status = e;
        app.ui.status_error = true;
    }
}

/// Cancel in the settings window: a Blur switched to another type while it was open gets its type
/// back, with its settings, in one step. True when it did (the window then skips its own restore
/// of the settings).
pub(crate) fn restore_type(app: &mut PhotocraftApp, layer: u64, index: usize, original: &photocraft_doc::SmartFilter) -> Result<bool, String> {
    let now = app
        .session
        .active()
        .and_then(|s| s.doc.layer(LayerId(layer)))
        .and_then(|l| l.filter_stack())
        .and_then(|sm| sm.smart_filters.get(index))
        .map(|f| f.command.clone());
    let Some(was) = hr_blur::type_of(&original.command) else { return Ok(false) };
    if now.as_deref() == Some(original.command.as_str()) {
        return Ok(false);
    }
    app.run(hr_blur::SET_TYPE, json!({"layer": layer, "index": index, "type": was.key, "params": original.params, "exact": true})).map(|_| true)
}
