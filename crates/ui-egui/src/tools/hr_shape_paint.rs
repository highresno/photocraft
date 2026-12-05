//! fork: the Fill/Stroke swap button in the options bar, as in Vector (UPSTREAM.md › Vector-style
//! path tools). It swaps the selected shape layer's fill and stroke paint, and the next shape's:
//! the foreground and background colours (the next fill and stroke colours), their gradients, and
//! whether each is on.

use photocraft_doc::LayerContent;
use serde_json::{Value, json};

use crate::PhotocraftApp;
use crate::shape_paint_ui::paint_param;
use crate::vector_ui::enabled_stroke_width;

/// Swap fill and stroke: on the selected shape layer (one History step), and for the next shape.
pub(crate) fn swap(app: &mut PhotocraftApp) -> Result<(), String> {
    let selected = app.session.active().and_then(|st| {
        let id = st.active_layer?;
        match &st.doc.layer(id)?.content {
            LayerContent::Shape(sh) => Some((id, sh.fill.clone(), sh.stroke.clone())),
            _ => None,
        }
    });
    if let Some((id, fill, stroke)) = selected {
        let width = stroke.as_ref().map_or(0.0, |s| s.width);
        let new_fill = stroke.as_ref().map_or(Value::Null, |s| paint_param(&s.paint));
        let new_stroke = match &fill {
            Some(f) => json!({"color": paint_param(f), "width": if width > 0.0 { width } else { enabled_stroke_width(0.0) }}),
            None => Value::Null,
        };
        app.run("shape.edit", json!({"layer": id.0, "fill": new_fill, "stroke": new_stroke}))?;
    }
    let (fg, bg) = (app.session.tools.foreground, app.session.tools.background);
    app.run("tools.setColors", json!({"foreground": bg, "background": fg}))?;
    let o = &mut app.ui.tool_options;
    std::mem::swap(&mut o.shape_fill_gradient, &mut o.shape_stroke_gradient);
    let (had_fill, had_stroke) = (o.shape_fill, o.stroke_width > 0.0);
    o.shape_fill = had_stroke;
    o.stroke_width = if had_fill { enabled_stroke_width(o.stroke_width) } else { 0.0 };
    Ok(())
}
