//! fork(smart-objects-io): sharp type and shapes in a scaled-up Smart Object (UPSTREAM.md › Sharp
//! type and shapes in scaled-up Smart Objects).
//!
//! A Smart Object shows its contents flattened once at 100 % and then placed, so scaling it up
//! magnified the pixels of its type and shapes. When the placement scales up and the contents
//! hold vector layers, the contents are instead resampled to the placement's size, as Image Size
//! does it: type and shapes are drawn again from their vector data, pixel layers are resampled.
//! The place step then divides the placement by that factor.
//!
//! Effects are not run again (Magnus 2026-12-18: speed first). A layer whose Effects list holds
//! only effects drawn around it (Drop Shadow, Outer Glow, an outside Stroke, without masks) keeps
//! them as layer styles, which the compositor draws around the sharp type at the new size; that
//! costs no more than drawing the type. Every other Effects list, an Adjustment Layer that isn't a
//! plain colour change and a nested Smart Object with filters stand in with the picture they
//! already show, magnified like pixels. A nested Smart Object without filters re-renders from its
//! source at the new size, so this applies inside it too.

use photocraft_algo::resample::Resample;
use photocraft_doc::{Document, Effect, Layer, LayerContent, LayerMask, StrokePosition, hr_effect_layer};
use photocraft_geom::Rect;

use super::source::{SourceImage, cache_get, cache_key, cache_put, flattened_source};
use super::{Arc, PixelFormat, Result, decode_source};
use crate::image_cmds::{for_each_layer, resample_doc};

/// Most pixels the scaled contents may have; a larger placement scales them up less.
const MAX_PIXELS: f64 = 64_000_000.0;
/// How deep layer trees are searched for vector layers.
const MAX_DEPTH: usize = 64;

/// The contents of `bytes` resampled by about `k` (> 1) with sharp type and shapes, and the exact
/// x and y factors used. `None` when the contents hold no vector layer, `k` doesn't scale up, or
/// anything fails: the caller then places the 100 % picture as before.
pub(super) fn scaled(name: &str, bytes: &[u8], fmt: PixelFormat, k: f64, linear: bool) -> Option<(SourceImage, f64, f64)> {
    if !k.is_finite() || k <= 1.0 {
        return None;
    }
    let src = decode_source(name, bytes).ok()?;
    if !has_vectors(&src.layers, 0) {
        return None;
    }
    let (w, h) = (f64::from(src.size.width.max(1)), f64::from(src.size.height.max(1)));
    let k = k.min((MAX_PIXELS / (w * h)).sqrt());
    if k <= 1.0 {
        return None;
    }
    let (nw, nh) = ((w * k).round(), (h * k).round());
    let (kx, ky) = (nw / w, nh / h);
    let mut key = cache_key(bytes, fmt);
    key.0 = *blake3::hash(&[&key.0[..], if linear { b"sharp-linear:" } else { b"sharp:" }, &nw.to_le_bytes(), &nh.to_le_bytes()].concat()).as_bytes();
    if let Some(img) = cache_get(&key) {
        return Some((img, kx, ky));
    }
    let img = render_scaled(src, fmt, nw as u32, nh as u32, linear).ok()?;
    cache_put(key, img.clone());
    Some((img, kx, ky))
}

fn render_scaled(mut d: Document, fmt: PixelFormat, nw: u32, nh: u32, linear: bool) -> Result<SourceImage> {
    d.channels.clear();
    d.quick_mask = None;
    d.selection = None;
    for_each_layer(&mut d.layers, &mut prepare);
    resample_doc(&mut d, "sharp smart object", nw, nh, Resample::Bicubic)?;
    let surface = flattened_source(&d, fmt, linear)?;
    Ok(SourceImage { surface: Arc::new(surface), bounds: Rect::new(0, 0, nw as i32, nh as i32) })
}

/// Whether `l` draws from vector data that gets sharper when drawn larger.
fn is_vector(l: &Layer) -> bool {
    l.vector_mask.is_some() || matches!(l.content, LayerContent::Text(_) | LayerContent::Shape(_))
}

/// Whether any visible layer in `layers` is a vector layer, or a nested Smart Object that may hold
/// one and re-renders at the new size (no filters).
fn has_vectors(layers: &[Layer], depth: usize) -> bool {
    depth < MAX_DEPTH
        && layers.iter().filter(|l| l.visible).any(|l| match &l.content {
            LayerContent::Group(g) => has_vectors(&g.children, depth + 1),
            LayerContent::Smart(sm) => !hr_effect_layer::is_effect(sm) && !has_filters(l),
            _ => is_vector(l),
        })
}

/// Whether a Smart layer runs filters of its own.
fn has_filters(l: &Layer) -> bool {
    matches!(&l.content, LayerContent::Smart(sm) if sm.filters_enabled && sm.smart_filters.iter().any(|f| f.visible))
}

/// Effects drawn only around the layer's own pixels, never over them.
fn around_only(fx: &Effect) -> bool {
    match fx {
        Effect::DropShadow(_) | Effect::OuterGlow(_) => true,
        Effect::Stroke(s) => s.position == StrokePosition::Outside,
        _ => false,
    }
}

/// The around-only effects of a vector layer's Effects list, when that is all it holds and no
/// mask limits them; `None` otherwise.
fn around_effects(l: &Layer) -> Option<Vec<Effect>> {
    let sm = l.effects.live.as_ref()?;
    if sm.filter_mask.is_some() || l.effects.stage_masks.iter().any(|(_, m)| *m != LayerMask::reveal_all()) {
        return None;
    }
    let mut out = Vec::new();
    for f in sm.smart_filters.iter().filter(|f| f.visible) {
        let fx = crate::fx_layer_cmds::stage_effect(f)?;
        if !around_only(&fx) || (f.opacity - 1.0).abs() > 1e-6 || f.blend != photocraft_color::BlendMode::Normal {
            return None;
        }
        out.push(fx);
    }
    Some(out)
}

/// Readies one layer of the contents for the resample (see the module notes).
fn prepare(l: &mut Layer) {
    if l.live_active() {
        if is_vector(l)
            && let Some(around) = around_effects(l)
        {
            l.effects.live = None;
            l.effects.stage_masks.clear();
            l.effects.items.extend(around);
            l.effects.enabled = true;
            return;
        }
        if let Some(shown) = l.live_view().cloned() {
            if l.fill_in_stack() {
                l.fill_opacity = 1.0;
            }
            l.content = LayerContent::Raster(shown);
            l.vector_mask = None;
        }
        l.effects.live = None;
        return;
    }
    let stand_in = match &l.content {
        LayerContent::Smart(sm) if hr_effect_layer::is_effect(sm) => !hr_effect_layer::acts_as_adjustment(l),
        LayerContent::Smart(_) => has_filters(l),
        _ => false,
    };
    if stand_in && let Some(shown) = l.surface().cloned() {
        l.content = LayerContent::Raster(shown);
    }
}
