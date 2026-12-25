//! fork(animation): Animation mode keyframes (UPSTREAM.md › Animation mode). Tracks live on the document
//! timeline (`photocraft_doc::hr_anim`); every playhead move writes the animated values into the
//! layers (`timeline_cmds::with_timeline` calls [`apply`]), so the document always shows the
//! current frame. After any edit, [`after_edit`] keys what changed: a value that is already
//! animated gets a key at the playhead (unless "key on change" is off, then it shows as changed
//! until keyed), and with Auto Key on in Animation mode any changed value gets its first key.

use std::sync::atomic::{AtomicBool, Ordering};

use photocraft_doc::hr_anim::{self, EASE_IN, EASE_OUT, HrKey, HrProp, HrTrack, LINEAR_IN, LINEAR_OUT};
use photocraft_doc::{Document, LayerId, Timeline};
use serde_json::{Value, json};

use crate::cmd::layer_param;
use crate::commands::CommandSpec;
use crate::{EngineError, Result, Session};

static ANIMATION_MODE: AtomicBool = AtomicBool::new(false);
static AUTO_KEY: AtomicBool = AtomicBool::new(false);
static ONION: AtomicBool = AtomicBool::new(false);
static KEY_ON_CHANGE: AtomicBool = AtomicBool::new(true);

/// The app's Animation mode switches (headless sessions keep the defaults: no Auto Key, animated
/// values key on change).
pub fn set_flags(animation_mode: bool, auto_key: bool, key_on_change: bool, onion: bool) {
    ONION.store(onion, Ordering::Relaxed);
    ANIMATION_MODE.store(animation_mode, Ordering::Relaxed);
    AUTO_KEY.store(auto_key, Ordering::Relaxed);
    KEY_ON_CHANGE.store(key_on_change, Ordering::Relaxed);
}

/// Most keys in one track, and most tracks in a document: far beyond use, bounding hostile input.
const MAX_KEYS: usize = 100_000;
pub(crate) const MAX_TRACKS: usize = 10_000;

/// Write the animated values of the current frame into the layers.
pub(crate) fn apply(doc: &mut Document) {
    let mut fx = hr_anim::fx_layers_due(doc);
    // The onion skin shows only while editing in Animation mode.
    hr_anim::apply_with(doc, ONION.load(Ordering::Relaxed) && ANIMATION_MODE.load(Ordering::Relaxed));
    stamp_clock(doc, &mut fx);
    apply_poses(doc);
    refresh_fx(doc, &fx);
    // The app renders moved layers' Effects itself, slow ones in the background; scripts and the
    // command line get the finished frame.
    if !crate::cmd::hr_live_async::enabled() {
        crate::fx_layer_cmds::refresh_all(doc);
    }
}

/// fork(pixel-effects): effects with Animate on get the frame too (UPSTREAM.md › Camera and retro effects).
fn stamp_clock(doc: &mut Document, fx: &mut Vec<LayerId>) {
    for id in crate::cmd::hr_fx_clock::stamp(doc) {
        if !fx.contains(&id) {
            fx.push(id);
        }
    }
}

/// [`apply`] without the onion skin, for rendering (export).
pub(crate) fn apply_plain(doc: &mut Document) {
    let mut fx = hr_anim::fx_layers_due(doc);
    hr_anim::apply_with(doc, false);
    stamp_clock(doc, &mut fx);
    apply_poses(doc);
    refresh_fx(doc, &fx);
    // A layer that moved, got a new drawing or lies above one shows its Effects anew: here and now,
    // never in the background, or the frame would be written with the first frame's render.
    crate::cmd::hr_live_async::inline(|| crate::fx_layer_cmds::refresh_all(doc));
}

/// fork(animation): re-render the Effects of layers whose animated effect values just changed
/// (UPSTREAM.md › Lens Flare). A stack that can't render keeps its pixels.
fn refresh_fx(doc: &mut Document, ids: &[LayerId]) {
    for &id in ids {
        let _ = crate::fx_layer_cmds::refresh_live_layer(doc, id);
    }
    // fork(vector-effects): animated vector effects regenerate their shapes (UPSTREAM.md › More live vector effects).
    if ids.iter().any(|id| doc.layer(*id).is_some_and(crate::cmd::hr_vector_fx::has_vector_stages)) {
        crate::cmd::hr_vector_fx::refresh(doc);
    }
}

/// Put every layer with animated position, scale or rotation where the frame says, re-rendered
/// from its original pixels (`hr_xform`), so it stays sharp at any pose.
fn apply_poses(doc: &mut Document) {
    for (id, pose) in hr_anim::pose_targets(doc) {
        let raster = doc.layer(id).is_some_and(|l| matches!(l.content, photocraft_doc::LayerContent::Raster(_)));
        if raster {
            if let Some(l) = doc.layer_mut(id) {
                set_pose(l, pose);
            }
        } else {
            set_object_pose(doc, id, pose);
        }
    }
}

/// Shapes, text, smart objects and groups: transform them from the pose they have to `pose` (each
/// keeps its own quality: vectors stay vectors, smart objects re-render from their contents), and
/// remember it.
fn set_object_pose(doc: &mut Document, id: LayerId, pose: [f64; 4]) {
    use photocraft_geom::Affine;
    let Some(l) = doc.layer(id) else { return };
    let cur = hr_anim::pose(l);
    if cur.iter().zip(pose.iter()).all(|(a, b)| (a - b).abs() < 1e-6) {
        return;
    }
    let ds = if cur[2].abs() > 1e-6 && pose[2].is_finite() { (pose[2] / cur[2]).clamp(1e-4, 1e4) } else { 1.0 };
    let dr = (pose[3] - cur[3]).to_radians();
    let delta = Affine::translate(-cur[0], -cur[1]).then(&Affine::scale(ds)).then(&Affine::rotate(dr)).then(&Affine::translate(pose[0], pose[1]));
    if crate::cmd::transform_cmds::transform_by(doc, id, delta, photocraft_algo::transform::Interp::Bicubic).is_ok()
        && let Some(l) = doc.layer_mut(id)
    {
        hr_anim::set_stored_pose(l, pose);
    }
}

/// fork(animation): Free Transform of shapes, text, smart objects and groups moves their
/// remembered pose with them (position through the box's map, scale by its area, rotation by its
/// turn), so the timeline keys the new Scale and Rotation the way a Move keys Position instead of
/// putting the old pose back on the next frame. Pixel layers read their pose from their original's
/// map and need nothing here. Only layers that already have a pose (animated, or keyed with K)
/// change; a non-affine box (Distort, Perspective) keeps the pose it had.
pub(crate) fn after_transform(doc: &mut Document, ids: &[LayerId], affine: Option<photocraft_geom::Affine>) {
    let Some(a) = affine else { return };
    let [ma, mb, _, _, _, _] = a.m;
    let det = a.determinant();
    if !det.is_finite() || det.abs() < 1e-12 {
        return;
    }
    let ds = det.abs().sqrt();
    let dr = mb.atan2(ma).to_degrees();
    for &id in ids {
        let Some(l) = doc.layer_mut(id) else { continue };
        if matches!(l.content, photocraft_doc::LayerContent::Raster(_)) {
            continue;
        }
        let Some(p) = hr_anim::stored_pose(l) else { continue };
        let c = a.apply(photocraft_geom::Point::new(p[0], p[1]));
        let pose = [c.x, c.y, p[2] * ds, p[3] + dr];
        if pose.iter().all(|v| v.is_finite()) {
            hr_anim::set_stored_pose(l, pose);
        }
    }
}

