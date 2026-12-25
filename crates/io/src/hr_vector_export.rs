//! fork(smart-objects-io): SVG and Illustrator (PDF-based `.ai`) export (UPSTREAM.md › Vector export).
//!
//! Nothing is thrown away: every visible top-level layer goes in as a real vector or as an image
//! placed where it is, or is left out when the user says so ([`Choice`]). Vector shapes and groups
//! of them (Vector layers) can stay vectors, with solid or linear/radial gradient paint in SVG
//! (solid only in `.ai`). Everything else (pixels, Smart Objects, type for now, effects, masks,
//! blend modes) goes in as images: consecutive image layers are rendered together into one
//! picture, cropped to what it covers. A layer that depends on what is under it (an adjustment or
//! effect layer, a blend mode, a clipping mask) turns everything under it into the same image, so
//! the file looks like the canvas. [`rows`] lists the layers and what they can be; [`preview`]
//! renders the result, with the vector part or the image part shown on its own.

use std::collections::HashMap;
use std::fmt::Write as _;

use photocraft_color::{BlendMode, Color, ColorMode, PixelFormat, SampleType};
use photocraft_doc::effects::GradientStyle;
use photocraft_doc::{
    Document, Fill, FillRule, Layer, LayerContent, LayerId, LineCap, LineJoin, Path, PathOp, ShapeLayer, ShapeStroke, SmartSource, StrokeAlign,
};

use crate::{ExportResult, IoError};

/// What a layer becomes in the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Choice {
    Vector,
    Image,
    Omit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Svg,
    Ai,
}

/// One visible top-level layer, top first.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: LayerId,
    pub name: String,
    /// Why it can't be a vector (English, translated by the UI), `None` when it can.
    pub not_vector: Option<&'static str>,
    /// What it becomes with the user's choices: a vector choice can be turned into an image by
    /// a layer above it ([`Row::forced`] says why).
    pub effective: Choice,
    pub forced: Option<&'static str>,
}

fn solid(f: &Fill) -> Option<&Color> {
    match f {
        Fill::Solid(c) => Some(c),
        _ => None,
    }
}

fn paint_ok(f: &Fill, format: Format) -> bool {
    match f {
        Fill::Solid(_) => true,
        Fill::Gradient { style, .. } => format == Format::Svg && matches!(style, GradientStyle::Linear | GradientStyle::Radial),
        Fill::Pattern { .. } => false,
    }
}

pub(crate) fn is_effect_layer(l: &Layer) -> bool {
    matches!(&l.content, LayerContent::Smart(sm) if matches!(&sm.source, SmartSource::Embedded { file_name, bytes } if file_name == "photocraft-effect-layer" && bytes.is_empty()))
}

/// Why `layer` will be written as an image by Export Vector (SVG, the more capable format), or
/// `None` when it can stay vectors. The Layers panel marks such Vector layers with this reason.
pub fn image_reason(layer: &Layer) -> Option<&'static str> {
    not_vector(layer, Format::Svg)
}

/// Why `layer` can't be written as vectors (a group's visible children all must be).
fn not_vector(layer: &Layer, format: Format) -> Option<&'static str> {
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
    // The Effects list (filters and effects in free order) draws pixels too.
    // fork(smart-objects-io, vector-effects): vector effects (Symmetry, Offset Path) are already shapes in the layer.
    if layer.effects.live.as_ref().is_some_and(|sm| sm.smart_filters.iter().any(|f| f.visible && !photocraft_doc::is_vector_filter(f))) {
        return Some("effects");
    }
    match &layer.content {
        LayerContent::Group(g) => {
            // fork(smart-objects-io, artboards): artboards export as a clipped group with their background (Smart Object unpack)
            let mut any = g.artboard.is_some();
            for c in g.children.iter().filter(|c| c.visible) {
                if let Some(reason) = not_vector(c, format) {
                    return Some(reason);
                }
                any = true;
            }
            (!any).then_some("empty group")
        }
        LayerContent::Shape(sh) => shape_reason(sh, format),
        LayerContent::Raster(_) => Some("pixel layer"),
        LayerContent::Smart(_) if is_effect_layer(layer) => Some("adjustment layer"),
        LayerContent::Smart(_) => Some("Smart Object"),
        LayerContent::Text(_) => Some("type (real text comes later)"),
        LayerContent::Adjustment(_) => Some("adjustment layer"),
        LayerContent::Fill(_) => Some("fill layer"),
    }
}

