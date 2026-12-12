//! fork(image-trace): one curve-fitting core for Image Trace, Simplify and Smooth.
//!
//! - [`fit_run`] refits a chain of cubic segments with Raph Levien's optimal Bézier fitting
//!   (kurbo's `simplify_bezpath`, area- and moment-preserving), then snaps pieces that are within
//!   reach of an exact straight line or circular arc to it. The ends of the chain never move. A
//!   refit is only kept when it has fewer pieces and stays within the tolerance of the original
//!   (measured both ways), so it never makes a path worse.
//! - [`fit_subpath`] does that for one subpath, splitting it at its corners.
//! - [`refit_shared`] does it for many subpaths at once while keeping edges that two shapes share
//!   identical in both (Image Trace's abutting shapes): every shared stretch is refitted once and
//!   handed to both, so no hairline gap or overlap opens between them.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use kurbo::simplify::{SimplifyOptLevel, SimplifyOptions, simplify_bezpath};
use kurbo::{BezPath, CubicBez, ParamCurve, ParamCurveNearest, PathEl, Point, Rect, Vec2};
use vectorcraft_geom::{Anchor, AnchorKind, SubPath};

#[cfg(test)]
mod tests;

/// Longer chains are left as they are (the fit's cost grows faster than their length).
const MAX_RUN: usize = 4_000;
/// Chains up to this long get kurbo's optimised subdivision; longer ones its faster subdivision.
const OPTIMIZE_UP_TO: usize = 80;
/// Anchors whose two sides turn by less than this (degrees) count as smooth.
const SMOOTH_DEG: f64 = 1.5;

/// How to fit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    /// The farthest (px) the result may stray from the original.
    pub tolerance: f64,
    /// Anchors where the path turns by more than this (degrees) stay corners.
    pub corner_angle_deg: f64,
    /// Pieces within reach of a straight line become exactly straight.
    pub snap_lines: bool,
    /// Pieces within reach of a circular arc become exactly that arc.
    pub snap_arcs: bool,
    /// Refit with optimal curves; false only snaps the pieces there are.
    pub refit: bool,
}

impl Default for Fit {
    fn default() -> Self {
        Fit { tolerance: 0.5, corner_angle_deg: 30.0, snap_lines: true, snap_arcs: true, refit: true }
    }
}

impl Fit {
    fn tol(&self) -> f64 {
        if self.tolerance.is_finite() { self.tolerance.clamp(1e-4, 1e4) } else { 0.5 }
    }
    /// How close a piece must come to a line or arc to snap to it (a third of the tolerance, so
    /// the tangent change at its ends stays invisible).
    fn snap_reach(&self) -> f64 {
        self.tol() * 0.35
    }
}

// ---------------------------------------------------------------------------------------------
// Small geometry

fn finite(p: Point) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

fn start_tangent(c: &CubicBez) -> Vec2 {
    for q in [c.p1, c.p2, c.p3] {
        let v = q - c.p0;
        if v.hypot2() > 1e-18 {
            return v;
        }
    }
    Vec2::ZERO
}

fn end_tangent(c: &CubicBez) -> Vec2 {
    for q in [c.p2, c.p1, c.p0] {
        let v = c.p3 - q;
        if v.hypot2() > 1e-18 {
            return v;
        }
    }
    Vec2::ZERO
}

/// The angle (degrees, 0..=180) between two directions; 0 when either is zero.
fn turn(a: Vec2, b: Vec2) -> f64 {
    if a.hypot2() < 1e-18 || b.hypot2() < 1e-18 {
        return 0.0;
    }
    a.cross(b).atan2(a.dot(b)).abs().to_degrees()
}

fn line(a: Point, b: Point) -> CubicBez {
    CubicBez::new(a, a, b, b)
}

fn is_line(c: &CubicBez) -> bool {
    seg_dist(c.p1, c.p0, c.p3) < 1e-9 && seg_dist(c.p2, c.p0, c.p3) < 1e-9
}

