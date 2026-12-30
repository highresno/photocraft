//! fork(artboards): Illustrator-style artboards (UPSTREAM.md › Illustrator-style artboards): which board a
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

    // A paste goes to the active board (the active layer's), whatever board is in view
    // (UPSTREAM.md › The active artboard is the canvas).
    s.execute("layer.select", json!({"layer": base.0})).unwrap();
    s.execute("select.all", json!({})).unwrap();
    s.execute("edit.copy", json!({})).unwrap();
    s.execute("select.deselect", json!({})).unwrap();
    hr_model::note_view_centre(&mut s, Some([f64::from(b_rect.x0) + 40.0, 40.0]));
    let pasted = id(&s.execute("edit.paste", json!({})).unwrap());
    hr_model::note_view_centre(&mut s, None);
    assert_eq!(board_of(&s, pasted), Some(a), "pasted into the active board, not the one in view");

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

// fork(artboards): the active artboard is the canvas (UPSTREAM.md › The active artboard is the canvas).

/// A document with board A (100×80) and board B beside it; the active layer is a square on B.
fn two_boards() -> (Session, LayerId, LayerId) {
    hr_model::set_enabled(true);
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 100, "height": 80, "artboard": true, "background": "transparent"})).unwrap();
    let a = s.active().unwrap().doc.artboards()[0].0;
    let b = id(&s.execute("layer.artboard.addBeside", json!({"layer": a.0})).unwrap());
    let r = s.active().unwrap().doc.layer(b).unwrap().artboard().unwrap().rect;
    let top = s.active().unwrap().doc.layer(b).unwrap().children().and_then(|c| c.last()).map(|l| l.id).unwrap_or(b);
    s.execute("layer.select", json!({"layer": top.0})).unwrap();
    square(&mut s, Rect::new(r.x0 + 5, r.y0 + 5, r.x0 + 30, r.y0 + 30));
    (s, a, b)
}

fn rect_of(s: &Session, board: LayerId) -> Rect {
    s.active().unwrap().doc.layer(board).unwrap().artboard().unwrap().rect
}

#[test]
fn select_all_and_flat_exports_are_the_active_board() {
    let (mut s, a, b) = two_boards();
    let rb = rect_of(&s, b);
    assert_ne!(s.active().unwrap().doc.bounds(), rb, "the hidden canvas holds both boards");
    s.execute("select.all", json!({})).unwrap();
    let sel = s.active().unwrap().doc.selection.as_ref().unwrap().content_bounds();
    assert_eq!(sel, rb, "Select All selects the board you are in, not the area holding every board");
    let doc = &s.active().unwrap().doc;
    let flat = hr_model::flat_view(doc);
    assert_eq!((flat.size.width, flat.size.height), (rb.width(), rb.height()), "a flat export is the active board");
    assert_ne!(rect_of(&s, a), rb);
}

/// Picking another board and exporting at once writes that board. Before, the export asked for the
/// active layer recorded when the pick started, so it wrote the board picked before.
#[test]
fn a_flat_export_right_after_picking_a_board_is_that_board() {
    let (mut s, a, b) = two_boards();
    for board in [a, b, a] {
        s.execute("layer.select", json!({"layer": board.0})).unwrap();
        let doc = &s.active().unwrap().doc;
        let noted = photocraft_engine::artboard_cmds::hr_canvas::noted_active(doc).unwrap();
        assert_eq!(doc.artboard_of(noted), Some(board));
    }
}

#[test]
fn the_ruler_zero_point_is_kept_relative_to_the_board() {
    let (mut s, _, b) = two_boards();
    let rb = rect_of(&s, b);
    use photocraft_engine::artboard_cmds::hr_canvas;
    let at = |s: &Session| {
        let d = s.active().unwrap();
        hr_canvas::ruler_zero(&d.doc, d.active_layer)
    };
    assert_eq!(at(&s), [f64::from(rb.x0), f64::from(rb.y0)], "rulers start at the board's corner");
    s.execute("view.setRulerOrigin", json!({"x": f64::from(rb.x0) + 10.0, "y": f64::from(rb.y0) + 4.0})).unwrap();
    assert_eq!(at(&s), [f64::from(rb.x0) + 10.0, f64::from(rb.y0) + 4.0]);
}

