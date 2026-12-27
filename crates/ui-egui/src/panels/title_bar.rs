use super::{PhotocraftApp, Sense, Tokens, icons, vec2, widgets};

// ----------------------------------------------------------------------------- title bar

/// The app's top bar: the app icon with the menus, the mode switch, the tool options and the layouts. With
/// [`PhotocraftApp::custom_titlebar`] (Windows and Linux) it is also the window's title bar, as in
/// Photoshop on Windows: the caption buttons take its ends (`titlebar`). With the system
/// title bar (Windows and Linux, `system_title_bar`) the OS draws its own title and buttons above it.
pub fn title_bar(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let t = Tokens::get(ui.ctx());
    let custom = app.custom_titlebar;
    let system = system_title_bar(app);
    // The caption buttons' room at each end (`titlebar`); a side with buttons has no margin.
    let (caption_left, caption_right) = crate::titlebar::reserved(app, ui.ctx());
    let left = if cfg!(target_os = "macos") && app.integrated_titlebar {
        78
    } else if caption_left > 0.0 {
        0
    } else {
        10
    };
    let right = if caption_right > 0.0 { 0 } else { 10 };
    let bar = egui::Panel::top("title_bar")
        .exact_size(crate::titlebar::bar_height(app, ui.ctx(), if t.pro { 32.0 } else { 38.0 }))
        .frame(egui::Frame::NONE.fill(t.chrome).inner_margin(egui::Margin { left, right, top: 0, bottom: 0 }))
        .show(ui, |ui| {
            let full = ui.max_rect();
            // Only the free gap between the menus and the far-end controls drags the window: a
            // press on a menu title must open the menu, never move the window. The gap is last
            // frame's, as the menus are laid out after this.
            let span_id = ui.scope_id().with("titledrag-span");
            let (gap_l, gap_r) = ui.ctx().data(|d| d.get_temp::<(f32, f32)>(span_id)).unwrap_or((full.right(), full.right()));
            let gap = egui::Rect::from_x_y_ranges(gap_l.max(full.left())..=gap_r.min(full.right()).max(gap_l), full.y_range());
            ui.ctx().data_mut(|d| d.insert_temp(crate::titlebar::modal_drag_area_id(), gap));
            let drag = ui.interact(gap, ui.scope_id().with("titledrag"), Sense::click_and_drag());
            crate::titlebar::follow_pen_drag(ui.ctx());
            if drag.drag_started_by(egui::PointerButton::Primary) {
                crate::titlebar::start_os_move(ui.ctx());
            }
            if drag.double_clicked() {
                let max = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
            }
            // fork(toolbar): no centred document title; the tab names the file (UPSTREAM.md › Tool options in the title bar).
            // The menus and the far-end controls are laid out first; the title is centred in
            // whatever room is left between them (`free`, left to right: menus then controls, or
            // controls then menus in a right-to-left UI), shortened or dropped rather than drawn
            // over them.
            let rtl = crate::direction::is_rtl();
            let mut free = (full.left(), full.right());
            crate::direction::horizontal_centered(ui, |ui| {
                // The menus start beside the caption buttons at their end, if it has any.
                let lead = if rtl { caption_right } else { caption_left };
                if lead > 0.0 {
                    ui.add_space(lead + 4.0);
                }
                // fork(menus-prompts): the app icon holds the menus, as in Create (UPSTREAM.md › Menus in the
                // app icon). With the macOS menu bar the menus are at the top of the screen instead
                // and the icon is only the mark.
                if app.services.native_menu.is_none() {
                    crate::menus::app_menu(app, ui);
                } else if !system {
                    let (mark, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                    crate::brand::paint_mark(ui, mark);
                }
                // fork(toolbar): then the Pixel / Vector switch (UPSTREAM.md › Pixel / Vector toolbar switch).
                ui.add_space(4.0);
                crate::panels::hr_mode_switch::switch(app, ui);
                // The inner edge of what is drawn so far, facing the tool options.
                let menus_end = if rtl { ui.min_rect().left() } else { ui.min_rect().right() };
                // The far-end group gets its own rect: from there to the bar's end, or to the caption
                // buttons.
                let group = if rtl {
                    let left_edge = if caption_left > 0.0 { full.left() + caption_left + 4.0 } else { full.left() };
                    egui::Rect::from_min_max(egui::pos2(left_edge, full.top()), egui::pos2((menus_end - TITLE_GAP).max(left_edge), full.bottom()))
                } else {
                    let right_edge = if caption_right > 0.0 { full.right() - caption_right - 4.0 } else { full.right() };
                    egui::Rect::from_min_max(egui::pos2((menus_end + TITLE_GAP).min(right_edge), full.top()), egui::pos2(right_edge, full.bottom()))
                };
                let mut group_ui = ui.new_child(egui::UiBuilder::new().max_rect(group).layout(crate::direction::trailing()));
                let controls_end = {
                    let ui = &mut group_ui;
                    ui.spacing_mut().item_spacing.x = 6.0;
                    // fork(shell, panels, updater): from the window controls inwards: the update button when no
                    // toolbar shows it, then the layout tabs. No search button (Ctrl+Space opens
                    // Search) and no theme toggle (one fixed theme). UPSTREAM.md › Layout tabs.
                    #[cfg(not(target_arch = "wasm32"))]
                    crate::hr_update::button_in_title_bar(app, ui);
                    let (theme_icon, appearance_label) = match app.session.prefs().interface.appearance_mode {
                        photocraft_engine::prefs::AppearanceMode::Auto => ("monitor", tl!("Auto")),
                        photocraft_engine::prefs::AppearanceMode::Dark => ("moon", tl!("Dark")),
                        photocraft_engine::prefs::AppearanceMode::Light => ("sun", tl!("Light")),
                    };
                    if crate::theme::FIXED_THEME.is_none() {
                        let appearance_tip = format!("{}: {}", tl!("Appearance Mode"), appearance_label);
                        let button = icons::button(ui, theme_icon, 28.0, false, &appearance_tip);
                        if button.clicked() {
                            crate::prefs_ui::cycle_appearance(app, ui.ctx());
                        }
                        button.context_menu(|ui| crate::prefs_ui::appearance_context_menu(app, ui));
                    }
                    if crate::workspace_ui::HR_LAYOUTS {
                        // The tabs take what they need, up to a share of the bar while the tool
                        // options want the rest; without those, some of the bar stays free to drag.
                        use crate::panels::hr_layout_tabs as tabs;
                        let options = app.ui.panels.options_bar && !app.home_screen_up();
                        let avail = ui.available_width();
                        let most = if options { avail * TABS_SHARE } else { avail - DRAG_ROOM };
                        tabs::tabs(app, ui, tabs::natural_width(app, ui).min(most.max(tabs::MIN_W)).min(avail));
                    } else {
                        let mut ws = app.ui.workspace.clone();
                        let options = crate::workspace_ui::switcher_options(app);
                        let opts: Vec<(String, &str)> = options.iter().map(|(k, l)| (k.clone(), l.as_str())).collect();
                        let room = ui.available_width();
                        let ws_width = (room - 6.0).clamp(WORKSPACE_MIN, 130.0);
                        if room >= WORKSPACE_MIN && widgets::dropdown(ui, "workspace", tl!("Workspace"), &mut ws, &opts, ws_width) {
                            app.ui.workspace = ws;
                            crate::menus::apply_workspace(app);
                        }
                    }
                    if rtl { ui.min_rect().right() } else { ui.min_rect().left() }
                };
                free = if rtl { (controls_end, menus_end) } else { (menus_end, controls_end) };
            });
            ui.ctx().data_mut(|d| d.insert_temp(span_id, free));
            // fork(toolbar): the tool options fill the room between the menus and the far-end controls,
            // where the document title was (the tab names the file). UPSTREAM.md › Tool options in
            // the title bar.
            if app.ui.panels.options_bar && !app.home_screen_up() {
                let (l, r) = (free.0 + TITLE_GAP, free.1 - TITLE_GAP);
                if r - l > 40.0 {
                    // A thin divider between the mode switch and the tool options.
                    let x = (free.0 + TITLE_GAP * 0.5).round() + 0.5;
                    let cy = full.center().y;
                    ui.painter().vline(x, (cy - 10.0)..=(cy + 10.0), egui::Stroke::new(1.0, t.separator));
                    let l = l + 2.0;
                    let rect = egui::Rect::from_x_y_ranges(l..=r, full.y_range());
                    crate::panels::options_bar::in_title_bar(app, ui, rect);
                }
            }
        });
    // A click anywhere on the bar keeps a zoom being typed (zoom_field.rs).
    crate::zoom_field::set_title_bar_rect(ui.ctx(), bar.response.rect);
    if custom {
        crate::titlebar::caption_buttons(app, ui, bar.response.rect);
    }
}

/// Whether the window shows the system's title bar instead of the app drawing its own: Windows
/// and Linux with Preferences › Interface › System Title Bar. macOS always has system decorations,
/// but keeps the in-app brand mark and centred title, so it never counts as system mode here; nor
/// does the web build (the browser tab has no document title), nor an embedder or the snapshot
/// example that never turned the preference on.
pub fn system_title_bar(app: &PhotocraftApp) -> bool {
    !app.custom_titlebar && app.session.prefs().interface.system_title_bar && !cfg!(any(target_os = "macos", target_arch = "wasm32"))
}

/// The OS window title: the active document's name suffixed with the app name (a `*` prefix
/// marks unsaved changes, like the `•` in the app-drawn title), or just the app name with no
/// document open. With Preferences › Interface › Show File Name In Title off, the file name
/// drops out and only the app name (and the `*`) remains (#5037).
pub fn window_title(app: &PhotocraftApp) -> String {
    if !app.session.prefs().interface.show_file_name_in_title {
        return format!("{}{}", if app.session.active().is_some_and(|d| d.is_dirty()) { "*" } else { "" }, crate::APP_NAME);
    }
    // fork(updater): app name
    app.session
        .active()
        .map(|d| format!("{}{} \u{2014} {}", if d.is_dirty() { "*" } else { "" }, d.doc.name, crate::APP_NAME))
        .unwrap_or_else(|| crate::APP_NAME.into())
}

/// Keep the OS window title (and the taskbar / Alt-Tab entry) on the active file. Sends
/// `ViewportCommand::Title` only when the title changed since the last frame.
pub fn sync_window_title(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let want = window_title(app);
    if app.last_window_title != want {
        app.last_window_title = want.clone();
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(want));
    }
}

