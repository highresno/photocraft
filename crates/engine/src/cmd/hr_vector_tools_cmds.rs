//! fork(vector-tools): the engine side of the Illustrator-style vector tools (UPSTREAM.md › Illustrator-style
//! vector tools). Each command is one History step on the selected vector shapes (a selected
//! Vector layer stands for the shapes in it):
//!
//! - `vector.pencil`: a freehand trace fitted into a smooth path; a new shape, or the selected open
//!   shape continued (and closed) when the trace starts at one of its ends.
//! - `vector.smoothAlong`: the Smooth tool; the stretch of each shape the drag passes over is
//!   refitted with fewer anchors.
//! - `vector.knife`: the Knife; filled shapes the drag cuts all the way through fall apart into
//!   separate shapes along it.
//! - `vector.erase`: the Eraser; the area under a round brush is taken out of filled shapes, and
//!   open (stroked) paths lose the parts under it.
//! - `vector.transformTool`: Rotate, Reflect, Scale and Shear about a reference point.

use kurbo::{CubicBez, ParamCurve, ParamCurveArclen, Shape as _};
use photocraft_doc::{FillRule, Knot, LayerContent, LayerId, Path, PathOp, ShapeLayer, Subpath};
use serde_json::{Value, json};
use vectorcraft_geom::{Anchor, AnchorKind, PathData, Point, SubPath};
use vectorcraft_pathops as po;

use super::hr_pathfinder_cmds::{filled_area, targets_for};
use crate::commands::CommandSpec;
use crate::vector_cmds::{bad, refresh_shape};
use crate::{EngineError, Result, Session};

const PENCIL: &str = "vector.pencil";
const SMOOTH: &str = "vector.smoothAlong";
const KNIFE: &str = "vector.knife";
const ERASE: &str = "vector.erase";
const TRANSFORM: &str = "vector.transformTool";

/// More trace points than any drag gives; a longer list is refused.
const MAX_POINTS: usize = 20_000;
/// The Knife's cut: this wide, so the pieces' edges meet to well under a pixel.
const KNIFE_GAP: f64 = 0.04;

fn points(cmd: &str, p: &Value) -> Result<Vec<[f64; 2]>> {
    let list = p.get("points").and_then(Value::as_array).ok_or_else(|| bad(cmd, "missing `points` ([[x, y], …])"))?;
    if list.len() > MAX_POINTS {
        return Err(bad(cmd, format!("at most {MAX_POINTS} points")));
    }
    let mut out: Vec<[f64; 2]> = Vec::with_capacity(list.len());
    for v in list {
        let a = v.as_array().ok_or_else(|| bad(cmd, "each point is [x, y]"))?;
        let (Some(x), Some(y)) = (a.first().and_then(Value::as_f64), a.get(1).and_then(Value::as_f64)) else {
            return Err(bad(cmd, "each point is [x, y]"));
        };
        if !x.is_finite() || !y.is_finite() || x.abs() > 1e7 || y.abs() > 1e7 {
            return Err(bad(cmd, "points must be finite numbers"));
        }
        if out.last().is_none_or(|q| (q[0] - x).hypot(q[1] - y) > 1e-6) {
            out.push([x, y]);
        }
    }
    Ok(out)
}

fn number(cmd: &str, p: &Value, key: &str, default: f64, range: std::ops::RangeInclusive<f64>) -> Result<f64> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v
            .as_f64()
            .filter(|v| v.is_finite() && range.contains(v))
            .ok_or_else(|| bad(cmd, format!("`{key}` must be a number from {} to {}", range.start(), range.end()))),
    }
}

fn flag(cmd: &str, p: &Value, key: &str) -> Result<bool> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(false),
        Some(v) => v.as_bool().ok_or_else(|| bad(cmd, format!("`{key}` must be true or false"))),
    }
}

fn pt(p: photocraft_geom::Point) -> Point {
    Point::new(p.x, p.y)
}

fn back(p: Point) -> photocraft_geom::Point {
    photocraft_geom::Point { x: p.x, y: p.y }
}

fn to_vector(sp: &Subpath) -> SubPath {
    let anchors = sp
        .knots
        .iter()
        .map(|k| Anchor { p: pt(k.anchor), h_in: pt(k.in_ctrl), h_out: pt(k.out_ctrl), kind: if k.smooth { AnchorKind::Smooth } else { AnchorKind::Corner } })
        .collect();
    SubPath::new(anchors, sp.closed)
}