fn seg_dist(p: Point, a: Point, b: Point) -> f64 {
    let ab = b - a;
    let l2 = ab.hypot2();
    if l2 < 1e-18 {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / l2).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

fn bbox(c: &CubicBez) -> Rect {
    Rect::from_points(c.p0, c.p3).union_pt(c.p1).union_pt(c.p2)
}

fn rect_dist(r: &Rect, p: Point) -> f64 {
    let dx = (r.x0 - p.x).max(0.0).max(p.x - r.x1);
    let dy = (r.y0 - p.y).max(0.0).max(p.y - r.y1);
    dx.hypot(dy)
}

/// The farthest any sample of `a` lies from the curve `b` (bounding boxes skip far pieces).
fn one_way(a: &[CubicBez], b: &[CubicBez]) -> f64 {
    let boxes: Vec<Rect> = b.iter().map(bbox).collect();
    let mut worst = 0.0f64;
    for c in a {
        for i in 0..=8 {
            let p = c.eval(f64::from(i) / 8.0);
            let mut best = f64::INFINITY;
            for (s, r) in b.iter().zip(&boxes) {
                if rect_dist(r, p) >= best {
                    continue;
                }
                best = best.min(s.nearest(p, 1e-4).distance_sq.max(0.0).sqrt());
            }
            worst = worst.max(best);
        }
    }
    worst
}

/// The farthest the two chains stray from each other (both ways).
pub fn deviation(a: &[CubicBez], b: &[CubicBez]) -> f64 {
    one_way(a, b).max(one_way(b, a))
}

// ---------------------------------------------------------------------------------------------
// Snapping

/// The circle through three points: centre and radius (`None` when they are in a line).
fn circle(a: Point, b: Point, c: Point) -> Option<(Point, f64)> {
    let d = 2.0 * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));
    if d.abs() < 1e-9 {
        return None;
    }
    let (a2, b2, c2) = (a.to_vec2().hypot2(), b.to_vec2().hypot2(), c.to_vec2().hypot2());
    let ux = (a2 * (b.y - c.y) + b2 * (c.y - a.y) + c2 * (a.y - b.y)) / d;
    let uy = (a2 * (c.x - b.x) + b2 * (a.x - c.x) + c2 * (b.x - a.x)) / d;
    let o = Point::new(ux, uy);
    let r = o.distance(a);
    (r.is_finite() && r > 1e-6).then_some((o, r))
}

fn wrap(a: f64) -> f64 {
    let t = std::f64::consts::TAU;
    let mut a = a % t;
    if a > std::f64::consts::PI {
        a -= t;
    } else if a <= -std::f64::consts::PI {
        a += t;
    }
    a
}

/// The circle through `a` and `b` that best fits `samples` (least squares), starting from the
/// circle centred at `guess`: its centre slides along the perpendicular bisector of `a`–`b`.
fn best_circle(a: Point, b: Point, guess: Point, samples: &[Point]) -> (Point, f64) {
    let mid = a.midpoint(b);
    let chord = b - a;
    let len = chord.hypot();
    if len < 1e-9 {
        return (guess, guess.distance(a));
    }
    let n = Vec2::new(-chord.y, chord.x) / len;
    let cost = |t: f64| {
        let o = mid + n * t;
        let r = o.distance(a);
        samples.iter().map(|p| (p.distance(o) - r).powi(2)).sum::<f64>()
    };
    let t0 = (guess - mid).dot(n);
    let (mut lo, mut hi) = (t0 - len, t0 + len);
    let g = 0.618_033_988_749_895;
    for _ in 0..60 {
        let (x1, x2) = (hi - g * (hi - lo), lo + g * (hi - lo));
        if cost(x1) < cost(x2) {
            hi = x2;
        } else {
            lo = x1;
        }
    }
    let o = mid + n * ((lo + hi) / 2.0);
    (o, o.distance(a))
}

/// The cubic of the circular arc around `o` from `a` to `b` turning by `sweep` radians (|sweep| at
/// most a quarter turn or so, where one cubic is within 0.03 % of the circle).
fn arc_cubic(o: Point, r: f64, a: Point, b: Point, sweep: f64) -> CubicBez {
    let k = 4.0 / 3.0 * (sweep / 4.0).tan() * r;
    let ta = (a - o).normalize();
    let tb = (b - o).normalize();
    // Tangents: the radius turned a quarter in the direction of travel.
    let perp = |v: Vec2| Vec2::new(-v.y, v.x);
    CubicBez::new(a, a + perp(ta) * k, b - perp(tb) * k, b)
}

