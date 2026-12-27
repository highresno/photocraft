//! fork(live-effects, smart-objects-io): Photo's own layer kept inside a PSD (UPSTREAM.md › Live Effects).
//!
//! Photoshop can't show a layer whose effects and filters run in free order, so PSD export writes
//! such a layer as the pixels it shows (`psd_export/document.rs` `bake_live_filters`). So that
//! nothing is lost for Photo, the layer as Photo has it (type, vector or Smart Object content,
//! masks, the effect stack and each effect's mask) also goes into the layer record, as a private
//! tagged block holding a one-layer `.pcraft` document. Photoshop ignores the block. When Photo
//! opens the file again, the layer comes back, unless the written pixels or effects were changed
//! in another app since: then the PSD's layer is kept and a warning says so.

use photocraft_doc::{Document, Layer, LayerContent};
use photocraft_geom::Rect;
use photocraft_raster::Surface;

/// The tagged block's key.
pub(crate) const KEY: [u8; 4] = *b"phLy";
const MAGIC: &[u8; 8] = b"PHOTOLY1";
/// [`MAGIC`] of a layer the export itself hid ([`hide`]): it shows again here.
const MAGIC_HIDDEN: &[u8; 8] = b"PHOTOLYH";
/// Largest block read back: the `.pcraft` loader enforces its own limits inside it.
const MAX_BLOCK: usize = 1 << 31;

/// The fingerprint of what a layer record shows: its pixels (8-bit, transparent pixels left out,
/// so a writer's or reader's transparent margin doesn't matter) and its layer effects list.
fn fingerprint(pixels: Option<&Surface>, effects: &[photocraft_doc::Effect]) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    if let Some(s) = pixels {
        let b = s.content_bounds();
        let n = s.channels().max(1);
        let alpha = s.format().alpha;
        let q = |v: f32| if v.is_finite() { (v.clamp(0.0, 1.0) * 255.0).round() as u8 } else { 0 };
        for y in b.y0..b.y1 {
            let row = s.read_region(Rect::new(b.x0, y, b.x1, y.saturating_add(1)));
            for (i, px) in row.chunks_exact(n).enumerate() {
                if alpha && px.last().is_some_and(|a| q(*a) == 0) {
                    continue;
                }
                h.update(&(b.x0.saturating_add(i as i32)).to_le_bytes());
                h.update(&y.to_le_bytes());
                for v in px {
                    h.update(&[q(*v)]);
                }
            }
        }
    }
    h.update(serde_json::to_string(effects).unwrap_or_default().as_bytes());
    *h.finalize().as_bytes()
}

/// The pixels a layer record holds: a pixel layer's, or a smart object's rendered ones.
fn record_pixels(l: &Layer) -> Option<&Surface> {
    match &l.content {
        LayerContent::Raster(s) => Some(s),
        LayerContent::Smart(sm) => sm.cache.as_ref(),
        _ => None,
    }
}

/// The block that keeps `original` (as Photo has it, in `doc`) inside `written`, the layer PSD
/// export writes in its place. `None` when it can't be encoded (the export then goes on without
/// it, as before).
pub(crate) fn embed(doc: &Document, original: &Layer, written: &Layer) -> Option<([u8; 4], std::sync::Arc<Vec<u8>>)> {
    let mut keep = original.clone();
    keep.psd_blocks.retain(|(k, _)| *k != KEY);
    let mut mini = Document::new(original.name.clone(), doc.size, doc.mode, doc.depth);
    mini.global_light = doc.global_light;
    mini.patterns = doc.patterns.clone();
    mini.layers = vec![keep];
    let bytes = photocraft_format::save_to_bytes(&mini, &photocraft_format::SaveOptions::default()).ok()?;
    let mut out = Vec::with_capacity(bytes.len().saturating_add(40));
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&fingerprint(record_pixels(written), &written.effects.items));
    out.extend_from_slice(&bytes);
    Some((KEY, std::sync::Arc::new(out)))
}

/// Marks the block of a layer the export hides although `original` shows (an Adjustment Layer's
/// picture above holds it), so it comes back shown. A block already there is kept.
pub(crate) fn hide(doc: &Document, original: &Layer, written: &mut Layer) {
    written.visible = false;
    let block = written.psd_blocks.iter().position(|(k, _)| *k == KEY).map(|i| written.psd_blocks.remove(i));
    let Some((_, data)) = block.or_else(|| embed(doc, original, written)) else { return };
    let mut out = MAGIC_HIDDEN.to_vec();
    out.extend_from_slice(data.get(MAGIC.len()..).unwrap_or_default());
    written.psd_blocks.push((KEY, std::sync::Arc::new(out)));
}

