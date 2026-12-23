//! fork(vector-tools): variable stroke width in the engine (UPSTREAM.md › Width tool).
//!
//! The widths are a field of the stroke (`photocraft_doc::hr_width`), set with
//! `shape.edit {"stroke": {"widths": …}}`. This module reads that parameter ([`parse_widths`]),
//! keeps the points where they were put when a path is edited ([`follow`], after every edit) or
//! cut into new layers ([`carry`]), and gives effects the drawn area ([`area`]).
//! `vector.lineToStroke` turns a Line tool line (a filled bar) into a stroke, so Width works on it.

use std::cell::RefCell;

use photocraft_doc::hr_width::{PRESETS, WidthPoint, WidthProfile};
use photocraft_doc::{Document, LayerContent, LayerId, LineCap, LiveShape, Path, ShapeLayer, ShapeStroke, Subpath};
use photocraft_vector::hr_width as draw;
use serde_json::{Value, json};
use vectorcraft_geom::PathData;

use super::hr_vector_tools_cmds::{path_data, to_photo_like};
use super::vector_cmds::{bad, has_doc, layer_id, refresh_shape, with_shape};
use crate::commands::CommandSpec;
use crate::{Result, Session};

pub const LINE_TO_STROKE: &str = "vector.lineToStroke";

/// The `widths` parameter: a built-in profile's id, a list of points per subpath, or null.
pub fn parse_widths(v: &Value) -> std::result::Result<Vec<WidthProfile>, String> {
    match v {
        Value::Null => Ok(Vec::new()),
        Value::String(id) => match WidthProfile::preset(id) {
            Some(p) => Ok(vec![p]),
            None => Err(format!("unknown width profile `{id}` ({})", PRESETS.map(|p| p.0).join("|"))),
        },
        Value::Array(list) if list.len() <= 4096 => list
            .iter()
            .map(|points| {
                let points: Vec<WidthPoint> = serde_json::from_value(points.clone()).map_err(|e| format!("`widths`: {e}"))?;
                let p = WidthProfile::new(points);
                p.validate()?;
                Ok(p)
            })
            .collect(),
        _ => Err("`widths` must be a profile's name, or a list of width points per subpath".into()),
    }
}

fn shape(doc: &Document, id: LayerId) -> Option<&ShapeLayer> {
    match &doc.layer(id)?.content {
        LayerContent::Shape(sh) => Some(sh),
        _ => None,
    }
}

/// After an edit (`before` → `doc`): where a path changed and its widths did not, the width points
/// stay where they were put. Magnus's choice (2026-12-23); Illustrator stretches them instead.
pub(crate) fn follow(before: &Document, doc: &mut Document) {
    let mut moved: Vec<(LayerId, ShapeStroke)> = Vec::new();
    for (_, _, l) in doc.walk() {
        let LayerContent::Shape(sh) = &l.content else { continue };
        let Some(stroke) = &sh.stroke else { continue };
        if let Some((path, widths)) = shape(before, l.id).and_then(|was| joined(l.id, was)) {
            let mut s = stroke.clone();
            s.set_widths(draw::follow(&path, &sh.path, &widths));
            moved.push((l.id, s));
            continue;
        }
        let Some(was) = shape(before, l.id).filter(|_| stroke.has_widths()) else { continue };
        if was.path.subpaths == sh.path.subpaths || was.stroke.as_ref().is_none_or(|s| s.widths != stroke.widths) {
            continue;
        }
        let mut s = stroke.clone();
        s.set_widths(draw::follow(&was.path, &sh.path, &stroke.widths));
        if s != *stroke {
            moved.push((l.id, s));
        }
    }
    if moved.is_empty() {
        return;
    }
    let frame = Document { layers: Vec::new(), ..doc.clone() };
    for (id, stroke) in moved {
        if let Some(l) = doc.layer_mut(id)
            && let LayerContent::Shape(sh) = &mut l.content
        {
            sh.stroke = Some(stroke);
            refresh_shape(&frame, sh);
        }
    }
}

thread_local! {
    /// While a path of another layer is joined on: that layer's path and stroke.
    static JOINING: RefCell<Option<(LayerId, ShapeLayer)>> = const { RefCell::new(None) };
}

/// Ends [`joining`].
pub(crate) struct Joining;

impl Drop for Joining {
    fn drop(&mut self) {
        JOINING.with(|j| j.borrow_mut().take());
    }
}

/// While the result lives, an edit that adds the path of layer `from` to `to` keeps the widths of
/// both ([`follow`]).
pub(crate) fn joining(s: &Session, to: LayerId, from: LayerId) -> Joining {
    let sh = s.active().and_then(|d| shape(&d.doc, from).cloned());
    JOINING.with(|j| *j.borrow_mut() = sh.map(|sh| (to, sh)));
    Joining
}

