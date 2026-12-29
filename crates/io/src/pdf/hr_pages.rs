//! fork(smart-objects-io): artboard pages with sharp vectors and real text (UPSTREAM.md › Fixes from the
//! full app test).
//!
//! Every Imagine document has an artboard, and the original writes artboard pages as one picture.
//! Here a page is drawn in order: vector shapes as paths, type as outlines with selectable text over
//! them, and everything else (pixels, Smart Objects, effects, masks) as pictures with transparency,
//! each no larger than what it covers. A layer that depends on what is under it (an adjustment, a
//! blend mode, a knockout) joins everything under it into the page's one opaque picture, so the page
//! always looks like the canvas. [`parts`] splits a board, [`page`] draws the parts.

use std::collections::{BTreeSet, HashSet};
use std::fmt::Write as _;

use photocraft_color::{BlendMode, Color, ColorMode, PixelFormat};
use photocraft_doc::comps::ArtboardBackground;
use photocraft_doc::{Document, Fill, FillRule, Layer, LayerContent, LayerId, LineCap, LineJoin, PathOp, ShapeLayer, ShapeStroke, StrokeAlign};
use photocraft_geom::Rect;

use super::hr_ink::Ink;
use super::{selection, text};
use crate::IoError;

/// A picture with transparency on a page (`/Pa<n>`): 8-bit samples and alpha.
pub(super) struct Patch {
    pub width: u32,
    pub height: u32,
    pub channels: usize,
    pub data: Vec<u8>,
    /// Empty: nothing shows through.
    pub alpha: Vec<u8>,
}

/// What a page's own drawing operators refer to.
#[derive(Default)]
pub(super) struct Extras {
    pub patches: Vec<Patch>,
    /// Opacities used, in 1/1000 (`/HA<n>` sets both fill and stroke).
    states: BTreeSet<u16>,
    /// Shading dictionaries (`/Sh<n>`).
    shadings: Vec<String>,
}

impl Extras {
    /// Whether anything on the page is see-through.
    pub fn transparent(&self) -> bool {
        !self.states.is_empty() || self.patches.iter().any(|p| !p.alpha.is_empty())
    }

    /// The page's extra `/ExtGState` entries.
    pub fn states(&self) -> String {
        self.states.iter().fold(String::new(), |mut s, a| {
            let v = f32::from(*a) / 1000.0;
            let _ = write!(s, "/HA{a} << /ca {v} /CA {v} >> ");
            s
        })
    }

    /// The page's `/Shading` resource, or nothing.
    pub fn shadings(&self) -> String {
        if self.shadings.is_empty() {
            return String::new();
        }
        let list = self.shadings.iter().enumerate().fold(String::new(), |mut s, (i, d)| {
            let _ = write!(s, "/Sh{i} {d} ");
            s
        });
        format!("/Shading << {list}>> ")
    }

    /// `gs` for `alpha`, or nothing when opaque.
    fn opacity(&mut self, alpha: f32) -> String {
        let a = (alpha.clamp(0.0, 1.0) * 1000.0).round() as u16;
        if a >= 1000 {
            return String::new();
        }
        self.states.insert(a);
        format!("/HA{a} gs\n")
    }
}

/// One thing on the page, bottom to top.
enum Draw<'a> {
    Shape(&'a Layer, &'a ShapeLayer),
    Text(&'a Layer, text::PreparedText<'a>),
    /// Drawn as pixels.
    Pixels,
}

struct Unit<'a> {
    ids: Vec<LayerId>,
    draw: Draw<'a>,
    /// Whether it looks the same without what is under it.
    alone: bool,
}

/// An artboard split into what is drawn how.
pub(super) struct Parts<'a> {
    board: &'a Layer,
    units: Vec<Unit<'a>>,
    /// How many of the bottom units are the page's one opaque picture.
    under: usize,
}

