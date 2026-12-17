//! fork(vector-effects): tests for the more live vector effects (UPSTREAM.md › More live vector effects).

use photocraft_doc::LayerId;
use serde_json::{Value, json};
use vectorcraft_geom::{FillRule, PathData, Point, SubPath};
use vectorcraft_pathops as po;

use super::paths::{cubics, len};
use super::*;
use crate::Session;

fn square(x: f64, y: f64, w: f64) -> PathData {
    PathData::new(vec![SubPath::polyline(&[Point::new(x, y), Point::new(x + w, y), Point::new(x + w, y + w), Point::new(x, y + w)], true)])
}

fn area(g: &PathData) -> f64 {
    po::try_area(g, FillRule::NonZero).unwrap_or(0.0).abs()
}

fn fx(command: &str, params: Value) -> Fx {
    parse(command, &params).unwrap()
}

#[test]
fn trim_keeps_the_part_asked_for_and_wraps() {
    let g = square(0.0, 0.0, 100.0);
    let half = one(&fx(TRIM, json!({"start": 0, "end": 50})), &g);
    let l: f64 = half.subpaths.iter().flat_map(cubics).map(|c| len(&c)).sum();
    assert!((l - 200.0).abs() < 1.0, "half of 400 px, got {l}");
    // Offset past the start of a closed path: still one piece.
    let wrapped = one(&fx(TRIM, json!({"start": 0, "end": 50, "offset": 75})), &g);
    assert_eq!(wrapped.subpaths.len(), 1);
    assert!(one(&fx(TRIM, json!({"start": 30, "end": 30})), &g).is_empty());
}

#[test]
fn path_effects_change_the_outline_but_stay_near_it() {
    let g = square(0.0, 0.0, 100.0);
    for (cmd, p) in [
        (ROUGHEN, json!({"size": 5})),
        (WAVE, json!({"size": 5})),
        (WAVE, json!({"size": 5, "smooth": true})),
        (ROUND, json!({"radius": 20})),
        (PUCKER, json!({"amount": -60})),
        (PUCKER, json!({"amount": 60})),
        (TWIST, json!({"angle": 90})),
    ] {
        let out = one(&fx(cmd, p.clone()), &g);
        let b = bounds(&out).unwrap();
        assert!(out != g, "{cmd} {p} changed nothing");
        assert!(b[0] > -80.0 && b[2] < 180.0, "{cmd} {p} went far: {b:?}");
        assert!(area(&out) > 1000.0, "{cmd} {p} lost the shape");
    }
    let round = one(&fx(ROUND, json!({"radius": 20})), &g);
    assert!(area(&round) < 10_000.0 - 50.0, "corners cut");
}

#[test]
fn lattice_moves_with_its_points_and_bends_straight_sides() {
    let g = square(0.0, 0.0, 100.0);
    let mut l = lattice_safe(Lattice { cols: 2, rows: 2, rect: [0.0, 0.0, 100.0, 100.0], ..Lattice::default() });
    assert_eq!(l.points.len(), 9);
    assert!(!Fx::Lattice(l.clone()).does_something());
    // The middle point of the top row up 30 px: the top side arches up, the bottom stays.
    l.points[1] = [0.0, -30.0];
    for mode in ["smooth", "linear"] {
        l.mode = mode.into();
        let out = one(&Fx::Lattice(l.clone()), &g);
        let b = bounds(&out).unwrap();
        assert!(b[1] < -25.0 && b[3] > 99.0 && b[3] < 101.0, "{mode}: {b:?}");
        assert!(out.subpaths[0].anchors.len() > 4, "{mode}: the sides got points to bend");
    }
    // A preset and a finer grid that bends the same.
    let arc = Lattice { points: lattice_preset(&l, "arc", 0.5), ..l.clone() };
    assert!(Fx::Lattice(arc.clone()).does_something());
    let finer = Lattice { cols: 4, rows: 4, points: lattice_resampled(&arc, 4, 4), ..arc.clone() };
    let (a, b) = (lattice_point(&arc, [50.0, 0.0]), lattice_point(&finer, [50.0, 0.0]));
    assert!((a[1] - b[1]).abs() < 1.0, "{a:?} vs {b:?}");
}

