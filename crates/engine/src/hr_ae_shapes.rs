//! fork(smart-objects-io): copied vector layers as an After Effects shape plan (UPSTREAM.md › Copy vector
//! art for After Effects).
//!
//! Edit › Copy of vector layers adds this JSON to the clipboard as `Imagine.AEShapes`, next to the
//! PNG, SVG and PDF other apps read. Magnus's Vector Paste panel for After Effects
//! (highresno/vector-paste, `lib/plan.js`) builds it as native shape layers: one AE layer per
//! copied layer (a Vector layer's shapes become groups), names, stacking, live rectangles and
//! ellipses, gradients and inside/outside strokes kept. Coordinates are relative to the top-left
//! of the artboard the art came from, so its centre lands on the comp centre.
//!
//! Format `imagine-ae-shapes` version 1. Change it here and in `lib/plan.js` together.

use photocraft_doc::effects::GradientStyle;
use photocraft_doc::{
    BlendMode, Document, Fill, FillRule, Layer, LayerContent, LineCap, LineJoin, LiveShape, Path, PathOp, ShapeLayer, ShapeStroke, StrokeAlign,
};
use photocraft_io::hr_vector_export::{gradient_frame, gradient_line, rgb};
use serde_json::{Value, json};

pub const FORMAT: &str = "imagine-ae-shapes";
pub const VERSION: u32 = 1;
/// The clipboard format name the panel reads.
pub const CLIPBOARD_FORMAT: &str = "Imagine.AEShapes";

/// Deepest group nesting written.
const MAX_DEPTH: usize = 32;
/// Tolerance in px when path operations are merged into plain outlines.
const MERGE_TOLERANCE: f64 = 0.1;

/// Where the art came from: name and rect `[x, y, w, h]` in document pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Board {
    pub name: String,
    pub rect: [f64; 4],
}

impl Board {
    /// The artboard holding the layer at `path` in `doc`, else the whole canvas.
    pub fn of(doc: &Document, path: &[usize]) -> Board {
        let mut layers = &doc.layers;
        for &i in path {
            let Some(l) = layers.get(i) else { break };
            if let LayerContent::Group(g) = &l.content {
                if let Some(ab) = &g.artboard {
                    let r = ab.rect;
                    return Board { name: l.name.clone(), rect: [f64::from(r.x0), f64::from(r.y0), f64::from(r.width()), f64::from(r.height())] };
                }
                layers = &g.children;
            } else {
                break;
            }
        }
        Board { name: doc.name.clone(), rect: [0.0, 0.0, f64::from(doc.size.width), f64::from(doc.size.height)] }
    }
}

/// The plan for `layers` (bottom first, as in a document) of `doc`, as JSON bytes.
pub fn plan(doc: &Document, layers: &[Layer], board: &Board) -> Vec<u8> {
    let w = Writer { doc, origin: (board.rect[0], board.rect[1]) };
    let mut out = Vec::new();
    for l in layers.iter().rev().filter(|l| l.visible) {
        // An artboard copied whole: its layers are the AE layers.
        if let LayerContent::Group(g) = &l.content
            && g.artboard.is_some()
        {
            out.extend(g.children.iter().rev().filter(|c| c.visible).filter_map(|c| w.layer(c)));
            continue;
        }
        out.extend(w.layer(l));
    }
    let v = json!({
        "format": FORMAT,
        "version": VERSION,
        "source": "Imagine",
        "artboard": { "name": board.name, "width": board.rect[2], "height": board.rect[3] },
        "layers": out,
    });
    serde_json::to_vec(&v).unwrap_or_default()
}

struct Writer<'a> {
    doc: &'a Document,
    origin: (f64, f64),
}

