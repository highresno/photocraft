//! fork(masks): `layer.mask.transfer`, one way to move or copy ANY mask (UPSTREAM.md › One mask
//! behaviour everywhere). A layer mask, a vector mask, an effect's own mask and the overall
//! Effects mask are all "slots"; dragging a mask thumbnail onto another slot in the Layers panel
//! moves it there, ⌥ copies it, like Photoshop's layer-mask drag. Pixel masks go to any pixel
//! slot (layer, effect, Effects); a vector mask goes to a vector-mask slot. One history step.

use photocraft_doc::{Document, Layer, LayerContent, LayerId, LayerMask, VectorMask};
use serde_json::{Value, json};

use super::enabled::check_all_unlocked;
use super::layer_params::layer_param;
use crate::commands::CommandSpec;
use crate::{EngineError, Result, Session};

pub const ID: &str = "layer.mask.transfer";
pub const SELECTION: &str = "layer.mask.selection";

/// Where a mask lives on a layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    /// The layer mask (pixels).
    Layer,
    /// The vector mask (a path).
    Vector,
    /// One live effect's own mask, by the effect's stage id (`"__hrId"`).
    Effect(u64),
    /// The overall Effects mask of the layer's Effects list.
    Effects,
}

impl Slot {
    /// The slot named by `kind` (`"layer"|"vector"|"effect"|"effects"`), `stage` for an effect.
    pub fn parse(kind: Option<&str>, stage: Option<u64>) -> std::result::Result<Slot, String> {
        match kind.unwrap_or("layer") {
            "layer" => Ok(Slot::Layer),
            "vector" => Ok(Slot::Vector),
            "effects" => Ok(Slot::Effects),
            "effect" => stage.map(Slot::Effect).ok_or_else(|| "an effect mask needs its `stage` id".to_string()),
            other => Err(format!("unknown mask `{other}` (layer|vector|effect|effects)")),
        }
    }
    /// The `mask` parameter naming this slot.
    pub fn kind(self) -> &'static str {
        match self {
            Slot::Layer => "layer",
            Slot::Vector => "vector",
            Slot::Effect(_) => "effect",
            Slot::Effects => "effects",
        }
    }
    /// Holds pixels (everything but a vector mask).
    pub fn is_pixel(self) -> bool {
        self != Slot::Vector
    }
    fn renders_stack(self) -> bool {
        matches!(self, Slot::Effect(_) | Slot::Effects)
    }
}

enum Payload {
    Pixel(LayerMask),
    Vector(VectorMask),
}

/// The mask in `slot` of `l`, if there is one.
fn read(l: &Layer, slot: Slot) -> Option<Payload> {
    match slot {
        Slot::Layer => l.mask.clone().map(Payload::Pixel),
        Slot::Vector => l.vector_mask.clone().map(Payload::Vector),
        Slot::Effect(stage) => l.effects.stage_masks.iter().find(|(s, _)| *s == stage).map(|(_, m)| Payload::Pixel(m.clone())),
        Slot::Effects => l.filter_stack().and_then(|sm| sm.filter_mask.clone()).map(Payload::Pixel),
    }
}

/// Whether `l` can hold a mask in `slot`, and whether one is there already. An effect always has
/// its mask, so it always counts as taken.
fn taken(l: &Layer, slot: Slot) -> std::result::Result<bool, String> {
    match slot {
        Slot::Layer => Ok(l.mask.is_some()),
        Slot::Vector if matches!(l.content, LayerContent::Shape(_)) => Err("a shape layer's path is its vector mask already".into()),
        Slot::Vector => Ok(l.vector_mask.is_some()),
        Slot::Effect(stage) => {
            if l.effects.stage_masks.iter().any(|(s, _)| *s == stage) {
                Ok(true)
            } else {
                Err("that effect has no mask".into())
            }
        }
        Slot::Effects => l.filter_stack().map(|sm| sm.filter_mask.is_some()).ok_or_else(|| "the layer has no Effects".to_string()),
    }
}

