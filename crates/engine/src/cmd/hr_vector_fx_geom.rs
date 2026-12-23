//! fork(vector-effects): the geometry of a Vector layer's effects: Symmetry's copies and clip, Offset Path, Blend's
//! looks, and the pieces each source shape becomes (part of `hr_vector_fx`).

use photocraft_color::Color;
use photocraft_doc::{Fill, Path, ShapeLayer, ShapeStroke};
use vectorcraft_geom::{Anchor, PathData, Point, SubPath};
use vectorcraft_pathops as po;

use super::{MAX_GENERATED, Op, Symmetry, copy, more};
use crate::cmd::hr_pathfinder_cmds::filled_area;
use crate::cmd::hr_vector_tools_cmds::{path_data, to_photo_like};

pub(super) type M = [f64; 6];

pub(super) fn apply(m: &M, p: Point) -> Point {
    Point::new(m[0] * p.x + m[2] * p.y + m[4], m[1] * p.x + m[3] * p.y + m[5])
}

pub(super) fn about(c: [f64; 2], (a, b, cc, d): (f64, f64, f64, f64)) -> M {
    [a, b, cc, d, c[0] - (a * c[0] + cc * c[1]), c[1] - (b * c[0] + d * c[1])]
}

pub(super) fn reflect(c: [f64; 2], axis_deg: f64) -> M {
    let t = (2.0 * axis_deg).to_radians();
    about(c, (t.cos(), t.sin(), t.sin(), -t.cos()))
}

pub(super) fn rotate(c: [f64; 2], deg: f64) -> M {
    let t = deg.to_radians();
    about(c, (t.cos(), t.sin(), -t.sin(), t.cos()))
}

pub(super) fn transformed(pd: &PathData, m: &M) -> PathData {
    PathData::new(
        pd.subpaths
            .iter()
            .map(|sp| {
                let anchors: Vec<Anchor> =
                    sp.anchors.iter().map(|a| Anchor { p: apply(m, a.p), h_in: apply(m, a.h_in), h_out: apply(m, a.h_out), kind: a.kind }).collect();
                SubPath::new(anchors, sp.closed)
            })
            .collect(),
    )
}

