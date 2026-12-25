//! fork(generative-fill): Generative Fill's later variants (Magnus 2026-12-09: "vis fortløpende", and Esc keeps
//! the variants already made). `image.generativeFill` makes the first variant and queues the
//! rest here; the app starts `image.generativeMore` for the queued layer ([`take_queued`]), which
//! makes them one at a time and adds each to the layer's variants as soon as it is ready. The
//! document is not locked: the user looks at, steps through or works on the result meanwhile.

use std::sync::{Mutex, PoisonError};

use photocraft_doc::{DocId, LayerId};
use serde_json::{Value, json};

use super::{MORE, cache_append, cached_count, encode_variant, generate_work, meta_of, plan};
use crate::{EngineError, Result, Session};

struct Queued {
    doc: DocId,
    layer: LayerId,
    seed: u64,
    want: u32,
    refs: Vec<LayerId>,
    /// A job for it has been started.
    started: bool,
}

static QUEUE: Mutex<Vec<Queued>> = Mutex::new(Vec::new());

fn queue_lock() -> std::sync::MutexGuard<'static, Vec<Queued>> {
    QUEUE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Queues the variants `layer` still lacks (a new run replaces the layer's old one).
pub(super) fn queue(doc: DocId, layer: LayerId, seed: u64, want: u32, refs: Vec<LayerId>) {
    let mut q = queue_lock();
    q.retain(|x| x.layer != layer);
    q.push(Queued { doc, layer, seed, want: want.clamp(1, 8), refs, started: false });
}

/// For the app, once a frame: a queued layer of document `doc` whose job hasn't started; marks it
/// started.
pub fn take_queued(doc: DocId) -> Option<u64> {
    let mut q = queue_lock();
    let e = q.iter_mut().find(|x| x.doc == doc && !x.started)?;
    e.started = true;
    Some(e.layer.0)
}

/// While a layer's later variants are being made: (made so far, asked for).
pub fn making(layer: u64) -> Option<(usize, usize)> {
    let q = queue_lock();
    let e = q.iter().find(|x| x.layer.0 == layer)?;
    Some((cached_count(e.layer), e.want as usize))
}

fn forget(layer: LayerId, seed: u64) {
    queue_lock().retain(|x| !(x.layer == layer && x.seed == seed));
}

pub(super) fn generative_more(s: &mut Session, p: &Value) -> Result<Value> {
    let id = LayerId(p.get("layer").and_then(Value::as_u64).ok_or_else(|| super::bad(MORE, "`layer` (a Generative layer id) is required"))?);
    let d = s.active().ok_or(EngineError::NoDocument)?;
    let l = d.doc.layer(id).ok_or_else(|| super::bad(MORE, format!("no layer {}", id.0)))?;
    let meta = meta_of(l).ok_or_else(|| super::bad(MORE, "that layer is not a Generative layer"))?;
    let (seed, want, refs) = {
        let q = queue_lock();
        match q.iter().find(|x| x.layer == id) {
            Some(e) => (e.seed, e.want, e.refs.clone()),
            None => (meta.seed, meta.count, Vec::new()),
        }
    };
    if seed != meta.seed {
        forget(id, seed);
        return Err(super::bad(MORE, "the layer was regenerated since"));
    }
    let done = cached_count(id);
    if done == 0 {
        forget(id, seed);
        return Err(super::bad(MORE, "the layer's first variant is no longer in memory: regenerate it"));
    }
    if done >= want as usize {
        forget(id, seed);
        return Ok(json!({"layer": id.0, "variants": done}));
    }
    // The layer's own area, prompt, quality and model, its seed, and the run's references.
    let refs: Vec<u64> = refs.iter().filter(|r| d.doc.layer(**r).is_some()).map(|r| r.0).collect();
    let plan = plan(s, &json!({"layer": id.0, "seed": seed, "references": refs}))?;
    crate::jobs::run(
        s,
        "Generative Fill: more variants",
        false,
        move |ctx| {
            let mut k = done;
            let result = loop {
                if k >= want as usize {
                    break Ok(());
                }
                if ctx.cancelled() {
                    break Err(EngineError::Cancelled);
                }
                ctx.progress(k as f32 / want as f32, &format!("Generative Fill: variant {} of {want}", k + 1));
                let made = match generate_work(&plan, ctx, 1, k as u64) {
                    Ok(m) => m,
                    Err(e) => break Err(e),
                };
                let Some(img) = made.imgs.into_iter().next() else { break Err(EngineError::Other("the model made no image".into())) };
                // The run was replaced (regenerated) meanwhile: stop quietly.
                let img = match encode_variant(&img, made.mw, made.mh) {
                    Ok(i) => i,
                    Err(e) => break Err(e),
                };
                if cache_append(id, seed, img).is_none() {
                    break Ok(());
                }
                k += 1;
            };
            // Cancelled, failed or done: the variants made so far stay; nothing more is queued.
            forget(id, seed);
            result.map(|()| k)
        },
        move |s, made| {
            super::keep_variants(s);
            Ok(json!({"layer": id.0, "variants": made}))
        },
    )
}
