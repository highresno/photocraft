//! fork(vector-effects): the path effects (Trim Path, Roughen, Zig Zag, Pucker & Bloat, Twist), Repeat and
//! Blend's in-betweens, with the curve helpers they share (part of `hr_vector_fx_more`).

use super::{ACC, MAX_POINTS, Pucker, Repeat, Roughen, Trim, Twist, Wave};
use vectorcraft_geom::kurbo::{self, CubicBez, ParamCurve, ParamCurveArclen, ParamCurveDeriv};
use vectorcraft_geom::{Anchor, AnchorKind, PathData, Point, SubPath};

// ---- Curves ----

/// Segment `i` of `sp` as a cubic; a straight one gets handles at a third and two thirds, so a
/// change of its middle bends it.
pub(super) fn seg(sp: &SubPath, i: usize) -> Option<CubicBez> {
    let n = sp.anchors.len();
    if n == 0 {
        return None;
    }
    let a = sp.anchors.get(i % n)?;
    let b = sp.anchors.get((i + 1) % n)?;
    let mut c = CubicBez::new(a.p, a.h_out, b.h_in, b.p);
    if c.p1 == c.p0 && c.p2 == c.p3 {
        c.p1 = c.p0.lerp(c.p3, 1.0 / 3.0);
        c.p2 = c.p0.lerp(c.p3, 2.0 / 3.0);
    }
    Some(c)
}

pub(super) fn cubics(sp: &SubPath) -> Vec<CubicBez> {
    (0..sp.segment_count()).filter_map(|i| seg(sp, i)).collect()
}

/// A subpath from a chain of cubics.
pub(super) fn from_cubics(cs: &[CubicBez], closed: bool) -> SubPath {
    if cs.is_empty() {
        return SubPath::default();
    }
    let n = cs.len();
    let mut anchors: Vec<Anchor> = Vec::with_capacity(n + 1);
    for (k, c) in cs.iter().enumerate() {
        let h_in = if k > 0 {
            cs.get(k - 1).map_or(c.p0, |p| p.p2)
        } else if closed {
            cs.last().map_or(c.p0, |p| p.p2)
        } else {
            c.p0
        };
        anchors.push(Anchor { p: c.p0, h_in, h_out: c.p1, kind: AnchorKind::Corner });
    }
    if !closed && let Some(last) = cs.last() {
        anchors.push(Anchor { p: last.p3, h_in: last.p2, h_out: last.p3, kind: AnchorKind::Corner });
    }
    SubPath::new(anchors, closed)
}

pub(super) fn len(c: &CubicBez) -> f64 {
    let l = c.arclen(ACC);
    if l.is_finite() { l } else { 0.0 }
}

/// The parameter at length `s` along `c` (of length `l`).
pub(super) fn t_at(c: &CubicBez, s: f64, l: f64) -> f64 {
    if l <= 1e-9 {
        return 0.0;
    }
    let t = c.inv_arclen(s.clamp(0.0, l), ACC);
    if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 }
}

/// `sp`'s cubics, each split so no piece is longer than `max_len` (within the point budget).
pub(super) fn densified(sp: &SubPath, max_len: f64) -> Vec<CubicBez> {
    let cs = cubics(sp);
    let lens: Vec<f64> = cs.iter().map(len).collect();
    let total: f64 = lens.iter().sum();
    let max_len = max_len.max(total / MAX_POINTS as f64).max(0.25);
    let mut out = Vec::new();
    for (c, l) in cs.iter().zip(lens) {
        let k = ((l / max_len).ceil() as usize).clamp(1, 256);
        for j in 0..k {
            out.push(c.subsegment((j as f64 / k as f64)..((j + 1) as f64 / k as f64)));
        }
    }
    out
}

pub(super) fn map_cubic(c: &CubicBez, f: &dyn Fn(Point) -> Point) -> CubicBez {
    CubicBez::new(f(c.p0), f(c.p1), f(c.p2), f(c.p3))
}