impl Writer<'_> {
    /// One AE layer: a group's shapes become its items, a lone shape is an item of its own.
    fn layer(&self, l: &Layer) -> Option<Value> {
        let mut skipped = Vec::new();
        skipped_on(l, &mut skipped);
        let items: Vec<Value> = match &l.content {
            LayerContent::Group(g) => self.items(&g.children, 1, &mut skipped),
            LayerContent::Shape(sh) => self.shape(l, sh, 100.0, &mut skipped).into_iter().collect(),
            _ => Vec::new(),
        };
        if items.is_empty() {
            return None;
        }
        skipped.sort();
        skipped.dedup();
        let opacity = if l.is_group() { pct(l.opacity * l.fill_opacity) } else { 100.0 };
        Some(json!({ "name": l.name, "opacity": opacity, "items": items, "skipped": skipped }))
    }

    /// Items for `children` (bottom first), top first.
    fn items(&self, children: &[Layer], depth: usize, skipped: &mut Vec<String>) -> Vec<Value> {
        if depth > MAX_DEPTH {
            return Vec::new();
        }
        children.iter().rev().filter(|c| c.visible).filter_map(|c| self.item(c, depth, skipped)).collect()
    }

    fn item(&self, l: &Layer, depth: usize, skipped: &mut Vec<String>) -> Option<Value> {
        skipped_on(l, skipped);
        match &l.content {
            LayerContent::Group(g) => {
                let items = self.items(&g.children, depth + 1, skipped);
                (!items.is_empty()).then(|| json!({ "type": "group", "name": l.name, "opacity": pct(l.opacity * l.fill_opacity), "items": items }))
            }
            LayerContent::Shape(sh) => self.shape(l, sh, pct(l.opacity * l.fill_opacity), skipped),
            _ => None,
        }
    }

    fn shape(&self, l: &Layer, sh: &ShapeLayer, opacity: f64, skipped: &mut Vec<String>) -> Option<Value> {
        let fill = sh.fill.as_ref().and_then(|f| self.paint(f, sh, 1.0, skipped));
        let stroke = sh.stroke.as_ref().and_then(|st| self.stroke(st, sh, skipped));
        if fill.is_none() && stroke.is_none() {
            return None;
        }
        if sh.has_soft_mask() {
            skipped.push("Feather".into());
        }
        let geometry = self.geometry(sh, skipped)?;
        Some(json!({ "type": "shape", "name": l.name, "opacity": opacity, "geometry": geometry, "fill": fill, "stroke": stroke }))
    }

    fn geometry(&self, sh: &ShapeLayer, skipped: &mut Vec<String>) -> Option<Value> {
        let (ox, oy) = self.origin;
        if let Some(live) = sh.live.as_ref().filter(|_| !sh.path.inverted) {
            let anchors = anchor_bounds(&sh.path);
            let fits = |r: &[f64; 4]| anchors.is_some_and(|b| near(b.0, r[0]) && near(b.1, r[1]) && near(b.2, r[0] + r[2]) && near(b.3, r[1] + r[3]));
            match live {
                LiveShape::Rect { rect, radii } if fits(rect) && radii.iter().all(|r| near(*r, radii[0])) => {
                    return Some(json!({
                        "kind": "rect",
                        "center": [rect[0] + rect[2] / 2.0 - ox, rect[1] + rect[3] / 2.0 - oy],
                        "size": [rect[2], rect[3]],
                        "roundness": radii[0].max(0.0),
                    }));
                }
                LiveShape::Ellipse { rect } if fits(rect) => {
                    return Some(
                        json!({ "kind": "ellipse", "center": [rect[0] + rect[2] / 2.0 - ox, rect[1] + rect[3] / 2.0 - oy], "size": [rect[2], rect[3]] }),
                    );
                }
                _ => {}
            }
        }
        let mut path = sh.path.clone();
        if path.inverted {
            skipped.push("Inverted path".into());
            path.inverted = false;
        }
        if path.subpaths.iter().any(|sp| !matches!(sp.op, PathOp::Combine | PathOp::Join)) {
            match crate::vector_cmds::bake_path(&path, MERGE_TOLERANCE) {
                Ok(p) => path = p,
                Err(_) => skipped.push("Path operations on open paths".into()),
            }
        }
        let paths: Vec<Value> = path
            .subpaths
            .iter()
            .filter(|sp| !sp.knots.is_empty())
            .filter(|sp| sp.knots.iter().all(|k| [k.anchor, k.in_ctrl, k.out_ctrl].iter().all(|p| p.x.is_finite() && p.y.is_finite())))
            .map(|sp| {
                let v: Vec<[f64; 2]> = sp.knots.iter().map(|k| [k.anchor.x - ox, k.anchor.y - oy]).collect();
                let i: Vec<[f64; 2]> = sp.knots.iter().map(|k| [k.in_ctrl.x - k.anchor.x, k.in_ctrl.y - k.anchor.y]).collect();
                let o: Vec<[f64; 2]> = sp.knots.iter().map(|k| [k.out_ctrl.x - k.anchor.x, k.out_ctrl.y - k.anchor.y]).collect();
                json!({ "closed": sp.closed, "vertices": v, "inTangents": i, "outTangents": o })
            })
            .collect();
        if paths.is_empty() {
            return None;
        }
        let rule = if path.fill_rule == FillRule::EvenOdd { "evenodd" } else { "nonzero" };
        Some(json!({ "kind": "path", "fillRule": rule, "paths": paths }))
    }

    /// Paint, with `opacity` (0-1) on top of the paint's own.
    fn paint(&self, f: &Fill, sh: &ShapeLayer, opacity: f32, skipped: &mut Vec<String>) -> Option<Value> {
        let (ox, oy) = self.origin;
        match f {
            Fill::Solid(c) => {
                let a = c.alpha.clamp(0.0, 1.0) * opacity;
                (a > 0.0).then(|| json!({ "type": "solid", "color": rgb(c), "opacity": pct(a) }))
            }
            Fill::Gradient { style, .. } => {
                let mut g = f.clone();
                if let Fill::Gradient { style: s, .. } = &mut g {
                    *s = match style {
                        GradientStyle::Linear | GradientStyle::Radial => *style,
                        GradientStyle::Diamond => {
                            skipped.push("Diamond gradient (now radial)".into());
                            GradientStyle::Radial
                        }
                        _ => {
                            skipped.push("Angle or reflected gradient (now linear)".into());
                            GradientStyle::Linear
                        }
                    };
                }
                let line = gradient_line(&g, gradient_frame(self.doc, f, sh))?;
                let stops: Vec<Value> = line.stops.iter().map(|(p, c, a)| json!({ "offset": p, "color": c, "opacity": a })).collect();
                Some(json!({
                    "type": if line.radial { "radial" } else { "linear" },
                    "start": [line.start.0 - ox, line.start.1 - oy],
                    "end": [line.end.0 - ox, line.end.1 - oy],
                    "opacity": pct(opacity),
                    "stops": stops,
                }))
            }
            Fill::Pattern { .. } => {
                skipped.push("Pattern (now grey)".into());
                Some(json!({ "type": "solid", "color": [0.5, 0.5, 0.5], "opacity": pct(opacity) }))
            }
        }
    }

    fn stroke(&self, st: &ShapeStroke, sh: &ShapeLayer, skipped: &mut Vec<String>) -> Option<Value> {
        let w = f64::from(st.width);
        if w.is_nan() || w <= 0.0 {
            return None;
        }
        let paint = self.paint(&st.paint, sh, st.opacity.clamp(0.0, 1.0), skipped)?;
        let dashes: Vec<f64> = st.dashes.iter().map(|d| f64::from(*d) * w).filter(|d| d.is_finite()).collect();
        if dashes.len() > 6 {
            skipped.push("Dash pattern past 3 dashes".into());
        }
        Some(json!({
            "paint": paint,
            "width": w,
            "cap": match st.cap { LineCap::Butt => "butt", LineCap::Round => "round", LineCap::Square => "square" },
            "join": match st.join { LineJoin::Miter => "miter", LineJoin::Round => "round", LineJoin::Bevel => "bevel" },
            "miterLimit": f64::from(st.miter_limit).clamp(1.0, 100.0),
            "dashes": dashes,
            "dashOffset": f64::from(st.dash_offset) * w,
            "align": match st.align { StrokeAlign::Center => "center", StrokeAlign::Inside => "inside", StrokeAlign::Outside => "outside" },
        }))
    }
}

