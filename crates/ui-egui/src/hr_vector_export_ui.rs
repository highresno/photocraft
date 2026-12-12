//! fork(smart-objects-io): File › Export › Export Vector (SVG, Illustrator)… (UPSTREAM.md › Vector export). A
//! window with the format, a preview of the file with two toggles (show the part that stays
//! vector, show the part that becomes images), and every layer with Vector / Image / Omit. Export…
//! asks where to save and writes the file (`photocraft_io::hr_vector_export`).

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use egui::{Color32, ColorImage, TextureHandle, TextureOptions};
use photocraft_doc::LayerId;
use photocraft_io::hr_vector_export::{self as vx, Choice, Row};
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
    fn io(self) -> vx::Format {
        match self {
            Format::Svg => vx::Format::Svg,
            Format::Ai => vx::Format::Ai,
        }
    }
}

struct State {
    open: bool,
    format: Format,
    /// Per layer: Vector, Image or Omit (missing: vector when it can be, else image).
    choices: Option<HashMap<LayerId, Choice>>,
    /// Preview shows the vector part / the image part.
    show_vector: bool,
    show_image: bool,
    /// What the preview was made for.
    key: String,
    preview: Option<TextureHandle>,
    rows: Vec<Row>,
}

static STATE: Mutex<State> = Mutex::new(State {
    open: false,
    format: Format::Svg,
    choices: None,
    show_vector: true,
    show_image: true,
    key: String::new(),
    preview: None,
    rows: Vec::new(),
});

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The menu command: open the window.
pub(crate) fn open(app: &mut PhotocraftApp) -> Result<Value, String> {
    let doc = &app.session.active().ok_or("no document open")?.doc;
    vx::mode_supported(doc).map_err(|e| e.to_string())?;
    let mut st = state();
    st.open = true;
    st.choices = Some(HashMap::new());
    st.show_vector = true;
    st.show_image = true;
    st.key.clear();
    Ok(json!({ "open": true }))
}

/// The document with its vector Smart Objects unpacked into vectors (engine
/// `hr_smart_unpack`), remembered per document revision.
fn unpacked(doc: &photocraft_doc::Document, revision: u64) -> std::sync::Arc<photocraft_doc::Document> {
    static CACHE: Mutex<Option<(String, std::sync::Arc<photocraft_doc::Document>)>> = Mutex::new(None);
    if !photocraft_engine::hr_smart_unpack::has_smart_objects(doc) {
        return std::sync::Arc::new(doc.clone());
    }
    let key = format!("{:?}/{revision}", doc.id);
    let mut cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((k, d)) = cache.as_ref()
        && *k == key
    {
        return d.clone();
    }
    let d = std::sync::Arc::new(photocraft_engine::hr_smart_unpack::unpack(doc));
    *cache = Some((key, d.clone()));
    d
}

fn refresh(app: &PhotocraftApp, ctx: &egui::Context, st: &mut State) {
    let Some(d) = app.session.active() else { return };
    let choices = st.choices.clone().unwrap_or_default();
    let mut list: Vec<_> = choices.iter().map(|(k, v)| (k.0, *v as u8)).collect();
    list.sort_unstable();
    let key = format!("{:?}/{}/{}/{}/{}/{:?}", d.doc.id, d.revision, st.format.ext(), st.show_vector, st.show_image, list);
    if st.key == key {
        return;
    }
    let doc = unpacked(&d.doc, d.revision); // fork(smart-objects-io): vector Smart Objects export as vectors
    st.rows = vx::rows(&doc, st.format.io(), &choices);
    let shown = vx::preview(&doc, st.format.io(), &choices, st.show_vector, st.show_image);
    let img = photocraft_compose::thumbnail(&shown, 640);
    let size = [img.width as usize, img.height as usize];
    if img.pixels.len() == size[0] * size[1] * 4 {
        let color = ColorImage::from_rgba_unmultiplied(size, &img.pixels);
        st.preview = Some(ctx.load_texture("hr-vector-export-preview", color, TextureOptions::LINEAR));
    }
    st.key = key;
}

