//! fork(live-effects): the Properties page of a layer's "Effects" row: the whole list at a glance, with
//! Add Effect, show/hide and delete for all of them, and each effect a click away
//! (UPSTREAM.md › Adjustments are live effects).

use egui::{RichText, Sense, vec2};
use serde_json::json;

use crate::PhotocraftApp;
use crate::theme::Tokens;
use photocraft_doc::LayerId;

fn sel_id() -> egui::Id {
    egui::Id::unique("hr-fx-props-effects-row")
}

/// Show `layer`'s Effects row in Properties (and bring the panel up).
pub(crate) fn reveal(app: &mut PhotocraftApp, ctx: &egui::Context, layer: LayerId) {
    super::hr_fx_props::clear(ctx);
    ctx.data_mut(|d| d.insert_temp(sel_id(), layer.0));
    app.ui.panels.properties = true;
    app.ui.dock_tabs.properties = 0;
    app.ui.dock.collapsed.retain(|g| *g != crate::dock::Group::Properties);
}

/// Forget the Effects row (another row or layer was picked).
pub(super) fn forget(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<u64>(sel_id()));
}

/// Draw the page when the active layer's Effects row is selected.
pub(super) fn show(app: &mut PhotocraftApp, ui: &mut egui::Ui) -> bool {
    let ctx = ui.ctx().clone();
    let Some(layer_id) = ctx.data(|d| d.get_temp::<u64>(sel_id())) else { return false };
    let Some(st) = app.session.active() else { return false };
    let sm = st
        .doc
        .layer(LayerId(layer_id))
        .filter(|_| st.active_layer.map(|l| l.0) == Some(layer_id))
        .and_then(|l| l.filter_stack())
        .cloned();
    let Some(sm) = sm else {
        forget(&ctx);
        return false;
    };
    let doc_id = st.doc.id;
    let t = Tokens::get(&ctx);
    let mut run: Vec<(String, serde_json::Value)> = Vec::new();
    // Header: the same look as an effect's page.
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
        crate::icons::paint(ui, r, "sparkles", 14.0, t.icon);
        ui.label(RichText::new(tl!("Effects")).strong().color(t.text));
        let count = crate::i18n::fmt(tl!("{n} effects"), &[("n", &sm.smart_filters.len().to_string())]);
        ui.label(RichText::new(count).color(t.text_dim));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if crate::icons::button(ui, "trash", 24.0, false, tl!("Delete All Effects")).clicked() {
                crate::smart_ui::deselect(&ctx, doc_id);
                run.push(crate::smart_ui::trash_action((layer_id, None)));
            }
            let eye = if sm.filters_enabled { "eye" } else { "eye-off" };
            if crate::icons::button(ui, eye, 24.0, false, tl!("Show or hide all effects")).clicked() {
                run.push(("layer.smartFilter.disableSmartFilters".into(), json!({"layer": layer_id})));
            }
        });
    });
    ui.add_space(4.0);
    crate::widgets::hairline(ui);
    ui.add_space(6.0);
    // Add Effect: the same menu as the row's plus and the Effects menu.
    ui.menu_button(tl!("Add Effect"), |ui| {
        let id = ui.scope_id();
        crate::menus::hr_effects_tabs::add_effect_menu(app, ui, id, Some(LayerId(layer_id)));
    });
    ui.add_space(6.0);
    if sm.smart_filters.is_empty() {
        ui.label(RichText::new(tl!("No effects yet.")).color(t.text_dim));
    }
    let open = effect_rows(ui, &sm, (0..sm.smart_filters.len()).rev(), layer_id, &mut run);
    for (id, p) in run {
        if let Err(e) = app.run(&id, p) {
            app.ui.status = e;
            app.ui.status_error = true;
        }
    }
    if let Some(i) = open {
        // The Layers panel marks the same row.
        crate::panels::hr_fx_select::click(&ctx, doc_id, layer_id, Some(i), egui::Modifiers::NONE, sm.smart_filters.len());
        super::hr_fx_props::reveal_filter(app, &ctx, LayerId(layer_id), i);
    }
    true
}

/// One row per effect `rows` (top first, as in Layers) of `sm`: the eye, then the name (a click
/// shows its page; returns that row). A Look's effects sit in under it. The Effects row's page and
/// a Look's page list their effects with this (UPSTREAM.md › Looks).
pub(super) fn effect_rows(ui: &mut egui::Ui, sm: &photocraft_doc::SmartObject, rows: impl Iterator<Item = usize>, layer_id: u64, run: &mut Vec<(String, serde_json::Value)>) -> Option<usize> {
    let t = Tokens::get(ui.ctx());
    let mut open = None;
    for i in rows {
        let Some(f) = sm.smart_filters.get(i) else { continue };
        ui.horizontal(|ui| {
            let inset = super::hr_look_rows::indent(sm, Some(i));
            if inset > 0.0 {
                ui.add_space(inset);
            }
            let eye = if f.visible { "eye" } else { "eye-off" };
            if crate::icons::button(ui, eye, 22.0, false, tl!("Show or hide this effect")).clicked() {
                run.push(("layer.smartFilter.setVisible".into(), json!({"layer": layer_id, "index": i})));
            }
            if photocraft_engine::fx_layer_cmds::hr_look_group::is_look(f) {
                let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                crate::icons::paint(ui, r, "layers", 12.0, t.accent_text);
            }
            let name = crate::smart_ui::filter_label(f);
            let color = if f.visible && sm.filters_enabled { t.text } else { t.text_faint };
            let r = ui.add(egui::Label::new(RichText::new(&name).color(color)).sense(Sense::click()));
            if r.clicked() {
                open = Some(i);
            }
            r.on_hover_cursor(egui::CursorIcon::PointingHand);
        });
    }
    open
}
