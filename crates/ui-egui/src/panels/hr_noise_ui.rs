//! fork(pixel-effects): Fractal Noise's form (UPSTREAM.md › Fractal Noise): which fields show for the
//! switches, its folding groups (Transform, Sub Settings, Evolution, Animate), and its colours,
//! drawn with Gradient Map's own gradient editor (presets, stops, Location, Reverse, Dither).
//!
//! The form ([`crate::filter_dialog::body`]) has no app, so the hosts that draw it (the effect's
//! settings in Properties and the filter dialog) hand the gradient library over first
//! ([`provide`]) and run what the editor asked for after ([`after`]).

use std::sync::Arc;

use photocraft_engine::hr_extrude_cmds::EXTRUDE;
use photocraft_engine::hr_noise_cmds::FRACTAL_NOISE;
use photocraft_engine::presets::Group;
use photocraft_engine::presets::gradients::GradientPreset;
use serde_json::{Map, Value, json};

use crate::PhotocraftApp;
use crate::adjust_editors::{self, EditorCx};

/// The gradient library and swatches the editor's Preset menu shows, for this frame.
#[derive(Clone, Default)]
struct Library {
    swatches: [[f32; 3]; 2],
    gradients: Arc<Vec<Group<GradientPreset>>>,
}

fn library_id() -> egui::Id {
    egui::Id::unique("hr-fractal-noise-library")
}

fn import_id() -> egui::Id {
    egui::Id::unique("hr-fractal-noise-import")
}

/// Whether `command`'s form has the gradient editor: Fractal Noise, and Extrude's sides (UPSTREAM.md › Extrude).
fn has_gradient(command: &str) -> bool {
    matches!(command, FRACTAL_NOISE | EXTRUDE)
}

/// Before the form of `command` draws: hand it the gradient library (only those with a gradient need it).
pub(crate) fn provide(app: &PhotocraftApp, ctx: &egui::Context, command: &str) {
    if !has_gradient(command) {
        return;
    }
    let lib = Library { swatches: adjust_editors::swatches(app), gradients: Arc::new(app.session.presets.gradients.clone()) };
    ctx.data_mut(|d| d.insert_temp(library_id(), lib));
}

/// After the form of `command` drew: Save Gradient, Delete Gradient and Import .GRD.
pub(crate) fn after(app: &mut PhotocraftApp, ctx: &egui::Context, command: &str) {
    if !has_gradient(command) {
        return;
    }
    if ctx.data_mut(|d| d.remove_temp::<bool>(import_id())).unwrap_or(false) {
        crate::preset_files_ui::import_gradients_dialog(app);
    }
    if let Some((cmd, params)) = adjust_editors::take_preset_request(ctx)
        && let Err(err) = app.run(&cmd, params)
    {
        app.ui.status = err;
        app.ui.status_error = true;
    }
}

fn on(f: &Map<String, Value>, key: &str, default: bool) -> bool {
    f.get(key).and_then(Value::as_bool).unwrap_or(default)
}

/// Whether the form leaves out field `key` of `command` for the switches as they are.
fn hidden(key: &str, f: &Map<String, Value>) -> bool {
    match key {
        "scale" => !on(f, "uniformScaling", true),
        "scaleWidth" | "scaleHeight" => on(f, "uniformScaling", true),
        "cycle" => !on(f, "cycleEvolution", false),
        "evolutionSpeed" | "drift" | "driftAngle" => !on(f, "animate", false),
        _ => false,
    }
}

/// The folding groups: (title, its fields, open at first). Each group's first field always shows.
const SECTIONS: [(&str, &[&str], bool); 4] = [
    ("Transform", &["rotation", "uniformScaling", "scale", "scaleWidth", "scaleHeight", "offsetX", "offsetY"], true),
    ("Sub Settings", &["subInfluence", "subScaling", "subRotation", "subOffsetX", "subOffsetY", "centerSubscale"], false),
    ("Evolution", &["evolution", "cycleEvolution", "cycle", "seed"], true),
    ("Animate", &["animate", "evolutionSpeed", "drift", "driftAngle"], true),
];

/// Whether the form skips field `key` of `command`: hidden by a switch, or in a closed group (a
/// group's first field draws its header first).
pub(crate) fn skip(ui: &mut egui::Ui, command: &str, key: &str, f: &Map<String, Value>) -> bool {
    if command != FRACTAL_NOISE {
        return false;
    }
    if hidden(key, f) {
        return true;
    }
    let Some((title, keys, open)) = SECTIONS.iter().find(|(_, keys, _)| keys.contains(&key)) else { return false };
    let id = format!("hr-fractal-noise-{title}");
    let shown =
        if keys.first() == Some(&key) { crate::widgets::section_header(ui, &id, tl!(title), *open) } else { crate::widgets::section_open(ui, &id, *open) };
    !shown
}

/// Whether `key` of `command` is the gradient, drawn by [`gradient_row`].
pub(crate) fn is_gradient(command: &str, key: &str) -> bool {
    has_gradient(command) && key == "gradient"
}

/// The colours: Gradient Map's editor on the effect's `gradient` (black to white until changed).
pub(crate) fn gradient_row(ui: &mut egui::Ui, f: &mut Map<String, Value>) {
    let mut v = f.get("gradient").filter(|v| v.is_object()).cloned().unwrap_or_else(|| json!({"stops": [[0.0, "#000000"], [1.0, "#ffffff"]]}));
    let lib = ui.ctx().data(|d| d.get_temp::<Library>(library_id())).unwrap_or_default();
    let cx = EditorCx {
        mem: ui.make_persistent_id("hr-fractal-noise-gradient"),
        hist: None,
        gray: false,
        swatches: lib.swatches,
        gradients: lib.gradients.as_ref().clone(),
        dialog: false,
        dynamic_color_sliders: false,
        isolated_curve: None,
    };
    let e = adjust_editors::editor(ui, "gradientMap", &mut v, &cx);
    if e.import_gradients {
        ui.ctx().data_mut(|d| d.insert_temp(import_id(), true));
    }
    if e.changed {
        f.insert("gradient".into(), v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switches_show_their_fields() {
        let mut f = Map::new();
        assert!(!hidden("scale", &f) && hidden("scaleWidth", &f));
        assert!(hidden("cycle", &f) && hidden("evolutionSpeed", &f) && hidden("drift", &f));
        f.insert("uniformScaling".into(), json!(false));
        f.insert("cycleEvolution".into(), json!(true));
        f.insert("animate".into(), json!(true));
        assert!(hidden("scale", &f) && !hidden("scaleHeight", &f));
        assert!(!hidden("cycle", &f) && !hidden("driftAngle", &f));
    }

    #[test]
    fn every_grouped_field_is_a_setting_and_no_group_starts_hidden() {
        let spec = photocraft_engine::hr_noise_cmds::specs().into_iter().map(|c| c.params).next().unwrap_or_default();
        for (title, keys, _) in SECTIONS {
            for k in keys {
                assert!(spec.contains(&format!("\"{k}\":")), "{title}: {k}");
            }
            assert!(!keys.first().is_some_and(|k| hidden(k, &Map::new())), "{title}");
        }
    }
}
