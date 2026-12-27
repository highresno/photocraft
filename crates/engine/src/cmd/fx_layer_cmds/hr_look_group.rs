//! fork(live-effects): Looks (UPSTREAM.md › Looks)
//!
//! A Look is a named group of effects in a layer's Effects list, shown as one row with its own
//! list under it and saved to the Looks library as one. In the stack it is a row of its own
//! ([`LOOK`], params `{"name": …}`) right above its effects, and each of those carries the Look's
//! stage id under [`LOOK_OF`]. Everything else about the effects stays as it is (settings, order,
//! vector effects), so every feature that works on an effect works inside a Look.
//!
//! - [`tidy`] keeps the group whole after any edit: an effect belongs to the Look right above it
//!   while it carries a mark, so a duplicated or moved Look takes its effects along, and an effect
//!   without one ends the Look. Looks don't nest.
//! - Hiding the Look hides its effects (their own eye is kept under [`LOOK_HID`] and comes back
//!   when the Look shows again).
//! - The Look's own opacity and blend mode mix its whole result over the pixels before it
//!   (`smart_cmds::rendering`, [`mixes`]).

use std::collections::HashMap;

use photocraft_color::BlendMode;
use photocraft_doc::{Layer, LayerContent, LayerId, SmartFilter, SmartObject};
use serde_json::{Value, json};

use super::{refresh_stack, stage_id, takes_effect_stack, tidy_stages};
use crate::commands::CommandSpec;
use crate::{EngineError, Result, Session};

/// The command id of a Look's own row (and of the command that adds an empty one).
pub const LOOK: &str = photocraft_doc::LOOK_STAGE;
/// Params key on an effect inside a Look: the Look's stage id.
pub const LOOK_OF: &str = "__hrLook";
/// Params key on an effect of a hidden Look: its own eye while the Look hides it.
pub const LOOK_HID: &str = "__hrLookHid";
pub const GROUP: &str = "layer.liveEffects.groupLook";
pub const UNGROUP: &str = "layer.liveEffects.ungroupLook";
pub const LEAVE: &str = "layer.liveEffects.leaveLook";
pub const INSERT: &str = "layer.liveEffects.insertLook";
pub const RENAME: &str = "layer.liveEffects.renameLook";
pub const EXPORT: &str = "layer.liveEffects.lookJson";
pub const DUPLICATE: &str = "layer.liveEffects.duplicateLook";
pub const JOIN: &str = "layer.liveEffects.joinLook";
/// The version written into a saved Look.
pub const FILE_VERSION: u64 = 1;
/// Most effects one Look may hold (a saved file is hostile input).
pub const MAX_EFFECTS: usize = 64;

/// Whether `f` is a Look's own row.
pub fn is_look(f: &SmartFilter) -> bool {
    f.command == LOOK
}

/// The stage id of the Look effect `f` is in.
pub fn look_of(f: &SmartFilter) -> Option<u64> {
    f.params.get(LOOK_OF).and_then(Value::as_u64)
}

/// A Look row's name.
pub fn look_name(f: &SmartFilter) -> String {
    f.params.get("name").and_then(Value::as_str).filter(|n| !n.trim().is_empty()).unwrap_or("Look").to_string()
}

/// The effects of the Look at row `header` of `filters`: the rows right below it (lower indices).
pub fn children(filters: &[SmartFilter], header: usize) -> std::ops::Range<usize> {
    let Some(id) = filters.get(header).filter(|f| is_look(f)).and_then(stage_id) else { return header..header };
    let mut lo = header;
    while lo > 0 && filters.get(lo - 1).is_some_and(|f| !is_look(f) && look_of(f) == Some(id)) {
        lo -= 1;
    }
    lo..header
}

/// The Look row that effect `i` of `filters` is in.
pub fn owner(filters: &[SmartFilter], i: usize) -> Option<usize> {
    let id = look_of(filters.get(i)?)?;
    let mut k = i + 1;
    while let Some(f) = filters.get(k) {
        if is_look(f) {
            return (stage_id(f) == Some(id)).then_some(k);
        }
        if look_of(f) != Some(id) {
            return None;
        }
        k += 1;
    }
    None
}

