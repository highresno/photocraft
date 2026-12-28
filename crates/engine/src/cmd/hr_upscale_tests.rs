//! fork(ai-upscale): AI Upscale with a stand-in for the model that repeats every pixel.

use std::cell::RefCell;
use std::rc::Rc;

use photocraft_color::PixelFormat;
use photocraft_doc::{Layer, LayerId};

use super::*;
use crate::cmd::hr_upscale_layers::Report;
use crate::jobs::JobCtx;

/// A noisy value that no smooth enlargement keeps.
fn noise(x: i32, y: i32) -> f32 {
    if (x * 7 + y * 13 + (x * y) % 5) % 3 == 0 { 1.0 } else { 0.0 }
}

/// Runs [`enlarge`] and lists the pictures the model saw.
fn run(doc: &mut Document, scale: usize, planes: bool) -> (Report, Vec<(usize, usize)>) {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let list = seen.clone();
    let repeat =
        move |img: Image<'_>, k: usize, _: &dyn Fn(usize, usize, usize) -> bool, tick: &dyn Fn(f32) -> bool, sink: &mut dyn FnMut(usize, &[[f32; 3]])| {
            list.borrow_mut().push((img.w, img.h));
            assert!(tick(0.5));
            for y in 0..img.h * k {
                let row: Vec<[f32; 3]> = (0..img.w * k).map(|x| img.px[y / k * img.w + x / k]).collect();
                sink(y, &row);
            }
            Ok(())
        };
    let ctx = JobCtx::new();
    let mut tools = Tools { colour: &repeat, plane: planes.then_some(&repeat), ctx: &ctx, total: 1.0, done: std::cell::Cell::new(0.0) };
    let report = enlarge(doc, scale, &mut tools).unwrap();
    assert!(tools.done.get() <= tools.total + 1.0, "progress runs past the end: {} of {}", tools.done.get(), tools.total);
    let seen = seen.take();
    (report, seen)
}

/// A document with one noisy picture that ends inside the canvas.
fn session(depth: u64) -> (Session, LayerId) {
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 64, "height": 48, "background": "transparent", "depth": depth})).unwrap();
    let fmt = s.active().unwrap().doc.pixel_format();
    let fmt = PixelFormat::new(fmt.mode, fmt.sample, true);
    let id = s
        .edit("paint", |doc, active| {
            let mut l = Layer::raster("photo", fmt);
            let at = Rect::new(10, 8, 40, 36);
            let px: Vec<f32> = (at.y0..at.y1).flat_map(|y| (at.x0..at.x1).flat_map(move |x| [noise(x, y), 0.5, noise(y, x), 1.0])).collect();
            crate::pixels_mut(&mut l)?.write_region(at, &px);
            let id = l.id;
            doc.layers.push(l);
            *active = Some(id);
            Ok(id)
        })
        .unwrap();
    (s, id)
}

fn doc_of(s: &mut Session) -> Document {
    s.hr_xform_sync();
    Document::clone(&s.active().unwrap().doc)
}

fn shown(doc: &Document, id: LayerId) -> &photocraft_raster::Surface {
    doc.layer(id).unwrap().source_surface().unwrap()
}

#[test]
fn pictures_go_through_the_model_and_shapes_are_drawn_again() {
    let (mut s, id) = session(8);
    let shape = LayerId(s.execute("shape.create", json!({"rect": [20, 20, 30, 20], "fill": "#ff0000"})).unwrap()["layer"].as_u64().unwrap());
    let mut doc = doc_of(&mut s);
    let (report, seen) = run(&mut doc, 4, true);
    assert_eq!((doc.size.width, doc.size.height), (256, 192));
    assert_eq!((report.pictures, report.plain), (1, 0));
    assert_eq!(seen, [(30, 28)], "only the picture, and nothing around a solid one");
    let px = shown(&doc, id);
    assert_eq!(px.content_bounds(), Rect::new(40, 32, 160, 144));
    for (x, y) in [(41, 33), (77, 90), (158, 143)] {
        assert_eq!(px.pixel(x, y)[0], noise(x / 4, y / 4));
    }
    let b = shown(&doc, shape).content_bounds();
    assert_eq!((b.width(), b.height()), (120, 80), "the shape at its new size");
}

