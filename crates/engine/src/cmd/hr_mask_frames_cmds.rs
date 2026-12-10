//! fork: Mask per Frame (UPSTREAM.md › Animation mode). The mask button on a timeline row switches
//! a layer's mask to one mask per frame span, on every layer kind that has a layer mask
//! (`photocraft_doc::hr_mask_frames`). Painting the mask with Auto Key on gives the playhead's
//! frame its own mask (a copy of the one before it), like drawings on a layer drawn per frame.
//! The cells move, stretch, copy and delete through the same `anim.*Cells` commands as drawings.

use photocraft_doc::hr_anim::is_frames;
use photocraft_doc::hr_mask_frames::{HrMaskCell, is_on, owner_of, resolve, shown};
use photocraft_doc::{Document, Layer, LayerId};
use serde_json::{Value, json};

use crate::commands::CommandSpec;
use crate::{EngineError, Result, Session};

fn bad(cmd: &str, msg: impl Into<String>) -> EngineError {
    EngineError::BadParams { cmd: cmd.into(), msg: msg.into() }
}

fn current(doc: &Document) -> u32 {
    doc.timeline.as_ref().map_or(0, |t| u32::try_from(t.current).unwrap_or(u32::MAX))
}

fn duration(doc: &Document) -> u32 {
    doc.timeline.as_ref().map_or(1, |t| u32::try_from(t.duration).unwrap_or(u32::MAX)).max(1)
}

fn target(cmd: &str, s: &mut Session, p: &Value) -> Result<LayerId> {
    let explicit = crate::commands::explicit_layer(s, p)?;
    let st = s.active().ok_or(EngineError::NoDocument)?;
    explicit.or(st.active_layer).ok_or_else(|| bad(cmd, "no layer"))
}

/// Whether `l` can draw its mask per frame: it has a layer mask and is not drawn per frame
/// (whose drawings keep their own masks) or one of its drawings.
pub fn can_mask_per_frame(doc: &Document, l: &Layer) -> bool {
    l.mask.is_some() && !is_frames(l) && crate::cmd::hr_frames_cmds::frames_of(doc, l.id).is_none()
}

/// `{layer?, on?}`: switch Mask per Frame (toggles without `on`). On: the mask becomes the first
/// cell, on every frame. Off: the mask at the playhead stays, the others go (Undo brings them).
fn mask_per_frame(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "anim.maskPerFrame";
    let id = target(CMD, s, p)?;
    let st = s.active().ok_or(EngineError::NoDocument)?;
    let l = st.doc.layer(id).ok_or_else(|| bad(CMD, format!("no layer {}", id.0)))?;
    let was = is_on(l);
    let on = p.get("on").and_then(Value::as_bool).unwrap_or(!was);
    if on == was {
        return Ok(json!({"layer": id.0, "on": on}));
    }
    if on && !can_mask_per_frame(&st.doc, l) {
        return Err(bad(CMD, "the layer needs a layer mask (a layer drawn per frame keeps a mask per drawing already)"));
    }
    crate::hr_lock_guard::refuse_if_locked(CMD, &st.doc, id)?;
    s.edit(if on { "Mask per Frame" } else { "Stop Mask per Frame" }, |doc, _| {
        if doc.timeline.is_none() {
            doc.timeline = Some(photocraft_doc::Timeline::new(120, 24.0));
        }
        let len = duration(doc);
        let l = doc.layer_mut(id).ok_or_else(|| bad(CMD, "no layer"))?;
        l.hr_mask_frames = if on { vec![HrMaskCell::new(0, len, l.mask.clone())] } else { Vec::new() };
        Ok(json!({"layer": id.0, "on": on}))
    })
}

