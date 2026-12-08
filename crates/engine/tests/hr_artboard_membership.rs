//! fork: Illustrator-style artboards (UPSTREAM.md › Illustrator-style artboards): which board a
//! layer belongs to after an edit. Its own binary, since the model is a process-wide switch.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use photocraft_doc::{Layer, LayerContent, LayerId};
use photocraft_engine::Session;
use photocraft_engine::artboard_cmds::hr_model;
use photocraft_geom::Rect;
use serde_json::json;

fn id(v: &serde_json::Value) -> LayerId {
    LayerId(v["layer"].as_u64().unwrap())
}

fn board_of(s: &Session, l: LayerId) -> Option<LayerId> {
    s.active().unwrap().doc.artboard_of(l)
}

/// A pixel layer with a square at `r`, above the active layer.
fn square(s: &mut Session, r: Rect) -> LayerId {
    s.edit("sq", |doc, active| {
        let fmt = doc.pixel_format();
        let mut l = Layer::raster(doc.next_layer_name("Layer"), fmt);
        l.surface_mut().unwrap().fill_rect(r, &photocraft_raster::from_rgba(&fmt, [1.0, 0.0, 0.0, 1.0]));
        let id = doc.insert_above(*active, l);
        *active = Some(id);
        Ok(id)
    })
    .unwrap()
}

/// Pixels covering `r`, in the document's format.
fn pixels(s: &Session, r: Rect) -> photocraft_raster::Surface {
    let fmt = s.active().unwrap().doc.pixel_format();
    let mut l = Layer::raster("x", fmt);
    l.surface_mut().unwrap().fill_rect(r, &photocraft_raster::from_rgba(&fmt, [1.0, 1.0, 1.0, 1.0]));
    let LayerContent::Raster(px) = l.content else { panic!("raster") };
    px
}