/// The copies Symmetry adds (identity left out).
pub(super) fn copies(s: &Symmetry) -> Vec<M> {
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
pub(super) fn clip_domain(s: &Symmetry, at: [f64; 2]) -> PathData {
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

pub(super) fn center_of(pd: &PathData) -> [f64; 2] {
    let pts: Vec<Point> = pd.subpaths.iter().flat_map(|sp| sp.anchors.iter().map(|a| a.p)).collect();
    if pts.is_empty() {
        return [0.0, 0.0];
    }
    let n = pts.len() as f64;
    [pts.iter().map(|p| p.x).sum::<f64>() / n, pts.iter().map(|p| p.y).sum::<f64>() / n]
}

pub(super) fn nz() -> vectorcraft_geom::FillRule {
    vectorcraft_geom::FillRule::NonZero
}

/// fork(vector-effects): what a source's effects need from the rest of its Vector layer (UPSTREAM.md › More live
/// vector effects): the outline Repeat along a path follows, and the next shape up, which Blend
/// blends into.
#[derive(Clone, Copy, Default)]
pub(super) struct Ctx<'a> {
    pub(super) guide: Option<&'a PathData>,
    /// fork(vector-effects): the outline Blend's steps follow instead of a straight line.
    pub(super) spine: Option<&'a PathData>,
    pub(super) next: Option<&'a ShapeLayer>,
    /// fork(vector-effects): Trim Path over all the layer's shapes as one run: (the Trim stage's index, how far
    /// into the run this shape starts, the run's length) (UPSTREAM.md › Vector Effects test notes).
    pub(super) trim: Option<(usize, f64, f64)>,
    /// fork(vector-effects): the shapes Copy Shape stages copy (UPSTREAM.md › Vector Effects test notes).
    pub(super) copies: Option<&'a copy::CopyMap>,
}

/// fork(vector-effects): how dark `paint` (laid out on the shape `path`, as the shape draws it) is at a point,
/// for the fill patterns' "Fill's Gradient" ramp: 1 − luminance, times its alpha.
fn shade_of(paint: &Fill, path: &photocraft_doc::Path) -> impl Fn(vectorcraft_geom::Point) -> f64 {
    let pb = path.control_bounds().unwrap_or((0.0, 0.0, 0.0, 0.0));
    let p = photocraft_vector::Paint::from_fill(paint, pb, pb);
    move |q| {
        let c = p.at(q.x, q.y);
        let lum = 0.2126 * f64::from(c[0]) + 0.7152 * f64::from(c[1]) + 0.0722 * f64::from(c[2]);
        ((1.0 - lum) * f64::from(c[3])).clamp(0.0, 1.0)
    }
}

/// A piece's own fill and stroke, when it differs from its source's (Blend's steps).
pub(super) type Look = (Option<Fill>, Option<ShapeStroke>);

pub(super) fn lerp_color(a: &Color, b: &Color, t: f32) -> Color {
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

pub(super) fn lerp_fill(a: &Option<Fill>, b: &Option<Fill>, t: f32) -> Option<Fill> {
    match (a, b) {
        (Some(Fill::Solid(x)), Some(Fill::Solid(y))) => Some(Fill::Solid(lerp_color(x, y, t))),
        _ => {
            if t < 0.5 {
                a.clone()
            } else {
                b.clone()
            }
        }
    }
}

pub(super) fn lerp_stroke(a: &Option<ShapeStroke>, b: &Option<ShapeStroke>, t: f32) -> Option<ShapeStroke> {
    match (a, b) {
        (Some(x), Some(y)) => {
            let mut s = x.clone();
            s.width += (y.width - x.width) * t;
            s.opacity += (y.opacity - x.opacity) * t;
            crate::cmd::hr_width_cmds::lerp(&mut s, x, y, f64::from(t)); // fork(vector-tools)
            if let (Fill::Solid(p), Fill::Solid(q)) = (&x.paint, &y.paint) {
                s.paint = Fill::Solid(lerp_color(p, q, t));
            }
            Some(s)
        }
        _ => {
            if t < 0.5 {
                a.clone()
            } else {
                b.clone()
            }
        }
    }
}

/// The pieces source shape `sh` turns into under `ops`, run in order, each with its own look
/// when it has one.
pub(super) fn pieces(sh: &ShapeLayer, ops: &[Op], ctx: Ctx) -> Vec<(Path, Option<Look>)> {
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
pub(super) fn geometry(sh: &ShapeLayer, ops: &[Op], ctx: Ctx) -> (Vec<PathData>, Vec<Option<Look>>) {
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
                geoms =
                    geoms.iter().map(|g| if as_area { po::try_offset_path(g, d, join, ml).unwrap_or_default() } else { offset_line(g, d, join, ml) }).collect();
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
                let mut steps = more::blend_paths(&mine, &theirs, b.steps);
                if let Some(spine) = ctx.spine.filter(|_| b.spine != 0) {
                    steps = more::blend_on_spine(steps, &mine, &theirs, spine);
                }
                for (pd, t) in steps {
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
                        g2.push(if on.fill { more::pattern_in(fx, g, Some(&shade_of(f, &sh.path))) } else { g.clone() });
                        l2.push(Some((Some(f.clone()), None)));
                    }
                    if let Some(st) = &stroke {
                        if on.stroke {
                            let ring = crate::cmd::hr_width_cmds::area(st, &sh.path, g) // fork(vector-tools)
                                .unwrap_or_else(|| po::outline_stroke(g, f64::from(st.width.max(0.0)), po::Cap::Butt, po::Join::Round, 4.0));
                            g2.push(more::pattern_in(fx, &ring, Some(&shade_of(&st.paint, &sh.path))));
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
            looks = if before > 0 && geoms.len().is_multiple_of(before) {
                looks.iter().cycle().take(geoms.len()).cloned().collect()
            } else {
                vec![None; geoms.len()]
            };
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
pub(super) fn offset_line(g: &PathData, d: f64, join: po::Join, ml: f64) -> PathData {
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
