//! fork(live-effects): the right-click menus of a layer's Effects list (UPSTREAM.md › Effect rows in Layers):
//! one for an effect's row (acting on every selected effect) and one for the "Effects" row (the
//! whole list). Multi-row actions come from `hr_fx_select`, so a menu item and its key or drag do
//! the same thing.

use photocraft_doc::{Document, Layer, SmartObject};
use serde_json::json;

use super::hr_fx_select::{self as sel, Act};
use crate::PhotocraftApp;

/// A menu item; closes the menu when clicked.
fn item(ui: &mut egui::Ui, enabled: bool, label: &str, shortcut: Option<&str>) -> bool {
    let mut b = egui::Button::new(label);
    if let Some(k) = shortcut {
        b = b.shortcut_text(crate::shortcuts::pretty(k));
    }
    let clicked = ui.add_enabled(enabled, b).clicked();
    if clicked {
        ui.close();
    }
    clicked
}

/// The singular or plural label, for `n` rows (both written out, for translation).
fn pick(n: usize, one: &'static str, many: &'static str) -> &'static str {
    tl!(if n > 1 { many } else { one })
}

/// Reset to Defaults for `rows` of `l`: a layer style back to its factory settings, a filter to
/// its schema defaults (its mask and channels stay).
fn reset(app: &PhotocraftApp, ctx: &egui::Context, l: &Layer, sm: &SmartObject, rows: &[usize]) -> Vec<Act> {
    let key = format!("hr-fx-reset-{}", ctx.cumulative_pass_nr());
    rows.iter()
        .filter_map(|&i| {
            let f = sm.smart_filters.get(i)?;
            let (cmd, mut p) = if let Some(fx) = photocraft_engine::fx_layer_cmds::stage_effect(f) {
                let kind = photocraft_engine::layer_style::kind_of(&fx);
                ("layer.liveEffects.setStyle", json!({"layer": l.id.0, "index": i, "effect": {"kind": kind, "params": photocraft_engine::layer_style::effect_defaults(kind)}}))
            } else {
                let params = crate::filter_dialog::schema_defaults(app, &f.command, Some(l.id))?;
                ("layer.smartFilter.setParams", json!({"layer": l.id.0, "index": i, "params": params}))
            };
            p.as_object_mut()?.insert("coalesce".into(), json!(key));
            Some((cmd.to_string(), p))
        })
        .collect()
}

/// Whether row `i` can be reset: a layer style, or a filter with settings.
fn resettable(sm: &SmartObject, i: usize) -> bool {
    sm.smart_filters.get(i).is_some_and(|f| photocraft_engine::fx_layer_cmds::stage_effect(f).is_some() || photocraft_engine::commands::find(&f.command).is_some())
}

