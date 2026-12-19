//! fork(live-effects): the Layers panel footer's effect buttons (UPSTREAM.md › Light effects review): Pixel
//! and Vector, in place of the single fx button (Magnus 2026-12-19). Each opens the one Effects
//! menu's list for it alone (`hr_effects_tabs::effect_list_menu`): no tabs, no Looks (the Looks
//! library has its own button beside them). Vector is greyed unless the active
//! layer is, or is in, a Vector layer, as the vector effects need one.

use crate::PhotocraftApp;

/// The two buttons, `size` square, in the footer row.
pub(crate) fn buttons(app: &mut PhotocraftApp, ui: &mut egui::Ui, size: f32) {
    let pixel = super::layers::footer_menu_button(ui, "image", size, tl!("Add a pixel effect"));
    menu(app, &pixel, false);
    let can_vector = crate::panels::hr_vector_fx_ui::applies(app, None);
    let tip = if can_vector { tl!("Add a vector effect") } else { tl!("Vector effects work on Vector layers") };
    let vector = ui.add_enabled_ui(can_vector, |ui| super::layers::footer_menu_button(ui, "vector-shape", size, tip)).inner;
    menu(app, &vector, true);
}

/// `button`'s menu, as the Add Effect menu's (`layer_style::show_add_effect_menu`): it closes on
/// a click outside only, so its search field keeps it open.
fn menu(app: &mut PhotocraftApp, button: &egui::Response, vector: bool) {
    let popup = egui::Popup::default_response_id(button);
    crate::press_menu::show_with_close_behavior(button, egui::PopupCloseBehavior::CloseOnClickOutside, |ui, _| {
        crate::menus::hr_effects_tabs::effect_list_menu(app, ui, popup, vector);
    });
}
