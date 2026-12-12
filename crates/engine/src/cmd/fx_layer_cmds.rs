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
pub const MARKER: &str = "photocraft-effect-layer";

/// The command that makes a new effect layer.
pub const NEW: &str = "layer.new.effectLayer";

/// Whether `sm` is an effect layer's smart object.
pub fn is_effect(sm: &SmartObject) -> bool {
    matches!(&sm.source, SmartSource::Embedded { file_name, bytes } if file_name == MARKER && bytes.is_empty())
}

/// Whether `l` is an effect layer.
pub fn is_effect_layer(l: &Layer) -> bool {
    matches!(&l.content, LayerContent::Smart(sm) if is_effect(sm))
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
}

/// Most recently used last. A few entries: the document itself and a filter dialog's reduced
/// preview copy have their own.
static MEMOS: Mutex<Vec<Memo>> = Mutex::new(Vec::new());
/// fork(live-effects): one entry per effect layer (and per preview copy). The layers kept share their tiles
/// with the document, so a large cap is cheap; with 8, a file with more effect layers
/// re-rendered them all after every edit.
const MEMO_ENTRIES: usize = 256;
static GENERATION: AtomicU64 = AtomicU64::new(1);

/// The layers below the effect layer whose smart object has `contents` (its siblings under it).
fn below_of(doc: &Document, contents: SmartContentsId) -> Option<&[Layer]> {
    fn find(layers: &[Layer], contents: SmartContentsId) -> Option<&[Layer]> {
        for (i, l) in layers.iter().enumerate() {
            if let LayerContent::Smart(sm) = &l.content
                && sm.contents_id == contents
                && is_effect(sm)
            {
                return layers.get(..i);
            }
            if let Some(found) = l.children().and_then(|ch| find(ch, contents)) {
                return Some(found);
            }
        }
        None
    }
    find(&doc.layers, contents)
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
        let mut d = doc.clone();
        d.layers = self.below.clone();
        photocraft_compose::composite_to_surface(&d, self.area, doc.pixel_format(), None)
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
    let below = below_of(doc, sm.contents_id).unwrap_or(&[]);
    let (canvas, fmt) = (stack_area(doc, sm), doc.pixel_format()); // fork(live-effects, artboards): its artboard
    let mut memos = MEMOS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(i) = memos.iter().position(|m| m.contents == sm.contents_id && m.canvas == canvas && m.fmt == fmt) {
        let m = memos.remove(i);
        if crate::layer_multi_cmds::stack_pixels_equal(&m.below, below) {
            let key = m.key;
            memos.push(m);
            return Some(FxSource { key, below: below.to_vec(), raw: None, owner: None, area: canvas });
        }
    }
    let mut h = blake3::Hasher::new();
    h.update(MARKER.as_bytes());
    h.update(&sm.contents_id.0.to_le_bytes());
    h.update(&GENERATION.fetch_add(1, Ordering::Relaxed).to_le_bytes());
    h.update(format!("{fmt:?}|{canvas:?}").as_bytes());
    let key = *h.finalize().as_bytes();
    memos.push(Memo { contents: sm.contents_id, canvas, fmt, below: below.to_vec(), key });
    while memos.len() > MEMO_ENTRIES {
        memos.remove(0);
    }
    Some(FxSource { key, below: below.to_vec(), raw: None, owner: None, area: canvas })
}

/// Whether the effect layer with `contents` was last rendered from other layers than the ones
/// now below it in `doc`.
fn stale(doc: &Document, id: LayerId, contents: SmartContentsId) -> bool {
    let below = below_of(doc, contents).unwrap_or(&[]);
    let (canvas, fmt) = (crate::artboard_cmds::hr_canvas::layer_rect(doc, id), doc.pixel_format()); // fork(live-effects, artboards): its artboard
    let memos = MEMOS.lock().unwrap_or_else(PoisonError::into_inner);
    !memos.iter().any(|m| m.contents == contents && m.canvas == canvas && m.fmt == fmt && crate::layer_multi_cmds::stack_pixels_equal(&m.below, below))
}

/// Re-render every visible effect layer of `doc` whose layers below changed, bottom to top (an
/// effect layer above another sees its new pixels). A duplicated effect layer gets contents of
/// its own first, so each one follows its own layers below. Never fails the edit it follows: an
/// effect that can't render keeps the layer's previous pixels.
pub(crate) fn refresh_all(doc: &mut Document) {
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
        let contents = match doc.layer(id).map(|l| &l.content) {
            Some(LayerContent::Smart(sm)) => sm.contents_id,
            _ => contents,
        };
        if visible && (fresh || stale(doc, id, contents)) {
            let _ = crate::smart_cmds::refresh(doc, id);
        }
    }
}