/// Rows `rows` widened by whole Looks: a Look row brings its effects (what a move, copy,
/// duplicate or delete of a Look acts on).
pub fn with_children(filters: &[SmartFilter], rows: &[usize]) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    for &r in rows {
        out.extend(children(filters, r));
        out.push(r);
    }
    out.retain(|r| *r < filters.len());
    out.sort_unstable();
    out.dedup();
    out
}

fn set(f: &mut SmartFilter, key: &str, v: Value) -> bool {
    if !f.params.is_object() {
        f.params = json!({});
    }
    match f.params.as_object_mut() {
        Some(o) if o.get(key) != Some(&v) => {
            o.insert(key.into(), v);
            true
        }
        _ => false,
    }
}

fn unset(f: &mut SmartFilter, key: &str) -> Option<Value> {
    f.params.as_object_mut()?.remove(key)
}

/// Keep every Look of `sm` whole (see the module docs). With `apply` false only reports whether
/// anything would change. Run after stage ids are given (`tidy_stages`).
pub(crate) fn tidy(sm: &mut SmartObject, apply: bool) -> bool {
    let n = sm.smart_filters.len();
    let heads: std::collections::HashSet<u64> = sm.smart_filters.iter().filter(|f| is_look(f)).filter_map(stage_id).collect();
    let mut owner: Vec<Option<(u64, bool)>> = vec![None; n];
    for h in (0..n).rev() {
        let Some(f) = sm.smart_filters.get(h).filter(|f| is_look(f)) else { continue };
        let (Some(id), shown) = (stage_id(f), f.visible) else { continue };
        // Down to the lowest marked effect before another Look (its row, or an effect marked with its
        // id): unmarked effects in between join (one moved into the Look).
        let mut lowest = h;
        let mut k = h;
        while k > 0 {
            let Some(c) = sm.smart_filters.get(k - 1) else { break };
            if is_look(c) || owner.get(k - 1).is_some_and(Option::is_some) {
                break;
            }
            match look_of(c) {
                Some(m) if m != id && heads.contains(&m) => break,
                Some(_) => lowest = k - 1,
                None => {}
            }
            k -= 1;
        }
        for o in owner.iter_mut().take(h).skip(lowest) {
            *o = Some((id, shown));
        }
    }
    let mut changed = false;
    for (f, own) in sm.smart_filters.iter_mut().zip(owner) {
        if is_look(f) {
            changed |= f.params.get(LOOK_OF).is_some() || f.params.get(LOOK_HID).is_some();
            if apply {
                unset(f, LOOK_OF);
                unset(f, LOOK_HID);
            }
            continue;
        }
        let hid = f.params.get(LOOK_HID).and_then(Value::as_bool);
        match own {
            Some((id, shown)) => {
                changed |= look_of(f) != Some(id);
                if apply {
                    set(f, LOOK_OF, json!(id));
                }
                match (shown, hid) {
                    // The Look hides its effects; their own eyes wait under LOOK_HID.
                    (false, None) => {
                        changed = true;
                        if apply {
                            set(f, LOOK_HID, json!(f.visible));
                            f.visible = false;
                        }
                    }
                    // Shown by hand while the Look hides it: it shows once the Look does.
                    (false, Some(_)) if f.visible => {
                        changed = true;
                        if apply {
                            set(f, LOOK_HID, json!(true));
                            f.visible = false;
                        }
                    }
                    (true, Some(own)) => {
                        changed = true;
                        if apply {
                            unset(f, LOOK_HID);
                            f.visible = own;
                        }
                    }
                    _ => {}
                }
            }
            None => {
                changed |= f.params.get(LOOK_OF).is_some() || hid.is_some();
                if apply {
                    unset(f, LOOK_OF);
                    if let Some(own) = unset(f, LOOK_HID).and_then(|v| v.as_bool()) {
                        f.visible = own;
                    }
                }
            }
        }
    }
    changed
}

/// Whether `sm`'s Looks need [`tidy`].
pub(crate) fn untidy(sm: &SmartObject) -> bool {
    sm.smart_filters.iter().any(|f| is_look(f) || f.params.get(LOOK_OF).is_some() || f.params.get(LOOK_HID).is_some()) && tidy(&mut sm.clone(), false)
}