fn knots_of(sp: &SubPath) -> Vec<Knot> {
    sp.anchors.iter().map(|a| Knot { anchor: back(a.p), in_ctrl: back(a.h_in), out_ctrl: back(a.h_out), smooth: a.kind == AnchorKind::Smooth }).collect()
}

pub(super) fn path_data(path: &Path) -> PathData {
    PathData::new(path.subpaths.iter().map(to_vector).collect())
}

/// `pd` as one of Photo's paths: with as many subpaths as `orig`, each keeps its operation and the
/// fill rule stays; otherwise the first combines and the rest join it, even-odd (holes stay holes).
pub(super) fn to_photo_like(pd: &PathData, orig: &Path) -> Path {
    let subs: Vec<&SubPath> = pd.subpaths.iter().filter(|sp| sp.anchors.len() >= 2).collect();
    let same = subs.len() == orig.subpaths.len();
    let subpaths = subs
        .iter()
        .enumerate()
        .map(|(i, sp)| {
            let op = if same {
                orig.subpaths.get(i).map_or(PathOp::Combine, |o| o.op)
            } else if i == 0 {
                PathOp::Combine
            } else {
                PathOp::Join
            };
            Subpath { closed: sp.closed, knots: knots_of(sp), op }
        })
        .collect();
    Path { subpaths, fill_rule: if same { orig.fill_rule } else { FillRule::EvenOdd }, inverted: false }
}

fn polyline(pts: &[[f64; 2]]) -> PathData {
    let anchors = pts.iter().map(|q| Anchor::corner(Point::new(q[0], q[1]))).collect();
    PathData::new(vec![SubPath::new(anchors, false)])
}

/// Distance from `q` to the polyline `pts`.
fn dist_to(pts: &[[f64; 2]], q: [f64; 2]) -> f64 {
    let seg = |a: [f64; 2], b: [f64; 2]| {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = dx * dx + dy * dy;
        let t = if len > 0.0 { (((q[0] - a[0]) * dx + (q[1] - a[1]) * dy) / len).clamp(0.0, 1.0) } else { 0.0 };
        (a[0] + t * dx - q[0]).hypot(a[1] + t * dy - q[1])
    };
    match pts {
        [] => f64::INFINITY,
        [a] => seg(*a, *a),
        _ => pts.windows(2).filter_map(|w| Some(seg(*w.first()?, *w.get(1)?))).fold(f64::INFINITY, f64::min),
    }
}

/// The shapes a tool works on: the selected ones (or those in a selected Vector layer), else every
/// visible, unlocked shape in the document (Illustrator's Knife and Eraser with nothing selected).
fn tool_targets(s: &Session, cmd: &str) -> Result<Vec<LayerId>> {
    let picked = targets_for(s, cmd)?;
    if !picked.is_empty() {
        return Ok(picked);
    }
    let d = s.active().ok_or(EngineError::NoDocument)?;
    Ok(d.doc
        .walk()
        .into_iter()
        // fork(vector-effects): not the shapes a live vector effect made (UPSTREAM.md › More live vector effects).
        .filter(|(_, _, l)| matches!(l.content, LayerContent::Shape(_)) && l.visible && !crate::cmd::hr_vector_fx::is_generated(l))
        .map(|(_, _, l)| l.id)
        .filter(|id| {
            let locks = d.doc.effective_locks(*id);
            !(locks.all || locks.pixels)
        })
        .collect())
}

