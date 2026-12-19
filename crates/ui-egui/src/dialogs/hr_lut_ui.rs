//! fork(live-effects): Color Lookup's settings without the old-school fields (Magnus,
//! 2026-12-19; UPSTREAM.md › Adjustments cleanup). The form shows the LUT menu (built-in looks
//! and the LUT folder's files), a Load LUT… button that opens the file picker, Interpolation
//! and Dither. Upstream's text fields for a file path, inline LUT data, its encoding, file name
//! and format stay in the command (agents and old files use them) but leave the form.
//!
//! Load LUT… asks the form's host to browse (`dialogs::BROWSE_FIELD` = `file`): the settings
//! window fills its fields (`dialogs::browse_field`), Properties writes the effect
//! (`panels/hr_fx_props.rs`, [`load_into_effect`]).

use serde_json::{Map, Value, json};

use crate::PhotocraftApp;
use crate::theme::Tokens;

pub(crate) const COLOR_LOOKUP: &str = "image.adjustments.colorLookup";

/// The LUT file types the file picker offers (what the engine reads).
pub(crate) const EXTENSIONS: &[&str] = &["cube", "3dl", "look"];

/// The Color Lookup keys the form leaves out.
pub(crate) fn hidden(cmd: &str, key: &str) -> bool {
    cmd == COLOR_LOOKUP && matches!(key, "file" | "data" | "dataEncoding" | "fileName" | "lutFormat")
}

/// The Load LUT… row under the LUT menu: the button, and the name of a loaded file.
pub(crate) fn load_row(ui: &mut egui::Ui, f: &mut Map<String, Value>) {
    let t = Tokens::get(ui.ctx());
    ui.horizontal(|ui| {
        if crate::widgets::secondary_button(ui, tl!("Load LUT…"), 0.0).clicked() {
            f.insert(crate::dialogs::BROWSE_FIELD.into(), json!("file"));
        }
        let file = f.get("file").and_then(Value::as_str).unwrap_or_default();
        if let Some(name) = std::path::Path::new(file).file_name().map(|n| n.to_string_lossy().into_owned()).filter(|n| !n.is_empty()) {
            ui.label(egui::RichText::new(name).color(t.text_dim)).on_hover_text(file);
        }
    });
}

/// The file picker for Load LUT…, starting in the LUT folder (Preferences › File Handling) when
/// one is set. `then` gets the chosen path.
pub(crate) fn ask(app: &mut PhotocraftApp, then: impl FnOnce(&mut PhotocraftApp, String) -> Result<Value, String> + 'static) -> Result<Value, String> {
    let folder = app.session.prefs().file_handling.lut_folder.clone();
    let initial_dir = if folder.is_empty() { crate::file_dialog::last_used_dir(&app.ui.recent_files) } else { Some(folder) };
    let extensions = Some(EXTENSIONS.iter().map(|e| (*e).to_string()).collect());
    let request = crate::file_dialog::FileDialogRequest::Open { multiple: false, initial_dir, extensions };
    app.ask_file(request, move |app, answer| match answer {
        crate::file_dialog::FileDialogAnswer::Paths(mut paths) if !paths.is_empty() => then(app, paths.remove(0)),
        _ => Err(crate::file_dialog::CANCELLED.into()),
    })
}

/// The settings a loaded file gives: the file, with no built-in look over it.
pub(crate) fn loaded(path: &str) -> Value {
    json!({"file": path, "lut": "none"})
}

/// Properties' Load LUT…: pick a file and write it to live effect `index` of `layer`.
pub(crate) fn load_into_effect(app: &mut PhotocraftApp, layer: u64, index: usize) {
    let r = ask(app, move |app, path| app.run("layer.smartFilter.setParams", json!({"layer": layer, "index": index, "params": loaded(&path)})));
    if let Err(e) = r
        && e != crate::file_dialog::CANCELLED
    {
        app.ui.status = e;
        app.ui.status_error = true;
    }
}
