//! fork(live-effects): After Effects-style effect layers (UPSTREAM.md › Effect layers).
//!
//! An effect layer is a smart object whose source is the live composite of the layers below it:
//! its siblings, so inside a group it only reaches the group's own layers. Its smart filters are
//! the effect stack: the Filter menu adds one, and the Layers panel turns each on and off,
//! reorders it and edits its settings, as for any smart filter. Opacity, blend mode, the layer
//! mask and the smart filter mask work as on any layer.
//!
//! After every edit ([`refresh_all`], called from `Session::edit_with`) the layers below each
//! effect layer are compared with what it was last rendered from. The comparison reads
//! copy-on-write tile pointers, not pixels, so it costs next to nothing; only when something
//! below changed is the composite below rendered again and the effect stack rerun. The composite
//! below is the stack's first stage in the smart filter stage cache, so editing one effect reruns
//! only that effect and the ones above it.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

use photocraft_color::PixelFormat;
use photocraft_doc::{Affine, Document, Layer, LayerContent, LayerId, SmartContentsId, SmartObject, SmartSource};
use photocraft_geom::Rect;
use photocraft_raster::Surface;
use serde_json::{Value, json};

use crate::commands::CommandSpec;
use crate::{EngineError, Result, Session};

/// The embedded "file name" that marks a smart object as an effect layer. Its bytes are empty.
pub use photocraft_doc::hr_effect_layer::MARKER;

/// The command that makes a new effect layer.
pub const NEW: &str = "layer.new.effectLayer";

/// Whether `sm` is an effect layer's smart object.
pub fn is_effect(sm: &SmartObject) -> bool {
    photocraft_doc::hr_effect_layer::is_effect(sm)
}

/// Whether `l` is an effect layer.
pub fn is_effect_layer(l: &Layer) -> bool {
    photocraft_doc::hr_effect_layer::is_effect_layer(l)
}

/// Whether any layer of `layers` (groups included) is an effect layer.
fn any_in(layers: &[Layer]) -> bool {
    layers.iter().any(|l| is_effect_layer(l) || l.children().is_some_and(any_in))
}

/// Whether `doc` has an effect layer.
pub fn any(doc: &Document) -> bool {
    any_in(&doc.layers)
}

/// What an effect layer was last rendered from.
struct Memo {
    contents: SmartContentsId,
    canvas: Rect,
    fmt: PixelFormat,
    /// The layers below, as they were (holding them keeps their tiles, so pointer comparisons
    /// can't be fooled by a reused address).
    below: Vec<Layer>,
    key: [u8; 32],
    /// fork(live-effects): the document's Global Light: layer styles below draw with it.
    light: String,
}

/// Most recently used last. A few entries: the document itself and a filter dialog's reduced
/// preview copy have their own.
static MEMOS: Mutex<Vec<Memo>> = Mutex::new(Vec::new());
/// fork(live-effects): one entry per effect layer (and per preview copy). The layers kept share their tiles
/// with the document, so a large cap is cheap; with 8, a file with more effect layers
/// re-rendered them all after every edit.
const MEMO_ENTRIES: usize = 256;
static GENERATION: AtomicU64 = AtomicU64::new(1);

/// The layers the effect layer whose smart object has `contents` works on (hr_below: its clipping
/// group when clipped, and through Pass Through groups the layers under them).
fn below_of(doc: &Document, contents: SmartContentsId) -> Vec<Layer> {
    hr_below::below(doc, contents)
}

/// The source of an effect layer: the stage key of the composite below it and the layers to
/// composite when that stage isn't cached.
pub(crate) struct FxSource {
    pub key: [u8; 32],
    below: Vec<Layer>,
    /// A live filter stack's source: its layer's own pixels (UPSTREAM.md › Live Effects).
    raw: Option<Surface>,
    /// fork(live-effects): the layer whose masks cut `raw` before the effects run.
    owner: Option<Box<Layer>>,
    /// fork(live-effects, artboards): where the layers below are rendered: the effect layer's artboard, not the hidden
    /// canvas behind every board (UPSTREAM.md › Layers render only inside their artboard).
    area: Rect,
    /// fork(live-effects): whose picture below this is (each Adjustment Layer keeps its own, hr_below_memo).
    contents: SmartContentsId,
}