/// The ZIP bundle without what a PSD writer padded the block with: an odd-length block came back
/// a byte longer, and a ZIP reader wants its end record last.
fn zip_only(b: &[u8]) -> &[u8] {
    let Some(at) = b.windows(4).rposition(|w| w == b"PK\x05\x06") else { return b };
    let comment = b.get(at.saturating_add(20)..at.saturating_add(22)).map_or(0, |c| usize::from(u16::from_le_bytes([c[0], c[1]])));
    let end = at.saturating_add(22).saturating_add(comment);
    b.get(..end).unwrap_or(b)
}

/// Put Photo's own layers back in a PSD that Photo wrote ([`embed`]). Returns warnings.
pub(crate) fn restore(doc: &mut Document) -> Vec<String> {
    let mut warnings = Vec::new();
    let mut patterns = Vec::new();
    restore_in(&mut doc.layers, &mut doc.channels, &mut patterns, &mut warnings, 0);
    for p in patterns {
        if !doc.patterns.iter().any(|q| q.id == p.id) {
            doc.patterns.push(p);
        }
    }
    warnings
}

fn restore_in(layers: &mut [Layer], channels: &mut Vec<photocraft_doc::AlphaChannel>, patterns: &mut Vec<photocraft_doc::Pattern>, warnings: &mut Vec<String>, depth: usize) {
    if depth > 256 {
        return;
    }
    for l in layers.iter_mut() {
        if let Some(ch) = l.children_mut() {
            restore_in(ch, channels, patterns, warnings, depth + 1);
        }
        let Some(i) = l.psd_blocks.iter().position(|(k, _)| *k == KEY) else { continue };
        let (_, data) = l.psd_blocks.remove(i);
        let data = data.as_slice();
        let hidden = data.get(..MAGIC.len()) == Some(MAGIC_HIDDEN.as_slice());
        if data.len() > MAX_BLOCK || data.len() < MAGIC.len() + 32 || !(hidden || data.get(..MAGIC.len()) == Some(MAGIC.as_slice())) {
            continue;
        }
        let Some(want) = data.get(MAGIC.len()..MAGIC.len() + 32) else { continue };
        if fingerprint(record_pixels(l), &l.effects.items).as_slice() != want {
            warnings.push(format!("layer \"{}\" was changed in another app, so its Photo effects were not restored", l.name));
            continue;
        }
        let Some(pcraft) = data.get(MAGIC.len() + 32..).map(zip_only) else { continue };
        let mut mini = match photocraft_format::load_from_bytes(pcraft) {
            Ok(m) => m,
            Err(e) => {
                warnings.push(format!("layer \"{}\": its Photo effects could not be read ({e})", l.name));
                continue;
            }
        };
        if mini.layers.len() != 1 {
            continue;
        }
        let Some(mut back) = mini.layers.pop() else { continue };
        // What the other app can change on the record itself stays as it is now.
        back.id = l.id;
        back.name = std::mem::take(&mut l.name);
        back.visible = l.visible || hidden;
        back.opacity = l.opacity;
        back.fill_opacity = l.fill_opacity;
        back.blend = l.blend;
        back.clipped = l.clipped;
        patterns.append(&mut mini.patterns);
        channels.append(&mut mini.channels); // masks of other frames (UPSTREAM.md › No animation)
        *l = back;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_color::{ColorMode, SampleType};
    use photocraft_doc::Size;

    fn layer_with(px: [f32; 4]) -> Layer {
        let mut s = Surface::new(photocraft_color::PixelFormat::RGBA32F);
        s.write_pixel(3, 4, &px);
        Layer::new("a", LayerContent::Raster(s))
    }

    #[test]
    fn a_kept_layer_comes_back_unless_the_record_changed() {
        let doc = Document::new("d", Size::new(16, 16), ColorMode::Rgb, SampleType::U8);
        let mut original = layer_with([0.1, 0.2, 0.3, 1.0]);
        original.name = "photo".into();
        let written = layer_with([0.5, 0.5, 0.5, 1.0]);
        let (key, block) = embed(&doc, &original, &written).unwrap();
        // Untouched: the original returns, under the record's name.
        let mut d = doc.clone();
        let mut rec = written.clone();
        rec.name = "renamed".into();
        rec.psd_blocks.push((key, block.clone()));
        d.layers = vec![rec];
        assert!(restore(&mut d).is_empty());
        assert_eq!(d.layers[0].name, "renamed");
        assert_eq!(d.layers[0].surface().unwrap().rgba(3, 4), original.surface().unwrap().rgba(3, 4));
        // Painted over elsewhere: the record stays, with a warning.
        let mut d = doc.clone();
        let mut rec = layer_with([0.9, 0.5, 0.5, 1.0]);
        rec.psd_blocks.push((key, block));
        d.layers = vec![rec];
        assert_eq!(restore(&mut d).len(), 1);
        assert!(d.layers[0].psd_blocks.is_empty());
        assert!((d.layers[0].surface().unwrap().rgba(3, 4)[0] - 0.9).abs() < 1e-6);
    }
}
