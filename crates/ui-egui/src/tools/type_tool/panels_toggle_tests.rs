//! fork(menus-prompts): the Type options bar has no Create Warped Text and no Character panel
//! button: the floating bar over the layer has both.

use egui::accesskit::Role;
use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use photocraft_doc::LayerId;
use serde_json::json;

use crate::PhotocraftApp;

fn bare_app() -> PhotocraftApp {
    let mut app = PhotocraftApp::new(photocraft_engine::Session::new(), crate::Services::default());
    app.ui.tool = crate::state::Tool::Type;
    app
}

/// An app with one selected type layer, and the layer's id.
fn app_with_layer() -> (PhotocraftApp, LayerId) {
    let mut app = bare_app();
    app.run("file.new", json!({"width": 200, "height": 100})).unwrap();
    let made = app.run("type.create", json!({"text": "Sample", "font": "Inter", "size": 18})).unwrap();
    let id = LayerId(made["layer"].as_u64().unwrap());
    app.run("layer.select", json!({"layer": id.0, "mode": "replace"})).unwrap();
    (app, id)
}

fn editing(mut app: PhotocraftApp, id: LayerId) -> PhotocraftApp {
    app.ui.text_edit = Some(crate::state::TextEdit {
        layer: id.0,
        document: None,
        caret: 2,
        anchor: 2,
        session: "panels-toggle".into(),
        created: false,
        mask: false,
        dragging: false,
        resize: None,
        preedit: None,
    });
    app
}

/// The options bar in a row, once the app's fonts are set up (the first pass has none).
fn harness(app: PhotocraftApp) -> Harness<'static, PhotocraftApp> {
    let mut h = Harness::builder().with_size(vec2(1400.0, 200.0)).with_max_steps(16).build_ui_state(
        |ui, app| {
            if ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("medium".into()))) {
                ui.horizontal(|ui| super::options_bar::options_bar(app, ui));
            }
        },
        app,
    );
    PhotocraftApp::setup_context(&h.ctx, Default::default());
    h.run_steps(4);
    h
}

fn repeats_nothing(app: PhotocraftApp) {
    let h = harness(app);
    for label in ["Create warped text", "Toggle Character and Paragraph panels"] {
        assert!(h.query_by_role_and_label(Role::Button, label).is_none(), "{label}");
    }
}

#[test]
fn the_bar_does_not_repeat_the_floating_bars_buttons() {
    repeats_nothing(app_with_layer().0);
}

#[test]
fn nor_while_editing() {
    let (app, id) = app_with_layer();
    repeats_nothing(editing(app, id));
}

/// Font, size, alignment and colour show in one bar: the floating one when it is there.
#[test]
fn font_and_colour_leave_the_bar_while_the_floating_bar_has_them() {
    let mut h = harness(app_with_layer().0);
    let has = |h: &Harness<'static, PhotocraftApp>| h.query_by_role_and_label(Role::Button, "Set the text color").is_some();
    assert!(has(&h));
    crate::tools::hr_context_bar::drawn_for_test(&h.ctx);
    h.run_steps(2);
    assert!(!has(&h));
}

/// While editing, the bar still ends with Cancel and Commit, both inside it.
#[test]
fn while_editing_cancel_and_commit_end_the_bar() {
    let (app, id) = app_with_layer();
    let h = harness(editing(app, id));
    for label in ["Cancel any", "Commit any"] {
        let button = h.query_all_by_role(Role::Button).find(|b| b.accesskit_node().label().is_some_and(|l| l.starts_with(label)));
        let r = button.unwrap_or_else(|| panic!("no {label}")).rect();
        assert!(r.right() <= 1400.0, "{label} {r:?}");
    }
}
