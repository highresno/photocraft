//! fork(live-effects): Fill hides the layer, not its Effects (UPSTREAM.md › Fill hides the layer, not its
//! Effects).
//!
//! When a live stack holds an effect that keeps its strength at low Fill
//! ([`photocraft_doc::hr_fill::keeps_fill`]), the stack is rendered on two tracks:
//! - the *full* track, as before: the layer at Fill 100 % with its effects. Every effect is
//!   computed from it, so a shadow above a stroke is still cast by the whole shape and the stroke
//!   even at Fill 0 %;
//! - the *shown* track: what the layer shows at its Fill. It starts as the full track faded by
//!   Fill at the first such effect; each layer effect is drawn at full strength around and over it,
//!   each light adds its light to it, and any other filter runs on it (it works on what is shown).
//!
//! The stack's result is the shown track, and the compositor then draws the layer at Fill 100 %
//! ([`photocraft_doc::Layer::drawn_fill`]).

use photocraft_doc::{Document, Effect, Layer, LayerContent, SmartFilter};
use photocraft_geom::Rect;
use photocraft_raster::Surface;

use crate::Result;

/// `s` with its alpha times `fill`.
pub(crate) fn fade(s: &Surface, fill: f32) -> Surface {
    let fmt = s.format();
    let area = s.content_bounds();
    let mut out = s.clone();
    if area.is_empty() || !fmt.alpha || fill >= 1.0 {
        return out;
    }
    let n = fmt.channels();
    let mut data = s.read_region(area);
    for px in data.chunks_exact_mut(n) {
        let mut c = photocraft_raster::to_rgba(&fmt, px);
        c[3] *= fill.clamp(0.0, 1.0);
        photocraft_raster::from_rgba_into(&fmt, c, px);
    }
    out.write_region(area, &data);
    out.prune();
    out
}

/// `shown` with the light a light filter added (`after` minus `before`, premultiplied, never
/// negative) on top.
pub(crate) fn add_light(shown: &Surface, before: &Surface, after: &Surface) -> Surface {
    let fmt = shown.format();
    let area = shown.content_bounds().union(&before.content_bounds()).union(&after.content_bounds());
    let mut out = shown.clone();
    if area.is_empty() {
        return out;
    }
    let n = fmt.channels();
    let (b, a) = (before.read_region(area), after.read_region(area));
    let mut s = shown.read_region(area);
    let prem = |c: [f32; 4]| [c[0] * c[3], c[1] * c[3], c[2] * c[3], c[3]];
    for ((sp, bp), ap) in s.chunks_exact_mut(n).zip(b.chunks_exact(n)).zip(a.chunks_exact(n)) {
        let (sv, bv, av) = (prem(photocraft_raster::to_rgba(&fmt, sp)), prem(photocraft_raster::to_rgba(&fmt, bp)), prem(photocraft_raster::to_rgba(&fmt, ap)));
        let mut o = [0.0f32; 4];
        for k in 0..4 {
            o[k] = sv[k] + (av[k] - bv[k]).max(0.0);
        }
        o[3] = o[3].min(1.0);
        let c = if o[3] > 0.0 { [o[0] / o[3], o[1] / o[3], o[2] / o[3], o[3]] } else { [0.0; 4] };
        photocraft_raster::from_rgba_into(&fmt, c, sp);
    }
    out.write_region(area, &s);
    out.prune();
    out
}

/// Effects drawn behind the layer.
fn behind(fx: &Effect) -> bool {
    matches!(fx, Effect::DropShadow(_) | Effect::OuterGlow(_))
}

/// Effects that Blend Interior Effects as Group fades with Fill.
fn interior(fx: &Effect) -> bool {
    matches!(fx, Effect::ColorOverlay { .. } | Effect::GradientOverlay { .. } | Effect::PatternOverlay { .. } | Effect::Satin(_) | Effect::InnerGlow(_))
}

/// Stage `f` (a layer effect) on the shown track: the effect computed from `full` (the full
/// track), drawn at full strength with `shown` (the shown track so far; `None` = `full` at
/// `fill`) as the layer's pixels. `Ok(None)` when `f` is not a layer effect.
pub(crate) fn style_stage_shown(
    doc: &Document,
    f: &SmartFilter,
    full: &Surface,
    shown: Option<&Surface>,
    fill: f32,
    blend_interior: bool,
) -> Result<Option<Surface>> {
    let Some(fx) = super::stage_effect(f) else { return Ok(None) };
    if !fx.enabled() {
        return Ok(Some(shown.cloned().unwrap_or_else(|| fade(full, fill))));
    }
    let alone = |fill: f32| {
        let mut l = Layer::new("live effect", LayerContent::Raster(full.clone()));
        l.effects.items = vec![fx.clone()];
        l.fill_opacity = fill;
        l.advanced.blend_interior = blend_interior;
        l
    };
    let margin = photocraft_compose::effects::margin(&alone(1.0)).max(0);
    let Some(shown) = shown else {
        // The first effect: Photoshop's own Fill rule on the layer's pixels.
        let area = full.content_bounds().inflate(margin);
        return super::render_scratch(doc, vec![alone(fill)], area).map(Some);
    };
    // Later effects: the effect alone (Fill 0 %), behind or over what the layer shows so far.
    // Blend Interior Effects as Group: an overlay, satin or inner glow fades with Fill.
    let mut effect = alone(0.0);
    effect.advanced.blend_interior = false;
    if blend_interior && interior(&fx) {
        effect.opacity = fill;
    }
    let pixels = Layer::new("shown", LayerContent::Raster(shown.clone()));
    let layers = if behind(&fx) { vec![effect, pixels] } else { vec![pixels, effect] };
    let area: Rect = full.content_bounds().inflate(margin).union(&shown.content_bounds());
    super::render_scratch(doc, layers, area).map(Some)
}
