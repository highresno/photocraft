//! fork(live-effects): an effect's settings window (double-click an effect) with its on-image handles, and the
//! layer's Blending Options window (UPSTREAM.md › Live Effects). The page inside is the Properties page
//! of `hr_fx_props`.

#[allow(unused_imports)]
use super::hr_fx_props::*;
use egui::{RichText, vec2};
use serde_json::{Map, Value, json};

use crate::PhotocraftApp;
use crate::theme::Tokens;
use photocraft_doc::LayerId;

pub(super) fn overlay_open(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<Overlay>(overlay_id())).is_some()
}

/// The open settings window's filter fields, when they place something on the image.
pub(crate) fn canvas_fields(ctx: &egui::Context) -> Option<Map<String, Value>> {
    let st = ctx.data(|d| d.get_temp::<FilterState>(filter_state_id()))?;
    let Some(ov) = ctx.data(|d| d.get_temp::<Overlay>(overlay_id())) else {
        // fork(pixel-effects): a Blur selected in Layers shows its handles without its window (UPSTREAM.md › One Blur effect).
        let sel = ctx.data(|d| d.get_temp::<(u64, usize)>(filter_sel_id()))?;
        // fork(live-effects): and only while that effect's row is the one selected in Layers (Magnus,
        // 2026-12-19). The effect Properties shows outlives the Layers selection (a click on the
        // layer's own row keeps it), so it alone left handles on the image.
        if row_pick(ctx) != Some((sel.0, Some(sel.1))) {
            return None;
        }
        // fork(pixel-effects): Light Leak, Bokeh and Dust too (UPSTREAM.md › Light Leak, Bokeh and Dust).
        // fork(live-effects): every effect with handles on the image shows them while it is selected
        // in Layers, window open or not (Magnus, 2026-12-19; UPSTREAM.md › Light effects review).
        let passive = crate::panels::hr_blur_ui::owns(&st.fields)
            || crate::panels::hr_light_handles::owns(&st.fields)
            || crate::panels::hr_fx_handles::owns(&st.fields)
            || crate::blur_pins::owns(&st.fields);
        return (sel == (st.layer, st.index) && passive).then_some(st.fields);
    };
    (ov.items.is_none() && st.layer == ov.layer && st.index == ov.index).then_some(st.fields)
}

fn row_pick_id() -> egui::Id {
    egui::Id::unique("hr-fx-handles-row-pick")
}

/// The effect row selected in Layers (layer, effect index), as [`note_row_pick`] last saw it.
pub(crate) fn row_pick(ctx: &egui::Context) -> Option<crate::smart_ui::FilterDrag> {
    ctx.data(|d| d.get_temp::<Option<crate::smart_ui::FilterDrag>>(row_pick_id())).flatten()
}

