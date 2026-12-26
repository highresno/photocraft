//! fork(live-effects): one effect's settings in the Properties panel (UPSTREAM.md › Live Effects).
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

pub(super) fn state_id() -> egui::Id {
    egui::Id::unique("hr-fx-props-state")
}

/// The editor's fields, kept between frames while the same effect is shown.
#[derive(Clone)]
pub(super) struct State {
    pub(super) layer: u64,
    pub(super) index: usize,
    /// Hash of the layer's effects these fields were made from (or last applied to).
    pub(super) synced: u64,
    pub(super) fields: Map<String, Value>,
    pub(super) applied: u64,
    /// History step counter: a change after the pointer was released starts a new step.
    pub(super) step: u64,
    pub(super) fresh: bool,
}

/// Select effect `index` of `layer`: Properties shows it.
pub(crate) fn select(ctx: &egui::Context, layer: LayerId, index: usize) {
    clear_filter(ctx);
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
    clear_filter(ctx);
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
    super::hr_look_props::tick(app, ui.ctx()); // fork(live-effects): Add Effect on a Look's page
    if show_filter(app, ui) || super::hr_fx_list_props::show(app, ui) {
        return true;
    }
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
    let label = tl!(effect.label()).to_string();
    let on = effect.enabled();
    if let Some(what) = effect_header(ui, "sparkles", &label, on, None) {
        let mut items = layer.effects.items.clone();
        let r = match what {
            HeaderAction::Visible => app.run("layer.setEffectsVisible", json!({"layer": layer_id, "visible": !on, "index": index})),
            HeaderAction::Duplicate => {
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
    if now != state.applied && !wait_for_render(app, &ctx) {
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

/// A click on an effect page's header ([`effect_header`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum HeaderAction {
    Delete,
    Duplicate,
    Blend,
    Visible,
}

/// fork(live-effects): the header of one effect's page, the same for layer effects, pixel effects and vector
/// effects: its icon and name, then (right to left) delete, duplicate, Blending Options (`blend`:
/// Some(whether its section shows)) and show/hide (`on`: shown now), with the hairline below it.
/// Returns the button clicked.
pub(crate) fn effect_header(ui: &mut egui::Ui, icon: &str, label: &str, on: bool, blend: Option<bool>) -> Option<HeaderAction> {
    let t = Tokens::get(ui.ctx());
    let mut action = None;
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), egui::Sense::hover());
        crate::icons::paint(ui, r, icon, 14.0, t.icon);
        ui.label(RichText::new(label).strong().color(t.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if crate::icons::button(ui, "trash", 24.0, false, tl!("Delete effect")).clicked() {
                action = Some(HeaderAction::Delete);
            }
            if crate::icons::button(ui, "copy", 24.0, false, tl!("Duplicate effect")).clicked() {
                action = Some(HeaderAction::Duplicate);
            }
            // fork(live-effects): an on/off button for the Blending Options section (UPSTREAM.md › Light effects review).
            if let Some(shown) = blend
                && crate::icons::button(ui, "sliders-horizontal", 24.0, shown, tl!("Blending Options")).clicked()
            {
                action = Some(HeaderAction::Blend);
            }
            let eye = if on { "eye" } else { "eye-off" };
            if crate::icons::button(ui, eye, 24.0, false, tl!("Show or hide this effect")).clicked() {
                action = Some(HeaderAction::Visible);
            }
        });
    });
    ui.add_space(4.0);
    crate::widgets::hairline(ui);
    ui.add_space(6.0);
    action
}

/// fork(live-effects): an edit made while the document's last effect render still runs waits for it and then
/// applies the newest values, instead of being refused: no progress dialog blocks the panel any
/// more (UPSTREAM.md › Effect renders show no progress dialog).
pub(super) fn wait_for_render(app: &PhotocraftApp, ctx: &egui::Context) -> bool {
    let rendering = app.session.active().is_some_and(|st| app.session.job_on(st.doc.id).is_some());
    if rendering {
        ctx.request_repaint_after(std::time::Duration::from_millis(30));
    }
    rendering
}

/// Replace the layer's effects with `items` (one History step).
pub(super) fn replace(app: &mut PhotocraftApp, layer: u64, items: &[photocraft_doc::Effect]) -> Result<Value, String> {
    let entries: Vec<Value> = items
        .iter()
        .map(|e| json!({"kind": photocraft_engine::layer_style::kind_of(e), "fx": serde_json::to_value(e).unwrap_or(Value::Null), "params": {}}))
        .collect();
    app.run("layer.layerStyle.replace", json!({"layer": layer, "effects": entries}))
}

