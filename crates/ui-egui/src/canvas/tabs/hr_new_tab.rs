//! fork(shell): File › New (Ctrl+N) opens a "New Document" tab right away instead of the dialog
//! (UPSTREAM.md › New Document tab). The tab shows the Home screen (cards, Preset Details,
//! Create); creating a document replaces it. While it is up with documents open, this strip
//! shows their tabs beside it, so another tab is one click away.

use super::{
    DOC_TAB_PAD, PhotocraftApp, Rect, STUDIO_TAB_GAP, STUDIO_TAB_PAD, Sense, Stroke, docked_document_indices, fit_doc_tabs, mode_label, open_tab_clicks,
    pro_tab_layout, pro_tab_title, studio_tab_name,
};

/// Open the New Document tab (the Home screen over the open documents).
pub(crate) fn open(app: &mut PhotocraftApp) {
    app.ui.chrome.home = Some(app.session.documents().len());
}

/// The tab strip above the Home screen when documents are open: their tabs, then the selected
/// New Document tab. A document tab switches to it; the New Document tab's × closes it.
pub(super) fn strip(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let t = crate::theme::Tokens::get(ui.ctx());
    if !t.pro {
        // The documents' tabs keep the look they have without the New Document tab.
        return studio_strip(app, ui);
    }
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
    finish(app, ui.ctx(), (activate, close, dismiss));
}

/// The strip in the Studio look, drawn exactly like the document tabs (`tabs`): rounded cards
/// with the name and mode/depth, the New Document tab last and selected.
fn studio_strip(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let t = crate::theme::Tokens::get(ui.ctx());
    let documents = docked_document_indices(app);
    let large_tabs = app.session.prefs().workspace.large_tabs;
    let tab_h = if large_tabs { 34.0 } else { 26.0 };
    let font = crate::theme::medium(if large_tabs { 14.0 } else { 12.5 });
    let meta_font = egui::FontId::proportional(if large_tabs { 12.0 } else { 10.5 });
    // (document, name, mode/depth); `None` is the New Document tab.
    let mut tabs: Vec<(Option<usize>, String, String)> = documents
        .iter()
        .filter_map(|&i| {
            app.session.documents().get(i).map(|st| (Some(i), studio_tab_name(app, st), format!("{}/{}", mode_label(&st.doc), st.doc.depth.bits())))
        })
        .collect();
    tabs.push((None, tl!("New Document").to_string(), String::new()));
    let natural: Vec<f32> = tabs
        .iter()
        .map(|(_, name, meta)| {
            ui.painter().layout_no_wrap(name.clone(), font.clone(), t.text).size().x
                + ui.painter().layout_no_wrap(meta.clone(), meta_font.clone(), t.text_faint).size().x
                + STUDIO_TAB_PAD
        })
        .collect();
    let (mut activate, mut close, mut dismiss) = (None, None, false);
    egui::Frame::NONE.fill(t.canvas).inner_margin(egui::Margin { left: 8, right: 8, top: 6, bottom: 4 }).show(ui, |ui| {
        let (row, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), tab_h), Sense::hover());
        let fit = fit_doc_tabs(&natural, tabs.len().saturating_sub(1), row.width());
        let mut x = row.left();
        for &(i, w) in &fit.shown {
            let Some((doc, name, meta)) = tabs.get(i) else { continue };
            let r = Rect::from_min_size(egui::pos2(x, row.top()), egui::vec2((w - STUDIO_TAB_GAP).max(8.0), row.height()));
            x = r.right() + STUDIO_TAB_GAP;
            let sel = doc.is_none();
            let meta_g = ui.painter().layout_no_wrap(meta.clone(), meta_font.clone(), t.text_faint);
            let name_g = crate::tab_strip::elided(ui, name, font.clone(), t.text, (r.width() - STUDIO_TAB_PAD + STUDIO_TAB_GAP - meta_g.size().x).max(1.0));
            let resp = ui.interact(r, ui.scope_id().with(("hr-new-tab", *doc)), Sense::click());
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, sel, name.as_str()));
            if sel {
                ui.painter().rect_filled(r, t.radius_sm, t.card);
                ui.painter().rect_stroke(r, t.radius_sm, Stroke::new(1.0, t.card_border), egui::StrokeKind::Inside);
            } else if resp.hovered() {
                ui.painter().rect_filled(r, t.radius_sm, t.hover.gamma_multiply(0.5));
            }
            let ny = r.center().y - name_g.size().y / 2.0;
            ui.painter().galley_with_override_text_color(egui::pos2(r.left() + 10.0, ny), name_g.clone(), if sel { t.text } else { t.text_dim });
            ui.painter().galley(egui::pos2(r.left() + 16.0 + name_g.size().x, r.center().y - meta_g.size().y / 2.0), meta_g, t.text_faint);
            let xr = Rect::from_center_size(egui::pos2(r.right() - 12.0, r.center().y), egui::vec2(16.0, 16.0));
            let xresp = ui.interact(xr, ui.scope_id().with(("hr-new-tab-x", *doc)), Sense::click());
            xresp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tl!("Close")));
            if xresp.hovered() {
                ui.painter().rect_filled(xr, 4.0, t.hover);
            }
            crate::icons::paint(ui, xr, "x", 11.0, if xresp.hovered() { t.text } else { t.text_faint });
            let closing = xresp.clicked() || resp.middle_clicked();
            match doc {
                None if closing => dismiss = true,
                Some(d) if closing => close = Some(*d),
                Some(d) if resp.clicked() => activate = Some(*d),
                _ => {}
            }
        }
    });
    finish(app, ui.ctx(), (activate, close, dismiss));
}

/// Acts on a strip's clicks: switch to a document, close one, or dismiss the New Document tab.
fn finish(app: &mut PhotocraftApp, ctx: &egui::Context, (activate, close, dismiss): (Option<usize>, Option<usize>, bool)) {
    if dismiss {
        app.ui.chrome.home = None;
    }
    if activate.is_some() {
        app.ui.chrome.home = None;
        open_tab_clicks(app, activate, None, None);
    }
    if let Some(i) = close {
        let before = app.session.documents().len();
        super::close_at_pointer(app, ctx, i); // fork(menus-prompts): save prompt at the pointer
        // Closing another document keeps the New Document tab open: now when it closed at once,
        // or once its save prompt (and any save it starts) is done.
        if app.discard.is_some() {
            app.hr_keep_new_tab = Some(before);
        }
        open(app);
    }
}

/// Once per frame, before Home is judged: brings the New Document tab back after a document closed
/// from its strip went through the save prompt (the count change would otherwise dismiss it).
/// A cancelled prompt leaves the count, and the tab, as they were.
pub(crate) fn follow_close(app: &mut PhotocraftApp) {
    let Some(before) = app.hr_keep_new_tab else { return };
    let now = app.session.documents().len();
    if now < before {
        app.hr_keep_new_tab = None;
        open(app);
    } else if app.discard.is_none() && !app.saving() && app.file_dialog.is_none() {
        app.hr_keep_new_tab = None;
    }
}
