//! fork(colour): the Style Picker tool (UPSTREAM.md › Style Picker tool), Illustrator's Eyedropper on
//! objects. In the Eyedropper group (key I) of both toolbars.
//!
//! - Click a vector shape or type layer: the selected shapes (and type layers) take its fill,
//!   stroke (colour, width, dashes, caps, joins) and opacity, as one History step
//!   (`vector.copyStyle`). A type layer gives or takes its text colour.
//! - Alt-click: the other way round, the clicked object takes the selection's style.
//! - Shift-click: only the colour under the pointer, as the selection's fill.
//! - Nothing else selected: the click picks the style for the next shape (the Fill and Stroke
//!   chips and the shape options), so the next drawn shape looks like the clicked one.

use photocraft_doc::{LayerContent, LayerId};
use serde_json::{Value, json};

use crate::PhotocraftApp;
use crate::canvas::ToolEvent;

fn status(app: &mut PhotocraftApp, msg: String, error: bool) {
    app.ui.status = msg;
    app.ui.status_error = error;
}

/// The vector shape or type layer under document point (`x`, `y`).
fn object_at(app: &mut PhotocraftApp, x: f64, y: f64) -> Option<LayerId> {
    let tol = crate::tools::hr_move_select::tolerance(app);
    let id = app.run("layer.pickAt", json!({"x": x, "y": y, "target": "layer", "select": false, "tolerance": tol})).ok()?["layer"].as_u64()?;
    let st = app.session.active()?;
    let l = st.doc.layer(LayerId(id))?;
    matches!(l.content, LayerContent::Shape(_) | LayerContent::Text(_)).then_some(LayerId(id))
}

/// Does the selection hold a shape or type layer other than `picked` (a Vector layer counts when
/// it holds one)?
fn has_targets(app: &PhotocraftApp, picked: Option<LayerId>) -> bool {
    let Some(st) = app.session.active() else { return false };
    let sel = st.selected_layers();
    st.doc.walk().into_iter().any(|(_, _, l)| {
        let styled = matches!(l.content, LayerContent::Shape(_) | LayerContent::Text(_));
        let chosen = sel.contains(&l.id) || photocraft_engine::hr_vector_layer::owner(&st.doc, l.id).is_some_and(|v| sel.contains(&v));
        styled && chosen && Some(l.id) != picked
    })
}

/// The selection's style source for an Alt-click: the active layer when it is a shape or type
/// layer, else the top selected shape.
fn selection_source(app: &PhotocraftApp) -> Option<LayerId> {
    let st = app.session.active()?;
    let active = st.active_layer.filter(|id| st.doc.layer(*id).is_some_and(|l| matches!(l.content, LayerContent::Shape(_) | LayerContent::Text(_))));
    active.or_else(|| crate::hr_shape_paint::targets(app).first().map(|t| t.0))
}

/// The clicked object's style becomes the next shape's fill and stroke.
fn adopt_from(app: &mut PhotocraftApp, id: LayerId) {
    let Some(st) = app.session.active() else { return };
    let Some(l) = st.doc.layer(id) else { return };
    match &l.content {
        LayerContent::Shape(sh) => {
            let (fill, stroke) = (sh.fill.clone(), sh.stroke.clone());
            crate::hr_shape_paint::adopt(app, fill, stroke);
        }
        LayerContent::Text(t) => {
            let c = crate::shape_paint_ui::rgba_of(&t.runs.first().map_or(t.color, |r| r.style.color));
            set_foreground(app, [c[0], c[1], c[2]]);
            app.ui.tool_options.shape_fill = true;
            app.ui.tool_options.shape_fill_gradient = None;
        }
        _ => return,
    }
    status(app, tl!("Style picked for the next shape").to_string(), false);
}

/// fork(colour): the foreground goes through `tools.setColors`, like every other colour pick, so
/// automation sees it and the Pixel/Vector sides keep their own colours (UPSTREAM.md › One colour
/// picker everywhere).
fn set_foreground(app: &mut PhotocraftApp, rgb: [f32; 3]) {
    // Only the tool colour: the Style Picker sets the next shape's style, it recolours nothing.
    if let Err(e) = app.run("tools.setColors", json!({ "foreground": crate::color_picker_ui::hex(rgb) })) {
        status(app, e, true);
    }
}

fn copy(app: &mut PhotocraftApp, params: Value) {
    match app.run("vector.copyStyle", params) {
        Ok(_) => {}
        Err(e) => status(app, e, true),
    }
}

/// A canvas event with the Style Picker in hand. Only a press does anything. `sample` is the
/// colour under the pointer (the Eyedropper's sampling), given by the canvas for a Shift-click.
pub(crate) fn pointer(app: &mut PhotocraftApp, ev: ToolEvent, mods: egui::Modifiers, sample: impl FnOnce(&mut PhotocraftApp, f64, f64) -> Option<[f32; 3]>) {
    let ToolEvent::Down { x, y, .. } = ev else { return };
    // Shift: only the colour under the pointer, as fill.
    if mods.shift {
        let Some(rgb) = sample(app, x, y) else { return };
        if has_targets(app, None) {
            copy(app, json!({"color": [rgb[0], rgb[1], rgb[2], 1.0]}));
        } else {
            set_foreground(app, rgb);
            app.ui.tool_options.shape_fill = true;
            app.ui.tool_options.shape_fill_gradient = None;
        }
        return;
    }
    let Some(picked) = object_at(app, x, y) else {
        status(app, tl!("Click a vector shape or a type layer to pick its style").to_string(), false);
        return;
    };
    if mods.alt {
        match selection_source(app).filter(|s| *s != picked) {
            Some(from) => copy(app, json!({"from": from.0, "to": [picked.0]})),
            None => status(app, tl!("Select the object whose style to apply first").to_string(), false),
        }
        return;
    }
    if has_targets(app, Some(picked)) {
        copy(app, json!({"from": picked.0}));
    } else {
        adopt_from(app, picked);
    }
}
