//! fork(panels): the layouts as tabs at the far end of the title bar (UPSTREAM.md › Layout tabs), as
//! in Magnus's Create app: click to switch, drag sideways to reorder, double-click to rename in
//! place, right-click for the layout's menu. Tabs that don't fit go into the » menu; the current one
//! always shows. What they do is `menus/hr_layouts.rs`.

use egui::{Id, Rect, Response, RichText, Sense, Stroke, Ui, pos2, vec2};

use crate::PhotocraftApp;
use crate::menus::hr_layouts as layouts;
use crate::tab_strip;
use crate::theme::Tokens;

/// A tab's height: the title bar's standard control height.
const H: f32 = crate::widgets::bar::CONTROL_H;
/// Room left and right of a tab's name, and between two tabs (Create's sizes).
const PAD: f32 = 12.0;
const GAP: f32 = 2.0;
/// From the line before the tabs to the first one.
const LEAD: f32 = 8.0;
/// A tab narrower than this goes into the » menu instead.
const MIN_TAB: f32 = 48.0;
/// The widest a long name makes its tab, and the narrowest a tab being renamed gets.
const MAX_TAB: f32 = 180.0;
const RENAME_W: f32 = 120.0;
/// Least room the tabs are drawn in.
pub(crate) const MIN_W: f32 = LEAD + MIN_TAB + tab_strip::CHEVRON_W;

/// The tab whose name is being typed.
#[derive(Clone, Debug)]
struct Rename {
    key: String,
    text: String,
    focused: bool,
}

/// The tab being dragged and where the pointer holds it, from its reading-start edge.
#[derive(Clone, Debug)]
struct Drag {
    key: String,
    grab: f32,
}

fn id(what: &str) -> Id {
    Id::unique(("hr-layout-tabs", what))
}

fn font() -> egui::FontId {
    egui::FontId::proportional(13.0)
}

enum Act {
    Switch(String),
    Save,
    Revert,
    SaveCopy,
    StartRename(String),
    Rename(String, String),
    Delete(String),
}

/// The tabs' width when all of them fit.
pub(crate) fn natural_width(app: &PhotocraftApp, ui: &Ui) -> f32 {
    let keys = layouts::order(app);
    let widths = widths(ui, &keys, rename(ui.ctx()).as_ref());
    LEAD + widths.iter().map(|w| w + GAP).sum::<f32>()
}

fn rename(ctx: &egui::Context) -> Option<Rename> {
    ctx.data(|d| d.get_temp::<Rename>(id("rename")))
}

fn widths(ui: &Ui, keys: &[String], rename: Option<&Rename>) -> Vec<f32> {
    let t = Tokens::get(ui.ctx());
    keys.iter()
        .map(|k| {
            let w = (ui.painter().layout_no_wrap(layouts::name(k).to_owned(), font(), t.text).size().x + 2.0 * PAD).ceil().min(MAX_TAB);
            if rename.is_some_and(|r| r.key == *k) { w.max(RENAME_W) } else { w }
        })
        .collect()
}

