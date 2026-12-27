//! fork(live-effects): how an After Effects-style Adjustment Layer meets the picture below it
//! (UPSTREAM.md › Adjustment Layers replace what is below).
//!
//! Its render is its Effects run on the picture below, so drawing it *over* that picture would
//! count the picture twice: a half-transparent layer below became more opaque, and a blur left
//! the sharp original showing under its soft edge. Instead the picture below is replaced by the
//! render, mixed by the layer's opacity and masks, as After Effects does. When every Effect is a
//! plain colour adjustment ([`photocraft_doc::hr_effect_layer::pointwise`]) the adjustments run
//! right here on the picture below, as for an adjustment layer: no render to wait for, and a
//! change below redraws only where it is.

use super::composite::blend_back_rgb;
use super::content::render_content;
use super::ctx::Ctx;
use super::extents::{mask_k, mask_vals, recycle_mask};
use super::{BlendMode, Buffer, Layer, advanced, psblend};
use photocraft_doc::hr_effect_layer::{is_effect_layer, pointwise};

/// Whether `layer` is an Adjustment Layer (the compositor's fast paths leave it to [`composite`]).
pub(crate) fn is(layer: &Layer) -> bool {
    is_effect_layer(layer)
}

/// Adjustment Layer `layer` (with the layers clipped to it) onto `backdrop`, the picture below it.
pub(crate) fn composite(layer: &Layer, clipped: &[Layer], backdrop: &mut Buffer, cx: &Ctx) {
    let rect = backdrop.rect;
    let opacity = layer.opacity * layer.drawn_fill();
    let mv = mask_vals(layer, rect, cx);
    if opacity <= 0.0 || mv.as_ref().is_some_and(|values| values.iter().all(|&v| v <= 0.0)) {
        recycle_mask(mv);
        return;
    }
    if let Some(adjs) = pointwise(layer, cx.mode) {
        let mut adjusted = backdrop.clone();
        for a in adjs.iter() {
            cx.apply_adjustment(a, &mut adjusted);
        }
        advanced::composite_clipped(clipped, &mut adjusted, cx);
        // Fill below 100% in one of the special eight changes the blend, as for an adjustment layer.
        let (k, fill) = if layer.drawn_fill() < 1.0 && psblend::fill_is_special(layer.blend) { (layer.opacity, layer.drawn_fill()) } else { (opacity, 1.0) };
        match &mv {
            Some(m) => blend_back_rgb(&mut backdrop.px, &adjusted.px, m.iter().map(|v| k * v), layer.blend, fill),
            None => blend_back_rgb(&mut backdrop.px, &adjusted.px, std::iter::repeat(k), layer.blend, fill),
        }
        recycle_mask(mv);
        return;
    }
    let mut fx = render_content(layer, rect, cx).unwrap_or_else(|| Buffer::transparent(rect));
    advanced::composite_clipped(clipped, &mut fx, cx);
    for (i, (b, s)) in backdrop.px.iter_mut().zip(&fx.px).enumerate() {
        let k = (opacity * mask_k(&mv, i)).clamp(0.0, 1.0);
        if k > 0.0 {
            *b = replace(*b, *s, k, layer.blend);
        }
    }
    recycle_mask(mv);
}

/// Adjustment Layer `layer` clipped to a base: `base` is the clipping group so far. The render
/// replaces its colour where the base is, mixed by opacity and masks; the base keeps its shape.
pub(crate) fn composite_atop(layer: &Layer, base: &mut Buffer, cx: &Ctx) {
    let rect = base.rect;
    let opacity = layer.opacity * layer.drawn_fill();
    let mv = mask_vals(layer, rect, cx);
    let fx = match pointwise(layer, cx.mode) {
        Some(adjs) => {
            let mut adjusted = base.clone();
            for a in adjs.iter() {
                cx.apply_adjustment(a, &mut adjusted);
            }
            adjusted
        }
        None => render_content(layer, rect, cx).unwrap_or_else(|| Buffer::transparent(rect)),
    };
    for (i, (p, s)) in base.px.iter_mut().zip(&fx.px).enumerate() {
        let k = (opacity * mask_k(&mv, i)).clamp(0.0, 1.0);
        if k > 0.0 && p[3] > 0.0 {
            let alpha = p[3];
            let mixed = replace(*p, *s, k, layer.blend);
            // Nothing in the render here (its edge): the base keeps its colour, not black.
            if mixed[3] > 0.0 {
                *p = [mixed[0], mixed[1], mixed[2], alpha];
            }
        }
    }
    recycle_mask(mv);
}

/// Picture `below` replaced by render `fx` at coverage `k` (0..=1), in blend mode `mode`: colour
/// and coverage mix premultiplied, so a render that is more or less transparent than the picture
/// below shows that (a blur's soft edge), and `k = 1` in Normal gives the render itself.
pub(crate) fn replace(below: [f32; 4], fx: [f32; 4], k: f32, mode: BlendMode) -> [f32; 4] {
    let colour = if mode == BlendMode::Normal || below[3] <= 0.0 {
        [fx[0], fx[1], fx[2]]
    } else {
        psblend::blend_rgb_fill(mode, [below[0], below[1], below[2]], [fx[0], fx[1], fx[2]], 1.0)
    };
    let wa = below[3] * (1.0 - k);
    let wb = fx[3] * k;
    let alpha = wa + wb;
    if alpha <= 0.0 {
        return [0.0; 4];
    }
    let c = |i: usize| (below[i] * wa + colour[i] * wb) / alpha;
    [c(0), c(1), c(2), alpha.min(1.0)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_replace_gives_the_render_and_none_keeps_the_picture() {
        let below = [0.2, 0.4, 0.6, 0.5];
        let fx = [0.9, 0.1, 0.3, 0.25];
        assert_eq!(replace(below, fx, 1.0, BlendMode::Normal), fx);
        let none = replace(below, fx, 0.0, BlendMode::Normal);
        assert!((none[3] - below[3]).abs() < 1e-6 && (none[0] - below[0]).abs() < 1e-6);
    }

    #[test]
    fn replacing_with_the_same_picture_changes_nothing() {
        let p = [0.3, 0.6, 0.1, 0.5];
        let out = replace(p, p, 0.7, BlendMode::Normal);
        for c in 0..4 {
            assert!((out[c] - p[c]).abs() < 1e-6, "channel {c}: {} vs {}", out[c], p[c]);
        }
    }
}
