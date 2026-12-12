//! fork(colour): Pixel and Vector keep their own colours (UPSTREAM.md › Pixel and Vector colours).
//! In a vector context (the Vector toolbar, or a shape, Pen or path selection tool in hand) the
//! toolbar's two chips are the Fill and Stroke ([`crate::hr_shape_paint`]), and picking a shape
//! copies its fill and stroke into them. Without this, that overwrote the brush colours: back in
//! Pixel mode the colour you painted with was gone.
//!
//! Now each side has its own pair. When the side changes, the pair in use is put aside and the
//! other side's pair comes back; entering the vector side with shapes selected then shows their
//! fill and stroke, as before. The first time the vector side is used it starts from the pixel
//! colours. A targeted mask has its own pair (UPSTREAM.md › Mask colours): while a mask is the
//! target nothing switches, and the switch happens once the pixels are the target again.

use serde::{Deserialize, Serialize};

use crate::PhotocraftApp;

/// Which side the current foreground/background belong to, and the other side's pair.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sides {
    /// The current pair is the Vector side's (Fill and Stroke).
    pub vector: bool,
    /// The other side's foreground and background, put aside; `None` until a side was left once.
    pub other: Option<[[f32; 4]; 2]>,
}

/// Whether the chips are Fill and Stroke now, leaving masks aside (see the module docs).
fn vector_side(app: &PhotocraftApp) -> bool {
    app.ui.tool_options.hr_vector_toolbar || crate::apply_color::recolours_shapes(app.ui.tool)
}

/// Swap the colour pairs when the side changed. Called every frame.
pub(crate) fn tick(app: &mut PhotocraftApp) {
    if app.session.tools.mask_targeted {
        return;
    }
    let want = vector_side(app);
    if app.ui.tool_options.hr_color_sides.vector == want {
        return;
    }
    let tools = &mut app.session.tools;
    let sides = &mut app.ui.tool_options.hr_color_sides;
    let back = sides.other.replace([tools.foreground, tools.background]);
    sides.vector = want;
    if let Some([fg, bg]) = back {
        tools.foreground = fg;
        tools.background = bg;
    }
    // The selected shapes' fill and stroke show on the chips, as a selection change does.
    if want
        && app.ui.text_edit.is_none()
        && let Some((_, fill, stroke)) = crate::hr_shape_paint::targets(app).into_iter().next()
    {
        crate::hr_shape_paint::adopt(app, fill, stroke);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn app() -> PhotocraftApp {
        let mut app = PhotocraftApp::new(photocraft_engine::Session::new(), crate::Services::default());
        app.session.execute("file.new", json!({"width": 64, "height": 48})).unwrap();
        app.ui.tool = crate::state::Tool::Brush;
        tick(&mut app);
        app
    }

    /// A shape's fill picked in Vector mode doesn't replace the brush colour.
    #[test]
    fn pixel_colours_come_back_after_vector_mode() {
        let mut app = app();
        let red = [1.0, 0.0, 0.0, 1.0];
        app.session.tools.foreground = red;
        app.ui.tool_options.hr_vector_toolbar = true;
        tick(&mut app);
        app.session.tools.foreground = [0.0, 0.0, 1.0, 1.0];
        app.ui.tool_options.hr_vector_toolbar = false;
        tick(&mut app);
        assert_eq!(app.session.tools.foreground, red, "the brush colour is back");
        app.ui.tool_options.hr_vector_toolbar = true;
        tick(&mut app);
        assert_eq!(app.session.tools.foreground, [0.0, 0.0, 1.0, 1.0], "Vector keeps its own fill");
    }

    /// While a mask is the target the pairs stay where they are.
    #[test]
    fn a_targeted_mask_switches_nothing() {
        let mut app = app();
        app.session.tools.target_mask(true);
        let before = [app.session.tools.foreground, app.session.tools.background];
        app.ui.tool_options.hr_vector_toolbar = true;
        tick(&mut app);
        assert_eq!([app.session.tools.foreground, app.session.tools.background], before);
    }
}
