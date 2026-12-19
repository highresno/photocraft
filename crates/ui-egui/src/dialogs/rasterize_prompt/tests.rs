use egui::Modifiers;
use photocraft_doc::LayerContent;
use serde_json::json;

use super::*;
use crate::canvas::{ToolEvent, tool_event};

/// A document whose active layer is a `kind` layer over a white Background.
pub(super) fn app_with(kind: Kind) -> PhotocraftApp {
    let mut app = PhotocraftApp::new(photocraft_engine::Session::new(), Default::default());
    app.run("file.new", json!({"width": 120, "height": 80})).unwrap();
    match kind {
        Kind::Type => app.run("type.create", json!({"x": 10, "y": 40, "text": "Hello"})).map(|_| ()),
        Kind::Shape => app.run("shape.create", json!({"kind": "rect", "rect": [10, 10, 60, 40], "fill": "#ff0000"})).map(|_| ()),
        Kind::SmartObject => {
            app.run("layer.new.layer", json!({})).unwrap();
            app.run("edit.fill", json!({"color": "#00ff00"})).unwrap();
            app.run("layer.smartObjects.convertToSmartObject", json!({})).map(|_| ())
        }
        Kind::Fill => app.run("layer.newFillLayer.solidColor", json!({"color": "#00ff00"})).map(|_| ()),
    }
    .unwrap();
    // A new fill layer targets its mask (Photoshop); painting its content means targeting the
    // layer itself, as a click on its thumbnail does.
    app.ui.mask_target = false;
    app.sync_mask_targets();
    app.run("tools.setColors", json!({"foreground": "#0000ff"})).unwrap();
    app
}

pub(super) fn active_content(app: &PhotocraftApp) -> &'static str {
    let st = app.session.active().unwrap();
    st.doc.layer(st.active_layer.unwrap()).unwrap().content.kind_name()
}

pub(super) fn past(app: &PhotocraftApp) -> usize {
    app.session.active().unwrap().history.past_len()
}

pub(super) fn click(app: &mut PhotocraftApp, x: f64, y: f64) {
    tool_event(app, ToolEvent::Down { x, y, pressure: 1.0 }, Modifiers::NONE);
    tool_event(app, ToolEvent::Up { x, y }, Modifiers::NONE);
}

pub(super) fn prompt(app: &PhotocraftApp) -> Option<&crate::state::Dialog> {
    app.ui.dialogs.iter().find(|d| owns(&d.fields))
}

/// #8806: OK on the prompt rasterizes and adds one history state; the held click is not
/// replayed, and the next click paints with no prompt. fork(vector-panels): the Brush and Pencil
/// no longer ask (they paint on a new layer above, or inside a shape); Sponge and Color
/// Replacement, which only change existing pixels, still ask on every kind (UPSTREAM.md › Paint
/// on a new layer above, Pixel tools on vectors).
#[test]
fn ok_rasterizes_without_replaying_the_click() {
    for kind in Kind::ALL {
        for tool in [Tool::Sponge, Tool::ColorReplacement] {
            let mut app = app_with(kind);
            app.ui.tool = tool;
            let before = past(&app);
            click(&mut app, 30.0, 20.0);
            let d = prompt(&app).unwrap_or_else(|| panic!("{kind:?}/{tool:?}: no prompt"));
            assert_eq!(d.fields["message"], json!(kind.message()));
            assert_eq!(past(&app), before, "nothing happens until the answer");
            let id = d.id;
            let r = crate::dialogs::confirm(&mut app, id).unwrap();
            assert!(r.get("rasterized").is_some());
            assert_eq!(active_content(&app), "Pixel");
            assert_eq!(past(&app), before + 1, "{kind:?}/{tool:?}: rasterize only, the held click is not replayed");
            click(&mut app, 30.0, 20.0);
            assert!(prompt(&app).is_none(), "{kind:?}/{tool:?}: the next click asks nothing");
            // One undo after another takes the layer back to what it was.
            while past(&app) > before + 1 {
                app.session.undo();
            }
            assert_eq!(active_content(&app), "Pixel");
            app.session.undo();
            assert_eq!(active_content(&app), kind_name(kind));
        }
    }
}

