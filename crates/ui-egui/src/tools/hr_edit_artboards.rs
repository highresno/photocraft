//! fork(artboards): Edit Artboards (UPSTREAM.md › Edit Artboards toggle).
//!
//! Artboards are locked on the canvas: no other tool moves or resizes them, and a click never
//! picks one. The Artboard tool is the way to edit them, as in Illustrator: picking it (toolbar,
//! ⇧V, the Artboard tool button in the Artboards panel's footer) unlocks the boards, and picking any tool
//! but Artboard, Hand, Zoom or Rotate View locks them again and goes back to working on the
//! board's layers. The board itself is never made the selected layer by this (the Layers panel's
//! artboard row stays unselectable); the tool works on the active layer's board. Off at start.

use photocraft_doc::{Layer, LayerContent};
use photocraft_engine::artboard_cmds::hr_model;
use serde_json::json;

use crate::PhotocraftApp;
use crate::state::Tool;

/// Edit Artboards is on.
pub(crate) fn on() -> bool {
    hr_model::editing()
}

/// Turn Edit Artboards on or off (the button).
pub(crate) fn set(app: &mut PhotocraftApp, enable: bool) {
    if !hr_model::enabled() || enable == on() {
        return;
    }
    hr_model::set_editing(enable);
    if enable {
        if app.ui.tool != Tool::Artboard {
            app.ui.hr_board_prev_tool = Some(app.ui.tool);
            app.ui.tool = Tool::Artboard;
            crate::tool_memory::ended_by_tool(app);
        }
    } else {
        if app.ui.tool == Tool::Artboard {
            app.ui.tool = app.ui.hr_board_prev_tool.take().filter(|t| *t != Tool::Artboard).unwrap_or(Tool::Move);
            crate::tool_memory::ended_by_tool(app);
        }
        app.ui.hr_board_prev_tool = None;
        leave_board(app);
    }
}

/// Toggle Edit Artboards.
pub(crate) fn toggle(app: &mut PhotocraftApp) {
    set(app, !on());
}

/// Each frame (and before each Artboard tool event): the Artboard tool unlocks the boards, and a
/// tool that doesn't work on boards locks them again. Before, picking the Artboard tool from the
/// toolbar left the boards locked, so it could neither move, draw nor add boards.
pub(crate) fn sync(app: &mut PhotocraftApp) {
    if !hr_model::enabled() {
        return;
    }
    if app.ui.tool == Tool::Artboard {
        if !on() {
            hr_model::set_editing(true);
        }
        return;
    }
    if on() && !matches!(app.ui.tool, Tool::Hand | Tool::Zoom | Tool::RotateView) {
        hr_model::set_editing(false);
        app.ui.hr_board_prev_tool = None;
        leave_board(app);
    }
}

/// With a board itself selected (a new board is), select its top layer instead, so nothing moves
/// the board.
fn leave_board(app: &mut PhotocraftApp) {
    let Some(st) = app.session.active() else { return };
    let Some(top) = st.active_layer.and_then(|a| st.doc.layer(a)).filter(|l| l.artboard().is_some()).and_then(|l| match &l.content {
        LayerContent::Group(g) => g.children.last().map(|c: &Layer| c.id),
        _ => None,
    }) else {
        return;
    };
    let _ = app.run("layer.select", json!({"layer": top.0}));
}

/// The Artboards panel footer's Artboard tool button: an ordinary icon button like the panel's
/// trash and +, showing the Artboard tool's own icon, lit while the boards are unlocked. A click
/// picks the Artboard tool (or goes back to the previous tool), the same as the toolbar. It was a
/// text button "Edit Artboards" until 2026-12-12 (Magnus: the tool already is the edit mode).
pub(crate) fn footer_button(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    if !hr_model::enabled() {
        return;
    }
    let editing = on();
    let enabled = app.session.active().is_some_and(|st| st.doc.has_artboards());
    let tip = if editing {
        tl!("Artboard Tool: artboards can be moved and resized. Click to lock them again.")
    } else {
        tl!("Artboard Tool: move and resize artboards")
    };
    let icon = crate::icons::tool_icon(Tool::Artboard);
    if ui.add_enabled_ui(enabled, |ui| crate::icons::button(ui, icon, 24.0, editing, tip)).inner.clicked() {
        toggle(app);
    }
}
