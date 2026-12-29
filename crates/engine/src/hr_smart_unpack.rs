//! fork(smart-objects-io): File › Export › Export Vector unpacks Smart Objects whose contents are vectors (an SVG,
//! an Illustrator/PDF file with its SVG preview, or a nested Photo/PSD document of shapes) into
//! real vector layers, placed with the Smart Object's transform, so they export as vectors with
//! the rest. The same Smart Object placed several times (in several artboards) unpacks at each
//! placement. Only for export: the document itself is not changed. (UPSTREAM.md › Smart Objects
//! unpack on vector export)

use photocraft_doc::{Document, Layer, LayerContent, SmartObject};
use photocraft_geom::Affine;

/// How deep Smart Objects nested in Smart Objects are unpacked.
const MAX_DEPTH: usize = 4;
/// Pixel budget of an SVG source's layer caches while it is read.
const SVG_BUDGET: u64 = 24_000_000;

/// `doc` with every vector Smart Object replaced by a group of its contents (keeping the Smart
/// Object's id, so per-layer export choices still apply). Unchanged when there is none.
pub(crate) fn unpack(doc: &Document) -> Document {
    let mut out = doc.clone();
    let snapshot = doc.clone();
    let mut changed = false;
    unpack_layers(&snapshot, &mut out.layers, 0, &mut changed);
    if changed {
        crate::canvas_geom::refresh(&mut out, crate::canvas_geom::Refresh::Shapes);
    }
    out
}

/// `doc` the way a vector file (SVG, Illustrator) gets it, by Export Vector and by a plain save
/// alike: the active artboard, vector Smart Objects unpacked and type as its outlines, so all of
/// them stay sharp. What still isn't a vector goes in as pictures (`photocraft_io::hr_vector_export`).
pub fn for_vector_file(doc: &Document) -> Document {
    let mut out = crate::artboard_cmds::hr_model::flat_view(doc).into_owned();
    if has_smart_objects(&out) {
        out = unpack(&out);
    }
    crate::type_extra_cmds::outline_all_text(&mut out);
    out
}

/// Is there anything [`unpack`] would change? Cheap: no source is read.
fn has_smart_objects(doc: &Document) -> bool {
    doc.walk().into_iter().any(|(_, _, l)| matches!(l.content, LayerContent::Smart(_)))
}

fn unpack_layers(doc: &Document, layers: &mut [Layer], depth: usize, changed: &mut bool) {
    for l in layers.iter_mut() {
        match &mut l.content {
            LayerContent::Group(g) => unpack_layers(doc, &mut g.children, depth, changed),
            LayerContent::Smart(sm) if l.visible => {
                if let Some(children) = contents(doc, sm, depth) {
                    let mut g = Layer::group(l.name.clone(), children);
                    g.id = l.id;
                    g.visible = l.visible;
                    g.opacity = l.opacity;
                    g.fill_opacity = 1.0;
                    g.blend = l.blend;
                    g.clipped = l.clipped;
                    g.mask = l.mask.clone();
                    g.vector_mask = l.vector_mask.clone();
                    g.effects = l.effects.clone();
                    g.label = l.label;
                    g.locks = l.locks;
                    *l = g;
                    *changed = true;
                }
            }
            _ => {}
        }
    }
}

/// The Smart Object's visible contents as vector layers in this document's pixels, or `None`
/// when it isn't (only) vectors or is distorted beyond an affine placement.
fn contents(doc: &Document, sm: &SmartObject, depth: usize) -> Option<Vec<Layer>> {
    if depth >= MAX_DEPTH || sm.warp.is_some() || sm.perspective.is_some() || sm.stack_mode.is_some() {
        return None;
    }
    if sm.filters_enabled && sm.smart_filters.iter().any(|f| f.visible) {
        return None;
    }
    let (name, bytes) = crate::smart_cmds::source_bytes(&doc.metadata, &sm.source)?;
    if bytes.is_empty() {
        return None; // effect layers and empty sources
    }
    let bytes = crate::smart_cmds::display_source(sm, &bytes);
    let mut src = if photocraft_io::svg::is_svg(&bytes) {
        photocraft_io::svg::import_svg_bounded(&name, &bytes, SVG_BUDGET).ok()?.document
    } else if photocraft_io::vector_preview::is_native_source(&bytes) {
        let opts = photocraft_io::ImportOptions { pdf_editable: true, pdf_pages: Some((1, 1)), ..Default::default() };
        photocraft_io::import_with_options(&name, &bytes, &opts).ok()?.document
    } else {
        crate::smart_cmds::decode_source(&name, &bytes).ok()?
    };
    // Smart Objects inside the contents first.
    let inner = src.clone();
    let mut nested = false;
    unpack_layers(&inner, &mut src.layers, depth + 1, &mut nested);
    let mut layers: Vec<Layer> = std::mem::take(&mut src.layers).into_iter().filter(|l| l.visible).collect();
    if layers.is_empty() || !layers.iter().all(is_vector) {
        return None;
    }
    // The contents' canvas is the source box the placement maps from.
    let [x0, y0, x1, y1] = crate::smart_cmds::source_box(doc, sm)?;
    let (w, h) = (f64::from(src.size.width), f64::from(src.size.height));
    if w <= 0.0 || h <= 0.0 || x1 <= x0 || y1 <= y0 {
        return None;
    }
    let pre = Affine { m: [(x1 - x0) / w, 0.0, 0.0, (y1 - y0) / h, x0, y0] };
    let t = sm.transform.mul(&pre);
    let det = t.determinant();
    if !det.is_finite() || det.abs() < 1e-12 || !t.m.iter().all(|v| v.is_finite()) {
        return None;
    }
    let stroke_scale = det.abs().sqrt() as f32;
    let mut tmp = src;
    tmp.layers = std::mem::take(&mut layers);
    crate::canvas_geom::transform_geometry(&mut tmp, &t);
    for l in &mut tmp.layers {
        finish(l, stroke_scale);
    }
    Some(tmp.layers)
}

