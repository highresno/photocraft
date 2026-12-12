//! fork(artboards): a Free Transform box dragged over another artboard takes its layers there, as a
//! Move drag does (UPSTREAM.md › Artboards work like canvases). The pointer at the release of the
//! last drag inside the box is kept for the session and sent as `edit.transform`'s `at`; the engine
//! nests the layers into the board under it (`hr_model::drop_board`). A drag that ends over no
//! board, a handle drag (scale, rotate) or no drag at all keeps the layers on their board.

use std::cell::Cell;

thread_local! {
    /// `(session, [x, y])`: the transform session and the pointer in document pixels.
    static DROP: Cell<Option<(u64, [f64; 2])>> = const { Cell::new(None) };
}

/// A drag inside the box of `session` was released at `at` (document pixels).
pub(super) fn released(session: u64, at: [f64; 2]) {
    if at.iter().all(|v| v.is_finite()) {
        DROP.with(|d| d.set(Some((session, at))));
    }
}

/// Adds `at` to the commit params of `session` when a drag inside its box was released (and
/// forgets it, so the next session starts clean).
pub(super) fn add_to(session: u64, p: &mut serde_json::Value) {
    if let Some((s, at)) = DROP.with(Cell::take)
        && s == session
    {
        p["at"] = serde_json::json!(at);
    }
}
