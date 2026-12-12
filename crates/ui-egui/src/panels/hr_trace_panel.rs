//! fork(image-trace): Window › Image Trace, a dockable panel like Vector's / Illustrator's (UPSTREAM.md › Image
//! Trace panel). It shows the same fields as Layer › Image Trace… (preset, mode, threshold,
//! colours and the rest, only those the mode uses), then Trace runs `image.trace` on the active
//! layer. Preview… opens the dialog with its live canvas preview, starting from these settings.
//! The settings are remembered like the dialog's, as soon as they change.

use serde_json::{Map, Value};

use crate::PhotocraftApp;
use crate::filter_dialog;

const TRACE: &str = "image.trace";

fn fields_id() -> egui::Id {
    egui::Id::unique("hr-trace-panel-fields")
}

pub(crate) fn trace_panel(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let id = fields_id();
    let mut fields: Map<String, Value> = match ui.ctx().data(|d| d.get_temp::<Map<String, Value>>(id)) {
        Some(f) => f,
        None => match filter_dialog::fields_for(app, TRACE) {
            Some(f) => f,
            None => {
                ui.label(tl!("Image Trace is not available."));
                return;
            }
        },
    };
    ui.add_space(4.0);
    filter_dialog::body(ui, &mut fields);
    ui.add_space(8.0);
    // Trace and Preview… are off when the active layer can't be traced (or a job is running on
    // the document), with the reason on hover, instead of failing in the status bar (2026-12-12
    // review).
    let why = app.session.disabled_reason(TRACE);
    let can = why.is_none();
    let mut run = false;
    let mut preview = false;
    let mut reset = false;
    ui.horizontal(|ui| {
        let hint = |r: egui::Response| match &why {
            Some(w) => r.on_disabled_hover_text(w.as_str()),
            None => r,
        };
        run = hint(ui.add_enabled_ui(can, |ui| crate::widgets::primary_button(ui, tl!("Trace"), 72.0)).inner).clicked();
        preview = hint(ui.add_enabled_ui(can, |ui| crate::widgets::secondary_button(ui, tl!("Preview…"), 0.0)).inner).clicked();
        reset = crate::widgets::secondary_button(ui, tl!("Reset"), 0.0).clicked();
    });
    if reset && let Some(f) = filter_dialog::fields_for(app, TRACE) {
        fields = f;
    }
    // Remembered as soon as they change (once a drag ends), so a restart keeps them (2026-12-06
    // audit; before, only Trace and Preview… saved them).
    let saved_id = id.with("saved");
    let changed = ui.ctx().data(|d| d.get_temp::<Map<String, Value>>(saved_id)).is_none_or(|s| s != fields);
    if run || preview || (changed && !ui.ctx().input(|i| i.pointer.any_down())) {
        filter_dialog::remember(app, TRACE, &fields);
        ui.ctx().data_mut(|d| d.insert_temp(saved_id, fields.clone()));
    }
    if run {
        match app.run(TRACE, filter_dialog::params_of(&fields)) {
            Ok(_) => app.ui.status_error = false,
            Err(e) => {
                app.ui.status = e;
                app.ui.status_error = true;
            }
        }
    }
    if preview {
        // The dialog opens from the remembered settings just stored, with its live preview.
        let _ = filter_dialog::open(app, TRACE);
    }
    ui.ctx().data_mut(|d| d.insert_temp(id, fields));
}
