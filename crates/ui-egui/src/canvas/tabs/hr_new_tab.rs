//! fork: File › New (Ctrl+N) opens a "New Document" tab right away instead of the dialog
//! (UPSTREAM.md › New Document tab). The tab shows the Home screen (cards, Preset Details,
//! Create); creating a document replaces it. While it is up with documents open, this strip
//! shows their tabs beside it, so another tab is one click away.

use super::{DOC_TAB_PAD, PhotocraftApp, Rect, Sense, Stroke, docked_document_indices, fit_doc_tabs, open_tab_clicks, pro_tab_layout, pro_tab_title};

/// Open the New Document tab (the Home screen over the open documents).
pub(crate) fn open(app: &mut PhotocraftApp) {
    app.ui.chrome.home = Some(app.session.documents().len());
}

/// The tab strip above the Home screen when documents are open: their tabs, then the selected
/// New Document tab. A document tab switches to it; the New Document tab's × closes it.
pub(super) fn strip(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let t = crate::theme::Tokens::get(ui.ctx());
    let documents = docked_document_indices(app);
    let mac = ui.ctx().os() == egui::os::OperatingSystem::Mac;
    let large_tabs = app.session.prefs().workspace.large_tabs;
    let font = egui::FontId::proportional(if large_tabs { 13.0 } else { 11.5 });
    let tab_h = if large_tabs { 34.0 } else { 26.0 };
    let (strip, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), tab_h), Sense::hover());
    ui.painter().rect_filled(strip, 0.0, t.tab_strip);
    let mut tabs: Vec<(Option<usize>, String)> = documents.iter().map(|&i| (Some(i), pro_tab_title(app, i))).collect();
    tabs.push((None, tl!("New Document").to_string()));
    let natural: Vec<f32> = tabs.iter().map(|(_, title)| ui.painter().layout_no_wrap(title.clone(), font.clone(), t.text).size().x + DOC_TAB_PAD).collect();
    let fit = fit_doc_tabs(&natural, tabs.len().saturating_sub(1), strip.width());
    let (mut activate, mut close, mut dismiss) = (None, None, false);
    let mut x = strip.left();
    for &(i, w) in &fit.shown {
        let Some((doc, title)) = tabs.get(i) else { continue };
        let r = Rect::from_min_size(egui::pos2(x, strip.top()), egui::vec2(w, strip.height()));
        x = r.right();
        let g = crate::tab_strip::elided(ui, title, font.clone(), t.text, (r.width() - DOC_TAB_PAD).max(1.0));
        let resp = ui.interact(r, ui.scope_id().with(("hr-new-tab", *doc)), Sense::click());
        let sel = doc.is_none();
        if sel {
            ui.painter().rect_filled(r, 0.0, t.chrome);
        } else if resp.hovered() {
            ui.painter().rect_filled(r, 0.0, t.hover.gamma_multiply(0.35));
        }
        ui.painter().line_segment([r.right_top(), r.right_bottom()], Stroke::new(1.0, t.separator));
        let (xr, at) = pro_tab_layout(r, g.size().y, mac);
        let xresp = ui.interact(xr, ui.scope_id().with(("hr-new-tab-x", *doc)), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, sel, g.text()));
        xresp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tl!("Close")));
        crate::icons::paint(ui, xr, "x", 10.0, if xresp.hovered() { t.text } else { t.text_faint });
        ui.painter().galley_with_override_text_color(at, g, if sel { t.text } else { t.text_faint });
        let closing = xresp.clicked() || resp.middle_clicked();
        match doc {
            None if closing => dismiss = true,
            Some(d) if closing => close = Some(*d),
            Some(d) if resp.clicked() => activate = Some(*d),
            _ => {}
        }
    }
    if dismiss {
        app.ui.chrome.home = None;
    }
    if activate.is_some() {
        app.ui.chrome.home = None;
        open_tab_clicks(app, activate, None, None);
    }
    if let Some(i) = close {
        let _ = crate::menus::invoke(app, ui.ctx(), "file.close", serde_json::json!({"document": i}));
        // Closing another document keeps the New Document tab open.
        open(app);
    }
}