impl FxSource {
    /// The composite of the layers below, over the canvas, in the document's pixel format (a live
    /// filter stack: its layer's own pixels).
    pub(crate) fn render(&self, doc: &Document) -> Surface {
        if let Some(raw) = &self.raw {
            return match &self.owner {
                Some(l) => masked_source(doc, l, raw.clone()),
                None => raw.clone(),
            };
        }
        // fork(live-effects): only where the layers below changed (hr_below_memo).
        hr_below_memo::composite(doc, &self.below, self.area, self.contents)
    }
}

/// fork(live-effects, artboards): the area effect stack `sm` renders over: its layer's artboard (the document's canvas
/// with the artboard model off or no layer found).
fn stack_area(doc: &Document, sm: &SmartObject) -> Rect {
    stack_owner(&doc.layers, sm).map_or_else(|| doc.bounds(), |l| crate::artboard_cmds::hr_canvas::layer_rect(doc, l.id))
}

/// `Some` for an effect layer of `doc`: the key its composite below is cached under. The same
/// layers below give the same key; anything changed below gives a new one.
pub(crate) fn source(doc: &Document, sm: &SmartObject) -> Option<FxSource> {
    if sm.is_live() {
        return Some(live_source(doc, sm));
    }
    if !is_effect(sm) {
        return None;
    }
    let below = below_of(doc, sm.contents_id);
    let below = below.as_slice();
    let (canvas, fmt) = (stack_area(doc, sm), doc.pixel_format()); // fork(live-effects, artboards): its artboard
    let mut memos = MEMOS.lock().unwrap_or_else(PoisonError::into_inner);
    let light = format!("{:?}", doc.global_light);
    if let Some(i) = memos.iter().position(|m| m.contents == sm.contents_id && m.canvas == canvas && m.fmt == fmt && m.light == light) {
        let m = memos.remove(i);
        if crate::layer_multi_cmds::stack_pixels_equal(&m.below, below) {
            let key = m.key;
            memos.push(m);
            return Some(FxSource { key, below: below.to_vec(), raw: None, owner: None, area: canvas, contents: sm.contents_id });
        }
    }
    let mut h = blake3::Hasher::new();
    h.update(MARKER.as_bytes());
    h.update(&sm.contents_id.0.to_le_bytes());
    h.update(&GENERATION.fetch_add(1, Ordering::Relaxed).to_le_bytes());
    h.update(format!("{fmt:?}|{canvas:?}|{light}").as_bytes());
    let key = *h.finalize().as_bytes();
    memos.push(Memo { contents: sm.contents_id, canvas, fmt, below: below.to_vec(), key, light });
    while memos.len() > MEMO_ENTRIES {
        memos.remove(0);
    }
    Some(FxSource { key, below: below.to_vec(), raw: None, owner: None, area: canvas, contents: sm.contents_id })
}

/// fork(live-effects): what an Adjustment Layer's render is made from: the picture below it (its
/// stage key, which changes when anything below changes) and its own list and masks. `None` for
/// any other layer.
pub(crate) fn effect_stamp(doc: &Document, l: &Layer) -> Option<[u8; 32]> {
    let LayerContent::Smart(sm) = &l.content else { return None };
    if !is_effect(sm) {
        return None;
    }
    let src = source(doc, sm)?;
    let mut h = blake3::Hasher::new();
    h.update(&src.key);
    h.update(&l.id.0.to_le_bytes());
    h.update(serde_json::to_string(&sm.smart_filters).unwrap_or_default().as_bytes());
    h.update(&[u8::from(sm.filters_enabled)]);
    if let Some(m) = &sm.filter_mask {
        h.update(&mask_fingerprint(m));
    }
    for (id, m) in &l.effects.stage_masks {
        h.update(&id.to_le_bytes());
        h.update(&mask_fingerprint(m));
    }
    Some(*h.finalize().as_bytes())
}

