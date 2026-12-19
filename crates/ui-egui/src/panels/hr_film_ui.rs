//! fork(pixel-effects): the forms of the camera and retro effects (UPSTREAM.md › Camera and retro effects):
//! which fields each Type or Style uses and which on-image handles show. (Seed's Random button is
//! the form's own, for every seed.)

use photocraft_engine::hr_looks_cmds::{ANIMATED, CHROMA, FOG, TEXT_ART, VIGNETTE};
use serde_json::{Map, Value};

fn choice<'a>(f: &'a Map<String, Value>, key: &str, default: &'a str) -> &'a str {
    f.get(key).and_then(Value::as_str).unwrap_or(default)
}

fn on(f: &Map<String, Value>, key: &str) -> bool {
    f.get(key).and_then(Value::as_bool).unwrap_or(true)
}

/// Whether the form leaves out field `key` of `command` for the chosen options.
pub(crate) fn hidden(command: &str, key: &str, f: &Map<String, Value>) -> bool {
    if ANIMATED.contains(&command) && key == "animationSpeed" && !on(f, "animate") {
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
        _ => false,
    }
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
