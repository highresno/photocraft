use super::*;
use photocraft_doc::Subpath;

fn shape(id: u64, pts: &[(f64, f64)], closed: bool) -> Shape {
    let mut s = Subpath::polyline(pts);
    s.closed = closed;
    Shape { id: LayerId(id), path: Path::new(vec![s]), stroke: ShapeStroke { width: 10.0, ..Default::default() }, line: false }
}

fn hold(picks: &[Pick], grip: Grip, copy: bool) -> Hold<'_> {
    Hold { at: picks[0], grip, picks, copy }
}

fn pick(id: u64, t: f64) -> Pick {
    Pick { layer: LayerId(id), sub: 0, t }
}

fn at(p: &WidthProfile, t: f64) -> WidthPoint {
    *p.points.iter().find(|q| (q.t - t).abs() < 1e-3).unwrap()
}

#[test]
fn dragging_out_puts_the_edge_under_the_pointer_and_keeps_the_ends() {
    let s = [shape(1, &[(0.0, 0.0), (100.0, 0.0)], false)];
    let picks = [pick(1, 0.5)];
    let (w, _) = moved(&s, &hold(&picks, Grip::New, false), [50.0, 20.0], false).unwrap();
    let p = &w[0][0];
    assert!((at(p, 0.5).left - 4.0).abs() < 1e-9 && (at(p, 0.5).right - 4.0).abs() < 1e-9, "{p:?}");
    assert_eq!((at(p, 0.0).left, at(p, 1.0).right), (1.0, 1.0));
    // ⌥: only the pointer's side.
    let (w, _) = moved(&s, &hold(&picks, Grip::New, false), [50.0, 20.0], true).unwrap();
    let q = at(&w[0][0], 0.5);
    assert!((q.left - q.right).abs() > 2.9 && q.left.min(q.right) == 1.0, "{q:?}");
}

#[test]
fn a_handle_dragged_past_the_path_stops_at_no_width() {
    let mut s = shape(1, &[(0.0, 0.0), (100.0, 0.0)], false);
    s.stroke.set_widths(vec![WidthProfile::new(vec![WidthPoint::new(0.0, 1.0, 1.0), WidthPoint::new(0.5, 2.0, 2.0), WidthPoint::new(1.0, 1.0, 1.0)])]);
    let picks = [pick(1, 0.5)];
    let place = Track::new(&s.path.subpaths[0]).place(0.5).unwrap();
    let (n, s) = (place.left(), [s]);
    let past = [50.0 - n.0 * 30.0, -n.1 * 30.0];
    let (w, _) = moved(&s, &hold(&picks, Grip::Side(true), false), past, false).unwrap();
    assert_eq!((at(&w[0][0], 0.5).left, at(&w[0][0], 0.5).right), (0.0, 0.0));
}

#[test]
fn a_point_moves_along_the_stroke_or_leaves_a_copy() {
    let mut s = shape(1, &[(0.0, 0.0), (100.0, 0.0)], false);
    s.stroke.set_widths(vec![WidthProfile::new(vec![WidthPoint::new(0.0, 1.0, 1.0), WidthPoint::new(0.5, 3.0, 2.0), WidthPoint::new(1.0, 1.0, 1.0)])]);
    let (s, picks) = ([s], [pick(1, 0.5)]);
    let (w, now) = moved(&s, &hold(&picks, Grip::Point, false), [80.0, 5.0], false).unwrap();
    assert_eq!(w[0][0].points.len(), 3);
    assert!((now[0].t - 0.8).abs() < 1e-3 && at(&w[0][0], 0.8).left == 3.0);
    let (w, _) = moved(&s, &hold(&picks, Grip::Point, true), [80.0, 5.0], false).unwrap();
    assert_eq!((w[0][0].points.len(), at(&w[0][0], 0.5).left, at(&w[0][0], 0.8).left), (4, 3.0, 3.0));
    // Onto another point: both stay.
    let (w, _) = moved(&s, &hold(&picks, Grip::Point, false), [100.0, 0.0], false).unwrap();
    assert_eq!(w[0][0].points.len(), 3);
}

#[test]
fn a_closed_shape_shows_only_your_own_points() {
    let square = [(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)];
    let mut s = shape(1, &square, true);
    let picks = [pick(1, 0.125)];
    let (w, _) = moved(&[s.clone()], &hold(&picks, Grip::New, false), [50.0, 15.0], false).unwrap();
    s.stroke.set_widths(w[0].clone());
    assert_eq!(s.points().len(), 1);
    // Far from the point the stroke keeps its own width.
    let (l, r) = s.profiles()[0].curve(true).at(0.625);
    assert!((l - 1.0).abs() < 1e-6 && (r - 1.0).abs() < 1e-6);
    // A point put on the hidden helper takes its place.
    let two = [pick(1, 0.6)];
    let (w, _) = moved(&[s.clone()], &hold(&two, Grip::New, false), [40.0, 120.0], false).unwrap();
    assert!(w[0][0].points.len() == 2 && w[0][0].points.iter().all(|p| !p.auto), "{w:?}");
}

#[test]
fn an_inside_stroke_has_one_handle_and_it_points_in() {
    let square = [(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)];
    let mut s = shape(1, &square, true);
    s.stroke.align = StrokeAlign::Inside;
    let place = Track::new(&s.path.subpaths[0]).place(0.125).unwrap();
    let h = s.handles(&place, (1.0, 1.0));
    assert!(h.len() == 1 && (h[0].1[1] - 10.0).abs() < 1e-6, "{h:?}");
    let picks = [pick(1, 0.125)];
    let (w, _) = moved(&[s], &hold(&picks, Grip::New, false), [50.0, 30.0], false).unwrap();
    let q = at(&w[0][0], 0.125);
    assert!((q.left + q.right - 6.0).abs() < 1e-6, "{q:?}");
}

#[test]
fn picked_points_on_strokes_of_other_weights_change_by_the_same_px() {
    let mut b = shape(2, &[(0.0, 50.0), (100.0, 50.0)], false);
    b.stroke.width = 20.0;
    b.stroke.set_widths(vec![WidthProfile::new(vec![WidthPoint::new(0.0, 1.0, 1.0), WidthPoint::new(0.5, 1.5, 1.5), WidthPoint::new(1.0, 1.0, 1.0)])]);
    let s = [shape(1, &[(0.0, 0.0), (100.0, 0.0)], false), b];
    let picks = [pick(1, 0.5), pick(2, 0.5)];
    let (w, _) = moved(&s, &hold(&picks, Grip::New, false), [50.0, 15.0], false).unwrap();
    // 5 px to 15 px on each side, so 15 px to 25 px on the other stroke.
    assert!((at(&w[0][0], 0.5).left - 3.0).abs() < 1e-9 && (at(&w[1][0], 0.5).left - 2.5).abs() < 1e-9);
}
