//! fork: Vector layers (UPSTREAM.md › Vector layers). A Vector layer is a layer group marked in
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

/// Whether a layer that holds `id` (a group or Vector layer around it) is selected.
pub fn ancestor_selected(st: &crate::DocState, id: LayerId) -> bool {
    let Some(path) = st.doc.path_of(id) else { return false };
    (1..path.len()).any(|n| path.get(..n).and_then(|p| st.doc.layer_at(p)).is_some_and(|l| st.is_layer_selected(l.id)))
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
        pts.windows(2).filter_map(|w| Some((*w.first()?, *w.get(1)?))).chain(closing).any(|(a, b)| seg(a, b) <= tol) || (pts.len() == 1 && pts.first().is_some_and(|a| seg(*a, *a) <= tol))
    })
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
}
