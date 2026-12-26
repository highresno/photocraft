//! fork(vector-effects): live vector effects on Vector layers (UPSTREAM.md › Live Symmetry and Offset Path).
//!
//! A Vector layer's Effects list can hold Symmetry (mirror across a vertical, horizontal or both
//! axes, or radial copies with or without mirroring, about a centre and angle; optional Weld
//! across the axis and Clip at the axis) and Offset Path (grow or shrink every filled shape, with
//! round, miter or bevel joins) as stages like any other effect: command [`SYMMETRY`] or
//! [`OFFSET`], settings in the stage params, eye = the stage's visibility, its own effect mask,
//! and free order (they run bottom to top, before the pixel effects, which see their result).
//! The pixel stack skips them (`photocraft_doc::is_vector_stage`).
//!
//! The result is real vector shapes: after every edit (`refresh`, from `Session::edit_with` and
//! when a document opens) each shape the user drew (a *source*) gets generated shape layers right
//! above it (marked `hrphoto:fxOf`) that draw the effect's result, and the source itself is drawn
//! at Fill [`HIDDEN`] so only the result shows. Where the effect masks hide the effect, a
//! generated copy of the source shows instead. Sources stay selectable and editable, and a click
//! on a generated shape picks its source. PSD, SVG and `.pcraft` therefore see ordinary shapes.
//! Expand keeps the generated shapes as plain ones, drops the sources and the vector effects.
//! Regeneration is skipped while nothing it depends on changed (`hrphoto:fxKey`). Files from
//! before kept the settings in the Vector layer's XMP (`hrphoto:vectorFx`): they move into the
//! Effects list when the document opens ([`migrate`]).

use std::sync::Arc;

use photocraft_color::BlendMode;
use photocraft_doc::{Document, Layer, LayerId, SmartFilter, SmartObject};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::vector_cmds::bad;
use crate::{EngineError, Result, Session};

// fork(vector-effects): Lattice Warp, Trim Path, Roughen, Zig Zag, Round Corners, Pucker & Bloat, Twist, Repeat,
// Halftone, Line Fill, Scribble (UPSTREAM.md › More live vector effects).
#[path = "hr_vector_fx_more.rs"]
pub mod more;
// fork(vector-effects): vector effects on single shapes in a Vector layer, and Copy Shape (UPSTREAM.md › Vector
// Effects test notes).
#[path = "hr_vector_fx_shape.rs"]
pub mod shape;
#[path = "hr_vector_fx_copy.rs"]
mod copy;
// fork(masks, vector-effects): every effect's own mask on what the layer draws as vectors (UPSTREAM.md › Effect masks on
// Vector layers).
#[path = "hr_vector_fx_masks.rs"]
mod masks;

const CMD: &str = "vector.effects";
/// The command (and stage command) of a Symmetry effect.
pub const SYMMETRY: &str = "vector.fx.symmetry";
/// The command (and stage command) of an Offset Path effect.
pub const OFFSET: &str = "vector.fx.offsetPath";
/// Settings of files from before the Effects list (migrated on open).
const FX: &str = "hrphoto:vectorFx";
const KEY: &str = "hrphoto:fxKey";
const OF: &str = "hrphoto:fxOf";
/// On a generated shape: its source's own Fill opacity, given back when the effect goes.
const FILL: &str = "hrphoto:fxFill";

/// The Fill opacity a source shape is drawn at while an effect shows its result instead: an exact
/// value no one types, so a shape that leaves the Vector layer gets its Fill back.
pub const HIDDEN: f32 = 1.0e-6;

/// More generated shapes than one Vector layer gets; past this the effect stops adding.
const MAX_GENERATED: usize = 4000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Symmetry {
    /// "vertical" | "horizontal" | "both" | "radial".
    pub mode: String,
    /// Radial copies, 3 to 32.
    pub copies: u32,
    /// Radial: mirror each copy too (a kaleidoscope).
    pub mirror: bool,
    pub center: [f64; 2],
    /// The axis' turn, degrees.
    pub angle: f64,
    /// Merge each shape with its mirror images into one.
    pub weld: bool,
    /// Cut each shape at the axis first, so only one side is mirrored.
    pub clip: bool,
}

