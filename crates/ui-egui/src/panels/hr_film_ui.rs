//! fork(pixel-effects): the forms of the camera and retro effects (UPSTREAM.md › Camera and retro effects):
//! which fields each Type or Style uses and which on-image handles show. (Seed's Random button is
//! the form's own, for every seed.)

use photocraft_engine::hr_looks_cmds::{ANIMATED, CHROMA, FOG, TEXT_ART, VHS, VIGNETTE};
use serde_json::{Map, Value};

fn choice<'a>(f: &'a Map<String, Value>, key: &str, default: &'a str) -> &'a str {
    f.get(key).and_then(Value::as_str).unwrap_or(default)
}

fn on(f: &Map<String, Value>, key: &str) -> bool {
    f.get(key).and_then(Value::as_bool).unwrap_or(true)
}

/// Whether the form leaves out field `key` of `command` for the chosen options.
pub(crate) fn hidden(command: &str, key: &str, f: &Map<String, Value>) -> bool {
    // Animate starts off: no value = off, as its checkbox shows it.
    if ANIMATED.contains(&command) && key == "animationSpeed" && !f.get("animate").and_then(Value::as_bool).unwrap_or(false) {
        return true;
    }
    match command {
        CHROMA => {
            let straight = choice(f, "type", "lens") == "straight";
            match key {
                "angle" => !straight,
                "falloff" | "centerX" | "centerY" => straight,
                _ => false,
            }
        }
        VIGNETTE => {
            let colour = choice(f, "style", "natural") == "color";
            match key {
                "color" => !colour,
                "highlights" => colour,
                _ => false,
            }
        }
        TEXT_ART => {
            let kind = choice(f, "type", "ascii");
            match key {
                "characters" => kind != "custom" && kind != "ascii",
                "trails" => kind != "codeRain",
                "color" => choice(f, "colors", "original") != "oneColor",
                _ => false,
            }
        }
        FOG => match key {
            "startX" | "startY" | "endX" | "endY" => !fog_gradient(f),
            "color" => on(f, "autoColor"),
            _ => false,
        },
        VHS => match key {
            "showCounter" | "showDate" | "textSize" => !on(f, "onScreenText"),
            "date" | "clock" => !on(f, "onScreenText") || !on(f, "showDate"),
            "bands" | "bandHeight" | "bandPosition" => num(f, "tracking", 40.0) <= 0.0,
            _ => false,
        },
        _ => false,
    }
}

fn num(f: &Map<String, Value>, key: &str, default: f64) -> f64 {
    f.get(key).and_then(Value::as_f64).unwrap_or(default)
}

/// VHS's settings in folding groups: (title, its fields, open at first).
const VHS_SECTIONS: [(&str, &[&str], bool); 5] = [
    ("Signal", &["bleed", "colorDelay", "softness", "sharpen", "colorNoise", "fade"], true),
    ("Tape", &["noise", "dropouts", "wobble", "jitter", "interlace"], true),
    ("Tracking", &["tracking", "bands", "bandHeight", "bandPosition"], true),
    ("Head Switching", &["headSwitching", "switchHeight"], true),
    ("On-Screen Text", &["onScreenText", "showCounter", "showDate", "date", "clock", "textSize"], false),
];

/// Whether field `key` of `command` shows: a group's first field draws its header first, and the
/// fields of a closed group don't show.
pub(crate) fn section(ui: &mut egui::Ui, command: &str, key: &str) -> bool {
    if command != VHS {
        return true;
    }
    let Some((title, keys, open)) = VHS_SECTIONS.iter().find(|(_, keys, _)| keys.contains(&key)) else { return true };
    let id = format!("hr-vhs-{title}");
    if keys.first() == Some(&key) { crate::widgets::section_header(ui, &id, tl!(title), *open) } else { crate::widgets::section_open(ui, &id, *open) }
}

/// The VHS tracking band's place (0–1 down the picture) when it has a handle: some tracking and
/// at least one band.
pub(crate) fn vhs_band(f: &Map<String, Value>) -> Option<f64> {
    if f.get("__command").and_then(Value::as_str) != Some(VHS) || num(f, "tracking", 40.0) <= 0.0 || num(f, "bands", 1.0) < 0.5 {
        return None;
    }
    Some(num(f, "bandPosition", 0.8).clamp(0.0, 1.0))
}

/// Whether `fields` show no on-image handle in their current mode (Chromatic Aberration's
/// Straight type has no centre; Depth Fog's gradient ends only show for its gradient).
pub(crate) fn no_handles(fields: &Map<String, Value>) -> bool {
    match fields.get("__command").and_then(Value::as_str) {
        Some(CHROMA) => choice(fields, "type", "lens") == "straight",
        Some(FOG) => !fog_gradient(fields),
        _ => false,
    }
}

/// Whether Depth Fog uses its gradient: chosen, or the depth model isn't downloaded.
fn fog_gradient(f: &Map<String, Value>) -> bool {
    choice(f, "depthFrom", "depthModel") == "gradient" || !photocraft_ml::depth_ready()
}
