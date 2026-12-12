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

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use photocraft_color::{BlendMode, Color};
use photocraft_doc::{Document, Fill, Layer, LayerContent, LayerId, LayerMask, Path, ShapeLayer, ShapeStroke, SmartFilter, SmartObject};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use vectorcraft_geom::{Anchor, PathData, Point, SubPath};
use vectorcraft_pathops as po;

use super::hr_pathfinder_cmds::filled_area;
use super::hr_vector_tools_cmds::{path_data, to_photo_like};
use crate::commands::CommandSpec;
use crate::vector_cmds::{bad, refresh_shape};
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

fn generated_marker(source: LayerId, fill: f32) -> Arc<str> {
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

type M = [f64; 6];

fn apply(m: &M, p: Point) -> Point {
    Point::new(m[0] * p.x + m[2] * p.y + m[4], m[1] * p.x + m[3] * p.y + m[5])
}

fn about(c: [f64; 2], (a, b, cc, d): (f64, f64, f64, f64)) -> M {
    [a, b, cc, d, c[0] - (a * c[0] + cc * c[1]), c[1] - (b * c[0] + d * c[1])]
}

fn reflect(c: [f64; 2], axis_deg: f64) -> M {
    let t = (2.0 * axis_deg).to_radians();
    about(c, (t.cos(), t.sin(), t.sin(), -t.cos()))
}

fn rotate(c: [f64; 2], deg: f64) -> M {
    let t = deg.to_radians();
    about(c, (t.cos(), t.sin(), -t.sin(), t.cos()))
}

fn transformed(pd: &PathData, m: &M) -> PathData {
    PathData::new(
        pd.subpaths
            .iter()
            .map(|sp| {
                let anchors: Vec<Anchor> = sp.anchors.iter().map(|a| Anchor { p: apply(m, a.p), h_in: apply(m, a.h_in), h_out: apply(m, a.h_out), kind: a.kind }).collect();
                SubPath::new(anchors, sp.closed)
            })
            .collect(),
    )
}

/// The copies Symmetry adds (identity left out).
fn copies(s: &Symmetry) -> Vec<M> {
    let c = s.center;
    match s.mode.as_str() {
        "horizontal" => vec![reflect(c, s.angle)],
        "both" => vec![reflect(c, 90.0 + s.angle), reflect(c, s.angle), rotate(c, 180.0)],
        "radial" => {
            let n = s.copies.clamp(2, 32);
            let span = 360.0 / f64::from(n);
            let mut out: Vec<M> = (1..n).map(|k| rotate(c, span * f64::from(k))).collect();
            if s.mirror {
                out.extend((0..n).map(|k| reflect(c, s.angle + 90.0 + span * f64::from(k) / 2.0)));
            }
            out
        }
        _ => vec![reflect(c, 90.0 + s.angle)],
    }
}

/// The part of the plane Clip keeps for a shape centred at `at`: the side (quadrant, wedge) of
/// the axes it is on, as a big polygon.
fn clip_domain(s: &Symmetry, at: [f64; 2]) -> PathData {
    const R: f64 = 1.0e6;
    let c = s.center;
    let dir = |deg: f64| {
        let t = deg.to_radians();
        [t.cos(), t.sin()]
    };
    let side = |axis: f64| {
        let u = dir(axis);
        let n = [-u[1], u[0]];
        if (at[0] - c[0]) * n[0] + (at[1] - c[1]) * n[1] >= 0.0 { n } else { [-n[0], -n[1]] }
    };
    let poly = |pts: Vec<[f64; 2]>| PathData::new(vec![SubPath::polyline(&pts.iter().map(|q| Point::new(q[0], q[1])).collect::<Vec<_>>(), true)]);
    let half = |axis: f64| {
        let u = dir(axis);
        let n = side(axis);
        poly(vec![
            [c[0] - R * u[0], c[1] - R * u[1]],
            [c[0] + R * u[0], c[1] + R * u[1]],
            [c[0] + R * u[0] + R * n[0], c[1] + R * u[1] + R * n[1]],
            [c[0] - R * u[0] + R * n[0], c[1] - R * u[1] + R * n[1]],
        ])
    };
    match s.mode.as_str() {
        "horizontal" => half(s.angle),
        "both" => {
            let (a, b) = (side(90.0 + s.angle), side(s.angle));
            poly(vec![c, [c[0] + R * a[0], c[1] + R * a[1]], [c[0] + R * (a[0] + b[0]), c[1] + R * (a[1] + b[1])], [c[0] + R * b[0], c[1] + R * b[1]]])
        }
        "radial" => {
            let n = f64::from(s.copies.clamp(2, 32));
            let span = if s.mirror { 180.0 / n } else { 360.0 / n };
            let base = s.angle - 90.0;
            let theta = (at[1] - c[1]).atan2(at[0] - c[0]).to_degrees();
            let k = ((theta - base) / span).floor();
            let a0 = base + k * span;
            let pts: Vec<[f64; 2]> = std::iter::once(c)
                .chain((0..=8).map(|i| {
                    let d = dir(a0 + span * f64::from(i) / 8.0);
                    [c[0] + R * d[0], c[1] + R * d[1]]
                }))
                .collect();
            poly(pts)
        }
        _ => half(90.0 + s.angle),
    }
}

fn center_of(pd: &PathData) -> [f64; 2] {
    let pts: Vec<Point> = pd.subpaths.iter().flat_map(|sp| sp.anchors.iter().map(|a| a.p)).collect();
    if pts.is_empty() {
        return [0.0, 0.0];
    }
    let n = pts.len() as f64;
    [pts.iter().map(|p| p.x).sum::<f64>() / n, pts.iter().map(|p| p.y).sum::<f64>() / n]
}

fn nz() -> vectorcraft_geom::FillRule {
    vectorcraft_geom::FillRule::NonZero
}

/// fork(vector-effects): what a source's effects need from the rest of its Vector layer (UPSTREAM.md › More live
/// vector effects): the outline Repeat along a path follows, and the next shape up, which Blend
/// blends into.
#[derive(Clone, Copy, Default)]
struct Ctx<'a> {
    guide: Option<&'a PathData>,
    next: Option<&'a ShapeLayer>,
    /// fork(vector-effects): Trim Path over all the layer's shapes as one run: (the Trim stage's index, how far
    /// into the run this shape starts, the run's length) (UPSTREAM.md › Vector Effects test notes).
    trim: Option<(usize, f64, f64)>,
    /// fork(vector-effects): the shapes Copy Shape stages copy (UPSTREAM.md › Vector Effects test notes).
    copies: Option<&'a copy::CopyMap>,
}

