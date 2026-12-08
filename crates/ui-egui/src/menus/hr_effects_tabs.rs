//! fork: the Effects menu's two tabs, Pixel Effects and Vector Effects (UPSTREAM.md › Effects menu
//! tabs). Every effect layer kind is added from one of them: Pixel Effects lists the filter
//! catalogue (live filters, Lens Flare, the light and retro effects, …), Vector Effects the live
//! vector effects (Symmetry, Offset Path and the rest). The Layers panel's Add Effect menu keeps only
//! the layer styles (Drop Shadow to Pattern Overlay).

use photocraft_engine::cmd::hr_vector_fx::more as more_ids;

use super::items::MenuItem;
use crate::PhotocraftApp;
use crate::theme::Tokens;

/// The menu's tabs, as English keys (shown translated).
const TABS: [&str; 2] = ["Pixel Effects", "Vector Effects"];

/// The tab last shown, kept while the app runs.
fn tab_id() -> egui::Id {
    egui::Id::unique("hr-effects-menu-tab")
}

/// Whether the Vector Effects tab is the one showing.
pub(super) fn vector_tab(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<usize>(tab_id())).unwrap_or(0) == 1
}

/// The tab strip at the top of the Effects menu (the shared pill tabs); a click switches tabs and
/// keeps the menu open.
pub(super) fn tabs(ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let mut selected = ctx.data(|d| d.get_temp::<usize>(tab_id())).unwrap_or(0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for (i, key) in TABS.iter().enumerate() {
            if crate::widgets::pill_tab(ui, key, i == selected).clicked() {
                selected = i;
            }
        }
    });
    ctx.data_mut(|d| d.insert_temp(tab_id(), selected));
    ui.add(egui::Separator::default().spacing(9.0));
}

/// The Vector Effects tab's rows: every live vector effect, enabled when the active layer is or
/// is in a Vector layer. New effects added to the effect tables show up here by themselves.
pub(super) fn vector_items(app: &PhotocraftApp) -> Vec<MenuItem> {
    let on = crate::panels::hr_vector_fx_ui::applies(app, None);
    let first = crate::panels::hr_vector_fx_ui::VECTOR_EFFECTS;
    let more = crate::panels::hr_vector_fx_more_ui::EFFECTS;
    // Groups: Symmetry and Offset Path, Lattice Warp, the shape effects, then the fills (by id, so a new effect
    // joins the shape effects wherever it is listed).
    let fills = [more_ids::HALFTONE, more_ids::LINES, more_ids::SCRIBBLE];
    let warp: Vec<_> = more.iter().filter(|(c, _, _)| *c == more_ids::LATTICE).collect();
    let shape: Vec<_> = more.iter().filter(|(c, _, _)| !fills.contains(c) && *c != more_ids::LATTICE).collect();
    let fill: Vec<_> = more.iter().filter(|(c, _, _)| fills.contains(c)).collect();
    let sep = || MenuItem { id: "---".into(), label: "---".into(), path: vec!["Filter".into()], shortcut: None, enabled: true, checked: None, color: None };
    let row = |&(command, label, _): &(&str, &str, &str)| MenuItem {
        id: command.into(),
        label: label.into(),
        path: vec!["Filter".into()],
        shortcut: None,
        enabled: on,
        checked: None,
        color: None,
    };
    let mut items: Vec<MenuItem> = first.iter().map(row).collect();
    items.push(sep());
    items.extend(warp.into_iter().map(row));
    items.push(sep());
    items.extend(shape.into_iter().map(row));
    items.push(sep());
    items.extend(fill.into_iter().map(row));
    items
}

/// The hint under the vector effects when the active layer isn't a Vector layer.
pub(super) fn vector_hint(app: &PhotocraftApp, ui: &mut egui::Ui) {
    if !crate::panels::hr_vector_fx_ui::applies(app, None) {
        ui.add_space(4.0);
        ui.label(egui::RichText::new(tl!("Vector effects work on Vector layers")).color(Tokens::get(ui.ctx()).text_dim).size(11.5));
    }
}

/// A vector effect picked from the menu: added to the active Vector layer, its settings shown in
/// Properties. False when `id` is not a vector effect.
pub(super) fn run_vector(app: &mut PhotocraftApp, ctx: &egui::Context, id: &str) -> bool {
    let first = crate::panels::hr_vector_fx_ui::VECTOR_EFFECTS;
    let more = crate::panels::hr_vector_fx_more_ui::EFFECTS;
    if !first.iter().chain(more).any(|(c, _, _)| *c == id) {
        return false;
    }
    crate::panels::hr_vector_fx_ui::add(app, ctx, None, id);
    true
}
