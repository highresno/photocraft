//! fork(live-effects): Bevel & Emboss › Ignore Artboard Edges on real layers (UPSTREAM.md › Effects ignore
//! artboard edges): a shape cut off by the canvas gets no bevel along the canvas edge.

use photocraft_doc::LayerId;
use serde_json::json;

use crate::Session;

/// A grey square running past the canvas's left edge (x −60..60 of 120), with an inner glow, an inside stroke and an inner bevel,
/// on a pixel layer or (with `vector`) a shape inside a Vector layer.
fn setup(vector: bool, ignore: bool) -> Session {
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 120, "height": 80, "background": "white"})).unwrap();
    if vector {
        let id = LayerId(s.execute("shape.create", json!({"rect": [-60, 20, 120, 40], "fill": "#808080"})).unwrap()["layer"].as_u64().unwrap());
        s.edit("wrap", |doc, _| {
            crate::hr_vector_layer::adopt_loose(doc);
            Ok(())
        })
        .unwrap();
        let v = crate::hr_vector_layer::owner(&s.active().unwrap().doc, id).unwrap();
        s.execute("layer.select", json!({"layer": v.0})).unwrap();
    } else {
        s.execute("layer.new.layer", json!({})).unwrap();
        s.execute("select.rect", json!({"x": 0, "y": 20, "width": 60, "height": 40})).unwrap();
        s.execute("edit.fill", json!({"contents": "color", "color": "#808080"})).unwrap();
        s.execute("select.deselect", json!({})).unwrap();
    }
    // Magnus's layer: Inner Glow, an inside Stroke and Bevel & Emboss.
    s.execute("layer.layerStyle.innerGlow", json!({"size": 12, "opacity": 100, "color": "#ffffff", "ignoreCanvasEdges": ignore})).unwrap();
    s.execute("layer.layerStyle.stroke", json!({"size": 3, "position": "inside", "color": "#ff0000", "ignoreCanvasEdges": ignore})).unwrap();
    s.execute("layer.layerStyle.bevelEmboss", json!({"size": 10, "depth": 300, "ignoreCanvasEdges": ignore})).unwrap();
    // The app keeps effects in the layer's Effects list (its live stack).
    let _ = s.execute("layer.liveEffects.stackStyle", json!({}));
    s
}

fn lum(s: &Session, x: i32, y: i32) -> f32 {
    let p = photocraft_compose::flatten(&s.active().unwrap().doc).get(x, y);
    p[0] + p[1] + p[2]
}

fn check(vector: bool) {
    let on = setup(vector, true);
    let mid = lum(&on, 30, 40);
    assert!((lum(&on, 1, 40) - mid).abs() < 0.02, "no bevel at the canvas edge: {} vs {mid}", lum(&on, 1, 40));
    assert!((lum(&on, 58, 40) - mid).abs() > 0.05, "the real right edge is bevelled");
    let off = setup(vector, false);
    assert!((lum(&off, 1, 40) - lum(&off, 30, 40)).abs() > 0.05, "off: the canvas edge is bevelled as before");
}

#[test]
fn pixel_layer_ignores_the_canvas_edge() {
    check(false);
}

#[test]
fn vector_layer_ignores_the_canvas_edge() {
    check(true);
}
