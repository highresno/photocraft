//! fork(vector-effects): tests for live Symmetry and Offset Path (UPSTREAM.md › Live Symmetry and Offset Path).

use photocraft_doc::{LayerContent, LayerId};
use serde_json::json;

use super::{HIDDEN, is_generated};
use crate::Session;

/// A black square left of the middle, in its own Vector layer.
fn setup() -> (Session, LayerId, LayerId) {
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 200, "height": 200, "background": "white"})).unwrap();
    let id = LayerId(s.execute("shape.create", json!({"rect": [20, 80, 40, 40], "fill": "#000000"})).unwrap()["layer"].as_u64().unwrap());
    s.edit("wrap", |doc, _| {
        crate::hr_vector_layer::adopt_loose(doc);
        Ok(())
    })
    .unwrap();
    let v = crate::hr_vector_layer::owner(&s.active().unwrap().doc, id).unwrap();
    // The Vector layer selected: effects go on the whole layer.
    s.execute("layer.select", json!({"layer": v.0})).unwrap();
    (s, v, id)
}

fn dark(s: &Session, x: i32, y: i32) -> bool {
    let buf = photocraft_compose::flatten(&s.active().unwrap().doc);
    buf.get(x, y)[0] < 0.5
}

fn generated(s: &Session) -> usize {
    s.active().unwrap().doc.walk().into_iter().filter(|(_, _, l)| is_generated(l)).count()
}

#[test]
fn symmetry_mirrors_live_and_follows_edits() {
    let (mut s, v, id) = setup();
    assert!(dark(&s, 40, 100) && !dark(&s, 160, 100));
    s.execute("vector.effects", json!({"symmetry": {"mode": "vertical", "center": [100, 100]}})).unwrap();
    assert!(dark(&s, 40, 100) && dark(&s, 160, 100), "mirrored across x = 100");
    assert_eq!(generated(&s), 2, "the shape and its mirror image");
    assert_eq!(s.active().unwrap().doc.layer(id).unwrap().fill_opacity, HIDDEN);
    // Moving the source moves the mirror the other way.
    s.execute("layer.translate", json!({"layer": id, "dx": 0, "dy": 50})).unwrap();
    assert!(dark(&s, 160, 150) && !dark(&s, 160, 100), "the mirror followed the move");
    // A click on the mirror picks the drawn shape.
    let picked = s.execute("layer.pickAt", json!({"x": 160, "y": 150, "target": "group"})).unwrap()["layer"].as_u64();
    assert_eq!(picked, Some(id.0));
    // Radial with 4 copies.
    s.execute("vector.effects", json!({"layer": v.0, "symmetry": {"mode": "radial", "copies": 4}})).unwrap();
    assert_eq!(generated(&s), 4);
    // Removing it gives the shape its Fill back.
    s.execute("vector.effects", json!({"layer": v.0, "symmetry": null})).unwrap();
    assert_eq!(generated(&s), 0);
    assert_eq!(s.active().unwrap().doc.layer(id).unwrap().fill_opacity, 1.0);
    // Undo brings the effect back.
    s.execute("edit.undo", json!({})).unwrap();
    assert_eq!(generated(&s), 4);
}

#[test]
fn weld_and_clip_make_one_shape_across_the_axis() {
    let (mut s, _, _) = setup();
    // The square spans 20..60; an axis at x = 50 cuts it: clip keeps the left part, weld joins.
    s.execute("vector.effects", json!({"symmetry": {"mode": "vertical", "center": [50, 100], "weld": true, "clip": true}})).unwrap();
    assert_eq!(generated(&s), 1, "welded into one");
    assert!(dark(&s, 25, 100) && dark(&s, 75, 100), "both sides");
    assert!(!dark(&s, 85, 100), "clipped at the axis: the mirror ends at 80");
}

#[test]
fn offset_grows_and_shrinks_and_works_with_symmetry() {
    let (mut s, _, _) = setup();
    s.execute("vector.effects", json!({"offset": {"distance": 8}})).unwrap();
    assert!(dark(&s, 15, 100), "grown past the edge at 20");
    s.execute("vector.effects", json!({"offset": {"inside": true}})).unwrap();
    assert!(!dark(&s, 23, 100) && dark(&s, 40, 100), "shrunk inside");
    s.execute("vector.effects", json!({"offset": {"inside": false}, "symmetry": {"center": [100, 100]}})).unwrap();
    assert!(dark(&s, 185, 100), "the grown mirror image");
}

