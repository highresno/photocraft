//! fork: the Effects menu's two tabs, Pixel Effects and Vector Effects (UPSTREAM.md › Effects menu
//! tabs). Every effect layer kind is added from one of them: Pixel Effects lists the filter
//! catalogue (live filters, Lens Flare, the light and retro effects, …), Vector Effects the live
//! vector effects (Symmetry, Offset Path and the rest). The Layers panel's Add Effect menu keeps only
//! the layer styles (Drop Shadow to Pattern Overlay).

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

/// The Vector Effects tab's rows: every live vector effect of the one list
/// (`hr_vector_fx_list`), a separator between its groups, enabled when the active layer is or is
/// in a Vector layer. A new row in that list shows up here by itself.
pub(super) fn vector_items(app: &PhotocraftApp) -> Vec<MenuItem> {
    let on = crate::panels::hr_vector_fx_ui::applies(app, None);
    let item = |id: &str, label: &str, enabled: bool| MenuItem {
        id: id.into(),
        label: label.into(),
        path: vec!["Filter".into()],
        shortcut: None,
        enabled,
        checked: None,
        color: None,
    };
    let mut items = Vec::new();
    let mut group = None;
    for e in crate::panels::hr_vector_fx_list::VECTOR_EFFECTS {
        if group.is_some_and(|g| g != e.group) {
            items.push(item("---", "---", true));
        }
        group = Some(e.group);
        items.push(item(e.command, crate::panels::hr_vector_fx_list::code_label(e.command), on));
    }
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
    if !crate::panels::hr_vector_fx_list::contains(id) {
        return false;
    }
    crate::panels::hr_vector_fx_ui::add(app, ctx, None, id);
    true
}