#[test]
fn a_guide_belongs_to_its_board_and_moves_with_it() {
    let (mut s, _, b) = two_boards();
    let rb = rect_of(&s, b);
    let x = f64::from(rb.x0) + 20.0;
    // New Guide counts from the active board's ruler zero (its corner).
    s.execute("view.newGuide", json!({"orientation": "vertical", "position": 20})).unwrap();
    assert!(s.active().unwrap().doc.guides.vertical.contains(&x), "20 px from board B's ruler zero");
    assert_eq!(s.active().unwrap().doc.guides.board(true, x), Some(b), "a new guide joins the board it is made on");
    let moved = [i64::from(rb.x0) + 40, i64::from(rb.y0) + 30, i64::from(rb.width()), i64::from(rb.height())];
    s.execute("layer.artboard.set", json!({"layer": b.0, "rect": moved, "moveContents": true})).unwrap();
    let doc = &s.active().unwrap().doc;
    let nb = rect_of(&s, b);
    let gx = f64::from(nb.x0) + 20.0;
    assert!(doc.guides.vertical.contains(&gx), "the guide moved with its board: {:?} vs board at {}", doc.guides.vertical, nb.x0);
    assert_eq!(doc.guides.board(true, gx), Some(b));
}

#[test]
fn new_guide_positions_count_from_the_active_boards_ruler() {
    let (mut s, _, b) = two_boards();
    let rb = rect_of(&s, b);
    let guides = |s: &Session| s.active().unwrap().doc.guides.clone();
    s.execute("view.newGuide", json!({"orientation": "horizontal", "position": "50%"})).unwrap();
    let mid = f64::from(rb.y0) + f64::from(rb.height()) / 2.0;
    assert!(guides(&s).horizontal.contains(&mid), "50% is half of board B, from its top: {:?}", guides(&s).horizontal);
    // A moved ruler zero moves where typed positions land.
    s.execute("view.setRulerOrigin", json!({"x": f64::from(rb.x0) + 10.0, "y": f64::from(rb.y0)})).unwrap();
    s.execute("view.newGuide", json!({"orientation": "vertical", "position": 5})).unwrap();
    assert!(guides(&s).vertical.contains(&(f64::from(rb.x0) + 15.0)));
    // Document pixels on request (a guide dragged from the ruler).
    s.execute("view.newGuide", json!({"orientation": "vertical", "position": 7, "absolute": true})).unwrap();
    assert!(guides(&s).vertical.contains(&7.0));
}

#[test]
fn a_free_transform_released_over_another_board_moves_the_layer_there() {
    let (mut s, a, b) = two_boards();
    let layer = s.active().unwrap().active_layer.unwrap();
    assert_eq!(board_of(&s, layer), Some(b));
    let (ra, rb) = (rect_of(&s, a), rect_of(&s, b));
    let dx = f64::from(ra.x0 - rb.x0);
    // Without a release point the layer keeps its board, wherever the box ends.
    s.execute("edit.transform", json!({"layer": layer.0, "matrix": [1, 0, 0, 1, dx, 0]})).unwrap();
    assert_eq!(board_of(&s, layer), Some(b), "a box never changes board by itself");
    s.execute("edit.transform", json!({"layer": layer.0, "matrix": [1, 0, 0, 1, 0, 0.5], "at": [f64::from(ra.x0) + 20.0, f64::from(ra.y0) + 20.0]})).unwrap();
    assert_eq!(board_of(&s, layer), Some(a), "released over board A: the layer joins A, as a Move drag does");
}

