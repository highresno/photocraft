//! fork: Drawing layers for frame-by-frame drawing (UPSTREAM.md › Animation mode). A Drawing layer is
//! a marked group; each child is one drawing with a cell (first frame, length) in its XMP, shown
//! only on the frames its cell covers (`photocraft_doc::hr_anim::apply`). Painting asks
//! [`drawing`] for the drawing to paint: with Auto Key on, a frame without its own drawing gets a
//! new empty one (the drawing before it ends there); with it off, the drawing you see is edited.

use photocraft_doc::hr_anim::{cell, cell_covers, copies_drawings, is_frames, mark_frames, mark_frames_copying, set_cell};
use photocraft_doc::{Document, Layer, LayerId};
use serde_json::{Value, json};

use crate::commands::CommandSpec;
use crate::{EngineError, Result, Session};

/// Most cells one command changes, bounding hostile input.
const MAX_CELLS: usize = 100_000;

fn bad(cmd: &str, msg: impl Into<String>) -> EngineError {
    EngineError::BadParams { cmd: cmd.into(), msg: msg.into() }
}

fn has_timeline(s: &Session) -> std::result::Result<(), String> {
    match s.active() {
        Some(d) if d.doc.timeline.is_some() => Ok(()),
        Some(_) => Err("no timeline (switch to Animation mode first)".into()),
        None => Err("no document".into()),
    }
}

fn current(doc: &Document) -> u32 {
    doc.timeline.as_ref().map_or(0, |t| u32::try_from(t.current).unwrap_or(u32::MAX))
}

fn work_end(doc: &Document) -> u32 {
    doc.timeline.as_ref().map_or(1, |t| u32::try_from(t.work_end.max(t.current + 1)).unwrap_or(u32::MAX))
}

/// The Drawing layer `id` is, or holds `id` as a drawing.
pub fn frames_of(doc: &Document, id: LayerId) -> Option<LayerId> {
    let l = doc.layer(id)?;
    if is_frames(l) {
        return Some(id);
    }
    let path = doc.path_of(id)?;
    let parent = doc.layer_at(path.get(..path.len().checked_sub(1)?)?)?;
    is_frames(parent).then_some(parent.id)
}

fn cells(doc: &Document, group: LayerId) -> Vec<(LayerId, (u32, u32))> {
    doc.layer(group).and_then(Layer::children).map(|ch| ch.iter().filter_map(|d| cell(d).map(|c| (d.id, c))).collect()).unwrap_or_default()
}

fn unlocked(cmd: &str, doc: &Document, id: LayerId) -> Result<()> {
    crate::hr_lock_guard::refuse_if_locked(cmd, doc, id)
}

/// A new empty drawing in `group` at `start` for `len` frames, on top of its drawings.
fn add_drawing(doc: &mut Document, group: LayerId, start: u32, len: u32) -> Option<LayerId> {
    let n = cells(doc, group).len() + 1;
    let mut d = Layer::raster(format!("Drawing {n}"), doc.pixel_format());
    set_cell(&mut d, start, len);
    let id = d.id;
    doc.layer_mut(group)?.children_mut()?.push(d);
    Some(id)
}

/// Make room for the cells in `keep` inside `group`: other cells they overlap are trimmed, and
/// removed when covered whole.
fn resolve(doc: &mut Document, group: LayerId, keep: &[LayerId]) {
    let kept: Vec<(u32, u32)> = cells(doc, group).into_iter().filter(|(id, _)| keep.contains(id)).map(|(_, c)| c).collect();
    let Some(ch) = doc.layer_mut(group).and_then(Layer::children_mut) else { return };
    let mut gone = Vec::new();
    for d in ch.iter_mut().filter(|d| !keep.contains(&d.id)) {
        let Some((mut s, mut l)) = cell(d) else { continue };
        for &(ks, kl) in &kept {
            let (e, ke) = (s.saturating_add(l), ks.saturating_add(kl));
            if ke <= s || ks >= e {
                continue;
            }
            if ks > s {
                l = ks - s;
            } else if ke < e {
                l = e - ke;
                s = ke;
            } else {
                l = 0;
                break;
            }
        }
        if l == 0 {
            gone.push(d.id);
        } else {
            set_cell(d, s, l);
        }
    }
    ch.retain(|d| !gone.contains(&d.id));
}