/// Make a layer's pose readable: pixel layers get an original and pivot, others remember their
/// pose from now on (unmoved, centred on their content). `false` when there is nothing to move.
fn ensure_pose(l: &mut photocraft_doc::Layer) -> bool {
    if matches!(l.content, photocraft_doc::LayerContent::Raster(_)) {
        return ensure_pivot(l);
    }
    if matches!(l.content, photocraft_doc::LayerContent::Adjustment(_) | photocraft_doc::LayerContent::Fill(_)) {
        return false;
    }
    if hr_anim::stored_pose(l).is_some() {
        return true;
    }
    if hr_anim::content_box(l).is_empty() {
        return false;
    }
    let p = hr_anim::pose(l);
    hr_anim::set_stored_pose(l, p);
    true
}

/// Give a pixel layer an original to re-render from and a pivot at the centre of its pixels, so
/// its pose can be read and set. `false` for other layers and empty ones.
pub(crate) fn ensure_pivot(l: &mut photocraft_doc::Layer) -> bool {
    let photocraft_doc::LayerContent::Raster(content) = &l.content else { return false };
    if l.hr_xform.is_none() {
        if content.content_bounds().is_empty() {
            return false;
        }
        l.hr_xform = Some(Box::new(photocraft_doc::hr_xform::PixelXform {
            source: content.clone(),
            map: photocraft_doc::hr_xform::PixelXform::IDENTITY,
            rendered: content.clone(),
        }));
    }
    if hr_anim::pivot(l).is_some() {
        return true;
    }
    let Some(x) = l.hr_xform.as_deref() else { return false };
    let b = x.source.content_bounds();
    if b.is_empty() {
        return false;
    }
    hr_anim::set_pivot(l, [f64::from(b.x0 + b.x1) / 2.0, f64::from(b.y0 + b.y1) / 2.0]);
    // A pose has no mirror: a flipped layer keeps its flip in the original.
    if let Some(m) = l.hr_xform.as_deref().map(|x| x.map) {
        crate::hr_xform::unmirror(l, &[m[0], m[3], m[1], m[4], m[2], m[5]]);
    }
    true
}

/// Move, scale and turn a pixel layer to `pose` (x, y, scale %, rotation °).
fn set_pose(l: &mut photocraft_doc::Layer, pose: [f64; 4]) {
    use photocraft_algo::transform::{Homography, Interp};
    if !ensure_pivot(l) {
        return;
    }
    crate::hr_xform::reconcile(l);
    let (Some(p), Some(x)) = (hr_anim::pivot(l), l.hr_xform.as_deref()) else { return };
    let target = Homography(hr_anim::pose_map(p, pose));
    let Some(inv) = Homography(x.map).inverse() else { return };
    let delta = target.mul(&inv);
    let id = Homography(photocraft_doc::hr_xform::PixelXform::IDENTITY);
    if delta.0.iter().zip(id.0.iter()).all(|(a, b)| (a - b).abs() < 1e-7) {
        return;
    }
    let _ = crate::hr_xform::transform(l, &delta, Interp::Bicubic, &photocraft_raster::Interrupt::NONE);
}

/// Set one property, position, scale and rotation included.
fn write_prop(doc: &mut Document, id: LayerId, prop: HrProp, v: f64) {
    let Some(l) = doc.layer_mut(id) else { return };
    if !prop.is_pose() {
        prop.write(l, v);
        return;
    }
    let mut pose = hr_anim::pose(l);
    let i = match prop {
        HrProp::X => 0,
        HrProp::Y => 1,
        HrProp::Scale => 2,
        _ => 3,
    };
    if let Some(e) = pose.get_mut(i) {
        *e = v;
    }
    if matches!(l.content, photocraft_doc::LayerContent::Raster(_)) {
        set_pose(l, pose);
    } else {
        set_object_pose(doc, id, pose);
    }
}

/// Key the values an edit changed (see the module docs).
pub(crate) fn after_edit(before: &Document, doc: &mut Document) {
    let auto = AUTO_KEY.load(Ordering::Relaxed) && ANIMATION_MODE.load(Ordering::Relaxed);
    key_changes(before, doc, auto, KEY_ON_CHANGE.load(Ordering::Relaxed) || auto);
}

