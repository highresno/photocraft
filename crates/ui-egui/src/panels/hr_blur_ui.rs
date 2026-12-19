//! fork(pixel-effects): the one Blur effect's Type dropdown and on-image handles (UPSTREAM.md › One Blur
//! effect; docs/fork/pixel-effects.md). The types are `photocraft_engine::cmd::hr_blur::TYPES`.
//!
//! The dropdown sits at the top of every blur's settings (the new-effect dialog, Properties and
//! the settings window). Picking a type leaves a request in the fields ([`REQUEST`]); the code
//! that owns them carries it out: a dialog swaps to the type's fields ([`apply_dialog`]), an
//! existing effect switches type in one History step ([`apply_stage`]), each type keeping its own
//! settings. A Blur selected in Layers shows its handles on the image without its window; they
//! take the pointer only near a handle ([`passive_hot`]), so the tools work everywhere else.

use photocraft_doc::LayerId;
use photocraft_engine::cmd::hr_blur::{self, BlurType, TYPES};
use serde_json::{Map, Value, json};

use crate::PhotocraftApp;
use crate::canvas::ViewXform;

/// Field holding the type picked in the dropdown until the owner of the fields switches to it.
const REQUEST: &str = "__hrBlurTo";

/// The Blur type of `fields` (by their command).
pub(crate) fn current(fields: &Map<String, Value>) -> Option<&'static BlurType> {
    fields.get("__command").and_then(Value::as_str).and_then(hr_blur::type_of)
}

/// Whether `fields` are a Blur's settings.
pub(crate) fn owns(fields: &Map<String, Value>) -> bool {
    current(fields).is_some()
}

/// The name of a Blur stage running `command` in Layers and Properties ("Motion Blur").
pub(crate) fn row_label(command: &str) -> Option<String> {
    hr_blur::type_of(command).map(|t| format!("{} {}", crate::i18n::t(t.label), crate::i18n::t("Blur")))
}

/// Fields the Blur form leaves out: a type's fixed settings (Zoom's method, Zoom's and Smart's
/// quality, always the best).
pub(crate) fn hidden(command: &str, key: &str, fields: &Map<String, Value>) -> bool {
    // fork(pixel-effects): Progressive Blur placed by its free Start and End has no direction or % fields
    // (UPSTREAM.md › Light effects review).
    let placed = command == photocraft_engine::hr_looks_cmds::PROGRESSIVE && fields.get("startX").is_some_and(Value::is_number);
    (placed && matches!(key, "angle" | "start" | "end")) || hr_blur::type_of(command).is_some_and(|t| t.fixed.iter().any(|(k, _)| *k == key))
}

// ---- One form for every type (Magnus, 2026-12-17) ----
//
// Every type's main strength is called "Blur" and comes first, under Type; then its direction,
// its shape, the details, and the points on the image last. Pixel strengths start at 10 px and
// reach 1000 px on a log slider; every angle is a dial from −180° to 180°. Only what the form
// shows changes: the param keys stay, so files, PSD and actions read them as before.

/// One type's form: its main strength, that strength's (min, max, default) when the form
/// differs from the command's own, and the order of the rest (keys not listed follow, in the
/// command's order: the points on the image).
struct Form {
    command: &'static str,
    main: &'static str,
    range: Option<(f32, f32, f32)>,
    order: &'static [&'static str],
}

const PX: Option<(f32, f32, f32)> = Some((0.1, 1000.0, 10.0));
const GALLERY: Option<(f32, f32, f32)> = Some((0.0, 1000.0, 10.0));

const FORMS: &[Form] = &[
    Form { command: hr_blur::GAUSSIAN, main: "radius", range: PX, order: &[] },
    Form { command: "filter.blur.boxBlur", main: "radius", range: Some((1.0, 1000.0, 10.0)), order: &[] },
    Form { command: "filter.blur.surfaceBlur", main: "radius", range: Some((1.0, 1000.0, 10.0)), order: &["threshold"] },
    Form { command: "filter.blur.smartBlur", main: "radius", range: PX, order: &["threshold", "mode"] },
    Form { command: "filter.blur.motionBlur", main: "distance", range: Some((1.0, 1000.0, 10.0)), order: &["angle"] },
    Form { command: "filter.blurGallery.pathBlur", main: "speed", range: Some((1.0, 1000.0, 50.0)), order: &["taper"] },
    Form { command: "filter.blurGallery.spinBlur", main: "blurAngle", range: None, order: &[] },
    Form { command: "filter.blur.radialBlur", main: "amount", range: None, order: &[] },
    Form { command: LENS, main: "radius", range: PX, order: LENS_ORDER },
    Form { command: "filter.blurGallery.fieldBlur", main: "blur", range: GALLERY, order: &[] },
    Form { command: "filter.blurGallery.irisBlur", main: "blur", range: GALLERY, order: &[] },
    Form { command: "filter.blurGallery.tiltShift", main: "blur", range: GALLERY, order: &["angle", "focus", "transition"] },
    Form { command: photocraft_engine::hr_looks_cmds::PROGRESSIVE, main: "radius", range: PX, order: &["angle", "start", "end"] },
];