/// fork(live-effects): the stamp of the render each Adjustment Layer shows, by its contents.
static SHOWN: Mutex<Vec<(SmartContentsId, [u8; 32])>> = Mutex::new(Vec::new());

/// fork(live-effects): Adjustment Layer `id` of `doc` shows a render of its current inputs now.
pub(crate) fn note_effect_shown(doc: &Document, id: LayerId) {
    let Some(l) = doc.layer(id) else { return };
    let (LayerContent::Smart(sm), Some(st)) = (&l.content, effect_stamp(doc, l)) else { return };
    let mut shown = SHOWN.lock().unwrap_or_else(PoisonError::into_inner);
    shown.retain(|(c, _)| *c != sm.contents_id);
    shown.push((sm.contents_id, st));
    let over = shown.len().saturating_sub(MEMO_ENTRIES);
    shown.drain(..over);
}

/// fork(live-effects): whether Adjustment Layer `l` shows a render of exactly its current inputs.
fn shows_current_effect(doc: &Document, l: &Layer) -> bool {
    let (LayerContent::Smart(sm), Some(st)) = (&l.content, effect_stamp(doc, l)) else { return true };
    SHOWN.lock().unwrap_or_else(PoisonError::into_inner).iter().any(|(c, s)| *c == sm.contents_id && *s == st)
}

/// fork(live-effects): whether Adjustment Layer `l` draws per tile (hr_pointwise): nothing to render.
pub(crate) fn draws_per_tile(doc: &Document, l: &Layer) -> bool {
    hr_pointwise::resolve(l, doc.mode).is_some()
}

/// fork(live-effects): the visible Adjustment Layers of `doc` that show an older render than their
/// inputs call for (what [`refresh_all`] would render), without rendering them.
pub(crate) fn stale_effect_layers(doc: &Document) -> Vec<LayerId> {
    doc.walk().into_iter().filter(|(_, _, l)| l.visible && is_effect_layer(l) && !draws_per_tile(doc, l) && !shows_current_effect(doc, l)).map(|(_, _, l)| l.id).collect()
}