fn export(app: &mut PhotocraftApp, format: Format, choices: HashMap<LayerId, Choice>) -> Result<Value, String> {
    let d = app.session.active().ok_or("no document open")?;
    let doc = (*unpacked(&d.doc, d.revision)).clone();
    let stem = doc.name.rsplit_once('.').map_or(doc.name.as_str(), |(a, _)| a).to_string();
    let suggested = format!("{stem}.{}", format.ext());
    app.pick_export(&suggested, move |app, path| {
        let res = match format {
            Format::Svg => vx::export_svg_with(&doc, &choices),
            Format::Ai => vx::export_ai_with(&doc, &choices, &photocraft_raster::Interrupt::NONE),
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

/// One layer's row: name, then Vector / Image / Omit (Vector greyed when it can't be one), and
/// why it isn't the vector it was asked to be.
fn row(ui: &mut egui::Ui, t: &Tokens, r: &Row, choices: &mut HashMap<LayerId, Choice>) {
    ui.horizontal(|ui| {
        let (dot, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
        let color = match r.effective {
            Choice::Vector => t.accent,
            Choice::Image => t.warning,
            Choice::Omit => t.text_dim,
        };
        ui.painter().circle_filled(dot.center(), 3.5, color);
        ui.add_sized([180.0, 18.0], egui::Label::new(egui::RichText::new(&r.name).color(t.text)).truncate());
        let current = choices.get(&r.id).copied().unwrap_or(if r.not_vector.is_none() { Choice::Vector } else { Choice::Image });
        let mut pick = current;
        let vec = ui.add_enabled(r.not_vector.is_none(), egui::Button::selectable(pick == Choice::Vector, tl!("Vector")));
        if vec.clicked() {
            pick = Choice::Vector;
        }
        if let Some(why) = r.not_vector {
            vec.on_disabled_hover_text(tl!(why));
        }
        if ui.add(egui::Button::selectable(pick == Choice::Image, tl!("Image"))).clicked() {
            pick = Choice::Image;
        }
        if ui.add(egui::Button::selectable(pick == Choice::Omit, tl!("Omit"))).clicked() {
            pick = Choice::Omit;
        }
        if pick != current {
            choices.insert(r.id, pick);
        }
    });
    let note = match (r.forced, r.not_vector) {
        (Some(f), _) => Some(f),
        (None, Some(n)) if r.effective == Choice::Image => Some(n),
        _ => None,
    };
    if let Some(n) = note {
        ui.label(egui::RichText::new(format!("      {}", tl!(n))).size(11.0).color(t.text_dim));
    }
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
                ui.set_width(520.0);
                ui.horizontal(|ui| {
                    ui.label(tl!("Format"));
                    ui.radio_value(&mut st.format, Format::Svg, "SVG");
                    ui.radio_value(&mut st.format, Format::Ai, tl!("Illustrator (.ai)"));
                });
                ui.add_space(6.0);
                let box_size = egui::vec2(520.0, 300.0);
                let (rect, _) = ui.allocate_exact_size(box_size, egui::Sense::hover());
                ui.painter().rect_filled(rect, 4.0, t.canvas);
                if let Some(tex) = &st.preview {
                    let s = tex.size_vec2();
                    let k = (box_size.x / s.x).min(box_size.y / s.y).clamp(0.01, 1.0);
                    let r = egui::Rect::from_center_size(rect.center(), s * k);
                    crate::widgets::checker(ui.painter(), r, 8.0);
                    ui.painter().image(tex.id(), r, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                }
                ui.add_space(4.0);
                // Two toggles: see the part that stays vector and the part that becomes images.
                ui.horizontal(|ui| {
                    ui.label(tl!("Show"));
                    let v = st.show_vector;
                    if ui.add(egui::Button::selectable(v, tl!("Vector"))).on_hover_text(tl!("Show what stays vector")).clicked() {
                        st.show_vector = !v;
                    }
                    let i = st.show_image;
                    if ui.add(egui::Button::selectable(i, tl!("Images"))).on_hover_text(tl!("Show what becomes images")).clicked() {
                        st.show_image = !i;
                    }
                    let vectors = st.rows.iter().filter(|r| r.effective == Choice::Vector).count();
                    let images = st.rows.iter().filter(|r| r.effective == Choice::Image).count();
                    let template = "{v} vector, {i} as images";
                    ui.label(
                        egui::RichText::new(crate::i18n::fmt(tl!(template), &[("v", &vectors.to_string()), ("i", &images.to_string())])).color(t.text_dim),
                    );
                });
                ui.add_space(6.0);
                ui.label(tl!("Layers"));
                let rows = st.rows.clone();
                let mut choices = st.choices.clone().unwrap_or_default();
                egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                    for r in &rows {
                        row(ui, &t, r, &mut choices);
                    }
                });
                st.choices = Some(choices);
                ui.add_space(8.0);
                // OK-style footer like every other dialog: the main button on the right.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let can = st.rows.iter().any(|r| r.effective != Choice::Omit);
                    if ui.add_enabled_ui(can, |ui| crate::widgets::primary_button(ui, tl!("Export…"), 84.0)).inner.clicked() {
                        go = Some((st.format, st.choices.clone().unwrap_or_default()));
                    }
                    if crate::widgets::secondary_button(ui, tl!("Cancel"), 84.0).clicked() {
                        st.open = false;
                    }
                });
            });
        if !open {
            st.open = false;
        }
    }
    if let Some((format, choices)) = go {
        state().open = false;
        if let Err(e) = export(app, format, choices) {
            app.ui.status = e;
            app.ui.status_error = true;
        }
    }
}
