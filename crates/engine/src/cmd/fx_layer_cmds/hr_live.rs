//! fork(live-effects): Live filters (UPSTREAM.md › Live Effects)
//!
//! A pixel, type, shape or smart object layer can carry live filters: `Effects::live`, a stand-in
//! smart object whose smart filters run on the layer's own pixels (`Layer::source_surface`). Its
//! cache is what the layer shows (`Layer::surface`), so the compositor needs no change. The smart
//! filter commands, dialogs and Layers panel rows work on it as on a smart object's filters
//! (`smart_cmds::filters::smart`). After every edit [`refresh_live`] compares each layer's pixels
//! with what its filters last ran on (tile pointers, no pixel reads) and reruns the stack when they
//! changed; the stage cache keeps a settings change to the edited filter and the ones above it.

#[allow(unused_imports)]
use super::{Document, EngineError, FxSource, GENERATION, Layer, LayerContent, LayerId, Mutex, Ordering, PixelFormat, PoisonError, Rect, Result, STAGE_CHANNELS, SmartContentsId, SmartObject, Surface, hr_shown, mask_fingerprint, stack_styles, stage_id, tidy_stages};

pub(super) struct LiveMemo {
    contents: SmartContentsId,
    fmt: PixelFormat,
    raw: Surface,
    /// fork(live-effects): a group's children, by [`group_fingerprint`] (`raw` is then not compared).
    group: Option<[u8; 32]>,
    /// The tiles the group fingerprint identifies by address: held weakly, so no other tile can
    /// take that address and match it while the entry lives.
    #[allow(dead_code)] // held, never read: see above
    pins: Vec<std::sync::Weak<photocraft_raster::Tile>>,
    /// fork(live-effects): the layer's masks the pixels were cut with.
    masks: [u8; 32],
    key: [u8; 32],
}

/// Fingerprint of `l`'s layer and vector masks.
pub(crate) fn masks_fingerprint(l: Option<&Layer>) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    if let Some(l) = l {
        if let Some(m) = &l.mask {
            h.update(&mask_fingerprint(m));
        }
        h.update(format!("{:?}", l.vector_mask).as_bytes());
        // fork(live-effects): Lock Transparency changes what live filters leave (rendering.rs › lock_alpha).
        h.update(&[u8::from(l.locks.transparency)]);
    }
    *h.finalize().as_bytes()
}

/// `l`'s own pixels with its masks applied: what its live effects start from.
pub(crate) fn masked_source(doc: &Document, l: &Layer, raw: Surface) -> Surface {
    match photocraft_compose::masks::layer_masks(l, doc.bounds()) {
        Some(m) => {
            let mask = photocraft_doc::LayerMask { surface: m, enabled: true, linked: true, density: 1.0, feather: 0.0, expand: 0.0 };
            photocraft_compose::filter_mask::mix(&Surface::new(raw.format()), &raw, &mask)
        }
        None => raw,
    }
}

pub(super) static LIVE_MEMOS: Mutex<Vec<LiveMemo>> = Mutex::new(Vec::new());
/// fork(live-effects): one entry per layer with live effects in every open document. An entry holds no pixels
/// of its own (the tiles are shared with the layer), so a large cap is cheap; with too few, a
/// file with more such layers re-rendered them all after every edit.
pub(super) const LIVE_MEMO_ENTRIES: usize = 1024;

// ---------------------------------------------------------------------------------------------
// Effects on groups (UPSTREAM.md › Live Effects)
//
// A group's Effects run on its children's composite, rendered isolated (the group's own masks,
// opacity and blend mode are left to the compositor and the stack). Its source is not kept on
// the layer: [`refresh_live`] compares the children's fingerprint (tile addresses, settings) with
// the one its Effects last ran on, and renders the composite only when it changed.