fn key_changes(before: &Document, doc: &mut Document, auto: bool, key_changes: bool) {
    // A mask painted on a layer drawn per frame belongs to the drawing at the playhead.
    hr_anim::store_frame_masks(doc);
    let Some(t) = doc.timeline.as_ref() else { return };
    let frame = u32::try_from(t.current).unwrap_or(u32::MAX);
    let now = t.current as f64;
    let mut sets: Vec<(LayerId, HrProp, f64)> = Vec::new();
    // A move of a layer with an original lands in its map only when written back: do that now, so
    // its position reads right.
    let posed: Vec<LayerId> = t.hr_tracks.iter().filter(|tr| tr.prop.is_pose()).map(|tr| tr.layer).collect();
    for id in posed {
        // Other layers: a move by the user (not by the timeline, which updates the pose itself)
        // shifts their remembered position by as much as their content moved.
        let shift = match (before.layer(id), doc.layer(id)) {
            (Some(b), Some(a)) if !matches!(a.content, photocraft_doc::LayerContent::Raster(_)) && hr_anim::stored_pose(b) == hr_anim::stored_pose(a) => {
                let (bb, ab) = (hr_anim::content_box(b), hr_anim::content_box(a));
                (!bb.is_empty() && bb.width() == ab.width() && bb.height() == ab.height() && (bb.x0, bb.y0) != (ab.x0, ab.y0))
                    .then(|| (f64::from(ab.x0 - bb.x0), f64::from(ab.y0 - bb.y0)))
            }
            _ => None,
        };
        if let Some(l) = doc.layer_mut(id) {
            crate::hr_xform::reconcile(l);
            if let (Some((dx, dy)), Some(mut p)) = (shift, hr_anim::stored_pose(l)) {
                p[0] += dx;
                p[1] += dy;
                hr_anim::set_stored_pose(l, p);
            }
        }
    }
    let Some(t) = doc.timeline.as_ref() else { return };
    let boards = moved_boards(before, doc);
    let mut slides: Vec<(LayerId, HrProp, f64)> = Vec::new();
    if key_changes {
        for tr in t.hr_tracks.iter().filter(|tr| !tr.keys.is_empty()) {
            let (Some(l), Some(ev)) = (doc.layer(tr.layer), tr.eval(now)) else { continue };
            let v = tr.prop.read(l);
            // A turn reads between -180° and 180°; the key keeps its own count of whole turns.
            let d = if tr.prop == HrProp::Rotation { crate::cmd::hr_anim_map::turn_between(v, ev) } else { v - ev };
            if d.abs() > tr.prop.epsilon() && matches!(tr.prop, HrProp::X | HrProp::Y) && boards.contains(&tr.layer) {
                slides.push((tr.layer, tr.prop, d));
            } else if d.abs() > tr.prop.epsilon() {
                sets.push((tr.layer, tr.prop, ev + d));
            }
        }
    }
    if auto {
        let drawings = hr_anim::drawing_ids(doc);
        for (_, _, l) in doc.walk() {
            let Some(b) = before.layer(l.id) else { continue };
            for prop in HrProp::ALL {
                // Position, scale and rotation start with K or Add Keyframe: a stroke also moves
                // the centre of a layer's pixels, which is no move of the layer.
                // A drawing's opacity is the timeline's (the onion skin), never the user's.
                if prop == HrProp::Opacity && drawings.contains(&l.id) {
                    continue;
                }
                if prop.is_pose() && hr_anim::pivot(l).is_none() && hr_anim::stored_pose(l).is_none() {
                    continue;
                }
                let animated = t.hr_tracks.iter().any(|tr| tr.layer == l.id && tr.prop == prop && !tr.keys.is_empty());
                let v = prop.read(l);
                if !animated && (prop.read(b) - v).abs() > prop.epsilon() {
                    sets.push((l.id, prop, v));
                }
            }
            // fork(pixel-effects, animation): effect values (Lens Flare) key the same way (UPSTREAM.md › Lens Flare).
            for (stage, slot) in hr_anim::fx_slots(l) {
                let prop = HrProp::Fx { stage, slot };
                let animated = t.hr_tracks.iter().any(|tr| tr.layer == l.id && tr.prop == prop && !tr.keys.is_empty());
                let (Some(was), Some(v)) = (hr_anim::fx_value(b, stage, slot), hr_anim::fx_value(l, stage, slot)) else { continue };
                if !animated && (was - v).abs() > prop.epsilon() {
                    sets.push((l.id, prop, v));
                }
            }
        }
    }
    if let Some(t) = doc.timeline.as_mut() {
        for (id, prop, d) in slides {
            t.hr_tracks.iter_mut().filter(|tr| tr.layer == id && tr.prop == prop).flat_map(|tr| &mut tr.keys).for_each(|k| k.value += d);
        }
        for (id, prop, v) in sets {
            set_key(t, id, prop, frame, v);
        }
    }
}

/// The layers on artboards that an edit moved whole: their paths move with the board, instead of
/// getting a key at the playhead.
fn moved_boards(before: &Document, doc: &Document) -> std::collections::HashSet<LayerId> {
    let was: Vec<_> = before.artboards().into_iter().map(|b| (b.0, b.2.rect)).collect();
    let mut out = std::collections::HashSet::new();
    for (id, _, a) in doc.artboards() {
        let Some((_, w)) = was.iter().find(|w| w.0 == id) else { continue };
        if (w.x0, w.y0) != (a.rect.x0, a.rect.y0) && w.width() == a.rect.width() && w.height() == a.rect.height() {
            out.extend(crate::cmd::hr_anim_map::inside(doc, id));
        }
    }
    out
}

fn set_key(t: &mut Timeline, layer: LayerId, prop: HrProp, frame: u32, value: f64) {
    if let Some(tr) = t.hr_tracks.iter_mut().find(|tr| tr.layer == layer && tr.prop == prop) {
        if tr.keys.len() < MAX_KEYS || tr.key_at(frame).is_some() {
            tr.set(frame, value);
        }
    } else if t.hr_tracks.len() < MAX_TRACKS {
        t.hr_tracks.push(HrTrack { layer, prop, keys: vec![HrKey::new(frame, value)] });
    }
}

/// Shared by the Animation mode command modules (`hr_frames_cmds`, `hr_mask_frames_cmds`).
pub(crate) fn bad(cmd: &str, msg: impl Into<String>) -> EngineError {
    EngineError::BadParams { cmd: cmd.into(), msg: msg.into() }
}

pub(crate) fn has_timeline(s: &Session) -> std::result::Result<(), String> {
    match s.active() {
        Some(d) if d.doc.timeline.is_some() => Ok(()),
        Some(_) => Err("no timeline (switch to Animation mode first)".into()),
        None => Err("no document".into()),
    }
}

fn prop_param(cmd: &str, p: &Value) -> Result<HrProp> {
    let id = p.get("prop").and_then(Value::as_str).unwrap_or("opacity");
    HrProp::from_id(id)
        .ok_or_else(|| bad(cmd, format!("unknown `prop` {id:?}; one of: {}", HrProp::ALL.map(|p| p.id()).join(", ") + ", fx:<effect id>:<slot>")))
}

fn frame_param(cmd: &str, p: &Value, doc: &Document) -> Result<u32> {
    match p.get("frame").filter(|v| !v.is_null()) {
        None => doc.timeline.as_ref().map(|t| u32::try_from(t.current).unwrap_or(u32::MAX)).ok_or_else(|| bad(cmd, "no timeline")),
        Some(v) => v.as_u64().and_then(|f| u32::try_from(f).ok()).ok_or_else(|| bad(cmd, format!("`frame` must be a whole number ≥ 0, got {v}"))),
    }
}

/// The `keys` param: [{layer, prop, frame}], each naming an existing key.
fn keys_param(cmd: &str, p: &Value, doc: &Document) -> Result<Vec<(LayerId, HrProp, u32)>> {
    let list = p.get("keys").and_then(Value::as_array).ok_or_else(|| bad(cmd, "need `keys`: [{layer, prop, frame}]"))?;
    if list.len() > MAX_KEYS {
        return Err(bad(cmd, format!("at most {MAX_KEYS} keys")));
    }
    let tracks = doc.timeline.as_ref().map(|t| t.hr_tracks.as_slice()).unwrap_or(&[]);
    list.iter()
        .map(|k| {
            let layer = k.get("layer").and_then(Value::as_u64).map(LayerId).ok_or_else(|| bad(cmd, format!("each key needs a numeric `layer`, got {k}")))?;
            let prop = prop_param(cmd, k)?;
            let frame = k
                .get("frame")
                .and_then(Value::as_u64)
                .and_then(|f| u32::try_from(f).ok())
                .ok_or_else(|| bad(cmd, format!("each key needs a `frame`, got {k}")))?;
            let found = tracks.iter().any(|t| t.layer == layer && t.prop == prop && t.key_at(frame).is_some());
            unlocked(cmd, doc, layer)?;
            if found { Ok((layer, prop, frame)) } else { Err(bad(cmd, format!("no {} key on layer {} at frame {frame}", prop.id(), layer.0))) }
        })
        .collect()
}

