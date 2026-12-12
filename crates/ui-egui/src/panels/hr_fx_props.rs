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
    if show_filter(app, ui) {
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

/// fork(live-effects): an edit made while the document's last effect render still runs waits for it and then
/// applies the newest values, instead of being refused: no progress dialog blocks the panel any
/// more (UPSTREAM.md › Effect renders show no progress dialog).
fn wait_for_render(app: &PhotocraftApp, ctx: &egui::Context) -> bool {
    let rendering = app.session.active().is_some_and(|st| app.session.job_on(st.doc.id).is_some());
    if rendering {
        ctx.request_repaint_after(std::time::Duration::from_millis(30));
    }
    rendering
}

/// Replace the layer's effects with `items` (one History step).
fn replace(app: &mut PhotocraftApp, layer: u64, items: &[photocraft_doc::Effect]) -> Result<Value, String> {
    let entries: Vec<Value> = items
        .iter()
        .map(|e| json!({"kind": photocraft_engine::layer_style::kind_of(e), "fx": serde_json::to_value(e).unwrap_or(Value::Null), "params": {}}))
        .collect();
    app.run("layer.layerStyle.replace", json!({"layer": layer, "effects": entries}))
}

// ---- Live filters (blur, noise, ...) ----

/// The selected live filter: (layer, index in the layer's live filter stack).
fn filter_sel_id() -> egui::Id {
    egui::Id::unique("hr-fx-props-filter")
}

fn filter_state_id() -> egui::Id {
    egui::Id::unique("hr-fx-props-filter-state")
}

#[derive(Clone)]
struct FilterState {
    layer: u64,
    index: usize,
    /// The recorded params these fields were made from (or last applied).
    synced: Value,
    fields: Map<String, Value>,
    applied: Value,
    step: u64,
    fresh: bool,
}

/// Select live filter `index` of `layer` and bring the Properties panel up to show it.
pub(crate) fn reveal_filter(app: &mut PhotocraftApp, ctx: &egui::Context, layer: LayerId, index: usize) {
    clear(ctx);
    ctx.data_mut(|d| d.insert_temp(filter_sel_id(), (layer.0, index)));
    app.ui.panels.properties = true;
    app.ui.dock_tabs.properties = 0;
    app.ui.dock.collapsed.retain(|g| *g != crate::dock::Group::Properties);
}

/// fork(live-effects): the live filter (or vector effect) whose settings are shown: (layer, index).
pub(crate) fn selected_filter(ctx: &egui::Context) -> Option<(u64, usize)> {
    ctx.data(|d| d.get_temp::<(u64, usize)>(filter_sel_id()))
}

fn clear_filter(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        d.remove::<(u64, usize)>(filter_sel_id());
        d.remove::<FilterState>(filter_state_id());
    });
}

/// Filters with their own full window (Camera Raw, Filter Gallery, Liquify) or no parameter form
/// keep opening their dialog on a double-click; Properties shows nothing special for them.
fn has_form(command: &str) -> bool {
    command != photocraft_engine::lens_cmds::RAW && command != photocraft_engine::distort_cmds::LIQUIFY && crate::filter_dialog::has_dialog(command)
}