#[test]
fn repeat_makes_copies_round_a_circle_and_in_a_grid() {
    let g = square(0.0, 0.0, 10.0);
    let radial = apply(&fx(REPEAT, json!({"count": 4, "radius": 50, "center": [5, 5]})), vec![g.clone()], true, None);
    assert_eq!(radial.len(), 4);
    let opposite = bounds(&radial[2]).unwrap();
    assert!((opposite[1] - 100.0).abs() < 1.0, "the copy across the circle: {opposite:?}");
    let grid = apply(&fx(REPEAT, json!({"mode": "grid", "cols": 3, "rows": 2, "spacing": [20, 20]})), vec![g], true, None);
    assert_eq!(grid.len(), 6);
}

#[test]
fn fills_stay_inside_the_shape() {
    let g = square(0.0, 0.0, 100.0);
    for (cmd, p) in [(HALFTONE, json!({})), (HALFTONE, json!({"pattern": "diamonds", "ramp": "radial"})), (LINES, json!({"wave": 4})), (SCRIBBLE, json!({}))] {
        let out = apply(&fx(cmd, p.clone()), vec![g.clone()], true, None);
        let out = &out[0];
        let b = bounds(out).unwrap();
        assert!(b[0] >= -0.5 && b[1] >= -0.5 && b[2] <= 100.5 && b[3] <= 100.5, "{cmd} {p}: {b:?}");
        let a = area(out);
        assert!(a > 500.0 && a < 9_900.0, "{cmd} {p}: a pattern, area {a}");
        assert!(out.subpaths.len() > 3, "{cmd} {p}: many pieces");
    }
    // Not on outlines.
    assert_eq!(apply(&fx(HALFTONE, json!({})), vec![g.clone()], false, None), vec![g]);
}

#[test]
fn hostile_settings_are_made_safe() {
    for cmd in COMMANDS {
        for p in [json!(null), json!({"size": 1e308, "radius": -1, "cols": 0, "points": [[1e300, 0]], "spacing": 0, "count": 100000}), json!({"start": "x"})] {
            let f = parse(cmd, &p).unwrap();
            let _ = apply(&f, vec![square(0.0, 0.0, 50.0)], true, None);
        }
    }
}

/// A black square in its own Vector layer.
fn setup() -> (Session, LayerId) {
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 200, "height": 200, "background": "white"})).unwrap();
    let id = LayerId(s.execute("shape.create", json!({"rect": [60, 60, 80, 80], "fill": "#000000"})).unwrap()["layer"].as_u64().unwrap());
    s.edit("wrap", |doc, _| {
        crate::hr_vector_layer::adopt_loose(doc);
        Ok(())
    })
    .unwrap();
    // The Vector layer selected: effects go on the whole layer.
    let v = crate::hr_vector_layer::owner(&s.active().unwrap().doc, id).unwrap();
    s.execute("layer.select", json!({"layer": v.0})).unwrap();
    (s, id)
}

fn dark(s: &Session, x: i32, y: i32) -> bool {
    let buf = photocraft_compose::flatten(&s.active().unwrap().doc);
    buf.get(x, y)[0] < 0.5
}

#[test]
fn commands_add_live_stages_that_follow_their_settings() {
    let (mut s, _) = setup();
    let r = s.execute(LATTICE, json!({})).unwrap();
    let (v, index) = (r["layer"].as_u64().unwrap(), r["index"].as_u64().unwrap());
    let stage = s.active().unwrap().doc.layer(LayerId(v)).unwrap().effects.live.as_ref().unwrap().smart_filters[index as usize].clone();
    assert_eq!(stage.params["rect"], json!([60.0, 60.0, 140.0, 140.0]), "the grid starts round the shapes");
    assert!(dark(&s, 100, 100) && !dark(&s, 100, 40));
    // Pull the top row up.
    let mut points = vec![[0.0, 0.0]; 16];
    for p in points.iter_mut().take(4) {
        *p = [0.0, -30.0];
    }
    s.execute("layer.smartFilter.setParams", json!({"layer": v, "index": index, "params": {"points": points}})).unwrap();
    assert!(dark(&s, 100, 40), "the top moved up");
    // Repeat on top.
    s.execute(REPEAT, json!({"mode": "grid", "cols": 2, "rows": 1, "spacing": [0, 0]})).unwrap();
    s.execute("layer.smartFilter.setParams", json!({"layer": v, "index": index + 1, "params": {"spacing": [-50, 0]}})).unwrap();
    assert!(dark(&s, 30, 100), "a copy to the left");
}