#[test]
fn layers_keep_their_board() {
    hr_model::set_enabled(true);
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 100, "height": 80, "artboard": true, "background": "transparent"})).unwrap();
    let a = s.active().unwrap().doc.artboards()[0].0;
    // Board A holds a square and an effect layer (Adjustment Layer) above it.
    let top = s.active().unwrap().doc.layer(a).unwrap().children().unwrap().last().unwrap().id;
    s.execute("layer.select", json!({"layer": top.0})).unwrap();
    let base = square(&mut s, Rect::new(10, 10, 40, 40));
    let fx = id(&s.execute("layer.new.effectLayer", json!({})).unwrap());
    assert_eq!(board_of(&s, fx), Some(a));
    // A second board beside it grows the canvas.
    let b = id(&s.execute("layer.artboard.addBeside", json!({"layer": a.0})).unwrap());
    let b_rect = s.active().unwrap().doc.layer(b).unwrap().artboard().unwrap().rect;
    let on_b = Rect::new(b_rect.x0 + 5, 10, b_rect.x0 + 30, 30);
    // The layer below changes (Lock Position keeps it on A, so only the effect layer is in
    // question): the effect layer shows it, now hanging between the boards. Before, the next
    // edit that placed anything threw the effect layer off its board, above every board.
    s.execute("layer.setProps", json!({"layer": base.0, "locks": {"position": true}})).unwrap();
    let wide = pixels(&s, Rect::new(50, 10, b_rect.x0 - 10, 40));
    s.edit("Move", |doc, _| {
        if let Some(LayerContent::Raster(px)) = doc.layer_mut(base).map(|l| &mut l.content) {
            *px = wide;
        }
        Ok(())
    })
    .unwrap();
    assert_eq!(board_of(&s, base), Some(a));
    assert_eq!(board_of(&s, fx), Some(a), "an effect layer never leaves its board because of what it shows");
    let dup = id(&s.execute("layer.duplicate", json!({"layer": base.0})).unwrap());
    assert_eq!(board_of(&s, dup), Some(a));
    assert_eq!(board_of(&s, fx), Some(a));

    // Duplicating a group that holds an effect layer: the copy stays on A, the effect layer too.
    s.execute("layer.select", json!({"layer": base.0})).unwrap();
    s.execute("layer.select", json!({"layer": fx.0, "mode": "add"})).unwrap();
    let gid = id(&s.execute("layer.groupLayers", json!({})).unwrap());
    assert_eq!(board_of(&s, gid), Some(a));
    let copy = id(&s.execute("layer.duplicate", json!({"layer": gid.0})).unwrap());
    assert_eq!(board_of(&s, copy), Some(a));
    assert_eq!(board_of(&s, fx), Some(a));

    s.execute("layer.select", json!({"layer": copy.0})).unwrap();
    // A layer with Lock Position stays on its board, whatever its pixels do.
    let locked = square(&mut s, Rect::new(50, 10, 60, 20));
    s.execute("layer.setProps", json!({"layer": locked.0, "locks": {"position": true}})).unwrap();
    let far = pixels(&s, on_b);
    s.edit("Move", |doc, _| {
        if let Some(LayerContent::Raster(px)) = doc.layer_mut(locked).map(|l| &mut l.content) {
            *px = far;
        }
        Ok(())
    })
    .unwrap();
    assert_eq!(board_of(&s, locked), Some(a), "Lock Position keeps the layer on its board");

    // A plain layer whose pixels move onto B stays on A: only a Move release over B changes board.
    let free = square(&mut s, Rect::new(60, 40, 70, 50));
    let far = pixels(&s, on_b);
    s.edit("Move", |doc, _| {
        if let Some(LayerContent::Raster(px)) = doc.layer_mut(free).map(|l| &mut l.content) {
            *px = far;
        }
        Ok(())
    })
    .unwrap();
    assert_eq!(board_of(&s, free), Some(a), "a layer never jumps board because of where it lies");

    // A Move drag released with the pointer still over A keeps the layer on A, even when most of
    // the layer is over B; released over B, it joins B.
    let near = square(&mut s, Rect::new(80, 50, 98, 60));
    s.execute("layer.translate", json!({"layer": near.0, "dx": 15, "dy": 0, "nest": true, "at": [99.0, 55.0]})).unwrap();
    assert_eq!(board_of(&s, near), Some(a), "the pointer decides, not the layer's centre");
    s.execute("layer.translate", json!({"layer": near.0, "dx": 0, "dy": 1, "nest": true})).unwrap();
    assert_eq!(board_of(&s, near), Some(a), "a nudge never changes board");
    s.execute("layer.translate", json!({"layer": near.0, "dx": 2, "dy": 0, "nest": true, "at": [f64::from(b_rect.x0) + 3.0, 55.0]})).unwrap();
    assert_eq!(board_of(&s, near), Some(b), "released over B, it joins B");

    // A layer that lands on the top level (on no board) is given to the board it lies on.
    let loose = s
        .edit("Loose", |doc, _| {
            let fmt = doc.pixel_format();
            let mut l = Layer::raster("loose", fmt);
            l.surface_mut().unwrap().fill_rect(on_b, &photocraft_raster::from_rgba(&fmt, [1.0, 0.0, 0.0, 1.0]));
            let id = l.id;
            doc.layers.push(l);
            Ok(id)
        })
        .unwrap();
    assert_eq!(board_of(&s, loose), Some(b), "nothing lives outside an artboard");

    // A paste goes to the board in view, centred on it when it doesn't touch it.
    s.execute("layer.select", json!({"layer": base.0})).unwrap();
    s.execute("select.all", json!({})).unwrap();
    s.execute("edit.copy", json!({})).unwrap();
    s.execute("select.deselect", json!({})).unwrap();
    hr_model::note_view_centre(Some([f64::from(b_rect.x0) + 40.0, 40.0]));
    let pasted = id(&s.execute("edit.paste", json!({})).unwrap());
    hr_model::note_view_centre(None);
    assert_eq!(board_of(&s, pasted), Some(b), "pasted into the board in view");

    // Deleting board B deletes its layers; one undo brings them back.
    s.execute("layer.artboard.delete", json!({"layer": b.0})).unwrap();
    let d = &s.active().unwrap().doc;
    assert!(d.layer(near).is_none() && d.layer(loose).is_none(), "the board's layers go with it");
    assert_eq!(board_of(&s, fx), Some(a));
    s.undo();
    assert_eq!(board_of(&s, near), Some(b), "one undo brings the board back with its layers");
}

/// Image Size takes the active artboard's size: that board gets exactly it, everything scales by
/// the same factor (nothing squeezed), and other boards keep their proportions.
#[test]
fn image_size_is_the_active_boards() {
    hr_model::set_enabled(true);
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 100, "height": 80, "artboard": true, "background": "transparent"})).unwrap();
    let a = s.active().unwrap().doc.artboards()[0].0;
    let b = id(&s.execute("layer.artboard.addBeside", json!({"layer": a.0})).unwrap());
    let top = s.active().unwrap().doc.layer(a).unwrap().children().unwrap().last().unwrap().id;
    s.execute("layer.select", json!({"layer": top.0})).unwrap();
    let sq = square(&mut s, Rect::new(10, 10, 50, 50));
    let r = s.execute("image.imageSize", json!({"width": 50, "height": 40, "resample": "bilinear"})).unwrap();
    assert_eq!((r["width"].as_u64(), r["height"].as_u64()), (Some(50), Some(40)), "the board's size, not the canvas's");
    let d = &s.active().unwrap().doc;
    let rect = |id: LayerId| d.layer(id).unwrap().artboard().unwrap().rect;
    assert_eq!((rect(a).width(), rect(a).height()), (50, 40));
    assert_eq!((rect(b).width(), rect(b).height()), (50, 40), "the other board scales by the same factor");
    let c = d.layer(sq).unwrap().source_surface().unwrap().content_bounds();
    assert!((c.width() as i32 - c.height() as i32).abs() <= 1, "a square stays square: {c:?}");
    assert!(c.width() < 40, "and is smaller: {c:?}");
}
