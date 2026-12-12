//! fork(live-effects): Effects on a group run on its children's composite (UPSTREAM.md › Live Effects).

use super::*;
use crate::Session;

fn alpha_at(s: &Session, x: i32, y: i32) -> f32 {
    let doc = &s.active().unwrap().doc;
    let buf = photocraft_compose::flatten(doc);
    buf.get(x, y)[3]
}

/// A red square on a layer inside a group, the group active.
fn grouped() -> (Session, LayerId, LayerId) {
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 64, "height": 64, "background": "transparent"})).unwrap();
    s.execute("layer.new.layer", json!({})).unwrap();
    let child = s.active().unwrap().active_layer.unwrap();
    s.edit("square", |doc, _| {
        let surf = doc.layer_mut(child).unwrap().surface_mut().unwrap();
        let fmt = surf.format();
        let r = Rect::new(20, 20, 40, 40);
        let px: Vec<f32> = (0..r.width() * r.height()).flat_map(|_| photocraft_raster::from_rgba(&fmt, [1.0, 0.0, 0.0, 1.0])).collect();
        surf.write_region(r, &px);
        Ok(())
    })
    .unwrap();
    s.execute("layer.groupLayers", json!({})).unwrap();
    let group = s.active().unwrap().active_layer.unwrap();
    assert!(s.active().unwrap().doc.layer(group).unwrap().is_group());
    (s, group, child)
}

#[test]
fn a_filter_on_a_group_is_a_live_effect_on_its_composite() {
    let (mut s, group, child) = grouped();
    assert_eq!(alpha_at(&s, 17, 30), 0.0, "nothing outside the square before");
    s.execute("filter.blur.gaussianBlur", json!({"radius": 4})).unwrap();
    let doc = &s.active().unwrap().doc;
    let g = doc.layer(group).unwrap();
    assert!(g.is_group(), "the group stays a group");
    assert!(g.live_group(), "the group shows its Effects");
    assert!(doc.layer(child).unwrap().effects.live.is_none(), "the child is untouched");
    assert!(alpha_at(&s, 17, 30) > 0.0, "the blur spreads past the square");
}

#[test]
fn editing_a_child_re_renders_the_group_effects() {
    let (mut s, _group, child) = grouped();
    s.execute("filter.blur.gaussianBlur", json!({"radius": 4})).unwrap();
    assert_eq!(alpha_at(&s, 4, 4), 0.0);
    s.edit("corner", |doc, _| {
        let surf = doc.layer_mut(child).unwrap().surface_mut().unwrap();
        let fmt = surf.format();
        let r = Rect::new(0, 0, 8, 8);
        let px: Vec<f32> = (0..r.width() * r.height()).flat_map(|_| photocraft_raster::from_rgba(&fmt, [0.0, 0.0, 1.0, 1.0])).collect();
        surf.write_region(r, &px);
        Ok(())
    })
    .unwrap();
    let a = alpha_at(&s, 4, 4);
    assert!(a > 0.0, "the new corner shows through the group's blur");
    assert!(alpha_at(&s, 10, 4) > 0.0, "and is blurred past its edge");
}

#[test]
fn hiding_the_effects_shows_the_children_again() {
    let (mut s, group, _child) = grouped();
    s.execute("filter.blur.gaussianBlur", json!({"radius": 4})).unwrap();
    s.edit("hide", |doc, _| {
        doc.layer_mut(group).unwrap().effects.enabled = false;
        Ok(())
    })
    .unwrap();
    assert!(!s.active().unwrap().doc.layer(group).unwrap().live_group());
    assert_eq!(alpha_at(&s, 17, 30), 0.0, "no blur without the Effects");
    assert_eq!(alpha_at(&s, 30, 30), 1.0, "the square still shows");
}

/// A layer filled with one colour, made active.
fn filled(rgba: [f32; 4]) -> (Session, LayerId) {
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 32, "height": 32, "background": "transparent"})).unwrap();
    s.execute("layer.new.layer", json!({})).unwrap();
    let id = s.active().unwrap().active_layer.unwrap();
    s.edit("fill", |doc, _| {
        let surf = doc.layer_mut(id).unwrap().surface_mut().unwrap();
        let fmt = surf.format();
        let r = Rect::new(0, 0, 32, 32);
        let px: Vec<f32> = (0..r.width() * r.height()).flat_map(|_| photocraft_raster::from_rgba(&fmt, rgba)).collect();
        surf.write_region(r, &px);
        Ok(())
    })
    .unwrap();
    (s, id)
}