impl Parts<'_> {
    /// Joins everything up to the topmost see-through thing into the opaque picture under the page,
    /// for a file that may hold nothing see-through.
    pub fn flatten(&mut self, doc: &Document, ink: &Ink, font: &selection::SelectionFont) {
        let solid = |u: &Unit<'_>| match &u.draw {
            Draw::Shape(l, sh) => {
                let mut extras = Extras::default();
                shape_ops(doc, l, sh, ink, &mut extras).is_some() && !extras.transparent()
            }
            Draw::Text(l, t) => alpha(l) >= 1.0 && text::ops_in(t, ink, font).is_some(),
            Draw::Pixels => false,
        };
        self.under = self.units.iter().rposition(|u| !solid(u)).map_or(0, |i| i + 1).max(self.under);
    }

    pub fn texts(&self) -> impl Iterator<Item = &str> {
        self.units.iter().skip(self.under).filter_map(|u| match &u.draw {
            Draw::Text(_, t) => Some(t.text()),
            _ => None,
        })
    }
}

/// Whether the layer's own switches change nothing but its opacity.
fn plain(l: &Layer) -> bool {
    !l.clipped
        && l.mask.is_none()
        && l.vector_mask.is_none()
        && l.excluded_channels == 0
        && l.blend_if == Default::default()
        && l.advanced == Default::default()
        && l.video.is_none()
        && l.frame.is_none()
        && !(l.effects.enabled && !l.effects.items.is_empty())
        && !l.effects.live.as_ref().is_some_and(|sm| sm.smart_filters.iter().any(|f| f.visible && !photocraft_doc::is_vector_filter(f)))
}

fn alpha(l: &Layer) -> f32 {
    (l.opacity * l.fill_opacity).clamp(0.0, 1.0)
}

/// Whether `l` looks the same whatever is under it.
fn alone(l: &Layer) -> bool {
    let normal = l.blend == BlendMode::Normal && l.excluded_channels == 0 && l.blend_if == Default::default() && l.advanced == Default::default();
    match &l.content {
        LayerContent::Adjustment(_) => false,
        LayerContent::Smart(_) if crate::hr_vector_export::is_effect_layer(l) => false,
        LayerContent::Group(g) if l.blend == BlendMode::PassThrough => {
            l.excluded_channels == 0 && l.blend_if == Default::default() && l.advanced == Default::default() && g.children.iter().filter(|c| c.visible).all(alone)
        }
        _ => normal,
    }
}

/// A group that only holds its layers together: its layers are drawn one by one.
fn only_holds(l: &Layer) -> bool {
    matches!(&l.content, LayerContent::Group(g) if g.artboard.is_none()) && plain(l) && alpha(l) >= 1.0 && matches!(l.blend, BlendMode::Normal | BlendMode::PassThrough)
}

fn split<'a>(layers: &'a [Layer], doc: &Document, letters: &mut BTreeSet<char>, out: &mut Vec<Unit<'a>>) {
    let mut i = 0;
    while let Some(l) = layers.get(i) {
        // The layers clipped to this one are drawn with it.
        let clipped = layers.iter().skip(i + 1).take_while(|c| c.clipped).count();
        i += 1 + clipped;
        if !l.visible {
            continue;
        }
        if clipped == 0
            && only_holds(l)
            && let LayerContent::Group(g) = &l.content
        {
            // A Normal group blends its layers among themselves first: only the same when none
            // of them looks at what is under it.
            if l.blend == BlendMode::PassThrough || g.children.iter().filter(|c| c.visible).all(alone) {
                split(&g.children, doc, letters, out);
                continue;
            }
        }
        let ids = layers.iter().skip(i - 1 - clipped).take(1 + clipped).map(|l| l.id).collect();
        let vector = clipped == 0 && plain(l) && l.blend == BlendMode::Normal;
        let draw = match &l.content {
            LayerContent::Shape(sh) if vector && shape_fits(sh, alpha(l), doc.mode) => Draw::Shape(l, sh),
            LayerContent::Text(t) if vector => match text::prepare(t, doc.mode, doc.resolution_dpi) {
                // The selectable text's one font holds 255 different characters.
                Some(p) if letters.union(&t.text.chars().collect()).count() <= 255 => {
                    letters.extend(t.text.chars());
                    Draw::Text(l, p)
                }
                _ => Draw::Pixels,
            },
            _ => Draw::Pixels,
        };
        out.push(Unit { ids, draw, alone: alone(l) });
    }
}