/// fork(vector-panels): the Brush and Pencil paint a type layer, Smart Object or fill layer on a
/// new pixel layer right above it, and a shape on a new layer clipped to it, without asking; the
/// layer itself is untouched (UPSTREAM.md › Paint on a new layer above, Pixel tools on vectors).
#[test]
fn painting_a_type_smart_object_fill_or_shape_layer_paints_on_a_new_layer_without_asking() {
    for kind in Kind::ALL {
        for tool in [Tool::Brush, Tool::Pencil] {
            let mut app = app_with(kind);
            app.ui.tool = tool;
            let st = app.session.active().unwrap();
            let (layer, count) = (st.active_layer.unwrap(), st.doc.walk().len());
            let original = st.doc.layer(layer).unwrap().content.clone();
            click(&mut app, 30.0, 20.0);
            assert!(prompt(&app).is_none(), "{kind:?}/{tool:?} asks nothing");
            let st = app.session.active().unwrap();
            assert_eq!(st.doc.walk().len(), count + 1, "{kind:?}/{tool:?}: one new layer");
            assert_ne!(st.active_layer, Some(layer), "{kind:?}/{tool:?}: the new layer is the one painted");
            assert_eq!(active_content(&app), "Pixel");
            assert_eq!(st.doc.layer(layer).unwrap().content, original, "{kind:?}/{tool:?}: the layer itself is untouched");
        }
    }
}
fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Type => "Type",
        Kind::Shape => "Shape",
        Kind::SmartObject => "Smart Object",
        Kind::Fill => "Fill",
    }
}

#[test]
fn cancel_does_nothing() {
    let mut app = app_with(Kind::Type);
    // fork(vector-panels): a tool that still asks (the Brush paints on a new layer instead).
    app.ui.tool = Tool::Sponge;
    let before = (past(&app), app.session.active().unwrap().doc.clone());
    click(&mut app, 30.0, 20.0);
    let id = prompt(&app).unwrap().id;
    // A second press while it is up doesn't stack another prompt.
    click(&mut app, 40.0, 20.0);
    assert_eq!(app.ui.dialogs.len(), 1);
    app.ui.close_dialog(id).unwrap();
    assert_eq!(past(&app), before.0);
    assert!(std::sync::Arc::ptr_eq(&app.session.active().unwrap().doc, &before.1) || *app.session.active().unwrap().doc == *before.1);
    assert_eq!(active_content(&app), "Type");
}
#[test]
fn only_pixel_painting_asks() {
    let mut app = app_with(Kind::Type);
    for tool in [Tool::Move, Tool::RectMarquee, Tool::Eyedropper, Tool::Hand, Tool::Type] {
        app.ui.tool = tool;
        click(&mut app, 30.0, 20.0);
        assert!(prompt(&app).is_none(), "{tool:?} must not ask");
        app.ui.text_edit = None;
    }
    // fork(vector-panels): the tools that only change existing pixels ask; the ones that add
    // paint use a new layer above (UPSTREAM.md › Paint on a new layer above).
    for tool in [Tool::Eraser, Tool::Dodge, Tool::Burn, Tool::Sponge] {
        app.ui.tool = tool;
        click(&mut app, 30.0, 20.0);
        let id = prompt(&app).unwrap_or_else(|| panic!("{tool:?} asks")).id;
        app.ui.close_dialog(id);
    }
    for tool in [Tool::CloneStamp, Tool::PaintBucket, Tool::Smudge] {
        let mut app = app_with(Kind::Type);
        app.ui.tool = tool;
        click(&mut app, 30.0, 20.0);
        assert!(prompt(&app).is_none(), "{tool:?} paints on a new layer");
    }
    // ⌥-click with the Clone Stamp sets the source.
    app.ui.tool = Tool::CloneStamp;
    tool_event(&mut app, ToolEvent::Down { x: 30.0, y: 20.0, pressure: 1.0 }, Modifiers::ALT);
    assert!(prompt(&app).is_none());
    // Painting the layer's mask needs no rasterizing.
    app.run("layer.layerMask.revealAll", json!({})).unwrap();
    app.ui.mask_target = true;
    app.ui.tool = Tool::Brush;
    click(&mut app, 30.0, 20.0);
    assert!(prompt(&app).is_none());
    assert!(app.session.active().unwrap().doc.layers.iter().any(|l| matches!(l.content, LayerContent::Text(_))));
}
/// A prompt with missing, stale or malformed fields returns an error instead of panicking; a
/// bad tool or point still just rasterizes.
#[test]
fn a_stale_or_bad_prompt_fails_gracefully() {
    let mut app = app_with(Kind::Type);
    app.ui.tool = Tool::Sponge; // fork(vector-panels): still asks (the Brush paints on a new layer)
    click(&mut app, 30.0, 20.0);
    let id = prompt(&app).unwrap().id;
    // The layer was rasterized elsewhere meanwhile: OK reports the error, nothing panics.
    app.run("layer.rasterize.type", json!({})).unwrap();
    assert!(crate::dialogs::confirm(&mut app, id).is_err());
    // Garbage fields.
    for f in [json!({"__rasterize": "plaid", "layer": 1}), json!({"__rasterize": "type"}), json!({"__rasterize": "type", "layer": u64::MAX})] {
        let id = app.ui.open_dialog(crate::state::DialogKind::Command, f.as_object().unwrap().clone());
        assert!(crate::dialogs::confirm(&mut app, id).is_err(), "{f}");
    }
    // A bad tool or point still just rasterizes.
    let mut app = app_with(Kind::Fill);
    let layer = app.session.active().unwrap().active_layer.unwrap();
    let id = open(&mut app, Kind::Fill, layer, Tool::Brush, [f64::NAN, 1.0, 1.0]);
    app.ui.dialog_mut(id).unwrap().fields.insert("tool".into(), json!("no such tool"));
    let r = crate::dialogs::confirm(&mut app, id).unwrap();
    assert!(r.get("rasterized").is_some());
    assert_eq!(active_content(&app), "Pixel");
}

