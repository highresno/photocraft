//! fork(guides-fields-text): PDF Options (UPSTREAM.md › PDF Options): what File › Save As, Save a Copy
//! and Artboards to PDF ask for before writing a PDF, with the size the page gets. The document
//! itself stays as it is. The choices and presets are in [`hr_pdf_form`](super::hr_pdf_form).
//!
//! Works like [`jpeg_options_ui`](super::jpeg_options_ui): the save waits in [`Prompt`] while the
//! window is up, Cancel drops it, and scripts skip it with any of `file_cmds::PDF_PAGE_KEYS`.

use photocraft_doc::{Document, LayerId};
use photocraft_engine::artboard_cmds::hr_canvas;
use photocraft_engine::file_cmds::{pdf_profile, record_pdf_page};
use photocraft_io::pdf::hr_ink::PdfProfile;
use photocraft_io::pdf::hr_output::{self, Boards, PdfPage, Sheet};
use photocraft_io::pdf::hr_standard::{self, Standard};

use super::hr_pdf_form::{Choices, Form, Preset, installed_press};
use crate::{ExportSettings, PhotocraftApp, icons, widgets};

const WIDTH: f32 = 360.0;
const FIELD_W: f32 = 84.0;
const ICON_W: f32 = 24.0;
const COMPRESSION: [(Option<u8>, &str); 4] = [(None, "Lossless"), (Some(12), "JPEG, Maximum"), (Some(9), "JPEG, High"), (Some(6), "JPEG, Medium")];
const STANDARDS: [(Option<Standard>, &str); 3] = [(None, "None"), (Some(Standard::X4), "PDF/X-4"), (Some(Standard::X1a), "PDF/X-1a")];
const BOARDS: [(Boards, &str); 3] = [(Boards::Active, "Active Artboard"), (Boards::All, "All, One Page Each"), (Boards::Whole, "All on One Page")];
/// Color Profile entries that are not profiles.
const DOCUMENT: &str = "";
const CHOOSE: &str = "?";

/// A save waiting on the PDF Options answer.
pub struct Prompt {
    /// The document that requested the save, even if tabs change while this is open.
    doc: photocraft_doc::DocId,
    pub path: String,
    choices: Choices,
    /// The name being typed for a new preset.
    naming: Option<String>,
    /// Why a chosen profile file can't be used.
    error: Option<String>,
    /// Save a Copy: the document keeps its path and unsaved changes.
    pub copy: bool,
    /// The step the answered save is recorded as (see `jpeg_options_ui::Prompt::record`).
    pub record: &'static str,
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
    let doc = st.doc.id;
    let choices = Choices::open(app, &st.doc);
    app.hr_pdf_options = Some(Prompt { doc, path, choices, naming: None, error: None, copy, record });
    Ok(())
}

/// File › Export › Artboards to PDF: asks where, then opens the window with every artboard chosen.
pub fn export_artboards(app: &mut PhotocraftApp, suggested: &str) -> Result<serde_json::Value, String> {
    const ID: &str = "file.export.artboardsToPdf";
    app.pick_export(suggested, |app, path| {
        let path = if wants_prompt(&path) { path } else { format!("{path}.pdf") };
        park(app, path.clone(), true, ID)?;
        if let Some(p) = &mut app.hr_pdf_options {
            p.choices.form.boards = Boards::All;
            p.choices.settle();
        }
        Ok(serde_json::json!({"path": path, "warnings": []}))
    })
}

/// The pages of the PDF, the one being worked on first.
fn sheets(doc: &Document, active: Option<LayerId>, page: &PdfPage) -> Result<Vec<Sheet>, String> {
    let err = |e: photocraft_io::IoError| match e {
        photocraft_io::IoError::Unsupported(why) => why.to_string(),
        e => e.to_string(),
    };
    hr_standard::check(page).map_err(err)?;
    let boards = doc.artboards();
    // Without artboards the whole canvas is the page; no layer has id 0's bleed guides then.
    let board = hr_canvas::board(doc, active).unwrap_or(LayerId(0));
    if page.boards == Boards::Whole && !boards.is_empty() {
        return hr_output::whole(doc, page).map(|s| vec![s]).map_err(err);
    }
    let mut out = vec![hr_output::sheet(doc, board, "", hr_canvas::rect(doc, active), page).map_err(err)?];
    if page.boards == Boards::All {
        for (id, name, a) in boards.iter().filter(|b| b.0 != board && !b.2.rect.is_empty()) {
            out.push(hr_output::sheet(doc, *id, name, a.rect, page).map_err(err)?);
        }
    }
    Ok(out)
}

