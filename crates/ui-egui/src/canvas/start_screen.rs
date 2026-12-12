use super::tabs::{open_on_double_click, paint_dots};
use super::{PhotocraftApp, Rect, Sense};

pub(super) fn start_screen(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let area = ui.available_rect_before_wrap();
    paint_dots(ui, area, app.session.prefs().interface.show_canvas_dots);
    open_on_double_click(app, ui, area);

    // File › Open Recent, newest first (on the web there are no paths to reopen).
    let show_recent = app.session.prefs().interface.show_home_recent_files;
    let recent: Vec<String> =
        if cfg!(target_arch = "wasm32") || !show_recent { Vec::new() } else { app.ui.recent_files.iter().take(HOME_RECENT).cloned().collect() };

    // fork(shell): Magnus's Home is one centred column (app icon, New Document presets, Recent): no
    // side rail (New/Open, Home, Learn, links) and no heading row.
    let pad_x = if area.width() < 640.0 { 16.0 } else { 36.0 };
    let column_w = (area.width() - pad_x * 2.0).clamp(0.0, HOME_COLUMN);
    // fork(shell): the logo and New Document presets stay at the top; only Recent scrolls, in a scroll
    // area as wide as the page so its bar sits against the window's right edge. The mouse wheel
    // scrolls Recent wherever the pointer is on Home. A window too short for the fixed top (less
    // than HOME_MIN_SCROLL left under it last frame) scrolls the whole page instead.
    let top_h_id = ui.scope_id().with("fork-home-top-h");
    let last_top_h = ui.ctx().data(|d| d.get_temp::<f32>(top_h_id)).unwrap_or(0.0);
    let fixed_top = area.height() - last_top_h >= HOME_MIN_SCROLL;
    let scroll_rect = if fixed_top {
        let top_rect = Rect::from_min_max(egui::pos2(area.center().x - column_w / 2.0, area.top() + 40.0), egui::pos2(area.center().x + column_w / 2.0, area.bottom()));
        let top = ui.scope_builder(egui::UiBuilder::new().max_rect(top_rect), |ui| render_start_top(app, ui, column_w)).response.rect;
        ui.ctx().data_mut(|d| d.insert_temp(top_h_id, top.bottom() - area.top()));
        Rect::from_min_max(egui::pos2(area.left(), top.bottom()), area.right_bottom())
    } else {
        area
    };

    // The wheel over the fixed top (outside the scroll area) still scrolls Recent.
    let offset_id = ui.scope_id().with("fork-home-scroll-offset");
    let last_offset = ui.ctx().data(|d| d.get_temp::<f32>(offset_id)).unwrap_or(0.0);
    let pointer_on_page = ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| area.contains(p) && !scroll_rect.contains(p));
    let wheel = ui.input(|i| i.smooth_scroll_delta.y);
    let mut scroll = egui::ScrollArea::vertical().id_salt("fork-home-scroll").auto_shrink([false, false]);
    if pointer_on_page && wheel != 0.0 {
        scroll = scroll.vertical_scroll_offset((last_offset - wheel).max(0.0));
    }
    let out = ui.scope_builder(egui::UiBuilder::new().max_rect(scroll_rect), |ui| {
        scroll.show(ui, |ui| {
            let left = ((ui.available_width() - column_w) / 2.0).max(0.0);
            ui.horizontal_top(|ui| {
                ui.add_space(left);
                ui.vertical(|ui| {
                    ui.set_width(column_w);
                    if !fixed_top {
                        ui.add_space(40.0);
                        render_start_top(app, ui, column_w);
                    }
                    render_start_recent(app, ui, &recent, column_w);
                });
            });
            ui.add_space(16.0);
        })
    });
    ui.ctx().data_mut(|d| d.insert_temp(offset_id, out.inner.state.clamped_offset().y));
}

/// fork(shell): below this much room under the fixed top, Home scrolls as one page instead.
const HOME_MIN_SCROLL: f32 = 180.0;