fn show_filter(app: &mut PhotocraftApp, ui: &mut egui::Ui) -> bool {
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
    // fork(live-effects): Symmetry and Offset Path (UPSTREAM.md › Live Symmetry and Offset Path).
    if photocraft_doc::is_vector_stage(&filter.command) {
        return crate::panels::hr_vector_fx_ui::stage_page(app, ui, layer_id, index, &filter);
    }
    let stage = photocraft_engine::fx_layer_cmds::stage_effect(&filter);
    if stage.is_none() && !has_form(&filter.command) {
        return false;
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
            let applied = form_value(stage.is_some(), &fields);
            let step = prev.map_or(0, |p| p.step);
            FilterState { layer: layer_id, index, synced: filter.params.clone(), fields, applied, step, fresh: true }
        }
    };
    let t = Tokens::get(&ctx);
    let label = crate::smart_ui::filter_label(&filter);
    let is_stage = stage.is_some();
    let on = filter.visible;
    let mut action: Option<&str> = None;
    ui.horizontal(|ui| {
        let (icon, _) = ui.allocate_exact_size(vec2(18.0, 18.0), egui::Sense::hover());
        crate::icons::paint(ui, icon, "sparkles", 14.0, t.icon);
        ui.label(RichText::new(&label).strong().color(t.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if crate::icons::button(ui, "trash", 24.0, false, tl!("Delete effect")).clicked() {
                action = Some("delete");
            }
            if crate::icons::button(ui, "copy", 24.0, false, tl!("Duplicate effect")).clicked() {
                action = Some("duplicate");
            }
            if crate::icons::button(ui, "sliders-horizontal", 24.0, false, tl!("Blending Options")).clicked() {
                action = Some("blend");
            }
            let eye = if on { "eye" } else { "eye-off" };
            if crate::icons::button(ui, eye, 24.0, false, tl!("Show or hide this effect")).clicked() {
                action = Some("visible");
            }
        });
    });
    ui.add_space(4.0);
    crate::widgets::hairline(ui);
    ui.add_space(6.0);
    if let Some(what) = action {
        let r = match what {
            "visible" => app.run("layer.smartFilter.setVisible", json!({"layer": layer_id, "index": index})),
            "blend" => crate::smart_filter_dialog::open(app, LayerId(layer_id), index).map(|_| Value::Null),
            "duplicate" => {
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
                crate::filter_dialog::body(ui, &mut state.fields);
                if crate::panels::hr_fx_handles::owns(&state.fields) {
                    ui.add_space(4.0);
                    let hint = if overlay_open(&ctx) {
                        tl!("Drag the handle on the image to move the point.")
                    } else {
                        tl!("Double-click the effect to place its point on the image.")
                    };
                    ui.add(egui::Label::new(RichText::new(hint).color(t.text_dim).size(11.5)).wrap());
                }
            }
        });
    }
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
            app.run("layer.smartFilter.setParams", json!({"layer": layer_id, "index": index, "params": now, "coalesce": key}))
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

/// What the form holds, compared between frames to see an edit.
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
    let in_object = matches!(command, "filter.render.clouds" | "filter.render.differenceClouds" | "filter.render.fibers" | "filter.render.lensFlare");
    let own = match st.doc.layer(layer).map(|l| &l.content) {
        Some(photocraft_doc::LayerContent::Raster(s)) if in_object => Some(s.content_bounds()),
        _ => None,
    };
    let b = own.filter(|b| !b.is_empty()).unwrap_or(canvas);
    Some([f64::from(b.x0), f64::from(b.y0), f64::from(b.x1), f64::from(b.y1)])
}

fn overlay_open(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<Overlay>(overlay_id())).is_some()
}

/// The open settings window's filter fields, when they place something on the image.
pub(crate) fn canvas_fields(ctx: &egui::Context) -> Option<Map<String, Value>> {
    let ov = ctx.data(|d| d.get_temp::<Overlay>(overlay_id()))?;
    let st = ctx.data(|d| d.get_temp::<FilterState>(filter_state_id()))?;
    (ov.items.is_none() && st.layer == ov.layer && st.index == ov.index).then_some(st.fields)
}

/// Edit the open settings window's filter fields from the image; the window applies the change.
pub(crate) fn with_canvas_fields<R>(ctx: &egui::Context, edit: impl FnOnce(&mut Map<String, Value>) -> R) -> Option<R> {
    let mut fields = canvas_fields(ctx)?;
    let r = edit(&mut fields);
    let mut st = ctx.data(|d| d.get_temp::<FilterState>(filter_state_id()))?;
    st.fields = fields;
    ctx.data_mut(|d| d.insert_temp(filter_state_id(), st));
    Some(r)
}

/// Whether the open settings window has handles on the image (the image then takes the pointer
/// for them, as under a dialog; pan and zoom still work).
pub(crate) fn canvas_handles_active(ctx: &egui::Context) -> bool {
    canvas_fields(ctx).is_some_and(|f| crate::blur_pins::owns(&f) || crate::panels::hr_fx_handles::owns(&f))
}

/// The pointer on the free image while the window's handles own it (Blur Gallery pins go through
/// `blur_pins::canvas`).
pub(crate) fn handles_canvas(ctx: &egui::Context, xf: &crate::canvas::ViewXform, over: egui::Pos2, press: Option<egui::Pos2>) -> bool {
    with_canvas_fields(ctx, |f| crate::panels::hr_fx_handles::canvas_on(f, ctx, xf, over, press)).unwrap_or(false)
}

/// Draw the window's handles (not Blur Gallery pins: `blur_pins::draw`).
pub(crate) fn draw_handles(painter: &egui::Painter, xf: &crate::canvas::ViewXform) {
    if let Some(f) = canvas_fields(painter.ctx()).filter(crate::panels::hr_fx_handles::owns) {
        crate::panels::hr_fx_handles::draw(&f, painter, xf);
    }
}

