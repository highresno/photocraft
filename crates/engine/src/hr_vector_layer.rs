//! fork(vector-layers): Vector layers (UPSTREAM.md › Vector layers). A Vector layer is a layer group marked in
//! its own XMP packet; it holds vector (shape) layers, each with its own fill and stroke, the way
//! one Illustrator layer holds several objects. PSD, PSB and `.pcraft` keep it as a group of shape
//! layers (with the marker), so Photoshop opens it as an ordinary group.
//!
//! While [`set_enabled`] is on (the app turns it on; tests and the CLI leave it off), a new shape
//! layer goes into a Vector layer: into the active one, into the one the active layer is inside,
//! or else into a new Vector layer made around it, all in the same History step.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use photocraft_doc::{Document, Layer, LayerContent, LayerId};

/// The XMP attribute that marks a group as a Vector layer.
const MARK: &str = "hrphoto:layerType=\"vector\"";

/// The marker packet a new Vector layer carries.
const PACKET: &str = concat!(
    "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">",
    "<rdf:Description rdf:about=\"\" xmlns:hrphoto=\"https://github.com/highresno/photocraft/ns/1.0/\" hrphoto:layerType=\"vector\"/>",
    "</rdf:RDF></x:xmpmeta>"
);

static ENABLED: AtomicBool = AtomicBool::new(false);

/// Turn the "new shapes go into Vector layers" rule on or off.
pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

/// Whether `layer` is a Vector layer.
pub fn is_vector_layer(layer: &Layer) -> bool {
    layer.is_group() && layer.xmp.as_deref().is_some_and(|x| x.contains(MARK))
}

/// Whether `layer` shows as "Vector" to Magnus: a Vector layer or a single vector shape layer. The
/// one test for "is this vector?" (COMPONENTS.md); use it instead of repeating the two checks.
pub fn is_vector_kind(layer: &Layer) -> bool {
    matches!(layer.content, photocraft_doc::LayerContent::Shape(_)) || is_vector_layer(layer)
}

/// A new, empty Vector layer named `name` (collapsed in the Layers panel).
pub fn new_layer(name: impl Into<String>) -> Layer {
    let mut l = Layer::group(name, Vec::new());
    if let LayerContent::Group(g) = &mut l.content {
        g.expanded = false;
    }
    l.xmp = Some(Arc::from(PACKET));
    l
}

/// The Vector layer `id` is, or is inside (nearest first).
pub fn owner(doc: &Document, id: LayerId) -> Option<LayerId> {
    let path = doc.path_of(id)?;
    (1..=path.len()).rev().filter_map(|n| path.get(..n).and_then(|p| doc.layer_at(p))).find(|l| is_vector_layer(l)).map(|l| l.id)
}

/// The object `id` belongs to when it sits inside a Vector layer: the child of the innermost
/// Vector layer that holds it (a shape, or a group of shapes as a whole), the way a click in
/// Vector picks an object, never the layer. `None` outside Vector layers, and for a Vector layer
/// itself.
pub fn object_of(doc: &Document, id: LayerId) -> Option<LayerId> {
    let path = doc.path_of(id)?;
    let n = (1..path.len()).rev().find(|n| path.get(..*n).and_then(|p| doc.layer_at(p)).is_some_and(is_vector_layer))?;
    path.get(..=n).and_then(|p| doc.layer_at(p)).map(|l| l.id)
}

/// Whether `layer` is a vector shape whose outline passes within `tol` of document point `p`, so a
/// click near a thin stroke still picks it, as in Vector.
pub fn outline_near(layer: &Layer, p: [f64; 2], tol: f64) -> bool {
    let LayerContent::Shape(sh) = &layer.content else { return false };
    if tol.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) || !p[0].is_finite() || !p[1].is_finite() {
        return false;
    }
    let seg = |a: (f64, f64), b: (f64, f64)| {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = dx * dx + dy * dy;
        let t = if len > 0.0 { (((p[0] - a.0) * dx + (p[1] - a.1) * dy) / len).clamp(0.0, 1.0) } else { 0.0 };
        (a.0 + t * dx - p[0]).hypot(a.1 + t * dy - p[1])
    };
    photocraft_vector::flatten::flatten_path(&sh.path, 0.25).iter().any(|pl| {
        let pts = &pl.pts;
        let closing = if pl.closed { pts.last().zip(pts.first()).map(|(a, b)| (*a, *b)) } else { None };
        pts.windows(2).filter_map(|w| Some((*w.first()?, *w.get(1)?))).chain(closing).any(|(a, b)| seg(a, b) <= tol)
            || (pts.len() == 1 && pts.first().is_some_and(|a| seg(*a, *a) <= tol))
    })
}

