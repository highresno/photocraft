//! fork(live-effects): one effect's Blending Options (Mode and Opacity), at the top of its Properties
//! page, for every kind of effect: pixel, vector, Looks and layer styles (UPSTREAM.md › Light effects
//! review). The Blending button in the page's header turns the section on and off for every effect,
//! remembered across restarts (`Panels::hr_fx_blend_inline`); the menu item, Search and the Layers
//! row's blend icon turn it on and show the effect in Properties. Changes reach the image at once;
//! hovering a mode in the open Mode list previews it. It replaced the small Blending Options window
//! (Magnus 2026-12-19), which had replaced upstream's Smart Filter Blending Options dialog.

use photocraft_doc::LayerId;
use serde_json::{Map, Value, json};

use crate::PhotocraftApp;

fn id() -> egui::Id {
    egui::Id::unique("hr-fx-blend-inline")
}

#[derive(Clone)]
struct State {
    layer: u64,
    index: usize,
    /// The effect's mode and opacity (0–1) as the document had them when the form last matched it.
    synced: (String, f32),
    /// Mode and opacity (percent) as the form holds them.
    fields: Map<String, Value>,
    /// What the image shows now.
    applied: Value,
    /// History steps: one per press (a drag) or pick.
    step: u64,
}

/// Mode and opacity of live stage `index` of `layer`.
fn current(app: &PhotocraftApp, layer: u64, index: usize) -> Option<(String, f32)> {
    let st = app.session.active()?;
    let f = st.doc.layer(LayerId(layer))?.filter_stack()?.smart_filters.get(index)?;
    Some((f.blend.label().to_string(), f.opacity))
}

/// Show stage `index` of `layer` in Properties with its Blending Options turned on (the menu item,
/// Search, the Layers row's blend icon).
pub(crate) fn open(app: &mut PhotocraftApp, ctx: &egui::Context, layer: LayerId, index: usize) -> Result<(), String> {
    let st = app.session.active().ok_or("no document open")?;
    let sm = st.doc.layer(layer).ok_or("the layer no longer exists")?.filter_stack().ok_or("the layer has no effects")?;
    sm.smart_filters.get(index).ok_or("the effect no longer exists")?;
    let (doc, n) = (st.doc.id, sm.smart_filters.len());
    if st.active_layer != Some(layer) {
        app.run("layer.select", json!({"layer": layer.0}))?;
    }
    crate::panels::hr_fx_select::click(ctx, doc, layer.0, Some(index), egui::Modifiers::NONE, n);
    super::hr_fx_props::reveal_filter(app, ctx, layer, index);
    app.ui.panels.hr_fx_blend_inline = true;
    ctx.request_repaint();
    Ok(())
}

/// The header's Blending button: show or hide the section on every effect's page.
pub(crate) fn toggle(app: &mut PhotocraftApp) {
    app.ui.panels.hr_fx_blend_inline = !app.ui.panels.hr_fx_blend_inline;
}

/// Whether the section shows (the header's Blending button is on).
pub(crate) fn on(app: &PhotocraftApp) -> bool {
    app.ui.panels.hr_fx_blend_inline
}

/// Draw the section for stage `index` of `layer` under the page's header, when it is on.
pub(crate) fn inline(app: &mut PhotocraftApp, ui: &mut egui::Ui, layer: u64, index: usize) {
    if !on(app) {
        return;
    }
    let ctx = ui.ctx().clone();
    let Some(doc) = current(app, layer, index) else { return };
    let same = |a: &(String, f32), b: &(String, f32)| a.0 == b.0 && (a.1 - b.1).abs() < 1e-4;
    let mut s = match ctx.data(|d| d.get_temp::<State>(id())) {
        Some(s) if s.layer == layer && s.index == index && same(&s.synced, &doc) => s,
        old => {
            let mut fields = Map::new();
            fields.insert("blend".into(), json!(doc.0));
            fields.insert("opacity".into(), json!(f64::from(doc.1) * 100.0));
            State {
                layer,
                index,
                synced: doc,
                applied: Value::Object(fields.clone()),
                fields,
                step: old.map_or(0, |o| o.step.wrapping_add(1)),
            }
        }
    };
    crate::smart_filter_dialog::blend_form(ui, &mut s.fields);
    ui.add_space(4.0);
    crate::widgets::hairline(ui);
    ui.add_space(6.0);
    // Live: each change goes to the effect as soon as the previous render is done, so a drag never
    // queues a render per step and the image follows the slider.
    let now = Value::Object(s.fields.clone());
    if now != s.applied && !super::hr_fx_props::wait_for_render(app, &ctx) {
        // The mode under the pointer in the open Mode list shows on the image until the list closes.
        let hover = s.fields.get(crate::smart_filter_dialog::HOVER_BLEND).and_then(Value::as_str);
        let blend = hover.or_else(|| s.fields.get("blend").and_then(Value::as_str)).unwrap_or("Normal").to_string();
        let opacity = s.fields.get("opacity").and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(100.0).clamp(0.0, 100.0) / 100.0;
        let key = format!("hr-fx-blend:{layer}:{index}:{}", s.step);
        let r = app.run("layer.smartFilter.blendingOptions", json!({"layer": layer, "index": index, "blend": blend, "opacity": opacity, "coalesce": key}));
        if let Err(e) = r {
            crate::notices::error(app, e);
        }
        s.applied = now;
        if let Some(d) = current(app, layer, index) {
            s.synced = d;
        }
    }
    // A new press or pick is a new History step.
    if ctx.input(|i| i.pointer.any_released()) {
        s.step = s.step.wrapping_add(1);
    }
    ctx.data_mut(|d| d.insert_temp(id(), s));
}