/// "1503 × 323 mm" and "5917 × 1272 px".
fn sizes(s: &Sheet) -> (String, String) {
    // A tenth of a millimetre is as exact as a print is cut.
    let mm = |v: f64| photocraft_engine::prefs::fmt_decimals(v, 1);
    (format!("{} × {} mm", mm(s.mm.0), mm(s.mm.1)), format!("{} × {} px", s.pixels.0, s.pixels.1))
}

/// One row: the label on the left, its control from the shared column to the right edge.
fn row(ui: &mut egui::Ui, label: &str, col: f32, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        widgets::form_label(ui, label, col);
        ui.spacing_mut().item_spacing.x = 6.0;
        add(ui);
    });
}

/// What the window asks the app to do once it is drawn.
enum Act {
    Save(String),
    Delete(String),
    ChooseProfile,
}

fn preset_row(ui: &mut egui::Ui, p: &mut Prompt, col: f32) -> Option<Act> {
    let mut act = None;
    let mut opened = false;
    let c = &mut p.choices;
    let mut options: Vec<(Preset, String)> =
        vec![(Preset::PrintX4, "Print (PDF/X-4)".into()), (Preset::PrintX1a, "Print (PDF/X-1a)".into()), (Preset::Proof, tl!("Proof").into())];
    options.extend(c.saved.iter().map(|s| (Preset::Saved(s.name.clone()), s.name.clone())));
    options.push((Preset::Custom, tl!("Custom").into()));
    row(ui, tl!("Preset"), col, |ui| {
        let refs: Vec<(Preset, &str)> = options.iter().map(|(p, s)| (p.clone(), s.as_str())).collect();
        let mut now = c.preset.clone();
        let w = ui.available_width() - ICON_W - ui.spacing().item_spacing.x;
        if widgets::dropdown_literal(ui, "hr-pdf-preset", tl!("Preset"), &mut now, &refs, w) {
            c.pick(now);
        }
        if let Preset::Saved(name) = &c.preset {
            if icons::button_with_icon_size(ui, "trash", ICON_W, 14.0, false, tl!("Delete Preset")).clicked() {
                act = Some(Act::Delete(name.clone()));
            }
        } else if icons::button_with_icon_size(ui, "plus", ICON_W, 14.0, p.naming.is_some(), tl!("Save Preset")).clicked() {
            p.naming = if p.naming.is_some() { None } else { Some(String::new()) };
            opened = p.naming.is_some();
        }
    });
    if let Some(name) = &mut p.naming {
        row(ui, tl!("Preset Name"), col, |ui| {
            // From the right, so both ends sit on the column's edges.
            let h = ui.spacing().interact_size.y;
            let (save, r) = ui
                .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let save = widgets::compact_button(ui, tl!("Save"), h).clicked();
                    let w = ui.available_width();
                    (save, ui.add(egui::TextEdit::singleline(name).id_salt("hr-pdf-preset-name").desired_width(w).char_limit(60)))
                })
                .inner;
            if opened {
                r.request_focus();
            }
            // Enter here names the preset; it must not reach OK.
            let enter = (r.has_focus() || r.lost_focus()) && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
            if (save || enter) && !name.trim().is_empty() {
                act = Some(Act::Save(name.clone()));
            }
        });
    }
    act
}

fn profile_row(ui: &mut egui::Ui, p: &mut Prompt, col: f32) -> Option<Act> {
    let c = &mut p.choices;
    let print = c.form.standard.is_some();
    // Only what can be used: a press for PDF/X, any RGB or CMYK profile else.
    let mut options: Vec<(String, String)> = Vec::new();
    if !print {
        options.push((DOCUMENT.into(), tl!("Same as Document").into()));
        let srgb = photocraft_cms::Builtin::Srgb;
        options.push((srgb.id().into(), srgb.description().into()));
    } else if c.form.profile.is_none() {
        options.push((DOCUMENT.into(), tl!("None").into()));
    }
    let usable = |i: &photocraft_engine::installed_profiles::InstalledProfile| {
        if print { installed_press(i) } else { i.is_destination() && i.color_space != photocraft_cms::ColorSpace::Gray }
    };
    options.extend(c.installed.iter().filter(|i| usable(i)).map(|i| (i.path.clone(), i.description.clone())));
    let named = |f: &PdfProfile| (f.spec.clone(), if f.name.is_empty() { crate::file_open::display_name(&f.spec) } else { f.name.clone() });
    for f in c.files.iter().chain(c.form.profile.as_ref()) {
        if !options.iter().any(|o| o.0 == f.spec) {
            options.push(named(f));
        }
    }
    options.push((CHOOSE.into(), tl!("Choose Profile…").into()));
    let mut now = c.form.profile.as_ref().map_or(DOCUMENT.to_string(), |f| f.spec.clone());
    let mut act = None;
    row(ui, tl!("Color Profile"), col, |ui| {
        let refs: Vec<(String, &str)> = options.iter().map(|(k, s)| (k.clone(), s.as_str())).collect();
        let w = ui.available_width();
        if !widgets::dropdown_grouped(ui, "hr-pdf-profile", tl!("Color Profile"), &mut now, &refs, w, |k| k == CHOOSE) {
            return;
        }
        p.error = None;
        match now.as_str() {
            CHOOSE => act = Some(Act::ChooseProfile),
            DOCUMENT => c.form.profile = None,
            spec => match c.files.iter().find(|f| f.spec == spec).cloned().map_or_else(|| pdf_profile(spec), Ok) {
                Ok(f) => c.form.profile = Some(f),
                Err(e) => p.error = Some(e.to_string()),
            },
        }
    });
    act
}