#[test]
fn the_control_channel_sees_and_confirms_the_prompt() {
    let mut app = app_with(Kind::Shape);
    let ctx = egui::Context::default();
    app.ui.tool = Tool::Sponge; // fork(vector-panels): the Pencil paints inside a shape without asking
    let call = |app: &mut PhotocraftApp, method: &str, params: serde_json::Value| {
        let (req, _rx) = crate::control::ControlRequest::new(method, params);
        match crate::control::handle(app, &ctx, &req) {
            crate::control::Outcome::Done(v) => v,
            _ => panic!("deferred"),
        }
    };
    call(&mut app, "ui.pointer", json!({"events": [{"kind": "down", "x": 30, "y": 20}, {"kind": "up", "x": 30, "y": 20}]}));
    let id = prompt(&app).map(|d| d.id).expect("prompt");
    let r = call(&mut app, "ui.dialog.confirm", json!({"dialog": id}));
    assert_eq!(r["ok"], json!(true), "{r}");
    assert_eq!(active_content(&app), "Pixel");
}

pub(super) const BLUR: &str = "filter.blur.gaussianBlur";

pub(super) fn menu(app: &mut PhotocraftApp, id: &str) -> Result<serde_json::Value, String> {
    crate::menus::invoke(app, &egui::Context::default(), id, json!({}))
}

/// Answers the filter prompt, then the frame runs the queued filter.
pub(super) fn answer(app: &mut PhotocraftApp, id: u64) {
    crate::dialogs::confirm(app, id).unwrap();
    run_pending(app, &egui::Context::default());
}

fn filter_dialog(app: &PhotocraftApp) -> Option<u64> {
    app.ui.dialogs.iter().find(|d| d.fields.get("__command") == Some(&json!(BLUR)) && !owns(&d.fields)).map(|d| d.id)
}