/// Fingerprint of everything group `l`'s children show (their pixels by tile address, settings,
/// masks, effects and live renders), with the tiles it identifies.
pub(crate) fn group_fingerprint(l: &Layer) -> ([u8; 32], Vec<std::sync::Weak<photocraft_raster::Tile>>) {
    fn surface(s: &Surface, h: &mut blake3::Hasher, pins: &mut Vec<std::sync::Weak<photocraft_raster::Tile>>) {
        h.update(format!("{:?}", s.format()).as_bytes());
        for v in s.default_pixel() {
            h.update(&v.to_bits().to_le_bytes());
        }
        let mut tiles: Vec<_> = s.tiles().collect();
        tiles.sort_by_key(|(c, _)| (c.ty, c.tx));
        for (c, t) in tiles {
            h.update(&c.tx.to_le_bytes());
            h.update(&c.ty.to_le_bytes());
            h.update(&(std::sync::Arc::as_ptr(t) as usize as u64).to_le_bytes());
            pins.push(std::sync::Arc::downgrade(t));
        }
        h.update(b";");
    }
    fn walk(l: &Layer, h: &mut blake3::Hasher, pins: &mut Vec<std::sync::Weak<photocraft_raster::Tile>>, depth: usize) {
        h.update(&l.id.0.to_le_bytes());
        h.update(&[u8::from(l.visible), u8::from(l.clipped)]);
        h.update(&l.opacity.to_bits().to_le_bytes());
        h.update(&l.fill_opacity.to_bits().to_le_bytes());
        h.update(format!("{:?}{:?}{:?}{:?}", l.blend, l.blend_if, l.advanced, l.excluded_channels).as_bytes());
        match &l.content {
            LayerContent::Group(g) if !l.live_group() && depth < 64 => {
                h.update(format!("{:?}", g.artboard).as_bytes());
                for c in &g.children {
                    walk(c, h, pins, depth + 1);
                }
            }
            LayerContent::Fill(f) => {
                h.update(format!("{f:?}").as_bytes());
                if let Some(c) = &l.fill_cache {
                    surface(&c.surface, h, pins);
                }
            }
            LayerContent::Adjustment(a) => {
                h.update(format!("{a:?}").as_bytes());
            }
            _ => {
                if let Some(px) = l.surface() {
                    surface(px, h, pins);
                }
            }
        }
        if let Some(m) = &l.mask {
            h.update(&[u8::from(m.enabled)]);
            h.update(&m.density.to_bits().to_le_bytes());
            h.update(&m.feather.to_bits().to_le_bytes());
            h.update(&m.expand.to_bits().to_le_bytes());
            surface(&m.surface, h, pins);
        }
        h.update(format!("{:?}", l.vector_mask).as_bytes());
        h.update(&[u8::from(l.effects.enabled)]);
        h.update(format!("{:?}", l.effects.items).as_bytes());
        h.update(b"|");
    }
    let mut h = blake3::Hasher::new();
    let mut pins = Vec::new();
    if let LayerContent::Group(g) = &l.content {
        for c in &g.children {
            walk(c, &mut h, &mut pins, 0);
        }
    }
    (*h.finalize().as_bytes(), pins)
}

/// The groups with Effects that hold layer `id`, innermost first.
pub fn live_group_ancestors(layers: &[Layer], id: LayerId) -> Vec<LayerId> {
    fn find(layers: &[Layer], id: LayerId, path: &mut Vec<LayerId>, depth: usize) -> bool {
        if depth > 256 {
            return false;
        }
        for l in layers {
            if l.id == id {
                return true;
            }
            if let Some(ch) = l.children() {
                path.push(l.id);
                if find(ch, id, path, depth + 1) {
                    return true;
                }
                path.pop();
            }
        }
        false
    }
    let mut path = Vec::new();
    if !find(layers, id, &mut path, 0) {
        return Vec::new();
    }
    let mut out: Vec<LayerId> = Vec::new();
    for gid in path.into_iter().rev() {
        if let Some(g) = find_layer(layers, gid)
            && g.visible
            && g.effects.live.is_some()
        {
            out.push(gid);
        }
    }
    out
}