/// Splits artboard `board` of `doc` (`letters`: the characters earlier pages' text uses).
pub(super) fn parts<'a>(doc: &Document, board: &'a Layer, letters: &mut BTreeSet<char>) -> Parts<'a> {
    let mut units = Vec::new();
    if let LayerContent::Group(g) = &board.content {
        split(&g.children, doc, letters, &mut units);
    }
    // Something set on the board itself changes every layer in it.
    let whole = !plain(board) || alpha(board) < 1.0 || !matches!(board.blend, BlendMode::Normal | BlendMode::PassThrough);
    let blended = if whole { units.len() } else { units.iter().rposition(|u| !u.alone).map_or(0, |i| i + 1) };
    let under = blended + units.iter().skip(blended).take_while(|u| matches!(u.draw, Draw::Pixels)).count();
    Parts { board, units, under }
}

fn channels(mode: ColorMode) -> Option<usize> {
    match mode {
        ColorMode::Rgb => Some(3),
        ColorMode::Grayscale => Some(1),
        ColorMode::Cmyk => Some(4),
        _ => None,
    }
}

/// The one opacity of a gradient's stops, when they share it.
fn even_alpha(g: &crate::hr_vector_export::GradientLine) -> Option<f32> {
    let a = g.stops.first()?.2;
    g.stops.iter().all(|s| (s.2 - a).abs() < 1e-3).then_some(a)
}

const UNIT_FRAME: (f64, f64, f64, f64) = (0.0, 0.0, 1.0, 1.0);

/// Whether `sh` at `opacity` can be paths that look the same.
fn shape_fits(sh: &ShapeLayer, opacity: f32, mode: ColorMode) -> bool {
    if sh.has_soft_mask() || sh.path.inverted || sh.path.subpaths.iter().any(|sp| !matches!(sp.op, PathOp::Combine | PathOp::Join)) {
        return false;
    }
    if sh.path.subpaths.iter().flat_map(|sp| &sp.knots).any(|k| ![k.anchor, k.in_ctrl, k.out_ctrl].iter().all(|p| p.x.is_finite() && p.y.is_finite())) {
        return false;
    }
    let fill_ok = match &sh.fill {
        None | Some(Fill::Solid(_)) => true,
        Some(f @ Fill::Gradient { .. }) => mode == ColorMode::Rgb && crate::hr_vector_export::gradient_line(f, UNIT_FRAME).is_some_and(|g| even_alpha(&g).is_some()),
        Some(_) => false,
    };
    let Some(st) = sh.stroke.as_ref().filter(|s| s.width > 0.0) else { return fill_ok };
    // Fill and stroke fade as one: where they overlap, two see-through paths would show twice.
    let as_one = opacity >= 1.0 || sh.fill.is_none();
    // Inside and outside are a double stroke clipped by the path: only clear for one closed outline.
    let side = st.align == StrokeAlign::Center || (sh.path.subpaths.len() == 1 && sh.path.subpaths.iter().all(|s| s.closed));
    fill_ok && as_one && side && st.validate().is_ok() && !st.has_widths() && matches!(st.paint, Fill::Solid(_))
}

fn path_ops(sh: &ShapeLayer) -> String {
    let mut path = String::new();
    for sp in sh.path.subpaths.iter().filter(|sp| sp.knots.len() >= 2) {
        let Some(first) = sp.knots.first() else { continue };
        let _ = writeln!(path, "{} {} m", first.anchor.x, first.anchor.y);
        for s in sp.segments() {
            let _ = writeln!(path, "{} {} {} {} {} {} c", s[1].x, s[1].y, s[2].x, s[2].y, s[3].x, s[3].y);
        }
        if sp.closed {
            path.push_str("h\n");
        }
    }
    path
}

fn stroke_style(st: &ShapeStroke, width: f32) -> String {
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
    let dashes: Vec<String> = st.dashes.iter().map(|d| (d * st.width).to_string()).collect();
    format!("{width} w {cap} J {join} j {} M\n[{}] {} d\n", st.miter_limit.max(1.0), dashes.join(" "), st.dash_offset * st.width)
}

