//! fork: Photoshop-style Paste dialog for vector art copied in another app (Vector, Illustrator).
//!
//! When Edit › Paste finds vector art from another app on the clipboard (SVG, or PDF as
//! Illustrator puts it there), a small dialog asks how to paste it with two big buttons: Smart
//! Object or Vector (editable shapes in one Vector layer; Vector to Path makes a path of them).
//! A Smart Object keeps the vector source embedded, renders sharp at any size, and Edit Contents (double-click its thumbnail) opens it in Vector or Illustrator, where each save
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
    /// Every shape as its own object in one Vector layer (`edit.paste {"as":"vector"}`).
    Vector,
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
    let pdf = app.services.clipboard_get_pdf.as_mut().and_then(|get| get().ok().flatten()).filter(|b| b.starts_with(b"%PDF-") && b.len() <= MAX_BYTES);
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
    let mode = if svg.is_none() { Mode::Smart } else { app.smart_svg.paste_mode };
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

/// Where pasted Vector art is centred: on the active layer's artboard, else in the view.
fn vector_center(app: &PhotocraftApp) -> Option<[f64; 2]> {
    let index = app.session.active_index()?;
    let state = app.session.active()?;
    let board = state.active_layer.and_then(|id| state.doc.artboard_of(id)).and_then(|id| state.doc.layer(id)).and_then(|layer| layer.artboard());
    if let Some(board) = board {
        let r = board.rect;
        return Some([(f64::from(r.x0) + f64::from(r.x1)) / 2.0, (f64::from(r.y0) + f64::from(r.y1)) / 2.0]);
    }
    app.ui.views.get(index).map(|view| [f64::from(view.center[0]), f64::from(view.center[1])])
}

/// Paste the pending art the chosen way.
fn apply(app: &mut PhotocraftApp, pending: Pending) -> Result<Value, String> {
    app.smart_svg.paste_mode = pending.mode;
    match (pending.mode, pending.svg.is_some()) {
        (Mode::Smart, _) => place_smart(app, pending.svg, pending.pdf),
        (Mode::Vector, true) => {
            app.clip_read_for_paste = true;
            let mut params = json!({"as": "vector"});
            if let Some(center) = vector_center(app) {
                params["center"] = json!(center);
            }
            app.run("edit.paste", params)
        }
        (Mode::Vector, false) => Err(tl!("Vector needs SVG on the clipboard; paste this as a Smart Object").into()),
    }
}

/// One of the dialog's two big choice buttons: icon, title and a line on what it does.
fn choice(ui: &mut egui::Ui, icon: &str, title: &str, detail: &str, enabled: bool, default: bool) -> egui::Response {
    let t = crate::theme::Tokens::get(ui.ctx());
    let size = egui::vec2(168.0, 132.0);
    let sense = if enabled { egui::Sense::click() } else { egui::Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, format!("{title}. {detail}")));
    let hovered = enabled && (response.hovered() || response.has_focus());
    let (fill, border) = match (hovered, default && enabled) {
        (true, _) => (t.hover, t.accent),
        (false, true) => (t.field, t.accent_border),
        (false, false) => (t.field, t.field_border),
    };
    let painter = ui.painter_at(rect.expand(2.0));
    painter.rect(rect, t.radius_lg, fill, egui::Stroke::new(if hovered { 1.5 } else { 1.0 }, border), egui::StrokeKind::Inside);
    let ink = if enabled { t.text } else { t.text_faint };
    let icon_rect = egui::Rect::from_center_size(egui::pos2(rect.center().x, rect.top() + 36.0), egui::Vec2::splat(30.0));
    crate::icons::paint(ui, icon_rect, icon, 30.0, if enabled { t.icon } else { t.text_faint });
    painter.text(egui::pos2(rect.center().x, rect.top() + 70.0), egui::Align2::CENTER_CENTER, title, crate::theme::semibold(14.0), ink);
    let galley = painter.layout(detail.to_string(), egui::FontId::proportional(11.5), if enabled { t.text_dim } else { t.text_faint }, size.x - 24.0);
    let pos = egui::pos2(rect.center().x - galley.size().x / 2.0, rect.top() + 84.0);
    painter.galley(pos, galley, t.text_dim);
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// Draw the Paste dialog while it is pending: two big buttons, Smart Object and Vector.
pub(crate) fn show(app: &mut PhotocraftApp, ctx: &egui::Context) {
    if app.session.active().is_none() {
        app.smart_svg.paste = None;
    }
    let Some(pending) = app.smart_svg.paste.as_mut() else { return };
    let mut chosen: Option<Mode> = None;
    let mut cancel = false;
    let has_svg = pending.svg.is_some();
    let default = pending.mode;
    let modal = egui::Modal::new(egui::Id::unique("fork-paste-as")).show(ctx, |ui| {
        ui.label(egui::RichText::new(tr("Paste Vector Art")).font(crate::theme::semibold(15.0)));
        ui.add_space(4.0);
        crate::widgets::hairline(ui);
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            if choice(ui, "file", tr("Smart Object"), tr("Stays sharp at any size. Double-click to edit in Vector."), true, default == Mode::Smart).clicked() {
                chosen = Some(Mode::Smart);
            }
            let detail = if has_svg { tr("Editable shapes in one Vector layer.") } else { tr("Needs SVG on the clipboard.") };
            if choice(ui, "vector-shape", tr("Vector"), detail, has_svg, default == Mode::Vector).clicked() {
                chosen = Some(Mode::Vector);
            }
        });
        ui.add_space(12.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            cancel = crate::widgets::secondary_button(ui, tr("Cancel"), 84.0).clicked();
        });
    });
    let owns_keys = modal.is_top_modal || ctx.memory(|memory| memory.top_modal_layer().is_none());
    cancel |= modal.should_close() || (owns_keys && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)));
    // Enter with no button focused takes the highlighted (last used) choice.
    let focused = ctx.memory(|memory| memory.focused().is_some());
    if chosen.is_none() && owns_keys && !focused && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) {
        chosen = Some(if default == Mode::Vector && !has_svg { Mode::Smart } else { default });
    }
    if cancel {
        app.smart_svg.paste = None;
        return;
    }
    if let Some(mode) = chosen
        && let Some(mut pending) = app.smart_svg.paste.take()
    {
        pending.mode = mode;
        if let Err(error) = apply(app, pending) {
            app.ui.status = error;
            app.ui.status_error = true;
        }
    }
}
