//! fork: Photoshop-style Paste dialog for vector art copied in another app (Vector, Illustrator).
//!
//! When Edit › Paste finds vector art from another app on the clipboard (SVG, or PDF as
//! Illustrator puts it there), a small dialog asks how to paste it: Smart Object, Pixels, Path or
//! Shape Layer. A Smart Object keeps the vector source embedded, renders sharp at any size, and
//! Edit Contents (double-click its thumbnail) opens it in Vector or Illustrator, where each save
//! updates the layer (`smart_svg_ui`). `edit.paste {"as":"smartObject"}` does the same for
//! automation, without the dialog.

use std::sync::Arc;

use serde_json::{Value, json};

use crate::PhotocraftApp;

/// Largest clipboard vector source taken (the same limit as external SVG editing).
const MAX_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Mode {
    #[default]
    Smart,
    Pixels,
    Path,
    Shape,
}

/// The vector art waiting for the dialog's answer.
pub(crate) struct Pending {
    svg: Option<Arc<Vec<u8>>>,
    pdf: Option<Arc<Vec<u8>>>,
    mode: Mode,
}

fn tr(source: &str) -> &str {
    crate::i18n::tr_ctx(crate::i18n::current(), "smartSvg", source)
}

/// The SVG and PDF on the OS clipboard right now (read errors count as none).
fn clipboard_vectors(app: &mut PhotocraftApp) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
    let svg = app.services.clipboard_get_svg.as_mut().and_then(|get| get().ok().flatten()).filter(|b| !b.is_empty() && b.len() <= MAX_BYTES);
    let pdf = app
        .services
        .clipboard_get_pdf
        .as_mut()
        .and_then(|get| get().ok().flatten())
        .filter(|b| b.starts_with(b"%PDF-") && b.len() <= MAX_BYTES);
    (svg, pdf)
}

/// Called by the interactive Edit › Paste after the OS clipboard was read: when it holds vector
/// art from another app (and no newer copy made in Photo), open the Paste dialog and return its
/// answer to the menu (`None`: paste as usual).
pub(crate) fn offer(app: &mut PhotocraftApp) -> Option<Value> {
    if app.automation_input || app.session.active().is_none() || app.ui.text_edit.is_some() {
        return None;
    }
    // A copy made in Photo after the vector art was copied elsewhere is the newer one.
    if !app.clip_external && app.session.clipboard.is_some() {
        return None;
    }
    let (svg, pdf) = clipboard_vectors(app);
    if svg.is_none() && pdf.is_none() {
        return None;
    }
    let mode = if svg.is_none() && matches!(app.smart_svg.paste_mode, Mode::Path | Mode::Shape) { Mode::Smart } else { app.smart_svg.paste_mode };
    app.smart_svg.paste = Some(Pending { svg: svg.map(Arc::new), pdf: pdf.map(Arc::new), mode });
    Some(json!({"dialog": "pasteAs"}))
}

/// `edit.paste {"as":"smartObject"}`: place the clipboard's vector art as an embedded smart object.
pub(crate) fn intercept(app: &mut PhotocraftApp, id: &str, params: &Value) -> Option<Result<Value, String>> {
    if id != "edit.paste" || params.get("as").and_then(Value::as_str) != Some("smartObject") {
        return None;
    }
    let (svg, pdf) = clipboard_vectors(app);
    Some(place_smart(app, svg.map(Arc::new), pdf.map(Arc::new)))
}

fn place_smart(app: &mut PhotocraftApp, svg: Option<Arc<Vec<u8>>>, pdf: Option<Arc<Vec<u8>>>) -> Result<Value, String> {
    let (name, bytes) = match (svg, pdf) {
        (Some(svg), _) => ("Vector Smart Object.svg", svg),
        (None, Some(pdf)) => ("Vector Smart Object.pdf", pdf),
        (None, None) => return Err(tl!("The clipboard holds no vector art to paste as a Smart Object").into()),
    };
    app.place_bytes_with(name, bytes.as_ref().clone(), None, &json!({"smartObject": true, "frame": false}))
}

/// Paste the pending art the chosen way.
fn apply(app: &mut PhotocraftApp, pending: Pending) -> Result<Value, String> {
    app.smart_svg.paste_mode = pending.mode;
    match (pending.mode, pending.svg.is_some()) {
        (Mode::Smart, _) => place_smart(app, pending.svg, pending.pdf),
        (mode, true) => {
            let mode = match mode {
                Mode::Pixels => "pixels",
                Mode::Path => "path",
                _ => "shape",
            };
            app.clip_read_for_paste = true;
            app.run("edit.paste", json!({"as": mode}))
        }
        // Only PDF (Illustrator): pixels are the PDF placed as a plain layer.
        (Mode::Pixels, false) => match pending.pdf {
            Some(pdf) => app.place_bytes_with("Vector Smart Object.pdf", pdf.as_ref().clone(), None, &json!({"smartObject": false, "frame": false})),
            None => Err(tl!("The clipboard holds no vector art").into()),
        },
        (_, false) => Err(tl!("Path and Shape Layer need SVG on the clipboard").into()),
    }
}

/// Draw the Paste dialog while it is pending.
pub(crate) fn show(app: &mut PhotocraftApp, ctx: &egui::Context) {
    if app.session.active().is_none() {
        app.smart_svg.paste = None;
    }
    let Some(pending) = app.smart_svg.paste.as_mut() else { return };
    let mut ok = false;
    let mut cancel = false;
    let has_svg = pending.svg.is_some();
    let modal = egui::Modal::new(egui::Id::unique("fork-paste-as")).show(ctx, |ui| {
        ui.set_min_width(260.0);
        ui.label(egui::RichText::new(tr("Paste")).font(crate::theme::semibold(15.0)));
        ui.add_space(4.0);
        crate::widgets::hairline(ui);
        ui.add_space(8.0);
        ui.label(tr("Paste As:"));
        ui.add_space(2.0);
        for (mode, label, available) in
            [(Mode::Smart, "Smart Object", true), (Mode::Pixels, "Pixels", true), (Mode::Path, "Path", has_svg), (Mode::Shape, "Shape Layer", has_svg)]
        {
            let response = ui.add_enabled_ui(available, |ui| ui.radio_value(&mut pending.mode, mode, tr(label))).inner;
            if response.double_clicked() {
                ok = true;
            }
        }
        ui.add_space(12.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ok |= crate::widgets::primary_button(ui, "OK", 84.0).clicked();
            cancel = crate::widgets::secondary_button(ui, "Cancel", 84.0).clicked();
        });
    });
    let owns_keys = modal.is_top_modal || ctx.memory(|memory| memory.top_modal_layer().is_none());
    cancel |= modal.should_close() || (owns_keys && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)));
    ok |= owns_keys && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
    if cancel {
        app.smart_svg.paste = None;
        return;
    }
    if ok && let Some(pending) = app.smart_svg.paste.take() {
        match apply(app, pending) {
            Ok(_) => {}
            Err(error) => {
                app.ui.status = error;
                app.ui.status_error = true;
            }
        }
    }
}