fn body(ui: &mut egui::Ui, p: &mut Prompt, doc: &Document, active: Option<LayerId>) -> Option<Act> {
    let labels = [
        tl!("Preset"),
        tl!("Preset Name"),
        tl!("Artboards"),
        tl!("Scale"),
        tl!("PPI"),
        tl!("Bleed"),
        tl!("Standard"),
        tl!("Color Profile"),
        tl!("Compression"),
    ];
    let col = widgets::label_column_width(ui, &labels, 96.0, 150.0);
    let before = p.choices.form.clone();
    let mut act = preset_row(ui, p, col);
    let picked = p.choices.form != before;
    ui.add_space(4.0);
    let f = &mut p.choices.form;
    if doc.artboards().len() > 1 {
        row(ui, tl!("Artboards"), col, |ui| {
            let w = ui.available_width();
            widgets::dropdown(ui, "hr-pdf-artboards", tl!("Artboards"), &mut f.boards, &BOARDS, w);
        });
    }
    row(ui, tl!("Scale"), col, |ui| {
        let names = Form::SCALES.map(|n| format!("1:{n}"));
        let mut options: Vec<(Option<u32>, &str)> = Form::SCALES.iter().zip(&names).map(|(n, s)| (Some(*n), s.as_str())).collect();
        options.push((None, tl!("Custom")));
        let was = f.scale;
        let w = ui.available_width() - if f.scale.is_none() { FIELD_W + ui.spacing().item_spacing.x } else { 0.0 };
        if widgets::dropdown_literal(ui, "hr-pdf-scale", tl!("Scale"), &mut f.scale, &options, w)
            && let (None, Some(n)) = (f.scale, was)
        {
            f.custom = n as f32;
        }
        if was.is_none() && f.scale.is_none() {
            widgets::value_field_named(ui, tl!("Custom Scale"), &mut f.custom, *PdfPage::SCALE.start() as f32..=*PdfPage::SCALE.end() as f32, "", FIELD_W);
        }
    });
    row(ui, tl!("PPI"), col, |ui| {
        let w = ui.available_width();
        widgets::value_field_named(ui, tl!("PPI"), &mut f.ppi, *PdfPage::PPI.start() as f32..=*PdfPage::PPI.end() as f32, "", w);
    });
    // The artboard's own bleed guides, until another bleed is typed.
    let rect = hr_canvas::rect(doc, active);
    let guides = if f.boards == Boards::Whole { 0.0 } else { hr_canvas::board(doc, active).map_or(0.0, |b| hr_output::guide_bleed_mm(doc, b, rect)) };
    let per_px = 25.4 / f64::from(doc.resolution_dpi.max(1.0));
    let mm = f.bleed_mm.unwrap_or(guides);
    row(ui, tl!("Bleed"), col, |ui| {
        let mut px = (mm / per_px) as f32;
        let w = ui.available_width();
        let most = rect.width().min(rect.height()) as f32 / 2.0;
        if widgets::length_field_named(ui, tl!("Bleed"), &mut px, 0.0..=most, w).changed() {
            f.bleed_mm = Some(f64::from(px) * per_px);
        }
    });
    row(ui, "", col, |ui| {
        ui.add_enabled_ui(mm > 0.0, |ui| {
            let mut on = f.bleed && mm > 0.0;
            if widgets::checkbox(ui, &mut on, tl!("Include Bleed")).changed() {
                f.bleed = on;
            }
        });
    });
    ui.add_space(4.0);
    row(ui, tl!("Standard"), col, |ui| {
        let w = ui.available_width();
        let mut now = p.choices.form.standard;
        if widgets::dropdown(ui, "hr-pdf-standard", tl!("Standard"), &mut now, &STANDARDS, w) {
            p.choices.set_standard(now);
        }
    });
    act = profile_row(ui, p, col).or(act);
    row(ui, tl!("Compression"), col, |ui| {
        let w = ui.available_width();
        widgets::dropdown(ui, "hr-pdf-compression", tl!("Compression"), &mut p.choices.form.jpeg, &COMPRESSION, w);
    });
    if p.choices.form != before && !picked {
        p.choices.settle();
    }
    act
}