fn shape_reason(sh: &ShapeLayer, format: Format) -> Option<&'static str> {
    if sh.has_soft_mask() {
        return Some("feathered shape");
    }
    if sh.path.inverted {
        return Some("inverted path");
    }
    if sh.path.subpaths.iter().any(|sp| !matches!(sp.op, PathOp::Combine | PathOp::Join)) {
        return Some("path operations (Merge Shape Components makes it a vector)");
    }
    if sh.fill.as_ref().is_some_and(|f| !paint_ok(f, format)) {
        return Some(if format == Format::Ai { "gradient (vector in SVG only)" } else { "pattern or angle/diamond gradient" });
    }
    if let Some(st) = &sh.stroke {
        if !paint_ok(&st.paint, format) {
            return Some("gradient or pattern stroke");
        }
        // fork(vector-tools): a variable width is exported as an outline, whatever its alignment.
        if st.align != StrokeAlign::Center && !st.has_widths() {
            return Some("inside or outside stroke");
        }
    }
    None
}

/// Does `layer` change what is under it (so that has to go into the same image)?
fn depends_on_backdrop(layer: &Layer) -> bool {
    matches!(layer.content, LayerContent::Adjustment(_))
        || is_effect_layer(layer)
        || layer.clipped
        || (layer.blend != BlendMode::Normal && layer.blend != BlendMode::PassThrough)
        || layer.children().is_some_and(|c| layer.blend == BlendMode::PassThrough && c.iter().any(|l| l.visible && depends_on_backdrop(l)))
}

/// `doc` with a lone artboard that is the whole canvas opened up: its layers (over its background,
/// as a shape) are the top-level ones, so each is written as what it is instead
/// of the whole board as one picture.
fn open_board(doc: &Document) -> std::borrow::Cow<'_, Document> {
    use std::borrow::Cow;
    let mut shown = doc.layers.iter().filter(|l| l.visible);
    let (Some(l), None) = (shown.next(), shown.next()) else { return Cow::Borrowed(doc) };
    let LayerContent::Group(g) = &l.content else { return Cow::Borrowed(doc) };
    let Some(ab) = g.artboard.as_ref().filter(|a| a.rect == doc.bounds()) else { return Cow::Borrowed(doc) };
    if not_vector(l, Format::Svg).is_none() || l.mask.is_some() || l.vector_mask.is_some() || l.effects.live.is_some() || l.opacity < 1.0 {
        return Cow::Borrowed(doc);
    }
    let mut out = doc.clone();
    out.layers = g.children.clone();
    if let Some([r, gr, b, a]) = ab.background.rgba() {
        let (w, h) = (f64::from(doc.size.width), f64::from(doc.size.height));
        let corners = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)];
        let sh = ShapeLayer {
            path: Path::new(vec![photocraft_doc::Subpath::polygon(&corners)]),
            fill: Some(Fill::Solid(Color::rgba(r, gr, b, a))),
            ..Default::default()
        };
        let mut back = Layer::new(l.name.clone(), LayerContent::Shape(sh));
        // The board stands for its background, so the choice made for its row applies to it.
        back.id = l.id;
        out.layers.insert(0, back);
    }
    Cow::Owned(out)
}

