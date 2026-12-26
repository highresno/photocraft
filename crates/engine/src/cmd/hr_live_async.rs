//! fork(live-effects): live Effects that take long to render run on a worker thread (UPSTREAM.md › Live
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

use photocraft_doc::{DocId, Document, Layer, LayerId, SmartContentsId};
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
pub(crate) type Rendered = Result<Option<Surface>, String>;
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

thread_local! {
    /// This thread wants its renders finished when the call returns (a video export).
    static INLINE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Run `f` with background renders off for this thread: every Effects stack it refreshes is final
/// when it returns (fork(animation): exported video frames).
pub(crate) fn inline<R>(f: impl FnOnce() -> R) -> R {
    let was = INLINE.with(|c| c.replace(true));
    let r = f();
    INLINE.with(|c| c.set(was));
    r
}

pub(crate) fn enabled() -> bool {
    if INLINE.with(std::cell::Cell::get) {
        return false;
    }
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

/// Whether stack `sm` should render in the background: it was slow last time, or it holds an
/// effect that reads the whole picture ([`heavy`]).
pub(crate) fn defer(sm: &photocraft_doc::SmartObject) -> bool {
    enabled() && (heavy(sm) || lock(&TIMES).as_ref().and_then(|t| t.get(&sm.contents_id)).is_some_and(|d| *d >= SLOW))
}

/// fork(live-effects): whether stack `sm` renders in the background even the first time (no render
/// to keep showing yet, a duplicate, a never-timed stack): it holds a light effect that reads the
/// whole picture first and may load an AI model (Volumetric Light, Rim Light, Depth Fog…). Those
/// never run on the app's own thread (UPSTREAM.md › Live Effects › Background renders).
pub(crate) fn defer_first(sm: &photocraft_doc::SmartObject) -> bool {
    enabled() && heavy(sm)
}

/// A shown stage of `sm` reads the whole picture before its tiles ([`photocraft_algo::hr_looks::reads_whole_picture`]).
fn heavy(sm: &photocraft_doc::SmartObject) -> bool {
    sm.filters_enabled
        && sm.smart_filters.iter().filter(|f| f.visible).any(|f| {
            f.command.contains(".hr")
                && f.command != photocraft_doc::EXTRUDE_STAGE // fork(pixel-effects): it only reads the layer's own edges, fast enough to drag
                && matches!(
                    crate::filters::params_for(&f.command, &fx::run_params(&f.params)),
                    Some(photocraft_algo::FilterParams::HrLook(l)) if photocraft_algo::hr_looks::reads_whole_picture(&l)
                )
        })
}

/// Waited before a background render starts: a newer change within it replaces the render
/// before any work is done (typing a value, a key held down, a slider stepped by the wheel).
const SETTLE: Duration = Duration::from_millis(120);

/// fork(live-effects): background renders run on their own threads, a few fewer than the
/// computer has, so the canvas and the panels always have cores to draw with while a slow effect
/// renders (UPSTREAM.md › Live Effects › Background renders).
fn pool() -> Option<&'static rayon::ThreadPool> {
    static POOL: std::sync::OnceLock<Option<rayon::ThreadPool>> = std::sync::OnceLock::new();
    POOL.get_or_init(|| {
        let cores = std::thread::available_parallelism().map_or(4, std::num::NonZeroUsize::get);
        rayon::ThreadPoolBuilder::new()
            .num_threads(cores.saturating_sub(2).max(1))
            .thread_name(|i| format!("photo-effects-{i}"))
            .build()
            .ok()
    })
    .as_ref()
}

/// What layer `l`'s Effects render from (fork(live-effects): shared with the up-to-date check, hr_shown).
fn stamp(doc: &Document, l: &Layer) -> [u8; 32] {
    // fork(live-effects): an Adjustment Layer's render follows the layers below it too.
    fx::effect_stamp(doc, l).unwrap_or_else(|| fx::hr_shown::stamp(doc, l))
}

/// Layer `id`'s Effects rendered from `snapshot` on the effects' own threads (fork(pixel-effects):
/// shared with the full-quality GPU renders while dragging, hr_live_gpu_drag).
pub(crate) fn render_layer(snapshot: &Document, id: LayerId, ctx: &crate::jobs::JobCtx) -> Rendered {
    let render = || {
        let mut d = snapshot.clone();
        let started = web_time::Instant::now();
        // fork(live-effects): an Adjustment Layer renders its own list over the layers below it.
        let effect = d.layer(id).and_then(|l| match &l.content {
            photocraft_doc::LayerContent::Smart(sm) if fx::is_effect(sm) => Some(sm.clone()),
            _ => None,
        });
        let r = match &effect {
            Some(sm) => crate::smart_cmds::render_in_ctx(&d, sm, ctx).map_err(|e| e.to_string()),
            None => fx::refresh_live_layer_in(&mut d, id, ctx)
                .map_err(|e| e.to_string())
                .map(|_| d.layer(id).and_then(|l| l.effects.live.as_deref()).and_then(|sm| sm.cache.clone())),
        };
        if let Some(c) = effect.as_ref().map(|sm| sm.contents_id).or_else(|| d.layer(id).and_then(|l| l.effects.live.as_deref()).map(|sm| sm.contents_id)) {
            timed(c, started.elapsed());
        }
        r
    };
    match pool() {
        Some(p) => p.install(render),
        None => render(),
    }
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
                // A newer change cancels this one while it waits.
                let settle = web_time::Instant::now();
                while settle.elapsed() < SETTLE {
                    if ctx.cancelled() {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                let _ = tx.send(render_layer(&snapshot, id, &ctx));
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
        // fork(live-effects): a render that can't go in now is not lost: the next poll looks for stale stacks
        // again (before, the stack counted as rendered and its effects stayed missing).
        if s.job_on(doc_id).is_some() {
            *lock(&LAST_SCAN) = None;
            continue;
        }
        let Some(state) = s.docs.iter_mut().find(|d| d.doc.id == doc_id) else { continue };
        let Some(l) = state.doc.layer(layer) else { continue };
        if stamp(&state.doc, l) != st {
            *lock(&LAST_SCAN) = None;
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
        match doc.layer_mut(layer).map(|l| (&mut l.content, &mut l.effects)) {
            // fork(live-effects): an Adjustment Layer shows its render as its contents.
            Some((photocraft_doc::LayerContent::Smart(sm), _)) if fx::is_effect(sm) => sm.cache = Some(px),
            Some((_, effects)) => {
                if let Some(live) = effects.live.as_deref_mut() {
                    live.cache = Some(px);
                }
            }
            None => {}
        }
        fx::hr_shown::note(&doc, layer); // fork(live-effects): the layer shows this render now
        fx::note_effect_shown(&doc, layer); // fork(live-effects): an Adjustment Layer too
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
    // fork(live-effects): rough renders while dragging stay until the pointer is let go (hr_live_draft); the
    // scan after that brings the full ones.
    if super::hr_live_draft::dragging() {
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
    let mut stale = fx::stale_live(&state.doc);
    stale.extend(fx::stale_effect_layers(&state.doc)); // fork(live-effects): Adjustment Layers too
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

    #[test]
    fn a_light_effect_renders_in_the_background_even_the_first_time() {
        TEST_ON.with(|c| c.set(true));
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 64, "height": 64, "background": "white"})).unwrap();
        s.execute("layer.new.layer", json!({})).unwrap();
        let id = s.active().unwrap().active_layer.unwrap();
        s.edit("grey", |doc, _| {
            let surf = doc.layer_mut(id).unwrap().surface_mut().unwrap();
            let fmt = surf.format();
            let r = photocraft_geom::Rect::new(0, 0, 64, 64);
            let px: Vec<f32> = (0..r.width() * r.height()).flat_map(|_| photocraft_raster::from_rgba(&fmt, [0.2, 0.2, 0.2, 1.0])).collect();
            surf.write_region(r, &px);
            Ok(())
        })
        .unwrap();
        let before = red_at(&s, 16, 16);
        s.execute("filter.render.hrVolumetricLight", json!({"centerX": 0.25, "centerY": 0.25})).unwrap();
        assert!((red_at(&s, 16, 16) - before).abs() < 0.01, "the command returns before the light is rendered");
        for _ in 0..500 {
            s.poll_jobs();
            if !busy() && red_at(&s, 16, 16) > before + 0.05 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(red_at(&s, 16, 16) > before + 0.05, "the background render landed");
        TEST_ON.with(|c| c.set(false));
    }

    /// Rim Light and Volumetric Light on an Adjustment Layer, or an effect added after one, rendered on the
    /// app's own thread: loading the AI model froze the window.
    #[test]
    fn a_light_effect_never_renders_in_the_command_on_an_adjustment_layer() {
        TEST_ON.with(|c| c.set(true));
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 64, "height": 64, "background": "#333333"})).unwrap();
        s.execute("layer.new.effectLayer", json!({})).unwrap();
        s.execute("filter.render.hrVolumetricLight", json!({"centerX": 0.25, "centerY": 0.25})).unwrap();
        s.execute("layer.layerStyle.bevelEmboss", json!({})).unwrap();
        let id = s.active().unwrap().active_layer.unwrap();
        let shown = |s: &Session| {
            let doc = &s.active().unwrap().doc;
            fx::stale_effect_layers(doc).is_empty() && fx::stale_live(doc).is_empty()
        };
        assert!(!shown(&s), "the command returns before the light is rendered");
        for _ in 0..500 {
            s.poll_jobs();
            if !busy() && shown(&s) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(shown(&s), "the background render of {id:?} landed");
        TEST_ON.with(|c| c.set(false));
    }
}
