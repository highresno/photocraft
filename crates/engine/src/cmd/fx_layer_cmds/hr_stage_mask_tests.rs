//! fork(live-effects): a live effect's own mask (UPSTREAM.md › Live Effects): the layer shows
//! mix(unfiltered, filtered, mask) per pixel, across tiles, after every stroke.

use super::*;
use crate::Session;

/// The painted effect mask is process-wide UI state: these tests take turns.
static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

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
    // Far from the stroke, in a tile it touched, the mask stays white.
    let m = stage_mask_of(&s, id);
    assert!(m.value(250, 10) > 0.99 && m.value(20, 250) > 0.99, "{what}: untouched pixels stay white: {} {}", m.value(250, 10), m.value(20, 250));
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
    s.execute("paint.stroke", json!({"points": [[100, 100], [500, 100]], "size": 60, "hardness": 0.5, "color": "#ffffff", "target": "filterMask"})).unwrap();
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
    let _turn = TURN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    run(false);
    run(true);
}

/// The effect mask's right-click menu: disable, delete, invert, selection in and out.
#[test]
fn the_effect_mask_menu_edits_only_that_mask() {
    let _turn = TURN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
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

/// As the canvas draws it: the live preview under the stroke equals a full re-render, and the
/// commit's redraw area covers every pixel that changed (a narrower one left stale tiles).
#[test]
fn the_canvas_preview_and_redraw_match_a_full_render() {
    let _turn = TURN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    for top in [true, false] {
        let (mut s, id, _, _) = setup(false);
        s.execute("filter.noise.addNoise", json!({"amount": 40, "monochromatic": true, "seed": 7})).unwrap();
        let filters = s.active().unwrap().doc.layer(id).unwrap().filter_stack().unwrap().smart_filters.clone();
        assert_eq!(filters.len(), 2);
        // The noise (top) or the blur (under the noise).
        let sid = stage_id(&filters[if top { 1 } else { 0 }]).unwrap();
        set_stage_mask_target(id, Some(sid));
        let what = if top { "top effect" } else { "lower effect" };
        for (n, pts) in [json!([[40, 60], [300, 250], [560, 380]]), json!([[250, 30], [260, 200], [240, 400]])].into_iter().enumerate() {
            let before = flat(&s);
            let p = json!({"points": pts, "size": 80, "hardness": 0, "color": "#000000", "target": "filterMask"});
            let live = crate::brush_cmds::LiveStroke::begin(&s, &p).unwrap();
            // The preview: its document, re-rendered from scratch, looks the same.
            let shown = photocraft_compose::flatten(&live.doc).into_px();
            let mut fresh = (*live.doc).clone();
            crate::smart_cmds::purge_stack_cache();
            refresh_live_layer(&mut fresh, id).unwrap();
            let full = photocraft_compose::flatten(&fresh).into_px();
            assert!(max_diff(&shown, &full) < 2.0 / 255.0, "{what} stroke {n}: preview differs from a full render by {}", max_diff(&shown, &full));
            let mut p = p;
            p["seed"] = json!(live.seed);
            s.offer_live_stroke(live).unwrap();
            s.execute("paint.stroke", p).unwrap();
            let after = flat(&s);
            assert!(max_diff(&after, &full) < 2.0 / 255.0, "{what} stroke {n}: commit differs from the preview");
            let dmg = s.active().unwrap().last_damage;
            for y in 0..H {
                for x in 0..W {
                    let i = (y * W + x) as usize;
                    if max_diff(&[before[i]], &[after[i]]) > 1e-6 {
                        assert!(dmg.is_none_or(|r| r.contains(x, y)), "{what} stroke {n}: ({x}, {y}) changed outside the redraw {dmg:?}");
                    }
                }
            }
        }
        set_stage_mask_target(id, None);
    }
}

/// fork(live-effects, masks): Select and Mask writes its refined edge into the targeted effect mask
/// (UPSTREAM.md › Select and Mask on effect masks).
#[test]
fn select_and_mask_refines_an_effect_mask() {
    let _turn = TURN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mut s, id, original, blurred) = setup(false);
    let sid = stage_id(&s.active().unwrap().doc.layer(id).unwrap().filter_stack().unwrap().smart_filters[0]).unwrap();
    // Without a targeted effect mask the output is refused.
    s.execute("select.all", json!({})).unwrap();
    assert!(s.execute("select.refineEdge", json!({"output": "effectMask"})).is_err());
    s.execute("select.deselect", json!({})).unwrap();
    set_stage_mask_target(id, Some(sid));
    s.edit("half", |doc, _| {
        let mut sel = Surface::new(PixelFormat::GRAY8);
        sel.fill_rect(Rect::new(0, 0, W / 2, H), &[1.0]);
        doc.selection = Some(sel);
        Ok(())
    })
    .unwrap();
    s.execute("select.refineEdge", json!({"output": "effectMask", "feather": 6})).unwrap();
    assert!(s.active().unwrap().doc.selection.is_none(), "the selection is used up");
    let m = stage_mask_of(&s, id);
    assert!(m.value(50, 50) > 0.9 && m.value(500, 50) < 0.1, "the left half shows the effect");
    assert!((1..20).any(|d| { let v = m.value(W / 2 - 10 + d, 200); v > 0.05 && v < 0.95 }), "a feathered edge");
    let px = flat(&s);
    let at = |v: &Vec<[f32; 4]>, x: i32, y: i32| v[(y * W + x) as usize];
    let near = |a: [f32; 4], b: [f32; 4]| (0..3).all(|c| (a[c] - b[c]).abs() < 3.0 / 255.0);
    assert!(near(at(&px, 50, 50), at(&blurred, 50, 50)) && near(at(&px, 500, 50), at(&original, 500, 50)), "the render follows the mask");
    // With no selection, the effect mask itself is the start and the default output.
    let out = s.execute("select.refineEdge", json!({"contrast": 50})).unwrap();
    assert_eq!(out["output"], "effectMask");
    assert!(s.execute("select.refineEdge", json!({"output": "bogus"})).is_err());
    set_stage_mask_target(id, None);
}
