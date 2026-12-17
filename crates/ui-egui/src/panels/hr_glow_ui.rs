//! fork(pixel-effects): the Glow form shows only the fields its Style and Glow From use
//! (UPSTREAM.md › Smart Glow; docs/fork/pixel-effects.md).

use serde_json::{Map, Value};

const GLOW: &str = photocraft_engine::hr_looks_cmds::GLOW;

/// A choice as one lower-case word, whether the form holds its id ("fogGlow") or its label.
fn choice(f: &Map<String, Value>, key: &str, default: &str) -> String {
    f.get(key).and_then(Value::as_str).unwrap_or(default).chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase()
}

/// Whether the Glow form leaves `key` out: Rays and Angle belong to Streaks; Threshold and
/// Softness to Bright Areas (Film Halo always glows from the highlights, so it has no Glow From); Light Over Shape to Whole Layer (a photo is opaque, so it changes
/// nothing there) and not to Diffusion, whose mist is always over the picture.
pub(crate) fn hidden(command: &str, key: &str, f: &Map<String, Value>) -> bool {
    if command != GLOW {
        return false;
    }
    let style = choice(f, "style", "bloom");
    let whole = choice(f, "glowFrom", "brightAreas") == "wholelayer";
    match key {
        "rays" | "angle" => style != "streaks",
        // Diffusion softens the whole picture by brightness; Film Halo always glows from the
        // highlights: neither has a Glow From.
        "glowFrom" => matches!(style.as_str(), "filmhalo" | "diffusion"),
        "threshold" | "softness" => style == "diffusion" || (whole && style != "filmhalo"),
        "lightOverShape" => !whole || matches!(style.as_str(), "diffusion" | "filmhalo"),
        _ => false,
    }
}