#[test]
fn image_rotation_turns_only_the_active_board_and_its_guides() {
    let (mut s, a, b) = two_boards();
    let (ra, rb) = (rect_of(&s, a), rect_of(&s, b));
    s.execute("view.newGuide", json!({"orientation": "vertical", "position": 10})).unwrap();
    s.execute("image.imageRotation.90cw", json!({})).unwrap();
    let nb = rect_of(&s, b);
    assert_eq!((nb.width(), nb.height()), (rb.height(), rb.width()), "board B turned");
    assert_eq!(rect_of(&s, a).width(), ra.width(), "board A stays as it was");
    let g = s.active().unwrap().doc.guides.clone();
    assert!(g.vertical.is_empty(), "the vertical guide turned with the board: {g:?}");
    assert_eq!(g.horizontal.len(), 1);
    assert_eq!(g.board(false, g.horizontal[0]), Some(b));
    assert!(g.horizontal[0] > f64::from(nb.y0) && g.horizontal[0] < f64::from(nb.y1), "still on board B");

    s.execute("image.rotation.arbitrary", json!({"angle": 30})).unwrap();
    let turned = rect_of(&s, b);
    assert!(turned.width() > nb.width() && turned.height() > nb.height(), "board B grew to hold the turned picture");
    assert_eq!((rect_of(&s, a).width(), rect_of(&s, a).height()), (ra.width(), ra.height()), "board A is untouched by Arbitrary");
}

/// Round J1b (2026-12-12): a lasso across two boards selects only on the board you work on, and the
/// painting symmetry starts in that board's middle.
#[test]
fn lasso_and_symmetry_use_the_active_board() {
    let (mut s, _a, b) = two_boards();
    let rb = rect_of(&s, b);
    let (x0, y0) = (rb.x0 as f64 - 60.0, rb.y0 as f64 + 10.0);
    s.execute("select.lasso", json!({"points": [[x0, y0], [rb.x0 as f64 + 40.0, y0], [rb.x0 as f64 + 40.0, y0 + 30.0], [x0, y0 + 30.0]]})).unwrap();
    let sel = s.active().unwrap().doc.selection.as_ref().unwrap().content_bounds();
    assert!(rb.contains_rect(&sel), "the lasso stops at the board's edge, as at a canvas edge: {sel:?} in {rb:?}");
    s.execute("paint.setSymmetry", json!({"mode": "vertical"})).unwrap();
    let c = s.active().unwrap().symmetry.as_ref().unwrap().preset().unwrap().center;
    assert!(rb.contains(c[0] as i32, c[1] as i32), "the symmetry axis starts inside the active board");
}

/// A ratchet against the bug this fork had: features measuring "the canvas" with the hidden
/// document canvas behind every artboard. New code asks `artboard_cmds::hr_canvas` (or the shell's
/// `canvas::hr_canvas`). If this fails after an upstream sync, look at the new uses: one that means
/// the canvas the person sees goes through `hr_canvas`; one that truly means the document's own
/// storage area can stay, and the baseline is raised by that many.
#[test]
fn no_new_feature_measures_the_hidden_canvas() {
    // 463 since 2026-12-19: damage areas of Adjustment Layers while painting (document storage),
    // the shape box of Vector layers clipped to storage (two places) and the AE export's board for a
    // document without artboards (its canvas). 470 since 2026-12-25: PSD export of effects (the file
    // holds the whole storage area), its tests, 32-bit Smart Object sources and Reveal All.
    // 475 since 2026-12-29: AI Upscale enlarges the whole document (its new size, the resize and the
    // preview's limits; the dialog's size and starting point follow the active artboard).
    const BASELINE: usize = 475;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut n = 0;
    let mut stack = vec![root.join("engine/src"), root.join("ui-egui/src")];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            let p = e.path();
            let name = p.file_name().and_then(|f| f.to_str()).unwrap_or("");
            if p.is_dir() {
                if name != "tests" {
                    stack.push(p);
                }
            } else if name.ends_with(".rs") && name != "tests.rs" && !name.ends_with("_tests.rs") {
                let text = std::fs::read_to_string(&p).unwrap();
                n += text.lines().filter(|l| l.contains("doc.bounds()") || l.contains("doc.size.")).count();
            }
        }
    }
    assert!(n <= BASELINE, "{n} uses of doc.bounds()/doc.size (baseline {BASELINE}): new code must ask hr_canvas for the canvas");
}