/// The drawing to paint at the playhead in the Drawing layer of `layer` (see the module docs).
fn drawing_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "anim.drawing";
    let auto = p.get("auto").and_then(Value::as_bool).unwrap_or(false);
    let explicit = crate::commands::explicit_layer(s, p)?;
    let st = s.active().ok_or(EngineError::NoDocument)?;
    let target = explicit.or(st.active_layer).ok_or_else(|| bad(CMD, "no layer"))?;
    let doc = st.doc.clone();
    let doc = &*doc;
    let group = frames_of(doc, target).ok_or_else(|| bad(CMD, "the layer is not drawn per frame (turn on Draw per Frame first)"))?;
    let f = current(doc);
    let all = cells(doc, group);
    let covering = all.iter().find(|(_, c)| cell_covers(*c, f)).copied();
    if let Some((id, (start, _))) = covering
        && (!auto || start == f)
    {
        s.set_active_layer(Some(id));
        return Ok(json!({"layer": id.0, "created": false}));
    }
    unlocked(CMD, doc, group)?;
    let next = all.iter().map(|(_, (st, _))| *st).filter(|st| *st > f).min();
    let id = s.edit("New Drawing", |doc, active| {
        let len = match covering {
            Some((_, (cs, cl))) => cs.saturating_add(cl) - f,
            None => next.unwrap_or_else(|| work_end(doc)).saturating_sub(f).max(1),
        };
        if let Some((cid, (cs, _))) = covering
            && let Some(d) = doc.layer_mut(cid)
        {
            set_cell(d, cs, f - cs);
        }
        let id = add_drawing(doc, group, f, len).ok_or_else(|| bad(CMD, "could not add a drawing"))?;
        // The new drawing keeps the mask of the one it follows; a picture's also its pixels.
        let copy = doc.layer(group).is_some_and(copies_drawings);
        if let Some(prev) = covering.or_else(|| all.iter().filter(|(_, (cs, _))| *cs < f).max_by_key(|(_, (cs, _))| *cs).copied())
            && let Some((content, mask)) = doc.layer(prev.0).map(|l| (l.content.clone(), l.mask.clone()))
            && let Some(d) = doc.layer_mut(id)
        {
            if copy {
                d.content = content;
            }
            d.mask = mask;
        }
        crate::cmd::hr_anim_cmds::apply(doc);
        *active = Some(id);
        Ok(id)
    })?;
    Ok(json!({"layer": id.0, "created": true}))
}

fn new_frame_layer(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "anim.newFrameLayer";
    let name = p.get("name").and_then(Value::as_str).map(|n| n.chars().take(255).collect::<String>());
    let above = s.active().and_then(|st| st.active_layer);
    let id = s.edit("New Drawing Layer", |doc, active| {
        let n = name.unwrap_or_else(|| doc.next_layer_name("Drawing Layer"));
        let mut g = Layer::group(n, Vec::new());
        g.blend = photocraft_doc::BlendMode::PassThrough;
        mark_frames(&mut g);
        let gid = g.id;
        // Beside the active layer, or above the Drawing layer it is a drawing of.
        let anchor = above.map(|a| frames_of(doc, a).unwrap_or(a));
        doc.insert_above(anchor, g);
        let f = current(doc);
        let len = work_end(doc).saturating_sub(f).max(1);
        let d = add_drawing(doc, gid, f, len).ok_or_else(|| bad(CMD, "could not add a drawing"))?;
        crate::cmd::hr_anim_cmds::apply(doc);
        *active = Some(d);
        Ok(gid)
    })?;
    Ok(json!({ "layer": id.0 }))
}

