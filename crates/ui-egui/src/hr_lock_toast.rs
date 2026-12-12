//! fork(locks): a change refused because a layer is locked shows a toast with Unlock (Magnus 2026-12-10;
//! UPSTREAM.md › Locked layers stay locked). The engine refuses it (`hr_lock_guard`); this only
//! tells the user and offers the way out.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use photocraft_doc::LayerId;
use photocraft_engine::hr_lock_guard::Refusal;
use serde_json::json;

use crate::PhotocraftApp;
use crate::theme::Tokens;

/// How long the toast stays without a click.
const SHOWN_FOR: Duration = Duration::from_secs(4);

thread_local! {
    /// The toast showing now. Per thread, like the engine's refusal it comes from (the UI thread in
    /// the app; parallel tests each have their own).
    static TOAST: RefCell<Option<(Refusal, Instant)>> = const { RefCell::new(None) };
}

/// Takes the engine's last refusal into the toast; called once per frame. The toast says it, so
/// the status bar doesn't say it again.
pub(crate) fn take(app: &mut PhotocraftApp, ctx: &egui::Context) {
    if let Some(r) = photocraft_engine::hr_lock_guard::take_refusal() {
        if app.ui.status == r.why {
            app.ui.status.clear();
            app.ui.status_error = false;
        }
        TOAST.with(|t| *t.borrow_mut() = Some((r, Instant::now())));
        ctx.request_repaint();
    }
}

/// An upstream "… because the layer is locked." alert (Brush, Move, Type, Transform…) becomes the
/// toast instead of a dialog: the alert is opened as an ordinary dialog (automation and tests see
/// it), and the first frame that draws it closes it and shows the toast. True when `d` was one.
pub(crate) fn adopt(app: &mut PhotocraftApp, ctx: &egui::Context, d: &crate::state::Dialog) -> bool {
    if d.kind != crate::state::DialogKind::Error {
        return false;
    }
    let Some(message) = d.fields.get("message").and_then(serde_json::Value::as_str).filter(|m| m.contains("layer is locked")).map(str::to_string) else {
        return false;
    };
    let layers = app
        .session
        .active()
        .map(|st| {
            let mut out: Vec<LayerId> = Vec::new();
            for id in st.selected_layers() {
                let l = st.doc.effective_locks(id);
                let owner = photocraft_engine::hr_lock_guard::lock_owner_of(&st.doc, id);
                if (l.all || l.position || l.pixels || st.doc.is_background(id)) && !out.contains(&owner) {
                    out.push(owner);
                }
            }
            out
        })
        .unwrap_or_default();
    // The same words as every other refusal: which layer is locked.
    let why = layers
        .first()
        .and_then(|id| app.session.active().and_then(|st| st.doc.layer(*id)).map(|l| photocraft_engine::hr_lock_guard::locked_message(&l.name)))
        .unwrap_or(message);
    let _ = crate::dialogs::confirm(app, d.id);
    photocraft_engine::hr_lock_guard::note_refusal_for(&why, layers);
    take(app, ctx);
    true
}

/// Draws the toast while it lasts; Unlock frees the layers that stopped the change.
pub(crate) fn show(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let current = TOAST.with(|t| t.borrow().clone());
    let Some((refusal, since)) = current else { return };
    if since.elapsed() > SHOWN_FOR {
        TOAST.with(|t| t.borrow_mut().take());
        return;
    }
    let t = Tokens::get(ctx);
    let (mut unlock, mut close) = (false, false);
    let can_unlock = !refusal.layers.is_empty();
    let card = crate::widgets::hr_toast::show(ctx, egui::Id::unique("hr-lock-toast"), &t, &refusal.why, "", |ui| {
        if can_unlock && crate::widgets::hr_toast::button(ui, &t, "Unlock") {
            unlock = true;
        }
        if crate::widgets::hr_toast::button(ui, &t, "OK") {
            close = true;
        }
    });
    if unlock {
        for id in &refusal.layers {
            unlock_layer(app, *id);
        }
    }
    if unlock || close {
        TOAST.with(|t| t.borrow_mut().take());
    } else if card.contains_pointer() {
        // It stays while the pointer is on it, so it doesn't leave just before Unlock is clicked.
        TOAST.with(|t| {
            if let Some((_, since)) = t.borrow_mut().as_mut() {
                *since = Instant::now();
            }
        });
        ctx.request_repaint_after(SHOWN_FOR);
    } else {
        // Repaint when it is time to go, also with no input.
        ctx.request_repaint_after(SHOWN_FOR.saturating_sub(since.elapsed()));
    }
}

/// A change the shell refuses itself because `id` is locked (a keyframe or drawing in the
/// timeline, say): the same toast, words and Unlock as the engine's refusals.
pub(crate) fn refuse(session: &photocraft_engine::Session, id: LayerId) {
    let Some(st) = session.active() else { return };
    let owner = photocraft_engine::hr_lock_guard::lock_owner_of(&st.doc, id);
    let name = st.doc.layer(owner).map(|l| l.name.clone()).unwrap_or_default();
    photocraft_engine::hr_lock_guard::note_refusal_for(&photocraft_engine::hr_lock_guard::locked_message(&name), vec![owner]);
}

/// Same as a click on the row's padlock: the Background becomes a normal layer, any other layer
/// loses its locks.
fn unlock_layer(app: &mut PhotocraftApp, id: LayerId) {
    let background = app.session.active().is_some_and(|st| st.doc.is_background(id));
    let (cmd, params) = if background {
        ("layer.new.layerFromBackground", json!({}))
    } else {
        ("layer.setProps", json!({"layer": id.0, "locks": {"transparency": false, "pixels": false, "position": false, "artboard": false, "all": false}}))
    };
    if let Err(e) = app.run(cmd, params) {
        app.ui.status = e;
        app.ui.status_error = true;
    }
}

/// A painting press on the locked Background (the Solid Color fill a new document or board starts
/// with) paints on a new empty layer above it instead of being refused (Magnus 2026-12-10). The
/// document still starts with only the Background. True when the layer was made.
pub(crate) fn paint_above_locked_background(app: &mut PhotocraftApp, tool: crate::state::Tool) -> bool {
    let paints = tool.is_brushlike()
        || matches!(tool, crate::state::Tool::PaintBucket)
        || (tool == crate::state::Tool::Gradient && app.ui.tool_options.gradient_classic);
    if !paints || !app.session.active().is_some_and(|st| st.active_layer.is_some_and(|id| locked_background(&st.doc, id))) {
        return false;
    }
    app.run("layer.new.layer", json!({})).is_ok()
}

/// Whether `id` is a fully locked Solid Color fill at the bottom of the document or of its board.
pub(crate) fn is_locked_background(doc: &photocraft_doc::Document, id: LayerId) -> bool {
    locked_background(doc, id)
}

fn locked_background(doc: &photocraft_doc::Document, id: LayerId) -> bool {
    let Some(path) = doc.path_of(id) else { return false };
    let Some(l) = doc.layer_at(&path) else { return false };
    let bottom = path.last() == Some(&0) && (path.len() == 1 || doc.layer_at(&path[..path.len() - 1]).is_some_and(|p| p.artboard().is_some()));
    bottom && l.locks.all && matches!(l.content, photocraft_doc::LayerContent::Fill(photocraft_doc::Fill::Solid(_)))
}