/// The shown Looks of `sm` that mix their result (opacity under 100 % or a blend mode), as
/// positions in `filters` (the pixel stages the render runs, in order): first and last effect,
/// and the Look's blend and opacity.
pub(crate) fn mixes(sm: &SmartObject, filters: &[&SmartFilter]) -> Vec<(usize, usize, BlendMode, f32)> {
    let heads: HashMap<u64, (BlendMode, f32)> = sm
        .smart_filters
        .iter()
        .filter(|f| is_look(f) && f.visible && (f.blend != BlendMode::Normal || f.opacity < 1.0))
        .filter_map(|f| Some((stage_id(f)?, (f.blend, if f.opacity.is_finite() { f.opacity.clamp(0.0, 1.0) } else { 1.0 }))))
        .collect();
    if heads.is_empty() {
        return Vec::new();
    }
    let mut spans: Vec<(u64, usize, usize)> = Vec::new();
    for (i, f) in filters.iter().enumerate() {
        let Some(id) = look_of(f).filter(|id| heads.contains_key(id)) else { continue };
        match spans.last_mut() {
            Some((last, _, end)) if *last == id && *end + 1 == i => *end = i,
            _ => spans.push((id, i, i)),
        }
    }
    spans.into_iter().filter_map(|(id, a, b)| heads.get(&id).map(|(m, o)| (a, b, *m, *o))).collect()
}

/// A Look as saved in the library: `{"version", "name", "blend", "opacity", "effects": [...]}`,
/// each effect `{"command", "params", "blend", "opacity", "visible"}` without the fork's ids.
pub fn look_json(filters: &[SmartFilter], header: usize) -> Option<Value> {
    let h = filters.get(header).filter(|f| is_look(f))?;
    let effects: Vec<Value> = filters
        .get(children(filters, header))?
        .iter()
        .rev()
        .map(|f| {
            let mut params = f.params.clone();
            let own = f.params.get(LOOK_HID).and_then(Value::as_bool).unwrap_or(f.visible);
            if let Some(o) = params.as_object_mut() {
                o.remove(super::STAGE_ID);
                o.remove(LOOK_OF);
                o.remove(LOOK_HID);
            }
            json!({"command": f.command, "params": params, "blend": f.blend, "opacity": f.opacity, "visible": own})
        })
        .collect();
    Some(json!({"version": FILE_VERSION, "name": look_name(h), "blend": h.blend, "opacity": h.opacity, "effects": effects}))
}

/// The stages of saved Look `look` (top first in the file): the Look row last, its effects below
/// it. Unknown commands are kept (they show as effects PhotoCraft doesn't have). `Err` on a
/// malformed Look.
pub fn look_stages(look: &Value) -> Result<Vec<SmartFilter>> {
    let bad = |m: &str| EngineError::Other(format!("not a Look: {m}"));
    let effects = look.get("effects").and_then(Value::as_array).ok_or_else(|| bad("no `effects` list"))?;
    if effects.len() > MAX_EFFECTS {
        return Err(bad("too many effects"));
    }
    let blend = |v: Option<&Value>| v.and_then(|b| serde_json::from_value::<BlendMode>(b.clone()).ok()).unwrap_or(BlendMode::Normal);
    let opacity = |v: Option<&Value>| v.and_then(Value::as_f64).map_or(1.0, |o| if o.is_finite() { o.clamp(0.0, 1.0) as f32 } else { 1.0 });
    let mut out = Vec::with_capacity(effects.len() + 1);
    for e in effects.iter().rev() {
        let command = e.get("command").and_then(Value::as_str).filter(|c| !c.is_empty() && c.len() < 200).ok_or_else(|| bad("an effect has no command"))?;
        if command == LOOK {
            continue; // Looks don't nest: a Look inside one brings its effects only.
        }
        let mut params = e.get("params").cloned().filter(Value::is_object).unwrap_or_else(|| json!({}));
        if let Some(o) = params.as_object_mut() {
            o.remove(super::STAGE_ID);
            o.remove(LOOK_HID);
            o.insert(LOOK_OF.into(), json!(0));
        }
        out.push(SmartFilter {
            command: command.to_string(),
            params,
            blend: blend(e.get("blend")),
            opacity: opacity(e.get("opacity")),
            visible: e.get("visible").and_then(Value::as_bool).unwrap_or(true),
        });
    }
    let name = look.get("name").and_then(Value::as_str).map(|n| n.chars().take(120).collect::<String>()).unwrap_or_else(|| "Look".into());
    out.push(SmartFilter { command: LOOK.into(), params: json!({"name": name}), blend: blend(look.get("blend")), opacity: opacity(look.get("opacity")), visible: true });
    Ok(out)
}