/// Turn a pixel layer into a Drawing layer: its pixels become the first drawing, shown on every
/// frame, and each new drawing starts as a copy of the one before, so you draw changes per frame.
fn draw_per_frame(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "anim.drawPerFrame";
    let explicit = crate::commands::explicit_layer(s, p)?;
    let st = s.active().ok_or(EngineError::NoDocument)?;
    let id = explicit.or(st.active_layer).ok_or_else(|| bad(CMD, "no layer"))?;
    let l = st.doc.layer(id).ok_or_else(|| bad(CMD, format!("no layer {}", id.0)))?;
    let group = frames_of(&st.doc, id);
    let on = p.get("on").and_then(Value::as_bool).unwrap_or(group.is_none());
    if let Some(g) = group {
        return if on { Ok(json!({"layer": g.0, "on": true})) } else { stop_per_frame(s, g) };
    }
    if !on {
        return Ok(json!({"layer": id.0, "on": false}));
    }
    if !matches!(l.content, photocraft_doc::LayerContent::Raster(_)) || l.is_group() || l.video.is_some() || frames_of(&st.doc, id).is_some() {
        return Err(bad(CMD, "only a pixel layer can be drawn per frame"));
    }
    unlocked(CMD, &st.doc, id)?;
    let has_pixels = matches!(&l.content, photocraft_doc::LayerContent::Raster(r) if r.tile_count() > 0);
    let gid = s.edit("Draw per Frame", |doc, active| {
        if doc.timeline.is_none() {
            doc.timeline = Some(photocraft_doc::Timeline::new(120, 24.0));
        }
        let len = doc.timeline.as_ref().map_or(1, |t| u32::try_from(t.duration).unwrap_or(u32::MAX)).max(1);
        let name = doc.layer(id).map(|l| l.name.clone()).unwrap_or_default();
        let mut g = Layer::group(name, Vec::new());
        g.blend = photocraft_doc::BlendMode::PassThrough;
        // A picture: new drawings start as a copy, so you draw changes onto it. An empty layer:
        // new drawings start empty, with the onion skin to trace.
        if has_pixels {
            mark_frames_copying(&mut g);
        } else {
            mark_frames(&mut g);
        }
        let gid = g.id;
        doc.insert_above(Some(id), g);
        let mut d = doc.remove(id).ok_or_else(|| bad(CMD, "could not move the layer"))?;
        // Opacity belongs to the Drawing layer: the timeline owns its drawings' opacity.
        if let Some(g) = doc.layer_mut(gid) {
            g.opacity = d.opacity;
            g.visible = d.visible;
        }
        d.opacity = 1.0;
        d.visible = true;
        d.name = "Drawing 1".into();
        // Its mask becomes the first drawing's (the layer shows the playhead drawing's mask).
        if let Some(m) = d.mask.as_mut() {
            m.enabled = false;
        }
        set_cell(&mut d, 0, len);
        doc.layer_mut(gid).and_then(Layer::children_mut).ok_or_else(|| bad(CMD, "could not make the group"))?.push(d);
        crate::cmd::hr_anim_cmds::apply(doc);
        *active = Some(id);
        Ok(gid)
    })?;
    Ok(json!({ "layer": gid.0, "drawing": id.0, "on": true }))
}

/// Back to a normal layer: the drawing at the playhead (or the first) takes the layer's place, with
/// its name, opacity and visibility; the other drawings go (Undo brings them back).
fn stop_per_frame(s: &mut Session, group: LayerId) -> Result<Value> {
    const CMD: &str = "anim.drawPerFrame";
    let st = s.active().ok_or(EngineError::NoDocument)?;
    unlocked(CMD, &st.doc, group)?;
    let f = current(&st.doc);
    let all = cells(&st.doc, group);
    let keep = all.iter().find(|(_, c)| cell_covers(*c, f)).or(all.first()).map(|(id, _)| *id);
    s.edit("Stop Drawing per Frame", |doc, active| {
        let g = doc.layer(group).cloned().ok_or_else(|| bad(CMD, "no layer"))?;
        let mut l = keep.and_then(|k| doc.layer(k).cloned()).unwrap_or_else(|| Layer::raster(g.name.clone(), doc.pixel_format()));
        l.name = g.name.clone();
        l.opacity = g.opacity;
        l.visible = g.visible;
        l.mask = g.mask.clone();
        l.xmp = None;
        let id = l.id;
        doc.insert_above(Some(group), l);
        doc.remove(group);
        *active = Some(id);
        Ok(json!({"layer": id.0, "on": false}))
    })
}

