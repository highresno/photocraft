//! fork(vector-tools): tests for the Illustrator-style vector tools (UPSTREAM.md › Illustrator-style vector tools).

use photocraft_doc::{LayerContent, LayerId};
use serde_json::json;

use crate::Session;

fn doc_with_rect() -> (Session, LayerId) {
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 200, "height": 200, "background": "white"})).unwrap();
    let id = s.execute("shape.create", json!({"rect": [40, 40, 100, 80], "fill": "#000000"})).unwrap()["layer"].as_u64().unwrap();
    s.execute("layer.select", json!({"layer": id})).unwrap();
    (s, LayerId(id))
}

fn shapes(s: &Session) -> Vec<photocraft_doc::ShapeLayer> {
    s.active()
        .unwrap()
        .doc
        .walk()
        .into_iter()
        .filter_map(|(_, _, l)| match &l.content {
            LayerContent::Shape(sh) => Some(sh.clone()),
            _ => None,
        })
        .collect()
}

fn alpha(s: &Session, x: i32, y: i32) -> f32 {
    let buf = photocraft_compose::flatten(&s.active().unwrap().doc);
    let px = buf.get(x, y);
    // White background: black ink shows as a dark pixel.
    1.0 - px[0]
}

#[test]
fn the_knife_cuts_a_shape_in_two_and_a_partial_cut_does_nothing() {
    let (mut s, _) = doc_with_rect();
    assert!(s.execute("vector.knife", json!({"points": [[90, 60], [90, 90]]})).is_err(), "a cut that stops inside changes nothing");
    let r = s.execute("vector.knife", json!({"points": [[90, 20], [95, 80], [90, 140]]})).unwrap();
    assert_eq!(r["layers"].as_array().unwrap().len(), 2);
    assert_eq!(shapes(&s).len(), 2);
    // No visible seam: the cut is far thinner than a pixel.
    assert!(alpha(&s, 92, 60) > 0.9, "the pieces still meet: {}", alpha(&s, 92, 60));
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(shapes(&s).len(), 1);
}

#[test]
fn the_eraser_takes_a_bite_out_of_a_filled_shape() {
    let (mut s, _) = doc_with_rect();
    assert!(alpha(&s, 90, 80) > 0.9);
    s.execute("vector.erase", json!({"points": [[90, 10], [90, 190]], "size": 20})).unwrap();
    assert!(alpha(&s, 90, 80) < 0.1, "erased");
    assert!(alpha(&s, 50, 80) > 0.9, "the rest stays");
    assert_eq!(shapes(&s).len(), 2, "split into two");
    assert!(s.execute("vector.erase", json!({"points": [[5, 5]], "size": 4})).is_err(), "nothing there");
}

#[test]
fn the_eraser_cuts_a_stroked_line() {
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 200, "height": 200, "background": "white"})).unwrap();
    let path = json!({"subpaths": [{"closed": false, "knots": [[20, 100], [180, 100]]}]});
    let id = s.execute("path.toShape", json!({"path": path, "fill": null, "stroke": {"width": 4, "color": "#000000"}})).unwrap()["layer"].as_u64().unwrap();
    s.execute("layer.select", json!({"layer": id})).unwrap();
    s.execute("vector.erase", json!({"points": [[100, 80], [100, 120]], "size": 20})).unwrap();
    let parts = shapes(&s);
    assert_eq!(parts.len(), 2, "two pieces of line");
    assert!(parts.iter().all(|sh| !sh.path.subpaths[0].closed));
}

#[test]
fn the_pencil_draws_a_smooth_curve_with_few_anchors_and_closes_near_the_start() {
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 300, "height": 300, "background": "white"})).unwrap();
    // A wobbly circle.
    let pts: Vec<[f64; 2]> = (0..=200)
        .map(|i| {
            let t = f64::from(i) / 200.0 * std::f64::consts::TAU;
            let r = 80.0 + if i % 2 == 0 { 0.6 } else { -0.6 };
            [150.0 + r * t.cos(), 150.0 + r * t.sin()]
        })
        .collect();
    let r = s.execute("vector.pencil", json!({"points": pts, "fill": null, "stroke": {"width": 2, "color": "#000000"}})).unwrap();
    assert_eq!(r["closed"], true);
    let sh = &shapes(&s)[0];
    let n = sh.path.subpaths[0].knots.len();
    assert!(n <= 8, "a circle needs few anchors, got {n}");
    // An open stroke, then continued from its end.
    let id = s.execute("vector.pencil", json!({"points": [[20, 20], [60, 25], [100, 20]], "fill": null})).unwrap()["layer"].as_u64().unwrap();
    s.execute("layer.select", json!({"layer": id})).unwrap();
    let r = s.execute("vector.pencil", json!({"points": [[100, 20], [140, 30], [180, 20]]})).unwrap();
    assert_eq!(r["extended"], true);
    assert_eq!(shapes(&s).len(), 2, "continued, not a new shape");
    assert!(s.execute("vector.pencil", json!({"points": [[1, 1]]})).is_err());
}

#[test]
fn smoothing_a_jagged_line_removes_anchors() {
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 300, "height": 200, "background": "white"})).unwrap();
    let knots: Vec<[f64; 2]> = (0..30).map(|i| [10.0 + f64::from(i) * 9.0, 100.0 + if i % 2 == 0 { 3.0 } else { -3.0 }]).collect();
    let path = json!({"subpaths": [{"closed": false, "knots": knots}]});
    let id = s.execute("path.toShape", json!({"path": path, "fill": null, "stroke": {"width": 2, "color": "#000000"}})).unwrap()["layer"].as_u64().unwrap();
    s.execute("layer.select", json!({"layer": id})).unwrap();
    s.execute("vector.smoothAlong", json!({"points": [[10, 100], [290, 100]], "size": 30, "strength": 80})).unwrap();
    let n = shapes(&s)[0].path.subpaths[0].knots.len();
    assert!(n < 20, "fewer anchors, got {n}");
}

