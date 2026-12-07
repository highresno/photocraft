//! fork: tests for the Vector Brush (UPSTREAM.md › Vector Brush tool).

use photocraft_doc::{LayerContent, LayerId};
use serde_json::json;

use crate::Session;

fn doc() -> Session {
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 200, "height": 200, "background": "white"})).unwrap();
    s
}

fn bounds(s: &Session, id: u64) -> [f64; 4] {
    let st = s.active().unwrap();
    let LayerContent::Shape(sh) = &st.doc.layer(LayerId(id)).unwrap().content else { panic!("not a shape") };
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for k in sh.path.subpaths.iter().flat_map(|s| s.knots.iter()) {
        x0 = x0.min(k.anchor.x);
        y0 = y0.min(k.anchor.y);
        x1 = x1.max(k.anchor.x);
        y1 = y1.max(k.anchor.y);
    }
    [x0, y0, x1, y1]
}

fn ink(s: &Session, x: i32, y: i32) -> f32 {
    let buf = photocraft_compose::flatten(&s.active().unwrap().doc);
    1.0 - buf.get(x, y)[0]
}

#[test]
fn a_stroke_is_a_filled_shape_that_light_pressure_thins() {
    let mut s = doc();
    let pts: Vec<_> = (0..=100).map(|i| json!([50.0 + i as f64, 100.0, if i < 50 { 1.0 } else { 0.1 }])).collect();
    let id = s.execute("vector.brush", json!({"points": pts, "size": 20, "pressure": 100, "color": "#000000"})).unwrap()["layer"].as_u64().unwrap();
    assert!(ink(&s, 70, 100) > 0.5, "the stroke is painted");
    assert!(ink(&s, 70, 107) > 0.5, "full pressure is wide");
    assert!(ink(&s, 130, 107) < 0.2, "light pressure is thin");
    let b = bounds(&s, id);
    assert!(b[0] < 50.0 && b[2] > 150.0, "round ends reach past the trace: {b:?}");
}

#[test]
fn a_stroke_crossing_itself_stays_filled() {
    let mut s = doc();
    // A loop that crosses itself at (100, 100).
    let pts: Vec<_> = (0..=200).map(|i| {
        let t = i as f64 / 200.0 * std::f64::consts::TAU;
        json!([100.0 + 60.0 * t.sin(), 100.0 + 30.0 * (2.0 * t).sin()])
    }).collect();
    s.execute("vector.brush", json!({"points": pts, "size": 12, "smoothness": 0, "color": "#000000"})).unwrap();
    assert!(ink(&s, 100, 100) > 0.5, "the crossing is painted");
}

#[test]
fn editing_a_stroke_redraws_it_and_follows_a_move() {
    let mut s = doc();
    let pts: Vec<_> = (0..=60).map(|i| json!([60.0 + i as f64, 80.0 + (i as f64 / 10.0).sin() * 5.0])).collect();
    let id = s.execute("vector.brush", json!({"points": pts, "size": 6})).unwrap()["layer"].as_u64().unwrap();
    s.execute("layer.select", json!({"layer": id})).unwrap();
    let before = bounds(&s, id);
    s.execute("vector.brushEdit", json!({"size": 30})).unwrap();
    let wider = bounds(&s, id);
    assert!(wider[3] - wider[1] > before[3] - before[1] + 10.0, "a bigger size is wider");
    // Moved as a whole, it keeps being a brush stroke, where it now is.
    s.execute("edit.transform", json!({"layers": [id], "matrix": [1, 0, 0, 1, 20, 30]})).unwrap();
    s.execute("vector.brushEdit", json!({"size": 10})).unwrap();
    let moved = bounds(&s, id);
    assert!(moved[1] > wider[1] + 20.0, "the trace followed the move: {moved:?} vs {wider:?}");
}

#[test]
fn bad_input_is_an_error() {
    let mut s = doc();
    for p in [json!({}), json!({"points": []}), json!({"points": [["a", 1]]}), json!({"points": [[1, 1]], "size": -3}), json!({"points": [[1, 1]], "into": 999})] {
        assert!(s.execute("vector.brush", p).is_err());
    }
    assert!(s.execute("vector.brushEdit", json!({"size": 10})).is_err(), "nothing selected");
    // A click makes a dot.
    assert!(s.execute("vector.brush", json!({"points": [[50, 50]]})).is_ok());
}
