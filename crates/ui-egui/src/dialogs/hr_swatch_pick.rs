//! fork(colour): the Swatch Picker tool's dialog (UPSTREAM.md › Swatch Picker tool). Each click with the
//! tool samples the colour as the Eyedropper does (its Sample Size and Sample settings) and asks
//! for the swatch's name (the hex value to start with) and its Swatches folder. The folder last
//! used is chosen again, so ↩ alone adds the next colour to the same set; "New Folder…" names a
//! new one. OK runs `swatches.add`, which creates the folder when it is missing.
//!
//! An ordinary command dialog: `ui.inspect` shows it, `ui.dialog.set` changes `name`, `folder`
//! (`""` for a new folder) and `newFolder`, `ui.dialog.confirm` adds the swatch.

use serde_json::{Map, Value, json};

use crate::PhotocraftApp;
use crate::theme::Tokens;

const MARK: &str = "__hrSwatchPick";
/// Edit Swatch (the Swatches panel's Edit… and double-click): same fields plus `swatch`, the
/// swatch being edited.
const EDIT: &str = "__hrSwatchEdit";
/// Delete Folder (the Swatches panel's folder menu): `folder`, the folder to delete. Drawn as a
/// card by `hr_card_prompt`; OK runs `swatches.deleteGroup`.
const DELETE_FOLDER: &str = "__hrSwatchDeleteFolder";
/// The folder menu's "New Folder…" entry (no real folder has an empty name).
const NEW: &str = "";

pub fn owns(fields: &Map<String, Value>) -> bool {
    fields.contains_key(MARK) || fields.contains_key(EDIT) || owns_delete_folder(fields)
}

/// The Delete Folder question (a card in `hr_card_prompt`).
pub fn owns_delete_folder(fields: &Map<String, Value>) -> bool {
    fields.contains_key(DELETE_FOLDER)
}

/// Asks before deleting the Swatches folder `folder` and its colours (swatches have no undo).
pub fn open_delete_folder(app: &mut PhotocraftApp, folder: &str) {
    if app.ui.dialogs.iter().any(|d| owns(&d.fields)) {
        return;
    }
    let count = app.session.presets.swatches.iter().find(|g| g.name == folder).map_or(0, |g| g.items.len());
    let message = crate::i18n::fmt(tl!("Delete the folder “{name}”?"), &[("name", folder)]);
    let detail = crate::i18n::fmt(
        &crate::i18n::trn(
            crate::i18n::current(),
            count as u64,
            "Its {n} color is deleted too. This can't be undone.",
            "Its {n} colors are deleted too. This can't be undone.",
        ),
        &[("n", &count.to_string())],
    );
    let fields = json!({
        DELETE_FOLDER: true,
        "__command": "swatches.deleteGroup",
        "__label": "Delete Folder",
        "folder": folder,
        "message": message,
        "detail": detail,
    });
    app.ui.open_dialog(crate::state::DialogKind::Command, fields.as_object().cloned().unwrap_or_default());
}

/// Edit Swatch for the swatch called `name`: its colour (the Color Picker on a click), name and
/// folder.
pub fn open_edit(app: &mut PhotocraftApp, name: &str) {
    if app.ui.dialogs.iter().any(|d| owns(&d.fields)) {
        return;
    }
    // Names are unique per folder only: the open folder's swatch first.
    let open = app.ui.presets_ui.hr_swatch_open.clone();
    let has = |g: &&photocraft_engine::presets::Group<photocraft_engine::presets::swatches::Swatch>| g.items.iter().any(|s| s.name == name);
    let Some(group) = app.session.presets.swatches.iter().filter(has).find(|g| g.name == open).or_else(|| app.session.presets.swatches.iter().find(has)) else {
        return;
    };
    let Some(sw) = group.items.iter().find(|s| s.name == name) else { return };
    let conv = photocraft_engine::presets::swatches::SwatchConv::new(&app.session);
    let color = crate::color_picker_ui::hex(conv.rgb(&sw.color));
    let fields = json!({
        EDIT: true,
        "__command": "swatches.edit",
        "__label": "Edit Swatch",
        "swatch": name,
        "color": color,
        // The colour it opened with: an unchanged colour is not sent back, so a CMYK swatch
        // keeps its inks when only its name or folder changes.
        "__origColor": color,
        "name": name,
        "folder": group.name,
        // The folder it is in (names are unique per folder only).
        "__group": group.name,
        "newFolder": "Swatches",
    });
    app.ui.open_dialog(crate::state::DialogKind::Command, fields.as_object().cloned().unwrap_or_default());
}

/// `"#rrggbb"` from a typed hex value (with or without `#`, 6 digits).
fn parse_hex(s: &str) -> Option<String> {
    let h = s.trim().trim_start_matches('#');
    (h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit())).then(|| format!("#{}", h.to_ascii_lowercase()))
}