pub(super) fn find_layer(layers: &[Layer], id: LayerId) -> Option<&Layer> {
    for l in layers {
        if l.id == id {
            return Some(l);
        }
        if let Some(found) = l.children().and_then(|ch| find_layer(ch, id)) {
            return Some(found);
        }
    }
    None
}

/// Group `l`'s children composited on their own (transparent beneath), in the document's format:
/// what the group's Effects run on.
pub(crate) fn group_source(doc: &Document, l: &Layer) -> Option<Surface> {
    let children = l.children()?;
    let canvas = doc.bounds();
    let mut rect = Rect::EMPTY;
    for c in children.iter().filter(|c| c.visible) {
        let b = photocraft_compose::composite_bounds(c, canvas).unwrap_or(canvas);
        if !b.is_empty() {
            rect = if rect.is_empty() { b } else { rect.union(&b) };
        }
    }
    let fmt = doc.pixel_format();
    if rect.is_empty() {
        return Some(Surface::new(fmt));
    }
    let mut solo = Document::new(doc.name.clone(), doc.size, doc.mode, doc.depth);
    solo.icc_profile = doc.icc_profile.clone();
    solo.global_light = doc.global_light;
    solo.patterns = doc.patterns.clone();
    solo.layers = children.to_vec();
    Some(photocraft_compose::composite_to_surface(&solo, rect, fmt, None))
}

/// fork(live-effects): the fingerprint of what a group or fill layer's Effects start from (rendered, not kept
/// on the layer), with the tiles it identifies.
pub(super) fn composed_fingerprint(l: &Layer, canvas: Rect) -> Option<([u8; 32], Vec<std::sync::Weak<photocraft_raster::Tile>>)> {
    match &l.content {
        LayerContent::Group(_) => Some(group_fingerprint(l)),
        LayerContent::Fill(_) => Some((fill_fingerprint(l, canvas), Vec::new())),
        _ => None,
    }
}

/// fork(live-effects): what fill layer `l` paints, by its settings (its fill, Photoshop's cached render, the
/// canvas it spans).
pub(crate) fn fill_fingerprint(l: &Layer, canvas: Rect) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(b"fill");
    if let LayerContent::Fill(f) = &l.content {
        h.update(format!("{f:?}").as_bytes());
    }
    h.update(format!("{canvas:?}|{}", l.fill_cache.as_ref().is_some_and(|c| matches!(&l.content, LayerContent::Fill(f) if c.fill == *f))).as_bytes());
    *h.finalize().as_bytes()
}

/// fork(live-effects): fill layer `l`'s fill rendered over the canvas, alone (its masks, opacity, blend mode
/// and effects are left to the stack and the compositor): what its Effects start from.
pub(super) fn fill_source(doc: &Document, l: &Layer) -> Surface {
    let mut solo = Document::new(doc.name.clone(), doc.size, doc.mode, doc.depth);
    solo.icc_profile = doc.icc_profile.clone();
    solo.patterns = doc.patterns.clone();
    let mut only = Layer::new(l.name.clone(), l.content.clone());
    only.fill_cache = l.fill_cache.clone();
    solo.layers = vec![only];
    // fork(live-effects, artboards): over its artboard, not the hidden canvas (UPSTREAM.md › Layers render only inside their artboard).
    photocraft_compose::composite_to_surface(&solo, crate::artboard_cmds::hr_canvas::layer_rect(doc, l.id), doc.pixel_format(), None)
}

/// The layer whose live filter stack has `contents`.
pub(super) fn live_owner(layers: &[Layer], contents: SmartContentsId) -> Option<&Layer> {
    for l in layers {
        if l.effects.live.as_ref().is_some_and(|sm| sm.contents_id == contents) {
            return Some(l);
        }
        if let Some(found) = l.children().and_then(|ch| live_owner(ch, contents)) {
            return Some(found);
        }
    }
    None
}