/// fork(shell): width of the Home column: the New Document cards (560), gap (24) and Preset Details
/// (270), so the cards, details and Recent line up.
const HOME_COLUMN: f32 = 560.0 + 24.0 + 270.0;

#[allow(dead_code)] // fork(shell): no New/Open buttons on Home
fn render_start_actions_row(app: &mut PhotocraftApp, ui: &mut egui::Ui, avail_w: f32) {
    let t = crate::theme::Tokens::get(ui.ctx());
    let btn_w = ((avail_w - 12.0) / 2.0).clamp(0.0, 150.0);

    ui.horizontal(|ui| {
        // [ New file ]
        let new_label = tl!("New file");
        let (new_rect, new_resp) = ui.allocate_exact_size(egui::vec2(btn_w, 32.0), Sense::click());
        new_resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, new_label));
        let new_resp = new_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let new_bg = if new_resp.hovered() { egui::Color32::from_rgb(41, 131, 245) } else { egui::Color32::from_rgb(26, 115, 232) };
        ui.painter().rect_filled(new_rect, 4.0, new_bg);
        ui.painter().text(new_rect.center(), egui::Align2::CENTER_CENTER, new_label, crate::theme::semibold(13.0), egui::Color32::WHITE);
        if new_resp.clicked() {
            let fields = app.new_document_fields();
            app.ui.open_dialog(crate::state::DialogKind::NewDocument, fields);
        }

        ui.add_space(8.0);

        // [ Open… ]
        let open_label = tl!("Open…");
        let (open_rect, open_resp) = ui.allocate_exact_size(egui::vec2(btn_w, 32.0), Sense::click());
        open_resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, open_label));
        let open_resp = open_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        if open_resp.hovered() {
            ui.painter().rect_filled(open_rect, 4.0, t.hover);
        }
        ui.painter().rect_stroke(open_rect, 4.0, egui::Stroke::new(1.0, t.separator), egui::StrokeKind::Inside);
        ui.painter().text(open_rect.center(), egui::Align2::CENTER_CENTER, open_label, crate::theme::semibold(13.0), t.text);
        if open_resp.clicked() {
            let _ = app.open_dialog_file();
        }
    });
}

