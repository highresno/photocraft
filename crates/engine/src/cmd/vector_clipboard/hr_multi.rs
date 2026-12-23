//! fork(smart-objects-io): Paste copied vector art with several shapes, groups and clip paths as Shape or Path.
//!
//! Upstream accepted only one ungrouped shape (Shape) or shapes with one fill rule (Path). Copied
//! logos usually hold several letters, often in a group and under an artboard-sized clip path.
//! Here: neighbouring shapes with the same look join into one shape layer (compound subpaths), a
//! clip path that cuts nothing is dropped, a real one becomes the layer's vector mask, group
//! opacity and blending move onto the layers, and anything that is not a shape (embedded images,
//! rasterised effects) comes along as a pixel layer. Several layers land in one group.

use photocraft_doc::{BlendMode, Document, Fill, FillRule, Group, Layer, LayerContent, Path, PathOp, ShapeLayer, Subpath, VectorMask};

use super::bad;
use crate::Result;

/// Deeper than any SVG import produces; bounds the recursion on hostile documents.
const MAX_DEPTH: usize = 256;
/// How far (px) a shape may reach past a rectangular clip that still counts as cutting nothing.
const CLIP_SLACK: f64 = 0.5;

struct Piece {
    name: String,
    shape: ShapeLayer,
    opacity: f32,
    blend: BlendMode,
    clips: Vec<Path>,
}

enum Item {
    Shape(Box<Piece>),
    Other(Box<Layer>),
}

/// The pasted art, bottom first.
fn collect(layers: &[Layer], opacity: f32, blend: BlendMode, clips: &[Path], depth: usize, out: &mut Vec<Item>) -> Result<()> {
    if depth > MAX_DEPTH {
        return Err(bad("the copied art is nested too deeply"));
    }
    for layer in layers {
        if !layer.visible {
            continue;
        }
        let opacity = opacity * layer.opacity * layer.fill_opacity;
        let blend = if matches!(layer.blend, BlendMode::Normal | BlendMode::PassThrough) { blend } else { layer.blend };
        let mut clips = clips.to_vec();
        if let Some(mask) = layer.vector_mask.as_ref().filter(|m| m.enabled && !m.path.is_empty())
            && !cuts_nothing(&mask.path, layer)
        {
            clips.push(mask.path.clone());
        }
        match &layer.content {
            LayerContent::Group(group) => collect(&group.children, opacity, blend, &clips, depth + 1, out)?,
            LayerContent::Shape(shape) if layer.mask.is_none() && !layer.clipped && layer.effects.items.is_empty() && !shape.path.is_empty() => {
                out.push(Item::Shape(Box::new(Piece { name: layer.name.clone(), shape: shape.clone(), opacity, blend, clips })));
            }
            _ => {
                let mut other = layer.duplicate();
                other.opacity = opacity.clamp(0.0, 1.0);
                other.fill_opacity = 1.0;
                other.blend = blend;
                other.vector_mask = combined(&clips).map(VectorMask::new);
                out.push(Item::Other(Box::new(other)));
            }
        }
    }
    Ok(())
}

/// Whether `clip` is an axis-aligned rectangle around everything in `layer` (an artboard or page
/// clip), so leaving it out changes nothing.
fn cuts_nothing(clip: &Path, layer: &Layer) -> bool {
    let [sub] = clip.subpaths.as_slice() else { return false };
    if clip.inverted || !sub.closed || sub.knots.len() < 4 || sub.knots.len() > 5 {
        return false;
    }
    let corner = |k: &photocraft_doc::Knot| k.in_ctrl == k.anchor && k.out_ctrl == k.anchor;
    let n = sub.knots.len();
    let straight = (0..n).all(|i| {
        let (Some(a), Some(b)) = (sub.knots.get(i), sub.knots.get((i + 1) % n)) else { return false };
        corner(a) && ((a.anchor.x - b.anchor.x).abs() < 1e-6 || (a.anchor.y - b.anchor.y).abs() < 1e-6)
    });
    let (Some(c), Some(inner)) = (clip.control_bounds(), content_bounds(layer, 0)) else { return false };
    straight && inner.0 >= c.0 - CLIP_SLACK && inner.1 >= c.1 - CLIP_SLACK && inner.2 <= c.2 + CLIP_SLACK && inner.3 <= c.3 + CLIP_SLACK
}

