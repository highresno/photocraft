//! fork(vector-effects): the commands of the Vector layer effects: add, edit, remove, reorder and Apply
//! (Expand) (part of `hr_vector_fx`).

use std::sync::Arc;

use photocraft_doc::{Document, Layer, LayerContent, LayerId, SmartFilter, SmartObject};
use serde::Serialize;
use serde_json::{Value, json};

use super::{
    CMD, FX, KEY, OFFSET, Offset, Op, SYMMETRY, Symmetry, baked_name, is_generated, more, op_of, ops_of, refresh, shape, source_of, sources, stage, with_attr,
};
use crate::cmd::hr_vector_tools_cmds::path_data;
use crate::commands::CommandSpec;
use crate::vector_cmds::bad;
use crate::{EngineError, Result, Session};

// ---- Commands ----

pub(super) fn merged<T: Serialize + serde::de::DeserializeOwned + Default>(old: Option<&Value>, new: &Value, name: &str) -> Result<T> {
    let mut m = match old {
        Some(v) => serde_json::to_value(serde_json::from_value::<T>(crate::fx_layer_cmds::run_params(v).into_owned()).unwrap_or_default()),
        None => serde_json::to_value(T::default()),
    }
    .map_err(|e| bad(CMD, e.to_string()))?;
    if let (Some(m), Some(o)) = (m.as_object_mut(), new.as_object()) {
        m.extend(o.iter().filter(|(k, _)| !matches!(k.as_str(), "enabled" | "layer" | "index")).map(|(k, v)| (k.clone(), v.clone())));
    }
    serde_json::from_value(m).map_err(|e| bad(CMD, format!("{name}: {e}")))
}

pub(super) fn check_symmetry(s: &Symmetry) -> Result<()> {
    if !matches!(s.mode.as_str(), "vertical" | "horizontal" | "both" | "radial") {
        return Err(bad(CMD, "symmetry.mode must be vertical|horizontal|both|radial"));
    }
    if !(2..=32).contains(&s.copies) {
        return Err(bad(CMD, "symmetry.copies must be 2 to 32"));
    }
    if !s.center.iter().chain([&s.angle]).all(|v| v.is_finite() && v.abs() < 1e7) {
        return Err(bad(CMD, "symmetry.center and angle must be finite"));
    }
    Ok(())
}

pub(super) fn check_offset(o: &Offset) -> Result<()> {
    if !(o.distance.is_finite() && (0.0..=5000.0).contains(&o.distance)) {
        return Err(bad(CMD, "offset.distance must be 0 to 5000"));
    }
    if !matches!(o.join.as_str(), "round" | "miter" | "bevel") {
        return Err(bad(CMD, "offset.join must be round|miter|bevel"));
    }
    if !(o.miter_limit.is_finite() && (1.0..=500.0).contains(&o.miter_limit)) {
        return Err(bad(CMD, "offset.miterLimit must be 1 to 500"));
    }
    Ok(())
}

/// `p` as stage params of `command` (merged over `old`), checked.
pub(super) fn stage_params(command: &str, old: Option<&Value>, p: &Value) -> Result<Value> {
    if !matches!(p, Value::Object(_)) {
        return Err(bad(CMD, "settings must be an object"));
    }
    match command {
        c if more::COMMANDS.contains(&c) => {
            let base = old.map_or_else(|| json!({}), |v| crate::fx_layer_cmds::run_params(v).into_owned());
            let mut m = more::parse(c, &base).map_or_else(|| json!({}), |f| f.to_value());
            if let (Some(m), Some(o)) = (m.as_object_mut(), p.as_object()) {
                m.extend(o.iter().filter(|(k, _)| !matches!(k.as_str(), "enabled" | "layer" | "index")).map(|(k, v)| (k.clone(), v.clone())));
            }
            more::parse(c, &m).map(|f| f.to_value()).ok_or_else(|| bad(CMD, "unknown vector effect"))
        }
        SYMMETRY => {
            let s: Symmetry = merged(old, p, "symmetry")?;
            check_symmetry(&s)?;
            serde_json::to_value(s).map_err(|e| bad(CMD, e.to_string()))
        }
        _ => {
            let o: Offset = merged(old, p, "offset")?;
            check_offset(&o)?;
            serde_json::to_value(o).map_err(|e| bad(CMD, e.to_string()))
        }
    }
}

