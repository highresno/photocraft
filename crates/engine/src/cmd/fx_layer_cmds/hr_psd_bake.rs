//! fork(live-effects): Adjustment Layers Photoshop can't show go to a PSD as the picture they make
//! (UPSTREAM.md › Adjustment Layers replace what is below).
//!
//! An Adjustment Layer of Photoshop's own adjustments is written as Photoshop adjustment layers
//! ([`super::hr_adjust_layers::for_psd`]). Any other (a blur, a glow, a look…) is written as a
//! pixel layer holding its rendered picture, with its name, opacity, blend, mask and clipping, so
//! Photoshop and other apps show what Imagine shows. The Adjustment Layer itself goes along in
//! Imagine's private block, so opening the PSD in Imagine brings it back live.

use photocraft_doc::{Document, Effects, Layer, LayerContent};

/// `doc` with every Adjustment Layer left in it baked to pixels; `None` when it has none.
pub(crate) fn bake(doc: &Document) -> Option<Document> {
    if !super::any(doc) {
        return None;
    }
    let mut d = doc.clone();
    let mut layers = std::mem::take(&mut d.layers);
    let changed = bake_in(doc, &mut layers, 0);
    d.layers = layers;
    changed.then_some(d)
}

fn bake_in(doc: &Document, layers: &mut [Layer], depth: usize) -> bool {
    if depth > 256 {
        return false;
    }
    let mut changed = false;
    for l in layers.iter_mut() {
        if let Some(ch) = l.children_mut() {
            changed |= bake_in(doc, ch, depth + 1);
            continue;
        }
        let LayerContent::Smart(sm) = &l.content else { continue };
        if !super::is_effect(sm) {
            continue;
        }
        // Rendered from scratch: the shown cache may be a rough one, or empty (drawn per tile).
        let fmt = doc.pixel_format();
        let px = match crate::smart_cmds::render(doc, sm) {
            Ok(Some(px)) => px,
            _ => sm.cache.clone().unwrap_or_else(|| photocraft_raster::Surface::new(fmt)),
        };
        let mut written = l.clone();
        written.content = LayerContent::Raster(px);
        written.effects = Effects { enabled: true, ..Default::default() };
        written.locks.position = false;
        photocraft_io::hr_keep_layer(doc, l, &mut written);
        *l = written;
        changed = true;
    }
    changed
}

#[cfg(test)]
mod tests {
    use crate::Session;
    use photocraft_doc::LayerContent;
    use serde_json::json;

    #[test]
    fn a_blurring_adjustment_layer_goes_to_a_psd_as_its_picture() {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 40, "height": 40})).unwrap();
        s.execute("layer.new.effectLayer", json!({})).unwrap();
        let fx = s.active().unwrap().active_layer.unwrap();
        s.execute("filter.blur.gaussianBlur", json!({"layer": fx.0, "radius": 2})).unwrap();
        s.edit("fade", |doc, _| {
            doc.layer_mut(fx).unwrap().opacity = 0.5;
            Ok(())
        })
        .unwrap();
        let doc = &s.active().unwrap().doc;
        let out = super::bake(doc).expect("baked");
        let l = out.layer(fx).expect("same layer");
        assert!(matches!(&l.content, LayerContent::Raster(p) if p.tile_count() > 0), "a pixel layer with the picture");
        assert!(l.opacity < 1.0, "keeps its opacity");
        assert!(l.psd_blocks.iter().any(|(k, _)| k == b"phLy"), "Imagine's own layer goes along");
    }
}
