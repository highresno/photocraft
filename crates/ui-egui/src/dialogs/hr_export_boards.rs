//! fork(artboards): the artboard side of Export As (UPSTREAM.md › Export As exports the artboard
//! you choose): which board the dialog exports, its Artboard menu, All Artboards, and a quick
//! preview of a big board. The dialog itself is upstream's `export_dialog.rs`.
//!
//! Fields: `__board` is the chosen board's layer id, or null for All Artboards; `__activeBoard` is
//! the board that was active when the dialog opened. Without artboards neither is there.

use std::sync::Arc;

use photocraft_doc::{ColorMode, Document, Layer, LayerContent, LayerId};
use photocraft_engine::artboard_cmds::hr_canvas;
use serde_json::{Map, Value, json};

use super::export_dialog::fit_size;
use crate::theme::Tokens;

type Fields = Map<String, Value>;

/// The size Export As opens with (the active artboard's, or the document's without boards) and
/// the board fields that go with it.
pub(super) fn opening(doc: &Document, active: Option<LayerId>) -> ([u32; 2], Fields) {
    let r = hr_canvas::rect(doc, active);
    let mut f = Fields::new();
    if let Some(id) = hr_canvas::board(doc, active) {
        f.insert("__board".into(), json!(id.0));
        f.insert("__activeBoard".into(), json!(id.0));
    }
    ([r.width(), r.height()], f)
}

fn id_at(f: &Fields, key: &str) -> Option<LayerId> {
    f.get(key).and_then(Value::as_u64).map(LayerId)
}

fn is_all(f: &Fields) -> bool {
    f.get("__board").is_some_and(Value::is_null)
}

/// The board the preview and the size fields show: the chosen one; the active one for All Artboards.
pub(super) fn shown(f: &Fields) -> Option<LayerId> {
    id_at(f, if is_all(f) { "__activeBoard" } else { "__board" })
}

/// Whether the dialog exports what Export As exports on its own: the active artboard.
pub(super) fn is_active(f: &Fields) -> bool {
    f.get("__board") == f.get("__activeBoard")
}

/// The boards to write one file each for, with All Artboards chosen; in the document's order.
pub(super) fn all(doc: &Document, f: &Fields) -> Option<Vec<LayerId>> {
    is_all(f).then(|| doc.artboards().into_iter().map(|b| b.0).collect())
}

/// What the dialog exports as a document of its own: the shown board, else `doc` as it is.
pub(super) fn source(doc: Arc<Document>, f: &Fields) -> Arc<Document> {
    let one = shown(f).and_then(|id| match hr_canvas::one_board(&doc, id) {
        std::borrow::Cow::Owned(d) => Some(Arc::new(d)),
        std::borrow::Cow::Borrowed(_) => None,
    });
    one.unwrap_or(doc)
}

/// The settings All Artboards writes with: linked pixel sizes become the percent they are of the
/// shown board, so boards of other shapes keep their proportions.
pub(super) fn batch_settings(f: &Fields) -> Fields {
    let mut f = f.clone();
    let px = |k: &str| f.get(k).and_then(Value::as_f64).filter(|v| *v > 0.0);
    let linked = f.get("lockAspect").and_then(Value::as_bool).unwrap_or(true);
    if linked
        && f.get("sizing").and_then(Value::as_str) == Some("pixels")
        && let (Some(w), Some(w0)) = (px("width"), px("__w"))
    {
        f.insert("scale".into(), json!(w / w0 * 100.0));
        f.insert("sizing".into(), json!("scale"));
    }
    f
}

