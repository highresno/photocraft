//! fork: Edit Artboards (UPSTREAM.md › Edit Artboards toggle).
//!
//! Artboards are locked on the canvas: no tool moves or resizes them, and a click never picks
//! one. The Edit Artboards button (Artboards panel, Artboard tool bar) unlocks them: it switches
//! to the Artboard tool, and while it is on a click picks only boards (the content is ignored).
//! Turning it off, or picking a tool other than Artboard, Move, Hand, Zoom or Rotate View, locks
//! them again and goes back to working on the board's layers. Off at every start.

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
        }
        select_board(app);
    } else {
        if app.ui.tool == Tool::Artboard {
            app.ui.tool = prev.take().filter(|t| *t != Tool::Artboard).unwrap_or(Tool::Move);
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

/// Each frame: picking a tool that doesn't work on boards turns Edit Artboards off.
pub(crate) fn sync(app: &mut PhotocraftApp) {
    if on() && !matches!(app.ui.tool, Tool::Artboard | Tool::Move | Tool::Hand | Tool::Zoom | Tool::RotateView) {
        hr_model::set_editing(false);
        *PREVIOUS_TOOL.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        leave_board(app);
    }
}

/// Select the active layer's board, so the Artboard tool shows its handles.
fn select_board(app: &mut PhotocraftApp) {
    let Some(st) = app.session.active() else { return };
    let board = st.active_layer.and_then(|a| st.doc.artboard_of(a)).or_else(|| st.doc.artboards().first().map(|b| b.0));
    if let Some(id) = board.filter(|id| st.active_layer != Some(*id)) {
        let _ = app.run("layer.select", json!({"layer": id.0}));
    }
}

/// With a board itself selected, select its top layer instead, so nothing moves the board.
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

/// The Edit Artboards toggle button.
pub(crate) fn button(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    if !hr_model::enabled() {
        return;
    }
    let editing = on();
    let r = ui.add_enabled_ui(app.session.active().is_some_and(|st| st.doc.has_artboards()), |ui| {
        if editing { crate::widgets::primary_button(ui, tl!("Edit Artboards"), 0.0) } else { crate::widgets::secondary_button(ui, tl!("Edit Artboards"), 0.0) }
    });
    let resp = r.inner.on_hover_text(if editing {
        tl!("Artboards can be moved and resized; clicks pick only artboards. Click to lock them again.")
    } else {
        tl!("Artboards are locked. Click to move or resize them.")
    });
    if resp.clicked() {
        toggle(app);
    }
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
