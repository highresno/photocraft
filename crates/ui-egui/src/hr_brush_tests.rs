//! fork(brushes): Magnus's brush shortcuts and popup (UPSTREAM.md › Brush shortcuts and popup).
//! Ctrl+right-drag with the Brush changes its hardness (and nothing else), a plain Ctrl+right-click
//! still lists the layers, and the Brush Preset picker shows the colours and starts folded.

use egui::{Modifiers, PointerButton, Pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;

use crate::PhotocraftApp;
use crate::state::Tool;

/// Ctrl as egui reports it off the Mac: Control, which is also the command key.
const CTRL: Modifiers = Modifiers { alt: false, ctrl: true, shift: false, mac_cmd: false, command: true };

fn harness() -> Harness<'static, PhotocraftApp> {
    let mut app = PhotocraftApp::new(photocraft_engine::Session::new(), crate::Services::default());
    app.run("file.new", json!({"width": 200, "height": 100, "background": "white"})).unwrap();
    app.ui.tool = Tool::Brush;
    app.run("tools.setBrush", json!({"brush": {"size": 30, "hardness": 0.5}})).unwrap();
    let mut h = Harness::builder().with_size(vec2(900.0, 600.0)).build_ui_state(
        |ui, app: &mut PhotocraftApp| {
            let ctx = ui.ctx().clone();
            if !ctx.fonts(|f| f.families().contains(&egui::FontFamily::Name("medium".into()))) {
                return;
            }
            crate::shortcuts::handle(app, &ctx);
            egui::CentralPanel::default().show(ui, |ui| crate::canvas::document_area(app, ui));
        },
        app,
    );
    PhotocraftApp::setup_context(&h.ctx, crate::theme::ThemeKind::ALL[0]);
    h.run_steps(4);
    let v = &mut h.state_mut().ui.views[0];
    v.zoom = 1.0;
    v.center = [100.0, 50.0];
    v.fit_pending = false;
    h.run_steps(2);
    h
}

fn mods(h: &mut Harness<'static, PhotocraftApp>, m: Modifiers) {
    h.event(egui::Event::ModifiersChanged(m));
    h.run_steps(1);
}

fn button(h: &mut Harness<'static, PhotocraftApp>, p: Pos2, down: bool, m: Modifiers) {
    h.event(egui::Event::PointerButton { pos: p, button: PointerButton::Secondary, pressed: down, modifiers: m });
    h.run_steps(1);
}

/// A right-button drag by `dx` screen points from the canvas centre, `m` held throughout.
fn right_drag(h: &mut Harness<'static, PhotocraftApp>, dx: f32, m: Modifiers) {
    let c = h.state().last_canvas_rect.center();
    mods(h, m);
    h.event(egui::Event::PointerMoved(c));
    h.run_steps(1);
    button(h, c, true, m);
    for i in 1..=8 {
        h.event(egui::Event::PointerMoved(c + vec2(dx * i as f32 / 8.0, 0.0)));
        h.run_steps(1);
    }
    button(h, c + vec2(dx, 0.0), false, m);
    h.run_steps(2);
    mods(h, Modifiers::NONE);
}

#[test]
fn ctrl_right_drag_changes_only_the_hardness() {
    let mut h = harness();
    let pixels = h.state().session.active().map(|st| st.revision);
    right_drag(&mut h, 77.0, CTRL);
    let b = &h.state().session.tools.brush;
    assert_eq!(b.size, 30.0, "the size stays");
    assert!((b.hardness - 0.7).abs() < 0.011, "77 points right: 50 % to 70 %, got {}", b.hardness);
    assert!(h.state().brush_resize.is_none(), "the drag ended with the button");
    assert_eq!(h.state().session.active().map(|st| st.revision), pixels, "nothing painted or moved");
    // To the left: softer, never below 0 %.
    right_drag(&mut h, -400.0, CTRL);
    assert_eq!(h.state().session.tools.brush.hardness, 0.0);
    assert_eq!(h.state().session.tools.brush.size, 30.0);
}

#[test]
fn alt_right_drag_still_resizes() {
    let mut h = harness();
    right_drag(&mut h, 20.0, Modifiers::ALT);
    assert_ne!(h.state().session.tools.brush.size, 30.0);
}

#[test]
fn ctrl_right_click_still_lists_the_layers() {
    let mut h = harness();
    let c = h.state().last_canvas_rect.center();
    mods(&mut h, CTRL);
    h.event(egui::Event::PointerMoved(c));
    h.run_steps(1);
    button(&mut h, c, true, CTRL);
    button(&mut h, c, false, CTRL);
    assert!(h.state().ui.layer_menu.is_some(), "Ctrl+right-click lists the layers under the pointer");
    assert_eq!(h.state().session.tools.brush.hardness, 0.5);
}

