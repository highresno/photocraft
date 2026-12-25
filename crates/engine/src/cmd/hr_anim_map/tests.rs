use photocraft_doc::LayerId;
use photocraft_doc::hr_anim::{self, HrProp};
use serde_json::{Value, json};

use crate::Session;

/// A 40 × 20 document with a 4 × 2 px red layer (or a shape) keyed from (6, 6) at 0° to (26, 10) at
/// 90°.
fn session(shape: bool) -> (Session, u64) {
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 40, "height": 20, "background": "white"})).unwrap();
    let id = if shape {
        s.execute("shape.create", json!({"kind": "rect", "rect": [4, 5, 4, 2], "fill": "#ff0000"})).unwrap()["layer"].as_u64().unwrap()
    } else {
        let id = s.execute("layer.new.layer", json!({})).unwrap()["layer"].as_u64().unwrap();
        s.edit("fill", |doc, _| {
            let photocraft_doc::LayerContent::Raster(surf) = &mut doc.layer_mut(LayerId(id)).unwrap().content else { panic!() };
            let px: Vec<f32> = (0..8).flat_map(|_| photocraft_raster::from_rgba(&surf.format(), [1.0, 0.0, 0.0, 1.0])).collect();
            surf.write_region(photocraft_geom::Rect::new(4, 5, 8, 7), &px);
            Ok(())
        })
        .unwrap();
        id
    };
    s.execute("timeline.create", json!({"duration": 48, "fps": 24.0})).unwrap();
    for (frame, x, y, r) in [(0, 6.0, 6.0, 0.0), (20, 26.0, 10.0, 90.0)] {
        for (prop, v) in [("x", x), ("y", y), ("rotation", r)] {
            s.execute("anim.setKey", json!({"layer": id, "prop": prop, "frame": frame, "value": v})).unwrap();
        }
    }
    (s, id)
}

fn go(s: &mut Session, frame: u64) {
    s.execute("timeline.setFrame", json!({"frame": frame})).unwrap();
}

/// Where the layer shows, as (centre x, centre y, width, height).
fn shown(s: &Session, id: u64) -> [f64; 4] {
    let l = s.active().unwrap().doc.layer(LayerId(id)).unwrap();
    let mut b = hr_anim::content_box(l);
    if let Some(surf) = l.surface() {
        // A turned pixel layer has faint pixels round it: only what is seen counts.
        let seen = |x: i32, y: i32| surf.pixel(x, y).last().is_some_and(|a| *a > 0.25);
        let at: Vec<(i32, i32)> = (b.y0..b.y1).flat_map(|y| (b.x0..b.x1).map(move |x| (x, y))).filter(|&(x, y)| seen(x, y)).collect();
        let span = |v: Vec<i32>| (v.iter().copied().min().unwrap_or(0), v.iter().copied().max().unwrap_or(0) + 1);
        let ((x0, x1), (y0, y1)) = (span(at.iter().map(|p| p.0).collect()), span(at.iter().map(|p| p.1).collect()));
        b = photocraft_geom::Rect::new(x0, y0, x1, y1);
    }
    [f64::from(b.x0 + b.x1) / 2.0, f64::from(b.y0 + b.y1) / 2.0, f64::from(b.width()), f64::from(b.height())]
}

fn keys(s: &Session, id: u64, prop: HrProp) -> Vec<(u32, f64)> {
    let doc = &s.active().unwrap().doc;
    hr_anim::track(doc, LayerId(id), prop).map(|t| t.keys.iter().map(|k| (k.frame, k.value)).collect()).unwrap_or_default()
}

fn near(a: [f64; 4], b: [f64; 4]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() <= 1.01)
}