/// Bounds of the shapes in `layer`, strokes included; `None` when it holds anything else.
fn content_bounds(layer: &Layer, depth: usize) -> Option<(f64, f64, f64, f64)> {
    if depth > MAX_DEPTH {
        return None;
    }
    match &layer.content {
        LayerContent::Shape(shape) => {
            let b = shape.path.control_bounds()?;
            let r = shape.stroke.as_ref().map_or(0.0, |s| f64::from(s.reach_width()) * f64::from(s.miter_limit.max(1.0)));
            Some((b.0 - r, b.1 - r, b.2 + r, b.3 + r))
        }
        LayerContent::Group(group) => {
            let mut all: Option<(f64, f64, f64, f64)> = None;
            for child in &group.children {
                let b = content_bounds(child, depth + 1)?;
                all = Some(all.map_or(b, |a| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))));
            }
            all
        }
        _ => None,
    }
}

/// Nested clips as one path: the first, then each further one intersected.
fn combined(clips: &[Path]) -> Option<Path> {
    let (first, rest) = clips.split_first()?;
    let mut path = first.clone();
    for clip in rest {
        for (i, sub) in clip.subpaths.iter().enumerate() {
            let op = if i == 0 { PathOp::Intersect } else { PathOp::Join };
            path.subpaths.push(Subpath { op, ..sub.clone() });
        }
    }
    Some(path)
}

/// A one-subpath shape fills the same under either fill rule (letters and logos don't cross
/// themselves), so it can join a run with the other rule.
fn rule_free(path: &Path) -> bool {
    path.subpaths.len() == 1
}

/// Appends `from`'s subpaths as their own shape components.
fn append(to: &mut Path, from: &Path) {
    for (i, sub) in from.subpaths.iter().enumerate() {
        let op = if i == 0 && sub.op == PathOp::Join { PathOp::Combine } else { sub.op };
        to.subpaths.push(Subpath { op, ..sub.clone() });
    }
}

struct Run {
    piece: Piece,
    count: usize,
    rule_fixed: bool,
}

impl Run {
    fn new(piece: Piece) -> Self {
        let rule_fixed = !rule_free(&piece.shape.path);
        Run { piece, count: 1, rule_fixed }
    }

    /// Joins `next` when the result looks the same as the two separate layers.
    fn join(&mut self, next: &Piece) -> bool {
        let (a, b) = (&self.piece, next);
        let solid = |f: &Option<Fill>| matches!(f, None | Some(Fill::Solid(_)));
        let rules_ok = a.shape.path.fill_rule == b.shape.path.fill_rule || rule_free(&b.shape.path) || !self.rule_fixed;
        let same = solid(&a.shape.fill)
            && a.shape.fill == b.shape.fill
            && a.shape.stroke == b.shape.stroke
            && a.shape.live.is_none()
            && b.shape.live.is_none()
            && (a.shape.density, a.shape.feather) == (b.shape.density, b.shape.feather)
            && !a.shape.path.inverted
            && !b.shape.path.inverted
            && a.opacity == b.opacity
            && a.blend == b.blend
            && a.clips == b.clips
            && rules_ok;
        if !same {
            return false;
        }
        if !rule_free(&b.shape.path) && !self.rule_fixed {
            self.piece.shape.path.fill_rule = b.shape.path.fill_rule;
            self.rule_fixed = true;
        }
        append(&mut self.piece.shape.path, &b.shape.path);
        self.count += 1;
        true
    }

    fn into_layer(self) -> Layer {
        let Run { piece, count, .. } = self;
        let mut shape = piece.shape;
        // Re-rendered on landing (`adapt_copies` refreshes vector caches).
        shape.cache = None;
        shape.psd_raw = None;
        let name = if count == 1 && !piece.name.is_empty() { piece.name } else { "Pasted Shape".to_string() };
        let mut layer = Layer::new(name, LayerContent::Shape(shape));
        layer.opacity = piece.opacity.clamp(0.0, 1.0);
        layer.blend = piece.blend;
        layer.vector_mask = combined(&piece.clips).map(VectorMask::new);
        layer
    }
}