/// Put `stages` (from [`look_stages`]) on top of layer `l`'s Effects list, made ready (ids,
/// masks, the Look whole). Returns the Look row's index.
pub fn insert_stages(l: &mut Layer, stages: Vec<SmartFilter>) -> Result<usize> {
    if !takes_effect_stack(l) {
        return Err(EngineError::Other("this layer can't take effects".into()));
    }
    let sm = match &mut l.content {
        LayerContent::Smart(sm) => sm,
        _ => l.effects.live.get_or_insert_with(|| Box::new(SmartObject::live())),
    };
    let start = sm.smart_filters.len();
    sm.smart_filters.extend(stages);
    let header = sm.smart_filters.len().saturating_sub(1);
    // Fresh ids first, then the effects join the new Look (they carry a placeholder mark).
    tidy_stages(l);
    if let Some(sm) = l.filter_stack_mut() {
        let id = sm.smart_filters.get(header).and_then(stage_id);
        if let Some(id) = id {
            for f in sm.smart_filters.iter_mut().take(header).skip(start) {
                set(f, LOOK_OF, json!(id));
            }
        }
        tidy(sm, true);
    }
    Ok(header)
}

/// Copy of `doc` with Look `look` on top of layer `id`'s Effects, rendered: what the Looks
/// library shows while a Look is hovered.
pub fn preview(doc: &photocraft_doc::Document, id: LayerId, look: &Value) -> Result<photocraft_doc::Document> {
    let stages = look_stages(look)?;
    let mut out = doc.clone();
    let l = out.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
    insert_stages(l, stages)?;
    refresh_stack(&mut out, id)?;
    // A passing picture, not the document: nothing of it goes to the background renders.
    crate::cmd::hr_live_async::inline(|| crate::fx_layer_cmds::refresh_all(&mut out));
    Ok(out)
}

fn index_param(p: &Value) -> Result<usize> {
    p.get("index").and_then(Value::as_u64).map(|i| i as usize).ok_or_else(|| EngineError::Other("pass `index`".into()))
}

fn stack(s: &Session, id: LayerId) -> Result<&[SmartFilter]> {
    let d = s.active().ok_or(EngineError::NoDocument)?;
    let l = d.doc.layer(id).ok_or(EngineError::NoLayer(id))?;
    Ok(l.filter_stack().map(|sm| sm.smart_filters.as_slice()).unwrap_or(&[]))
}

fn look_at(s: &Session, id: LayerId, index: usize) -> Result<()> {
    if stack(s, id)?.get(index).is_some_and(is_look) { Ok(()) } else { Err(EngineError::Other("no Look at this index".into())) }
}

/// `layer.liveEffects.look`: an empty Look on top of the layer's Effects.
fn new_look(s: &mut Session, p: &Value) -> Result<Value> {
    let id = crate::commands::layer_param(s, p)?;
    let name = p.get("name").and_then(Value::as_str).unwrap_or("Look").to_string();
    let look = json!({"name": name, "effects": []});
    insert(s, id, &look, "Add Look")
}

fn insert(s: &mut Session, id: LayerId, look: &Value, label: &str) -> Result<Value> {
    let stages = look_stages(look)?;
    {
        let l = s.active().and_then(|d| d.doc.layer(id)).ok_or(EngineError::NoLayer(id))?;
        if !takes_effect_stack(l) {
            return Err(EngineError::Other("this layer can't take effects".into()));
        }
    }
    let index = s.edit(label, |doc, _| {
        let l = doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
        let index = insert_stages(l, stages)?;
        refresh_stack(doc, id)?;
        Ok(index)
    })?;
    Ok(json!({"layer": id.0, "index": index}))
}

/// `layer.liveEffects.insertLook`: a saved Look on top of the layer's Effects.
fn insert_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let id = crate::commands::layer_param(s, p)?;
    let look = p.get("look").ok_or_else(|| EngineError::Other("pass `look`".into()))?;
    let name = look.get("name").and_then(Value::as_str).unwrap_or("Look");
    insert(s, id, look, &format!("Insert Look {name}"))
}