/// ⌫ / Delete with a Blur Gallery effect's window open removes the selected pin, not the effect
/// or the layer.
pub(crate) fn pin_delete_key(ctx: &egui::Context, focus: crate::shortcut_dispatch::Focus) -> bool {
    if focus == crate::shortcut_dispatch::Focus::Text || !canvas_fields(ctx).is_some_and(|f| crate::blur_pins::owns(&f)) {
        return false;
    }
    let pressed = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Delete) || i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace));
    if pressed {
        with_canvas_fields(ctx, crate::blur_pins::remove_selected);
        ctx.request_repaint();
    }
    pressed
}

/// The canvas areas this frame (a press there never closes the settings window).
fn canvas_rects_id() -> egui::Id {
    egui::Id::unique("hr-fx-overlay-canvas-rects")
}

/// Called by each canvas as it is drawn.
pub(crate) fn note_canvas(ctx: &egui::Context, rect: egui::Rect) {
    let frame = ctx.cumulative_frame_nr();
    ctx.data_mut(|d| {
        let entry = d.get_temp_mut_or_insert_with(canvas_rects_id(), || (frame, Vec::<egui::Rect>::new()));
        if entry.0 != frame {
            *entry = (frame, Vec::new());
        }
        entry.1.push(rect);
    });
}

fn on_canvas(ctx: &egui::Context, p: egui::Pos2) -> bool {
    let frame = ctx.cumulative_frame_nr();
    ctx.data(|d| d.get_temp::<(u64, Vec<egui::Rect>)>(canvas_rects_id()))
        .is_some_and(|(f, rects)| f.saturating_add(1) >= frame && rects.iter().any(|r| r.contains(p)))
}

// ---- The overlay: an effect's settings in the middle of the screen (double-click) ----

fn overlay_id() -> egui::Id {
    egui::Id::unique("hr-fx-overlay")
}

#[derive(Clone)]
struct Overlay {
    layer: u64,
    index: usize,
    /// The stage as it was when the overlay opened, for Cancel.
    original: photocraft_doc::SmartFilter,
    /// An effect of the layer's own list (a group's): the list as it was, for Cancel.
    items: Option<Vec<photocraft_doc::Effect>>,
    /// Frame it opened in: the double-click that opened it is not a click outside.
    opened: u64,
}

/// Whether live stage `index` of `sm` has its settings form here (not its own big window).
pub(crate) fn overlay_fits(sm: &photocraft_doc::SmartObject, index: usize) -> bool {
    sm.smart_filters
        .get(index)
        .is_some_and(|f| photocraft_engine::fx_layer_cmds::stage_effect(f).is_some() || has_form(&f.command) || photocraft_doc::is_vector_stage(&f.command))
}

/// Open live stage `index` of `layer` in the overlay (it is selected first).
pub(crate) fn open_overlay(app: &mut PhotocraftApp, ctx: &egui::Context, layer: LayerId, index: usize) {
    let Some(original) =
        app.session.active().and_then(|s| s.doc.layer(layer)).and_then(|l| l.filter_stack()).and_then(|sm| sm.smart_filters.get(index)).cloned()
    else {
        return;
    };
    let opened = ctx.cumulative_frame_nr();
    ctx.data_mut(|d| d.insert_temp(overlay_id(), Overlay { layer: layer.0, index, original, items: None, opened }));
}

/// Open effect `index` of `layer`'s own effect list (layers without a filter stack, like groups)
/// in the overlay.
pub(crate) fn open_item_overlay(app: &mut PhotocraftApp, ctx: &egui::Context, layer: LayerId, index: usize) {
    let Some(l) = app.session.active().and_then(|s| s.doc.layer(layer)) else { return };
    let Some(fx) = l.effects.items.get(index) else { return };
    let original = photocraft_doc::SmartFilter {
        command: photocraft_doc::STYLE_STAGE.into(),
        params: json!({"fx": serde_json::to_value(fx).unwrap_or(Value::Null)}),
        blend: photocraft_color::BlendMode::Normal,
        opacity: 1.0,
        visible: true,
    };
    let items = Some(l.effects.items.clone());
    reveal(app, ctx, layer, index);
    let opened = ctx.cumulative_frame_nr();
    ctx.data_mut(|d| d.insert_temp(overlay_id(), Overlay { layer: layer.0, index, original, items, opened }));
}

