//! fork(vector-tools): tests for Linked Duplicate (UPSTREAM.md › Linked Duplicate).

use photocraft_doc::{LayerContent, LayerId, Path};
use photocraft_geom::{Affine, Point};
use serde_json::json;

use super::{fit, free_of, link_of, take_unlinked};
use crate::Session;

/// A square in its own Vector layer, and a linked copy of it (selected Vector layer of the copy).
fn setup() -> (Session, LayerId, LayerId) {
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 200, "height": 200, "background": "white"})).unwrap();
    let id = LayerId(s.execute("shape.create", json!({"rect": [20, 20, 40, 40], "fill": "#000000"})).unwrap()["layer"].as_u64().unwrap());
    s.edit("wrap", |doc, _| {
        crate::hr_vector_layer::adopt_loose(doc);
        Ok(())
    })
    .unwrap();
    s.execute("layer.select", json!({"layer": id.0})).unwrap();
    let r = s.execute(super::DUPLICATE_ID, json!({})).unwrap();
    let copy = LayerId(r["shapes"][0].as_u64().unwrap());
    (s, id, copy)
}

fn path(s: &Session, id: LayerId) -> Path {
    match &s.active().unwrap().doc.layer(id).unwrap().content {
        LayerContent::Shape(sh) => sh.path.clone(),
        _ => panic!("not a shape"),
    }
}

fn first_anchor(s: &Session, id: LayerId) -> Point {
    path(s, id).subpaths[0].knots[0].anchor
}

/// Drags the first anchor of `id` by `(dx, dy)`: a reshape.
fn drag_anchor(s: &mut Session, id: LayerId, dx: f64, dy: f64) {
    s.edit("Move Anchor", |doc, _| {
        if let Some(l) = doc.layer_mut(id)
            && let LayerContent::Shape(sh) = &mut l.content
        {
            let k = &mut sh.path.subpaths[0].knots[0];
            for p in [&mut k.anchor, &mut k.in_ctrl, &mut k.out_ctrl] {
                p.x += dx;
                p.y += dy;
            }
            sh.live = None;
        }
        Ok(())
    })
    .unwrap();
}

#[test]
fn a_linked_copy_sits_in_a_new_vector_layer_above_and_shares_points_both_ways() {
    let (mut s, src, copy) = setup();
    let doc = &s.active().unwrap().doc;
    let (src_owner, copy_owner) = (crate::hr_vector_layer::owner(doc, src).unwrap(), crate::hr_vector_layer::owner(doc, copy).unwrap());
    assert_ne!(src_owner, copy_owner, "the copy has its own Vector layer");
    let order: Vec<LayerId> = doc.walk().into_iter().map(|(_, _, l)| l.id).collect();
    assert!(order.iter().position(|i| *i == copy_owner) > order.iter().position(|i| *i == src_owner), "above the source");
    assert_eq!(path(&s, src), path(&s, copy));
    drag_anchor(&mut s, copy, 7.0, 3.0);
    assert_eq!(path(&s, src), path(&s, copy), "the copy's edit reached the source");
    drag_anchor(&mut s, src, -2.0, 5.0);
    assert_eq!(path(&s, src), path(&s, copy), "and the source's edit reached the copy");
    let edited = path(&s, src);
    s.execute("edit.undo", json!({})).unwrap();
    assert_ne!(path(&s, src), edited);
    assert_eq!(path(&s, src), path(&s, copy), "one undo step takes back both");
}

#[test]
fn fill_stays_each_copys_own() {
    let (mut s, src, copy) = setup();
    s.edit("fill", |doc, _| {
        if let Some(l) = doc.layer_mut(copy)
            && let LayerContent::Shape(sh) = &mut l.content
        {
            sh.fill = None;
        }
        Ok(())
    })
    .unwrap();
    let LayerContent::Shape(sh) = &s.active().unwrap().doc.layer(src).unwrap().content else { panic!() };
    assert!(sh.fill.is_some(), "the source keeps its fill");
}

