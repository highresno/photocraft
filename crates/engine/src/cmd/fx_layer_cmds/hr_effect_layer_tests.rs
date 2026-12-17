//! fork(live-effects): Adjustment Layers replace the picture below with their Effects' version of
//! it, see only what they should (a clipped one its base, one in a group what the group's blend
//! lets through), and the colour-adjustment fast path draws what the rendered path draws
//! (UPSTREAM.md › Adjustment Layers replace what is below). Timing runs are ignored:
//! `cargo test -p photocraft-engine --lib hr_effect_layer -- --ignored --nocapture`.

use super::hr_perf_tests::{assert_close, dab, picture_layer, timed};
use super::*;
use crate::Session;
use photocraft_color::BlendMode;

fn new_doc(s: &mut Session, w: i32, h: i32, background: &str) {
    s.execute("file.new", json!({"width": w, "height": h, "background": background})).unwrap();
}

fn effect_layer(s: &mut Session) -> LayerId {
    s.execute("layer.new.effectLayer", json!({})).unwrap();
    s.active().unwrap().active_layer.unwrap()
}

fn add(s: &mut Session, layer: LayerId, cmd: &str, mut p: Value) {
    p["layer"] = json!(layer.0);
    s.execute(cmd, p).unwrap();
}

/// A new layer filled with one colour over `r`.
fn filled(s: &mut Session, r: Rect, rgba: [f32; 4]) -> LayerId {
    s.execute("layer.new.layer", json!({})).unwrap();
    let id = s.active().unwrap().active_layer.unwrap();
    s.edit("fill", |doc, _| {
        let surf = doc.layer_mut(id).unwrap().surface_mut().unwrap();
        let fmt = surf.format();
        let px: Vec<f32> = (0..r.width() * r.height()).flat_map(|_| photocraft_raster::from_rgba(&fmt, rgba)).collect();
        surf.write_region(r, &px);
        Ok(())
    })
    .unwrap();
    id
}

fn set(s: &mut Session, id: LayerId, f: impl FnOnce(&mut Layer)) {
    s.edit("set", |doc, _| {
        f(doc.layer_mut(id).unwrap());
        Ok(())
    })
    .unwrap();
}

/// The document's composite at one pixel, straight RGBA.
fn pixel(s: &Session, x: i32, y: i32) -> [f32; 4] {
    let doc = &s.active().unwrap().doc;
    let fmt = doc.pixel_format();
    let r = Rect::new(x, y, x + 1, y + 1);
    let px = photocraft_compose::composite_to_surface(doc, r, fmt, None).read_region(r);
    photocraft_raster::to_rgba(&fmt, &px)
}

fn composite(s: &Session) -> Vec<f32> {
    let doc = &s.active().unwrap().doc;
    photocraft_compose::composite_to_surface(doc, doc.bounds(), doc.pixel_format(), None).read_region(doc.bounds())
}

#[test]
fn an_empty_adjustment_layer_changes_nothing_below() {
    let mut s = Session::new();
    new_doc(&mut s, 64, 64, "transparent");
    filled(&mut s, Rect::new(0, 0, 64, 64), [0.2, 0.6, 0.9, 0.5]);
    let before = composite(&s);
    effect_layer(&mut s);
    // It used to draw the picture below over itself: 50 % alpha became 75 %.
    assert_close(&composite(&s), &before, "an Adjustment Layer with no effects");
}

#[test]
fn a_blur_on_transparent_softens_the_edge_instead_of_drawing_over_it() {
    let mut s = Session::new();
    new_doc(&mut s, 80, 80, "transparent");
    filled(&mut s, Rect::new(20, 20, 60, 60), [1.0, 1.0, 1.0, 1.0]);
    let fx = effect_layer(&mut s);
    add(&mut s, fx, "filter.blur.gaussianBlur", json!({"radius": 4}));
    // Just inside the edge the blurred shape is see-through; the old drawing kept it solid.
    let a = pixel(&s, 20, 40)[3];
    assert!(a < 0.8, "the edge stays sharp under a blurring Adjustment Layer (alpha {a})");
}

