//! fork(artboards): Edit Artboards (UPSTREAM.md › Edit Artboards toggle).
//!
//! Artboards are locked on the canvas: no other tool moves or resizes them, and a click never
//! picks one. The Artboard tool is the way to edit them, as in Illustrator: picking it (toolbar,
//! ⇧V, the Edit Artboards button in the Artboards panel) unlocks the boards, and picking any tool
//! but Artboard, Hand, Zoom or Rotate View locks them again and goes back to working on the
//! board's layers. The board itself is never made the selected layer by this (the Layers panel's
//! artboard row stays unselectable); the tool works on the active layer's board. Off at start.

use photocraft_doc::{Layer, LayerContent};
use photocraft_engine::artboard_cmds::hr_model;
use serde_json::json;

use crate::PhotocraftApp;
use crate::state::Tool;

/// The tool in use before Edit Artboards switched to the Artboard tool.
static PREVIOUS_TOOL: std::sync::Mutex<Option<Tool>> = std::sync::Mutex::new(None);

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
    let mut prev = PREVIOUS_TOOL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if enable {
        if app.ui.tool != Tool::Artboard {
            *prev = Some(app.ui.tool);
            app.ui.tool = Tool::Artboard;
            crate::tool_memory::ended_by_tool(app);
        }
    } else {
        if app.ui.tool == Tool::Artboard {
            app.ui.tool = prev.take().filter(|t| *t != Tool::Artboard).unwrap_or(Tool::Move);
            crate::tool_memory::ended_by_tool(app);
        }
        *prev = None;
        drop(prev);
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
        *PREVIOUS_TOOL.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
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

/// The compact Edit Artboards toggle for the Artboards panel's footer bar.
pub(crate) fn footer_button(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    if !hr_model::enabled() {
        return;
    }
    let editing = on();
    let enabled = app.session.active().is_some_and(|st| st.doc.has_artboards());
    let resp = ui
        .add_enabled(enabled, egui::Button::new(egui::RichText::new(tl!("Edit Artboards")).size(12.0)).selected(editing).min_size(egui::vec2(0.0, 22.0)))
        .on_hover_text(if editing {
            tl!("Artboards can be moved and resized; clicks pick only artboards. Click to lock them again.")
        } else {
            tl!("Artboards are locked. Click to move or resize them.")
        });
    if resp.clicked() {
        toggle(app);
    }
}
