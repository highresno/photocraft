use photocraft_doc::Knot;
use photocraft_geom::Point;

use super::*;

fn stroke(points: &[(f64, f64, f64)]) -> ShapeStroke {
    let widths = vec![WidthProfile::new(points.iter().map(|&(t, l, r)| WidthPoint::new(t, l, r)).collect())];
    ShapeStroke { width: 10.0, widths, ..Default::default() }
}

fn line(pts: &[(f64, f64)]) -> Path {
    Path::new(vec![Subpath::polyline(pts)])
}

fn covers(path: &Path, s: &ShapeStroke, x: f64, y: f64) -> bool {
    let r = crate::stroke_rasterizer(path, &crate::stroke_style(s), 0.01);
    r.render(photocraft_geom::Rect::new(x as i32, y as i32, x as i32 + 1, y as i32 + 1)).first().copied().unwrap_or(0.0) > 0.5
}

fn area_of(p: &Path) -> f64 {
    crate::path_coverage(p, photocraft_geom::Rect::new(-200, -200, 400, 400)).iter().map(|c| f64::from(*c)).sum()
}

fn drawn(path: &Path, s: &ShapeStroke) -> f64 {
    crate::stroke_rasterizer(path, &crate::stroke_style(s), 0.01).render(photocraft_geom::Rect::new(-200, -200, 400, 400)).iter().map(|c| f64::from(*c)).sum()
}

#[test]
fn a_side_can_be_wider_than_the_other() {
    let p = line(&[(0.0, 50.0), (100.0, 50.0)]);
    // Left of a line to the right is up.
    let s = stroke(&[(0.0, 1.0, 1.0), (0.5, 6.0, 1.0), (1.0, 1.0, 1.0)]);
    assert!(covers(&p, &s, 50.0, 25.0) && !covers(&p, &s, 50.0, 60.0) && !covers(&p, &s, 5.0, 30.0));
}

#[test]
fn a_taper_covers_half_and_round_caps_do_not_bulge() {
    let p = line(&[(0.0, 50.0), (100.0, 50.0)]);
    let mut s = stroke(&[(0.0, 1.0, 1.0), (1.0, 0.0, 0.0)]);
    assert!((drawn(&p, &s) - 500.0).abs() < 1.0);
    s.cap = LineCap::Round;
    let half_disc = std::f64::consts::PI * 25.0 / 2.0;
    assert!((drawn(&p, &s) - 500.0 - half_disc).abs() < 1.0);
}

#[test]
fn even_width_points_draw_the_plain_stroke_scaled() {
    let e = crate::shapes::ellipse(50.0, 50.0, 80.0, 40.0);
    let double = ShapeStroke { width: 20.0, ..Default::default() };
    let points = stroke(&[(0.2, 2.0, 2.0), (0.7, 2.0, 2.0)]);
    assert!((drawn(&e, &double) - drawn(&e, &points)).abs() < 2.0);
    let dashed = |s: ShapeStroke, k: f32| ShapeStroke { dashes: vec![2.0 * k, 1.0 * k], ..s };
    assert!((drawn(&e, &dashed(double, 1.0)) - drawn(&e, &dashed(points, 2.0))).abs() < 4.0);
}

#[test]
fn the_outline_is_the_stroke_as_drawn_with_few_points() {
    let e = crate::shapes::ellipse(20.0, 20.0, 150.0, 100.0);
    for align in [StrokeAlign::Center, StrokeAlign::Inside, StrokeAlign::Outside] {
        let s = ShapeStroke { align, ..stroke(&[(0.1, 3.0, 1.0), (0.6, 0.5, 0.5)]) };
        let shape = photocraft_doc::ShapeLayer { path: e.clone(), fill: None, stroke: Some(s.clone()), ..Default::default() };
        let r = photocraft_geom::Rect::new(-200, -200, 400, 400);
        let want: f64 = crate::CompiledShape::new(&shape, 0.01, r).render_rgba(r).iter().map(|p| f64::from(p[3])).sum();
        let o = outline(&e, &s).unwrap();
        let knots: usize = o.subpaths.iter().map(|s| s.knots.len()).sum();
        assert!((area_of(&o) - want).abs() < want * 0.01, "{align:?}: {} {want}", area_of(&o));
        assert!(knots < 60, "{align:?} {knots} {:?}", o.subpaths.iter().map(|s| s.knots.len()).collect::<Vec<_>>());
    }
    // Corners, dashes and a stroke much wider than its curves.
    let zig = line(&[(0.0, 0.0), (100.0, 10.0), (20.0, 60.0), (120.0, 90.0)]);
    for s in [stroke(&[(0.0, 0.0, 0.0), (0.5, 4.0, 4.0), (1.0, 0.0, 0.0)]), ShapeStroke { dashes: vec![2.0, 1.0], ..stroke(&[(0.0, 1.0, 2.0), (1.0, 0.2, 0.2)]) }] {
        let o = outline(&zig, &s).unwrap();
        assert!((area_of(&o) - drawn(&zig, &s)).abs() < drawn(&zig, &s) * 0.01, "{} {}", area_of(&o), drawn(&zig, &s));
    }
}

fn place(p: &Path, sub: usize, t: f64) -> P {
    Track::new(&p.subpaths[sub]).place(t).unwrap().point
}

fn near(a: P, b: P, d: f64) -> bool {
    len(sub(a, b)) < d
}

