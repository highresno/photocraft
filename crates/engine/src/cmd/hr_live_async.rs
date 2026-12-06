//! fork: live Effects that take long to render run on a worker thread (UPSTREAM.md › Live
//! Effects › Background renders).
//!
//! After an edit, [`crate::fx_layer_cmds::refresh_live`] renders every stale Effects stack before
//! the edit returns. A stack whose last render took [`SLOW`] or more is handed to [`schedule`]
//! instead: the layer keeps showing its previous render while a worker renders a snapshot of the
//! document, and [`install`] (called from [`crate::Session::poll_jobs`], every frame) puts the
//! result in, as no history step, when the layer's inputs are still the ones it was rendered
//! from. Anything else that leaves a stack stale (Undo, Redo, a newer edit) is found by the same
//! poll and scheduled too. A render that fails is reported through [`take_notice`].
//!
//! Only the app switches this on ([`set_enabled`]); tests, the CLI and scripts render inline as
//! before, so every command still returns with its pixels final.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use photocraft_doc::{DocId, Document, Layer, LayerContent, LayerId, SmartContentsId};
use photocraft_raster::Surface;

use crate::Session;
use crate::fx_layer_cmds as fx;

/// A stack that took this long to render is rendered in the background from then on.
const SLOW: Duration = Duration::from_millis(120);

static ENABLED: AtomicBool = AtomicBool::new(false);
/// The last render time of each stack, by its contents id.
static TIMES: Mutex<Option<HashMap<SmartContentsId, Duration>>> = Mutex::new(None);
static PENDING: Mutex<Vec<Pending>> = Mutex::new(Vec::new());
static NOTICE: Mutex<Option<String>> = Mutex::new(None);
/// A worker's answer: the new render, `None` when the layer has no stack any more.
type Rendered = Result<Option<Surface>, String>;
/// The active document state [`install`] last looked for stale stacks in.
static LAST_SCAN: Mutex<Option<(DocId, u64, usize)>> = Mutex::new(None);

struct Pending {
    doc: DocId,
    layer: LayerId,
    /// What the render was made from ([`stamp`]).
    stamp: [u8; 32],
    /// The layer as it was: keeps the tiles the stamp names by address alive.
    _pin: Layer,
    ctx: crate::jobs::JobCtx,
    rx: Receiver<Rendered>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Switches background renders on (the desktop app does, at start).
pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::SeqCst);
}

#[cfg(test)]
thread_local! {
    /// Tests switch background renders on for their own thread only.
    static TEST_ON: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn enabled() -> bool {
    #[cfg(test)]
    if TEST_ON.with(std::cell::Cell::get) {
        return true;
    }
    ENABLED.load(Ordering::SeqCst)
}

/// Whether a render is running in the background (the app keeps drawing frames until it lands).
pub fn busy() -> bool {
    !lock(&PENDING).is_empty()
}

/// The latest "an effect could not be shown" message, once, for the status bar.
pub fn take_notice() -> Option<String> {
    lock(&NOTICE).take()
}

pub(crate) fn note_error(layer: &str, e: &dyn std::fmt::Display) {
    *lock(&NOTICE) = Some(format!("The effects on \"{layer}\" could not be shown: {e}"));
}

/// Remember how long stack `contents` took to render.
pub(crate) fn timed(contents: SmartContentsId, took: Duration) {
    lock(&TIMES).get_or_insert_with(HashMap::new).insert(contents, took);
}

/// Whether stack `contents` should render in the background.
pub(crate) fn defer(contents: SmartContentsId) -> bool {
    enabled() && lock(&TIMES).as_ref().and_then(|t| t.get(&contents)).is_some_and(|d| *d >= SLOW)
}

/// Everything layer `l`'s Effects render from: the filters, the masks, the depth a live Lens
/// Blur reads, and its pixels (tiles by address, a group's children, a fill's settings).
fn stamp(doc: &Document, l: &Layer) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(&l.id.0.to_le_bytes());
    h.update(&[u8::from(l.effects.enabled)]);
    if let Some(sm) = l.effects.live.as_deref() {
        h.update(&sm.contents_id.0.to_le_bytes());
        h.update(serde_json::to_string(&sm.smart_filters).unwrap_or_default().as_bytes());
        h.update(&[u8::from(sm.filters_enabled)]);
        if let Some(m) = &sm.filter_mask {
            h.update(&fx::mask_fingerprint(m));
        }
    }
    for (id, m) in &l.effects.stage_masks {
        h.update(&id.to_le_bytes());
        h.update(&fx::mask_fingerprint(m));
    }
    h.update(&fx::masks_fingerprint(Some(l)));
    h.update(&crate::cmd::hr_live_depth::stack_key(doc, l.id));
    match (&l.content, l.source_surface()) {
        (_, Some(s)) => {
            h.update(format!("{:?}{:?}", s.format(), s.default_pixel()).as_bytes());
            let mut tiles: Vec<_> = s.tiles().collect();
            tiles.sort_by_key(|(c, _)| (c.ty, c.tx));
            for (c, t) in tiles {
                h.update(&c.tx.to_le_bytes());
                h.update(&c.ty.to_le_bytes());
                h.update(&(std::sync::Arc::as_ptr(t) as usize as u64).to_le_bytes());
            }
        }
        (LayerContent::Group(_), None) => {
            h.update(&fx::group_fingerprint(l).0);
        }
        (LayerContent::Fill(_), None) => {
            h.update(&fx::fill_fingerprint(l, doc.bounds()));
        }
        _ => {}
    }
    *h.finalize().as_bytes()
}

