//! fork(vector-tools): strokes whose width varies along the path (UPSTREAM.md › Width tool).
//!
//! - [`polygons`]: the pieces such a stroke is drawn with (the same kind of pieces, filled the same
//!   way, as [`crate::stroke_polygons`], which calls this when a width profile is set). Dashes
//!   keep the width of the place they are at.
//! - [`outline`]: the stroke as one closed path with clean curves, for exports and effects.
//! - [`follow`]: the width points after the path was edited: they stay where they were put.
//! - [`Track`]: a subpath measured by length, for the Width tool (nearest place, place at `t`).

use photocraft_doc::hr_width::{WidthCurve, WidthPoint, WidthProfile};
use photocraft_doc::{FillRule, LineCap, LineJoin, Path, PathOp, ShapeStroke, StrokeAlign, Subpath};

use crate::flatten::{Polyline, flatten_subpath};
use crate::stroke::{
    DASH_STEP_BUDGET, OUTLINE_POINT_BUDGET, P, StrokeStyle, add, arc_step, circle, circle_points, cross, dot, emit, join_piece, len, mul, norm, perp, sub,
};

pub mod edit;
mod follow;
mod outline;

pub use follow::{carry, follow};
pub use outline::{outline, outline_paint};

/// Both sides get the mean of the two: an Inside or Outside stroke shows one side only.
pub fn even_sides(widths: &mut [WidthProfile]) {
    for p in widths.iter_mut().flat_map(|w| w.points.iter_mut()) {
        let m = (p.left + p.right) / 2.0;
        (p.left, p.right) = (m, m);
    }
}

// ---- a subpath measured by length ------------------------------------------------------------

/// A flattened subpath measured by length.
#[derive(Clone, Debug, Default)]
pub struct Track {
    /// The points; a closed subpath repeats its first one at the end.
    pts: Vec<P>,
    knot: Vec<bool>,
    /// Length from the start to each point.
    at: Vec<f64>,
    pub closed: bool,
}

/// A place on a [`Track`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// Fraction of the length.
    pub t: f64,
    pub point: P,
    /// Unit direction of the path there.
    pub dir: P,
    /// Distance from the point asked about (0 for [`Track::place`]).
    pub distance: f64,
}

impl Place {
    /// The unit normal towards the path's left side.
    pub fn left(&self) -> P {
        perp(self.dir)
    }
}

impl Track {
    pub fn new(s: &Subpath) -> Self {
        Self::of(&flatten_subpath(s, 0.02))
    }

    fn of(pl: &Polyline) -> Self {
        let mut t = Track { closed: pl.closed, ..Default::default() };
        for (i, p) in pl.pts.iter().enumerate() {
            t.push(*p, pl.knot.get(i).copied().unwrap_or(true));
        }
        if pl.closed
            && let (Some(first), true) = (pl.pts.first(), t.pts.len() > 2)
        {
            t.push(*first, true);
            // A closed shape whose last point is its first one keeps it, whatever the distance.
            if t.pts.last() != Some(first) {
                t.pts.push(*first);
                t.knot.push(true);
                t.at.push(t.total());
            }
        } else {
            t.closed = false;
        }
        t
    }

    fn push(&mut self, p: P, knot: bool) {
        match self.pts.last() {
            Some(q) if len(sub(p, *q)) < 1e-9 => {
                if let (Some(k), true) = (self.knot.last_mut(), knot) {
                    *k = true;
                }
            }
            Some(q) => {
                let s = self.total() + len(sub(p, *q));
                self.pts.push(p);
                self.knot.push(knot);
                self.at.push(s);
            }
            None => {
                self.pts.push(p);
                self.knot.push(knot);
                self.at.push(0.0);
            }
        }
    }

    /// The length.
    pub fn total(&self) -> f64 {
        self.at.last().copied().unwrap_or(0.0)
    }

    /// The segment that holds length `s`.
    fn segment(&self, s: f64) -> usize {
        self.at.partition_point(|a| *a <= s).saturating_sub(1).min(self.pts.len().saturating_sub(2))
    }