/// A PDF shading dictionary for `g` (its opacity left out).
fn shading(g: &crate::hr_vector_export::GradientLine, ink: &Ink) -> String {
    let mut stops: Vec<(f32, [f32; 3])> = g.stops.iter().map(|s| (s.0.clamp(0.0, 1.0), s.1)).collect();
    if let Some(first) = stops.first().copied() {
        stops.insert(0, (0.0, first.1));
    }
    if let Some(last) = stops.last().copied() {
        stops.push((1.0, last.1));
    }
    stops.dedup_by(|b, a| a.0 == b.0 && a.1 == b.1);
    let (space, stops) = ink.gradient(stops);
    let steps: Vec<_> = stops.windows(2).filter_map(|w| Some((w.first()?, w.get(1)?))).filter(|(a, b)| b.0 > a.0).collect();
    let functions: Vec<String> = steps.iter().map(|(a, b)| format!("<< /FunctionType 2 /Domain [0 1] /C0 [{}] /C1 [{}] /N 1 >>", a.1, b.1)).collect();
    let bounds: Vec<String> = steps.iter().skip(1).map(|(a, _)| a.0.to_string()).collect();
    let encode = vec!["0 1"; steps.len()].join(" ");
    let ((x0, y0), (x1, y1)) = (g.start, g.end);
    let (kind, coords) = if g.radial { (3, format!("{x0} {y0} 0 {x0} {y0} {}", (x1 - x0).hypot(y1 - y0))) } else { (2, format!("{x0} {y0} {x1} {y1}")) };
    format!(
        "<< /ShadingType {kind} /ColorSpace {space} /Coords [{coords}] /Extend [true true] /Function << /FunctionType 3 /Domain [0 1] /Functions [{}] /Bounds [{}] /Encode [{encode}] >> >>",
        functions.join(" "),
        bounds.join(" ")
    )
}

/// The operators that draw shape layer `l` in document pixels.
fn shape_ops(doc: &Document, l: &Layer, sh: &ShapeLayer, ink: &Ink, extras: &mut Extras) -> Option<String> {
    let path = path_ops(sh);
    if path.is_empty() {
        return Some(String::new());
    }
    let even = sh.path.fill_rule == FillRule::EvenOdd;
    let opacity = alpha(l);
    let mut out = String::new();
    match &sh.fill {
        Some(Fill::Solid(c)) => {
            let _ = write!(out, "q\n{}{}{path}{}\nQ\n", extras.opacity(c.alpha * opacity), ink.color_ops(c, false)?, if even { "f*" } else { "f" });
        }
        Some(f @ Fill::Gradient { .. }) => {
            let g = crate::hr_vector_export::gradient_line(f, crate::hr_vector_export::gradient_frame(doc, f, sh))?;
            let a = extras.opacity(even_alpha(&g)? * opacity);
            let _ = write!(out, "q\n{a}{path}{} n\n/Sh{} sh\nQ\n", if even { "W*" } else { "W" }, extras.shadings.len());
            extras.shadings.push(shading(&g, ink));
        }
        _ => {}
    }
    if let Some(st) = sh.stroke.as_ref().filter(|s| s.width > 0.0)
        && let Fill::Solid(c) = &st.paint
    {
        let _ = write!(out, "q\n{}{}", extras.opacity(c.alpha * st.opacity * opacity), ink.color_ops(c, true)?);
        match st.align {
            StrokeAlign::Center => out.push_str(&stroke_style(st, st.width)),
            StrokeAlign::Inside => {
                let _ = write!(out, "{path}{} n\n{}", if even { "W*" } else { "W" }, stroke_style(st, st.width * 2.0));
            }
            StrokeAlign::Outside => {
                // Everything but the inside: a rectangle far around the shape, cut by its outline.
                let (x0, y0, x1, y1) = sh.path.control_bounds()?;
                let m = f64::from(st.width) * f64::from(st.miter_limit.max(1.0)) * 2.0 + 10.0;
                let _ = write!(out, "{} {} {} {} re\n{path}W* n\n{}", x0 - m, y0 - m, x1 - x0 + 2.0 * m, y1 - y0 + 2.0 * m, stroke_style(st, st.width * 2.0));
            }
        }
        let _ = write!(out, "{path}S\nQ\n");
    }
    Some(out)
}

