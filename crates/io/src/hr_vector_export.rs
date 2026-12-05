//! fork: SVG and Illustrator (PDF-based `.ai`) export of the layers that are vectors
//! (UPSTREAM.md › Vector export). Only what the formats can hold is written: vector shapes,
//! and groups (Vector layers among them) of them, with their opacity. Everything else (pixel
//! layers, Smart Objects, type, adjustment and fill layers, masks, effects, blend modes,
//! gradients) is left out and listed by [`plan`], so the export dialog can show what goes and
//! a preview of the result ([`vector_document`]).

use std::fmt::Write as _;

use photocraft_color::{BlendMode, Color, ColorMode};
use photocraft_doc::{Document, Fill, FillRule, Layer, LayerContent, LayerId, LineCap, LineJoin, Path, PathOp, ShapeLayer, ShapeStroke, StrokeAlign};

use crate::{ExportResult, IoError};

/// A layer the export leaves out, and why (English, translated by the UI).
#[derive(Clone, Debug, PartialEq)]
pub struct Excluded {
    pub id: LayerId,
    pub name: String,
    pub reason: &'static str,
}

/// Why `layer` can't be written as it is, or `None` when it can (a group's children are checked
/// on their own).
fn reason(layer: &Layer) -> Option<&'static str> {
    if layer.blend != BlendMode::Normal && !(layer.is_group() && layer.blend == BlendMode::PassThrough) {
        return Some("blend mode");
    }
    if layer.clipped {
        return Some("clipping mask");
    }
    if layer.mask.is_some() {
        return Some("layer mask");
    }
    if layer.vector_mask.is_some() {
        return Some("vector mask");
    }
    if layer.effects.enabled && !layer.effects.items.is_empty() {
        return Some("layer effects");
    }
    match &layer.content {
        LayerContent::Group(_) => None,
        LayerContent::Shape(sh) => shape_reason(sh),
        LayerContent::Raster(_) => Some("pixel layer"),
        LayerContent::Smart(_) => Some("Smart Object"),
        LayerContent::Text(_) => Some("type layer (not exported yet)"),
        LayerContent::Adjustment(_) => Some("adjustment layer"),
        LayerContent::Fill(_) => Some("fill layer"),
    }
}

fn solid(f: &Fill) -> Option<&Color> {
    match f {
        Fill::Solid(c) => Some(c),
        _ => None,
    }
}

fn shape_reason(sh: &ShapeLayer) -> Option<&'static str> {
    if sh.has_soft_mask() {
        return Some("feathered or partly dense shape");
    }
    if sh.path.inverted {
        return Some("inverted path");
    }
    if sh.path.subpaths.iter().any(|sp| !matches!(sp.op, PathOp::Combine | PathOp::Join)) {
        return Some("path operations (use Merge Shape Components first)");
    }
    if sh.fill.as_ref().is_some_and(|f| solid(f).is_none()) {
        return Some("gradient or pattern fill");
    }
    if let Some(st) = &sh.stroke {
        if solid(&st.paint).is_none() {
            return Some("gradient or pattern stroke");
        }
        if st.align != StrokeAlign::Center {
            return Some("inside or outside stroke");
        }
    }
    None
}

fn walk(layers: &[Layer], out: &mut Vec<Excluded>) -> Vec<Layer> {
    let mut kept = Vec::new();
    for l in layers {
        if !l.visible {
            continue;
        }
        if let Some(r) = reason(l) {
            out.push(Excluded { id: l.id, name: l.name.clone(), reason: r });
            continue;
        }
        let mut l = l.clone();
        if let LayerContent::Group(g) = &mut l.content {
            g.children = walk(&g.children, out);
            if g.children.is_empty() {
                continue;
            }
        }
        kept.push(l);
    }
    kept
}

/// The document as the export will write it (only the layers it keeps, all visible), and the
/// layers it leaves out, top-level order. The UI renders the document as the preview.
pub fn vector_document(doc: &Document) -> (Document, Vec<Excluded>) {
    let mut excluded = Vec::new();
    let mut out = doc.clone();
    out.layers = walk(&doc.layers, &mut excluded);
    (out, excluded)
}

/// Can the document be exported at all (a colour mode the formats take)?
pub fn mode_supported(doc: &Document) -> Result<(), IoError> {
    match doc.mode {
        ColorMode::Rgb | ColorMode::Grayscale => Ok(()),
        m => Err(IoError::Unsupported(format!(
            "SVG and Illustrator export take RGB and Grayscale documents; convert this {m:?} document to RGB first (Image > Mode)"
        ))),
    }
}