#[test]
fn expand_keeps_the_result_as_plain_shapes() {
    let (mut s, v, id) = setup();
    s.execute("vector.effects", json!({"symmetry": {"mode": "both", "center": [100, 100]}})).unwrap();
    s.execute("vector.effects", json!({"layer": v.0, "expand": true})).unwrap();
    let doc = &s.active().unwrap().doc;
    assert!(doc.layer(id).is_none(), "the drawn shape is gone");
    let shapes = doc.walk().into_iter().filter(|(_, _, l)| matches!(l.content, LayerContent::Shape(_))).count();
    assert_eq!(shapes, 4);
    assert_eq!(generated(&s), 0);
    assert!(dark(&s, 160, 100) && dark(&s, 40, 100));
}

#[test]
fn bad_params_are_errors() {
    let (mut s, _, _) = setup();
    for p in [
        json!({"symmetry": 3}),
        json!({"symmetry": {"mode": "spiral"}}),
        json!({"symmetry": {"copies": 99}}),
        json!({"symmetry": {"center": [1e300, 0]}}),
        json!({"offset": {"distance": -1}}),
        json!({"offset": {"join": "zigzag"}}),
        json!({"expand": true}),
        json!({"layer": "x"}),
    ] {
        assert!(s.execute("vector.effects", p.clone()).is_err(), "{p}");
    }
}

/// A source's own Fill opacity goes to its results, a Fill set by hand later is taken up (the
/// source does not show twice), and removing the effect gives the source that Fill back.
#[test]
fn a_sources_own_fill_is_kept() {
    let (mut s, v, id) = setup();
    let set_fill = |s: &mut Session, f: f32| {
        s.edit("fill", |doc, _| {
            doc.layer_mut(id).unwrap().fill_opacity = f;
            Ok(())
        })
        .unwrap();
    };
    set_fill(&mut s, 0.5);
    s.execute("vector.effects", json!({"symmetry": {"mode": "vertical", "center": [100, 100]}})).unwrap();
    let fills = |s: &Session| -> Vec<f32> { s.active().unwrap().doc.walk().into_iter().filter(|(_, _, l)| is_generated(l)).map(|(_, _, l)| l.fill_opacity).collect() };
    assert!(fills(&s).iter().all(|f| (*f - 0.5).abs() < 1e-6), "{:?}", fills(&s));
    set_fill(&mut s, 0.25);
    assert_eq!(s.active().unwrap().doc.layer(id).unwrap().fill_opacity, HIDDEN, "hidden again");
    assert!(fills(&s).iter().all(|f| (*f - 0.25).abs() < 1e-6), "{:?}", fills(&s));
    s.execute("vector.effects", json!({"layer": v.0, "symmetry": null})).unwrap();
    assert!((s.active().unwrap().doc.layer(id).unwrap().fill_opacity - 0.25).abs() < 1e-6);
}

/// The effects are entries of the Vector layer's Effects list: added there, hidden by their eye,
/// and they draw no pixels of their own (the group still composites its shapes).
#[test]
fn symmetry_lives_in_the_effects_list() {
    let (mut s, v, _) = setup();
    let r = s.execute(super::SYMMETRY, json!({"center": [100, 100]})).unwrap();
    assert_eq!(r["layer"].as_u64(), Some(v.0));
    let l = s.active().unwrap().doc.layer(v).unwrap().clone();
    let sm = l.effects.live.as_deref().unwrap();
    assert_eq!(sm.smart_filters.len(), 1);
    assert_eq!(sm.smart_filters[0].command, super::SYMMETRY);
    assert!(!l.live_active(), "vector effects alone render no pixel stack");
    assert!(dark(&s, 160, 100));
    s.execute("layer.smartFilter.setVisible", json!({"layer": v.0, "index": 0})).unwrap();
    assert!(!dark(&s, 160, 100), "hidden by its eye");
    assert_eq!(generated(&s), 0);
    s.execute("layer.smartFilter.setVisible", json!({"layer": v.0, "index": 0})).unwrap();
    s.execute("layer.smartFilter.setParams", json!({"layer": v.0, "index": 0, "params": {"mode": "horizontal", "center": [100, 60]}})).unwrap();
    assert!(!dark(&s, 160, 100) && dark(&s, 40, 20), "mirrored across y = 60 now");
    s.execute("layer.smartFilter.delete", json!({"layer": v.0, "index": 0})).unwrap();
    assert_eq!(generated(&s), 0);
}

