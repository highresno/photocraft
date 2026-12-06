//! fork: a live effect's own mask (UPSTREAM.md › Live Effects): the layer shows
//! mix(unfiltered, filtered, mask) per pixel, across tiles, after every stroke.

use super::*;
use crate::Session;

const W: i32 = 600;
const H: i32 = 420;

fn setup(smart: bool) -> (Session, LayerId, Vec<[f32; 4]>, Vec<[f32; 4]>) {
    let mut s = Session::new();
    s.execute("file.new", json!({"width": W, "height": H, "depth": 8})).unwrap();
    s.execute("layer.new.layer", json!({})).unwrap();
    s.edit("setup", |doc, active| {
        let surf = doc.layer_mut(active.unwrap()).unwrap().surface_mut().unwrap();
        let fmt = surf.format();
        let r = Rect::new(0, 0, W, H);
        let mut data = Vec::new();
        for y in r.y0..r.y1 {
            for x in r.x0..r.x1 {
                // Hard stripes: a blur changes them a lot, so a missed mask shows.
                let v = if (x / 3 + y / 5) % 2 == 0 { 0.1 } else { 0.9 };
                data.extend(photocraft_raster::from_rgba(&fmt, [v, 1.0 - v, 0.5, 1.0]));
            }
        }
        surf.write_region(r, &data);
        Ok(())
    })
    .unwrap();
    if smart {
        s.execute("layer.smartObjects.convertToSmartObject", json!({})).unwrap();
    }
    let id = s.active().unwrap().active_layer.unwrap();
    let original = flat(&s);
    s.execute("filter.blur.gaussianBlur", json!({"radius": 4})).unwrap();
    let blurred = flat(&s);
    assert!(max_diff(&original, &blurred) > 0.2, "the blur shows");
    (s, id, original, blurred)
}

fn flat(s: &Session) -> Vec<[f32; 4]> {
    photocraft_compose::flatten(&s.active().unwrap().doc).into_px()
}

fn max_diff(a: &[[f32; 4]], b: &[[f32; 4]]) -> f32 {
    a.iter().zip(b).flat_map(|(p, q)| (0..4).map(move |c| (p[c] - q[c]).abs())).fold(0.0, f32::max)
}

fn stage_mask_of(s: &Session, id: LayerId) -> photocraft_doc::LayerMask {
    let l = s.active().unwrap().doc.layer(id).unwrap().clone();
    let sid = stage_id(&l.filter_stack().unwrap().smart_filters[0]).unwrap();
    l.effects.stage_masks.iter().find(|(m, _)| *m == sid).map(|(_, m)| m.clone()).unwrap()
}

/// Every pixel is the mask's mix of the unfiltered and the filtered image.
fn check(s: &Session, id: LayerId, original: &[[f32; 4]], blurred: &[[f32; 4]], what: &str) {
    let mask = stage_mask_of(s, id);
    let mut m = Vec::new();
    mask.values_into(Rect::new(0, 0, W, H), &mut m);
    assert!(m.iter().any(|v| *v < 0.01), "{what}: the stroke reached the stage mask");
    assert!(m.iter().any(|v| *v > 0.05 && *v < 0.95), "{what}: soft edges");
    let px = flat(s);
    let mut worst = (0.0f32, 0, 0);
    for y in 0..H {
        for x in 0..W {
            let i = (y * W + x) as usize;
            let k = m[i];
            for c in 0..3 {
                let want = original[i][c] + (blurred[i][c] - original[i][c]) * k;
                let d = (px[i][c] - want).abs();
                if d > worst.0 {
                    worst = (d, x, y);
                }
            }
        }
    }
    assert!(worst.0 < 3.0 / 255.0, "{what}: pixel ({}, {}) is off by {}", worst.1, worst.2, worst.0);
}