/// sRGB 0..=1 of a colour in the document's mode.
fn rgb(c: &Color) -> [f32; 3] {
    let v = |x: f32| if x.is_finite() { x.clamp(0.0, 1.0) } else { 0.0 };
    match c.mode {
        ColorMode::Grayscale => [v(c.c[0]); 3],
        _ => [v(c.c[0]), v(c.c[1]), v(c.c[2])],
    }
}

fn hex(c: &Color) -> String {
    let [r, g, b] = rgb(c);
    let b8 = |x: f32| (x * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", b8(r), b8(g), b8(b))
}

fn finite(p: photocraft_geom::Point) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

/// The path as SVG path data.
fn svg_d(path: &Path) -> String {
    let mut d = String::new();
    for sp in &path.subpaths {
        let Some(first) = sp.knots.first().filter(|k| finite(k.anchor) && sp.knots.len() >= 2) else { continue };
        let _ = write!(d, "M{} {}", first.anchor.x, first.anchor.y);
        for s in sp.segments() {
            if s.iter().all(|p| finite(*p)) {
                let _ = write!(d, "C{} {} {} {} {} {}", s[1].x, s[1].y, s[2].x, s[2].y, s[3].x, s[3].y);
            }
        }
        if sp.closed {
            d.push('Z');
        }
    }
    d
}

fn stroke_attrs(st: &ShapeStroke) -> String {
    let mut a = String::new();
    let paint = solid(&st.paint).map_or_else(|| "none".to_string(), hex);
    let alpha = solid(&st.paint).map_or(1.0, |c| c.alpha) * st.opacity;
    let _ = write!(a, r#" stroke="{paint}" stroke-width="{}""#, st.width.max(0.0));
    if alpha < 1.0 {
        let _ = write!(a, r#" stroke-opacity="{}""#, alpha.clamp(0.0, 1.0));
    }
    a.push_str(match st.cap {
        LineCap::Butt => "",
        LineCap::Round => r#" stroke-linecap="round""#,
        LineCap::Square => r#" stroke-linecap="square""#,
    });
    match st.join {
        LineJoin::Miter => {
            let _ = write!(a, r#" stroke-miterlimit="{}""#, st.miter_limit.max(1.0));
        }
        LineJoin::Round => a.push_str(r#" stroke-linejoin="round""#),
        LineJoin::Bevel => a.push_str(r#" stroke-linejoin="bevel""#),
    }
    if !st.dashes.is_empty() {
        let dashes: Vec<String> = st.dashes.iter().map(|d| (d * st.width).to_string()).collect();
        let _ = write!(a, r#" stroke-dasharray="{}""#, dashes.join(" "));
        if st.dash_offset != 0.0 {
            let _ = write!(a, r#" stroke-dashoffset="{}""#, st.dash_offset * st.width);
        }
    }
    a
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn svg_layers(layers: &[Layer], depth: usize, out: &mut String) {
    for l in layers {
        let pad = "  ".repeat(depth);
        let opacity = (l.opacity * l.fill_opacity).clamp(0.0, 1.0);
        let op = if opacity < 1.0 { format!(r#" opacity="{opacity}""#) } else { String::new() };
        match &l.content {
            LayerContent::Group(g) => {
                let _ = writeln!(out, r#"{pad}<g id="{}"{op}>"#, escape(&l.name));
                svg_layers(&g.children, depth + 1, out);
                let _ = writeln!(out, "{pad}</g>");
            }
            LayerContent::Shape(sh) => {
                let d = svg_d(&sh.path);
                if d.is_empty() {
                    continue;
                }
                let fill = match sh.fill.as_ref().and_then(solid) {
                    Some(c) => {
                        let mut f = format!(r#" fill="{}""#, hex(c));
                        if c.alpha < 1.0 {
                            let _ = write!(f, r#" fill-opacity="{}""#, c.alpha.clamp(0.0, 1.0));
                        }
                        if sh.path.fill_rule == FillRule::EvenOdd {
                            f.push_str(r#" fill-rule="evenodd""#);
                        }
                        f
                    }
                    None => r#" fill="none""#.to_string(),
                };
                let stroke = sh.stroke.as_ref().map(stroke_attrs).unwrap_or_default();
                let _ = writeln!(out, r#"{pad}<path id="{}" d="{d}"{fill}{stroke}{op}/>"#, escape(&l.name));
            }
            _ => {}
        }
    }
}

/// File › Export › Vector: the kept layers as SVG, in document pixels.
pub fn export_svg(doc: &Document) -> Result<ExportResult, IoError> {
    mode_supported(doc)?;
    let (kept, excluded) = vector_document(doc);
    if kept.layers.is_empty() {
        return Err(IoError::Unsupported("nothing to export: the document has no visible vector layers".into()));
    }
    let (w, h) = (doc.size.width, doc.size.height);
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = writeln!(s, r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">"#);
    svg_layers(&kept.layers, 1, &mut s);
    s.push_str("</svg>\n");
    Ok(ExportResult { bytes: s.into_bytes(), warnings: warnings(&excluded) })
}

fn warnings(excluded: &[Excluded]) -> Vec<String> {
    if excluded.is_empty() { Vec::new() } else { vec![format!("{} layers were left out (not vectors)", excluded.len())] }
}

/// The PDF path operators of the kept layers, bottom to top, in document pixels (y down). Layer
/// opacity is not written (an `.ai`/PDF page here has no transparency groups); the caller warns.
fn pdf_layers(layers: &[Layer], out: &mut String, faded: &mut bool) {
    for l in layers {
        if l.opacity * l.fill_opacity < 1.0 {
            *faded = true;
        }
        match &l.content {
            LayerContent::Group(g) => pdf_layers(&g.children, out, faded),
            LayerContent::Shape(sh) => {
                let mut path = String::new();
                for sp in &sh.path.subpaths {
                    let Some(first) = sp.knots.first().filter(|k| finite(k.anchor) && sp.knots.len() >= 2) else { continue };
                    let _ = writeln!(path, "{} {} m", first.anchor.x, first.anchor.y);
                    for s in sp.segments() {
                        if s.iter().all(|p| finite(*p)) {
                            let _ = writeln!(path, "{} {} {} {} {} {} c", s[1].x, s[1].y, s[2].x, s[2].y, s[3].x, s[3].y);
                        }
                    }
                    if sp.closed {
                        path.push_str("h\n");
                    }
                }
                if path.is_empty() {
                    continue;
                }
                let fill = sh.fill.as_ref().and_then(solid);
                let stroke = sh.stroke.as_ref().filter(|st| st.width > 0.0);
                if fill.is_some_and(|c| c.alpha < 1.0) || stroke.is_some_and(|st| st.opacity < 1.0) {
                    *faded = true;
                }
                out.push_str("q\n");
                if let Some(c) = fill {
                    let [r, g, b] = rgb(c);
                    let _ = writeln!(out, "{r} {g} {b} rg");
                }
                if let Some(st) = stroke {
                    let [r, g, b] = solid(&st.paint).map_or([0.0; 3], rgb);
                    let cap = match st.cap {
                        LineCap::Butt => 0,
                        LineCap::Round => 1,
                        LineCap::Square => 2,
                    };
                    let join = match st.join {
                        LineJoin::Miter => 0,
                        LineJoin::Round => 1,
                        LineJoin::Bevel => 2,
                    };
                    let _ = writeln!(out, "{r} {g} {b} RG {} w {cap} J {join} j {} M", st.width, st.miter_limit.max(1.0));
                    let dashes: Vec<String> = st.dashes.iter().map(|d| (d * st.width).to_string()).collect();
                    let _ = writeln!(out, "[{}] {} d", dashes.join(" "), st.dash_offset * st.width);
                }
                out.push_str(&path);
                let even = sh.path.fill_rule == FillRule::EvenOdd;
                out.push_str(match (fill.is_some(), stroke.is_some(), even) {
                    (true, false, false) => "f\n",
                    (true, false, true) => "f*\n",
                    (false, true, _) => "S\n",
                    (true, true, false) => "B\n",
                    (true, true, true) => "B*\n",
                    (false, false, _) => "n\n",
                });
                out.push_str("Q\n");
            }
            _ => {}
        }
    }
}

/// File › Export › Vector as Illustrator: a vector-only PDF (what PDF-compatible `.ai` files
/// are), one page at the document's print size.
pub fn export_ai(doc: &Document, ctl: &photocraft_raster::Interrupt) -> Result<ExportResult, IoError> {
    mode_supported(doc)?;
    let (kept, excluded) = vector_document(doc);
    if kept.layers.is_empty() {
        return Err(IoError::Unsupported("nothing to export: the document has no visible vector layers".into()));
    }
    let mut ops = String::new();
    let mut faded = false;
    pdf_layers(&kept.layers, &mut ops, &mut faded);
    let bytes = crate::pdf::hr_vector_page(doc, &ops, ctl)?;
    let mut w = warnings(&excluded);
    if faded {
        w.push("Illustrator export writes shapes at full opacity".into());
    }
    Ok(ExportResult { bytes, warnings: w })
}
