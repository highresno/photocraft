//! fork(menus-prompts): the app icon's menu (UPSTREAM.md › Menus in the app icon), as in Magnus's
//! Create app. The icon at the start of the title bar opens a column with File … Help; the row the
//! pointer is on opens its menu beside it. The menus themselves, their keys and mnemonics are the
//! menu bar's (`bar.rs`, `menu_nav.rs`, `menu_keys.rs`), only their titles stand in a column. Alt+letter
//! and F10 open the column too.

use egui::{Id, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, vec2};

use super::bar::{Hang, press_gesture_id};
use crate::menu_keys::Keys;
use crate::menu_nav::{self, Nav};
use crate::theme::Tokens;

/// The icon button's side: the title bar's other controls' height.
const SIDE: f32 = crate::widgets::bar::CONTROL_H;
/// The column's width, a row's height and the gap to the icon (Create's sizes).
const WIDTH: f32 = 200.0;
const ROW_H: f32 = 28.0;
const GAP: f32 = 4.0;

/// The column between frames.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Column {
    open: bool,
    /// One of its menus was open, or the keyboard was on a row, at the end of the last frame: when
    /// neither is any more, a command ran or Escape was pressed, and the column goes too.
    driven: bool,
    /// The last frame it was drawn in: hidden with the title bar, it is closed.
    pass: u64,
    /// Where the pointer last was on the open row, for its way over to the menu beside it.
    from: Option<Pos2>,
    /// The icon and the column on the screen in the last frame.
    icon: Option<Rect>,
    rect: Option<Rect>,
}

fn state_id() -> Id {
    Id::unique("hr-app-menu")
}

/// The popup id of top-level menu `k`, the same whether or not the column is open: Alt+letter
/// opens a menu whose row isn't drawn yet.
pub(super) fn popup_id(k: usize) -> Id {
    state_id().with(("top", k))
}

/// Is the column open?
pub(crate) fn is_open(ctx: &egui::Context) -> bool {
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<Column>(state_id())).is_some_and(|c| c.open && c.pass + 2 >= pass)
}

/// Close it ahead of this frame's drawing (its menus are closed by [`crate::menu_nav::close`]).
pub(crate) fn close(ctx: &egui::Context) {
    let mut keys = Keys::load(ctx);
    keys.focus = None;
    keys.store(ctx);
    ctx.data_mut(|d| d.remove::<Column>(state_id()));
}

/// The app icon. Returns its rect; a press toggles the column.
fn icon(ui: &mut Ui, column: &mut Column, keys: &mut Keys) -> Rect {
    let t = Tokens::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(SIDE, SIDE), Sense::click());
    resp.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::Button, true, tl!("Menu"));
        info.selected = Some(column.open);
        info
    });
    let pressed = ui.input(|i| i.pointer.primary_pressed()) && (resp.is_pointer_button_down_on() || resp.clicked());
    // Enter or Space on the focused icon clicks without a press.
    let by_key = resp.clicked() && resp.has_focus() && !ui.input(|i| i.pointer.any_released());
    if pressed || by_key {
        if column.open {
            shut(ui.ctx(), column, keys);
        } else {
            column.open = true;
            if pressed {
                // The press starts a press-drag gesture: releasing on an item runs it.
                ui.ctx().data_mut(|d| d.insert_temp(press_gesture_id(), true));
            } else {
                ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter) || i.consume_key(egui::Modifiers::NONE, egui::Key::Space));
                keys.focus = Some(0);
            }
        }
    }
    crate::brand::paint_mark(ui, rect);
    if column.open || resp.hovered() || resp.has_focus() {
        ui.painter().rect_stroke(rect, t.radius_sm, Stroke::new(1.0, if resp.has_focus() { t.accent_border } else { t.field_border }), StrokeKind::Outside);
    }
    rect
}

fn shut(ctx: &egui::Context, column: &mut Column, keys: &mut Keys) {
    if (0..super::TOP_MENUS.len()).any(|k| egui::Popup::is_id_open(ctx, popup_id(k))) {
        egui::Popup::close_all(ctx);
    }
    *column = Column::default();
    keys.focus = None;
    keys.underline = false;
    ctx.request_repaint();
}

