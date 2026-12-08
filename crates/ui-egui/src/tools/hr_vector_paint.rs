//! fork: pixel tools on a vector shape or Vector layer, without the "Rasterize?" prompt
//! (UPSTREAM.md › Pixel tools on vectors).
//!
//! - Brush, Pencil, Mixer Brush, Clone and Pattern Stamp, the healing tools, Remove, Blur,
//!   Sharpen and Smudge paint on a new pixel layer clipped to the shape (`vector.paintInside`),
//!   right above it, so the paint stays inside and the shape stays editable. The tools that read
//!   pixels sample the layers below too, or they would see an empty layer.
//! - Dodge and Burn work on a clipped 50 % grey Overlay layer.
//! - The Eraser adds a layer mask (or uses the one there) and hides with it.
//! - The Paint Bucket gives the shape under the click the foreground colour as its fill.
//!
//! Anything else (Color Replacement, Background and Magic Eraser, History Brushes, Sponge, Red
//! Eye) still asks to rasterize, as before.

use serde_json::json;

use crate::PhotocraftApp;
use crate::state::Tool;

/// What a press with a pixel tool does on a vector layer.
enum Action {
    /// A new clipped layer; `true` for the Dodge and Burn layer.
    PaintInside(bool),
    EraseMask,
    Fill,
}

fn action(tool: Tool) -> Option<Action> {
    Some(match tool {
        Tool::Brush
        | Tool::Pencil
        | Tool::MixerBrush
        | Tool::CloneStamp
        | Tool::PatternStamp
        | Tool::Healing
        | Tool::SpotHealing
        | Tool::Remove
        | Tool::Blur
        | Tool::Sharpen
        | Tool::Smudge => Action::PaintInside(false),
        Tool::Dodge | Tool::Burn => Action::PaintInside(true),
        Tool::Eraser => Action::EraseMask,
        Tool::PaintBucket => Action::Fill,
        _ => return None,
    })
}

/// The active layer when it is an unlocked vector shape or Vector layer whose pixels the tool
/// targets (not a mask or channel).
fn active_vector(app: &PhotocraftApp) -> Option<photocraft_doc::LayerId> {
    if crate::canvas::paint_target(app) != json!("pixels") {
        return None;
    }
    let st = app.session.active()?;
    let id = st.active_layer?;
    let l = st.doc.layer(id)?;
    let vector = photocraft_engine::hr_vector_layer::is_vector_kind(l);
    let locks = st.doc.effective_locks(id);
    (vector && l.visible && !locks.all && !locks.pixels).then_some(id)
}

/// Tools that read pixels sample the layers below too, so they work on the new empty layer.
fn sample_below(app: &mut PhotocraftApp, tool: Tool) {
    let o = &mut app.ui.tool_options;
    match tool {
        Tool::CloneStamp | Tool::Healing if o.clone_sample == "current" => o.clone_sample = "currentAndBelow".into(),
        Tool::SpotHealing => o.sample_all.spot_healing = true,
        Tool::Remove => o.sample_all.remove = true,
        Tool::Blur => o.sample_all.blur = true,
        Tool::Sharpen => o.sample_all.sharpen = true,
        Tool::Smudge => o.sample_all.smudge = true,
        Tool::PaintBucket => o.sample_all.paint_bucket = true,
        _ => {}
    }
}

fn report(app: &mut PhotocraftApp, e: String) {
    app.ui.status = e;
    app.ui.status_error = true;
}