#[test]
fn a_filter_on_one_colour_channel_is_live_and_leaves_the_others() {
    let (mut s, id) = filled([0.8, 0.8, 0.8, 1.0]);
    // Solarize turns values above half into their inverse: 0.8 becomes 0.2.
    s.execute("filter.stylize.solarize", json!({"target": {"colors": [0]}})).unwrap();
    let doc = &s.active().unwrap().doc;
    let l = doc.layer(id).unwrap();
    assert!(l.effects.live.is_some(), "the filter is live");
    let src = l.source_surface().unwrap().rgba(5, 5);
    assert!((src[0] - 0.8).abs() < 0.01, "the pixels themselves are untouched");
    let shown = photocraft_compose::flatten(doc).get(5, 5);
    assert!(shown[0] < 0.3, "red is solarized: {shown:?}");
    assert!((shown[1] - 0.8).abs() < 0.02 && (shown[2] - 0.8).abs() < 0.02, "green and blue stay: {shown:?}");
}

#[test]
fn moving_a_layer_moves_its_effect_masks() {
    let (mut s, id) = filled([1.0, 0.0, 0.0, 1.0]);
    s.execute("filter.stylize.solarize", json!({})).unwrap();
    // Paint the effect's mask black in one corner.
    s.edit("mask", |doc, _| {
        let l = doc.layer_mut(id).unwrap();
        let (_, m) = l.effects.stage_masks.first_mut().unwrap();
        m.surface.fill_rect(Rect::new(0, 0, 4, 4), &[0.0]);
        Ok(())
    })
    .unwrap();
    s.execute("layer.translate", json!({"dx": 10, "dy": 10})).unwrap();
    let l = s.active().unwrap().doc.layer(id).unwrap();
    let (_, m) = l.effects.stage_masks.first().unwrap();
    assert!(m.surface.pixel(12, 12)[0] < 0.5, "the painted corner moved with the layer");
    assert!(m.surface.pixel(1, 1)[0] > 0.5, "and left its old place");
}

#[test]
fn effect_mask_options_soften_and_thin_the_mask() {
    let (mut s, id) = filled([0.8, 0.8, 0.8, 1.0]);
    s.execute("filter.stylize.solarize", json!({})).unwrap();
    let stage = s.active().unwrap().doc.layer(id).unwrap().effects.stage_masks[0].0;
    // Show the effect on the right half only.
    s.execute("select.rect", json!({"x": 16, "y": 0, "width": 16, "height": 32})).unwrap();
    s.execute("layer.liveEffects.stageMask", json!({"stage": stage, "action": "fromSelection"})).unwrap();
    s.execute("selection.deselect", json!({})).ok();
    let red = |s: &Session, x| photocraft_compose::flatten(&s.active().unwrap().doc).get(x, 16)[0];
    let hard = red(&s, 15);
    assert!(hard > 0.7, "left of the edge the effect is hidden: {hard}");
    s.execute("layer.liveEffects.stageMask", json!({"stage": stage, "action": "options", "feather": 6})).unwrap();
    let soft = red(&s, 15);
    assert!(soft < hard - 0.05, "a feathered edge lets some effect in: {soft} vs {hard}");
    s.execute("layer.liveEffects.stageMask", json!({"stage": stage, "action": "options", "feather": 0, "density": 50})).unwrap();
    let thin = red(&s, 4);
    assert!(thin < 0.7 && thin > 0.3, "half density shows the effect half: {thin}");
    assert!(s.execute("layer.liveEffects.stageMask", json!({"stage": stage, "action": "options", "density": 400})).is_err());
}

#[test]
fn a_group_with_a_blur_goes_to_psd_as_a_smart_object_with_its_filter() {
    let (mut s, _group, _child) = grouped();
    s.execute("filter.blur.gaussianBlur", json!({"radius": 4})).unwrap();
    let doc = &s.active().unwrap().doc;
    let bytes = photocraft_io::export(doc, "psd", &Default::default()).unwrap().bytes;
    let has = |needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
    assert!(has(b"SoLd"), "the group is written as a Smart Object");
    assert!(has(b"filterFX"), "its blur is written as a Smart Filter");
    let back = photocraft_io::import("x.psd", &bytes).unwrap();
    assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    let back = back.document;
    assert!(back.layers.iter().any(|l| l.is_group() && l.live_group()), "Photo opens its own group again");
}

/// fork(live-effects): a fill layer (a new document's Background) takes filters as Effects on its fill.
#[test]
fn a_filter_on_a_fill_layer_is_a_live_effect_on_its_fill() {
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 32, "height": 32, "background": "transparent"})).unwrap();
    s.execute("layer.newFillLayer.solidColor", json!({"color": [0.8, 0.2, 0.2]})).unwrap();
    let fill = s.active().unwrap().active_layer.unwrap();
    let before = photocraft_compose::flatten(&s.active().unwrap().doc);
    s.execute("filter.noise.addNoise", json!({"amount": 40, "seed": 2})).unwrap();
    let doc = &s.active().unwrap().doc;
    let l = doc.layer(fill).unwrap();
    assert!(matches!(l.content, LayerContent::Fill(_)), "the fill stays a fill layer");
    assert!(l.live_view().is_some(), "and shows its Effects");
    let after = photocraft_compose::flatten(doc);
    let changed = (0..32).any(|x| before.get(x, 7) != after.get(x, 7));
    assert!(changed, "the noise shows on the canvas");
}