/// A piece's own fill and stroke, when it differs from its source's (Blend's steps).
type Look = (Option<Fill>, Option<ShapeStroke>);

fn lerp_color(a: &Color, b: &Color, t: f32) -> Color {
    if a.mode != b.mode {
        return if t < 0.5 { *a } else { *b };
    }
    let mut c = *a;
    for (x, y) in c.c.iter_mut().zip(b.c) {
        *x += (y - *x) * t;
    }
    c.alpha += (b.alpha - c.alpha) * t;
    c
}

fn lerp_fill(a: &Option<Fill>, b: &Option<Fill>, t: f32) -> Option<Fill> {
    match (a, b) {
        (Some(Fill::Solid(x)), Some(Fill::Solid(y))) => Some(Fill::Solid(lerp_color(x, y, t))),
        _ => if t < 0.5 { a.clone() } else { b.clone() },
    }
}

fn lerp_stroke(a: &Option<ShapeStroke>, b: &Option<ShapeStroke>, t: f32) -> Option<ShapeStroke> {
    match (a, b) {
        (Some(x), Some(y)) => {
            let mut s = x.clone();
            s.width += (y.width - x.width) * t;
            s.opacity += (y.opacity - x.opacity) * t;
            if let (Fill::Solid(p), Fill::Solid(q)) = (&x.paint, &y.paint) {
                s.paint = Fill::Solid(lerp_color(p, q, t));
            }
            Some(s)
        }
        _ => if t < 0.5 { a.clone() } else { b.clone() },
    }
}

/// The pieces source shape `sh` turns into under `ops`, run in order, each with its own look
/// when it has one.
fn pieces(sh: &ShapeLayer, ops: &[Op], ctx: Ctx) -> Vec<(Path, Option<Look>)> {
    let filled = sh.fill.is_some() && sh.path.subpaths.iter().all(|sp| sp.closed);
    let (geoms, looks) = geometry(sh, ops, ctx);
    // fork(vector-effects): a filled shape cut open (Trim Path, often after Offset Path made it one closed area)
    // shows as a line: a fill would close the cut again. With no stroke the line takes the fill's
    // paint (UPSTREAM.md › Vector Effects test notes).
    let cut_look = || -> Look {
        let stroke = sh.stroke.clone().or_else(|| sh.fill.clone().map(|paint| ShapeStroke { paint, width: 2.0, ..ShapeStroke::default() }));
        (None, stroke)
    };
    geoms
        .iter()
        .zip(looks)
        .map(|(pd, look)| {
            let cut = filled && look.is_none() && pd.subpaths.iter().any(|sp| !sp.closed);
            (pd, if cut { Some(cut_look()) } else { look })
        })
        .filter(|(pd, _)| !pd.is_empty())
        .map(|(pd, look)| (if filled { to_photo_like(pd, &Path::default()) } else { to_photo_like(pd, &sh.path) }, look))
        .filter(|(p, _)| p.subpaths.iter().any(|sp| sp.knots.len() >= 2))
        .collect()
}