const LENS: &str = "filter.blur.lensBlur";

/// Lens's settings in its foldable groups (title, keys), after Blur.
const LENS_SECTIONS: &[(&str, &[&str])] = &[
    ("Iris", &["shape", "bladeCurvature", "rotation"]),
    ("Highlights", &["brightness", "threshold"]),
    ("Noise", &["noise", "distribution", "monochromatic", "seed"]),
    ("Depth", &["depthMap", "depthChannel", "focalDistance", "invert"]),
];
const LENS_ORDER: &[&str] = &[
    "shape",
    "bladeCurvature",
    "rotation",
    "brightness",
    "threshold",
    "noise",
    "distribution",
    "monochromatic",
    "seed",
    "depthMap",
    "depthChannel",
    "focalDistance",
    "invert",
];

/// Angles that turn on the one dial, −180°…180° (the rest already do, through the dialog's list).
const DIALS: &[(&str, &str)] = &[("filter.blur.motionBlur", "angle"), (LENS, "rotation")];

fn form(command: &str) -> Option<&'static Form> {
    FORMS.iter().find(|f| f.command == command)
}

/// A Blur type's params in its form's order, with its ranges (`params` is the command's spec).
pub(crate) fn arrange(command: &str, params: Vec<crate::filter_dialog::Param>) -> Vec<crate::filter_dialog::Param> {
    use crate::filter_dialog::Kind;
    let Some(form) = form(command) else { return params };
    let rank = |key: &str| {
        if key == form.main { 0 } else { form.order.iter().position(|k| *k == key).map_or(usize::MAX, |i| i + 1) }
    };
    let mut params: Vec<_> = params
        .into_iter()
        .map(|mut p| {
            if let Kind::Range { min, max, default } = &mut p.kind {
                if p.key == form.main
                    && let Some((lo, hi, d)) = form.range
                {
                    (*min, *max, *default) = (lo, hi, d);
                } else if DIALS.contains(&(command, p.key.as_str())) {
                    (*min, *max) = (-180.0, 180.0);
                    *default = default.clamp(-180.0, 180.0);
                }
            }
            p
        })
        .collect();
    // A stable sort keeps the unlisted keys (the points) in the command's order, last.
    params.sort_by_key(|p| rank(&p.key));
    params
}

/// The name a Blur form shows for `key`: the main strength is "Blur" in every type.
pub(crate) fn label(command: &str, key: &str) -> Option<String> {
    form(command).filter(|f| f.main == key).map(|_| tl!("Blur").to_owned())
}

/// Whether `key` is a Blur type's pixel strength, on a log slider.
pub(crate) fn log(command: &str, key: &str) -> bool {
    form(command).is_some_and(|f| f.main == key && f.range.is_some_and(|(lo, _, _)| lo > 0.0))
}

/// Whether `key` is an angle the Blur form shows on the dial.
pub(crate) fn dial(command: &str, key: &str) -> bool {
    DIALS.contains(&(command, key))
}

/// The unit a Blur form shows for `key` where the dialog's own guess is wrong (Path's speed).
pub(crate) fn unit(command: &str, key: &str) -> Option<&'static str> {
    (command == "filter.blurGallery.pathBlur" && key == "speed").then_some("%")
}

/// Lens's foldable groups, in its flat list of rows: draws a group's header before its first row
/// and says whether `key`'s row shows (its group is open).
pub(crate) fn section(ui: &mut egui::Ui, command: &str, key: &str) -> bool {
    if command != LENS {
        return true;
    }
    let Some((title, keys)) = LENS_SECTIONS.iter().find(|(_, keys)| keys.contains(&key)) else { return true };
    let id = format!("hr-lens-{title}");
    if keys.first() == Some(&key) { crate::widgets::section_header(ui, &id, tl!(title), false) } else { crate::widgets::section_open(ui, &id, false) }
}

/// The Type dropdown, at the top of a Blur's settings.
pub(crate) fn type_row(ui: &mut egui::Ui, fields: &mut Map<String, Value>, col: f32) {
    let Some(cur) = current(fields) else { return };
    let mut key = cur.key.to_string();
    let options: Vec<(String, &str)> = TYPES.iter().map(|b| (b.key.to_string(), b.label)).collect();
    let starts = |k: &String| {
        let i = TYPES.iter().position(|b| b.key == k.as_str()).unwrap_or(0);
        i > 0 && TYPES.get(i - 1).zip(TYPES.get(i)).is_some_and(|(a, b)| a.group != b.group)
    };
    ui.horizontal(|ui| {
        crate::widgets::form_label(ui, tl!("Type"), col);
        crate::widgets::dropdown_grouped(ui, "hr-blur-type", tl!("Type"), &mut key, &options, ui.available_width(), starts);
    });
    ui.add_space(4.0);
    if key != cur.key {
        fields.insert(REQUEST.into(), json!(key));
    }
}

fn take_request(fields: &mut Map<String, Value>) -> Option<&'static BlurType> {
    fields.remove(REQUEST).and_then(|v| v.as_str().and_then(hr_blur::by_key))
}