fn close_overlay(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<Overlay>(overlay_id()));
}

/// Draw the overlay, if open. Changes apply at once; a click outside or OK closes it and keeps
/// them, Cancel puts the effect back as it was.
pub(crate) fn show_overlay(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let Some(ov) = ctx.data(|d| d.get_temp::<Overlay>(overlay_id())) else { return };
    let selected = if ov.items.is_some() { selected(ctx) } else { ctx.data(|d| d.get_temp::<(u64, usize)>(filter_sel_id())) };
    let active = app.session.active().and_then(|s| s.active_layer).map(|l| l.0);
    if selected != Some((ov.layer, ov.index)) || active != Some(ov.layer) {
        close_overlay(ctx);
        return;
    }
    let t = Tokens::get(ctx);
    let mut outcome: Option<bool> = None;
    // Movable (drag it by its title or background) and opened where it was last left. One with
    // handles on the image first opens at the right, beside the image, so they stay in view.
    let handles = crate::blur_pins::handles(&ov.original.command) || canvas_handles_active(ctx);
    let screen = ctx.content_rect();
    let (window_id, start, pivot) = if handles {
        (egui::Id::unique("hr-fx-overlay-window-canvas"), egui::pos2(screen.right() - 420.0, screen.top() + 96.0), egui::Align2::LEFT_TOP)
    } else {
        (egui::Id::unique("hr-fx-overlay-window"), screen.center(), egui::Align2::CENTER_CENTER)
    };
    let resp = egui::Window::new(crate::smart_ui::filter_label(&ov.original))
        .id(window_id)
        .pivot(pivot)
        .default_pos(start)
        .movable(true)
        .constrain(true)
        .collapsible(false)
        .resizable(false)
        .title_bar(false)
        .frame(egui::Frame::new().fill(t.card).stroke(egui::Stroke::new(1.0, t.card_border)).corner_radius(t.radius_lg).inner_margin(12.0))
        .show(ctx, |ui| {
            ui.set_width(340.0);
            egui::ScrollArea::vertical().max_height(ctx.content_rect().height() * 0.7).show(ui, |ui| {
                let shown = if ov.items.is_some() { show(app, ui) } else { show_filter(app, ui) };
                if !shown {
                    outcome = Some(true);
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if crate::widgets::primary_button(ui, tl!("OK"), 72.0).clicked() {
                        outcome = Some(true);
                    }
                    if crate::widgets::secondary_button(ui, tl!("Cancel"), 72.0).clicked() {
                        outcome = Some(false);
                    }
                });
            });
        });
    // The image under it stays free: its handles, pan and zoom (`dialogs::free_press`).
    if let Some(r) = &resp {
        crate::dialogs::add_free_rect(ctx, r.response.rect);
    }
    // A click outside (not on a menu or picker it opened, nor on the image) keeps the changes and
    // closes it.
    if outcome.is_none() && clicked_outside(ctx, resp.as_ref().map(|r| r.response.layer_id), ov.opened) {
        outcome = Some(true);
    }
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        outcome = Some(false);
    }
    if ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
        outcome = Some(true);
    }
    match outcome {
        Some(true) => close_overlay(ctx),
        Some(false) if ov.items.is_some() => {
            close_overlay(ctx);
            if let Some(items) = &ov.items
                && let Err(e) = replace(app, ov.layer, items)
            {
                app.ui.status = e;
                app.ui.status_error = true;
            }
            ctx.data_mut(|d| d.remove::<State>(state_id()));
        }
        Some(false) => {
            close_overlay(ctx);
            let o = &ov.original;
            let r = app
                .run("layer.smartFilter.setParams", json!({"layer": ov.layer, "index": ov.index, "params": o.params, "replace": true}))
                .and_then(|_| {
                    app.run("layer.smartFilter.blendingOptions", json!({"layer": ov.layer, "index": ov.index, "blend": o.blend.label(), "opacity": o.opacity}))
                })
                .and_then(|_| app.run("layer.smartFilter.setVisible", json!({"layer": ov.layer, "index": ov.index, "visible": o.visible})));
            if let Err(e) = r {
                app.ui.status = e;
                app.ui.status_error = true;
            }
            ctx.data_mut(|d| d.remove::<FilterState>(filter_state_id()));
        }
        None => {}
    }
}