/// [`pieces`] as geometry, with each piece's look.
fn geometry(sh: &ShapeLayer, ops: &[Op], ctx: Ctx) -> (Vec<PathData>, Vec<Option<Look>>) {
    let filled = sh.fill.is_some() && sh.path.subpaths.iter().all(|sp| sp.closed);
    let base = if filled { filled_area(&sh.path).unwrap_or_else(|_| path_data(&sh.path)) } else { path_data(&sh.path) };
    // Open (stroke-only) paths are mirrored but not offset, welded or clipped.
    let as_area = filled;
    let mut geoms: Vec<PathData> = vec![base];
    let mut looks: Vec<Option<Look>> = vec![None];
    for (k, op) in ops.iter().enumerate() {
        let before = geoms.len();
        match op {
            Op::Offset(o) => {
                if o.distance <= 0.0 {
                    continue;
                }
                let join = match o.join.as_str() {
                    "miter" => po::Join::Miter,
                    "bevel" => po::Join::Bevel,
                    _ => po::Join::Round,
                };
                let d = if o.inside { -o.distance } else { o.distance };
                let ml = o.miter_limit.clamp(1.0, 500.0);
                // fork(vector-effects): stroke-only shapes are offset too: a closed outline grows or shrinks, an
                // open one becomes the outline round it at that distance (UPSTREAM.md › Vector
                // Effects test notes).
                geoms = geoms.iter().map(|g| if as_area { po::try_offset_path(g, d, join, ml).unwrap_or_default() } else { offset_line(g, d, join, ml) }).collect();
            }
            Op::Symmetry(s) => {
                let mut out: Vec<PathData> = Vec::new();
                for g in &geoms {
                    let g = if s.clip && as_area {
                        let dom = clip_domain(s, center_of(g));
                        po::try_boolean(g, nz(), &dom, nz(), po::BoolOp::Intersect, po::DEFAULT_PRECISION).unwrap_or_default()
                    } else {
                        g.clone()
                    };
                    if g.is_empty() {
                        continue;
                    }
                    let mut all = vec![g.clone()];
                    all.extend(copies(s).iter().map(|m| transformed(&g, m)));
                    if s.weld && as_area {
                        let list: Vec<(&PathData, vectorcraft_geom::FillRule)> = all.iter().map(|p| (p, nz())).collect();
                        match po::try_unite_all(&list) {
                            Ok(u) => out.push(u),
                            Err(_) => out.extend(all),
                        }
                    } else {
                        out.extend(all);
                    }
                    if out.len() >= MAX_GENERATED {
                        break;
                    }
                }
                out.truncate(MAX_GENERATED);
                geoms = out;
            }
            Op::More(more::Fx::Blend(b)) => {
                let Some(next) = ctx.next else { continue };
                // The next shape as the effects below this one leave it.
                let (theirs, _) = geometry(next, ops.get(..k).unwrap_or_default(), Ctx { next: None, trim: None, ..ctx });
                let mine = PathData::new(geoms.iter().flat_map(|g| g.subpaths.iter().cloned()).collect());
                let theirs = PathData::new(theirs.iter().flat_map(|g| g.subpaths.iter().cloned()).collect());
                for (pd, t) in more::blend_paths(&mine, &theirs, b.steps) {
                    let t = t as f32;
                    looks.push(Some((lerp_fill(&sh.fill, &next.fill, t), lerp_stroke(&sh.stroke, &next.stroke, t))));
                    geoms.push(pd);
                }
            }
            Op::More(more::Fx::Copy(c)) => {
                let Some(picked) = ctx.copies.and_then(|m| m.get(&(c.source, c.appearance == "effects"))) else { continue };
                (geoms, looks) = copy::apply(c, &geoms, picked);
                if geoms.is_empty() {
                    return (Vec::new(), Vec::new());
                }
                continue;
            }
            Op::More(more::Fx::Trim(t)) if !t.individually && ctx.trim.is_some_and(|(i, _, _)| i == k) => {
                let (_, before, total) = ctx.trim.unwrap_or_default();
                let all = PathData::new(geoms.iter().flat_map(|g| g.subpaths.iter().cloned()).collect());
                geoms = vec![more::trim_run(&all, t, before, total)];
            }
            // fork(vector-effects): fill patterns replace the fill, the stroke or both; the other paint is drawn
            // as it is (UPSTREAM.md › Vector Effects test notes).
            Op::More(fx) if more::pattern_targets(fx).is_some() => {
                let on = more::pattern_targets(fx).cloned().unwrap_or_default();
                let mut g2: Vec<PathData> = Vec::new();
                let mut l2: Vec<Option<Look>> = Vec::new();
                for (g, look) in geoms.iter().zip(&looks) {
                    let (fill, stroke) = look.clone().unwrap_or_else(|| (sh.fill.clone(), sh.stroke.clone()));
                    if let Some(f) = fill.as_ref().filter(|_| as_area) {
                        g2.push(if on.fill { more::pattern_in(fx, g) } else { g.clone() });
                        l2.push(Some((Some(f.clone()), None)));
                    }
                    if let Some(st) = &stroke {
                        if on.stroke {
                            let ring = po::outline_stroke(g, f64::from(st.width.max(0.0)), po::Cap::Butt, po::Join::Round, 4.0);
                            g2.push(more::pattern_in(fx, &ring));
                            l2.push(Some((Some(st.paint.clone()), None)));
                        } else {
                            g2.push(g.clone());
                            l2.push(Some((None, Some(st.clone()))));
                        }
                    }
                    if g2.len() >= MAX_GENERATED {
                        break;
                    }
                }
                geoms = g2;
                looks = l2;
            }
            Op::More(fx) => {
                geoms = more::apply(fx, std::mem::take(&mut geoms), as_area, ctx.guide);
                geoms.truncate(MAX_GENERATED);
            }
        }
        // Copies come whole sets at a time: each keeps the look of what it copies.
        if geoms.len() != looks.len() {
            looks = if before > 0 && geoms.len().is_multiple_of(before) { looks.iter().cycle().take(geoms.len()).cloned().collect() } else { vec![None; geoms.len()] };
        }
        let kept: Vec<(PathData, Option<Look>)> = geoms.into_iter().zip(looks).filter(|(g, _)| !g.is_empty()).collect();
        (geoms, looks) = kept.into_iter().unzip();
        if geoms.is_empty() {
            return (Vec::new(), Vec::new());
        }
    }
    (geoms, looks)
}

/// Offset Path on a stroke-only outline: closed subpaths grow (shrink) as areas, open ones turn
/// into the closed outline at distance `d` round them (outside only).
fn offset_line(g: &PathData, d: f64, join: po::Join, ml: f64) -> PathData {
    let (closed, open): (Vec<SubPath>, Vec<SubPath>) = g.subpaths.iter().cloned().partition(|sp| sp.closed);
    let mut out: Vec<SubPath> = Vec::new();
    if !closed.is_empty() {
        out.extend(po::try_offset_path(&PathData::new(closed), d, join, ml).unwrap_or_default().subpaths);
    }
    if !open.is_empty() && d > 0.0 {
        out.extend(po::outline_stroke(&PathData::new(open), 2.0 * d, po::Cap::Round, join, ml).subpaths);
    }
    PathData::new(out)
}

/// The source shapes in Vector layer `v` (not generated), document order.
fn sources(v: &Layer) -> Vec<&Layer> {
    fn rec<'a>(layers: &'a [Layer], out: &mut Vec<&'a Layer>) {
        for l in layers {
            if let Some(c) = l.children() {
                rec(c, out);
            } else if matches!(l.content, LayerContent::Shape(_)) && !is_generated(l) {
                out.push(l);
            }
        }
    }
    let mut out = Vec::new();
    if let Some(c) = v.children() {
        rec(c, &mut out);
    }
    out
}

/// The box round shape `l`'s anchors: [x0, y0, x1, y1].
fn anchor_box(l: &Layer) -> Option<[f64; 4]> {
    let LayerContent::Shape(sh) = &l.content else { return None };
    let mut b: Option<[f64; 4]> = None;
    for k in sh.path.subpaths.iter().flat_map(|sp| sp.knots.iter()) {
        let r = b.get_or_insert([k.anchor.x, k.anchor.y, k.anchor.x, k.anchor.y]);
        *r = [r[0].min(k.anchor.x), r[1].min(k.anchor.y), r[2].max(k.anchor.x), r[3].max(k.anchor.y)];
    }
    b
}