/// `c` as an exact straight line or circular arc when it is within `reach` of one.
fn snapped(c: &CubicBez, fit: &Fit) -> Option<CubicBez> {
    if is_line(c) {
        return None;
    }
    let reach = fit.snap_reach();
    let samples: Vec<Point> = (1..16).map(|i| c.eval(f64::from(i) / 16.0)).collect();
    if fit.snap_lines && c.p0.distance(c.p3) > reach * 4.0 && samples.iter().all(|&p| seg_dist(p, c.p0, c.p3) <= reach) {
        return Some(line(c.p0, c.p3));
    }
    if fit.snap_arcs {
        let m = c.eval(0.5);
        let (o, r) = best_circle(c.p0, c.p3, circle(c.p0, m, c.p3)?.0, &samples);
        let (a0, am, a3) = ((c.p0 - o).atan2(), (m - o).atan2(), (c.p3 - o).atan2());
        let (d1, d2) = (wrap(am - a0), wrap(a3 - am));
        let sweep = d1 + d2;
        // One cubic stays a faithful arc up to a quarter turn (a little over is still fine).
        if d1 * d2 <= 0.0 || sweep.abs() > std::f64::consts::FRAC_PI_2 * 1.05 || sweep.abs() < 0.05 || r > 1e5 {
            return None;
        }
        if !samples.iter().all(|&p| (p.distance(o) - r).abs() <= reach) {
            return None;
        }
        let arc = arc_cubic(o, r, c.p0, c.p3, sweep);
        if [arc.p1, arc.p2].iter().all(|&p| finite(p)) {
            return Some(arc);
        }
    }
    None
}

fn snap_all(segs: &mut [CubicBez], fit: &Fit) -> bool {
    let mut any = false;
    if !(fit.snap_lines || fit.snap_arcs) {
        return false;
    }
    for c in segs.iter_mut() {
        if let Some(s) = snapped(c, fit) {
            *c = s;
            any = true;
        }
    }
    any
}

// ---------------------------------------------------------------------------------------------
// Refit

fn to_cubics(path: &BezPath) -> Vec<CubicBez> {
    let mut out = Vec::new();
    let mut last: Option<Point> = None;
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => last = Some(p),
            PathEl::LineTo(p) => {
                if let Some(a) = last {
                    out.push(line(a, p));
                }
                last = Some(p);
            }
            PathEl::QuadTo(q, p) => {
                if let Some(a) = last {
                    out.push(CubicBez::new(a, a + (q - a) * (2.0 / 3.0), p + (q - p) * (2.0 / 3.0), p));
                }
                last = Some(p);
            }
            PathEl::CurveTo(p1, p2, p) => {
                if let Some(a) = last {
                    out.push(CubicBez::new(a, p1, p2, p));
                }
                last = Some(p);
            }
            PathEl::ClosePath => {}
        }
    }
    out
}

/// Levien's optimal fit of one smooth chain (no corners inside), ends kept exactly.
fn optimal(segs: &[CubicBez], tol: f64) -> Option<Vec<CubicBez>> {
    let (first, last) = (segs.first()?, segs.last()?);
    let mut path = BezPath::new();
    path.move_to(first.p0);
    for c in segs {
        path.curve_to(c.p1, c.p2, c.p3);
    }
    let level = if segs.len() <= OPTIMIZE_UP_TO { SimplifyOptLevel::Optimize } else { SimplifyOptLevel::Subdivide };
    // The chain has no corners (they were split off), so kurbo must not split it again.
    let opts = SimplifyOptions::default().opt_level(level).angle_thresh(1e12);
    let fitted = std::panic::catch_unwind(|| simplify_bezpath(path, tol, &opts)).ok()?;
    let mut out = to_cubics(&fitted);
    if out.is_empty() || out.iter().any(|c| ![c.p0, c.p1, c.p2, c.p3].iter().all(|&p| finite(p))) {
        return None;
    }
    // Ends exactly where they were (the fit may round them).
    if let Some(c) = out.first_mut() {
        let d = first.p0 - c.p0;
        c.p0 = first.p0;
        c.p1 += d;
    }
    if let Some(c) = out.last_mut() {
        let d = last.p3 - c.p3;
        c.p3 = last.p3;
        c.p2 += d;
    }
    Some(out)
}

/// Steps: short straight pieces with a corner at each end that turn opposite ways (the 1 px jogs a
/// trace leaves where it levels the top of a curve). `true` for each such piece.
fn jogs(segs: &[CubicBez], closed: bool, fit: &Fit) -> Vec<bool> {
    let n = segs.len();
    let short = (fit.tol() * 1.5).max(1.0);
    let corner = fit.corner_angle_deg;
    (0..n)
        .map(|i| {
            let Some(c) = segs.get(i) else { return false };
            if !is_line(c) || c.p0.distance(c.p3) > short || n < 3 {
                return false;
            }
            let prev = if i > 0 { segs.get(i - 1) } else if closed { segs.last() } else { None };
            let next = if i + 1 < n { segs.get(i + 1) } else if closed { segs.first() } else { None };
            let (Some(a), Some(b)) = (prev, next) else { return false };
            let d = c.p3 - c.p0;
            let (ta, tb) = (end_tangent(a), start_tangent(b));
            let (t1, t2) = (turn(ta, d), turn(d, tb));
            t1 > corner && t2 > corner && ta.cross(d) * d.cross(tb) < 0.0
        })
        .collect()
}