#[test]
fn points_stay_put_when_a_line_gets_longer_or_a_knot_is_added() {
    let old = line(&[(0.0, 0.0), (100.0, 0.0)]);
    let w = stroke(&[(0.0, 1.0, 1.0), (0.5, 3.0, 2.0), (1.0, 1.0, 1.0)]).widths;
    let longer = line(&[(0.0, 0.0), (200.0, 0.0)]);
    let f = follow(&old, &longer, &w);
    assert!(f[0].points.iter().any(|p| p.left == 3.0 && near(place(&longer, 0, p.t), (50.0, 0.0), 0.01)), "{f:?}");
    let bent = line(&[(0.0, 0.0), (20.0, 0.0), (100.0, 0.0), (100.0, 80.0)]);
    let f = follow(&old, &bent, &w);
    assert!(f[0].points.iter().any(|p| p.left == 3.0 && near(place(&bent, 0, p.t), (50.0, 0.0), 0.01)), "{f:?}");
}

#[test]
fn moving_one_knot_leaves_the_points_elsewhere_alone() {
    let old = line(&[(0.0, 0.0), (100.0, 0.0), (200.0, 0.0), (300.0, 0.0)]);
    let new = line(&[(0.0, 0.0), (100.0, 0.0), (200.0, 90.0), (300.0, 0.0)]);
    let f = follow(&old, &new, &stroke(&[(0.0, 1.0, 1.0), (50.0 / 300.0, 3.0, 3.0), (0.5, 2.0, 2.0), (1.0, 1.0, 1.0)]).widths);
    let at = |w: f64| place(&new, 0, f[0].points.iter().find(|p| p.left == w).unwrap().t);
    assert!(near(at(3.0), (50.0, 0.0), 0.01) && near(at(2.0), (150.0, 45.0), 0.01));
}

#[test]
fn cut_parts_keep_their_width_and_joined_again_look_the_same() {
    let old = line(&[(0.0, 0.0), (100.0, 0.0)]);
    let w = stroke(&[(0.0, 0.0, 1.0), (1.0, 4.0, 1.0)]).widths;
    let cut = Path::new(vec![Subpath::polyline(&[(0.0, 0.0), (25.0, 0.0)]), Subpath::polyline(&[(25.0, 0.0), (100.0, 0.0)])]);
    let f = follow(&old, &cut, &w);
    assert!((f[0].curve(false).at(1.0).0 - 1.0).abs() < 1e-3 && (f[1].curve(false).at(0.0).0 - 1.0).abs() < 1e-3);
    assert!((f[1].curve(false).at(1.0).0 - 4.0).abs() < 1e-6);
    let back = follow(&cut, &old, &f);
    assert!((back[0].curve(false).at(0.5).0 - 2.0).abs() < 0.2, "{back:?}");
}

#[test]
fn a_turned_path_swaps_sides_and_an_opened_shape_keeps_its_widths() {
    let old = line(&[(0.0, 0.0), (100.0, 0.0)]);
    let new = line(&[(100.0, 0.0), (0.0, 0.0)]);
    let f = follow(&old, &new, &stroke(&[(0.0, 1.0, 1.0), (0.25, 3.0, 1.0), (1.0, 1.0, 1.0)]).widths);
    assert!(f[0].points.iter().any(|p| (p.t - 0.75).abs() < 1e-6 && p.right == 3.0 && p.left == 1.0), "{f:?}");
    let square = Path::new(vec![Subpath::polygon(&[(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)])]);
    let w = stroke(&[(0.125, 3.0, 3.0), (0.625, 1.0, 1.0)]).widths;
    let mut open = square.clone();
    open.subpaths[0].closed = false;
    open.subpaths[0].knots.push(Knot::corner(0.0, 0.0));
    let f = follow(&square, &open, &w);
    let (was, now) = (w[0].curve(true), f[0].curve(false));
    assert!((now.at(0.0).0 - was.at(0.0).0).abs() < 1e-3 && (now.at(1.0).0 - was.at(0.0).0).abs() < 1e-3 && now.at(0.125).0 == 3.0);
}

#[test]
fn moving_and_scaling_the_whole_shape_keeps_the_profile() {
    let e = crate::shapes::ellipse(0.0, 0.0, 80.0, 40.0);
    let w = stroke(&[(0.1, 3.0, 1.0), (0.6, 1.0, 1.0)]).widths;
    let a = photocraft_geom::Affine::translate(30.0, 5.0);
    let f = follow(&e, &e.transform(&a), &w);
    assert!(f[0].points.iter().zip(&w[0].points).all(|(a, b)| (a.t - b.t).abs() < 1e-3 && a.left == b.left), "{f:?}");
}

#[test]
fn hostile_shapes_do_not_crash() {
    let k = |x: f64| Knot { anchor: Point::new(x, x), in_ctrl: Point::new(x, 0.0), out_ctrl: Point::new(0.0, x), smooth: true };
    let paths = [
        Path::default(),
        Path::new(vec![Subpath { closed: true, knots: vec![], op: PathOp::Join }]),
        Path::new(vec![Subpath { closed: true, knots: vec![k(5.0)], op: PathOp::Combine }]),
        Path::new(vec![Subpath { closed: true, knots: vec![k(5.0), k(5.0)], op: PathOp::Combine }]),
        Path::new(vec![Subpath { closed: false, knots: vec![k(5.0), k(f64::NAN)], op: PathOp::Combine }]),
    ];
    let s = ShapeStroke { dashes: vec![0.0, 1.0], cap: LineCap::Round, ..stroke(&[(0.0, 0.0, 9.0), (0.5, 1.0, 1.0), (0.5, 4.0, 0.0)]) };
    for a in &paths {
        let _ = (drawn(a, &s), outline(a, &s), outline(a, &ShapeStroke { dashes: vec![], ..s.clone() }));
        for b in &paths {
            let _ = follow(a, b, &s.widths);
        }
    }
}
