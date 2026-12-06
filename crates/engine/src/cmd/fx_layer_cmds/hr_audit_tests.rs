//! fork: commands that must see layer effects in the filter stack (2026-12-06 audit,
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
