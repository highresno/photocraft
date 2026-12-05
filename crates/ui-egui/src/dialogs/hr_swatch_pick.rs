//! fork: the Swatch Picker tool's dialog (UPSTREAM.md › Swatch Picker tool). Each click with the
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
/// The folder menu's "New Folder…" entry (no real folder has an empty name).
const NEW: &str = "";

pub fn owns(fields: &Map<String, Value>) -> bool {
    fields.contains_key(MARK)
}

fn hex(rgb: [f32; 3]) -> String {
    let q = |v: f32| if v.is_finite() { (v.clamp(0.0, 1.0) * 255.0).round() as u8 } else { 0 };
    format!("#{:02x}{:02x}{:02x}", q(rgb[0]), q(rgb[1]), q(rgb[2]))
}

/// A Swatch Picker click: open the dialog for the sampled colour (`None`: off the image or over
/// transparency, nothing to pick).
pub fn open(app: &mut PhotocraftApp, rgb: Option<[f32; 3]>) {
    if app.ui.dialogs.iter().any(|d| owns(&d.fields)) {
        return;
    }
    let Some(rgb) = rgb else {
        app.ui.status = tl!("Click on a colour in the image to add it as a swatch").into();
        app.ui.status_error = false;
        return;
    };
    let color = hex(rgb);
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
    let t = Tokens::get(ui.ctx());
    ui.spacing_mut().item_spacing.y = 8.0;
    let color = f.get("color").and_then(Value::as_str).unwrap_or("#000000").to_string();
    ui.horizontal(|ui| {
        label(ui, tl!("Color:"));
        let (r, _) = ui.allocate_exact_size(egui::vec2(40.0, 22.0), egui::Sense::hover());
        let c = egui::Color32::from_hex(&color).unwrap_or(egui::Color32::BLACK);
        ui.painter().rect_filled(r, t.radius_sm, c);
        ui.painter().rect_stroke(r, t.radius_sm, egui::Stroke::new(1.0, t.field_border), egui::StrokeKind::Inside);
        ui.label(egui::RichText::new(color.to_uppercase()).size(12.0).color(t.text_dim));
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

/// OK: add the swatch and remember its folder for the next click.
pub fn confirm(app: &mut PhotocraftApp, f: &Map<String, Value>) -> Result<Value, String> {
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