fn run(smart: bool) {
    let (mut s, id, original, blurred) = setup(smart);
    let sid = stage_id(&s.active().unwrap().doc.layer(id).unwrap().filter_stack().unwrap().smart_filters[0]).unwrap();
    set_stage_mask_target(id, Some(sid));
    let what = if smart { "smart object" } else { "pixel layer" };
    // A soft stroke across tile edges, committed directly.
    s.execute("paint.stroke", json!({"points": [[40, 60], [300, 250], [560, 380]], "size": 70, "hardness": 0, "color": "#000000", "target": "filterMask"}))
        .unwrap();
    check(&s, id, &original, &blurred, &format!("{what}, first stroke"));
    // A second stroke the way the Brush tool draws it: live, then committed with its pixels.
    let p = json!({"points": [[250, 30], [260, 200], [240, 400]], "size": 90, "hardness": 0, "color": "#000000", "target": "filterMask"});
    // (A smart object has no pixels to paint live; the Brush commits its stroke directly there.)
    let mut p = p;
    if let Ok(live) = crate::brush_cmds::LiveStroke::begin(&s, &p) {
        p["seed"] = json!(live.seed);
        s.offer_live_stroke(live).unwrap();
    }
    s.execute("paint.stroke", p).unwrap();
    check(&s, id, &original, &blurred, &format!("{what}, live stroke"));
    // Painting white brings the effect back there.
    s.execute("paint.stroke", json!({"points": [[100, 100], [500, 100]], "size": 60, "hardness": 0.5, "color": "#ffffff", "target": "filterMask"}))
        .unwrap();
    check(&s, id, &original, &blurred, &format!("{what}, white stroke"));
    // Undo and redo show the same mix.
    s.execute("edit.undo", json!({})).unwrap();
    check(&s, id, &original, &blurred, &format!("{what}, undo"));
    s.execute("edit.redo", json!({})).unwrap();
    check(&s, id, &original, &blurred, &format!("{what}, redo"));
    set_stage_mask_target(id, None);
}

#[test]
fn a_painted_effect_mask_mixes_every_pixel() {
    run(false);
    run(true);
}

/// The effect mask's right-click menu: disable, delete, invert, selection in and out.
#[test]
fn the_effect_mask_menu_edits_only_that_mask() {
    let (mut s, id, original, blurred) = setup(false);
    let sid = stage_id(&s.active().unwrap().doc.layer(id).unwrap().filter_stack().unwrap().smart_filters[0]).unwrap();
    let at = |v: &Vec<[f32; 4]>, x: i32, y: i32| v[(y * W + x) as usize];
    let near = |a: [f32; 4], b: [f32; 4]| (0..3).all(|c| (a[c] - b[c]).abs() < 3.0 / 255.0);
    let mask = |s: &mut Session, action: &str, extra: Value| {
        let mut p = json!({"layer": id.0, "stage": sid, "action": action});
        if let (Some(o), Some(e)) = (p.as_object_mut(), extra.as_object()) {
            o.extend(e.clone());
        }
        s.execute("layer.liveEffects.stageMask", p)
    };
    // Mask from a selection on the left half: the blur shows only there.
    s.execute("select.all", json!({})).unwrap();
    s.edit("half", |doc, _| {
        let mut sel = Surface::new(PixelFormat::GRAY8);
        sel.fill_rect(Rect::new(0, 0, W / 2, H), &[1.0]);
        doc.selection = Some(sel);
        Ok(())
    })
    .unwrap();
    mask(&mut s, "fromSelection", json!({})).unwrap();
    let px = flat(&s);
    assert!(near(at(&px, 50, 50), at(&blurred, 50, 50)) && near(at(&px, 500, 50), at(&original, 500, 50)), "selected half only");
    // Invert: the other half.
    mask(&mut s, "invert", json!({})).unwrap();
    let px = flat(&s);
    assert!(near(at(&px, 50, 50), at(&original, 50, 50)) && near(at(&px, 500, 50), at(&blurred, 500, 50)), "inverted");
    // Disabled: the effect everywhere, the mask kept.
    mask(&mut s, "toggle", json!({})).unwrap();
    assert!(near(at(&flat(&s), 50, 50), at(&blurred, 50, 50)), "disabled shows the effect");
    assert!(!stage_mask_of(&s, id).enabled);
    mask(&mut s, "toggle", json!({})).unwrap();
    // To selection: the mask's white half.
    mask(&mut s, "toSelection", json!({"operation": "new"})).unwrap();
    let sel = s.active().unwrap().doc.selection.clone().unwrap();
    assert!(sel.pixel(500, 50)[0] > 0.9 && sel.pixel(50, 50)[0] < 0.1);
    // Delete: white again, the blur everywhere.
    mask(&mut s, "delete", json!({})).unwrap();
    assert!(near(at(&flat(&s), 500, 50), at(&blurred, 500, 50)) && near(at(&flat(&s), 50, 50), at(&blurred, 50, 50)));
    assert!(mask(&mut s, "nonsense", json!({})).is_err());
    assert!(s.execute("layer.liveEffects.stageMask", json!({"layer": id.0, "stage": 999, "action": "invert"})).is_err());
}