/// Shapes and groups of shapes (vector masks allowed: they move with the geometry). Pixel
/// masks, effects, type and pixels don't move with it, so they keep the Smart Object whole.
fn is_vector(l: &Layer) -> bool {
    if !l.visible {
        return true;
    }
    if l.mask.is_some() || (l.effects.enabled && !l.effects.items.is_empty()) || l.frame.is_some() {
        return false;
    }
    match &l.content {
        LayerContent::Shape(_) => true,
        LayerContent::Group(g) => g.artboard.is_none() && g.children.iter().all(is_vector),
        _ => false,
    }
}

/// After the move: strokes scale with the placement, live shape parameters no longer describe
/// the path, and caches are redrawn by the caller.
fn finish(l: &mut Layer, stroke_scale: f32) {
    match &mut l.content {
        LayerContent::Shape(sh) => {
            if let Some(st) = &mut sh.stroke {
                st.width *= stroke_scale;
            }
            sh.live = None;
            sh.cache = None;
            sh.psd_raw = None;
        }
        LayerContent::Group(g) => {
            for c in &mut g.children {
                finish(c, stroke_scale);
            }
        }
        _ => {}
    }
    l.psd_blocks.clear();
    l.psd_id = None;
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_doc::SmartSource;
    use std::sync::Arc;

    #[test]
    fn an_svg_smart_object_unpacks_into_placed_shapes() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect x="0" y="0" width="10" height="10" fill="#ff0000"/></svg>"##;
        let mut doc = Document::new("t", photocraft_geom::Size::new(100, 100), photocraft_color::ColorMode::Rgb, photocraft_color::SampleType::U8);
        let src = SmartSource::Embedded { file_name: "a.svg".into(), bytes: Arc::new(svg.to_vec()) };
        let sm = SmartObject::new(src, Affine { m: [2.0, 0.0, 0.0, 2.0, 30.0, 40.0] }, None);
        let l = Layer::new("Placed", LayerContent::Smart(sm));
        let id = l.id;
        doc.layers.push(l);
        let out = unpack(&doc);
        let g = out.layers.iter().find(|l| l.id == id).expect("kept id");
        let shapes: Vec<_> = g.children().expect("group").iter().collect();
        assert!(!shapes.is_empty());
        let mut bounds = None;
        for s in &shapes {
            if let LayerContent::Shape(sh) = &s.content {
                bounds = sh.path.control_bounds();
            }
        }
        let (x0, y0, x1, y1) = bounds.expect("a shape");
        assert!(x0 >= 29.0 && y0 >= 39.0 && x1 <= 51.0 && y1 <= 61.0 && x1 - x0 > 15.0);
    }

    /// Saving as SVG kept the shapes and dropped text, pictures and the background without a word.
    #[test]
    fn a_saved_svg_holds_every_layer_of_the_artboard() {
        use serde_json::json;
        let mut s = crate::Session::new();
        s.execute("file.new", json!({"width": 100, "height": 60, "background": "white"})).unwrap();
        s.execute("shape.create", json!({"kind": "rect", "rect": [5, 5, 20, 20], "fill": "#ff0000"})).unwrap();
        s.execute("type.create", json!({"text": "Hei", "x": 40, "y": 40, "size": 20})).unwrap();
        let mut doc = (*s.active().unwrap().doc).clone();
        let layers = std::mem::take(&mut doc.layers);
        let mut board = Layer::group("Artboard 1", layers);
        if let LayerContent::Group(g) = &mut board.content {
            g.artboard = Some(photocraft_doc::Artboard::new(doc.bounds()));
        }
        doc.layers = vec![board];
        let (out, _) = crate::file_cmds::for_file(&doc, "a.svg", None);
        let r = photocraft_io::export(&out, "a.svg", &Default::default()).unwrap();
        let svg = String::from_utf8(r.bytes).unwrap();
        assert!(svg.matches("<path").count() >= 2, "the shape and the text are vectors: {}", &svg[..svg.len().min(600)]);
        assert_eq!(svg.matches("<image").count(), 1, "the background is a picture");
        assert_eq!(r.warnings, ["1 layer was written as an image"]);
    }
}
