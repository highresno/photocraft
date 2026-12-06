//! fork: live vector effects on Vector layers (UPSTREAM.md › Live Symmetry and Offset Path).
//!
//! A Vector layer can carry a Symmetry effect (mirror across a vertical, horizontal or both axes,
//! or radial copies with or without mirroring, about a centre and angle; optional Weld across the
//! axis and Clip at the axis) and an Offset Path effect (grow or shrink every filled shape, with
//! round, miter or bevel joins). Offset runs first, then Symmetry.
//!
//! Settings live in the Vector layer's own XMP packet (`hrphoto:vectorFx`). The result is real
//! vector shapes: after every edit (`refresh`, from `Session::edit_with` and when a document
//! opens) each shape the user drew (a *source*) gets generated shape layers right above it (marked
//! `hrphoto:fxOf`) that draw the effect's result, and the source itself is drawn at Fill
//! [`HIDDEN`] so only the result shows. Sources stay selectable and editable, and a click on a
//! generated shape picks its source. PSD, SVG and `.pcraft` therefore see ordinary shapes.
//! Expand (`vector.effects` with `expand`) keeps the generated shapes as plain ones, drops the
//! sources and the settings. Regeneration is skipped while nothing it depends on changed
//! (`hrphoto:fxKey`).

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use photocraft_doc::{Document, Layer, LayerContent, LayerId, Path, ShapeLayer};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use vectorcraft_geom::{Anchor, PathData, Point, SubPath};
use vectorcraft_pathops as po;

use super::hr_pathfinder_cmds::filled_area;
use super::hr_vector_tools_cmds::{path_data, to_photo_like};
use crate::commands::CommandSpec;
use crate::vector_cmds::{bad, refresh_shape};
use crate::{EngineError, Result, Session};

const CMD: &str = "vector.effects";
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
    pub enabled: bool,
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
        Symmetry { enabled: true, mode: "vertical".into(), copies: 6, mirror: false, center: [0.0, 0.0], angle: 0.0, weld: false, clip: false }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Offset {
    pub enabled: bool,
    /// How far (px), always positive; `inside` shrinks.
    pub distance: f64,
    pub inside: bool,
    /// "round" | "miter" | "bevel".
    pub join: String,
    pub miter_limit: f64,
}