/// Shapes `rects` (x, y, w, h, colour) in one Vector layer, the first at the bottom.
fn layer_of(rects: &[([i32; 4], &str)]) -> (Session, LayerId, Vec<LayerId>) {
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 200, "height": 200, "background": "white"})).unwrap();
    let ids: Vec<LayerId> =
        rects.iter().map(|(r, c)| LayerId(s.execute("shape.create", json!({"rect": r, "fill": c})).unwrap()["layer"].as_u64().unwrap())).collect();
    let mut v = LayerId(0);
    s.edit("wrap", |doc, _| {
        let mut layer = crate::hr_vector_layer::new_layer("Vector 1");
        v = layer.id;
        let kids = layer.children_mut().unwrap();
        for id in &ids {
            kids.push(doc.remove(*id).unwrap());
        }
        doc.layers.push(layer);
        Ok(())
    })
    .unwrap();
    // The Vector layer selected: effects go on the whole layer.
    s.execute("layer.select", json!({"layer": v.0})).unwrap();
    (s, v, ids)
}

fn pixel(s: &Session, x: i32, y: i32) -> [f32; 3] {
    let buf = photocraft_compose::flatten(&s.active().unwrap().doc);
    let p = buf.get(x, y);
    [p[0], p[1], p[2]]
}

#[test]
fn blend_steps_between_shapes_shape_and_colour() {
    let (mut s, _, _) = layer_of(&[([10, 80, 30, 30], "#ff0000"), ([160, 70, 30, 50], "#0000ff")]);
    assert_eq!(pixel(&s, 100, 95), [1.0, 1.0, 1.0]);
    s.execute(BLEND, json!({"steps": 4})).unwrap();
    let mid = pixel(&s, 100, 95);
    assert!(mid[0] > 0.2 && mid[2] > 0.2 && mid[1] < 0.1, "a red-blue step in the middle: {mid:?}");
    // Still the originals at the ends.
    assert!(pixel(&s, 20, 95)[0] > 0.9 && pixel(&s, 175, 95)[2] > 0.9);
}

#[test]
fn repeat_along_the_top_shape() {
    // A small square at the bottom; a long thin bar on top is the path.
    let (mut s, _, ids) = layer_of(&[([10, 10, 10, 10], "#000000"), ([20, 150, 160, 2], "#000000")]);
    s.execute(REPEAT, json!({"mode": "path", "count": 5, "rotate": false})).unwrap();
    assert!(pixel(&s, 15, 15)[0] > 0.9, "the square moved onto the path");
    let on: usize = (0..200).filter(|x| pixel(&s, *x, 151)[0] < 0.5).count();
    assert!(on > 20, "copies along y = 151: {on} dark px");
    // The guide only guides: the bar itself is hidden away from the copies.
    let doc = &s.active().unwrap().doc;
    assert_eq!(doc.layer(ids[1]).unwrap().fill_opacity, super::super::HIDDEN);
}

fn path_of(s: &Session, id: LayerId) -> Option<photocraft_doc::Path> {
    match &s.active().unwrap().doc.layer(id)?.content {
        photocraft_doc::LayerContent::Shape(sh) => Some(sh.path.clone()),
        _ => None,
    }
}

#[test]
fn effects_leave_the_drawn_shape_alone_until_applied() {
    let (mut s, id) = setup();
    let drawn = path_of(&s, id).unwrap();
    for (cmd, p) in [(TWIST, json!({"angle": 90})), (ROUGHEN, json!({})), (LATTICE, json!({})), (REPEAT, json!({"mode": "grid", "cols": 2, "rows": 1, "spacing": [-50, 0]}))] {
        s.execute(cmd, p).unwrap();
    }
    assert_eq!(path_of(&s, id).unwrap(), drawn, "the drawn shape keeps its points");
    let v = crate::hr_vector_layer::owner(&s.active().unwrap().doc, id).unwrap();
    let stages = |s: &Session| s.active().unwrap().doc.layer(v).unwrap().effects.live.as_ref().map_or(0, |sm| sm.smart_filters.len());
    assert_eq!(stages(&s), 4);
    // Apply Roughen (index 1): Twist and Roughen are baked, Lattice and Repeat stay live.
    s.execute("vector.effects", json!({"layer": v.0, "apply": 1})).unwrap();
    assert_eq!(stages(&s), 2);
    assert!(path_of(&s, id).is_none(), "the drawn shape became its result");
    let doc = &s.active().unwrap().doc;
    let baked = super::super::sources(doc.layer(v).unwrap());
    assert_eq!(baked.len(), 1, "one baked shape");
    assert!(generated_count(&s) >= 2, "Repeat still live on it");
    // Undo brings the drawn shape back untouched.
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(path_of(&s, id).unwrap(), drawn);
    assert!(s.execute("vector.effects", json!({"layer": v.0, "apply": 99})).is_err());
}