/// The Artboard menu, for a document with several boards. A choice refits the size fields.
pub(super) fn field(ui: &mut egui::Ui, doc: &Document, f: &mut Fields) {
    let boards = doc.artboards();
    if !f.contains_key("__board") || boards.len() < 2 {
        return;
    }
    let mut chosen = id_at(f, "__board").map(|id| id.0);
    let mut options: Vec<(Option<u64>, &str)> = boards.iter().map(|(id, name, _)| (Some(id.0), AsRef::<str>::as_ref(name))).collect();
    options.push((None, tl!("All Artboards")));
    let t = Tokens::get(ui.ctx());
    let changed = ui
        .horizontal(|ui| {
            ui.label(egui::RichText::new(tl!("Artboard")).color(t.text_dim));
            crate::widgets::dropdown_literal(ui, "export-artboard", tl!("Artboard"), &mut chosen, &options, 130.0)
        })
        .inner;
    if !changed {
        return;
    }
    f.insert("__board".into(), json!(chosen));
    if let Some((_, _, b)) = shown(f).and_then(|id| boards.iter().find(|b| b.0 == id)) {
        let (w, h) = (b.rect.width(), b.rect.height());
        f.insert("__w".into(), json!(w));
        f.insert("__h".into(), json!(h));
        fit_size(f, f64::from(w), f64::from(h));
    }
}

/// Whether the preview of `doc` is flattened small first ([`flattened`]): above the size where
/// thumbnails use a proxy, resizing every layer took so long that the preview seemed empty.
pub(super) fn flattens(doc: &Document) -> bool {
    let r = hr_canvas::area(doc);
    doc.mode == ColorMode::Rgb && u64::from(r.width()) * u64::from(r.height()) > photocraft_compose::PROXY_THUMBNAIL_PIXELS
}

/// `board` as one pixel layer at most `side` pixels on its longer side.
pub(super) fn flattened(board: &Document, side: u32) -> Document {
    let buf = photocraft_compose::thumbnail_buffer(board, side.max(1));
    let size = photocraft_doc::Size::new(buf.rect.width(), buf.rect.height());
    let mut out = Document::new(board.name.clone(), size, board.mode, board.depth);
    out.resolution_dpi = board.resolution_dpi;
    out.icc_profile = board.icc_profile.clone();
    let format = out.pixel_format();
    let px: Vec<f32> = buf.px.iter().flat_map(|p| photocraft_raster::from_rgba(&format, *p)).collect();
    let mut surface = photocraft_raster::Surface::new(format);
    surface.write_region(buf.rect, &px);
    out.layers.push(Layer::new(board.name.clone(), LayerContent::Raster(surface)));
    out
}

/// The active artboard of the active document as Save for Web writes it, for its size fields and
/// previews: a document of its own, cut out again only after an edit or a change of board.
pub(super) fn active_board(app: &crate::PhotocraftApp, ctx: &egui::Context) -> Option<Arc<Document>> {
    let st = app.session.active()?;
    let Some(board) = hr_canvas::board(&st.doc, st.active_layer) else { return Some(st.doc.clone()) };
    let key = (st.doc.id.0, st.revision, board.0);
    let cache = egui::Id::unique("hr-web-board");
    if let Some((k, d)) = ctx.data(|d| d.get_temp::<((u64, u64, u64), Arc<Document>)>(cache))
        && k == key
    {
        return Some(d);
    }
    let one = match hr_canvas::one_board(&st.doc, board) {
        std::borrow::Cow::Owned(d) => Arc::new(d),
        std::borrow::Cow::Borrowed(_) => st.doc.clone(),
    };
    ctx.data_mut(|d| d.insert_temp(cache, (key, one.clone())));
    Some(one)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All Artboards with a typed width: each board is scaled by the same percent, not pressed
    /// into the shown board's pixels.
    #[test]
    fn linked_pixels_become_a_percent_for_all_boards() {
        let f = |lock: bool| {
            let v = json!({"sizing": "pixels", "width": 50.0, "height": 20.0, "__w": 200, "__h": 80, "lockAspect": lock, "scale": 100});
            batch_settings(v.as_object().unwrap())
        };
        assert_eq!((f(true)["sizing"].as_str(), f(true)["scale"].as_f64()), (Some("scale"), Some(25.0)));
        assert_eq!(f(false)["sizing"], "pixels", "unlinked pixels are the size asked for");
    }
}
