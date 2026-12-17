//! fork(live-effects): Looks in the Layers panel (UPSTREAM.md › Looks).
//!
//! A Look is a row in a layer's Effects list with its effects under it (`fx_layer_cmds::hr_look_group`).
//! Here: its name and fold arrow, its effects indented and folded away, no mask thumbnails on
//! either (a Look has no masks), and the whole Look acting as one when its row is selected
//! (Delete, Duplicate, Move, drag, copy). Ctrl+G groups the selected effects as a Look.

use std::collections::HashSet;

use egui::{Rect, Sense, pos2, vec2};
use photocraft_doc::{DocId, Document, Layer, SmartFilter, SmartObject};
use photocraft_engine::fx_layer_cmds::hr_look_group as look;
use photocraft_engine::fx_layer_cmds::stage_id;
use serde_json::json;

use super::hr_fx_select::{self as sel, Act};
use crate::PhotocraftApp;
use crate::theme::Tokens;

/// How far a Look's effects sit in from the other effects.
pub(crate) const CHILD_INDENT: f32 = 14.0;

fn folded_key() -> egui::Id {
    egui::Id::unique("hr-look-folded")
}

/// Whether the Look with stage id `stage` on `layer` is folded (its effects hidden in Layers).
pub(crate) fn folded(ctx: &egui::Context, layer: u64, stage: u64) -> bool {
    ctx.data(|d| d.get_temp::<HashSet<(u64, u64)>>(folded_key())).is_some_and(|s| s.contains(&(layer, stage)))
}

fn toggle_fold(ctx: &egui::Context, layer: u64, stage: u64) {
    ctx.data_mut(|d| {
        let set = d.get_temp_mut_or_default::<HashSet<(u64, u64)>>(folded_key());
        if !set.remove(&(layer, stage)) {
            set.insert((layer, stage));
        }
    });
}

/// A Look row's label: its name.
pub(crate) fn label(f: &SmartFilter) -> Option<String> {
    look::is_look(f).then(|| look::look_name(f))
}

/// Whether Effects row `index` of `layer` shows: not an effect of a folded Look.
pub(crate) fn row_shown(ctx: &egui::Context, layer: u64, sm: &SmartObject, index: Option<usize>) -> bool {
    let Some(i) = index else { return true };
    match look::owner(&sm.smart_filters, i).and_then(|h| sm.smart_filters.get(h)).and_then(stage_id) {
        Some(stage) => !folded(ctx, layer, stage),
        None => true,
    }
}

/// Whether row `i` is a Look or one of its effects: no mask thumbnail there.
pub(crate) fn in_look(sm: &SmartObject, i: usize) -> bool {
    sm.smart_filters.get(i).is_some_and(|f| look::is_look(f) || look::look_of(f).is_some())
}

/// How far row `index`'s name moves right: a Look's effect sits in under it.
pub(crate) fn indent(sm: &SmartObject, index: Option<usize>) -> f32 {
    match index {
        Some(i) if look::owner(&sm.smart_filters, i).is_some() => CHILD_INDENT,
        _ => 0.0,
    }
}

/// On a Look's row: its fold arrow and Look icon at `x`; a click on the arrow folds or unfolds it.
/// Returns where the name starts.
pub(crate) fn head(ui: &mut egui::Ui, rect: Rect, x: f32, layer: u64, sm: &SmartObject, index: Option<usize>) -> f32 {
    let Some(i) = index else { return x };
    let Some(f) = sm.smart_filters.get(i).filter(|f| look::is_look(f)) else { return x };
    let Some(stage) = stage_id(f) else { return x };
    let t = Tokens::get(ui.ctx());
    let is_folded = folded(ui.ctx(), layer, stage);
    let arrow = Rect::from_center_size(pos2(x + 6.0, rect.center().y), vec2(14.0, 14.0));
    let resp = ui.interact(arrow.expand(2.0), ui.scope_id().with(("hr-look-fold", layer, stage)), Sense::click());
    crate::icons::paint(ui, arrow, if is_folded { "chevron-right" } else { "chevron-down" }, 11.0, if resp.hovered() { t.text } else { t.icon });
    let label = if is_folded { tl!("Show the Look's effects") } else { tl!("Hide the Look's effects") };
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, !is_folded, label));
    if resp.clicked() {
        toggle_fold(ui.ctx(), layer, stage);
    }
    let icon = Rect::from_center_size(pos2(x + 22.0, rect.center().y), vec2(14.0, 14.0));
    crate::icons::paint(ui, icon, "layers", 12.0, t.accent_text);
    x + 32.0
}

