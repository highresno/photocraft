//! fork(live-effects): the one background render of a document's Effects (UPSTREAM.md › Adjustment
//! Layers never freeze the app).
//!
//! Every stale Effects stack used to start a thread of its own from the same document. Stacked
//! Adjustment Layers, each made from the picture the one below it makes, were then rendered from
//! outdated pictures again and again (15 renders for one eye click on five layers), and quick
//! clicks piled up dozens of renders at once, each with its own full-size pictures in memory.
//!
//! Now a document has at most one worker. It keeps its own copy of the document, renders the
//! lowest stale stack, puts the result into that copy, and goes on upwards, so each layer renders
//! once from the picture it will really be over. A newer document state ([`start`]) replaces the
//! copy: a render it has no use for is cancelled, a finished one is found again
//! (`fx_layer_cmds::hr_effect_shown`). Results go to [`super::hr_live_async::install`] one by one.
//!
//! [`run`] is what an edit calls: it waits up to [`WAIT`] for the renders, so quick effects still
//! show in the same frame as the edit and slow ones never hold the app up.
//!
//! A stack that can't be rendered (memory ran short, a missing plug-in) shows what is below it
//! instead, frees the effect caches and is tried again a few times ([`RETRY`]).

use std::collections::HashSet;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use photocraft_doc::{DocId, Document, Layer, LayerId, SmartContentsId};
use web_time::Instant;

use super::hr_live_async as live;
use crate::fx_layer_cmds as fx;
use crate::jobs::JobCtx;

/// The longest an edit waits for its Effects.
const WAIT: Duration = Duration::from_millis(100);
/// Waited before a slow render starts: a newer change within it replaces the render before any
/// work is done (typing a value, a key held down, a slider stepped by the wheel).
const SETTLE: Duration = Duration::from_millis(120);
/// When a stack that couldn't be rendered is tried again. After the last, only when something it
/// is made from changes.
const RETRY: [Duration; 3] = [Duration::from_millis(500), Duration::from_secs(3), Duration::from_secs(10)];
/// A job of a document no longer open is cancelled after this (one being opened isn't listed yet).
const ORPHAN: Duration = Duration::from_secs(3);

/// A finished render: the layer, what it was made from, and its pixels.
pub(crate) struct Done {
    pub layer: LayerId,
    pub stamp: [u8; 32],
    pub result: live::Rendered,
}

/// What a worker sends back.
pub(crate) enum Out {
    /// Rough pictures for the time until the renders land.
    Preview(super::hr_live_preview::Preview),
    Done(Done),
}

struct Task {
    doc: Arc<Document>,
    skip: Vec<LayerId>,
    settle: bool,
    preview: bool,
}

#[derive(Default)]
struct Shared {
    next: Option<Task>,
    /// What renders now, and from what.
    current: Option<(LayerId, [u8; 32], JobCtx)>,
    /// The state it brings up to date, and the layers it leaves alone.
    on: Option<(Arc<Document>, Vec<LayerId>)>,
    stop: bool,
    ended: bool,
}

struct Job {
    doc: DocId,
    shared: Arc<Mutex<Shared>>,
    rx: Receiver<Out>,
    started: Instant,
}

static JOBS: Mutex<Vec<Job>> = Mutex::new(Vec::new());

struct Failed {
    contents: SmartContentsId,
    stamp: [u8; 32],
    tries: usize,
    /// When it is tried again; `None` when it is waiting for that try, or for a change.
    due: Option<Instant>,
    open: bool,
}

static FAILED: Mutex<Vec<Failed>> = Mutex::new(Vec::new());
const FAILURES_KEPT: usize = 64;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn contents(l: &Layer) -> Option<SmartContentsId> {
    match &l.content {
        photocraft_doc::LayerContent::Smart(sm) if fx::is_effect(sm) => Some(sm.contents_id),
        _ => l.effects.live.as_deref().map(|sm| sm.contents_id),
    }
}

/// Whether layer `l`'s Effects could not be rendered from what they are made from now, and aren't
/// due for another try.
pub(crate) fn blocked(doc: &Document, l: &Layer) -> bool {
    let Some(c) = contents(l) else { return false };
    if !lock(&FAILED).iter().any(|f| f.contents == c && !f.open) {
        return false;
    }
    let st = live::stamp(doc, l);
    lock(&FAILED).iter().any(|f| f.contents == c && f.stamp == st && !f.open)
}

/// Returns whether it is the first failure for these inputs.
fn failed(c: SmartContentsId, stamp: [u8; 32]) -> bool {
    let mut list = lock(&FAILED);
    let tries = list.iter().find(|f| f.contents == c && f.stamp == stamp).map_or(0, |f| f.tries);
    list.retain(|f| f.contents != c);
    list.push(Failed { contents: c, stamp, tries: tries + 1, due: RETRY.get(tries).map(|d| Instant::now() + *d), open: false });
    let over = list.len().saturating_sub(FAILURES_KEPT);
    list.drain(..over);
    tries == 0
}

fn succeeded(c: SmartContentsId) {
    lock(&FAILED).retain(|f| f.contents != c);
}

