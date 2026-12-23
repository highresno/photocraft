//! fork(vector-tools): the Width tool's engine side (UPSTREAM.md › Width tool).

use photocraft_doc::{LayerContent, LayerId, ShapeLayer};
use serde_json::{Value, json};

use crate::Session;

fn session() -> Session {
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 300, "height": 200, "background": "white"})).unwrap();
    s
}

fn line(s: &mut Session, pts: &[[f64; 2]], stroke: Value) -> u64 {
    let knots: Vec<Value> = pts.iter().map(|p| json!({"anchor": p})).collect();
    let path = json!({"subpaths": [{"closed": false, "knots": knots}]});
    let id = s.execute("shape.create", json!({"kind": "path", "path": path, "fill": null, "stroke": stroke})).unwrap()["layer"].as_u64().unwrap();
    s.execute("layer.select", json!({"layer": id})).unwrap();
    id
}

fn shape(s: &Session, id: u64) -> ShapeLayer {
    match &s.active().unwrap().doc.layer(LayerId(id)).unwrap().content {
        LayerContent::Shape(sh) => sh.clone(),
        _ => panic!("not a shape"),
    }
}

fn ink(s: &Session, x: i32, y: i32) -> bool {
    photocraft_compose::flatten(&s.active().unwrap().doc).get(x, y)[0] < 0.5
}

const LENS: &str = "lens";

#[test]
fn widths_draw_undo_and_reset_and_bad_ones_are_refused() {
    let mut s = session();
    let id = line(&mut s, &[[20.0, 100.0], [220.0, 100.0]], json!({"width": 40, "color": "#000000", "widths": LENS}));
    assert!(ink(&s, 120, 85) && !ink(&s, 25, 85));
    s.execute("shape.edit", json!({"layer": id, "stroke": {"widths": "uniform"}})).unwrap();
    assert!(ink(&s, 25, 85) && shape(&s, id).stroke.unwrap().widths.is_empty());
    s.execute("edit.undo", json!({})).unwrap();
    assert!(!ink(&s, 25, 85));
    // Weight scales it all; the shape stays.
    s.execute("shape.edit", json!({"layer": id, "stroke": {"width": 80}})).unwrap();
    assert!(ink(&s, 120, 65) && !ink(&s, 22, 80));
    for bad in [json!("nope"), json!(3), json!([[{"t": 2.0}]]), json!([[{"t": 0.5, "left": -1.0}]]), json!([[{"t": "x"}]]), json!([{"t": 0.5}])] {
        assert!(s.execute("shape.edit", json!({"layer": id, "stroke": {"widths": bad}})).is_err(), "{bad}");
    }
}

#[test]
fn points_stay_put_through_edits_and_cuts() {
    let mut s = session();
    let id = line(&mut s, &[[20.0, 100.0], [120.0, 100.0], [220.0, 100.0]], json!({"width": 4, "color": "#000000"}));
    let at = |t: f64, w: f64| json!({"t": t, "left": w, "right": w});
    s.execute("shape.edit", json!({"layer": id, "stroke": {"widths": [[at(0.0, 1.0), at(0.25, 10.0), at(0.5, 1.0), at(1.0, 1.0)]]}})).unwrap();
    assert!(ink(&s, 70, 85));
    s.execute("path.moveAnchors", json!({"name": "layer", "layer": id, "anchors": [[0, 2]], "move": [60, 80]})).unwrap();
    assert!(ink(&s, 70, 85));
    s.execute("path.cut", json!({"name": "layer", "layer": id, "subpath": 0, "knot": 1})).unwrap();
    let st = shape(&s, id);
    assert_eq!((st.path.subpaths.len(), st.stroke.unwrap().widths.len()), (2, 2));
    assert!(ink(&s, 70, 85));
}

#[test]
fn the_eraser_and_join_keep_each_part_as_wide_as_it_was() {
    let mut s = session();
    let id = line(&mut s, &[[20.0, 100.0], [220.0, 100.0]], json!({"width": 40, "color": "#000000", "widths": "taperEnd"}));
    let r = s.execute("vector.erase", json!({"points": [[120, 20], [120, 180]], "size": 10})).unwrap();
    assert_eq!(r["layers"].as_array().unwrap().len(), 2);
    assert!(ink(&s, 30, 84) && !ink(&s, 200, 92) && ink(&s, 130, 94));
    let mut s = session();
    let a = line(&mut s, &[[20.0, 100.0], [100.0, 100.0]], json!({"width": 10, "color": "#000000", "widths": "taperStart"}));
    let b = line(&mut s, &[[150.0, 100.0], [250.0, 100.0]], json!({"width": 40, "color": "#000000"}));
    let path = s.execute("path.info", json!({"name": "layer", "layer": b})).unwrap()["path"].clone();
    s.execute("path.join", json!({"name": "layer", "layer": a, "anchors": [[0, 1], [1, 0]], "append": path, "appendLayer": b})).unwrap();
    s.execute("layer.delete", json!({"layer": b})).unwrap();
    assert!(ink(&s, 200, 84) && !ink(&s, 60, 92) && id > 0);
}

#[test]
fn effects_use_the_drawn_width_and_a_line_becomes_a_stroke() {
    let mut s = session();
    let id = s.execute("shape.create", json!({"kind": "line", "from": [20, 100], "to": [220, 100], "weight": 6, "fill": "#000000"})).unwrap()["layer"].as_u64().unwrap();
    assert!(s.execute("vector.lineToStroke", json!({"layer": 999_999})).is_err());
    s.execute("vector.lineToStroke", json!({"layer": id})).unwrap();
    assert!(s.execute("vector.lineToStroke", json!({"layer": id})).is_err());
    let sh = shape(&s, id);
    assert!(sh.fill.is_none() && sh.stroke.as_ref().unwrap().width == 6.0 && ink(&s, 120, 101));
    s.execute("shape.edit", json!({"layer": id, "stroke": {"width": 40, "widths": LENS}})).unwrap();
    let sh = shape(&s, id);
    let pd = super::path_data(&sh.path);
    let area = super::area(sh.stroke.as_ref().unwrap(), &sh.path, &pd).unwrap();
    let b = area.bounds().unwrap();
    assert!((b.height() - 40.0).abs() < 0.5, "{b:?}");
}
