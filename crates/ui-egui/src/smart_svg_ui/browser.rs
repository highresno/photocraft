//! Browser builds retain internal Edit Contents without desktop editor sessions.

use serde_json::Value;

use crate::PhotocraftApp;

/// No external editor sessions exist in the browser.
#[derive(Default)]
pub(crate) struct State {}

impl State {
    /// The editor-choice dialog is never shown in the browser.
    pub(crate) fn modal_open(&self) -> bool {
        false
    }
}

/// Leave every command to normal dispatch, so Edit Contents uses the internal editor.
pub(crate) fn intercept(_app: &mut PhotocraftApp, _id: &str, _params: &Value) -> Option<Result<Value, String>> {
    None
}

/// No sessions to poll.
pub(crate) fn poll(_app: &mut PhotocraftApp, _ctx: &egui::Context) {}

/// No dialog to draw.
pub(crate) fn show(_app: &mut PhotocraftApp, _ctx: &egui::Context) {}

/// fork(smart-objects-io): no external vector apps in the browser: Edit › Paste pastes as usual there.
pub(crate) fn offer_paste_as(_app: &mut PhotocraftApp) -> Option<Result<Value, String>> {
    None
}

/// fork(smart-objects-io): Edit › Paste Special › Paste as Smart Object (desktop only).
pub(crate) const PASTE_AS_SMART_OBJECT: &str = "edit.pasteSpecial.hrPasteAsSmartObject";

/// fork(smart-objects-io): no clipboard vector art in the browser.
pub(crate) fn paste_as_smart_object(_app: &mut PhotocraftApp) -> Result<Value, String> {
    Err("Paste as Smart Object needs the desktop app".into())
}