/// `layer.liveEffects.groupLook`: the effects at `rows` become one Look where the top one is.
fn group_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let id = crate::commands::layer_param(s, p)?;
    let filters = stack(s, id)?;
    let mut rows: Vec<usize> = p
        .get("rows")
        .and_then(Value::as_array)
        .ok_or_else(|| EngineError::Other("pass `rows`".into()))?
        .iter()
        .filter_map(Value::as_u64)
        .map(|r| r as usize)
        .collect();
    // A Look among them gives its effects (Looks don't nest).
    rows = with_children(filters, &rows).into_iter().filter(|r| filters.get(*r).is_some_and(|f| !is_look(f))).collect();
    if rows.is_empty() || rows.len() > MAX_EFFECTS {
        return Err(EngineError::Other("select effects to group".into()));
    }
    let name = p.get("name").and_then(Value::as_str).unwrap_or("Look").to_string();
    let index = s.edit("Group as Look", |doc, _| {
        let l = doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
        let sm = l.filter_stack_mut().ok_or_else(|| EngineError::Other("no effects".into()))?;
        let top = rows.last().copied().unwrap_or(0);
        // The picked effects, bottom first, leave the list, then come back together where the top one was.
        let mut picked = Vec::with_capacity(rows.len());
        let mut kept = Vec::with_capacity(sm.smart_filters.len());
        for (i, f) in std::mem::take(&mut sm.smart_filters).into_iter().enumerate() {
            if rows.contains(&i) { picked.push(f) } else { kept.push(f) }
        }
        // Ungrouped Looks among the rest lose the picked effects; a Look left empty stays.
        let at = top + 1 - rows.len();
        let mut list = kept;
        let tail = list.split_off(at.min(list.len()));
        for f in &mut picked {
            set(f, LOOK_OF, json!(0));
            if let Some(own) = unset(f, LOOK_HID).and_then(|v| v.as_bool()) {
                f.visible = own;
            }
        }
        let n = picked.len();
        list.extend(picked);
        list.push(SmartFilter { command: LOOK.into(), params: json!({"name": name}), blend: BlendMode::Normal, opacity: 1.0, visible: true });
        list.extend(tail);
        sm.smart_filters = list;
        let header = at + n;
        tidy_stages(l);
        if let Some(sm) = l.filter_stack_mut() {
            if let Some(hid) = sm.smart_filters.get(header).and_then(stage_id) {
                for f in sm.smart_filters.iter_mut().skip(at).take(n) {
                    set(f, LOOK_OF, json!(hid));
                }
            }
            tidy(sm, true);
        }
        refresh_stack(doc, id)?;
        Ok(header)
    })?;
    Ok(json!({"layer": id.0, "index": index}))
}

/// `layer.liveEffects.ungroupLook`: the Look's effects stay where they are, loose; its row goes.
fn ungroup_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let id = crate::commands::layer_param(s, p)?;
    let index = index_param(p)?;
    look_at(s, id, index)?;
    s.edit("Ungroup Look", |doc, _| {
        let l = doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
        let sm = l.filter_stack_mut().ok_or_else(|| EngineError::Other("no effects".into()))?;
        let kids = children(&sm.smart_filters, index);
        for f in sm.smart_filters.get_mut(kids).into_iter().flatten() {
            unset(f, LOOK_OF);
            if let Some(own) = unset(f, LOOK_HID).and_then(|v| v.as_bool()) {
                f.visible = own;
            }
        }
        if index < sm.smart_filters.len() {
            sm.smart_filters.remove(index);
        }
        tidy_stages(l);
        refresh_stack(doc, id)?;
        Ok(())
    })?;
    Ok(json!({"layer": id.0}))
}

/// `layer.liveEffects.leaveLook`: effect `index` leaves its Look and sits right above it.
fn leave_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let id = crate::commands::layer_param(s, p)?;
    let index = index_param(p)?;
    let header = owner(stack(s, id)?, index).ok_or_else(|| EngineError::Other("that effect isn't in a Look".into()))?;
    let at = s.edit("Remove from Look", |doc, _| {
        let l = doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
        let sm = l.filter_stack_mut().ok_or_else(|| EngineError::Other("no effects".into()))?;
        if index >= sm.smart_filters.len() {
            return Err(EngineError::Other("no effect at this index".into()));
        }
        let mut f = sm.smart_filters.remove(index);
        unset(&mut f, LOOK_OF);
        if let Some(own) = unset(&mut f, LOOK_HID).and_then(|v| v.as_bool()) {
            f.visible = own;
        }
        // The Look row moved down by one; the effect goes right above it.
        let at = header.min(sm.smart_filters.len());
        sm.smart_filters.insert(at, f);
        tidy_stages(l);
        refresh_stack(doc, id)?;
        Ok(at)
    })?;
    Ok(json!({"layer": id.0, "index": at}))
}