    fn point_at(&self, s: f64) -> Option<(usize, P)> {
        let i = self.segment(s);
        let a = *self.pts.get(i)?;
        let Some(b) = self.pts.get(i + 1) else { return Some((i, a)) };
        let (s0, s1) = (self.at.get(i)?, self.at.get(i + 1)?);
        let u = if s1 > s0 { ((s - s0) / (s1 - s0)).clamp(0.0, 1.0) } else { 0.0 };
        Some((i, add(a, mul(sub(*b, a), u))))
    }

    /// The place at fraction `t`.
    pub fn place(&self, t: f64) -> Option<Place> {
        let (i, point) = self.point_at(t.clamp(0.0, 1.0) * self.total())?;
        let dir = norm(sub(*self.pts.get(i + 1)?, *self.pts.get(i)?));
        Some(Place { t: t.clamp(0.0, 1.0), point, dir, distance: 0.0 })
    }

    /// The place nearest to `p`.
    pub fn nearest(&self, p: P) -> Option<Place> {
        let total = self.total();
        if total <= 0.0 {
            return None;
        }
        let mut best: Option<Place> = None;
        for (i, w) in self.pts.windows(2).enumerate() {
            let &[a, b] = w else { continue };
            let ab = sub(b, a);
            let l2 = dot(ab, ab);
            let u = if l2 > 0.0 { (dot(sub(p, a), ab) / l2).clamp(0.0, 1.0) } else { 0.0 };
            let q = add(a, mul(ab, u));
            let d = len(sub(p, q));
            if best.is_none_or(|b| d < b.distance) {
                let s0 = self.at.get(i).copied().unwrap_or(0.0);
                best = Some(Place { t: ((s0 + u * l2.sqrt()) / total).clamp(0.0, 1.0), point: q, dir: norm(ab), distance: d });
            }
        }
        best
    }

    /// The points from `t0` to `t1`, for drawing.
    pub fn points(&self) -> &[P] {
        &self.pts
    }
}

// ---- drawing ---------------------------------------------------------------------------------

/// A point of the stroke's line with the half widths (left, right) before and after it.
#[derive(Clone, Copy, Debug)]
struct Station {
    s: f64,
    p: P,
    knot: bool,
    before: P,
    after: P,
}

/// How often one stretch between two points may be halved to follow the width curve.
const MAX_HALVINGS: u32 = 7;

/// The stations of `t`: its points and those the width curve needs, half widths in px.
fn stations(t: &Track, curve: &WidthCurve, half: f64, tol: f64) -> Vec<Station> {
    let total = t.total();
    let width = |s: f64| {
        let (a, b) = curve.around(if total > 0.0 { s / total } else { 0.0 });
        (mul(a, half), mul(b, half))
    };
    let mut places: Vec<f64> = curve.places().map(|x| x * total).collect();
    places.sort_by(f64::total_cmp);
    let mut out: Vec<Station> = Vec::with_capacity(t.pts.len() + places.len() * 8);
    let station = |s: f64, p: P, knot: bool| {
        let (before, after) = width(s);
        Station { s, p, knot, before, after }
    };
    for (i, p) in t.pts.iter().enumerate() {
        let s = t.at.get(i).copied().unwrap_or(0.0);
        out.push(station(s, *p, t.knot.get(i).copied().unwrap_or(true)));
        let (Some(q), Some(s1)) = (t.pts.get(i + 1), t.at.get(i + 1).copied()) else { continue };
        let at = |x: f64| add(*p, mul(sub(*q, *p), (x - s) / (s1 - s)));
        let from = places.partition_point(|x| *x <= s + 1e-9);
        let to = places.partition_point(|x| *x < s1 - 1e-9);
        let mut a = s;
        for stop in places.get(from..to.max(from)).unwrap_or_default().iter().copied().chain([s1]) {
            if stop - a <= 1e-9 {
                continue;
            }
            halve(&width, (a, width(a).1), (stop, width(stop).0), tol, MAX_HALVINGS, &mut |x| out.push(station(x, at(x), false)));
            if stop < s1 {
                out.push(station(stop, at(stop), false));
            }
            a = stop;
        }
    }
    out
}