/// fork(vector-effects): when an edit moves every shape of a Vector layer by the same amount (the layer itself
/// was moved: it is the active layer, or it has more than one shape and all moved together), the
/// points its effects place on the image (Symmetry's axis, Repeat's centre, Lattice Warp's grid)
/// move with them. A move of one shape inside the layer leaves the axis where it is, so the shape
/// moves relative to its mirror (UPSTREAM.md › Vector Effects test notes).
pub fn follow_layer_move(before: &Document, doc: &mut Document, active: Option<LayerId>) {
    let moved: Vec<(LayerId, [f64; 2])> = doc
        .walk()
        .into_iter()
        .filter(|(_, _, l)| crate::hr_vector_layer::is_vector_layer(l) && has_vector_stages(l))
        .filter_map(|(_, _, l)| {
            let old = before.layer(l.id)?;
            let (now, was) = (sources(l), sources(old));
            if now.is_empty() || now.len() != was.len() || !(active == Some(l.id) || now.len() > 1) {
                return None;
            }
            let mut d: Option<[f64; 2]> = None;
            for (a, b) in now.iter().zip(&was) {
                if a.id != b.id {
                    return None;
                }
                let (na, nb) = (anchor_box(a)?, anchor_box(b)?);
                let dd = [na[0] - nb[0], na[1] - nb[1]];
                let same_size = ((na[2] - na[0]) - (nb[2] - nb[0])).abs() < 1e-6 && ((na[3] - na[1]) - (nb[3] - nb[1])).abs() < 1e-6;
                if !same_size || d.is_some_and(|d| (d[0] - dd[0]).abs() > 1e-6 || (d[1] - dd[1]).abs() > 1e-6) {
                    return None;
                }
                d = Some(dd);
            }
            d.filter(|d| (d[0].abs() > 1e-9 || d[1].abs() > 1e-9) && d.iter().all(|v| v.is_finite())).map(|d| (l.id, d))
        })
        .collect();
    for (vid, d) in moved {
        let Some(sm) = doc.layer_mut(vid).and_then(|l| l.effects.live.as_deref_mut()) else { continue };
        for f in &mut sm.smart_filters {
            let keys: &[(&str, usize)] = match f.command.as_str() {
                SYMMETRY | more::REPEAT => &[("center", 2)],
                more::LATTICE => &[("rect", 4)],
                _ => continue,
            };
            for (key, n) in keys {
                if let Some(Value::Array(a)) = f.params.get_mut(*key)
                    && a.len() == *n
                {
                    for (i, v) in a.iter_mut().enumerate() {
                        if let Some(x) = v.as_f64() {
                            *v = json!(x + d[i % 2]);
                        }
                    }
                }
            }
        }
    }
}

/// fork(vector-effects): what shape `l`'s pixel effects are (settings, switches, masks), for [`key_of`].
fn pixel_effects_print(l: &Layer) -> String {
    let mut out = format!("{}|{:?}", l.effects.enabled, l.effects.items);
    if let Some(sm) = l.effects.live.as_deref() {
        out += &format!("|{}|{}", sm.filters_enabled, serde_json::to_string(&sm.smart_filters).unwrap_or_default());
        if let Some(m) = &sm.filter_mask {
            out += &format!("|{:?}", crate::fx_layer_cmds::mask_fingerprint(m));
        }
    }
    for (id, m) in &l.effects.stage_masks {
        out += &format!("|{id}:{:?}", crate::fx_layer_cmds::mask_fingerprint(m));
    }
    out
}

fn key_of(ops: &[Op], masks: &[[u8; 32]], srcs: &[&Layer], remembered: &std::collections::HashMap<u64, f32>) -> String {
    let mut h = DefaultHasher::new();
    format!("{ops:?}").hash(&mut h);
    masks.hash(&mut h);
    for l in srcs {
        if let LayerContent::Shape(sh) = &l.content {
            l.id.0.hash(&mut h);
            format!("{:?}{:?}{:?}{}{}{:?}{}", sh.path, sh.fill, sh.stroke, l.visible, l.opacity, l.blend, own_fill(l, remembered)).hash(&mut h);
            format!("{:?}", shape::own_ops(l)).hash(&mut h);
            // fork(vector-effects): the shape's pixel effects too: their results carry them, so a blur added to a
            // shape under Roughen shows at once (UPSTREAM.md › Effects work the same everywhere).
            pixel_effects_print(l).hash(&mut h);
        }
    }
    format!("{:016x}", h.finish())
}

/// What a Vector layer's own effects do for one on/off combination of its masked effects
/// (hr_vector_fx_masks): the layer's vector effects that run, the Color Overlay, and what Repeat
/// along a path, Blend and Trim Path need from all its shapes.
struct LayerVariant<'s> {
    ops: Vec<Op>,
    overlay: Option<Color>,
    guide_id: Option<LayerId>,
    guide_pd: Option<PathData>,
    blends: bool,
    chain: Vec<&'s Layer>,
    trim_at: Option<usize>,
    runs: Vec<(LayerId, f64)>,
    run_total: f64,
}

impl<'s> LayerVariant<'s> {
    /// The shape Blend blends shape `id` into: the next one up.
    fn next_after(&self, id: LayerId) -> Option<&'s ShapeLayer> {
        if !self.blends {
            return None;
        }
        let i = self.chain.iter().position(|l| l.id == id)?;
        match &self.chain.get(i + 1)?.content {
            LayerContent::Shape(n) => Some(n),
            _ => None,
        }
    }
}

fn layer_variant<'s>(srcs: &[&'s Layer], ops: Vec<Op>, overlay: Option<Color>, copies: &copy::CopyMap) -> LayerVariant<'s> {
    // fork(vector-effects): Repeat along a path follows the guide shape (the top one unless chosen), which only
    // guides; Blend blends each shape into the next one up (UPSTREAM.md › More live vector effects).
    let shown: Vec<&Layer> = srcs.iter().copied().filter(|l| l.visible && matches!(l.content, LayerContent::Shape(_))).collect();
    let guide_id = ops
        .iter()
        .filter_map(|op| if let Op::More(fx) = op { more::along_path(fx) } else { None })
        .next()
        .and_then(|r| shown.iter().find(|l| l.id.0 == r.guide).or_else(|| shown.last()).map(|l| l.id));
    let guide_id = guide_id.filter(|_| shown.len() > 1);
    let guide_pd = guide_id.and_then(|g| shown.iter().find(|l| l.id == g)).and_then(|l| if let LayerContent::Shape(sh) = &l.content { Some(path_data(&sh.path)) } else { None });
    let blends = ops.iter().any(|op| matches!(op, Op::More(more::Fx::Blend(_))));
    let chain: Vec<&Layer> = shown.iter().copied().filter(|l| Some(l.id) != guide_id).collect();
    // fork(vector-effects): Trim Path with "each path on its own" off runs over all the shapes one after another:
    // where each one starts in that run, measured where the Trim stage gets them (UPSTREAM.md ›
    // Vector Effects test notes).
    let trim_at = ops.iter().position(|op| matches!(op, Op::More(more::Fx::Trim(t)) if !t.individually));
    let mut runs: Vec<(LayerId, f64)> = Vec::new();
    let mut run_total = 0.0;
    if let Some(k) = trim_at
        && chain.len() > 1
    {
        for l in &chain {
            if let LayerContent::Shape(sh) = &l.content {
                let upto: Vec<Op> = shape::own_ops(l).into_iter().chain(ops.get(..k).unwrap_or_default().iter().cloned()).collect();
                let (g, _) = geometry(sh, &upto, Ctx { guide: guide_pd.as_ref(), next: None, trim: None, copies: Some(copies) });
                runs.push((l.id, run_total));
                run_total += g.iter().map(more::path_length).sum::<f64>();
            }
        }
    }
    LayerVariant { ops, overlay, guide_id, guide_pd, blends, chain, trim_at, runs, run_total }
}

