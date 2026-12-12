//! fork: what to do with a selection, in the selection tools' options at the top (UPSTREAM.md ›
//! Slim selection bar). The floating task bar keeps only Generative Fill's prompt with a
//! selection; everything else it used to hold sits here, after Select and Mask…:
//!
//! - Fill, Content-Aware Fill, Modify ▾, Invert, Mask, Layer via Copy (icon buttons, menu
//!   commands through `menus::invoke`; one that cannot run now is left out, not greyed);
//! - Generative Fill's settings: Reference, the model, Fast/Best, and the model's setup (Add API
//!   key, Download, progress) until Generate can run.
//!
//! Shown only while something is selected.

use serde_json::json;

use crate::PhotocraftApp;
use crate::widgets;

/// The selection's actions: (icon, tooltip, command).
const ACTIONS: &[(&str, &str, &str)] = &[("paint-bucket", "Fill…", "edit.fill"), ("wand-sparkles", "Content-Aware Fill…", "edit.contentAwareFill")];
const AFTER_MODIFY: &[(&str, &str, &str)] = &[
    ("arrow-left-right", "Invert Selection", "select.inverse"),
    ("layer-mask", "Mask: hide everything outside the selection", "layer.layerMask.revealSelection"),
    ("copy", "Layer via Copy", "layer.new.layerViaCopy"),
];

/// Draws the selection's actions and Generative Fill's settings, each group after a separator;
/// nothing without a selection.
pub(crate) fn draw(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    if !app.session.active().is_some_and(|st| st.doc.selection.is_some()) {
        return;
    }
    widgets::vline(ui, 22.0);
    let mut run: Option<&'static str> = None;
    let buttons = |app: &PhotocraftApp, ui: &mut egui::Ui, list: &'static [(&'static str, &'static str, &'static str)], run: &mut Option<&'static str>| {
        for (icon, tip, cmd) in list {
            if crate::menus::is_enabled(app, cmd) && crate::icons::button(ui, icon, 26.0, false, crate::i18n::t(tip)).clicked() {
                *run = Some(cmd);
            }
        }
    };
    buttons(app, ui, ACTIONS, &mut run);
    let modify = crate::tools::hr_context_bar::MODIFY;
    if modify.iter().any(|(_, c)| crate::menus::is_enabled(app, c)) {
        let r = crate::icons::button(ui, "sliders-horizontal", 26.0, false, tl!("Modify selection"));
        egui::Popup::menu(&r).show(|ui| {
            ui.set_min_width(150.0);
            for (label, cmd) in modify {
                if ui.add_enabled(crate::menus::is_enabled(app, cmd), egui::Button::new(crate::i18n::t(label))).clicked() {
                    run = Some(cmd);
                    ui.close();
                }
            }
        });
    }
    buttons(app, ui, AFTER_MODIFY, &mut run);
    if let Some(cmd) = run
        && let Err(e) = crate::menus::invoke(app, &ui.ctx().clone(), cmd, json!({}))
    {
        app.ui.status = e;
        app.ui.status_error = true;
    }
    // fork(generative-fill): Generative Fill's settings (its prompt and Generate are in the floating bar).
    widgets::vline(ui, 22.0);
    let t = crate::theme::Tokens::get(ui.ctx());
    ui.add(crate::icons::image("sparkles", 16.0, t.accent)).on_hover_text(tl!("Generative Fill: type what to add in the floating bar"));
    crate::hr_genfill_ui::reference_button(app, ui);
    crate::hr_genfill_ui::model_picker(app, ui);
    crate::hr_genfill_ui::quality(app, ui);
    crate::hr_genfill_ui::setup_controls(app, ui);
}