#[allow(dead_code)] // fork(shell): no side rail on Home
fn render_start_rail(app: &mut PhotocraftApp, ui: &mut egui::Ui, rail_w: f32) {
    let t = crate::theme::Tokens::get(ui.ctx());

    ui.add_space(8.0);

    // 1. [ New file ] button
    let new_label = tl!("New file");
    let (new_rect, new_resp) = ui.allocate_exact_size(egui::vec2(rail_w.min(130.0), 32.0), Sense::click());
    new_resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, new_label));
    let new_resp = new_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let new_bg = if new_resp.hovered() { egui::Color32::from_rgb(41, 131, 245) } else { egui::Color32::from_rgb(26, 115, 232) };
    ui.painter().rect_filled(new_rect, 4.0, new_bg);
    ui.painter().text(new_rect.center(), egui::Align2::CENTER_CENTER, new_label, crate::theme::semibold(13.0), egui::Color32::WHITE);
    if new_resp.clicked() {
        let fields = app.new_document_fields();
        app.ui.open_dialog(crate::state::DialogKind::NewDocument, fields);
    }

    ui.add_space(8.0);

    // 2. [ Open… ] button
    let open_label = tl!("Open…");
    let (open_rect, open_resp) = ui.allocate_exact_size(egui::vec2(rail_w.min(130.0), 30.0), Sense::click());
    open_resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, open_label));
    let open_resp = open_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if open_resp.hovered() {
        ui.painter().rect_filled(open_rect, 4.0, t.hover);
    }
    ui.painter().rect_stroke(open_rect, 4.0, egui::Stroke::new(1.0, t.separator), egui::StrokeKind::Inside);
    ui.painter().text(open_rect.center(), egui::Align2::CENTER_CENTER, open_label, crate::theme::semibold(13.0), t.text);
    if open_resp.clicked() {
        let _ = app.open_dialog_file();
    }

    ui.add_space(16.0);

    // Separator line
    let sep_w = 150.0f32.min(rail_w);
    let (sep_rect, _) = ui.allocate_exact_size(egui::vec2(sep_w, 1.0), Sense::hover());
    ui.painter().line_segment([sep_rect.min, egui::pos2(sep_rect.max.x, sep_rect.min.y)], egui::Stroke::new(1.0, t.separator));

    ui.add_space(14.0);

    // 3. "Home" Nav Item (Selected)
    let (home_rect, home_resp) = ui.allocate_exact_size(egui::vec2(rail_w, 32.0), Sense::click());
    home_resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tl!("Home")));
    // Home hides the tab strip and options bar, so this entry is the way back to the open
    // documents (with none open there is nothing behind Home).
    if app.session.documents().is_empty() {
        // Nothing to go back to.
    } else if home_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        app.ui.chrome.home = None;
    }
    let active_bar = Rect::from_min_size(egui::pos2(home_rect.left(), home_rect.center().y - 7.0), egui::vec2(1.5, 14.0));
    ui.painter().rect_filled(active_bar, 1.0, t.accent);
    let house_box = Rect::from_center_size(egui::pos2(home_rect.left() + 20.0, home_rect.center().y), egui::vec2(16.0, 16.0));
    crate::icons::paint(ui, house_box, "house", 16.0, t.text);
    ui.painter().text(egui::pos2(home_rect.left() + 34.0, home_rect.center().y), egui::Align2::LEFT_CENTER, tl!("Home"), crate::theme::semibold(13.5), t.text);

    ui.add_space(4.0);

    // 4. "Learn" Nav Item
    let (learn_rect, learn_resp) = ui.allocate_exact_size(egui::vec2(rail_w, 32.0), Sense::click());
    let learn_resp = learn_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    learn_resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tl!("Learn")));
    if learn_resp.hovered() {
        ui.painter().rect_filled(learn_rect, 4.0, t.hover);
    }
    let learn_color = if learn_resp.hovered() { t.text } else { t.text_dim };
    let sparkle_box = Rect::from_center_size(egui::pos2(learn_rect.left() + 20.0, learn_rect.center().y), egui::vec2(16.0, 16.0));
    crate::icons::paint(ui, sparkle_box, "sparkles", 16.0, learn_color);
    ui.painter().text(
        egui::pos2(learn_rect.left() + 34.0, learn_rect.center().y),
        egui::Align2::LEFT_CENTER,
        tl!("Learn"),
        crate::theme::semibold(13.5),
        learn_color,
    );
    if learn_resp.clicked() {
        crate::links::open(app, ui.ctx(), crate::links::TUTORIALS);
    }

    // 5. Bottom pinned community links
    let bottom_h = 100.0;
    let avail_h = ui.available_height();
    let spacer = (avail_h - bottom_h - 20.0).max(24.0);
    ui.add_space(spacer);

    let (b_sep_rect, _) = ui.allocate_exact_size(egui::vec2(sep_w, 1.0), Sense::hover());
    ui.painter().line_segment([b_sep_rect.min, egui::pos2(b_sep_rect.max.x, b_sep_rect.min.y)], egui::Stroke::new(1.0, t.separator));

    ui.add_space(8.0);

    render_rail_link(app, ui, rail_w, tl!("Website"), "link", crate::links::APP_PAGE);
    render_rail_link(app, ui, rail_w, tl!("Discord"), "message-square", crate::links::DISCORD);
    render_rail_link(app, ui, rail_w, tl!("GitHub"), "link-2", crate::links::GITHUB);
}

