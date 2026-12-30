//! fork(layers-panel): Merged Copy as Smart Layer (UPSTREAM.md › Merged Copy in the Layers menu).
//!
//! Copies of every layer go into one Smart Object at the top of the stack; the originals stay as
//! they are below it. Hidden layers go in too, still hidden. The plain Merged Copy is upstream's
//! `layer.stampVisible` with `{"place":"top"}`.

use std::collections::HashMap;

use photocraft_doc::{Layer, LayerContent, SmartContentsId};
use serde_json::{Value, json};

use crate::commands::CommandSpec;
use crate::{Result, Session};

pub const MERGED_SMART: &str = "layer.mergedCopySmart";
/// The name both merged copies get, numbered.
pub(crate) const NAME: &str = "Merged Copy";

/// Smart Objects inside the copy no longer share their contents with the originals; those that
/// shared contents with each other still do.
fn separate_contents(layers: &mut [Layer]) {
    let mut fresh = HashMap::new();
    for l in layers {
        crate::image_cmds::for_each_layer(std::slice::from_mut(l), &mut |x| {
            if let LayerContent::Smart(sm) = &mut x.content {
                sm.contents_id = *fresh.entry(sm.contents_id).or_insert_with(SmartContentsId::fresh);
            }
        });
    }
}

fn merged_smart(s: &mut Session, p: &Value) -> Result<Value> {
    super::stamp_cmds::object(p, MERGED_SMART)?;
    let id = s.edit("Merged Copy as Smart Layer", |doc, active| {
        super::stamp_cmds::need_visible(doc)?;
        // The layers keep their ids inside: effects that point at another layer still find it.
        let mut layers = doc.layers.clone();
        separate_contents(&mut layers);
        let smart = crate::smart_cmds::layers_to_smart(doc, &doc.next_layer_name(NAME), layers)?;
        let id = crate::layer_place::insert_new(doc, None, smart, crate::layer_place::Place::Above);
        *active = Some(id);
        Ok(id)
    })?;
    super::stamp_cmds::select_only(s, id);
    Ok(json!({ "layer": id.0 }))
}

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: MERGED_SMART,
        label: "Merged Copy as Smart Layer",
        menu: &[],
        shortcut: None,
        params: "{} → {layer} (copies of every layer inside one Smart Object at the top of the stack; the originals stay)",
        enabled: |s| s.active().map(|_| ()).ok_or_else(|| "no document open".into()),
        run: merged_smart,
        journal: true,
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_doc::LayerId;

    /// A red Background, a hidden layer, a half-transparent blue square in a group and an invert
    /// adjustment on top. The Background is active.
    fn session(depth: u32) -> Session {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 64, "height": 64, "depth": depth, "background": "#ff0000"})).unwrap();
        let bg = s.active().unwrap().doc.layers[0].id;
        s.execute("layer.new.layer", json!({"name": "Hidden"})).unwrap();
        s.execute("edit.fill", json!({"color": "#00ff00"})).unwrap();
        let hidden = s.active().unwrap().active_layer.unwrap();
        s.execute("layer.setProps", json!({"layer": hidden.0, "visible": false})).unwrap();
        s.execute("layer.new.layer", json!({"name": "Blue"})).unwrap();
        s.execute("select.rect", json!({"x": 16, "y": 16, "width": 32, "height": 32})).unwrap();
        s.execute("edit.fill", json!({"color": "#0000ff"})).unwrap();
        s.execute("select.deselect", json!({})).unwrap();
        let blue = s.active().unwrap().active_layer.unwrap();
        s.execute("layer.setProps", json!({"layer": blue.0, "opacity": 0.5})).unwrap();
        s.execute("layer.groupLayers", json!({"name": "G"})).unwrap();
        s.execute("layer.newAdjustmentLayer.invert", json!({})).unwrap();
        s.execute("layer.select", json!({"layer": bg.0})).unwrap();
        s
    }

    fn picture(s: &Session) -> Vec<[f32; 4]> {
        let doc = &s.active().unwrap().doc;
        photocraft_compose::render(doc, doc.bounds()).px.clone()
    }

    fn same(a: &[[f32; 4]], b: &[[f32; 4]]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.01))
    }

    fn run(s: &mut Session, cmd: &str, p: Value) -> LayerId {
        LayerId(s.execute(cmd, p).unwrap()["layer"].as_u64().unwrap())
    }

    #[test]
    fn both_copies_land_on_top_look_the_same_and_keep_the_originals() {
        for depth in [8, 16, 32] {
            for (cmd, p) in [("layer.stampVisible", json!({"place": "top"})), (MERGED_SMART, json!({}))] {
                let mut s = session(depth);
                let (before, look) = (s.active().unwrap().doc.layers.clone(), picture(&s));
                let id = run(&mut s, cmd, p);
                let st = s.active().unwrap();
                let (last, rest) = st.doc.layers.split_last().unwrap();
                assert_eq!(last.id, id, "{cmd}: on top, though the Background was active");
                assert_eq!(rest, &before[..], "{cmd}: the originals are untouched");
                assert_eq!((st.active_layer, st.selected_layers.clone()), (Some(id), vec![id]));
                assert!(last.name.starts_with(NAME) && !last.clipped, "{}", last.name);
                assert_eq!(matches!(last.content, LayerContent::Smart(_)), cmd == MERGED_SMART);
                assert!(same(&picture(&s), &look), "{cmd} {depth}-bit: the picture is the same");
                // Alone it shows the same picture too.
                let mut alone = s.active().unwrap().doc.as_ref().clone();
                alone.layers.drain(..before.len());
                assert!(same(&photocraft_compose::render(&alone, alone.bounds()).px, &look), "{cmd} {depth}-bit alone");
                s.undo();
                assert_eq!(s.active().unwrap().doc.layers, before, "{cmd}: one undo step");
            }
        }
    }

    #[test]
    fn the_smart_layer_holds_every_layer_and_unpacks_to_its_own_copies() {
        let mut s = session(8);
        let id = run(&mut s, MERGED_SMART, json!({}));
        let doc = s.active().unwrap().doc.clone();
        let LayerContent::Smart(sm) = &doc.layer(id).unwrap().content else { panic!("smart") };
        let photocraft_doc::SmartSource::Embedded { file_name, bytes } = &sm.source else { panic!("embedded") };
        let inner = crate::smart_cmds::decode_source(file_name, bytes).unwrap();
        let shape = |ls: &[Layer]| ls.iter().map(|l| (l.name.clone(), l.visible, l.opacity)).collect::<Vec<_>>();
        assert_eq!(shape(&inner.layers), shape(&doc.layers[..doc.layers.len() - 1]), "hidden layers included, still hidden");
        // Convert to Layers beside the originals: no id is used twice.
        s.execute("layer.smartObjects.convertToLayers", json!({"layer": id.0})).unwrap();
        let mut ids: Vec<u64> = s.active().unwrap().doc.walk().iter().map(|(_, _, l)| l.id.0).collect();
        let n = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), n, "unique layer ids");
    }

    #[test]
    fn smart_objects_inside_are_cut_loose_from_the_originals() {
        let mut s = session(8);
        s.execute("layer.smartObjects.convertToSmartObject", json!({})).unwrap();
        let mut layers = s.active().unwrap().doc.layers.clone();
        layers.push(layers[0].duplicate());
        let ids = |ls: &[Layer]| ls.iter().filter_map(|l| if let LayerContent::Smart(sm) = &l.content { Some(sm.contents_id) } else { None }).collect::<Vec<_>>();
        let old = ids(&layers);
        separate_contents(&mut layers);
        let new = ids(&layers);
        assert_eq!(new.len(), 2);
        assert!(new[0] == new[1] && new[0] != old[0]);
        run(&mut s, MERGED_SMART, json!({}));
    }

    #[test]
    fn artboards_and_locked_layers_copy_too() {
        let mut s = session(8);
        s.execute("layer.lockOthers", json!({})).unwrap();
        run(&mut s, MERGED_SMART, json!({}));
        let mut s = session(8);
        s.execute("layer.new.artboard", json!({"x": 0, "y": 0, "width": 40, "height": 40})).unwrap();
        let look = picture(&s);
        run(&mut s, MERGED_SMART, json!({}));
        assert!(same(&picture(&s), &look));
    }

    #[test]
    fn it_fails_gracefully() {
        let mut s = Session::new();
        assert!(s.execute(MERGED_SMART, json!({})).is_err(), "no document");
        s.execute("file.new", json!({"width": 8, "height": 8})).unwrap();
        for bad in [json!([1]), json!("x"), json!(3)] {
            assert!(s.execute(MERGED_SMART, bad).is_err());
        }
        assert!(s.execute("layer.stampVisible", json!({"place": "bottom"})).is_err());
        let bg = s.active().unwrap().doc.layers[0].id;
        s.execute("layer.setProps", json!({"layer": bg.0, "visible": false})).unwrap();
        let rev = s.active().unwrap().revision;
        assert!(s.execute(MERGED_SMART, json!({})).is_err(), "nothing visible");
        assert_eq!(s.active().unwrap().revision, rev);
    }
}
