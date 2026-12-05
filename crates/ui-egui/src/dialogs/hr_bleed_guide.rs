//! fork: View › Guides › New Bleed Guide… (UPSTREAM.md › New Bleed Guide). Bleed in mm (math
//! allowed, a bare number is mm) and the guide colour as a row of boxes. OK runs
//! `view.newBleedGuide`: four guides that far in from each canvas edge, marking the trim.
//!
//! An ordinary command dialog: `ui.dialog.set` changes `bleed` and `color` (a guide colour name,
//! or `"custom"` with `customColor`), `ui.dialog.confirm` adds the guides.

use serde_json::{Map, Value, json};

use crate::PhotocraftApp;
use crate::new_guide_ui::{SwatchPick, color_swatch_row};

pub const COMMAND: &str = "view.newBleedGuide";
const MARK: &str = "__hrBleedGuide";
const CUSTOM: &str = "custom";
/// Bleed and trim guides stand out from ordinary (cyan) guides.
const DEFAULT_COLOR: &str = "magenta";

pub fn owns(fields: &Map<String, Value>) -> bool {
    fields.contains_key(MARK)
}

/// The bleed, colour and custom colour this session last confirmed, so the next opens the same.
static LAST: std::sync::Mutex<Option<(String, String, String)>> = std::sync::Mutex::new(None);

pub fn open(app: &mut PhotocraftApp) -> u64 {
    let last = LAST.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
    let (bleed, color, custom) = last.unwrap_or_else(|| ("3 mm".into(), DEFAULT_COLOR.into(), "#ff00ff".into()));
    let fields = json!({
        MARK: true,
        "__command": COMMAND,
        "__label": "New Bleed Guide",
        "bleed": bleed,
        "color": color,
        "customColor": custom,
    });
    app.ui.open_dialog(crate::state::DialogKind::Command, fields.as_object().cloned().unwrap_or_default())
}

pub fn body(ui: &mut egui::Ui, f: &mut Map<String, Value>) {
    let s = |f: &Map<String, Value>, k: &str, d: &str| f.get(k).and_then(Value::as_str).unwrap_or(d).to_string();
    let mut bleed = s(f, "bleed", "3 mm");
    let mut color = s(f, "color", DEFAULT_COLOR);
    let custom = s(f, "customColor", "#ff00ff");
    if let Some(error) = f.get("__error").and_then(Value::as_str) {
        ui.colored_label(ui.visuals().error_fg_color, error);
        ui.add_space(4.0);
    }
    egui::Grid::new("hr-bleed-guide").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
        let label = ui.label(tl!("Bleed"));
        let r = ui.add(egui::TextEdit::singleline(&mut bleed).desired_width(120.0)).labelled_by(label.id);
        crate::field_tab::register(ui.ctx(), r.id);
        if !f.contains_key("__focused") {
            f.insert("__focused".into(), json!(true));
            crate::field_tab::focus(ui.ctx(), r.id);
        }
        if r.gained_focus() {
            crate::field_tab::select_all(ui.ctx(), r.id, &bleed);
        }
        ui.end_row();
        ui.label(tl!("Color"));
        let rgb = photocraft_engine::prefs::parse_hex(&custom).unwrap_or([0xff, 0x00, 0xff]);
        match color_swatch_row(ui, (color != CUSTOM).then_some(color.as_str()), rgb) {
            Some(SwatchPick::Preset(name)) => color = name.to_string(),
            Some(SwatchPick::Custom) => {
                color = CUSTOM.to_string();
                crate::color_picker_ui::request_field(f, "customColor", &crate::color_picker_ui::title_for(tl!("Guides")));
            }
            None => {}
        }
        ui.end_row();
    });
    ui.label(egui::RichText::new(tl!("Four guides this far in from each canvas edge mark where the print is trimmed.")).small().weak());
    f.insert("bleed".into(), json!(bleed));
    f.insert("color".into(), json!(color));
}

/// OK: add the four guides and remember the values for the next time.
pub fn confirm(app: &mut PhotocraftApp, f: &Map<String, Value>) -> Result<Value, String> {
    let s = |k: &str, d: &str| f.get(k).and_then(Value::as_str).map(str::trim).filter(|v| !v.is_empty()).unwrap_or(d).to_string();
    let bleed = s("bleed", "3 mm");
    let color = s("color", DEFAULT_COLOR);
    let custom = s("customColor", "#ff00ff");
    let sent = if color == CUSTOM { custom.clone() } else { color.clone() };
    let r = app.run(COMMAND, json!({"bleed": bleed, "color": sent}))?;
    *LAST.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some((bleed, color, custom));
    Ok(r)
}
