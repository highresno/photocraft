//! fork(layers-panel, animation, vector-panels): what the saved mark, a saved file and one undo
//! hold (UPSTREAM.md › Fixes from the full app test).
use crate::Session;
use serde_json::json;

fn session() -> Session {
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 64, "height": 64})).unwrap();
    s
}

#[test]
fn opening_the_timeline_leaves_the_file_saved_and_a_key_does_not() {
    let mut s = session();
    let st = s.active_mut().unwrap();
    st.saved_revision = st.revision;
    s.execute("timeline.create", json!({"duration": 120, "fps": 24.0})).unwrap();
    assert!(!s.active().unwrap().is_dirty(), "an empty timeline is no edit");
    s.execute("timeline.setFrame", json!({"frame": 10})).unwrap();
    assert!(!s.active().unwrap().is_dirty(), "nor is moving the playhead");
    s.execute("layer.new.layer", json!({})).unwrap();
    assert!(s.active().unwrap().is_dirty());
}

#[test]
fn a_saved_file_opens_with_the_same_layers_selected() {
    let mut s = session();
    let ids: Vec<_> = (0..3)
        .map(|_| {
            s.execute("layer.new.layer", json!({})).unwrap();
            s.active().unwrap().active_layer.unwrap()
        })
        .collect();
    s.execute("layer.select", json!({"layer": ids[0].0})).unwrap();
    s.execute("layer.select", json!({"layer": ids[1].0, "mode": "add"})).unwrap();
    let names = |s: &Session| {
        let st = s.active().unwrap();
        let name = |id| st.doc.layer(id).unwrap().name.clone();
        (name(st.active_layer.unwrap()), st.selected_layers().into_iter().map(name).collect::<Vec<_>>())
    };
    let before = names(&s);
    assert_eq!(before.1.len(), 2);
    let bytes = photocraft_format::save_to_bytes(&s.active().unwrap().doc_to_save(), &Default::default()).unwrap();
    let doc = photocraft_format::load_from_bytes(&bytes).unwrap();
    s.add_document(doc, None);
    assert_eq!(names(&s), before);
    assert!(s.active().unwrap().doc.hr_selected.is_empty(), "only a save holds them");
}

#[test]
fn a_layer_made_to_paint_on_and_its_first_paint_are_one_step() {
    let mut s = session();
    let steps = |s: &Session| s.active().unwrap().history.entries().len();
    let before = steps(&s);
    let fresh = |s: &mut Session| {
        s.execute("layer.new.layer", json!({})).unwrap();
        let st = s.active_mut().unwrap();
        st.hr_fresh_layer = st.active_layer.map(|id| (id, st.revision));
    };
    fresh(&mut s);
    s.execute("edit.fill", json!({"contents": "black"})).unwrap();
    assert_eq!(steps(&s), before + 1);
    s.execute("edit.fill", json!({"contents": "white"})).unwrap();
    assert_eq!(steps(&s), before + 2, "the next paint is a step of its own");
    // Something else first: nothing joins.
    fresh(&mut s);
    s.execute("layer.setProps", json!({"opacity": 0.5})).unwrap();
    s.execute("edit.fill", json!({"contents": "black"})).unwrap();
    assert_eq!(steps(&s), before + 5);
}