/// Vector Stroke effects of Vector layer `v` on top of it, round `covered`, each with its own
/// mask times the overall Effects mask `o_mask` (UPSTREAM.md › Effect masks on Vector layers).
#[allow(clippy::too_many_arguments)]
fn add_strokes<'a>(
    doc: &mut Document,
    snapshot: &Document,
    v: &'a Layer,
    native_staged: &[(&'a SmartFilter, photocraft_doc::Effect, f32, BlendMode)],
    o_mask: Option<&'a LayerMask>,
    mask_set: &mut masks::Masks<'a>,
    covered: &[PathData],
    keep_generated: &mut Vec<LayerId>,
) {
    for (f, fx, opacity, _) in native_staged {
        let photocraft_doc::Effect::Stroke(st) = fx else { continue };
        let factors: Vec<masks::Factor> = crate::fx_layer_cmds::layer_stage_mask(v, f).map(|m| (m, false)).into_iter().chain(o_mask.map(|o| (o, false))).collect();
        let shown = mask_set.product(&factors);
        if shown.nowhere() {
            continue;
        }
        let Some(mut shape) = super::hr_vector_native::stroke_shape(covered, st, *opacity) else { continue };
        refresh_shape(snapshot, &mut shape);
        let Some(top) = doc.layer(v.id).and_then(|l| l.children()).and_then(|c| c.last()).map(|l| l.id) else { continue };
        let mut g = super::hr_vector_native::stroke_layer(shape, st.common.blend);
        g.xmp = Some(generated_marker(v.id, 1.0));
        g.mask = shown.mask();
        keep_generated.push(doc.insert_above(Some(top), g));
    }
}

/// fork(vector-effects): whether drawn shape `src` has pixel effects (blur, shadow…) that show: its results then
/// share one run of them ([`finish_held`]).
pub(crate) fn has_pixel_effects(src: &Layer) -> bool {
    src.effects.enabled
        && (src.effects.items.iter().any(photocraft_doc::Effect::enabled)
            || src.effects.live.as_deref().is_some_and(|sm| sm.filters_enabled && sm.smart_filters.iter().any(|f| f.visible && !photocraft_doc::is_vector_filter(f))))
}

/// Put result `g` above `below` now, or hold it for [`finish_held`].
fn place(doc: &mut Document, below: &mut LayerId, held: &mut Option<Vec<Layer>>, keep: &mut Vec<LayerId>, g: Layer) {
    match held {
        Some(h) => h.push(g),
        None => {
            *below = doc.insert_above(Some(*below), g);
            keep.push(*below);
        }
    }
}

/// fork(vector-effects): the results of shape `src` (which has pixel effects) go in, above `below`. One result
/// keeps the shape's effects itself; several (Repeat, Symmetry, an effect mask's split) go in one
/// generated group that carries the shape's pixel effects, so a blur or shadow runs once on all of
/// them together, as in Vector, instead of once per copy (UPSTREAM.md › Effects work the same
/// everywhere).
fn finish_held(doc: &mut Document, src: &Layer, fill: f32, below: LayerId, results: Vec<Layer>, keep: &mut Vec<LayerId>) {
    if results.len() <= 1 {
        let mut below = below;
        for g in results {
            below = doc.insert_above(Some(below), g);
            keep.push(below);
        }
        return;
    }
    let children: Vec<Layer> = results
        .into_iter()
        .rev() // a group lists its children top first
        .map(|mut g| {
            g.effects = photocraft_doc::Effects::default();
            g.opacity = 1.0;
            g.blend = photocraft_color::BlendMode::Normal;
            g
        })
        .collect();
    let mut group = Layer::group(format!("{} (Effects)", src.name), children);
    group.effects = src.effects.clone();
    group.opacity = src.opacity;
    group.blend = if src.blend == photocraft_color::BlendMode::PassThrough { photocraft_color::BlendMode::Normal } else { src.blend };
    group.xmp = Some(generated_marker(src.id, fill));
    shape::strip_vector(&mut group);
    let ids: Vec<LayerId> = std::iter::once(&group).chain(group.children().unwrap_or_default()).map(|l| l.id).collect();
    doc.insert_above(Some(below), group);
    keep.extend(ids);
}

/// The name a generated layer keeps once Apply makes it the user's: its source's name, without
/// the suffix it was generated with (" (Effect)", " (Copy)", " (Blend)", " (Original)", and the
/// " (Effects)" of a group sharing a shape's pixel effects).
pub(crate) fn baked_name(name: &str) -> String {
    const SUFFIXES: [&str; 5] = [" (Effects)", " (Effect)", " (Copy)", " (Blend)", " (Original)"];
    let mut n = name;
    while let Some(rest) = SUFFIXES.iter().find_map(|s| n.strip_suffix(s)) {
        n = rest;
    }
    n.to_string()
}

/// A generated copy of source shape `src` as drawn, without its vector effects, showing through
/// `mask`: where effects are masked away.
fn original_copy(src: &Layer, fill: f32, mask: Option<LayerMask>) -> Layer {
    let mut g = src.duplicate();
    shape::strip_vector(&mut g);
    g.xmp = Some(generated_marker(src.id, fill));
    g.fill_opacity = fill;
    g.name = format!("{} (Original)", src.name);
    g.mask = mask;
    g
}

/// Brings every Vector layer's generated shapes up to date with its vector effects and sources,
/// and gives shapes outside such layers their Fill back. Cheap when nothing uses them.
pub fn refresh(doc: &mut Document) {
    // fork(vector-effects): Stroke and Color Overlay on a Vector layer are drawn as vectors (UPSTREAM.md ›
    // Vector-native effects).
    let natives = super::hr_vector_native::mark(doc);
    let rows = doc.walk();
    let legacy = rows.iter().any(|(_, _, l)| l.xmp.as_deref().is_some_and(|x| x.contains(FX)));
    let any = legacy
        || natives
        || rows.iter().any(|(_, _, l)| {
            l.xmp.as_deref().is_some_and(|x| x.contains(OF)) || has_vector_stages(l) || (l.fill_opacity == HIDDEN && matches!(l.content, LayerContent::Shape(_)))
        });
    drop(rows);
    if !any {
        return;
    }
    if legacy {
        migrate(doc);
    }
    let canvas = doc.bounds();
    let vectors: Vec<(LayerId, Vec<Op>)> = doc
        .walk()
        .into_iter()
        .filter(|(_, _, l)| crate::hr_vector_layer::is_vector_layer(l))
        // fork(vector-effects): or a shape in it has vector effects of its own (UPSTREAM.md › Vector Effects test notes).
        .map(|(_, _, l)| (l.id, ops_of(l), !super::hr_vector_native::effects_of(l).is_empty() || shape::any_own(l)))
        .filter(|(_, ops, native)| *native || ops.iter().any(Op::does_something))
        .map(|(id, ops, _)| (id, ops))
        .collect();
    let snapshot = doc.clone();
    let remembered = remembered_fills(&snapshot);
    let mut live_sources: Vec<LayerId> = Vec::new();
    let mut keep_generated: Vec<LayerId> = Vec::new();
    for (vid, ops) in &vectors {
        let Some(v) = snapshot.layer(*vid) else { continue };
        let srcs = sources(v);
        live_sources.extend(srcs.iter().map(|l| l.id));
        let native_fx = super::hr_vector_native::effects_of(v);
        // fork(vector-effects): Copy Shape's picked shapes, read now; a change to them regenerates.
        let copies = copy::map_for(&snapshot, ops, &srcs);
        let key = key_of(ops, &masks::key(v, &srcs), &srcs, &remembered) + &format!("{:016x}", {
            let mut h = DefaultHasher::new();
            format!("{native_fx:?}").hash(&mut h);
            let mut picked: Vec<_> = copies.iter().collect();
            picked.sort_by_key(|(k, _)| **k);
            format!("{picked:?}").hash(&mut h);
            h.finish()
        });
        // A source whose Fill was changed by hand shows again: regenerate (with that Fill).
        let fresh = v.xmp.as_deref().and_then(|x| attr(x, KEY)).is_some_and(|k| k == key) && srcs.iter().all(|l| l.fill_opacity == HIDDEN);
        if fresh {
            fn gen_ids(layers: &[Layer], out: &mut Vec<LayerId>) {
                for l in layers {
                    if is_generated(l) {
                        out.push(l.id); // fork(vector-effects): a generated group too (finish_held)
                    }
                    if let Some(c) = l.children() {
                        gen_ids(c, out);
                    }
                }
            }
            if let Some(c) = v.children() {
                gen_ids(c, &mut keep_generated);
            }
            continue;
        }
        // Drop the old results.
        let old: Vec<LayerId> = snapshot.walk().into_iter().filter(|(_, _, l)| is_generated(l) && crate::hr_vector_layer::owner(&snapshot, l.id) == Some(*vid)).map(|(_, _, l)| l.id).collect();
        for id in old {
            doc.remove(id);
        }
        // fork(masks, vector-effects): every effect's own mask, and the overall Effects mask, as for pixel effects
        // (UPSTREAM.md › Effect masks on Vector layers; hr_vector_fx_masks).
        let o_mask = v.effects.live.as_deref().and_then(crate::fx_layer_cmds::effects_mask);
        let stages = staged_ops(v);
        let native_staged = super::hr_vector_native::staged_effects_of(v);
        let layer_sw = masks::switches(
            v,
            stages.iter().map(|(f, _)| *f).chain(native_staged.iter().filter(|(_, fx, _, _)| matches!(fx, photocraft_doc::Effect::ColorOverlay { .. })).map(|(f, ..)| *f)),
            masks::MAX_SWITCHES,
        );
        let layer_bits = (1u32 << layer_sw.len()) - 1;
        let mut mask_set = masks::Masks::new(canvas);
        let mut variants: std::collections::HashMap<u32, LayerVariant> = std::collections::HashMap::new();
        let mut made = 0usize;
        // What the layer shows, for a vector Stroke effect round it.
        let mut covered: Vec<PathData> = Vec::new();
        for src in &srcs {
            let LayerContent::Shape(sh) = &src.content else { continue };
            if !src.visible {
                continue;
            }
            let fill = own_fill(src, &remembered);
            let mut below = src.id;
            // fork(vector-effects): results held back to share the shape's pixel effects (see `finish_held`).
            let mut held: Option<Vec<Layer>> = has_pixel_effects(src).then(Vec::new);
            // Where the overall Effects mask hides the effects, the drawn shape shows as it is.
            if let Some(o) = o_mask {
                let shown = mask_set.product(&[(o, true)]);
                if !shown.nowhere() {
                    place(doc, &mut below, &mut held, &mut keep_generated, original_copy(src, fill, shown.mask()));
                }
            }
            let own_stages = shape::staged_own_ops(src);
            let own_sw = masks::switches(src, own_stages.iter().map(|(f, _)| *f), masks::MAX_SWITCHES.saturating_sub(layer_sw.len()));
            for bits in 0..(1u32 << (layer_sw.len() + own_sw.len())) {
                let (lb, ob) = (bits & layer_bits, bits >> layer_sw.len());
                let factors: Vec<masks::Factor> = masks::factors(&layer_sw, lb).chain(masks::factors(&own_sw, ob)).chain(o_mask.map(|o| (o, false))).collect();
                let shown = mask_set.product(&factors);
                if shown.nowhere() {
                    continue;
                }
                let lv = variants.entry(lb).or_insert_with(|| {
                    let ops: Vec<Op> = stages.iter().filter(|(f, _)| !masks::off(&layer_sw, lb, f)).map(|(_, op)| op.clone()).collect();
                    let fx: Vec<_> = native_staged.iter().filter(|(f, ..)| !masks::off(&layer_sw, lb, f)).map(|(_, fx, o, b)| (fx.clone(), *o, *b)).collect();
                    layer_variant(&srcs, ops, super::hr_vector_native::overlay(&fx), &copies)
                });
                if Some(src.id) == lv.guide_id {
                    continue;
                }
                // fork(vector-effects): the shape's own vector effects run first, then the layer's.
                let own: Vec<Op> = own_stages.iter().filter(|(f, _)| !masks::off(&own_sw, ob, f)).map(|(_, op)| op.clone()).collect();
                if own.is_empty() && lv.ops.is_empty() && lv.overlay.is_none() {
                    // Every effect is masked away here: the drawn shape as it is.
                    if fill > 0.0 {
                        covered.extend(super::hr_vector_native::covered(sh, &path_data(&sh.path)));
                    }
                    place(doc, &mut below, &mut held, &mut keep_generated, original_copy(src, fill, shown.mask()));
                    continue;
                }
                let next = lv.next_after(src.id);
                let all_ops: Vec<Op> = own.iter().cloned().chain(lv.ops.iter().cloned()).collect();
                let trim = lv.trim_at.zip(lv.runs.iter().find(|(id, _)| *id == src.id)).map(|(k, (_, before))| (k + own.len(), *before, lv.run_total));
                let ctx = Ctx { guide: lv.guide_pd.as_ref(), next, trim, copies: Some(&copies) };
                let mask = shown.mask();
                for (i, (path, look)) in pieces(sh, &all_ops, ctx).into_iter().enumerate() {
                    if made >= MAX_GENERATED {
                        break;
                    }
                    let blended = look.is_some() && lv.blends;
                    let mut shape = ShapeLayer { path, live: None, cache: None, psd_raw: None, ..sh.clone() };
                    if let Some((fill, stroke)) = look {
                        shape.fill = fill;
                        shape.stroke = stroke;
                    }
                    if let Some(c) = lv.overlay {
                        super::hr_vector_native::recolour(&mut shape, c);
                    }
                    if photocraft_vector::flatten::validate_shape(&shape.path, shape.stroke.as_ref()).is_err() {
                        continue;
                    }
                    refresh_shape(&snapshot, &mut shape);
                    if fill > 0.0 {
                        covered.extend(super::hr_vector_native::covered(&shape, &path_data(&shape.path)));
                    }
                    let mut g = src.duplicate();
                    shape::strip_vector(&mut g);
                    g.content = LayerContent::Shape(shape);
                    g.xmp = Some(generated_marker(src.id, fill));
                    g.fill_opacity = fill;
                    g.name = format!("{} ({})", src.name, if blended { "Blend" } else if i == 0 { "Effect" } else { "Copy" });
                    g.mask = mask.clone();
                    place(doc, &mut below, &mut held, &mut keep_generated, g);
                    made += 1;
                }
            }
            // fork(vector-effects): the shape's pixel effects run once on all its results together (UPSTREAM.md ›
            // Effects work the same everywhere).
            if let Some(results) = held.take() {
                finish_held(doc, src, fill, below, results, &mut keep_generated);
            }
        }
        for src in &srcs {
            if let Some(l) = doc.layer_mut(src.id) {
                l.fill_opacity = HIDDEN;
            }
        }
        // fork(vector-effects): vector Stroke effects on top of the layer (UPSTREAM.md › Vector-native effects).
        add_strokes(doc, &snapshot, v, &native_staged, o_mask, &mut mask_set, &covered, &mut keep_generated);
        if let Some(l) = doc.layer_mut(*vid) {
            let x = l.xmp.as_deref().unwrap_or_default().to_string();
            l.xmp = Some(Arc::from(with_attr(&x, KEY, Some(&key))));
        }
    }
    // Outside a layer with an active effect: shapes get their Fill back, stray results go.
    let remembered = remembered_fills(doc);
    let rows: Vec<(LayerId, bool, f32)> = doc.walk().into_iter().map(|(_, _, l)| (l.id, is_generated(l), l.fill_opacity)).collect();
    for (id, generated, fill) in rows {
        if generated && !keep_generated.contains(&id) {
            doc.remove(id);
        } else if !generated && fill == HIDDEN && !live_sources.contains(&id)
            && let Some(l) = doc.layer_mut(id)
        {
            l.fill_opacity = remembered.get(&id.0).copied().unwrap_or(1.0);
        }
    }
    // A Vector layer whose effects all went forgets its key, so adding one regenerates.
    let stale: Vec<LayerId> = doc
        .walk()
        .into_iter()
        .filter(|(_, _, l)| !vectors.iter().any(|(v, _)| *v == l.id) && l.xmp.as_deref().is_some_and(|x| x.contains(KEY)))
        .map(|(_, _, l)| l.id)
        .collect();
    for id in stale {
        if let Some(l) = doc.layer_mut(id) {
            let x = l.xmp.as_deref().unwrap_or_default().to_string();
            l.xmp = Some(Arc::from(with_attr(&x, KEY, None)));
        }
    }
}

// ---- Commands ----

fn merged<T: Serialize + serde::de::DeserializeOwned + Default>(old: Option<&Value>, new: &Value, name: &str) -> Result<T> {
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

fn check_symmetry(s: &Symmetry) -> Result<()> {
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

fn check_offset(o: &Offset) -> Result<()> {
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
fn stage_params(command: &str, old: Option<&Value>, p: &Value) -> Result<Value> {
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
fn target(s: &Session, p: &Value) -> Result<LayerId> {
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
fn fx_target(s: &Session, p: &Value, command: &str) -> Result<LayerId> {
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
fn shapes_of(l: &Layer) -> Vec<&Layer> {
    if matches!(l.content, LayerContent::Shape(_)) { vec![l] } else { sources(l) }
}

/// The middle of the Vector layer's shapes (Symmetry's default centre).
fn middle(doc: &Document, v: LayerId) -> [f64; 2] {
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
            let c = doc.bounds();
            [f64::from(c.x0 + c.x1) / 2.0, f64::from(c.y0 + c.y1) / 2.0]
        }
    }
}

/// The box around the Vector layer's shapes: [x0, y0, x1, y1] (the canvas when it has none).
fn shapes_box(doc: &Document, v: LayerId) -> [f64; 4] {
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
        let c = doc.bounds();
        [f64::from(c.x0), f64::from(c.y0), f64::from(c.x1), f64::from(c.y1)]
    })
}

/// Add a vector effect stage (`command`) on top of Vector layer `v`'s Effects list.
fn add_stage(doc: &mut Document, v: LayerId, command: &str, params: Value) -> Result<usize> {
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
fn new_params(doc: &Document, v: LayerId, command: &str, p: &Value) -> Result<Value> {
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

fn add_cmd(s: &mut Session, p: &Value, command: &'static str, label: &str) -> Result<Value> {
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
        ops.iter().any(Op::does_something) || (upto.is_none() && (!super::hr_vector_native::effects_of(l).is_empty() || shape::any_own(l)))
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
        let generated: Vec<LayerId> = doc.walk().into_iter().filter(|(_, _, g)| is_generated(g) && crate::hr_vector_layer::owner(doc, g.id) == Some(v)).map(|(_, _, g)| g.id).collect();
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
type FxChange = (&'static str, Option<(Option<bool>, Value)>);

fn effects_cmd(s: &mut Session, p: &Value) -> Result<Value> {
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
            let is_vector = s.active().and_then(|d| d.doc.layer(src)).and_then(|l| l.effects.live.as_deref()).and_then(|sm| sm.smart_filters.get(i)).is_some_and(|f| photocraft_doc::is_vector_stage(&f.command));
            if !is_vector {
                return Err(bad(CMD, "`apply` must name a vector effect"));
            }
            return shape::expand_shape(s, src, Some(i));
        }
        let is_vector = s.active().and_then(|d| d.doc.layer(v)).and_then(|l| l.effects.live.as_deref()).and_then(|sm| sm.smart_filters.get(i)).is_some_and(|f| photocraft_doc::is_vector_stage(&f.command));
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

fn on_vector_layer(s: &Session) -> std::result::Result<(), String> {
    let d = s.active().ok_or("no document")?;
    let id = d.active_layer.ok_or("no active layer")?;
    let id = source_of(&d.doc, id).unwrap_or(id);
    crate::hr_vector_layer::owner(&d.doc, id).map(|_| ()).ok_or_else(|| "vector effects go on a Vector layer".to_string())
}

fn has_doc(s: &Session) -> std::result::Result<(), String> {
    s.active().map(|_| ()).ok_or_else(|| "no document".to_string())
}

/// A command that adds one of [`more`]'s effects.
/// A vector effect's command; its History name is "Add <label>", so the name is written once.
macro_rules! more_spec {
    ($id:expr, $label:literal, $doc:expr) => {
        CommandSpec { id: $id, label: $label, menu: &[], shortcut: None, params: $doc, enabled: on_vector_layer, run: |s, p| add_cmd(s, p, $id, concat!("Add ", $label)), journal: true }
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
        more_spec!(more::LATTICE, "Lattice Warp", r#"{"layer":id?,"cols":1..16=3,"rows":1..16=3,"mode":"smooth"|"linear"="smooth","rect":[x0,y0,x1,y1]=around the shapes,"points":[[dx,dy],..] (how far each grid point moved, row by row from the top; (cols+1)*(rows+1))} (adds a live Lattice Warp on top of the Vector layer's Effects list) → {layer,index}"#),
        more_spec!(more::TRIM, "Trim Path", r#"{"layer":id?,"start":0..100=0,"end":0..100=100,"offset":%=0,"individually":bool=false} (adds a live Trim Path) → {layer,index}"#),
        more_spec!(more::ROUGHEN, "Roughen", r#"{"layer":id?,"size":px=8,"detail":points per 100 px 0.5..100=10,"smooth":bool=false,"seed":int=1} (adds a live Roughen) → {layer,index}"#),
        more_spec!(more::WAVE, "Zig Zag", r#"{"layer":id?,"size":px=10,"ridges":0..100=4 (per segment),"smooth":bool=false (true: waves)} (adds a live Zig Zag) → {layer,index}"#),
        more_spec!(more::ROUND, "Round Corners", r#"{"layer":id?,"radius":px=10} (adds a live Round Corners) → {layer,index}"#),
        more_spec!(more::PUCKER, "Pucker & Bloat", r#"{"layer":id?,"amount":-200..200=50 (% ; negative puckers)} (adds a live Pucker & Bloat) → {layer,index}"#),
        more_spec!(more::TWIST, "Twist", r#"{"layer":id?,"angle":deg=90,"resolution":2..200=24 (Smoothness: pieces per radius)} (adds a live Twist) → {layer,index}"#),
        more_spec!(more::REPEAT, "Repeat", r#"{"layer":id?,"mode":"radial"|"grid"|"path"="radial" (path: along the top shape of the Vector layer, or "guide"),"count":1..100=6,"radius":px,"center":[x,y]=middle of the shapes,"rotate":bool=true,"cols":1..50=3,"rows":1..50=3,"spacing":[dx,dy],"guide":layer id=0 (0: the top shape)} (adds a live Repeat) → {layer,index}"#),
        more_spec!(more::BLEND, "Blend", r#"{"layer":id?,"steps":1..500=5} (adds a live Blend: steps that turn each shape of the Vector layer into the next one up, shape and colour) → {layer,index}"#),
        more_spec!(more::HALFTONE, "Halftone", r#"{"layer":id?,"fill":bool=true,"stroke":bool=false (Apply To: which paints the pattern replaces),"pattern":"dots"|"squares"|"diamonds"="dots","spacing":2..2000=12,"angle":deg=45,"ramp":"none"|"linear"|"radial"="linear","rampAngle":deg=90,"min":0..100=10,"max":0..100=100,"invert":bool=false} (adds a live Halftone: filled shapes become real dots) → {layer,index}"#),
        more_spec!(more::LINES, "Line Fill", r#"{"layer":id?,"fill":bool=true,"stroke":bool=false (Apply To: which paints the pattern replaces),"spacing":2..2000=8,"angle":deg=30,"wave":px=0,"wavelength":px=60,"ramp":"none"|"linear"|"radial"="linear","rampAngle":deg=90,"min":0..100=10,"max":0..100=90,"invert":bool=false} (adds a live Line Fill: engraving lines) → {layer,index}"#),
        more_spec!(more::COPY, "Copy Shape", r#"{"layer":id?,"source":layer id (a shape layer anywhere; 0 = none),"sample":"fill"|"stroke"|"both"="both","appearance":"effects"|"original"="effects" (with the picked shape's vector effects, or as drawn),"position":"center"|"source"="center" (centred on each shape, or where the picked shape is)} (adds a live Copy Shape: each shape is drawn as a copy of the picked one) → {layer,index}"#),
        more_spec!(more::SCRIBBLE, "Scribble Fill", r#"{"layer":id?,"fill":bool=true,"stroke":bool=false (Apply To: which paints the pattern replaces),"spacing":2..2000=8,"angle":deg=30,"width":px=2,"variation":0..100=30,"overshoot":px=4,"smooth":bool=true,"seed":int=1} (adds a live Scribble Fill) → {layer,index}"#),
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

#[cfg(test)]
#[path = "hr_vector_fx_tests.rs"]
mod tests;
