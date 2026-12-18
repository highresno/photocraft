//! fork(guides-fields-text): the Grid popout (UPSTREAM.md › Grid overlays). A small arrow beside
//! Properties › Rulers & Grids › Grid opens it; Grid itself (Ctrl+') still shows or hides
//! everything chosen here. Each edit runs an engine command (`view.overlays.*`,
//! `view.overlay.*`), so automation and Search reach the same settings. The overlays belong to
//! the document: `Document::hr_overlays`, drawn by `canvas/hr_overlays.rs`.

use egui::{Id, PopupCloseBehavior, RichText, vec2};
use photocraft_doc::hr_overlays::{GridMode, Overlays, SafeStandard, Social};
use serde_json::{Value, json};

use crate::crop_overlay::CropOverlay;
use crate::theme::Tokens;
use crate::{PhotocraftApp, icons, widgets};

/// Width of the popout's body.
const WIDTH: f32 = 268.0;
/// The aspect-ratio frames offered, as (label, ratio); `None` = no frame.
const FRAMES: &[(&str, Option<[f32; 2]>)] = &[
    ("None", None),
    ("16:9", Some([16.0, 9.0])),
    ("9:16", Some([9.0, 16.0])),
    ("4:5", Some([4.0, 5.0])),
    ("1:1", Some([1.0, 1.0])),
    ("4:3", Some([4.0, 3.0])),
    ("1.85:1", Some([1.85, 1.0])),
    ("2.39:1", Some([2.39, 1.0])),
];

fn open_id() -> Id {
    Id::unique("hr-overlays-popout-open")
}

/// Opens the popout the next time Properties draws it (Search's arm for the frame, social zone
/// and image choices, which need the popout's fields).
pub fn request_open(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(open_id(), true));
}

/// The commands Search opens the popout for, instead of running them without their choices.
pub fn opens_for(id: &str) -> bool {
    matches!(id, "view.overlays.frame" | "view.overlays.social" | "view.overlays.image")
}

/// The arrow beside the Grid button and, when open, the popout under it. Edits go to `run`
/// (command id, params), which the caller dispatches after the panel is drawn.
pub fn arrow(app: &mut PhotocraftApp, ui: &mut egui::Ui, run: &mut Vec<(String, Value)>) {
    let ctx = ui.ctx().clone();
    let mut open = ctx.data(|d| d.get_temp::<bool>(open_id())).unwrap_or(false);
    let r = icons::button_with_icon_size(ui, "chevron-down", 16.0, 10.0, open, tl!("Grid Overlays"));
    if r.clicked() {
        open = !open;
    }
    if open && (crate::menu_keys::popups_closed(&ctx) || ctx.input(|i| i.key_pressed(egui::Key::Escape))) {
        open = false;
    }
    let Some(st) = app.session.active() else {
        ctx.data_mut(|d| d.insert_temp(open_id(), false));
        return;
    };
    let mut o = st.doc.hr_overlays.clone();
    let mut close = false;
    let shown = egui::Popup::from_response(&r).open_bool(&mut open).close_behavior(PopupCloseBehavior::IgnoreClicks).show(|ui| {
        ui.set_width(WIDTH);
        let height = (ui.ctx().content_rect().height() - 60.0).max(120.0);
        egui::ScrollArea::vertical().max_height(height).auto_shrink([false, true]).show(ui, |ui| {
            close = body(app, ui, &mut o, run);
        });
    });
    // A press outside the popout on the panels or the canvas closes it; one on another popup or
    // window (a dropdown's list, the colour picker) does not.
    if let Some(shown) = shown
        && let Some(p) = ctx.input(|i| i.pointer.primary_pressed().then(|| i.pointer.interact_pos()).flatten())
        && !shown.response.rect.contains(p)
        && !r.rect.contains(p)
        && ctx.layer_id_at(p).is_none_or(|l| matches!(l.order, egui::Order::Background | egui::Order::Middle))
    {
        open = false;
    }
    if close {
        open = false;
    }
    ctx.data_mut(|d| d.insert_temp(open_id(), open));
}

fn heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(6.0);
    widgets::section_label(ui, text);
}