/// `{layer?, auto?}`: the mask to paint at the playhead. With `auto`, a frame whose mask starts
/// earlier gets its own (a copy of the mask shown), which runs until the next one.
fn mask_drawing(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "anim.maskDrawing";
    let auto = p.get("auto").and_then(Value::as_bool).unwrap_or(false);
    let id = target(CMD, s, p)?;
    let st = s.active().ok_or(EngineError::NoDocument)?;
    let l = st.doc.layer(id).ok_or_else(|| bad(CMD, format!("no layer {}", id.0)))?;
    if !is_on(l) {
        return Err(bad(CMD, "the layer has no Mask per Frame"));
    }
    let f = current(&st.doc);
    let covering = l.hr_mask_frames.iter().find(|c| c.covers(f));
    if !auto || covering.is_some_and(|c| c.start == f) {
        return Ok(json!({"layer": id.0, "created": false}));
    }
    crate::hr_lock_guard::refuse_if_locked(CMD, &st.doc, id)?;
    s.edit("New Mask Drawing", |doc, _| {
        let end_all = duration(doc);
        let l = doc.layer_mut(id).ok_or_else(|| bad(CMD, "no layer"))?;
        let mask = l.mask.clone();
        let cells = &mut l.hr_mask_frames;
        let end = match cells.iter_mut().find(|c| c.covers(f)) {
            Some(c) => {
                let end = c.end();
                c.len = f - c.start;
                end
            }
            None => cells.iter().map(|c| c.start).filter(|st| *st > f).min().unwrap_or(end_all.max(f + 1)),
        };
        let cell = HrMaskCell::new(f, end.saturating_sub(f).max(1), mask);
        let new = cell.id;
        cells.push(cell);
        resolve(cells, &[new]);
        Ok(json!({"layer": id.0, "created": true, "cell": new}))
    })
}

// ---------------------------------------------------------------------------------------------
// The anim.*Cells commands on mask cells (called by hr_frames_cmds for ids that are mask cells).

/// Whether `id` names a mask cell.
pub fn is_mask_cell(doc: &Document, id: u64) -> bool {
    owner_of(doc, id).is_some()
}

/// Move or stretch mask cells: `(cell, start, len?)`.
pub(crate) fn set_cells(cmd: &str, doc: &mut Document, list: &[(u64, u32, Option<u32>)], copy: bool) -> Result<Vec<u64>> {
    let mut keep: Vec<(LayerId, u64)> = Vec::new();
    for &(cid, start, len) in list {
        let owner = owner_of(doc, cid).ok_or_else(|| bad(cmd, format!("no mask cell {cid}")))?;
        crate::hr_lock_guard::refuse_if_locked(cmd, doc, owner)?;
        let l = doc.layer_mut(owner).ok_or_else(|| bad(cmd, "no layer"))?;
        let Some(c) = l.hr_mask_frames.iter_mut().find(|c| c.id == cid) else { continue };
        let len = len.unwrap_or(c.len);
        if copy {
            let n = HrMaskCell::new(start, len, c.mask.clone());
            keep.push((owner, n.id));
            l.hr_mask_frames.push(n);
        } else {
            c.start = start;
            c.len = len.max(1);
            keep.push((owner, cid));
        }
    }
    let ids: Vec<u64> = keep.iter().map(|k| k.1).collect();
    let mut owners: Vec<LayerId> = keep.iter().map(|k| k.0).collect();
    owners.dedup();
    for o in owners {
        if let Some(l) = doc.layer_mut(o) {
            resolve(&mut l.hr_mask_frames, &ids);
        }
    }
    Ok(ids)
}

/// Delete mask cells. The last one of a layer stays (turn Mask per Frame off to drop it).
pub(crate) fn delete_cells(cmd: &str, doc: &mut Document, ids: &[u64]) -> Result<usize> {
    let mut n = 0;
    for &cid in ids {
        let Some(owner) = owner_of(doc, cid) else { continue };
        crate::hr_lock_guard::refuse_if_locked(cmd, doc, owner)?;
        let Some(l) = doc.layer_mut(owner) else { continue };
        if l.hr_mask_frames.len() > 1 {
            l.hr_mask_frames.retain(|c| c.id != cid);
            n += 1;
        }
    }
    Ok(n)
}

/// The mask cell shown at the playhead on `layer`, for the timeline.
pub fn shown_cell(doc: &Document, layer: &Layer) -> Option<u64> {
    shown(&layer.hr_mask_frames, current(doc)).and_then(|i| layer.hr_mask_frames.get(i)).map(|c| c.id)
}