/// One parsed cell: (frame layer, drawing, start, len).
type CellParam = (LayerId, LayerId, u32, Option<u32>);

/// `[{layer, start, len?}]` → (drawing, start, len), each a drawing of an unlocked Drawing layer.
fn cell_params(cmd: &str, p: &Value, doc: &Document, need_len: bool) -> Result<Vec<CellParam>> {
    let list = p.get("cells").and_then(Value::as_array).ok_or_else(|| bad(cmd, "need `cells`: [{layer, start, len}]"))?;
    if list.len() > MAX_CELLS {
        return Err(bad(cmd, format!("at most {MAX_CELLS} cells")));
    }
    let mut out = Vec::with_capacity(list.len());
    for c in list {
        let id = c.get("layer").and_then(Value::as_u64).map(LayerId).ok_or_else(|| bad(cmd, "each cell needs a `layer` id"))?;
        let start =
            c.get("start").and_then(Value::as_u64).and_then(|v| u32::try_from(v).ok()).ok_or_else(|| bad(cmd, "each cell needs a whole-number `start`"))?;
        let len = match c.get("len") {
            None | Some(Value::Null) if !need_len => None,
            v => Some(
                v.and_then(Value::as_u64)
                    .and_then(|v| u32::try_from(v).ok())
                    .filter(|l| *l >= 1)
                    .ok_or_else(|| bad(cmd, "`len` must be a whole number ≥ 1"))?,
            ),
        };
        let l = doc.layer(id).ok_or_else(|| bad(cmd, format!("no layer {}", id.0)))?;
        let group = frames_of(doc, id)
            .filter(|g| *g != id && cell(l).is_some())
            .ok_or_else(|| bad(cmd, format!("layer {} is not a drawing of a layer drawn per frame", id.0)))?;
        unlocked(cmd, doc, group)?;
        out.push((group, id, start, len));
    }
    Ok(out)
}

/// fork: Mask per Frame cells go through the same commands (`hr_mask_frames_cmds`): split them
/// off `cells` as (cell, start, len?), leaving the drawings' params.
fn split_mask_cells(cmd: &str, p: &Value, doc: &Document) -> Result<(Value, Vec<(u64, u32, Option<u32>)>)> {
    let Some(list) = p.get("cells").and_then(Value::as_array) else { return Ok((p.clone(), Vec::new())) };
    if list.len() > MAX_CELLS {
        return Err(bad(cmd, format!("at most {MAX_CELLS} cells")));
    }
    let mut rest = Vec::new();
    let mut masks = Vec::new();
    for c in list {
        match c.get("layer").and_then(Value::as_u64) {
            Some(id) if crate::cmd::hr_mask_frames_cmds::is_mask_cell(doc, id) => {
                let start = c
                    .get("start")
                    .and_then(Value::as_u64)
                    .and_then(|v| u32::try_from(v).ok())
                    .ok_or_else(|| bad(cmd, "each cell needs a whole-number `start`"))?;
                let len = match c.get("len") {
                    None | Some(Value::Null) => None,
                    Some(v) => {
                        Some(v.as_u64().and_then(|v| u32::try_from(v).ok()).filter(|l| *l >= 1).ok_or_else(|| bad(cmd, "`len` must be a whole number ≥ 1"))?)
                    }
                };
                masks.push((id, start, len));
            }
            _ => rest.push(c.clone()),
        }
    }
    Ok((json!({ "cells": rest }), masks))
}