/// Calls `add` in order for the places between `a` and `b` where a straight run between them would
/// stray from the width curve by more than `tol`.
fn halve(width: &impl Fn(f64) -> (P, P), a: (f64, P), b: (f64, P), tol: f64, depth: u32, add: &mut impl FnMut(f64)) {
    if depth == 0 {
        return;
    }
    let off = |u: f64| {
        let w = width(a.0 + (b.0 - a.0) * u).0;
        let line = (a.1.0 + (b.1.0 - a.1.0) * u, a.1.1 + (b.1.1 - a.1.1) * u);
        (w.0 - line.0).abs().max((w.1 - line.1).abs())
    };
    if off(0.25).max(off(0.5)).max(off(0.75)) <= tol {
        return;
    }
    let m = (a.0 + b.0) / 2.0;
    let wm = width(m).0;
    halve(width, a, (m, wm), tol, depth - 1, add);
    add(m);
    halve(width, (m, wm), b, tol, depth - 1, add);
}

/// The dashes of a line `total` long as lengths `(from, to)`. On a closed line a dash across the
/// start has a negative `from`. Past the step budget the rest is one dash.
fn dashes(total: f64, closed: bool, pattern: &[f64], offset: f64, steps_left: &mut usize) -> Vec<(f64, f64)> {
    if pattern.len() > 32 || !offset.is_finite() || pattern.iter().any(|d| !d.is_finite() || *d < 0.0) {
        return Vec::new();
    }
    let mut pat = pattern.to_vec();
    if pat.len() % 2 == 1 {
        pat.extend_from_slice(pattern);
    }
    let period: f64 = pat.iter().sum();
    if !period.is_finite() || period <= 1e-9 || total <= 0.0 {
        return Vec::new();
    }
    let mut out: Vec<(f64, f64)> = Vec::new();
    let mut s = -offset.rem_euclid(period);
    'walk: loop {
        for (i, d) in pat.iter().enumerate() {
            let e = s + d;
            if *steps_left == 0 || (*d > 0.0 && e == s) {
                out.push((s.max(0.0), total));
                break 'walk;
            }
            *steps_left -= 1;
            // A dash that only touches the start or the end is none, except a dot on a line's end.
            if i % 2 == 0 && ((e > 1e-9 && s < total - 1e-9) || (*d == 0.0 && s >= -1e-9 && s <= total + if closed { -1e-9 } else { 1e-9 })) {
                out.push((s.max(0.0), e.min(total)));
            }
            s = e;
            if s > total + 1e-9 {
                break 'walk;
            }
        }
    }
    if closed
        && out.len() > 1
        && let (Some(a), Some(b)) = (out.first().copied(), out.last().copied())
        && a.0 <= 1e-9
        && b.1 >= total - 1e-9
    {
        // It has a join at the start, not two caps.
        out.pop();
        if let Some(first) = out.first_mut() {
            first.0 = b.0 - total;
        }
    }
    out
}

/// The stations from length `from` to `to` (`from` is negative across a closed line's start).
fn stretch(t: &Track, all: &[Station], curve: &WidthCurve, half: f64, (from, to): (f64, f64)) -> Vec<Station> {
    let total = t.total();
    let at = |s: f64| -> Option<Station> {
        let (_, p) = t.point_at(s)?;
        let (b, a) = curve.around(s / total);
        Some(Station { s, p, knot: true, before: mul(b, half), after: mul(a, half) })
    };
    let run = |a: f64, b: f64| -> Vec<Station> {
        let lo = all.partition_point(|x| x.s <= a + 1e-9);
        let hi = all.partition_point(|x| x.s < b - 1e-9);
        at(a).into_iter().chain(all.get(lo..hi.max(lo)).unwrap_or_default().iter().copied()).chain(at(b)).collect()
    };
    if from >= 0.0 {
        return run(from, to);
    }
    let mut out = run(from + total, total);
    let head = run(0.0, to);
    if let (Some(seam), Some(first)) = (out.last_mut(), head.first()) {
        seam.after = first.after;
        seam.knot = t.knot.first().copied().unwrap_or(true);
    }
    out.extend(head.into_iter().skip(1));
    out
}

