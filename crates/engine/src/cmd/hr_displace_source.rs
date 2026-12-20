//! fork(pixel-effects): a live Displace that reads its map from another layer (UPSTREAM.md › Distort effects).
//!
//! Displace's `sourceLayer` names a layer of the same document. The live stack renderer has no
//! session, so the map is rendered here from the document, over the owner's artboard (so the map
//! lines up 1:1 with what it moves), and handed to the filter for one stage through
//! `hr_live_depth`'s scope. Transparent parts of the source count as mid-grey (no shift). The
//! source's pixels are part of the stage's freshness key ([`key`]), so painting the source layer
//! re-renders the Displace: the link is live. A hidden source layer still works (a map layer is
//! usually hidden). A source that is the owner itself or a group holding it is ignored.

use std::sync::Arc;

use photocraft_algo as algo;
use photocraft_doc::{Document, Layer, LayerId, SmartFilter};
use serde_json::Value;

const DISPLACE: &str = "filter.distort.displace";
/// The param naming the source layer (a layer id).
pub(crate) const SOURCE_LAYER: &str = "sourceLayer";

/// The layer stage `f` (of `owner`) reads its map from, when it is a Displace with a usable source.
fn source<'a>(doc: &'a Document, owner: Option<&Layer>, f: &SmartFilter) -> Option<&'a Layer> {
    if f.command != DISPLACE {
        return None;
    }
    let id = LayerId(f.params.get(SOURCE_LAYER).and_then(Value::as_u64)?);
    let src = doc.layer(id)?;
    if let Some(o) = owner {
        if o.id == id {
            return None;
        }
        // A group that holds the owner would read its own result.
        if let (Some(sp), Some(op)) = (doc.path_of(id), doc.path_of(o.id))
            && op.starts_with(&sp)
        {
            return None;
        }
    }
    Some(src)
}

/// Stage `f`'s map rendered from its source layer, when it has one.
pub(crate) fn map_for(doc: &Document, owner: Option<&Layer>, f: &SmartFilter) -> Option<Arc<algo::Image>> {
    let src = source(doc, owner, f)?;
    let rect = owner.map_or_else(|| crate::artboard_cmds::hr_canvas::area(doc), |o| crate::artboard_cmds::hr_canvas::layer_rect(doc, o.id));
    if rect.is_empty() {
        return None;
    }
    let buf = if src.visible {
        photocraft_compose::render_layer_in(doc, src, rect)
    } else {
        let mut shown = src.clone();
        shown.visible = true;
        photocraft_compose::render_layer_in(doc, &shown, rect)
    };
    if buf.rect.is_empty() {
        return None;
    }
    // Straight alpha over mid-grey: where the source is empty nothing moves.
    let data = buf.px.iter().flat_map(|p| [0, 1, 2].map(|c| p[c] * p[3] + 0.5 * (1.0 - p[3]))).collect();
    Some(Arc::new(algo::Image { rect: buf.rect, ch: 3, data }))
}

/// A fingerprint of stage `f`'s source layer, so a partial or full re-render never reuses a
/// result made from older source pixels.
pub(crate) fn key(doc: &Document, owner: Option<&Layer>, f: &SmartFilter) -> Option<[u8; 32]> {
    let src = source(doc, owner, f)?;
    let mut h = blake3::Hasher::new();
    h.update(&src.id.0.to_le_bytes());
    // Its pixels, masks and settings by tile address (no pixel reads), as a group's children are
    // fingerprinted, and its own live Effects' render.
    let one = Layer::group("", vec![src.clone()]);
    h.update(&crate::fx_layer_cmds::group_fingerprint(&one).0);
    if let Some(sm) = src.effects.live.as_deref() {
        h.update(serde_json::to_string(&sm.smart_filters).unwrap_or_default().as_bytes());
        if let Some(c) = &sm.cache {
            let mut tiles: Vec<_> = c.tiles().collect();
            tiles.sort_by_key(|(c, _)| (c.ty, c.tx));
            for (c, t) in tiles {
                h.update(&c.tx.to_le_bytes());
                h.update(&c.ty.to_le_bytes());
                h.update(&(Arc::as_ptr(t) as usize as u64).to_le_bytes());
            }
        }
    }
    Some(*h.finalize().as_bytes())
}

/// A Displace with a source layer takes the map in scope, over any map it carries.
pub(crate) fn fill(fp: &mut algo::FilterParams, map: Option<Arc<algo::Image>>) {
    if let (algo::FilterParams::Displace { map: m, .. }, Some(map)) = (fp, map) {
        *m = Some(map);
    }
}

/// Displace params `params` with the image file at `path` as its map, kept inside the effect (the
/// file can move or go; the document keeps working): no source layer, the file's name in
/// `mapName` for the form. Properties' Browse… writes these with `layer.smartFilter.setParams`.
pub fn with_file(params: &Value, path: &str) -> crate::Result<Value> {
    let map = crate::filters_ext::map_from_path(path, None)?.ok_or_else(|| crate::EngineError::Other("the displacement map is empty".into()))?;
    let mut clean = photocraft_io::smart_map::displace_without_map(params);
    if let Some(o) = clean.as_object_mut() {
        for k in [SOURCE_LAYER, "mapPath", "mapDocument", "mapLayer", "mapName"] {
            o.remove(k);
        }
    }
    let mut out = photocraft_io::smart_map::displace_embed_map(&clean, &map)
        .ok_or_else(|| crate::EngineError::Other("Displace: the displacement map is too large to keep in the effect".into()))?;
    let name = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if let Some(o) = out.as_object_mut() {
        o.insert("mapName".into(), Value::String(name));
    }
    Ok(out)
}