/// Opens the failed stacks whose time has come for another try; `true` when there were any.
pub(crate) fn retries_due() -> bool {
    let now = Instant::now();
    let mut any = false;
    for f in lock(&FAILED).iter_mut().filter(|f| f.due.is_some_and(|d| d <= now)) {
        (f.due, f.open) = (None, true);
        any = true;
    }
    any
}

/// Whether a render runs, or a failed one waits for its next try.
pub(crate) fn busy() -> bool {
    !lock(&JOBS).is_empty() || lock(&FAILED).iter().any(|f| f.due.is_some())
}

/// The stale stacks of `doc` that should render now, lowest first.
pub(crate) fn stale(doc: &Document) -> Vec<LayerId> {
    // The live lists of other layers first: an Adjustment Layer above sees what they show.
    let mut ids = fx::stale_live(doc);
    ids.extend(fx::stale_effect_layers(doc));
    ids.retain(|id| doc.layer(*id).is_some_and(|l| !blocked(doc, l)));
    ids
}

/// Render what an edit left `wanted` in the background, waiting for quick renders.
pub(crate) fn run(doc: &mut Document, wanted: fx::Wanted) {
    if !wanted.any {
        return;
    }
    start(doc, wanted.drafts, wanted.slow, true);
    if wanted.slow {
        return;
    }
    let Some(job) = take(doc.id) else { return };
    let deadline = Instant::now() + WAIT;
    loop {
        match job.rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(out) => {
                put(doc, out);
            }
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {
                // Not a quick one: the next edit doesn't wait for it.
                let current = lock(&job.shared).current.as_ref().map(|c| c.0);
                if let Some(c) = current.and_then(|id| doc.layer(id)).and_then(contents) {
                    live::timed(c, live::SLOW);
                }
                lock(&JOBS).push(job);
                return;
            }
        }
    }
}

fn take(doc: DocId) -> Option<Job> {
    let mut jobs = lock(&JOBS);
    // The newest: an ended one may still hold results for the next poll.
    let i = jobs.iter().rposition(|j| j.doc == doc)?;
    Some(jobs.remove(i))
}

/// Drops the worker of `doc` with everything it has sent.
#[cfg(test)]
pub(crate) fn lose(doc: DocId) {
    if let Some(job) = take(doc) {
        lock(&job.shared).stop = true;
    }
}

/// Whether a worker of document `doc` runs, or has results not taken yet.
pub(crate) fn running(doc: DocId) -> bool {
    lock(&JOBS).iter().any(|j| j.doc == doc)
}

/// Put what a worker sent into `doc`, when it is for what `doc` is now. Returns whether the
/// document changed.
pub(crate) fn put(doc: &mut Document, out: Out) -> bool {
    match out {
        Out::Preview(p) => p.put(doc),
        Out::Done(d) => apply(doc, d),
    }
}

/// Put `done` into `doc`, when it was made from what the layer is made from now. Returns whether
/// the document changed.
pub(crate) fn apply(doc: &mut Document, done: Done) -> bool {
    let Some(l) = doc.layer(done.layer) else { return false };
    if live::stamp(doc, l) != done.stamp {
        return false;
    }
    match done.result {
        Ok(px) => {
            fx::set_render(doc, done.layer, px);
            fx::hr_shown::note(doc, done.layer);
            fx::hr_effect_shown::note(doc, done.layer);
        }
        Err(_) => fx::set_render(doc, done.layer, None),
    }
    true
}

/// Whether two states of a document need the same renders.
fn same_state(a: &Document, b: &Document) -> bool {
    let wanted = |d: &Document| stale(d).into_iter().filter_map(|id| Some((id, live::stamp(d, d.layer(id)?)))).collect::<Vec<_>>();
    crate::layer_multi_cmds::same_pixels(a, b) && wanted(a) == wanted(b)
}

/// Give the document's worker `doc` to bring up to date (all but `skip`), starting it when it
/// isn't running. `settle`: wait a moment first for a newer state. `preview`: show a rough picture
/// until the renders land.
pub(crate) fn start(doc: &Document, skip: Vec<LayerId>, settle: bool, preview: bool) {
    let mut jobs = lock(&JOBS);
    if let Some(job) = jobs.iter().rfind(|j| j.doc == doc.id) {
        let mut shared = lock(&job.shared);
        if !shared.ended {
            // Already on exactly this: the edit started it, and the poll after it asks again.
            if shared.next.is_none() && shared.on.as_ref().is_some_and(|(d, s)| *s == skip && same_state(d, doc)) {
                return;
            }
            // A render the new state has no use for ends now.
            let mut useless = false;
            if let Some((id, st, ctx)) = &shared.current
                && !doc.layer(*id).is_some_and(|l| l.visible && live::stamp(doc, l) == *st)
            {
                ctx.cancel();
                useless = true;
            }
            // A state not looked at yet keeps its wish for a preview.
            let preview = preview || shared.next.as_ref().is_some_and(|t| t.preview);
            shared.next = Some(Task { doc: Arc::new(doc.clone()), skip, settle: settle && useless, preview });
            return;
        }
    }
    let shared = Arc::new(Mutex::new(Shared { next: Some(Task { doc: Arc::new(doc.clone()), skip, settle, preview }), ..Shared::default() }));
    let (tx, rx) = std::sync::mpsc::channel();
    let gate = crate::jobs::render_authorization();
    let theirs = shared.clone();
    let work = move || {
        let _gate = crate::jobs::render_authorization_scope(gate);
        work(&theirs, &tx);
        lock(&theirs).ended = true;
    };
    if std::thread::Builder::new().name("photo-live-effects".into()).spawn(work).is_ok() {
        // An ended worker's last results stay readable next to the new one's.
        jobs.push(Job { doc: doc.id, shared, rx, started: Instant::now() });
    }
}