/// The pieces of the strokes along `lines` with `style.widths`; fill them with the non-zero rule.
pub(crate) fn polygons(lines: &[Polyline], style: &StrokeStyle, tol: f64) -> Vec<Vec<P>> {
    let half = style.width * 0.5;
    let mut steps_left = DASH_STEP_BUDGET;
    let mut pieces: Vec<(Vec<Station>, bool)> = Vec::new();
    let shared = if style.widths.len() == 1 { style.widths.first() } else { None };
    let plain = WidthProfile::default();
    for (i, pl) in lines.iter().enumerate() {
        if pl.pts.iter().any(|p| !p.0.is_finite() || !p.1.is_finite()) {
            continue;
        }
        let t = Track::of(pl);
        let curve = shared.or(style.widths.get(i)).unwrap_or(&plain).curve(t.closed);
        let all = stations(&t, &curve, half, tol);
        if style.dashes.is_empty() {
            let mut all = all;
            if t.closed
                && let Some(last) = all.pop()
                && let Some(first) = all.first_mut()
            {
                first.before = last.before;
            }
            pieces.push((all, t.closed));
            continue;
        }
        for (a, b) in dashes(t.total(), t.closed, &style.dashes, style.dash_offset, &mut steps_left) {
            if t.closed && a <= 0.0 && b - a >= t.total() - 1e-9 {
                let mut whole = all.clone();
                whole.pop();
                pieces.push((whole, true));
            } else {
                pieces.push((stretch(&t, &all, &curve, half, (a, b)), false));
            }
        }
    }
    let widest = pieces.iter().flat_map(|p| &p.0).flat_map(|s| [s.before.0, s.before.1, s.after.0, s.after.1]).fold(0.0, f64::max);
    if !widest.is_finite() {
        return Vec::new();
    }
    // Round caps and joins get coarser when there would be too many points (as for plain strokes).
    let rounds: usize = pieces.iter().map(|(p, _)| 2 + if style.join == LineJoin::Round { p.iter().filter(|s| s.knot).count() } else { 0 }).sum();
    let full = circle_points(widest, tol);
    let arc_cap = if rounds.saturating_mul(full) > OUTLINE_POINT_BUDGET { (OUTLINE_POINT_BUDGET / rounds.max(1)).clamp(4, full) } else { usize::MAX };
    let mut out = Vec::new();
    for (p, closed) in &pieces {
        piece(p, *closed, style, tol, arc_cap, &mut out);
    }
    out
}