/// Filled outer contours of `pd`, each with the holes directly inside it.
fn components(pd: &PathData) -> Vec<PathData> {
    let subs: Vec<&SubPath> = pd.subpaths.iter().filter(|s| s.closed && s.anchors.len() >= 2).collect();
    if subs.len() <= 1 {
        return if subs.is_empty() { Vec::new() } else { vec![pd.clone()] };
    }
    let bps: Vec<kurbo::BezPath> = subs
        .iter()
        .map(|s| {
            let mut b = kurbo::BezPath::new();
            s.to_bezpath_into(&mut b);
            b
        })
        .collect();
    let samples: Vec<kurbo::Point> = subs.iter().map(|s| s.segment(0).eval(0.5)).collect();
    let n = subs.len();
    let inside = |j: usize, i: usize| match (bps.get(j), samples.get(i)) {
        (Some(b), Some(q)) => b.winding(*q) != 0,
        _ => false,
    };
    let depth: Vec<usize> = (0..n).map(|i| (0..n).filter(|&j| j != i && inside(j, i)).count()).collect();
    let areas: Vec<f64> = bps.iter().map(|b| b.area().abs()).collect();
    let outers: Vec<usize> = (0..n).filter(|&i| depth.get(i).is_some_and(|d| d % 2 == 0)).collect();
    let mut groups: Vec<Vec<SubPath>> = outers.iter().filter_map(|&o| subs.get(o).map(|s| vec![(*s).clone()])).collect();
    for h in (0..n).filter(|&i| depth.get(i).is_some_and(|d| d % 2 == 1)) {
        let dh = depth.get(h).copied().unwrap_or(0);
        let best = outers
            .iter()
            .enumerate()
            .filter(|(_, o)| depth.get(**o).copied().unwrap_or(0) + 1 == dh && inside(**o, h))
            .min_by(|a, b| areas.get(*a.1).unwrap_or(&0.0).total_cmp(areas.get(*b.1).unwrap_or(&0.0)));
        if let (Some((k, _)), Some(sp)) = (best, subs.get(h))
            && let Some(g) = groups.get_mut(k)
        {
            g.push((*sp).clone());
        }
    }
    groups.into_iter().map(PathData::new).collect()
}