#[test]
fn a_cut_out_keeps_its_clear_and_solid_parts() {
    let (mut s, id) = session(16);
    s.edit("cut", |doc, _| {
        let px = crate::pixels_mut(doc.layer_mut(id).unwrap())?;
        px.write_region(Rect::new(10, 8, 20, 36), &[0.0; 10 * 28 * 4]);
        px.write_region(Rect::new(20, 8, 21, 36), &[0.2, 0.2, 0.2, 0.5].repeat(28));
        Ok(())
    })
    .unwrap();
    for planes in [true, false] {
        let mut doc = doc_of(&mut s);
        let (_, seen) = run(&mut doc, 2, planes);
        assert_eq!(seen.len(), if planes { 2 } else { 1 });
        assert!(seen[0].0 > 20, "some room around the edge");
        let px = shown(&doc, id);
        assert_eq!(px.pixel(30, 40), [0.0; 4]);
        assert_eq!(px.pixel(60, 40)[3], 1.0);
        let edge = px.pixel(41, 40)[3];
        assert!(edge > 0.3 && edge < 0.9, "{edge}");
    }
}

#[test]
fn a_shrunk_picture_grows_from_its_original() {
    let (mut s, id) = session(8);
    s.execute("edit.transform", json!({"scaleX": 50, "scaleY": 50})).unwrap();
    let mut doc = doc_of(&mut s);
    let before = shown(&doc, id).content_bounds();
    let original = doc.layer(id).unwrap().hr_xform.as_ref().unwrap().source.clone();
    // Twice as large: exactly the original again.
    let (report, seen) = run(&mut doc, 2, true);
    assert_eq!((report.pictures, seen.len()), (0, 0));
    assert_eq!(shown(&doc, id).content_bounds().width(), 30);
    assert_eq!(shown(&doc, id).pixel(before.x0 * 2 + 9, before.y0 * 2 + 9), original.pixel(19, 17));
    // Four times: the original, doubled.
    let mut doc = doc_of(&mut s);
    let (report, seen) = run(&mut doc, 4, true);
    assert_eq!((report.pictures, seen), (1, vec![(30, 28)]));
    let l = doc.layer(id).unwrap();
    assert_eq!(l.hr_xform.as_ref().unwrap().source.content_bounds().width(), 60);
    let b = shown(&doc, id).content_bounds();
    assert_eq!((b.width(), b.height()), (60, 56));
    assert_eq!(shown(&doc, id).pixel(b.x0 + 19, b.y0 + 19), original.pixel(19, 17));
    // Nothing is pending, so the sharp original isn't written over.
    let kept = l.hr_xform.as_ref().unwrap().source.clone();
    crate::hr_xform::reconcile(doc.layer_mut(id).unwrap());
    assert!(doc.layer(id).unwrap().hr_xform.as_ref().unwrap().source.changed_rect(&kept).is_some_and(|r| r.is_empty()));
}

#[test]
fn the_picture_inside_a_smart_object_is_enlarged() {
    let (mut s, _) = session(8);
    let id = LayerId(s.execute("layer.smartObjects.convertToSmartObject", json!({})).unwrap()["layer"].as_u64().unwrap());
    let mut doc = doc_of(&mut s);
    let (report, seen) = run(&mut doc, 4, true);
    assert_eq!((report.pictures, report.plain, seen), (1, 0, vec![(30, 28)]));
    let px = shown(&doc, id);
    assert_eq!(px.content_bounds(), Rect::new(40, 32, 160, 144));
    assert_eq!(px.pixel(77, 90)[0], noise(77 / 4, 90 / 4));
    // A distorted one follows as with Image Size, and is counted.
    let mut doc = doc_of(&mut s);
    if let LayerContent::Smart(sm) = &mut doc.layer_mut(id).unwrap().content {
        sm.perspective = Some([1.0, 0.0, 10.0, 0.0, 1.0, 8.0, 0.001, 0.0, 1.0]);
    }
    let (report, seen) = run(&mut doc, 2, true);
    assert_eq!((report.pictures, report.plain, seen.len()), (0, 1, 0));
}