/// After a click on an Effects row: a selected Look brings its effects into the selection, so
/// Delete, Move and drag act on the whole Look.
pub(crate) fn widen(ctx: &egui::Context, doc: DocId, layer: u64, filters: &[SmartFilter]) {
    let rows = sel::indices(ctx, doc, layer, filters.len());
    if !rows.iter().any(|r| filters.get(*r).is_some_and(look::is_look)) {
        return;
    }
    let mut all = look::with_children(filters, &rows);
    // The clicked (primary) row stays last, so it stays primary.
    if let Some(&p) = rows.last() {
        all.retain(|r| *r != p);
        all.push(p);
    }
    sel::select(ctx, doc, layer, &all);
}

/// Duplicate of `rows` when Looks are among them: each Look with its effects, the copy right above
/// it. `None` when no Look is selected (the effects duplicate one by one).
pub(crate) fn duplicate(ctx: &egui::Context, layer: u64, filters: &[SmartFilter], rows: &[usize]) -> Option<(Vec<Act>, Vec<usize>)> {
    let heads: Vec<usize> = rows.iter().copied().filter(|r| filters.get(*r).is_some_and(look::is_look)).collect();
    if heads.is_empty() {
        return None;
    }
    let key = format!("hr-look-dup-{}", ctx.cumulative_pass_nr());
    let size = |h: usize| look::children(filters, h).len() + 1;
    // Top down, so the Looks below keep their rows; each copy lands above its own Look.
    let acts = heads.iter().rev().map(|h| (look::DUPLICATE.to_string(), json!({"layer": layer, "index": h, "coalesce": key}))).collect();
    let mut before = 0;
    let copies = heads
        .iter()
        .map(|&h| {
            let at = h + size(h) + before;
            before += size(h);
            at
        })
        .collect();
    Some((acts, copies))
}

/// Ctrl+G while effect rows were the last thing clicked: group the selected effects as a Look.
pub(crate) fn group_key(app: &mut PhotocraftApp, ctx: &egui::Context, doc: &Document, layer: u64) -> bool {
    let Some(sm) = doc.layer(photocraft_doc::LayerId(layer)).and_then(Layer::filter_stack) else { return false };
    let rows = sel::indices(ctx, doc.id, layer, sm.smart_filters.len());
    if rows.is_empty() || !ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::G)) {
        return false;
    }
    group(app, ctx, doc.id, layer, &rows);
    true
}

fn group(app: &mut PhotocraftApp, ctx: &egui::Context, doc: DocId, layer: u64, rows: &[usize]) {
    match app.run(look::GROUP, json!({"layer": layer, "rows": rows})) {
        Ok(v) => {
            if let Some(i) = v.get("index").and_then(serde_json::Value::as_u64) {
                sel::select(ctx, doc, layer, &[i as usize]);
            }
        }
        Err(e) => {
            app.ui.status = e;
            app.ui.status_error = true;
        }
    }
}

/// The Look items of effect row `i`'s right-click menu (`rows`: the selected rows).
pub(crate) fn menu_items(app: &mut PhotocraftApp, ui: &mut egui::Ui, (doc, l, sm): (&Document, &Layer, &SmartObject), i: usize, rows: &[usize], acts: &mut Vec<Act>) {
    let layer = l.id.0;
    let filters = &sm.smart_filters;
    let is_look = filters.get(i).is_some_and(look::is_look);
    let in_look = look::owner(filters, i).is_some();
    ui.separator();
    if is_look {
        if menu_item(ui, tl!("Save to Library…")) {
            super::hr_looks_library::open_save(app, ui.ctx(), l.id, i);
        }
        if menu_item(ui, tl!("Ungroup Look")) {
            acts.push((look::UNGROUP.into(), json!({"layer": layer, "index": i})));
            crate::smart_ui::deselect(ui.ctx(), doc.id);
        }
    } else {
        let any = rows.iter().any(|r| filters.get(*r).is_some());
        if any && menu_item_key(ui, tl!("Group as Look"), "Ctrl+G") {
            ui.close();
            group(app, ui.ctx(), doc.id, layer, rows);
        }
        if in_look && rows.len() == 1 && menu_item(ui, tl!("Remove from Look")) {
            acts.push((look::LEAVE.into(), json!({"layer": layer, "index": i})));
        }
    }
}

fn menu_item(ui: &mut egui::Ui, label: &str) -> bool {
    let clicked = ui.button(label).clicked();
    if clicked {
        ui.close();
    }
    clicked
}

fn menu_item_key(ui: &mut egui::Ui, label: &str, key: &str) -> bool {
    ui.add(egui::Button::new(label).shortcut_text(crate::shortcuts::pretty(key))).clicked()
}