fn write(l: &mut Layer, slot: Slot, payload: Payload) -> Result<()> {
    let other = |m: &str| EngineError::Other(m.into());
    match (slot, payload) {
        (Slot::Layer, Payload::Pixel(m)) => l.mask = Some(m),
        (Slot::Vector, Payload::Vector(m)) => l.vector_mask = Some(m),
        (Slot::Effect(stage), Payload::Pixel(m)) => {
            let dst = l.effects.stage_masks.iter_mut().find(|(s, _)| *s == stage).map(|(_, m)| m).ok_or_else(|| other("that effect has no mask"))?;
            *dst = m;
        }
        (Slot::Effects, Payload::Pixel(m)) => l.filter_stack_mut().ok_or_else(|| other("the layer has no Effects"))?.filter_mask = Some(m),
        _ => return Err(other("a vector mask only goes to a vector mask, a pixel mask only to a pixel mask")),
    }
    Ok(())
}

/// Take the mask out of `slot`: gone, or (an effect, which always has one) all white again.
fn remove(l: &mut Layer, slot: Slot) {
    match slot {
        Slot::Layer => l.mask = None,
        Slot::Vector => l.vector_mask = None,
        Slot::Effect(stage) => {
            if let Some((_, m)) = l.effects.stage_masks.iter_mut().find(|(s, _)| *s == stage) {
                *m = LayerMask::reveal_all();
            }
        }
        Slot::Effects => {
            if let Some(sm) = l.filter_stack_mut() {
                sm.filter_mask = None;
            }
        }
    }
}

fn slot_param(p: &Value, kind: &str, stage: &str) -> Result<Option<Slot>> {
    let Some(k) = p.get(kind) else { return Ok(None) };
    let k = k.as_str().ok_or_else(|| bad(format!("`{kind}` must be a string")))?;
    Slot::parse(Some(k), p.get(stage).and_then(Value::as_u64)).map(Some).map_err(bad)
}

fn bad(msg: impl Into<String>) -> EngineError {
    EngineError::BadParams { cmd: ID.into(), msg: msg.into() }
}

fn refresh(doc: &mut Document, id: LayerId) -> Result<()> {
    crate::smart_cmds::refresh(doc, id).map(|_| ())
}

fn transfer(s: &mut Session, p: &Value) -> Result<Value> {
    let from = layer_param(s, p)?;
    let to = p.get("to").map_or(Ok(from), |v| v.as_u64().map(LayerId).ok_or_else(|| bad("`to` must be a layer id")))?;
    let src = slot_param(p, "mask", "stage")?.unwrap_or(Slot::Layer);
    let dst = slot_param(p, "toMask", "toStage")?.unwrap_or(if src.is_pixel() && src != Slot::Layer && to != from { Slot::Layer } else { src });
    let copy = p.get("copy").and_then(Value::as_bool).unwrap_or(false);
    let replace = p.get("replace").and_then(Value::as_bool).unwrap_or(false);
    if from == to && src == dst {
        return Err(bad("the mask is already there"));
    }
    if src.is_pixel() != dst.is_pixel() {
        return Err(bad("a vector mask only goes to a vector mask, a pixel mask only to a pixel mask"));
    }
    let label = if copy { "Copy Mask" } else { "Move Mask" };
    s.edit(label, |doc, _| {
        let payload = read(doc.layer(from).ok_or(EngineError::NoLayer(from))?, src).ok_or_else(|| bad("there is no mask to move"))?;
        if taken(doc.layer(to).ok_or(EngineError::NoLayer(to))?, dst).map_err(bad)? && !replace {
            return Err(bad("that place has a mask already (pass `replace`)"));
        }
        check_all_unlocked(doc, to)?;
        if !copy {
            check_all_unlocked(doc, from)?;
        }
        if dst == Slot::Layer {
            // The Background can't hold a mask, so it becomes a normal layer first, as for Add Mask.
            crate::extra_cmds::background_to_layer_for_mask(doc, to);
        }
        if !copy {
            remove(doc.layer_mut(from).ok_or(EngineError::NoLayer(from))?, src);
        }
        write(doc.layer_mut(to).ok_or(EngineError::NoLayer(to))?, dst, payload)?;
        if src.renders_stack() && !copy {
            refresh(doc, from)?;
        }
        if dst.renders_stack() && (to != from || !src.renders_stack() || copy) {
            refresh(doc, to)?;
        }
        Ok(())
    })?;
    Ok(json!({"layer": from.0, "mask": src.kind(), "to": to.0, "toMask": dst.kind(), "copy": copy}))
}