/// Render the Effects of `ids` in `doc` on a worker, replacing any render still running for them.
pub(crate) fn schedule(doc: &Document, ids: &[LayerId]) {
    let snapshot = std::sync::Arc::new(doc.clone());
    let mut pending = lock(&PENDING);
    for &id in ids {
        let Some(l) = doc.layer(id) else { continue };
        let st = stamp(doc, l);
        if pending.iter().any(|p| p.doc == doc.id && p.layer == id && p.stamp == st) {
            continue;
        }
        // A newer state of the same layer: the older render is of no use any more.
        pending.retain(|p| {
            let old = p.doc == doc.id && p.layer == id;
            if old {
                p.ctx.cancel();
            }
            !old
        });
        let ctx = crate::jobs::JobCtx::new();
        let (tx, rx) = std::sync::mpsc::channel();
        let work = {
            let (ctx, snapshot) = (ctx.clone(), snapshot.clone());
            move || {
                let mut d = (*snapshot).clone();
                let started = web_time::Instant::now();
                let r = fx::refresh_live_layer_in(&mut d, id, &ctx).map_err(|e| e.to_string()).map(|_| {
                    d.layer(id).and_then(|l| l.effects.live.as_deref()).and_then(|sm| sm.cache.clone())
                });
                if let Some(sm) = d.layer(id).and_then(|l| l.effects.live.as_deref()) {
                    timed(sm.contents_id, started.elapsed());
                }
                let _ = tx.send(r);
            }
        };
        if std::thread::Builder::new().name("photo-live-effects".into()).spawn(work).is_err() {
            continue;
        }
        pending.push(Pending { doc: doc.id, layer: id, stamp: st, _pin: l.clone(), ctx, rx });
    }
}

/// Put finished background renders into their documents, and schedule any stack of the active
/// document left stale (by Undo, Redo or an edit made while a render ran).
pub(crate) fn install(s: &mut Session) {
    if !enabled() {
        return;
    }
    let mut done: Vec<(DocId, LayerId, [u8; 32], Rendered)> = Vec::new();
    {
        let mut pending = lock(&PENDING);
        pending.retain(|p| match p.rx.try_recv() {
            Ok(r) => {
                done.push((p.doc, p.layer, p.stamp, r));
                false
            }
            Err(TryRecvError::Empty) => true,
            Err(TryRecvError::Disconnected) => false,
        });
    }
    for (doc_id, layer, st, r) in done {
        if s.job_on(doc_id).is_some() {
            continue;
        }
        let Some(state) = s.docs.iter_mut().find(|d| d.doc.id == doc_id) else { continue };
        let Some(l) = state.doc.layer(layer) else { continue };
        if stamp(&state.doc, l) != st {
            continue;
        }
        let px = match r {
            Ok(Some(px)) => px,
            Ok(None) => continue,
            Err(e) => {
                if e != "cancelled" {
                    note_error(&l.name, &e);
                }
                continue;
            }
        };
        let mut doc = (*state.doc).clone();
        if let Some(live) = doc.layer_mut(layer).and_then(|l| l.effects.live.as_deref_mut()) {
            live.cache = Some(px);
        }
        let doc = std::sync::Arc::new(doc);
        let clean = state.saved_revision == state.revision;
        let before = std::mem::replace(&mut state.doc, doc);
        state.revision += 1;
        if clean {
            state.saved_revision = state.revision;
        }
        state.last_damage = crate::layer_multi_cmds::step_damage(&before, &state.doc);
    }
    // Stacks left stale in the active document, looked for once per change of it.
    let Some(state) = s.active() else { return };
    if s.job_on(state.doc.id).is_some() {
        return;
    }
    {
        let mut last = lock(&LAST_SCAN);
        let now = (state.doc.id, state.revision, std::sync::Arc::as_ptr(&state.doc) as usize);
        if *last == Some(now) {
            return;
        }
        *last = Some(now);
    }
    let stale = fx::stale_live(&state.doc);
    if !stale.is_empty() {
        let doc = state.doc.clone();
        schedule(&doc, &stale);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn red_at(s: &Session, x: i32, y: i32) -> f32 {
        photocraft_compose::flatten(&s.active().unwrap().doc).get(x, y)[0]
    }

    #[test]
    fn a_slow_stack_keeps_its_last_render_until_the_background_one_lands() {
        TEST_ON.with(|c| c.set(true));
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 64, "height": 64, "background": "transparent"})).unwrap();
        s.execute("layer.new.layer", json!({})).unwrap();
        let id = s.active().unwrap().active_layer.unwrap();
        s.execute("filter.blur.gaussianBlur", json!({"radius": 2})).unwrap();
        let contents = s.active().unwrap().doc.layer(id).unwrap().effects.live.as_ref().unwrap().contents_id;
        // Pretend the stack is slow.
        timed(contents, Duration::from_secs(1));
        s.edit("square", |doc, _| {
            let surf = doc.layer_mut(id).unwrap().surface_mut().unwrap();
            let fmt = surf.format();
            let r = photocraft_geom::Rect::new(20, 20, 44, 44);
            let px: Vec<f32> = (0..r.width() * r.height()).flat_map(|_| photocraft_raster::from_rgba(&fmt, [1.0, 0.0, 0.0, 1.0])).collect();
            surf.write_region(r, &px);
            Ok(())
        })
        .unwrap();
        assert!(red_at(&s, 32, 32) < 0.5, "the old render still shows right after the edit");
        let rev = s.active().unwrap().revision;
        for _ in 0..500 {
            s.poll_jobs();
            if !busy() && red_at(&s, 32, 32) > 0.5 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(red_at(&s, 32, 32) > 0.5, "the background render landed");
        assert!(s.active().unwrap().revision > rev, "and the canvas was told");
        assert!(s.active().unwrap().history.undo_label() == Some("square"), "without a history step of its own");
        TEST_ON.with(|c| c.set(false));
    }
}
