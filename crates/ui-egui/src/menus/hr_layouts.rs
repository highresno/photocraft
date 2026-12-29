//! fork(panels): switching between layouts and what the layout tabs do (UPSTREAM.md › Layout tabs).
//! A layout whose panels have moved since it was saved keeps them as they were left when another
//! layout is picked (`Panels::hr_layout_live`), as in Magnus's Create app; Save changes writes them
//! into the layout, Revert to saved drops them. The tabs are `panels/hr_layout_tabs.rs`, the saved
//! layouts and their commands `workspace_ui.rs`.

use serde_json::json;

use super::workspace_ui::{self as ws, HR_DEFAULT_KEY, HR_DEFAULT_NAME};
use crate::PhotocraftApp;

/// Is `key` the built-in Default layout (or an upstream preset, which reads as Default)?
pub(crate) fn is_default(app: &PhotocraftApp, key: &str) -> bool {
    !app.session.prefs().workspaces.contains_key(key)
}

/// A layout's name on its tab.
pub(crate) fn name(key: &str) -> &str {
    if key == HR_DEFAULT_KEY { HR_DEFAULT_NAME } else { key }
}

/// The current layout's key.
pub(crate) fn current(app: &PhotocraftApp) -> String {
    if is_default(app, &app.ui.workspace) { HR_DEFAULT_KEY.into() } else { app.ui.workspace.clone() }
}

/// Every layout in tab order: as the tabs were dragged, then those not placed yet by name.
pub(crate) fn order(app: &PhotocraftApp) -> Vec<String> {
    let saved = &app.session.prefs().workspaces;
    let mut out: Vec<String> = Vec::with_capacity(saved.len() + 1);
    for key in &app.ui.panels.hr_layout_order {
        if (key == HR_DEFAULT_KEY || saved.contains_key(key)) && !out.contains(key) {
            out.push(key.clone());
        }
    }
    if !out.iter().any(|k| k == HR_DEFAULT_KEY) {
        out.insert(0, HR_DEFAULT_KEY.into());
    }
    for key in saved.keys() {
        if !out.contains(key) {
            out.push(key.clone());
        }
    }
    out
}

/// Whether the panels have moved, opened or closed since the current layout was saved (or since
/// Default was set).
pub(crate) fn edited(app: &PhotocraftApp) -> bool {
    let now = app.ui.docking.as_ref().map(|w| &w.layout);
    let saved = app.session.prefs().workspaces.get(&app.ui.workspace);
    match (now, saved.and_then(crate::panel_docking::load).map(|(w, _)| w.layout)) {
        (Some(now), Some(then)) => *now != then,
        (None, None) => {
            // Never rearranged: which of the dock's panels are open is all there is.
            let p = &app.ui.panels;
            let open = [
                ("navigator", p.navigator, false),
                ("color", p.color, true),
                ("layers", p.layers, true),
                ("history", p.history, false),
                ("properties", p.properties, true),
            ];
            open.iter().any(|(key, now, default)| {
                let then = saved.and_then(|s| s.get("panels")?.get(*key)?.as_bool()).unwrap_or(*default);
                *now != then
            })
        }
        _ => true,
    }
}

/// Go to layout `key`, keeping the panels of the one being left if they have moved since it was
/// saved. The current one stays as it is.
pub(crate) fn switch(app: &mut PhotocraftApp, key: &str) {
    if app.ui.workspace == key {
        return;
    }
    let from = current(app);
    if from == key {
        // From an upstream preset, which reads as Default, to Default itself: the preset's panels
        // are not changes to Default.
        app.ui.panels.hr_layout_live.remove(&from);
    } else if edited(app) {
        let left = ws::panels_value(app);
        app.ui.panels.hr_layout_live.insert(from, left);
    } else {
        app.ui.panels.hr_layout_live.remove(&from);
    }
    app.ui.workspace = key.into();
    let Some(mut live) = app.ui.panels.hr_layout_live.remove(key) else {
        crate::menus::apply_workspace(app);
        return;
    };
    // The shortcuts, menus and toolbar a layout was saved with still come with it.
    if let Some(saved) = app.session.prefs().workspaces.get(key) {
        for part in ["shortcuts", "menus", "toolbar"] {
            if let Some(v) = saved.get(part) {
                live[part] = v.clone();
            }
        }
    }
    ws::apply_value(app, &live);
}

/// Revert to saved, or Default back to how it came.
pub(crate) fn revert(app: &mut PhotocraftApp) {
    let key = current(app);
    app.ui.panels.hr_layout_live.remove(&key);
    crate::menus::apply_workspace(app);
}

/// Save changes to the current saved layout.
pub(crate) fn save(app: &mut PhotocraftApp) -> Result<(), String> {
    let key = current(app);
    ws::hr_update_layout(app, &key).map(|_| ())
}

