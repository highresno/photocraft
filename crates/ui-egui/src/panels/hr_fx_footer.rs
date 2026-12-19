//! fork(live-effects): the Layers panel footer's effect buttons (UPSTREAM.md › Light effects review): Pixel
//! and Vector, in place of the single fx button (Magnus 2026-12-19). Each opens the one Effects
//! menu (`hr_effects_tabs::add_effect_menu`) on its own tab. Vector is greyed unless the active
//! layer is, or is in, a Vector layer, as the vector effects need one.

use crate::PhotocraftApp;

/// The two buttons, `size` square, in the footer row.
pub(crate) fn buttons(app: &mut PhotocraftApp, ui: &mut egui::Ui, size: f32) {
    let pixel = super::layers::footer_menu_button(ui, "image", size, tl!("Add a pixel effect"));
    if pixel.clicked() {
        crate::menus::hr_effects_tabs::open_on_tab(ui.ctx(), false);
    }
    crate::layer_style::show_add_effect_menu(&pixel, app, None);
    let can_vector = crate::panels::hr_vector_fx_ui::applies(app, None);
    let tip = if can_vector { tl!("Add a vector effect") } else { tl!("Vector effects work on Vector layers") };
    let vector = ui.add_enabled_ui(can_vector, |ui| super::layers::footer_menu_button(ui, "vector-shape", size, tip)).inner;
    if vector.clicked() {
        crate::menus::hr_effects_tabs::open_on_tab(ui.ctx(), true);
    }
    crate::layer_style::show_add_effect_menu(&vector, app, None);
}