/// #4303 upstream: Gaussian Blur on a type layer asked to rasterize first. fork(live-effects): a
/// type layer takes the filter directly as a live effect: no prompt, the text stays editable
/// (UPSTREAM.md › Live Effects).
#[test]
fn a_filter_on_a_type_layer_opens_without_asking_and_keeps_the_text() {
    let mut app = app_with(Kind::Type);
    assert!(app.session.is_enabled(BLUR), "the engine takes the filter on the type layer");
    assert!(crate::menus::is_enabled(&app, BLUR));
    let before = past(&app);
    menu(&mut app, BLUR).unwrap();
    assert!(prompt(&app).is_none(), "no rasterize question");
    // fork(live-effects): the menu puts the blur on at once, no first dialog (UPSTREAM.md › Effects open live).
    assert!(filter_dialog(&app).is_none(), "no Gaussian Blur dialog");
    assert_eq!(active_content(&app), "Type");
    assert_eq!(past(&app), before + 1, "the blur only");
    assert_eq!(app.session.journal.last().map(|(id, _)| id.as_str()), Some(BLUR));
}
/// fork(live-effects): only a filter the engine still refuses on a type layer asks (Vanishing
/// Point); cancelling that prompt changes nothing.
#[test]
fn cancelling_the_filter_prompt_keeps_the_type_layer() {
    const VP: &str = "filter.vanishingPoint";
    let mut app = app_with(Kind::Type);
    let before = (past(&app), app.session.active().unwrap().doc.clone());
    menu(&mut app, VP).unwrap();
    // The menu again while it is up doesn't stack another prompt.
    menu(&mut app, VP).unwrap();
    assert_eq!(app.ui.dialogs.len(), 1);
    let id = prompt(&app).unwrap().id;
    crate::dialogs::cancel(&mut app, id).unwrap();
    assert!(app.ui.dialogs.is_empty());
    assert_eq!(past(&app), before.0);
    assert_eq!(*app.session.active().unwrap().doc, *before.1);
    assert_eq!(active_content(&app), "Type");
}
/// A filter without a dialog runs at once. fork(live-effects): on the type layer itself, which
/// stays a type layer (upstream rasterized it first).
#[test]
fn a_filter_without_a_dialog_runs_on_a_type_layer_at_once() {
    let mut app = app_with(Kind::Type);
    let before = past(&app);
    menu(&mut app, "filter.blur.blurMore").unwrap();
    assert!(prompt(&app).is_none());
    assert!(app.ui.dialogs.is_empty());
    assert!(!app.ui.status_error, "{}", app.ui.status);
    assert_eq!(past(&app), before + 1);
    assert_eq!(active_content(&app), "Type");
}
#[test]
fn filter_menu_items_follow_the_engine_on_type_and_shape_layers() {
    // fork(live-effects): type and shape layers take filters as live effects, so the menu shows
    // what the engine allows, with no prompt in between (UPSTREAM.md › Live Effects).
    for kind in [Kind::Type, Kind::Shape] {
        let app = app_with(kind);
        assert!(app.session.is_enabled(BLUR), "{kind:?}");
        assert!(crate::menus::is_enabled(&app, BLUR), "{kind:?}");
    }
    // A locked type layer: no prompt can help either, so the menu follows the engine.
    let mut app = app_with(Kind::Type);
    app.run("layer.lockLayers", json!({"pixels": true})).unwrap();
    assert!(filter_needs(&app, BLUR).is_none());
    assert_eq!(crate::menus::is_enabled(&app, BLUR), app.session.is_enabled(BLUR));
    // Non-filter commands a type layer greys are untouched.
    let app = app_with(Kind::Type);
    assert_eq!(crate::menus::is_enabled(&app, "edit.fill"), app.session.is_enabled("edit.fill"));
}
/// The dialogs, and the filter a prompt queued, frame by frame.
pub(super) fn harness(app: PhotocraftApp) -> egui_kittest::Harness<'static, PhotocraftApp> {
    let h = egui_kittest::Harness::builder().with_size(egui::vec2(1000.0, 700.0)).build_ui_state(
        |ui, app| {
            crate::dialogs::show(app, ui.ctx());
            run_pending(app, ui.ctx());
        },
        app,
    );
    PhotocraftApp::setup_context(&h.ctx, crate::theme::ThemeKind::ALL[0]);
    h
}