/// The pieces of open subpath `sp` where `remove` is false, sampled every `step` px at least.
/// `None` when nothing is removed.
fn cut_open(sp: &SubPath, step: f64, remove: &dyn Fn(kurbo::Point) -> bool) -> Option<Vec<SubPath>> {
    const MAX_SAMPLES: usize = 2048;
    let n = sp.segment_count();
    let mut runs: Vec<Vec<CubicBez>> = Vec::new();
    let mut cur: Vec<CubicBez> = Vec::new();
    let mut any = false;
    for i in 0..n {
        let c = sp.segment(i);
        let len = c.arclen(0.1).max(1e-9);
        let k = ((len / step.max(0.05)).ceil() as usize).clamp(24, MAX_SAMPLES);
        let mut start: Option<f64> = (!remove(c.eval(0.0))).then_some(0.0);
        any |= start.is_none();
        for j in 1..=k {
            let t = j as f64 / k as f64;
            let gone = remove(c.eval(t));
            match (start, gone) {
                (Some(t0), true) => {
                    any = true;
                    cur.push(c.subsegment(t0..t));
                    runs.push(std::mem::take(&mut cur));
                    start = None;
                }
                (None, false) => start = Some(t),
                _ => {}
            }
        }
        if let Some(t0) = start {
            if t0 < 1.0 {
                cur.push(c.subsegment(t0..1.0));
            }
        } else if !cur.is_empty() {
            runs.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        runs.push(cur);
    }
    if !any {
        return None;
    }
    Some(
        runs.into_iter()
            .filter(|r| r.iter().map(|c| c.arclen(0.1)).sum::<f64>() > step * 0.5)
            .filter_map(|r| photocraft_hr_fit::from_pieces(&r, false))
            .collect(),
    )
}

/// One shape's new geometry: the pieces it becomes (empty = it goes).
struct Plan {
    id: LayerId,
    pieces: Vec<Path>,
}

/// Replaces each planned shape with its pieces (the first keeps the layer, the rest are copies of
/// it just above), in one History step. The pieces end up selected.
fn apply(s: &mut Session, label: &str, plans: Vec<Plan>) -> Result<Vec<LayerId>> {
    // fork(vector-tools): a shape cut in pieces leaves its link (UPSTREAM.md › Linked Duplicate).
    let mode = if plans.iter().any(|p| p.pieces.len() != 1) { super::hr_linked::Mode::Detach } else { super::hr_linked::Mode::Normal };
    let _linked = super::hr_linked::scope(mode);
    let made = s.edit(label, |doc, active| {
        let snapshot = doc.clone();
        let mut made = Vec::new();
        for plan in plans {
            let Some(orig) = snapshot.layer(plan.id).cloned() else { continue };
            let LayerContent::Shape(sh) = &orig.content else { continue };
            if plan.pieces.is_empty() {
                doc.remove(plan.id);
                continue;
            }
            let mut below = plan.id;
            for (i, path) in plan.pieces.into_iter().enumerate() {
                let mut shape = ShapeLayer { path, live: None, cache: None, psd_raw: None, ..sh.clone() };
                super::hr_width_cmds::carry(&mut shape, &sh.path); // fork(vector-tools): each part keeps its width
                photocraft_vector::flatten::validate_shape(&shape.path, shape.stroke.as_ref()).map_err(|e| bad(label, e))?;
                refresh_shape(&snapshot, &mut shape);
                if i == 0 {
                    let l = doc.layer_mut(plan.id).ok_or(EngineError::NoLayer(plan.id))?;
                    l.content = LayerContent::Shape(shape);
                    made.push(plan.id);
                } else {
                    let mut copy = orig.duplicate();
                    copy.content = LayerContent::Shape(shape);
                    below = doc.insert_above(Some(below), copy);
                    made.push(below);
                }
            }
        }
        *active = made.last().copied().or(*active);
        Ok(made)
    })?;
    if !made.is_empty() {
        crate::layer_multi_cmds::reselect(s, made.clone(), made.last().copied());
    }
    Ok(made)
}

fn shape(s: &Session, id: LayerId) -> Option<ShapeLayer> {
    match &s.active()?.doc.layer(id)?.content {
        LayerContent::Shape(sh) => Some(sh.clone()),
        _ => None,
    }
}

fn knife(s: &mut Session, p: &Value) -> Result<Value> {
    let pts = points(KNIFE, p)?;
    if pts.len() < 2 {
        return Err(bad(KNIFE, "drag across the shapes to cut them"));
    }
    let cutter = po::outline_stroke(&polyline(&pts), KNIFE_GAP, po::Cap::Butt, po::Join::Bevel, 4.0);
    let mut plans = Vec::new();
    for id in tool_targets(s, KNIFE)? {
        let Some(sh) = shape(s, id) else { continue };
        if sh.fill.is_none() {
            continue;
        }
        let area = filled_area(&sh.path)?;
        let before = components(&area).len();
        let cut = po::try_boolean(&area, vectorcraft_geom::FillRule::NonZero, &cutter, vectorcraft_geom::FillRule::NonZero, po::BoolOp::Difference, 0.001)
            .map_err(|e| bad(KNIFE, e.to_string()))?;
        let pieces = components(&cut);
        // A cut that doesn't go all the way through changes nothing (Illustrator).
        if pieces.len() <= before {
            continue;
        }
        plans.push(Plan { id, pieces: pieces.iter().map(|pd| to_photo_like(pd, &Path::default())).collect() });
    }
    if plans.is_empty() {
        return Err(bad(KNIFE, "the cut must go all the way across a filled vector shape"));
    }
    let made = apply(s, "Knife", plans)?;
    Ok(json!({"layers": made.iter().map(|id| id.0).collect::<Vec<_>>()}))
}

fn erase(s: &mut Session, p: &Value) -> Result<Value> {
    let pts = points(ERASE, p)?;
    let size = number(ERASE, p, "size", 10.0, 0.5..=2000.0)?;
    let Some(first) = pts.first().copied() else { return Err(bad(ERASE, "drag over the shapes to erase")) };
    let trail = if pts.len() == 1 { vec![first, [first[0] + 0.01, first[1]]] } else { pts.clone() };
    let brush = po::outline_stroke(&polyline(&trail), size, po::Cap::Round, po::Join::Round, 4.0);
    let r = size / 2.0;
    let mut plans = Vec::new();
    for id in tool_targets(s, ERASE)? {
        let Some(sh) = shape(s, id) else { continue };
        let pd = path_data(&sh.path);
        let open = pd.subpaths.iter().any(|sp| !sp.closed);
        if sh.fill.is_some() && !open {
            let area = filled_area(&sh.path)?;
            let cut = po::try_boolean(&area, vectorcraft_geom::FillRule::NonZero, &brush, vectorcraft_geom::FillRule::NonZero, po::BoolOp::Difference, po::DEFAULT_PRECISION)
                .map_err(|e| bad(ERASE, e.to_string()))?;
            let a0 = po::area(&area, vectorcraft_geom::FillRule::NonZero).abs();
            let a1 = po::area(&cut, vectorcraft_geom::FillRule::NonZero).abs();
            if (a0 - a1).abs() < 0.01 {
                continue;
            }
            plans.push(Plan { id, pieces: components(&cut).iter().map(|pd| to_photo_like(pd, &Path::default())).collect() });
            continue;
        }
        // Stroked paths: the parts under the brush go, each other run becomes its own path.
        let remove = |q: kurbo::Point| dist_to(&trail, [q.x, q.y]) <= r;
        let mut pieces: Vec<SubPath> = Vec::new();
        let mut changed = false;
        for sp in &pd.subpaths {
            let as_open = if sp.closed { open_at_start(sp) } else { sp.clone() };
            match cut_open(&as_open, (r / 4.0).max(0.25), &remove) {
                Some(kept) => {
                    changed = true;
                    pieces.extend(kept);
                }
                None => pieces.push(sp.clone()),
            }
        }
        if !changed {
            continue;
        }
        let paths = pieces.iter().map(|sp| Path { subpaths: vec![Subpath { closed: sp.closed, knots: knots_of(sp), op: PathOp::Combine }], ..Path::default() }).collect();
        plans.push(Plan { id, pieces: paths });
    }
    if plans.is_empty() {
        return Err(bad(ERASE, "nothing under the eraser"));
    }
    let made = apply(s, "Eraser", plans)?;
    Ok(json!({"layers": made.iter().map(|id| id.0).collect::<Vec<_>>()}))
}

/// A closed subpath as an open one that starts and ends at its first anchor.
fn open_at_start(sp: &SubPath) -> SubPath {
    let mut anchors: Vec<Anchor> = sp.anchors.iter().cloned().collect();
    if let Some(first) = anchors.first().cloned() {
        anchors.push(first);
    }
    SubPath::new(anchors, false)
}

/// `path` with the corners within `reach` of the drag `pts` rounded, as Illustrator's Smooth does:
/// more for a stronger or larger tool. `None` when it passes no corner.
fn rounded(id: LayerId, path: &Path, pts: &[[f64; 2]], reach: f64, strength: f64) -> Option<Plan> {
    let mut corners: Vec<[usize; 2]> = Vec::new();
    for (si, sp) in path.subpaths.iter().enumerate() {
        for (k, knot) in sp.knots.iter().enumerate() {
            if dist_to(pts, [knot.anchor.x, knot.anchor.y]) <= reach && photocraft_vector::hr_round::corner(path, [si, k], &[]).is_some() {
                corners.push([si, k]);
            }
        }
    }
    let radius = 2.0 * reach * strength / 100.0;
    if corners.is_empty() || radius <= 0.0 {
        return None;
    }
    let (out, _) = photocraft_vector::hr_round::round(path, &corners, radius).ok()?;
    (out != *path).then(|| Plan { id, pieces: vec![out] })
}

fn smooth_along(s: &mut Session, p: &Value) -> Result<Value> {
    let pts = points(SMOOTH, p)?;
    let size = number(SMOOTH, p, "size", 20.0, 1.0..=2000.0)?;
    let strength = number(SMOOTH, p, "strength", 50.0, 0.0..=100.0)?;
    if pts.is_empty() {
        return Err(bad(SMOOTH, "drag along a selected shape to smooth it"));
    }
    let ids = targets_for(s, SMOOTH)?;
    if ids.is_empty() {
        return Err(bad(SMOOTH, "select the vector shapes to smooth"));
    }
    let r = size / 2.0;
    let mut plans = Vec::new();
    for id in ids {
        let Some(sh) = shape(s, id) else { continue };
        let pd = path_data(&sh.path);
        let mut segs = std::collections::BTreeSet::new();
        for (si, sp) in pd.subpaths.iter().enumerate() {
            for k in 0..sp.segment_count() {
                let c = sp.segment(k);
                if (0..=8).any(|j| {
                    let q = c.eval(f64::from(j) / 8.0);
                    dist_to(&pts, [q.x, q.y]) <= r
                }) {
                    segs.insert((si, k));
                }
            }
        }
        if segs.len() < 2 {
            plans.extend(rounded(id, &sh.path, &pts, r, strength));
            continue;
        }
        let opts = po::smooth_options(&pd, strength);
        let part = po::simplify_part(&pd, &segs, &opts);
        let anchors_before: usize = pd.subpaths.iter().map(|sp| sp.anchors.len()).sum();
        let anchors_after: usize = part.path.subpaths.iter().map(|sp| sp.anchors.len()).sum();
        if anchors_after >= anchors_before {
            // Nothing to simplify, so the corners the drag passed over are what is not smooth.
            if let Some(plan) = rounded(id, &sh.path, &pts, r, strength) {
                plans.push(plan);
                continue;
            }
            if part.path == pd {
                continue;
            }
        }
        plans.push(Plan { id, pieces: vec![to_photo_like(&part.path, &sh.path)] });
    }
    if plans.is_empty() {
        return Ok(json!({"layers": []})); // smooth already, or the drag missed: no History step
    }
    let made = apply(s, "Smooth", plans)?;
    Ok(json!({"layers": made.iter().map(|id| id.0).collect::<Vec<_>>()}))
}

/// The Pencil's fit: Fidelity 0 (accurate) to 100 (smooth) → 0.5 to 12 px.
fn pencil_tolerance(fidelity: f64) -> f64 {
    0.5 + 11.5 * (fidelity / 100.0).powf(1.5)
}

fn fit_trace(pts: &[[f64; 2]], fidelity: f64, closed: bool) -> Option<Subpath> {
    let tol = pencil_tolerance(fidelity);
    let sub = photocraft_vector::trace::fit_trace(pts, tol * 0.6, closed)?;
    // Fewer, cleaner anchors: one more optimal refit within the same tolerance.
    let fit = photocraft_hr_fit::Fit { tolerance: tol * 0.5, corner_angle_deg: 60.0, snap_lines: true, snap_arcs: true, refit: true };
    let refit = photocraft_hr_fit::fit_subpath(&to_vector(&sub), &fit);
    (refit.anchors.len() >= 2).then(|| Subpath { closed: refit.closed, knots: knots_of(&refit), op: PathOp::Combine })
}

fn pencil(s: &mut Session, p: &Value) -> Result<Value> {
    let pts = points(PENCIL, p)?;
    if pts.len() < 2 {
        return Err(bad(PENCIL, "drag to draw"));
    }
    let fidelity = number(PENCIL, p, "fidelity", 50.0, 0.0..=100.0)?;
    let reach = number(PENCIL, p, "closeWithin", 15.0, 0.0..=500.0)?;
    let force_close = flag(PENCIL, p, "close")?;
    let extend = match p.get("extend") {
        None | Some(Value::Null) => true,
        Some(v) => v.as_bool().ok_or_else(|| bad(PENCIL, "`extend` must be true or false"))?,
    };
    let (first, last) = match (pts.first(), pts.last()) {
        (Some(a), Some(b)) => (*a, *b),
        _ => return Err(bad(PENCIL, "drag to draw")),
    };
    let near = |a: [f64; 2], b: photocraft_geom::Point| (a[0] - b.x).hypot(a[1] - b.y) <= reach;
    // Continue the selected open shape when the trace starts at one of its ends.
    let d = s.active().ok_or(EngineError::NoDocument)?;
    let active = d.active_layer.filter(|id| d.selected_layers().contains(id));
    if extend
        && let Some(id) = active
        && let Some(sh) = shape(s, id)
        && let [sp] = sh.path.subpaths.as_slice()
        && !sp.closed
        && let (Some(a), Some(b)) = (sp.knots.first(), sp.knots.last())
    {
        let (a, b) = (a.anchor, b.anchor);
        let joined = if near(first, b) {
            Some(false)
        } else if near(first, a) {
            Some(true)
        } else {
            None
        };
        if let Some(at_start) = joined {
            let mut knots = sp.knots.clone();
            if at_start {
                knots.reverse();
                for k in &mut knots {
                    std::mem::swap(&mut k.in_ctrl, &mut k.out_ctrl);
                }
            }
            let join_at = knots.last().map_or(first, |k| [k.anchor.x, k.anchor.y]);
            let mut trace = pts.clone();
            if let Some(t0) = trace.first_mut() {
                *t0 = join_at;
            }
            let other_end = knots.first().map(|k| k.anchor);
            let close = force_close || other_end.is_some_and(|e| near(last, e));
            if close && let (Some(t), Some(e)) = (trace.last_mut(), other_end) {
                *t = [e.x, e.y];
            }
            let fitted = fit_trace(&trace, fidelity, false).ok_or_else(|| bad(PENCIL, "the trace is too short"))?;
            let mut added = fitted.knots.into_iter();
            if let (Some(end), Some(start)) = (knots.last_mut(), added.next()) {
                end.out_ctrl = start.out_ctrl;
                end.smooth = false;
            }
            knots.extend(added);
            if close
                && knots.len() > 2
                && let Some(end) = knots.pop()
                && let Some(k0) = knots.first_mut()
            {
                k0.in_ctrl = end.in_ctrl;
            }
            let path = Path { subpaths: vec![Subpath { closed: close, knots, op: sp.op }], ..sh.path.clone() };
            let made = apply(s, "Pencil", vec![Plan { id, pieces: vec![path] }])?;
            return Ok(json!({"layer": made.first().map(|l| l.0), "extended": true, "closed": close}));
        }
    }
    let length: f64 = pts.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum();
    let close = force_close || ((first[0] - last[0]).hypot(first[1] - last[1]) <= reach && length > 3.0 * reach.max(1.0));
    let mut trace = pts.clone();
    if close && trace.len() > 3 {
        trace.pop();
    }
    let sub = fit_trace(&trace, fidelity, close).ok_or_else(|| bad(PENCIL, "the trace is too short"))?;
    let path = Path { subpaths: vec![sub], ..Path::default() };
    let mut params = json!({"path": crate::vector_cmds::path_json(&path), "layerName": p.get("layerName").cloned().unwrap_or(Value::Null)});
    for key in ["fill", "stroke"] {
        if let Some(v) = p.get(key)
            && let Some(o) = params.as_object_mut()
        {
            o.insert(key.into(), v.clone());
        }
    }
    if params.get("layerName").is_some_and(Value::is_null)
        && let Some(o) = params.as_object_mut()
    {
        o.remove("layerName");
    }
    let mut info = crate::presets::call(s, "path.toShape", params)?;
    if let Some(o) = info.as_object_mut() {
        o.insert("closed".into(), json!(close));
        o.insert("extended".into(), json!(false));
    }
    Ok(info)
}

/// The affine [a, b, c, d, e, f] of one transform tool about `o`.
fn tool_matrix(cmd: &str, p: &Value) -> Result<[f64; 6]> {
    let kind = p.get("kind").and_then(Value::as_str).ok_or_else(|| bad(cmd, "missing `kind` (rotate|reflect|scale|shear)"))?;
    let o = p.get("origin").and_then(Value::as_array).and_then(|a| Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?])).ok_or_else(|| bad(cmd, "missing `origin` [x, y]"))?;
    if !o.iter().all(|v| v.is_finite() && v.abs() < 1e7) {
        return Err(bad(cmd, "`origin` must be finite"));
    }
    // Linear part (a, b, c, d): (x, y) → (a·x + c·y, b·x + d·y).
    let (a, b, c, d) = match kind {
        "rotate" => {
            let t = number(cmd, p, "angle", 0.0, -36_000.0..=36_000.0)?.to_radians();
            (t.cos(), t.sin(), -t.sin(), t.cos())
        }
        "reflect" => {
            // Mirror across the line through `origin` at `axis` degrees (90 = vertical axis).
            let t = (2.0 * number(cmd, p, "axis", 90.0, -36_000.0..=36_000.0)?).to_radians();
            (t.cos(), t.sin(), t.sin(), -t.cos())
        }
        "scale" => {
            let sx = number(cmd, p, "scaleX", 100.0, -100_000.0..=100_000.0)? / 100.0;
            let sy = number(cmd, p, "scaleY", sx * 100.0, -100_000.0..=100_000.0)? / 100.0;
            if sx.abs() < 1e-4 || sy.abs() < 1e-4 {
                return Err(bad(cmd, "scale can't be 0"));
            }
            (sx, 0.0, 0.0, sy)
        }
        "shear" => {
            let k = number(cmd, p, "angle", 0.0, -89.0..=89.0)?.to_radians().tan();
            let axis = number(cmd, p, "axis", 0.0, -36_000.0..=36_000.0)?.to_radians();
            // Shear along a line at `axis`: rotate to it, shear horizontally, rotate back.
            let (cs, sn) = (axis.cos(), axis.sin());
            // R(axis) · [1 k; 0 1] · R(-axis)
            let r = [[cs, -sn], [sn, cs]];
            let sh = [[1.0, k], [0.0, 1.0]];
            let ri = [[cs, sn], [-sn, cs]];
            let mul = |x: [[f64; 2]; 2], y: [[f64; 2]; 2]| {
                [[x[0][0] * y[0][0] + x[0][1] * y[1][0], x[0][0] * y[0][1] + x[0][1] * y[1][1]], [x[1][0] * y[0][0] + x[1][1] * y[1][0], x[1][0] * y[0][1] + x[1][1] * y[1][1]]]
            };
            let m = mul(mul(r, sh), ri);
            (m[0][0], m[1][0], m[0][1], m[1][1])
        }
        other => return Err(bad(cmd, format!("unknown `kind` \"{other}\""))),
    };
    let e = o[0] - (a * o[0] + c * o[1]);
    let f = o[1] - (b * o[0] + d * o[1]);
    Ok([a, b, c, d, e, f])
}

