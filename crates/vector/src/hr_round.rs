//! fork(vector-tools): rounding chosen corner anchors of any path, as Vector's Live Corners do (UPSTREAM.md ›
//! Live corners on paths).
//!
//! A corner is an anchor with a segment on each side whose tangents meet at an angle (not a smooth
//! point, not an open end). Rounding one with radius `r` trims both neighbouring segments where a
//! circle of that radius touches them and puts a circular arc (one cubic) between the two cuts. A
//! radius larger than the segments allow is capped per corner: a segment shared with another
//! rounded corner gives each half of its length.

use photocraft_doc::{Knot, Path, Subpath};
use photocraft_geom::Point;

/// Below this interior angle difference from straight (radians) an anchor is smooth, not a corner.
const STRAIGHT: f64 = 0.01;
/// Samples for a curved segment's arc length.
const SAMPLES: usize = 48;
/// Coordinates beyond this are refused (as the path edit commands do).
const MAX: f64 = 1_000_000.0;

type V = [f64; 2];

fn v(p: Point) -> V {
    [p.x, p.y]
}
fn pt(a: V) -> Point {
    Point::new(a[0], a[1])
}
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1]]
}
fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1]]
}
fn mul(a: V, s: f64) -> V {
    [a[0] * s, a[1] * s]
}
fn len(a: V) -> f64 {
    a[0].hypot(a[1])
}
fn lerp(a: V, b: V, t: f64) -> V {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}
fn unit(a: V) -> Option<V> {
    let l = len(a);
    (l > 1e-9 && l.is_finite()).then(|| [a[0] / l, a[1] / l])
}

/// A corner's shape: where it is, the unit direction into it (halfway between its two edges), half
/// its interior angle, and the largest radius it can take.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corner {
    pub vertex: [f64; 2],
    pub bisector: [f64; 2],
    pub half_angle: f64,
    pub max_radius: f64,
}

impl Corner {
    /// The radius this corner is drawn with when `r` is asked for.
    pub fn radius(&self, r: f64) -> f64 {
        if r.is_finite() { r.clamp(0.0, self.max_radius) } else { 0.0 }
    }
    /// The centre of its arc for radius `r` (capped).
    pub fn centre(&self, r: f64) -> [f64; 2] {
        let d = self.radius(r) / self.half_angle.sin().max(1e-9);
        add(self.vertex, mul(self.bisector, d))
    }
    /// How far the arc's centre moves per unit of radius.
    pub fn centre_step(&self) -> f64 {
        1.0 / self.half_angle.sin().max(1e-9)
    }
}

fn seg_of(sp: &Subpath, i: usize) -> Option<[V; 4]> {
    let n = sp.knots.len();
    let a = sp.knots.get(i)?;
    let b = sp.knots.get((i + 1) % n.max(1))?;
    Some([v(a.anchor), v(a.out_ctrl), v(b.in_ctrl), v(b.anchor)])
}

/// The segment arriving at knot `k` (its index) and the one leaving it.
fn neighbours(sp: &Subpath, k: usize) -> Option<(usize, usize)> {
    let n = sp.knots.len();
    if n < 2 || k >= n {
        return None;
    }
    if !sp.closed && (k == 0 || k == n - 1) {
        return None;
    }
    if sp.closed && n < 3 {
        // Two anchors closed: both segments join the same pair; still fine geometrically.
    }
    Some(((k + n - 1) % n, k))
}

fn is_line(s: &[V; 4]) -> bool {
    let d = sub(s[3], s[0]);
    let l = len(d);
    if l < 1e-9 {
        return true;
    }
    let off = |c: V| {
        let w = sub(c, s[0]);
        let cross = (w[0] * d[1] - w[1] * d[0]).abs() / l;
        let along = (w[0] * d[0] + w[1] * d[1]) / (l * l);
        cross < 1e-6 && (-1e-6..=1.0 + 1e-6).contains(&along)
    };
    off(s[1]) && off(s[2])
}

fn eval(s: &[V; 4], t: f64) -> V {
    let a = lerp(s[0], s[1], t);
    let b = lerp(s[1], s[2], t);
    let c = lerp(s[2], s[3], t);
    lerp(lerp(a, b, t), lerp(b, c, t), t)
}

