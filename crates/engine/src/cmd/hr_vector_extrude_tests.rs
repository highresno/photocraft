//! fork(vector-effects): tests of Extrude's vector sides.

use super::*;
use photocraft_algo::hr_looks::extrude::Kind;
use serde_json::json;

fn square(x: f64, y: f64, side: f64) -> PathData {
    let p = |x: f64, y: f64| Anchor::corner(Point::new(x, y));
    PathData::single(SubPath::new(vec![p(x, y), p(x + side, y), p(x + side, y + side), p(x, y + side)], true))
}

fn colour_at(sides: &Sides, x: i32, y: i32) -> Option<[f32; 3]> {
    // The topmost shape there.
    sides.shapes.iter().rev().find_map(|s| {
        let c = s.cache.as_ref()?;
        let px = c.read_region(photocraft_geom::Rect::new(x, y, x + 1, y + 1));
        let v = photocraft_raster::to_rgba(&c.format(), px.get(..c.format().channels())?);
        (v[3] > 0.99).then_some([v[0], v[1], v[2]])
    })
}

fn doc() -> Document {
    Document::new("t", photocraft_doc::Size::new(200, 200), photocraft_color::ColorMode::Rgb, photocraft_color::SampleType::U8)
}

#[test]
fn a_square_gets_two_sides_lit_differently() {
    let s = Settings { depth: 40.0, light: 90.0, ..Settings::default() };
    let sweep = s.sweep(photocraft_geom::Rect::new(0, 0, 200, 200));
    let out = sides(&doc(), &[(square(20.0, 20.0, 50.0), Some([0.6; 3]))], &s, &sweep).unwrap();
    assert_eq!(out.shapes.len(), 2);
    let (right, below) = (colour_at(&out, 80, 70).unwrap(), colour_at(&out, 70, 80).unwrap());
    assert!(below[0] < right[0] && right[0] < 0.6, "{below:?} {right:?}");
    assert_eq!(colour_at(&out, 15, 15), None);
    assert!(po::area(&out.area, vectorcraft_geom::FillRule::NonZero) > 2000.0);
}

#[test]
fn the_nearer_shape_s_side_hides_the_one_behind_it() {
    // Two squares in the way of the depth, red behind blue: where both sides pass, blue's shows.
    let s = Settings { angle: 0.0, depth: 120.0, shading: 0.0, darken: 0.0, ..Settings::default() };
    let sweep = s.sweep(photocraft_geom::Rect::new(0, 0, 200, 200));
    let fronts = [(square(10.0, 20.0, 40.0), Some([1.0, 0.0, 0.0])), (square(70.0, 20.0, 40.0), Some([0.0, 0.0, 1.0]))];
    for list in [fronts.to_vec(), fronts.iter().rev().cloned().collect()] {
        let out = sides(&doc(), &list, &s, &sweep).unwrap();
        assert_eq!(colour_at(&out, 60, 40), Some([1.0, 0.0, 0.0]), "between them");
        assert_eq!(colour_at(&out, 140, 40), Some([0.0, 0.0, 1.0]), "past both");
    }
}

#[test]
fn the_sides_meet_at_a_vanishing_point() {
    let s = Settings { kind: Kind::VanishingPoint, point: [0.5, 0.9], point_depth: 60.0, ..Settings::default() };
    let sweep = s.sweep(photocraft_geom::Rect::new(0, 0, 200, 200));
    let out = sides(&doc(), &[(square(75.0, 20.0, 50.0), Some([0.6; 3]))], &s, &sweep).unwrap();
    assert!(colour_at(&out, 100, 100).is_some());
    assert_eq!(colour_at(&out, 80, 130), None, "narrower toward the point");
}