pub(super) fn live_source(doc: &Document, sm: &SmartObject) -> FxSource {
    let fmt = doc.pixel_format();
    let owner = live_owner(&doc.layers, sm.contents_id);
    // fork(live-effects): a group's source is its children's composite, rendered only when they changed.
    let group = owner.and_then(|l| composed_fingerprint(l, crate::artboard_cmds::hr_canvas::layer_rect(doc, l.id)));
    let fresh_raw = || match owner {
        Some(l) if l.is_group() => group_source(doc, l).unwrap_or_else(|| Surface::new(fmt)),
        Some(l) if matches!(l.content, LayerContent::Fill(_)) => fill_source(doc, l),
        _ => owner.and_then(Layer::source_surface).cloned().unwrap_or_else(|| Surface::new(fmt)),
    };
    // fork(live-effects, pixel-effects): a live Lens Blur's depth is part of what the stack shows (hr_live_depth).
    let masks = crate::cmd::hr_live_depth::mix(masks_fingerprint(owner), owner.map_or([0; 32], |l| crate::cmd::hr_live_depth::stack_key(doc, l.id)));
    let shown = |raw: Surface| (Some(raw), owner.map(|l| Box::new(l.clone())));
    let mut memos = LIVE_MEMOS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(i) = memos.iter().position(|m| m.contents == sm.contents_id && m.fmt == fmt) {
        let m = memos.remove(i);
        let same = match (&group, &m.group) {
            (Some((fp, _)), Some(old)) => fp == old,
            (None, None) => owner.and_then(Layer::source_surface).is_some_and(|raw| crate::layer_multi_cmds::surfaces_same(&m.raw, raw)),
            _ => false,
        };
        if same && m.masks == masks {
            let raw = m.raw.clone();
            let key = m.key;
            memos.push(m);
            drop(memos);
            let (raw, owner) = shown(raw);
            return FxSource { key, below: Vec::new(), raw, owner, area: doc.bounds(), contents: sm.contents_id };
        }
    }
    drop(memos);
    let raw = fresh_raw();
    let mut memos = LIVE_MEMOS.lock().unwrap_or_else(PoisonError::into_inner);
    let mut h = blake3::Hasher::new();
    h.update(photocraft_doc::LIVE_SOURCE.as_bytes());
    h.update(&sm.contents_id.0.to_le_bytes());
    h.update(&GENERATION.fetch_add(1, Ordering::Relaxed).to_le_bytes());
    h.update(format!("{fmt:?}").as_bytes());
    let key = *h.finalize().as_bytes();
    let (group, pins) = group.map_or((None, Vec::new()), |(fp, pins)| (Some(fp), pins));
    memos.retain(|m| !(m.contents == sm.contents_id && m.fmt == fmt));
    memos.push(LiveMemo { contents: sm.contents_id, fmt, raw: raw.clone(), group, pins, masks, key });
    while memos.len() > LIVE_MEMO_ENTRIES {
        memos.remove(0);
    }
    drop(memos);
    let (raw, owner) = shown(raw);
    FxSource { key, below: Vec::new(), raw, owner, area: doc.bounds(), contents: sm.contents_id }
}

/// Re-render the live filters of every layer whose pixels changed (or that has no render yet).
/// A duplicated layer gets a stack of its own first. Never fails the edit it follows: a stack
/// that can't render keeps its previous pixels.
pub(crate) fn refresh_live(doc: &mut Document) {
    let wanted = refresh_live_now(doc);
    crate::cmd::hr_live_job::run(doc, wanted);
}

