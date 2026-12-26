//! fork(live-effects): every effect works the same on a pixel layer, a Vector layer and one shape inside it
//! (UPSTREAM.md › Effects work the same everywhere). A new effect joins the lists below; one that
//! can't work on a kind of layer is listed with the reason.

use super::*;
use crate::Session;

const BG: &str = "#808080";
const SQUARE: [i32; 4] = [60, 60, 60, 60];

#[derive(Clone, Copy, Debug)]
enum Kind {
    Pixel,
    Vector,
    Shape,
}

/// A blue square on grey, as `kind`: the layer to put effects on.
fn square(kind: Kind) -> (Session, LayerId) {
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 200, "height": 200, "background": BG})).unwrap();
    if let Kind::Pixel = kind {
        s.execute("layer.new.layer", json!({})).unwrap();
        let id = s.active().unwrap().active_layer.unwrap();
        s.edit("square", |doc, _| {
            let surf = doc.layer_mut(id).unwrap().surface_mut().unwrap();
            let fmt = surf.format();
            let r = Rect::new(SQUARE[0], SQUARE[1], SQUARE[0] + SQUARE[2], SQUARE[1] + SQUARE[3]);
            let px: Vec<f32> = (0..r.width() * r.height()).flat_map(|_| photocraft_raster::from_rgba(&fmt, [0.1, 0.3, 0.8, 1.0])).collect();
            surf.write_region(r, &px);
            Ok(())
        })
        .unwrap();
        return (s, id);
    }
    let shape = LayerId(s.execute("shape.create", json!({"rect": SQUARE, "fill": "#1a4dcc"})).unwrap()["layer"].as_u64().unwrap());
    s.edit("wrap", |doc, _| {
        crate::hr_vector_layer::adopt_loose(doc);
        Ok(())
    })
    .unwrap();
    let v = crate::hr_vector_layer::owner(&s.active().unwrap().doc, shape).unwrap();
    let id = if let Kind::Vector = kind { v } else { shape };
    s.execute("layer.select", json!({"layer": id.0})).unwrap();
    (s, id)
}

fn picture(s: &Session) -> Vec<[f32; 4]> {
    let b = photocraft_compose::flatten(&s.active().unwrap().doc);
    (0..200).step_by(2).flat_map(|y| (0..200).step_by(2).map(move |x| (x, y))).map(|(x, y)| b.get(x, y)).map(|p| [p[0], p[1], p[2], p[3]]).collect()
}

fn changed(a: &[[f32; 4]], b: &[[f32; 4]]) -> usize {
    a.iter().zip(b).filter(|(p, q)| p.iter().zip(q.iter()).any(|(x, y)| (x - y).abs() > 1.0 / 255.0)).count()
}

const STYLES: [&str; 10] = ["dropShadow", "stroke", "outerGlow", "innerShadow", "innerGlow", "bevelEmboss", "satin", "colorOverlay", "gradientOverlay", "patternOverlay"];

fn add_style(s: &mut Session, id: LayerId, kind: &str) {
    s.execute(&format!("layer.layerStyle.{kind}"), json!({"layer": id.0})).unwrap_or_else(|e| panic!("{kind}: {e}"));
    s.execute("layer.liveEffects.stackStyle", json!({"layer": id.0})).unwrap_or_else(|e| panic!("{kind} into the list: {e}"));
}

#[test]
fn every_layer_effect_shows_on_every_kind_of_layer() {
    let mut missing = Vec::new();
    for kind in [Kind::Pixel, Kind::Vector, Kind::Shape] {
        for style in STYLES {
            let (mut s, id) = square(kind);
            let before = picture(&s);
            add_style(&mut s, id, style);
            if changed(&before, &picture(&s)) == 0 {
                missing.push(format!("{style} on {kind:?}"));
            }
        }
    }
    assert!(missing.is_empty(), "effects that showed nothing: {missing:?}");
}