// ---- Live filters (blur, noise, ...) ----

/// The selected live filter: (layer, index in the layer's live filter stack).
pub(super) fn filter_sel_id() -> egui::Id {
    egui::Id::unique("hr-fx-props-filter")
}

pub(super) fn filter_state_id() -> egui::Id {
    egui::Id::unique("hr-fx-props-filter-state")
}

#[derive(Clone)]
pub(super) struct FilterState {
    pub(super) layer: u64,
    pub(super) index: usize,
    /// The recorded params these fields were made from (or last applied).
    pub(super) synced: Value,
    pub(super) fields: Map<String, Value>,
    pub(super) applied: Value,
    pub(super) step: u64,
    pub(super) fresh: bool,
}

/// fork(live-effects): the fields of the effect page Properties shows (Replace Color's eyedropper
/// writes its samples here; UPSTREAM.md › Light effects review).
pub(crate) fn filter_fields(ctx: &egui::Context) -> Option<Map<String, Value>> {
    let sel = ctx.data(|d| d.get_temp::<(u64, usize)>(filter_sel_id()))?;
    // Only while that effect's row is still the one selected in Layers.
    if crate::panels::hr_fx_window::row_pick(ctx) != Some((sel.0, Some(sel.1))) {
        return None;
    }
    ctx.data(|d| d.get_temp::<FilterState>(filter_state_id())).filter(|s| (s.layer, s.index) == sel).map(|s| s.fields)
}

pub(crate) fn set_filter_fields(ctx: &egui::Context, fields: Map<String, Value>) {
    ctx.data_mut(|d| {
        if let Some(mut s) = d.get_temp::<FilterState>(filter_state_id()) {
            s.fields = fields;
            d.insert_temp(filter_state_id(), s);
        }
    });
}

/// Select live filter `index` of `layer` and bring the Properties panel up to show it.
pub(crate) fn reveal_filter(app: &mut PhotocraftApp, ctx: &egui::Context, layer: LayerId, index: usize) {
    clear(ctx);
    ctx.data_mut(|d| d.insert_temp(filter_sel_id(), (layer.0, index)));
    app.ui.panels.properties = true;
    app.ui.dock_tabs.properties = 0;
    app.ui.dock.collapsed.retain(|g| *g != crate::dock::Group::Properties);
}

/// fork(live-effects): show effect `index` just added to `layer`: its row is the one selected in
/// Layers (so Delete and the footer act on it, not on the row picked before) and its settings are
/// in Properties. Every way of adding an effect ends here.
pub(crate) fn reveal_added(app: &mut PhotocraftApp, ctx: &egui::Context, layer: LayerId, index: usize) {
    if let Some(st) = app.session.active() {
        let n = st.doc.layer(layer).and_then(Layer::filter_stack).map_or(0, |sm| sm.smart_filters.len());
        super::hr_fx_select::click(ctx, st.doc.id, layer.0, Some(index), egui::Modifiers::NONE, n);
    }
    reveal_filter(app, ctx, layer, index);
}

/// fork(live-effects): the live filter (or vector effect) whose settings are shown: (layer, index).
pub(crate) fn selected_filter(ctx: &egui::Context) -> Option<(u64, usize)> {
    ctx.data(|d| d.get_temp::<(u64, usize)>(filter_sel_id()))
}

fn clear_filter(ctx: &egui::Context) {
    super::hr_fx_list_props::forget(ctx); // fork(live-effects): the Effects row too
    ctx.data_mut(|d| {
        d.remove::<(u64, usize)>(filter_sel_id());
        d.remove::<FilterState>(filter_state_id());
    });
}

/// Filters with their own full window (Camera Raw, Filter Gallery, Liquify) or no parameter form
/// keep opening their dialog on a double-click; Properties shows nothing special for them.
pub(super) fn has_form(command: &str) -> bool {
    command != photocraft_engine::lens_cmds::RAW
        && command != photocraft_engine::distort_cmds::LIQUIFY
        && command != "filter.adaptiveWideAngle" // fork(pixel-effects): its own window
        && (crate::filter_dialog::has_dialog(command) || photocraft_engine::cmd::hr_blur::is_blur(command)) // fork(pixel-effects): Average has a Type
}

