//! fork(live-effects): the Auto menu of the Levels and Curves editors (UPSTREAM.md › Adjustments
//! are live effects): Auto Tone, Auto Contrast and Auto Color, which used to be Image menu
//! commands, set the effect's red, green and blue records from the histogram it receives
//! (`photocraft_engine::cmd::hr_auto_tone`, one implementation).

use photocraft_doc::adjust::ToneSpace;
use serde_json::{Value, json};

use super::{EditorCx, space_of};
use photocraft_engine::cmd::hr_auto_tone;

/// Whether the Auto menu can run on `v`: an RGB record with the image's histograms.
pub(super) fn available(v: &Value, cx: &EditorCx) -> bool {
    space_of(v) == ToneSpace::Rgb && !cx.gray && cx.hist.as_ref().is_some_and(|h| h.ch.len() >= 4)
}

/// The Auto menu button; true when one of its kinds was applied to `v` (`curves`: a Curves
/// record, else Levels).
pub(super) fn menu(ui: &mut egui::Ui, v: &mut Value, cx: &EditorCx, curves: bool) -> bool {
    let Some(h) = cx.hist.as_ref().filter(|_| available(v, cx)) else { return false };
    let hist = hr_auto_tone::widen([&h[1], &h[2], &h[3]]);
    let mut picked = None;
    ui.menu_button(tl!("Auto"), |ui| {
        for (kind, label) in hr_auto_tone::KINDS {
            if ui.button(tl!(label)).clicked() {
                picked = Some(kind);
                ui.close();
            }
        }
    });
    let Some(kind) = picked else { return false };
    let (set, master) = if curves {
        (hr_auto_tone::curves_params(kind, &hist), json!({"points": [[0, 0], [255, 255]]}))
    } else {
        (hr_auto_tone::levels_params(kind, &hist), json!({"inBlack": 0, "inWhite": 255, "gamma": 1.0, "outBlack": 0, "outWhite": 255}))
    };
    if let (Some(o), Value::Object(set), Value::Object(master)) = (v.as_object_mut(), set, master) {
        o.extend(master);
        o.extend(set);
    }
    true
}
