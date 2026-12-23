//! fork(locks): a locked layer is refused at the press, and the pointer says so before it
//! (UPSTREAM.md › Locked layers stay locked; Magnus 2026-12-10: "blocked before it happens").
//!
//! The engine guard (`photocraft_engine::hr_lock_guard`) still takes back any change to a locked
//! layer after the fact; this keeps the common tools from starting a drag at all, so nothing
//! flickers back. One rule for every tool ([`locked_target`]) feeds both the no-entry pointer
//! (`canvas.rs`) and the refusal at the press ([`press`], `canvas/tool_input.rs`):
//!
//! - painting tools on the layer's pixels: Lock All or Lock Image Pixels (the locked Background
//!   of a new document is not refused: painting there makes a new layer above it);
//! - the Move tool over the selected layers when they are all locked in place (Lock All or Lock
//!   Position); the press itself keeps upstream's `move_lock` refusal;
//! - Direct Selection and Path Selection on the active shape's own path when it is locked;
//! - the Vector tools that reshape the selected shapes (Smooth, Knife, Vector Eraser, Rotate,
//!   Reflect, Scale, Shear) when every selected layer is locked.
//!
//! Free Transform refuses when it opens (`transform_tool::begin`, [`before_transform`]).

use photocraft_doc::{Document, LayerContent, LayerId};
use serde_json::json;

use crate::PhotocraftApp;
use crate::state::Tool;

/// The locked layer a press with `tool` at document point `p` would edit, if any.
pub(crate) fn locked_target(app: &PhotocraftApp, tool: Tool, p: [f64; 2]) -> Option<LayerId> {
    let st = app.session.active()?;
    let doc = &st.doc;
    let active = st.active_layer.filter(|id| doc.layer(*id).is_some());
    if crate::rasterize_prompt::paints_pixels(app, tool) {
        let id = active?;
        let locks = doc.effective_locks(id);
        let painting_pixels = crate::canvas::paint_target(app) == json!("pixels");
        return (painting_pixels && (locks.all || locks.pixels) && !crate::hr_lock_toast::is_locked_background(doc, id)).then_some(id);
    }
    match tool {
        Tool::Move => {
            let targets = photocraft_engine::layer_multi_cmds::move_targets(doc, &st.selected_layers());
            let all_locked = !targets.is_empty()
                && targets.iter().all(|id| {
                    let l = doc.effective_locks(*id);
                    l.all || l.position
                });
            let over = targets.iter().any(|id| doc.layer(*id).and_then(photocraft_engine::layer_multi_cmds::layer_bounds).is_some_and(|b| b.contains(p[0].floor() as i32, p[1].floor() as i32)));
            (all_locked && over).then(|| targets.first().copied()).flatten()
        }
        Tool::DirectSelection | Tool::PathSelection => {
            let id = active?;
            let l = doc.layer(id)?;
            let LayerContent::Shape(sh) = &l.content else { return None };
            let tol = crate::tools::hr_move_select::tolerance(app);
            let on_path = photocraft_vector::edit::hit(&sh.path, photocraft_geom::Point::new(p[0], p[1]), tol, &[]).is_some();
            (doc.effective_locks(id).all && on_path).then_some(id)
        }
        Tool::Smooth | Tool::Knife | Tool::VectorEraser | Tool::Rotate | Tool::Reflect | Tool::Scale | Tool::Shear | Tool::Width => {
            let selected = st.selected_layers();
            let all_locked = !selected.is_empty() && selected.iter().all(|id| doc.effective_locks(*id).all);
            all_locked.then(|| active.or_else(|| selected.first().copied())).flatten()
        }
        _ => None,
    }
}

/// Whether the pointer at `p` shows the no-entry sign for `tool` (not during a drag or a Free
/// Transform: those were allowed when they started).
pub(crate) fn shows_locked_cursor(app: &PhotocraftApp, tool: Tool, p: [f64; 2]) -> bool {
    app.drag.is_none() && app.ui.transform.is_none() && locked_target(app, tool, p).is_some()
}

/// A press with `tool` at `p`: refused, with the locked toast, when it would edit a locked layer.
/// The Move tool and Lock All painting keep upstream's own refusals (they already stop at the
/// press and their alert becomes the same toast). True when the press is used up.
pub(crate) fn press(app: &mut PhotocraftApp, tool: Tool, p: [f64; 2]) -> bool {
    if tool == Tool::Move || app.ui.transform.is_some() {
        return false;
    }
    let Some(id) = locked_target(app, tool, p) else { return false };
    let upstream_refuses = crate::rasterize_prompt::paints_pixels(app, tool) && app.session.active().is_some_and(|st| st.doc.effective_locks(id).all);
    if upstream_refuses {
        return false;
    }
    refuse(app, id);
    true
}

/// The toast (and the status bar, for automation) for a refused press on `id`.
fn refuse(app: &mut PhotocraftApp, id: LayerId) {
    crate::hr_lock_toast::refuse(&app.session, id);
    let name = app.session.active().and_then(|st| st.doc.layer(photocraft_engine::hr_lock_guard::lock_owner_of(&st.doc, id))).map(|l| l.name.clone());
    app.ui.status = photocraft_engine::hr_lock_guard::locked_message(&name.unwrap_or_default());
    app.ui.status_error = true;
}

/// Free Transform on the selected layers: locked ones leave a mixed selection, as for every
/// other command; when only locked layers are selected (several) it is refused with the toast.
pub(crate) fn before_transform(app: &mut PhotocraftApp) -> Result<(), String> {
    let Some(st) = app.session.active() else { return Ok(()) };
    let selected = st.selected_layers();
    let locked: Vec<LayerId> = selected.iter().copied().filter(|id| locked_all(&st.doc, *id)).collect();
    if locked.is_empty() {
        return Ok(());
    }
    if locked.len() < selected.len() {
        photocraft_engine::hr_lock_guard::narrow_selection(&mut app.session);
        return Ok(());
    }
    // One layer: upstream's own check refuses when the box would open (its alert becomes the toast).
    if selected.len() < 2 {
        return Ok(());
    }
    let id = st.active_layer.filter(|a| locked.contains(a)).or_else(|| locked.first().copied()).unwrap_or(LayerId(0));
    refuse(app, id);
    Err(app.ui.status.clone())
}

fn locked_all(doc: &Document, id: LayerId) -> bool {
    doc.effective_locks(id).all
}