/// The Vector layer a command works on: `layer`, or the one the active layer is or is in.
pub(super) fn target(s: &Session, p: &Value) -> Result<LayerId> {
    let d = s.active().ok_or(EngineError::NoDocument)?;
    let id = match p.get("layer") {
        None | Some(Value::Null) => d.active_layer.ok_or_else(|| bad(CMD, "select a Vector layer"))?,
        Some(v) => LayerId(v.as_u64().ok_or_else(|| bad(CMD, "`layer` must be a layer id"))?),
    };
    let id = source_of(&d.doc, id).unwrap_or(id);
    crate::hr_vector_layer::owner(&d.doc, id).ok_or_else(|| bad(CMD, "vector effects go on a Vector layer: select one, or a shape in one"))
}

/// fork(vector-effects): what a new vector effect goes on: the selected shape when one in a Vector layer is
/// selected (its own Effects list), else the Vector layer. Symmetry and Blend always go on the
/// layer: shapes drawn later are mirrored, and Blend needs several shapes (UPSTREAM.md › Vector
/// Effects test notes).
pub(super) fn fx_target(s: &Session, p: &Value, command: &str) -> Result<LayerId> {
    let v = target(s, p)?;
    if matches!(command, SYMMETRY | more::BLEND) || p.get("mode").and_then(Value::as_str) == Some("path") {
        return Ok(v);
    }
    let d = s.active().ok_or(EngineError::NoDocument)?;
    let id = match p.get("layer") {
        None | Some(Value::Null) => d.active_layer,
        Some(x) => x.as_u64().map(LayerId),
    };
    let id = id.map(|id| source_of(&d.doc, id).unwrap_or(id));
    Ok(id.filter(|id| d.doc.layer(*id).is_some_and(shape::is_source)).unwrap_or(v))
}

/// The shapes a stage on `t` works on: a Vector layer's shapes, or the shape itself.
pub(super) fn shapes_of(l: &Layer) -> Vec<&Layer> {
    if matches!(l.content, LayerContent::Shape(_)) { vec![l] } else { sources(l) }
}

/// The middle of the Vector layer's shapes (Symmetry's default centre).
pub(super) fn middle(doc: &Document, v: LayerId) -> [f64; 2] {
    let Some(l) = doc.layer(v) else { return [0.0, 0.0] };
    let mut b: Option<[f64; 4]> = None;
    for src in shapes_of(l) {
        if let LayerContent::Shape(sh) = &src.content {
            for sp in &sh.path.subpaths {
                for k in &sp.knots {
                    let r = b.get_or_insert([k.anchor.x, k.anchor.y, k.anchor.x, k.anchor.y]);
                    r[0] = r[0].min(k.anchor.x);
                    r[1] = r[1].min(k.anchor.y);
                    r[2] = r[2].max(k.anchor.x);
                    r[3] = r[3].max(k.anchor.y);
                }
            }
        }
    }
    match b {
        Some(r) => [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0],
        None => {
            let c = crate::artboard_cmds::hr_canvas::area(doc); // fork(artboards): the active board
            [f64::from(c.x0 + c.x1) / 2.0, f64::from(c.y0 + c.y1) / 2.0]
        }
    }
}