/// The path and widths layer `id` had, with those of the path being joined to it.
fn joined(id: LayerId, was: &ShapeLayer) -> Option<(Path, Vec<WidthProfile>)> {
    JOINING.with(|j| {
        let j = j.borrow();
        let (_, other) = j.as_ref().filter(|(to, _)| *to == id)?;
        let (a, b) = (was.stroke.as_ref()?, other.stroke.as_ref()?);
        if (!a.has_widths() && !b.has_widths()) || a.width <= 0.0 {
            return None;
        }
        // The other's widths in multiples of this stroke's weight.
        let k = f64::from(b.width) / f64::from(a.width);
        let mut widths: Vec<WidthProfile> = (0..was.path.subpaths.len()).map(|i| a.width_profile(i).cloned().unwrap_or_default()).collect();
        widths.extend((0..other.path.subpaths.len()).map(|i| {
            let mut p = b.width_profile(i).cloned().unwrap_or_default();
            if p.points.is_empty() {
                p.points = vec![WidthPoint::new(0.0, 1.0, 1.0), WidthPoint::new(1.0, 1.0, 1.0)];
            }
            for q in &mut p.points {
                (q.left, q.right) = (q.left * k, q.right * k);
            }
            p
        }));
        let mut path = was.path.clone();
        path.subpaths.extend(other.path.subpaths.iter().cloned());
        // One profile would mean "shared by all".
        if widths.len() == 1 {
            return None;
        }
        Some((path, widths))
    })
}

/// `shape`, made from a shape along `source` (a cut part, an effect's result): its widths where
/// it runs along the source, else the same widths along it.
pub fn carry(shape: &mut ShapeLayer, source: &Path) {
    if let Some(s) = shape.stroke.as_mut().filter(|s| s.has_widths()) {
        let widths = draw::carry(source, &shape.path, &s.widths);
        s.set_widths(widths);
    }
}

/// The area a stroke of variable width along `pd` covers (`None` for an even width, or when it
/// can't be made); `source` is the path the widths belong to.
pub fn area(stroke: &ShapeStroke, source: &Path, pd: &PathData) -> Option<PathData> {
    if !stroke.has_widths() {
        return None;
    }
    let mut sh = ShapeLayer { path: to_photo_like(pd, source), stroke: Some(stroke.clone()), ..Default::default() };
    carry(&mut sh, source);
    draw::outline(&sh.path, sh.stroke.as_ref()?).map(|p| path_data(&p))
}

/// The widths of `s`, a step `t` of the way from stroke `a` to stroke `b` (the Blend effect).
pub(crate) fn lerp(s: &mut ShapeStroke, a: &ShapeStroke, b: &ShapeStroke, t: f64) {
    if !a.has_widths() && !b.has_widths() {
        return;
    }
    let plain = WidthProfile::default();
    let n = a.widths.len().max(b.widths.len());
    let widths = (0..n).map(|i| {
        let (p, q) = (a.width_profile(i).unwrap_or(&plain), b.width_profile(i).unwrap_or(&plain));
        let (x, y) = (p.curve(false), q.curve(false));
        let mut at: Vec<f64> = p.points.iter().chain(&q.points).map(|w| w.t).chain([0.0, 1.0]).collect();
        at.sort_by(f64::total_cmp);
        at.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        let mix = |u: f64, v: f64| u + (v - u) * t;
        WidthProfile::new(at.into_iter().map(|t| WidthPoint::new(t, mix(x.at(t).0, y.at(t).0), mix(x.at(t).1, y.at(t).1))).collect())
    });
    s.set_widths(widths.collect());
}

/// Can `sh` be turned into a stroke by `vector.lineToStroke`: a plain line without its own stroke?
pub fn is_plain_line(sh: &ShapeLayer) -> bool {
    matches!(sh.live, Some(LiveShape::Line { .. })) && sh.fill.is_some() && sh.stroke.as_ref().is_none_or(|s| s.width <= 0.0)
}

fn line_to_stroke(s: &mut Session, p: &Value) -> Result<Value> {
    let id = layer_id(s, p)?;
    with_shape(s, id, "Line to Stroke", |sh, _| {
        if !is_plain_line(sh) {
            return Err(bad(LINE_TO_STROKE, "this is not a plain line (without arrowheads or a stroke of its own)"));
        }
        let (Some(LiveShape::Line { from, to, weight }), Some(paint)) = (sh.live.clone(), sh.fill.take()) else {
            return Err(bad(LINE_TO_STROKE, "this is not a plain line"));
        };
        sh.path = Path::new(vec![Subpath::polyline(&[(from[0], from[1]), (to[0], to[1])])]);
        sh.stroke = Some(ShapeStroke { width: weight as f32, paint, cap: LineCap::Butt, ..Default::default() });
        sh.live = None;
        sh.psd_raw = None;
        Ok(())
    })?;
    Ok(json!({"layer": id.0}))
}

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: LINE_TO_STROKE,
        label: "Line to Stroke",
        menu: &[],
        shortcut: None,
        params: r#"{"layer":id=active} (a Line tool line, drawn as a filled bar, becomes an open path with a stroke of the same weight and colour; the Width tool does this by itself) → {layer}"#,
        enabled: has_doc,
        run: line_to_stroke,
        journal: true,
    }]
}

#[cfg(test)]
#[path = "hr_width_tests.rs"]
mod tests;