impl Default for Symmetry {
    fn default() -> Self {
        Symmetry { mode: "vertical".into(), copies: 6, mirror: false, center: [0.0, 0.0], angle: 0.0, weld: false, clip: false }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Offset {
    /// How far (px), always positive; `inside` shrinks.
    pub distance: f64,
    pub inside: bool,
    /// "round" | "miter" | "bevel".
    pub join: String,
    pub miter_limit: f64,
}

impl Default for Offset {
    fn default() -> Self {
        Offset { distance: 10.0, inside: false, join: "round".into(), miter_limit: 4.0 }
    }
}

/// One vector effect, as it runs.
#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    Symmetry(Symmetry),
    Offset(Offset),
    /// The effects of [`more`].
    More(more::Fx),
}

impl Op {
    fn does_something(&self) -> bool {
        match self {
            Op::Symmetry(_) => true,
            Op::Offset(o) => o.distance > 0.0,
            Op::More(fx) => fx.does_something(),
        }
    }
}

/// The settings of vector effect stage `f` (out-of-range values made safe), if it is one.
pub fn op_of(f: &SmartFilter) -> Option<Op> {
    let params = crate::fx_layer_cmds::run_params(&f.params);
    match f.command.as_str() {
        SYMMETRY => {
            let mut s: Symmetry = serde_json::from_value(params.into_owned()).unwrap_or_default();
            if !matches!(s.mode.as_str(), "vertical" | "horizontal" | "both" | "radial") {
                s.mode = "vertical".into();
            }
            s.copies = s.copies.clamp(2, 32);
            if !s.center.iter().chain([&s.angle]).all(|v| v.is_finite() && v.abs() < 1e7) {
                s.center = [0.0, 0.0];
                s.angle = 0.0;
            }
            Some(Op::Symmetry(s))
        }
        OFFSET => {
            let mut o: Offset = serde_json::from_value(params.into_owned()).unwrap_or_default();
            o.distance = if o.distance.is_finite() { o.distance.clamp(0.0, 5000.0) } else { 0.0 };
            o.miter_limit = if o.miter_limit.is_finite() { o.miter_limit.clamp(1.0, 500.0) } else { 4.0 };
            Some(Op::Offset(o))
        }
        c => more::parse(c, &params).map(Op::More),
    }
}

/// The vector effects that run on Vector layer `l`, bottom of its Effects list first: the shown
/// ones, while the list itself is on.
pub fn ops_of(l: &Layer) -> Vec<Op> {
    staged_ops(l).into_iter().map(|(_, op)| op).collect()
}

/// [`ops_of`] with the stage each comes from, for its effect mask.
fn staged_ops(l: &Layer) -> Vec<(&SmartFilter, Op)> {
    if !crate::hr_vector_layer::is_vector_layer(l) || !l.effects.enabled {
        return Vec::new();
    }
    let Some(sm) = l.effects.live.as_deref().filter(|sm| sm.filters_enabled) else { return Vec::new() };
    sm.smart_filters.iter().filter(|f| f.visible).filter_map(|f| op_of(f).map(|op| (f, op))).collect()
}

/// Whether `l`'s Effects list holds a vector effect (shown or not).
pub fn has_vector_stages(l: &Layer) -> bool {
    l.effects.live.as_deref().is_some_and(|sm| sm.smart_filters.iter().any(|f| photocraft_doc::is_vector_stage(&f.command)))
}

/// The Symmetry stages of Vector layer `l`: (index in its Effects list, shown, settings).
pub fn symmetry_stages(l: &Layer) -> Vec<(usize, bool, Symmetry)> {
    let Some(sm) = l.effects.live.as_deref() else { return Vec::new() };
    sm.smart_filters
        .iter()
        .enumerate()
        .filter_map(|(i, f)| match op_of(f)? {
            Op::Symmetry(s) => Some((i, f.visible && sm.filters_enabled && l.effects.enabled, s)),
            _ => None,
        })
        .collect()
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;")
}

fn unescape(s: &str) -> String {
    s.replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

pub(crate) fn attr(xmp: &str, name: &str) -> Option<String> {
    let pat = format!(" {name}=\"");
    let start = xmp.find(&pat)? + pat.len();
    let rest = xmp.get(start..)?;
    let end = rest.find('"')?;
    Some(unescape(rest.get(..end)?))
}

/// `xmp` with attribute `name` set to `value` (removed with `None`) on its description.
pub(crate) fn with_attr(xmp: &str, name: &str, value: Option<&str>) -> String {
    let pat = format!(" {name}=\"");
    let mut s = xmp.to_string();
    if let Some(start) = s.find(&pat)
        && let Some(len) = s.get(start + pat.len()..).and_then(|r| r.find('"'))
    {
        s.replace_range(start..start + pat.len() + len + 1, "");
    }
    if let Some(v) = value
        && let Some(at) = s.find("/></rdf:RDF>").or_else(|| s.find("/>"))
    {
        s.insert_str(at, &format!(" {name}=\"{}\"", escape(v)));
    }
    s
}

/// A stage of vector effect `command` with `params`.
fn stage(command: &str, params: Value, visible: bool) -> SmartFilter {
    SmartFilter { command: command.into(), params, blend: BlendMode::Normal, opacity: 1.0, visible }
}

/// Files from before the Effects list: settings in the Vector layer's XMP become stages (Offset
/// below Symmetry, the order they ran in), and the XMP attribute goes.
pub fn migrate(doc: &mut Document) {
    let ids: Vec<LayerId> = doc.walk().into_iter().filter(|(_, _, l)| l.xmp.as_deref().is_some_and(|x| x.contains(FX))).map(|(_, _, l)| l.id).collect();
    for id in ids {
        let Some(l) = doc.layer_mut(id) else { continue };
        let x = l.xmp.as_deref().unwrap_or_default().to_string();
        let old: Option<Value> = attr(&x, FX).and_then(|j| serde_json::from_str(&j).ok());
        l.xmp = Some(Arc::from(with_attr(&with_attr(&x, FX, None), KEY, None)));
        let Some(old) = old else { continue };
        let mut stages = Vec::new();
        for (key, command) in [("offset", OFFSET), ("symmetry", SYMMETRY)] {
            if let Some(Value::Object(o)) = old.get(key) {
                let visible = o.get("enabled").and_then(Value::as_bool).unwrap_or(true);
                let params: serde_json::Map<String, Value> = o.iter().filter(|(k, _)| k.as_str() != "enabled").map(|(k, v)| (k.clone(), v.clone())).collect();
                stages.push(stage(command, Value::Object(params), visible));
            }
        }
        if stages.is_empty() || !crate::hr_vector_layer::is_vector_layer(l) {
            continue;
        }
        if l.effects.live.is_none() {
            l.effects.enabled = true;
        }
        let sm = l.effects.live.get_or_insert_with(|| Box::new(SmartObject::live()));
        // Below any pixel effects: they ran on the shapes' result before too.
        for (i, st) in stages.into_iter().enumerate() {
            sm.smart_filters.insert(i, st);
        }
        crate::fx_layer_cmds::tidy_stages(l);
    }
}

pub(crate) fn generated_marker(source: LayerId, fill: f32) -> Arc<str> {
    Arc::from(format!(
        "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\" xmlns:hrphoto=\"https://github.com/highresno/photocraft/ns/1.0/\" {OF}=\"{}\" {FILL}=\"{fill}\"/></rdf:RDF></x:xmpmeta>",
        source.0
    ))
}

/// The own Fill opacity of every source, as its generated shapes remember it.
fn remembered_fills(doc: &Document) -> std::collections::HashMap<u64, f32> {
    doc.walk()
        .into_iter()
        .filter_map(|(_, _, l)| {
            let x = l.xmp.as_deref()?;
            let src: u64 = attr(x, OF)?.parse().ok()?;
            let fill: f32 = attr(x, FILL)?.parse().ok()?;
            fill.is_finite().then_some((src, fill.clamp(0.0, 1.0)))
        })
        .collect()
}

/// Source `l`'s own Fill opacity: what it has now unless the effect hid it, else what its
/// generated shapes remember, else full.
fn own_fill(l: &Layer, remembered: &std::collections::HashMap<u64, f32>) -> f32 {
    if l.fill_opacity == HIDDEN { remembered.get(&l.id.0).copied().unwrap_or(1.0) } else { l.fill_opacity }
}

/// Whether `l` is a shape an effect generated.
pub fn is_generated(l: &Layer) -> bool {
    l.xmp.as_deref().is_some_and(|x| x.contains(OF))
}

/// fork(vector-effects): the shapes Repeat › Along a Path can follow for an effect on `layer` (a Vector layer or
/// a shape in one): the drawn shapes of its Vector layer, top first, as (id, name).
pub fn guide_choices(doc: &Document, layer: LayerId) -> Vec<(u64, String)> {
    let Some(v) = crate::hr_vector_layer::owner(doc, layer).and_then(|v| doc.layer(v)) else { return Vec::new() };
    sources(v).into_iter().rev().map(|l| (l.id.0, l.name.clone())).collect()
}

/// The source shape a generated shape `id` draws, while it is still there (a click on a generated
/// shape picks it).
pub fn source_of(doc: &Document, id: LayerId) -> Option<LayerId> {
    let l = doc.layer(id)?;
    let src = LayerId(attr(l.xmp.as_deref()?, OF)?.parse().ok()?);
    doc.layer(src).is_some().then_some(src)
}

/// fork(vector-effects): `active` moved off a live effect's result onto the shape it came from (or cleared when
/// that is gone), so nothing edits a result before Apply.
pub fn not_generated(doc: &Document, active: &mut Option<LayerId>) {
    if let Some(id) = *active
        && doc.layer(id).is_some_and(is_generated)
    {
        *active = source_of(doc, id).filter(|s| doc.layer(*s).is_some_and(|l| !is_generated(l)));
    }
}

// fork(vector-effects): the parts of this effect engine, split by job (no behaviour of their own).
#[path = "hr_vector_fx_geom.rs"]
mod geom;
#[path = "hr_vector_fx_regen.rs"]
mod regen;
#[path = "hr_vector_fx_cmds.rs"]
mod cmds;
use geom::{Ctx, Look, geometry, pieces, transformed};
pub use regen::{follow_layer_move, refresh};
pub(crate) use regen::{baked_name, has_pixel_effects};
use regen::sources;
pub use cmds::specs;
pub(crate) use cmds::expand;

#[cfg(test)]
#[path = "hr_vector_fx_tests.rs"]
mod tests;
