//! fork(vector-tools): a stroke as one closed path (UPSTREAM.md › Width tool).

use photocraft_doc::Knot;
use photocraft_geom::Point;
use vectorcraft_geom::FillRule as Rule;
use vectorcraft_geom::{Anchor, PathData, Point as VPoint, SubPath};
use vectorcraft_pathops::{BoolOp, try_boolean, try_normalize};

use super::*;

/// How far (px) the curves may stray from the stroke as drawn.
const TOLERANCE: f64 = 0.05;

fn curves(s: &Subpath) -> SubPath {
    let p = |q: Point| VPoint::new(q.x, q.y);
    SubPath::new(s.knots.iter().map(|k| Anchor::with_handles(p(k.anchor), p(k.in_ctrl), p(k.out_ctrl))).collect(), s.closed)
}

/// The area `path` fills, its subpaths combined with their operations.
fn area(path: &Path) -> Option<PathData> {
    let rule = match path.fill_rule {
        FillRule::NonZero => Rule::NonZero,
        FillRule::EvenOdd => Rule::EvenOdd,
    };
    let mut out: Option<PathData> = None;
    for c in path.components() {
        let part = PathData::new(path.subpaths.get(c.clone())?.iter().map(curves).collect());
        out = Some(match out {
            None => try_normalize(&part, rule).ok()?,
            Some(a) => {
                let op = match path.effective_op(c.start) {
                    PathOp::Combine | PathOp::Join => BoolOp::Union,
                    PathOp::Subtract => BoolOp::Difference,
                    PathOp::Intersect => BoolOp::Intersect,
                    PathOp::Exclude => BoolOp::Xor,
                };
                try_boolean(&a, Rule::NonZero, &part, rule, op, 1e-3).ok()?
            }
        });
    }
    out
}

/// Knots the line runs smoothly through are no joins: joins there would leave tiny kinks.
fn smooth_knots(l: &mut Polyline) {
    let n = l.pts.len();
    let gentle = 8f64.to_radians().cos();
    for i in 0..n {
        if n < 3 || (!l.closed && (i == 0 || i == n - 1)) {
            continue;
        }
        if let (Some(a), Some(b), Some(c)) = (l.pts.get((i + n - 1) % n), l.pts.get(i), l.pts.get((i + 1) % n))
            && dot(norm(sub(*b, *a)), norm(sub(*c, *b))) > gentle
            && let Some(k) = l.knot.get_mut(i)
        {
            *k = false;
        }
    }
}

/// The outline of `path` stroked with `stroke` (its variable width, dashes, caps and alignment)
/// as a closed path; `None` when there is nothing to draw or it is too complex.
pub fn outline(path: &Path, stroke: &ShapeStroke) -> Option<Path> {
    if path.is_empty() || !stroke.width.is_finite() || stroke.width <= 0.0 {
        return None;
    }
    let mut style = crate::stroke_style(stroke);
    let aligned = stroke.align != StrokeAlign::Center && path.subpaths.iter().all(|s| s.closed);
    if aligned {
        style.width *= 2.0;
        even_sides(&mut style.widths);
    }
    let mut lines = crate::flatten_path(path, TOLERANCE * 0.4);
    lines.iter_mut().for_each(smooth_knots);
    let polys = crate::stroke_polygons(&lines, &style, TOLERANCE * 0.4);
    let all = PathData::new(
        polys.iter().map(|p| SubPath::polyline(&p.iter().map(|q| VPoint::new(q.0, q.1)).collect::<Vec<_>>(), true)).collect(),
    );
    let mut region = try_normalize(&all, Rule::NonZero).ok()?;
    if aligned {
        let op = if stroke.align == StrokeAlign::Inside { BoolOp::Intersect } else { BoolOp::Difference };
        region = try_boolean(&region, Rule::NonZero, &area(path)?, Rule::NonZero, op, 1e-3).ok()?;
    }
    let fit = photocraft_hr_fit::Fit { tolerance: TOLERANCE, corner_angle_deg: 35.0, ..Default::default() };
    let subpaths: Vec<Subpath> = region
        .subpaths
        .iter()
        .filter(|s| s.anchors.len() >= 2 && s.signed_area().abs() > 1e-3)
        .enumerate()
        .map(|(i, s)| {
            let s = photocraft_hr_fit::fit_subpath(s, &fit);
            let p = |q: VPoint| Point::new(q.x, q.y);
            let knots = s.anchors.iter().map(|a| Knot { anchor: p(a.p), in_ctrl: p(a.h_in), out_ctrl: p(a.h_out), smooth: a.kind == vectorcraft_geom::AnchorKind::Smooth }).collect();
            Subpath { closed: true, knots, op: if i == 0 { PathOp::Combine } else { PathOp::Join } }
        })
        .collect();
    (!subpaths.is_empty()).then_some(Path { subpaths, fill_rule: FillRule::EvenOdd, inverted: false })
}

/// `paint` for the outline `new` of a stroke along `old`: a gradient laid out in the shape's own
/// frame stays where it was although the outline is bigger.
pub fn outline_paint(paint: &photocraft_doc::Fill, old: &Path, new: &Path) -> photocraft_doc::Fill {
    use photocraft_doc::{Fill, GradientStyle};
    let mut paint = paint.clone();
    if let Fill::Gradient { angle, scale, style, offset, align: true, .. } = &mut paint
        && let (Some(a), Some(b)) = (old.control_bounds(), new.control_bounds())
    {
        let size = |r: (f64, f64, f64, f64)| ((r.2 - r.0).max(1.0), (r.3 - r.1).max(1.0));
        let ((w0, h0), (w1, h1)) = (size(a), size(b));
        let unit = |w: f64, h: f64| {
            let (chord, len) = crate::gradient_units(f64::from(*angle).to_radians(), w, h);
            if matches!(style, GradientStyle::Linear | GradientStyle::Reflected) { chord } else { len }
        };
        *scale = (f64::from(*scale) * unit(w0, h0) / unit(w1, h1)) as f32;
        let (cx, cy) = (a.0 + w0 * (0.5 + f64::from(offset.0)), a.1 + h0 * (0.5 + f64::from(offset.1)));
        *offset = (((cx - b.0) / w1 - 0.5) as f32, ((cy - b.1) / h1 - 0.5) as f32);
    }
    paint
}