/// Re-render every visible effect layer of `doc` whose layers below changed, bottom to top (an
/// effect layer above another sees its new pixels). A duplicated effect layer gets contents of
/// its own first, so each one follows its own layers below. Never fails the edit it follows: an
/// effect that can't render keeps the layer's previous pixels.
pub(crate) fn refresh_all(doc: &mut Document) {
    hr_pointwise::register(); // fork(live-effects)
    // Live filters first: an effect layer above sees what they show.
    refresh_live(doc);
    if !any(doc) {
        return;
    }
    // Ids in compositing order: a group's children before the layers above the group.
    fn collect(layers: &[Layer], out: &mut Vec<(LayerId, SmartContentsId, bool)>) {
        for l in layers {
            if let Some(ch) = l.children() {
                collect(ch, out);
            }
            if let LayerContent::Smart(sm) = &l.content
                && is_effect(sm)
            {
                out.push((l.id, sm.contents_id, l.visible));
            }
        }
    }
    let mut found = Vec::new();
    collect(&doc.layers, &mut found);
    let mut seen = std::collections::HashSet::new();
    let mut deferred = Vec::new();
    for (id, contents, visible) in found {
        let mut fresh = false;
        if !seen.insert(contents) {
            // A duplicate: give it contents of its own.
            if let Some(LayerContent::Smart(sm)) = doc.layer_mut(id).map(|l| &mut l.content) {
                sm.contents_id = SmartContentsId::fresh();
                seen.insert(sm.contents_id);
                fresh = true;
            }
        }
        // An effect layer has no placement of its own: a move or transform is undone.
        if let Some(LayerContent::Smart(sm)) = doc.layer_mut(id).map(|l| &mut l.content)
            && (sm.transform != Affine::IDENTITY || sm.perspective.is_some() || sm.warp.is_some())
        {
            sm.transform = Affine::IDENTITY;
            sm.perspective = None;
            sm.warp = None;
            fresh = true;
        }
        if !visible {
            continue;
        }
        let fmt = doc.pixel_format();
        let Some(l) = doc.layer(id) else { continue };
        // fork(live-effects): plain colour adjustments draw per tile in the compositor: no render, and no
        // render kept in memory (hr_pointwise).
        if draws_per_tile(doc, l) {
            if let Some(LayerContent::Smart(sm)) = doc.layer_mut(id).map(|l| &mut l.content)
                && sm.cache.as_ref().is_none_or(|c| c.tile_count() > 0)
            {
                sm.cache = Some(Surface::new(fmt));
            }
            continue;
        }
        let LayerContent::Smart(sm) = &l.content else { continue };
        let (contents, empty) = (sm.contents_id, sm.cache.as_ref().is_none_or(|c| c.tile_count() == 0));
        if !(fresh || empty || !shows_current_effect(doc, l)) {
            continue;
        }
        // fork(live-effects): a slow list keeps its last render while a worker makes the new one, with a
        // rough one at once while dragging (UPSTREAM.md › Adjustment Layers render in the background).
        // A light effect that reads the whole picture never renders here, not even the first time.
        let first = crate::cmd::hr_live_async::defer_first(sm);
        if ((!empty && !fresh) || first) && crate::cmd::hr_live_async::defer(sm) {
            if let Some(px) = crate::cmd::hr_live_draft::render(doc, id) {
                if let Some(LayerContent::Smart(sm)) = doc.layer_mut(id).map(|l| &mut l.content) {
                    sm.cache = Some(px);
                }
                continue;
            }
            deferred.push(id);
            continue;
        }
        let started = web_time::Instant::now();
        if matches!(crate::smart_cmds::refresh(doc, id), Ok(true)) {
            note_effect_shown(doc, id);
        }
        crate::cmd::hr_live_async::timed(contents, started.elapsed());
    }
    if !deferred.is_empty() {
        crate::cmd::hr_live_async::schedule(doc, &deferred);
    }
}

/// fork(live-effects): during a brush stroke, the Adjustment Layers over the painted pixels show
/// the stroke too: each one whose picture below changed renders again (a slow one shows its rough
/// version, hr_live_draft), bottom to top. Returns the pixels that changed (UPSTREAM.md ›
/// Strokes show under Adjustment Layers while painting).
pub(crate) fn refresh_effect_layers_while_painting(doc: &mut Document) -> Rect {
    let mut out = Rect::EMPTY;
    for id in stale_effect_layers(doc) {
        let Some(LayerContent::Smart(sm)) = doc.layer(id).map(|l| &l.content) else { continue };
        let (contents, before) = (sm.contents_id, sm.cache.clone());
        if crate::cmd::hr_live_async::defer(sm) {
            let Some(px) = crate::cmd::hr_live_draft::render(doc, id) else { continue };
            if let Some(LayerContent::Smart(sm)) = doc.layer_mut(id).map(|l| &mut l.content) {
                sm.cache = Some(px);
            }
        } else {
            let started = web_time::Instant::now();
            if !matches!(crate::smart_cmds::refresh(doc, id), Ok(true)) {
                continue;
            }
            crate::cmd::hr_live_async::timed(contents, started.elapsed());
            note_effect_shown(doc, id);
        }
        let Some(LayerContent::Smart(sm)) = doc.layer(id).map(|l| &l.content) else { continue };
        let changed = match (&before, &sm.cache) {
            (Some(a), Some(b)) => changed_tiles(a, b),
            _ => doc.bounds(),
        };
        if !changed.is_empty() {
            out = if out.is_empty() { changed } else { out.union(&changed) };
        }
    }
    out.intersect(&doc.bounds())
}

