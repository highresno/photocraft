//! fork(pixel-effects): the line Rim Light, Volumetric Light and Depth Fog show in their settings while an AI model they use
//! isn't downloaded (or AI is off), so a guessed look is never mistaken for the real one (feature review
//! 2026-12-12 Q11). Shown in the effect dialog and in Properties (both draw `filter_dialog::body`).

use serde_json::{Map, Value};

const RIM: &str = "filter.render.hrRimLight";
const VOLUMETRIC: &str = "filter.render.hrVolumetricLight";

/// The note for `command` with its current `fields`, or `None` when nothing is guessed.
pub(crate) fn note(command: &str, fields: &Map<String, Value>) -> Option<String> {
    let subject = photocraft_ml::subject_ready();
    match command {
        RIM if !subject => Some(tl!("Guessing: the AI subject model isn't ready, so the rim follows the layer's transparent edges (a cut-out). On a photo without transparency there is no rim until the model is downloaded.").to_string()),
        VOLUMETRIC => {
            let keep_clear = fields.get("keepSubjectClear").and_then(Value::as_bool).unwrap_or(true);
            match (photocraft_ml::depth_ready(), subject || !keep_clear) {
                (true, true) => None,
                (false, true) => Some(tl!("Guessing depth: the AI depth model isn't ready, so the haze assumes the top of the picture is farthest away.").to_string()),
                (true, false) => Some(tl!("Guessing the subject: the AI subject model isn't ready, so Keep Subject Clear only works on a cut-out layer.").to_string()),
                (false, false) => Some(tl!("Guessing: the AI depth and subject models aren't ready, so the haze assumes the top of the picture is farthest away and Keep Subject Clear only works on a cut-out layer.").to_string()),
            }
        }
        // fork(pixel-effects): UPSTREAM.md › Camera and retro effects
        photocraft_engine::hr_looks_cmds::FOG
            if !photocraft_ml::depth_ready() && fields.get("depthFrom").and_then(Value::as_str) != Some("gradient") =>
        {
            Some(tl!("The AI depth model isn't ready, so the fog follows the gradient: drag its near and far ends on the picture.").to_string())
        }
        _ => None,
    }
}