/// A new effect layer: no effects yet, so it shows exactly the layers below.
fn effect_layer(doc: &Document, name: &str) -> Layer {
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
    // Made like an adjustment layer: the next free name, a mask (from the selection, else white),
    // placed where New Adjustment Layer puts one.
    let id = s.edit("New Adjustment Layer", |doc, active| {
        let name = name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| doc.next_layer_name("Adjustment Layer"));
        let mut layer = effect_layer(doc, &name);
        crate::commands::mask_new_layer(doc, &mut layer, p, NEW, true)?;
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
            label: "Edit Effect Mask",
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

// ---------------------------------------------------------------------------------------------
// Live filters (UPSTREAM.md › Live Effects)
//
// A pixel, type, shape or smart object layer can carry live filters: `Effects::live`, a stand-in
// smart object whose smart filters run on the layer's own pixels (`Layer::source_surface`). Its
// cache is what the layer shows (`Layer::surface`), so the compositor needs no change. The smart
// filter commands, dialogs and Layers panel rows work on it as on a smart object's filters
// (`smart_cmds::filters::smart`). After every edit [`refresh_live`] compares each layer's pixels
// with what its filters last ran on (tile pointers, no pixel reads) and reruns the stack when they
// changed; the stage cache keeps a settings change to the edited filter and the ones above it.

struct LiveMemo {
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

static LIVE_MEMOS: Mutex<Vec<LiveMemo>> = Mutex::new(Vec::new());
/// fork(live-effects): one entry per layer with live effects in every open document. An entry holds no pixels
/// of its own (the tiles are shared with the layer), so a large cap is cheap; with too few, a
/// file with more such layers re-rendered them all after every edit.
const LIVE_MEMO_ENTRIES: usize = 1024;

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

fn find_layer(layers: &[Layer], id: LayerId) -> Option<&Layer> {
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
fn composed_fingerprint(l: &Layer, canvas: Rect) -> Option<([u8; 32], Vec<std::sync::Weak<photocraft_raster::Tile>>)> {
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
fn fill_source(doc: &Document, l: &Layer) -> Surface {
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
fn live_owner(layers: &[Layer], contents: SmartContentsId) -> Option<&Layer> {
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

fn live_source(doc: &Document, sm: &SmartObject) -> FxSource {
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
            return FxSource { key, below: Vec::new(), raw, owner, area: doc.bounds() };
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
    FxSource { key, below: Vec::new(), raw, owner, area: doc.bounds() }
}

/// Re-render the live filters of every layer whose pixels changed (or that has no render yet).
/// A duplicated layer gets a stack of its own first. Never fails the edit it follows: a stack
/// that can't render keeps its previous pixels.
pub(crate) fn refresh_live(doc: &mut Document) {
    // fork(live-effects): a smart object's filters get ids and masks too (one Effects list everywhere).
    fn smart_untidy(layers: &[Layer], out: &mut Vec<LayerId>) {
        for l in layers {
            if let Some(ch) = l.children() {
                smart_untidy(ch, out);
            }
            if let LayerContent::Smart(sm) = &l.content {
                let ids: Vec<u64> = sm.smart_filters.iter().filter_map(stage_id).collect();
                let unique: std::collections::HashSet<_> = ids.iter().collect();
                if ids.len() != sm.smart_filters.len() || unique.len() != ids.len() || l.effects.stage_masks.len() != ids.len() {
                    out.push(l.id);
                }
            }
        }
    }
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
        return;
    }
    let mut seen = std::collections::HashSet::new();
    let mut deferred = Vec::new(); // fork(live-effects): slow stacks render in the background (hr_live_async)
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
            ids.len() == sm.smart_filters.len() && unique.len() == ids.len() && l.effects.stage_masks.len() == ids.len()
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
            // fork(live-effects): a slow stack keeps its last render while a worker makes the new one; a stack
            // that can't render says so in the status bar (UPSTREAM.md › Live Effects).
            if !missing && crate::cmd::hr_live_async::defer(contents) {
                // fork(live-effects): while dragging, a rough render shows at once; the full one follows on
                // release (hr_live_draft).
                if let Some(px) = crate::cmd::hr_live_draft::render(doc, id) {
                    if let Some(live) = doc.layer_mut(id).and_then(|l| l.effects.live.as_deref_mut()) {
                        live.cache = Some(px);
                    }
                    continue;
                }
                deferred.push(id);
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
    if !deferred.is_empty() {
        crate::cmd::hr_live_async::schedule(doc, &deferred);
    }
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
fn upstream_test() -> bool {
    UPSTREAM_TEST.with(std::cell::Cell::get)
}

#[cfg(not(test))]
fn upstream_test() -> bool {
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

// ---------------------------------------------------------------------------------------------
// Free order (UPSTREAM.md › Live Effects)
//
// A layer effect (shadow, stroke, bevel...) can sit in the live stack between filters, as a stage
// with command [`STYLE_STAGE`] and params `{"fx": <Effect JSON>}`. It renders on the stack's
// result so far, like an After Effects effect: a blur above a stroke blurs the stroke too. The
// compositor draws it alone on the current pixels (`style_stage_in`). Effects still in
// `Effects::items` draw on top in Photoshop's fixed order, as before.

/// The command id of a layer effect stage in a live stack.
pub const STYLE_STAGE: &str = photocraft_doc::STYLE_STAGE;
const STACK_STYLE: &str = "layer.liveEffects.stackStyle";
const SET_STYLE: &str = "layer.liveEffects.setStyle";
const DUPLICATE: &str = "layer.liveEffects.duplicate";
const STAGE_MASK: &str = "layer.liveEffects.stageMask";

/// The effect of a stage, if it is one.
pub fn stage_effect(f: &photocraft_doc::SmartFilter) -> Option<photocraft_doc::Effect> {
    if f.command != STYLE_STAGE {
        return None;
    }
    serde_json::from_value(f.params.get("fx")?.clone()).ok()
}

fn style_stage(fx: &photocraft_doc::Effect) -> photocraft_doc::SmartFilter {
    photocraft_doc::SmartFilter {
        command: STYLE_STAGE.into(),
        params: json!({"fx": serde_json::to_value(fx).unwrap_or(Value::Null)}),
        blend: photocraft_color::BlendMode::Normal,
        opacity: 1.0,
        visible: true,
    }
}

/// Stack position for effects moved in together: interior effects first, then the stroke, then
/// what is drawn outside (so a shadow includes the stroke), close to Photoshop's look.
fn stage_rank(fx: &photocraft_doc::Effect) -> u8 {
    use photocraft_doc::Effect;
    match fx {
        Effect::ColorOverlay { .. } => 0,
        Effect::GradientOverlay { .. } => 1,
        Effect::PatternOverlay { .. } => 2,
        Effect::Satin(_) => 3,
        Effect::InnerGlow(_) => 4,
        Effect::InnerShadow(_) => 5,
        Effect::BevelEmboss(_) => 6,
        Effect::Stroke(_) => 7,
        Effect::OuterGlow(_) => 8,
        Effect::DropShadow(_) => 9,
    }
}

/// Move layer `l`'s effects (`index`, or all) to the top of its live stack, creating the stack.
pub(crate) fn stack_styles(l: &mut Layer, index: Option<usize>) {
    let mut moved: Vec<photocraft_doc::Effect> = match index {
        Some(i) if i < l.effects.items.len() => vec![l.effects.items.remove(i)],
        Some(_) => Vec::new(),
        None => std::mem::take(&mut l.effects.items),
    };
    if moved.is_empty() {
        return;
    }
    moved.sort_by_key(stage_rank);
    // fork(live-effects): Photoshop's raw block stays: PSD export writes it back verbatim while the stack still
    // holds exactly its effects (`psd_export/document.rs` `bake_live_filters`).
    // A smart object's own filter stack holds them too: one Effects list for every layer.
    let sm = match &mut l.content {
        LayerContent::Smart(sm) => sm,
        _ => l.effects.live.get_or_insert_with(|| Box::new(SmartObject::live())),
    };
    sm.smart_filters.extend(moved.iter().map(style_stage));
    tidy_stages(l);
}

/// Render stage `f` (an effect) on `cur`: the effect drawn by the compositor around and on the
/// pixels, with the document's mode, depth, light and patterns.
pub(crate) fn style_stage_in(doc: &Document, f: &photocraft_doc::SmartFilter, cur: &Surface) -> Result<Option<Surface>> {
    let Some(fx) = stage_effect(f) else { return Ok(None) };
    if !fx.enabled() {
        return Ok(Some(cur.clone()));
    }
    let mut alone = Layer::new("live effect", LayerContent::Raster(cur.clone()));
    alone.effects.items = vec![fx];
    let area = cur.content_bounds().inflate(photocraft_compose::effects::margin(&alone).max(0));
    render_scratch(doc, vec![alone], area).map(Some)
}

/// `layers` composited alone over `area` (transparent beneath), with the document's mode, depth,
/// light and patterns, as a surface in the document's format.
pub(crate) fn render_scratch(doc: &Document, layers: Vec<Layer>, area: Rect) -> Result<Surface> {
    let fmt = doc.pixel_format();
    let mut out = Surface::new(fmt);
    if area.is_empty() {
        return Ok(out);
    }
    // fork(live-effects): the effect is drawn into dense buffers over its area: refuse a huge one up front.
    crate::allocation::check_dense(area, 16u64.saturating_add(4u64.saturating_mul(fmt.channels() as u64)), "the live effect")?;
    let mut scratch = doc.clone();
    scratch.layers = layers;
    let buf = photocraft_compose::render(&scratch, area);
    let n = fmt.channels();
    let mut data = vec![0.0f32; buf.px.len().saturating_mul(n)];
    photocraft_color::convert::with_cmyk_space(photocraft_compose::cmyk_space(doc).as_ref(), || {
        for (p, o) in buf.px.iter().zip(data.chunks_exact_mut(n)) {
            photocraft_raster::from_rgba_into(&fmt, *p, o);
        }
    });
    out.write_region(area, &data);
    out.prune();
    Ok(out)
}

fn has_live_stack(s: &Session) -> std::result::Result<(), String> {
    let d = s.active().ok_or("no document open")?;
    let l = d.active_layer.and_then(|id| d.doc.layer(id)).ok_or("no active layer")?;
    if takes_effect_stack(l) { Ok(()) } else { Err("the layer can't take live effects".into()) }
}

/// Whether `l` keeps its effects in one Effects list (its filter stack): pixel, type, shape and
/// smart object layers.
pub fn takes_effect_stack(l: &Layer) -> bool {
    takes_live_filters(l) || matches!(l.content, LayerContent::Smart(_))
}

/// Re-render `id`'s filter stack (live effects or a smart object's).
fn refresh_stack(doc: &mut Document, id: LayerId) -> Result<()> {
    crate::smart_cmds::refresh(doc, id).map(|_| ())
}

fn stack_style_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let id = crate::commands::layer_param(s, p)?;
    let index = p.get("index").and_then(Value::as_u64).map(|i| i as usize);
    {
        let l = s.active().and_then(|d| d.doc.layer(id)).ok_or(EngineError::NoLayer(id))?;
        if !takes_effect_stack(l) {
            return Err(EngineError::Other("the layer can't take live effects".into()));
        }
        match index {
            Some(i) if i >= l.effects.items.len() => return Err(EngineError::Other("no effect at this index".into())),
            None if l.effects.items.is_empty() => return Err(EngineError::Other("the layer has no effects".into())),
            _ => {}
        }
    }
    s.edit("Move Effect", |doc, _| {
        let l = doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
        stack_styles(l, index);
        refresh_stack(doc, id)?;
        Ok(())
    })?;
    let n = s.active().and_then(|d| d.doc.layer(id)).and_then(|l| l.filter_stack()).map_or(0, |sm| sm.smart_filters.len());
    Ok(json!({"layer": id.0, "index": n.saturating_sub(1)}))
}

fn set_style_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    crate::commands::check_f32_values(SET_STYLE, p)?;
    let id = crate::commands::layer_param(s, p)?;
    let index = p.get("index").and_then(Value::as_u64).map(|i| i as usize).ok_or_else(|| EngineError::Other("pass `index`".into()))?;
    let entry = p.get("effect").ok_or_else(|| EngineError::Other("pass `effect`".into()))?;
    let (fx, pat) = crate::layer_style::build_entry(s, entry, SET_STYLE)?;
    {
        let sm = s
            .active()
            .and_then(|d| d.doc.layer(id))
            .and_then(|l| l.filter_stack())
            .ok_or_else(|| EngineError::Other("the layer has no live effects".into()))?;
        if sm.smart_filters.get(index).is_none_or(|f| f.command != STYLE_STAGE) {
            return Err(EngineError::Other("no live effect at this index".into()));
        }
    }
    s.edit("Edit Live Effect", |doc, _| {
        if let Some(pat) = &pat {
            crate::pattern_cmds::ensure_in_doc(doc, pat);
        }
        let fx = fx.in_mode(doc.mode);
        let sm = doc.layer_mut(id).and_then(|l| l.filter_stack_mut()).ok_or(EngineError::NoLayer(id))?;
        let f = sm.smart_filters.get_mut(index).ok_or_else(|| EngineError::Other("no live effect at this index".into()))?;
        let keep = stage_id(f);
        f.params = json!({"fx": serde_json::to_value(&fx).unwrap_or(Value::Null)});
        if let Some(k) = keep {
            set_stage_id(f, k);
        }
        refresh_stack(doc, id)?;
        Ok(())
    })?;
    Ok(json!({"layer": id.0, "index": index}))
}

fn duplicate_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let id = crate::commands::layer_param(s, p)?;
    let index = p.get("index").and_then(Value::as_u64).map(|i| i as usize).ok_or_else(|| EngineError::Other("pass `index`".into()))?;
    let ok = s.active().and_then(|d| d.doc.layer(id)).and_then(|l| l.filter_stack()).is_some_and(|sm| index < sm.smart_filters.len());
    if !ok {
        return Err(EngineError::Other("no live effect at this index".into()));
    }
    s.edit("Duplicate Live Effect", |doc, _| {
        let sm = doc.layer_mut(id).and_then(|l| l.filter_stack_mut()).ok_or(EngineError::NoLayer(id))?;
        let f = sm.smart_filters.get(index).cloned().ok_or_else(|| EngineError::Other("no live effect at this index".into()))?;
        sm.smart_filters.insert(index + 1, f);
        if let Some(l) = doc.layer_mut(id) {
            tidy_stages(l);
        }
        refresh_stack(doc, id)?;
        Ok(())
    })?;
    Ok(json!({"layer": id.0, "index": index + 1}))
}

/// `layer.liveEffects.stageMask`: one effect's own mask, as a layer mask's right-click menu edits it.
fn stage_mask_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let id = crate::commands::layer_param(s, p)?;
    let stage = p.get("stage").and_then(Value::as_u64).ok_or_else(|| EngineError::Other("pass the effect's `stage` id".into()))?;
    let action = p.get("action").and_then(Value::as_str).ok_or_else(|| EngineError::Other("pass `action`".into()))?.to_string();
    let d = s.active().ok_or(EngineError::NoDocument)?;
    let l = d.doc.layer(id).ok_or(EngineError::NoLayer(id))?;
    let mask =
        l.effects.stage_masks.iter().find(|(m, _)| *m == stage).map(|(_, m)| m.clone()).ok_or_else(|| EngineError::Other("that effect has no mask".into()))?;
    if action == "toSelection" {
        let mode = match p.get("operation").and_then(Value::as_str).unwrap_or("new") {
            "new" | "replace" => photocraft_algo::selection::SelectionMode::Replace,
            "add" => photocraft_algo::selection::SelectionMode::Add,
            "subtract" => photocraft_algo::selection::SelectionMode::Subtract,
            "intersect" => photocraft_algo::selection::SelectionMode::Intersect,
            other => return Err(EngineError::Other(format!("unknown operation `{other}`"))),
        };
        let mut vals = Vec::new();
        let area = d.doc.bounds();
        let on = photocraft_doc::LayerMask { enabled: true, ..mask };
        on.values_into(area, &mut vals);
        let selected = s.edit("Load Effect Mask", |doc, _| {
            doc.selection = photocraft_algo::selection::combine(doc.selection.as_ref(), &vals, doc.bounds(), mode);
            Ok(doc.selection.is_some())
        })?;
        return Ok(json!({"selected": selected}));
    }
    // fork(live-effects, masks): Mask Options for an effect's mask: Density (percent) and Feather (px), applied when
    // the effect is mixed, the pixels stay as painted.
    if action == "options" {
        let num = |k: &str, max: f64| -> Result<Option<f32>> {
            p.get(k)
                .map(|v| {
                    v.as_f64()
                        .filter(|n| n.is_finite() && (0.0..=max).contains(n))
                        .map(|n| n as f32)
                        .ok_or_else(|| EngineError::Other(format!("`{k}` must be a number within 0..{max}")))
                })
                .transpose()
        };
        let density = num("density", 100.0)?.map(|d| d / 100.0).unwrap_or(mask.density);
        let feather = num("feather", 1000.0)?.unwrap_or(mask.feather);
        let expand = crate::layer_mask_props_cmds::expand_param(p, STAGE_MASK)?.unwrap_or(mask.expand); // fork(live-effects, masks): Mask Expand
        if (density, feather, expand) != (mask.density, mask.feather, mask.expand) {
            s.edit("Effect Mask Options", |doc, _| {
                let l = doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
                let m = l
                    .effects
                    .stage_masks
                    .iter_mut()
                    .find(|(m, _)| *m == stage)
                    .map(|(_, m)| m)
                    .ok_or_else(|| EngineError::Other("that effect has no mask".into()))?;
                (m.density, m.feather, m.expand) = (density, feather, expand);
                refresh_stack(doc, id)?;
                Ok(())
            })?;
        }
        return Ok(json!({"layer": id.0, "stage": stage, "density": density * 100.0, "feather": feather, "expand": expand}));
    }
    let selection = d.doc.selection.clone();
    let label = match action.as_str() {
        "enable" => "Enable Effect Mask",
        "disable" => "Disable Effect Mask",
        "toggle" if mask.enabled => "Disable Effect Mask",
        "toggle" => "Enable Effect Mask",
        "delete" => "Delete Effect Mask",
        "clear" => "Clear Effect Mask", // fork(live-effects, masks): all white, as for a layer mask
        "invert" => "Invert Effect Mask",
        "fromSelection" if selection.is_some() => "Effect Mask from Selection",
        "fromSelection" => return Err(EngineError::Other("there is no selection".into())),
        other => return Err(EngineError::Other(format!("unknown action `{other}`"))),
    };
    s.edit(label, |doc, _| {
        let l = doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
        let m =
            l.effects.stage_masks.iter_mut().find(|(m, _)| *m == stage).map(|(_, m)| m).ok_or_else(|| EngineError::Other("that effect has no mask".into()))?;
        match action.as_str() {
            "enable" => m.enabled = true,
            "disable" => m.enabled = false,
            "toggle" => m.enabled = !m.enabled,
            "delete" | "clear" => *m = photocraft_doc::LayerMask::reveal_all(),
            "invert" => {
                let area = doc_bounds_hint(&m.surface);
                let mut inv = photocraft_doc::LayerMask::hide_all();
                inv.enabled = m.enabled;
                let mut v = Vec::new();
                m.surface.read_region_into(area, &mut v);
                let ch = m.surface.channels().max(1);
                let vals: Vec<f32> = v.chunks_exact(ch).map(|px| 1.0 - px[0]).collect();
                let default = 1.0 - m.surface.default_pixel().first().copied().unwrap_or(1.0);
                inv.surface = Surface::with_default(PixelFormat::GRAY8, &[default]);
                if !area.is_empty() {
                    inv.surface.write_region(area, &vals);
                }
                inv.surface.prune();
                *m = inv;
            }
            _ => {
                if let Some(sel) = &selection {
                    let area = sel.content_bounds();
                    let mut v = Vec::new();
                    sel.read_region_into(area, &mut v);
                    let ch = sel.channels().max(1);
                    let vals: Vec<f32> = v.chunks_exact(ch).map(|px| px[0]).collect();
                    let mut out = photocraft_doc::LayerMask::hide_all();
                    if !area.is_empty() {
                        out.surface.write_region(area, &vals);
                    }
                    *m = out;
                }
            }
        }
        refresh_stack(doc, id)?;
        Ok(())
    })?;
    Ok(Value::Null)
}

/// The area a mask surface holds pixels in (its tiles); empty for a plain white or black mask.
fn doc_bounds_hint(s: &Surface) -> Rect {
    s.tiles().fold(Rect::EMPTY, |r, (c, _)| if r.is_empty() { c.rect() } else { r.union(&c.rect()) })
}

// ---------------------------------------------------------------------------------------------
// Stage ids and masks (UPSTREAM.md › Live Effects)
//
// Every live stage carries an id (`"__hrId"` in its params, so it travels with the stage through
// moves, deletes and copies) and has its own mask in `Effects::stage_masks`, white (Reveal All)
// from the start. A stage's result shows where its mask is white, over the stack's pixels before it.

/// The params key of a live stage's id.
pub const STAGE_ID: &str = "__hrId";

/// The params key of the colour channels a live filter is limited to (bits of
/// `color_channels::ColorChannels`); absent means every channel.
pub const STAGE_CHANNELS: &str = "__hrChannels";

/// A live stage's id.
pub fn stage_id(f: &photocraft_doc::SmartFilter) -> Option<u64> {
    f.params.get(STAGE_ID).and_then(Value::as_u64)
}

/// `params` without the fork's private keys, for running the filter itself.
pub(crate) fn run_params(params: &Value) -> std::borrow::Cow<'_, Value> {
    match params {
        Value::Object(o) if o.keys().any(|k| k.starts_with("__hr")) => {
            std::borrow::Cow::Owned(Value::Object(o.iter().filter(|(k, _)| !k.starts_with("__hr")).map(|(k, v)| (k.clone(), v.clone())).collect()))
        }
        _ => std::borrow::Cow::Borrowed(params),
    }
}

fn set_stage_id(f: &mut photocraft_doc::SmartFilter, id: u64) {
    if !f.params.is_object() {
        f.params = json!({});
    }
    if let Some(o) = f.params.as_object_mut() {
        o.insert(STAGE_ID.into(), json!(id));
    }
}

/// Give every stage of `l`'s live stack an id and a mask (white), give a copied stage (an id
/// seen before) a new id with a copy of the mask, and drop masks of stages that are gone.
pub(crate) fn tidy_stages(l: &mut Layer) {
    if upstream_test() {
        return;
    }
    let stack = match &mut l.content {
        LayerContent::Smart(sm) => Some(sm),
        _ => l.effects.live.as_deref_mut(),
    };
    let Some(sm) = stack else {
        l.effects.stage_masks.clear();
        return;
    };
    let mut next = sm.smart_filters.iter().filter_map(stage_id).max().unwrap_or(0).max(l.effects.stage_masks.iter().map(|(id, _)| *id).max().unwrap_or(0));
    let mut seen = std::collections::HashSet::new();
    for f in &mut sm.smart_filters {
        match stage_id(f) {
            Some(id) if seen.insert(id) => {
                if !l.effects.stage_masks.iter().any(|(m, _)| *m == id) {
                    l.effects.stage_masks.push((id, photocraft_doc::LayerMask::reveal_all()));
                }
            }
            old => {
                next += 1;
                let mask = old.and_then(|o| l.effects.stage_masks.iter().find(|(m, _)| *m == o).map(|(_, m)| m.clone()));
                set_stage_id(f, next);
                seen.insert(next);
                l.effects.stage_masks.push((next, mask.unwrap_or_else(photocraft_doc::LayerMask::reveal_all)));
            }
        }
    }
    l.effects.stage_masks.retain(|(id, _)| seen.contains(id));
}

/// The mask of stage `f` of the live stack `sm` in `doc`, unless it shows everything.
pub(crate) fn stage_mask<'a>(doc: &'a Document, sm: &SmartObject, f: &photocraft_doc::SmartFilter) -> Option<&'a photocraft_doc::LayerMask> {
    layer_stage_mask(stack_owner(&doc.layers, sm)?, f)
}

/// fork(live-effects, masks): the mask of stage `f` in layer `l`'s own Effects list, unless it shows everything. The
/// one lookup every effect uses, drawn in pixels or as vectors (`hr_vector_fx_masks`), so an
/// effect mask works the same on every layer kind (UPSTREAM.md › Effect masks on Vector layers).
pub(crate) fn layer_stage_mask<'a>(l: &'a Layer, f: &photocraft_doc::SmartFilter) -> Option<&'a photocraft_doc::LayerMask> {
    let id = stage_id(f)?;
    let m = l.effects.stage_masks.iter().find(|(m, _)| *m == id).map(|(_, m)| m)?;
    hides_somewhere(m).then_some(m)
}

