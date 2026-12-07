//! Non-destructive layer-mask controls (pixel and vector), shared by docked and floating Properties.

use photocraft_doc::{Layer, LayerContent};
use serde_json::json;

use crate::props_layout::COL_GAP;
use crate::theme::{self, Tokens};
use crate::{PhotocraftApp, widgets};

/// Image › Adjustments › Invert, which inverts a targeted layer mask in place (#780).
const INVERT: &str = "image.adjustments.invert";

/// The Layers panel targets the active layer's pixel mask (not its vector mask) and Properties
/// shows it: a just-created adjustment or fill layer shows its own settings instead (#3369).
pub fn targeted(app: &PhotocraftApp, layer: &Layer) -> bool {
    app.ui.mask_target && !app.ui.vector_mask_target && layer.mask.is_some() && app.ui.properties_layer != Some(layer.id.0)
}

/// The Layers panel targets the active layer's vector mask.
pub fn vector_targeted(app: &PhotocraftApp, layer: &Layer) -> bool {
    app.ui.vector_mask_target && layer.vector_mask.is_some()
}

/// The pixel-mask section: Density, Feather and the Refine row. Pixels stay intact; the two
/// properties ride on the mask and are applied by the compositor.
pub fn properties(app: &mut PhotocraftApp, ui: &mut egui::Ui, layer: &Layer) {
    let Some(mask) = &layer.mask else { return };
    let Some(document) = app.session.active().map(|s| s.doc.id.0) else { return };
    ui.push_id((document, layer.id, "pixel-mask-properties"), |ui| {
        if !crate::props_layout::section(ui, "pixel-mask", "Layer Mask") {
            return;
        }
        let (density, feather) = (mask.density, mask.feather);
        sliders(app, ui, layer.id.0, document, "layer.layerMask.edit", "pixel-mask", density, feather, Some(mask.expand));
        refine_row(app, ui);
    });
}

/// fork: an effect's own mask: Density and Feather, applied when the effect is mixed
/// (UPSTREAM.md › Live Effects).
pub fn effect_mask_properties(app: &mut PhotocraftApp, ui: &mut egui::Ui, layer: &Layer, stage: u64) {
    let Some((_, mask)) = layer.effects.stage_masks.iter().find(|(id, _)| *id == stage) else { return };
    let Some(document) = app.session.active().map(|s| s.doc.id.0) else { return };
    ui.push_id((document, layer.id, stage, "effect-mask-properties"), |ui| {
        if !crate::props_layout::section(ui, "effect-mask", "Effect Mask") {
            return;
        }
        let (density, feather) = (mask.density, mask.feather);
        let extra = json!({"stage": stage, "action": "options"});
        sliders_with(app, ui, layer.id.0, document, "layer.liveEffects.stageMask", "effect-mask", density, feather, Some(mask.expand), &extra);
    });
}

/// The vector-mask section: Density and Feather, likewise non-destructive.
pub fn vector_properties(app: &mut PhotocraftApp, ui: &mut egui::Ui, layer: &Layer) {
    let Some(vm) = &layer.vector_mask else { return };
    let Some(document) = app.session.active().map(|s| s.doc.id.0) else { return };
    ui.push_id((document, layer.id, "vector-mask-properties"), |ui| {
        if !crate::props_layout::section(ui, "vector-mask", "Vector Mask") {
            return;
        }
        let (density, feather) = (vm.density, vm.feather);
        sliders(app, ui, layer.id.0, document, "layer.vectorMask.edit", "vector-mask", density, feather, Some(vm.expand));
        overlay_controls(app, ui); // fork: UPSTREAM.md › Vector mask overlay controls
    });
}

/// fork: the tint over the part a vector mask hides while a path tool edits it: its strength
/// and colour, kept in the preferences and used for every vector mask (UPSTREAM.md › Vector
/// mask overlay controls). A change also turns a Red or Off overlay back to the custom one.
fn overlay_controls(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let general = &app.session.prefs().general;
    let (rgb, strength) = crate::hr_vector_mask_view::overlay_color(general);
    let mut percent = (strength * 100.0).round();
    let mut srgb = rgb.map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8);
    let mut values = serde_json::Map::new();
    let label = tl!("Overlay Strength");
    let response = widgets::slider_row_with(ui, label, &mut percent, 0.0..=100.0, "%", None, widgets::RowGestures::default());
    response.widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), f64::from(percent), label));
    if response.changed() {
        values.insert("general.vectorMaskOverlayOpacity".into(), json!(percent.clamp(0.0, 100.0).round()));
    }
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(tl!("Overlay Color")).color(Tokens::get(ui.ctx()).text_dim));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let title = crate::color_picker_ui::title_for(tl!("Overlay Color"));
            if widgets::color_edit_button_srgb(ui, &mut srgb, &title).changed() {
                values.insert("general.vectorMaskOverlayColor".into(), json!(format!("#{:02x}{:02x}{:02x}", srgb[0], srgb[1], srgb[2])));
            }
        });
    });
    if values.is_empty() {
        return;
    }
    values.insert("general.vectorMaskEditOverlay".into(), json!("white"));
    if let Err(error) = app.run("prefs.set", json!({ "values": values })) {
        app.ui.status = error;
        app.ui.status_error = true;
    }
}