#[test]
fn hardness_drag_rate_and_bounds() {
    use crate::brush_resize::{hardened, is_hardness_gesture};
    assert_eq!(hardened(0.5, crate::brush_resize::HARDNESS_TRAVEL / 2.0), 1.0);
    assert_eq!(hardened(0.5, f32::NAN), 0.5);
    assert_eq!(hardened(f32::INFINITY, 0.0), 1.0);
    assert!(is_hardness_gesture(CTRL));
    assert!(!is_hardness_gesture(CTRL | Modifiers::ALT), "Ctrl+Alt is the size and hardness resize");
    assert!(!is_hardness_gesture(CTRL | Modifiers::SHIFT));
}

/// The picker body: folded, Size/Hardness and the active brush only; unfolded, the library too.
fn picker(open: bool) -> Harness<'static, Vec<crate::brush_picker::Pick>> {
    let size = vec2(crate::brush_picker::DEFAULT_SIZE[0], crate::brush_picker::DEFAULT_SIZE[1]);
    let mut h = Harness::builder().with_size(vec2(600.0, 700.0)).build_ui_state(
        move |ui, picks: &mut Vec<crate::brush_picker::Pick>| {
            crate::hr_brush_popup::ON_IN_TESTS.with(|f| f.set(true));
            if !ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("semibold".into()))) {
                return;
            }
            crate::hr_brush_popup::set_library_open(ui.ctx(), open);
            let mut brush = photocraft_engine::BrushSettings::default();
            let mut list = crate::brush_picker::list_state();
            picks.extend(crate::brush_picker::body(ui, &mut brush, &[], None, &mut list, size));
        },
        Vec::new(),
    );
    PhotocraftApp::setup_context(&h.ctx, crate::theme::ThemeKind::ALL[0]);
    h.run_steps(2);
    h
}

#[test]
fn the_picker_has_no_colours_row_and_starts_folded() {
    let h = picker(false);
    // fork(colour): the colours live in the wheel beside the picker (Switch and Default under it).
    assert!(h.query_by_label("Set foreground color").is_none());
    assert!(h.query_by_label("Brushes").is_some(), "the fold row");
    assert!(h.query_by_label("New Brush Preset").is_none(), "folded: no library");
    let h = picker(true);
    assert!(h.query_by_label("New Brush Preset").is_some(), "unfolded: the library");
}

#[test]
fn opening_the_picker_folds_the_library_again() {
    crate::hr_brush_popup::ON_IN_TESTS.with(|f| f.set(true));
    let ctx = egui::Context::default();
    let mut ui = crate::state::UiState::default();
    crate::hr_brush_popup::set_library_open(&ctx, true);
    crate::brush_picker::open(&mut ui, &ctx, [10.0, 10.0]);
    assert!(!crate::hr_brush_popup::library_open(&ctx));
}

#[test]
fn the_wheel_buttons_swap_and_reset_the_colours() {
    let mut app = PhotocraftApp::new(photocraft_engine::Session::new(), crate::Services::default());
    app.run("tools.setColors", json!({"foreground": [1.0, 0.0, 0.0, 1.0], "background": [0.0, 0.0, 1.0, 1.0]})).ok();
    let (fg, bg) = (app.session.tools.foreground, app.session.tools.background);
    crate::hr_brush_popup::apply(&mut app, crate::hr_brush_popup::ColorPick::Swap);
    assert_eq!((app.session.tools.foreground, app.session.tools.background), (bg, fg));
    crate::hr_brush_popup::apply(&mut app, crate::hr_brush_popup::ColorPick::Defaults);
    assert_ne!(app.session.tools.foreground, bg, "back to the default colours");
}

// fork(brushes): UPSTREAM.md › Brush cursor stays while dragging.
#[test]
fn the_brush_cursor_stays_while_dragging_unless_there_is_no_circle_to_keep() {
    use crate::brush_resize::hr_steady;
    let mut h = harness();
    assert!(hr_steady(h.state()), "the default Normal Brush Tip keeps the painting cursor");
    let app = h.state_mut();
    for (value, steady) in [("fullSizeTip", true), ("standard", false), ("precise", false), ("normalTip", true)] {
        app.run("prefs.set", json!({"path": "cursors.painting", "value": value})).unwrap();
        assert_eq!(hr_steady(app), steady, "{value}");
    }
    app.caps_lock = true;
    assert!(!hr_steady(app), "Caps Lock's crosshair has no circle: the red preview stays");
    app.caps_lock = false;
    // An Alt+right-drag draws without panicking and still resizes.
    right_drag(&mut h, 20.0, Modifiers::ALT);
    assert_ne!(h.state().session.tools.brush.size, 30.0);
}
