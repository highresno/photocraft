//! fork(pixel-effects): live Lens Blur with a depth map (UPSTREAM.md › Live Lens Blur depth).
//!
//! A destructive Lens Blur reads its depth from an alpha channel or the layer mask when it runs
//! (`filters_ext::resolve`, `resolve_in_layer`). A live stage runs inside the stack renderer,
//! which has no session, so the depth image is found here from the document and handed to the
//! filter for the duration of one stage ([`scope`]). The depth's pixels are part of the stack's
//! freshness key ([`stack_key`]), so painting the channel or mask re-renders the blur.

use std::cell::RefCell;
use std::sync::Arc;

use photocraft_algo as algo;
use photocraft_doc::{Document, Layer, LayerId, SmartFilter};
use photocraft_raster::Surface;
use serde_json::Value;

const LENS_BLUR: &str = "filter.blur.lensBlur";

thread_local! {
    static DEPTH: RefCell<Option<Arc<algo::Image>>> = const { RefCell::new(None) };
}

/// The surface stage `f` reads its depth from: an alpha channel, or `owner`'s layer mask.
fn depth_surface<'a>(doc: &'a Document, owner: Option<&'a Layer>, f: &SmartFilter) -> Option<&'a Surface> {
    if f.command != LENS_BLUR {
        return None;
    }
    match f.params.get("depthMap").and_then(Value::as_str)? {
        "channel" => crate::edit_menu_cmds::channel_mask(doc, f.params.get("depthChannel")?),
        "layerMask" => owner.and_then(|l| l.mask.as_ref()).map(|m| &m.surface),
        _ => None,
    }
}

/// Stage `f`'s depth image over the canvas, when it has one.
/// fork(pixel-effects): or a Displace's map from its source layer (hr_displace_source).
pub(crate) fn depth_for(doc: &Document, owner: Option<&Layer>, f: &SmartFilter) -> Option<Arc<algo::Image>> {
    depth_surface(doc, owner, f).map(|s| Arc::new(algo::Image::read(s, doc.bounds()))).or_else(|| crate::cmd::hr_displace_source::map_for(doc, owner, f))
}

/// Restores the previous depth when dropped.
pub(crate) struct Scope(Option<Arc<algo::Image>>);

impl Drop for Scope {
    fn drop(&mut self) {
        let prev = self.0.take();
        DEPTH.with(|d| *d.borrow_mut() = prev);
    }
}

/// Hands `depth` to the filters run until the returned guard drops (on this thread).
pub(crate) fn scope(depth: Option<Arc<algo::Image>>) -> Scope {
    Scope(DEPTH.with(|d| std::mem::replace(&mut *d.borrow_mut(), depth)))
}

/// A Lens Blur without a depth image takes the one in scope.
pub(crate) fn fill(fp: &mut algo::FilterParams) {
    // fork(pixel-effects): a Displace with a source layer takes its map (hr_displace_source).
    if matches!(fp, algo::FilterParams::Displace { .. }) {
        crate::cmd::hr_displace_source::fill(fp, DEPTH.with(|d| d.borrow().clone()));
        return;
    }
    if let algo::FilterParams::LensBlur { depth_map, .. } = fp
        && depth_map.is_none()
    {
        *depth_map = DEPTH.with(|d| d.borrow().clone());
    }
}

/// A fingerprint of every depth image layer `id`'s live stack reads (zeros when none).
pub(crate) fn stack_key(doc: &Document, id: LayerId) -> [u8; 32] {
    let Some(l) = doc.layer(id) else { return [0; 32] };
    let Some(sm) = l.effects.live.as_deref() else { return [0; 32] };
    let mut h = blake3::Hasher::new();
    let mut any = false;
    for f in sm.smart_filters.iter().filter(|f| f.visible) {
        if let Some(k) = crate::cmd::hr_displace_source::key(doc, Some(l), f) {
            any = true;
            h.update(&k);
        }
        if let Some(s) = depth_surface(doc, Some(l), f) {
            any = true;
            h.update(s.default_bytes());
            let mut tiles: Vec<_> = s.tiles().collect();
            tiles.sort_by_key(|(c, _)| (c.ty, c.tx));
            for (c, t) in tiles {
                h.update(&c.tx.to_le_bytes());
                h.update(&c.ty.to_le_bytes());
                h.update(&t.bytes());
            }
        }
    }
    if any { *h.finalize().as_bytes() } else { [0; 32] }
}

/// `a` and `b` as one fingerprint (`a` alone when `b` is all zeros).
/// fork(live-effects): the depth stage `f` reads, as a fingerprint for its stage key, so a
/// partial re-render (hr_incremental) never reuses a result from another depth.
pub(crate) fn filter_depth_key(doc: &Document, owner: Option<&Layer>, f: &SmartFilter) -> Option<[u8; 32]> {
    if let Some(k) = crate::cmd::hr_displace_source::key(doc, owner, f) {
        return Some(k);
    }
    let s = depth_surface(doc, owner, f)?;
    let mut h = blake3::Hasher::new();
    h.update(s.default_bytes());
    let mut tiles: Vec<_> = s.tiles().collect();
    tiles.sort_by_key(|(c, _)| (c.ty, c.tx));
    for (c, t) in tiles {
        h.update(&c.tx.to_le_bytes());
        h.update(&c.ty.to_le_bytes());
        h.update(&t.bytes());
    }
    Some(*h.finalize().as_bytes())
}

pub(crate) fn mix(a: [u8; 32], b: [u8; 32]) -> [u8; 32] {
    if b == [0; 32] {
        return a;
    }
    let mut h = blake3::Hasher::new();
    h.update(&a);
    h.update(&b);
    *h.finalize().as_bytes()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    fn shown(s: &Session) -> Vec<f32> {
        let st = s.active().unwrap();
        let l = st.doc.layer(st.active_layer.unwrap()).unwrap();
        l.surface().unwrap().read_region(photocraft_geom::Rect::new(0, 0, 64, 64))
    }

    /// A live Lens Blur reading its depth from an alpha channel: a black (far) channel blurs at
    /// focal distance 255, and painting the channel white brings everything into focus, live.
    #[test]
    fn live_lens_blur_follows_its_depth_channel() {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 64, "height": 64, "background": "white"})).unwrap();
        s.execute("layer.new.layer", json!({})).unwrap();
        for x in (0..64).step_by(8) {
            s.execute("select.rect", json!({"x": x, "y": 0, "width": 4, "height": 64})).unwrap();
            s.execute("edit.fill", json!({"contents": "color", "color": "#000000"})).unwrap();
        }
        s.execute("select.deselect", json!({})).unwrap();
        let sharp = shown(&s);
        s.execute("channel.new", json!({"name": "Depth", "fill": "black"})).unwrap();
        s.execute("channel.target", json!({"channel": "composite"})).unwrap();
        s.execute("filter.blur.lensBlur", json!({"radius": 6, "depthMap": "channel", "depthChannel": "Depth", "focalDistance": 255})).unwrap();
        let id = s.active().unwrap().active_layer.unwrap();
        assert!(s.active().unwrap().doc.layer(id).unwrap().effects.live.is_some(), "the blur is live");
        assert_ne!(shown(&s), sharp, "far depth blurs");
        s.execute("edit.fill", json!({"contents": "color", "color": "#FFFFFF", "target": {"channel": 0}})).unwrap();
        let back = shown(&s);
        let diff = sharp.iter().zip(&back).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        assert!(diff < 0.02, "a white depth channel puts it all in focus again ({diff})");
    }
}