/// Cumulative arc length table of a segment.
fn table(s: &[V; 4]) -> Vec<f64> {
    let mut out = Vec::with_capacity(SAMPLES + 1);
    let mut acc = 0.0;
    let mut prev = s[0];
    out.push(0.0);
    for i in 1..=SAMPLES {
        let p = eval(s, i as f64 / SAMPLES as f64);
        acc += len(sub(p, prev));
        prev = p;
        out.push(acc);
    }
    out
}

fn seg_len(s: &[V; 4]) -> f64 {
    if is_line(s) { len(sub(s[3], s[0])) } else { table(s).last().copied().unwrap_or(0.0) }
}

/// The parameter at arc length `d` from the start.
fn t_at(tab: &[f64], d: f64) -> f64 {
    let total = tab.last().copied().unwrap_or(0.0);
    if total <= 1e-12 {
        return 0.0;
    }
    let d = d.clamp(0.0, total);
    for i in 1..tab.len() {
        let (a, b) = (tab.get(i - 1).copied().unwrap_or(0.0), tab.get(i).copied().unwrap_or(total));
        if d <= b {
            let f = if b - a > 1e-12 { (d - a) / (b - a) } else { 0.0 };
            return ((i - 1) as f64 + f) / SAMPLES as f64;
        }
    }
    1.0
}

/// The part of `s` between parameters `t0 <= t1`.
fn sub_curve(s: &[V; 4], t0: f64, t1: f64) -> [V; 4] {
    // Split at t1, keep the first part.
    let split = |s: &[V; 4], t: f64| -> ([V; 4], [V; 4]) {
        let a = lerp(s[0], s[1], t);
        let b = lerp(s[1], s[2], t);
        let c = lerp(s[2], s[3], t);
        let ab = lerp(a, b, t);
        let bc = lerp(b, c, t);
        let m = lerp(ab, bc, t);
        ([s[0], a, ab, m], [m, bc, c, s[3]])
    };
    let (first, _) = split(s, t1);
    if t1 <= 1e-12 {
        return [first[0]; 4];
    }
    let (_, second) = split(&first, (t0 / t1).clamp(0.0, 1.0));
    second
}

/// `s` with `a` cut off its start and `b` off its end (arc lengths).
fn trim(s: &[V; 4], a: f64, b: f64) -> [V; 4] {
    if a <= 0.0 && b <= 0.0 {
        return *s;
    }
    if is_line(s) {
        let l = len(sub(s[3], s[0]));
        if l < 1e-12 {
            return *s;
        }
        let p = lerp(s[0], s[3], (a / l).clamp(0.0, 1.0));
        let q = lerp(s[0], s[3], (1.0 - b / l).clamp(0.0, 1.0));
        return [p, p, q, q];
    }
    let tab = table(s);
    let total = tab.last().copied().unwrap_or(0.0);
    let t0 = t_at(&tab, a);
    let t1 = t_at(&tab, (total - b).max(a));
    sub_curve(s, t0, t1)
}

/// The direction a segment leaves its start point (towards its end).
fn start_dir(s: &[V; 4]) -> Option<V> {
    unit(sub(s[1], s[0])).or_else(|| unit(sub(s[2], s[0]))).or_else(|| unit(sub(s[3], s[0])))
}
/// The direction a segment leaves its end point (back towards its start).
fn end_dir(s: &[V; 4]) -> Option<V> {
    unit(sub(s[2], s[3])).or_else(|| unit(sub(s[1], s[3]))).or_else(|| unit(sub(s[0], s[3])))
}

/// The direction of travel along `s` at arc length `d` from its start (its derivative there).
fn dir_along(s: &[V; 4], d: f64) -> Option<V> {
    if is_line(s) {
        return unit(sub(s[3], s[0]));
    }
    let t = t_at(&table(s), d);
    let u = 1.0 - t;
    let a = mul(sub(s[1], s[0]), 3.0 * u * u);
    let b = mul(sub(s[2], s[1]), 6.0 * u * t);
    let c = mul(sub(s[3], s[2]), 3.0 * t * t);
    unit(add(add(a, b), c))
}