/// The menu of effect row `i` of `l`. A row outside the selection is selected alone first; the
/// items act on every selected effect. `one_list`: the layer's one Effects list (live effects or a
/// smart object's), whose effects open in the settings overlay.
pub(crate) fn row_menu(app: &mut PhotocraftApp, ui: &mut egui::Ui, (doc, l, sm): (&Document, &Layer, &SmartObject), i: usize, one_list: bool, actions: &mut Vec<Act>) {
    let ctx = ui.ctx().clone();
    let n = sm.smart_filters.len();
    let mut rows = sel::indices(&ctx, doc.id, l.id.0, n);
    if !rows.contains(&i) {
        sel::select(&ctx, doc.id, l.id.0, &[i]);
        rows = vec![i];
    }
    let active = app.session.active().is_some_and(|s| s.active_layer == Some(l.id));
    let layer = l.id.0;
    let mut acts: Vec<Act> = Vec::new();
    let one = rows.len() == 1;
    crate::widgets::menu_scroll(ui, |ui| {
        ui.set_min_width(210.0);
        if item(ui, one, tl!("Effect Settings…"), None) {
            if !active {
                let _ = app.run("layer.select", json!({"layer": layer}));
            }
            crate::smart_ui::fork_open_effect(app, &ctx, (l, sm, i), one_list, actions);
        }
        if item(ui, one, tl!("Blending Options…"), None)
            && let Err(e) = crate::panels::hr_fx_blend::open(app, &ctx, l.id, i)
        {
            crate::notices::error(app, e);
        }
        ui.separator();
        if item(ui, true, pick(rows.len(), "Duplicate Effect", "Duplicate Effects"), Some("Ctrl+D")) {
            // fork(live-effects): a selected Look duplicates with its effects (UPSTREAM.md › Looks).
            let (a, copies) = super::hr_look_rows::duplicate(&ctx, layer, &sm.smart_filters, &rows).unwrap_or_else(|| sel::duplicate(&ctx, layer, &rows));
            acts.extend(a);
            sel::select(&ctx, doc.id, layer, &copies);
        }
        if item(ui, true, pick(rows.len(), "Delete Effect", "Delete Effects"), Some("Delete")) {
            acts.extend(sel::delete(&ctx, layer, &rows));
            crate::smart_ui::deselect(&ctx, doc.id);
        }
        let hidden = rows.iter().any(|r| sm.smart_filters.get(*r).is_some_and(|f| !f.visible));
        let eye = if hidden { pick(rows.len(), "Show Effect", "Show Effects") } else { pick(rows.len(), "Hide Effect", "Hide Effects") };
        if item(ui, true, eye, None) {
            acts.extend(sel::toggle_visible(&ctx, sm, layer, &rows));
        }
        ui.separator();
        if item(ui, true, pick(rows.len(), "Copy Effect", "Copy Effects"), None) {
            sel::copy(&ctx, l, &rows);
        }
        if item(ui, sel::can_paste(&ctx, doc), tl!("Paste Effects"), None) {
            acts.extend(sel::paste(&ctx, doc, l));
        }
        ui.separator();
        let top = rows.last().is_some_and(|r| *r + 1 >= n) && rows.iter().enumerate().all(|(k, r)| *r == n - rows.len() + k);
        let bottom = rows.iter().enumerate().all(|(k, r)| *r == k);
        if item(ui, !top, tl!("Move Up"), None) {
            let (a, at) = sel::step(&ctx, layer, &rows, n, true);
            acts.extend(a);
            sel::select(&ctx, doc.id, layer, &at);
        }
        if item(ui, !bottom, tl!("Move Down"), None) {
            let (a, at) = sel::step(&ctx, layer, &rows, n, false);
            acts.extend(a);
            sel::select(&ctx, doc.id, layer, &at);
        }
        // Every live effect has its own mask (white from the start): edit it, or make it white again.
        let stage = sm.smart_filters.get(i).and_then(photocraft_engine::fx_layer_cmds::stage_id);
        if stage.is_some() {
            ui.separator();
        }
        if let Some(stage) = stage {
            if item(ui, one, tl!("Edit Effect Mask"), None) {
                acts.extend(crate::hr_mask_kit::target(l, crate::hr_mask_kit::MaskRef::Effect { stage, index: i }));
            }
            if item(ui, one, tl!("Clear Effect Mask"), None) {
                acts.push(("layer.liveEffects.stageMask".into(), json!({"layer": layer, "stage": stage, "action": "clear"})));
            }
        }
        super::hr_look_rows::menu_items(app, ui, (doc, l, sm), i, &rows, &mut acts); // fork(live-effects): Looks
        ui.separator();
        if item(ui, rows.iter().any(|r| resettable(sm, *r)), tl!("Reset to Defaults"), None) {
            acts.extend(reset(app, &ctx, l, sm, &rows));
        }
    });
    if !acts.is_empty() && !active {
        actions.push(("layer.select".into(), json!({"layer": layer})));
    }
    actions.extend(acts);
}

/// The menu of `l`'s "Effects" row: the whole list.
pub(crate) fn header_menu(app: &mut PhotocraftApp, ui: &mut egui::Ui, (doc, l, sm): (&Document, &Layer, &SmartObject), folded: bool, actions: &mut Vec<Act>) {
    let ctx = ui.ctx().clone();
    let layer = l.id.0;
    let all: Vec<usize> = (0..sm.smart_filters.len()).collect();
    let mut acts: Vec<Act> = Vec::new();
    crate::widgets::menu_scroll(ui, |ui| {
        ui.set_min_width(210.0);
        ui.menu_button(tl!("Add Effect"), |ui| {
            let id = ui.scope_id();
            crate::menus::hr_effects_tabs::add_effect_menu(app, ui, id, Some(l.id));
        });
        ui.separator();
        if item(ui, !all.is_empty(), tl!("Copy All Effects"), None) {
            sel::copy(&ctx, l, &all);
        }
        if item(ui, sel::can_paste(&ctx, doc), tl!("Paste Effects"), None) {
            acts.extend(sel::paste(&ctx, doc, l));
        }
        ui.separator();
        let eye = if sm.filters_enabled { "Hide All Effects" } else { "Show All Effects" };
        if item(ui, true, tl!(eye), None) {
            acts.push(("layer.smartFilter.disableSmartFilters".into(), json!({"layer": layer})));
        }
        if item(ui, true, tl!("Delete All Effects"), None) {
            crate::smart_ui::deselect(&ctx, doc.id);
            acts.push(crate::smart_ui::trash_action((layer, None)));
        }
        if item(ui, true, tl!(if folded { "Unfold Effects" } else { "Fold Effects" }), None) {
            acts.push(("layer.setEffectsExpanded".into(), json!({"layer": layer, "rows": true})));
        }
        ui.separator();
        // The layer style commands that still apply to the whole list (Blending Options, Global
        // Light, Scale Effects, Apply All Effects…); the rest are above.
        let skip = ["layer.layerStyle.copyLayerStyle", "layer.layerStyle.pasteLayerStyle", "layer.layerStyle.clear", "layer.layerStyle.hideAllEffects"];
        crate::layer_menu_ui::effects_items(app, ui, l, &skip, actions);
    });
    if !acts.is_empty() && app.session.active().is_some_and(|s| s.active_layer != Some(l.id)) {
        actions.push(("layer.select".into(), json!({"layer": layer})));
    }
    actions.extend(acts);
}