/// The box around the Vector layer's shapes: [x0, y0, x1, y1] (the canvas when it has none).
pub(super) fn shapes_box(doc: &Document, v: LayerId) -> [f64; 4] {
    let mut b: Option<[f64; 4]> = None;
    if let Some(l) = doc.layer(v) {
        for src in shapes_of(l) {
            if let LayerContent::Shape(sh) = &src.content
                && let Some(r) = path_data(&sh.path).bounds()
                && [r.x0, r.y0, r.x1, r.y1].iter().all(|v| v.is_finite())
            {
                let a = b.get_or_insert([r.x0, r.y0, r.x1, r.y1]);
                *a = [a[0].min(r.x0), a[1].min(r.y0), a[2].max(r.x1), a[3].max(r.y1)];
            }
        }
    }
    b.unwrap_or_else(|| {
        let c = crate::artboard_cmds::hr_canvas::area(doc); // fork(artboards): the active board
        [f64::from(c.x0), f64::from(c.y0), f64::from(c.x1), f64::from(c.y1)]
    })
}

/// Add a vector effect stage (`command`) on top of Vector layer `v`'s Effects list.
pub(super) fn add_stage(doc: &mut Document, v: LayerId, command: &str, params: Value) -> Result<usize> {
    let l = doc.layer_mut(v).ok_or(EngineError::NoLayer(v))?;
    // Effects left in the old list join the Effects list first (free order).
    crate::fx_layer_cmds::stack_styles(l, None);
    if l.effects.live.is_none() {
        l.effects.enabled = true;
    }
    let sm = l.effects.live.get_or_insert_with(|| Box::new(SmartObject::live()));
    sm.smart_filters.push(stage(command, params, true));
    let at = sm.smart_filters.len() - 1;
    crate::fx_layer_cmds::tidy_stages(l);
    l.effects.enabled = true;
    Ok(at)
}

/// The new stage's params: `p`'s settings over the defaults; Symmetry starts at the middle of
/// the layer's shapes.
pub(super) fn new_params(doc: &Document, v: LayerId, command: &str, p: &Value) -> Result<Value> {
    let mut given = match p {
        Value::Null => json!({}),
        Value::Object(_) => p.clone(),
        _ => return Err(bad(CMD, "params must be an object")),
    };
    if command == SYMMETRY
        && given.get("center").is_none()
        && let Some(o) = given.as_object_mut()
    {
        o.insert("center".into(), json!(middle(doc, v)));
    }
    // Repeat starts round the shapes, Lattice Warp's grid round them.
    if let Some(d) = more::defaults(command, shapes_box(doc, v)) {
        return stage_params(command, Some(&d), &given);
    }
    stage_params(command, None, &given)
}

pub(super) fn add_cmd(s: &mut Session, p: &Value, command: &'static str, label: &str) -> Result<Value> {
    let v = fx_target(s, p, command)?;
    let params = new_params(&s.active().ok_or(EngineError::NoDocument)?.doc, v, command, p)?;
    let mut at = 0usize;
    s.edit(label, |doc, active| {
        at = add_stage(doc, v, command, params)?;
        *active = Some(v);
        Ok(())
    })?;
    Ok(json!({"layer": v.0, "index": at}))
}