/// The visible top-level layers, top first, with what each can be and becomes under `choices`
/// (a missing entry: vector when it can be, else image).
pub fn rows(doc: &Document, format: Format, choices: &HashMap<LayerId, Choice>) -> Vec<Row> {
    let doc = &*open_board(doc);
    let mut out = Vec::new();
    let mut forced: Option<&'static str> = None;
    for l in doc.layers.iter().rev().filter(|l| l.visible) {
        let nv = not_vector(l, format);
        let wanted = choices.get(&l.id).copied().unwrap_or(if nv.is_none() { Choice::Vector } else { Choice::Image });
        let mut effective = if wanted == Choice::Vector && nv.is_some() { Choice::Image } else { wanted };
        let mut why = None;
        if effective == Choice::Vector
            && let Some(f) = forced
        {
            effective = Choice::Image;
            why = Some(f);
        }
        if effective == Choice::Image && depends_on_backdrop(l) {
            forced = Some("under an adjustment layer, blend mode or clipping mask");
        }
        out.push(Row { id: l.id, name: l.name.clone(), not_vector: nv, effective, forced: why });
    }
    // An .ai page holds one image under its vectors: vectors under an image go into it.
    if format == Format::Ai
        && let Some(top) = out.iter().position(|r| r.effective == Choice::Image)
    {
        for r in out.iter_mut().skip(top + 1).filter(|r| r.effective == Choice::Vector) {
            r.effective = Choice::Image;
            r.forced = Some("under an image (Illustrator files take one image under the vectors)");
        }
    }
    out
}

fn effective(rows: &[Row]) -> HashMap<LayerId, Choice> {
    rows.iter().map(|r| (r.id, r.effective)).collect()
}

/// The document with only the top-level layers whose effective choice is in `keep` visible.
fn only(doc: &Document, eff: &HashMap<LayerId, Choice>, keep: &[Choice]) -> Document {
    let mut d = doc.clone();
    for l in d.layers.iter_mut() {
        l.visible = l.visible && eff.get(&l.id).is_some_and(|c| keep.contains(c));
    }
    d
}

/// The file as a picture: with `vector` and/or `image` off, that part is hidden.
pub fn preview(doc: &Document, format: Format, choices: &HashMap<LayerId, Choice>, vector: bool, image: bool) -> Document {
    let doc = &*open_board(doc);
    let eff = effective(&rows(doc, format, choices));
    let mut keep = Vec::new();
    if vector {
        keep.push(Choice::Vector);
    }
    if image {
        keep.push(Choice::Image);
    }
    only(doc, &eff, &keep)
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

// ---- pictures --------------------------------------------------------------------------------

/// Straight RGBA8 of `doc` in `rect` (8-bit, document colour mode).
fn rgba8(doc: &Document, rect: photocraft_geom::Rect) -> Vec<u8> {
    let fmt = PixelFormat::new(doc.mode, SampleType::U8, true);
    let surface = photocraft_compose::composite_to_surface(doc, rect, fmt, None);
    let n = fmt.channels().max(1);
    let v = surface.read_region(rect);
    let b = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
    let mut out = Vec::with_capacity(v.len() / n * 4);
    for px in v.chunks(n) {
        let a = px.last().copied().unwrap_or(1.0);
        let (r, g, bl) = if n >= 4 { (px[0], px[1], px[2]) } else { (px[0], px[0], px[0]) };
        out.extend([b(r), b(g), b(bl), b(a)]);
    }
    out
}

/// The part of `data` (`w`×`h` RGBA8) that is not transparent, as (x, y, w, h).
fn covered(data: &[u8], w: u32, h: u32) -> Option<(u32, u32, u32, u32)> {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4 + 3) as usize;
            if data.get(i).is_some_and(|a| *a > 0) {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    (x0 <= x1 && y0 <= y1).then(|| (x0, y0, x1 - x0 + 1, y1 - y0 + 1))
}

fn crop(data: &[u8], w: u32, (x, y, cw, ch): (u32, u32, u32, u32)) -> Vec<u8> {
    let mut out = Vec::with_capacity((cw * ch * 4) as usize);
    for row in y..y + ch {
        let s = ((row * w + x) * 4) as usize;
        if let Some(line) = data.get(s..s + (cw * 4) as usize) {
            out.extend_from_slice(line);
        }
    }
    out
}

fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        for (i, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            if i <= c.len() {
                s.push(char::from(T[((n >> shift) & 63) as usize]));
            } else {
                s.push('=');
            }
        }
    }
    s
}

