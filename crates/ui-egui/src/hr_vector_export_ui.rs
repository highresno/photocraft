//! fork: File › Export › Export Vector (SVG, Illustrator)… (UPSTREAM.md › Vector export). A
//! window with a preview of the canvas as the file will look (only the layers the formats can
//! hold), the list of layers left out and why, the format, and Export…, which asks where to save
//! and writes the file (`photocraft_io::hr_vector_export`).

use std::sync::{Mutex, PoisonError};

use egui::{Color32, ColorImage, TextureHandle, TextureOptions};
use photocraft_io::hr_vector_export::{self as vx, Excluded};
use serde_json::{Value, json};

use crate::PhotocraftApp;
use crate::theme::Tokens;

pub(crate) const ID: &str = "file.export.hrVector";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Svg,
    Ai,
}

impl Format {
    fn ext(self) -> &'static str {
        match self {
            Format::Svg => "svg",
            Format::Ai => "ai",
        }
    }
}

struct State {
    open: bool,
    format: Format,
    /// Document and revision the preview was made for.
    key: String,
    preview: Option<TextureHandle>,
    excluded: Vec<Excluded>,
    kept: usize,
}

static STATE: Mutex<State> = Mutex::new(State { open: false, format: Format::Svg, key: String::new(), preview: None, excluded: Vec::new(), kept: 0 });

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The menu command: open the window.
pub(crate) fn open(app: &mut PhotocraftApp) -> Result<Value, String> {
    let doc = &app.session.active().ok_or("no document open")?.doc;
    vx::mode_supported(doc).map_err(|e| e.to_string())?;
    let mut st = state();
    st.open = true;
    st.key.clear();
    Ok(json!({ "open": true }))
}

fn count(layers: &[photocraft_doc::Layer]) -> usize {
    layers.iter().map(|l| l.children().map_or(1, count)).sum()
}

fn refresh(app: &PhotocraftApp, ctx: &egui::Context, st: &mut State) {
    let Some(d) = app.session.active() else { return };
    let key = format!("{:?}/{}", d.doc.id, d.revision);
    if st.key == key {
        return;
    }
    let (kept, excluded) = vx::vector_document(&d.doc);
    let img = photocraft_compose::thumbnail(&kept, 640);
    let size = [img.width as usize, img.height as usize];
    if img.pixels.len() == size[0] * size[1] * 4 {
        let color = ColorImage::from_rgba_unmultiplied(size, &img.pixels);
        st.preview = Some(ctx.load_texture("hr-vector-export-preview", color, TextureOptions::LINEAR));
    }
    st.kept = count(&kept.layers);
    st.excluded = excluded;
    st.key = key;
}

fn export(app: &mut PhotocraftApp, format: Format) -> Result<Value, String> {
    let d = app.session.active().ok_or("no document open")?;
    let doc = d.doc.clone();
    let stem = doc.name.rsplit_once('.').map_or(doc.name.as_str(), |(a, _)| a).to_string();
    let suggested = format!("{stem}.{}", format.ext());
    app.pick_export(&suggested, move |app, path| {
        let res = match format {
            Format::Svg => vx::export_svg(&doc),
            Format::Ai => vx::export_ai(&doc, &photocraft_raster::Interrupt::NONE),
        }
        .map_err(|e| e.to_string())?;
        let write = app.services.write.as_mut().ok_or("no writer configured")?;
        write(&path, &res.bytes)?;
        let template = "Exported {path}";
        let what = crate::i18n::fmt(tl!(template), &[("path", &crate::file_open::display_name(&path))]);
        crate::notices::io_warnings(app, &what, &res.warnings);
        app.ui.status = what;
        app.ui.status_error = false;
        Ok(json!({ "path": path, "bytes": res.bytes.len(), "warnings": res.warnings }))
    })
}

/// The window, each frame while it is open.
pub(crate) fn show(app: &mut PhotocraftApp, ctx: &egui::Context) {
    if !state().open {
        return;
    }
    if app.session.active().is_none() {
        state().open = false;
        return;
    }
    let t = Tokens::get(ctx);
    let mut open = true;
    let mut go = None;
    {
        let mut st = state();
        refresh(app, ctx, &mut st);
        egui::Window::new(tl!("Export Vector"))
            .id(egui::Id::unique("hr-vector-export"))
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(460.0);
                ui.label(egui::RichText::new(tl!("Preview: the file holds only the vector layers.")).size(12.0).color(t.text_dim));
                ui.add_space(4.0);
                let box_size = egui::vec2(460.0, 300.0);
                let (rect, _) = ui.allocate_exact_size(box_size, egui::Sense::hover());
                ui.painter().rect_filled(rect, 4.0, t.canvas);
                if let Some(tex) = &st.preview {
                    let s = tex.size_vec2();
                    let k = (box_size.x / s.x).min(box_size.y / s.y).min(1.0).max(0.01);
                    let r = egui::Rect::from_center_size(rect.center(), s * k);
                    crate::widgets::checker(ui.painter(), r, 8.0);
                    ui.painter().image(tex.id(), r, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(tl!("Format"));
                    ui.radio_value(&mut st.format, Format::Svg, "SVG");
                    ui.radio_value(&mut st.format, Format::Ai, tl!("Illustrator (.ai)"));
                });
                ui.add_space(6.0);
                if st.excluded.is_empty() {
                    ui.label(tl!("Every visible layer is included."));
                } else {
                    let template = "Left out ({n} layers, not vectors):";
                    ui.label(crate::i18n::fmt(tl!(template), &[("n", &st.excluded.len().to_string())]));
                    egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| {
                        for e in &st.excluded {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(&e.name).color(t.text));
                                ui.label(egui::RichText::new(tl!(e.reason)).color(t.text_dim));
                            });
                        }
                    });
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let can = st.kept > 0;
                    if ui.add_enabled(can, egui::Button::new(tl!("Export…"))).clicked() {
                        go = Some(st.format);
                    }
                    if ui.button(tl!("Cancel")).clicked() {
                        go = None;
                        st.open = false;
                    }
                    if !can {
                        ui.label(egui::RichText::new(tl!("No visible vector layers to export.")).color(t.text_dim));
                    }
                });
            });
        if !open {
            st.open = false;
        }
    }
    if let Some(format) = go {
        state().open = false;
        if let Err(e) = export(app, format) {
            app.ui.status = e;
            app.ui.status_error = true;
        }
    }
}