/// A Swatch Picker click: open the dialog for the sampled colour (`None`: off the image or over
/// transparency, nothing to pick).
pub fn open(app: &mut PhotocraftApp, rgb: Option<[f32; 3]>) {
    if app.ui.dialogs.iter().any(|d| owns(&d.fields)) {
        return;
    }
    let Some(rgb) = rgb else {
        app.ui.status = tl!("Click on a color in the image to add it as a swatch").into();
        app.ui.status_error = false;
        return;
    };
    let color = crate::color_picker_ui::hex(rgb);
    let groups = &app.session.presets.swatches;
    // The folder open in the Swatches panel first (the client being worked on), else the last one used.
    let open = &app.ui.presets_ui.hr_swatch_open;
    let last = if groups.iter().any(|g| &g.name == open) { open } else { &app.ui.tool_options.hr_swatch_folder };
    let folder = if groups.iter().any(|g| &g.name == last) { last.clone() } else { groups.first().map_or_else(String::new, |g| g.name.clone()) };
    let new_folder = if folder.is_empty() && !last.is_empty() { last.clone() } else { "Swatches".to_string() };
    let fields = json!({
        MARK: true,
        "__command": "swatches.add",
        "__label": "New Swatch",
        "color": color,
        "name": color.to_uppercase(),
        "folder": folder,
        "newFolder": new_folder,
    });
    app.ui.open_dialog(crate::state::DialogKind::Command, fields.as_object().cloned().unwrap_or_default());
}

fn label(ui: &mut egui::Ui, text: &str) {
    let t = Tokens::get(ui.ctx());
    let (r, _) = ui.allocate_exact_size(egui::vec2(64.0, 22.0), egui::Sense::hover());
    ui.painter().text(egui::pos2(r.right() - 6.0, r.center().y), egui::Align2::RIGHT_CENTER, text, egui::FontId::proportional(12.0), t.text_dim);
}

fn text_field(ui: &mut egui::Ui, f: &mut Map<String, Value>, key: &str, focus_flag: &str) {
    let mut text = f.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(200.0));
    if r.changed() {
        f.insert(key.into(), json!(text));
    }
    crate::field_tab::register(ui.ctx(), r.id);
    if !f.contains_key(focus_flag) {
        f.insert(focus_flag.into(), json!(true));
        crate::field_tab::focus(ui.ctx(), r.id);
    }
    if r.gained_focus() {
        crate::field_tab::select_all(ui.ctx(), r.id, &text);
    }
}

pub fn body(app: &PhotocraftApp, ui: &mut egui::Ui, f: &mut Map<String, Value>) {
    if owns_delete_folder(f) {
        // Normally drawn as a card (`hr_card_prompt`); this is the plain window's text.
        ui.label(f.get("message").and_then(Value::as_str).unwrap_or_default());
        ui.label(f.get("detail").and_then(Value::as_str).unwrap_or_default());
        return;
    }
    let t = Tokens::get(ui.ctx());
    ui.spacing_mut().item_spacing.y = 8.0;
    let color = f.get("color").and_then(Value::as_str).unwrap_or("#000000").to_string();
    ui.horizontal(|ui| {
        label(ui, tl!("Color:"));
        // A click opens the Color Picker on this colour; OK there writes it back to `color`.
        let (r, resp) = ui.allocate_exact_size(egui::vec2(40.0, 22.0), egui::Sense::click());
        let c = egui::Color32::from_hex(&color).unwrap_or(egui::Color32::BLACK);
        ui.painter().rect_filled(r, t.radius_sm, c);
        let edge = if resp.hovered() { t.accent } else { t.field_border };
        ui.painter().rect_stroke(r, t.radius_sm, egui::Stroke::new(1.0, edge), egui::StrokeKind::Inside);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tl!("Choose color")));
        if resp.on_hover_text(tl!("Choose color")).clicked() {
            crate::color_picker_ui::request(f, &crate::color_picker_ui::title_for("Swatch"));
        }
        // The hex as text: a valid value replaces the colour; the picker's choice shows here.
        let mut text = f.get("hex").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| color.to_uppercase());
        let te = ui.add(egui::TextEdit::singleline(&mut text).desired_width(76.0).font(crate::theme::mono(12.0)));
        crate::field_tab::register(ui.ctx(), te.id);
        if te.changed() {
            if let Some(h) = parse_hex(&text) {
                f.insert("color".into(), json!(h));
            }
        } else if !te.has_focus() && parse_hex(&text).as_deref() != Some(color.as_str()) {
            text = color.to_uppercase();
        }
        f.insert("hex".into(), json!(text));
    });
    ui.horizontal(|ui| {
        label(ui, tl!("Name:"));
        text_field(ui, f, "name", "__focusedName");
    });
    let mut folder = f.get("folder").and_then(Value::as_str).unwrap_or(NEW).to_string();
    let names: Vec<String> = app.session.presets.swatches.iter().map(|g| g.name.clone()).collect();
    let new_label = tl!("New Folder…").to_string();
    let mut options: Vec<(String, &str)> = names.iter().map(|n| (n.clone(), n.as_str())).collect();
    options.push((NEW.to_string(), new_label.as_str()));
    ui.horizontal(|ui| {
        label(ui, tl!("Folder:"));
        if crate::widgets::dropdown_grouped(ui, "hr-swatch-folder", tl!("Folder"), &mut folder, &options, 200.0, |v| v.is_empty()) {
            f.insert("folder".into(), json!(folder));
            // A new folder's name field takes the focus when it appears.
            f.remove("__focusedFolder");
        }
    });
    if folder.is_empty() {
        ui.horizontal(|ui| {
            label(ui, tl!("New:"));
            text_field(ui, f, "newFolder", "__focusedFolder");
        });
    }
}