/// Whether anchor `i` (the start of piece `i`) ends a jog (see [`jogs`]).
fn soft(j: &[bool], i: usize, closed: bool) -> bool {
    let before = if i > 0 { j.get(i - 1).copied() } else if closed { j.last().copied() } else { None };
    j.get(i).copied().unwrap_or(false) || before.unwrap_or(false)
}

/// The chain with its inner jogs collapsed to their midpoints (the pieces either side meet there).
fn without_jogs(segs: &[CubicBez], fit: &Fit) -> Vec<CubicBez> {
    let j = jogs(segs, false, fit);
    let n = segs.len();
    let mut out: Vec<CubicBez> = Vec::with_capacity(n);
    let mut carry: Option<Vec2> = None;
    for (i, c) in segs.iter().enumerate() {
        let inner = i > 0 && i + 1 < n && j.get(i).copied().unwrap_or(false);
        if inner {
            let m = c.p0.midpoint(c.p3);
            if let Some(prev) = out.last_mut() {
                let d = m - prev.p3;
                prev.p3 = m;
                prev.p2 += d;
            }
            carry = Some(m - c.p3);
            continue;
        }
        let mut c = *c;
        if let Some(d) = carry.take() {
            c.p0 += d;
            c.p1 += d;
        }
        out.push(c);
    }
    out
}

/// Splits a chain at its corners (where it turns by more than `corner_deg`).
fn split_at_corners(segs: &[CubicBez], corner_deg: f64) -> Vec<&[CubicBez]> {
    let mut out = Vec::new();
    let mut from = 0;
    for i in 1..segs.len() {
        if let (Some(a), Some(b)) = (segs.get(i - 1), segs.get(i))
            && turn(end_tangent(a), start_tangent(b)) > corner_deg
        {
            if let Some(s) = segs.get(from..i) {
                out.push(s);
            }
            from = i;
        }
    }
    if let Some(s) = segs.get(from..) {
        out.push(s);
    }
    out
}