fn render_rail_link(app: &mut PhotocraftApp, ui: &mut egui::Ui, rail_w: f32, label: &str, icon_name: &str, url: &str) {
    let t = crate::theme::Tokens::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(rail_w, 28.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(url);
    if resp.hovered() {
        ui.painter().rect_filled(rect, 4.0, t.hover);
    }
    let color = if resp.hovered() { t.text } else { t.text_dim };
    let icon_box = Rect::from_center_size(egui::pos2(rect.left() + 20.0, rect.center().y), egui::vec2(14.0, 14.0));
    crate::icons::paint(ui, icon_box, icon_name, 14.0, color);
    ui.painter().text(egui::pos2(rect.left() + 34.0, rect.center().y), egui::Align2::LEFT_CENTER, label, crate::theme::medium(12.0), color);
    if resp.clicked() {
        crate::links::open(app, ui.ctx(), url);
    }
}

/// fork(shell): the fixed top of Home: app icon and name, then the New Document presets.
fn render_start_top(app: &mut PhotocraftApp, ui: &mut egui::Ui, content_w: f32) {
    let t = crate::theme::Tokens::get(ui.ctx());
    ui.add_space(8.0);

    // fork(shell): the app icon and name, centred, instead of upstream's heading row and rule.
    ui.vertical_centered(|ui| {
        let (icon_r, _) = ui.allocate_exact_size(egui::vec2(72.0, 72.0), Sense::hover());
        crate::brand::paint_icon(ui, icon_r);
        ui.add_space(10.0);
        ui.label(egui::RichText::new(crate::APP_NAME).font(crate::theme::semibold(22.0)).color(t.text));
    });
    ui.add_space(24.0);

    // fork(shell): Magnus's New Document presets, one click to create.
    crate::new_doc_ui::home_presets(app, ui, content_w);
    ui.add_space(32.0);
}

/// fork(shell): the scrolling part of Home: Recent (or the first-run drop area).
fn render_start_recent(app: &mut PhotocraftApp, ui: &mut egui::Ui, recent: &[String], content_w: f32) {
    if recent.is_empty() {
        render_first_run_content(app, ui, content_w);
    } else {
        crate::home_recent_ui::show_home_recent(app, ui, recent, content_w);
    }

    ui.add_space(24.0);
}

fn render_first_run_content(app: &mut PhotocraftApp, ui: &mut egui::Ui, content_w: f32) {
    let t = crate::theme::Tokens::get(ui.ctx());

    let drop_w = 540.0f32.min(content_w - 24.0);
    let drop_h = 200.0;

    // Center vertically in available content area
    let avail_h = ui.available_height();
    let top_space = ((avail_h - drop_h) / 2.0 - 50.0).max(40.0);
    ui.add_space(top_space);

    // Center horizontally across content_w
    let pad_x = ((content_w - drop_w) / 2.0).max(0.0);
    ui.horizontal(|ui| {
        ui.add_space(pad_x);

        let (drop_r, drop_resp) = ui.allocate_exact_size(egui::vec2(drop_w, drop_h), Sense::click());
        let drop_resp = drop_resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tl!("Open…"));
        let is_hov = drop_resp.hovered();

        let border_color = if is_hov { t.text_dim } else { t.separator };
        let bg_color = if is_hov { t.hover } else { egui::Color32::TRANSPARENT };
        ui.painter().rect_filled(drop_r, 8.0, bg_color);
        ui.painter().rect_stroke(drop_r, 8.0, egui::Stroke::new(1.0, border_color), egui::StrokeKind::Inside);

        // Centered icon & message
        let icon_box = Rect::from_center_size(egui::pos2(drop_r.center().x, drop_r.center().y - 18.0), egui::vec2(40.0, 40.0));
        crate::icons::paint(ui, icon_box, "image", 34.0, if is_hov { t.text } else { t.text_dim });

        let drop_msg = start_screen_drop_hint(app);
        ui.painter().text(
            egui::pos2(drop_r.center().x, drop_r.center().y + 20.0),
            egui::Align2::CENTER_CENTER,
            drop_msg,
            crate::theme::medium(14.0),
            if is_hov { t.text } else { t.text_faint },
        );

        if drop_resp.clicked() {
            let _ = app.open_dialog_file();
        }
    });
}

/// Hint displayed on the start screen for opening files.
pub(crate) fn start_screen_drop_hint(_app: &PhotocraftApp) -> std::borrow::Cow<'static, str> {
    tl!("Drop an image or PSD anywhere to open it.").into()
}

/// Recent files listed on the Home screen.
const HOME_RECENT: usize = 11;
