//! fork(brushes): the Eraser paints with the Brush's brush (UPSTREAM.md › Eraser shares the
//! Brush's brush).
//!
//! Upstream keeps one brush per painting tool, as Photoshop does (#6212): switching from the
//! Brush to the Eraser swaps in the Eraser's own size, hardness, tip, opacity, flow and the rest.
//! Magnus wants the two to stay the same, so the Eraser uses the Brush's slot: [`slot`] maps the
//! Eraser to the Brush wherever upstream picks, saves or restores a tool's brush, and the swap
//! between them changes nothing. The Eraser's Mode (Brush, Pencil, Block) is a tool option, not
//! part of the brush, so it stays the Eraser's own. Other tools keep their own brushes.

use crate::state::Tool;

#[cfg(test)]
thread_local! {
    /// Upstream's tests use the Eraser as "another tool with its own brush"; only our tests turn
    /// the sharing on, so theirs keep testing upstream's per-tool brushes.
    pub(crate) static ON_IN_TESTS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn active() -> bool {
    #[cfg(test)]
    {
        ON_IN_TESTS.with(std::cell::Cell::get)
    }
    #[cfg(not(test))]
    {
        true
    }
}

/// The tool whose brush `tool` paints with: the Brush's for the Eraser, its own for the rest.
pub(crate) fn slot(tool: Tool) -> Tool {
    if tool == Tool::Eraser && active() { Tool::Brush } else { tool }
}

/// Whether `tool` keeps a brush of its own (the Eraser doesn't, it shares the Brush's).
pub(crate) fn owns_brush(tool: Tool) -> bool {
    slot(tool) == tool
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PhotocraftApp;

    fn on() {
        ON_IN_TESTS.with(|f| f.set(true));
    }

    fn pick(app: &mut PhotocraftApp, tool: Tool) {
        app.ui.tool = tool;
        crate::paint_mouse::sync_tool_brush(app);
    }

    fn set(app: &mut PhotocraftApp, size: f32, hardness: f32, flow: f32) {
        let b = &mut app.session.tools.brush;
        (b.size, b.hardness, b.flow) = (size, hardness, flow);
        app.session.tools.brush_changed();
    }

    fn got(app: &PhotocraftApp) -> (f32, f32, f32) {
        let b = &app.session.tools.brush;
        (b.size, b.hardness, b.flow)
    }

    #[test]
    fn the_eraser_and_the_brush_share_one_brush() {
        on();
        let mut app = PhotocraftApp::new(photocraft_engine::Session::new(), crate::Services::default());
        pick(&mut app, Tool::Brush);
        set(&mut app, 80.0, 0.2, 0.4);
        pick(&mut app, Tool::Eraser);
        assert_eq!(got(&app), (80.0, 0.2, 0.4), "the Eraser takes the Brush's brush");
        set(&mut app, 30.0, 0.9, 0.7);
        pick(&mut app, Tool::Brush);
        assert_eq!(got(&app), (30.0, 0.9, 0.7), "a change made with the Eraser reaches the Brush");
        assert!(app.ui.tool_brushes.iter().all(|(t, _)| *t != Tool::Eraser), "no brush of the Eraser's own");
    }

    #[test]
    fn other_tools_keep_their_own_brushes() {
        on();
        let mut app = PhotocraftApp::new(photocraft_engine::Session::new(), crate::Services::default());
        pick(&mut app, Tool::Brush);
        set(&mut app, 80.0, 0.2, 0.4);
        pick(&mut app, Tool::Pencil);
        set(&mut app, 5.0, 1.0, 1.0);
        pick(&mut app, Tool::Eraser);
        assert_eq!(got(&app), (80.0, 0.2, 0.4));
        pick(&mut app, Tool::Pencil);
        assert_eq!(got(&app), (5.0, 1.0, 1.0));
    }

    #[test]
    fn the_eraser_mode_stays_its_own() {
        on();
        let mut app = PhotocraftApp::new(photocraft_engine::Session::new(), crate::Services::default());
        pick(&mut app, Tool::Eraser);
        app.ui.tool_options.eraser_mode = "block".into();
        pick(&mut app, Tool::Brush);
        pick(&mut app, Tool::Eraser);
        assert_eq!(app.ui.tool_options.eraser_mode, "block");
    }
}
