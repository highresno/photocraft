//! fork(vector-tools): width points stay where they were put when the path changes
//! (UPSTREAM.md › Width tool; Magnus's choice, unlike Illustrator, which stretches them).

use super::*;

/// A point this close (px) to a path is on it.
const ON: f64 = 0.5;
/// This close to an end (fraction of the length) is the end.
const END: f64 = 1e-6;

fn same(a: photocraft_geom::Point, b: photocraft_geom::Point) -> bool {
    (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6
}

/// Does `a` run along `b` all the way?
fn lies_on(a: &Track, b: &Track) -> bool {
    (0..=32).all(|i| a.place(f64::from(i) / 32.0).and_then(|p| b.nearest(p.point)).is_some_and(|n| n.distance < 0.1))
}

/// The profile of subpath `i` in `widths` (a single one is shared by all).
fn of(widths: &[WidthProfile], i: usize) -> Option<&WidthProfile> {
    if widths.len() == 1 { widths.first() } else { widths.get(i) }
}

/// The width profiles of a stroke whose path went from `old` to `new`: every width point keeps
/// its place on the canvas, or on its segment when that was reshaped. Cut and joined paths keep
/// the width of each part.
pub fn follow(old: &Path, new: &Path, widths: &[WidthProfile]) -> Vec<WidthProfile> {
    if widths.iter().all(WidthProfile::is_uniform) {
        return Vec::new();
    }
    if old.subpaths == new.subpaths {
        return widths.to_vec();
    }
    let tracks: Vec<Track> = old.subpaths.iter().map(Track::new).collect();
    let paired = old.subpaths.len() == new.subpaths.len();
    new.subpaths
        .iter()
        .enumerate()
        .map(|(j, n)| {
            let track = Track::new(n);
            if track.total() <= 0.0 {
                return WidthProfile::default();
            }
            if paired && let (Some(o), Some(t)) = (old.subpaths.get(j), tracks.get(j)) {
                let Some(p) = of(widths, j).filter(|p| !p.is_uniform()) else { return WidthProfile::default() };
                return if o == n {
                    p.clone()
                } else if reshaped(o, n, t, &track) {
                    by_segment(o, n, t, &track, p)
                } else {
                    by_place(&[(t, p)], &track)
                };
            }
            // Subpaths came or went (cut, joined, deleted): the ones this one is made of.
            let mut from: Vec<usize> = (0..tracks.len())
                .filter(|&i| tracks.get(i).is_some_and(|t| t.total() > 0.0 && (lies_on(t, &track) || lies_on(&track, t))))
                .collect();
            if from.is_empty() {
                let far = |i: &usize| -> f64 {
                    let near = |k: i32| track.place(f64::from(k) / 16.0).and_then(|p| tracks.get(*i)?.nearest(p.point)).map_or(f64::INFINITY, |n| n.distance);
                    (0..=16).map(near).sum()
                };
                from.extend((0..tracks.len()).min_by(|a, b| far(a).total_cmp(&far(b))));
            }
            let plain = WidthProfile::default();
            let parts: Vec<(&Track, &WidthProfile)> = from.iter().filter_map(|&i| Some((tracks.get(i)?, of(widths, i).unwrap_or(&plain)))).collect();
            by_place(&parts, &track)
        })
        .collect()
}

/// The widths for `piece`, made from `source` by an effect: a stretch of `source` keeps the
/// widths of its place; anything else (a copy, a reshaped path) has the same widths along it.
pub fn carry(source: &Path, piece: &Path, widths: &[WidthProfile]) -> Vec<WidthProfile> {
    if widths.is_empty() || source.subpaths == piece.subpaths {
        return widths.to_vec();
    }
    let tracks: Vec<Track> = source.subpaths.iter().map(Track::new).collect();
    let on = |s: &Subpath| {
        let t = Track::new(s);
        t.total() > 0.0 && tracks.iter().any(|o| lies_on(&t, o))
    };
    if !piece.subpaths.is_empty() && piece.subpaths.iter().all(on) {
        return follow(source, piece, widths);
    }
    if source.subpaths.len() == piece.subpaths.len() { widths.to_vec() } else { widths.first().cloned().into_iter().collect() }
}

/// Is `n` the subpath `o` with moved knots or handles, segment for segment?
fn reshaped(o: &Subpath, n: &Subpath, ot: &Track, nt: &Track) -> bool {
    let k = o.knots.len();
    if k != n.knots.len() || k < 2 || o.closed != n.closed {
        return false;
    }
    let moved: Vec<usize> = o.knots.iter().zip(&n.knots).enumerate().filter(|(_, (a, b))| !same(a.anchor, b.anchor)).map(|(i, _)| i).collect();
    if moved.is_empty() {
        return true;
    }
    // Turned round, or started elsewhere: the same knots in another order.
    if moved.len() > 1 && n.knots.iter().all(|b| o.knots.iter().any(|a| same(a.anchor, b.anchor))) {
        return false;
    }
    // An end moved along the line it is on: shorter or longer, not reshaped.
    let one_end = !o.closed && (moved == [0] || moved == [k - 1]);
    !(one_end && (lies_on(nt, ot) || lies_on(ot, nt)))
}

/// The length from the start to every knot (a closed subpath's start once more at the end).
fn knots_at(s: &Subpath) -> Vec<f64> {
    let mut at = vec![0.0];
    let mut sum = 0.0;
    for seg in s.segments() {
        let knot = |a: photocraft_geom::Point, c: photocraft_geom::Point| photocraft_doc::Knot { anchor: a, in_ctrl: c, out_ctrl: c, smooth: false };
        let [a, c1, c2, b] = seg;
        sum += Track::new(&Subpath { closed: false, knots: vec![knot(a, c1), knot(b, c2)], op: PathOp::Combine }).total();
        at.push(sum);
    }
    at
}

fn by_segment(o: &Subpath, n: &Subpath, ot: &Track, nt: &Track, p: &WidthProfile) -> WidthProfile {
    let (from, to) = (knots_at(o), knots_at(n));
    let (total_o, total_n) = (from.last().copied().unwrap_or(0.0), to.last().copied().unwrap_or(0.0));
    if total_o <= 0.0 || total_n <= 0.0 {
        return p.clone();
    }
    // When one side of a point was not reshaped it does not move at all.
    let keep = |t: f64| {
        let was = ot.place(t)?;
        nt.nearest(was.point).filter(|q| q.distance < 0.02 && dot(q.dir, was.dir) > 0.99)
    };
    let points = p
        .points
        .iter()
        .map(|q| {
            if q.t <= END || q.t >= 1.0 - END {
                return *q;
            }
            if !q.auto && let Some(k) = keep(q.t) {
                return WidthPoint { t: k.t, ..*q };
            }
            let s = q.t * total_o;
            let i = from.partition_point(|a| *a <= s).saturating_sub(1).min(from.len().saturating_sub(2));
            let g = |v: &[f64], i: usize| v.get(i).copied().unwrap_or(0.0);
            let (a, b) = (g(&from, i), g(&from, i + 1));
            let u = if b > a { (s - a) / (b - a) } else { 0.0 };
            let (c, d) = (g(&to, i), g(&to, i + 1));
            WidthPoint { t: ((c + u * (d - c)) / total_n).clamp(0.0, 1.0), ..*q }
        })
        .collect();
    WidthProfile::new(points)
}

/// The points of `parts` at their nearest place on `new`; a new end on an old line gets the width
/// the line had there.
fn by_place(parts: &[(&Track, &WidthProfile)], new: &Track) -> WidthProfile {
    if parts.iter().all(|(_, p)| p.is_uniform()) {
        return WidthProfile::default();
    }
    let turned = |q: &Place, was: P| dot(q.dir, was) < 0.0;
    let flip = |p: WidthPoint, yes: bool| if yes { WidthPoint { left: p.right, right: p.left, ..p } } else { p };
    let mut out: Vec<WidthPoint> = Vec::new();
    for (old, profile) in parts {
        // A plain part next to one with widths needs points that say so.
        let plain = [WidthPoint::new(0.0, 1.0, 1.0), WidthPoint::new(1.0, 1.0, 1.0)];
        let points = if profile.is_uniform() { &plain[..] } else { &profile.points[..] };
        for p in points {
            let Some(was) = old.place(p.t) else { continue };
            let Some(q) = new.nearest(was.point) else { continue };
            let back = turned(&q, was.dir);
            let end = !old.closed && (p.t <= END || p.t >= 1.0 - END);
            let at_new_end = !new.closed && (q.t <= END || q.t >= 1.0 - END);
            let mut t = q.t;
            if q.distance > ON {
                if end && !new.closed {
                    // The end moved: it is still the end, unless the line was cut here.
                    t = if (p.t < 0.5) != back { 0.0 } else { 1.0 };
                    if new.place(t).and_then(|e| old.nearest(e.point)).is_some_and(|e| e.distance <= ON) {
                        continue;
                    }
                } else if at_new_end {
                    continue; // on a part that is gone
                }
            } else if new.closed && end && !(END..1.0 - END).contains(&q.t) {
                // The two ends met: each stays on its own side of the seam.
                t = if (p.t < 0.5) != back { 0.0 } else { 1.0 };
            }
            out.push(flip(WidthPoint { t, auto: p.auto && new.closed, ..*p }, back));
        }
    }
    if !new.closed {
        for t in [0.0, 1.0] {
            if out.iter().any(|p| (p.t - t).abs() <= 1e-4) {
                continue;
            }
            let Some(end) = new.place(t) else { continue };
            let near = parts.iter().filter_map(|(o, p)| Some((o, p, o.nearest(end.point)?))).min_by(|a, b| a.2.distance.total_cmp(&b.2.distance));
            if let Some((old, profile, q)) = near
                && q.distance <= ON
            {
                let (before, after) = profile.curve(old.closed).around(q.t);
                // Which way the line goes on from here decides the side of a step.
                let back = turned(&q, end.dir);
                let (l, r) = if (t < 0.5) != back { after } else { before };
                out.push(flip(WidthPoint::new(t, l, r), back));
            }
        }
    }
    let p = WidthProfile::new(out);
    if new.closed { p.closed() } else { p }
}