#[test]
fn a_vector_layer_gets_its_sides_as_shapes_and_loses_them_again() {
    let mut s = crate::Session::new();
    s.execute("file.new", json!({"width": 300, "height": 300, "background": "transparent"})).unwrap();
    let made = s.execute("shape.create", json!({"rect": [50, 50, 80, 80], "fill": "#808080"})).unwrap();
    let shape = photocraft_doc::LayerId(made["layer"].as_u64().unwrap());
    s.edit("wrap", |doc, _| {
        crate::hr_vector_layer::adopt_loose(doc);
        Ok(())
    })
    .unwrap();
    let v = crate::hr_vector_layer::owner(&s.active().unwrap().doc, shape).unwrap();
    s.execute("layer.select", json!({"layer": v.0})).unwrap();
    s.execute(EXTRUDE_STAGE, json!({"depth": 30, "angle": -45})).unwrap();
    let made = |s: &crate::Session| s.active().unwrap().doc.walk().into_iter().filter(|(_, _, l)| l.name == "Extrude (Effect)").count();
    assert_eq!(made(&s), 1, "one group of sides");
    s.execute("layer.smartFilter.setParams", json!({"layer": v.0, "index": 0, "params": {"depth": 30, "angle": -45, "fade": 50}})).unwrap();
    assert_eq!(made(&s), 0, "a fading side is pixels");
}

#[test]
fn a_vanishing_point_stays_put_in_the_sharp_view() {
    let mut s = crate::Session::new();
    s.execute("file.new", json!({"width": 300, "height": 300, "background": "white"})).unwrap();
    s.execute("type.create", json!({"x": 60, "y": 120, "text": "HI", "size": 90, "color": "#3060c0"})).unwrap();
    let p = json!({"type": "vanishingPoint", "pointX": 0.9, "pointY": 0.95, "pointDepth": 60, "shading": 0});
    s.execute(EXTRUDE_STAGE, p).unwrap();
    let doc = &s.active().unwrap().doc;
    let r = photocraft_geom::Rect::new(100, 80, 280, 280);
    let (whole, view) = (photocraft_compose::flatten(doc), crate::hr_sharp_view::sharp_view(doc, r, 2).unwrap());
    let (mut dark, mut off) = (0, 0);
    for y in (r.y0..r.y1).step_by(2) {
        for x in (r.x0..r.x1).step_by(2) {
            let (a, b) = (whole.get(x, y), view.get((x - r.x0) * 2, (y - r.y0) * 2));
            dark += usize::from(a[0] < 0.9);
            off += usize::from((a[0] - b[0]).abs() > 0.25);
        }
    }
    assert!(dark > 500, "the depth shows: {dark}");
    assert!(off * 12 < dark, "{off} of {dark} differ");
}

#[test]
fn the_vanishing_point_follows_a_scaled_vector_layer() {
    let mut s = crate::Session::new();
    s.execute("file.new", json!({"width": 400, "height": 400, "background": "transparent"})).unwrap();
    let made = s.execute("shape.create", json!({"rect": [50, 50, 80, 80], "fill": "#808080"})).unwrap();
    let shape = photocraft_doc::LayerId(made["layer"].as_u64().unwrap());
    s.edit("wrap", |doc, _| {
        crate::hr_vector_layer::adopt_loose(doc);
        Ok(())
    })
    .unwrap();
    let v = crate::hr_vector_layer::owner(&s.active().unwrap().doc, shape).unwrap();
    s.execute("layer.select", json!({"layer": v.0})).unwrap();
    s.execute(EXTRUDE_STAGE, json!({"type": "vanishingPoint", "pointX": 0.5, "pointY": 0.4, "pointDepth": 50})).unwrap();
    s.execute("edit.transform", json!({"layer": v.0, "matrix": [2.0, 0.0, 0.0, 2.0, -50.0, -50.0]})).unwrap();
    let p = &s.active().unwrap().doc.layer(v).unwrap().filter_stack().unwrap().smart_filters[0].params;
    let at = [p["pointX"].as_f64().unwrap(), p["pointY"].as_f64().unwrap()];
    assert!((at[0] - 0.875).abs() < 0.02 && (at[1] - 0.675).abs() < 0.02, "{at:?}");
}