/// The worker: the newest state it was given, lowest stale stack first, until nothing is stale.
fn work(shared: &Mutex<Shared>, tx: &Sender<Out>) {
    let mut doc: Option<(Document, Vec<LayerId>)> = None;
    // Each stack once per state: one that stays stale after its render must not run forever.
    let mut tried: HashSet<(LayerId, [u8; 32])> = HashSet::new();
    loop {
        // Taken in a statement of its own: the lock must be free again inside ([`settled`]).
        let next = {
            let mut s = lock(shared);
            let next = s.next.take();
            if let Some(t) = &next {
                s.on = Some((t.doc.clone(), t.skip.clone()));
            }
            next
        };
        if let Some(t) = next {
            if t.settle && !settled(shared) {
                continue;
            }
            if t.preview {
                let newer = || lock(shared).next.is_some();
                // Never in the way of the real renders.
                let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| super::hr_live_preview::make(&t.doc, &t.skip, &newer)));
                if let Ok(Some(p)) = made
                    && tx.send(Out::Preview(p)).is_err()
                {
                    return;
                }
            }
            doc = Some((Arc::unwrap_or_clone(t.doc), t.skip));
            tried.clear();
        }
        let Some((d, skip)) = doc.as_mut() else { return };
        let found = stale(d).into_iter().filter(|id| !skip.contains(id)).find_map(|id| {
            let st = live::stamp(d, d.layer(id)?);
            (!tried.contains(&(id, st))).then_some((id, st))
        });
        let ctx = JobCtx::new();
        {
            let mut s = lock(shared);
            if s.stop {
                s.ended = true;
                return;
            }
            if s.next.is_some() {
                continue;
            }
            let Some((id, st)) = found else {
                // Ended under the lock, so a newer state goes to a new worker.
                s.ended = true;
                return;
            };
            s.current = Some((id, st, ctx.clone()));
        }
        let Some((id, st)) = found else { return };
        tried.insert((id, st));
        let again = d.layer(id).and_then(|l| fx::hr_effect_shown::remembered(d, l));
        let result = match again {
            Some(px) => Ok(Some(px)),
            None => std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| live::render_layer(d, id, &ctx)))
                .unwrap_or_else(|_| Err("an internal error (logged)".into())),
        };
        lock(shared).current = None;
        if ctx.cancelled() {
            // The state it was for is gone; the next one is picked up above.
            tried.remove(&(id, st));
            let mut s = lock(shared);
            if s.next.is_none() {
                s.ended = true;
                return;
            }
            continue;
        }
        let result = match result {
            Ok(None) => Err("the effects are not available".into()),
            r => r,
        };
        if let Some(c) = d.layer(id).and_then(contents) {
            match &result {
                Ok(_) => succeeded(c),
                Err(e) => {
                    if failed(c, st)
                        && let Some(l) = d.layer(id)
                    {
                        live::note_error(&l.name, e);
                    }
                    // Most often memory ran short: the next try starts with what the caches held.
                    crate::smart_cmds::purge_stack_cache();
                }
            }
        }
        if !apply(d, Done { layer: id, stamp: st, result: result.clone() }) || tx.send(Out::Done(Done { layer: id, stamp: st, result })).is_err() {
            return;
        }
    }
}

/// Waits [`SETTLE`]; `false` as soon as a newer state arrives (or the worker should stop).
fn settled(shared: &Mutex<Shared>) -> bool {
    let from = Instant::now();
    while from.elapsed() < SETTLE {
        std::thread::sleep(Duration::from_millis(10));
        let s = lock(shared);
        if s.next.is_some() || s.stop {
            return false;
        }
    }
    true
}

/// The finished renders of the documents `open` says are open, oldest first. Workers of documents
/// closed since are stopped.
pub(crate) fn finished(open: impl Fn(DocId) -> bool) -> Vec<(DocId, Out)> {
    let mut out = Vec::new();
    lock(&JOBS).retain(|j| {
        if !open(j.doc) {
            let orphan = j.started.elapsed() > ORPHAN;
            if orphan {
                let mut s = lock(&j.shared);
                s.stop = true;
                if let Some((_, _, ctx)) = &s.current {
                    ctx.cancel();
                }
            }
            return !orphan;
        }
        loop {
            match j.rx.try_recv() {
                Ok(d) => out.push((j.doc, d)),
                Err(TryRecvError::Empty) => return true,
                Err(TryRecvError::Disconnected) => return false,
            }
        }
    });
    out
}
