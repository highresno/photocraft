//! fork: Properties › Transform for a layer that remembers its original (UPSTREAM.md › Reset
//! Transform and turned box): its size in % of the original (W, H, linked), its angle, and Reset
//! Transform. A pixel layer with a kept original or a smart object; edits run
//! `layer.hrSetTransform` and `layer.smartObjects.resetTransform`, about the layer's centre.

use photocraft_doc::Layer;
use photocraft_engine::cmd::hr_orient_cmds;
use serde_json::{Value, json};

use crate::props_layout::{LABEL_GAP, LABEL_W, stacked_label};
use crate::theme::ROW_GAP;
use crate::{PhotocraftApp, widgets};

/// Width of the link toggle between W and H (the box row above uses the same).
const LINK_W: f32 = 20.0;

/// The rows, under the box's W/H/X/Y. Commands go onto `run`.
pub(crate) fn rows(app: &PhotocraftApp, ui: &mut egui::Ui, layer: &Layer, run: &mut Vec<(String, Value)>) {
    let Some(st) = app.session.active() else { return };
    let Some(o) = hr_orient_cmds::of(&st.doc, layer) else { return };
    let p = o.parts();
    let [w0, h0] = [o.rect[2] - o.rect[0], o.rect[3] - o.rect[1]];
    crate::panels::hr_vector_panels::hint(ui, &format!("{} {} × {} px", tl!("Original:"), w0.round(), h0.round()));
    let id = layer.id.0;
    let link_key = egui::Id::unique(("hr-xform-link", id));
    let linked = ui.data(|d| d.get_temp::<bool>(link_key)).unwrap_or(true);
    let w = ((ui.available_width() - 2.0 * (LABEL_W + LABEL_GAP) - LINK_W - 2.0 * LABEL_GAP) / 2.0).max(36.0);
    let (sx, sy) = ((p.scale_x * 100.0) as f32, (p.scale_y.abs() * 100.0) as f32);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = LABEL_GAP;
        stacked_label(ui, tl!("W"), &[tl!("W"), tl!("A")], LABEL_W, 2.0);
        if let Some(v) = field(ui, ("w", id), sx, 0.1..=100_000.0, "%", w, tl!("Width of the original")) {
            let ratio = if linked && sx.abs() > 1e-6 { Some(sy * v / sx) } else { None };
            run.push((hr_orient_cmds::SET_ID.into(), json!({"layer": id, "scaleX": v, "scaleY": ratio})));
        }
        if crate::icons::button(ui, if linked { "link" } else { "unlink" }, LINK_W, linked, tl!("Link width and height")).clicked() {
            ui.data_mut(|d| d.insert_temp(link_key, !linked));
        }
        stacked_label(ui, tl!("H"), &[tl!("H")], LABEL_W, 2.0);
        if let Some(v) = field(ui, ("h", id), sy, 0.1..=100_000.0, "%", w, tl!("Height of the original")) {
            let ratio = if linked && sy.abs() > 1e-6 { Some(sx * v / sy) } else { None };
            run.push((hr_orient_cmds::SET_ID.into(), json!({"layer": id, "scaleX": ratio, "scaleY": v})));
        }
    });
    ui.add_space(ROW_GAP);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = LABEL_GAP;
        stacked_label(ui, tl!("A"), &[tl!("W"), tl!("A")], LABEL_W, 2.0);
        if let Some(v) = field(ui, ("a", id), p.angle as f32, -360.0..=360.0, "°", w, tl!("Angle")) {
            run.push((hr_orient_cmds::SET_ID.into(), json!({"layer": id, "angle": v})));
        }
        ui.add_space(LINK_W + LABEL_GAP);
        let reset = ui.add_enabled_ui(o.transformed(), |ui| widgets::secondary_button(ui, tl!("Reset Transform"), w + LABEL_W)).inner;
        if reset.on_hover_text(tl!("Back to the original's size and angle, where it is now")).clicked() {
            run.push(("layer.smartObjects.resetTransform".into(), json!({"layer": id})));
        }
    });
    ui.add_space(ROW_GAP);
}

/// A number field that reports its value once committed (drag released, Enter, focus lost) and
/// changed by more than its rounding.
fn field(ui: &mut egui::Ui, id: (&str, u64), current: f32, range: std::ops::RangeInclusive<f32>, suffix: &str, width: f32, name: &str) -> Option<f32> {
    let key = ui.make_persistent_id(("hr-xform-field", id));
    let mut v = ui.data(|d| d.get_temp::<f32>(key)).unwrap_or(current);
    let resp = widgets::value_field(ui, &mut v, range, suffix, width).accessible_name(name);
    if resp.dragged() || resp.has_focus() {
        ui.data_mut(|d| d.insert_temp(key, v));
        return None;
    }
    ui.data_mut(|d| d.remove::<f32>(key));
    let committed = resp.drag_stopped() || resp.lost_focus() || resp.changed();
    (committed && (v - current).abs() >= 0.01).then_some(v)
}