/// OK: add the swatch (or save the edited one) and remember its folder for the next click.
pub fn confirm(app: &mut PhotocraftApp, f: &Map<String, Value>) -> Result<Value, String> {
    if f.contains_key(EDIT) {
        return confirm_edit(app, f);
    }
    if owns_delete_folder(f) {
        let folder = f.get("folder").and_then(Value::as_str).unwrap_or_default().to_string();
        let r = app.run("swatches.deleteGroup", json!({"group": folder}))?;
        if app.ui.presets_ui.hr_swatch_open == folder {
            app.ui.presets_ui.hr_swatch_open.clear();
        }
        return Ok(r);
    }
    let s = |k: &str| f.get(k).and_then(Value::as_str).map(str::trim).unwrap_or_default().to_string();
    let color = s("color");
    let name = Some(s("name")).filter(|n| !n.is_empty()).unwrap_or_else(|| color.to_uppercase());
    let folder = s("folder");
    let group = if folder.is_empty() { Some(s("newFolder")).filter(|n| !n.is_empty()).unwrap_or_else(|| "Swatches".into()) } else { folder };
    let r = app.run("swatches.add", json!({"color": color, "name": name, "group": group}))?;
    let added = r["name"].as_str().unwrap_or_default().to_string();
    let group = r["group"].as_str().unwrap_or_default().to_string();
    app.ui.tool_options.hr_swatch_folder = group.clone();
    // The Swatches panel shows the folder the swatch went to when it has one open.
    if !app.ui.presets_ui.hr_swatch_open.is_empty() {
        app.ui.presets_ui.hr_swatch_open = group.clone();
    }
    app.ui.presets_ui.selected.insert(crate::panels::swatches_ui::PANEL.into(), added.clone());
    app.ui.status_error = false;
    let template = "Added swatch {name} to {folder}";
    app.ui.status = crate::i18n::fmt(tl!(template), &[("name", &added), ("folder", &group)]);
    Ok(r)
}

/// Edit Swatch's OK: colour and name in place (`swatches.edit`), then the folder (`swatches.move`,
/// creating a new folder first when asked).
fn confirm_edit(app: &mut PhotocraftApp, f: &Map<String, Value>) -> Result<Value, String> {
    let s = |k: &str| f.get(k).and_then(Value::as_str).map(str::trim).unwrap_or_default().to_string();
    let swatch = s("swatch");
    let color = parse_hex(&s("color")).ok_or_else(|| tl!("Type a color as six hex digits, like #3366FF").to_string())?;
    let name = Some(s("name")).filter(|n| !n.is_empty()).unwrap_or_else(|| swatch.clone());
    let from = s("__group");
    let mut params = json!({"swatch": swatch, "name": name});
    if !from.is_empty() {
        params["group"] = json!(from);
    }
    if Some(color.as_str()) != f.get("__origColor").and_then(Value::as_str) {
        params["color"] = json!(color);
    }
    let r = app.run("swatches.edit", params)?;
    let name = r["name"].as_str().unwrap_or_default().to_string();
    let folder = s("folder");
    let to = if folder.is_empty() {
        let wanted = Some(s("newFolder")).filter(|n| !n.is_empty()).unwrap_or_else(|| "Swatches".into());
        let made = app.run("swatches.newGroup", json!({"name": wanted}))?;
        made["group"].as_str().unwrap_or_default().to_string()
    } else {
        folder
    };
    let current = if from.is_empty() {
        app.session.presets.swatches.iter().find(|g| g.items.iter().any(|x| x.name == name)).map(|g| g.name.clone())
    } else {
        Some(from.clone())
    };
    let mut name = name;
    if let Some(cur) = current.as_deref().filter(|c| *c != to.as_str() && !to.is_empty()) {
        let moved = app.run("swatches.move", json!({"swatch": name, "group": cur, "to": to}))?;
        // A name taken in the new folder gets a number there.
        if let Some(n) = moved["name"].as_str() {
            name = n.to_string();
        }
        if !app.ui.presets_ui.hr_swatch_open.is_empty() {
            app.ui.presets_ui.hr_swatch_open = to;
        }
    }
    app.ui.presets_ui.selected.insert(crate::panels::swatches_ui::PANEL.into(), name);
    Ok(r)
}