/// A pointer press with `tool` at document point `at`. `None`: not a vector layer or not a tool
/// handled here (the usual prompt follows). `Some(true)`: done, the tool must not see the press.
/// `Some(false)`: the layers were set up, the tool paints as usual.
pub(crate) fn press(app: &mut PhotocraftApp, tool: Tool, at: [f64; 2]) -> Option<bool> {
    let action = action(tool)?;
    let layer = active_vector(app)?;
    match action {
        Action::PaintInside(dodge_burn) => {
            let mode = if dodge_burn { "dodgeBurn" } else { "paint" };
            if let Err(e) = app.run("vector.paintInside", json!({"layer": layer.0, "mode": mode})) {
                // Dodge and Burn in a CMYK or Lab document: the rasterize prompt, as before.
                if dodge_burn {
                    return None;
                }
                report(app, e);
                return Some(true);
            }
            sample_below(app, tool);
            Some(false)
        }
        Action::EraseMask => {
            let has_mask = app.session.active().and_then(|st| st.doc.layer(layer)).is_some_and(|l| l.mask.is_some());
            let r = if has_mask { Ok(json!(null)) } else { app.run("layer.layerMask.revealAll", json!({"layer": layer.0})) };
            if let Err(e) = r.and_then(|_| app.run("channel.target", json!({"channel": "mask"}))) {
                report(app, e);
                return Some(true);
            }
            app.ui.mask_target = true;
            app.ui.vector_mask_target = false;
            Some(false)
        }
        Action::Fill => {
            if let Err(e) = app.run("vector.fillAt", json!({"layer": layer.0, "at": at})) {
                report(app, e);
            }
            Some(true)
        }
    }
}

/// The live Gradient tool's drag on a vector shape or Vector layer: the shape under the start
/// gets the gradient as its fill instead of a new Gradient Fill layer. Its gradient is then
/// edited on canvas with the same widget as a Gradient Fill layer's (`gradient_ui`). False when the active
/// layer is not a vector (the tool makes its Gradient Fill layer as usual).
pub(crate) fn gradient(app: &mut PhotocraftApp, from: [f32; 2], to: [f32; 2]) -> bool {
    let Some(layer) = active_vector(app) else { return false };
    let o = &app.ui.tool_options;
    let p = json!({"layer": layer.0, "from": from, "to": to, "style": o.gradient_style, "reverse": o.gradient_reverse, "dither": o.gradient_dither});
    match app.run("vector.gradientFill", p) {
        // The filled shape becomes the active layer (as Illustrator selects it), so the canvas shows
        // its gradient widget for editing right away.
        Ok(r) => {
            if let Some(id) = r["layer"].as_u64().filter(|id| *id != layer.0) {
                let _ = app.run("layer.select", json!({"layer": id}));
            }
        }
        Err(e) => report(app, e),
    }
    true
}

/// fork: painting a Smart Object, type layer or fill layer adds an empty pixel layer right above
/// it and paints there, instead of asking to rasterize (UPSTREAM.md › Paint on a new layer above).
/// Tools that only change existing pixels (Eraser, Dodge, Burn, Sponge, Color Replacement, the
/// History Brushes, Magic Eraser, Red Eye) would do nothing on an empty layer and still ask.
/// `None`: not handled here (the usual prompt follows). `Some(true)`: refused, the tool must not
/// see the press. `Some(false)`: the new layer is active, the tool paints as usual.
pub(crate) fn press_new_layer(app: &mut PhotocraftApp, tool: Tool) -> Option<bool> {
    let adds_paint = matches!(
        tool,
        Tool::Brush
            | Tool::Pencil
            | Tool::MixerBrush
            | Tool::CloneStamp
            | Tool::PatternStamp
            | Tool::Healing
            | Tool::SpotHealing
            | Tool::Remove
            | Tool::Blur
            | Tool::Sharpen
            | Tool::Smudge
            | Tool::PaintBucket
    ) || (tool == Tool::Gradient && app.ui.tool_options.gradient_classic);
    if !adds_paint {
        return None;
    }
    let (kind, _) = crate::rasterize_prompt::needed(app)?;
    if !matches!(kind, crate::rasterize_prompt::Kind::SmartObject | crate::rasterize_prompt::Kind::Type | crate::rasterize_prompt::Kind::Fill) {
        return None;
    }
    if let Err(e) = app.run("layer.new.layer", json!({})) {
        report(app, e);
        return Some(true);
    }
    sample_below(app, tool);
    Some(false)
}