/// The layout tabs, at most `room` wide, at the far end of `ui`'s row.
pub(crate) fn tabs(app: &mut PhotocraftApp, ui: &mut Ui, room: f32) {
    if room < MIN_W {
        return;
    }
    let ctx = ui.ctx().clone();
    let t = Tokens::get(&ctx);
    let rtl = crate::direction::is_rtl();
    let keys = layouts::order(app);
    let current = layouts::current(app);
    let now = keys.iter().position(|k| *k == current).unwrap_or(0);
    let renaming = rename(&ctx).filter(|r| keys.contains(&r.key));
    // `fit` places tabs edge to edge: the gap is part of each tab's slot.
    let slots: Vec<f32> = widths(ui, &keys, renaming.as_ref()).iter().map(|w| w + GAP).collect();
    let f = tab_strip::fit(&slots, now, room - LEAD, MIN_TAB, tab_strip::CHEVRON_W);
    let total = LEAD + f.shown.iter().map(|(_, w)| w).sum::<f32>() + f.overflow_width;
    let (strip, _) = ui.allocate_exact_size(vec2(total.min(room), H), Sense::hover());
    // Distances run from the reading start; `place` turns them into a rect on the screen.
    let place = |x: f32, w: f32| {
        let left = if rtl { strip.right() - x - w } else { strip.left() + x };
        Rect::from_min_size(pos2(left, strip.top()), vec2(w, H))
    };
    let line = if rtl { strip.right() } else { strip.left() }.round() + 0.5;
    let cy = strip.center().y;
    ui.painter().vline(line, (cy - 10.0)..=(cy + 10.0), Stroke::new(1.0, t.separator));

    let mut act: Option<Act> = None;
    let drag: Option<Drag> = ctx.data(|d| d.get_temp(id("drag")));
    let pointer = ctx.input(|i| i.pointer.interact_pos()).map(|p| if rtl { strip.right() - p.x } else { p.x - strip.left() });
    let mut x = LEAD;
    let mut on_top: Option<(usize, Rect, Response)> = None;
    for &(i, slot) in &f.shown {
        let Some(key) = keys.get(i) else { continue };
        let tab_id = id("tab").with(key.as_str());
        let w = (slot - GAP).max(1.0);
        let held = drag.as_ref().filter(|d| d.key == *key);
        let at = match (held, pointer) {
            // The dragged tab follows the pointer; when let go it glides from there to its place.
            (Some(d), Some(p)) => ctx.animate_value_with_time(tab_id.with("x"), (p - d.grab).clamp(LEAD, (total - w).max(LEAD)), 0.0),
            _ => ctx.animate_value_with_time(tab_id.with("x"), x, 0.15),
        };
        x += slot;
        let rect = place(at, w);
        if let Some(r) = renaming.as_ref().filter(|r| r.key == *key) {
            act = act.or(rename_field(ui, &t, rect, r.clone()));
            continue;
        }
        let resp = ui.interact(rect, tab_id, Sense::click_and_drag());
        let on = i == now;
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, layouts::name(key)));
        if resp.drag_started_by(egui::PointerButton::Primary)
            && let Some(p) = ctx.input(|i| i.pointer.press_origin()).map(|p| if rtl { strip.right() - p.x } else { p.x - strip.left() })
        {
            ctx.data_mut(|d| d.insert_temp(id("drag"), Drag { key: key.clone(), grab: p - at }));
        }
        if (resp.clicked() || resp.secondary_clicked()) && !on {
            act = Some(Act::Switch(key.clone()));
        }
        if resp.double_clicked() && !layouts::is_default(app, key) {
            act = Some(Act::StartRename(key.clone()));
        }
        // The right-click switched to this layout, so the menu speaks of the current one.
        let mut picked = None;
        resp.context_menu(|ui| picked = menu(app, ui, &t, key));
        act = picked.or(act);
        if held.is_some() {
            on_top = Some((i, rect, resp));
        } else {
            paint(ui, &t, rect, layouts::name(key), on, &resp);
        }
    }
    if let Some((i, rect, resp)) = on_top
        && let Some(key) = keys.get(i)
    {
        ui.painter().rect_filled(rect, t.radius_sm, t.chrome);
        paint(ui, &t, rect, layouts::name(key), i == now, &resp);
    }
    if !f.overflow.is_empty() && f.overflow_width > 0.0 {
        let names: Vec<&str> = keys.iter().map(|k| layouts::name(k)).collect();
        let mut picked = None;
        tab_strip::overflow_button(ui, id("more"), place(x, f.overflow_width), tl!("More Layouts"), &names, &f.overflow, None, &mut picked);
        if let Some(key) = picked.and_then(|i| keys.get(i)) {
            act = Some(Act::Switch(key.clone()));
        }
    }
    if let Some(d) = drag {
        let shown: Vec<(String, f32)> = f.shown.iter().filter_map(|&(i, w)| Some((keys.get(i)?.clone(), w))).collect();
        if let Some(p) = pointer {
            let next = dropped(&shown, &d.key, p - d.grab - LEAD);
            if !next.iter().eq(shown.iter().map(|(k, _)| k)) {
                layouts::reorder(app, &next);
            }
        }
        if !ctx.input(|i| i.pointer.primary_down()) {
            ctx.data_mut(|m| m.remove::<Drag>(id("drag")));
        }
        ctx.request_repaint();
    }
    if let Some(act) = act {
        run(app, &ctx, act);
    }
}

/// The shown tabs' order with `key` dragged so that its start is at `at`: it goes behind every
/// other tab whose middle it has passed.
fn dropped(shown: &[(String, f32)], key: &str, at: f32) -> Vec<String> {
    let mut x = 0.0;
    let mut out: Vec<String> = Vec::with_capacity(shown.len());
    let mut put = false;
    for (k, w) in shown.iter().filter(|(k, _)| k != key) {
        if !put && x + w / 2.0 >= at {
            out.push(key.to_owned());
            put = true;
        }
        out.push(k.clone());
        x += w;
    }
    if !put {
        out.push(key.to_owned());
    }
    out
}

fn paint(ui: &Ui, t: &Tokens, rect: Rect, name: &str, on: bool, resp: &Response) {
    let p = ui.painter();
    let hot = resp.hovered() || resp.dragged();
    let ink = if on {
        p.rect_filled(rect, t.radius_sm, t.accent_soft);
        t.accent_text
    } else if hot {
        p.rect_filled(rect, t.radius_sm, t.hover);
        t.text
    } else {
        t.text_dim
    };
    if resp.has_focus() {
        p.rect_stroke(rect, t.radius_sm, Stroke::new(1.0, t.accent_border), egui::StrokeKind::Inside);
    }
    let g = tab_strip::elided(ui, name, font(), ink, rect.width() - 2.0 * PAD.min(rect.width() / 4.0));
    let y = super::hr_vector_toolbar::cap_centred_y(p, font(), rect.center().y);
    p.galley(pos2((rect.center().x - g.size().x / 2.0).round(), y), g, ink);
}