/// fork(live-effects, masks): the overall Effects mask of live stack `sm` (the "Effects" row's mask), unless it shows
/// everything. Pixel and vector effects both read it here.
pub(crate) fn effects_mask(sm: &SmartObject) -> Option<&photocraft_doc::LayerMask> {
    sm.filter_mask.as_ref().filter(|m| hides_somewhere(m))
}

/// fork(live-effects, masks): whether mask `m` is on and hides something somewhere (not plain white at full density).
pub(crate) fn hides_somewhere(m: &photocraft_doc::LayerMask) -> bool {
    let white = m.surface.tile_count() == 0 && m.surface.default_pixel().first().is_some_and(|v| *v >= 1.0);
    m.enabled && !(white && m.density >= 1.0)
}

/// fork(live-effects, masks): an effect mask as the mix uses it: its Feather blurred in (Density is read by
/// `LayerMask::values_into` itself).
pub(crate) fn effective_stage_mask<'a>(m: &'a photocraft_doc::LayerMask, canvas: Rect) -> std::borrow::Cow<'a, photocraft_doc::LayerMask> {
    if m.feather <= 0.0 && m.expand == 0.0 {
        return std::borrow::Cow::Borrowed(m);
    }
    let mut probe = Layer::raster("effect mask", PixelFormat::GRAY8);
    probe.mask = Some(m.clone());
    match photocraft_compose::masks::layer_masks(&probe, canvas) {
        Some(surface) => std::borrow::Cow::Owned(photocraft_doc::LayerMask { surface, enabled: true, linked: true, density: 1.0, feather: 0.0, expand: 0.0 }),
        None => std::borrow::Cow::Borrowed(m),
    }
}