/// `layer.mask.selection`: any pixel mask (layer, effect, Effects) to or from the selection, the
/// same way for every kind (UPSTREAM.md › One mask behaviour everywhere).
fn selection(s: &mut Session, p: &Value) -> Result<Value> {
    let badp = |m: String| EngineError::BadParams { cmd: SELECTION.into(), msg: m };
    let id = layer_param(s, p)?;
    let slot = slot_param(p, "mask", "stage")?.unwrap_or(Slot::Layer);
    if !slot.is_pixel() {
        return Err(badp("a vector mask loads through select.loadSelection".into()));
    }
    let action = p.get("action").and_then(Value::as_str).unwrap_or("toSelection");
    let d = s.active().ok_or(EngineError::NoDocument)?;
    let l = d.doc.layer(id).ok_or(EngineError::NoLayer(id))?;
    match action {
        "toSelection" => {
            let mode = match p.get("operation").and_then(Value::as_str).unwrap_or("new") {
                "new" | "replace" => photocraft_algo::selection::SelectionMode::Replace,
                "add" => photocraft_algo::selection::SelectionMode::Add,
                "subtract" => photocraft_algo::selection::SelectionMode::Subtract,
                "intersect" => photocraft_algo::selection::SelectionMode::Intersect,
                other => return Err(badp(format!("unknown operation `{other}`"))),
            };
            let Some(Payload::Pixel(mask)) = read(l, slot) else { return Err(badp("there is no mask there".into())) };
            let mut vals = Vec::new();
            let on = LayerMask { enabled: true, ..mask };
            on.values_into(d.doc.bounds(), &mut vals);
            let selected = s.edit("Load Mask", |doc, _| {
                doc.selection = photocraft_algo::selection::combine(doc.selection.as_ref(), &vals, doc.bounds(), mode);
                Ok(doc.selection.is_some())
            })?;
            Ok(json!({"selected": selected}))
        }
        "fromSelection" => {
            let sel = d.doc.selection.clone().ok_or_else(|| badp("there is no selection".into()))?;
            taken(l, slot).map_err(badp)?;
            let old = match read(l, slot) {
                Some(Payload::Pixel(m)) => m,
                _ => LayerMask::reveal_all(),
            };
            s.edit("Mask from Selection", |doc, _| {
                check_all_unlocked(doc, id)?;
                if slot == Slot::Layer {
                    crate::extra_cmds::background_to_layer_for_mask(doc, id);
                }
                let area = sel.content_bounds();
                let mut v = Vec::new();
                sel.read_region_into(area, &mut v);
                let ch = sel.channels().max(1);
                let vals: Vec<f32> = v.chunks_exact(ch).map(|px| px[0]).collect();
                let mut m = LayerMask::hide_all();
                if !area.is_empty() {
                    m.surface.write_region(area, &vals);
                }
                // The mask's settings stay; only its pixels change.
                (m.enabled, m.linked, m.density, m.feather, m.expand) = (old.enabled, old.linked, old.density, old.feather, old.expand);
                write(doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?, slot, Payload::Pixel(m))?;
                if slot.renders_stack() {
                    refresh(doc, id)?;
                }
                Ok(())
            })?;
            Ok(json!({"layer": id.0, "mask": slot.kind()}))
        }
        other => Err(badp(format!("unknown action `{other}` (toSelection|fromSelection)"))),
    }
}