/// The popout's rows. Returns true to close it.
fn body(app: &mut PhotocraftApp, ui: &mut egui::Ui, o: &mut Overlays, run: &mut Vec<(String, Value)>) -> bool {
    let t = Tokens::get(ui.ctx());
    let before = o.clone();
    let mut close = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(tl!("Grid Overlays")).strong().color(t.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if icons::button(ui, "x", 20.0, false, tl!("Close")).clicked() {
                close = true;
            }
        });
    });
    if !app.ui.extras.grid {
        ui.label(RichText::new(tl!("Grid is off: turn it on (Ctrl+') to see these.")).size(11.0).color(t.text_dim));
    }

    heading(ui, tl!("Grid"));
    let modes = [(GridMode::Spacing, "Spacing (Preferences)"), (GridMode::Divided, "Divided"), (GridMode::Off, "Off")];
    widgets::dropdown(ui, "hr-ov-grid", tl!("Grid"), &mut o.grid, &modes, WIDTH - 16.0);
    if o.grid == GridMode::Divided {
        ui.horizontal(|ui| {
            let (mut c, mut r) = (f32::from(o.columns), f32::from(o.rows));
            ui.label(tl!("Columns"));
            widgets::value_field(ui, &mut c, 2.0..=24.0, "", 44.0);
            ui.label(tl!("Rows"));
            widgets::value_field(ui, &mut r, 2.0..=24.0, "", 44.0);
            o.columns = c.round().clamp(2.0, 24.0) as u8;
            o.rows = r.round().clamp(2.0, 24.0) as u8;
        });
    }

    heading(ui, tl!("Composition"));
    for kind in CropOverlay::ALL.into_iter().filter(|k| *k != CropOverlay::Grid) {
        ui.horizontal(|ui| {
            let mut on = o.pick(kind.id()).is_some();
            let img = crate::icons::image(kind.icon(), 14.0, t.icon);
            ui.add(img);
            if widgets::checkbox(ui, &mut on, kind.label()).changed() {
                run.push((format!("view.overlay.{}", kind.id()), json!({"on": on})));
            }
            if on && kind.orientations() > 1 {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icons::button(ui, "rotate-cw", 20.0, false, tl!("Turn")).clicked()
                        && let Some(p) = o.composition.iter_mut().find(|p| p.id == kind.id())
                    {
                        p.orient = (p.orient + 1) % kind.orientations();
                    }
                });
            }
        });
    }

    heading(ui, tl!("Frame"));
    let mut pick = FRAMES.iter().position(|(_, r)| *r == o.frame).unwrap_or(usize::MAX);
    let mut opts: Vec<(usize, &str)> = FRAMES.iter().enumerate().map(|(i, (l, _))| (i, *l)).collect();
    opts.push((usize::MAX, "Custom"));
    if widgets::dropdown(ui, "hr-ov-frame", tl!("Frame"), &mut pick, &opts, WIDTH - 16.0) {
        o.frame = match FRAMES.get(pick) {
            Some((_, r)) => *r,
            None => Some(o.frame.unwrap_or([3.0, 2.0])),
        };
    }
    if let Some([w, h]) = &mut o.frame {
        if !FRAMES.iter().any(|(_, r)| *r == Some([*w, *h])) {
            ui.horizontal(|ui| {
                widgets::value_field(ui, w, 0.1..=100.0, "", 56.0);
                ui.label(":");
                widgets::value_field(ui, h, 0.1..=100.0, "", 56.0);
            });
        }
        let mut dim = o.dim * 100.0;
        if widgets::slider_row(ui, tl!("Dim Outside"), &mut dim, 0.0..=95.0, "%", None).changed() {
            o.dim = dim / 100.0;
        }
    }

    heading(ui, tl!("Safe Zones"));
    ui.horizontal(|ui| {
        widgets::checkbox(ui, &mut o.action_safe, "Action Safe");
        widgets::checkbox(ui, &mut o.title_safe, "Title Safe");
    });
    let standards = [(SafeStandard::Classic, "Classic (90% / 80%)"), (SafeStandard::Ebu, "EBU R 95 (93% / 90%)"), (SafeStandard::Custom, "Custom")];
    widgets::dropdown(ui, "hr-ov-safe", tl!("Safe Zones"), &mut o.safe_standard, &standards, WIDTH - 16.0);
    if o.safe_standard == SafeStandard::Custom {
        ui.horizontal(|ui| {
            ui.label(tl!("Action"));
            widgets::value_field(ui, &mut o.safe_custom[0], 10.0..=100.0, "%", 52.0);
            ui.label(tl!("Title"));
            widgets::value_field(ui, &mut o.safe_custom[1], 10.0..=100.0, "%", 52.0);
        });
    }

    heading(ui, tl!("Social Media (9:16)"));
    let mut social = o.social;
    let mut socials: Vec<(Option<Social>, &str)> = vec![(None, "Off")];
    socials.extend(Social::ALL.iter().map(|s| (Some(*s), s.label())));
    if widgets::dropdown(ui, "hr-ov-social", tl!("Social Media"), &mut social, &socials, WIDTH - 16.0) {
        run.push(("view.overlays.social".into(), json!({"platform": social})));
        o.social = social; // the command sets its margins; keep them out of this frame's patch
        o.social_margins = social.map_or([0.0; 4], Social::margins);
    }
    if o.social.is_some() {
        ui.label(RichText::new(tl!("Approximate: the apps change their layout. Shows on a 9:16 frame or artboard.")).size(11.0).color(t.text_dim));
        egui::Grid::new("hr-ov-social-margins").num_columns(4).spacing(vec2(6.0, 4.0)).show(ui, |ui| {
            for (i, side) in ["Top", "Right", "Bottom", "Left"].iter().enumerate() {
                ui.label(tl!(side));
                widgets::value_field(ui, &mut o.social_margins[i], 0.0..=45.0, "%", 52.0);
                if i % 2 == 1 {
                    ui.end_row();
                }
            }
        });
    }

    heading(ui, tl!("Overlay Image"));
    match &o.image {
        Some(img) => {
            ui.horizontal(|ui| {
                widgets::elided_label(ui, &img.name, WIDTH - 96.0);
                if widgets::secondary_button(ui, tl!("Remove"), 0.0).clicked() {
                    run.push(("view.overlays.image".into(), json!({"path": null})));
                }
            });
            let mut op = img.opacity * 100.0;
            if widgets::slider_row(ui, tl!("Image Opacity"), &mut op, 0.0..=100.0, "%", None).changed() {
                run.push(("view.overlays.set".into(), json!({"imageOpacity": op / 100.0})));
            }
        }
        None => {
            if widgets::secondary_button(ui, tl!("Choose Image…"), 0.0).clicked() {
                run.push(("hr.overlays.pickImage".into(), Value::Null));
            }
        }
    }

    heading(ui, tl!("Look"));
    ui.horizontal(|ui| {
        for (rgb, name) in [(&mut o.composition_color, "Composition"), (&mut o.safe_color, "Safe Zones"), (&mut o.frame_color, "Frame")] {
            widgets::color_edit_button_srgb(ui, rgb, tl!(name)).on_hover_text(tl!(name));
        }
        widgets::checkbox(ui, &mut o.dashed, "Dashed");
    });
    let mut op = o.opacity * 100.0;
    if widgets::slider_row(ui, tl!("Line Opacity"), &mut op, 10.0..=100.0, "%", None).changed() {
        o.opacity = op / 100.0;
    }
    ui.add_space(4.0);

    if let Some(patch) = diff(&before, o) {
        run.push(("view.overlays.set".into(), patch));
    }
    close
}

