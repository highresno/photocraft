//! fork(vector-effects): Extrude on a Vector layer: the sides as real shapes (UPSTREAM.md › Extrude).
//!
//! The outline of everything the layer shows is cut into short straight edges; every edge that
//! faces the depth pulls one side out behind it, the same way the pixel version does
//! (`photocraft_algo::hr_looks::extrude::Sweep`). The sides go in one generated group at the bottom of
//! the layer, so all fronts lie over all sides. Sides that hide each other are painted back to
//! front, and sides of one colour that don't get in each other's way share a shape, so a round
//! letter makes a handful of shapes, not one per edge.
//!
//! [`native`] says when this can look like the pixel version: solid colours at full strength. A
//! gradient or fading side, a gradient front whose colour the sides follow, and see-through or
//! pixel-effected shapes stay pixels, as does a layer of very many shapes.

use std::collections::BTreeMap;

use photocraft_algo::hr_looks::extrude::{Settings, SideColor, Sweep};
use photocraft_color::{BlendMode, Color};
use photocraft_doc::{Document, EXTRUDE_STAGE, Fill, FillRule, Layer, LayerContent, Path, PathOp, ShapeLayer, SmartFilter, Subpath};
use rayon::prelude::*;
use vectorcraft_geom::{Anchor, PathData, PathEl, Point, SubPath};
use vectorcraft_pathops as po;

use crate::hr_extrude_cmds as extrude;

/// Most shapes a Vector layer can have for vector sides.
const MAX_SHAPES: usize = 40;
/// Most edges the sides are made from; a layer with more gets coarser curves.
const MAX_EDGES: usize = 1500;
/// Most shapes the sides may take; past it the light gets fewer steps.
const MAX_SIDES: usize = 160;
/// How finely curves become edges, pixels.
const FLATNESS: f64 = 0.12;
/// How far a side reaches under the front and under the side next to it, so no gap shows between.
const UNDER: f64 = 0.6;

/// A piece of the front: its area (non-zero) and its colour, when it is one solid colour.
pub(crate) type Front = (PathData, Option<[f32; 3]>);

/// Whether Extrude stage `f` of Vector layer `l` is drawn as shapes.
pub(crate) fn native(l: &Layer, f: &SmartFilter) -> bool {
    if f.command != EXTRUDE_STAGE || f.blend != BlendMode::Normal || f.opacity < 0.999 {
        return false;
    }
    let s = extrude::settings(&f.params);
    if s.side == SideColor::Gradient || s.fade > 0.0 {
        return false;
    }
    let mut shapes = 0;
    l.children().unwrap_or_default().iter().all(|c| plain(c, s.side == SideColor::FromFront, &mut shapes, 0)) && shapes > 0 && shapes <= MAX_SHAPES
}

/// Whether `l` (in a Vector layer) is opaque shapes only, solid ones when `solid`.
fn plain(l: &Layer, solid: bool, shapes: &mut usize, depth: usize) -> bool {
    use crate::cmd::hr_vector_fx as fx;
    if fx::is_generated(l) || !l.visible {
        return true;
    }
    let whole = l.opacity >= 0.999
        && matches!(l.blend, BlendMode::Normal | BlendMode::PassThrough)
        && l.mask.is_none()
        && l.vector_mask.is_none()
        && !l.clipped
        && !fx::has_pixel_effects(l);
    if !whole || depth > 64 {
        return false;
    }
    match &l.content {
        LayerContent::Shape(sh) => {
            *shapes += 1;
            let flat = |p: &Fill| matches!(p, Fill::Solid(c) if c.alpha >= 0.999);
            (l.fill_opacity >= 0.999 || l.fill_opacity == fx::HIDDEN)
                && !sh.path.inverted
                && sh.density >= 1.0
                && sh.feather <= 0.0
                && (!solid || (sh.fill.as_ref().is_none_or(flat) && sh.stroke.as_ref().is_none_or(|s| flat(&s.paint))))
                && sh.stroke.as_ref().is_none_or(|s| s.opacity >= 0.999)
        }
        LayerContent::Group(_) => l.children().unwrap_or_default().iter().all(|c| plain(c, solid, shapes, depth + 1)),
        _ => false,
    }
}