/// fork(live-effects): [`refresh_live`] up to the renders that run in the background: what is left for them.
pub(super) fn refresh_live_now(doc: &mut Document) -> super::Wanted {
    let mut wanted = super::Wanted::default();
    // fork(live-effects): a smart object's filters get ids and masks too (one Effects list everywhere).
    fn smart_untidy(layers: &[Layer], out: &mut Vec<LayerId>) {
        for l in layers {
            if let Some(ch) = l.children() {
                smart_untidy(ch, out);
            }
            if let LayerContent::Smart(sm) = &l.content {
                let ids: Vec<u64> = sm.smart_filters.iter().filter_map(stage_id).collect();
                let unique: std::collections::HashSet<_> = ids.iter().collect();
                // fork(live-effects): or a Look that needs keeping whole (UPSTREAM.md › Looks)
                if ids.len() != sm.smart_filters.len() || unique.len() != ids.len() || l.effects.stage_masks.len() != ids.len() || super::hr_look_group::untidy(sm) {
                    out.push(l.id);
                }
            }
        }
    }
    crate::cmd::hr_fx_centre::settle_all(doc); // fork(pixel-effects): centred effects sit on their layer
    let mut untidy = Vec::new();
    smart_untidy(&doc.layers, &mut untidy);
    for id in untidy {
        if let Some(l) = doc.layer_mut(id) {
            tidy_stages(l);
        }
    }
    fn collect(layers: &[Layer], out: &mut Vec<LayerId>) {
        for l in layers {
            if let Some(ch) = l.children() {
                collect(ch, out);
            }
            if l.effects.live.is_some() {
                out.push(l.id);
            }
        }
    }
    let mut ids = Vec::new();
    collect(&doc.layers, &mut ids);
    if ids.is_empty() {
        return wanted;
    }
    let mut seen = std::collections::HashSet::new();
    for id in ids {
        let mut fresh = false;
        let Some(l) = doc.layer_mut(id) else { continue };
        let Some(sm) = l.effects.live.as_deref_mut() else { continue };
        if !seen.insert(sm.contents_id) {
            sm.contents_id = SmartContentsId::fresh();
            seen.insert(sm.contents_id);
            fresh = true;
        }
        // An empty stack shows the layer as it is.
        if sm.smart_filters.is_empty() {
            l.effects.live = None;
            l.effects.stage_masks.clear();
            continue;
        }
        // fork(live-effects): ids and masks for stages made elsewhere (smart filter commands, old files).
        let ids_ok = {
            let ids: Vec<u64> = sm.smart_filters.iter().filter_map(stage_id).collect();
            let unique: std::collections::HashSet<_> = ids.iter().collect();
            ids.len() == sm.smart_filters.len() && unique.len() == ids.len() && l.effects.stage_masks.len() == ids.len() && !super::hr_look_group::untidy(sm)
        };
        if !ids_ok {
            tidy_stages(l);
            fresh = true;
        }
        let Some(sm) = l.effects.live.as_deref_mut() else { continue };
        // fork(live-effects): only vector effects: nothing to render (hr_vector_fx draws them as shapes).
        if !pixel_stages(sm) {
            sm.cache = None;
            continue;
        }
        let (contents, missing) = (sm.contents_id, sm.cache.is_none());
        // fork(live-effects): up to date only when the render shown now was made from the inputs the layer has
        // now (hr_shown), not when a render of them was merely started.
        let Some(l) = doc.layer(id) else { continue };
        let stale = !hr_shown::shows_current(doc, l);
        if l.visible && (fresh || missing || stale) {
            // fork(live-effects): in the app every stack renders in the background (hr_live_job), which waits for
            // quick ones; the layer keeps its last render until then. A stack that can't render
            // says so in the status bar (UPSTREAM.md › Live Effects).
            if crate::cmd::hr_live_async::enabled() {
                // It could not be rendered from this: the job tries again by itself.
                if crate::cmd::hr_live_job::blocked(doc, l) {
                    continue;
                }
                let slow = l.effects.live.as_deref().is_some_and(crate::cmd::hr_live_async::defer);
                // fork(live-effects): while dragging, a rough render shows at once; the full one follows on
                // release (hr_live_draft).
                if slow && let Some(px) = crate::cmd::hr_live_draft::render(doc, id) {
                    super::set_render(doc, id, Some(px));
                    wanted.drafts.push(id);
                    continue;
                }
                wanted.any = true;
                wanted.slow |= slow;
                continue;
            }
            let name = l.name.clone();
            let started = web_time::Instant::now();
            if let Err(e) = refresh_live_layer(doc, id) {
                crate::cmd::hr_live_async::note_error(&name, &e);
            }
            crate::cmd::hr_live_async::timed(contents, started.elapsed());
        }
    }
    wanted
}

