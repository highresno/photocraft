//! fork(masks): Properties of the selected mask, one section for every kind (UPSTREAM.md › One mask
//! system). A layer mask, a vector mask, an effect's own mask and the Effects list's mask all
//! show Density, Feather and Expand, one row of mask buttons (from the mask's right-click menu,
//! `hr_mask_kit`) and the overlay settings, which are one setting for every mask.

use photocraft_doc::Layer;
use serde_json::{Value, json};

use crate::hr_mask_kit::{self, MaskRef};
use crate::theme::Tokens;
use crate::{PhotocraftApp, widgets};

/// The mask of `layer` the Layers panel targets, if any. Only one mask is targeted at a time.
pub fn targeted(app: &PhotocraftApp, layer: &Layer) -> Option<MaskRef> {
    if crate::mask_props_ui::targeted(app, layer) {
        return Some(MaskRef::Layer);
    }
    if let Some(stage) = photocraft_engine::fx_layer_cmds::stage_mask_target(layer.id)
        && let Some(index) = layer.effects.stage_masks.iter().position(|(id, _)| *id == stage)
    {
        return Some(MaskRef::Effect { stage, index });
    }
    if crate::mask_props_ui::vector_targeted(app, layer) {
        return Some(MaskRef::Vector);
    }
    if app.ui.filter_mask_target == Some(layer.id.0) && app.filter_mask_targeted() {
        return Some(MaskRef::Effects);
    }
    None
}

/// The values a mask's sliders show: density (0..1), feather, expand. An Effects mask not
/// painted yet reads as a plain white one.
fn values(layer: &Layer, r: MaskRef) -> Option<(f32, f32, f32)> {
    let pixel = |m: &photocraft_doc::LayerMask| (m.density, m.feather, m.expand);
    match r {
        MaskRef::Layer => layer.mask.as_ref().map(pixel),
        MaskRef::Vector => layer.vector_mask.as_ref().map(|m| (m.density, m.feather, m.expand)),
        MaskRef::Effect { stage, .. } => layer.effects.stage_masks.iter().find(|(s, _)| *s == stage).map(|(_, m)| pixel(m)),
        MaskRef::Effects => layer.filter_stack().map(|sm| sm.filter_mask.as_ref().map_or((1.0, 0.0, 0.0), pixel)),
    }
}

/// The Properties section of mask `r` of `layer`.
pub fn show(app: &mut PhotocraftApp, ui: &mut egui::Ui, layer: &Layer, r: MaskRef) {
    let Some((density, feather, expand)) = values(layer, r) else { return };
    let Some(document) = app.session.active().map(|s| s.doc.id.0) else { return };
    ui.push_id((document, layer.id, r.noun(), "hr-mask-properties"), |ui| {
        if !crate::props_layout::section(ui, "hr-mask", r.noun()) {
            return;
        }
        let id = layer.id.0;
        let (command, prefix, extra) = match r {
            MaskRef::Layer => ("layer.layerMask.edit", "pixel-mask", Value::Null),
            MaskRef::Vector => ("layer.vectorMask.edit", "vector-mask", Value::Null),
            MaskRef::Effect { stage, .. } => ("layer.liveEffects.stageMask", "effect-mask", json!({"stage": stage, "action": "options"})),
            MaskRef::Effects => ("layer.layerMask.edit", "effects-mask", json!({"mask": "effects"})),
        };
        crate::mask_props_ui::sliders_with(app, ui, id, document, command, prefix, density, feather, Some(expand), &extra);
        buttons(app, ui, layer, r);
        if r == MaskRef::Layer {
            crate::mask_props_ui::refine_row(app, ui);
        }
        overlay_controls(app, ui);
    });
}

/// One row of icon buttons, the same for every mask; what a kind can't do is greyed.
fn buttons(app: &mut PhotocraftApp, ui: &mut egui::Ui, layer: &Layer, r: MaskRef) {
    let on = hr_mask_kit::state(layer, r).unwrap_or(true);
    let menu_ok = |cmd: &str| crate::menus::is_enabled(app, cmd);
    let (_, apply) = hr_mask_kit::apply(r, &menu_ok);
    let delete = (!r.always_there()).then(|| hr_mask_kit::remove(layer, r)).flatten();
    let row: [(&str, &str, Option<Vec<(String, Value)>>); 6] = [
        ("contrast", tl!("Invert"), Some(hr_mask_kit::invert(layer, r))),
        (if on { "eye-off" } else { "eye" }, if on { tl!("Disable") } else { tl!("Enable") }, hr_mask_kit::toggle(layer, r).map(|a| vec![a])),
        ("check", tl!("Apply"), apply),
        ("eraser", tl!("Clear"), hr_mask_kit::clear(layer, r).map(|a| vec![a])),
        ("trash", tl!("Delete"), delete.map(|a| vec![a])),
        ("square-dashed", tl!("Load as Selection"), hr_mask_kit::load(layer, r, "new").map(|a| vec![a])),
    ];
    let mut clicked = None;
    ui.add_space(crate::theme::ROW_GAP / 2.0);
    ui.horizontal(|ui| {
        for (icon, tip, acts) in row {
            let enabled = acts.as_ref().is_some_and(|a| !a.is_empty());
            if crate::panels::hr_vector_panels::icon_button(ui, icon, tip, false, enabled).clicked() {
                clicked = acts;
            }
        }
    });
    ui.add_space(crate::theme::ROW_GAP / 2.0);
    let Some(acts) = clicked else { return };
    let ctx = ui.ctx().clone();
    for (cmd, params) in acts {
        // The mask is the target already: only the mask's own steps run from here.
        if cmd == "layer.select" || cmd.starts_with("ui.") {
            continue;
        }
        if let Err(error) = crate::menus::invoke(app, &ctx, &cmd, params) {
            app.ui.status = error;
            app.ui.status_error = true;
            break;
        }
    }
}

/// The overlay a selected mask shows where it hides: on or off, colour and opacity. One setting
/// for every mask (`layerMaskOverlay` in the preferences): changed here, every mask follows.
fn overlay_controls(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let o = app.session.prefs().layer_mask_overlay.clone();
    let mut show = o.show;
    let mut percent = (o.alpha() * 100.0).round();
    let mut srgb = o.rgb().map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8);
    let mut values = serde_json::Map::new();
    if widgets::toggle(ui, &mut show, tl!("Show Overlay")).changed() {
        values.insert("layerMaskOverlay.show".into(), json!(show));
    }
    let label = tl!("Overlay Opacity");
    let response = widgets::slider_row_with(ui, label, &mut percent, 0.0..=100.0, "%", None, widgets::RowGestures::default());
    response.widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), f64::from(percent), label));
    if response.changed() {
        values.insert("layerMaskOverlay.opacity".into(), json!(percent.clamp(0.0, 100.0).round()));
    }
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(tl!("Overlay Color")).color(Tokens::get(ui.ctx()).text_dim));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let title = crate::color_picker_ui::title_for(tl!("Overlay Color"));
            if widgets::color_edit_button_srgb(ui, &mut srgb, &title).changed() {
                values.insert("layerMaskOverlay.color".into(), json!(format!("#{:02x}{:02x}{:02x}", srgb[0], srgb[1], srgb[2])));
            }
        });
    });
    if values.is_empty() {
        return;
    }
    if let Err(error) = app.run("prefs.set", json!({ "values": values })) {
        app.ui.status = error;
        app.ui.status_error = true;
    }
}