/// The shown Extrude stages of Vector layer `l` drawn as shapes, lit as they are in `doc`.
pub(crate) fn stages<'a>(doc: &Document, l: &'a Layer) -> Vec<(&'a SmartFilter, Settings, Sweep)> {
    if !l.effects.enabled {
        return Vec::new();
    }
    let Some(sm) = l.effects.live.as_deref().filter(|sm| sm.filters_enabled) else { return Vec::new() };
    let mut out = Vec::new();
    for f in sm.smart_filters.iter().filter(|f| f.visible && f.command == EXTRUDE_STAGE && photocraft_doc::is_vector_filter(f)) {
        let s = extrude::settings(&extrude::lit(doc, f).params);
        let sweep = s.sweep(crate::artboard_cmds::hr_canvas::layer_rect(doc, l.id));
        if !sweep.is_flat() {
            out.push((f, s, sweep));
        }
    }
    out
}

/// What drawn shape `sh` adds to the front, bottom to top: its fill, then its stroke.
pub(crate) fn fronts(sh: &ShapeLayer) -> Vec<Front> {
    let solid = |p: &Fill| if let Fill::Solid(c) = p { Some(c.to_rgb()) } else { None };
    let mut out = Vec::new();
    if let Some(f) = &sh.fill
        && let Ok(area) = crate::cmd::hr_pathfinder_cmds::filled_area(&sh.path)
        && !area.is_empty()
    {
        out.push((area, solid(f)));
    }
    if let Some(st) = &sh.stroke {
        let pd = crate::cmd::hr_vector_tools_cmds::path_data(&sh.path);
        let only = ShapeLayer { fill: None, ..sh.clone() };
        out.extend(crate::cmd::hr_vector_native::covered(&only, &pd).into_iter().map(|a| (a, solid(&st.paint))));
    }
    out
}

type P = [f64; 2];

/// One edge of the front that faces the depth.
struct Edge {
    a: P,
    b: P,
    /// Outward, unit length.
    n: P,
    /// Where it lies across the depth (`x0 < x1`), and which end is at `x0`.
    x0: f64,
    x1: f64,
    /// The edges before and after it on its outline, when they face the depth too.
    prev: Option<usize>,
    next: Option<usize>,
    front: [f32; 3],
}

/// The outline of `areas` as closed polygons.
fn polygons(areas: &[Front], flatness: f64) -> Vec<Vec<P>> {
    let list: Vec<_> = areas.iter().map(|(a, _)| (a, vectorcraft_geom::FillRule::NonZero)).collect();
    let Ok(union) = po::try_unite_all(&list) else { return Vec::new() };
    flat(&union, flatness)
}

fn flat(pd: &PathData, flatness: f64) -> Vec<Vec<P>> {
    let mut out: Vec<Vec<P>> = Vec::new();
    vectorcraft_geom::flatten(pd.to_bezpath(), flatness, |el| match el {
        PathEl::MoveTo(p) => out.push(vec![[p.x, p.y]]),
        PathEl::LineTo(p) => {
            if let Some(l) = out.last_mut()
                && l.last().is_none_or(|q| (q[0] - p.x).hypot(q[1] - p.y) > 1e-3)
            {
                l.push([p.x, p.y]);
            }
        }
        _ => {}
    });
    for l in &mut out {
        if let (Some(a), Some(b)) = (l.first().copied(), l.last().copied())
            && l.len() > 1
            && (a[0] - b[0]).hypot(a[1] - b[1]) <= 1e-3
        {
            l.pop();
        }
    }
    out.retain(|l| l.len() >= 3 && l.iter().flatten().all(|v| v.is_finite()));
    out
}

/// Whether `p` is inside `polys` (even-odd).
fn inside(polys: &[Vec<P>], p: P) -> bool {
    let mut odd = false;
    for l in polys {
        let mut prev = l.last().copied().unwrap_or_default();
        for &q in l {
            if (q[1] > p[1]) != (prev[1] > p[1]) && p[0] < (prev[0] - q[0]) * (p[1] - q[1]) / (prev[1] - q[1]) + q[0] {
                odd = !odd;
            }
            prev = q;
        }
    }
    odd
}

/// Where `p` lies across the depth, and how far along it (larger = nearer the back).
fn place(sweep: &Sweep, p: P) -> (f64, f64) {
    match sweep {
        Sweep::Along(d) => {
            let l = d[0].hypot(d[1]).max(1e-9);
            ((p[1] * d[0] - p[0] * d[1]) / l, (p[0] * d[0] + p[1] * d[1]) / l)
        }
        Sweep::Toward { point, .. } => {
            let v = [p[0] - point[0], p[1] - point[1]];
            (v[1].atan2(v[0]), -v[0].hypot(v[1]))
        }
    }
}

