//! fork(vector-layers): effect stacks in the sharp zoomed-in view (UPSTREAM.md › Sharp type and shapes when
//! zoomed in).
//!
//! The sharp view composites the part in view again at a whole-number scale. A filter stack (an
//! effect layer, a layer's live effects, a smart object's filters) would show its old render
//! magnified, or, re-rendered with its sizes in document pixels, look different (a 4 px blur at
//! 8× is half a pixel of the view). Stacks whose every filter is a colour change, or a blur whose
//! size we can scale with the view, render again at the view's scale and look as on the canvas,
//! only sharp. Any other filter keeps the sharp view off where its layer reaches.

use photocraft_doc::{Document, Layer, LayerId, STYLE_STAGE, SmartObject};
use serde_json::Value;

/// Filters that change each pixel's colour on its own: the same at any scale.
const POINTWISE: &[&str] = &[
    "image.adjustments.blackWhite",
    "image.adjustments.brightnessContrast",
    "image.adjustments.channelMixer",
    "image.adjustments.colorBalance",
    "image.adjustments.colorLookup",
    "image.adjustments.curves",
    "image.adjustments.desaturate",
    "image.adjustments.exposure",
    "image.adjustments.gradientMap",
    "image.adjustments.hueSaturation",
    "image.adjustments.invert",
    "image.adjustments.levels",
    "image.adjustments.photoFilter",
    "image.adjustments.posterize",
    "image.adjustments.replaceColor",
    "image.adjustments.selectiveColor",
    "image.adjustments.threshold",
    "image.adjustments.vibrance",
];

/// Filters with one size in document pixels: the param, its default and its largest value.
const SIZED: &[(&str, &str, f64, f64)] = &[
    ("filter.blur.gaussianBlur", "radius", 1.0, 1000.0),
    ("filter.other.highPass", "radius", 1.0, 1000.0),
    ("filter.blur.boxBlur", "radius", 1.0, 2000.0),
    ("filter.blur.motionBlur", "distance", 1.0, 2000.0),
    // fork(pixel-effects): so an extruded text is as sharp as its letters (UPSTREAM.md › Extrude).
    // The engine takes more than the form's 2000 px, for this view.
    (photocraft_doc::EXTRUDE_STAGE, "depth", 60.0, 32_000.0),
];

fn sized(command: &str) -> Option<(&'static str, f64, f64)> {
    SIZED.iter().find(|(c, ..)| *c == command).map(|(_, k, d, m)| (*k, *d, *m))
}

/// Whether every filter that shows in `sm` looks the same rendered at `scale` (sizes scaled).
fn stack_scales(sm: &SmartObject, scale: u32) -> bool {
    !sm.filters_enabled
        || sm.smart_filters.iter().filter(|f| f.visible).all(|f| {
            f.command == STYLE_STAGE
                || POINTWISE.contains(&f.command.as_str())
                || sized(&f.command).is_some_and(|(key, default, max)| f.params.get(key).and_then(Value::as_f64).unwrap_or(default) * f64::from(scale) <= max)
        })
}

/// The stack the sharp view would have to render for `l`: an effect layer, live effects, or a
/// smart object with filters that show.
fn stack(l: &Layer) -> Option<&SmartObject> {
    match &l.content {
        photocraft_doc::LayerContent::Smart(sm) => {
            let filtered = sm.filters_enabled && sm.smart_filters.iter().any(|f| f.visible);
            (crate::fx_layer_cmds::is_effect(sm) || filtered).then_some(sm)
        }
        _ => l.live_active().then(|| l.effects.live.as_deref()).flatten(),
    }
}

/// Whether `l` looks right in a sharp view at `scale`: it has no stack, or one that scales.
pub(super) fn layer_scales(l: &Layer, scale: u32) -> bool {
    stack(l).is_none_or(|sm| stack_scales(sm, scale))
}

/// Whether the sharp view renders `l`'s stack again at `scale` (instead of magnifying its render).
pub(super) fn rerenders(l: &Layer, scale: u32) -> bool {
    stack(l).is_some_and(|sm| stack_scales(sm, scale))
}

/// Scales the sizes of `l`'s sized filters by `scale` (layer effects in the stack are scaled by
/// the resample itself).
pub(super) fn scale_stack(l: &mut Layer, scale: u32) {
    let Some(sm) = l.filter_stack_mut() else { return };
    for f in &mut sm.smart_filters {
        let Some((key, default, max)) = sized(&f.command) else { continue };
        let v = f.params.get(key).and_then(Value::as_f64).unwrap_or(default) * f64::from(scale);
        if let Some(o) = f.params.as_object_mut() {
            o.insert(key.into(), Value::from(v.min(max)));
        } else if f.params.is_null() {
            f.params = serde_json::json!({ key: v.min(max) });
        }
    }
}

/// Renders the stacks of `ids` in `doc` again, lower layers (and a group's insides) first, since
/// an effect layer reads what is below it.
pub(super) fn render_stacks(doc: &mut Document, ids: &[LayerId]) -> Result<(), String> {
    fn order(layers: &[Layer], ids: &[LayerId], out: &mut Vec<LayerId>, depth: usize) {
        if depth > 64 {
            return;
        }
        for l in layers {
            if let Some(ch) = l.children() {
                order(ch, ids, out, depth + 1);
            }
            if ids.contains(&l.id) {
                out.push(l.id);
            }
        }
    }
    let mut todo = Vec::new();
    order(&doc.layers, ids, &mut todo, 0);
    for id in todo {
        match crate::cmd::hr_live_async::inline(|| crate::smart_cmds::refresh(doc, id)) {
            Ok(true) => {}
            Ok(false) => return Err("an effect stack could not render".into()),
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(())
}
