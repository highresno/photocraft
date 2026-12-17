//! fork(layers-panel): UPSTREAM.md › Delete layers without asking. After a click in the Layers panel, ⌫ / Delete
//! deletes the selected layers (one History step), ahead of the path tools' anchor and work-path
//! routes, which would otherwise take the key while a path tool is active, unless anchors or a
//! path are selected and the pointer is over the canvas. A pixel selection keeps Edit › Clear, as
//! in Photoshop.
use crate::PhotocraftApp;
use crate::shortcut_dispatch::Focus;
use egui::{Key, Modifiers};
use serde_json::{Value, json};

fn key() -> egui::Id {
    egui::Id::unique("hr_layers_delete::panel")
}

/// Called while the Layers panel is drawn: remembers whether the latest press was inside it.
pub(crate) fn note_panel(ui: &egui::Ui) {
    let ctx = ui.ctx();
    let rect = ui.max_rect();
    let press = ctx.input(|i| if i.pointer.any_pressed() { i.pointer.press_origin() } else { None });
    let pass = ctx.cumulative_pass_nr();
    let inside = match press {
        Some(at) => rect.contains(at),
        None => ctx.data(|d| d.get_temp::<(bool, u64)>(key())).is_some_and(|(inside, _)| inside),
    };
    ctx.data_mut(|d| {
        d.insert_temp(key(), (inside, pass));
        d.insert_temp(rect_key(), rect);
    });
}

fn rect_key() -> egui::Id {
    egui::Id::unique("hr_layers_delete::rect")
}

/// Whether the pointer is over the Layers panel now.
fn pointer_over_panel(ctx: &egui::Context) -> bool {
    let rect = ctx.data(|d| d.get_temp::<egui::Rect>(rect_key()));
    let at = ctx.input(|i| i.pointer.hover_pos());
    matches!((rect, at), (Some(r), Some(p)) if r.contains(p))
}

/// True when the Layers panel was drawn in the last frames and the latest press was in it.
fn panel_has_focus(ctx: &egui::Context) -> bool {
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<(bool, u64)>(key())).is_some_and(|(inside, at)| inside && pass.saturating_sub(at) <= 2)
}

/// ⌫ / Delete after a click in the Layers panel: the selected layers go, without a prompt.
pub(crate) fn keys(app: &mut PhotocraftApp, ctx: &egui::Context, focus: Focus) -> bool {
    if matches!(focus, Focus::Text | Focus::DeletingWidget) || app.ui.text_edit.is_some() || app.ui.pen.is_some() || !panel_has_focus(ctx) {
        return false;
    }
    let Some(st) = app.session.active() else { return false };
    if st.doc.selection.is_some() || st.selected_layers().is_empty() {
        return false;
    }
    // Selected anchors (or a selected path) go first while the pointer is away from the panel:
    // the key then means what the canvas shows selected.
    if !pointer_over_panel(ctx) && crate::hr_anchor_edit::delete_applies(app) {
        return false;
    }
    let pressed = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Delete) || i.consume_key(Modifiers::NONE, Key::Backspace));
    if !pressed {
        return false;
    }
    // fork(layers-panel): a selected effect, effect mask or Effects row goes alone, never its whole layer
    // (UPSTREAM.md › Delete in Layers deletes only what is selected).
    if let Some(acts) = selected_effect_item(app, ctx) {
        crate::smart_ui::run_all(app, acts);
        return true;
    }
    // A targeted mask still goes first, as the key does elsewhere (`delete_key_command`).
    let id = crate::shortcut_dispatch::delete_key_command(app, "edit.clear".into());
    let id = if id == "edit.clear" { "layer.delete".to_string() } else { id };
    if let Err(e) = app.run(&id, serde_json::json!({})) {
        app.ui.status = e;
        app.ui.status_error = true;
    }
    true
}

/// The command that deletes the effect-side item selected in Layers, if one is: a targeted effect
/// mask (made white again), the targeted shared effects mask, a selected effect row or the
/// Effects row (all effects), or a selected layer-style effect row.
fn selected_effect_item(app: &PhotocraftApp, ctx: &egui::Context) -> Option<Vec<(String, Value)>> {
    let st = app.session.active()?;
    let layer = st.active_layer?;
    let l = st.doc.layer(layer)?;
    if app.filter_mask_targeted() {
        if let Some(stage) = photocraft_engine::fx_layer_cmds::stage_mask_target(layer) {
            return Some(vec![stage_mask_delete(layer.0, stage)]);
        }
        if l.filter_stack().is_some_and(|sm| sm.filter_mask.is_some()) {
            return Some(vec![("layer.smartFilter.deleteFilterMask".into(), json!({"layer": layer.0}))]);
        }
    }
    if let Some(picked) = crate::smart_ui::selected(ctx, &st.doc, Some(layer)) {
        // fork(live-effects): every selected effect (UPSTREAM.md › Effect rows in Layers).
        let acts = crate::smart_ui::multi_trash(ctx, &st.doc, picked);
        crate::smart_ui::deselect(ctx, st.doc.id);
        crate::panels::hr_fx_props::clear(ctx);
        return Some(acts);
    }
    if let Some((on, index)) = crate::panels::hr_fx_props::selected(ctx)
        && on == layer.0
        && index < l.effects.items.len()
    {
        crate::panels::hr_fx_props::clear(ctx);
        return Some(vec![("layer.layerStyle.clear".into(), json!({"layer": layer.0, "effect": index}))]);
    }
    None
}

/// An effect's own mask goes back to white (effects always keep one).
pub(crate) fn stage_mask_delete(layer: u64, stage: u64) -> (String, Value) {
    ("layer.liveEffects.stageMask".into(), json!({"layer": layer, "stage": stage, "action": "delete"}))
}

/// Middle-click on a Layers item deletes exactly that item, at once and undoable
/// (UPSTREAM.md › Delete in Layers deletes only what is selected).
pub(crate) fn middle_clicked(resp: &egui::Response) -> bool {
    resp.clicked_by(egui::PointerButton::Middle)
}