/// The icon and, while open, the column. `label` gives row `k`'s text and `popup` draws the menu
/// hanging from it. Returns the icon's rect and the menus' popup ids, for the keys.
pub(super) fn show(
    ui: &mut Ui,
    keys: &mut Keys,
    nav: &mut Nav,
    label: impl Fn(&Ui, usize, &Nav) -> egui::WidgetText,
    mut popup: impl FnMut(&Ui, usize, &Response, Hang, &mut Nav),
) -> (Rect, Vec<Id>) {
    let ctx = ui.ctx().clone();
    let pass = ctx.cumulative_pass_nr();
    let ids: Vec<Id> = (0..super::TOP_MENUS.len()).map(popup_id).collect();
    let mut column = ctx.data(|d| d.get_temp::<Column>(state_id())).filter(|c| c.pass + 2 >= pass).unwrap_or_default();
    let open_menu = || ids.iter().position(|id| egui::Popup::is_id_open(&ctx, *id));
    let icon = icon(ui, &mut column, keys);
    // Alt+letter opened a menu, or F10 put the keyboard here.
    let driven = open_menu().is_some() || keys.focus.is_some();
    if driven {
        column.open = true;
    } else if column.driven || crate::menu_keys::popups_closed(&ctx) {
        column = Column::default();
    }
    column.icon = Some(icon);
    nav.column = true;
    nav.bar_bottom = Some(icon.bottom());
    if column.open {
        rows(ui, icon, &mut column, keys, nav, &ids, label, &mut popup);
    }
    crate::zoom_field::set_menu_bar_rect(&ctx, icon.union(column.rect.filter(|_| column.open).unwrap_or(icon)));
    column.pass = pass;
    ctx.data_mut(|d| d.insert_temp(state_id(), column));
    (icon, ids)
}

#[allow(clippy::too_many_arguments)] // one frame of one popup
fn rows(
    ui: &Ui,
    icon: Rect,
    column: &mut Column,
    keys: &mut Keys,
    nav: &mut Nav,
    ids: &[Id],
    label: impl Fn(&Ui, usize, &Nav) -> egui::WidgetText,
    popup: &mut impl FnMut(&Ui, usize, &Response, Hang, &mut Nav),
) {
    let ctx = ui.ctx().clone();
    let rtl = crate::direction::is_rtl();
    let (pivot, pos) =
        if rtl { (egui::Align2::RIGHT_TOP, icon.right_bottom() + vec2(0.0, GAP)) } else { (egui::Align2::LEFT_TOP, icon.left_bottom() + vec2(0.0, GAP)) };
    // Clicks on the icon and the column are theirs: they don't close the menu beside it.
    let pointer = ctx.input(|i| i.pointer.interact_pos());
    let on_column = pointer.is_some_and(|p| icon.contains(p) || column.rect.is_some_and(|r| r.contains(p)));
    let shown = egui::Area::new(state_id().with("column"))
        .order(egui::Order::Foreground)
        .pivot(pivot)
        .fixed_pos(pos)
        .default_width(WIDTH)
        .layout(egui::Layout::top_down_justified(if rtl { egui::Align::Max } else { egui::Align::Min }))
        .info(egui::UiStackInfo::new(egui::UiKind::Menu))
        .show(&ctx, |ui| {
            egui::containers::menu::menu_style(ui.style_mut());
            egui::Frame::popup(ui.style())
                .show(ui, |ui| {
                    ui.set_min_width(WIDTH - ui.spacing().menu_margin.sum().x);
                    crate::widgets::style_spectrum_popup_menu(ui);
                    ui.spacing_mut().interact_size.y = ROW_H;
                    ui.spacing_mut().button_padding.x = 10.0;
                    let mut responses = Vec::with_capacity(ids.len());
                    for (k, id) in ids.iter().enumerate() {
                        let lit = egui::Popup::is_id_open(ui.ctx(), *id) || keys.focus == Some(k);
                        let mut b = egui::Button::new(label(ui, k, nav)).right_text(egui::containers::menu::SubMenuButton::arrow_atom(None));
                        if lit {
                            b = b.fill(ui.visuals().widgets.hovered.weak_bg_fill);
                        }
                        let row = ui.add(b);
                        popup(ui, k, &row, Hang { id: *id, open: None, opening: row.clicked(), keep: on_column, beside: true }, nav);
                        responses.push(row);
                    }
                    responses
                })
                .inner
        });
    column.rect = Some(shown.response.rect);
    open_on_hover(&ctx, column, keys, nav, &shown.inner, ids);
}

/// The row under the pointer opens its menu, unless the pointer is on its way over the rows to the
/// menu that is open (`menu_nav`'s rule for submenus). A pointer at rest doesn't undo the arrow keys.
fn open_on_hover(ctx: &egui::Context, column: &mut Column, keys: &mut Keys, nav: &Nav, rows: &[Response], ids: &[Id]) {
    let Some(p) = ctx.pointer_hover_pos() else { return };
    let Some(k) = rows.iter().position(|r| r.interact_rect.contains(p) && ctx.layer_id_at(p) == Some(r.layer_id)) else { return };
    let Some(&id) = ids.get(k) else { return };
    if egui::Popup::is_id_open(ctx, id) {
        column.from = Some(p);
        return;
    }
    let (moved, clicked, rest) = ctx.input(|i| (i.pointer.delta() != egui::Vec2::ZERO, i.pointer.any_pressed(), i.pointer.time_since_last_movement()));
    let other_open = ids.iter().any(|id| egui::Popup::is_id_open(ctx, *id));
    let target = nav.views.first().copied().unwrap_or(Rect::NOTHING);
    let heading = other_open && !clicked && column.from.is_some_and(|from| menu_nav::heading(from, p, target));
    if heading && rest < menu_nav::AIM_REST {
        ctx.request_repaint_after_secs(menu_nav::AIM_REST - rest);
        return;
    }
    if moved || clicked || heading {
        egui::Popup::open_id(ctx, id);
        keys.focus = None;
        column.from = Some(p);
        ctx.request_repaint();
    }
}