fn png(w: u32, h: u32, rgba: Vec<u8>) -> Result<Vec<u8>, IoError> {
    let img = photocraft_codecs::Image::from_u8(w, h, photocraft_codecs::ChannelLayout::Rgba, rgba).map_err(|e| IoError::Unsupported(e.to_string()))?;
    photocraft_codecs::encode(&img, photocraft_codecs::Format::Png, &Default::default()).map_err(|e| IoError::Unsupported(e.to_string()))
}

// ---- SVG -------------------------------------------------------------------------------------

/// `c` as sRGB `0..=1` (greyscale spread to three channels).
pub fn rgb(c: &Color) -> [f32; 3] {
    let v = |x: f32| if x.is_finite() { x.clamp(0.0, 1.0) } else { 0.0 };
    match c.mode {
        ColorMode::Grayscale => [v(c.c[0]); 3],
        _ => [v(c.c[0]), v(c.c[1]), v(c.c[2])],
    }
}

fn hex_rgb([r, g, b]: [f32; 3]) -> String {
    let b8 = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", b8(r), b8(g), b8(b))
}

fn hex(c: &Color) -> String {
    hex_rgb(rgb(c))
}

fn finite(p: photocraft_geom::Point) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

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

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Piecewise-linear sample of `(pos, value)` points at `t`.
fn lerp_at<const N: usize>(pts: &[(f32, [f32; N])], t: f32) -> [f32; N] {
    let Some(first) = pts.first() else { return [1.0; N] };
    if t <= first.0 {
        return first.1;
    }
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        if t <= b.0 {
            let k = if b.0 > a.0 { (t - a.0) / (b.0 - a.0) } else { 1.0 };
            let mut o = [0.0; N];
            for ((o, x), y) in o.iter_mut().zip(a.1).zip(b.1) {
                *o = x + (y - x) * k;
            }
            return o;
        }
    }
    pts.last().map_or([1.0; N], |p| p.1)
}

/// A linear or radial gradient laid out in user space (fork(smart-objects-io): shared by SVG export
/// and the After Effects copy, `photocraft_engine::hr_ae_shapes`).
#[derive(Clone, Debug, PartialEq)]
pub struct GradientLine {
    pub radial: bool,
    /// Linear: from `start` to `end`. Radial: centre `start`, `end` on the circle.
    pub start: (f64, f64),
    pub end: (f64, f64),
    /// `(offset 0..=1, rgb, alpha)`, sorted, reverse and opacity stops applied, a stop at each
    /// moved midpoint.
    pub stops: Vec<(f32, [f32; 3], f32)>,
}

/// The frame a gradient fill on `sh` is laid out in: the shape's frame when aligned with the
/// layer, else the canvas.
pub fn gradient_frame(doc: &Document, f: &Fill, sh: &ShapeLayer) -> (f64, f64, f64, f64) {
    let canvas = (0.0, 0.0, f64::from(doc.size.width), f64::from(doc.size.height));
    if matches!(f, Fill::Gradient { align: true, .. }) { sh.path.control_bounds().unwrap_or(canvas) } else { canvas }
}

