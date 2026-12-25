//! fork(vector-panels): pixel tools on a vector shape or Vector layer, without the "Rasterize?" prompt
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

/// Sample choices switched on for painting on one new layer: they go back once another layer is
/// active, unless the person changed them meanwhile.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SampleLoan {
    layer: u64,
    tools: Vec<Tool>,
}

/// Tools that read pixels sample the layers below too, so they work on the new empty layer
/// `layer`: for as long as it is the active one ([`tick`]).
fn sample_below(app: &mut PhotocraftApp, tool: Tool) {
    let Some(layer) = app.session.active().and_then(|st| st.active_layer) else { return };
    let o = &mut app.ui.tool_options;
    let lent = match tool {
        Tool::CloneStamp | Tool::Healing if o.clone_sample == "current" => {
            o.clone_sample = "currentAndBelow".into();
            true
        }
        _ => o.sample_all.slot(tool).is_some_and(|on| !std::mem::replace(on, true)),
    };
    if !lent {
        return;
    }
    if app.ui.hr_sample_loan.as_ref().is_some_and(|l| l.layer != layer.0) {
        give_back(app);
    }
    let loan = app.ui.hr_sample_loan.get_or_insert_with(|| SampleLoan { layer: layer.0, tools: Vec::new() });
    if !loan.tools.contains(&tool) {
        loan.tools.push(tool);
    }
}

fn give_back(app: &mut PhotocraftApp) {
    let Some(loan) = app.ui.hr_sample_loan.take() else { return };
    let o = &mut app.ui.tool_options;
    for tool in loan.tools {
        match tool {
            Tool::CloneStamp | Tool::Healing if o.clone_sample == "currentAndBelow" => o.clone_sample = "current".into(),
            _ => {
                if let Some(on) = o.sample_all.slot(tool) {
                    *on = false;
                }
            }
        }
    }
}

