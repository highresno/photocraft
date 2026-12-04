//! fork: After Effects-style effect layers (UPSTREAM.md › Effect layers).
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
const MEMO_ENTRIES: usize = 8;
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
}

impl FxSource {
    /// The composite of the layers below, over the canvas, in the document's pixel format.
    pub(crate) fn render(&self, doc: &Document) -> Surface {
        let mut d = doc.clone();
        d.layers = self.below.clone();
        photocraft_compose::composite_to_surface(&d, doc.bounds(), doc.pixel_format(), None)
    }
}

/// `Some` for an effect layer of `doc`: the key its composite below is cached under. The same
/// layers below give the same key; anything changed below gives a new one.
pub(crate) fn source(doc: &Document, sm: &SmartObject) -> Option<FxSource> {
    if !is_effect(sm) {
        return None;
    }
    let below = below_of(doc, sm.contents_id).unwrap_or(&[]);
    let (canvas, fmt) = (doc.bounds(), doc.pixel_format());
    let mut memos = MEMOS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(i) = memos.iter().position(|m| m.contents == sm.contents_id && m.canvas == canvas && m.fmt == fmt) {
        let m = memos.remove(i);
        if crate::layer_multi_cmds::stack_pixels_equal(&m.below, below) {
            let key = m.key;
            memos.push(m);
            return Some(FxSource { key, below: below.to_vec() });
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
    Some(FxSource { key, below: below.to_vec() })
}

/// Whether the effect layer with `contents` was last rendered from other layers than the ones
/// now below it in `doc`.
fn stale(doc: &Document, contents: SmartContentsId) -> bool {
    let below = below_of(doc, contents).unwrap_or(&[]);
    let (canvas, fmt) = (doc.bounds(), doc.pixel_format());
    let memos = MEMOS.lock().unwrap_or_else(PoisonError::into_inner);
    !memos.iter().any(|m| m.contents == contents && m.canvas == canvas && m.fmt == fmt && crate::layer_multi_cmds::stack_pixels_equal(&m.below, below))
}

/// Re-render every visible effect layer of `doc` whose layers below changed, bottom to top (an
/// effect layer above another sees its new pixels). A duplicated effect layer gets contents of
/// its own first, so each one follows its own layers below. Never fails the edit it follows: an
/// effect that can't render keeps the layer's previous pixels.
pub(crate) fn refresh_all(doc: &mut Document) {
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
        if visible && (fresh || stale(doc, contents)) {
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
    vec![CommandSpec {
        id: NEW,
        label: "Adjustment Layer",
        menu: &["Layer", "New Adjustment Layer"],
        shortcut: None,
        params: r#"{"name":str?} (a layer whose contents are the live composite of the layers below it, in its group when it is in one; the Filter menu adds effects to it as smart filters, which re-run whenever a layer below changes)"#,
        enabled,
        run: new_effect_layer,
        journal: true,
    }]
}