/// A shape layer's path is its vector mask (Photoshop's Properties › Masks): its Density and
/// Feather soften the fill through `layer.vectorMask.edit`, the shape staying editable.
pub fn shape_properties(app: &mut PhotocraftApp, ui: &mut egui::Ui, layer: &Layer) {
    let LayerContent::Shape(sh) = &layer.content else { return };
    if layer.vector_mask.is_some() {
        return;
    }
    let Some(document) = app.session.active().map(|s| s.doc.id.0) else { return };
    ui.push_id((document, layer.id, "shape-mask-properties"), |ui| {
        if !crate::props_layout::section(ui, "shape-mask", "Vector Mask") {
            return;
        }
        let (density, feather) = (sh.density, sh.feather);
        sliders(app, ui, layer.id.0, document, "layer.vectorMask.edit", "shape-mask", density, feather, None);
    });
}

/// Density (%) and Feather (px) sliders writing one undoable edit per drag: the value lives on the
/// mask, not in its pixels. `command` is the mask's edit command and `prefix` keys its coalescing.
#[allow(clippy::too_many_arguments)]
fn sliders(
    app: &mut PhotocraftApp,
    ui: &mut egui::Ui,
    layer: u64,
    document: u64,
    command: &str,
    prefix: &str,
    density: f32,
    feather: f32,
    expand: Option<f32>,
) {
    sliders_with(app, ui, layer, document, command, prefix, density, feather, expand, &serde_json::Value::Null);
}

/// [`sliders`] with `extra` params merged into each command (fork: effect masks).
#[allow(clippy::too_many_arguments)]
fn sliders_with(
    app: &mut PhotocraftApp,
    ui: &mut egui::Ui,
    layer: u64,
    document: u64,
    command: &str,
    prefix: &str,
    density: f32,
    feather: f32,
    expand: Option<f32>,
    extra: &serde_json::Value,
) {
    // Like brush settings, track pointer presses even on frames without a value change.
    // slider_row also merges numeric scrubbing, whose drag flags are not in its Response.
    let key = ui.scope_id().with("gesture");
    let pass = ui.ctx().cumulative_pass_nr();
    let pressed = ui.input(|i| i.pointer.any_pressed());
    let gesture = ui.data_mut(|d| {
        let g = d.get_temp_mut_or_default::<(u64, u64)>(key);
        if pressed && g.1 != pass {
            g.0 = g.0.wrapping_add(1);
            g.1 = pass;
        }
        g.0
    });
    // Feather's track is curved like Photoshop's, so a few px can be dragged to (#6545).
    // fork: Expand grows (or, negative, shrinks) the mask's edge before the feather (UPSTREAM.md › Mask Expand).
    let max_expand = photocraft_compose::masks::MAX_EXPAND;
    let rows = [
        Some(("density", tl!("Density"), density * 100.0, 0.0, 100.0, "%", None)),
        Some(("feather", tl!("Feather"), feather, 0.0, 1000.0, "px", Some(3.0))),
        expand.map(|e| ("expand", tl!("Expand"), e, -max_expand, max_expand, "px", None)),
    ];
    for (field, label, mut value, min, max, unit, curve) in rows.into_iter().flatten() {
        let gestures = widgets::RowGestures { curve, ..Default::default() };
        let response = widgets::slider_row_with(ui, label, &mut value, min..=max, unit, None, gestures);
        response.widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), f64::from(value), label));
        if response.changed() {
            let mut params = json!({"document": document, "layer": layer,
                "coalesce": format!("{prefix}:{document}:{layer}:{field}:{gesture}")});
            params[field] = json!(value);
            if let (Some(p), Some(x)) = (params.as_object_mut(), extra.as_object()) {
                p.extend(x.iter().map(|(k, v)| (k.clone(), v.clone())));
            }
            if let Err(error) = app.run(command, params) {
                app.ui.status = error;
                app.ui.status_error = true;
            }
            if !ui.input(|i| i.pointer.any_down()) {
                ui.data_mut(|d| {
                    let g = d.get_temp_mut_or_default::<(u64, u64)>(key);
                    g.0 = g.0.wrapping_add(1);
                });
            }
        }
    }
}

/// Photoshop's Refine row below Density and Feather: Select and Mask… and Color Range… open their
/// dialogs (the mask is Select and Mask's input when nothing is selected), and Invert flips the
/// mask. Invert names its target itself (`"target":"mask"`) rather than leaning on the shell's
/// target routing, so it edits the mask and never the layer's pixels (#1137).
fn refine_row(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let refine: [(&str, &str); 3] = [(tl!("Select and Mask…"), "select.selectAndMask"), (tl!("Color Range…"), "select.colorRange"), (tl!("Invert"), INVERT)];
    ui.add_space(theme::ROW_GAP / 2.0);
    ui.label(egui::RichText::new(tl!("Refine")).color(Tokens::get(ui.ctx()).text_dim));
    ui.add_space(theme::ROW_GAP / 2.0);
    let avail = ui.available_width();
    // Two buttons to a row in a wide panel, as Quick Actions do; a narrow one stacks them.
    let cols = if avail >= 360.0 { 2 } else { 1 };
    for row in refine.chunks(cols) {
        // A short last row (or a lone button) still spans the panel.
        let w = ((avail - (row.len() - 1) as f32 * COL_GAP) / row.len() as f32).floor();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = COL_GAP;
            for &(label, id) in row {
                // Greyed when its command can't run, by the same rule as the menu item.
                let enabled = crate::menus::is_enabled(app, id);
                if ui.add_enabled_ui(enabled, |ui| widgets::secondary_button(ui, label, w).clicked()).inner {
                    let params = if id == INVERT { json!({"target": "mask"}) } else { json!({}) };
                    if let Err(error) = crate::menus::invoke(app, ui.ctx(), id, params) {
                        app.ui.status = error;
                        app.ui.status_error = true;
                    }
                }
            }
        });
        ui.add_space(theme::ROW_GAP);
    }
}