/// The in-app title line. It reads left to right as a whole, so a right-to-left document name keeps
/// "— PhotoCraft" after it, at the right; egui orders the name's own words.
#[allow(dead_code)] // fork(toolbar): the title is no longer drawn
pub(crate) fn title_job(title: &str, font: egui::FontId, color: egui::Color32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::simple_singleline(title.to_owned(), font, color);
    job.direction = egui::epaint::text::TextDirection::LeftToRight;
    job
}

/// Minimum space kept between the window title and the menus or controls beside it.
const TITLE_GAP: f32 = 16.0;

/// fork(panels): the most of the room after the mode switch the layout tabs take beside the tool
/// options, and the room they leave to drag the window without them.
const TABS_SHARE: f32 = 0.45;
const DRAG_ROOM: f32 = 80.0;

/// The workspace switcher's narrowest width.
const WORKSPACE_MIN: f32 = 90.0;

/// Left edge for a title `width` wide: centred on `center` when it fits in the free gap from
/// `left` to `right` (the menus' and the controls' facing edges, whichever side each is on),
/// else slid into that gap; None when the gap is too small for the whole title.
#[allow(dead_code)] // fork(toolbar): the title is no longer drawn
pub(super) fn title_x(center: f32, left: f32, right: f32, width: f32) -> Option<f32> {
    let (lo, hi) = (left + TITLE_GAP, right - TITLE_GAP - width);
    if !(lo.is_finite() && hi.is_finite() && width.is_finite()) || hi < lo {
        return None;
    }
    if !center.is_finite() {
        return Some(lo);
    }
    Some((center - width / 2.0).clamp(lo, hi))
}