/// After the keys: ← back to the column, Escape and a press elsewhere, and whether a menu or the
/// keyboard holds the column open into the next frame.
pub(super) fn finish(ctx: &egui::Context, keys: &mut Keys, nav: &mut Nav, ids: &[Id]) {
    let Some(mut column) = ctx.data(|d| d.get_temp::<Column>(state_id())) else { return };
    if std::mem::take(&mut nav.back) {
        egui::Popup::close_all(ctx);
        keys.focus = nav.top;
        column.from = None;
    }
    let driven = keys.focus.is_some() || ids.iter().any(|id| egui::Popup::is_id_open(ctx, *id));
    if column.open {
        let pressed = ctx.input(|i| i.pointer.any_pressed().then(|| i.pointer.interact_pos()).flatten());
        let own = |p: Pos2| [column.icon, column.rect].into_iter().flatten().any(|r| r.contains(p));
        let outside = pressed.is_some_and(|p| !own(p) && !(driven && ctx.layer_id_at(p).is_some_and(|l| l.order == egui::Order::Foreground)));
        let escape = !driven && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if outside || escape || (column.driven && !driven) {
            shut(ctx, &mut column, keys);
        } else if !driven && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)) {
            // Opened with the mouse: ↓ puts the keyboard on the first row.
            keys.focus = Some(0);
            ctx.request_repaint();
        }
    }
    column.driven = column.open && (driven || keys.focus.is_some());
    if column.open {
        crate::menu_keys::own_popup_shown(ctx);
    }
    ctx.data_mut(|d| d.insert_temp(state_id(), column));
}

#[cfg(test)]
mod tests {
    use super::is_open;
    use crate::PhotocraftApp;
    use egui::{Key, Modifiers};
    use egui_kittest::{Harness, kittest::Queryable};

    fn bar() -> Harness<'static, PhotocraftApp> {
        let mut app = PhotocraftApp::new(photocraft_engine::Session::new(), crate::Services::default());
        app.run("file.new", serde_json::json!({"width": 64, "height": 48})).unwrap();
        app.sync_views();
        let mut h = Harness::builder().with_size(egui::vec2(1280.0, 720.0)).build_ui_state(
            |ui, app| {
                crate::menus::app_menu(app, ui);
            },
            app,
        );
        PhotocraftApp::setup_context(&h.ctx, crate::theme::ThemeKind::ALL[0]);
        h.run_steps(3);
        h
    }

    fn undo_shows(h: &Harness<'_, PhotocraftApp>) -> bool {
        h.query_all_by_label_contains("Undo").next().is_some()
    }

    #[test]
    fn the_icon_opens_the_column_and_a_row_opens_its_menu_on_hover() {
        let mut h = bar();
        assert!(!is_open(&h.ctx) && h.query_by_label("Edit").is_none());
        h.get_by_label("Menu").click();
        h.run_steps(4);
        assert!(is_open(&h.ctx) && !undo_shows(&h), "the column alone");
        let edit = h.get_by_label("Edit").rect().center();
        h.hover_at(edit);
        h.run_steps(4);
        assert!(undo_shows(&h));
        // A click on the open row leaves its menu; one on the icon closes everything.
        h.get_by_label("Edit").click();
        h.run_steps(4);
        assert!(is_open(&h.ctx) && undo_shows(&h));
        h.get_by_label("Menu").click();
        h.run_steps(4);
        assert!(!is_open(&h.ctx) && !undo_shows(&h) && h.query_by_label("Edit").is_none());
    }

    #[test]
    fn the_keys_drive_the_column() {
        let mut h = bar();
        h.key_press_modifiers(Modifiers::ALT, Key::E);
        h.run_steps(5);
        assert!(is_open(&h.ctx) && undo_shows(&h), "Alt+E opens Edit");
        h.key_press(Key::ArrowLeft);
        h.run_steps(5);
        assert!(is_open(&h.ctx) && !undo_shows(&h), "← goes back to the column");
        h.key_press(Key::ArrowUp);
        h.key_press(Key::ArrowDown);
        h.run_steps(3);
        h.key_press(Key::ArrowRight);
        h.run_steps(5);
        assert!(undo_shows(&h), "→ opens the row the keyboard is on");
        h.key_press(Key::Escape);
        h.run_steps(5);
        assert!(!is_open(&h.ctx) && !undo_shows(&h), "Escape closes it all");
    }
}