/// A Blur's new-effect dialog after its Type changed: the fields become that type's (as its own
/// dialog would open, with its remembered settings), still titled Blur.
pub(crate) fn apply_dialog(app: &mut PhotocraftApp, fields: &mut Map<String, Value>) {
    let Some(to) = take_request(fields) else { return };
    let Some(mut new) = crate::filter_dialog::fields_for(app, to.command) else { return };
    for (k, v) in to.fixed {
        new.insert((*k).into(), json!(v));
    }
    if let Some(preview) = fields.get("__preview").cloned() {
        new.insert("__preview".into(), preview);
    }
    *fields = new;
}

/// A new Blur's dialog set to type `key` before it is confirmed, as if picked in its Type dropdown
/// (Search's per-type rows: "Blur  Effects › Blur › Zoom").
pub(crate) fn preset_dialog(app: &mut PhotocraftApp, dialog: u64, key: &str) {
    if hr_blur::by_key(key).is_none() {
        return;
    }
    let Some(mut fields) = app.ui.dialog_mut(dialog).map(|d| std::mem::take(&mut d.fields)) else { return };
    fields.insert(REQUEST.into(), json!(key));
    apply_dialog(app, &mut fields);
    if let Some(d) = app.ui.dialog_mut(dialog) {
        d.fields = fields;
    }
}

/// An existing Blur effect after its Type changed in Properties or its window: switch the stage.
/// The first time a type is picked it starts from its defaults; later it gets back its settings.
pub(crate) fn apply_stage(app: &mut PhotocraftApp, layer: u64, index: usize, fields: &mut Map<String, Value>) {
    let Some(to) = take_request(fields) else { return };
    let defaults = crate::filter_dialog::schema_defaults(app, to.command, Some(LayerId(layer))).unwrap_or_default();
    let r = app.run(hr_blur::SET_TYPE, json!({"layer": layer, "index": index, "type": to.key, "params": defaults}));
    if let Err(e) = r {
        app.ui.status = e;
        app.ui.status_error = true;
    }
}

/// Cancel in the settings window: a Blur switched to another type while it was open gets its type
/// back, with its settings, in one step. True when it did (the window then skips its own restore
/// of the settings).
pub(crate) fn restore_type(app: &mut PhotocraftApp, layer: u64, index: usize, original: &photocraft_doc::SmartFilter) -> Result<bool, String> {
    let now = app
        .session
        .active()
        .and_then(|s| s.doc.layer(LayerId(layer)))
        .and_then(|l| l.filter_stack())
        .and_then(|sm| sm.smart_filters.get(index))
        .map(|f| f.command.clone());
    let Some(was) = hr_blur::type_of(&original.command) else { return Ok(false) };
    if now.as_deref() == Some(original.command.as_str()) {
        return Ok(false);
    }
    app.run(hr_blur::SET_TYPE, json!({"layer": layer, "index": index, "type": was.key, "params": original.params, "exact": true})).map(|_| true)
}

// ---- Handles while a Blur is selected (no window) ----

fn xf_id() -> egui::Id {
    egui::Id::unique("hr-blur-handles-xf")
}

fn grabbed_id() -> egui::Id {
    egui::Id::unique("hr-blur-handles-grabbed")
}

/// Called where the handles are drawn: the view they were drawn in, for [`passive_hot`].
pub(crate) fn note_view(ctx: &egui::Context, xf: &ViewXform) {
    ctx.data_mut(|d| d.insert_temp(xf_id(), *xf));
}

/// Whether a selected Blur's handles (no window open) take the pointer now: it is over one of
/// them, or a drag began on one and the button is still down.
pub(crate) fn passive_hot(ctx: &egui::Context, fields: &Map<String, Value>) -> bool {
    let (pos, pressed, down) = ctx.input(|i| (i.pointer.hover_pos(), i.pointer.primary_pressed(), i.pointer.primary_down()));
    let grabbed = ctx.data(|d| d.get_temp::<bool>(grabbed_id())).unwrap_or(false);
    if grabbed && down {
        return true;
    }
    let Some(xf) = ctx.data(|d| d.get_temp::<ViewXform>(xf_id())) else { return false };
    // fork(pixel-effects): Field, Iris and Spin Blur also take a click anywhere on the picture, which adds
    // a pin there (Magnus 2026-12-19: Field Blur could only keep its one pin without the window).
    let hot = pos.is_some_and(|p| {
        crate::blur_pins::hits(fields, &xf, p) || crate::panels::hr_fx_handles::hits(fields, &xf, p) || crate::blur_pins::adds_pin_at(fields, &xf, p)
            // fork(pixel-effects): pins, the Puppet's mesh, a new plane (UPSTREAM.md › Puppet and Perspective Warp effects)
            || (crate::panels::hr_warp_handles::owns(fields) && crate::panels::hr_warp_handles::hits(fields, &xf, p, ctx))
    });
    ctx.data_mut(|d| d.insert_temp(grabbed_id(), hot && pressed || (grabbed && down)));
    hot && (!down || pressed)
}