/// The edges of `polys` that face the depth, with the front's colour just inside each.
fn edges(polys: &[Vec<P>], colours: &[(Vec<Vec<P>>, [f32; 3])], sweep: &Sweep) -> Vec<Edge> {
    let tau = std::f64::consts::TAU;
    let mut out: Vec<Edge> = Vec::new();
    for l in polys {
        let n = l.len();
        let at = |i: usize| l.get(i % n).copied().unwrap_or_default();
        // Which side of this outline is the inside, told from its longest edge.
        let len = |i: usize| (at(i + 1)[0] - at(i)[0]).hypot(at(i + 1)[1] - at(i)[1]);
        let Some(long) = (0..n).max_by(|&i, &j| len(i).total_cmp(&len(j))) else { continue };
        let right = |i: usize| {
            let (a, b, l) = (at(i), at(i + 1), len(i).max(1e-9));
            [(b[1] - a[1]) / l, -(b[0] - a[0]) / l]
        };
        let mid = |i: usize| [(at(i)[0] + at(i + 1)[0]) / 2.0, (at(i)[1] + at(i + 1)[1]) / 2.0];
        let (m, r) = (mid(long), right(long));
        let flip = if inside(polys, [m[0] + r[0] * 0.05, m[1] + r[1] * 0.05]) { -1.0 } else { 1.0 };
        let mut ids: Vec<Option<usize>> = vec![None; n];
        for i in 0..n {
            let (a, b, m) = (at(i), at(i + 1), mid(i));
            let n = right(i).map(|v| v * flip);
            let d = sweep.direction(m);
            let dl = d[0].hypot(d[1]);
            if dl < 1e-6 || (n[0] * d[0] + n[1] * d[1]) / dl <= 1e-4 {
                continue;
            }
            let (xa, mut xb) = (place(sweep, a).0, place(sweep, b).0);
            if matches!(sweep, Sweep::Toward { .. }) {
                // The short way round the point.
                xb = xa + (xb - xa + tau * 1.5).rem_euclid(tau) - tau / 2.0;
            }
            let q = [m[0] - n[0] * 0.4, m[1] - n[1] * 0.4];
            let front = colours.iter().rev().find(|(c, _)| inside(c, q)).or(colours.last()).map_or([0.5; 3], |c| c.1);
            if let Some(id) = ids.get_mut(i) {
                *id = Some(out.len());
            }
            out.push(Edge { a, b, n, x0: xa.min(xb), x1: xa.max(xb), prev: None, next: None, front });
        }
        for i in 0..n {
            if let (Some(Some(a)), Some(Some(b))) = (ids.get(i).copied(), ids.get((i + 1) % n).copied())
                && a != b
            {
                if let Some(e) = out.get_mut(a) {
                    e.next = Some(b);
                }
                if let Some(e) = out.get_mut(b) {
                    e.prev = Some(a);
                }
            }
        }
    }
    out
}

/// How far along the depth `e` is where the line at `x` across it passes.
fn along(sweep: &Sweep, e: &Edge, x: f64) -> f64 {
    let (o, u) = match sweep {
        Sweep::Along(d) => {
            let l = d[0].hypot(d[1]).max(1e-9);
            let u = [d[0] / l, d[1] / l];
            ([-u[1] * x, u[0] * x], u)
        }
        Sweep::Toward { point, .. } => (*point, [-x.cos(), -x.sin()]),
    };
    let s = [e.b[0] - e.a[0], e.b[1] - e.a[1]];
    let det = s[0] * u[1] - s[1] * u[0];
    if det.abs() < 1e-9 {
        return place(sweep, [(e.a[0] + e.b[0]) / 2.0, (e.a[1] + e.b[1]) / 2.0]).1;
    }
    let w = [o[0] - e.a[0], o[1] - e.a[1]];
    (s[1] * w[0] - s[0] * w[1]) / det
}

/// For every edge, the ones whose sides are painted over its side.
fn covers(edges: &[Edge], sweep: &Sweep) -> Vec<Vec<u32>> {
    let tau = std::f64::consts::TAU;
    let turns: &[f64] = if matches!(sweep, Sweep::Toward { .. }) { &[0.0, tau, -tau] } else { &[0.0] };
    let least = if turns.len() > 1 { 1e-7 } else { 1e-4 };
    edges
        .par_iter()
        .enumerate()
        .map(|(i, e)| {
            let mut over = Vec::new();
            for (j, o) in edges.iter().enumerate() {
                if i == j {
                    continue;
                }
                let hit = turns.iter().find_map(|t| {
                    let (lo, hi) = (e.x0.max(o.x0 + t), e.x1.min(o.x1 + t));
                    (hi - lo > least).then_some((lo + hi) / 2.0)
                });
                // The edge nearer the back is seen first when looking from there.
                if hit.is_some_and(|x| along(sweep, o, x) > along(sweep, e, x)) {
                    over.push(j as u32);
                }
            }
            over
        })
        .collect()
}

