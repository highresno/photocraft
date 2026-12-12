//! fork(live-effects): commands that must see layer effects in the filter stack (2026-12-06 audit,
//! UPSTREAM.md › Live Effects › Audit fixes).

use super::*;
use crate::Session;

/// A red square on a new layer with a drop shadow, which lives in the layer's filter stack.
fn shadowed() -> (Session, LayerId) {
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 64, "height": 64})).unwrap();
    s.execute("layer.new.layer", json!({})).unwrap();
    s.execute("selection.all", json!({})).ok();
    s.edit("square", |doc, active| {
        let surf = doc.layer_mut(active.unwrap()).unwrap().surface_mut().unwrap();
        let fmt = surf.format();
        let r = Rect::new(20, 20, 40, 40);
        let px: Vec<f32> = (0..r.width() * r.height()).flat_map(|_| photocraft_raster::from_rgba(&fmt, [1.0, 0.0, 0.0, 1.0])).collect();
        surf.write_region(r, &px);
        Ok(())
    })
    .unwrap();
    s.execute("selection.deselect", json!({})).ok();
    s.execute("layer.layerStyle.dropShadow", json!({"distance": 6, "size": 4})).unwrap();
    // The Effects list moves a new effect into the stack, as the panel does.
    s.execute(STACK_STYLE, json!({})).unwrap();
    let id = s.active().unwrap().active_layer.unwrap();
    let l = s.active().unwrap().doc.layer(id).unwrap();
    assert!(l.effects.items.is_empty(), "the shadow went into the stack");
    assert_eq!(stage_effects(l).len(), 1);
    (s, id)
}

fn shadow_distance(s: &Session, id: LayerId) -> f32 {
    match stage_effects(s.active().unwrap().doc.layer(id).unwrap()).first() {
        Some(photocraft_doc::Effect::DropShadow(d)) => d.distance,
        other => panic!("no drop shadow: {other:?}"),
    }
}

#[test]
fn hide_all_effects_sees_stacked_effects() {
    let (mut s, id) = shadowed();
    assert!(s.execute("layer.layerStyle.hideAllEffects", json!({})).is_ok());
    assert!(!s.active().unwrap().doc.layer(id).unwrap().effects.enabled);
    assert!(s.execute("layer.setEffectsVisible", json!({"visible": true})).is_ok());
    assert!(s.active().unwrap().doc.layer(id).unwrap().effects.enabled);
}

#[test]
fn scale_effects_and_image_size_scale_stacked_effects() {
    let (mut s, id) = shadowed();
    let before = shadow_distance(&s, id);
    s.execute("layer.layerStyle.scaleEffects", json!({"scale": 200})).unwrap();
    assert!(shadow_distance(&s, id) > before * 1.5, "Scale Effects grew the stacked shadow");
    let now = shadow_distance(&s, id);
    s.execute("image.imageSize", json!({"width": 32, "height": 32, "scaleStyles": true})).unwrap();
    assert!(shadow_distance(&s, id) < now, "Image Size scaled the stacked shadow down");
}

#[test]
fn create_layer_takes_stacked_effects_out() {
    let (mut s, id) = shadowed();
    let n = s.active().unwrap().doc.layers.len();
    let r = s.execute("layer.layerStyle.createLayer", json!({})).unwrap();
    assert_eq!(r["layers"], 1);
    let d = s.active().unwrap();
    assert!(d.doc.layers.len() > n, "a layer for the shadow");
    assert!(stage_effects(d.doc.layer(id).unwrap()).is_empty(), "the shadow left the stack");
}

/// fork(live-effects): a type layer with a shadow first and a blur after goes to PSD as a Smart Object holding
/// the text (shadow on it) with the blur as a Smart Filter, so the text stays editable in
/// Photoshop instead of becoming pixels (UPSTREAM.md › Live Effects).
#[test]
fn type_with_a_shadow_then_a_blur_stays_text_inside_a_smart_object_in_psd() {
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 160, "height": 80})).unwrap();
    s.execute("type.create", json!({"x": 8, "y": 50, "text": "Hello", "size": 36})).unwrap();
    s.execute("layer.layerStyle.dropShadow", json!({"distance": 4, "size": 3})).unwrap();
    s.execute(STACK_STYLE, json!({})).unwrap();
    s.execute("filter.blur.gaussianBlur", json!({"radius": 2})).unwrap();
    let doc = &s.active().unwrap().doc;
    let bytes = photocraft_io::export(doc, "psd", &Default::default()).unwrap().bytes;
    let count = |needle: &[u8]| bytes.windows(needle.len()).filter(|w| *w == needle).count();
    assert!(count(b"SoLd") > 0, "written as a Smart Object");
    assert!(count(b"filterFX") > 0, "with the blur as a Smart Filter");
    assert!(count(b"TySh") > 0, "and real text inside it");
}