/// Locked layers keep their animation as it is (it still plays): refuse to change their keys.
pub(crate) fn unlocked(cmd: &str, doc: &Document, layer: LayerId) -> Result<()> {
    crate::hr_lock_guard::refuse_if_locked(cmd, doc, layer)
}

/// The playhead's frame (0 without a timeline).
pub(crate) fn current(doc: &Document) -> u32 {
    doc.timeline.as_ref().map_or(0, |t| u32::try_from(t.current).unwrap_or(u32::MAX))
}

fn track_mut(t: &mut Timeline, layer: LayerId, prop: HrProp) -> Option<&mut HrTrack> {
    t.hr_tracks.iter_mut().find(|tr| tr.layer == layer && tr.prop == prop)
}

/// Drop empty tracks, then write the frame's values so [`after_edit`] sees nothing changed.
fn settle(doc: &mut Document) {
    if let Some(t) = doc.timeline.as_mut() {
        t.hr_tracks.retain(|tr| !tr.keys.is_empty());
    }
    apply(doc);
}

fn set_key_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "anim.setKey";
    let layer = layer_param(s, p)?;
    let prop = prop_param(CMD, p)?;
    let value = match p.get("value").filter(|v| !v.is_null()) {
        None => None,
        Some(v) => Some(v.as_f64().filter(|f| f.is_finite()).ok_or_else(|| bad(CMD, format!("`value` must be a number, got {v}")))?),
    };
    s.edit("Add Keyframe", |doc, _| {
        let frame = frame_param(CMD, p, doc)?;
        unlocked(CMD, doc, layer)?;
        let l = doc.layer_mut(layer).ok_or_else(|| bad(CMD, "no such layer"))?;
        if prop.is_pose() && !ensure_pose(l) {
            return Err(bad(CMD, "this layer has nothing to move"));
        }
        if let Some(v) = value {
            write_prop(doc, layer, prop, v);
        }
        let l = doc.layer(layer).ok_or_else(|| bad(CMD, "no such layer"))?;
        let v = prop.read(l);
        let t = doc.timeline.as_mut().ok_or_else(|| bad(CMD, "no timeline"))?;
        set_key(t, layer, prop, frame, v);
        settle(doc);
        Ok(json!({"layer": layer.0, "prop": prop.id(), "frame": frame, "value": v}))
    })
}

fn delete_key_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "anim.deleteKey";
    let layer = layer_param(s, p)?;
    let prop = prop_param(CMD, p)?;
    s.edit("Delete Keyframe", |doc, _| {
        let frame = frame_param(CMD, p, doc)?;
        unlocked(CMD, doc, layer)?;
        let t = doc.timeline.as_mut().ok_or_else(|| bad(CMD, "no timeline"))?;
        let tr = track_mut(t, layer, prop).filter(|tr| tr.key_at(frame).is_some()).ok_or_else(|| bad(CMD, format!("no {} key at frame {frame}", prop.id())))?;
        tr.keys.retain(|k| k.frame != frame);
        settle(doc);
        Ok(json!({"layer": layer.0, "prop": prop.id(), "frame": frame}))
    })
}

fn clear_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "anim.clear";
    let layer = layer_param(s, p)?;
    let prop = prop_param(CMD, p)?;
    s.edit("Clear Animation", |doc, _| {
        unlocked(CMD, doc, layer)?;
        let t = doc.timeline.as_mut().ok_or_else(|| bad(CMD, "no timeline"))?;
        // The layer keeps the value it shows now.
        t.hr_tracks.retain(|tr| !(tr.layer == layer && tr.prop == prop));
        settle(doc);
        Ok(json!({"layer": layer.0, "prop": prop.id()}))
    })
}

fn delete_keys_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "anim.deleteKeys";
    s.edit("Delete Keyframes", |doc, _| {
        let keys = keys_param(CMD, p, doc)?;
        let t = doc.timeline.as_mut().ok_or_else(|| bad(CMD, "no timeline"))?;
        for (layer, prop, frame) in &keys {
            if let Some(tr) = track_mut(t, *layer, *prop) {
                tr.keys.retain(|k| k.frame != *frame);
            }
        }
        settle(doc);
        Ok(json!({"deleted": keys.len()}))
    })
}

fn move_keys_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "anim.moveKeys";
    let delta = p
        .get("delta")
        .and_then(Value::as_i64)
        .filter(|d| d.unsigned_abs() <= u64::from(u32::MAX))
        .ok_or_else(|| bad(CMD, "need a whole-number `delta` (frames)"))?;
    s.edit("Move Keyframes", |doc, _| {
        let keys = keys_param(CMD, p, doc)?;
        let t = doc.timeline.as_mut().ok_or_else(|| bad(CMD, "no timeline"))?;
        let mut moved = 0;
        for tr in &mut t.hr_tracks {
            let chosen: Vec<u32> = keys.iter().filter(|(l, pr, _)| *l == tr.layer && *pr == tr.prop).map(|k| k.2).collect();
            if chosen.is_empty() {
                continue;
            }
            let target = |f: u32| u32::try_from((i64::from(f) + delta).max(0)).unwrap_or(u32::MAX);
            // A moved key lands on top of an unmoved one: the moved key wins, as in After Effects.
            let landing: Vec<u32> = chosen.iter().map(|&f| target(f)).collect();
            tr.keys.retain(|k| chosen.contains(&k.frame) || !landing.contains(&k.frame));
            for k in tr.keys.iter_mut().filter(|k| chosen.contains(&k.frame)) {
                k.frame = target(k.frame);
                moved += 1;
            }
            tr.sort();
        }
        settle(doc);
        Ok(json!({"moved": moved}))
    })
}