fn transform_tool(s: &mut Session, p: &Value) -> Result<Value> {
    let m = tool_matrix(TRANSFORM, p)?;
    let copy = flag(TRANSFORM, p, "copy")?;
    let d = s.active().ok_or(EngineError::NoDocument)?;
    if d.selected_layers().is_empty() {
        return Err(bad(TRANSFORM, "select what to transform"));
    }
    if copy {
        crate::presets::call(s, "layer.duplicate", json!({}))?;
    }
    let d = s.active().ok_or(EngineError::NoDocument)?;
    let layers: Vec<u64> = d.selected_layers().iter().map(|l| l.0).collect();
    crate::presets::call(s, "edit.transform", json!({"layers": layers, "matrix": m}))?;
    Ok(json!({"matrix": m, "copy": copy, "layers": layers}))
}

fn has_doc(s: &Session) -> std::result::Result<(), String> {
    s.active().map(|_| ()).ok_or_else(|| "no document".to_string())
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: PENCIL,
            label: "Pencil",
            menu: &[],
            shortcut: None,
            params: r#"{"points":[[x,y],…],"fidelity":0..100=50 (accurate … smooth),"closeWithin":px=15 (ends this close close the path),"close":bool=false,"extend":bool=true (a trace starting at an end of the selected open shape continues it),"fill":fill?,"stroke":stroke?,"layerName":str?} (a freehand trace fitted into a vector shape) → shape.info + {closed,extended}"#,
            enabled: has_doc,
            run: pencil,
            journal: true,
        },
        CommandSpec {
            id: SMOOTH,
            label: "Smooth",
            menu: &[],
            shortcut: None,
            params: r#"{"points":[[x,y],…],"size":px=20 (how near the drag a segment must pass),"strength":0..100=50} (the Smooth tool: the selected shapes' segments under the drag are refitted with fewer anchors) → {layers}"#,
            enabled: has_doc,
            run: smooth_along,
            journal: true,
        },
        CommandSpec {
            id: KNIFE,
            label: "Knife",
            menu: &[],
            shortcut: None,
            params: r#"{"points":[[x,y],…]} (cuts the selected filled shapes, or every visible unlocked one when none is selected, along the drag; a shape the cut crosses all the way falls apart into separate shapes) → {layers}"#,
            enabled: has_doc,
            run: knife,
            journal: true,
        },
        CommandSpec {
            id: ERASE,
            label: "Eraser",
            menu: &[],
            shortcut: None,
            params: r#"{"points":[[x,y],…],"size":px=10} (erases the area under a round brush from the selected shapes, or every visible unlocked one when none is selected: filled shapes lose that area, stroked paths the parts under it) → {layers}"#,
            enabled: has_doc,
            run: erase,
            journal: true,
        },
        CommandSpec {
            id: TRANSFORM,
            label: "Transform",
            menu: &[],
            shortcut: None,
            params: r#"{"kind":"rotate"|"reflect"|"scale"|"shear","origin":[x,y],"angle":deg? (rotate; shear: the shear angle, -89..89),"axis":deg? (reflect: the mirror line, 90 = vertical; shear: the shear direction, 0 = horizontal),"scaleX":%?,"scaleY":%?=scaleX (scale),"copy":bool=false (transform a copy)} (the Rotate, Reflect, Scale and Shear tools on the selected layers, about a reference point) → {matrix,copy,layers}"#,
            enabled: has_doc,
            run: transform_tool,
            journal: true,
        },
    ]
}

#[cfg(test)]
#[path = "hr_vector_tools_tests.rs"]
mod tests;