/// fork(live-effects): the visible layers of `doc` whose Effects show an older render than their pixels,
/// masks or filters call for (what [`refresh_live`] would render), without rendering them.
pub(crate) fn stale_live(doc: &Document) -> Vec<LayerId> {
    let mut out = Vec::new();
    for (_, _, l) in doc.walk() {
        let Some(sm) = l.effects.live.as_deref() else { continue };
        if !l.visible || sm.smart_filters.is_empty() || !pixel_stages(sm) {
            continue;
        }
        if !hr_shown::shows_current(doc, l) {
            out.push(l.id);
        }
    }
    out
}

/// fork(live-effects): whether stack `sm` holds anything that draws pixels (not only vector effects).
pub(crate) fn pixel_stages(sm: &SmartObject) -> bool {
    sm.smart_filters.iter().any(|f| !photocraft_doc::is_vector_filter(f))
}

/// Re-render layer `id`'s live filters now. `Ok(false)` when it has none.
pub(crate) fn refresh_live_layer(doc: &mut Document, id: LayerId) -> Result<bool> {
    refresh_live_layer_in(doc, id, &crate::jobs::JobCtx::new())
}

/// [`refresh_live_layer`] under a job's cancellation context.
pub(crate) fn refresh_live_layer_in(doc: &mut Document, id: LayerId, ctx: &crate::jobs::JobCtx) -> Result<bool> {
    let Some(sm) = doc.layer(id).and_then(|l| l.effects.live.as_deref()).cloned() else { return Ok(false) };
    // fork(live-effects): only vector effects: they are shapes, there is nothing to render (hr_vector_fx).
    if !pixel_stages(&sm) {
        if let Some(live) = doc.layer_mut(id).and_then(|l| l.effects.live.as_deref_mut()) {
            live.cache = None;
        }
        return Ok(true);
    }
    let Some(px) = crate::smart_cmds::render_in_ctx(doc, &sm, ctx)? else { return Ok(false) };
    if let Some(live) = doc.layer_mut(id).and_then(|l| l.effects.live.as_deref_mut()) {
        live.cache = Some(px);
    }
    hr_shown::note(doc, id); // fork(live-effects): this render is what the layer shows now
    Ok(true)
}

/// Add live filter `sf` to layer `id` (a pixel, type, shape or smart object layer) and render it.
/// A selection becomes the filter mask, as for a smart filter.
pub(crate) fn add_live_filter_in(
    doc: &mut Document,
    id: LayerId,
    sf: photocraft_doc::SmartFilter,
    selection: Option<&Surface>,
    ctx: &crate::jobs::JobCtx,
) -> Result<()> {
    ctx.check()?;
    let l = doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
    // fork(live-effects): free order: the layer's effects join the stack under the new filter, so it applies
    // to them too, in list order (UPSTREAM.md › Live Effects).
    stack_styles(l, None);
    let sm = l.effects.live.get_or_insert_with(|| Box::new(SmartObject::live()));
    if let Some(sel) = selection
        && sm.filter_mask.is_none()
    {
        sm.filter_mask = Some(photocraft_doc::LayerMask { surface: sel.clone(), enabled: true, linked: true, density: 1.0, feather: 0.0, expand: 0.0 });
    }
    sm.smart_filters.push(sf);
    tidy_stages(l);
    // Effects shown: the new filter is seen.
    l.effects.enabled = true;
    // fork(pixel-effects): a light effect that reads the whole picture renders in the background from the start
    // (hr_live_async); the layer shows without it until then.
    if l.effects.live.as_deref().is_some_and(crate::cmd::hr_live_async::defer_first) {
        return Ok(());
    }
    if !refresh_live_layer_in(doc, id, ctx)? {
        return Err(EngineError::Other("the live filter could not be rendered".into()));
    }
    Ok(())
}