#[test]
fn effects_inside_a_smart_object_follow_the_new_pixels() {
    let (mut s, id) = session(8);
    let invert = photocraft_doc::SmartFilter {
        command: "image.adjustments.invert".into(),
        params: json!({}),
        blend: photocraft_color::BlendMode::Normal,
        opacity: 1.0,
        visible: true,
    };
    s.edit("invert", |doc, _| crate::fx_layer_cmds::add_live_filter(doc, id, invert, None)).unwrap();
    assert!(s.active().unwrap().doc.layer(id).unwrap().effects.live.is_some());
    let id = LayerId(s.execute("layer.smartObjects.convertToSmartObject", json!({})).unwrap()["layer"].as_u64().unwrap());
    let mut doc = doc_of(&mut s);
    run(&mut doc, 2, true);
    for (x, y) in [(31, 27), (40, 41), (55, 33)] {
        assert_eq!(shown(&doc, id).pixel(x, y)[0], 1.0 - noise(x / 2, y / 2));
    }
}

#[test]
fn masks_get_as_sharp_as_pictures() {
    let (mut s, id) = session(8);
    s.edit("mask", |doc, _| {
        let mut m = photocraft_doc::LayerMask::reveal_all();
        let v: Vec<f32> = (0..20 * 20).map(|i| noise(i % 20, i / 20)).collect();
        m.surface.write_region(Rect::new(12, 10, 32, 30), &v);
        doc.layer_mut(id).unwrap().mask = Some(m);
        Ok(())
    })
    .unwrap();
    let mut doc = doc_of(&mut s);
    let (_, seen) = run(&mut doc, 2, true);
    assert_eq!(seen.len(), 2);
    let m = &doc.layer(id).unwrap().mask.as_ref().unwrap().surface;
    assert_eq!(m.pixel(0, 0), [1.0]);
    for (x, y) in [(31, 27), (40, 41), (55, 33)] {
        assert_eq!(m.pixel(x, y)[0], noise(x / 2 - 12, y / 2 - 10));
    }
}

#[test]
fn highlights_survive_in_32_bit() {
    let (mut s, id) = session(32);
    s.edit("light", |doc, _| {
        crate::pixels_mut(doc.layer_mut(id).unwrap())?.write_region(Rect::new(10, 8, 40, 36), &[4.0, 0.25, 0.0, 1.0].repeat(30 * 28));
        Ok(())
    })
    .unwrap();
    let mut doc = doc_of(&mut s);
    run(&mut doc, 2, true);
    let p = shown(&doc, id).pixel(50, 40);
    assert!((p[0] - 4.0).abs() < 0.01 && (p[1] - 0.25).abs() < 0.01 && p[2].abs() < 0.01, "{p:?}");
}

#[test]
fn bad_params_are_errors_not_crashes() {
    let mut s = Session::new();
    assert!(s.execute(UPSCALE, json!({})).is_err(), "no document");
    s.execute("file.new", json!({"width": 40, "height": 40})).unwrap();
    for p in [
        json!({"scale": 3}),
        json!({"scale": 0}),
        json!({"scale": -2}),
        json!({"scale": "big"}),
        json!({"mode": "loud"}),
        json!({"mode": 4}),
        json!({"mode": "creative", "creativity": 9}),
        json!({"seed": 1e300}),
        json!({}), // no model in tests
    ] {
        assert!(s.execute(UPSCALE, p.clone()).is_err(), "{p}");
    }
    assert!(s.execute(SETUP, json!({"mode": "x"})).is_err());
    assert_eq!(s.active().unwrap().doc.size.width, 40);
    let doc = s.active().unwrap().doc.clone();
    assert!(preview(&doc, (i32::MAX, i32::MIN), Upscaler::Faithful, 2, &|| false).is_err());
    assert!(preview(&doc, (0, 0), Upscaler::Faithful, 7, &|| false).is_err());
    assert_eq!(preview_rect(&doc, (i32::MAX, i32::MIN), PREVIEW), Rect::new(0, 0, 40, 40));
}