/// The name as a text field in the tab's place: Enter or a click elsewhere keeps it, Escape drops it.
fn rename_field(ui: &mut Ui, t: &Tokens, rect: Rect, mut r: Rename) -> Option<Act> {
    let ctx = ui.ctx().clone();
    let field = id("rename-field");
    ui.painter().rect_filled(rect, t.radius_sm, t.accent_soft);
    let inner = rect.shrink2(vec2(PAD, 4.0));
    let edit = egui::TextEdit::singleline(&mut r.text)
        .id(field)
        .font(font())
        .text_color(t.text)
        .frame(egui::Frame::NONE)
        .margin(egui::Margin::ZERO)
        .align(egui::Align2::LEFT_CENTER)
        .desired_width(inner.width());
    let te = ui.put(inner, edit).accessible_name(tl!("Name"));
    // The same thin line as a layer's name being typed.
    let y = (rect.bottom() - 3.0).round() + 0.5;
    ui.painter().hline(inner.x_range(), y, Stroke::new(1.0, t.accent));
    let mut done = None;
    if !r.focused {
        te.request_focus();
        if let Some(mut state) = egui::TextEdit::load_state(&ctx, field) {
            let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(r.text.chars().count()));
            state.cursor.set_char_range(Some(all));
            state.store(&ctx, field);
        }
        r.focused = true;
    } else {
        let (enter, esc) = ctx.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
        if esc || enter || !te.has_focus() {
            ctx.data_mut(|d| d.remove::<Rename>(id("rename")));
            if !esc && r.text.trim() != r.key {
                done = Some(Act::Rename(r.key, r.text));
            }
            return done;
        }
    }
    ctx.data_mut(|d| d.insert_temp(id("rename"), r));
    done
}

/// A tab's right-click menu.
fn menu(app: &PhotocraftApp, ui: &mut Ui, t: &Tokens, key: &str) -> Option<Act> {
    let mut act = None;
    let edited = layouts::edited(app);
    let mut item = |ui: &mut Ui, on: bool, text: egui::WidgetText, a: Act| {
        if ui.add_enabled(on, egui::Button::new(text)).clicked() {
            act = Some(a);
            ui.close();
        }
    };
    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
    crate::widgets::style_spectrum_popup_menu(ui);
    let own = !layouts::is_default(app, key);
    if own {
        item(ui, edited, format!("{} \u{201c}{}\u{201d}", tl!("Save Changes to"), layouts::name(key)).into(), Act::Save);
        item(ui, edited, tl!("Revert to Saved").into(), Act::Revert);
    } else {
        item(ui, edited, tl!("Reset to Default").into(), Act::Revert);
    }
    item(ui, true, tl!("Save as New Layout\u{2026}").into(), Act::SaveCopy);
    if own {
        ui.separator();
        item(ui, true, tl!("Rename\u{2026}").into(), Act::StartRename(key.to_owned()));
        item(ui, true, RichText::new(tl!("Delete\u{2026}")).color(t.danger).into(), Act::Delete(key.to_owned()));
    }
    act
}

fn run(app: &mut PhotocraftApp, ctx: &egui::Context, act: Act) {
    let start_rename = |key: String| {
        ctx.data_mut(|d| d.insert_temp(id("rename"), Rename { text: key.clone(), key, focused: false }));
    };
    let result = match act {
        Act::Switch(key) => {
            layouts::switch(app, &key);
            Ok(())
        }
        Act::Save => layouts::save(app),
        Act::Revert => {
            layouts::revert(app);
            Ok(())
        }
        Act::SaveCopy => layouts::save_copy(app).map(start_rename),
        Act::StartRename(key) => {
            start_rename(key);
            Ok(())
        }
        Act::Rename(key, to) => layouts::rename(app, &key, &to),
        Act::Delete(key) => layouts::ask_delete(app, &key),
    };
    if let Err(e) = result {
        app.ui.status = e;
        app.ui.status_error = true;
    }
    ctx.request_repaint();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dragged_tab_passes_a_neighbour_at_its_middle() {
        let shown: Vec<(String, f32)> = [("a", 40.0), ("b", 60.0), ("c", 40.0)].map(|(k, w)| (k.to_string(), w)).to_vec();
        let at = |key: &str, x: f32| dropped(&shown, key, x).concat();
        assert_eq!(at("a", 0.0), "abc", "where it was");
        assert_eq!(at("a", 29.0), "abc");
        assert_eq!(at("a", 31.0), "bac");
        assert_eq!(at("a", 500.0), "bca");
        assert_eq!(at("c", 100.0), "abc", "where it was");
        assert_eq!(at("c", 19.0), "cab");
        assert_eq!(at("c", -50.0), "cab");
    }
}