pub fn specs() -> Vec<CommandSpec> {
    let doc = |s: &Session| s.active().map(|_| ()).ok_or_else(|| "no document".to_string());
    vec![
        CommandSpec {
            id: "anim.maskPerFrame",
            label: "Mask per Frame",
            menu: &[],
            shortcut: None,
            params: "{layer?, on?} → {layer, on}: draw a layer's mask per frame (toggles without `on`); any layer kind with a layer mask",
            enabled: doc,
            journal: true,
            run: mask_per_frame,
        },
        CommandSpec {
            id: "anim.maskDrawing",
            label: "Mask at Playhead",
            menu: &[],
            shortcut: None,
            params: "{layer?, auto?:false} → {layer, created, cell?}: the mask to paint at the playhead (auto: the frame gets its own unless one starts here)",
            enabled: doc,
            journal: true,
            run: mask_drawing,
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

    fn masks(s: &Session, l: u64) -> Vec<(u32, u32, bool)> {
        s.active().unwrap().doc.layer(LayerId(l)).unwrap().hr_mask_frames.iter().map(|c| (c.start, c.len, c.mask.is_some())).collect()
    }

    #[test]
    fn auto_key_gives_the_frame_its_own_mask_and_the_playhead_shows_it() {
        let mut s = session();
        s.execute("layer.new.layer", json!({})).unwrap();
        let l = s.active().unwrap().active_layer.unwrap().0;
        s.execute("layer.layerMask.hideAll", json!({})).unwrap();
        s.execute("anim.maskPerFrame", json!({"layer": l, "on": true})).unwrap();
        assert_eq!(masks(&s, l), vec![(0, 24, true)]);
        s.execute("timeline.setFrame", json!({"frame": 5})).unwrap();
        let r = s.execute("anim.maskDrawing", json!({"layer": l, "auto": true})).unwrap();
        assert_eq!(r["created"], json!(true));
        assert_eq!(masks(&s, l), vec![(0, 5, true), (5, 19, true)]);
        // Deleting the mask at frame 5 belongs to frame 5's cell only.
        s.execute("layer.select", json!({"layer": l})).unwrap();
        s.execute("layer.layerMask.delete", json!({})).unwrap();
        assert_eq!(masks(&s, l), vec![(0, 5, true), (5, 19, false)]);
        s.execute("timeline.setFrame", json!({"frame": 1})).unwrap();
        assert!(s.active().unwrap().doc.layer(LayerId(l)).unwrap().mask.is_some(), "frame 1 keeps its mask");
    }

    #[test]
    fn mask_cells_move_through_the_drawing_cell_commands() {
        let mut s = session();
        s.execute("layer.new.layer", json!({})).unwrap();
        let l = s.active().unwrap().active_layer.unwrap().0;
        s.execute("layer.layerMask.hideAll", json!({})).unwrap();
        s.execute("anim.maskPerFrame", json!({"layer": l, "on": true})).unwrap();
        s.execute("timeline.setFrame", json!({"frame": 10})).unwrap();
        let c = s.execute("anim.maskDrawing", json!({"layer": l, "auto": true})).unwrap()["cell"].as_u64().unwrap();
        s.execute("anim.setCells", json!({"cells": [{"layer": c, "start": 4, "len": 3}]})).unwrap();
        assert!(masks(&s, l).contains(&(4, 3, true)));
        s.execute("anim.deleteCells", json!({"layers": [c]})).unwrap();
        assert_eq!(masks(&s, l), vec![(0, 4, true)], "the first cell was trimmed by the moved one");
    }

    #[test]
    fn a_layer_without_a_mask_is_refused() {
        let mut s = session();
        s.execute("layer.new.layer", json!({})).unwrap();
        assert!(s.execute("anim.maskPerFrame", json!({"on": true})).is_err());
        assert!(s.execute("anim.maskDrawing", json!({"auto": true})).is_err());
    }
}