/// Fingerprint of a mask for the stage cache: changes whenever a tile is painted. It hashes the
/// pixels, not tile addresses: a tile painted in place keeps its address, and a freed tile's
/// address is reused by the next one, so an address key could show a stale render.
pub(crate) fn mask_fingerprint(m: &photocraft_doc::LayerMask) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(m.surface.default_bytes());
    let mut tiles: Vec<_> = m.surface.tiles().collect();
    tiles.sort_by_key(|(c, _)| (c.ty, c.tx));
    for (c, t) in tiles {
        h.update(&c.tx.to_le_bytes());
        h.update(&c.ty.to_le_bytes());
        h.update(&t.bytes());
    }
    h.update(&[u8::from(m.enabled)]);
    h.update(&m.density.to_bits().to_le_bytes());
    h.update(&m.feather.to_bits().to_le_bytes());
    h.update(&m.expand.to_bits().to_le_bytes());
    *h.finalize().as_bytes()
}

static MASK_TARGET: Mutex<Option<(u64, u64)>> = Mutex::new(None);

/// Paint into stage `stage`'s mask on layer `layer` (with the filter mask targeted), or into the
/// stack's shared filter mask with `None`.
pub fn set_stage_mask_target(layer: LayerId, stage: Option<u64>) {
    *MASK_TARGET.lock().unwrap_or_else(PoisonError::into_inner) = stage.map(|s| (layer.0, s));
}

