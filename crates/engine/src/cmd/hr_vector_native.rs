//! fork(vector-effects): pixel effects that are drawn as real vectors on a Vector layer (UPSTREAM.md ›
//! Vector-native effects).
//!
//! An effect should behave natively for the layer it is on. On a Vector layer:
//! - **Stroke** becomes a real vector stroke round the outline of everything the layer shows
//!   (its shapes, after the vector effects), as a generated shape on top of the layer: crisp at
//!   any zoom, and exported as a vector.
//! - **Color Overlay** (Normal, 100 %) recolours the shapes' fills and strokes.
//! - **Extrude** draws its sides as shapes under the layer's own (`hr_vector_extrude`).
//!
//! Such a stage stays an ordinary Effects stage (same settings, same panel); [`mark`] tags it with
//! [`photocraft_doc::VECTOR_NATIVE`] so the pixel stack skips it, and `hr_vector_fx::refresh`
//! draws it. On any other layer the same effect is drawn in pixels as before. Other effects (blurs,
//! shadows, glows, bevels, satin, gradient and pattern overlays) need pixels and stay pixel effects.

use photocraft_color::{BlendMode, Color};
use photocraft_doc::{Document, Effect, Fill, FxPaint, Layer, LayerContent, ShapeLayer, ShapeStroke, StrokeAlign, StrokeFx, StrokePosition, VECTOR_NATIVE};
use serde_json::{Value, json};
use vectorcraft_geom::{FillRule, PathData};
use vectorcraft_pathops as po;

/// Whether effect `fx` of a stage with `blend` and `opacity` is drawn as vectors on a Vector layer.
fn native(fx: &Effect, blend: BlendMode, opacity: f32) -> bool {
    match fx {
        Effect::Stroke(s) => matches!(s.paint, FxPaint::Color(_) | FxPaint::Gradient(_)),
        Effect::ColorOverlay { common, .. } => common.blend == BlendMode::Normal && common.opacity >= 0.999 && blend == BlendMode::Normal && opacity >= 0.999,
        _ => false,
    }
}

/// Whether [`mark`] decides stage `f`: a layer effect or Extrude.
fn markable(f: &photocraft_doc::SmartFilter) -> bool {
    matches!(f.command.as_str(), photocraft_doc::STYLE_STAGE | photocraft_doc::EXTRUDE_STAGE)
}

/// Tag (or untag) every Effects stage of `doc` that is drawn as vectors where it is. `true` when
/// any layer has one.
pub fn mark(doc: &mut Document) -> bool {
    let ids: Vec<(photocraft_doc::LayerId, bool, Vec<bool>)> = doc
        .walk()
        .into_iter()
        .filter(|(_, _, l)| l.effects.live.as_deref().is_some_and(|sm| sm.smart_filters.iter().any(|f| markable(f))))
        // fork(vector-effects): below Fill 100 % they are drawn in pixels, so they keep their strength while the
        // shapes fade (UPSTREAM.md › Fill hides the layer, not its Effects).
        .map(|(_, _, l)| {
            let vector = crate::hr_vector_layer::is_vector_layer(l) && l.fill_opacity >= 1.0;
            // fork(vector-effects): Extrude's sides (UPSTREAM.md › Extrude); it reads the shapes, so asked here.
            let filters = l.effects.live.as_deref().map(|sm| sm.smart_filters.as_slice()).unwrap_or_default();
            let sides: Vec<bool> = filters.iter().map(|f| vector && crate::cmd::hr_vector_extrude::native(l, f)).collect();
            (l.id, vector, sides)
        })
        .collect();
    let mut any = false;
    for (id, vector, sides) in ids {
        let Some(sm) = doc.layer_mut(id).and_then(|l| l.effects.live.as_deref_mut()) else { continue };
        for (f, side) in sm.smart_filters.iter_mut().zip(sides).filter(|(f, _)| markable(f)) {
            let want = side || vector && crate::fx_layer_cmds::stage_effect(f).is_some_and(|fx| native(&fx, f.blend, f.opacity));
            let has = f.params.get(VECTOR_NATIVE).and_then(Value::as_bool) == Some(true);
            if want != has
                && let Some(o) = f.params.as_object_mut()
            {
                if want {
                    o.insert(VECTOR_NATIVE.into(), json!(true));
                } else {
                    o.remove(VECTOR_NATIVE);
                }
            }
            any |= want;
        }
    }
    any
}

/// The vector-drawn effects of Vector layer `l` that show (in list order), with their stage
/// opacity and blend.
pub fn effects_of(l: &Layer) -> Vec<(Effect, f32, BlendMode)> {
    staged_effects_of(l).into_iter().map(|(_, fx, o, b)| (fx, o, b)).collect()
}

