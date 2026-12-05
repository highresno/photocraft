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
}