/// Copied keyframes back in, moved so the earliest one lands on `frame` (default: the playhead), on
/// the layers they came from; keys of one layer go to `layer` when given (Ctrl+V in the timeline).
fn paste_keys_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "anim.pasteKeys";
    let list = p.get("keys").and_then(Value::as_array).filter(|l| !l.is_empty()).ok_or_else(|| bad(CMD, "need `keys`, as anim.info lists them"))?;
    if list.len() > MAX_KEYS {
        return Err(bad(CMD, format!("at most {MAX_KEYS} keys")));
    }
    let to = p.get("layer").filter(|v| !v.is_null()).map(|_| layer_param(s, p)).transpose()?;
    let mut keys: Vec<(LayerId, HrProp, HrKey)> = Vec::with_capacity(list.len());
    for k in list {
        let layer = k.get("layer").and_then(Value::as_u64).map(LayerId).ok_or_else(|| bad(CMD, format!("each key needs a numeric `layer`, got {k}")))?;
        let key: HrKey = serde_json::from_value(k.clone()).map_err(|e| bad(CMD, format!("bad key {k}: {e}")))?;
        let finite = key.value.is_finite() && key.out.iter().chain(&key.inn).all(|v| v.is_finite());
        if !finite {
            return Err(bad(CMD, format!("bad key {k}")));
        }
        keys.push((layer, prop_param(CMD, k)?, key));
    }
    let first = keys.iter().map(|k| k.2.frame).min().unwrap_or(0);
    let one_layer = keys.iter().all(|k| Some(k.0) == keys.first().map(|f| f.0));
    s.edit("Paste Keyframes", |doc, _| {
        let at = frame_param(CMD, p, doc)?;
        let mut pasted: Vec<Value> = Vec::new();
        for (from, prop, key) in &keys {
            let layer = to.filter(|_| one_layer).unwrap_or(*from);
            // An effect's values belong to that effect; other layers don't have it.
            if matches!(prop, HrProp::Fx { .. }) && layer != *from {
                continue;
            }
            unlocked(CMD, doc, layer)?;
            let Some(l) = doc.layer_mut(layer) else { continue };
            if prop.is_pose() && !ensure_pose(l) {
                continue;
            }
            let frame = at.saturating_add(key.frame - first);
            let t = doc.timeline.as_mut().ok_or_else(|| bad(CMD, "no timeline"))?;
            set_key(t, layer, *prop, frame, key.value);
            if let Some(k) = track_mut(t, layer, *prop).and_then(|tr| tr.keys.iter_mut().find(|k| k.frame == frame)) {
                *k = HrKey { frame, ..key.clone() };
                pasted.push(json!({"layer": layer.0, "prop": prop.id(), "frame": frame}));
            }
        }
        if pasted.is_empty() {
            return Err(bad(CMD, "none of these keyframes fit a layer here"));
        }
        settle(doc);
        Ok(json!({ "keys": pasted }))
    })
}

fn easing_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "anim.setEasing";
    let kind = p.get("type").and_then(Value::as_str).unwrap_or("custom").to_string();
    let handle = |name: &str| -> Result<Option<[f32; 2]>> {
        match p.get(name).filter(|v| !v.is_null()) {
            None => Ok(None),
            Some(v) => {
                let a = v.as_array().filter(|a| a.len() == 2).ok_or_else(|| bad(CMD, format!("`{name}` must be [x, y]")))?;
                let n = |i: usize| a.get(i).and_then(Value::as_f64).filter(|f| f.is_finite()).map(|f| f.clamp(-10.0, 10.0) as f32);
                match (n(0), n(1)) {
                    (Some(x), Some(y)) => Ok(Some([x.clamp(0.0, 1.0), y])),
                    _ => Err(bad(CMD, format!("`{name}` must be two numbers"))),
                }
            }
        }
    };
    let (out, inn) = (handle("out")?, handle("in")?);
    if !["easyEase", "easeIn", "easeOut", "linear", "toggleLinear", "hold", "custom"].contains(&kind.as_str()) {
        return Err(bad(CMD, format!("unknown `type` {kind:?}")));
    }
    if kind == "custom" && out.is_none() && inn.is_none() {
        return Err(bad(CMD, "a custom easing needs `out` and/or `in`"));
    }
    s.edit("Keyframe Easing", |doc, _| {
        let keys = keys_param(CMD, p, doc)?;
        let t = doc.timeline.as_mut().ok_or_else(|| bad(CMD, "no timeline"))?;
        // Toggle Linear: all linear → Easy Ease, otherwise all linear (Ctrl-click in After Effects).
        let all_linear = keys
            .iter()
            .all(|(l, pr, f)| t.hr_tracks.iter().any(|tr| tr.layer == *l && tr.prop == *pr && tr.key_at(*f).is_some_and(|k| k.in_linear() && k.out_linear())));
        let all_hold = keys.iter().all(|(l, pr, f)| t.hr_tracks.iter().any(|tr| tr.layer == *l && tr.prop == *pr && tr.key_at(*f).is_some_and(|k| k.hold)));
        for (layer, prop, frame) in &keys {
            let Some(k) = track_mut(t, *layer, *prop).and_then(|tr| tr.keys.iter_mut().find(|k| k.frame == *frame)) else { continue };
            match kind.as_str() {
                "easyEase" => (k.out, k.inn, k.hold) = (EASE_OUT, EASE_IN, false),
                "easeIn" => k.inn = EASE_IN,
                "easeOut" => (k.out, k.hold) = (EASE_OUT, false),
                "linear" => (k.out, k.inn, k.hold) = (LINEAR_OUT, LINEAR_IN, false),
                "toggleLinear" if all_linear => (k.out, k.inn, k.hold) = (EASE_OUT, EASE_IN, false),
                "toggleLinear" => (k.out, k.inn, k.hold) = (LINEAR_OUT, LINEAR_IN, false),
                "hold" => k.hold = !all_hold,
                _ => {
                    if let Some(o) = out {
                        k.out = o;
                        k.hold = false;
                    }
                    if let Some(i) = inn {
                        k.inn = i;
                    }
                }
            }
        }
        settle(doc);
        Ok(json!({"keys": keys.len(), "type": kind}))
    })
}

/// Change the frame rate keeping the timing in seconds: keys, the range, the length and the
/// playhead move with it.
fn set_fps_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "anim.setFps";
    let fps = crate::timeline_cmds::fps_param(CMD, p)?.ok_or_else(|| bad(CMD, "need `fps`"))?;
    s.edit("Frame Rate", |doc, _| {
        let t = doc.timeline.as_mut().ok_or_else(|| bad(CMD, "no timeline"))?;
        let k = f64::from(fps) / f64::from(t.fps.max(1e-3));
        let scale = |f: usize| ((f as f64) * k).round().clamp(0.0, crate::timeline_cmds::MAX_DURATION as f64) as usize;
        for tr in &mut t.hr_tracks {
            for key in &mut tr.keys {
                key.frame = u32::try_from(scale(key.frame as usize)).unwrap_or(u32::MAX);
            }
            tr.sort();
        }
        t.duration = scale(t.duration).max(1);
        t.work_start = scale(t.work_start);
        t.work_end = scale(t.work_end);
        t.current = scale(t.current);
        t.fps = fps;
        t.clamp();
        settle(doc);
        Ok(json!({"fps": fps}))
    })
}

fn info_cmd(s: &mut Session, _: &Value) -> Result<Value> {
    let d = s.active().ok_or(EngineError::NoDocument)?;
    let Some(t) = &d.doc.timeline else { return Ok(json!({"tracks": []})) };
    let tracks: Vec<Value> = t
        .hr_tracks
        .iter()
        .map(|tr| {
            let keys: Vec<Value> = tr.keys.iter().map(|k| json!({"frame": k.frame, "value": k.value, "out": k.out, "in": k.inn, "hold": k.hold})).collect();
            json!({"layer": tr.layer.0, "prop": tr.prop.id(), "keys": keys})
        })
        .collect();
    Ok(json!({"tracks": tracks, "current": t.current, "fps": t.fps}))
}