/// [`effects_of`] with the stage each comes from, for its effect mask (UPSTREAM.md › Effect masks
/// on Vector layers).
pub fn staged_effects_of(l: &Layer) -> Vec<(&photocraft_doc::SmartFilter, Effect, f32, BlendMode)> {
    if !l.effects.enabled {
        return Vec::new();
    }
    let Some(sm) = l.effects.live.as_deref().filter(|sm| sm.filters_enabled) else { return Vec::new() };
    sm.smart_filters
        .iter()
        .filter(|f| f.visible && photocraft_doc::is_vector_filter(f) && !photocraft_doc::is_vector_stage(&f.command))
        .filter_map(|f| crate::fx_layer_cmds::stage_effect(f).filter(Effect::enabled).map(|fx| (f, fx, f.opacity, f.blend)))
        .collect()
}

/// The colour a shown Color Overlay gives the shapes (the topmost one wins).
pub fn overlay(effects: &[(Effect, f32, BlendMode)]) -> Option<Color> {
    effects.iter().rev().find_map(|(fx, _, _)| match fx {
        Effect::ColorOverlay { color, .. } => Some(*color),
        _ => None,
    })
}

/// `shape` recoloured by a Color Overlay.
pub fn recolour(shape: &mut ShapeLayer, color: Color) {
    if shape.fill.is_some() {
        shape.fill = Some(Fill::Solid(color));
    }
    if let Some(st) = shape.stroke.as_mut() {
        st.paint = Fill::Solid(color);
    }
}

/// The area `shape` covers (its fill, and its stroke as drawn), for the Stroke effect's outline.
pub fn covered(shape: &ShapeLayer, pd: &PathData) -> Vec<PathData> {
    let mut out = Vec::new();
    let closed = pd.subpaths.iter().all(|sp| sp.closed);
    if shape.fill.is_some() && closed {
        out.push(pd.clone());
    }
    if let Some(st) = &shape.stroke {
        // fork(vector-tools): a variable width as drawn (UPSTREAM.md › Width tool).
        if let Some(ring) = crate::cmd::hr_width_cmds::area(st, &shape.path, pd) {
            out.push(ring);
            return out;
        }
        let w = f64::from(st.width.max(0.0));
        let w = match st.align {
            StrokeAlign::Center => w,
            StrokeAlign::Outside => 2.0 * w,
            StrokeAlign::Inside => 0.0,
        };
        if w > 0.0 && w.is_finite() {
            out.push(po::outline_stroke(pd, w, po::Cap::Butt, po::Join::Round, 4.0));
        }
    }
    out
}

fn fill_of(paint: &FxPaint) -> Fill {
    match paint {
        FxPaint::Gradient(g) => Fill::Gradient {
            stops: g.stops.clone(),
            angle: g.angle,
            scale: g.scale,
            style: g.style,
            reverse: g.reverse,
            opacity_stops: g.opacity_stops.clone(),
            midpoints: Vec::new(),
            offset: g.offset,
            dither: false,
            align: g.align,
        },
        FxPaint::Color(c) => Fill::Solid(*c),
        FxPaint::Pattern { .. } => Fill::Solid(Color::BLACK),
    }
}

/// The Stroke effect `s` (stage `opacity`) round `areas`, as a shape with only a stroke; `None`
/// when there is nothing to stroke.
pub fn stroke_shape(areas: &[PathData], s: &StrokeFx, opacity: f32) -> Option<ShapeLayer> {
    if areas.is_empty() || !s.size.is_finite() || s.size <= 0.0 {
        return None;
    }
    let list: Vec<(&PathData, FillRule)> = areas.iter().map(|a| (a, FillRule::NonZero)).collect();
    let union = po::try_unite_all(&list).ok()?;
    if union.is_empty() {
        return None;
    }
    let stroke = ShapeStroke {
        width: s.size,
        paint: fill_of(&s.paint),
        opacity: (s.common.opacity * opacity).clamp(0.0, 1.0),
        align: match s.position {
            StrokePosition::Outside => StrokeAlign::Outside,
            StrokePosition::Inside => StrokeAlign::Inside,
            StrokePosition::Center => StrokeAlign::Center,
        },
        cap: photocraft_doc::LineCap::Round,
        join: photocraft_doc::LineJoin::Round,
        ..ShapeStroke::default()
    };
    let path = super::hr_vector_tools_cmds::to_photo_like(&union, &photocraft_doc::Path::default());
    Some(ShapeLayer { path, fill: None, stroke: Some(stroke), ..ShapeLayer::default() })
}

/// The generated layer of a vector Stroke on Vector layer `v`.
pub fn stroke_layer(shape: ShapeLayer, blend: BlendMode) -> Layer {
    let mut l = Layer::new("Stroke (Effect)", LayerContent::Shape(shape));
    l.blend = blend;
    l
}