/// Notes which effect row Layers has selected, for [`canvas_fields`] (which has no document).
/// Called each frame the image is painted.
pub(crate) fn note_row_pick(app: &PhotocraftApp, ctx: &egui::Context) {
    // fork(live-effects): Esc lets go of a selected effect with handles, and gives the image back.
    let esc = app.ui.dialogs.is_empty()
        && !overlay_open(ctx)
        && canvas_fields(ctx).is_some()
        && ctx.memory(|m| m.focused().is_none())
        && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    if esc && let Some(st) = app.session.active() {
        crate::smart_ui::deselect(ctx, st.doc.id);
    }
    let mut pick = app.session.active().and_then(|st| crate::smart_ui::selected(ctx, &st.doc, st.active_layer));
    // fork(live-effects): picking a tool lets go of the effect (the effect pointer, `hr_fx_pointer`).
    if crate::panels::hr_fx_pointer::tool_changed(app, ctx, pick)
        && let Some(st) = app.session.active()
    {
        crate::smart_ui::deselect(ctx, st.doc.id);
        pick = None;
    }
    ctx.data_mut(|d| d.insert_temp(row_pick_id(), pick));
    crate::panels::hr_warp_handles::prepare(app, ctx); // fork(pixel-effects): the Puppet's mesh (UPSTREAM.md › Puppet and Perspective Warp effects)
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
/// fork(live-effects): one rule for every effect with handles (Magnus 2026-12-19, UPSTREAM.md › Light
/// effects review): while it is selected in Layers, the image belongs to its handles, window open or
/// not. Nothing else on the image moves or paints; pan, zoom and Esc still work ([`locked_out`]).
pub(crate) fn canvas_handles_active(ctx: &egui::Context) -> bool {
    canvas_fields(ctx).is_some_and(|f| crate::blur_pins::owns(&f) || crate::panels::hr_fx_handles::owns(&f))
}

/// fork(live-effects): whether the pointer, with the effect's window closed, is off its handles (and
/// not where a click adds a pin): the press does nothing and the pointer says so. Call once a frame.
pub(crate) fn locked_out(ctx: &egui::Context) -> bool {
    !overlay_open(ctx) && canvas_fields(ctx).is_some_and(|f| !crate::panels::hr_blur_ui::passive_hot(ctx, &f))
}

/// The pointer on the free image while the window's handles own it (Blur Gallery pins go through
/// `blur_pins::canvas`).
pub(crate) fn handles_canvas(ctx: &egui::Context, xf: &crate::canvas::ViewXform, over: egui::Pos2, press: Option<egui::Pos2>) -> bool {
    with_canvas_fields(ctx, |f| crate::panels::hr_fx_handles::canvas_on(f, ctx, xf, over, press)).unwrap_or(false)
}

/// Draw the window's handles (not Blur Gallery pins: `blur_pins::draw`).
pub(crate) fn draw_handles(painter: &egui::Painter, xf: &crate::canvas::ViewXform) {
    crate::panels::hr_blur_ui::note_view(painter.ctx(), xf); // fork(pixel-effects): UPSTREAM.md › One Blur effect
    if let Some(f) = canvas_fields(painter.ctx()).filter(crate::panels::hr_fx_handles::owns) {
        crate::panels::hr_fx_handles::draw(&f, painter, xf);
    }
}

/// ⌫ / Delete with a Blur Gallery effect's window open removes the selected pin, not the effect
/// or the layer.
pub(crate) fn pin_delete_key(ctx: &egui::Context, focus: crate::shortcut_dispatch::Focus) -> bool {
    // fork(pixel-effects): with a pin selected, Delete removes that pin, window open or not; with none, it
    // is left to the Effects list (Magnus 2026-12-19: deleting pins was unreliable).
    // The shared point rule (`hr_fx_handles::POINT_REACH`): Blur pins, Lens Flare's flares, Shear's points, Light Leak's leaks.
    let picked = |f: &Map<String, Value>| {
        (crate::blur_pins::owns(f) && crate::blur_pins::pin_selected(f))
            || crate::panels::hr_distort_handles::point_selected(f)
            || crate::panels::hr_warp_handles::point_selected(f) // fork(pixel-effects): UPSTREAM.md › Puppet and Perspective Warp effects
            || crate::panels::hr_light_handles::point_selected(f) // fork(pixel-effects): Light Leak's leaks (UPSTREAM.md › Light Leak, Bokeh and Dust)
    };
    if focus == crate::shortcut_dispatch::Focus::Text || !canvas_fields(ctx).is_some_and(|f| picked(&f)) {
        return false;
    }
    let pressed = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Delete) || i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace));
    if pressed {
        with_canvas_fields(ctx, |f| {
            crate::blur_pins::remove_selected(f)
                || crate::panels::hr_distort_handles::delete_selected(f)
                || crate::panels::hr_warp_handles::delete_selected(f)
                || crate::panels::hr_light_handles::delete_selected(f)
        });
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
        .is_some_and(|f| {
            photocraft_engine::fx_layer_cmds::stage_effect(f).is_some()
                || has_form(&f.command)
                || photocraft_doc::is_vector_stage(&f.command)
                || crate::adjust_dialog::has_dialog(&f.command) // fork(live-effects): UPSTREAM.md › Adjustments are live effects
        })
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
            let r = crate::panels::hr_blur_ui::restore_type(app, ov.layer, ov.index, o) // fork(pixel-effects): UPSTREAM.md › One Blur effect
                .and_then(|restored| {
                    if restored {
                        Ok(Value::Null)
                    } else {
                        app.run("layer.smartFilter.setParams", json!({"layer": ov.layer, "index": ov.index, "params": o.params, "replace": true}))
                    }
                })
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
pub(super) fn clicked_outside(ctx: &egui::Context, window: Option<egui::LayerId>, opened: u64) -> bool {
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
/// a small movable overlay, where it was last left (first time: the middle of the screen).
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
        // Movable (drag it by its title or background) and opened where it was last left, like
        // an effect's settings window, so the image under it can be seen.
        .default_pos(ctx.content_rect().center())
        .pivot(egui::Align2::CENTER_CENTER)
        .movable(true)
        .constrain(true)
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
    // A press on it (to move it) is not a press on the image.
    if let Some(r) = &resp {
        crate::dialogs::add_free_rect(ctx, r.response.rect);
    }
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