/// One layer type for vectors (UPSTREAM.md › One vector layer type): every shape layer lives in
/// a Vector layer. Wraps each shape layer that is not inside one into its own Vector layer, in its
/// place: named after the shape, with the shape's clipping and visibility (its effects, mask,
/// blending and opacity stay on the shape, so it looks the same). A shape that is a clipping base
/// keeps its clipped layers: they clip to the Vector layer, whose pixels are the shape's.
/// Whether anything changed. The app runs it on opened documents and after every edit while
/// [`set_enabled`] is on ([`adopt_loose_if_enabled`]).
pub fn adopt_loose(doc: &mut Document) -> bool {
    if !has_loose(&doc.layers, false) {
        return false;
    }
    adopt_in(&mut doc.layers, false);
    true
}

/// [`adopt_loose`] while the app has turned Vector layers on.
pub(crate) fn adopt_loose_if_enabled(doc: &mut Document) {
    if ENABLED.load(Ordering::Relaxed) {
        adopt_loose(doc);
    }
}

/// Whether a Vector layer holds no shapes (or anything else) any more: nothing but empty groups.
fn is_empty(layer: &Layer) -> bool {
    layer.children().is_some_and(|c| c.iter().all(is_empty))
}

/// Remove Vector layers that `before` had something in and that are now empty (their last shape
/// deleted, cut or moved out), in the same History step. A Vector layer that was already empty
/// (or is new) stays. If the active layer went with it, the layer below it (or above, or its
/// parent) becomes active. Whether anything changed.
pub fn drop_emptied(before: &Document, doc: &mut Document, active: &mut Option<LayerId>) -> bool {
    let had: std::collections::HashSet<LayerId> =
        before.walk().into_iter().map(|(_, _, l)| l).filter(|l| is_vector_layer(l) && !is_empty(l)).map(|l| l.id).collect();
    if had.is_empty() {
        return false;
    }
    let mut changed = false;
    // Innermost first, so a Vector layer left empty by an inner one going is caught too.
    for _ in 0..64 {
        let Some((path, id)) = doc
            .walk()
            .into_iter()
            .filter(|(_, _, l)| had.contains(&l.id) && is_vector_layer(l) && is_empty(l))
            .max_by_key(|(p, _, _)| p.len())
            .map(|(p, _, l)| (p, l.id))
        else {
            break;
        };
        if doc.remove(id).is_none() {
            break;
        }
        changed = true;
        if active.is_some_and(|a| doc.layer(a).is_none()) {
            *active = neighbour(doc, &path);
        }
    }
    changed
}

/// The layer at or next to `path`'s old place: the one below, else above, else the parent.
fn neighbour(doc: &Document, path: &[usize]) -> Option<LayerId> {
    let (idx, parent) = path.split_last()?;
    let siblings: &[Layer] = if parent.is_empty() { &doc.layers } else { doc.layer_at(parent)?.children()? };
    let pick = idx.checked_sub(1).and_then(|i| siblings.get(i)).or_else(|| siblings.get(*idx));
    match pick {
        Some(l) => Some(l.id),
        None if parent.is_empty() => doc.layers.last().map(|l| l.id),
        None => doc.layer_at(parent).map(|l| l.id),
    }
}

/// [`drop_emptied`] while the app has turned Vector layers on.
pub(crate) fn drop_emptied_if_enabled(before: &Document, doc: &mut Document, active: &mut Option<LayerId>) {
    if ENABLED.load(Ordering::Relaxed) {
        drop_emptied(before, doc, active);
    }
}

fn has_loose(layers: &[Layer], inside: bool) -> bool {
    layers.iter().any(|l| match l.children() {
        Some(c) => has_loose(c, inside || is_vector_layer(l)),
        None => !inside && matches!(l.content, LayerContent::Shape(_)),
    })
}

fn adopt_in(layers: &mut [Layer], inside: bool) {
    for slot in layers.iter_mut() {
        let vector = is_vector_layer(slot);
        if let Some(children) = slot.children_mut() {
            adopt_in(children, inside || vector);
            continue;
        }
        if inside || !matches!(slot.content, LayerContent::Shape(_)) {
            continue;
        }
        let mut group = new_layer(slot.name.clone());
        group.clipped = std::mem::take(&mut slot.clipped);
        group.visible = std::mem::replace(&mut slot.visible, true);
        let shape = std::mem::replace(slot, group);
        if let Some(children) = slot.children_mut() {
            children.push(shape);
        }
    }
}

/// Insert a new shape layer: into a Vector layer while the rule is on (see the module docs),
/// else where upstream puts it. Returns the shape layer's id.
pub(crate) fn insert_shape(doc: &mut Document, anchor: Option<LayerId>, layer: Layer) -> LayerId {
    insert_shape_with(doc, anchor, layer, ENABLED.load(Ordering::Relaxed))
}