#[test]
fn opacity_mixes_the_adjustment_with_the_picture_below() {
    let mut s = Session::new();
    new_doc(&mut s, 32, 32, "white");
    filled(&mut s, Rect::new(0, 0, 32, 32), [0.2, 0.2, 0.2, 1.0]);
    let fx = effect_layer(&mut s);
    add(&mut s, fx, "image.adjustments.invert", json!({}));
    set(&mut s, fx, |l| l.opacity = 0.5);
    let p = pixel(&s, 10, 10);
    assert!((p[0] - 0.5).abs() < 0.02, "half an Invert of 0.2 is 0.5, got {}", p[0]);
}

#[test]
fn a_clipped_adjustment_layer_sees_only_its_base() {
    let mut s = Session::new();
    new_doc(&mut s, 80, 80, "white");
    filled(&mut s, Rect::new(0, 0, 80, 80), [1.0, 0.0, 0.0, 1.0]);
    filled(&mut s, Rect::new(20, 20, 60, 60), [0.0, 0.0, 1.0, 1.0]);
    let fx = effect_layer(&mut s);
    add(&mut s, fx, "filter.blur.gaussianBlur", json!({"radius": 6}));
    set(&mut s, fx, |l| l.clipped = true);
    // Inside the base's edge: a blur of the blue square alone, never the red below it.
    let p = pixel(&s, 21, 40);
    assert!(p[0] < 0.05 && p[2] > 0.9, "a clipped Adjustment Layer pulled in other layers: {p:?}");
    // Outside the base nothing changes.
    let q = pixel(&s, 10, 10);
    assert!(q[0] > 0.98 && q[2] < 0.02, "a clipped Adjustment Layer drew outside its base: {q:?}");
}

/// A red picture, a group above it holding an Adjustment Layer (Invert plus a blur, so it renders
/// rather than drawing per tile) and nothing else.
fn adjustment_layer_in_a_group(blend: BlendMode) -> Session {
    let mut s = Session::new();
    new_doc(&mut s, 48, 48, "white");
    filled(&mut s, Rect::new(0, 0, 48, 48), [1.0, 0.0, 0.0, 1.0]);
    let fx = effect_layer(&mut s);
    add(&mut s, fx, "image.adjustments.invert", json!({}));
    add(&mut s, fx, "filter.blur.gaussianBlur", json!({"radius": 1}));
    let group = s.execute("layer.groupLayers", json!({"layer": fx.0})).unwrap()["layer"].as_u64().unwrap();
    set(&mut s, LayerId(group), |l| l.blend = blend);
    s
}

#[test]
fn in_a_pass_through_group_it_reaches_below_the_group() {
    let s = adjustment_layer_in_a_group(BlendMode::PassThrough);
    let p = pixel(&s, 24, 24);
    assert!(p[0] < 0.05 && p[1] > 0.95, "Invert through a Pass Through group turns red cyan: {p:?}");
}

#[test]
fn in_a_normal_group_it_sees_only_the_group() {
    let s = adjustment_layer_in_a_group(BlendMode::Normal);
    let p = pixel(&s, 24, 24);
    assert!(p[0] > 0.95 && p[1] < 0.05, "a Normal group's Adjustment Layer reached below the group: {p:?}");
}

/// Settings that change the picture for each adjustment kind (the rest use their defaults).
fn params_for(kind: &str) -> Value {
    match kind {
        "brightnessContrast" => json!({"brightness": 30, "contrast": 20}),
        "exposure" => json!({"exposure": 0.6}),
        "vibrance" => json!({"vibrance": 50, "saturation": 10}),
        "hueSaturation" => json!({"hue": 40, "saturation": 25}),
        "posterize" => json!({"levels": 4}),
        "threshold" => json!({"level": 100}),
        _ => json!({}),
    }
}

#[test]
fn colour_adjustments_draw_per_tile_exactly_like_their_render() {
    let (w, h) = (96, 72);
    let mut checked = 0;
    for kind in super::hr_adjust_layers::LAYER_KINDS {
        let mut s = Session::new();
        new_doc(&mut s, w, h, "white");
        picture_layer(&mut s, w, h);
        let fx = effect_layer(&mut s);
        let mut p = params_for(kind);
        p["layer"] = json!(fx.0);
        if let Err(e) = s.execute(&format!("image.adjustments.{kind}"), p) {
            eprintln!("skipped {kind}: {e}");
            continue;
        }
        let doc = &s.active().unwrap().doc;
        let l = doc.layer(fx).unwrap();
        assert!(hr_pointwise::resolve(l, doc.mode).is_some(), "{kind} should draw per tile");
        let LayerContent::Smart(sm) = &l.content else { panic!("an Adjustment Layer is a smart layer") };
        let rendered = crate::smart_cmds::render(doc, sm).unwrap().unwrap().read_region(doc.bounds());
        assert_close(&composite(&s), &rendered, kind);
        checked += 1;
    }
    assert!(checked >= 12, "only {checked} adjustment kinds could be checked");
}