/// fork(live-effects, masks): replaces effect mask `stage` on layer `id` with `sel`'s values (black outside), keeping
/// its options, and re-renders the stack (UPSTREAM.md › Select and Mask on effect masks).
pub(crate) fn write_stage_mask(doc: &mut Document, id: LayerId, stage: u64, sel: &Surface) -> Result<()> {
    let l = doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
    let m = l.effects.stage_masks.iter_mut().find(|(m, _)| *m == stage).map(|(_, m)| m).ok_or_else(|| EngineError::Other("that effect has no mask".into()))?;
    let area = sel.content_bounds();
    let mut v = Vec::new();
    sel.read_region_into(area, &mut v);
    let ch = sel.channels().max(1);
    let vals: Vec<f32> = v.chunks_exact(ch).map(|px| px[0]).collect();
    let mut surface = photocraft_doc::LayerMask::hide_all().surface;
    if !area.is_empty() {
        surface.write_region(area, &vals);
    }
    m.surface = surface;
    refresh_stack(doc, id)
}

/// The stage whose mask is painted on `layer`, if any.
pub fn stage_mask_target(layer: LayerId) -> Option<u64> {
    MASK_TARGET.lock().unwrap_or_else(PoisonError::into_inner).filter(|(l, _)| *l == layer.0).map(|(_, s)| s)
}