/// Expand: the generated shapes of `v` become plain shapes; the drawn ones and the vector
/// effects go.
///
/// fork(vector-effects): with `upto` (an index in the Effects list) only that vector effect and the shown ones
/// below it are applied, like applying a modifier: the effects above it stay live, now on the
/// applied shapes (UPSTREAM.md › More live vector effects).
pub(crate) fn expand(s: &mut Session, v: LayerId, upto: Option<usize>) -> Result<Value> {
    let ok = s.active().and_then(|d| d.doc.layer(v)).is_some_and(|l| {
        let ops = match (upto, l.effects.live.as_deref()) {
            (Some(i), Some(sm)) => sm.smart_filters.iter().take(i.saturating_add(1)).filter(|f| f.visible).filter_map(op_of).collect(),
            _ => ops_of(l),
        };
        ops.iter().any(Op::does_something) || (upto.is_none() && (!crate::cmd::hr_vector_native::effects_of(l).is_empty() || shape::any_own(l) || l.effects.live.as_deref().is_some_and(|sm| sm.smart_filters.iter().any(|f| f.visible && f.command == photocraft_doc::EXTRUDE_STAGE && photocraft_doc::is_vector_filter(f)))))
    });
    if !ok {
        return Err(bad(CMD, "this Vector layer has no effect to apply"));
    }
    let label = if upto.is_some() { "Apply Vector Effect" } else { "Expand Vector Effects" };
    s.edit(label, |doc, active| {
        // The vector effects above `upto` sit out while the ones below are baked.
        let mut resting: Vec<usize> = Vec::new();
        if let Some(i) = upto
            && let Some(sm) = doc.layer_mut(v).and_then(|l| l.effects.live.as_deref_mut())
        {
            for (k, f) in sm.smart_filters.iter_mut().enumerate() {
                if k > i && f.visible && photocraft_doc::is_vector_filter(f) {
                    f.visible = false;
                    resting.push(k);
                }
            }
        }
        refresh(doc);
        let l = doc.layer(v).ok_or(EngineError::NoLayer(v))?;
        let srcs: Vec<LayerId> = sources(l).iter().map(|l| l.id).collect();
        let generated: Vec<LayerId> =
            doc.walk().into_iter().filter(|(_, _, g)| is_generated(g) && crate::hr_vector_layer::owner(doc, g.id) == Some(v)).map(|(_, _, g)| g.id).collect();
        for id in &generated {
            if let Some(g) = doc.layer_mut(*id) {
                g.xmp = None;
                g.name = baked_name(&g.name);
            }
        }
        for id in srcs {
            doc.remove(id);
        }
        if let Some(l) = doc.layer_mut(v) {
            let x = l.xmp.as_deref().unwrap_or_default().to_string();
            l.xmp = Some(Arc::from(with_attr(&with_attr(&x, FX, None), KEY, None)));
            if let Some(sm) = l.effects.live.as_deref_mut() {
                match upto {
                    Some(i) => {
                        for k in &resting {
                            if let Some(f) = sm.smart_filters.get_mut(*k) {
                                f.visible = true;
                            }
                        }
                        let mut k = 0usize;
                        sm.smart_filters.retain(|f| {
                            let applied = k <= i && f.visible && photocraft_doc::is_vector_filter(f);
                            k += 1;
                            !applied
                        });
                    }
                    None => sm.smart_filters.retain(|f| !photocraft_doc::is_vector_filter(f)),
                }
            }
            crate::fx_layer_cmds::tidy_stages(l);
        }
        *active = Some(v);
        Ok(())
    })?;
    Ok(json!({"layer": v.0, "expanded": true}))
}