/// What on `l` itself After Effects won't get (listed in the panel's warning line).
fn skipped_on(l: &Layer, out: &mut Vec<String>) {
    if l.effects.enabled && !l.effects.items.is_empty() {
        out.push("Layer effects".into());
    }
    if l.effects.live.as_ref().is_some_and(|sm| sm.smart_filters.iter().any(|f| f.visible && !photocraft_doc::is_vector_filter(f))) {
        out.push("Effects".into());
    }
    if l.mask.is_some() || l.vector_mask.is_some() {
        out.push("Mask".into());
    }
    if l.blend != BlendMode::Normal && l.blend != BlendMode::PassThrough {
        out.push("Blend mode".into());
    }
    if l.clipped {
        out.push("Clipping mask".into());
    }
}

fn pct(v: f32) -> f64 {
    if v.is_finite() { (f64::from(v.clamp(0.0, 1.0)) * 1000.0).round() / 10.0 } else { 100.0 }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.01
}

/// Bounds of the anchors only: a live rectangle's or ellipse's anchors touch its rect exactly.
fn anchor_bounds(path: &Path) -> Option<(f64, f64, f64, f64)> {
    let mut it = path.subpaths.iter().flat_map(|s| s.knots.iter()).map(|k| k.anchor);
    let f = it.next()?;
    Some(it.fold((f.x, f.y, f.x, f.y), |b, p| (b.0.min(p.x), b.1.min(p.y), b.2.max(p.x), b.3.max(p.y))))
}

#[cfg(test)]
#[path = "hr_ae_shapes_tests.rs"]
mod tests;