/// Every canvas command moved only the frame at the playhead: the rest of the path stayed where it
/// was on the old canvas.
#[test]
fn the_path_follows_every_canvas_turn_and_size() {
    let turns: [(&str, Value, fn([f64; 4]) -> [f64; 4]); 6] = [
        ("image.imageRotation.flipCanvasHorizontal", json!({}), |[x, y, w, h]| [40.0 - x, y, w, h]),
        ("image.imageRotation.flipCanvasVertical", json!({}), |[x, y, w, h]| [x, 20.0 - y, w, h]),
        ("image.imageRotation.180", json!({}), |[x, y, w, h]| [40.0 - x, 20.0 - y, w, h]),
        ("image.imageRotation.90cw", json!({}), |[x, y, w, h]| [20.0 - y, x, h, w]),
        ("image.imageRotation.90ccw", json!({}), |[x, y, w, h]| [y, 40.0 - x, h, w]),
        ("image.imageSize", json!({"width": 80, "height": 40}), |v| v.map(|v| v * 2.0)),
    ];
    for shape in [false, true] {
        for (cmd, p, map) in &turns {
            let (mut s, id) = session(shape);
            go(&mut s, 0);
            let start = shown(&s, id);
            go(&mut s, 20);
            let end = shown(&s, id);
            s.execute(cmd, p.clone()).unwrap();
            assert_eq!(keys(&s, id, HrProp::X).len(), 2, "{cmd}: no key added");
            assert!(near(shown(&s, id), map(end)), "{cmd} (shape {shape}) at the playhead: {:?} is not {:?}", shown(&s, id), map(end));
            go(&mut s, 0);
            assert!(near(shown(&s, id), map(start)), "{cmd} (shape {shape}) at frame 0: {:?} is not {:?}", shown(&s, id), map(start));
            go(&mut s, 20);
            assert!(near(shown(&s, id), map(end)), "{cmd} (shape {shape}) back at 20: {:?} is not {:?}", shown(&s, id), map(end));
        }
    }
}

/// A flip has no place in position, scale and rotation: the next frame un-flipped the layer.
#[test]
fn a_flipped_canvas_keeps_the_layer_flipped() {
    let (mut s, id) = session(false);
    s.edit("mark", |doc, _| {
        let photocraft_doc::LayerContent::Raster(surf) = &mut doc.layer_mut(LayerId(id)).unwrap().content else { panic!() };
        let blue = photocraft_raster::from_rgba(&surf.format(), [0.0, 0.0, 1.0, 1.0]);
        surf.write_pixel(25, 8, &blue);
        Ok(())
    })
    .unwrap();
    let blue_at = |s: &Session| {
        let l = s.active().unwrap().doc.layer(LayerId(id)).unwrap();
        let surf = l.surface().unwrap();
        let b = surf.content_bounds();
        let mut best = (f32::MIN, 0, 0);
        for y in b.y0..b.y1 {
            for x in b.x0..b.x1 {
                let mut p = [0.0f32; 4];
                surf.read_pixel(x, y, &mut p);
                if p[2] - p[0] > best.0 {
                    best = (p[2] - p[0], x, y);
                }
            }
        }
        (best.1, best.2)
    };
    go(&mut s, 0);
    let (x, y) = blue_at(&s);
    s.execute("image.imageRotation.flipCanvasHorizontal", json!({})).unwrap();
    go(&mut s, 20);
    go(&mut s, 0);
    assert_eq!(blue_at(&s), (39 - x, y));
}

#[test]
fn a_copy_and_a_smart_object_keep_moving() {
    for shape in [false, true] {
        let (mut s, id) = session(shape);
        go(&mut s, 0);
        let start = shown(&s, id);
        s.execute("layer.duplicate", json!({"layer": id})).unwrap();
        let copy = s.active().unwrap().active_layer.unwrap().0;
        assert_ne!(copy, id);
        s.execute("layer.smartObjects.convertToSmartObject", json!({"layer": id})).unwrap();
        let smart = s.active().unwrap().active_layer.unwrap().0;
        assert!(keys(&s, id, HrProp::X).is_empty(), "the old layer's keys are gone with it");
        go(&mut s, 20);
        for l in [copy, smart] {
            let v = shown(&s, l);
            assert!((v[0] - 26.0).abs() <= 1.01 && (v[1] - 10.0).abs() <= 1.01 && v[2] < v[3], "shape {shape}: {v:?}");
        }
        go(&mut s, 0);
        for l in [copy, smart] {
            assert!(near(shown(&s, l), start), "shape {shape}: {:?} is not {start:?}", shown(&s, l));
        }
    }
}

#[test]
fn mirrors_read_as_one_flip_and_the_smaller_turn() {
    assert_eq!(super::mirror(&[-1.0, 0.0, 0.0, 1.0, 9.0, 9.0]), Some((true, 0.0)));
    assert_eq!(super::mirror(&[1.0, 0.0, 0.0, -1.0, 0.0, 0.0]), Some((false, 0.0)));
    assert_eq!(super::mirror(&[0.0, 1.0, -1.0, 0.0, 0.0, 0.0]), None);
    assert_eq!(super::turn_between(179.0, -181.0), 0.0);
}
