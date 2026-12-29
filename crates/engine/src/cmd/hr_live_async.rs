//! fork(live-effects): live Effects that take long to render run on a worker thread (UPSTREAM.md › Live
//! Effects › Background renders).
//!
//! After an edit, [`crate::fx_layer_cmds::refresh_all`] hands every stale Effects stack to the document's one
//! background worker ([`super::hr_live_job`]) and waits only a moment, for the quick ones. A slow
//! stack keeps showing its previous render until [`install`] (called from
//! [`crate::Session::poll_jobs`], every frame) puts the new one in, as no history step, when the
//! layer's inputs are still the ones it was rendered from. Anything else that leaves a stack
//! stale (Undo, Redo) is found by the same poll. A render that fails is reported through
//! [`take_notice`].
//!
//! Only the app switches this on ([`set_enabled`]); tests, the CLI and scripts render inline as
//! before, so every command still returns with its pixels final.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use photocraft_doc::{DocId, Document, Layer, LayerId, SmartContentsId};
use photocraft_raster::Surface;

use crate::Session;
use crate::fx_layer_cmds as fx;

/// A stack that took this long to render is not waited for from then on.
pub(super) const SLOW: Duration = Duration::from_millis(120);

static ENABLED: AtomicBool = AtomicBool::new(false);
/// The last render time of each stack, by its contents id.
static TIMES: Mutex<Option<HashMap<SmartContentsId, Duration>>> = Mutex::new(None);
static NOTICE: Mutex<Option<String>> = Mutex::new(None);
/// A worker's answer: the new render, `None` when the layer has no stack any more.
pub(crate) type Rendered = Result<Option<Surface>, String>;
/// The active document state [`install`] last looked for stale stacks in, when, and how many
/// times.
static LAST_SCAN: Mutex<Option<(State, web_time::Instant, u32)>> = Mutex::new(None);
/// Whether that state had stale stacks.
static STALE: AtomicBool = AtomicBool::new(false);
/// The document state [`replace`] last made: not a change by the user.
static OURS: Mutex<Option<State>> = Mutex::new(None);
type State = (DocId, u64, usize);

fn state_of(s: &crate::DocState) -> State {
    (s.doc.id, s.revision, std::sync::Arc::as_ptr(&s.doc) as usize)
}
/// A state that was looked at is looked at again after this, and then ever less often: whatever
/// went wrong with its renders, an old picture never stays for good.
const LOOK_AGAIN: Duration = Duration::from_secs(1);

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
    /// This thread wants its renders finished when the call returns.
    static INLINE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Background renders for this test's thread.
#[cfg(test)]
pub(crate) fn test_on(on: bool) {
    TEST_ON.with(|c| c.set(on));
}

/// The layers rendered since the last call, by document.
#[cfg(test)]
static RENDERS: Mutex<Vec<(DocId, LayerId)>> = Mutex::new(Vec::new());

#[cfg(test)]
pub(crate) fn test_renders(doc: DocId) -> Vec<LayerId> {
    let mut all = lock(&RENDERS);
    let mine = all.iter().filter(|(d, _)| *d == doc).map(|(_, l)| *l).collect();
    all.retain(|(d, _)| *d != doc);
    mine
}

/// Run `f` with background renders off for this thread: every Effects stack it refreshes is final
/// when it returns (a save, the sharp view).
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

/// Whether a render is running in the background, or a failed one waits for its next try (the app
/// keeps drawing frames until it lands).
pub fn busy() -> bool {
    super::hr_live_job::busy()
}

