//! fork: one effect's settings in the Properties panel (UPSTREAM.md › Live Effects).
//!
//! Clicking an effect's row in the Layers panel selects it; Properties then shows that effect's
//! page (the same controls as the Effects dialog) instead of the layer's properties, with its
//! on/off, duplicate and delete buttons. Every change applies at once (a slider drag is one
//! History step), so there is no OK or Cancel. Clicking the layer's row (or another layer) goes
//! back to the layer's properties.

use egui::{RichText, vec2};
use serde_json::{Map, Value, json};

use crate::PhotocraftApp;
use crate::theme::Tokens;
use photocraft_doc::{Layer, LayerId};

/// The selected effect: (layer, index in `Layer::effects.items`).
fn sel_id() -> egui::Id {
    egui::Id::unique("hr-fx-props-selected")
}

fn state_id() -> egui::Id {
    egui::Id::unique("hr-fx-props-state")
}

/// The editor's fields, kept between frames while the same effect is shown.
#[derive(Clone)]
struct State {
    layer: u64,
    index: usize,
    /// Hash of the layer's effects these fields were made from (or last applied to).
    synced: u64,
    fields: Map<String, Value>,
    applied: u64,
    /// History step counter: a change after the pointer was released starts a new step.
    step: u64,
    fresh: bool,
}

/// Select effect `index` of `layer`: Properties shows it.
pub(crate) fn select(ctx: &egui::Context, layer: LayerId, index: usize) {
    ctx.data_mut(|d| d.insert_temp(sel_id(), (layer.0, index)));
}

/// Select effect `index` of `layer` and bring the Properties panel up to show it.
pub(crate) fn reveal(app: &mut PhotocraftApp, ctx: &egui::Context, layer: LayerId, index: usize) {
    select(ctx, layer, index);
    app.ui.panels.properties = true;
    app.ui.dock_tabs.properties = 0;
    app.ui.dock.collapsed.retain(|g| *g != crate::dock::Group::Properties);
}

/// Back to the layer's own properties.
pub(crate) fn clear(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        d.remove::<(u64, usize)>(sel_id());
        d.remove::<State>(state_id());
    });
}

/// The selected effect, if any.
pub(crate) fn selected(ctx: &egui::Context) -> Option<(u64, usize)> {
    ctx.data(|d| d.get_temp::<(u64, usize)>(sel_id()))
}

fn effects_hash(l: &Layer) -> u64 {
    let s = serde_json::to_string(&l.effects.items).unwrap_or_default();
    s.bytes().chain([u8::from(l.effects.enabled)]).fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}

/// Draw the selected effect's settings when the active layer has it. Returns false (drawing
/// nothing) otherwise, so Properties shows the layer as usual.
pub(crate) fn show(app: &mut PhotocraftApp, ui: &mut egui::Ui) -> bool {
    let ctx = ui.ctx().clone();
    let Some((layer_id, index)) = selected(&ctx) else { return false };
    let Some(st) = app.session.active() else { return false };
    if st.active_layer.map(|l| l.0) != Some(layer_id) {
        clear(&ctx);
        return false;
    }
    let Some(layer) = st.doc.layer(LayerId(layer_id)).cloned() else { return false };
    let Some(effect) = layer.effects.items.get(index).cloned() else {
        clear(&ctx);
        return false;
    };
    let hash = effects_hash(&layer);
    let mut state = match ctx.data(|d| d.get_temp::<State>(state_id())) {
        Some(s) if s.layer == layer_id && s.index == index && s.synced == hash => s,
        prev => {
            let light = st.doc.global_light.angle;
            let user = app.session.presets.layer_defaults.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            let mut fields = crate::layer_style::initial_fields_with(&layer, None, light, user);
            crate::layer_style::set_blending_fields(&mut fields, &layer, st.doc.mode);
            fields.insert("selected".into(), json!(format!("fx{}", index + 1)));
            fields.insert("patternList".into(), crate::layer_style::pattern_list(app));
            let applied = crate::layer_style::preview_hash(&fields);
            let step = prev.map_or(0, |p| p.step);
            State { layer: layer_id, index, synced: hash, fields, applied, step, fresh: true }
        }
    };
    let t = Tokens::get(&ctx);
    let label = tl!(effect.label()).to_string();
    let on = effect.enabled();
    let mut action: Option<(&str, Value)> = None;
    ui.horizontal(|ui| {
        let (icon, _) = ui.allocate_exact_size(vec2(18.0, 18.0), egui::Sense::hover());
        crate::icons::paint(ui, icon, "sparkles", 14.0, t.icon);
        ui.label(RichText::new(&label).strong().color(t.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if crate::icons::button(ui, "trash", 24.0, false, tl!("Delete effect")).clicked() {
                action = Some(("delete", Value::Null));
            }
            if crate::icons::button(ui, "copy", 24.0, false, tl!("Duplicate effect")).clicked() {
                action = Some(("duplicate", Value::Null));
            }
            let eye = if on { "eye" } else { "eye-off" };
            if crate::icons::button(ui, eye, 24.0, false, tl!("Show or hide this effect")).clicked() {
                action = Some(("visible", json!(!on)));
            }
        });
    });
    ui.add_space(4.0);
    crate::widgets::hairline(ui);
    ui.add_space(6.0);
    if let Some((what, v)) = action {
        let mut items = layer.effects.items.clone();
        let r = match what {
            "visible" => app.run("layer.setEffectsVisible", json!({"layer": layer_id, "visible": v, "index": index})),
            "duplicate" => {
                if let Some(e) = items.get(index).cloned() {
                    items.insert(index + 1, e);
                }
                let r = replace(app, layer_id, &items);
                select(&ctx, LayerId(layer_id), index + 1);
                r
            }
            _ => {
                if index < items.len() {
                    items.remove(index);
                }
                clear(&ctx);
                replace(app, layer_id, &items)
            }
        };
        if let Err(e) = r {
            app.ui.status = e;
            app.ui.status_error = true;
        }
        ctx.data_mut(|d| d.remove::<State>(state_id()));
        return true;
    }
    let selected_id = format!("fx{}", index + 1);
    crate::layer_style::properties_page(app, ui, &mut state.fields, &selected_id);
    let now = crate::layer_style::preview_hash(&state.fields);
    if now != state.applied {
        if state.fresh {
            state.step = state.step.wrapping_add(1);
            state.fresh = false;
        }
        let key = format!("hr-fx-props:{layer_id}:{index}:{}", state.step);
        if let Err(e) = crate::layer_style::apply_coalesced(app, &state.fields, &key) {
            app.ui.status = e;
            app.ui.status_error = true;
        }
        state.applied = now;
        state.synced = app.session.active().and_then(|s| s.doc.layer(LayerId(layer_id))).map_or(0, effects_hash);
    }
    if !ctx.input(|i| i.pointer.any_down()) {
        state.fresh = true;
    }
    ctx.data_mut(|d| d.insert_temp(state_id(), state));
    true
}

/// Replace the layer's effects with `items` (one History step).
fn replace(app: &mut PhotocraftApp, layer: u64, items: &[photocraft_doc::Effect]) -> Result<Value, String> {
    let entries: Vec<Value> = items
        .iter()
        .map(|e| json!({"kind": photocraft_engine::layer_style::kind_of(e), "fx": serde_json::to_value(e).unwrap_or(Value::Null), "params": {}}))
        .collect();
    app.run("layer.layerStyle.replace", json!({"layer": layer, "effects": entries}))
}
