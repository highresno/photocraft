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

thread_local! {
    static QUICK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Run `f` (a box opening from a Move-tool handle press) with a quick preview: a large layer
/// (big type, say) opens at once on the UI thread from its own rendered pixels at a capped
/// resolution, instead of preparing in the background while the drag is lost. The release
/// renders it again at full quality as before.
pub(crate) fn quick<R>(f: impl FnOnce() -> R) -> R {
    QUICK.with(|q| q.set(true));
    let r = f();
    QUICK.with(|q| q.set(false));
    r
}

/// Whether the box being opened wants [`quick`]'s preview.
pub(super) fn is_quick() -> bool {
    QUICK.with(std::cell::Cell::get)
}

/// The longest side of a quick preview, in texels.
pub(super) const QUICK_SIDE: usize = 2048;

/// A Move-tool box drag is in progress (its session ends on release).
pub(crate) fn live(app: &PhotocraftApp) -> bool {
    app.ui.tool == Tool::Move && app.ui.frame_tool.auto_transform && app.ui.transform.is_some()
}
