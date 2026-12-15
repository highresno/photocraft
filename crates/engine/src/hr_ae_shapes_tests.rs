//! fork(smart-objects-io): tests for the After Effects shape plan.

use super::*;
use photocraft_doc::{Artboard, Color, ColorMode, Group, Rect, SampleType, Size, Subpath};
use serde_json::Value;

fn doc() -> Document {
    Document::new("Poster", Size::new(400, 300), ColorMode::Rgb, SampleType::U8)
}

fn shape(name: &str, path: Path, live: Option<LiveShape>) -> Layer {
    let sh = ShapeLayer { path, fill: Some(Fill::Solid(Color::rgba(1.0, 0.0, 0.0, 1.0))), live, ..Default::default() };
    Layer::new(name, LayerContent::Shape(sh))
}

fn group(name: &str, children: Vec<Layer>) -> Layer {
    Layer::new(name, LayerContent::Group(Group { children, expanded: true, artboard: None, frame_stroke: None }))
}

fn parse(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).expect("plan is JSON")
}

#[test]
fn vector_layer_is_one_layer_with_its_shapes_top_first() {
    let d = doc();
    let a = shape("Bottom", Path::new(vec![Subpath::polygon(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)])]), None);
    let b = shape("Top", Path::new(vec![Subpath::polygon(&[(20.0, 20.0), (30.0, 20.0), (30.0, 30.0)])]), None);
    let loose = shape("Loose", Path::new(vec![Subpath::polygon(&[(0.0, 0.0), (5.0, 0.0), (5.0, 5.0)])]), None);
    let layers = vec![group("Logo", vec![a, b]), loose];
    let p = parse(&plan(&d, &layers, &Board::of(&d, &[])));
    assert_eq!(p["format"], FORMAT);
    assert_eq!(p["artboard"]["width"], 400.0);
    let names: Vec<&str> = p["layers"].as_array().expect("layers").iter().map(|l| l["name"].as_str().unwrap_or("")).collect();
    assert_eq!(names, ["Loose", "Logo"]);
    let items = p["layers"][1]["items"].as_array().expect("items");
    assert_eq!(items[0]["name"], "Top");
    assert_eq!(items[1]["name"], "Bottom");
}

#[test]
fn coordinates_are_relative_to_the_artboard_and_tangents_to_their_anchor() {
    let mut d = doc();
    let mut k = Subpath::polygon(&[(110.0, 60.0), (120.0, 60.0), (120.0, 70.0)]);
    k.knots[0].out_ctrl.x = 115.0;
    let s = shape("S", Path::new(vec![k]), None);
    let mut board = group("Board 1", vec![s.clone()]);
    if let LayerContent::Group(g) = &mut board.content {
        g.artboard = Some(Artboard::new(Rect::from_xywh(100, 50, 200, 100)));
    }
    d.layers = vec![board];
    let b = Board::of(&d, &[0, 0]);
    assert_eq!(b.name, "Board 1");
    assert_eq!(b.rect, [100.0, 50.0, 200.0, 100.0]);
    let p = parse(&plan(&d, &[s], &b));
    let path = &p["layers"][0]["items"][0]["geometry"]["paths"][0];
    assert_eq!(path["vertices"][0], serde_json::json!([10.0, 10.0]));
    assert_eq!(path["outTangents"][0], serde_json::json!([5.0, 0.0]));
}