/// `vector.effects`: one Symmetry and one Offset Path set, changed or removed by name (the
/// first stage of each kind), for scripts and agents.
/// One requested change: (command, None = remove all of that kind | Some((visible, params))).
pub(super) type FxChange = (&'static str, Option<(Option<bool>, Value)>);

pub(super) fn effects_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let v = target(s, p)?;
    let expand_it = match p.get("expand") {
        None | Some(Value::Null) => false,
        Some(b) => b.as_bool().ok_or_else(|| bad(CMD, "`expand` must be true or false"))?,
    };
    if expand_it {
        return expand(s, v, None);
    }
    // fork(vector-effects): apply one vector effect (and the shown ones below it).
    if let Some(i) = p.get("apply").filter(|a| !a.is_null()) {
        let i = i.as_u64().and_then(|i| usize::try_from(i).ok()).ok_or_else(|| bad(CMD, "`apply` must be an index in the Effects list"))?;
        // fork(vector-effects): a vector effect on one shape applies to that shape only (UPSTREAM.md › Vector
        // Effects test notes).
        let given = p.get("layer").and_then(Value::as_u64).map(LayerId);
        if let Some(src) = given
            && s.active().and_then(|d| d.doc.layer(src)).is_some_and(shape::is_source)
        {
            let is_vector = s
                .active()
                .and_then(|d| d.doc.layer(src))
                .and_then(|l| l.effects.live.as_deref())
                .and_then(|sm| sm.smart_filters.get(i))
                .is_some_and(|f| photocraft_doc::is_vector_stage(&f.command));
            if !is_vector {
                return Err(bad(CMD, "`apply` must name a vector effect"));
            }
            return shape::expand_shape(s, src, Some(i));
        }
        let is_vector = s
            .active()
            .and_then(|d| d.doc.layer(v))
            .and_then(|l| l.effects.live.as_deref())
            .and_then(|sm| sm.smart_filters.get(i))
            .is_some_and(|f| photocraft_doc::is_vector_stage(&f.command));
        if !is_vector {
            return Err(bad(CMD, "`apply` must name a vector effect"));
        }
        return expand(s, v, Some(i));
    }
    let d = s.active().ok_or(EngineError::NoDocument)?;
    let layer = d.doc.layer(v).ok_or(EngineError::NoLayer(v))?;
    let stack: Vec<SmartFilter> = layer.effects.live.as_deref().map(|sm| sm.smart_filters.clone()).unwrap_or_default();
    // (command, None = remove all of that kind | Some((visible, params)))
    let mut changes: Vec<FxChange> = Vec::new();
    for (key, command) in [("offset", OFFSET), ("symmetry", SYMMETRY)] {
        let Some(given) = p.get(key) else { continue };
        match given {
            Value::Null | Value::Bool(false) => changes.push((command, None)),
            Value::Object(_) => {
                let old = stack.iter().find(|f| f.command == command);
                let mut given = given.clone();
                if command == SYMMETRY
                    && old.is_none()
                    && given.get("center").is_none()
                    && let Some(o) = given.as_object_mut()
                {
                    o.insert("center".into(), json!(middle(&d.doc, v)));
                }
                let params = stage_params(command, old.map(|f| &f.params), &given)?;
                changes.push((command, Some((given.get("enabled").and_then(Value::as_bool), params))));
            }
            _ => return Err(bad(CMD, format!("`{key}` must be an object, or null to remove it"))),
        }
    }
    let removing = changes.iter().all(|(_, c)| c.is_none()) && !changes.is_empty();
    let label = if removing { "Remove Vector Effects" } else { "Vector Effects" };
    s.edit(label, |doc, _| {
        for (command, change) in &changes {
            let l = doc.layer_mut(v).ok_or(EngineError::NoLayer(v))?;
            match change {
                None => {
                    if let Some(sm) = l.effects.live.as_deref_mut() {
                        sm.smart_filters.retain(|f| f.command != *command);
                    }
                    crate::fx_layer_cmds::tidy_stages(l);
                }
                Some((visible, params)) => {
                    let existing = l.effects.live.as_deref_mut().and_then(|sm| sm.smart_filters.iter_mut().find(|f| f.command == *command));
                    match existing {
                        Some(f) => {
                            let id = crate::fx_layer_cmds::stage_id(f);
                            f.params = params.clone();
                            if let (Some(id), Some(o)) = (id, f.params.as_object_mut()) {
                                o.insert(crate::fx_layer_cmds::STAGE_ID.into(), json!(id));
                            }
                            if let Some(on) = visible {
                                f.visible = *on;
                            }
                        }
                        None => {
                            let at = add_stage(doc, v, command, params.clone())?;
                            if let Some(on) = visible
                                && let Some(f) = doc.layer_mut(v).and_then(|l| l.effects.live.as_deref_mut()).and_then(|sm| sm.smart_filters.get_mut(at))
                            {
                                f.visible = *on;
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    })?;
    Ok(json!({"layer": v.0}))
}

pub(super) fn on_vector_layer(s: &Session) -> std::result::Result<(), String> {
    let d = s.active().ok_or("no document")?;
    let id = d.active_layer.ok_or("no active layer")?;
    let id = source_of(&d.doc, id).unwrap_or(id);
    crate::hr_vector_layer::owner(&d.doc, id).map(|_| ()).ok_or_else(|| "vector effects go on a Vector layer".to_string())
}

pub(super) fn has_doc(s: &Session) -> std::result::Result<(), String> {
    s.active().map(|_| ()).ok_or_else(|| "no document".to_string())
}

/// A command that adds one of [`more`]'s effects.
/// A vector effect's command; its History name is "Add <label>", so the name is written once.
macro_rules! more_spec {
    ($id:expr, $label:literal, $doc:expr) => {
        CommandSpec {
            id: $id,
            label: $label,
            menu: &[],
            shortcut: None,
            params: $doc,
            enabled: on_vector_layer,
            run: |s, p| add_cmd(s, p, $id, concat!("Add ", $label)),
            journal: true,
        }
    };
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: SYMMETRY,
            label: "Symmetry",
            menu: &[],
            shortcut: None,
            params: r#"{"layer":id? (a Vector layer or a shape in one; default the active layer),"mode":"vertical"|"horizontal"|"both"|"radial"="vertical","copies":2..32=6,"mirror":bool=false,"center":[x,y]=middle of the shapes,"angle":deg=0,"weld":bool=false,"clip":bool=false} (adds a live Symmetry effect on top of the Vector layer's Effects list; edit it with layer.smartFilter.setParams) → {layer,index}"#,
            enabled: on_vector_layer,
            run: |s, p| add_cmd(s, p, SYMMETRY, "Add Symmetry"),
            journal: true,
        },
        CommandSpec {
            id: OFFSET,
            label: "Offset Path",
            menu: &[],
            shortcut: None,
            params: r#"{"layer":id? (a Vector layer or a shape in one; default the active layer),"distance":0..5000=10,"inside":bool=false,"join":"round"|"miter"|"bevel"="round","miterLimit":1..500=4} (adds a live Offset Path effect on top of the Vector layer's Effects list; edit it with layer.smartFilter.setParams) → {layer,index}"#,
            enabled: on_vector_layer,
            run: |s, p| add_cmd(s, p, OFFSET, "Add Offset Path"),
            journal: true,
        },
        more_spec!(
            more::LATTICE,
            "Lattice Warp",
            r#"{"layer":id?,"cols":1..16=3,"rows":1..16=3,"mode":"smooth"|"linear"="smooth","rect":[x0,y0,x1,y1]=around the shapes,"points":[[dx,dy],..] (how far each grid point moved, row by row from the top; (cols+1)*(rows+1))} (adds a live Lattice Warp on top of the Vector layer's Effects list) → {layer,index}"#
        ),
        more_spec!(
            more::TRIM,
            "Trim Path",
            r#"{"layer":id?,"start":0..100=0,"end":0..100=100,"offset":%=0,"individually":bool=false} (adds a live Trim Path) → {layer,index}"#
        ),
        more_spec!(
            more::ROUGHEN,
            "Roughen",
            r#"{"layer":id?,"size":px=8,"detail":points per 100 px 0.5..100=10,"smooth":bool=false,"seed":int=1} (adds a live Roughen) → {layer,index}"#
        ),
        more_spec!(
            more::WAVE,
            "Zig Zag",
            r#"{"layer":id?,"size":px=10,"ridges":0..100=4 (per segment),"smooth":bool=false (true: waves)} (adds a live Zig Zag) → {layer,index}"#
        ),
        more_spec!(more::ROUND, "Round Corners", r#"{"layer":id?,"radius":px=10} (adds a live Round Corners) → {layer,index}"#),
        more_spec!(
            more::PUCKER,
            "Pucker & Bloat",
            r#"{"layer":id?,"amount":-200..200=50 (% ; negative puckers)} (adds a live Pucker & Bloat) → {layer,index}"#
        ),
        more_spec!(
            more::TWIST,
            "Twist",
            r#"{"layer":id?,"angle":deg=90,"resolution":2..200=24 (Smoothness: pieces per radius)} (adds a live Twist) → {layer,index}"#
        ),
        more_spec!(
            more::REPEAT,
            "Repeat",
            r#"{"layer":id?,"mode":"radial"|"grid"|"path"="radial" (path: along the top shape of the Vector layer, or "guide"),"count":1..100=6,"radius":px,"center":[x,y]=middle of the shapes,"rotate":bool=true,"cols":1..50=3,"rows":1..50=3,"spacing":[dx,dy],"guide":layer id=0 (0: the top shape)} (adds a live Repeat) → {layer,index}"#
        ),
        more_spec!(
            more::BLEND,
            "Blend",
            r#"{"layer":id?,"steps":1..500=5,"spine":layer id=0 (a shape of the Vector layer the steps follow, which then only guides; 0 = straight)} (adds a live Blend: steps that turn each shape of the Vector layer into the next one up, shape and colour) → {layer,index}"#
        ),
        more_spec!(
            more::HALFTONE,
            "Halftone",
            r#"{"layer":id?,"fill":bool=true,"stroke":bool=false (Apply To: which paints the pattern replaces),"pattern":"dots"|"squares"|"diamonds"="dots","spacing":2..2000=12,"angle":deg=45,"ramp":"none"|"linear"|"radial"="linear","rampAngle":deg=90,"min":0..100=10,"max":0..100=100,"invert":bool=false} (adds a live Halftone: filled shapes become real dots) → {layer,index}"#
        ),
        more_spec!(
            more::LINES,
            "Line Fill",
            r#"{"layer":id?,"fill":bool=true,"stroke":bool=false (Apply To: which paints the pattern replaces),"spacing":2..2000=8,"angle":deg=30,"wave":px=0,"wavelength":px=60,"ramp":"none"|"linear"|"radial"="linear","rampAngle":deg=90,"min":0..100=10,"max":0..100=90,"invert":bool=false} (adds a live Line Fill: engraving lines) → {layer,index}"#
        ),
        more_spec!(
            more::COPY,
            "Copy Shape",
            r#"{"layer":id?,"source":layer id (a shape layer anywhere; 0 = none),"sample":"fill"|"stroke"|"both"="both","appearance":"effects"|"original"="effects" (with the picked shape's vector effects, or as drawn),"position":"center"|"source"="center" (centred on each shape, or where the picked shape is)} (adds a live Copy Shape: each shape is drawn as a copy of the picked one) → {layer,index}"#
        ),
        more_spec!(
            more::SCRIBBLE,
            "Scribble Fill",
            r#"{"layer":id?,"fill":bool=true,"stroke":bool=false (Apply To: which paints the pattern replaces),"spacing":2..2000=8,"angle":deg=30,"width":px=2,"variation":0..100=30,"overshoot":px=4,"smooth":bool=true,"seed":int=1} (adds a live Scribble Fill) → {layer,index}"#
        ),
        CommandSpec {
            id: CMD,
            label: "Vector Effects",
            menu: &[],
            shortcut: None,
            params: r#"{"layer":id? (a Vector layer or a shape in one; default the active layer),"symmetry":{"enabled":bool=true,"mode":"vertical"|"horizontal"|"both"|"radial"="vertical","copies":2..32=6,"mirror":bool=false,"center":[x,y]=middle of the shapes,"angle":deg=0,"weld":bool=false,"clip":bool=false}|null (sets the first Symmetry in the Effects list, adding one; null removes them all; given keys change, others stay),"offset":{"enabled":bool=true,"distance":0..5000=10,"inside":bool=false,"join":"round"|"miter"|"bevel"="round","miterLimit":1..500=4}|null,"expand":bool=false (the result becomes plain shapes; the vector effects and the drawn shapes go),"apply":index? (apply only that vector effect and the shown ones below it; the ones above stay live)} (live Symmetry and Offset Path on a Vector layer) → {layer}"#,
            enabled: has_doc,
            run: effects_cmd,
            journal: true,
        },
    ]
}
