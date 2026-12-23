//! fork(smart-objects-io, vector-tools): variable-width strokes in files that have none (UPSTREAM.md › Width
//! tool). SVG, Illustrator, PDF, PSD and layered TIFF get such a stroke as a finished outline
//! filled with the stroke's paint: it looks the same everywhere, but is not a stroke there.

use std::borrow::Cow;

use photocraft_doc::{Document, Fill, Group, Layer, LayerContent, ShapeLayer};

/// PSD blocks that make a layer a shape: gone when it becomes a group.
const SHAPE_BLOCKS: [&[u8; 4]; 8] = [b"vmsk", b"vsms", b"vogk", b"vstk", b"vscg", b"SoCo", b"GdFl", b"PtFl"];

fn variable(sh: &ShapeLayer) -> bool {
    sh.stroke.as_ref().is_some_and(|s| s.width > 0.0 && s.has_widths())
}

/// `doc` with every variable-width stroke as an outlined shape: the shape itself when it has no
/// fill, else a group of the fill and the outline that keeps the layer's id, effects and look.
pub fn baked(doc: &Document) -> Cow<'_, Document> {
    if !doc.walk().iter().any(|(_, _, l)| matches!(&l.content, LayerContent::Shape(sh) if variable(sh))) {
        return Cow::Borrowed(doc);
    }
    let mut out = doc.clone();
    out.layers.iter_mut().for_each(bake);
    Cow::Owned(out)
}

fn bake(l: &mut Layer) {
    if let LayerContent::Group(g) = &mut l.content {
        g.children.iter_mut().for_each(bake);
        return;
    }
    let LayerContent::Shape(sh) = &l.content else { return };
    if !variable(sh) {
        return;
    }
    let Some(stroke) = sh.stroke.clone() else { return };
    let plain = ShapeLayer { stroke: None, cache: None, psd_raw: None, ..sh.clone() };
    let line = photocraft_vector::hr_width::outline(&sh.path, &stroke).map(|path| {
        let paint: Fill = photocraft_vector::hr_width::outline_paint(&stroke.paint, &sh.path, &path);
        ShapeLayer { path, fill: Some(paint), ..ShapeLayer::default() }
    });
    l.psd_blocks.retain(|(k, _)| !SHAPE_BLOCKS.contains(&k));
    match line {
        None => l.content = LayerContent::Shape(plain),
        Some(line) if sh.fill.is_none() => {
            l.fill_opacity *= stroke.opacity.clamp(0.0, 1.0);
            l.content = LayerContent::Shape(line);
        }
        Some(line) => {
            let fill = Layer::new(l.name.clone(), LayerContent::Shape(plain));
            let mut over = Layer::new("Stroke", LayerContent::Shape(line));
            over.opacity = stroke.opacity.clamp(0.0, 1.0);
            l.content = LayerContent::Group(Group { children: vec![fill, over], expanded: false, artboard: None, frame_stroke: None });
        }
    }
}

#[cfg(test)]
mod tests {
    use photocraft_doc::hr_width::WidthProfile;
    use photocraft_doc::{Color, ShapeStroke};

    use super::*;

    fn doc(fill: bool) -> Document {
        let mut d = Document::new("t", photocraft_geom::Size::new(120, 100), photocraft_color::ColorMode::Rgb, photocraft_color::SampleType::U8);
        let stroke = ShapeStroke {
            width: 12.0,
            paint: Fill::Solid(Color::rgb(1.0, 0.0, 0.0)),
            widths: vec![WidthProfile::preset("lens").unwrap()],
            ..Default::default()
        };
        let sh = ShapeLayer {
            path: photocraft_vector::shapes::ellipse(20.0, 20.0, 80.0, 60.0),
            fill: fill.then(|| Fill::Solid(Color::rgb(0.0, 0.0, 1.0))),
            stroke: Some(stroke),
            ..Default::default()
        };
        d.layers.push(Layer::new("Shape", LayerContent::Shape(sh)));
        d
    }

    #[test]
    fn exports_look_like_the_drawn_stroke() {
        for fill in [false, true] {
            let d = doc(fill);
            let b = baked(&d);
            assert_eq!(b.layers[0].id, d.layers[0].id);
            let (x, y) = (photocraft_compose::flatten(&d).to_rgba8().pixels, photocraft_compose::flatten(&b).to_rgba8().pixels);
            let far = x.iter().zip(&y).filter(|(a, b)| a.abs_diff(**b) > 40).count();
            assert!(far < x.len() / 500, "{far} of {}", x.len());
        }
    }

    #[test]
    fn svg_ai_and_psd_have_no_plain_stroke_instead() {
        let d = doc(true);
        let svg = String::from_utf8(crate::hr_vector_export::export_svg(&d).unwrap().bytes).unwrap();
        assert!(!svg.contains("stroke-width") && svg.contains("#ff0000") && !svg.contains("<image"));
        assert!(crate::export(&d, "x.ai", &Default::default()).is_ok());
        let psd = crate::export(&d, "x.psd", &Default::default()).unwrap();
        let back = crate::import("x.psd", &psd.bytes).unwrap();
        let shapes = back.document.walk().iter().filter(|(_, _, l)| matches!(l.content, LayerContent::Shape(_))).count();
        assert_eq!(shapes, 2);
    }
}
