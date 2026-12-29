//! fork(guides-fields-text): PDF Options (UPSTREAM.md › PDF Options): the scale, PPI and bleed File ›
//! Save As and Save a Copy ask for before writing a PDF, with the size the page gets. The document
//! itself stays as it is.
//!
//! Works like [`jpeg_options_ui`](super::jpeg_options_ui): the save waits in [`Prompt`] while the
//! window is up, Cancel drops it, and scripts skip it with `pdfScale`, `pdfPpi` or `pdfBleed`.

use photocraft_doc::{Document, LayerId};
use photocraft_engine::artboard_cmds::hr_canvas;
use photocraft_engine::file_cmds::record_pdf_page;
use photocraft_io::pdf::hr_output::{self, PdfPage, Sheet};

use crate::{ExportSettings, PhotocraftApp, widgets};

const SCALES: [(Option<u32>, &str); 6] =
    [(Some(1), "1:1"), (Some(2), "1:2"), (Some(5), "1:5"), (Some(10), "1:10"), (Some(20), "1:20"), (None, "Custom")];
const CAPTION_W: f32 = 52.0;
const DROPDOWN_W: f32 = 96.0;
const FIELD_W: f32 = 72.0;

/// A save waiting on the PDF Options answer.
pub struct Prompt {
    /// The document that requested the save, even if tabs change while this is open.
    doc: photocraft_doc::DocId,
    pub path: String,
    /// One of the listed scales, or `None` for `custom`.
    preset: Option<u32>,
    custom: f32,
    ppi: f32,
    bleed: bool,
    /// Save a Copy: the document keeps its path and unsaved changes.
    pub copy: bool,
    /// The step the answered save is recorded as (see `jpeg_options_ui::Prompt::record`).
    pub record: &'static str,
}

impl Prompt {
    fn page(&self) -> PdfPage {
        PdfPage { scale: self.preset.map_or(f64::from(self.custom), f64::from), ppi: Some(f64::from(self.ppi)), bleed: self.bleed }
    }
}

/// `true` when `path` names a PDF.
pub fn wants_prompt(path: &str) -> bool {
    photocraft_engine::file_cmds::extension(path).as_deref() == Some("pdf")
}

/// Parks the save behind the window. One already waiting is never replaced.
pub fn park(app: &mut PhotocraftApp, path: String, copy: bool, record: &'static str) -> Result<(), String> {
    if app.save_options_open() {
        return Err(crate::SAVE_OPTIONS_OPEN.into());
    }
    let st = app.session.active().ok_or("no document")?;
    let (doc, ppi) = (st.doc.id, st.doc.resolution_dpi.max(1.0));
    app.hr_pdf_options = Some(Prompt { doc, path, preset: Some(1), custom: 1.0, ppi, bleed: true, copy, record });
    Ok(())
}

/// The artboard a PDF of `doc` shows, and its page.
fn page_of(doc: &Document, active: Option<LayerId>, page: PdfPage) -> (bool, Result<Sheet, String>) {
    // Without artboards the whole canvas is the page; no layer has id 0's bleed guides then.
    let board = hr_canvas::board(doc, active).unwrap_or(LayerId(0));
    let sheet = hr_output::sheet(doc, board, "", hr_canvas::rect(doc, active), page).map_err(|e| e.to_string());
    (hr_output::has_bleed(doc, board), sheet)
}

/// "1503 × 323 mm" and "5917 × 1272 px".
fn sizes(s: &Sheet) -> (String, String) {
    // A tenth of a millimetre is as exact as a print is cut.
    let mm = |v: f64| photocraft_engine::prefs::fmt_decimals(v, 1);
    (format!("{} × {} mm", mm(s.mm.0), mm(s.mm.1)), format!("{} × {} px", s.pixels.0, s.pixels.1))
}

fn row(ui: &mut egui::Ui, caption: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.add_sized([CAPTION_W, ui.spacing().interact_size.y], egui::Label::new(caption).halign(egui::Align::Min));
        add(ui);
    });
}

/// Shows the window for a waiting save; OK writes it.
pub fn show(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let Some(p) = &mut app.hr_pdf_options else { return };
    let Some(st) = app.session.documents().iter().find(|st| st.doc.id == p.doc) else {
        app.hr_pdf_options = None;
        return;
    };
    let (mut ok, mut cancel, mut fits) = (false, false, false);
    let modal = egui::Modal::new(egui::Id::unique("hr-pdf-options")).show(ctx, |ui| {
        ui.set_max_width(320.0);
        ui.label(egui::RichText::new(tl!("PDF Options")).font(crate::theme::semibold(15.0)));
        ui.add_space(4.0);
        widgets::hairline(ui);
        ui.add_space(8.0);
        row(ui, tl!("Scale"), |ui| {
            let before = p.preset;
            widgets::dropdown(ui, "hr-pdf-scale", tl!("Scale"), &mut p.preset, &SCALES, DROPDOWN_W);
            if p.preset.is_none() {
                if let Some(n) = before {
                    p.custom = n as f32;
                }
                ui.label("1 :");
                widgets::value_field_named(ui, tl!("Custom Scale"), &mut p.custom, *PdfPage::SCALE.start() as f32..=*PdfPage::SCALE.end() as f32, "", FIELD_W);
            }
        });
        row(ui, tl!("PPI"), |ui| {
            widgets::value_field_named(ui, tl!("PPI"), &mut p.ppi, *PdfPage::PPI.start() as f32..=*PdfPage::PPI.end() as f32, "", FIELD_W);
        });
        let (has_bleed, sheet) = page_of(&st.doc, st.active_layer, p.page());
        ui.add_enabled_ui(has_bleed, |ui| {
            let mut on = p.bleed && has_bleed;
            if widgets::checkbox(ui, &mut on, tl!("Include Bleed")).changed() {
                p.bleed = on;
            }
        });
        ui.add_space(8.0);
        widgets::hairline(ui);
        ui.add_space(8.0);
        match &sheet {
            Ok(s) => {
                fits = true;
                let (mm, px) = sizes(s);
                ui.label(egui::RichText::new(mm).strong());
                ui.label(px);
            }
            Err(e) => {
                ui.label(e);
            }
        }
        ui.add_space(12.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            ui.add_enabled_ui(fits, |ui| ok = widgets::primary_button(ui, tl!("OK"), 84.0).clicked());
            cancel = widgets::secondary_button(ui, tl!("Cancel"), 84.0).clicked();
        });
    });
    cancel |= modal.should_close();
    // A focused button takes Enter as its click without consuming the key: Enter on Cancel cancels.
    if ok || (!cancel && fits && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter))) {
        confirm(app, ctx);
    } else if cancel {
        app.hr_pdf_options = None;
        app.ui.status = tl!("Save canceled").into();
        app.ui.status_error = false;
    }
}

/// OK: writes the waiting save as answered, and journals it.
fn confirm(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let Some(p) = app.hr_pdf_options.take() else { return };
    let page = p.page();
    let settings = ExportSettings { pdf_page: page, ..app.save_settings() };
    let mut step = if p.record == "file.save" { serde_json::json!({}) } else { serde_json::json!({"path": p.path}) };
    record_pdf_page(page, &mut step);
    app.write_answered_save(ctx, p.doc, p.path, &settings, p.copy, (p.record, step));
}