/// `board` with only the units in `keep` shown.
fn only(board: &Layer, all: &HashSet<LayerId>, keep: &HashSet<LayerId>, background: bool) -> Layer {
    fn walk(l: &mut Layer, all: &HashSet<LayerId>, keep: &HashSet<LayerId>) {
        if all.contains(&l.id) {
            l.visible &= keep.contains(&l.id);
        } else if let LayerContent::Group(g) = &mut l.content {
            g.children.iter_mut().for_each(|c| walk(c, all, keep));
        }
    }
    let mut out = board.clone();
    out.visible = true;
    if let LayerContent::Group(g) = &mut out.content {
        g.children.iter_mut().for_each(|c| walk(c, all, keep));
        if let Some(ab) = g.artboard.as_mut().filter(|_| !background) {
            ab.background = ArtboardBackground::Transparent;
        }
    }
    out
}

/// A drawn page: its opaque picture (if any), the operators over it and what they refer to.
pub(super) struct Drawn {
    /// The picture and the area of it that is the page's.
    pub under: Option<(photocraft_raster::Surface, Rect)>,
    pub ops: String,
}

/// Draws `p` (board rect `rect`, laid out as `sheet`); `one` is a shell document reused for every page.
/// With `flat` ([`Parts::flatten`] went first) nothing is see-through.
pub(super) fn page(
    doc: &Document,
    one: &mut Document,
    p: &Parts<'_>,
    (rect, sheet): (Rect, &super::hr_output::Sheet),
    (font, ink, flat): (&selection::SelectionFont, &Ink, bool),
    extras: &mut Extras,
    ctl: &photocraft_raster::Interrupt,
) -> Result<Drawn, IoError> {
    let all: HashSet<LayerId> = p.units.iter().flat_map(|u| u.ids.iter().copied()).collect();
    let fmt = doc.pixel_format();
    let fmt = PixelFormat::new(fmt.mode, fmt.sample, true);
    let mut render = |units: &[Unit<'_>], background: bool| -> Result<(photocraft_raster::Surface, Rect), IoError> {
        ctl.check().map_err(|_| IoError::Cancelled)?;
        let keep: HashSet<LayerId> = units.iter().flat_map(|u| u.ids.iter().copied()).collect();
        one.layers = vec![only(p.board, &all, &keep, background)];
        sheet.fitted(photocraft_compose::composite_to_surface(one, sheet.image, fmt, None), ctl)
    };
    let background = match &p.board.content {
        LayerContent::Group(g) => g.artboard.as_ref().and_then(|a| a.background.rgba()),
        _ => None,
    };
    let mut ops = String::new();
    // The background is a plain rectangle when nothing blends with it.
    let paint = background.map(|[r, g, b, a]| Color::rgba(r, g, b, a)).and_then(|c| Some((c.alpha, ink.color_ops(&c, false)?))).filter(|(a, _)| !flat || *a >= 1.0);
    let under = if p.under > 0 || (background.is_some() && paint.is_none()) {
        Some(render(p.units.get(..p.under).unwrap_or_default(), true)?)
    } else {
        if let Some((a, color)) = paint {
            let _ = write!(ops, "q\n{}{color}{} {} {} {} re f\nQ\n", extras.opacity(a), rect.x0, rect.y0, rect.width(), rect.height());
        }
        None
    };
    let rest = p.units.get(p.under..).unwrap_or_default();
    let n = channels(doc.mode).unwrap_or(3);
    let mut i = 0;
    while let Some(u) = rest.get(i) {
        // What can't be written after all (a character no selection font takes) becomes pixels.
        let drawn = match &u.draw {
            Draw::Shape(l, sh) => shape_ops(doc, l, sh, ink, extras),
            Draw::Text(l, t) => text::ops_in(t, ink, font).map(|o| format!("q\n{}{o}Q\n", extras.opacity(alpha(l)))),
            Draw::Pixels => None,
        };
        if let Some(o) = drawn {
            ops.push_str(&o);
            i += 1;
            continue;
        }
        let run = 1 + rest.iter().skip(i + 1).take_while(|u| matches!(u.draw, Draw::Pixels)).count();
        let (surface, area) = render(rest.get(i..i + run).unwrap_or_default(), false)?;
        i += run;
        let r = surface.content_bounds().intersect(&area);
        if r.is_empty() {
            continue;
        }
        let to8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        let count = (r.width() as usize).saturating_mul(r.height() as usize);
        let mut patch = Patch { width: r.width(), height: r.height(), channels: n, data: Vec::with_capacity(count.saturating_mul(n)), alpha: Vec::with_capacity(count) };
        super::hr_output::in_bands(&surface, r, |values| {
            for px in values.chunks(fmt.channels().max(1)) {
                patch.data.extend(px.iter().take(n).map(|v| to8(*v)));
                patch.alpha.push(to8(px.last().copied().unwrap_or(1.0)));
            }
        });
        patch.data = ink.bytes(patch.data, n);
        patch.channels = ink.channels(n);
        let _ = write!(ops, "q {} /Pa{} Do Q\n", sheet.picture(r, area), extras.patches.len());
        extras.patches.push(patch);
    }
    Ok(Drawn { under, ops })
}

