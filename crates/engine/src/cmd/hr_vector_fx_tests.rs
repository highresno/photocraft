//! fork: tests for live Symmetry and Offset Path (UPSTREAM.md › Live Symmetry and Offset Path).

use photocraft_doc::{LayerContent, LayerId};
use serde_json::json;

use super::{HIDDEN, is_generated};
use crate::Session;

/// A black square left of the middle, in its own Vector layer.
fn setup() -> (Session, LayerId, LayerId) {
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 200, "height": 200, "background": "white"})).unwrap();
    let id = LayerId(s.execute("shape.create", json!({"rect": [20, 80, 40, 40], "fill": "#000000"})).unwrap()["layer"].as_u64().unwrap());
    s.edit("wrap", |doc, _| {
        crate::hr_vector_layer::adopt_loose(doc);
        Ok(())
    })
    .unwrap();
    let v = crate::hr_vector_layer::owner(&s.active().unwrap().doc, id).unwrap();
    s.execute("layer.select", json!({"layer": id})).unwrap();
    (s, v, id)
}

fn dark(s: &Session, x: i32, y: i32) -> bool {
    let buf = photocraft_compose::flatten(&s.active().unwrap().doc);
    buf.get(x, y)[0] < 0.5
}

fn generated(s: &Session) -> usize {
    s.active().unwrap().doc.walk().into_iter().filter(|(_, _, l)| is_generated(l)).count()
}

#[test]
fn symmetry_mirrors_live_and_follows_edits() {
    let (mut s, v, id) = setup();
    assert!(dark(&s, 40, 100) && !dark(&s, 160, 100));
    s.execute("vector.effects", json!({"symmetry": {"mode": "vertical", "center": [100, 100]}})).unwrap();
    assert!(dark(&s, 40, 100) && dark(&s, 160, 100), "mirrored across x = 100");
    assert_eq!(generated(&s), 2, "the shape and its mirror image");
    assert_eq!(s.active().unwrap().doc.layer(id).unwrap().fill_opacity, HIDDEN);
    // Moving the source moves the mirror the other way.
    s.execute("layer.translate", json!({"layer": id, "dx": 0, "dy": 50})).unwrap();
    assert!(dark(&s, 160, 150) && !dark(&s, 160, 100), "the mirror followed the move");
    // A click on the mirror picks the drawn shape.
    let picked = s.execute("layer.pickAt", json!({"x": 160, "y": 150, "target": "group"})).unwrap()["layer"].as_u64();
    assert_eq!(picked, Some(id.0));
    // Radial with 4 copies.
    s.execute("vector.effects", json!({"layer": v.0, "symmetry": {"mode": "radial", "copies": 4}})).unwrap();
    assert_eq!(generated(&s), 4);
    // Removing it gives the shape its Fill back.
    s.execute("vector.effects", json!({"layer": v.0, "symmetry": null})).unwrap();
    assert_eq!(generated(&s), 0);
    assert_eq!(s.active().unwrap().doc.layer(id).unwrap().fill_opacity, 1.0);
    // Undo brings the effect back.
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(generated(&s), 4);
}

#[test]
fn weld_and_clip_make_one_shape_across_the_axis() {
    let (mut s, _, _) = setup();
    // The square spans 20..60; an axis at x = 50 cuts it: clip keeps the left part, weld joins.
    s.execute("vector.effects", json!({"symmetry": {"mode": "vertical", "center": [50, 100], "weld": true, "clip": true}})).unwrap();
    assert_eq!(generated(&s), 1, "welded into one");
    assert!(dark(&s, 25, 100) && dark(&s, 75, 100), "both sides");
    assert!(!dark(&s, 85, 100), "clipped at the axis: the mirror ends at 80");
}

#[test]
fn offset_grows_and_shrinks_and_works_with_symmetry() {
    let (mut s, _, _) = setup();
    s.execute("vector.effects", json!({"offset": {"distance": 8}})).unwrap();
    assert!(dark(&s, 15, 100), "grown past the edge at 20");
    s.execute("vector.effects", json!({"offset": {"inside": true}})).unwrap();
    assert!(!dark(&s, 23, 100) && dark(&s, 40, 100), "shrunk inside");
    s.execute("vector.effects", json!({"offset": {"inside": false}, "symmetry": {"center": [100, 100]}})).unwrap();
    assert!(dark(&s, 185, 100), "the grown mirror image");
}

#[test]
fn expand_keeps_the_result_as_plain_shapes() {
    let (mut s, v, id) = setup();
    s.execute("vector.effects", json!({"symmetry": {"mode": "both", "center": [100, 100]}})).unwrap();
    s.execute("vector.effects", json!({"layer": v.0, "expand": true})).unwrap();
    let doc = &s.active().unwrap().doc;
    assert!(doc.layer(id).is_none(), "the drawn shape is gone");
    let shapes = doc.walk().into_iter().filter(|(_, _, l)| matches!(l.content, LayerContent::Shape(_))).count();
    assert_eq!(shapes, 4);
    assert_eq!(generated(&s), 0);
    assert!(dark(&s, 160, 100) && dark(&s, 40, 100));
}

#[test]
fn bad_params_are_errors() {
    let (mut s, _, _) = setup();
    for p in [
        json!({"symmetry": 3}),
        json!({"symmetry": {"mode": "spiral"}}),
        json!({"symmetry": {"copies": 99}}),
        json!({"symmetry": {"center": [1e300, 0]}}),
        json!({"offset": {"distance": -1}}),
        json!({"offset": {"join": "zigzag"}}),
        json!({"expand": true}),
        json!({"layer": "x"}),
    ] {
        assert!(s.execute("vector.effects", p.clone()).is_err(), "{p}");
    }
}

/// A source's own Fill opacity goes to its results, a Fill set by hand later is taken up (the
/// source does not show twice), and removing the effect gives the source that Fill back.
#[test]
fn a_sources_own_fill_is_kept() {
    let (mut s, v, id) = setup();
    let set_fill = |s: &mut Session, f: f32| {
        s.edit("fill", |doc, _| {
            doc.layer_mut(id).unwrap().fill_opacity = f;
            Ok(())
        })
        .unwrap();
    };
    set_fill(&mut s, 0.5);
    s.execute("vector.effects", json!({"symmetry": {"mode": "vertical", "center": [100, 100]}})).unwrap();
    let fills = |s: &Session| -> Vec<f32> { s.active().unwrap().doc.walk().into_iter().filter(|(_, _, l)| is_generated(l)).map(|(_, _, l)| l.fill_opacity).collect() };
    assert!(fills(&s).iter().all(|f| (*f - 0.5).abs() < 1e-6), "{:?}", fills(&s));
    set_fill(&mut s, 0.25);
    assert_eq!(s.active().unwrap().doc.layer(id).unwrap().fill_opacity, HIDDEN, "hidden again");
    assert!(fills(&s).iter().all(|f| (*f - 0.25).abs() < 1e-6), "{:?}", fills(&s));
    s.execute("vector.effects", json!({"layer": v.0, "symmetry": null})).unwrap();
    assert!((s.active().unwrap().doc.layer(id).unwrap().fill_opacity - 0.25).abs() < 1e-6);
}