#[test]
fn a_blur_makes_the_layer_render_instead() {
    let mut s = Session::new();
    new_doc(&mut s, 32, 32, "white");
    let fx = effect_layer(&mut s);
    add(&mut s, fx, "image.adjustments.invert", json!({}));
    add(&mut s, fx, "filter.blur.gaussianBlur", json!({"radius": 2}));
    let doc = &s.active().unwrap().doc;
    assert!(hr_pointwise::resolve(doc.layer(fx).unwrap(), doc.mode).is_none());
}

#[test]
fn stacked_adjustment_layers_follow_a_dab_like_a_full_render() {
    let (w, h) = (400, 300);
    let mut s = Session::new();
    new_doc(&mut s, w, h, "white");
    let below = picture_layer(&mut s, w, h);
    let mut layers = Vec::new();
    for _ in 0..2 {
        let fx = effect_layer(&mut s);
        add(&mut s, fx, "filter.blur.gaussianBlur", json!({"radius": 3}));
        add(&mut s, fx, "image.adjustments.hueSaturation", json!({"hue": 20}));
        layers.push(fx);
    }
    for (x, y) in [(200, 150), (30, 40)] {
        dab(&mut s, below, x, y);
        let shown = composite(&s);
        crate::smart_cmds::purge_stack_cache();
        super::purge_below();
        // Force a full re-render of both: a new contents id makes them fresh.
        s.edit("fresh", |doc, _| {
            for &fx in &layers {
                if let LayerContent::Smart(sm) = &mut doc.layer_mut(fx).unwrap().content {
                    sm.cache = None;
                }
            }
            Ok(())
        })
        .unwrap();
        assert_close(&composite(&s), &shown, &format!("dab at {x},{y} under two Adjustment Layers"));
    }
}

fn bench_size() -> (i32, i32) {
    let s = std::env::var("HR_BENCH_SIZE").unwrap_or_else(|_| "2000x1500".into());
    let mut it = s.split('x').filter_map(|v| v.parse::<i32>().ok());
    (it.next().unwrap_or(2000), it.next().unwrap_or(1500))
}

/// The research run's Adjustment Layer: a blur, two colour adjustments and sharpening.
fn research_stack(s: &mut Session, fx: LayerId) {
    add(s, fx, "filter.blur.gaussianBlur", json!({"radius": 3}));
    add(s, fx, "image.adjustments.hueSaturation", json!({"hue": 15}));
    add(s, fx, "image.adjustments.curves", json!({}));
    add(s, fx, "filter.sharpen.unsharpMask", json!({"amount": 80, "radius": 2, "threshold": 0}));
}

/// How long a dab takes to show under 1, 2 and 3 stacked rendered Adjustment Layers, and under 5
/// colour-only ones (the time to apply the edit plus to draw the dab's area again).
#[test]
#[ignore = "timing run"]
fn hr_effect_layer_perf_stacked() {
    let (w, h) = bench_size();
    for n in 1..=3 {
        let mut s = Session::new();
        new_doc(&mut s, w, h, "white");
        let below = picture_layer(&mut s, w, h);
        for _ in 0..n {
            let fx = effect_layer(&mut s);
            research_stack(&mut s, fx);
        }
        eprintln!("--- {w}x{h}, {n} rendered Adjustment Layer(s)");
        for i in 0..4 {
            timed(&format!("dab #{i}"), || dab(&mut s, below, w / 2 + i * 50, h / 2));
        }
    }
    let mut s = Session::new();
    new_doc(&mut s, w, h, "white");
    let below = picture_layer(&mut s, w, h);
    for _ in 0..5 {
        let fx = effect_layer(&mut s);
        add(&mut s, fx, "image.adjustments.hueSaturation", json!({"hue": 15}));
        add(&mut s, fx, "image.adjustments.curves", json!({}));
        add(&mut s, fx, "image.adjustments.levels", json!({}));
    }
    eprintln!("--- {w}x{h}, 5 colour-only Adjustment Layers");
    for i in 0..4 {
        timed(&format!("dab #{i} + draw its area"), || {
            dab(&mut s, below, w / 2 + i * 50, h / 2);
            let doc = &s.active().unwrap().doc;
            let r = Rect::new(w / 2 + i * 50, h / 2, w / 2 + i * 50 + 40, h / 2 + 40);
            photocraft_compose::composite_to_surface(doc, r, doc.pixel_format(), None);
        });
    }
    timed("draw the whole picture (CPU)", || {
        composite(&s);
    });
}

