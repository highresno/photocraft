use kurbo::{CubicBez, Point};
use vectorcraft_geom::{Anchor, SubPath};

use super::*;

/// A circle of radius `r` as `n` straight-ish smooth pieces (what a trace of a dot gives).
fn dense_circle(r: f64, n: usize) -> SubPath {
    let pts: Vec<Point> = (0..n)
        .map(|i| {
            let a = i as f64 / n as f64 * std::f64::consts::TAU;
            Point::new(100.0 + r * a.cos(), 100.0 + r * a.sin())
        })
        .collect();
    // Catmull-Rom handles, so the pieces join smoothly.
    let anchors = (0..n)
        .map(|i| {
            let (p, prev, next) = (pts[i], pts[(i + n - 1) % n], pts[(i + 1) % n]);
            let t = (next - prev) / 6.0;
            Anchor { p, h_in: p - t, h_out: p + t, kind: AnchorKind::Smooth }
        })
        .collect();
    SubPath::new(anchors, true)
}

#[test]
fn optimal_fit_cuts_anchors_and_stays_close() {
    let sp = dense_circle(50.0, 64);
    let fit = Fit { tolerance: 0.5, ..Fit::default() };
    let out = fit_subpath(&sp, &fit);
    assert!(out.anchors.len() < sp.anchors.len() / 4, "{} anchors", out.anchors.len());
    assert!(deviation(&pieces(&sp), &pieces(&out)) <= 0.5 * 1.25);
}

#[test]
fn a_quarter_arc_snaps_to_an_exact_circle() {
    let o = Point::new(0.0, 0.0);
    // A quarter circle drawn a bit off (handles 5 % short).
    let k = 0.5523 * 0.95 * 100.0;
    let c = CubicBez::new(Point::new(100.0, 0.0), Point::new(100.0, k), Point::new(k, 100.0), Point::new(0.0, 100.0));
    let fit = Fit { tolerance: 2.0, refit: false, ..Fit::default() };
    let s = snapped(&c, &fit).unwrap();
    assert_eq!((s.p0, s.p3), (c.p0, c.p3), "the ends stay");
    let (centre, r) = circle(s.p0, s.eval(0.5), s.p3).unwrap();
    assert!(centre.distance(o) < 5.0, "{centre:?}");
    for i in 0..=16 {
        let d = s.eval(f64::from(i) / 16.0).distance(centre);
        assert!((d - r).abs() < 0.05, "{d} vs {r}");
    }
}

#[test]
fn a_nearly_straight_piece_snaps_to_a_line() {
    let c = CubicBez::new(Point::new(0.0, 0.0), Point::new(30.0, 0.1), Point::new(60.0, -0.1), Point::new(90.0, 0.0));
    assert!(is_line(&snapped(&c, &Fit::default()).unwrap()));
}

#[test]
fn shared_edges_stay_identical() {
    // Two regions sharing a wavy edge, traversed in opposite directions.
    let wave: Vec<Point> = (0..=40).map(|i| Point::new(f64::from(i) * 5.0, 50.0 + 10.0 * (f64::from(i) * 0.3).sin())).collect();
    let mk = |pts: &[Point], closed: bool| SubPath::polyline(pts, closed);
    let mut top = vec![Point::new(0.0, 0.0), Point::new(200.0, 0.0)];
    top.extend(wave.iter().rev().copied());
    let mut bottom = wave.clone();
    bottom.extend([Point::new(200.0, 100.0), Point::new(0.0, 100.0)]);
    let subs = vec![mk(&top, true), mk(&bottom, true)];
    let out = refit_shared(&subs, &Fit { tolerance: 1.0, corner_angle_deg: 60.0, ..Fit::default() });
    let edge = |sp: &SubPath| -> Vec<Point> { sp.anchors.iter().map(|a| a.p).filter(|p| p.y > 20.0 && p.y < 80.0).collect() };
    let (mut a, b) = (edge(&out[0]), edge(&out[1]));
    a.sort_by(|p, q| p.x.total_cmp(&q.x));
    let mut b2 = b.clone();
    b2.sort_by(|p, q| p.x.total_cmp(&q.x));
    assert_eq!(a, b2, "the shared edge's anchors differ");
    // And the handles along it match too (reversed).
    let segs0 = pieces(&out[0]);
    let segs1 = pieces(&out[1]);
    for c in segs1.iter().filter(|c| c.p0.y > 20.0 && c.p0.y < 80.0 && c.p3.y > 20.0 && c.p3.y < 80.0) {
        assert!(segs0.iter().any(|d| key_of(d) == key_of(c)), "piece {c:?} is not shared");
    }
}

#[test]
fn never_more_anchors_and_hostile_input_is_safe() {
    let sp = SubPath::polyline(&[Point::new(0.0, 0.0), Point::new(f64::INFINITY, 1.0), Point::new(3.0, 3.0)], false);
    assert_eq!(fit_subpath(&sp, &Fit::default()), sp);
    let empty = SubPath::new(vec![], true);
    assert_eq!(fit_subpath(&empty, &Fit::default()), empty);
    let sq = SubPath::polyline(&[Point::new(0.0, 0.0), Point::new(10.0, 0.0), Point::new(10.0, 10.0), Point::new(0.0, 10.0)], true);
    let out = fit_subpath(&sq, &Fit { tolerance: f64::INFINITY, corner_angle_deg: f64::NAN, ..Fit::default() });
    assert!(out.anchors.len() <= 4);
}