const FILTERS: [(&str, &str); 21] = [
    ("image.adjustments.equalize", "{}"),
    ("image.adjustments.replaceColor", r##"{"color": "#1a4dcc", "hue": 120}"##),
    ("image.adjustments.matchColor", r#"{"luminance": 160}"#),
    ("filter.blur.gaussianBlur", r#"{"radius": 4}"#),
    ("filter.blur.motionBlur", r#"{"distance": 12}"#),
    ("filter.distort.twirl", r#"{"angle": 200}"#),
    ("filter.pixelate.mosaic", r#"{"cellSize": 9}"#),
    // UPSTREAM.md › Light Leak, Bokeh and Dust
    ("filter.render.hrLightLeak", r#"{"leaks": 2, "x1": 0.5, "y1": 0.5, "size1": 40}"#),
    ("filter.render.hrBokeh", r#"{"amount": 80}"#),
    ("filter.render.hrDust", r#"{"amount": 90}"#),
    ("filter.stylize.hrExtrude", r#"{"depth": 20}"#), // fork(pixel-effects): UPSTREAM.md › Extrude
    ("filter.render.hrFractalNoise", r#"{}"#), // fork(pixel-effects): UPSTREAM.md › Fractal Noise
    // fork(pixel-effects): UPSTREAM.md › Camera and retro effects
    ("filter.camera.hrChromaticAberration", r#"{"type": "straight", "distance": 10}"#),
    ("filter.camera.hrVignette", r#"{"amount": -100, "midpoint": 0}"#),
    ("filter.camera.hrFilmGrain", r#"{"amount": 100}"#),
    ("filter.retro.hrGlitch", r#"{"slices": 100, "shift": 40}"#),
    ("filter.retro.hrVhs", r#"{}"#),
    ("filter.retro.hrTextArt", r#"{"cellSize": 8}"#),
    // fork(pixel-effects): UPSTREAM.md › Puppet and Perspective Warp effects
    ("filter.distort.hrPuppetWarp", r#"{"mode": "rigid", "pins": [{"src": [90, 90], "dst": [100, 96]}]}"#),
    ("filter.distort.hrPerspectiveWarp", r#"{"planes": [{"src": [[60, 60], [120, 60], [120, 120], [60, 120]], "dst": [[40, 50], [140, 60], [120, 120], [60, 120]]}]}"#),
    ("filter.render.hrDepthFog", r##"{"depthFrom": "gradient", "density": 100, "autoColor": false, "color": "#ffffff"}"##),
];

#[test]
fn every_pixel_effect_shows_on_every_kind_of_layer() {
    crate::fx_layer_cmds::live_adjustments_for_test();
    let mut missing = Vec::new();
    for kind in [Kind::Pixel, Kind::Vector, Kind::Shape] {
        for (cmd, p) in FILTERS {
            let (mut s, _) = square(kind);
            let before = picture(&s);
            s.execute(cmd, serde_json::from_str(p).unwrap()).unwrap_or_else(|e| panic!("{cmd} on {kind:?}: {e}"));
            if changed(&before, &picture(&s)) == 0 {
                missing.push(format!("{cmd} on {kind:?}"));
            }
        }
    }
    assert!(missing.is_empty(), "effects that showed nothing: {missing:?}");
}

/// The adjustments that once edited pixels only go on live on every other kind of layer too.
#[test]
fn equalize_replace_and_match_color_go_live_on_groups_text_and_smart_objects() {
    crate::fx_layer_cmds::live_adjustments_for_test();
    for cmd in ["image.adjustments.equalize", "image.adjustments.replaceColor", "image.adjustments.matchColor"] {
        for kind in ["group", "smart", "text", "adjustment"] {
            let (mut s, _) = square(Kind::Pixel);
            match kind {
                "group" => s.execute("layer.groupLayers", json!({})),
                "smart" => s.execute("layer.smartObjects.convertToSmartObject", json!({})),
                "text" => s.execute("type.create", json!({"x": 20, "y": 80, "text": "Hi", "size": 40})),
                _ => s.execute("layer.new.effectLayer", json!({})),
            }
            .unwrap_or_else(|e| panic!("{kind}: {e}"));
            s.execute(cmd, json!({"color": "#1a4dcc"})).unwrap_or_else(|e| panic!("{cmd} on {kind}: {e}"));
            let st = s.active().unwrap();
            let l = st.doc.layer(st.active_layer.unwrap()).unwrap();
            let on = l.filter_stack().is_some_and(|f| f.smart_filters.iter().any(|x| x.command == cmd));
            assert!(on, "{cmd} on {kind}");
        }
    }
}

/// Picture Frame, Tree and Flame join the layer's Effects on every kind of layer, instead of
/// drawing on a new pixel layer above a Vector layer or shape.
#[test]
fn drawn_render_effects_stay_live_on_every_kind_of_layer() {
    for kind in [Kind::Pixel, Kind::Vector, Kind::Shape] {
        for cmd in ["filter.render.pictureFrame", "filter.render.tree"] {
            let (mut s, id) = square(kind);
            let layers = s.active().unwrap().doc.layers.len();
            let r = s.execute(cmd, json!({})).unwrap_or_else(|e| panic!("{cmd} on {kind:?}: {e}"));
            assert_eq!(r["newLayer"], json!(false), "{cmd} on {kind:?}");
            let doc = &s.active().unwrap().doc;
            assert_eq!(doc.layers.len(), layers, "{cmd} on {kind:?} added a layer");
            assert!(doc.layer(id).and_then(|l| l.filter_stack()).is_some_and(|sm| sm.smart_filters.iter().any(|f| f.command == cmd)), "{cmd} on {kind:?}");
        }
    }
}

/// Vector effects that change a lone square with their defaults (Symmetry, Trim, Lattice, Blend
/// and Copy Shape need a second shape or settings first). On a pixel layer they can't run: they
/// change outlines.
const VECTOR_FX: [(&str, &str); 6] = [
    ("vector.fx.roughen", "{}"),
    ("vector.fx.zigZag", "{}"),
    ("vector.fx.twist", r#"{"angle": 45}"#),
    ("vector.fx.repeat", r#"{"mode": "grid", "cols": 2, "rows": 1, "spacing": [70, 0]}"#),
    ("vector.fx.halftone", "{}"),
    ("vector.fx.lineFill", "{}"),
];

#[test]
fn every_vector_effect_shows_on_a_vector_layer_and_on_one_shape() {
    let mut missing = Vec::new();
    for kind in [Kind::Vector, Kind::Shape] {
        for (cmd, p) in VECTOR_FX {
            let (mut s, id) = square(kind);
            let before = picture(&s);
            let mut p: Value = serde_json::from_str(p).unwrap();
            p["layer"] = json!(id.0);
            s.execute(cmd, p).unwrap_or_else(|e| panic!("{cmd} on {kind:?}: {e}"));
            if changed(&before, &picture(&s)) == 0 {
                missing.push(format!("{cmd} on {kind:?}"));
            }
        }
    }
    assert!(missing.is_empty(), "effects that showed nothing: {missing:?}");
}

/// The bug Magnus met: Roughen on the Vector layer, a blur added to one shape showed only once
/// Roughen was edited.
#[test]
fn a_blur_on_a_shape_under_roughen_shows_at_once() {
    let (mut s, shape) = square(Kind::Shape);
    let v = crate::hr_vector_layer::owner(&s.active().unwrap().doc, shape).unwrap();
    s.execute("vector.fx.roughen", json!({"layer": v.0, "size": 4})).unwrap();
    s.execute("layer.select", json!({"layer": shape.0})).unwrap();
    let before = picture(&s);
    s.execute("filter.blur.gaussianBlur", json!({"radius": 8})).unwrap();
    assert!(changed(&before, &picture(&s)) > 100, "the blur shows");
    // And follows its settings.
    let blurred = picture(&s);
    s.execute("layer.smartFilter.setParams", json!({"layer": shape.0, "index": 0, "params": {"radius": 2}})).unwrap();
    assert!(changed(&blurred, &picture(&s)) > 0, "a new radius shows");
}

/// Copies made by Repeat share one run of the shape's pixel effects (a generated group), as in
/// Vector: a shadow falls behind all of them together.
#[test]
fn copies_share_one_run_of_the_shapes_pixel_effects() {
    let (mut s, shape) = square(Kind::Shape);
    s.execute("vector.fx.repeat", json!({"layer": shape.0, "mode": "grid", "cols": 2, "rows": 1, "spacing": [70, 0]})).unwrap();
    s.execute("filter.blur.gaussianBlur", json!({"radius": 4})).unwrap();
    let doc = &s.active().unwrap().doc;
    let groups: Vec<_> = doc.walk().into_iter().filter(|(_, _, l)| l.is_group() && crate::cmd::hr_vector_fx::is_generated(l)).map(|(_, _, l)| l.clone()).collect();
    assert_eq!(groups.len(), 1, "one group holds the copies");
    let g = &groups[0];
    assert!(g.children().unwrap().len() >= 2, "both copies in it");
    assert!(g.children().unwrap().iter().all(|c| c.effects.live.is_none()), "the copies carry no effects of their own");
    assert!(g.live_group(), "the group runs the blur");
    // The second copy is blurred too: grey just right of it turns bluish.
    let b = photocraft_compose::flatten(doc);
    let at = b.get(SQUARE[0] + 70 + SQUARE[2] + 2, 90);
    assert!(at[2] > at[0] + 0.01, "the copy's edge is blurred: {at:?}");
}

#[test]
fn vector_effects_move_between_vector_layers_and_shapes_only() {
    let (mut s, shape) = square(Kind::Shape);
    let v = crate::hr_vector_layer::owner(&s.active().unwrap().doc, shape).unwrap();
    s.execute("vector.fx.roughen", json!({"layer": v.0})).unwrap();
    s.execute("layer.liveEffects.transfer", json!({"from": v.0, "to": shape.0, "filter": 0})).unwrap();
    let doc = &s.active().unwrap().doc;
    let on = |id: LayerId| doc.layer(id).unwrap().filter_stack().map_or(0, |sm| sm.smart_filters.iter().filter(|f| photocraft_doc::is_vector_stage(&f.command)).count());
    assert_eq!((on(v), on(shape)), (0, 1), "Roughen moved onto the shape");
    // Not onto a pixel layer.
    s.execute("layer.new.layer", json!({})).unwrap();
    let px = s.active().unwrap().active_layer.unwrap();
    let r = s.execute("layer.liveEffects.transfer", json!({"from": shape.0, "to": px.0, "filter": 0}));
    assert!(r.is_err(), "a pixel layer can't run Roughen");
}

/// A Look (UPSTREAM.md › Looks) inserted from the library shows on every kind of layer, and its
/// opacity at 0 hides its effects again.
#[test]
fn a_look_shows_on_every_kind_of_layer() {
    let look = json!({"name": "Soft", "effects": [{"command": "filter.blur.gaussianBlur", "params": {"radius": 4}}]});
    for kind in [Kind::Pixel, Kind::Vector, Kind::Shape] {
        let (mut s, id) = square(kind);
        let before = picture(&s);
        let r = s.execute(super::hr_look_group::INSERT, json!({"layer": id.0, "look": look})).unwrap_or_else(|e| panic!("Look on {kind:?}: {e}"));
        assert!(changed(&before, &picture(&s)) > 0, "the Look showed nothing on {kind:?}");
        let index = r["index"].as_u64().unwrap();
        s.execute("layer.smartFilter.blendingOptions", json!({"layer": id.0, "index": index, "opacity": 0})).unwrap_or_else(|e| panic!("{kind:?}: {e}"));
        assert_eq!(changed(&before, &picture(&s)), 0, "a Look at 0 % still showed on {kind:?}");
    }
}