impl Default for Offset {
    fn default() -> Self {
        Offset { enabled: true, distance: 10.0, inside: false, join: "round".into(), miter_limit: 4.0 }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VectorFx {
    pub symmetry: Option<Symmetry>,
    pub offset: Option<Offset>,
}

impl VectorFx {
    fn active(&self) -> bool {
        self.symmetry.as_ref().is_some_and(|s| s.enabled) || self.offset.as_ref().is_some_and(|o| o.enabled && o.distance > 0.0)
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;")
}

fn unescape(s: &str) -> String {
    s.replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

fn attr(xmp: &str, name: &str) -> Option<String> {
    let pat = format!(" {name}=\"");
    let start = xmp.find(&pat)? + pat.len();
    let rest = xmp.get(start..)?;
    let end = rest.find('"')?;
    Some(unescape(rest.get(..end)?))
}

/// `xmp` with attribute `name` set to `value` (removed with `None`) on its description.
fn with_attr(xmp: &str, name: &str, value: Option<&str>) -> String {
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

/// The effects stored on Vector layer `l`.
pub fn effects_of(l: &Layer) -> Option<VectorFx> {
    if !crate::hr_vector_layer::is_vector_layer(l) {
        return None;
    }
    serde_json::from_str(&attr(l.xmp.as_deref()?, FX)?).ok()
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

/// The pieces source shape `sh` turns into under `fx`.
fn pieces(sh: &ShapeLayer, fx: &VectorFx) -> Vec<Path> {
    let filled = sh.fill.is_some() && sh.path.subpaths.iter().all(|sp| sp.closed);
    let mut geom = if filled { filled_area(&sh.path).unwrap_or_else(|_| path_data(&sh.path)) } else { path_data(&sh.path) };
    let mut as_area = filled;
    if let Some(o) = fx.offset.as_ref().filter(|o| o.enabled && o.distance > 0.0 && filled) {
        let join = match o.join.as_str() {
            "miter" => po::Join::Miter,
            "bevel" => po::Join::Bevel,
            _ => po::Join::Round,
        };
        let d = if o.inside { -o.distance } else { o.distance };
        geom = po::try_offset_path(&geom, d, join, o.miter_limit.clamp(1.0, 500.0)).unwrap_or_default();
        as_area = true;
    }
    if geom.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<PathData> = Vec::new();
    match fx.symmetry.as_ref().filter(|s| s.enabled) {
        None => out.push(geom),
        Some(s) => {
            if s.clip && as_area {
                let dom = clip_domain(s, center_of(&geom));
                geom = po::try_boolean(&geom, nz(), &dom, nz(), po::BoolOp::Intersect, po::DEFAULT_PRECISION).unwrap_or_default();
                if geom.is_empty() {
                    return Vec::new();
                }
            }
            let mut all = vec![geom.clone()];
            all.extend(copies(s).iter().map(|m| transformed(&geom, m)));
            if s.weld && as_area {
                let list: Vec<(&PathData, vectorcraft_geom::FillRule)> = all.iter().map(|p| (p, nz())).collect();
                match po::try_unite_all(&list) {
                    Ok(u) => out.push(u),
                    Err(_) => out.extend(all),
                }
            } else {
                out.extend(all);
            }
        }
    }
    out.iter()
        .filter(|pd| !pd.is_empty())
        .map(|pd| if as_area { to_photo_like(pd, &Path::default()) } else { to_photo_like(pd, &sh.path) })
        .filter(|p| p.subpaths.iter().any(|sp| sp.knots.len() >= 2))
        .collect()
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

fn key_of(fx: &VectorFx, srcs: &[&Layer], remembered: &std::collections::HashMap<u64, f32>) -> String {
    let mut h = DefaultHasher::new();
    format!("{fx:?}").hash(&mut h);
    for l in srcs {
        if let LayerContent::Shape(sh) = &l.content {
            l.id.0.hash(&mut h);
            format!("{:?}{:?}{:?}{}{}{:?}{}", sh.path, sh.fill, sh.stroke, l.visible, l.opacity, l.blend, own_fill(l, remembered)).hash(&mut h);
        }
    }
    format!("{:016x}", h.finish())
}

/// Brings every Vector layer's generated shapes up to date with its effects and sources, and
/// gives shapes outside such layers their Fill back. Cheap when nothing uses effects.
pub fn refresh(doc: &mut Document) {
    let rows = doc.walk();
    let any = rows.iter().any(|(_, _, l)| {
        l.xmp.as_deref().is_some_and(|x| x.contains(FX) || x.contains(OF)) || (l.fill_opacity == HIDDEN && matches!(l.content, LayerContent::Shape(_)))
    });
    if !any {
        return;
    }
    let vectors: Vec<(LayerId, VectorFx)> = rows.iter().filter_map(|(_, _, l)| Some((l.id, effects_of(l)?))).filter(|(_, fx)| fx.active()).collect();
    drop(rows);
    let snapshot = doc.clone();
    let remembered = remembered_fills(&snapshot);
    let mut live_sources: Vec<LayerId> = Vec::new();
    let mut keep_generated: Vec<LayerId> = Vec::new();
    for (vid, fx) in &vectors {
        let Some(v) = snapshot.layer(*vid) else { continue };
        let srcs = sources(v);
        live_sources.extend(srcs.iter().map(|l| l.id));
        let key = key_of(fx, &srcs, &remembered);
        // A source whose Fill was changed by hand shows again: regenerate (with that Fill).
        let fresh = v.xmp.as_deref().and_then(|x| attr(x, KEY)).is_some_and(|k| k == key) && srcs.iter().all(|l| l.fill_opacity == HIDDEN);
        if fresh {
            fn gen_ids(layers: &[Layer], out: &mut Vec<LayerId>) {
                for l in layers {
                    if let Some(c) = l.children() {
                        gen_ids(c, out);
                    } else if is_generated(l) {
                        out.push(l.id);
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
        let mut made = 0usize;
        for src in &srcs {
            let LayerContent::Shape(sh) = &src.content else { continue };
            if !src.visible {
                continue;
            }
            let mut below = src.id;
            for (i, path) in pieces(sh, fx).into_iter().enumerate() {
                if made >= MAX_GENERATED {
                    break;
                }
                let mut shape = ShapeLayer { path, live: None, cache: None, psd_raw: None, ..sh.clone() };
                if photocraft_vector::flatten::validate_shape(&shape.path, shape.stroke.as_ref()).is_err() {
                    continue;
                }
                refresh_shape(&snapshot, &mut shape);
                let mut g = src.duplicate();
                g.content = LayerContent::Shape(shape);
                let fill = own_fill(src, &remembered);
                g.xmp = Some(generated_marker(src.id, fill));
                g.fill_opacity = fill;
                g.name = format!("{} ({})", src.name, if i == 0 { "Effect" } else { "Copy" });
                g.mask = None;
                below = doc.insert_above(Some(below), g.clone());
                keep_generated.push(below);
                made += 1;
            }
        }
        for src in &srcs {
            if let Some(l) = doc.layer_mut(src.id) {
                l.fill_opacity = HIDDEN;
            }
        }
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
}

fn parse_fx(p: &Value, old: &VectorFx) -> Result<VectorFx> {
    let mut fx = old.clone();
    let obj = |v: &Value, name: &str| -> Result<Option<Value>> {
        match v {
            Value::Null => Ok(None),
            Value::Bool(false) => Ok(None),
            Value::Object(_) => Ok(Some(v.clone())),
            _ => Err(bad(CMD, format!("`{name}` must be an object, or null to remove it"))),
        }
    };
    if let Some(v) = p.get("symmetry") {
        fx.symmetry = match obj(v, "symmetry")? {
            None => None,
            Some(v) => {
                let mut merged = serde_json::to_value(fx.symmetry.clone().unwrap_or_default()).map_err(|e| bad(CMD, e.to_string()))?;
                if let (Some(m), Some(o)) = (merged.as_object_mut(), v.as_object()) {
                    m.extend(o.clone());
                }
                let s: Symmetry = serde_json::from_value(merged).map_err(|e| bad(CMD, format!("symmetry: {e}")))?;
                if !matches!(s.mode.as_str(), "vertical" | "horizontal" | "both" | "radial") {
                    return Err(bad(CMD, "symmetry.mode must be vertical|horizontal|both|radial"));
                }
                if !(2..=32).contains(&s.copies) {
                    return Err(bad(CMD, "symmetry.copies must be 2 to 32"));
                }
                if !s.center.iter().chain([&s.angle]).all(|v| v.is_finite() && v.abs() < 1e7) {
                    return Err(bad(CMD, "symmetry.center and angle must be finite"));
                }
                Some(s)
            }
        };
    }
    if let Some(v) = p.get("offset") {
        fx.offset = match obj(v, "offset")? {
            None => None,
            Some(v) => {
                let mut merged = serde_json::to_value(fx.offset.clone().unwrap_or_default()).map_err(|e| bad(CMD, e.to_string()))?;
                if let (Some(m), Some(o)) = (merged.as_object_mut(), v.as_object()) {
                    m.extend(o.clone());
                }
                let o: Offset = serde_json::from_value(merged).map_err(|e| bad(CMD, format!("offset: {e}")))?;
                if !(o.distance.is_finite() && (0.0..=5000.0).contains(&o.distance)) {
                    return Err(bad(CMD, "offset.distance must be 0 to 5000"));
                }
                if !matches!(o.join.as_str(), "round" | "miter" | "bevel") {
                    return Err(bad(CMD, "offset.join must be round|miter|bevel"));
                }
                if !(o.miter_limit.is_finite() && (1.0..=500.0).contains(&o.miter_limit)) {
                    return Err(bad(CMD, "offset.miterLimit must be 1 to 500"));
                }
                Some(o)
            }
        };
    }
    Ok(fx)
}

/// The Vector layer the command works on: `layer`, or the one the active layer is or is in.
fn target(s: &Session, p: &Value) -> Result<LayerId> {
    let d = s.active().ok_or(EngineError::NoDocument)?;
    let id = match p.get("layer") {
        None | Some(Value::Null) => d.active_layer.ok_or_else(|| bad(CMD, "select a Vector layer"))?,
        Some(v) => LayerId(v.as_u64().ok_or_else(|| bad(CMD, "`layer` must be a layer id"))?),
    };
    let id = source_of(&d.doc, id).unwrap_or(id);
    crate::hr_vector_layer::owner(&d.doc, id).ok_or_else(|| bad(CMD, "vector effects go on a Vector layer: select one, or a shape in one"))
}

/// The middle of the Vector layer's shapes (Symmetry's default centre).
fn middle(doc: &Document, v: LayerId) -> [f64; 2] {
    let Some(l) = doc.layer(v) else { return [0.0, 0.0] };
    let mut b: Option<[f64; 4]> = None;
    for src in sources(l) {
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

fn effects_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let v = target(s, p)?;
    let d = s.active().ok_or(EngineError::NoDocument)?;
    let layer = d.doc.layer(v).ok_or(EngineError::NoLayer(v))?;
    let old = effects_of(layer).unwrap_or_default();
    let expand = match p.get("expand") {
        None | Some(Value::Null) => false,
        Some(b) => b.as_bool().ok_or_else(|| bad(CMD, "`expand` must be true or false"))?,
    };
    if expand {
        if !old.active() {
            return Err(bad(CMD, "this Vector layer has no effect to expand"));
        }
        s.edit("Expand Vector Effects", |doc, active| {
            refresh(doc);
            let l = doc.layer(v).ok_or(EngineError::NoLayer(v))?;
            let srcs: Vec<LayerId> = sources(l).iter().map(|l| l.id).collect();
            let generated: Vec<LayerId> = doc.walk().into_iter().filter(|(_, _, g)| is_generated(g) && crate::hr_vector_layer::owner(doc, g.id) == Some(v)).map(|(_, _, g)| g.id).collect();
            for id in &generated {
                if let Some(g) = doc.layer_mut(*id) {
                    g.xmp = None;
                    g.name = g.name.trim_end_matches(" (Effect)").trim_end_matches(" (Copy)").to_string();
                }
            }
            for id in srcs {
                doc.remove(id);
            }
            if let Some(l) = doc.layer_mut(v) {
                let x = l.xmp.as_deref().unwrap_or_default().to_string();
                l.xmp = Some(Arc::from(with_attr(&with_attr(&x, FX, None), KEY, None)));
            }
            *active = Some(v);
            Ok(())
        })?;
        return Ok(json!({"layer": v.0, "expanded": true}));
    }
    let mut fx = parse_fx(p, &old)?;
    // A new Symmetry starts at the middle of the layer's shapes.
    if old.symmetry.is_none()
        && let Some(sym) = fx.symmetry.as_mut()
        && p.get("symmetry").and_then(|s| s.get("center")).is_none()
    {
        sym.center = middle(&d.doc, v);
    }
    let json_fx = serde_json::to_string(&fx).map_err(|e| bad(CMD, e.to_string()))?;
    let empty = fx.symmetry.is_none() && fx.offset.is_none();
    let label = if empty { "Remove Vector Effects" } else { "Vector Effects" };
    s.edit(label, |doc, _| {
        let l = doc.layer_mut(v).ok_or(EngineError::NoLayer(v))?;
        let x = l.xmp.as_deref().unwrap_or_default().to_string();
        let x = with_attr(&x, KEY, None);
        l.xmp = Some(Arc::from(with_attr(&x, FX, (!empty).then_some(json_fx.as_str()))));
        Ok(())
    })?;
    Ok(json!({"layer": v.0, "effects": fx}))
}

fn has_doc(s: &Session) -> std::result::Result<(), String> {
    s.active().map(|_| ()).ok_or_else(|| "no document".to_string())
}

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: CMD,
        label: "Vector Effects",
        menu: &[],
        shortcut: None,
        params: r#"{"layer":id? (a Vector layer or a shape in one; default the active layer),"symmetry":{"enabled":bool=true,"mode":"vertical"|"horizontal"|"both"|"radial"="vertical","copies":2..32=6,"mirror":bool=false,"center":[x,y]=middle of the shapes,"angle":deg=0,"weld":bool=false,"clip":bool=false}|null (null removes; given keys change, others stay),"offset":{"enabled":bool=true,"distance":0..5000=10,"inside":bool=false,"join":"round"|"miter"|"bevel"="round","miterLimit":1..500=4}|null,"expand":bool=false (the result becomes plain shapes, the effects and the drawn shapes go)} (live Symmetry and Offset Path on a Vector layer; Offset runs first) → {layer,effects}"#,
        enabled: has_doc,
        run: effects_cmd,
        journal: true,
    }]
}

#[cfg(test)]
#[path = "hr_vector_fx_tests.rs"]
mod tests;