/// The order to paint the sides in: runs of edges with one colour, back to front.
fn runs(paint: &[[u8; 3]], covers: &[Vec<u32>]) -> Vec<([u8; 3], Vec<usize>)> {
    let n = paint.len();
    let mut waits = vec![0usize; n];
    for j in covers.iter().flatten() {
        if let Some(w) = waits.get_mut(*j as usize) {
            *w += 1;
        }
    }
    let mut ready: BTreeMap<[u8; 3], Vec<usize>> = BTreeMap::new();
    let mut done = vec![false; n];
    for (i, w) in waits.iter().enumerate() {
        if *w == 0 {
            ready.entry(paint.get(i).copied().unwrap_or_default()).or_default().push(i);
        }
    }
    let mut out: Vec<([u8; 3], Vec<usize>)> = Vec::new();
    let mut left = n;
    while left > 0 {
        // The colour with most sides free to paint; sides in a ring (crossing outlines) go as they come.
        let colour = match ready.iter().max_by_key(|(_, v)| v.len()).map(|(c, _)| *c) {
            Some(c) => c,
            None => {
                let Some(i) = done.iter().position(|d| !d) else { break };
                let c = paint.get(i).copied().unwrap_or_default();
                ready.entry(c).or_default().push(i);
                c
            }
        };
        let mut run = Vec::new();
        while let Some(i) = ready.get_mut(&colour).and_then(Vec::pop) {
            if done.get(i).copied().unwrap_or(true) {
                continue;
            }
            if let Some(d) = done.get_mut(i) {
                *d = true;
            }
            left = left.saturating_sub(1);
            run.push(i);
            for j in covers.get(i).into_iter().flatten().map(|j| *j as usize) {
                if let Some(w) = waits.get_mut(j) {
                    *w = w.saturating_sub(1);
                    if *w == 0 && !done.get(j).copied().unwrap_or(true) {
                        ready.entry(paint.get(j).copied().unwrap_or_default()).or_default().push(j);
                    }
                }
            }
        }
        ready.remove(&colour);
        if !run.is_empty() {
            out.push((colour, run));
        }
    }
    out
}

/// What the sides of one Extrude come to.
pub(crate) struct Sides {
    /// Back to front.
    pub shapes: Vec<ShapeLayer>,
    /// The area the sides cover, for effects above.
    pub area: PathData,
}

