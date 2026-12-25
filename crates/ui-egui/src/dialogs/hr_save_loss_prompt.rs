//! fork(smart-objects-io): before a save writes a file that can't hold everything (an animation in
//! a PSD or TIFF, effects and masks in OpenRaster), a card says what would be missing and offers
//! Imagine's own format instead. Asked once per document and format; a recorded action, a
//! script and automation, which name the path themselves, never ask.
//!
//! An ordinary dialog in the UI state, drawn as a card by `hr_card_prompt`: `ui.dialog.confirm`
//! with `choice` `"imagine"` (the default) or `"anyway"`.

use std::sync::{Mutex, PoisonError};

use photocraft_doc::DocId;
use serde_json::{Map, Value, json};

use crate::PhotocraftApp;
use crate::state::DialogKind;

const MARK: &str = "__hrSaveLoss";

/// Documents and formats answered with Save Anyway: saving again doesn't ask again.
static ANSWERED: Mutex<Vec<(DocId, String)>> = Mutex::new(Vec::new());

pub fn owns(fields: &Map<String, Value>) -> bool {
    fields.contains_key(MARK)
}

fn key(doc: DocId, path: &str) -> (DocId, String) {
    (doc, photocraft_engine::file_cmds::extension(path).unwrap_or_default())
}

/// Opens the card instead of saving the active document to `path` when the file would lose
/// something; `None` saves as usual. `own` is File › Save to the document's own file.
pub(crate) fn intercept(app: &mut PhotocraftApp, path: &str, own: bool, choices: crate::FormatChoices) -> Option<Result<Value, String>> {
    let st = app.session.active()?;
    let doc = st.doc.id;
    let losses = photocraft_engine::file_cmds::losses_at(&st.doc, path);
    if losses.is_empty() || ANSWERED.lock().unwrap_or_else(PoisonError::into_inner).contains(&key(doc, path)) {
        return None;
    }
    let name = crate::file_open::display_name(path);
    let message = crate::i18n::fmt(tl!("{name} can't keep everything in this document"), &[("name", name.as_str())]);
    let sentence = |s: &String| {
        let mut c = s.chars();
        c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
    };
    let detail = losses.iter().map(sentence).collect::<Vec<_>>().join("\n");
    let mut fields = json!({MARK: true, "__label": "Save", "message": message, "detail": detail, "document": doc.0, "path": path, "own": own});
    choices.record(&mut fields);
    let id = app.ui.open_dialog(DialogKind::Command, fields.as_object().cloned().unwrap_or_default());
    Some(Ok(json!({"dialog": id, "confirmationPending": true})))
}

/// The plain window's text (normally the card is drawn).
pub fn body(ui: &mut egui::Ui, fields: &Map<String, Value>) {
    ui.label(fields.get("message").and_then(Value::as_str).unwrap_or_default());
    ui.add_space(6.0);
    ui.label(fields.get("detail").and_then(Value::as_str).unwrap_or_default());
}

/// Saves as an Imagine file (asking for its name), or to the file picked with what it can hold.
pub fn confirm(app: &mut PhotocraftApp, fields: &Map<String, Value>) -> Result<Value, String> {
    let doc = fields.get("document").and_then(Value::as_u64).map(DocId).ok_or(tl!("The document is closed"))?;
    let path = fields.get("path").and_then(Value::as_str).unwrap_or_default().to_string();
    let choices = crate::FormatChoices::from_step(&Value::Object(fields.clone()), "file.save")?;
    if fields.get("choice").and_then(Value::as_str) != Some("anyway") {
        let suggested = std::path::Path::new(&path).with_extension(photocraft_format::EXTENSION).to_string_lossy().into_owned();
        return app.pick_save(&suggested, move |app, path| app.with_document(doc, |app| app.save_to(path, choices)));
    }
    ANSWERED.lock().unwrap_or_else(PoisonError::into_inner).push(key(doc, &path));
    let own = fields.get("own").and_then(Value::as_bool) == Some(true);
    app.with_document(doc, |app| {
        let holds = app.session.active().is_some_and(|st| photocraft_engine::file_cmds::holds_at(&st.doc, &path));
        if own && holds { app.save_in_place(path, choices) } else { app.save_to(path, choices) }
    })
}
