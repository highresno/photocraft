//! fork(live-effects): one effect's Blending Options (Mode and Opacity) in a small overlay that
//! changes the image while you drag, for every kind of effect: pixel, vector and layer styles
//! (UPSTREAM.md › Live Effects). Hovering a mode in the open Mode list previews it on the image. It replaced upstream's Smart Filter Blending Options dialog
//! (`smart_filter_dialog`), whose preview ran a second render of the whole stack beside the
//! live one and only reached the image on OK.

use egui::{RichText, vec2};
use photocraft_doc::LayerId;
use serde_json::{Map, Value, json};

use crate::PhotocraftApp;
use crate::theme::Tokens;

fn id() -> egui::Id {
    egui::Id::unique("hr-fx-blend-overlay")
}

#[derive(Clone)]
struct State {
    layer: u64,
    index: usize,
    title: String,
    /// The effect's mode and opacity when the overlay opened, for Cancel.
    original: (String, f32),
    /// Mode and opacity (percent) as the form holds them.
    fields: Map<String, Value>,
    /// What the image shows now.
    applied: Value,
    /// One History step per open.
    key: String,
    /// Whether the effect was changed since the overlay opened.
    changed: bool,
    opened: u64,
}

/// Open the Blending Options of live stage `index` of `layer`.
pub(crate) fn open(app: &mut PhotocraftApp, ctx: &egui::Context, layer: LayerId, index: usize) -> Result<(), String> {
    let st = app.session.active().ok_or("no document open")?;
    let sm = st.doc.layer(layer).ok_or("the layer no longer exists")?.filter_stack().ok_or("the layer has no effects")?;
    let f = sm.smart_filters.get(index).ok_or("the effect no longer exists")?;
    let mut fields = Map::new();
    fields.insert("blend".into(), json!(f.blend.label()));
    fields.insert("opacity".into(), json!(f.opacity * 100.0));
    static OPENS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let key = format!("hr-fx-blend:{}", OPENS.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    let title = crate::i18n::fmt(tl!("Blending Options ({filter})"), &[("filter", &crate::smart_ui::filter_label(f))]);
    let state = State {
        layer: layer.0,
        index,
        title,
        original: (f.blend.label().to_string(), f.opacity),
        applied: Value::Object(fields.clone()),
        fields,
        key,
        changed: false,
        opened: ctx.cumulative_frame_nr(),
    };
    ctx.data_mut(|d| d.insert_temp(id(), state));
    ctx.request_repaint();
    Ok(())
}

/// Run the form's mode and opacity on the effect, folded into the overlay's one History step.
fn apply(app: &mut PhotocraftApp, s: &State, blend: &str, opacity: f64) -> Result<Value, String> {
    app.run("layer.smartFilter.blendingOptions", json!({"layer": s.layer, "index": s.index, "blend": blend, "opacity": opacity, "coalesce": s.key}))
}

/// Draw the overlay, if open. Changes reach the image at once; OK, Enter or a click outside keeps
/// them, Cancel or Esc puts the effect back.
pub(crate) fn show(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let Some(mut s) = ctx.data(|d| d.get_temp::<State>(id())) else { return };
    let exists =
        app.session.active().and_then(|st| st.doc.layer(LayerId(s.layer))).and_then(|l| l.filter_stack()).is_some_and(|sm| s.index < sm.smart_filters.len());
    if !exists {
        ctx.data_mut(|d| d.remove::<State>(id()));
        return;
    }
    let t = Tokens::get(ctx);
    let mut outcome: Option<bool> = None;
    let resp = egui::Window::new(s.title.clone())
        .id(egui::Id::unique("hr-fx-blend-overlay-window"))
        .default_pos(ctx.content_rect().center())
        .pivot(egui::Align2::CENTER_CENTER)
        .movable(true)
        .constrain(true)
        .collapsible(false)
        .resizable(false)
        .title_bar(false)
        .frame(egui::Frame::new().fill(t.card).stroke(egui::Stroke::new(1.0, t.card_border)).corner_radius(t.radius_lg).inner_margin(12.0))
        .show(ctx, |ui| {
            ui.set_width(340.0);
            ui.horizontal(|ui| {
                let (icon, _) = ui.allocate_exact_size(vec2(18.0, 18.0), egui::Sense::hover());
                crate::icons::paint(ui, icon, "sliders-horizontal", 14.0, t.icon);
                ui.label(RichText::new(&s.title).strong().color(t.text));
            });
            ui.add_space(4.0);
            crate::widgets::hairline(ui);
            ui.add_space(6.0);
            crate::smart_filter_dialog::blend_form(ui, &mut s.fields);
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
    // The image under it stays free for pan and zoom.
    if let Some(r) = &resp {
        crate::dialogs::add_free_rect(ctx, r.response.rect);
    }
    // Live: each change goes to the effect as soon as the previous render is done, so a drag
    // never queues a render per step and the image follows the slider.
    let now = Value::Object(s.fields.clone());
    if now != s.applied && !super::hr_fx_props::wait_for_render(app, ctx) {
        // The mode under the pointer in the open Mode list shows on the image until the list
        // closes (Magnus, 2026-12-19), as the Layers panel's blend menu does.
        let hover = s.fields.get(crate::smart_filter_dialog::HOVER_BLEND).and_then(Value::as_str);
        let blend = hover.or_else(|| s.fields.get("blend").and_then(Value::as_str)).unwrap_or("Normal").to_string();
        let opacity = s.fields.get("opacity").and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(100.0).clamp(0.0, 100.0) / 100.0;
        match apply(app, &s, &blend, opacity) {
            Ok(_) => s.changed = true,
            Err(e) => {
                app.ui.status = e;
                app.ui.status_error = true;
            }
        }
        s.applied = now;
    }
    if outcome.is_none() && super::hr_fx_window::clicked_outside(ctx, resp.as_ref().map(|r| r.response.layer_id), s.opened) {
        outcome = Some(true);
    }
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        outcome = Some(false);
    }
    if ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
        outcome = Some(true);
    }
    match outcome {
        Some(keep) => {
            ctx.data_mut(|d| d.remove::<State>(id()));
            // Cancel puts the original back in the same History step, so nothing is left behind.
            if !keep && s.changed {
                let (blend, opacity) = s.original.clone();
                if let Err(e) = apply(app, &s, &blend, f64::from(opacity)) {
                    app.ui.status = e;
                    app.ui.status_error = true;
                }
            }
        }
        None => {
            ctx.data_mut(|d| d.insert_temp(id(), s));
        }
    }
}