/// `f` as a [`GradientLine`] in a frame `frame`; `None` for solid, pattern, angle and diamond.
pub fn gradient_line(f: &Fill, frame: (f64, f64, f64, f64)) -> Option<GradientLine> {
    let Fill::Gradient { stops, angle, scale, style, reverse, opacity_stops, midpoints, offset, align: _, dither: _ } = f else { return None };
    let w = (frame.2 - frame.0).max(1.0);
    let h = (frame.3 - frame.1).max(1.0);
    let cx = frame.0 + w / 2.0 + f64::from(offset.0) * w;
    let cy = frame.1 + h / 2.0 + f64::from(offset.1) * h;
    let a = f64::from(*angle).to_radians();
    let (s, c) = a.sin_cos();
    let len = ((c * w).powi(2) + (s * h).powi(2)).sqrt().max(1.0);
    let chord = (w / c.abs().max(1e-6)).min(h / s.abs().max(1e-6)).max(1.0);
    let k = f64::from(scale.max(1e-3));
    let (chord, len) = (chord * k, len * k);
    // Colour stops, with a stop at each midpoint (half-way colour there is exact).
    let mut cs: Vec<(f32, [f32; 3], f32)> = stops.iter().map(|(p, c)| (p.clamp(0.0, 1.0), rgb(c), c.alpha)).collect();
    cs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut col: Vec<(f32, [f32; 4])> = Vec::new();
    for (i, st) in cs.iter().enumerate() {
        col.push((st.0, [st.1[0], st.1[1], st.1[2], st.2]));
        if let Some(next) = cs.get(i + 1) {
            let m = midpoints.get(i).copied().unwrap_or(0.5).clamp(0.05, 0.95);
            if (m - 0.5).abs() > 1e-3 {
                let mut mid = [0.0; 4];
                let (from, to) = ([st.1[0], st.1[1], st.1[2], st.2], [next.1[0], next.1[1], next.1[2], next.2]);
                for ((m, x), y) in mid.iter_mut().zip(from).zip(to) {
                    *m = (x + y) / 2.0;
                }
                col.push((st.0 + (next.0 - st.0) * m, mid));
            }
        }
    }
    let mut op: Vec<(f32, [f32; 1])> = opacity_stops.iter().map(|(p, o)| (p.clamp(0.0, 1.0), [o.clamp(0.0, 1.0)])).collect();
    op.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut positions: Vec<f32> = col.iter().map(|c| c.0).chain(op.iter().map(|o| o.0)).collect();
    positions.sort_by(f32::total_cmp);
    positions.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    let (start, end, radial) = match style {
        GradientStyle::Linear => {
            let corner = 0.5 * (c - s);
            let (ux, uy) = (c, -s);
            let (t0, t1) = (corner - chord / 2.0, corner + chord / 2.0);
            ((cx + ux * t0, cy + uy * t0), (cx + ux * t1, cy + uy * t1), false)
        }
        GradientStyle::Radial => ((cx, cy), (cx + len / 2.0, cy), true),
        _ => return None,
    };
    let mut out: Vec<(f32, [f32; 3], f32)> = positions
        .iter()
        .map(|&p| {
            let c4 = lerp_at(&col, p);
            let o = if op.is_empty() { 1.0 } else { lerp_at(&op, p)[0] };
            let pos = if *reverse { 1.0 - p } else { p };
            (pos, [c4[0], c4[1], c4[2]], (c4[3] * o).clamp(0.0, 1.0))
        })
        .collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    Some(GradientLine { radial, start, end, stops: out })
}