/// Vector and type layers of `p` that are pixels in the file, by name.
pub(super) fn pixelated(p: &Parts<'_>) -> Vec<String> {
    fn names(l: &Layer, out: &mut Vec<String>) {
        match &l.content {
            LayerContent::Group(g) => g.children.iter().filter(|c| c.visible).for_each(|c| names(c, out)),
            LayerContent::Shape(_) | LayerContent::Text(_) => out.push(l.name.clone()),
            _ => {}
        }
    }
    let ids: HashSet<LayerId> =
        p.units.iter().enumerate().filter(|(i, u)| *i < p.under || matches!(u.draw, Draw::Pixels)).flat_map(|(_, u)| u.ids.iter().copied()).collect();
    let mut out = Vec::new();
    fn walk(l: &Layer, ids: &HashSet<LayerId>, out: &mut Vec<String>) {
        if ids.contains(&l.id) {
            if l.visible {
                names(l, out);
            }
        } else if let LayerContent::Group(g) = &l.content {
            g.children.iter().for_each(|c| walk(c, ids, out));
        }
    }
    walk(p.board, &ids, &mut out);
    out
}

/// The transparency (`/SMask`) object of `p`.
pub(super) fn mask_object(p: &Patch) -> Vec<u8> {
    if p.alpha.is_empty() {
        return b"null".to_vec();
    }
    super::image_object(p.width, p.height, "/DeviceGray", &p.alpha)
}

/// The picture object of `p`, its transparency in object `mask`.
pub(super) fn patch_object(p: &Patch, colour_space: &str, mask: usize, quality: Option<u8>) -> Vec<u8> {
    let transparency = (!p.alpha.is_empty()).then_some((mask, p.alpha.as_slice()));
    super::hr_ink::picture_object((p.width, p.height), colour_space, (&p.data, p.channels), quality, transparency)
}

/// Puts what was drawn for board `rect` of a page with several into `extras`, and gives the
/// operators for it, cut at the board's edges. `picture` is the board's opaque picture.
pub(super) fn on_spread(sheet: &super::hr_output::Sheet, rect: Rect, picture: Option<(super::PrintImage, Rect)>, ops: &str, extras: &mut Extras) -> String {
    let mut out = format!("q {} {} {} {} re W n\n", rect.x0, rect.y0, rect.width(), rect.height());
    if let Some((im, area)) = picture {
        let _ = write!(out, "q {} /Pa{} Do Q\n", sheet.picture(area, area), extras.patches.len());
        extras.patches.push(Patch { width: im.width, height: im.height, channels: im.channels, data: im.data, alpha: Vec::new() });
    }
    out.push_str(ops);
    out.push_str("Q\n");
    out
}