/// The fields the popout changed this frame, as `view.overlays.set` takes them. Guides turned on
/// or off and the social platform go through their own commands; the image never goes here.
fn diff(before: &Overlays, after: &Overlays) -> Option<Value> {
    let (Ok(Value::Object(a)), Ok(Value::Object(b))) = (serde_json::to_value(before), serde_json::to_value(after)) else { return None };
    let mut patch = serde_json::Map::new();
    for (k, v) in &b {
        if k == "image" || k == "social" || (k == "composition" && before.composition.len() != after.composition.len()) {
            continue;
        }
        if a.get(k) != Some(v) {
            patch.insert(k.clone(), v.clone());
        }
    }
    (!patch.is_empty()).then_some(Value::Object(patch))
}

/// Runs the popout's own step that is not an engine command: Choose Image… opens the file
/// picker, then `view.overlays.image` with the chosen file.
pub fn run_local(app: &mut PhotocraftApp, id: &str) -> Option<Result<Value, String>> {
    (id == "hr.overlays.pickImage").then(|| {
        app.pick_file_bytes_filtered(&["png", "jpg", "jpeg", "webp", "tif", "tiff"], |app, name, _bytes| {
            app.run("view.overlays.image", json!({"path": name})).map_err(|e| e.to_string())
        })
    })
}
