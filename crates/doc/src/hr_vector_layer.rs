//! fork(vector-layers): what marks a layer group as a Vector layer (UPSTREAM.md › Vector layers). The one test
//! for it, shared by the engine (`photocraft_engine::hr_vector_layer`, which makes and fills
//! Vector layers) and PSD export, so both always agree on what a Vector layer is.

use crate::Layer;

/// The XMP attribute that marks a group as a Vector layer.
pub const MARK: &str = "hrphoto:layerType=\"vector\"";

/// The marker packet a new Vector layer carries.
pub const PACKET: &str = concat!(
    "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">",
    "<rdf:Description rdf:about=\"\" xmlns:hrphoto=\"https://github.com/highresno/photocraft/ns/1.0/\" hrphoto:layerType=\"vector\"/>",
    "</rdf:RDF></x:xmpmeta>"
);

/// Whether `layer` is a Vector layer: a group carrying [`MARK`].
pub fn is_vector_layer(layer: &Layer) -> bool {
    layer.is_group() && layer.xmp.as_deref().is_some_and(|x| x.contains(MARK))
}