/// Photoshop adjustment layers of an opened file, turned into Adjustment Layers: they draw per
/// tile and look as they did, with their mask, opacity, blend and clipping.
#[test]
fn opened_adjustment_layers_look_the_same_and_draw_per_tile() {
    use photocraft_doc::{Adjustment, LayerMask};
    let (w, h) = (96, 64);
    let mut s = Session::new();
    new_doc(&mut s, w, h, "white");
    picture_layer(&mut s, w, h);
    filled(&mut s, Rect::new(10, 10, 60, 50), [0.1, 0.7, 0.3, 1.0]);
    let mut ids = Vec::new();
    s.edit("native adjustment layers", |doc, _| {
        let mut a = Layer::new("Invert 1", LayerContent::Adjustment(Adjustment::Invert));
        a.opacity = 0.6;
        a.clipped = true;
        let mut m = LayerMask::reveal_all();
        m.surface.fill_rect(Rect::new(0, 0, 30, h), &[0.0]);
        a.mask = Some(m);
        let mut b = Layer::new("Posterize 1", LayerContent::Adjustment(Adjustment::Posterize { levels: 3 }));
        b.blend = BlendMode::Multiply;
        ids = vec![a.id, b.id];
        doc.layers.push(a);
        doc.layers.push(b);
        Ok(())
    })
    .unwrap();
    let before = composite(&s);
    s.edit("adopt", |doc, _| {
        super::hr_adjust_layers::adopt(doc);
        Ok(())
    })
    .unwrap();
    let doc = &s.active().unwrap().doc;
    for id in &ids {
        let l = doc.layer(*id).unwrap();
        assert!(is_effect_layer(l), "{} became an Adjustment Layer", l.name);
        assert!(hr_pointwise::resolve(l, doc.mode).is_some(), "{} draws per tile", l.name);
    }
    assert_close(&composite(&s), &before, "opened adjustment layers");
}

/// A vector mask (feathered, expanded, on an artboard or not) and a pixel mask limit a colour-only
/// Adjustment Layer to where they show it.
#[test]
fn masks_limit_a_colour_only_adjustment_layer() {
    for vector in [true, false] {
        let mut s = Session::new();
        new_doc(&mut s, 120, 80, "white");
        filled(&mut s, Rect::new(0, 0, 120, 80), [0.6, 0.5, 0.4, 1.0]);
        let before = pixel(&s, 5, 5);
        let fx = effect_layer(&mut s);
        add(&mut s, fx, "image.adjustments.hueSaturation", json!({"hue": 120, "saturation": 40}));
        add(&mut s, fx, "image.adjustments.invert", json!({}));
        set(&mut s, fx, |l| {
            if vector {
                let mut vm = photocraft_doc::VectorMask::new(photocraft_vector::shapes::ellipse(40.0, 20.0, 40.0, 40.0));
                vm.feather = 7.1;
                vm.expand = -4.6;
                l.vector_mask = Some(vm);
            } else {
                let mut m = photocraft_doc::LayerMask::hide_all();
                m.surface.fill_rect(Rect::new(40, 20, 80, 60), &[1.0]);
                l.mask = Some(m);
            }
        });
        let outside = pixel(&s, 5, 5);
        let inside = pixel(&s, 60, 40);
        assert!((0..3).all(|c| (outside[c] - before[c]).abs() < 0.01), "vector {vector}: outside the mask changed: {outside:?} vs {before:?}");
        assert!((0..3).any(|c| (inside[c] - before[c]).abs() > 0.1), "vector {vector}: inside the mask unchanged: {inside:?}");
    }
}