fn generated_count(s: &Session) -> usize {
    s.active().unwrap().doc.walk().into_iter().filter(|(_, _, l)| super::super::is_generated(l)).count()
}

#[test]
fn stroke_on_a_vector_layer_is_a_vector_stroke_and_applies() {
    use photocraft_doc::{Effect, FxCommon, FxPaint, SmartFilter, SmartObject, StrokeFx, StrokePosition};
    let (mut s, id) = setup();
    let v = crate::hr_vector_layer::owner(&s.active().unwrap().doc, id).unwrap();
    let fx = Effect::Stroke(StrokeFx {
        common: FxCommon::new(photocraft_color::BlendMode::Normal, 1.0),
        size: 6.0,
        position: StrokePosition::Outside,
        paint: FxPaint::Color(photocraft_color::Color::rgb(1.0, 0.0, 0.0)),
        overprint: false,
    });
    s.edit("stroke", |doc, _| {
        let l = doc.layer_mut(v).unwrap();
        l.effects.enabled = true;
        let sm = l.effects.live.get_or_insert_with(|| Box::new(SmartObject::live()));
        sm.smart_filters.push(SmartFilter {
            command: photocraft_doc::STYLE_STAGE.into(),
            params: json!({"fx": serde_json::to_value(&fx).unwrap()}),
            blend: photocraft_color::BlendMode::Normal,
            opacity: 1.0,
            visible: true,
        });
        Ok(())
    })
    .unwrap();
    let doc = &s.active().unwrap().doc;
    let l = doc.layer(v).unwrap();
    assert!(photocraft_doc::is_vector_filter(&l.effects.live.as_ref().unwrap().smart_filters[0]), "marked as drawn in vectors");
    assert!(l.live_view().is_none(), "no pixel render of the layer");
    let red = pixel(&s, 57, 100);
    assert!(red[0] > 0.8 && red[1] < 0.2, "a red stroke outside the square: {red:?}");
    // Apply All Effects: the stroke becomes a plain shape, the layer stays vectors.
    s.execute("layer.effects.applyAll", json!({"layer": v.0})).unwrap();
    let doc = &s.active().unwrap().doc;
    assert!(crate::hr_vector_layer::is_vector_layer(doc.layer(v).unwrap()));
    assert_eq!(generated_count(&s), 0);
    assert!(pixel(&s, 57, 100)[0] > 0.8);
    assert!(doc.layer(v).unwrap().children().unwrap().iter().any(|c| matches!(&c.content, photocraft_doc::LayerContent::Shape(sh) if sh.stroke.is_some() && sh.fill.is_none())));
}

#[test]
fn trim_runs_over_all_shapes_unless_each_on_its_own() {
    let (mut s, v, _) = layer_of(&[([20, 80, 40, 40], "#000000"), ([140, 80, 40, 40], "#000000")]);
    // Half of the run of both squares: the whole first one, none of the second.
    s.execute(TRIM, json!({"end": 50})).unwrap();
    assert_eq!(generated_count(&s), 1);
    // Each on its own: half of each.
    s.execute("layer.smartFilter.setParams", json!({"layer": v.0, "index": 0, "params": {"individually": true}})).unwrap();
    assert_eq!(generated_count(&s), 2);
    // A filled square cut open is drawn as a line, not filled shut: its middle stays white.
    assert!(pixel(&s, 40, 100)[0] > 0.9, "the cut square is not filled");
}

#[test]
fn a_fill_pattern_can_leave_the_fill_alone() {
    let (mut s, v, _) = layer_of(&[([40, 40, 120, 120], "#000000")]);
    s.execute(LINES, json!({"spacing": 10})).unwrap();
    let lines_only = generated_count(&s);
    assert!(lines_only >= 1);
    // Fill off (and no stroke): the fill is drawn whole.
    s.execute("layer.smartFilter.setParams", json!({"layer": v.0, "index": 0, "params": {"fill": false, "stroke": true}})).unwrap();
    for (x, y) in [(60, 60), (100, 100), (130, 70)] {
        assert!(pixel(&s, x, y)[0] < 0.1, "the fill is whole at {x},{y}");
    }
}