/// Smooth anchors through `pts` (Catmull-Rom).
pub(super) fn smooth_through(pts: &[Point], closed: bool) -> SubPath {
    let n = pts.len();
    let get = |i: isize| -> Point {
        let i = if closed { i.rem_euclid(n as isize) } else { i.clamp(0, n as isize - 1) };
        pts.get(i as usize).copied().unwrap_or_default()
    };
    let anchors = (0..n as isize)
        .map(|i| {
            let p = get(i);
            let d = (get(i + 1) - get(i - 1)) / 6.0;
            let ends = !closed && (i == 0 || i == n as isize - 1);
            let (h_in, h_out) = if ends { if i == 0 { (p, p + (get(1) - p) / 3.0) } else { (p - (p - get(i - 1)) / 3.0, p) } } else { (p - d, p + d) };
            Anchor { p, h_in, h_out, kind: if ends { AnchorKind::Corner } else { AnchorKind::Smooth } }
        })
        .collect();
    SubPath::new(anchors, closed)
}

pub(super) fn bounds(g: &PathData) -> Option<[f64; 4]> {
    let r = g.bounds()?;
    let b = [r.x0, r.y0, r.x1, r.y1];
    b.iter().all(|v| v.is_finite()).then_some(b)
}

pub(super) fn rand2(seed: u32, a: usize, b: usize) -> (f64, f64) {
    let mut x =
        u64::from(seed).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (a as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9) ^ (b as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
    let mut next = || {
        x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = x;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    };
    (next(), next())
}

// ---- Trim Path ----

/// The part of `cs` (lengths `lens`) from length `a` to `b`.
pub(super) fn part(cs: &[CubicBez], lens: &[f64], a: f64, b: f64) -> Vec<CubicBez> {
    let mut out = Vec::new();
    let mut at = 0.0;
    for (c, l) in cs.iter().zip(lens) {
        let (s0, s1) = (at, at + l);
        at = s1;
        if s1 <= a || s0 >= b || *l <= 1e-9 {
            continue;
        }
        let t0 = if a > s0 { t_at(c, a - s0, *l) } else { 0.0 };
        let t1 = if b < s1 { t_at(c, b - s0, *l) } else { 1.0 };
        if t1 > t0 {
            out.push(c.subsegment(t0..t1));
        }
    }
    out
}

pub(super) fn trim(g: &PathData, t: &Trim) -> PathData {
    let (mut a, mut b) = (t.start.min(t.end) / 100.0, t.start.max(t.end) / 100.0);
    if b - a <= 1e-9 {
        return PathData::default();
    }
    let shift = (t.offset / 100.0).rem_euclid(1.0);
    a += shift;
    b += shift;
    let full = b - a >= 1.0 - 1e-9;
    let subs: Vec<(Vec<CubicBez>, Vec<f64>, bool)> = g
        .subpaths
        .iter()
        .map(|sp| {
            let cs = cubics(sp);
            let lens: Vec<f64> = cs.iter().map(len).collect();
            (cs, lens, sp.closed)
        })
        .collect();
    let mut out: Vec<SubPath> = Vec::new();
    // The visible lengths of a run `total` long: [a, b] of it, wrapped round past its end.
    let spans = |total: f64| -> Vec<(f64, f64)> {
        let (x, y) = (a * total, b * total);
        if y <= total { vec![(x, y)] } else { vec![(x.min(total), total), (0.0, (y - total).min(total))] }
    };
    if t.individually || g.subpaths.len() == 1 {
        for (i, (cs, lens, closed)) in subs.iter().enumerate() {
            if full {
                if let Some(sp) = g.subpaths.get(i) {
                    out.push(sp.clone());
                }
                continue;
            }
            let total: f64 = lens.iter().sum();
            let sp_spans = spans(total);
            let mut pieces: Vec<Vec<CubicBez>> = sp_spans.iter().map(|(x, y)| part(cs, lens, *x, *y)).filter(|p| !p.is_empty()).collect();
            // A closed path's piece that runs over its start is one piece.
            if *closed && pieces.len() == 2 {
                let first = pieces.remove(0);
                if let Some(second) = pieces.first_mut() {
                    second.extend(first);
                }
            }
            out.extend(pieces.iter().map(|p| from_cubics(p, false)));
        }
        return PathData::new(out);
    }
    if full {
        return g.clone();
    }
    let total: f64 = subs.iter().map(|(_, l, _)| l.iter().sum::<f64>()).sum();
    trim_run(g, t, 0.0, total)
}

/// The length of every subpath of `g` together.
pub fn path_length(g: &PathData) -> f64 {
    g.subpaths.iter().flat_map(|sp| cubics(sp).iter().map(len).collect::<Vec<_>>()).sum()
}

/// fork(vector-effects): Trim Path over one long run made of several shapes (UPSTREAM.md › Vector Effects test
/// notes): `g` is the part of the run that starts `before` px in, of a run `total` px long; the
/// result is what of `g` the start, end and offset leave visible.
pub fn trim_run(g: &PathData, t: &Trim, before: f64, total: f64) -> PathData {
    let (mut a, mut b) = (t.start.min(t.end) / 100.0, t.start.max(t.end) / 100.0);
    if b - a <= 1e-9 || total <= 1e-9 || !total.is_finite() || !before.is_finite() {
        return PathData::default();
    }
    if b - a >= 1.0 - 1e-9 {
        return g.clone();
    }
    let shift = (t.offset / 100.0).rem_euclid(1.0);
    a += shift;
    b += shift;
    let spans = |total: f64| -> Vec<(f64, f64)> {
        let (x, y) = (a * total, b * total);
        if y <= total { vec![(x, y)] } else { vec![(x.min(total), total), (0.0, (y - total).min(total))] }
    };
    let subs: Vec<(Vec<CubicBez>, Vec<f64>)> = g
        .subpaths
        .iter()
        .map(|sp| {
            let cs = cubics(sp);
            let lens: Vec<f64> = cs.iter().map(len).collect();
            (cs, lens)
        })
        .collect();
    let mut out: Vec<SubPath> = Vec::new();
    let mut start = before;
    for (cs, lens) in &subs {
        let own: f64 = lens.iter().sum();
        for (x, y) in spans(total) {
            let (lo, hi) = ((x - start).max(0.0), (y - start).min(own));
            if hi > lo {
                let p = part(cs, lens, lo, hi);
                if !p.is_empty() {
                    out.push(from_cubics(&p, false));
                }
            }
        }
        start += own;
    }
    PathData::new(out)
}

// ---- Roughen and Zig Zag ----

/// Points along `sp` every `step` px (its anchors among them), and whether each is an anchor.
pub(super) fn samples(sp: &SubPath, per: impl Fn(&CubicBez, f64) -> usize) -> Vec<(Point, kurbo::Vec2)> {
    let cs = cubics(sp);
    let mut out = Vec::new();
    for c in &cs {
        let l = len(c);
        let k = per(c, l).max(1);
        for j in 0..k {
            let t = t_at(c, l * j as f64 / k as f64, l);
            out.push((c.eval(t), dir(c, t)));
        }
        if out.len() > MAX_POINTS {
            break;
        }
    }
    if !sp.closed
        && let Some(c) = cs.last()
    {
        out.push((c.p3, dir(c, 1.0)));
    }
    out
}

/// The unit direction of `c` at `t`.
pub(super) fn dir(c: &CubicBez, t: f64) -> kurbo::Vec2 {
    let d = c.deriv().eval(t).to_vec2();
    let d = if d.hypot() > 1e-9 { d } else { c.p3 - c.p0 };
    let h = d.hypot();
    if h > 1e-9 { d / h } else { kurbo::Vec2::new(1.0, 0.0) }
}

pub(super) fn rebuilt(pts: Vec<Point>, closed: bool, smooth: bool) -> SubPath {
    if smooth { smooth_through(&pts, closed) } else { SubPath::polyline(&pts, closed) }
}

pub(super) fn roughen(g: &PathData, r: &Roughen) -> PathData {
    let step = 100.0 / r.detail;
    let subs = g
        .subpaths
        .iter()
        .enumerate()
        .map(|(si, sp)| {
            // fork(vector-effects): each point's wiggle is keyed by its segment and its place in
            // it, so reshaping one segment leaves the rest of the outline as it was.
            let cs = cubics(sp);
            let mut pts: Vec<Point> = Vec::new();
            for (ci, c) in cs.iter().enumerate() {
                let l = len(c);
                let k = ((l / step).ceil() as usize).max(1);
                for j in 0..k {
                    let p = c.eval(t_at(c, l * j as f64 / k as f64, l));
                    let (dx, dy) = rand2(r.seed, si.wrapping_mul(0x1_0000).wrapping_add(ci), j);
                    pts.push(Point::new(p.x + dx * r.size, p.y + dy * r.size));
                }
                if pts.len() > MAX_POINTS {
                    break;
                }
            }
            if !sp.closed
                && let Some(c) = cs.last()
            {
                let (dx, dy) = rand2(r.seed, si.wrapping_mul(0x1_0000).wrapping_add(cs.len()), 0);
                pts.push(Point::new(c.p3.x + dx * r.size, c.p3.y + dy * r.size));
            }
            rebuilt(pts, sp.closed, r.smooth)
        })
        .collect();
    PathData::new(subs)
}

pub(super) fn wave(g: &PathData, w: &Wave) -> PathData {
    let per = w.ridges as usize + 1;
    let subs = g
        .subpaths
        .iter()
        .map(|sp| {
            let pts: Vec<Point> = samples(sp, |_, _| per)
                .into_iter()
                .enumerate()
                .map(|(i, (p, d))| {
                    let n = kurbo::Vec2::new(-d.y, d.x);
                    let s = if i % 2 == 0 { w.size } else { -w.size };
                    p + n * s
                })
                .collect();
            rebuilt(pts, sp.closed, w.smooth)
        })
        .collect();
    PathData::new(subs)
}

// ---- Pucker & Bloat, Twist ----

pub(super) fn pucker(g: &PathData, p: &Pucker) -> PathData {
    let Some(b) = bounds(g) else { return g.clone() };
    let c = Point::new((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let a = p.amount / 100.0;
    let (fa, fh) = (1.0 - a / 2.0, 1.0 + a / 2.0);
    let scale = |q: Point, f: f64| c + (q - c) * f;
    let subs = g
        .subpaths
        .iter()
        .map(|sp| {
            let cs: Vec<CubicBez> = cubics(sp).iter().map(|k| CubicBez::new(scale(k.p0, fa), scale(k.p1, fh), scale(k.p2, fh), scale(k.p3, fa))).collect();
            from_cubics(&cs, sp.closed)
        })
        .collect();
    PathData::new(subs)
}

pub(super) fn twist(g: &PathData, t: &Twist) -> PathData {
    let Some(b) = bounds(g) else { return g.clone() };
    let mid = Point::new((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let c = t.center.filter(|p| p.iter().all(|v| v.is_finite())).map_or(mid, |p| Point::new(p[0], p[1]));
    // The reach grows with how far the centre sits from the middle, so the whole shape still turns.
    let r = ((b[2] - b[0]).hypot(b[3] - b[1]) / 2.0 + (c - mid).hypot()).max(1e-6);
    let angle = t.angle.to_radians();
    let f = move |q: Point| {
        let d = q - c;
        let th = angle * (1.0 - d.hypot() / r).max(0.0);
        let (s, co) = th.sin_cos();
        c + kurbo::Vec2::new(d.x * co - d.y * s, d.x * s + d.y * co)
    };
    let subs = g
        .subpaths
        .iter()
        .map(|sp| from_cubics(&densified(sp, r / t.resolution.clamp(2.0, 200.0)).iter().map(|k| map_cubic(k, &f)).collect::<Vec<_>>(), sp.closed))
        .collect();
    PathData::new(subs)
}

// ---- Repeat ----

pub(super) fn map_pd(g: &PathData, f: &dyn Fn(Point) -> Point) -> PathData {
    PathData::new(
        g.subpaths
            .iter()
            .map(|sp| SubPath::new(sp.anchors.iter().map(|a| Anchor { p: f(a.p), h_in: f(a.h_in), h_out: f(a.h_out), kind: a.kind }).collect(), sp.closed))
            .collect(),
    )
}

pub(super) fn repeat(r: &Repeat, geoms: Vec<PathData>) -> Vec<PathData> {
    let mut out = geoms.clone();
    if r.mode == "grid" {
        for j in 0..r.rows {
            for i in 0..r.cols {
                if i == 0 && j == 0 {
                    continue;
                }
                let d = kurbo::Vec2::new(f64::from(i) * r.spacing[0], f64::from(j) * r.spacing[1]);
                out.extend(geoms.iter().map(|g| map_pd(g, &|q| q + d)));
            }
        }
        return out;
    }
    let ring = Point::new(r.center[0], r.center[1] + r.radius);
    let top = Point::new(r.center[0], r.center[1]);
    for k in 1..r.count {
        let th = std::f64::consts::TAU * f64::from(k) / f64::from(r.count);
        let (s, c) = th.sin_cos();
        let turn = move |q: Point| {
            let d = q - ring;
            ring + kurbo::Vec2::new(d.x * c - d.y * s, d.x * s + d.y * c)
        };
        if r.rotate {
            out.extend(geoms.iter().map(|g| map_pd(g, &turn)));
        } else {
            let d = turn(top) - top;
            out.extend(geoms.iter().map(|g| map_pd(g, &|q| q + d)));
        }
    }
    out
}

/// Where along a run of cubics (lengths `lens`) the point `s` (0..1 of its length) is, and the
/// direction there.
pub(super) fn along(cs: &[CubicBez], lens: &[f64], s: f64) -> Option<(Point, kurbo::Vec2)> {
    let total: f64 = lens.iter().sum();
    let mut at = (s * total).clamp(0.0, total);
    let last = cs.len().checked_sub(1)?;
    for (i, (c, l)) in cs.iter().zip(lens).enumerate() {
        if at <= *l || i == last {
            let t = t_at(c, at, *l);
            return Some((c.eval(t), dir(c, t)));
        }
        at -= l;
    }
    None
}

/// Copies of `geoms` spread along `guide`, each centred on it, turned with it when `rotate`.
pub(super) fn repeat_path(r: &Repeat, geoms: &[PathData], guide: &PathData) -> Vec<PathData> {
    let Some(sp) = guide.subpaths.iter().find(|sp| sp.segment_count() > 0) else { return geoms.to_vec() };
    let cs = cubics(sp);
    let lens: Vec<f64> = cs.iter().map(len).collect();
    if lens.iter().sum::<f64>() <= 1e-6 {
        return geoms.to_vec();
    }
    let all = PathData::new(geoms.iter().flat_map(|g| g.subpaths.iter().cloned()).collect());
    let Some(b) = bounds(&all) else { return geoms.to_vec() };
    let c = Point::new((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let n = r.count.max(1);
    let mut out = Vec::new();
    for k in 0..n {
        let s = if sp.closed {
            f64::from(k) / f64::from(n)
        } else if n == 1 {
            0.5
        } else {
            f64::from(k) / f64::from(n - 1)
        };
        let Some((p, d)) = along(&cs, &lens, s) else { continue };
        let (sn, co) = if r.rotate { (d.y, d.x) } else { (0.0, 1.0) };
        let place = move |q: Point| {
            let v = q - c;
            p + kurbo::Vec2::new(v.x * co - v.y * sn, v.x * sn + v.y * co)
        };
        out.extend(geoms.iter().map(|g| map_pd(g, &place)));
    }
    out
}

// ---- Blend ----

/// fork(vector-effects): Blend `steps` (from [`blend_paths`], each with its `t`) bent onto `spine`: the line from
/// the middle of `a` to the middle of `b` takes the spine's shape, its ends pinned to those middles,
/// and each step moves with it.
pub fn blend_on_spine(steps: Vec<(PathData, f64)>, a: &PathData, b: &PathData, spine: &PathData) -> Vec<(PathData, f64)> {
    let (Some(ba), Some(bb)) = (bounds(a), bounds(b)) else { return steps };
    let Some(sp) = spine.subpaths.iter().find(|sp| sp.segment_count() > 0) else { return steps };
    let cs = cubics(sp);
    let lens: Vec<f64> = cs.iter().map(len).collect();
    if lens.iter().sum::<f64>() <= 1e-6 {
        return steps;
    }
    let mid = |r: [f64; 4]| Point::new((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0);
    let (ca, cb) = (mid(ba), mid(bb));
    let (Some((s0, _)), Some((s1, _))) = (along(&cs, &lens, 0.0), along(&cs, &lens, 1.0)) else { return steps };
    steps
        .into_iter()
        .map(|(pd, t)| {
            let Some((st, _)) = along(&cs, &lens, t) else { return (pd, t) };
            // The spine at t, its ends moved onto the two shapes' middles.
            let on = st + (ca - s0) * (1.0 - t) + (cb - s1) * t;
            let shift = on - ca.lerp(cb, t);
            (map_pd(&pd, &move |q| q + shift), t)
        })
        .collect()
}

/// `n` points evenly along `sp` (a closed one without repeating its start).
pub(super) fn resample(sp: &SubPath, n: usize) -> Vec<Point> {
    let cs = cubics(sp);
    let lens: Vec<f64> = cs.iter().map(len).collect();
    let Some(first) = sp.anchors.first() else { return Vec::new() };
    if cs.is_empty() || lens.iter().sum::<f64>() <= 1e-9 {
        return vec![first.p; n];
    }
    let div = if sp.closed { n } else { n.saturating_sub(1).max(1) };
    (0..n).filter_map(|k| along(&cs, &lens, k as f64 / div as f64).map(|(p, _)| p)).collect()
}

pub(super) fn signed_area(pts: &[Point]) -> f64 {
    let n = pts.len();
    let next = pts.iter().cycle().skip(1);
    pts.iter().zip(next).take(n).map(|(a, b)| a.x * b.y - b.x * a.y).sum::<f64>() / 2.0
}

/// `b` turned round and started where it best follows `a` point by point.
pub(super) fn matched(a: &[Point], mut b: Vec<Point>, closed: bool) -> Vec<Point> {
    let n = a.len().min(b.len());
    if n < 2 {
        return b;
    }
    let pt = |v: &[Point], i: usize| v.get(i % n).copied().unwrap_or_default();
    if !closed {
        let straight = pt(a, 0).distance(pt(&b, 0)) + pt(a, n - 1).distance(pt(&b, n - 1));
        let back = pt(a, 0).distance(pt(&b, n - 1)) + pt(a, n - 1).distance(pt(&b, 0));
        if back < straight {
            b.reverse();
        }
        return b;
    }
    if (signed_area(a) > 0.0) != (signed_area(&b) > 0.0) {
        b.reverse();
    }
    let cost = |b: &[Point], s: usize| -> f64 { (0..n).map(|j| (pt(a, j) - pt(b, j + s)).hypot2()).sum() };
    let step = (n / 64).max(1);
    let mut best = (0, f64::MAX);
    for s in (0..n).step_by(step) {
        let c = cost(&b, s);
        if c < best.1 {
            best = (s, c);
        }
    }
    let lo = best.0 + n - step;
    for s in lo..lo + 2 * step {
        let c = cost(&b, s % n);
        if c < best.1 {
            best = (s % n, c);
        }
    }
    let shift = best.0 % b.len().max(1);
    b.rotate_left(shift);
    b
}

/// The `steps` shapes between `a` and `b`, each with how far along it is (0..1, ends left out).
pub fn blend_paths(a: &PathData, b: &PathData, steps: u32) -> Vec<(PathData, f64)> {
    let m = a.subpaths.len().max(b.subpaths.len()).min(64);
    let (Some(ba), Some(bb)) = (bounds(a), bounds(b)) else { return Vec::new() };
    if m == 0 {
        return Vec::new();
    }
    let mid = |r: [f64; 4]| Point::new((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0);
    let budget = (MAX_POINTS / m / (steps as usize).max(1)).clamp(8, 400);
    let pairs: Vec<(Vec<Point>, Vec<Point>, bool)> = (0..m)
        .map(|i| {
            let (sa, sb) = (a.subpaths.get(i), b.subpaths.get(i));
            let la: f64 = sa.map_or(0.0, |sp| cubics(sp).iter().map(len).sum());
            let lb: f64 = sb.map_or(0.0, |sp| cubics(sp).iter().map(len).sum());
            let n = ((la.max(lb) / 2.0) as usize).clamp(8, budget);
            let closed = sa.is_none_or(|sp| sp.closed) && sb.is_none_or(|sp| sp.closed);
            let pa = sa.map_or_else(|| vec![mid(bb); n], |sp| resample(sp, n));
            let pb = sb.map_or_else(|| vec![mid(ba); n], |sp| resample(sp, n));
            let pb = matched(&pa, pb, closed);
            (pa, pb, closed)
        })
        .collect();
    (1..=steps)
        .map(|k| {
            let t = f64::from(k) / f64::from(steps + 1);
            let subs =
                pairs.iter().map(|(pa, pb, closed)| SubPath::polyline(&pa.iter().zip(pb).map(|(p, q)| p.lerp(*q, t)).collect::<Vec<_>>(), *closed)).collect();
            (PathData::new(subs), t)
        })
        .collect()
}

#[cfg(test)]
mod hr_roughen_tests {
    use super::*;

    fn square(x1: f64) -> PathData {
        let pts = [Point::new(0.0, 0.0), Point::new(x1, 0.0), Point::new(x1, 100.0), Point::new(0.0, 100.0)];
        let anchors = pts.iter().map(|&p| Anchor { p, h_in: p, h_out: p, kind: AnchorKind::Corner }).collect();
        PathData::new(vec![SubPath::new(anchors, true)])
    }

    /// fork(vector-effects): moving one corner keeps the wiggle on the sides it doesn't touch.
    #[test]
    fn reshaping_one_side_keeps_the_others_roughened_the_same() {
        let r = Roughen::default();
        let (a, b) = (roughen(&square(100.0), &r), roughen(&square(100.0), &r));
        assert_eq!(a, b, "same input, same result");
        // The left side (from (0,100) back to (0,0)) is the same in both squares.
        let left = |g: &PathData| -> Vec<(i64, i64)> {
            g.subpaths[0].anchors.iter().map(|a| a.p).filter(|p| p.x < 30.0 && p.y > 20.0 && p.y < 80.0).map(|p| ((p.x * 1e6) as i64, (p.y * 1e6) as i64)).collect()
        };
        let wide = roughen(&square(160.0), &r);
        assert!(!left(&a).is_empty());
        assert_eq!(left(&a), left(&wide));
    }
}