/// Order matters: Offset after Symmetry grows the welded result.
#[test]
fn vector_effects_run_in_list_order() {
    let (mut s, _, _) = setup();
    s.execute(super::OFFSET, json!({"distance": 8})).unwrap();
    s.execute(super::SYMMETRY, json!({"center": [100, 100]})).unwrap();
    assert!(dark(&s, 15, 100) && dark(&s, 185, 100), "grown, then mirrored");
}

/// An effect mask hides the effect; the drawn shape shows there instead.
#[test]
fn an_effect_mask_shows_the_drawn_shape() {
    let (mut s, v, _) = setup();
    s.execute(super::OFFSET, json!({"distance": 8})).unwrap();
    let stage = s.active().unwrap().doc.layer(v).unwrap().effects.live.as_deref().unwrap().smart_filters[0].params["__hrId"].as_u64().unwrap();
    s.edit("mask", |doc, _| {
        let l = doc.layer_mut(v).unwrap();
        let m = &mut l.effects.stage_masks.iter_mut().find(|(id, _)| *id == stage).unwrap().1;
        *m = photocraft_doc::LayerMask::hide_all();
        Ok(())
    })
    .unwrap();
    assert!(!dark(&s, 15, 100) && dark(&s, 40, 100), "not grown, but the shape shows");
}

/// Files from before keep their effects: the XMP settings move into the Effects list.
#[test]
fn old_files_move_into_the_effects_list() {
    let (mut s, v, _) = setup();
    s.edit("old", |doc, _| {
        let l = doc.layer_mut(v).unwrap();
        let x = l.xmp.as_deref().unwrap_or_default().to_string();
        let fx = r#"{"symmetry":{"enabled":true,"mode":"vertical","center":[100,100]},"offset":{"enabled":false,"distance":5}}"#;
        l.xmp = Some(std::sync::Arc::from(super::with_attr(&x, super::FX, Some(fx))));
        Ok(())
    })
    .unwrap();
    let l = s.active().unwrap().doc.layer(v).unwrap();
    let cmds: Vec<(String, bool)> = l.effects.live.as_deref().unwrap().smart_filters.iter().map(|f| (f.command.clone(), f.visible)).collect();
    assert_eq!(cmds, vec![(super::OFFSET.to_string(), false), (super::SYMMETRY.to_string(), true)]);
    assert!(!l.xmp.as_deref().unwrap().contains(super::FX));
    assert!(dark(&s, 160, 100));
}

#[test]
fn a_live_result_is_never_picked_or_selected_itself() {
    let (mut s, _, id) = setup();
    s.execute("vector.effects", json!({"symmetry": {"mode": "vertical", "center": [100, 100]}})).unwrap();
    let doc = s.active().unwrap().doc.clone();
    // Not in Group mode either: a click on the mirror picks the drawn shape, never the mirror.
    let picked = crate::pick_cmds::hr_move_auto_select_target(&doc, [160.0, 100.0], false, 2.0);
    assert_eq!(picked, Some(id));
    let mirror = doc.walk().into_iter().find(|(_, _, l)| is_generated(l)).map(|(_, _, l)| l.id).unwrap();
    s.execute("layer.select", json!({"layer": mirror.0})).unwrap();
    assert_eq!(s.active().unwrap().active_layer, Some(id));
}

#[test]
fn moving_the_whole_vector_layer_carries_the_axis_but_moving_one_shape_does_not() {
    let (mut s, v, id) = setup();
    s.execute("vector.effects", json!({"symmetry": {"mode": "vertical", "center": [100, 100]}})).unwrap();
    let before = s.active().unwrap().doc.clone();
    let shifted = |doc: &photocraft_doc::Document| {
        let mut d = doc.clone();
        if let Some(LayerContent::Shape(sh)) = d.layer_mut(id).map(|l| &mut l.content) {
            for k in sh.path.subpaths.iter_mut().flat_map(|sp| sp.knots.iter_mut()) {
                k.anchor.x += 30.0;
            }
        }
        d
    };
    let centre = |d: &photocraft_doc::Document| d.layer(v).unwrap().effects.live.as_deref().unwrap().smart_filters[0].params["center"][0].as_f64().unwrap();
    // The Vector layer is the target: its axis moves along.
    let mut d = shifted(&before);
    super::follow_layer_move(&before, &mut d, Some(v));
    assert!(centre(&d) > centre(&before));
    // Only the shape is the target: the axis stays.
    let mut d = shifted(&before);
    super::follow_layer_move(&before, &mut d, Some(id));
    assert_eq!(centre(&d), centre(&before));
}