/// `layer.liveEffects.duplicateLook`: a copy of the Look and its effects right above it.
fn duplicate_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let id = crate::commands::layer_param(s, p)?;
    let index = index_param(p)?;
    look_at(s, id, index)?;
    let at = s.edit("Duplicate Look", |doc, _| {
        let l = doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
        let sm = l.filter_stack_mut().ok_or_else(|| EngineError::Other("no effects".into()))?;
        let kids = children(&sm.smart_filters, index);
        let mut copy: Vec<SmartFilter> = sm.smart_filters.get(kids.start..=index).map(<[SmartFilter]>::to_vec).unwrap_or_default();
        for f in copy.iter_mut().filter(|f| !is_look(f)) {
            set(f, LOOK_OF, json!(0)); // the copy's own Look claims them (tidy)
        }
        let at = index + copy.len();
        let tail = sm.smart_filters.split_off((index + 1).min(sm.smart_filters.len()));
        sm.smart_filters.extend(copy);
        sm.smart_filters.extend(tail);
        tidy_stages(l);
        refresh_stack(doc, id)?;
        Ok(at)
    })?;
    Ok(json!({"layer": id.0, "index": at}))
}

/// `layer.liveEffects.joinLook`: effect `index` goes into the Look at row `look`, at the top of its effects.
fn join_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let id = crate::commands::layer_param(s, p)?;
    let index = index_param(p)?;
    let head = p.get("look").and_then(Value::as_u64).map(|i| i as usize).ok_or_else(|| EngineError::Other("pass `look`".into()))?;
    look_at(s, id, head)?;
    if stack(s, id)?.get(index).is_none_or(is_look) {
        return Err(EngineError::Other("no effect at this index".into()));
    }
    let at = s.edit("Add to Look", |doc, _| {
        let l = doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
        let sm = l.filter_stack_mut().ok_or_else(|| EngineError::Other("no effects".into()))?;
        let mut f = sm.smart_filters.remove(index);
        if let Some(own) = unset(&mut f, LOOK_HID).and_then(|v| v.as_bool()) {
            f.visible = own;
        }
        set(&mut f, LOOK_OF, json!(0));
        // The Look's row is one lower when the effect came from below it; the effect goes right under it.
        let head = if index < head { head - 1 } else { head };
        let at = head.min(sm.smart_filters.len());
        sm.smart_filters.insert(at, f);
        tidy_stages(l);
        refresh_stack(doc, id)?;
        Ok(at)
    })?;
    Ok(json!({"layer": id.0, "index": at}))
}

/// `layer.liveEffects.renameLook`.
fn rename_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let id = crate::commands::layer_param(s, p)?;
    let index = index_param(p)?;
    look_at(s, id, index)?;
    let name: String = p.get("name").and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty()).ok_or_else(|| EngineError::Other("pass `name`".into()))?.chars().take(120).collect();
    s.edit("Rename Look", |doc, _| {
        let f = doc.layer_mut(id).and_then(|l| l.filter_stack_mut()).and_then(|sm| sm.smart_filters.get_mut(index)).ok_or(EngineError::NoLayer(id))?;
        set(f, "name", json!(name));
        Ok(())
    })?;
    Ok(json!({"layer": id.0, "index": index}))
}

/// `layer.liveEffects.lookJson`: the Look at `index` as the library saves it.
fn export_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let id = crate::commands::layer_param(s, p)?;
    let index = index_param(p)?;
    look_json(stack(s, id)?, index).ok_or_else(|| EngineError::Other("no Look at this index".into()))
}

fn has_layer(s: &Session) -> std::result::Result<(), String> {
    let d = s.active().ok_or("no document open")?;
    let l = d.active_layer.and_then(|id| d.doc.layer(id)).ok_or("no layer selected")?;
    if takes_effect_stack(l) { Ok(()) } else { Err("this layer can't take effects".into()) }
}

fn has_effects(s: &Session) -> std::result::Result<(), String> {
    let d = s.active().ok_or("no document open")?;
    let l = d.active_layer.and_then(|id| d.doc.layer(id)).ok_or("no layer selected")?;
    if l.filter_stack().is_some_and(|sm| !sm.smart_filters.is_empty()) { Ok(()) } else { Err("the layer has no effects".into()) }
}