/// The filters with their own window or mode open on a type layer. fork(live-effects): directly
/// where the engine takes them on the layer; through the Rasterize prompt where it doesn't.
#[test]
fn filters_with_their_own_window_open_on_a_type_layer() {
    type IsOpen = fn(&PhotocraftApp) -> bool;
    let open: [(&str, IsOpen); 4] = [
        ("filter.liquify", |a| a.distort.liquify.is_some()),
        ("filter.filterGallery", |a| a.distort.gallery.is_some()),
        ("filter.cameraRaw", |a| a.camera_raw.is_some()),
        ("filter.adaptiveWideAngle", |a| a.wide_angle.is_some()),
    ];
    for (filter, is_open) in open {
        let mut app = app_with(Kind::Type);
        assert!(crate::menus::is_enabled(&app, filter), "{filter}");
        menu(&mut app, filter).unwrap();
        if let Some(id) = prompt(&app).map(|d| d.id) {
            assert!(!is_open(&app), "{filter}: waits for the answer");
            answer(&mut app, id);
            assert_eq!(active_content(&app), "Pixel", "{filter}");
        }
        assert!(!app.ui.status_error, "{filter}: {}", app.ui.status);
        assert!(is_open(&app), "{filter}: its window opens");
    }
}
/// Last Filter is live only when there is a filter to repeat. fork(live-effects): it repeats it on
/// the type layer itself, with no prompt.
#[test]
fn last_filter_on_a_type_layer_needs_a_filter_to_repeat() {
    let mut app = app_with(Kind::Type);
    assert!(!crate::menus::is_enabled(&app, "filter.lastFilter"), "nothing to repeat yet");
    app.run("layer.new.layer", json!({})).unwrap();
    app.run("edit.fill", json!({"color": "#00ff00"})).unwrap();
    app.run("filter.blur.blurMore", json!({})).unwrap();
    let st = app.session.active().unwrap();
    let text = st.doc.layers.iter().find(|l| matches!(l.content, LayerContent::Text(_))).unwrap().id;
    app.run("layer.select", json!({"layer": text.0})).unwrap();
    assert!(crate::menus::is_enabled(&app, "filter.lastFilter"));
    let before = past(&app);
    menu(&mut app, "filter.lastFilter").unwrap();
    assert!(prompt(&app).is_none());
    assert!(!app.ui.status_error, "{}", app.ui.status);
    assert_eq!(active_content(&app), "Type");
    assert_eq!(past(&app), before + 1, "Blur More again");
    assert_eq!(app.session.journal.iter().filter(|(id, _)| id == "filter.blur.blurMore").count(), 2);
}
/// Every Filter menu item live on a pixel layer is live on a type layer. fork(live-effects): most
/// run on the type layer directly; the few the engine still refuses there get there through the
/// Rasterize prompt.
#[test]
fn every_filter_live_on_pixels_is_live_on_a_type_layer() {
    let ids: Vec<&str> = crate::menu_catalog::CATALOG.iter().filter(|e| e.3.starts_with("filter.")).map(|e| e.3).collect();
    let mut pixels = app_with(Kind::Type);
    pixels.run("layer.rasterize.type", json!({})).unwrap();
    let (mut direct, mut asked) = (0, 0);
    for id in ids {
        if !crate::menus::is_enabled(&pixels, id) {
            continue;
        }
        let mut app = app_with(Kind::Type);
        assert!(crate::menus::is_enabled(&app, id), "{id}");
        if app.session.is_enabled(id) {
            direct += 1;
            continue;
        }
        menu(&mut app, id).unwrap();
        let d = prompt(&app).unwrap_or_else(|| panic!("{id}: no prompt")).id;
        answer(&mut app, d);
        assert!(!app.ui.status_error, "{id}: {}", app.ui.status);
        assert_eq!(active_content(&app), "Pixel", "{id}");
        asked += 1;
    }
    assert!(direct > 40, "{direct} filters run on the type layer itself");
    assert!(direct > asked, "{direct} direct, {asked} through the prompt");
}
/// Vanishing Point edits pixels only: its prompt offers Rasterize, not Convert to Smart Object.
#[test]
fn vanishing_point_offers_only_rasterize() {
    use egui_kittest::kittest::Queryable;
    let app = app_with(Kind::Type);
    let mut h = harness(app);
    assert!(crate::menus::is_enabled(h.state(), "filter.vanishingPoint"));
    menu(h.state_mut(), "filter.vanishingPoint").unwrap();
    h.run_steps(4);
    assert!(h.query_by_label("Convert to Smart Object").is_none());
    let id = prompt(h.state()).unwrap().id;
    h.state_mut().ui.dialog_mut(id).unwrap().fields.insert("choice".into(), json!("smartObject"));
    assert!(crate::dialogs::confirm(h.state_mut(), id).is_err(), "no conversion behind its back");
    assert_eq!(active_content(h.state()), "Type");
    menu(h.state_mut(), "filter.vanishingPoint").unwrap();
    h.run_steps(4);
    // fork(upstream-fixes): the prompt is a card titled "Rasterize"; its row is the button.
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Rasterize").click();
    h.run_steps(4);
    assert_eq!(active_content(h.state()), "Pixel");
    assert!(h.state().distort.vanishing.is_some(), "Vanishing Point opens");
}