/// fork(live-effects): the bounds of the tiles that differ between two renders (copy-on-write
/// pointers, no pixel reads); everything when their formats differ.
fn changed_tiles(a: &Surface, b: &Surface) -> Rect {
    if a.format() != b.format() || a.default_bytes() != b.default_bytes() {
        return a.content_bounds().union(&b.content_bounds());
    }
    let mut out = Rect::EMPTY;
    let mut add = |r: Rect| out = if out.is_empty() { r } else { out.union(&r) };
    for (c, t) in a.tiles() {
        if !b.tile(*c).is_some_and(|u| std::sync::Arc::ptr_eq(t, u)) {
            add(c.rect());
        }
    }
    for (c, _) in b.tiles() {
        if a.tile(*c).is_none() {
            add(c.rect());
        }
    }
    out
}

/// A new effect layer: no effects yet, so it shows exactly the layers below.
pub(crate) fn effect_layer(doc: &Document, name: &str) -> Layer {
    let source = SmartSource::Embedded { file_name: MARKER.into(), bytes: std::sync::Arc::new(Vec::new()) };
    let mut sm = SmartObject::new(source, Affine::IDENTITY, None);
    sm.cache = Some(Surface::new(doc.pixel_format()));
    let mut layer = Layer::new(name, LayerContent::Smart(sm));
    // It shows the layers below where they are: nothing to move.
    layer.locks.position = true;
    layer
}

fn new_effect_layer(s: &mut Session, p: &Value) -> Result<Value> {
    let name = match p.get("name") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_str().ok_or_else(|| EngineError::BadParams { cmd: NEW.into(), msg: "`name` must be a string".into() })?.trim().to_string()),
    };
    if name.as_ref().is_some_and(|n| n.chars().count() > 255) {
        return Err(EngineError::BadParams { cmd: NEW.into(), msg: "`name` is longer than 255 characters".into() });
    }
    // Made like an adjustment layer: the next free name, placed where New Adjustment Layer puts one.
    // fork(live-effects): no white mask by default, only one from the selection or a path; every effect has its
    // own mask already (UPSTREAM.md › Adjustments are live effects).
    let id = s.edit("New Adjustment Layer", |doc, active| {
        let name = name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| doc.next_layer_name("Adjustment Layer"));
        let mut layer = effect_layer(doc, &name);
        crate::commands::mask_new_layer(doc, &mut layer, p, NEW, false)?;
        let id = crate::layer_place::insert_new(doc, *active, layer, crate::layer_place::Place::Auto);
        crate::smart_cmds::refresh(doc, id)?;
        *active = Some(id);
        Ok(id)
    })?;
    Ok(json!({"layer": id.0}))
}

fn enabled(s: &Session) -> std::result::Result<(), String> {
    s.active().map(|_| ()).ok_or_else(|| "no document open".into())
}