/// Save the panels as a new layout named after the current one ("Painting copy") and go to it.
/// Returns its key, for the tab to ask for a name.
pub(crate) fn save_copy(app: &mut PhotocraftApp) -> Result<String, String> {
    let base = format!("{} {}", name(&current(app)), tl!("copy"));
    let taken = &app.session.prefs().workspaces;
    let key = (1..=taken.len() + 1).map(|n| if n == 1 { base.clone() } else { format!("{base} {n}") }).find(|k| !taken.contains_key(k)).unwrap_or(base);
    ws::new_workspace(app, &json!({"name": key}))?;
    Ok(key)
}

/// Rename layout `key` (Default keeps its name).
pub(crate) fn rename(app: &mut PhotocraftApp, key: &str, to: &str) -> Result<(), String> {
    ws::hr_rename(app, &json!({"name": key, "newName": to})).map(|_| ())
}

/// Ask before deleting layout `key`: it can't be brought back.
pub(crate) fn ask_delete(app: &mut PhotocraftApp, key: &str) -> Result<(), String> {
    ws::open(app, "deleteWorkspace", json!({"name": key})).map(|_| ())
}

/// Put the tabs in `keys` (some or all of them) in that order, among the places they have now.
pub(crate) fn reorder(app: &mut PhotocraftApp, keys: &[String]) {
    let mut next = keys.iter();
    let new: Vec<String> = order(app).into_iter().map(|k| if keys.contains(&k) { next.next().cloned().unwrap_or(k) } else { k }).collect();
    app.ui.panels.hr_layout_order = new;
}

// What the saved layouts' own commands tell this (`workspace_ui.rs`), wherever they are run from.

/// The panels were saved as `to` while layout `from` was the current one.
pub(super) fn saved(app: &mut PhotocraftApp, from: &str, to: &str) {
    app.ui.panels.hr_layout_live.remove(to);
    if app.ui.panels.hr_layout_order.iter().any(|k| k == to) {
        return;
    }
    let mut keys = order(app);
    keys.retain(|k| k != to);
    let at = keys.iter().position(|k| k == from).map_or(keys.len(), |i| i + 1);
    keys.insert(at, to.into());
    app.ui.panels.hr_layout_order = keys;
}

pub(super) fn renamed(app: &mut PhotocraftApp, from: &str, to: &str) {
    let p = &mut app.ui.panels;
    if let Some(live) = p.hr_layout_live.remove(from) {
        p.hr_layout_live.insert(to.into(), live);
    }
    for key in p.hr_layout_order.iter_mut().filter(|k| *k == from) {
        *key = to.into();
    }
}

pub(super) fn forget(app: &mut PhotocraftApp, key: &str) {
    app.ui.panels.hr_layout_live.remove(key);
    app.ui.panels.hr_layout_order.retain(|k| k != key);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> PhotocraftApp {
        PhotocraftApp::new(photocraft_engine::Session::new(), crate::Services::default())
    }

    #[test]
    fn tabs_keep_their_order_through_new_rename_and_delete() {
        let mut app = app();
        assert_eq!(order(&app), [HR_DEFAULT_KEY]);
        for name in ["Zoom", "Alpha"] {
            ws::new_workspace(&mut app, &json!({"name": name})).unwrap();
        }
        assert_eq!(order(&app), [HR_DEFAULT_KEY, "Zoom", "Alpha"], "a new tab stands after the current one");
        reorder(&mut app, &["Alpha".into(), HR_DEFAULT_KEY.into()]);
        assert_eq!(order(&app), ["Alpha", "Zoom", HR_DEFAULT_KEY], "Zoom was hidden and keeps its place");
        rename(&mut app, "Alpha", "Beta").unwrap();
        assert_eq!(order(&app), ["Beta", "Zoom", HR_DEFAULT_KEY]);
        let copy = save_copy(&mut app).unwrap();
        assert_eq!(copy, "Beta copy");
        assert_eq!(save_copy(&mut app).unwrap(), "Beta copy copy");
        ws::menu(&mut app, "window.workspace.deleteWorkspace", &json!({"name": "Zoom"})).unwrap().unwrap();
        assert!(!order(&app).contains(&"Zoom".to_string()));
    }

    #[test]
    fn a_layouts_unsaved_panels_wait_for_it_until_it_is_reverted() {
        let mut app = app();
        ws::new_workspace(&mut app, &json!({"name": "Mine"})).unwrap();
        let ctx = egui::Context::default();
        crate::menus::invoke(&mut app, &ctx, "window.panel.history", json!({})).unwrap();
        assert!(app.ui.panels.history);
        assert!(edited(&app));
        switch(&mut app, HR_DEFAULT_KEY);
        assert!(!app.ui.panels.history);
        switch(&mut app, "Mine");
        assert!(app.ui.panels.history, "kept as it was left");
        revert(&mut app);
        assert!(!app.ui.panels.history, "and back to how it was saved");
        assert!(app.ui.panels.hr_layout_live.is_empty());
    }
}