fn insert_shape_with(doc: &mut Document, anchor: Option<LayerId>, mut layer: Layer, enabled: bool) -> LayerId {
    let place = crate::layer_place::Place::AutoEditable;
    if !enabled || !matches!(layer.content, LayerContent::Shape(_)) {
        return crate::layer_place::insert_new(doc, anchor, layer, place);
    }
    let id = layer.id;
    // The active layer is a Vector layer: on top inside it.
    if let Some(target) = anchor.filter(|a| doc.layer(*a).is_some_and(is_vector_layer))
        && let Some(children) = doc.path_of(target).and_then(|p| doc.layer_at_mut(&p)).and_then(Layer::children_mut)
    {
        layer.clipped = false;
        children.push(layer);
        return id;
    }
    let id = crate::layer_place::insert_new(doc, anchor, layer, place);
    if owner(doc, id).is_some() {
        return id;
    }
    // Wrap the new shape in a new Vector layer, in its place.
    let name = doc.next_layer_name("Vector");
    let Some(slot) = doc.path_of(id).and_then(|p| doc.layer_at_mut(&p)) else { return id };
    let mut group = new_layer(name);
    group.clipped = std::mem::take(&mut slot.clipped);
    let shape = std::mem::replace(slot, group);
    if let Some(children) = slot.children_mut() {
        children.push(shape);
    }
    id
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_doc::ShapeLayer;

    fn shape() -> Layer {
        Layer::new("Rectangle 1", LayerContent::Shape(ShapeLayer::default()))
    }

    #[test]
    fn shapes_gather_in_one_vector_layer() {
        let mut doc = Document::new("v", photocraft_doc::Size::new(100, 100), photocraft_color::ColorMode::Rgb, photocraft_color::SampleType::U8);
        let a = insert_shape_with(&mut doc, None, shape(), true);
        let v = owner(&doc, a).expect("wrapped in a Vector layer");
        let b = insert_shape_with(&mut doc, Some(a), shape(), true);
        assert_eq!(owner(&doc, b), Some(v), "drawn beside a shape inside it: same Vector layer");
        let c = insert_shape_with(&mut doc, Some(v), shape(), true);
        assert_eq!(owner(&doc, c), Some(v), "drawn with the Vector layer active: inside it");
        assert_eq!(doc.layer(v).and_then(Layer::children).map(<[Layer]>::len), Some(3));
    }

    #[test]
    fn loose_shapes_get_their_own_vector_layer() {
        let mut doc = Document::new("v", photocraft_doc::Size::new(100, 100), photocraft_color::ColorMode::Rgb, photocraft_color::SampleType::U8);
        let mut loose = shape();
        loose.clipped = true;
        loose.visible = false;
        let a = loose.id;
        let inside = insert_shape_with(&mut doc, None, shape(), true);
        doc.layers.push(loose);
        let mut nested = shape();
        let b = nested.id;
        nested = Layer::group("G", vec![nested]);
        doc.layers.push(nested);
        assert!(adopt_loose(&mut doc), "two loose shapes");
        let v = owner(&doc, a).expect("wrapped");
        assert_ne!(Some(v), owner(&doc, inside), "a Vector layer of its own");
        assert!(owner(&doc, b).is_some(), "a shape inside an ordinary group too");
        let group = doc.layer(v).expect("Vector layer");
        assert!(group.clipped && !group.visible, "clipping and visibility move to the Vector layer");
        assert!(doc.layer(a).is_some_and(|l| !l.clipped && l.visible));
        assert!(!adopt_loose(&mut doc), "nothing left to wrap");
    }

    #[test]
    fn a_click_inside_a_vector_layer_picks_the_object() {
        let mut doc = Document::new("v", photocraft_doc::Size::new(100, 100), photocraft_color::ColorMode::Rgb, photocraft_color::SampleType::U8);
        let a = insert_shape_with(&mut doc, None, shape(), true);
        let v = owner(&doc, a).expect("in a Vector layer");
        assert_eq!(object_of(&doc, a), Some(a), "a shape right in the layer is the object");
        assert_eq!(object_of(&doc, v), None, "the Vector layer itself is no object");
        let mut inner = shape();
        let leaf = inner.id;
        inner = Layer::group("G", vec![inner]);
        let g = inner.id;
        if let Some(children) = doc.layer_mut(v).and_then(Layer::children_mut) {
            children.push(inner);
        }
        assert_eq!(object_of(&doc, leaf), Some(g), "a shape in a group in the layer: the group");
    }

    #[test]
    fn an_emptied_vector_layer_goes_away() {
        let mut doc = Document::new("v", photocraft_doc::Size::new(100, 100), photocraft_color::ColorMode::Rgb, photocraft_color::SampleType::U8);
        let a = insert_shape_with(&mut doc, None, shape(), true);
        let v = owner(&doc, a).expect("in a Vector layer");
        doc.layers.push(new_layer("Fresh"));
        let before = doc.clone();
        doc.remove(a);
        let mut active = Some(v);
        assert!(drop_emptied(&before, &mut doc, &mut active), "its last shape is gone");
        assert!(doc.layer(v).is_none(), "the emptied Vector layer is removed");
        assert_eq!(doc.layers.len(), 1, "an already empty Vector layer stays");
        assert!(active.is_some_and(|id| doc.layer(id).is_some()), "something live is active");
    }
}