/// An SVG gradient element for `f` on a shape whose frame is `frame`; returns its id.
fn svg_gradient(f: &Fill, frame: (f64, f64, f64, f64), id: &str, defs: &mut String) -> Option<String> {
    let g = gradient_line(f, frame)?;
    let ((x1, y1), (x2, y2)) = (g.start, g.end);
    if g.radial {
        let r = x2 - x1;
        let _ = writeln!(defs, r#"    <radialGradient id="{id}" gradientUnits="userSpaceOnUse" cx="{x1}" cy="{y1}" r="{r}">"#);
    } else {
        let _ = writeln!(defs, r#"    <linearGradient id="{id}" gradientUnits="userSpaceOnUse" x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}">"#);
    }
    for (pos, c, a) in &g.stops {
        let _ = writeln!(defs, r#"      <stop offset="{pos}" stop-color="{}" stop-opacity="{a}"/>"#, hex_rgb(*c));
    }
    defs.push_str(if g.radial { "    </radialGradient>\n" } else { "    </linearGradient>\n" });
    Some(id.to_string())
}

struct Svg<'a> {
    doc: &'a Document,
    defs: String,
    body: String,
    next: usize,
}

impl Svg<'_> {
    fn paint(&mut self, f: &Fill, sh: &ShapeLayer) -> (String, f32) {
        if let Some(c) = solid(f) {
            return (hex(c), c.alpha.clamp(0.0, 1.0));
        }
        let frame = gradient_frame(self.doc, f, sh);
        self.next += 1;
        let id = format!("g{}", self.next);
        match svg_gradient(f, frame, &id, &mut self.defs) {
            Some(id) => (format!("url(#{id})"), 1.0),
            None => ("none".into(), 1.0),
        }
    }

    fn stroke(&mut self, st: &ShapeStroke, sh: &ShapeLayer) -> String {
        let (paint, alpha) = self.paint(&st.paint, sh);
        let alpha = alpha * st.opacity;
        let mut a = format!(r#" stroke="{paint}" stroke-width="{}""#, st.width.max(0.0));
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

    fn layer(&mut self, l: &Layer, depth: usize) {
        if !l.visible {
            return;
        }
        let pad = "  ".repeat(depth);
        let opacity = (l.opacity * l.fill_opacity).clamp(0.0, 1.0);
        let op = if opacity < 1.0 { format!(r#" opacity="{opacity}""#) } else { String::new() };
        match &l.content {
            LayerContent::Group(g) => {
                // fork(smart-objects-io, artboards): an artboard clips its contents and paints its background
                let mut clip = String::new();
                let mut back = None;
                if let Some(ab) = &g.artboard {
                    let r = ab.rect;
                    let (w, h) = (r.width(), r.height());
                    self.next += 1;
                    let id = format!("c{}", self.next);
                    let _ = writeln!(self.defs, r#"    <clipPath id="{id}"><rect x="{}" y="{}" width="{w}" height="{h}"/></clipPath>"#, r.x0, r.y0);
                    clip = format!(r#" clip-path="url(#{id})""#);
                    back = ab.background.rgba().map(|[cr, cg, cb, ca]| {
                        let a = if ca < 1.0 { format!(r#" fill-opacity="{}""#, ca.clamp(0.0, 1.0)) } else { String::new() };
                        format!(r#"<rect x="{}" y="{}" width="{w}" height="{h}" fill="{}"{a}/>"#, r.x0, r.y0, hex_rgb([cr, cg, cb]))
                    });
                }
                let _ = writeln!(self.body, r#"{pad}<g id="{}"{op}{clip}>"#, escape(&l.name));
                if let Some(b) = back {
                    let _ = writeln!(self.body, "{pad}  {b}");
                }
                for c in &g.children {
                    self.layer(c, depth + 1);
                }
                let _ = writeln!(self.body, "{pad}</g>");
            }
            LayerContent::Shape(sh) => {
                let d = svg_d(&sh.path);
                if d.is_empty() {
                    return;
                }
                let fill = match &sh.fill {
                    Some(f) => {
                        let (paint, alpha) = self.paint(f, sh);
                        let mut s = format!(r#" fill="{paint}""#);
                        if alpha < 1.0 {
                            let _ = write!(s, r#" fill-opacity="{alpha}""#);
                        }
                        if sh.path.fill_rule == FillRule::EvenOdd {
                            s.push_str(r#" fill-rule="evenodd""#);
                        }
                        s
                    }
                    None => r#" fill="none""#.to_string(),
                };
                let stroke = match &sh.stroke {
                    Some(st) => self.stroke(st, sh),
                    None => String::new(),
                };
                let _ = writeln!(self.body, r#"{pad}<path id="{}" d="{d}"{fill}{stroke}{op}/>"#, escape(&l.name));
            }
            _ => {}
        }
    }

    fn image(&mut self, run: &[LayerId], eff: &HashMap<LayerId, Choice>) -> Result<(), IoError> {
        let mut d = self.doc.clone();
        for l in d.layers.iter_mut() {
            l.visible = l.visible && run.contains(&l.id) && eff.get(&l.id) == Some(&Choice::Image);
        }
        let (w, h) = (self.doc.size.width, self.doc.size.height);
        let rect = photocraft_geom::Rect::new(0, 0, w as i32, h as i32);
        let data = rgba8(&d, rect);
        let Some(area) = covered(&data, w, h) else { return Ok(()) };
        let bytes = png(area.2, area.3, crop(&data, w, area))?;
        let _ = writeln!(
            self.body,
            r#"  <image x="{}" y="{}" width="{}" height="{}" href="data:image/png;base64,{}"/>"#,
            area.0,
            area.1,
            area.2,
            area.3,
            base64(&bytes)
        );
        Ok(())
    }
}

/// The top-level runs bottom to top: an image run (consecutive image layers) or one vector layer.
fn runs(doc: &Document, eff: &HashMap<LayerId, Choice>) -> Vec<(Choice, Vec<LayerId>)> {
    let mut out: Vec<(Choice, Vec<LayerId>)> = Vec::new();
    for l in doc.layers.iter().filter(|l| l.visible) {
        match eff.get(&l.id).copied().unwrap_or(Choice::Omit) {
            Choice::Omit => {}
            Choice::Image => match out.last_mut() {
                Some((Choice::Image, ids)) => ids.push(l.id),
                _ => out.push((Choice::Image, vec![l.id])),
            },
            Choice::Vector => out.push((Choice::Vector, vec![l.id])),
        }
    }
    out
}

/// The file's warnings: how many layers went in as images or were left out.
fn notes(rows: &[Row]) -> Vec<String> {
    let images = rows.iter().filter(|r| r.effective == Choice::Image).count();
    let omitted = rows.iter().filter(|r| r.effective == Choice::Omit).count();
    let mut w = Vec::new();
    if images > 0 {
        w.push(if images == 1 { "1 layer was written as an image".into() } else { format!("{images} layers were written as images") });
    }
    if omitted > 0 {
        w.push(if omitted == 1 { "1 layer was left out".into() } else { format!("{omitted} layers were left out") });
    }
    w
}

/// SVG of `doc` with `choices` (see [`rows`]), in document pixels.
pub fn export_svg_with(doc: &Document, choices: &HashMap<LayerId, Choice>) -> Result<ExportResult, IoError> {
    let baked = crate::hr_width_export::baked(doc); // fork(vector-tools): variable-width strokes as outlines
    let opened = open_board(baked.as_ref());
    let doc = opened.as_ref();
    mode_supported(doc)?;
    let rows = rows(doc, Format::Svg, choices);
    let eff = effective(&rows);
    let mut svg = Svg { doc, defs: String::new(), body: String::new(), next: 0 };
    for (kind, ids) in runs(doc, &eff) {
        match kind {
            Choice::Image => svg.image(&ids, &eff)?,
            _ => {
                for id in &ids {
                    if let Some(l) = doc.layers.iter().find(|l| l.id == *id) {
                        svg.layer(l, 1);
                    }
                }
            }
        }
    }
    if svg.body.is_empty() {
        return Err(IoError::Unsupported("nothing to export: every layer is left out or empty".into()));
    }
    let (w, h) = (doc.size.width, doc.size.height);
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = writeln!(s, r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">"#);
    if !svg.defs.is_empty() {
        let _ = write!(s, "  <defs>\n{}  </defs>\n", svg.defs);
    }
    s.push_str(&svg.body);
    s.push_str("</svg>\n");
    Ok(ExportResult { bytes: s.into_bytes(), warnings: notes(&rows) })
}

/// [`export_svg_with`] with the default choices (vector where it can be, else image).
pub fn export_svg(doc: &Document) -> Result<ExportResult, IoError> {
    export_svg_with(doc, &HashMap::new())
}

// ---- Illustrator (.ai = PDF) -----------------------------------------------------------------

fn pdf_layers(layers: &[Layer], out: &mut String, faded: &mut bool) {
    for l in layers.iter().filter(|l| l.visible) {
        if l.opacity * l.fill_opacity < 1.0 {
            *faded = true;
        }
        match &l.content {
            // fork(smart-objects-io, artboards): an artboard clips its contents and paints its background
            LayerContent::Group(g) if g.artboard.is_some() => {
                let Some(ab) = &g.artboard else { continue };
                let r = ab.rect;
                let (w, h) = (r.width(), r.height());
                let _ = writeln!(out, "q\n{} {} {w} {h} re W n", r.x0, r.y0);
                if let Some([cr, cg, cb, ca]) = ab.background.rgba() {
                    if ca < 1.0 {
                        *faded = true;
                    }
                    let _ = writeln!(out, "{cr} {cg} {cb} rg\n{} {} {w} {h} re f", r.x0, r.y0);
                }
                pdf_layers(&g.children, out, faded);
                out.push_str("Q\n");
            }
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

/// Illustrator (`.ai`, a PDF page) of `doc` with `choices`: the image layers as one picture
/// under the vectors.
pub fn export_ai_with(doc: &Document, choices: &HashMap<LayerId, Choice>, ctl: &photocraft_raster::Interrupt) -> Result<ExportResult, IoError> {
    let baked = crate::hr_width_export::baked(doc); // fork(vector-tools): variable-width strokes as outlines
    let opened = open_board(baked.as_ref());
    let doc = opened.as_ref();
    mode_supported(doc)?;
    let rows = rows(doc, Format::Ai, choices);
    let eff = effective(&rows);
    let vectors: Vec<Layer> = doc.layers.iter().filter(|l| l.visible && eff.get(&l.id) == Some(&Choice::Vector)).cloned().collect();
    let has_image = rows.iter().any(|r| r.effective == Choice::Image);
    if vectors.is_empty() && !has_image {
        return Err(IoError::Unsupported("nothing to export: every layer is left out".into()));
    }
    let image = if has_image {
        let d = only(doc, &eff, &[Choice::Image]);
        let (w, h) = (doc.size.width, doc.size.height);
        let data = rgba8(&d, photocraft_geom::Rect::new(0, 0, w as i32, h as i32));
        // Over white paper: a PDF image has no transparency here.
        let mut rgb8 = Vec::with_capacity(data.len() / 4 * 3);
        for px in data.chunks(4) {
            let a = f32::from(px[3]) / 255.0;
            for c in &px[..3] {
                rgb8.push((f32::from(*c) * a + 255.0 * (1.0 - a)).round() as u8);
            }
        }
        Some((w, h, rgb8))
    } else {
        None
    };
    let mut ops = String::new();
    let mut faded = false;
    pdf_layers(&vectors, &mut ops, &mut faded);
    let bytes = crate::pdf::hr_vector_page(doc, image, &ops, ctl)?;
    let mut w = notes(&rows);
    if faded {
        w.push("Illustrator export writes vector shapes at full opacity".into());
    }
    Ok(ExportResult { bytes, warnings: w })
}

/// [`export_ai_with`] with the default choices.
pub fn export_ai(doc: &Document, ctl: &photocraft_raster::Interrupt) -> Result<ExportResult, IoError> {
    export_ai_with(doc, &HashMap::new(), ctl)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_shape_with_a_live_effect_exports_as_an_image() {
        let mut l = photocraft_doc::Layer::new("s", photocraft_doc::LayerContent::Shape(photocraft_doc::ShapeLayer::default()));
        assert!(super::image_reason(&l).is_none(), "{:?}", super::image_reason(&l));
        let mut live = photocraft_doc::SmartObject::live();
        live.smart_filters.push(photocraft_doc::SmartFilter {
            command: "filter.blur.gaussianBlur".into(),
            params: serde_json::json!({"radius": 4.0}),
            blend: photocraft_color::BlendMode::Normal,
            opacity: 1.0,
            visible: true,
        });
        l.effects.live = Some(Box::new(live));
        assert!(super::image_reason(&l).is_some());
    }

    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(super::base64(b"Man"), "TWFu");
        assert_eq!(super::base64(b"Ma"), "TWE=");
        assert_eq!(super::base64(b"M"), "TQ==");
    }
}