/// It did nothing on corners between straight edges, and said so with a raw parameter error.
#[test]
fn smoothing_over_a_corner_rounds_it() {
    let (mut s, _) = doc_with_rect();
    let steps = s.active().unwrap().history.entries().len();
    s.execute("vector.smoothAlong", json!({"points": [[90, 40], [91, 41]], "size": 20, "strength": 50})).unwrap();
    assert_eq!(s.active().unwrap().history.entries().len(), steps, "no corner under the drag: no step");
    s.execute("vector.smoothAlong", json!({"points": [[34, 40], [46, 40]], "size": 20, "strength": 50})).unwrap();
    let sh = &shapes(&s)[0];
    let knots = &sh.path.subpaths[0].knots;
    assert_eq!(knots.len(), 5, "one corner became an arc");
    assert!(!knots.iter().any(|k| k.anchor.x < 40.5 && k.anchor.y < 40.5), "the sharp corner is gone");
}

#[test]
fn rotate_reflect_scale_and_shear_move_the_shape_about_the_origin() {
    let (mut s, id) = doc_with_rect();
    let bounds = |s: &Session| {
        let sh = &shapes(s)[0];
        let xs: Vec<f64> = sh.path.subpaths[0].knots.iter().map(|k| k.anchor.x).collect();
        let ys: Vec<f64> = sh.path.subpaths[0].knots.iter().map(|k| k.anchor.y).collect();
        let f = |v: &[f64], max: bool| v.iter().copied().fold(if max { f64::MIN } else { f64::MAX }, |a, b| if max { a.max(b) } else { a.min(b) });
        [f(&xs, false), f(&ys, false), f(&xs, true), f(&ys, true)]
    };
    // Reflect across the vertical line x = 30: [40, 140] → [-80, 20].
    s.execute("vector.transformTool", json!({"kind": "reflect", "origin": [30, 0], "axis": 90})).unwrap();
    let b = bounds(&s);
    assert!((b[0] + 80.0).abs() < 0.5 && (b[2] - 20.0).abs() < 0.5, "reflected: {b:?}");
    s.execute("edit.undo", json!({})).unwrap();
    // Scale 50 % about the top-left corner.
    s.execute("vector.transformTool", json!({"kind": "scale", "origin": [40, 40], "scaleX": 50})).unwrap();
    let b = bounds(&s);
    assert!((b[2] - 90.0).abs() < 0.5 && (b[3] - 80.0).abs() < 0.5, "scaled: {b:?}");
    // Rotate a copy 90° about its centre: two shapes.
    s.execute("vector.transformTool", json!({"kind": "rotate", "origin": [65, 60], "angle": 90, "copy": true})).unwrap();
    assert_eq!(shapes(&s).len(), 2);
    let _ = id;
    for bad in [json!({}), json!({"kind": "spin", "origin": [0, 0]}), json!({"kind": "scale", "origin": [0, 0], "scaleX": 0}), json!({"kind": "rotate"})] {
        assert!(s.execute("vector.transformTool", bad.clone()).is_err(), "{bad}");
    }
}

#[test]
fn hostile_params_are_errors() {
    let (mut s, _) = doc_with_rect();
    for cmd in ["vector.pencil", "vector.smoothAlong", "vector.knife", "vector.erase"] {
        for p in [json!({}), json!(null), json!({"points": "x"}), json!({"points": [[f64::MAX, 1]]}), json!({"points": [[1, 2], [3]]})] {
            assert!(s.execute(cmd, p.clone()).is_err(), "{cmd} {p}");
        }
    }
}

#[test]
fn select_behind_cycles_down_and_isolation_picks_only_inside_the_group() {
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 200, "height": 200, "background": "white"})).unwrap();
    let low = s.execute("shape.create", json!({"rect": [20, 20, 100, 100], "fill": "#000000"})).unwrap()["layer"].as_u64().unwrap();
    let high = s.execute("shape.create", json!({"rect": [60, 60, 100, 100], "fill": "#ff0000"})).unwrap()["layer"].as_u64().unwrap();
    let pick = |s: &mut Session, behind: bool| s.execute("layer.pickAt", json!({"x": 80, "y": 80, "behind": behind})).unwrap()["layer"].as_u64();
    assert_eq!(pick(&mut s, false), Some(high));
    assert_eq!(pick(&mut s, true), Some(low), "behind the selected top shape");
    // Further down (the Background, here) and round to the top again.
    let next = pick(&mut s, true);
    assert!(next == Some(high) || pick(&mut s, true) == Some(high), "round again");
    // Isolate a group around the lower shape: the upper one can't be picked.
    s.execute("layer.select", json!({"layer": low})).unwrap();
    s.execute("layer.groupLayers", json!({})).unwrap();
    let group = s.active().unwrap().active_layer.unwrap();
    let doc_id = s.active().unwrap().doc.id;
    crate::pick_cmds::set_isolation(doc_id, Some(group));
    let got = s.execute("layer.pickAt", json!({"x": 80, "y": 80, "target": "group"})).unwrap()["layer"].as_u64();
    crate::pick_cmds::set_isolation(doc_id, None);
    assert_eq!(got, Some(low), "inside the isolated group only, as its own object");
    let got = s.execute("layer.pickAt", json!({"x": 80, "y": 80, "target": "group"})).unwrap()["layer"].as_u64();
    assert_eq!(got, Some(high), "out of isolation the top shape again");
}