/// When the app should draw a frame for the background renders at the latest, so that they are
/// picked up without the pointer moving. `None` when nothing is outstanding.
pub fn next_poll() -> Option<Duration> {
    if busy() {
        return Some(Duration::from_millis(30));
    }
    STALE.load(Ordering::Relaxed).then_some(LOOK_AGAIN)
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

/// From this many pixels a render is a wait, whatever the last one took: that may have been a
/// brush dab, which renders only its own spot.
const LARGE: i64 = 6_000_000;

/// Whether stack `sm`, over `area` pixels, may take a while: it isn't known to be quick.
pub(crate) fn maybe_slow(sm: &photocraft_doc::SmartObject, area: i64) -> bool {
    area >= LARGE || heavy(sm) || lock(&TIMES).as_ref().and_then(|t| t.get(&sm.contents_id)).is_none_or(|d| *d >= SLOW)
}

/// Whether stack `sm`, over `area` pixels, takes so long that the picture below it, without its
/// Effects, is better meanwhile than the old one.
pub(crate) fn takes_long(sm: &photocraft_doc::SmartObject, area: i64) -> bool {
    const LONG: Duration = Duration::from_millis(700);
    area >= LARGE || lock(&TIMES).as_ref().and_then(|t| t.get(&sm.contents_id)).is_some_and(|d| *d >= LONG)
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
pub(super) fn stamp(doc: &Document, l: &Layer) -> [u8; 32] {
    // fork(live-effects): an Adjustment Layer's render follows the layers below it too.
    fx::effect_stamp(doc, l).unwrap_or_else(|| fx::hr_shown::stamp(doc, l))
}

/// Layer `id`'s Effects rendered from `snapshot` on the effects' own threads (fork(pixel-effects):
/// shared with the full-quality GPU renders while dragging, hr_live_gpu_drag).
pub(crate) fn render_layer(snapshot: &Document, id: LayerId, ctx: &crate::jobs::JobCtx) -> Rendered {
    #[cfg(test)]
    lock(&RENDERS).push((snapshot.id, id));
    let gate = crate::jobs::render_authorization();
    let render = || {
        let _gate = crate::jobs::render_authorization_scope(gate);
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

/// The longest [`quick`] waits.
const QUICK: Duration = Duration::from_millis(150);

/// Bring layer `id`'s Effects in `doc` up to date now if that is quick: `false`, with the layer as
/// it was, when the stack is known to be slow, turns out to be, or can't render. For work that
/// goes on step by step on the app's own thread (a brush stroke), where nothing puts a later
/// render in. Tests and the CLI render it however long it takes.
pub(crate) fn quick(doc: &mut Document, id: LayerId) -> bool {
    let Some(l) = doc.layer(id) else { return false };
    let sm = match &l.content {
        photocraft_doc::LayerContent::Smart(sm) if fx::is_effect(sm) => sm,
        _ => match l.effects.live.as_deref() {
            Some(sm) => sm,
            None => return false,
        },
    };
    if !enabled() {
        return matches!(crate::smart_cmds::refresh(doc, id), Ok(true));
    }
    let contents = sm.contents_id;
    let Some(pool) = pool().filter(|_| !defer(sm)) else { return false };
    let (tx, rx) = std::sync::mpsc::channel();
    let ctx = crate::jobs::JobCtx::new();
    let gate = crate::jobs::render_authorization();
    let (snapshot, theirs) = (doc.clone(), ctx.clone());
    pool.spawn(move || {
        let _gate = crate::jobs::render_authorization_scope(gate);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| render_layer(&snapshot, id, &theirs)));
        let _ = tx.send(r.unwrap_or_else(|_| Err("an internal error (logged)".into())));
    });
    match rx.recv_timeout(QUICK) {
        Ok(Ok(Some(px))) => {
            fx::set_render(doc, id, Some(px));
            fx::hr_shown::note(doc, id);
            fx::hr_effect_shown::note(doc, id);
            true
        }
        Ok(_) => false,
        Err(_) => {
            ctx.cancel();
            timed(contents, QUICK);
            false
        }
    }
}

/// Finish the active document's Effects now, however long it takes: for a command that turns what
/// the layers show into pixels (Flatten Image, Merge, Rasterize, Copy Merged).
pub(crate) fn finish(s: &mut Session) {
    if !enabled() {
        return;
    }
    let Some(state) = s.active() else { return };
    if s.job_on(state.doc.id).is_some() || super::hr_live_job::stale(&state.doc).is_empty() {
        return;
    }
    let mut doc = (*state.doc).clone();
    inline(|| fx::refresh_all(&mut doc));
    if let Some(state) = s.active_mut() {
        replace(state, doc);
    }
}

/// Whether command `id` turns what the layers show into pixels, or reads it as a whole.
pub(crate) fn bakes(id: &str) -> bool {
    const BAKES: [&str; 12] = [
        "layer.flatten",
        "layer.merge",
        "layer.stamp",
        "layer.rasterize",
        "layer.smartObjects.convert",
        "layer.smartObjects.rasterize",
        "type.rasterize",
        "edit.copyMerged",
        "edit.definePattern",
        "image.applyImage",
        "image.calculations",
        "image.mode.",
    ];
    BAKES.iter().any(|b| id.starts_with(b))
}

/// `doc`, which differs from `state`'s only in what its Effects show, in its place: no history step,
/// and not a change to save.
fn replace(state: &mut crate::DocState, doc: Document) {
    let clean = state.saved_revision == state.revision;
    let before = std::mem::replace(&mut state.doc, std::sync::Arc::new(doc));
    state.revision += 1;
    if clean {
        state.saved_revision = state.revision;
    }
    state.last_damage = crate::layer_multi_cmds::step_damage(&before, &state.doc);
    *lock(&OURS) = Some(state_of(state));
}

/// Put finished background renders into their documents, and start on any stack of the active
/// document left stale (by Undo, Redo or an edit made while a render ran).
pub(crate) fn install(s: &mut Session) {
    if !enabled() {
        return;
    }
    let mut done = super::hr_live_job::finished(|id| s.docs.iter().any(|d| d.doc.id == id));
    while let Some(doc_id) = done.first().map(|(d, _)| *d) {
        let (mine, rest): (Vec<_>, Vec<_>) = done.into_iter().partition(|(d, _)| *d == doc_id);
        done = rest;
        // fork(live-effects): a render that can't go in now is not lost: the next poll looks for stale stacks
        // again (before, the stack counted as rendered and its effects stayed missing).
        if s.job_on(doc_id).is_some() {
            *lock(&LAST_SCAN) = None;
            continue;
        }
        let Some(state) = s.docs.iter_mut().find(|d| d.doc.id == doc_id) else { continue };
        let mut doc = (*state.doc).clone();
        let mut changed = false;
        for (_, d) in mine {
            if super::hr_live_job::put(&mut doc, d) {
                changed = true;
            } else {
                *lock(&LAST_SCAN) = None;
            }
        }
        if changed {
            replace(state, doc);
        }
    }
    if super::hr_live_job::retries_due() {
        *lock(&LAST_SCAN) = None;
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
        let now = state_of(state);
        let times = match *last {
            Some((seen, at, times)) if seen == now => {
                if super::hr_live_job::running(state.doc.id) || at.elapsed() < LOOK_AGAIN.saturating_mul(1 << times.min(6)) {
                    return;
                }
                times + 1
            }
            _ => 0,
        };
        *last = Some((now, web_time::Instant::now(), times));
    }
    let stale = !super::hr_live_job::stale(&state.doc).is_empty();
    STALE.store(stale, Ordering::Relaxed);
    if !stale {
        return;
    }
    // Undo of an eye click: the renders of that state are still known. Lowest first, since each
    // one decides what the layers above it are made from.
    let mut doc = (*state.doc).clone();
    let mut changed = false;
    while let Some((id, px)) = super::hr_live_job::stale(&doc).into_iter().next().and_then(|id| Some((id, fx::hr_effect_shown::remembered(&doc, doc.layer(id)?)?))) {
        fx::set_render(&mut doc, id, Some(px));
        changed = true;
    }
    if !super::hr_live_job::stale(&doc).is_empty() {
        // A rough picture first only after a change by the user, not for each render that lands.
        let theirs = *lock(&OURS) != Some(state_of(state));
        super::hr_live_job::start(&doc, Vec::new(), true, theirs);
    }
    if changed && let Some(state) = s.active_mut() {
        replace(state, doc);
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