fn has_doc(s: &Session) -> std::result::Result<(), String> {
    s.active().map(|_| ()).ok_or_else(|| "no document open".into())
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: ID,
            label: "Move Mask",
            menu: &[],
            shortcut: None,
            params: r##"{"layer":id? (the mask's layer, default active),"mask":"layer"|"vector"|"effect"|"effects"="layer","stage":id? (mask=effect: the effect's stage id),"to":id?=layer,"toMask":same kinds? (default: the same kind; an effect/Effects mask dropped on another layer becomes its layer mask),"toStage":id?,"copy":bool=false (⌥-drag: the original stays),"replace":bool=false (replace a mask already there; an effect always has one)} → {layer,mask,to,toMask,copy}. Pixel masks go to any pixel slot, vector masks to vector slots"##,
            enabled: has_doc,
            run: transfer,
            journal: true,
        },
        CommandSpec {
            id: SELECTION,
            label: "Mask Selection",
            menu: &[],
            shortcut: None,
            params: r##"{"layer":id?,"mask":"layer"|"effect"|"effects"="layer","stage":id? (mask=effect),"action":"toSelection"|"fromSelection"="toSelection","operation":"new"|"add"|"subtract"|"intersect"="new" (toSelection)} → {selected} | {layer,mask}"##,
            enabled: has_doc,
            run: selection,
            journal: true,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_doc::{Path, Subpath};

    fn session() -> (Session, LayerId, LayerId) {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 32, "height": 32})).unwrap();
        s.execute("layer.new.layer", json!({})).unwrap();
        let a = s.active().unwrap().active_layer.unwrap();
        s.execute("layer.new.layer", json!({})).unwrap();
        let b = s.active().unwrap().active_layer.unwrap();
        (s, a, b)
    }

    fn square() -> Path {
        Path { subpaths: vec![Subpath::polygon(&[(2.0, 2.0), (20.0, 2.0), (20.0, 20.0), (2.0, 20.0)])], ..Default::default() }
    }

    #[test]
    fn a_vector_mask_moves_and_copies_like_a_layer_mask() {
        let (mut s, a, b) = session();
        s.edit("t", |doc, _| {
            doc.layer_mut(a).unwrap().vector_mask = Some(VectorMask::new(square()));
            Ok(())
        })
        .unwrap();
        s.execute(ID, json!({"layer": a.0, "mask": "vector", "to": b.0})).unwrap();
        let doc = &s.active().unwrap().doc;
        assert!(doc.layer(a).unwrap().vector_mask.is_none(), "moved away");
        assert!(doc.layer(b).unwrap().vector_mask.is_some(), "arrived");
        s.execute(ID, json!({"layer": b.0, "mask": "vector", "to": a.0, "copy": true})).unwrap();
        let doc = &s.active().unwrap().doc;
        assert!(doc.layer(a).unwrap().vector_mask.is_some() && doc.layer(b).unwrap().vector_mask.is_some(), "copy keeps the original");
        assert!(s.execute(ID, json!({"layer": b.0, "mask": "vector", "to": a.0})).is_err(), "taken without replace");
        s.execute(ID, json!({"layer": b.0, "mask": "vector", "to": a.0, "replace": true})).unwrap();
    }

    #[test]
    fn kinds_do_not_mix_and_bad_params_fail() {
        let (mut s, a, b) = session();
        s.edit("t", |doc, _| {
            doc.layer_mut(a).unwrap().vector_mask = Some(VectorMask::new(square()));
            doc.layer_mut(a).unwrap().mask = Some(LayerMask::hide_all());
            Ok(())
        })
        .unwrap();
        assert!(s.execute(ID, json!({"layer": a.0, "mask": "vector", "to": b.0, "toMask": "layer"})).is_err());
        assert!(s.execute(ID, json!({"layer": a.0, "mask": "layer", "to": b.0, "toMask": "effects"})).is_err(), "no Effects list");
        assert!(s.execute(ID, json!({"layer": a.0, "mask": "effect", "to": b.0})).is_err(), "no stage");
        assert!(s.execute(ID, json!({"layer": a.0, "mask": "nonsense"})).is_err());
        assert!(s.execute(ID, json!({"layer": a.0, "mask": 3})).is_err());
        assert!(s.execute(ID, json!({"layer": a.0, "to": "x"})).is_err());
        assert!(s.execute(ID, json!({"layer": a.0})).is_err(), "onto itself");
        assert!(s.execute(ID, json!({"layer": b.0, "to": a.0, "replace": true})).is_err(), "nothing to move");
        s.execute(ID, json!({"layer": a.0, "to": b.0})).unwrap();
        assert!(s.active().unwrap().doc.layer(b).unwrap().mask.is_some());
        assert!(s.execute(SELECTION, json!({"layer": b.0, "action": "fromSelection"})).is_err(), "no selection");
        assert!(s.execute(SELECTION, json!({"layer": b.0, "mask": "vector"})).is_err());
        s.execute(SELECTION, json!({"layer": b.0, "operation": "add"})).unwrap();
    }
}
