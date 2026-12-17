//! fork(live-effects): how fast a long Effects list stays live (UPSTREAM.md › Live Effects › Speed). Ignored
//! timing runs, not checks: `cargo test -p photocraft-engine --lib hr_perf -- --ignored --nocapture`
//! (`HR_BENCH_SIZE=6000x4000` for a 24 MP layer). They print how long each kind of edit takes to
//! show with 20 effects stacked.

use super::*;
use crate::Session;
use std::time::Instant;

fn size() -> (i32, i32) {
    let s = std::env::var("HR_BENCH_SIZE").unwrap_or_else(|_| "2000x1500".into());
    let mut it = s.split('x').filter_map(|v| v.parse::<i32>().ok());
    (it.next().unwrap_or(2000), it.next().unwrap_or(1500))
}

/// Twenty effects of the kinds people stack: blurs, sharpening, layer effects, adjustments, looks.
const STACK: &[(&str, &str)] = &[
    ("filter.blur.gaussianBlur", r#"{"radius": 3}"#),
    ("layer.layerStyle.dropShadow", "{}"),
    ("filter.sharpen.unsharpMask", r#"{"amount": 80, "radius": 2, "threshold": 0}"#),
    ("image.adjustments.brightnessContrast", r#"{"brightness": 10, "contrast": 10}"#),
    ("layer.layerStyle.stroke", "{}"),
    ("filter.noise.addNoise", r#"{"amount": 4}"#),
    ("filter.blur.motionBlur", r#"{"angle": 20, "distance": 8}"#),
    ("layer.layerStyle.outerGlow", "{}"),
    ("image.adjustments.hueSaturation", r#"{"hue": 10}"#),
    ("filter.stylize.findEdges", "{}"),
    ("filter.blur.gaussianBlur", r#"{"radius": 1}"#),
    ("layer.layerStyle.innerShadow", "{}"),
    ("filter.other.highPass", r#"{"radius": 4}"#),
    ("image.adjustments.exposure", r#"{"exposure": 0.2}"#),
    ("filter.pixelate.mosaic", r#"{"cellSize": 4}"#),
    ("layer.layerStyle.colorOverlay", "{}"),
    ("filter.blur.boxBlur", r#"{"radius": 2}"#),
    ("filter.sharpen.hrTonalContrast", "{}"),
    ("layer.layerStyle.bevelEmboss", "{}"),
    ("filter.blur.gaussianBlur", r#"{"radius": 2}"#),
];

fn add_stack(s: &mut Session, id: LayerId) -> usize {
    let mut n = 0;
    for (cmd, p) in STACK {
        let mut p: Value = serde_json::from_str(p).unwrap();
        p["layer"] = json!(id.0);
        let res = s.execute(cmd, p.clone());
        let res = match res {
            Ok(_) if cmd.starts_with("layer.layerStyle.") => s.execute("layer.liveEffects.stackStyle", json!({"layer": id.0})),
            r => r,
        };
        match res {
            Ok(_) => n += 1,
            Err(e) => eprintln!("skipped {cmd}: {e}"),
        }
    }
    n
}

/// A layer with a picture on it (soft shapes and noise) filling the canvas.
pub(super) fn picture_layer(s: &mut Session, w: i32, h: i32) -> LayerId {
    s.execute("layer.new.layer", json!({})).unwrap();
    let id = s.active().unwrap().active_layer.unwrap();
    s.edit("picture", |doc, _| {
        let surf = doc.layer_mut(id).unwrap().surface_mut().unwrap();
        let fmt = surf.format();
        let r = Rect::new(w / 8, h / 8, w - w / 8, h - h / 8);
        let px: Vec<f32> = (0..r.height())
            .flat_map(|y| (0..r.width()).map(move |x| (x, y)))
            .flat_map(|(x, y)| {
                let (fx, fy) = (x as f32 / 97.0, y as f32 / 61.0);
                photocraft_raster::from_rgba(&fmt, [0.5 + 0.4 * fx.sin(), 0.5 + 0.4 * fy.cos(), 0.5 + 0.3 * (fx + fy).sin(), 1.0])
            })
            .collect();
        surf.write_region(r, &px);
        Ok(())
    })
    .unwrap();
    id
}

pub(super) fn timed(label: &str, f: impl FnOnce()) -> f64 {
    let t = Instant::now();
    f();
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    eprintln!("{label:<48} {ms:>9.1} ms");
    ms
}

pub(super) fn dab(s: &mut Session, id: LayerId, x: i32, y: i32) {
    s.edit("dab", |doc, _| {
        let surf = doc.layer_mut(id).unwrap().surface_mut().unwrap();
        let fmt = surf.format();
        let r = Rect::new(x, y, x + 40, y + 40);
        let px: Vec<f32> = (0..r.width() * r.height()).flat_map(|_| photocraft_raster::from_rgba(&fmt, [0.9, 0.2, 0.1, 1.0])).collect();
        surf.write_region(r, &px);
        Ok(())
    })
    .unwrap();
}

fn set_param(s: &mut Session, id: LayerId, index: usize, key: &str, v: Value) {
    s.edit("param", |doc, _| {
        let sm = doc.layer_mut(id).unwrap().effects.live.as_deref_mut().unwrap();
        let f = sm.smart_filters.get_mut(index).unwrap();
        f.params[key] = v;
        Ok(())
    })
    .unwrap();
}

#[test]
#[ignore = "timing run"]
fn hr_perf_twenty_effects_on_a_layer() {
    let (w, h) = size();
    let mut s = Session::new();
    s.execute("file.new", json!({"width": w, "height": h})).unwrap();
    let id = picture_layer(&mut s, w, h);
    eprintln!("--- {w}x{h}, {} effects", STACK.len());
    timed("add 20 effects (each renders)", || {
        add_stack(&mut s, id);
    });
    let n = s.active().unwrap().doc.layer(id).unwrap().effects.live.as_ref().map_or(0, |sm| sm.smart_filters.len());
    eprintln!("stages in the list: {n}");
    let dabs: i32 = std::env::var("HR_BENCH_DABS").ok().and_then(|v| v.parse().ok()).unwrap_or(3);
    for i in 0..dabs {
        timed(&format!("brush dab #{i} (40x40)"), || dab(&mut s, id, w / 4 + (i % 10) * 50, h / 3 + (i / 10) * 50));
    }
    timed("change the top effect", || set_param(&mut s, id, n - 1, "radius", json!(3)));
    timed("change the bottom effect", || set_param(&mut s, id, 0, "radius", json!(4)));
    timed("move the layer 10 px", || {
        s.execute("layer.translate", json!({"layer": id.0, "dx": 10, "dy": 0})).map(|_| ()).unwrap_or_else(|e| eprintln!("move: {e}"));
    });
}

#[test]
#[ignore = "timing run"]
fn hr_perf_adjustment_layer_over_an_edited_layer() {
    let (w, h) = size();
    let mut s = Session::new();
    s.execute("file.new", json!({"width": w, "height": h})).unwrap();
    let below = picture_layer(&mut s, w, h);
    s.execute("layer.new.effectLayer", json!({})).unwrap();
    let fx = s.active().unwrap().active_layer.unwrap();
    eprintln!("--- {w}x{h}, Adjustment Layer with {} effects", STACK.len());
    timed("add 20 effects to the Adjustment Layer", || {
        add_stack(&mut s, fx);
    });
    for i in 0..3 {
        timed(&format!("brush dab #{i} on the layer below"), || dab(&mut s, below, w / 2 + i * 50, h / 2));
    }
}

/// The layer's Effects rendered now, and again from nothing (every cache purged).
fn shown_and_full(s: &Session, id: LayerId) -> (Vec<f32>, Vec<f32>) {
    let doc = &s.active().unwrap().doc;
    let sm = doc.layer(id).unwrap().effects.live.as_deref().unwrap();
    let area = doc.bounds().inflate(64);
    let now = crate::smart_cmds::render(doc, sm).unwrap().unwrap().read_region(area);
    crate::smart_cmds::purge_stack_cache();
    let full = crate::smart_cmds::render(doc, sm).unwrap().unwrap().read_region(area);
    (now, full)
}

pub(super) fn assert_close(a: &[f32], b: &[f32], what: &str) {
    assert_eq!(a.len(), b.len());
    let worst = a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0.0f32, f32::max);
    assert!(worst < 2.0 / 255.0, "{what}: a partial re-render differs from a full one by {worst}");
}

#[test]
fn a_dab_under_many_effects_looks_like_a_full_render() {
    let (w, h) = (700, 520);
    let mut s = Session::new();
    s.execute("file.new", json!({"width": w, "height": h})).unwrap();
    let id = picture_layer(&mut s, w, h);
    add_stack(&mut s, id);
    // A dab inside, one at the picture's edge (its bounds grow), one far off.
    for (x, y) in [(300, 250), (w / 8 - 20, h / 2), (650, 30)] {
        dab(&mut s, id, x, y);
        let (now, full) = shown_and_full(&s, id);
        assert_close(&now, &full, &format!("dab at {x},{y}"));
    }
    // A setting low in the list, then a dab again.
    set_param(&mut s, id, 0, "radius", json!(5));
    dab(&mut s, id, 420, 260);
    let (now, full) = shown_and_full(&s, id);
    assert_close(&now, &full, "dab after a change");
}

#[test]
fn a_moved_layer_with_effects_looks_like_a_full_render() {
    let (w, h) = (700, 520);
    let mut s = Session::new();
    s.execute("file.new", json!({"width": w, "height": h})).unwrap();
    let id = picture_layer(&mut s, w, h);
    // Effects that move with their layer: blurs, sharpening, layer effects, adjustments.
    for (cmd, p) in [
        ("filter.blur.gaussianBlur", json!({"radius": 3})),
        ("layer.layerStyle.dropShadow", json!({})),
        ("filter.sharpen.unsharpMask", json!({"amount": 80, "radius": 2, "threshold": 0})),
        ("image.adjustments.hueSaturation", json!({"hue": 10})),
    ] {
        let mut p = p;
        p["layer"] = json!(id.0);
        s.execute(cmd, p).unwrap();
    }
    s.execute("layer.translate", json!({"layer": id.0, "dx": 7, "dy": -5})).unwrap();
    let (now, full) = shown_and_full(&s, id);
    assert_close(&now, &full, "moved layer");
    dab(&mut s, id, 300, 250);
    let (now, full) = shown_and_full(&s, id);
    assert_close(&now, &full, "dab after a move");
}

#[test]
fn a_dab_under_an_adjustment_layer_looks_like_a_full_render() {
    let (w, h) = (700, 520);
    let mut s = Session::new();
    s.execute("file.new", json!({"width": w, "height": h})).unwrap();
    let below = picture_layer(&mut s, w, h);
    s.execute("layer.new.effectLayer", json!({})).unwrap();
    let fx = s.active().unwrap().active_layer.unwrap();
    add_stack(&mut s, fx);
    for (x, y) in [(300, 250), (w / 8 - 20, h / 2)] {
        dab(&mut s, below, x, y);
        let doc = &s.active().unwrap().doc;
        let shown = doc.layer(fx).unwrap().surface().map(|s| s.read_region(doc.bounds())).unwrap();
        crate::smart_cmds::purge_stack_cache();
        let LayerContent::Smart(sm) = &doc.layer(fx).unwrap().content else { panic!("an Adjustment Layer is a smart layer") };
        let full = crate::smart_cmds::render(doc, sm).unwrap().unwrap().read_region(doc.bounds());
        assert_close(&shown, &full, &format!("dab at {x},{y} under the Adjustment Layer"));
    }
}