/// One unbroken line: ribbons, joins and caps.
fn piece(line: &[Station], closed: bool, style: &StrokeStyle, tol: f64, arc_cap: usize, out: &mut Vec<Vec<P>>) {
    let mut st: Vec<Station> = Vec::with_capacity(line.len());
    for s in line {
        match st.last_mut() {
            Some(q) if len(sub(s.p, q.p)) < 1e-9 => {
                q.after = s.after;
                q.knot |= s.knot;
            }
            _ => st.push(*s),
        }
    }
    let n = st.len();
    let Some(first) = st.first().copied() else { return };
    if n == 1 {
        // A dot: only round and square caps draw something.
        let (c, r) = (first.p, (first.after.0 + first.after.1) / 2.0);
        match style.cap {
            LineCap::Round if r > 0.0 => emit(out, circle(c, r, tol, arc_cap)),
            LineCap::Square => emit(out, vec![(c.0 - r, c.1 - r), (c.0 + r, c.1 - r), (c.0 + r, c.1 + r), (c.0 - r, c.1 + r)]),
            _ => {}
        }
        return;
    }
    let closed = closed && n > 2;
    let get = |i: usize| st.get(i % n).copied().unwrap_or(first);
    let dir = |i: usize| norm(sub(get(i + 1).p, get(i).p));
    let seg_len = |i: usize| len(sub(get(i + 1).p, get(i).p));
    let segs = if closed { n } else { n - 1 };
    // As in `stroke_one`: a gentle turn whose inner side does not fold back continues the ribbon.
    let cos_smooth = 25f64.to_radians().cos();
    let smooth = |j: usize| -> bool {
        if !closed && (j == 0 || j == n - 1) {
            return false;
        }
        let v = get(j);
        let before = (j + n - 1) % n;
        let d = dot(dir(before), dir(j));
        if d > 1.0 - 1e-12 {
            return true;
        }
        if v.knot || d < cos_smooth {
            return false;
        }
        let tan_half = ((1.0 - d) / (1.0 + d)).max(0.0).sqrt();
        let w = v.before.0.max(v.before.1).max(v.after.0).max(v.after.1);
        w * tan_half < 0.5 * seg_len(before).min(seg_len(j))
    };
    // Where the offset lines of both segments meet, for a half width of 1.
    let corner = |j: usize| -> P {
        let (d1, d2) = (dir((j + n - 1) % n), dir(j));
        let cos_half = ((1.0 + dot(d1, d2)) * 0.5).max(1e-9).sqrt();
        mul(norm(add(perp(d1), perp(d2))), 1.0 / cos_half)
    };
    let (mut left, mut right): (Vec<P>, Vec<P>) = (Vec::new(), Vec::new());
    for i in 0..segs {
        let (a, b) = (get(i), get(i + 1));
        let (d1, j) = (dir(i), (i + 1) % n);
        let nrm = perp(d1);
        if left.is_empty() {
            let off = if i == 0 && smooth(0) { corner(0) } else { nrm };
            left.push(add(a.p, mul(off, a.after.0)));
            right.push(sub(a.p, mul(off, a.after.1)));
        }
        if smooth(j) {
            let off = corner(j);
            left.push(add(b.p, mul(off, b.before.0)));
            right.push(sub(b.p, mul(off, b.before.1)));
            if j == 0 {
                let mut poly = std::mem::take(&mut left);
                poly.extend(right.drain(..).rev());
                emit(out, poly);
            } else if b.after != b.before {
                left.push(add(b.p, mul(off, b.after.0)));
                right.push(sub(b.p, mul(off, b.after.1)));
            }
            continue;
        }
        left.push(add(b.p, mul(nrm, b.before.0)));
        right.push(sub(b.p, mul(nrm, b.before.1)));
        let mut poly = std::mem::take(&mut left);
        poly.extend(right.drain(..).rev());
        emit(out, poly);
        if closed || j != n - 1 {
            let d2 = dir(j);
            // The join is on the outer side of the turn: that side's width.
            let hw = if cross(d1, d2) > 0.0 { b.before.0.min(b.after.0) } else { b.before.1.min(b.after.1) };
            let join = match (style.join, b.knot) {
                (LineJoin::Round, _) => LineJoin::Round,
                (jn, true) => jn,
                (_, false) => LineJoin::Miter,
            };
            join_piece(b.p, d1, d2, hw, join, if b.knot { style.miter_limit.min(500.0) } else { f64::INFINITY }, tol, arc_cap, out);
        }
    }
    if !closed {
        let last = get(n - 1);
        // Looking out of the start, the sides are swapped.
        cap(first.p, mul(dir(0), -1.0), (first.after.1, first.after.0), style.cap, tol, arc_cap, out);
        cap(last.p, dir(n - 2), last.before, style.cap, tol, arc_cap, out);
    }
}

/// The cap at `p` looking along `dir`, over the half widths `(left, right)`: exactly as wide as
/// the line's end, so it never bulges past a taper.
fn cap(p: P, dir: P, (l, r): P, cap: LineCap, tol: f64, arc_cap: usize, out: &mut Vec<Vec<P>>) {
    let radius = (l + r) / 2.0;
    if radius <= 0.0 {
        return;
    }
    let n = perp(dir);
    let c = add(p, mul(n, (l - r) / 2.0));
    match cap {
        LineCap::Butt => {}
        LineCap::Round => {
            let mut steps = (std::f64::consts::PI / arc_step(radius, tol)).ceil() as usize;
            if arc_cap != usize::MAX {
                steps = steps.min(arc_cap / 2);
            }
            let steps = steps.max(4);
            let arc = (0..=steps).map(|k| {
                let a = std::f64::consts::PI * k as f64 / steps as f64;
                add(c, add(mul(n, radius * a.cos()), mul(dir, radius * a.sin())))
            });
            emit(out, arc.collect());
        }
        LineCap::Square => {
            let (a, b, e) = (add(c, mul(n, radius)), sub(c, mul(n, radius)), mul(dir, radius));
            emit(out, vec![a, add(a, e), add(b, e), b]);
        }
    }
}

#[cfg(test)]
mod tests;
