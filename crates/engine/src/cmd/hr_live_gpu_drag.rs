//! fork(pixel-effects): full quality while dragging when the graphics card draws every Effect of a
//! layer (UPSTREAM.md › Light and retro effects › Light effects on the GPU › Full quality while
//! dragging).
//!
//! A slow stack shows a rough, reduced render while the pointer is held down (`hr_live_draft`).
//! When every shown pixel effect of the stack is drawn on the graphics card
//! (`photocraft_algo::hr_looks::gpu::draws`), it renders fast enough at full size: then one worker
//! renders the layer's newest state at full quality, again and again while the drag lasts (the
//! newest state waits while a render runs; older ones are dropped), and each finished render is
//! shown at once. As with the rough render, nothing is recorded as current: the full render on
//! release follows as before. A stack with any effect on the CPU keeps the rough render.

use std::sync::{Arc, Mutex, PoisonError};

use photocraft_doc::{DocId, Document, LayerId};
use photocraft_raster::Surface;

use crate::fx_layer_cmds as fx;

struct Slot {
    doc: DocId,
    layer: LayerId,
    /// A render is running on the worker.
    running: bool,
    /// The newest state, rendered when the running render ends.
    next: Option<Arc<Document>>,
    /// The latest finished render, not shown yet.
    ready: Option<Surface>,
}

static SLOTS: Mutex<Vec<Slot>> = Mutex::new(Vec::new());

fn lock() -> std::sync::MutexGuard<'static, Vec<Slot>> {
    SLOTS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether the graphics card draws every shown pixel effect of layer `id`'s stack.
fn all_on_gpu(doc: &Document, id: LayerId) -> bool {
    let Some(l) = doc.layer(id) else { return false };
    let sm = match &l.content {
        photocraft_doc::LayerContent::Smart(sm) if fx::is_effect_layer(l) => sm,
        _ => match l.effects.live.as_deref() {
            Some(sm) => sm,
            None => return false,
        },
    };
    let mut any = false;
    for f in sm.smart_filters.iter().filter(|f| sm.filters_enabled && f.visible && !photocraft_doc::is_vector_filter(f)) {
        if f.command == photocraft_doc::STYLE_STAGE || photocraft_doc::is_vector_stage(&f.command) {
            continue;
        }
        match crate::filters::params_for(&f.command, &fx::run_params(&f.params)) {
            Some(p) if photocraft_algo::hr_looks::gpu::draws(&p) => any = true,
            _ => return false,
        }
    }
    any
}

/// While dragging: `None` when the stack isn't all on the graphics card (the caller makes the
/// rough render); otherwise the newest full-quality render to show (`Some(None)`: none finished
/// yet, keep what shows), and a render of `doc` as it is now is under way.
pub(crate) fn render(doc: &Document, id: LayerId) -> Option<Option<Surface>> {
    if !all_on_gpu(doc, id) {
        return None;
    }
    let mut slots = lock();
    let at = match slots.iter().position(|s| s.doc == doc.id && s.layer == id) {
        Some(i) => i,
        None => {
            slots.push(Slot { doc: doc.id, layer: id, running: false, next: None, ready: None });
            slots.len() - 1
        }
    };
    let slot = slots.get_mut(at)?;
    let ready = slot.ready.take();
    let snapshot = Arc::new(doc.clone());
    if slot.running {
        slot.next = Some(snapshot);
    } else {
        slot.running = true;
        let (doc_id, layer) = (doc.id, id);
        let work = move || {
            let mut snap = snapshot;
            loop {
                let r = crate::cmd::hr_live_async::render_layer(&snap, layer, &crate::jobs::JobCtx::new());
                let mut slots = lock();
                let Some(slot) = slots.iter_mut().find(|s| s.doc == doc_id && s.layer == layer) else { return };
                if let Ok(Some(px)) = r
                    && crate::cmd::hr_live_draft::dragging()
                {
                    slot.ready = Some(px);
                }
                match slot.next.take() {
                    Some(n) => snap = n,
                    None => {
                        slot.running = false;
                        return;
                    }
                }
            }
        };
        if std::thread::Builder::new().name("photo-effects-drag".into()).spawn(work).is_err() {
            slot.running = false;
            return None;
        }
    }
    Some(ready)
}

/// The pointer was let go: renders still running finish unseen, nothing waits.
pub(crate) fn end() {
    let mut slots = lock();
    slots.retain(|s| s.running);
    for s in slots.iter_mut() {
        s.next = None;
        s.ready = None;
    }
}