/// An Adjustment Layer (effect layer) is a picture of its own board, and Copy of a layer that
/// hangs past its board takes only what the board shows (UPSTREAM.md › Layers render only inside
/// their artboard). Before, both covered the hidden canvas behind every board: a copied FLARE
/// layer came out twice the board's width.
#[test]
fn effect_layers_and_copy_stay_inside_their_board() {
    let (mut s, a, _) = two_boards();
    let ra = rect_of(&s, a);
    let top = s.active().unwrap().doc.layer(a).unwrap().children().and_then(|c| c.last()).map(|l| l.id).unwrap_or(a);
    s.execute("layer.select", json!({"layer": top.0})).unwrap();
    // A square running past board A's right edge, into the gap between the boards.
    let wide = square(&mut s, Rect::new(ra.x0 + 10, ra.y0 + 10, ra.x1 + 15, ra.y0 + 40));
    assert_eq!(board_of(&s, wide), Some(a));
    let fx = id(&s.execute("layer.new.effectLayer", json!({})).unwrap());
    // An empty or colour-only Adjustment Layer keeps no picture of its own (it changes the layers
    // below as they draw); a blur renders one.
    s.execute("filter.blur.gaussianBlur", json!({"radius": 2})).unwrap();
    let shown = s.active().unwrap().doc.layer(fx).and_then(Layer::surface).map(photocraft_raster::Surface::content_bounds).unwrap();
    assert!(!shown.is_empty(), "the effect layer shows the square below it");
    assert_eq!(shown.intersect(&ra), shown, "the effect layer stays inside its board: {shown:?} vs {ra:?}");
    s.execute("layer.select", json!({"layer": wide.0})).unwrap();
    let b = s.execute("edit.copy", json!({})).unwrap()["bounds"].clone();
    let x1 = b[0].as_i64().unwrap() + b[2].as_i64().unwrap();
    assert!(x1 <= i64::from(ra.x1), "Copy stops at the board's edge: {b} vs {ra:?}");
}

/// Image › Crop to a selection crops the artboard too. It kept its old size, and the crop was gone
/// when the file was opened again.
#[test]
fn a_selection_crop_crops_the_artboard() {
    hr_model::set_enabled(true);
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 100, "height": 80, "artboard": true, "background": "white"})).unwrap();
    s.execute("select.rect", json!({"x": 20, "y": 10, "width": 50, "height": 40})).unwrap();
    s.execute("image.crop", json!({})).unwrap();
    let doc = &s.active().unwrap().doc;
    let boards = doc.artboards();
    assert_eq!((doc.size.width, doc.size.height), (50, 40));
    assert_eq!(doc.layer(boards[0].0).unwrap().artboard().unwrap().rect, doc.bounds());
}

/// A smaller Artboard Size is the size of a PNG, whichever way it is saved.
#[test]
fn a_smaller_artboard_is_the_size_of_its_png() {
    hr_model::set_enabled(true);
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 100, "height": 80, "artboard": true, "background": "white"})).unwrap();
    s.execute("image.canvasSize", json!({"width": 60, "height": 40})).unwrap();
    let doc = &s.active().unwrap().doc;
    let (out, _) = photocraft_engine::file_cmds::for_file(doc, "a.png", None);
    assert_eq!((out.size.width, out.size.height), (60, 40));
}

