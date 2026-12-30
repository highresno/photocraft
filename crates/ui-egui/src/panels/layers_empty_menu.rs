//! The menu a right-click on the empty area below the last layer row opens (#11404): the
//! thumbnail size and what a thumbnail frames. Both are the settings Panel Options... edits.
//! A right-click on a layer's thumbnail opens the same menu under Select Pixels (#12324).

use serde_json::json;

use crate::PhotocraftApp;
use crate::state::LayerThumbnailSize;

/// fork(layers-panel): the clip choices are hidden; thumbnails always frame the layer's pixels. Also
/// hides the panel menu's Clip Thumbnails and Panel Options › Thumbnail Contents (2026-12-12).
pub(crate) const SHOW_CLIP_CHOICES: bool = false;

/// The four sizes, in menu order.
pub(super) fn sizes() -> [(LayerThumbnailSize, &'static str); 4] {
    [
        (LayerThumbnailSize::None, tl!("No Thumbnails")),
        (LayerThumbnailSize::Small, tl!("Small Thumbnails")),
        (LayerThumbnailSize::Medium, tl!("Medium Thumbnails")),
        (LayerThumbnailSize::Large, tl!("Large Thumbnails")),
    ]
}

/// The layer thumbnail's menu: Select Pixels loads the layer's transparency as the selection,
/// as a ⌘-click on the thumbnail does, then the thumbnail settings.
pub(super) fn show_thumbnail(app: &mut PhotocraftApp, ui: &mut egui::Ui, layer: u64, actions: &mut Vec<(String, serde_json::Value)>) {
    if ui.button(tl!("Select Pixels")).clicked() {
        actions.push(("select.loadSelection".into(), json!({"channel": "transparency", "layer": layer, "operation": "new"})));
        ui.close();
    }
    ui.separator();
    show(app, ui);
}

/// fork(layers-panel): the empty-area menu leads with adding layers (new layer, group, the two merged copies, Adjustment Layer, the
/// fill layers, the same list as the footer's button); the thumbnail settings sit
/// in a Thumbnails submenu at the bottom.
pub(super) fn show_empty(app: &mut PhotocraftApp, ui: &mut egui::Ui, actions: &mut Vec<(String, serde_json::Value)>) {
    ui.set_min_width(190.0);
    let mut item = |ui: &mut egui::Ui, label: &str, id: &str, params: serde_json::Value| {
        if ui.button(label).clicked() {
            actions.push((id.to_string(), params));
            ui.close();
        }
    };
    item(ui, tl!("New Layer"), "layer.new.layer", json!({}));
    item(ui, tl!("New Group"), "layer.new.group", json!({}));
    ui.separator();
    // Everything in the stack as one layer on top; the layers below stay. "Stamp Visible" shows
    // as Merged Copy (hr_labels.rs).
    item(ui, tl!("Stamp Visible"), "layer.stampVisible", json!({"place": "top"}));
    item(ui, tl!("Merged Copy as Smart Layer"), photocraft_engine::hr_merged_copy::MERGED_SMART, json!({}));
    ui.separator();
    item(ui, "Adjustment Layer", photocraft_engine::fx_layer_cmds::NEW, json!({}));
    ui.separator();
    item(ui, tl!("Solid Color…"), "layer.newFillLayer.solidColor", json!({}));
    item(ui, tl!("Gradient…"), "layer.newFillLayer.gradient", json!({}));
    item(ui, tl!("Pattern…"), "layer.newFillLayer.pattern", json!({}));
    ui.separator();
    ui.menu_button(tl!("Thumbnails"), |ui| show(app, ui));
}

pub(super) fn show(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let current = app.ui.layers_panel_options.thumbnail_size;
    for (size, label) in sizes() {
        let mut on = current == size;
        if crate::widgets::checkbox(ui, &mut on, label).clicked() {
            app.ui.layers_panel_options.thumbnail_size = size;
            super::layers_panel_ui::persist_options(app);
            ui.close();
        }
    }
    // fork(layers-panel): thumbnails always frame the layer's pixels (app/thumbs.rs), so no clip choice.
    if !SHOW_CLIP_CHOICES {
        return;
    }
    ui.separator();
    let clip = app.session.prefs().interface.clip_thumbnails_to_layer_bounds;
    for (to_layer, label) in [(true, tl!("Clip Thumbnails to Layer Bounds")), (false, tl!("Clip Thumbnails to Document Bounds"))] {
        let mut on = clip == to_layer;
        if crate::widgets::checkbox(ui, &mut on, label).clicked() {
            if clip != to_layer
                && let Err(e) = app.run("prefs.set", json!({"path": "interface.clipThumbnailsToLayerBounds", "value": to_layer}))
            {
                app.ui.status = e;
                app.ui.status_error = true;
            }
            ui.close();
        }
    }
}