/// Refits a chain of pieces whose ends stay put: the corners inside it stay corners, each smooth
/// stretch between them is refitted with optimal curves, then pieces near a line or arc snap to
/// it. The result is kept only if it has fewer pieces (or the same number, snapped) and strays no
/// more than the tolerance from the original; otherwise the original comes back unchanged.
pub fn fit_run(segs: &[CubicBez], fit: &Fit) -> Vec<CubicBez> {
    if segs.is_empty() || segs.len() > MAX_RUN || segs.iter().any(|c| ![c.p0, c.p1, c.p2, c.p3].iter().all(|&p| finite(p))) {
        return segs.to_vec();
    }
    let tol = fit.tol();
    let mut out: Vec<CubicBez> = Vec::with_capacity(segs.len());
    if fit.refit {
        let clean = without_jogs(segs, fit);
        for part in split_at_corners(&clean, fit.corner_angle_deg.clamp(0.0, 180.0)) {
            match (part.len() > 1).then(|| optimal(part, tol)).flatten() {
                Some(f) if f.len() < part.len() => out.extend(f),
                _ => out.extend_from_slice(part),
            }
        }
    } else {
        out.extend_from_slice(segs);
    }
    let snapped_any = snap_all(&mut out, fit);
    let fewer = out.len() < segs.len();
    if !(fewer || snapped_any) {
        return segs.to_vec();
    }
    if deviation(segs, &out) > tol * 1.25 {
        // The refit strayed: try snapping the original pieces alone.
        let mut only = segs.to_vec();
        if snap_all(&mut only, fit) && deviation(segs, &only) <= tol * 1.25 {
            return only;
        }
        return segs.to_vec();
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Subpaths

fn pieces(sp: &SubPath) -> Vec<CubicBez> {
    let a: Vec<Anchor> = sp.anchors.iter().copied().collect();
    let n = a.len();
    if n < 2 {
        return Vec::new();
    }
    let count = if sp.closed { n } else { n - 1 };
    (0..count)
        .filter_map(|i| {
            let (p, q) = (a.get(i)?, a.get((i + 1) % n)?);
            Some(CubicBez::new(p.p, p.h_out, q.h_in, q.p))
        })
        .collect()
}

fn kind_between(a: Option<&CubicBez>, b: Option<&CubicBez>) -> AnchorKind {
    match (a, b) {
        (Some(a), Some(b)) => {
            let (ta, tb) = (end_tangent(a), start_tangent(b));
            let handles = !is_line(a) && !is_line(b) && a.p2 != a.p3 && b.p1 != b.p0;
            if handles && turn(ta, tb) < SMOOTH_DEG { AnchorKind::Smooth } else { AnchorKind::Corner }
        }
        _ => AnchorKind::Corner,
    }
}

/// A subpath from its pieces (`closed`: the last ends where the first starts). Anchor kinds come
/// from the geometry: smooth where both sides have handles and run on in one direction.
pub fn from_pieces(segs: &[CubicBez], closed: bool) -> Option<SubPath> {
    let n = segs.len();
    let first = segs.first()?;
    let mut anchors = Vec::with_capacity(n + 1);
    for i in 0..n {
        let c = segs.get(i)?;
        let prev = if i > 0 { segs.get(i - 1) } else if closed { segs.last() } else { None };
        let h_in = prev.map_or(c.p0, |p| p.p2);
        anchors.push(Anchor { p: c.p0, h_in, h_out: c.p1, kind: kind_between(prev, Some(c)) });
    }
    if !closed {
        let last = segs.last()?;
        anchors.push(Anchor { p: last.p3, h_in: last.p2, h_out: last.p3, kind: AnchorKind::Corner });
    } else if first.p0.distance(segs.last()?.p3) > 1e-6 {
        return None;
    }
    Some(SubPath::new(anchors, closed))
}

/// Rotates a closed chain to start at its sharpest corner (a closed refit always keeps its start).
fn start_at_corner(segs: &mut [CubicBez], fit: &Fit) {
    let n = segs.len();
    let j = jogs(segs, true, fit);
    let mut best: Option<(f64, usize)> = None;
    for i in 0..n {
        let (Some(a), Some(b)) = (segs.get((i + n - 1) % n), segs.get(i)) else { continue };
        let t = turn(end_tangent(a), start_tangent(b));
        if t > fit.corner_angle_deg && !soft(&j, i, true) && best.is_none_or(|(bt, _)| t > bt) {
            best = Some((t, i));
        }
    }
    if let Some((_, i)) = best {
        segs.rotate_left(i);
    }
}

/// One subpath refitted ([`fit_run`]); a closed one starts at its sharpest corner afterwards.
pub fn fit_subpath(sp: &SubPath, fit: &Fit) -> SubPath {
    let mut segs = pieces(sp);
    if segs.is_empty() {
        return sp.clone();
    }
    if sp.closed {
        start_at_corner(&mut segs, fit);
    }
    let out = fit_run(&segs, fit);
    if out == segs {
        return sp.clone();
    }
    from_pieces(&out, sp.closed).unwrap_or_else(|| sp.clone())
}

// ---------------------------------------------------------------------------------------------
// Shared edges

type Key = [u64; 8];

fn key_of(c: &CubicBez) -> Key {
    let b = |p: Point| [p.x.to_bits(), p.y.to_bits()];
    let f = [b(c.p0), b(c.p1), b(c.p2), b(c.p3)];
    let r = [b(c.p3), b(c.p2), b(c.p1), b(c.p0)];
    let flat = |q: [[u64; 2]; 4]| [q[0][0], q[0][1], q[1][0], q[1][1], q[2][0], q[2][1], q[3][0], q[3][1]];
    flat(f).min(flat(r))
}

fn pt_key(p: Point) -> [u64; 2] {
    [p.x.to_bits(), p.y.to_bits()]
}

fn reverse(segs: &[CubicBez]) -> Vec<CubicBez> {
    segs.iter().rev().map(|c| CubicBez::new(c.p3, c.p2, c.p1, c.p0)).collect()
}

/// Refits every subpath ([`fit_run`]) while keeping what two of them share identical: shared
/// stretches (the same pieces, in either direction) are refitted once and given to both, and
/// every point where another subpath touches stays an anchor. Corners stay corners.
pub fn refit_shared(subs: &[SubPath], fit: &Fit) -> Vec<SubPath> {
    let all: Vec<Vec<CubicBez>> = subs.iter().map(pieces).collect();
    // Which subpaths each piece belongs to, and which touch each anchor point.
    let mut owners: HashMap<Key, Vec<u32>> = HashMap::new();
    let mut touch: HashMap<[u64; 2], Vec<u32>> = HashMap::new();
    for (si, segs) in all.iter().enumerate() {
        let si = si as u32;
        for c in segs {
            let o = owners.entry(key_of(c)).or_default();
            if o.last() != Some(&si) && !o.contains(&si) {
                o.push(si);
            }
            for p in [c.p0, c.p3] {
                let t = touch.entry(pt_key(p)).or_default();
                if !t.contains(&si) {
                    t.push(si);
                }
            }
        }
    }
    let owner_set = |c: &CubicBez| -> Vec<u32> {
        let mut v = owners.get(&key_of(c)).cloned().unwrap_or_default();
        v.sort_unstable();
        v
    };
    let mut cache: HashMap<u64, Vec<CubicBez>> = HashMap::new();
    let mut out = Vec::with_capacity(subs.len());
    for (si, (sp, segs)) in subs.iter().zip(&all).enumerate() {
        if segs.is_empty() {
            out.push(sp.clone());
            continue;
        }
        let n = segs.len();
        let sets: Vec<Vec<u32>> = segs.iter().map(owner_set).collect();
        let jog = jogs(segs, sp.closed, fit);
        // Anchor i starts piece i. It breaks the chain where the owners change, where another
        // subpath touches it, or at a corner.
        let breaks: Vec<bool> = (0..n)
            .map(|i| {
                if !sp.closed && i == 0 {
                    return true;
                }
                let prev = if i == 0 { n - 1 } else { i - 1 };
                let (Some(a), Some(b)) = (segs.get(prev), segs.get(i)) else { return true };
                if sets.get(prev) != sets.get(i) || (turn(end_tangent(a), start_tangent(b)) > fit.corner_angle_deg && !soft(&jog, i, sp.closed)) {
                    return true;
                }
                let mine = sets.get(i).cloned().unwrap_or_default();
                touch.get(&pt_key(b.p0)).is_some_and(|t| t.iter().any(|o| !mine.contains(o) && *o != si as u32))
            })
            .collect();
        let starts: Vec<usize> = (0..n).filter(|&i| breaks.get(i).copied().unwrap_or(false)).collect();
        let mut result: Vec<CubicBez> = Vec::with_capacity(n);
        let runs: Vec<Vec<CubicBez>> = if starts.is_empty() {
            // A closed loop with no break: start at its lowest point (the same for both owners).
            let lo = segs
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| a.p0.x.total_cmp(&b.p0.x).then(a.p0.y.total_cmp(&b.p0.y)))
                .map_or(0, |(i, _)| i);
            let mut v = segs.clone();
            v.rotate_left(lo);
            vec![v]
        } else {
            let mut runs = Vec::with_capacity(starts.len());
            for (k, &s) in starts.iter().enumerate() {
                let e = match starts.get(k + 1) {
                    Some(&e) => e,
                    None if sp.closed => starts.first().copied().unwrap_or(0) + n,
                    None => n,
                };
                runs.push((s..e).filter_map(|j| segs.get(j % n).copied()).collect::<Vec<_>>());
            }
            runs
        };
        for run in runs {
            // The canonical direction: the one whose first piece's key is smaller.
            let rev = reverse(&run);
            let fwd_keys: Vec<Key> = run.iter().map(key_of).collect();
            let rev_keys: Vec<Key> = fwd_keys.iter().rev().copied().collect();
            let forward = {
                let a = (run.first().map(|c| pt_key(c.p0)), fwd_keys.first());
                let b = (rev.first().map(|c| pt_key(c.p0)), rev_keys.first());
                a <= b
            };
            let canon = if forward { &run } else { &rev };
            let mut h = DefaultHasher::new();
            for c in canon {
                for p in [c.p0, c.p1, c.p2, c.p3] {
                    pt_key(p).hash(&mut h);
                }
            }
            canon.len().hash(&mut h);
            let fitted = cache.entry(h.finish()).or_insert_with(|| fit_run(canon, fit)).clone();
            if forward {
                result.extend(fitted);
            } else {
                result.extend(reverse(&fitted));
            }
        }
        out.push(from_pieces(&result, sp.closed).unwrap_or_else(|| sp.clone()));
    }
    out
}
