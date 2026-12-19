//! fork(live-effects): the Effects menu (UPSTREAM.md › Effects menu tabs, › Effects menu layout): a search field
//! over all tabs, then the tabs Pixel, Vector and Looks. Pixel lists the effects in groups by what
//! they do, alphabetically (`hr_effects_layout`: Adjustments, Blur, … Layer Styles, … then Classic),
//! Vector the live vector effects (Symmetry, Offset Path and the rest). The tab that opens follows
//! the active layer. The Layers panel's Pixel and Vector buttons show one list alone, no tabs
//! ([`effect_list_menu`]). Layer Styles
//! had a tab of its own until 2026-12-19; Magnus moved it back into Pixel as a group.
//!
//! The same menu is the Layers panel's Add Effect menu ([`add_effect_menu`]): one list, one look.

use super::items::MenuItem;
use super::render::render_level_rows;
use super::search::{SearchField, menu_search};
use crate::PhotocraftApp;
use crate::theme::Tokens;

/// The menu's tabs, as English keys (shown translated). The menu is called Effects already.
const TABS: [&str; 3] = ["Pixel", "Vector", "Looks"];
/// The Vector tab's index in [`TABS`].
const VECTOR_TAB: usize = 1;
/// The Looks tab (UPSTREAM.md › Looks): New Look, the library, the saved Looks.
const LOOKS_TAB: usize = 2;