/// A press outside the overlay window (not on a menu or picker it opened), after its first frames.
fn clicked_outside(ctx: &egui::Context, window: Option<egui::LayerId>, opened: u64) -> bool {
    if ctx.cumulative_frame_nr() <= opened.saturating_add(1) {
        return false;
    }
    ctx.input(|i| i.pointer.any_pressed().then(|| i.pointer.interact_pos()).flatten()).is_some_and(|pos| {
        !on_canvas(ctx, pos)
            && match ctx.layer_id_at(pos) {
                Some(l) if Some(l) == window => false,
                Some(l) => !matches!(l.order, egui::Order::Foreground | egui::Order::Tooltip | egui::Order::Debug),
                None => true,
            }
    })
}

// ---- The layer's Blending Options overlay (replaces the old Effects window's page) ----

fn blending_id() -> egui::Id {
    egui::Id::unique("hr-blending-overlay")
}

#[derive(Clone)]
struct Blending {
    layer: u64,
    fields: Map<String, Value>,
    applied: u64,
    key: String,
    changed: bool,
    opened: u64,
}

/// Open the active layer's Blending Options (blend mode, opacity, fill, knockout, Blend If...) in
/// a small overlay in the middle of the screen.
pub(crate) fn open_blending(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let Some(layer) = app.session.active().and_then(|s| s.active_layer) else { return };
    let Some(fields) = crate::layer_style::blending_fields(app) else { return };
    static OPENS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let key = format!("hr-blending:{}", OPENS.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    let applied = crate::layer_style::preview_hash(&fields);
    let opened = ctx.cumulative_frame_nr();
    ctx.data_mut(|d| d.insert_temp(blending_id(), Blending { layer: layer.0, fields, applied, key, changed: false, opened }));
}

/// Draw the Blending Options overlay, if open. Changes apply at once (one History step); a click
/// outside or OK keeps them, Cancel or Esc undoes them.
pub(crate) fn show_blending(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let Some(mut b) = ctx.data(|d| d.get_temp::<Blending>(blending_id())) else { return };
    if app.session.active().and_then(|s| s.active_layer).map(|l| l.0) != Some(b.layer) {
        ctx.data_mut(|d| d.remove::<Blending>(blending_id()));
        return;
    }
    let t = Tokens::get(ctx);
    let mut outcome: Option<bool> = None;
    let resp = egui::Window::new(tl!("Blending Options"))
        .id(egui::Id::unique("hr-blending-overlay-window"))
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .collapsible(false)
        .resizable(false)
        .title_bar(false)
        .frame(egui::Frame::new().fill(t.card).stroke(egui::Stroke::new(1.0, t.card_border)).corner_radius(t.radius_lg).inner_margin(12.0))
        .show(ctx, |ui| {
            ui.set_width(380.0);
            ui.horizontal(|ui| {
                let (icon, _) = ui.allocate_exact_size(vec2(18.0, 18.0), egui::Sense::hover());
                crate::icons::paint(ui, icon, "sliders-horizontal", 14.0, t.icon);
                ui.label(RichText::new(tl!("Blending Options")).strong().color(t.text));
            });
            ui.add_space(4.0);
            crate::widgets::hairline(ui);
            ui.add_space(6.0);
            egui::ScrollArea::vertical().max_height(ctx.content_rect().height() * 0.7).show(ui, |ui| {
                crate::layer_style::properties_page(app, ui, &mut b.fields, crate::layer_style::BLENDING);
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if crate::widgets::primary_button(ui, tl!("OK"), 72.0).clicked() {
                        outcome = Some(true);
                    }
                    if crate::widgets::secondary_button(ui, tl!("Cancel"), 72.0).clicked() {
                        outcome = Some(false);
                    }
                });
            });
        });
    let now = crate::layer_style::preview_hash(&b.fields);
    if now != b.applied {
        match crate::layer_style::apply_coalesced(app, &b.fields, &b.key) {
            Ok(_) => b.changed = true,
            Err(e) => {
                app.ui.status = e;
                app.ui.status_error = true;
            }
        }
        b.applied = now;
    }
    if outcome.is_none() && clicked_outside(ctx, resp.as_ref().map(|r| r.response.layer_id), b.opened) {
        outcome = Some(true);
    }
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        outcome = Some(false);
    }
    match outcome {
        Some(keep) => {
            ctx.data_mut(|d| d.remove::<Blending>(blending_id()));
            if !keep && b.changed {
                let _ = app.run("edit.undo", json!({}));
            }
        }
        None => {
            ctx.data_mut(|d| d.insert_temp(blending_id(), b));
        }
    }
}