/// The targeted stage mask's surface on layer `l`, for painting.
pub(crate) fn stage_mask_surface(l: &mut Layer) -> Option<&mut Surface> {
    let id = stage_mask_target(l.id)?;
    l.effects.stage_masks.iter_mut().find(|(m, _)| *m == id).map(|(_, m)| &mut m.surface)
}

/// fork(live-effects): the layer effects shown from `l`'s filter stack (visible stages, effect on), in order.
pub fn stage_effects(l: &Layer) -> Vec<photocraft_doc::Effect> {
    let Some(sm) = l.filter_stack() else { return Vec::new() };
    if !sm.filters_enabled {
        return Vec::new();
    }
    sm.smart_filters.iter().filter(|f| f.visible).filter_map(stage_effect).filter(photocraft_doc::Effect::enabled).collect()
}

/// fork(live-effects): whether `l` has layer effects anywhere: its own list or its filter stack (Hide All
/// Effects, Scale Effects and Create Layer see both).
pub fn has_any_effects(l: &Layer) -> bool {
    !l.effects.items.is_empty() || l.filter_stack().is_some_and(|sm| sm.smart_filters.iter().any(|f| f.command == STYLE_STAGE))
}

/// fork(live-effects): take the layer effects out of `l`'s filter stack (their masks go with them).
pub(crate) fn remove_style_stages(l: &mut Layer) {
    let Some(sm) = l.filter_stack_mut() else { return };
    let gone: Vec<u64> = sm.smart_filters.iter().filter(|f| f.command == STYLE_STAGE).filter_map(stage_id).collect();
    sm.smart_filters.retain(|f| f.command != STYLE_STAGE);
    l.effects.stage_masks.retain(|(id, _)| !gone.contains(id));
}