std::thread_local! {
    /// Set while the Effects menu draws: its rows show effect names without a trailing "…"
    /// (Magnus 2026-12-12: no "…" on effect names, on the Pixel tab as on the Vector tab).
    static PLAIN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A menu row's shown name: without the trailing "…" while the Effects menu draws.
pub(super) fn plain_name(label: &str) -> String {
    if PLAIN.with(std::cell::Cell::get) { label.trim_end_matches('…').trim_end_matches("...").trim_end().to_string() } else { label.to_string() }
}

/// The search field's key (its egui id).
pub(super) const SEARCH: &str = "hr-effects-menu-search";

/// The tab showing.
fn tab_id() -> egui::Id {
    egui::Id::unique("hr-effects-menu-tab")
}

/// The tab to show this frame: on a fresh opening the one for the active layer (Vector on a
/// Vector layer, else Pixel); while open, the one last clicked.
fn current_tab(app: &PhotocraftApp, ctx: &egui::Context) -> usize {
    let pass_id = tab_id().with("pass");
    let pass = ctx.cumulative_pass_nr();
    let reopened = ctx.data(|d| d.get_temp::<u64>(pass_id)).is_none_or(|p| p + 1 < pass);
    ctx.data_mut(|d| d.insert_temp(pass_id, pass));
    if reopened {
        if crate::panels::hr_vector_fx_ui::applies(app, None) { VECTOR_TAB } else { 0 }
    } else {
        ctx.data(|d| d.get_temp::<usize>(tab_id())).unwrap_or(0)
    }
}

/// The tab strip (the shared pill tabs); a click switches tabs and keeps the menu open. Returns
/// the tab showing.
fn tabs(app: &PhotocraftApp, ui: &mut egui::Ui) -> usize {
    let ctx = ui.ctx().clone();
    let mut selected = current_tab(app, &ctx);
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
    selected
}

/// The Vector tab's rows: every live vector effect of the one list (`hr_vector_fx_list`), a
/// separator between its groups, enabled when the active layer is or is in a Vector layer. A new
/// row in that list shows up here by itself.
fn vector_items(app: &PhotocraftApp) -> Vec<MenuItem> {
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

/// fork(live-effects): the Looks tab's rows (UPSTREAM.md › Looks): an empty Look, the library, then
/// every saved Look (a click inserts it on the active layer).
fn looks_items(app: &PhotocraftApp) -> Vec<MenuItem> {
    let item = |id: String, label: String, enabled: bool| MenuItem { id, label, path: vec!["Filter".into()], shortcut: None, enabled, checked: None, color: None };
    let can = app.session.is_enabled(photocraft_engine::fx_layer_cmds::hr_look_group::LOOK);
    let mut items = vec![
        item(photocraft_engine::fx_layer_cmds::hr_look_group::LOOK.into(), "New Look".into(), can),
        item(crate::panels::hr_looks_library::ID.into(), "Looks Library".into(), true),
    ];
    let saved = crate::panels::hr_looks_library::saved();
    if !saved.is_empty() {
        items.push(item("---".into(), "---".into(), true));
    }
    items.extend(saved.into_iter().map(|(rel, name)| item(format!("{}{rel}", crate::panels::hr_looks_library::ITEM_PREFIX), name, can)));
    items
}

/// The hint under the vector effects when the active layer isn't a Vector layer.
fn vector_hint(app: &PhotocraftApp, ui: &mut egui::Ui) {
    if !crate::panels::hr_vector_fx_ui::applies(app, None) {
        ui.add_space(4.0);
        ui.label(egui::RichText::new(tl!("Vector effects work on Vector layers")).color(Tokens::get(ui.ctx()).text_dim).size(11.5));
    }
}

/// fork(live-effects): the hint under the Pixel tab (UPSTREAM.md › Adjustments are live
/// effects).
fn alt_hint(ui: &mut egui::Ui) {
    ui.add_space(4.0);
    let key = crate::shortcuts::pretty("Alt");
    ui.label(egui::RichText::new(crate::i18n::fmt(tl!("{key}-click: on a new Adjustment Layer"), &[("key", &key)])).color(Tokens::get(ui.ctx()).text_dim).size(11.5));
}

/// Whether `id` is a row of the Effects menu's Pixel tab.
fn is_effect_row(id: &str) -> bool {
    (id.starts_with("filter.") || id.starts_with("image.adjustments.") || id.starts_with("layer.layerStyle.")) && id != "layer.layerStyle.blendingOptions" && id != "filter.lastFilter"
}

/// fork(live-effects): Alt-click on an effect puts it on a new Adjustment Layer above the active
/// layer, so it changes everything below (UPSTREAM.md › Adjustments are live effects). False when
/// `id` wasn't Alt-clicked (the caller runs it).
pub(super) fn run_on_adjustment_layer(app: &mut PhotocraftApp, ctx: &egui::Context, id: &str) -> bool {
    if !ctx.input(|i| i.modifiers.alt) || !is_effect_row(id) {
        return false;
    }
    let r = app.run(photocraft_engine::fx_layer_cmds::NEW, serde_json::json!({})).and_then(|_| super::invoke(app, ctx, id, serde_json::json!({})).map(|_| ()));
    if let Err(e) = r {
        app.ui.status = e;
        app.ui.status_error = true;
    }
    true
}

/// The Effects menu's content: the search field (over all tabs, focused at once), then the tabs
/// and the showing tab's rows, or the results while a query is typed. `items`: the menu's items
/// (the Filter rows, as `hr_effects_layout` placed them). A click leaves the id in `clicked`; run
/// it with [`run`].
pub(super) fn content(app: &PhotocraftApp, ui: &mut egui::Ui, items: &[&MenuItem], opening: bool, clicked: &mut Option<String>, nav: &mut crate::menu_nav::Nav) {
    content_of(app, ui, items, opening, clicked, nav, None);
}

/// [`content`], or with `only` (a tab's index) that tab's list alone: no tab strip, and the
/// search finds only its rows (the Layers panel's Pixel and Vector buttons, Magnus 2026-12-19).
fn content_of(app: &PhotocraftApp, ui: &mut egui::Ui, items: &[&MenuItem], opening: bool, clicked: &mut Option<String>, nav: &mut crate::menu_nav::Nav, only: Option<usize>) {
    let vector = vector_items(app);
    let items: &[&MenuItem] = if only == Some(VECTOR_TAB) { &[] } else { items };
    let vector = if only.is_some_and(|t| t != VECTOR_TAB) { Vec::new() } else { vector };
    // Search finds both tabs; a vector effect's result reads "Vector › Trim Path".
    let found: Vec<MenuItem> = items
        .iter()
        .map(|i| (*i).clone())
        .chain(vector.iter().filter(|i| i.id != "---").cloned().map(|mut i| {
            i.path.push("Vector".into());
            i
        }))
        .collect();
    let field = SearchField { key: SEARCH, hint: "Search effects", skip_top: true };
    // One level for the keys (↑ ↓ → ← ↩): the results while searching, else the tab's rows.
    PLAIN.with(|p| p.set(true));
    crate::menu_nav::level(ui, 1, nav, |ui, nav| {
        if menu_search(ui, field, &found, opening, clicked, nav) {
            return;
        }
        let tab = match only {
            Some(t) => t,
            None => tabs(app, ui),
        };
        match tab {
            VECTOR_TAB => {
                let rows: Vec<&MenuItem> = vector.iter().collect();
                render_level_rows(ui, &rows, 1, clicked, nav);
                vector_hint(app, ui);
            }
            LOOKS_TAB => {
                let looks = looks_items(app);
                let rows: Vec<&MenuItem> = looks.iter().collect();
                render_level_rows(ui, &rows, 1, clicked, nav);
            }
            _ => {
                render_level_rows(ui, items, 1, clicked, nav);
                alt_hint(ui);
            }
        }
    });
    PLAIN.with(|p| p.set(false));
}

/// Runs an id picked in the Effects menu: a vector effect is added to the active Vector layer
/// (its settings shown in Properties), anything else runs as a menu command. False when `id` is
/// not a vector effect (the caller runs it).
pub(super) fn run_vector(app: &mut PhotocraftApp, ctx: &egui::Context, id: &str) -> bool {
    if crate::panels::hr_looks_library::run_item(app, ctx, id) {
        return true; // fork(live-effects): a saved Look from the Looks tab (UPSTREAM.md › Looks)
    }
    if !crate::panels::hr_vector_fx_list::contains(id) {
        return false;
    }
    crate::panels::hr_vector_fx_ui::add(app, ctx, None, id);
    true
}

/// The Filter rows of the menu, kept between frames while the state they show is unchanged.
#[derive(Clone)]
struct Kept {
    state: u64,
    items: std::sync::Arc<Vec<MenuItem>>,
}

/// The Layers panel's Add Effect menu (the footer's fx button, the "Effects" row's +): the same
/// Effects menu as the menu bar's, for `layer` (selected when the menu opens; the active layer
/// when `None`). Its press menu must close on a click outside only, so the tabs and the search
/// field keep it open; a chosen row closes it.
pub(crate) fn add_effect_menu(app: &mut PhotocraftApp, ui: &mut egui::Ui, popup: egui::Id, layer: Option<photocraft_doc::LayerId>) {
    effect_menu(app, ui, popup, layer, None);
}

/// fork(live-effects): the Layers footer's Pixel (`vector` false) or Vector button's menu: that list alone,
/// for the active layer (UPSTREAM.md › Light effects review).
pub(crate) fn effect_list_menu(app: &mut PhotocraftApp, ui: &mut egui::Ui, popup: egui::Id, vector: bool) {
    effect_menu(app, ui, popup, None, Some(if vector { VECTOR_TAB } else { 0 }));
}

fn effect_menu(app: &mut PhotocraftApp, ui: &mut egui::Ui, popup: egui::Id, layer: Option<photocraft_doc::LayerId>, only: Option<usize>) {
    let ctx = ui.ctx().clone();
    if let Some(layer) = layer
        && app.session.active().is_some_and(|s| s.active_layer != Some(layer))
    {
        let _ = app.run("layer.select", serde_json::json!({"layer": layer.0}));
    }
    let kept_id = egui::Id::unique("hr-add-effect-items");
    let state = crate::native_menu::state_hash(app, None);
    let input = crate::native_menu::had_input(&ctx);
    let kept = ctx.data(|d| d.get_temp::<Kept>(kept_id)).filter(|k| !input && k.state == state);
    let items = kept.map_or_else(
        || std::sync::Arc::new(super::menu_items(app).into_iter().filter(|i| i.path.first().is_some_and(|p| p == "Filter")).collect()),
        |k| k.items,
    );
    ctx.data_mut(|d| d.insert_temp(kept_id, Kept { state, items: items.clone() }));
    let nav_id = egui::Id::unique("hr-add-effect-nav");
    // The keyboard state of this menu, fresh on each opening.
    let pass = ctx.cumulative_pass_nr();
    let mut nav: crate::menu_nav::Nav = ctx.data(|d| d.get_temp::<(u64, crate::menu_nav::Nav)>(nav_id)).filter(|(p, _)| p + 1 >= pass).map(|(_, n)| n).unwrap_or_default();
    let mut clicked = None;
    ui.set_min_width(220.0);
    let rows: Vec<&MenuItem> = items.iter().collect();
    // The menu bar's keys (↑ ↓ → ← ↩, Esc) work here too: this popup is the one "top" menu.
    nav.top = Some(0);
    content_of(app, ui, &rows, false, &mut clicked, &mut nav, only);
    nav.keys(&ctx, &[popup], &mut clicked);
    crate::menu_nav::Nav::mark_open(&ctx);
    ctx.data_mut(|d| d.insert_temp(nav_id, (pass, nav)));
    let Some(id) = clicked else { return };
    if run_vector(app, &ctx, &id) || run_on_adjustment_layer(app, &ctx, &id) {
        return;
    }
    if let Err(e) = super::invoke(app, &ctx, &id, serde_json::json!({})) {
        app.ui.status = e;
        app.ui.status_error = true;
    }
}