/// The Look commands.
pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: LOOK,
            label: "New Look",
            menu: &[],
            shortcut: None,
            params: r#"{"layer":id?,"name":str?} (an empty Look on top of the layer's Effects: a named group of effects, shown and saved as one)"#,
            enabled: has_layer,
            run: new_look,
            journal: true,
        },
        CommandSpec {
            id: GROUP,
            label: "Group as Look",
            menu: &[],
            shortcut: None,
            params: r#"{"layer":id?,"rows":[u32],"name":str?} (the effects at these Effects rows become one Look where the top one is; a Look among them gives its effects) → {layer,index}"#,
            enabled: has_effects,
            run: group_cmd,
            journal: true,
        },
        CommandSpec {
            id: UNGROUP,
            label: "Ungroup Look",
            menu: &[],
            shortcut: None,
            params: r#"{"layer":id?,"index":u32} (the Look's effects stay, loose; its row goes)"#,
            enabled: has_effects,
            run: ungroup_cmd,
            journal: true,
        },
        CommandSpec {
            id: LEAVE,
            label: "Remove from Look",
            menu: &[],
            shortcut: None,
            params: r#"{"layer":id?,"index":u32} (the effect leaves its Look and sits right above it) → {layer,index}"#,
            enabled: has_effects,
            run: leave_cmd,
            journal: true,
        },
        CommandSpec {
            id: INSERT,
            label: "Insert Look",
            menu: &[],
            shortcut: None,
            params: r#"{"layer":id?,"look":{"name":str,"blend":str?,"opacity":f32?,"effects":[{"command":str,"params":{},"blend":str?,"opacity":f32?,"visible":bool?}]}} (a saved Look, effects top first, on top of the layer's Effects) → {layer,index}"#,
            enabled: has_layer,
            run: insert_cmd,
            journal: true,
        },
        CommandSpec {
            id: DUPLICATE,
            label: "Duplicate Look",
            menu: &[],
            shortcut: None,
            params: r#"{"layer":id?,"index":u32} (a copy of the Look and its effects right above it) → {layer,index}"#,
            enabled: has_effects,
            run: duplicate_cmd,
            journal: true,
        },
        CommandSpec {
            id: JOIN,
            label: "Add to Look",
            menu: &[],
            shortcut: None,
            params: r#"{"layer":id?,"index":u32,"look":u32} (effect `index` goes into the Look at row `look`, at the top of its effects) → {layer,index}"#,
            enabled: has_effects,
            run: join_cmd,
            journal: true,
        },
        CommandSpec {
            id: RENAME,
            label: "Rename Look",
            menu: &[],
            shortcut: None,
            params: r#"{"layer":id?,"index":u32,"name":str}"#,
            enabled: has_effects,
            run: rename_cmd,
            journal: true,
        },
        CommandSpec {
            id: EXPORT,
            label: "Look as JSON",
            menu: &[],
            shortcut: None,
            params: r#"{"layer":id?,"index":u32} → the Look as the Looks library saves it {version,name,blend,opacity,effects}"#,
            enabled: has_effects,
            run: export_cmd,
            journal: false,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fx(cmd: &str) -> SmartFilter {
        SmartFilter { command: cmd.into(), params: json!({}), blend: BlendMode::Normal, opacity: 1.0, visible: true }
    }

    fn stack_of(fs: Vec<SmartFilter>) -> SmartObject {
        let mut sm = SmartObject::live();
        sm.smart_filters = fs;
        for (i, f) in sm.smart_filters.iter_mut().enumerate() {
            super::super::set_stage_id(f, i as u64 + 1);
        }
        sm
    }

    #[test]
    fn a_copied_look_takes_its_effects_and_an_unmarked_effect_ends_it() {
        let mut a = fx("filter.blur.gaussianBlur");
        let mut b = fx("filter.noise.addNoise");
        a.params = json!({LOOK_OF: 99});
        b.params = json!({LOOK_OF: 99});
        let mut sm = stack_of(vec![fx("filter.sharpen.sharpen"), a.clone(), b.clone(), fx(LOOK), a, b, fx(LOOK)]);
        assert!(untidy(&sm));
        tidy(&mut sm, true);
        assert_eq!(children(&sm.smart_filters, 3), 1..3);
        assert_eq!(children(&sm.smart_filters, 6), 4..6, "the copy has its own effects");
        assert_eq!(owner(&sm.smart_filters, 0), None, "an unmarked effect is not in the Look above it");
        assert!(!untidy(&sm));
    }

    #[test]
    fn an_effect_moved_into_a_look_joins_it() {
        let mut a = fx("filter.blur.gaussianBlur");
        a.params = json!({LOOK_OF: 3});
        let mut sm = stack_of(vec![a, fx("filter.noise.addNoise"), fx(LOOK)]);
        tidy(&mut sm, true);
        assert_eq!(children(&sm.smart_filters, 2), 0..2);
    }

    #[test]
    fn hiding_a_look_hides_its_effects_and_keeps_their_own_eyes() {
        let mut a = fx("filter.blur.gaussianBlur");
        let mut b = fx("filter.noise.addNoise");
        a.params = json!({LOOK_OF: 3});
        b.params = json!({LOOK_OF: 3});
        b.visible = false;
        let mut sm = stack_of(vec![a, b, fx(LOOK)]);
        tidy(&mut sm, true);
        sm.smart_filters[2].visible = false;
        tidy(&mut sm, true);
        assert!(sm.smart_filters[..2].iter().all(|f| !f.visible), "the Look hides them");
        sm.smart_filters[2].visible = true;
        tidy(&mut sm, true);
        assert!(sm.smart_filters[0].visible && !sm.smart_filters[1].visible, "each gets its own eye back");
    }

    #[test]
    fn a_saved_look_comes_back_as_it_was() {
        let mut a = fx("filter.blur.gaussianBlur");
        a.params = json!({"radius": 4.0, LOOK_OF: 3});
        let mut b = fx("filter.noise.addNoise");
        b.params = json!({"amount": 10, LOOK_OF: 3});
        b.opacity = 0.5;
        let mut head = fx(LOOK);
        head.params = json!({"name": "Warm Film"});
        head.opacity = 0.7;
        let mut sm = stack_of(vec![a, b, head]);
        tidy(&mut sm, true);
        let saved = look_json(&sm.smart_filters, 2).unwrap();
        assert_eq!(saved["effects"][0]["command"], "filter.noise.addNoise", "top first");
        assert!(saved["effects"][0]["params"].get(LOOK_OF).is_none() && saved["effects"][0]["params"].get("__hrId").is_none());
        let back = look_stages(&saved).unwrap();
        assert_eq!(back.len(), 3);
        assert_eq!(back[0].command, "filter.blur.gaussianBlur", "bottom first in the stack");
        assert_eq!(look_name(&back[2]), "Warm Film");
        assert!((back[2].opacity - 0.7).abs() < 1e-6 && (back[1].opacity - 0.5).abs() < 1e-6);
    }

    #[test]
    fn a_hostile_look_file_is_an_error_not_a_crash() {
        for bad in [json!(null), json!({}), json!({"effects": 3}), json!({"effects": [{"params": {}}]}), json!({"effects": vec![json!({"command": "x"}); MAX_EFFECTS + 1]})] {
            assert!(look_stages(&bad).is_err(), "{bad}");
        }
        let odd = look_stages(&json!({"name": 5, "opacity": "x", "blend": 7, "effects": [{"command": LOOK}, {"command": "filter.x", "params": [1], "opacity": f64::MAX}]})).unwrap();
        assert_eq!(odd.len(), 2, "a nested Look brings nothing of its own");
    }

    #[test]
    fn mixes_span_the_shown_effects_of_a_faded_look() {
        let mut a = fx("filter.blur.gaussianBlur");
        a.params = json!({LOOK_OF: 3});
        let mut b = fx("filter.noise.addNoise");
        b.params = json!({LOOK_OF: 3});
        let mut head = fx(LOOK);
        head.opacity = 0.5;
        let mut sm = stack_of(vec![a, b, head, fx("filter.sharpen.sharpen")]);
        tidy(&mut sm, true);
        let filters: Vec<&SmartFilter> = sm.smart_filters.iter().filter(|f| !photocraft_doc::is_vector_filter(f)).collect();
        let m = mixes(&sm, &filters);
        assert_eq!(m.len(), 1);
        assert_eq!((m[0].0, m[0].1), (0, 1));
    }
}
