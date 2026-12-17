//! fork: a folding group of settings whose header can carry an on/off check box (UPSTREAM.md ›
//! Section headers with on/off). The arrow and title fold the group; the box turns the whole group
//! off, which dims its controls but keeps their values. Lens Flare uses it; any effect with groups
//! of settings can.

use egui::{Sense, Ui, vec2};

use crate::theme::Tokens;

/// A group of settings, closed until opened (egui remembers it by `id`). With `on`, the header
/// shows a check box and the body is greyed while it is off. `true` when the box was toggled.
pub fn toggle_section(ui: &mut Ui, id: &str, title: &str, on: Option<&mut bool>, default_open: bool, add: impl FnOnce(&mut Ui)) -> bool {
    let t = Tokens::get(ui.ctx());
    ui.add_space(2.0);
    let key = ui.make_persistent_id(id);
    let state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), key, default_open);
    let mut toggled = false;
    let enabled = on.as_ref().is_none_or(|v| **v);
    let header = state.show_header(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if let Some(on) = on {
            let (rect, resp) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::click());
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(if *on { tl!("Turn off") } else { tl!("Turn on") });
            crate::widgets::check_box(ui.painter(), rect, *on, resp.hovered(), resp.is_pointer_button_down_on(), &t);
            if resp.clicked() {
                *on = !*on;
                toggled = true;
            }
            let state_on = *on;
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, state_on, title));
        }
        let color = if enabled { t.text } else { t.text_dim };
        ui.add(egui::Label::new(egui::RichText::new(title).strong().color(color)).selectable(false).sense(Sense::click()))
    });
    // A click on the title folds the group, like the arrow.
    let (_, title_resp, _) = header.body(|ui| {
        ui.add_enabled_ui(enabled, add);
    });
    if title_resp.inner.clicked() {
        let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), key, default_open);
        state.toggle(ui);
        state.store(ui.ctx());
    }
    toggled
}

/// A [`toggle_section`] header with nothing inside: for a form drawn as one flat list (the Lens
/// type of Blur), whose rows ask [`section_open`] whether to show. True while it is open.
pub fn section_header(ui: &mut Ui, id: &str, title: &str, default_open: bool) -> bool {
    toggle_section(ui, id, title, None, default_open, |_| {});
    section_open(ui, id, default_open)
}

/// Whether the [`section_header`] `id`, drawn earlier in this `ui`, is open.
pub fn section_open(ui: &Ui, id: &str, default_open: bool) -> bool {
    egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), ui.make_persistent_id(id), default_open).is_open()
}