pub fn specs() -> Vec<CommandSpec> {
    let spec = |id: &'static str, label: &'static str, params: &'static str, run: fn(&mut Session, &Value) -> Result<Value>| CommandSpec {
        id,
        label,
        menu: &[],
        shortcut: None,
        params,
        enabled: has_timeline,
        journal: true,
        run,
    };
    vec![
        spec(
            "anim.setKey",
            "Add Keyframe",
            r#"{layer?:id (default: active), prop?:"opacity", frame?:n (default: playhead), value?:num (opacity 0..1; default: the current value)} → {layer,prop,frame,value}"#,
            set_key_cmd,
        ),
        spec("anim.deleteKey", "Delete Keyframe", r#"{layer?:id, prop?:"opacity", frame?:n} → {layer,prop,frame}"#, delete_key_cmd),
        spec(
            "anim.clear",
            "Clear Animation",
            r#"{layer?:id, prop?:"opacity"} (removes every key; the layer keeps the value it shows) → {layer,prop}"#,
            clear_cmd,
        ),
        spec("anim.deleteKeys", "Delete Keyframes", r#"{keys:[{layer,prop,frame}]} → {deleted}"#, delete_keys_cmd),
        spec("anim.moveKeys", "Move Keyframes", r#"{keys:[{layer,prop,frame}], delta:frames} → {moved}"#, move_keys_cmd),
        spec(
            "anim.pasteKeys",
            "Paste Keyframes",
            r#"{keys:[{layer,prop,frame,value,out?,in?,hold?}] (as anim.info lists them), frame?:n (where the earliest lands; default: playhead), layer?:id (keys of one layer go here instead)} → {keys:[{layer,prop,frame}]}"#,
            paste_keys_cmd,
        ),
        spec(
            "anim.setEasing",
            "Keyframe Easing",
            r#"{keys:[{layer,prop,frame}], type?:"easyEase"|"easeIn"|"easeOut"|"linear"|"toggleLinear"|"hold"|"custom", out?:[x,y], in?:[x,y]} (custom: the key's outgoing / incoming Bézier handle) → {keys,type}"#,
            easing_cmd,
        ),
        spec("anim.setFps", "Frame Rate", r#"{fps} (keys keep their timing in seconds) → {fps}"#, set_fps_cmd),
        CommandSpec {
            id: "anim.info",
            label: "Animation Info",
            menu: &[],
            shortcut: None,
            params: "{} → {tracks:[{layer,prop,keys:[{frame,value,out,in,hold}]}],current,fps}",
            enabled: |s| s.active().map(|_| ()).ok_or_else(|| "no document".into()),
            journal: false,
            run: info_cmd,
        },
    ]
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    fn session() -> (Session, u64) {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 32, "height": 32, "background": "white"})).unwrap();
        let layer = s.execute("layer.new.layer", json!({})).unwrap()["layer"].as_u64().unwrap();
        s.execute("timeline.create", json!({"duration": 48, "fps": 24.0})).unwrap();
        (s, layer)
    }

    fn opacity(s: &Session, layer: u64) -> f32 {
        s.active().unwrap().doc.layer(photocraft_doc::LayerId(layer)).unwrap().opacity
    }

    /// A tiny square on its own layer, for pose tests.
    fn square(s: &mut Session) -> u64 {
        let id = s.execute("layer.new.layer", json!({})).unwrap()["layer"].as_u64().unwrap();
        s.edit("fill", |doc, _| {
            let photocraft_doc::LayerContent::Raster(surf) = &mut doc.layer_mut(photocraft_doc::LayerId(id)).unwrap().content else { panic!() };
            let fmt = surf.format();
            let r = photocraft_geom::Rect::new(4, 4, 8, 8);
            let px: Vec<f32> = (0..16).flat_map(|_| photocraft_raster::from_rgba(&fmt, [1.0, 0.0, 0.0, 1.0])).collect();
            surf.write_region(r, &px);
            Ok(())
        })
        .unwrap();
        id
    }

    /// An exported video stood still when the moving layer had an effect: the frame kept the first
    /// frame's effect render.
    #[test]
    fn exported_frames_move_a_layer_that_has_an_effect() {
        let (mut s, _) = session();
        let l = square(&mut s);
        for (frame, x) in [(0, 6.0), (20, 26.0)] {
            s.execute("anim.setKey", json!({"layer": l, "prop": "x", "frame": frame, "value": x})).unwrap();
        }
        s.execute("filter.blur.gaussianBlur", json!({"layer": l, "radius": 1})).unwrap();
        let base = crate::cmd::hr_export_cmds::snapshot(&s).unwrap();
        let shown = |frame: usize| {
            let mut doc = base.clone();
            doc.timeline.as_mut().unwrap().current = frame;
            super::apply_plain(&mut doc);
            let layer = doc.layer(photocraft_doc::LayerId(l)).unwrap();
            let b = layer.effects.live.as_ref().unwrap().cache.as_ref().unwrap().content_bounds();
            f64::from(b.x0 + b.x1) / 2.0
        };
        assert!((shown(0) - 6.0).abs() < 1.5, "{}", shown(0));
        assert!((shown(20) - 26.0).abs() < 1.5, "{}", shown(20));
    }

    #[test]
    fn pasted_keys_land_at_the_playhead_with_their_easing() {
        let (mut s, a) = session();
        for (frame, v) in [(4, 0.2), (10, 0.8)] {
            s.execute("anim.setKey", json!({"layer": a, "prop": "opacity", "frame": frame, "value": v})).unwrap();
        }
        s.execute("anim.setEasing", json!({"keys": [{"layer": a, "prop": "opacity", "frame": 4}], "type": "hold"})).unwrap();
        let info = s.execute("anim.info", json!({})).unwrap();
        let mut keys = info["tracks"][0]["keys"].as_array().unwrap().clone();
        for k in &mut keys {
            (k["layer"], k["prop"]) = (json!(a), json!("opacity"));
        }
        s.execute("timeline.setFrame", json!({"frame": 20})).unwrap();
        s.execute("anim.pasteKeys", json!({ "keys": keys })).unwrap();
        let frames = |s: &Session, l: u64| -> Vec<(u32, bool)> {
            let t = s.active().unwrap().doc.timeline.clone().unwrap();
            t.hr_tracks.iter().filter(|t| t.layer.0 == l).flat_map(|t| t.keys.iter().map(|k| (k.frame, k.hold))).collect()
        };
        assert_eq!(frames(&s, a), [(4, true), (10, false), (20, true), (26, false)]);
        let b = s.execute("layer.new.layer", json!({})).unwrap()["layer"].as_u64().unwrap();
        s.execute("anim.pasteKeys", json!({ "keys": keys, "layer": b, "frame": 0 })).unwrap();
        assert_eq!(frames(&s, b), [(0, true), (6, false)]);
        for bad in [json!({}), json!({"keys": []}), json!({"keys": [{"layer": a}]}), json!({"keys": [{"layer": 999_999, "prop": "opacity", "frame": 0, "value": 1}]})] {
            assert!(s.execute("anim.pasteKeys", bad.clone()).is_err(), "{bad}");
        }
    }

    /// Auto Key and the onion skin together left every earlier drawing at 25 % for good.
    #[test]
    fn auto_key_never_keys_the_onion_skin() {
        use photocraft_doc::hr_anim;
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 32, "height": 32, "background": "transparent"})).unwrap();
        s.execute("timeline.create", json!({"duration": 12, "fps": 12.0})).unwrap();
        s.execute("anim.newFrameLayer", json!({})).unwrap();
        s.execute("timeline.setFrame", json!({"frame": 4})).unwrap();
        s.execute("anim.drawing", json!({"auto": true})).unwrap();
        let before = (*s.active().unwrap().doc).clone();
        let mut doc = before.clone();
        hr_anim::apply_with(&mut doc, true);
        let ids = hr_anim::drawing_ids(&doc);
        assert_eq!(ids.len(), 2);
        assert!(ids.iter().any(|id| doc.layer(*id).unwrap().opacity < 1.0), "the drawing before shows faintly");
        super::key_changes(&before, &mut doc, true, true);
        assert!(doc.timeline.as_ref().unwrap().hr_tracks.is_empty(), "the onion skin is no change to key");
        let plain = hr_anim::without_onion(&doc).unwrap();
        for id in &ids {
            assert_eq!(plain.layer(*id).unwrap().opacity, 1.0);
        }
        assert_eq!(ids.iter().filter(|id| plain.layer(**id).unwrap().visible).count(), 1);
        // A file where it was keyed before the fix plays right again.
        for id in &ids {
            super::set_key(doc.timeline.as_mut().unwrap(), *id, hr_anim::HrProp::Opacity, 0, 0.25);
        }
        hr_anim::apply_with(&mut doc, false);
        assert!(ids.iter().all(|id| doc.layer(*id).unwrap().opacity == 1.0));
    }

    #[test]
    fn keys_animate_opacity_as_the_playhead_moves() {
        let (mut s, l) = session();
        s.execute("anim.setKey", json!({"layer": l, "frame": 0, "value": 0.0})).unwrap();
        s.execute("anim.setKey", json!({"layer": l, "frame": 20, "value": 1.0})).unwrap();
        s.execute("timeline.setFrame", json!({"frame": 10})).unwrap();
        let mid = opacity(&s, l);
        assert!(mid > 0.0 && mid < 1.0, "{mid}");
        s.execute("timeline.setFrame", json!({"frame": 30})).unwrap();
        assert_eq!(opacity(&s, l), 1.0);
    }

    #[test]
    fn changing_an_animated_value_keys_it_at_the_playhead() {
        let (mut s, l) = session();
        s.execute("anim.setKey", json!({"layer": l, "frame": 0, "value": 1.0})).unwrap();
        s.execute("timeline.setFrame", json!({"frame": 12})).unwrap();
        s.execute("layer.setProps", json!({"layer": l, "opacity": 0.25})).unwrap();
        let info = s.execute("anim.info", json!({})).unwrap();
        let frames: Vec<u64> = info["tracks"][0]["keys"].as_array().unwrap().iter().map(|k| k["frame"].as_u64().unwrap()).collect();
        assert_eq!(frames, [0, 12]);
        s.execute("timeline.setFrame", json!({"frame": 0})).unwrap();
        assert_eq!(opacity(&s, l), 1.0, "frame 0 keeps its key");
    }

    /// fork(animation): any Effect's number animates, not only Lens Flare's (UPSTREAM.md › Keyframes for every Effect).
    #[test]
    fn a_blur_radius_animates_as_the_playhead_moves() {
        let (mut s, l) = session();
        s.execute("filter.blur.gaussianBlur", json!({"layer": l, "radius": 3})).unwrap();
        let radius = |s: &Session| {
            let layer = s.active().unwrap().doc.layer(photocraft_doc::LayerId(l)).unwrap();
            layer.filter_stack().unwrap().smart_filters[0].params.clone()
        };
        let stage = radius(&s)["__hrId"].as_u64().expect("live stage");
        let slot = photocraft_doc::hr_anim_params::slot_of("/radius");
        let layer = s.active().unwrap().doc.layer(photocraft_doc::LayerId(l)).unwrap();
        assert!(photocraft_doc::hr_anim::fx_slots(layer).contains(&(stage, slot)));
        let prop = format!("fx:{stage}:{slot}");
        s.execute("anim.setKey", json!({"layer": l, "prop": prop, "frame": 0, "value": 2.0})).unwrap();
        s.execute("anim.setKey", json!({"layer": l, "prop": prop, "frame": 20, "value": 10.0})).unwrap();
        s.execute("timeline.setFrame", json!({"frame": 10})).unwrap();
        let mid = radius(&s)["radius"].as_f64().unwrap();
        assert!(mid > 2.0 && mid < 10.0, "{mid}");
        s.execute("timeline.setFrame", json!({"frame": 20})).unwrap();
        assert!((radius(&s)["radius"].as_f64().unwrap() - 10.0).abs() < 1e-6);
    }

    #[test]
    fn deleting_the_last_key_leaves_the_value_static() {
        let (mut s, l) = session();
        s.execute("anim.setKey", json!({"layer": l, "frame": 5, "value": 0.5})).unwrap();
        s.execute("anim.deleteKey", json!({"layer": l, "frame": 5})).unwrap();
        assert_eq!(s.execute("anim.info", json!({})).unwrap()["tracks"].as_array().unwrap().len(), 0);
        s.execute("layer.setProps", json!({"layer": l, "opacity": 0.3})).unwrap();
        assert_eq!(s.execute("anim.info", json!({})).unwrap()["tracks"].as_array().unwrap().len(), 0, "no auto key without Auto Key");
    }

    #[test]
    fn bad_params_are_errors_not_panics() {
        let (mut s, l) = session();
        for (cmd, p) in [
            ("anim.setKey", json!({"layer": l, "prop": "nope"})),
            ("anim.setKey", json!({"layer": l, "frame": -1})),
            ("anim.setKey", json!({"layer": l, "value": "x"})),
            ("anim.deleteKey", json!({"layer": l, "frame": 3})),
            ("anim.moveKeys", json!({"keys": [{"layer": l, "prop": "opacity", "frame": 9}], "delta": 2})),
            ("anim.moveKeys", json!({"keys": [], "delta": i64::MAX})),
            ("anim.setEasing", json!({"keys": "x"})),
            ("anim.setEasing", json!({"keys": [], "type": "bouncy"})),
            ("anim.setFps", json!({"fps": 0})),
        ] {
            assert!(s.execute(cmd, p.clone()).is_err(), "{cmd} {p}");
        }
    }

    #[test]
    fn a_locked_layer_keeps_playing_but_takes_no_new_keys() {
        let (mut s, l) = session();
        s.execute("anim.setKey", json!({"layer": l, "frame": 0, "value": 0.0})).unwrap();
        s.execute("anim.setKey", json!({"layer": l, "frame": 20, "value": 1.0})).unwrap();
        s.execute("layer.setProps", json!({"layer": l, "locks": {"all": true}})).unwrap();
        assert!(s.execute("anim.setKey", json!({"layer": l, "frame": 10})).is_err());
        assert!(s.execute("anim.deleteKey", json!({"layer": l, "frame": 20})).is_err());
        s.execute("timeline.setFrame", json!({"frame": 20})).unwrap();
        assert_eq!(opacity(&s, l), 1.0, "the animation still plays");
    }

    #[test]
    fn move_and_easing_change_the_keys() {
        let (mut s, l) = session();
        s.execute("anim.setKey", json!({"layer": l, "frame": 0, "value": 0.0})).unwrap();
        s.execute("anim.setKey", json!({"layer": l, "frame": 10, "value": 1.0})).unwrap();
        s.execute("anim.moveKeys", json!({"keys": [{"layer": l, "prop": "opacity", "frame": 10}], "delta": 10})).unwrap();
        s.execute("anim.setEasing", json!({"keys": [{"layer": l, "prop": "opacity", "frame": 0}], "type": "hold"})).unwrap();
        s.execute("timeline.setFrame", json!({"frame": 15})).unwrap();
        assert_eq!(opacity(&s, l), 0.0, "held until frame 20");
        s.execute("anim.setFps", json!({"fps": 48.0})).unwrap();
        let info = s.execute("anim.info", json!({})).unwrap();
        assert_eq!(info["tracks"][0]["keys"][1]["frame"], 40, "same time at twice the rate");
    }

    /// Keyed position and rotation move and turn the pixels between keys, from the original.
    #[test]
    fn position_and_rotation_animate_a_pixel_layer() {
        let (mut s, layer) = session();
        s.execute("edit.fillForeground", json!({})).unwrap();
        let x0 = s.execute("anim.setKey", json!({"layer": layer, "prop": "x", "frame": 0})).unwrap()["value"].as_f64().unwrap();
        s.execute("anim.setKey", json!({"layer": layer, "prop": "x", "frame": 10, "value": x0 + 20.0})).unwrap();
        s.execute("anim.setKey", json!({"layer": layer, "prop": "rotation", "frame": 0, "value": 0.0})).unwrap();
        s.execute("anim.setKey", json!({"layer": layer, "prop": "rotation", "frame": 10, "value": 90.0})).unwrap();
        s.execute("timeline.setFrame", json!({"frame": 5})).unwrap();
        let l = s.active().unwrap().doc.layer(photocraft_doc::LayerId(layer)).unwrap().clone();
        let pose = photocraft_doc::hr_anim::pose(&l);
        assert!(pose[0] > x0 + 1.0 && pose[0] < x0 + 19.0, "{pose:?}");
        assert!(pose[3] > 1.0 && pose[3] < 89.0, "{pose:?}");
        s.execute("timeline.setFrame", json!({"frame": 10})).unwrap();
        let l = s.active().unwrap().doc.layer(photocraft_doc::LayerId(layer)).unwrap().clone();
        let pose = photocraft_doc::hr_anim::pose(&l);
        assert!((pose[0] - (x0 + 20.0)).abs() < 0.01 && (pose[3] - 90.0).abs() < 0.01, "{pose:?}");
        // An empty layer has nothing to move.
        let empty = s.execute("layer.new.layer", json!({})).unwrap()["layer"].as_u64().unwrap();
        assert!(s.execute("anim.setKey", json!({"layer": empty, "prop": "scale"})).is_err());
    }

    /// A vector shape moves and scales by being transformed: it stays a shape.
    #[test]
    fn a_shape_animates_position_and_scale() {
        let (mut s, _) = session();
        let shape = s.execute("shape.create", json!({"kind": "rect", "rect": [4, 4, 8, 8], "fill": "#ff8800"})).unwrap()["layer"].as_u64().unwrap();
        let x0 = s.execute("anim.setKey", json!({"layer": shape, "prop": "x", "frame": 0})).unwrap()["value"].as_f64().unwrap();
        s.execute("anim.setKey", json!({"layer": shape, "prop": "x", "frame": 10, "value": x0 + 10.0})).unwrap();
        s.execute("anim.setKey", json!({"layer": shape, "prop": "scale", "frame": 0, "value": 100.0})).unwrap();
        s.execute("anim.setKey", json!({"layer": shape, "prop": "scale", "frame": 10, "value": 200.0})).unwrap();
        let width = |s: &crate::Session| photocraft_doc::hr_anim::content_box(s.active().unwrap().doc.layer(photocraft_doc::LayerId(shape)).unwrap()).width();
        s.execute("timeline.setFrame", json!({"frame": 0})).unwrap();
        let w0 = width(&s);
        s.execute("timeline.setFrame", json!({"frame": 10})).unwrap();
        let l = s.active().unwrap().doc.layer(photocraft_doc::LayerId(shape)).unwrap().clone();
        assert!(matches!(l.content, photocraft_doc::LayerContent::Shape(_)));
        assert!(width(&s) > w0 + 4, "{} {w0}", width(&s));
        let p = photocraft_doc::hr_anim::pose(&l);
        assert!((p[0] - (x0 + 10.0)).abs() < 0.01, "{p:?}");
        // Back at frame 0 it is where it started.
        s.execute("timeline.setFrame", json!({"frame": 0})).unwrap();
        assert!(width(&s).abs_diff(w0) <= 1);
    }

    /// fork(animation): Free Transform of an animated shape keys its new Scale and Rotation at the
    /// playhead, and the next frame keeps them instead of putting the old pose back.
    #[test]
    fn free_transform_keys_scale_and_rotation_of_a_shape() {
        let (mut s, _) = session();
        let shape = s.execute("shape.create", json!({"kind": "rect", "rect": [8, 8, 8, 8], "fill": "#ff8800"})).unwrap()["layer"].as_u64().unwrap();
        s.execute("anim.setKey", json!({"layer": shape, "prop": "scale", "frame": 0, "value": 100.0})).unwrap();
        s.execute("anim.setKey", json!({"layer": shape, "prop": "rotation", "frame": 0, "value": 0.0})).unwrap();
        s.execute("timeline.setFrame", json!({"frame": 10})).unwrap();
        s.execute("edit.transform", json!({"layers": [shape], "scaleX": 200.0, "scaleY": 200.0, "rotate": 30.0})).unwrap();
        let pose = |s: &crate::Session| photocraft_doc::hr_anim::pose(s.active().unwrap().doc.layer(photocraft_doc::LayerId(shape)).unwrap());
        let p = pose(&s);
        assert!(p[2] > 150.0, "scale grew: {p:?}");
        assert!(p[3].abs() > 10.0, "it turned: {p:?}");
        // Off the frame and back: the keyed pose comes back, halfway is in between.
        s.execute("timeline.setFrame", json!({"frame": 0})).unwrap();
        assert!((pose(&s)[2] - 100.0).abs() < 1.0);
        s.execute("timeline.setFrame", json!({"frame": 10})).unwrap();
        let back = pose(&s);
        assert!((back[2] - p[2]).abs() < 1.0 && (back[3] - p[3]).abs() < 1.0, "{back:?} vs {p:?}");
    }
}