/// Register the effect layer command.
pub fn specs() -> Vec<CommandSpec> {
    vec![
        // fork(live-effects): free order (UPSTREAM.md › Live Effects).
        CommandSpec {
            id: STACK_STYLE,
            label: "Move Effect Into Live Stack",
            menu: &[],
            shortcut: None,
            params: r#"{"layer":id?,"index":u32? (default: every effect)} (moves layer effects into the layer's live effect stack, on top, where they run in list order with its filters)"#,
            enabled: has_live_stack,
            run: stack_style_cmd,
            journal: true,
        },
        CommandSpec {
            id: DUPLICATE,
            label: "Duplicate Live Effect",
            menu: &[],
            shortcut: None,
            params: r#"{"layer":id?,"index":u32} (a copy of a live effect or filter, right above it)"#,
            enabled: has_live_stack,
            run: duplicate_cmd,
            journal: true,
        },
        // fork(live-effects): drag effects between layers (UPSTREAM.md › Live Effects).
        CommandSpec {
            id: hr_transfer::TRANSFER,
            label: "Move or Copy Effects",
            menu: &[],
            shortcut: None,
            params: r#"{"from":id,"to":id,"filter":u32? (default: the whole Effects list, with the Effects mask),"at":u32? (stack index on the target, 0 = bottom; default: on top),"copy":bool=false} (moves or copies effects to another layer that takes effects, each with its own mask, in one undo step)"#,
            enabled: crate::presets::has_doc,
            run: hr_transfer::transfer_cmd,
            journal: true,
        },
        CommandSpec {
            id: STAGE_MASK,
            label: "Edit Effect's Layer Mask",
            menu: &[],
            shortcut: None,
            params: r#"{"layer":id?,"stage":u64 (the effect's id, "__hrId"),"action":"enable"|"disable"|"toggle"|"delete"|"clear" (white again)|"invert"|"fromSelection"|"toSelection"|"options","density":0..100? (options),"feather":0..1000 px? (options),"expand":-100..100 px? (options),"operation":"new|add|subtract|intersect"="new" (toSelection)} (one effect's own mask, as a layer mask's menu does it)"#,
            enabled: has_live_stack,
            run: stage_mask_cmd,
            journal: true,
        },
        CommandSpec {
            id: SET_STYLE,
            label: "Edit Live Effect",
            menu: &[],
            shortcut: None,
            params: r#"{"layer":id?,"index":u32,"effect":{"kind":str,"params":{},"fx":{}?}} (sets the effect of a live effect stage, as one entry of layer.layerStyle.replace)"#,
            enabled: has_live_stack,
            run: set_style_cmd,
            journal: true,
        },
        CommandSpec {
            id: NEW,
            label: "Adjustment Layer",
            menu: &["Layer", "New Adjustment Layer"],
            shortcut: None,
            params: r#"{"name":str?} (a layer whose contents are the live composite of the layers below it, in its group when it is in one; the Filter menu adds effects to it as smart filters, which re-run whenever a layer below changes)"#,
            enabled,
            run: new_effect_layer,
            journal: true,
        },
    ]
}

// fork(live-effects): the rest of the Effects engine, one file per concern (UPSTREAM.md › Live Effects).
mod hr_live; // live filters on pixel, type, shape, group and fill layers
mod hr_below; // fork(live-effects): clipped and pass-through Adjustment Layers
mod hr_below_memo; // the picture under an Adjustment Layer, redrawn where it changed
mod hr_free_order; // layer effects as stages between filters
mod hr_stage_ids; // stage ids and per-effect masks
pub use hr_free_order::*;
pub use hr_live::*;
pub use hr_stage_ids::*;


mod hr_transfer; // fork(live-effects): drag effects between layers
pub mod hr_look_group; // fork(live-effects): Looks, named groups of effects (UPSTREAM.md › Looks)
pub(crate) mod hr_shown; // fork(live-effects): which render Effects show (UPSTREAM.md › Effects that stopped showing)
pub(crate) mod hr_fill_split; // fork(live-effects): Fill hides the layer, not its Effects
pub(crate) mod hr_pointwise; // fork(live-effects): Adjustment Layers of colour adjustments draw per tile (UPSTREAM.md › Fast Adjustment Layers for colour adjustments)
pub mod hr_adjust_layers; // fork(live-effects): Photoshop adjustment layers open as Adjustment Layers (UPSTREAM.md › Adjustments are live effects)
pub(crate) mod hr_psd_split; // fork(live-effects): Effects in an order Photoshop doesn't have
pub(crate) mod hr_psd_bake; // fork(live-effects): other Adjustment Layers go to a PSD as pixels
#[cfg(test)]
mod hr_audit_tests;
#[cfg(test)]
mod hr_live_audit_tests;
#[cfg(test)]
mod hr_group_fx_tests;
#[cfg(test)]
mod hr_stage_mask_tests;
#[cfg(test)]
mod hr_canvas_edges_tests;
#[cfg(test)]
mod hr_everywhere_tests; // fork(live-effects): every effect on every kind of layer
#[cfg(test)]
mod hr_perf_tests; // fork(live-effects): timing runs for long Effects lists
#[cfg(test)]
mod hr_effect_layer_tests; // fork(live-effects): Adjustment Layers replace, clip and draw per tile

/// fork(live-effects): forget the remembered pictures under Adjustment Layers (Edit › Purge).
pub(crate) fn purge_below() {
    hr_below_memo::purge();
}
