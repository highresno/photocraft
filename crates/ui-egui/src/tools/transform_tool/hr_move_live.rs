//! fork: Move tool transform box (UPSTREAM.md › Move tool transform box).
//!
//! With the Move tool, the selected layers always show a box with handles (Show Transform
//! Controls, on by default). Dragging a handle, or just outside a corner to turn, opens the
//! Free Transform session upstream has and applies it on release: one undo step per drag, no
//! commit or cancel, and the Move tool's options bar stays. Corners scale freely and Shift keeps
//! proportions, Alt scales from the centre, as in Vector's box. Keep Quality When Transforming
//! still applies, because the release goes through the normal commit.

use super::{PhotocraftApp, Tool};

/// A Move-tool box drag began a session: apply it when the pointer is released. Reuses the
/// frame tool's commit-on-release flag, which the canvas checks on every release.
pub(crate) fn started(app: &mut PhotocraftApp) {
    app.ui.frame_tool.auto_transform = true;
}

/// A Move-tool box drag is in progress (its session ends on release).
pub(crate) fn live(app: &PhotocraftApp) -> bool {
    app.ui.tool == Tool::Move && app.ui.frame_tool.auto_transform && app.ui.transform.is_some()
}