#[test]
fn moving_a_following_copy_moves_them_all_but_a_free_copy_moves_alone() {
    let (mut s, src, copy) = setup();
    let a0 = first_anchor(&s, src);
    s.execute("layer.translate", json!({"layer": copy.0, "dx": 30, "dy": 0})).unwrap();
    assert!(first_anchor(&s, src).x > a0.x, "the source followed the move");
    s.execute(super::FOLLOW_ID, json!({"layer": copy.0, "follow": false})).unwrap();
    let a1 = first_anchor(&s, src);
    s.execute("layer.translate", json!({"layer": copy.0, "dx": 0, "dy": 50})).unwrap();
    assert_eq!(first_anchor(&s, src), a1, "a free copy moves alone");
    assert!(first_anchor(&s, copy).y > a1.y);
    // A reshape of the source still reaches the free copy, where it sits.
    drag_anchor(&mut s, src, 5.0, 0.0);
    let (ps, pc) = (path(&s, src), path(&s, copy));
    let m = free_of(s.active().unwrap().doc.layer(copy).unwrap()).unwrap();
    assert_eq!(fit(&ps, &pc).map(|f| f.m.map(|v| (v * 1e6).round())), Some(m.m.map(|v| (v * 1e6).round())));
    // Moving the following source leaves the free copy where it is.
    let c0 = first_anchor(&s, copy);
    s.execute("layer.translate", json!({"layer": src.0, "dx": -10, "dy": 0})).unwrap();
    assert_eq!(first_anchor(&s, copy), c0);
    // Reset Position puts it back onto the source.
    s.execute(super::FOLLOW_ID, json!({"layer": copy.0, "follow": true})).unwrap();
    assert_eq!(path(&s, src), path(&s, copy));
}

#[test]
fn duplicate_and_delete_leave_no_half_links() {
    let (mut s, src, copy) = setup();
    s.execute("layer.select", json!({"layer": copy.0})).unwrap();
    s.execute("layer.duplicate", json!({})).unwrap();
    let linked = s.active().unwrap().doc.walk().into_iter().filter(|(_, _, l)| link_of(l).is_some()).count();
    assert_eq!(linked, 2, "a plain duplicate is not linked");
    s.execute("layer.delete", json!({"layer": copy.0})).unwrap();
    assert!(link_of(s.active().unwrap().doc.layer(src).unwrap()).is_none(), "the last copy is an ordinary shape");
}

#[test]
fn combining_a_copy_unlinks_it_and_leaves_the_others() {
    let (mut s, src, copy) = setup();
    let other = LayerId(s.execute("shape.create", json!({"rect": [40, 40, 40, 40], "fill": "#ff0000"})).unwrap()["layer"].as_u64().unwrap());
    let before = path(&s, src);
    let _ = take_unlinked();
    s.execute("layer.select", json!({"layer": copy.0})).unwrap();
    s.execute("layer.select", json!({"layer": other.0, "mode": "add"})).unwrap();
    s.execute("vector.pathfinder", json!({"op": "unite"})).unwrap();
    assert_eq!(path(&s, src), before, "the source keeps its shape");
    assert!(take_unlinked() > 0, "the status bar hears of it");
}

#[test]
fn a_whole_shape_turn_is_a_move_and_an_anchor_drag_is_a_reshape() {
    let (s, src, _) = setup();
    let p = path(&s, src);
    let t = Affine::translate(10.0, 5.0).mul(&Affine::rotate(0.4));
    assert!(fit(&p, &p.transform(&t)).is_some());
    let mut q = p.clone();
    q.subpaths[0].knots[0].anchor.x += 3.0;
    assert!(fit(&p, &q).is_none());
}

#[test]
fn dragging_one_corner_of_a_triangle_is_a_reshape_not_a_skew() {
    use photocraft_doc::vector::{Knot, Subpath};
    let tri = |cx: f64, cy: f64| Path {
        subpaths: vec![Subpath { knots: vec![Knot::corner(0.0, 0.0), Knot::corner(40.0, 0.0), Knot::corner(cx, cy)], closed: true, ..Subpath::default() }],
        ..Path::default()
    };
    let p = tri(20.0, 30.0);
    assert!(fit(&p, &tri(26.0, 41.0)).is_none(), "one corner moved");
    let t = Affine::translate(7.0, 3.0).mul(&Affine::rotate(0.3));
    assert!(fit(&p, &p.transform(&t)).is_some(), "the whole triangle turned");
}