/// fork(live-effects): scale the layer effects in `l`'s filter stack by `k`, as Scale Effects and Image Size
/// scale the layer's own list. True when there was one (the stack then needs a re-render).
pub(crate) fn scale_stage_effects(l: &mut Layer, k: f32) -> bool {
    let Some(sm) = l.filter_stack_mut() else { return false };
    let mut any = false;
    for f in sm.smart_filters.iter_mut() {
        let Some(fx) = stage_effect(f) else { continue };
        let mut one = photocraft_doc::Effects { items: vec![fx], ..Default::default() };
        crate::image_cmds::scale_effects(&mut one, k);
        if let (Some(fx), Some(o)) = (one.items.pop(), f.params.as_object_mut()) {
            o.insert("fx".into(), serde_json::to_value(&fx).unwrap_or(Value::Null));
            any = true;
        }
    }
    any
}

/// Free order from the start: move the effects of every pixel, type and shape layer of `doc` (an
/// opened file, a pasted style) into its live stack, and render it.
pub fn adopt_styles(doc: &mut Document) {
    fn collect(layers: &[Layer], out: &mut Vec<LayerId>) {
        for l in layers {
            if let Some(ch) = l.children() {
                collect(ch, out);
            }
            if takes_effect_stack(l) && !l.effects.items.is_empty() {
                out.push(l.id);
            }
        }
    }
    let mut ids = Vec::new();
    collect(&doc.layers, &mut ids);
    // A smart object that can't render (source missing, a filter Photo doesn't run) keeps its
    // effects where they are: in its stack they would vanish with the render.
    ids.retain(|id| match doc.layer(*id).map(|l| &l.content) {
        Some(LayerContent::Smart(sm)) => {
            crate::smart_cmds::source_bytes(&doc.metadata, &sm.source).is_some() && !sm.smart_filters.iter().any(|f| f.command.starts_with("psd."))
        }
        _ => true,
    });
    for id in ids {
        if let Some(l) = doc.layer_mut(id) {
            stack_styles(l, None);
        }
        let _ = refresh_stack(doc, id);
    }
}

/// The layer whose filter stack is `sm` (live effects, or a smart object's own).
pub(crate) fn stack_owner<'a>(layers: &'a [Layer], sm: &SmartObject) -> Option<&'a Layer> {
    for l in layers {
        let own = match &l.content {
            LayerContent::Smart(o) => o.contents_id == sm.contents_id && o.smart_filters == sm.smart_filters,
            _ => l.effects.live.as_ref().is_some_and(|o| o.contents_id == sm.contents_id),
        };
        if own {
            return Some(l);
        }
        if let Some(found) = l.children().and_then(|ch| stack_owner(ch, sm)) {
            return Some(found);
        }
    }
    None
}

mod hr_transfer; // fork(live-effects): drag effects between layers
pub(crate) mod hr_shown; // fork(live-effects): which render Effects show (UPSTREAM.md › Effects that stopped showing)
pub(crate) mod hr_fill_split; // fork(live-effects): Fill hides the layer, not its Effects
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