// Upstream's own unit tests check filters that change pixels directly and smart filters without
// the fork's stage ids. Each of those tests calls `upstream_filters_for_test()` first, which
// switches the Live Effects routing off for its thread only (tests run one per thread).
#[cfg(test)]
thread_local! {
    static UPSTREAM_TEST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Switch Live Effects off for this test thread (see above).
#[cfg(test)]
pub(crate) fn upstream_filters_for_test() {
    UPSTREAM_TEST.with(|c| c.set(true));
}

#[cfg(test)]
pub(super) fn upstream_test() -> bool {
    UPSTREAM_TEST.with(std::cell::Cell::get)
}

#[cfg(not(test))]
pub(super) fn upstream_test() -> bool {
    false
}

// Image › Adjustments became live Effects later than the filters; upstream's many unit tests of
// them check pixel edits, so in unit tests they stay pixel edits unless a test asks for live.
#[cfg(test)]
thread_local! {
    static LIVE_ADJUST_TEST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// In a unit test: Image › Adjustments become live Effects on this thread (see above).
#[cfg(test)]
pub(crate) fn live_adjustments_for_test() {
    LIVE_ADJUST_TEST.with(|c| c.set(true));
}

/// Whether Image › Adjustments may become live Effects (always, outside unit tests).
pub(crate) fn adjustments_go_live() -> bool {
    #[cfg(test)]
    return LIVE_ADJUST_TEST.with(std::cell::Cell::get);
    #[cfg(not(test))]
    true
}

/// [`add_live_filter_in`] outside a job.
pub(crate) fn add_live_filter(doc: &mut Document, id: LayerId, sf: photocraft_doc::SmartFilter, selection: Option<&Surface>) -> Result<()> {
    add_live_filter_in(doc, id, sf, selection, &crate::jobs::JobCtx::new())
}

/// Whether a filter command with params `p` on layer `l` goes into its live Effects list: a layer
/// that takes them (not a smart object, which has its own list) and no `"destructive": true`.
/// Used by the filters outside `filters::run_filter` (RAW Develop, Lens Correction, Adaptive Wide
/// Angle, Liquify, plug-ins).
pub(crate) fn goes_live(l: &Layer, p: &serde_json::Value) -> bool {
    !matches!(l.content, LayerContent::Smart(_)) && takes_live_filters(l) && p.get("destructive").and_then(serde_json::Value::as_bool) != Some(true)
}

/// `params` ready to keep as a live filter: without the target layer or `"destructive"`, with the
/// colour channels it is limited to (if any) under [`STAGE_CHANNELS`].
pub(crate) fn live_params(params: &serde_json::Value, colors: Option<crate::color_channels::ColorChannels>) -> serde_json::Value {
    let mut params = params.clone();
    if let Some(o) = params.as_object_mut() {
        o.remove("layer");
        o.remove("destructive");
        if let Some(c) = colors {
            o.insert(STAGE_CHANNELS.into(), serde_json::json!(c.bits()));
        }
    }
    params
}

/// Whether filters on layer `l` become live filters: pixel, type, shape and fill layers, groups.
pub fn takes_live_filters(l: &Layer) -> bool {
    !upstream_test()
        && (matches!(l.content, LayerContent::Raster(_) | LayerContent::Text(_) | LayerContent::Shape(_))
            // fork(live-effects): a group (a Vector layer too) takes Effects on its children's composite.
            || matches!(&l.content, LayerContent::Group(g) if g.artboard.is_none())
            // fork(live-effects): a fill layer (a new document's Background) takes Effects on its fill.
            || matches!(l.content, LayerContent::Fill(_)))
}