#[test]
fn live_rectangles_and_ellipses_stay_parametric_only_when_untouched() {
    let d = doc();
    let rect = shape("R", photocraft_vector::shapes::rect(10.0, 20.0, 30.0, 40.0), Some(LiveShape::Rect { rect: [10.0, 20.0, 30.0, 40.0], radii: [0.0; 4] }));
    let ell = shape("E", photocraft_vector::shapes::ellipse(0.0, 0.0, 50.0, 20.0), Some(LiveShape::Ellipse { rect: [0.0, 0.0, 50.0, 20.0] }));
    // Moved after drawing: the live rect no longer matches the path, so it goes as a path.
    let moved = shape("M", photocraft_vector::shapes::rect(15.0, 20.0, 30.0, 40.0), Some(LiveShape::Rect { rect: [10.0, 20.0, 30.0, 40.0], radii: [0.0; 4] }));
    let p = parse(&plan(&d, &[moved, ell, rect], &Board::of(&d, &[])));
    let g = |i: usize| p["layers"][i]["items"][0]["geometry"].clone();
    assert_eq!(g(0)["kind"], "rect");
    assert_eq!(g(0)["center"], serde_json::json!([25.0, 40.0]));
    assert_eq!(g(1)["kind"], "ellipse");
    assert_eq!(g(2)["kind"], "path");
}

#[test]
fn path_operations_are_merged_into_plain_outlines() {
    let d = doc();
    let outer = Subpath::polygon(&[(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)]);
    let mut hole = Subpath::polygon(&[(25.0, 25.0), (75.0, 25.0), (75.0, 75.0), (25.0, 75.0)]);
    hole.op = PathOp::Subtract;
    let p = parse(&plan(&d, &[shape("Frame", Path::new(vec![outer, hole]), None)], &Board::of(&d, &[])));
    let paths = p["layers"][0]["items"][0]["geometry"]["paths"].as_array().expect("paths");
    assert!(paths.len() >= 2, "outer edge and hole");
    assert!(p["layers"][0]["skipped"].as_array().expect("skipped").is_empty());
}

#[test]
fn gradients_strokes_and_skipped_effects() {
    let d = doc();
    let mut l = shape("G", photocraft_vector::shapes::rect(0.0, 0.0, 100.0, 50.0), None);
    if let LayerContent::Shape(sh) = &mut l.content {
        sh.fill = Some(Fill::Gradient {
            stops: vec![(0.0, Color::rgba(0.0, 0.0, 0.0, 1.0)), (1.0, Color::rgba(1.0, 1.0, 1.0, 1.0))],
            angle: 0.0,
            scale: 1.0,
            style: GradientStyle::Linear,
            reverse: false,
            opacity_stops: Vec::new(),
            midpoints: Vec::new(),
            offset: (0.0, 0.0),
            dither: false,
            align: true,
        });
        sh.stroke = Some(ShapeStroke { width: 4.0, align: StrokeAlign::Outside, dashes: vec![2.0, 1.0], ..Default::default() });
    }
    l.blend = BlendMode::Multiply;
    let p = parse(&plan(&d, &[l], &Board::of(&d, &[])));
    let it = &p["layers"][0]["items"][0];
    assert_eq!(it["fill"]["type"], "linear");
    // Same layout as SVG export (left edge to right edge, half a pixel in).
    let x = |k: &str, i: usize| it["fill"][k][i].as_f64().unwrap_or(f64::NAN);
    assert!((x("start", 0) - 0.0).abs() <= 0.5 && (x("end", 0) - 100.0).abs() <= 0.5);
    assert_eq!((x("start", 1), x("end", 1)), (25.0, 25.0));
    assert_eq!(it["fill"]["stops"].as_array().map(Vec::len), Some(2));
    assert_eq!(it["stroke"]["align"], "outside");
    assert_eq!(it["stroke"]["dashes"], serde_json::json!([8.0, 4.0]));
    assert_eq!(p["layers"][0]["skipped"], serde_json::json!(["Blend mode"]));
}

#[test]
fn hidden_and_paint_less_layers_are_left_out() {
    let d = doc();
    let mut hidden = shape("H", photocraft_vector::shapes::rect(0.0, 0.0, 1.0, 1.0), None);
    hidden.visible = false;
    let mut bare = shape("B", photocraft_vector::shapes::rect(0.0, 0.0, 1.0, 1.0), None);
    if let LayerContent::Shape(sh) = &mut bare.content {
        sh.fill = None;
    }
    let p = parse(&plan(&d, &[hidden, bare], &Board::of(&d, &[])));
    assert_eq!(p["layers"].as_array().map(Vec::len), Some(0));
}
