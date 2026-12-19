//! fork(pixel-effects): the presets of the camera and retro effects (UPSTREAM.md › Camera and retro effects).
//! Each effect's `preset` choice names a row here; picking one in the app fills the fields it
//! lists (`hr_fx_presets` in the UI), and changing a field by hand makes the preset Custom. Fields a
//! preset leaves out keep their value. "Default" puts back the command's own defaults.

use serde_json::{Map, Value, json};

use crate::hr_looks_cmds::{CHROMA, FOG, GLITCH, GRAIN, TEXT_ART, VHS, VIGNETTE};

/// The name a preset shows once a field was changed by hand.
pub const CUSTOM: &str = "Custom";

type Row = (&'static str, &'static str, fn() -> Value);

/// `(command, preset, fields)`.
const PRESETS: &[Row] = &[
    (CHROMA, "Default", || json!({"type": "lens", "fringe": "redCyan", "distance": 8, "falloff": 50})),
    (CHROMA, "Subtle Lens", || json!({"type": "lens", "fringe": "redCyan", "distance": 3, "falloff": 70})),
    (CHROMA, "Strong Lens", || json!({"type": "lens", "fringe": "spectrum", "distance": 24, "falloff": 40})),
    (CHROMA, "RGB Split", || json!({"type": "straight", "fringe": "redCyan", "distance": 12, "angle": 0})),
    (CHROMA, "Prism", || json!({"type": "lens", "fringe": "spectrum", "distance": 40, "falloff": 10})),
    (VIGNETTE, "Default", || json!({"style": "natural", "amount": -50, "midpoint": 50, "roundness": 0, "feather": 50, "highlights": 0})),
    (VIGNETTE, "Soft", || json!({"style": "natural", "amount": -30, "midpoint": 60, "roundness": 20, "feather": 90, "highlights": 30})),
    (VIGNETTE, "Dark Corners", || json!({"style": "natural", "amount": -80, "midpoint": 75, "roundness": -30, "feather": 40, "highlights": 0})),
    (VIGNETTE, "Spotlight", || json!({"style": "color", "amount": -90, "midpoint": 25, "roundness": 100, "feather": 60, "color": "#000000"})),
    (VIGNETTE, "White Fade", || json!({"style": "color", "amount": 80, "midpoint": 55, "roundness": 40, "feather": 80, "color": "#ffffff"})),
    (GRAIN, "Default", || json!({"amount": 25, "grainSize": 25, "roughness": 50, "colorGrain": 0, "shadows": 60, "highlights": 30})),
    (GRAIN, "35mm", || json!({"amount": 22, "grainSize": 18, "roughness": 45, "colorGrain": 15, "shadows": 60, "highlights": 30})),
    (GRAIN, "16mm", || json!({"amount": 40, "grainSize": 40, "roughness": 55, "colorGrain": 25, "shadows": 70, "highlights": 40})),
    (GRAIN, "Super 8", || json!({"amount": 60, "grainSize": 65, "roughness": 70, "colorGrain": 40, "shadows": 80, "highlights": 50})),
    (GRAIN, "Fine Color", || json!({"amount": 15, "grainSize": 5, "roughness": 30, "colorGrain": 100, "shadows": 50, "highlights": 30})),
    (GLITCH, "Default", || json!({"slices": 40, "sliceHeight": 24, "shift": 40, "rgbSplit": 6, "blocks": 20, "blockSize": 32, "jitter": 0})),
    (GLITCH, "Subtle", || json!({"slices": 12, "sliceHeight": 10, "shift": 15, "rgbSplit": 3, "blocks": 0, "blockSize": 32, "jitter": 5})),
    (GLITCH, "Heavy", || json!({"slices": 80, "sliceHeight": 40, "shift": 160, "rgbSplit": 18, "blocks": 45, "blockSize": 48, "jitter": 20})),
    (GLITCH, "Data Mosh", || json!({"slices": 20, "sliceHeight": 60, "shift": 60, "rgbSplit": 4, "blocks": 90, "blockSize": 24, "jitter": 0})),
    (GLITCH, "Scan Error", || json!({"slices": 60, "sliceHeight": 3, "shift": 30, "rgbSplit": 8, "blocks": 0, "blockSize": 32, "jitter": 40})),
    (VHS, "Default", || json!({"mode": "play", "tapeQuality": "SP", "bleed": 40, "colorDelay": 30, "softness": 40, "sharpen": 40, "colorNoise": 20, "fade": 30, "noise": 25, "dropouts": 15, "wobble": 20, "jitter": 10, "interlace": false, "tracking": 40, "bands": 1, "bandHeight": 30, "headSwitching": 50, "switchHeight": 30})),
    (VHS, "Clean", || json!({"mode": "play", "tapeQuality": "SP", "bleed": 25, "colorDelay": 15, "softness": 25, "sharpen": 30, "colorNoise": 8, "fade": 15, "noise": 8, "dropouts": 3, "wobble": 8, "jitter": 3, "interlace": false, "tracking": 0, "bands": 0, "headSwitching": 35, "switchHeight": 20})),
    (VHS, "Home Video", || json!({"mode": "play", "tapeQuality": "LP", "bleed": 45, "colorDelay": 35, "softness": 45, "sharpen": 50, "colorNoise": 25, "fade": 35, "noise": 25, "dropouts": 12, "wobble": 20, "jitter": 12, "interlace": true, "tracking": 25, "bands": 1, "bandHeight": 20, "headSwitching": 60, "switchHeight": 30})),
    (VHS, "Worn", || json!({"mode": "play", "tapeQuality": "EP", "bleed": 60, "colorDelay": 50, "softness": 55, "sharpen": 55, "colorNoise": 45, "fade": 55, "noise": 45, "dropouts": 35, "wobble": 35, "jitter": 20, "interlace": true, "tracking": 55, "bands": 2, "bandHeight": 35, "headSwitching": 70, "switchHeight": 40})),
    (VHS, "Fast Forward", || json!({"mode": "fastForward", "tapeQuality": "SP", "bleed": 50, "colorDelay": 40, "softness": 45, "sharpen": 40, "colorNoise": 30, "fade": 40, "noise": 40, "dropouts": 20, "wobble": 30, "jitter": 25, "interlace": false, "tracking": 80, "bands": 2, "bandHeight": 20, "headSwitching": 80, "switchHeight": 45})),
    (VHS, "Paused", || json!({"mode": "pause", "tapeQuality": "SP", "bleed": 45, "colorDelay": 35, "softness": 45, "sharpen": 45, "colorNoise": 30, "fade": 35, "noise": 35, "dropouts": 10, "wobble": 15, "jitter": 40, "interlace": false, "tracking": 0, "bands": 0, "headSwitching": 60, "switchHeight": 35})),
    (VHS, "Broken", || json!({"mode": "play", "tapeQuality": "EP", "bleed": 85, "colorDelay": 70, "softness": 70, "sharpen": 70, "colorNoise": 80, "fade": 70, "noise": 80, "dropouts": 70, "wobble": 80, "jitter": 60, "interlace": true, "tracking": 100, "bands": 4, "bandHeight": 50, "headSwitching": 100, "switchHeight": 60})),
    (TEXT_ART, "Default", || json!({"type": "ascii", "cellSize": 12, "colors": "original", "background": "#000000", "trails": 60})),
    (TEXT_ART, "Code Rain", || json!({"type": "codeRain", "cellSize": 14, "colors": "green", "background": "#000000", "trails": 70, "contrast": 20})),
    (TEXT_ART, "Terminal", || json!({"type": "ascii", "cellSize": 10, "colors": "oneColor", "color": "#ffb000", "background": "#140c00"})),
    (TEXT_ART, "Blocks", || json!({"type": "blocks", "cellSize": 10, "colors": "original", "background": "#000000"})),
    (FOG, "Default", || json!({"density": 60, "start": 20, "end": 100, "autoColor": true})),
    (FOG, "Morning Mist", || json!({"density": 45, "start": 0, "end": 80, "autoColor": false, "color": "#e6ecf2"})),
    (FOG, "Haze", || json!({"density": 35, "start": 40, "end": 100, "autoColor": true})),
    (FOG, "Thick Fog", || json!({"density": 90, "start": 10, "end": 70, "autoColor": false, "color": "#c8ccd0"})),
];

/// Whether `command` has presets here.
pub fn has_presets(command: &str) -> bool {
    PRESETS.iter().any(|(c, _, _)| *c == command)
}

/// The fields preset `name` of `command` sets.
pub fn values(command: &str, name: &str) -> Option<Map<String, Value>> {
    PRESETS.iter().find(|(c, n, _)| *c == command && *n == name).and_then(|(_, _, v)| v().as_object().cloned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every preset a command's `preset` choice lists has its fields here, and every field is one
    /// the command has.
    #[test]
    fn every_listed_preset_has_fields_the_command_knows() {
        for id in [CHROMA, VIGNETTE, GRAIN, GLITCH, VHS, TEXT_ART, FOG] {
            let spec = crate::commands::find(id).map(|c| c.params).unwrap_or_default();
            let list = spec.split("\"preset\":\"").nth(1).and_then(|r| r.split('"').next()).unwrap_or_default();
            assert!(!list.is_empty(), "{id} lists presets");
            for name in list.split('|') {
                let v = values(id, name).unwrap_or_else(|| panic!("{id}: {name}"));
                for k in v.keys() {
                    assert!(spec.contains(&format!("\"{k}\":")), "{id} › {name}: {k}");
                }
            }
        }
    }
}