/// Shows the window for a waiting save; OK writes it.
pub fn show(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let Some(p) = &mut app.hr_pdf_options else { return };
    let Some(st) = app.session.documents().iter().find(|st| st.doc.id == p.doc) else {
        app.hr_pdf_options = None;
        return;
    };
    let (mut ok, mut cancel, mut fits, mut act) = (false, false, false, None);
    let modal = egui::Modal::new(egui::Id::unique("hr-pdf-options")).show(ctx, |ui| {
        ui.set_width(WIDTH);
        ui.label(egui::RichText::new(tl!("PDF Options")).font(crate::theme::semibold(15.0)));
        ui.add_space(4.0);
        widgets::hairline(ui);
        ui.add_space(8.0);
        act = body(ui, p, &st.doc, st.active_layer);
        ui.add_space(8.0);
        widgets::hairline(ui);
        ui.add_space(8.0);
        let sheets = p.error.clone().map_or_else(|| sheets(&st.doc, st.active_layer, &p.choices.form.page()), Err);
        match &sheets {
            Ok(list) => {
                fits = true;
                if let Some(first) = list.first() {
                    let (mm, px) = sizes(first);
                    ui.label(egui::RichText::new(mm).strong());
                    ui.label(px);
                    // Said either way: a page without a trim line looks just like one with it.
                    let mm = |v: f64| photocraft_engine::prefs::fmt_decimals(v, 1);
                    match first.trim_mm {
                        Some((w, h)) => ui.label(crate::i18n::fmt(tl!("Trim: {size} mm"), &[("size", &format!("{} × {}", mm(w), mm(h)))])),
                        None => ui.label(tl!("No Bleed")),
                    };
                }
                if list.len() > 1 {
                    ui.label(crate::i18n::fmt(tl!("{count} pages"), &[("count", &list.len().to_string())]));
                }
            }
            Err(e) => {
                ui.add(egui::Label::new(e).wrap());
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
    if let Some(act) = act {
        answer(app, act);
        return;
    }
    // A focused button takes Enter as its click without consuming the key: Enter on Cancel cancels.
    if ok || (!cancel && fits && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter))) {
        confirm(app, ctx);
    } else if cancel {
        app.hr_pdf_options = None;
        app.ui.status = tl!("Save canceled").into();
        app.ui.status_error = false;
    }
}

fn answer(app: &mut PhotocraftApp, act: Act) {
    match act {
        Act::Save(name) => {
            if let Some(mut p) = app.hr_pdf_options.take() {
                p.choices.save_preset(app, &name);
                p.naming = None;
                app.hr_pdf_options = Some(p);
            }
        }
        Act::Delete(name) => {
            if let Some(mut p) = app.hr_pdf_options.take() {
                p.choices.delete_preset(app, &name);
                app.hr_pdf_options = Some(p);
            }
        }
        Act::ChooseProfile => {
            let asked = app.pick_file_bytes_filtered(&["icc", "icm"], |app, name, bytes| {
                let Some(p) = &mut app.hr_pdf_options else { return Ok(serde_json::Value::Null) };
                match photocraft_cms::Profile::parse(&bytes) {
                    Ok(profile) => {
                        p.error = None;
                        p.choices.add_file(PdfProfile::new(&name, &profile));
                    }
                    Err(e) => p.error = Some(e.to_string()),
                }
                Ok(serde_json::Value::Null)
            });
            if let (Err(e), Some(p)) = (asked, &mut app.hr_pdf_options) {
                p.error = Some(e);
            }
        }
    }
}

/// OK: writes the waiting save as answered, and journals it.
fn confirm(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let Some(p) = app.hr_pdf_options.take() else { return };
    p.choices.remember(app);
    let page = p.choices.form.page();
    let mut step = if p.record == "file.save" { serde_json::json!({}) } else { serde_json::json!({"path": p.path}) };
    record_pdf_page(&page, &mut step);
    let settings = ExportSettings { pdf_page: page, ..app.save_settings() };
    app.write_answered_save(ctx, p.doc, p.path, &settings, p.copy, (p.record, step));
}