/// The shape of corner `[s, k]` when the anchors in `set` are rounded together; `None` when it is
/// not a corner (an open end, a smooth point, or degenerate).
pub fn corner(path: &Path, [s, k]: [usize; 2], set: &[[usize; 2]]) -> Option<Corner> {
    let sp = path.subpaths.get(s)?;
    let (i_in, i_out) = neighbours(sp, k)?;
    let seg_in = seg_of(sp, i_in)?;
    let seg_out = seg_of(sp, i_out)?;
    let u_in = end_dir(&seg_in)?;
    let u_out = start_dir(&seg_out)?;
    let cos = (u_in[0] * u_out[0] + u_in[1] * u_out[1]).clamp(-1.0, 1.0);
    let angle = cos.acos();
    if !(STRAIGHT..=std::f64::consts::PI - STRAIGHT).contains(&angle) {
        return None;
    }
    let half = angle / 2.0;
    let bisector = unit(add(u_in, u_out))?;
    let n = sp.knots.len();
    let rounded_too = |j: usize| j != k && set.contains(&[s, j]);
    let share = |other: usize| if rounded_too(other) { 0.5 } else { 1.0 };
    let d_max = (seg_len(&seg_in) * share((k + n - 1) % n)).min(seg_len(&seg_out) * share((k + 1) % n));
    let max_radius = d_max * half.tan();
    let vertex = v(sp.knots.get(k)?.anchor);
    (max_radius.is_finite() && vertex.iter().all(|c| c.is_finite())).then_some(Corner { vertex, bisector, half_angle: half, max_radius: max_radius.max(0.0) })
}

/// `path` with the corners among `anchors` rounded with radius `r` (each capped at what its
/// segments allow). Also returns where the rounded corners' new anchors (both ends of each arc) and
/// the other listed anchors are in the result.
pub fn round(path: &Path, anchors: &[[usize; 2]], r: f64) -> Result<(Path, Vec<[usize; 2]>), String> {
    if !r.is_finite() || !(0.0..=MAX).contains(&r) {
        return Err("the radius must be a number from 0 to 1000000".into());
    }
    let radii: Vec<([usize; 2], f64)> = anchors.iter().map(|a| (*a, r)).collect();
    round_with(path, anchors, &radii).map(|(p, picked, _)| (p, picked))
}

/// Each corner in `radii` rounded with its own radius (Live Corners kept per anchor). Also returns,
/// for every knot of `path` (by subpath, then knot), the knots it became in the result: one, or the
/// two ends of its arc.
#[allow(clippy::type_complexity)]
pub fn round_each(path: &Path, radii: &[([usize; 2], f64)]) -> Result<(Path, Vec<Vec<Vec<usize>>>), String> {
    if radii.iter().any(|(_, r)| !r.is_finite() || !(0.0..=MAX).contains(r)) {
        return Err("the radius must be a number from 0 to 1000000".into());
    }
    let anchors: Vec<[usize; 2]> = radii.iter().filter(|(_, r)| *r > 0.0).map(|(a, _)| *a).collect();
    round_with(path, &anchors, radii).map(|(p, _, map)| (p, map))
}