pub(super) fn show_filter(app: &mut PhotocraftApp, ui: &mut egui::Ui) -> bool {
    let ctx = ui.ctx().clone();
    let Some((layer_id, index)) = ctx.data(|d| d.get_temp::<(u64, usize)>(filter_sel_id())) else { return false };
    let Some(st) = app.session.active() else { return false };
    let filter = st
        .doc
        .layer(LayerId(layer_id))
        .filter(|_| st.active_layer.map(|l| l.0) == Some(layer_id))
        .and_then(|l| l.filter_stack())
        .and_then(|sm| sm.smart_filters.get(index))
        .cloned();
    let Some(filter) = filter else {
        clear_filter(&ctx);
        return false;
    };
    // fork(live-effects): a Look's own page (UPSTREAM.md › Looks).
    if photocraft_engine::fx_layer_cmds::hr_look_group::is_look(&filter) {
        return super::hr_look_props::page(app, ui, layer_id, index, &filter);
    }
    // fork(live-effects): Symmetry and Offset Path (UPSTREAM.md › Live Symmetry and Offset Path).
    if photocraft_doc::is_vector_stage(&filter.command) {
        return crate::panels::hr_vector_fx_ui::stage_page(app, ui, layer_id, index, &filter);
    }
    let stage = photocraft_engine::fx_layer_cmds::stage_effect(&filter);
    // fork(live-effects): every effect shows a page: adjustments their editor, the rest their name and
    // buttons (UPSTREAM.md › Adjustments are live effects).
    if stage.is_none() && crate::adjust_dialog::has_dialog(&filter.command) {
        return super::hr_fx_adjust_props::page(app, ui, layer_id, index, &filter);
    }
    if stage.is_none() && !has_form(&filter.command) {
        return super::hr_fx_adjust_props::plain_page(app, ui, layer_id, index, &filter);
    }
    let mut new = false;
    let mut state = match ctx.data(|d| d.get_temp::<FilterState>(filter_state_id())) {
        Some(s) if s.layer == layer_id && s.index == index && s.synced == filter.params => s,
        // fork(live-effects): an edit's render landing mid-drag (a pin or flare on the image) must not reset the
        // form under the pointer: keep the fields, take the new params as synced (UPSTREAM.md ›
        // Lens Flare).
        Some(mut s) if s.layer == layer_id && s.index == index && stage.is_none() && ctx.input(|i| i.pointer.any_down()) => {
            s.synced = filter.params.clone();
            s
        }
        prev => {
            new = true;
            let fields = match &stage {
                // A layer effect: the Effects page, made from a stand-in layer holding just it.
                Some(fx) => {
                    let Some(st) = app.session.active() else { return false };
                    let Some(mut alone) = st.doc.layer(LayerId(layer_id)).cloned() else { return false };
                    alone.effects.items = vec![fx.clone()];
                    let light = st.doc.global_light.angle;
                    let user = app.session.presets.layer_defaults.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
                    let mut fields = crate::layer_style::initial_fields_with(&alone, None, light, user);
                    fields.insert("selected".into(), json!("fx1"));
                    fields.insert("patternList".into(), crate::layer_style::pattern_list(app));
                    fields
                }
                None => {
                    let Some(mut fields) = crate::filter_dialog::fields_for(app, &filter.command) else { return false };
                    // As the filter's own editor: schema defaults, then the recorded settings.
                    crate::filter_dialog::reset_fields(app, &mut fields);
                    if let Value::Object(p) = &filter.params {
                        fields.extend(p.iter().filter(|(key, _)| !key.starts_with("__")).map(|(key, value)| (key.clone(), value.clone())));
                    }
                    fields.remove("__preview");
                    // Points placed on the image (Blur Gallery pins, centres) are fractions of
                    // the filter's bounds: the canvas, or the layer's pixels for Lens Flare.
                    if let Some(b) = filter_bounds(app, LayerId(layer_id), &filter.command) {
                        fields.insert("__bounds".into(), json!(b));
                        crate::blur_pins::adopt_live(&mut fields, b);
                        super::hr_extrude_ui::place(app, LayerId(layer_id), &mut fields); // fork(pixel-effects): UPSTREAM.md › Extrude
                    }
                    fields
                }
            };
            // fork(live-effects): the same effect re-read (undo, a render landing): keep which pin or flare is
            // selected (UPSTREAM.md › Lens Flare).
            let mut fields = fields;
            if let Some(p) = prev.as_ref().filter(|p| p.layer == layer_id && p.index == index)
                && let Some(sel) = p.fields.get("__selected").cloned()
            {
                fields.insert("__selected".into(), sel);
            }
            // fork(pixel-effects): and Perspective Warp's Layout or Warp; a newly selected one starts in
            // Layout (Magnus, 2026-12-19; UPSTREAM.md › Puppet and Perspective Warp effects).
            crate::panels::hr_warp_handles::keep_mode(prev.as_ref().filter(|p| p.layer == layer_id && p.index == index).map(|p| &p.fields), &mut fields);
            let applied = form_value(stage.is_some(), &fields);
            let step = prev.map_or(0, |p| p.step);
            FilterState { layer: layer_id, index, synced: filter.params.clone(), fields, applied, step, fresh: true }
        }
    };
    let is_stage = stage.is_some();
    if filter_header(app, ui, layer_id, index, &filter) {
        return true;
    }
    // fork(animation): every number and colour of the effect can be keyframed (UPSTREAM.md › Keyframes for every Effect).
    if let Some(stage) = filter.params.get(photocraft_engine::fx_layer_cmds::STAGE_ID).and_then(Value::as_u64)
        && !crate::dialogs::hr_flare_pins::owns(&state.fields)
    {
        crate::panels::hr_anim::set_fx_param_tags(app, &ctx, LayerId(layer_id), stage, &filter.params);
    }
    if is_stage {
        crate::layer_style::properties_page(app, ui, &mut state.fields, "fx1");
    } else {
        egui::ScrollArea::vertical().id_salt("hr-fx-props-filter").auto_shrink([false, true]).show(ui, |ui| {
            if crate::blur_pins::owns(&state.fields) {
                // fork(live-effects): Lens Flare's values can be keyframed (UPSTREAM.md › Lens Flare).
                if crate::dialogs::hr_flare_pins::owns(&state.fields)
                    && let Some(stage) = filter.params.get(photocraft_engine::fx_layer_cmds::STAGE_ID).and_then(Value::as_u64)
                {
                    crate::panels::hr_anim::set_fx_tags(app, &ctx, LayerId(layer_id), stage, &crate::dialogs::hr_flare_pins::slots(&state.fields));
                }
                crate::blur_pins::body(ui, &mut state.fields);
            } else {
                super::hr_noise_ui::provide(app, ui.ctx(), &filter.command); // fork(pixel-effects): UPSTREAM.md › Fractal Noise
                crate::filter_dialog::body(ui, &mut state.fields);
                super::hr_noise_ui::after(app, ui.ctx(), &filter.command);
                // fork(colour): a colour well here opens the shared picker (UPSTREAM.md › Light effects review)
                crate::color_picker_ui::follow_inline(ui, egui::Id::unique(("hr-fx-props-color", layer_id, index)), &mut state.fields);
                // fork(live-effects): Color Lookup's Load LUT… writes the picked file to the effect (UPSTREAM.md › Adjustments cleanup)
                match state.fields.remove(crate::dialogs::BROWSE_FIELD) {
                    Some(_) if filter.command == crate::dialogs::hr_lut_ui::COLOR_LOOKUP => crate::dialogs::hr_lut_ui::load_into_effect(app, layer_id, index),
                    // fork(pixel-effects): Displace's Source › Browse… (UPSTREAM.md › Distort effects)
                    Some(_) if filter.command == crate::dialogs::hr_displace_ui::DISPLACE => crate::dialogs::hr_displace_ui::browse_into_effect(app, layer_id, index),
                    _ => {}
                }
                // fork(live-effects): no help text about the handles (Magnus 2026-12-19: no help texts in the app).
            }
        });
    }
    crate::panels::hr_blur_ui::apply_stage(app, layer_id, index, &mut state.fields); // fork(pixel-effects): UPSTREAM.md › One Blur effect
    let now = form_value(is_stage, &state.fields);
    // The form may fill in a value on its first frame: that is not an edit.
    if new {
        state.applied = now.clone();
    }
    if now != state.applied && !wait_for_render(app, &ctx) {
        if state.fresh {
            state.step = state.step.wrapping_add(1);
            state.fresh = false;
        }
        let key = format!("hr-fx-props-filter:{layer_id}:{index}:{}", state.step);
        let r = if is_stage {
            apply_stage(app, layer_id, index, &state.fields, &key)
        } else {
            // fork(live-effects): Match Color keeps its Source's colours in the effect; a new Source
            // measures them again (UPSTREAM.md › Adjustments cleanup).
            let params = match_color_source(app, &filter.command, &state.applied, now.clone());
            app.run("layer.smartFilter.setParams", json!({"layer": layer_id, "index": index, "params": params, "coalesce": key}))
        };
        match r {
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

/// fork(live-effects): the header of live stage `index` of `layer` (one for every kind of effect), with its
/// buttons handled. True when one was clicked: the page stops drawing for this frame.
pub(super) fn filter_header(app: &mut PhotocraftApp, ui: &mut egui::Ui, layer_id: u64, index: usize, filter: &photocraft_doc::SmartFilter) -> bool {
    let ctx = ui.ctx().clone();
    let label = crate::smart_ui::filter_label(filter);
    let shown = crate::panels::hr_fx_blend::on(app);
    if let Some(what) = effect_header(ui, "sparkles", &label, filter.visible, Some(shown)) {
        let r = match what {
            HeaderAction::Visible => app.run("layer.smartFilter.setVisible", json!({"layer": layer_id, "index": index})),
            HeaderAction::Blend => {
                crate::panels::hr_fx_blend::toggle(app);
                Ok(Value::Null)
            }
            HeaderAction::Duplicate => {
                let r = app.run("layer.liveEffects.duplicate", json!({"layer": layer_id, "index": index}));
                if r.is_ok() {
                    ctx.data_mut(|d| d.insert_temp(filter_sel_id(), (layer_id, index + 1)));
                }
                r
            }
            _ => {
                clear_filter(&ctx);
                app.run("layer.smartFilter.delete", json!({"layer": layer_id, "index": index}))
            }
        };
        if let Err(e) = r {
            app.ui.status = e;
            app.ui.status_error = true;
        }
        ctx.data_mut(|d| d.remove::<FilterState>(filter_state_id()));
        return true;
    }
    crate::panels::hr_fx_blend::inline(app, ui, layer_id, index); // fork(live-effects): Blending Options on top
    false
}

/// What the form holds, compared between frames to see an edit.
/// Match Color's `params` with its Source's statistics measured again when the Source (document,
/// layer or Use Selection) differs from `before`; other effects' `params` unchanged.
fn match_color_source(app: &PhotocraftApp, command: &str, before: &Value, mut params: Value) -> Value {
    use photocraft_engine::adjust_cmds::hr_live::{SOURCE_STATS, source_stats_for};
    const KEYS: [&str; 3] = ["source", "sourceLayer", "useSelectionInSource"];
    if command != "image.adjustments.matchColor" || KEYS.iter().all(|k| before.get(k) == params.get(k)) {
        return params;
    }
    // A Source that can't be measured (no opaque pixels, closed) matches nothing, as Source None.
    let stats = source_stats_for(&app.session, &params).unwrap_or(Value::Null);
    if let Some(o) = params.as_object_mut() {
        o.insert(SOURCE_STATS.into(), stats);
    }
    params
}

fn form_value(stage: bool, fields: &Map<String, Value>) -> Value {
    if stage { json!(crate::layer_style::preview_hash(fields)) } else { crate::filter_dialog::params_of(fields) }
}

/// Write the edited layer effect back into its live stack stage.
fn apply_stage(app: &mut PhotocraftApp, layer: u64, index: usize, fields: &Map<String, Value>, key: &str) -> Result<Value, String> {
    let (entry, light) = crate::layer_style::first_entry(fields)?;
    let r = app.run("layer.liveEffects.setStyle", json!({"layer": layer, "index": index, "effect": entry, "coalesce": key}))?;
    if let Some(mut light) = light {
        if let Some(o) = light.as_object_mut() {
            o.insert("coalesce".into(), json!(key));
        }
        app.run("layer.layerStyle.globalLight", light)?;
    }
    Ok(r)
}

/// The reference bounds of live filter `command` on `layer` (as the engine renders the stack):
/// the layer's own pixels for Lens Flare and the render filters, else the canvas.
fn filter_bounds(app: &PhotocraftApp, layer: LayerId, command: &str) -> Option<[f64; 4]> {
    let st = app.session.active()?;
    // The layer's artboard is its canvas, as in the render (UPSTREAM.md › The active artboard is the canvas).
    let canvas = photocraft_engine::artboard_cmds::hr_canvas::rect(&st.doc, Some(layer));
    let in_object = matches!(command, "filter.render.clouds" | "filter.render.differenceClouds" | "filter.render.fibers" | "filter.render.lensFlare")
        || command == "filter.blur.motionBlur"; // fork(pixel-effects): Motion's arrow starts on the layer (UPSTREAM.md › One Blur effect)
    let own = match st.doc.layer(layer).map(|l| &l.content) {
        Some(photocraft_doc::LayerContent::Raster(s)) if in_object => Some(s.content_bounds()),
        _ => None,
    };
    let b = own.filter(|b| !b.is_empty()).unwrap_or(canvas);
    Some([f64::from(b.x0), f64::from(b.y0), f64::from(b.x1), f64::from(b.y1)])
}

// fork(live-effects): the settings window (double-click), its on-image handles and Blending Options live in
// `hr_fx_window`; re-exported so callers keep one path.
pub(crate) use super::hr_fx_window::*;