/// The sides of `fronts` (bottom to top); `None` when there are none.
pub(crate) fn sides(doc: &Document, fronts: &[Front], s: &Settings, sweep: &Sweep) -> Option<Sides> {
    let mut flatness = FLATNESS;
    let colours: Vec<_> = fronts.iter().map(|(a, c)| (flat(a, FLATNESS * 2.0), c.unwrap_or([0.5; 3]))).collect();
    let mut list = Vec::new();
    for _ in 0..8 {
        list = edges(&polygons(fronts, flatness), &colours, sweep);
        if list.len() <= MAX_EDGES {
            break;
        }
        flatness *= 3.0;
    }
    if list.is_empty() || list.len() > MAX_EDGES * 4 {
        return None;
    }
    let over = covers(&list, sweep);
    let mut order = Vec::new();
    for steps in [28.0f32, 14.0, 7.0, 3.0, 1.0] {
        let paint: Vec<[u8; 3]> = list
            .iter()
            .map(|e| {
                let k = (s.lit([e.n[0] as f32, e.n[1] as f32]) * steps).round() / steps;
                s.paint(e.front, 0.0).map(|v| ((v * k).clamp(0.0, 1.0) * 255.0).round() as u8)
            })
            .collect();
        order = runs(&paint, &over);
        if order.len() <= MAX_SIDES {
            break;
        }
    }
    // Where each side comes in the painting: one under its neighbour reaches a little beneath it.
    let mut turn = vec![0usize; list.len()];
    for (k, i) in order.iter().enumerate().flat_map(|(k, (_, run))| run.iter().map(move |i| (k, *i))) {
        if let Some(t) = turn.get_mut(i) {
            *t = k;
        }
    }
    let later = |i: usize, j: Option<usize>| j.filter(|j| turn.get(*j) > turn.get(i)).and_then(|j| list.get(j));
    let shapes = order
        .par_iter()
        .filter_map(|(c, run)| {
            let mut subpaths: Vec<Subpath> = Vec::with_capacity(run.len());
            for &i in run {
                let Some(e) = list.get(i) else { continue };
                let mut near = vec![e.a, e.b];
                if let Some(o) = later(i, e.prev) {
                    near.insert(0, toward(o.b, o.a));
                }
                if let Some(o) = later(i, e.next) {
                    near.push(toward(o.a, o.b));
                }
                let mut sp = Subpath::polygon(&around(&near, sweep));
                if !subpaths.is_empty() {
                    sp.op = PathOp::Join;
                }
                subpaths.push(sp);
            }
            let path = Path { subpaths, fill_rule: FillRule::NonZero, inverted: false };
            let [r, g, b] = c.map(|v| f32::from(v) / 255.0);
            let mut sh = ShapeLayer { path, fill: Some(Fill::Solid(Color::rgb(r, g, b).in_mode(doc.mode))), ..ShapeLayer::default() };
            photocraft_vector::flatten::validate_shape(&sh.path, None).ok()?;
            crate::vector_cmds::refresh_shape(doc, &mut sh);
            Some(sh)
        })
        .collect();
    Some(Sides { shapes, area: covered(&list, sweep) })
}

/// The point [`UNDER`] pixels from `a` toward `b`, at most `b`.
fn toward(a: P, b: P) -> P {
    let l = (b[0] - a[0]).hypot(b[1] - a[1]);
    let k = if l > UNDER { UNDER / l } else { 1.0 };
    [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k]
}

/// The outline of the side behind the front points `near`: from a little under the front to the back.
fn around(near: &[P], sweep: &Sweep) -> Vec<(f64, f64)> {
    let start = |p: P| {
        let d = sweep.direction(p);
        let l = d[0].hypot(d[1]).max(1e-9);
        [p[0] - d[0] / l * UNDER, p[1] - d[1] / l * UNDER]
    };
    near.iter().map(|p| start(*p)).chain(near.iter().rev().map(|p| sweep.at(*p, 1.0))).map(|p| (p[0], p[1])).collect()
}

/// The area of all sides: one outline per stretch of edges that hang together.
fn covered(list: &[Edge], sweep: &Sweep) -> PathData {
    let mut seen = vec![false; list.len()];
    let mut out = Vec::new();
    // Stretches with a start first, then outlines that face the depth all the way round.
    let starts = (0..list.len()).filter(|i| list.get(*i).is_some_and(|e| e.prev.is_none())).chain(0..list.len());
    for first in starts {
        let mut near: Vec<P> = Vec::new();
        let mut at = Some(first);
        while let Some(i) = at {
            let (Some(e), Some(was)) = (list.get(i), seen.get_mut(i)) else { break };
            if std::mem::replace(was, true) {
                break;
            }
            if near.is_empty() {
                near.push(e.a);
            }
            near.push(e.b);
            at = e.next;
        }
        if near.len() >= 2 {
            let ring = around(&near, sweep).into_iter().map(|(x, y)| Anchor::corner(Point::new(x, y))).collect();
            out.push(SubPath::new(ring, true));
        }
    }
    PathData::new(out)
}

/// The generated group of sides `shapes` for the bottom of Vector layer `v`.
pub(crate) fn group(v: photocraft_doc::LayerId, shapes: Vec<ShapeLayer>, mask: Option<photocraft_doc::LayerMask>) -> Layer {
    let children = shapes
        .into_iter()
        .map(|sh| {
            let mut l = Layer::new("Side (Effect)", LayerContent::Shape(sh));
            l.xmp = Some(crate::cmd::hr_vector_fx::generated_marker(v, 1.0));
            l
        })
        .collect();
    let mut g = Layer::group("Extrude (Effect)", children);
    g.blend = BlendMode::Normal;
    g.mask = mask;
    g.xmp = Some(crate::cmd::hr_vector_fx::generated_marker(v, 1.0));
    if let LayerContent::Group(g) = &mut g.content {
        g.expanded = false;
    }
    g
}

#[cfg(test)]
#[path = "hr_vector_extrude_tests.rs"]
mod tests;