#[allow(clippy::type_complexity)]
fn round_with(path: &Path, anchors: &[[usize; 2]], radii: &[([usize; 2], f64)]) -> Result<(Path, Vec<[usize; 2]>, Vec<Vec<Vec<usize>>>), String> {
    let radius_of = |a: [usize; 2]| radii.iter().find(|(x, _)| *x == a).map_or(0.0, |(_, r)| *r);
    let mut map: Vec<Vec<Vec<usize>>> = path.subpaths.iter().map(|sp| (0..sp.knots.len()).map(|k| vec![k]).collect()).collect();
    for &[s, k] in anchors {
        if path.subpaths.get(s).is_none_or(|sp| k >= sp.knots.len()) {
            return Err(format!("there is no anchor [{s}, {k}]"));
        }
    }
    let mut out = path.clone();
    let mut picked = Vec::new();
    for (s, sp) in path.subpaths.iter().enumerate() {
        let n = sp.knots.len();
        let in_set: Vec<usize> = (0..n).filter(|k| anchors.contains(&[s, *k])).collect();
        if in_set.is_empty() {
            continue;
        }
        let mut sub_map: Vec<Vec<usize>> = Vec::with_capacity(n);
        // Each knot's cut length along its segments (0 when it isn't rounded).
        let mut cut = vec![0.0; n];
        let mut arc_rounded = vec![false; n];
        for &k in &in_set {
            let r = radius_of([s, k]);
            if r <= 0.0 {
                continue;
            }
            let Some(c) = corner(path, [s, k], anchors) else { continue };
            let rr = c.radius(r);
            let d = rr / c.half_angle.tan().max(1e-12);
            if rr > 1e-9 && d.is_finite() {
                if let Some(x) = cut.get_mut(k) {
                    *x = d;
                }
                if let Some(x) = arc_rounded.get_mut(k) {
                    *x = true;
                }
            }
        }
        let count = if sp.closed { n } else { n.saturating_sub(1) };
        // Two rounded corners never take more of a segment between them than it has: their cuts
        // shrink together, so the arcs meet instead of crossing (Magnus saw a pinched, folded
        // shape when one corner's cap did not know its neighbour was rounded too).
        for i in 0..count {
            let j = (i + 1) % n;
            let (Some(&ci), Some(&cj)) = (cut.get(i), cut.get(j)) else { continue };
            let Some(l) = seg_of(sp, i).map(|s4| seg_len(&s4)) else { continue };
            if ci + cj > l && ci + cj > 0.0 {
                let k = (l / (ci + cj)).max(0.0);
                if let Some(x) = cut.get_mut(i) {
                    *x = ci * k;
                }
                if let Some(x) = cut.get_mut(j) {
                    *x = cj * k;
                }
            }
        }
        let segs: Vec<[V; 4]> = (0..count)
            .filter_map(|i| {
                let s4 = seg_of(sp, i)?;
                let j = (i + 1) % n;
                Some(trim(&s4, cut.get(i).copied().unwrap_or(0.0), cut.get(j).copied().unwrap_or(0.0)))
            })
            .collect();
        let seg_in = |k: usize| if sp.closed || k > 0 { segs.get((k + n - 1) % n) } else { None };
        let seg_out = |k: usize| segs.get(k);
        let mut knots: Vec<Knot> = Vec::with_capacity(n + in_set.len());
        for (k, orig) in sp.knots.iter().enumerate() {
            let selected = in_set.contains(&k);
            let rounded = arc_rounded.get(k).copied().unwrap_or(false);
            let (Some(si), Some(so)) = (seg_in(k).filter(|_| rounded), seg_out(k).filter(|_| rounded)) else {
                let mut kn = *orig;
                if let Some(si) = seg_in(k) {
                    kn.in_ctrl = pt(si[2]);
                }
                if let Some(so) = seg_out(k) {
                    kn.out_ctrl = pt(so[1]);
                }
                if selected {
                    picked.push([s, knots.len()]);
                }
                sub_map.push(vec![knots.len()]);
                knots.push(kn);
                continue;
            };
            let a = si[3];
            let b = so[0];
            // Travel directions at the arc's ends, along the trimmed segments.
            let fallback = sub(b, a);
            // A segment two rounded corners use up completely is trimmed to a point, which has no
            // direction: take the untrimmed segment's direction where the cut meets it. (The
            // chord's direction made the arcs leave a fully rounded edge at a slant, so a
            // rectangle rounded to the full radius got pointed, folded ends.)
            let orig_in = seg_of(sp, (k + n - 1) % n);
            let orig_out = seg_of(sp, k);
            let cut_here = cut.get(k).copied().unwrap_or(0.0);
            let ta = end_dir(si)
                .map(|d| mul(d, -1.0))
                .or_else(|| orig_in.and_then(|o| dir_along(&o, seg_len(&o) - cut_here)))
                .or_else(|| unit(fallback))
                .unwrap_or([1.0, 0.0]);
            let tb = start_dir(so).or_else(|| orig_out.and_then(|o| dir_along(&o, cut_here))).or_else(|| unit(fallback)).unwrap_or([1.0, 0.0]);
            let turn = (ta[0] * tb[0] + ta[1] * tb[1]).clamp(-1.0, 1.0).acos();
            let chord = len(sub(b, a));
            let h = if turn > 1e-6 { 4.0 / 3.0 * (turn / 4.0).tan() * chord / (2.0 * (turn / 2.0).sin()) } else { chord / 3.0 };
            let h = if h.is_finite() { h } else { chord / 3.0 };
            if selected {
                picked.push([s, knots.len()]);
                picked.push([s, knots.len() + 1]);
            }
            sub_map.push(vec![knots.len(), knots.len() + 1]);
            knots.push(Knot { anchor: pt(a), in_ctrl: pt(si[2]), out_ctrl: pt(add(a, mul(ta, h))), smooth: true });
            knots.push(Knot { anchor: pt(b), in_ctrl: pt(sub(b, mul(tb, h))), out_ctrl: pt(so[1]), smooth: true });
        }
        if let Some(t) = out.subpaths.get_mut(s) {
            t.knots = knots;
        }
        if let Some(m) = map.get_mut(s) {
            *m = sub_map;
        }
    }
    Ok((out, picked, map))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> Path {
        Path { subpaths: vec![Subpath::polygon(&[(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)])], ..Default::default() }
    }

    #[test]
    fn neighbouring_corners_never_fold_past_each_other() {
        let p = Path { subpaths: vec![Subpath::polygon(&[(0.0, 0.0), (100.0, 0.0), (100.0, 300.0), (0.0, 300.0)])], ..Default::default() };
        for radii in [vec![([0, 0], 1000.0), ([0, 1], 1000.0)], vec![([0, 0], 90.0), ([0, 1], 40.0)]] {
            let (out, _) = round_each(&p, &radii).unwrap();
            let k = &out.subpaths[0].knots;
            // The first arc ends no further right than the second one starts.
            assert!(k[1].anchor.x <= k[2].anchor.x + 1e-9, "{:?}", k.iter().map(|k| k.anchor).collect::<Vec<_>>());
        }
    }

    #[test]
    fn a_fully_rounded_edge_meets_flat() {
        // Magnus: a tall rectangle rounded past half its width got pointed ends.
        let p = Path { subpaths: vec![Subpath::polygon(&[(0.0, 0.0), (100.0, 0.0), (100.0, 300.0), (0.0, 300.0)])], ..Default::default() };
        let (out, _) = round(&p, &[[0, 0], [0, 1]], 1000.0).unwrap();
        let k = &out.subpaths[0].knots;
        // Where the two arcs meet on the top edge, both leave level, not at a slant.
        for kn in &k[1..=2] {
            assert!(kn.anchor.y.abs() < 1e-9, "{:?}", kn.anchor);
            assert!(kn.in_ctrl.y.abs() < 1e-9 && kn.out_ctrl.y.abs() < 1e-9, "{kn:?}");
        }
    }

    #[test]
    fn a_right_angle_rounds_with_its_radius() {
        let p = square();
        let c = corner(&p, [0, 1], &[[0, 1]]).unwrap();
        assert!((c.half_angle - std::f64::consts::FRAC_PI_4).abs() < 1e-9);
        let (q, picked) = round(&p, &[[0, 1]], 20.0).unwrap();
        let k = &q.subpaths[0].knots;
        assert_eq!(k.len(), 5);
        assert_eq!(picked, vec![[0, 1], [0, 2]]);
        assert!((k[1].anchor.x - 80.0).abs() < 1e-9 && k[1].anchor.y.abs() < 1e-9);
        assert!((k[2].anchor.x - 100.0).abs() < 1e-9 && (k[2].anchor.y - 20.0).abs() < 1e-9);
        // The arc's midpoint is on the circle round (80, 20).
        let s = [v(k[1].anchor), v(k[1].out_ctrl), v(k[2].in_ctrl), v(k[2].anchor)];
        let m = eval(&s, 0.5);
        assert!((len(sub(m, [80.0, 20.0])) - 20.0).abs() < 0.05);
    }

    #[test]
    fn a_radius_is_capped_and_shared_edges_split() {
        let p = square();
        let all = [[0, 0], [0, 1], [0, 2], [0, 3]];
        assert!((corner(&p, [0, 1], &all).unwrap().max_radius - 50.0).abs() < 1e-9);
        assert!((corner(&p, [0, 1], &[[0, 1]]).unwrap().max_radius - 100.0).abs() < 1e-9);
        let (q, _) = round(&p, &all, 1000.0).unwrap();
        assert_eq!(q.subpaths[0].knots.len(), 8);
    }

    #[test]
    fn smooth_points_ends_and_bad_input_are_left_alone() {
        let line = Path { subpaths: vec![Subpath::polyline(&[(0.0, 0.0), (50.0, 0.0), (100.0, 0.0)])], ..Default::default() };
        assert!(corner(&line, [0, 0], &[]).is_none());
        assert!(corner(&line, [0, 1], &[]).is_none());
        assert_eq!(round(&line, &[[0, 1]], 10.0).unwrap().0, line);
        assert!(round(&square(), &[[0, 9]], 10.0).is_err());
        assert!(round(&square(), &[[0, 1]], f64::NAN).is_err());
        assert_eq!(round(&square(), &[[0, 1]], 0.0).unwrap().0, square());
    }
}