/// Shape mode: the art as shape layers (one when it all looks alike), wrapped in a group when
/// there are several.
pub(super) fn shape_layer(doc: &Document) -> Result<Layer> {
    let mut items = Vec::new();
    collect(&doc.layers, 1.0, BlendMode::Normal, &[], 0, &mut items)?;
    if !items.iter().any(|i| matches!(i, Item::Shape(_))) {
        return Err(bad("the copied art has no vector shapes to make a Shape layer from; paste it as Pixels or Smart Object"));
    }
    let mut layers = Vec::new();
    let mut run: Option<Run> = None;
    for item in items {
        match item {
            Item::Shape(piece) => {
                if !run.as_mut().is_some_and(|r| r.join(&piece)) {
                    layers.extend(run.take().map(Run::into_layer));
                    run = Some(Run::new(*piece));
                }
            }
            Item::Other(layer) => {
                layers.extend(run.take().map(Run::into_layer));
                layers.push(*layer);
            }
        }
    }
    layers.extend(run.map(Run::into_layer));
    if layers.len() == 1
        && let Some(layer) = layers.pop()
    {
        return Ok(layer);
    }
    Ok(Layer::new("Pasted Shapes", LayerContent::Group(Group { children: layers, expanded: true, artboard: None, frame_stroke: None })))
}

/// Path mode: every shape outline in one path. Clipping and pixel parts can't be part of a path
/// and are reported in `warnings`.
pub(super) fn path(doc: &Document, warnings: &mut Vec<String>) -> Result<Path> {
    let mut items = Vec::new();
    collect(&doc.layers, 1.0, BlendMode::Normal, &[], 0, &mut items)?;
    let mut result = Path::default();
    let mut rule: Option<FillRule> = None;
    let (mut clipped, mut other, mut mixed) = (false, false, false);
    for item in &items {
        match item {
            Item::Shape(piece) => {
                let p = &piece.shape.path;
                if !rule_free(p) {
                    match rule {
                        None => rule = Some(p.fill_rule),
                        Some(r) if r != p.fill_rule => mixed = true,
                        Some(_) => {}
                    }
                }
                clipped |= !piece.clips.is_empty();
                append(&mut result, p);
            }
            Item::Other(_) => other = true,
        }
    }
    if result.is_empty() {
        return Err(bad("the copied art has no vector outlines to make a path from; paste it as Pixels or Smart Object"));
    }
    result.fill_rule = rule.unwrap_or_default();
    if clipped {
        warnings.push("Paste: clip paths were left out of the path".to_string());
    }
    if other {
        warnings.push("Paste: parts that are not vector shapes were left out of the path".to_string());
    }
    if mixed {
        warnings.push("Paste: the shapes used different fill rules; the path uses the first".to_string());
    }
    Ok(result)
}

/// Vector mode: every shape as its own object in a Vector layer (`hr_vector_layer`), the way
/// Illustrator keeps them. Pixel parts land beside it, all in a group when there are any.
pub(super) fn vector_layer(doc: &Document) -> Result<Layer> {
    let mut items = Vec::new();
    collect(&doc.layers, 1.0, BlendMode::Normal, &[], 0, &mut items)?;
    if !items.iter().any(|i| matches!(i, Item::Shape(_))) {
        return Err(bad("the copied art has no vector shapes to make a Vector layer from; paste it as a Smart Object"));
    }
    let mut layers: Vec<Layer> = Vec::new();
    let mut shapes: Vec<Layer> = Vec::new();
    let flush = |shapes: &mut Vec<Layer>, layers: &mut Vec<Layer>| {
        if !shapes.is_empty() {
            let mut vector = crate::hr_vector_layer::new_layer("Pasted Vector");
            if let Some(children) = vector.children_mut() {
                children.append(shapes);
            }
            layers.push(vector);
        }
    };
    for item in items {
        match item {
            Item::Shape(piece) => shapes.push(Run::new(*piece).into_layer()),
            Item::Other(layer) => {
                flush(&mut shapes, &mut layers);
                layers.push(*layer);
            }
        }
    }
    flush(&mut shapes, &mut layers);
    if layers.len() == 1
        && let Some(layer) = layers.pop()
    {
        return Ok(layer);
    }
    Ok(Layer::new("Pasted SVG", LayerContent::Group(Group { children: layers, expanded: true, artboard: None, frame_stroke: None })))
}

/// The shape layers in `layer`, at any depth.
pub(super) fn shapes_in(layer: &Layer) -> Vec<&Layer> {
    let mut out = Vec::new();
    let mut stack = vec![(layer, 0usize)];
    while let Some((l, depth)) = stack.pop() {
        match &l.content {
            LayerContent::Shape(_) => out.push(l),
            LayerContent::Group(g) if depth < MAX_DEPTH => stack.extend(g.children.iter().map(|c| (c, depth + 1))),
            _ => {}
        }
    }
    out
}
