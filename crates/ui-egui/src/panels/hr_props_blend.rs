//! fork(layers-panel): blend mode, Opacity and Fill in the Properties panel (UPSTREAM.md › Layers panel header).
//! Photo's Layers panel no longer shows them; they change the same layers the Layers header did
//! (every selected layer, `layers::header_targets`).

use super::{Layer, PhotocraftApp, json, starts_blend_group, widgets};

/// The blend mode menu at full width, then the Opacity and Fill sliders.
pub(crate) fn controls(app: &mut PhotocraftApp, ui: &mut egui::Ui, layer: &Layer) {
    let Some((doc, selection)) = app.session.active().map(|st| (st.doc.clone(), st.selected_layers())) else { return };
    let (ids, targets) = super::layers::header_targets(app, &doc, layer, &selection);
    // Photoshop greys blend mode, Opacity and Fill for the Background layer.
    let bg = crate::doc_props_ui::is_background(&doc, layer);
    // Pass Through is a group's mode: offered only when every target is a group.
    let all_groups = ids.iter().all(|id| doc.layer(*id).is_some_and(|x| x.is_group()));
    ui.add_enabled_ui(!bg, |ui| {
        let mut m = layer.blend;
        let options = super::layers::blend_options(all_groups, layer.blend);
        let (chosen, hovered) =
            widgets::dropdown_wheel_grouped(ui, "props-blend", tl!("Blend Mode"), &mut m, &options, ui.available_width(), |m| starts_blend_group(*m));
        // One step per choice: a click, an arrow key or each wheel notch.
        for c in &chosen {
            let mut p = targets.clone();
            p["blend"] = json!(c.label());
            if let Err(e) = app.run("layer.setProps", p) {
                app.ui.status = e;
                app.ui.status_error = true;
            }
        }
        // Hovering a mode previews it on the canvas.
        crate::blend_preview::hover(app, &ids, hovered.filter(|_| chosen.is_empty()));
        ui.add_space(6.0);
        super::properties::pct_slider(app, ui, layer, &targets, "opacity", tl!("Opacity"), layer.opacity);
        super::properties::pct_slider(app, ui, layer, &targets, "fill", crate::i18n::tr_ctx(crate::i18n::current(), "layers", "Fill"), layer.fill_opacity);
    });
}