fn set_cells(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "anim.setCells";
    s.edit("Change Drawing Timing", |doc, _| {
        let (p, masks) = split_mask_cells(CMD, p, doc)?;
        let masks = crate::cmd::hr_mask_frames_cmds::set_cells(CMD, doc, &masks, false)?;
        if !masks.is_empty() && p["cells"].as_array().is_some_and(Vec::is_empty) {
            crate::cmd::hr_anim_cmds::apply(doc);
            return Ok(json!({"cells": masks.len()}));
        }
        let p = &p;
        let list = cell_params(CMD, p, doc, false)?;
        for (_, id, start, len) in &list {
            if let Some(d) = doc.layer_mut(*id) {
                let len = len.or_else(|| cell(d).map(|c| c.1)).unwrap_or(1);
                set_cell(d, *start, len);
            }
        }
        let mut groups: Vec<LayerId> = list.iter().map(|c| c.0).collect();
        groups.dedup();
        let keep: Vec<LayerId> = list.iter().map(|c| c.1).collect();
        for g in groups {
            resolve(doc, g, &keep);
        }
        crate::cmd::hr_anim_cmds::apply(doc);
        Ok(json!({"cells": list.len()}))
    })
}

fn copy_cells(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "anim.copyCells";
    s.edit("Copy Drawings", |doc, _| {
        let (p, masks) = split_mask_cells(CMD, p, doc)?;
        let masks = crate::cmd::hr_mask_frames_cmds::set_cells(CMD, doc, &masks, true)?;
        if !masks.is_empty() && p["cells"].as_array().is_some_and(Vec::is_empty) {
            crate::cmd::hr_anim_cmds::apply(doc);
            return Ok(json!({"layers": masks}));
        }
        let p = &p;
        let list = cell_params(CMD, p, doc, false)?;
        let mut keep = Vec::new();
        let mut groups = Vec::new();
        for (g, id, start, len) in &list {
            let Some(src) = doc.layer(*id) else { continue };
            let mut copy = src.duplicate();
            let len = len.or_else(|| cell(src).map(|c| c.1)).unwrap_or(1);
            set_cell(&mut copy, *start, len);
            keep.push(copy.id);
            if let Some(ch) = doc.layer_mut(*g).and_then(Layer::children_mut) {
                ch.push(copy);
            }
            if !groups.contains(g) {
                groups.push(*g);
            }
        }
        for g in groups {
            resolve(doc, g, &keep);
        }
        crate::cmd::hr_anim_cmds::apply(doc);
        Ok(json!({"layers": keep.iter().map(|l| l.0).collect::<Vec<_>>()}))
    })
}

fn delete_cells(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "anim.deleteCells";
    let ids: Vec<LayerId> = p
        .get("layers")
        .and_then(Value::as_array)
        .ok_or_else(|| bad(CMD, "need `layers`: [ids]"))?
        .iter()
        .filter_map(Value::as_u64)
        .map(LayerId)
        .take(MAX_CELLS)
        .collect();
    s.edit("Delete Drawings", |doc, active| {
        let mut n = crate::cmd::hr_mask_frames_cmds::delete_cells(CMD, doc, &ids.iter().map(|i| i.0).collect::<Vec<_>>())?;
        if n > 0 {
            crate::cmd::hr_anim_cmds::apply(doc);
        }
        for id in &ids {
            let Some(g) = frames_of(doc, *id).filter(|g| g != id) else { continue };
            unlocked(CMD, doc, g)?;
            if let Some(ch) = doc.layer_mut(g).and_then(Layer::children_mut) {
                let before = ch.len();
                ch.retain(|d| d.id != *id);
                n += before - ch.len();
            }
            if *active == Some(*id) {
                *active = Some(g);
            }
        }
        if n == 0 {
            return Err(bad(CMD, "no drawings of a layer drawn per frame"));
        }
        Ok(json!({ "deleted": n }))
    })
}