/// Image › Reveal All did nothing for shapes and type past the edge.
#[test]
fn reveal_all_shows_shapes_past_the_edge() {
    hr_model::set_enabled(true);
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 100, "height": 80, "artboard": true, "background": "transparent"})).unwrap();
    s.execute("shape.create", json!({"kind": "rect", "rect": [60, 20, 90, 30], "fill": "#ff0000"})).unwrap();
    assert_eq!(s.execute("image.revealAll", json!({})).unwrap()["changed"], true);
    let doc = &s.active().unwrap().doc;
    let r = doc.layer(doc.artboards()[0].0).unwrap().artboard().unwrap().rect;
    assert_eq!((r.width(), r.height()), (150, 80));
}

/// An effect's point stays where it is on the image when its layer joins another artboard, and
/// Extrude's handles start on the layer there (UPSTREAM.md › Extrude). Before, the point stayed the
/// same fraction of its board, so it jumped as far as the boards lie apart.
#[test]
fn a_vanishing_point_keeps_its_place_when_its_layer_changes_board() {
    for (lock, vector) in [(false, false), (true, false), (false, true), (true, true)] {
        let (mut s, a, b) = two_boards();
        let (ra, rb) = (rect_of(&s, a), rect_of(&s, b));
        let mut layer = s.active().unwrap().active_layer.unwrap();
        if vector {
            let made = id(&s.execute("shape.create", json!({"rect": [rb.x0 + 5, rb.y0 + 5, 20, 20], "fill": "#808080"})).unwrap());
            s.edit("wrap", |doc, _| {
                photocraft_engine::hr_vector_layer::adopt_loose(doc);
                Ok(())
            })
            .unwrap();
            layer = photocraft_engine::hr_vector_layer::owner(&s.active().unwrap().doc, made).unwrap();
            s.execute("layer.select", json!({"layer": layer.0})).unwrap();
        }
        assert_eq!(board_of(&s, layer), Some(b));
        s.execute("filter.stylize.hrExtrude", json!({"type": "vanishingPoint", "pointX": 0.5, "pointY": 0.75, "pointDepth": 50, "lockToImage": lock})).unwrap();
        let point = |s: &Session| {
            let doc = &s.active().unwrap().doc;
            let p = &doc.layer(layer).unwrap().filter_stack().unwrap().smart_filters[0].params;
            let r = photocraft_engine::artboard_cmds::hr_canvas::layer_rect(doc, layer);
            [f64::from(r.x0) + p["pointX"].as_f64().unwrap() * f64::from(r.width()), f64::from(r.y0) + p["pointY"].as_f64().unwrap() * f64::from(r.height())]
        };
        let front = |s: &Session| photocraft_engine::hr_extrude_cmds::front_box(&s.active().unwrap().doc, layer).unwrap();
        let (was, box_was) = (point(&s), front(&s));
        assert!(rb.contains_rect(&box_was), "the handles start on the layer's own board: {box_was:?} in {rb:?}");
        // Dragged onto the board beside it, as the Move tool sends it.
        let dx = ra.x0 - rb.x0;
        let at = [f64::from(ra.x0) + 20.0, f64::from(ra.y0) + 20.0];
        s.execute("layer.translate", json!({"layer": layer.0, "dx": dx, "dy": 4, "nest": true, "at": at})).unwrap();
        assert_eq!(board_of(&s, layer), Some(a), "lock {lock}, vector {vector}");
        let now = point(&s);
        let want = if lock { was } else { [was[0] + f64::from(dx), was[1] + 4.0] };
        assert!((now[0] - want[0]).abs() < 0.1 && (now[1] - want[1]).abs() < 0.1, "lock {lock}, vector {vector}: {was:?} to {now:?}, not {want:?}");
        let f = front(&s);
        assert_eq!((f.x0, f.y0), (box_was.x0 + dx, box_was.y0 + 4));
    }
}