#[test]
fn an_effect_on_one_shape_changes_only_that_shape_and_applies_to_it_alone() {
    let (mut s, v, ids) = layer_of(&[([20, 80, 40, 40], "#000000"), ([140, 80, 40, 40], "#000000")]);
    // The second shape selected: Repeat goes on it alone.
    s.execute("layer.select", json!({"layer": ids[1].0})).unwrap();
    let r = s.execute(REPEAT, json!({"mode": "grid", "cols": 1, "rows": 2, "spacing": [0, -60]})).unwrap();
    assert_eq!(r["layer"].as_u64(), Some(ids[1].0), "on the shape, not the layer");
    assert!(pixel(&s, 160, 40)[0] < 0.1, "the shape's copy above it");
    assert!(pixel(&s, 40, 40)[0] > 0.9, "the other shape has no copy");
    // Symmetry still goes on the layer.
    let r = s.execute("vector.fx.symmetry", json!({"center": [100, 100]})).unwrap();
    assert_eq!(r["layer"].as_u64(), Some(v.0));
    // Apply on the shape's effect bakes it into that shape only; the layer's Symmetry stays live.
    s.execute("vector.effects", json!({"layer": ids[1].0, "apply": 0})).unwrap();
    let doc = &s.active().unwrap().doc;
    assert!(doc.layer(ids[1]).is_none(), "the drawn shape became its result");
    assert!(doc.layer(ids[0]).is_some());
    assert!(super::super::symmetry_stages(doc.layer(v).unwrap()).len() == 1);
    assert!(pixel(&s, 160, 40)[0] < 0.1 && pixel(&s, 40, 40)[0] < 0.1, "the copy is mirrored by the layer's Symmetry");
}

#[test]
fn copy_shape_draws_the_picked_shape_in_place() {
    let (mut s, _, ids) = layer_of(&[([20, 80, 40, 40], "#000000"), ([140, 70, 30, 50], "#000000")]);
    s.execute("layer.select", json!({"layer": ids[0].0})).unwrap();
    s.execute(COPY, json!({"source": ids[1].0})).unwrap();
    // The square at (40, 100) is now a 30 × 50 bar centred there.
    assert!(pixel(&s, 40, 78)[0] < 0.1, "taller than the square");
    assert!(pixel(&s, 22, 100)[0] > 0.9, "narrower than the square");
    // Stroke only of a shape without stroke: nothing drawn.
    let shape = ids[0].0;
    s.execute("layer.smartFilter.setParams", json!({"layer": shape, "index": 0, "params": {"sample": "stroke"}})).unwrap();
    assert!(pixel(&s, 40, 100)[0] > 0.9, "no fill sampled");
}

#[test]
fn blend_on_a_spine_bends_the_steps_but_keeps_the_ends() {
    let (a, b) = (square(0.0, 0.0, 10.0), square(200.0, 0.0, 10.0));
    let straight = blend_paths(&a, &b, 3);
    // An arch over the straight line between the two squares.
    let spine = PathData::new(vec![SubPath::polyline(&[Point::new(5.0, 5.0), Point::new(105.0, -95.0), Point::new(205.0, 5.0)], false)]);
    let bent = blend_on_spine(straight.clone(), &a, &b, &spine);
    let mid_y = |g: &PathData| paths::bounds(g).map(|r| (r[1] + r[3]) / 2.0).unwrap_or(0.0);
    let (Some((s, _)), Some((m, _))) = (straight.get(1), bent.get(1)) else { panic!("three steps") };
    assert!(mid_y(m) < mid_y(s) - 50.0, "the middle step rises with the arch");
    // A straight spine from middle to middle changes nothing.
    let line = PathData::new(vec![SubPath::polyline(&[Point::new(5.0, 5.0), Point::new(205.0, 5.0)], false)]);
    for ((p, _), (q, _)) in straight.iter().zip(blend_on_spine(straight.clone(), &a, &b, &line)) {
        assert!((mid_y(p) - mid_y(&q)).abs() < 1e-6);
    }
}

#[test]
fn halftone_follows_the_shade_it_is_given() {
    let g = square(0.0, 0.0, 200.0);
    let h = fx(HALFTONE, json!({"ramp": "gradient", "spacing": 20, "min": 0, "max": 100}));
    // Dark on the left, light on the right.
    let shade = |q: Point| 1.0 - q.x / 200.0;
    let dots = pattern_in(&h, &g, Some(&shade));
    let left = area(&PathData::new(dots.subpaths.iter().filter(|sp| sp.anchors.first().is_some_and(|a| a.p.x < 100.0)).cloned().collect()));
    let right = area(&PathData::new(dots.subpaths.iter().filter(|sp| sp.anchors.first().is_some_and(|a| a.p.x >= 100.0)).cloned().collect()));
    assert!(left > right * 2.0, "darker side gets bigger dots: {left} vs {right}");
}