/// Each frame: another layer is active, so the tools read what the person chose again.
pub(crate) fn tick(app: &mut PhotocraftApp) {
    let Some(loan) = &app.ui.hr_sample_loan else { return };
    if app.session.active().and_then(|st| st.active_layer).is_none_or(|l| l.0 != loan.layer) {
        give_back(app);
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

/// The live Gradient tool's drag while a vector shape or Vector layer is active: the selected
/// shapes get the gradient as their fill, one gradient shared by all of them (each shape's part
/// moves with it), instead of a new Gradient Fill layer. A Vector layer alone gets nothing: the
/// shapes to fill are selected (Magnus, 2026-12-08). The gradient is then edited on canvas with
/// the same widget as a Gradient Fill layer's (`gradient_ui`), one set of handles for all. False
/// when the active layer is not a vector (the tool makes its Gradient Fill layer as usual).
pub(crate) fn gradient(app: &mut PhotocraftApp, from: [f32; 2], to: [f32; 2]) -> bool {
    if active_vector(app).is_none() {
        return false;
    }
    let ids = selected_shapes(app);
    if ids.is_empty() {
        report(app, tl!("Select the shapes to fill with a gradient").to_string());
        return true;
    }
    let mut p = gradient_params(app, from, to);
    p["layers"] = json!(ids.iter().map(|l| l.0).collect::<Vec<_>>());
    if let Err(e) = app.run("vector.gradientFill", p) {
        report(app, e);
    }
    true
}

fn gradient_params(app: &PhotocraftApp, from: [f32; 2], to: [f32; 2]) -> serde_json::Value {
    let o = &app.ui.tool_options;
    json!({"from": from, "to": to, "style": o.gradient_style, "reverse": o.gradient_reverse, "dither": o.gradient_dither})
}

/// Whether the active layer is a vector shape or Vector layer the Gradient tool works on.
pub(crate) fn vector_active(app: &PhotocraftApp) -> bool {
    active_vector(app).is_some()
}

/// The selected shapes the Gradient tool fills: shown, unlocked shape layers (not a live vector
/// effect's result), bottom first.
pub(crate) fn selected_shapes(app: &PhotocraftApp) -> Vec<photocraft_doc::LayerId> {
    let Some(st) = app.session.active() else { return Vec::new() };
    st.selected_layers()
        .into_iter()
        .filter(|id| {
            let Some(l) = st.doc.layer(*id) else { return false };
            let locks = st.doc.effective_locks(*id);
            matches!(l.content, photocraft_doc::LayerContent::Shape(_))
                && l.visible
                && !photocraft_engine::cmd::hr_vector_fx::is_generated(l)
                && !(locks.all || locks.pixels)
        })
        .collect()
}

/// Whether shape layer `l` shows the gradient widget: the selected shapes share its gradient
/// (one set of handles for all). Any other layer: true.
pub(crate) fn shares_gradient(app: &PhotocraftApp, l: &photocraft_doc::Layer) -> bool {
    if !matches!(l.content, photocraft_doc::LayerContent::Shape(_)) {
        return true;
    }
    let Some(st) = app.session.active() else { return false };
    photocraft_engine::hr_vector_paint_cmds::shared_gradient(&st.doc, &st.selected_layers()).is_some_and(|ids| ids.contains(&l.id))
}

/// The layers an edit of `layer`'s gradient shows on: every selected shape sharing it, as the
/// command commits it (`hr_vector_paint_cmds::edit_group`), else `layer` alone.
pub(crate) fn edit_ids(app: &PhotocraftApp, layer: photocraft_doc::LayerId) -> Vec<photocraft_doc::LayerId> {
    photocraft_engine::hr_vector_paint_cmds::edit_group(&app.session, layer).unwrap_or_else(|| vec![layer])
}

/// The canvas preview of a new drag over the selected shapes (`p`: the drag's create params):
/// their fills in `shown`, nothing outside them. `None` when no shape is selected.
pub(crate) fn preview_new(app: &PhotocraftApp, doc: &photocraft_doc::Document, shown: &mut photocraft_doc::Document, p: &serde_json::Value) -> Option<()> {
    let ids = selected_shapes(app);
    let fills = photocraft_engine::hr_vector_paint_cmds::gradient_fills(&app.session, doc, p, &ids).ok()?;
    for (id, f) in fills {
        photocraft_engine::hr_vector_paint_cmds::put_gradient(doc, shown.layer_mut(id)?, f);
    }
    Some(())
}

/// fork(vector-panels): painting a Smart Object, type layer or fill layer adds an empty pixel layer right above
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
    one_step_with_paint(app);
    sample_below(app, tool);
    Some(false)
}

/// The layer just made and the paint that follows are one undo step.
fn one_step_with_paint(app: &mut PhotocraftApp) {
    if let Some(st) = app.session.active_mut() {
        st.hr_fresh_layer = st.active_layer.map(|id| (id, st.revision));
    }
}

/// fork(vector-panels): Patch and Content-Aware Move on a layer without pixels of its own (a Vector
/// layer, a shape, text, a Smart Object, a fill) work on a new pixel layer right above it, reading
/// what shows, like the other retouching tools. True when they work on such a layer: made now, or
/// still the active one.
pub(crate) fn patch_layer(app: &mut PhotocraftApp, tool: Tool) -> Result<bool, String> {
    if crate::canvas::paint_target(app) != json!("pixels") {
        return Ok(false);
    }
    let Some((id, active)) = app.session.active().and_then(|st| st.active_layer.and_then(|id| st.doc.layer(id)).map(|l| (l.id, l))) else { return Ok(false) };
    let has_pixels = matches!(active.content, photocraft_doc::LayerContent::Raster(_));
    let plain_group = active.is_group() && !photocraft_engine::hr_vector_layer::is_vector_kind(active);
    if !has_pixels && !plain_group {
        app.run("layer.new.layer", json!({}))?;
        one_step_with_paint(app);
        sample_below(app, tool);
        return Ok(true);
    }
    if app.ui.hr_sample_loan.as_ref().is_some_and(|l| l.layer == id.0) {
        sample_below(app, tool);
        return Ok(true);
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app_with_shape() -> PhotocraftApp {
        let mut app = PhotocraftApp::new(photocraft_engine::Session::new(), crate::Services::default());
        app.run("file.new", json!({"width": 64, "height": 64, "background": "white"})).unwrap();
        app.run("shape.create", json!({"kind": "rect", "rect": [4, 4, 20, 20], "fill": "#cc3333"})).unwrap();
        app.sync_views();
        app
    }

    /// Retouching a vector switched the tool to Sample All Layers for good.
    #[test]
    fn a_retouch_tool_samples_all_layers_only_on_the_layer_made_for_it() {
        for tool in [Tool::SpotHealing, Tool::Blur, Tool::Smudge, Tool::Remove, Tool::CloneStamp] {
            let mut app = app_with_shape();
            let was = app.ui.tool_options.clone();
            assert_eq!(press(&mut app, tool, [10.0, 10.0]), Some(false));
            assert_ne!(app.ui.tool_options, was, "{tool:?} reads the shape below");
            tick(&mut app);
            assert_ne!(app.ui.tool_options, was, "{tool:?}: a second stroke on the new layer too");
            app.run("layer.new.layer", json!({})).unwrap();
            tick(&mut app);
            assert_eq!(app.ui.tool_options, was, "{tool:?}: back to the person's choice on another layer");
        }
    }

    #[test]
    fn patch_and_content_aware_move_make_a_layer_above_a_shape() {
        for tool in [Tool::Patch, Tool::ContentAwareMove] {
            let mut app = app_with_shape();
            app.ui.tool = tool;
            let before = app.session.active().unwrap().doc.walk().len();
            app.run("select.rect", json!({"x": 8, "y": 8, "width": 8, "height": 8})).unwrap();
            app.ui.tool_options.cam_transform_on_drop = false;
            if tool == Tool::Patch {
                crate::retouch_ui::finish_patch(&mut app, [10.0, 10.0], [40.0, 40.0]);
            } else {
                crate::retouch_ui::finish_content_aware_move(&mut app, [10.0, 10.0], [40.0, 40.0]);
            }
            while app.session.has_jobs() {
                app.session.poll_jobs();
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(!app.ui.status_error, "{tool:?}: {}", app.ui.status);
            let st = app.session.active().unwrap();
            assert_eq!(st.doc.walk().len(), before + 1);
            let l = st.doc.layer(st.active_layer.unwrap()).unwrap();
            assert!(!l.surface().unwrap().content_bounds().is_empty(), "{tool:?} painted on the new layer");
        }
    }
}