pub fn specs() -> Vec<CommandSpec> {
    let doc = |s: &Session| s.active().map(|_| ()).ok_or_else(|| "no document".to_string());
    vec![
        CommandSpec {
            id: "anim.newFrameLayer",
            label: "New Drawing Layer",
            menu: &[],
            shortcut: None,
            params: "{name?} → {layer}: a Drawing layer for frame-by-frame drawing, with one drawing at the playhead",
            enabled: has_timeline,
            journal: true,
            run: new_frame_layer,
        },
        CommandSpec {
            id: "anim.drawPerFrame",
            label: "Draw per Frame",
            menu: &[],
            shortcut: None,
            params: "{layer?, on?} → {layer, on}: switch drawing per frame on a layer (toggles without `on`). On: its pixels are the first drawing, held until the next; a picture's new drawings start as a copy. Off: the drawing at the playhead becomes the layer",
            enabled: doc,
            journal: true,
            run: draw_per_frame,
        },
        CommandSpec {
            id: "anim.drawing",
            label: "Drawing at Playhead",
            menu: &[],
            shortcut: None,
            params: "{layer?, auto?:false} → {layer, created}: the drawing to paint at the playhead (auto: a new one unless one starts here)",
            enabled: has_timeline,
            journal: true,
            run: drawing_cmd,
        },
        CommandSpec {
            id: "anim.setCells",
            label: "Change Drawing Timing",
            menu: &[],
            shortcut: None,
            params: "{cells:[{layer, start, len?}]} → {cells}: overlapped drawings are trimmed",
            enabled: doc,
            journal: true,
            run: set_cells,
        },
        CommandSpec {
            id: "anim.copyCells",
            label: "Copy Drawings",
            menu: &[],
            shortcut: None,
            params: "{cells:[{layer, start, len?}]} → {layers}",
            enabled: doc,
            journal: true,
            run: copy_cells,
        },
        CommandSpec {
            id: "anim.deleteCells",
            label: "Delete Drawings",
            menu: &[],
            shortcut: None,
            params: "{layers:[ids]} → {deleted}",
            enabled: doc,
            journal: true,
            run: delete_cells,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> Session {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 32, "height": 32})).unwrap();
        s.execute("timeline.create", json!({"duration": 24, "fps": 24.0})).unwrap();
        s
    }

    fn drawings(s: &Session, g: u64) -> Vec<(u64, (u32, u32))> {
        cells(&s.active().unwrap().doc, LayerId(g)).into_iter().map(|(id, c)| (id.0, c)).collect()
    }

    #[test]
    fn auto_key_gives_a_frame_its_own_drawing_and_ends_the_one_before() {
        let mut s = session();
        let g = s.execute("anim.newFrameLayer", json!({})).unwrap()["layer"].as_u64().unwrap();
        assert_eq!(drawings(&s, g).len(), 1);
        s.execute("timeline.setFrame", json!({"frame": 5})).unwrap();
        // Auto Key off: the drawing you see.
        let r = s.execute("anim.drawing", json!({"layer": g})).unwrap();
        assert_eq!(r["created"], json!(false));
        let r = s.execute("anim.drawing", json!({"layer": g, "auto": true})).unwrap();
        assert_eq!(r["created"], json!(true));
        let d = drawings(&s, g);
        assert_eq!(d.len(), 2);
        assert!(d.iter().any(|(_, c)| *c == (0, 5)) && d.iter().any(|(_, c)| c.0 == 5));
        // Only the new drawing shows at frame 5, only the first at frame 2.
        let doc = &s.active().unwrap().doc;
        let shown: Vec<bool> = doc.layer(LayerId(g)).unwrap().children().unwrap().iter().map(|l| l.visible).collect();
        assert_eq!(shown.iter().filter(|v| **v).count(), 1);
    }

    #[test]
    fn moving_a_cell_over_another_trims_it() {
        let mut s = session();
        let g = s.execute("anim.newFrameLayer", json!({})).unwrap()["layer"].as_u64().unwrap();
        s.execute("timeline.setFrame", json!({"frame": 10})).unwrap();
        let new = s.execute("anim.drawing", json!({"layer": g, "auto": true})).unwrap()["layer"].as_u64().unwrap();
        s.execute("anim.setCells", json!({"cells": [{"layer": new, "start": 4, "len": 3}]})).unwrap();
        let d = drawings(&s, g);
        assert!(d.contains(&(new, (4, 3))));
        assert!(d.iter().any(|(id, c)| *id != new && *c == (0, 4)), "{d:?}");
    }

    #[test]
    fn bad_cells_are_refused() {
        let mut s = session();
        for p in [json!({}), json!({"cells": [{"layer": 999_999, "start": 0}]}), json!({"cells": [{"layer": 1, "start": -1}]})] {
            assert!(s.execute("anim.setCells", p).is_err());
        }
        assert!(s.execute("anim.drawing", json!({})).is_err());
    }

    #[test]
    fn a_picture_becomes_a_drawing_layer_whose_new_drawings_copy_it() {
        let mut s = session();
        s.execute("layer.new.layer", json!({})).unwrap();
        s.execute("edit.fillForeground", json!({})).unwrap();
        let pic = s.active().unwrap().active_layer.unwrap().0;
        let g = s.execute("anim.drawPerFrame", json!({})).unwrap()["layer"].as_u64().unwrap();
        assert_eq!(drawings(&s, g).iter().map(|d| d.0).collect::<Vec<_>>(), vec![pic]);
        s.execute("timeline.setFrame", json!({"frame": 3})).unwrap();
        let new = s.execute("anim.drawing", json!({"layer": g, "auto": true})).unwrap()["layer"].as_u64().unwrap();
        let doc = &s.active().unwrap().doc;
        let has_pixels = |id: u64| matches!(&doc.layer(LayerId(id)).unwrap().content, photocraft_doc::LayerContent::Raster(r) if r.tile_count() > 0);
        assert!(new != pic && has_pixels(new));
        // Off again: one normal layer, the drawing at the playhead.
        let back = s.execute("anim.drawPerFrame", json!({"layer": pic, "on": false})).unwrap()["layer"].as_u64().unwrap();
        let doc = &s.active().unwrap().doc;
        assert!(doc.layer(LayerId(g)).is_none() && cell(doc.layer(LayerId(back)).unwrap()).is_none());
    }

    /// A mask painted on a layer drawn per frame stays with the drawing at the playhead.
    #[test]
    fn each_drawing_keeps_its_own_mask() {
        let mut s = session();
        s.execute("layer.new.layer", json!({})).unwrap();
        s.execute("edit.fillForeground", json!({})).unwrap();
        let g = s.execute("anim.drawPerFrame", json!({})).unwrap()["layer"].as_u64().unwrap();
        s.execute("layer.select", json!({"layer": g})).unwrap();
        s.execute("timeline.setFrame", json!({"frame": 4})).unwrap();
        s.execute("anim.drawing", json!({"layer": g, "auto": true})).unwrap();
        s.execute("layer.select", json!({"layer": g})).unwrap();
        s.execute("layer.layerMask.hideAll", json!({})).unwrap();
        let mask_on = |s: &Session| s.active().unwrap().doc.layer(LayerId(g)).unwrap().mask.is_some();
        assert!(mask_on(&s));
        s.execute("timeline.setFrame", json!({"frame": 1})).unwrap();
        assert!(!mask_on(&s), "frame 1's drawing has no mask");
        s.execute("timeline.setFrame", json!({"frame": 6})).unwrap();
        assert!(mask_on(&s), "frame 4's drawing keeps its mask");
    }

    /// Moving the playhead reports where the frame's drawing changed, so the canvas redraws it.
    #[test]
    fn a_frame_change_reports_what_it_repainted() {
        let mut s = session();
        s.execute("layer.new.layer", json!({})).unwrap();
        let g = s.execute("anim.drawPerFrame", json!({})).unwrap()["layer"].as_u64().unwrap();
        s.execute("anim.drawing", json!({"layer": g})).unwrap();
        s.execute("paint.stroke", json!({"points": [[4, 4], [8, 8]], "size": 4, "color": "#ff0000"})).unwrap();
        s.execute("timeline.setFrame", json!({"frame": 6})).unwrap();
        s.execute("anim.drawing", json!({"layer": g, "auto": true})).unwrap();
        s.execute("paint.stroke", json!({"points": [[24, 24], [28, 28]], "size": 4, "color": "#0000ff"})).unwrap();
        // Back to frame 1: the first drawing returns, the second goes, far from the last stroke.
        s.execute("timeline.setFrame", json!({"frame": 1})).unwrap();
        let d = s.active().unwrap().last_damage;
        assert!(d.is_none_or(|r| r.contains(5, 5) && r.contains(26, 26)), "{d:?}");
    }
}