#[test]
fn offset_path_works_on_an_open_stroke_only_line() {
    use vectorcraft_geom::{PathData, Point, SubPath};
    let line = PathData::new(vec![SubPath::polyline(&[Point::new(0.0, 0.0), Point::new(100.0, 0.0)], false)]);
    let out = super::geom::offset_line(&line, 10.0, vectorcraft_pathops::Join::Round, 4.0);
    let b = out.bounds().unwrap();
    assert!(out.subpaths.iter().all(|sp| sp.closed), "an outline round the line");
    assert!(b.y0 < -5.0 && b.y1 > 5.0 && b.x0 < -5.0, "at the distance on every side");
}

/// The `__hrId` of stage `i` in Vector layer `v`'s Effects list.
fn stage_id_at(s: &Session, v: LayerId, i: usize) -> u64 {
    s.active().unwrap().doc.layer(v).unwrap().effects.live.as_deref().unwrap().smart_filters[i].params["__hrId"].as_u64().unwrap()
}

fn hide_stage(s: &mut Session, v: LayerId, stage: u64) {
    s.edit("mask", |doc, _| {
        let l = doc.layer_mut(v).unwrap();
        l.effects.stage_masks.iter_mut().find(|(id, _)| *id == stage).unwrap().1 = photocraft_doc::LayerMask::hide_all();
        Ok(())
    })
    .unwrap();
}

/// One vector effect's mask hides only that effect, as in the pixel stack (fork(masks, vector-effects): UPSTREAM.md ›
/// Effect masks on Vector layers).
#[test]
fn each_vector_effect_has_its_own_mask() {
    let (mut s, v, _) = setup();
    s.execute(super::OFFSET, json!({"distance": 8})).unwrap();
    s.execute(super::SYMMETRY, json!({"center": [100, 100]})).unwrap();
    let offset = stage_id_at(&s, v, 0);
    hide_stage(&mut s, v, offset);
    assert!(!dark(&s, 15, 100) && !dark(&s, 185, 100), "Offset Path hidden");
    assert!(dark(&s, 40, 100) && dark(&s, 160, 100), "Symmetry still mirrors");
}

/// The Effects row's own mask hides the vector effects too.
#[test]
fn the_overall_effects_mask_hides_vector_effects() {
    let (mut s, v, _) = setup();
    s.execute(super::OFFSET, json!({"distance": 8})).unwrap();
    assert!(dark(&s, 15, 100));
    s.edit("mask", |doc, _| {
        doc.layer_mut(v).unwrap().effects.live.as_deref_mut().unwrap().filter_mask = Some(photocraft_doc::LayerMask::hide_all());
        Ok(())
    })
    .unwrap();
    assert!(!dark(&s, 15, 100) && dark(&s, 40, 100), "not grown, but the shape shows");
}

/// A Stroke drawn as a vector stroke on a Vector layer follows its own effect mask.
#[test]
fn a_vector_stroke_follows_its_mask() {
    use photocraft_doc::{Effect, FxCommon, FxPaint, SmartFilter, SmartObject, StrokeFx, StrokePosition};
    let (mut s, v, _) = setup();
    let fx = Effect::Stroke(StrokeFx {
        common: FxCommon::new(photocraft_color::BlendMode::Normal, 1.0),
        size: 6.0,
        position: StrokePosition::Outside,
        paint: FxPaint::Color(photocraft_color::Color::rgb(1.0, 0.0, 0.0)),
        overprint: false,
    });
    s.edit("stroke", |doc, _| {
        let l = doc.layer_mut(v).unwrap();
        l.effects.enabled = true;
        let sm = l.effects.live.get_or_insert_with(|| Box::new(SmartObject::live()));
        sm.smart_filters.push(SmartFilter {
            command: photocraft_doc::STYLE_STAGE.into(),
            params: json!({"fx": serde_json::to_value(&fx).unwrap()}),
            blend: photocraft_color::BlendMode::Normal,
            opacity: 1.0,
            visible: true,
        });
        crate::fx_layer_cmds::tidy_stages(l);
        Ok(())
    })
    .unwrap();
    let red = |s: &Session| {
        let buf = photocraft_compose::flatten(&s.active().unwrap().doc);
        let p = buf.get(17, 100);
        p[0] > 0.8 && p[1] < 0.2
    };
    assert!(red(&s), "the stroke shows");
    let stage = stage_id_at(&s, v, 0);
    hide_stage(&mut s, v, stage);
    assert!(!red(&s) && dark(&s, 40, 100), "the stroke is masked away, the shape stays");
}
