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
    if changed && see_through(doc, &d) {
        // An Adjustment Layer replaces what is below; one that makes parts transparent (Color to
        // Alpha) lets the layers below show again once it is a picture on top of them.
        hide_below(doc, &mut d.layers, 0);
    }
    changed.then_some(d)
}

/// Whether `baked` is less transparent somewhere than `doc`.
fn see_through(doc: &Document, baked: &Document) -> bool {
    let fmt = photocraft_color::PixelFormat::new(doc.pixel_format().mode, photocraft_color::SampleType::U8, true);
    let (a, b) = (crate::file_cmds::flattened(doc, fmt), crate::file_cmds::flattened(baked, fmt));
    let n = fmt.channels().max(1);
    let r = doc.bounds();
    (r.y0..r.y1).step_by(4).any(|y| {
        let row = photocraft_geom::Rect::new(r.x0, y, r.x1, y.saturating_add(1));
        let (a, b) = (a.read_region(row), b.read_region(row));
        a.chunks_exact(n).zip(b.chunks_exact(n)).any(|(p, q)| p.last().zip(q.last()).is_some_and(|(p, q)| q - p > 0.02))
    })
}

/// Hides the layers under each plain Adjustment Layer: its picture holds all of them.
fn hide_below(doc: &Document, layers: &mut [Layer], depth: usize) {
    if depth > 256 {
        return;
    }
    let plain = |l: &Layer| {
        l.visible && l.opacity >= 1.0 && l.blend == photocraft_color::BlendMode::Normal && !l.clipped && l.mask.is_none() && l.vector_mask.is_none()
    };
    let top = layers.iter().rposition(|l| plain(l) && doc.layer(l.id).is_some_and(super::is_effect_layer));
    for (i, l) in layers.iter_mut().enumerate() {
        if top.is_some_and(|t| i < t) && l.visible {
            let shown = doc.layer(l.id).cloned();
            l.visible = false;
            if let Some(shown) = shown {
                photocraft_io::hr_keep_layer(doc, &shown, l);
            }
        } else if let Some(ch) = l.children_mut() {
            hide_below(doc, ch, depth + 1);
        }
    }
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
