//! fork(live-effects): the effect pointer (Magnus 2026-12-19, UPSTREAM.md › Light effects review). While an
//! effect with handles on the image is selected in Layers, the image works as if a plain pointer
//! tool were picked: the active tool (Brush, Move …) is set aside, its cursor and options are not
//! shown, and only the effect's handles respond (`hr_fx_window::canvas_handles_active`). The tool
//! itself is never changed, so letting go of the effect (Esc, the layer's row, another layer) gives
//! it back as it was. Picking another tool (its key or the toolbar) lets go of the effect.

use crate::PhotocraftApp;
use crate::state::Tool;

/// Whether the effect pointer stands in for the active tool now.
pub(crate) fn active(app: &PhotocraftApp, ctx: &egui::Context) -> bool {
    app.ui.dialogs.is_empty() && super::hr_fx_props::canvas_handles_active(ctx)
}

fn tool_id() -> egui::Id {
    egui::Id::unique("hr-fx-pointer-tool")
}

/// Each painted frame, with the effect row selected in Layers (`pick`): a tool picked since the
/// effect was selected lets go of the effect. Returns whether it did.
pub(crate) fn tool_changed(app: &PhotocraftApp, ctx: &egui::Context, pick: Option<crate::smart_ui::FilterDrag>) -> bool {
    let now = pick.map(|p| (p, app.ui.tool));
    let before = ctx.data(|d| d.get_temp::<Option<(crate::smart_ui::FilterDrag, Tool)>>(tool_id())).flatten();
    let changed = matches!((before, now), (Some((p0, t0)), Some((p1, t1))) if p0 == p1 && t0 != t1);
    ctx.data_mut(|d| d.insert_temp(tool_id(), if changed { None } else { now }));
    changed
}

/// The options bar while the effect pointer stands in: the selected effect's name only.
pub(crate) fn options_bar(app: &PhotocraftApp, ui: &mut egui::Ui) -> bool {
    if !active(app, ui.ctx()) {
        return false;
    }
    let name = super::hr_fx_props::selected_filter(ui.ctx()).and_then(|(layer, index)| {
        let st = app.session.active()?;
        let f = st.doc.layer(photocraft_doc::LayerId(layer))?.filter_stack()?.smart_filters.get(index)?.clone();
        Some(crate::smart_ui::filter_label(&f))
    });
    if let Some(name) = name {
        ui.label(egui::RichText::new(name).color(crate::theme::Tokens::get(ui.ctx()).text));
    }
    true
}
