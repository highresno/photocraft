//! fork(live-effects): a Look's Properties page (UPSTREAM.md › Looks).
//!
//! The same page as the Effects row's (`hr_fx_list_props`): the shared effect header, Add Effect
//! and the list of effects (one shared row drawer), here only the Look's own effects, without
//! masks. Above the list: the Look's name and opacity; below: Save to Library and Ungroup.

use egui::RichText;
use photocraft_doc::{LayerId, SmartFilter};
use photocraft_engine::fx_layer_cmds::hr_look_group as look;
use photocraft_engine::fx_layer_cmds::stage_id;
use serde_json::json;

use super::hr_fx_props::{HeaderAction, effect_header};
use crate::PhotocraftApp;
use crate::theme::Tokens;

/// An effect picked from Add Effect on a Look's page lands on top of the layer's list; it joins
/// the Look once it is there: `(layer, Look stage id, list length before)`.
fn pending_key() -> egui::Id {
    egui::Id::unique("hr-look-add-pending")
}

fn name_key() -> egui::Id {
    egui::Id::unique("hr-look-name-edit")
}

/// Draw Look `index` of `layer_id` (its row `filter`).
pub(super) fn page(app: &mut PhotocraftApp, ui: &mut egui::Ui, layer_id: u64, index: usize, filter: &SmartFilter) -> bool {
    let ctx = ui.ctx().clone();
    let Some(st) = app.session.active() else { return false };
    let doc_id = st.doc.id;
    let Some(sm) = st.doc.layer(LayerId(layer_id)).and_then(|l| l.filter_stack()).cloned() else { return false };
    let t = Tokens::get(&ctx);
    let mut run: Vec<(String, serde_json::Value)> = Vec::new();
    let name = look::look_name(filter);
    let kids = look::children(&sm.smart_filters, index);
    match effect_header(ui, "layers", &name, filter.visible, true) {
        Some(HeaderAction::Visible) => run.push(("layer.smartFilter.setVisible".into(), json!({"layer": layer_id, "index": index}))),
        Some(HeaderAction::Blend) => {
            if let Err(e) = crate::smart_filter_dialog::open(app, LayerId(layer_id), index) {
                crate::notices::error(app, e);
            }
        }
        Some(HeaderAction::Duplicate) => run.push((look::DUPLICATE.into(), json!({"layer": layer_id, "index": index}))),
        Some(HeaderAction::Delete) => {
            crate::smart_ui::deselect(&ctx, doc_id);
            let rows: Vec<usize> = kids.clone().chain(std::iter::once(index)).collect();
            run.extend(super::hr_fx_select::delete(&ctx, layer_id, &rows));
        }
        None => {}
    }
    // Name: renames on Enter or when the field loses focus.
    ui.horizontal(|ui| {
        ui.label(RichText::new(tl!("Name")).color(t.text_dim));
        let stage = stage_id(filter).unwrap_or(0);
        let mut text = ctx.data(|d| d.get_temp::<(u64, String)>(name_key())).filter(|(s, _)| *s == stage).map_or_else(|| name.clone(), |(_, n)| n);
        let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(ui.available_width()));
        if r.changed() {
            ctx.data_mut(|d| d.insert_temp(name_key(), (stage, text.clone())));
        }
        if r.lost_focus() {
            ctx.data_mut(|d| d.remove::<(u64, String)>(name_key()));
            if !text.trim().is_empty() && text.trim() != name {
                run.push((look::RENAME.into(), json!({"layer": layer_id, "index": index, "name": text.trim()})));
            }
        }
    });
    // Opacity of the whole Look (its effects mix over the pixels before them).
    ui.horizontal(|ui| {
        ui.label(RichText::new(tl!("Opacity")).color(t.text_dim));
        let mut pct = (filter.opacity * 100.0).round();
        let r = ui.add(egui::Slider::new(&mut pct, 0.0..=100.0).suffix(" %").integer());
        if r.changed() {
            let key = format!("hr-look-opacity-{layer_id}-{}", stage_id(filter).unwrap_or(0));
            run.push(("layer.smartFilter.blendingOptions".into(), json!({"layer": layer_id, "index": index, "opacity": pct / 100.0, "coalesce": key})));
        }
    });
    ui.add_space(6.0);
    // Add Effect: the same menu as everywhere; the new effect joins this Look.
    let before = sm.smart_filters.len();
    let stage = stage_id(filter);
    ui.menu_button(tl!("Add Effect"), |ui| {
        if let Some(stage) = stage {
            ctx.data_mut(|d| d.insert_temp(pending_key(), (layer_id, stage, before)));
        }
        let id = ui.scope_id();
        crate::menus::hr_effects_tabs::add_effect_menu(app, ui, id, Some(LayerId(layer_id)));
    });
    ui.add_space(6.0);
    if kids.is_empty() {
        ui.label(RichText::new(tl!("No effects in this Look yet. Add one here, or select effects in Layers and press Ctrl+G.")).color(t.text_dim));
    }
    let open = super::hr_fx_list_props::effect_rows(ui, &sm, kids.clone().rev(), layer_id, &mut run);
    ui.add_space(8.0);
    crate::widgets::hairline(ui);
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button(tl!("Save to Library…")).clicked() {
            super::hr_looks_library::open_save(app, &ctx, LayerId(layer_id), index);
        }
        if ui.button(tl!("Ungroup")).on_hover_text(tl!("The effects stay, outside the Look")).clicked() {
            run.push((look::UNGROUP.into(), json!({"layer": layer_id, "index": index})));
        }
    });
    for (id, p) in run {
        if let Err(e) = app.run(&id, p) {
            app.ui.status = e;
            app.ui.status_error = true;
        }
    }
    if let Some(i) = open {
        crate::panels::hr_fx_select::click(&ctx, doc_id, layer_id, Some(i), egui::Modifiers::NONE, sm.smart_filters.len());
        super::hr_fx_props::reveal_filter(app, &ctx, LayerId(layer_id), i);
    }
    true
}

/// Every frame Properties draws: an effect added from a Look page's Add Effect has landed on top of
/// the list, so it moves into the Look.
pub(super) fn tick(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let Some((layer_id, stage, before)) = ctx.data(|d| d.get_temp::<(u64, u64, usize)>(pending_key())) else { return };
    let Some(sm) = app.session.active().and_then(|st| st.doc.layer(LayerId(layer_id))).and_then(|l| l.filter_stack()).cloned() else {
        ctx.data_mut(|d| d.remove::<(u64, u64, usize)>(pending_key()));
        return;
    };
    let n = sm.smart_filters.len();
    if n == before {
        return; // nothing added yet (a settings window may still be open)
    }
    ctx.data_mut(|d| d.remove::<(u64, u64, usize)>(pending_key()));
    let head = sm.smart_filters.iter().position(|f| look::is_look(f) && stage_id(f) == Some(stage));
    if let (true, Some(head)) = (n == before + 1, head) {
        let top = n - 1;
        if top != head && sm.smart_filters.get(top).is_some_and(|f| !look::is_look(f) && look::look_of(f).is_none()) {
            let key = format!("hr-look-join-{}", ctx.cumulative_pass_nr());
            if let Err(e) = app.run(look::JOIN, json!({"layer": layer_id, "index": top, "look": head, "coalesce": key})) {
                app.ui.status = e;
                app.ui.status_error = true;
            }
        }
    }
}
