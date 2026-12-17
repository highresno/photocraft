//! fork(colour): the Swatches panel as folders you open one at a time (UPSTREAM.md › Swatches by folder).
//!
//! With no folder open the panel lists the folders, each with its name, count and a strip of its
//! colours; a click opens it. An open folder fills the panel: a back row ("Folders" and the
//! folder's name) and its colours as a grid of rounded tiles that stretch to the panel's width.
//! The open folder is saved with the UI state (`PresetUi::hr_swatch_open`). The footer picks the
//! tile size (small, medium, large with names) and has New Folder, New Swatch and Delete.
//!
//! Every change still goes through the `swatches.*` commands, through the parent module's
//! `handle` (clicks set the foreground, Alt/Ctrl-click the background, double-click renames).

use egui::{Align2, Color32, FontId, Rect, Sense, Stroke, StrokeKind, pos2, vec2};
use serde_json::json;

use super::{PANEL, colors, handle};
use crate::PhotocraftApp;
use crate::preset_panels::{Ev, run};
use crate::theme::Tokens;
use crate::widgets::hr_swatch_cell as swatch_cell;

/// Tile sizes (points) for the footer's Small, Medium and Large.
const SIZES: [(f32, &str, &str); 3] =
    [(26.0, "grid-3x3", "Small swatches"), (40.0, "grid-2x2", "Medium swatches"), (64.0, "square", "Large swatches with names")];
const GAP: f32 = 6.0;
const INSET: f32 = 8.0;
const ROW_H: f32 = 44.0;
const FOOTER_H: f32 = 36.0;
/// Most colours a folder row previews.
const PREVIEW: usize = 10;

fn hex(c: Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

/// The tile size: the stored size snapped to the nearest of [`SIZES`] (older UI states stored
/// any slider value).
fn tile_size(app: &PhotocraftApp) -> f32 {
    let s = app.ui.presets_ui.sizes.get(PANEL).copied().unwrap_or(SIZES[1].0);
    SIZES.iter().map(|x| x.0).min_by(|a, b| (a - s).abs().total_cmp(&(b - s).abs())).unwrap_or(SIZES[1].0)
}

/// While the Color Picker is open its modal layer keeps the panel's widgets from seeing the
/// pointer, so a click there is read from the raw input, as the canvas's eyedropper is: true
/// when this frame's primary click landed in `hit` (and in the visible part of `ui`, not on a
/// dialog or popup). Only while `picking`.
fn picker_click(ui: &egui::Ui, hit: Rect, picking: bool) -> bool {
    if !picking {
        return false;
    }
    let Some(p) = ui.input(|i| i.pointer.primary_clicked().then(|| i.pointer.interact_pos()).flatten()) else { return false };
    ui.clip_rect().contains(p) && crate::dialogs::free_pointer_at(ui.ctx(), hit, p).is_some()
}

/// The pointer is over `hit` while the Color Picker is open (see [`picker_click`]).
fn picker_hover(ui: &egui::Ui, hit: Rect, picking: bool) -> bool {
    picking && ui.ctx().pointer_hover_pos().is_some_and(|p| ui.clip_rect().contains(p) && crate::dialogs::free_pointer_at(ui.ctx(), hit, p).is_some())
}

/// The Swatches panel body.
pub fn panel(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let table = colors(app, ui.ctx());
    let names: Vec<String> = app.session.presets.swatches.iter().map(|g| g.name.clone()).collect();
    let open = app.ui.presets_ui.hr_swatch_open.clone();
    crate::color_picker_ui::hr_live::remember_folder(ui.ctx(), &open); // the shape Fill/Stroke box's swatch row
    let gi = if open.is_empty() { None } else { names.iter().position(|n| *n == open) };
    if gi.is_none() && !open.is_empty() {
        app.ui.presets_ui.hr_swatch_open.clear();
    }
    let mut ev: Vec<Ev> = Vec::new();
    // The panel's whole height is laid out at once: the footer pinned to the bottom edge and the
    // list or grid scrolling in the room above it, so nothing is pushed past the panel.
    let avail = ui.available_rect_before_wrap();
    let h = if avail.height().is_finite() { avail.height() } else { 400.0 };
    let full = Rect::from_min_size(avail.min, vec2(avail.width(), h.max(FOOTER_H + 80.0)));
    ui.allocate_rect(full, Sense::hover());
    let foot = Rect::from_min_max(pos2(full.left(), full.bottom() - FOOTER_H), full.max);
    let body = Rect::from_min_max(full.min, pos2(full.right(), foot.top()));
    let mut b = ui.new_child(egui::UiBuilder::new().id_salt("hr-swatch-body").max_rect(body).layout(egui::Layout::top_down(egui::Align::Min)));
    b.set_clip_rect(body.intersect(ui.clip_rect()));
    rename_row(app, &mut b, &mut ev);
    match gi {
        None => overview(app, &mut b, &names, &table),
        Some(gi) => folder(app, &mut b, gi, &names, &table, &mut ev),
    }
    let mut f = ui.new_child(egui::UiBuilder::new().id_salt("hr-swatch-footer").max_rect(foot).layout(egui::Layout::left_to_right(egui::Align::Center)));
    footer(app, &mut f, foot, gi.and_then(|i| names.get(i).cloned()), &mut ev);
    let mods = ui.input(|i| i.modifiers);
    for e in ev {
        handle(app, e, mods.alt || mods.command || mods.ctrl);
    }
}

/// The inline rename field (a swatch, or a folder as "group:<name>").
fn rename_row(app: &mut PhotocraftApp, ui: &mut egui::Ui, ev: &mut Vec<Ev>) {
    let Some((p, key, mut text)) = app.ui.presets_ui.renaming.clone().filter(|r| r.0 == PANEL) else { return };
    let t = Tokens::get(ui.ctx());
    let mut done = None;
    ui.horizontal(|ui| {
        ui.add_space(INSET);
        let label = ui.label(egui::RichText::new(tl!("Name:")).color(t.text_dim).size(11.5));
        let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(ui.available_width() - INSET)).labelled_by(label.id);
        if !r.has_focus() && !r.lost_focus() {
            r.request_focus();
        }
        if r.lost_focus() {
            done = Some(ui.input(|i| i.key_pressed(egui::Key::Enter)));
        }
    });
    ui.add_space(4.0);
    app.ui.presets_ui.renaming = Some((p, key.clone(), text.clone()));
    if let Some(ok) = done {
        app.ui.presets_ui.renaming = None;
        let text = text.trim().to_string();
        if ok && !text.is_empty() {
            match key.strip_prefix("group:") {
                Some(g) => {
                    // An open folder stays open under its new name.
                    if app.ui.presets_ui.hr_swatch_open == g {
                        app.ui.presets_ui.hr_swatch_open = text.clone();
                    }
                    ev.push(Ev::RenameGroup(g.to_string(), text));
                }
                None => ev.push(Ev::Rename(key, text)),
            }
        }
    }
}

/// No folder open: one row per folder (name, count, colour strip, chevron).
fn overview(app: &mut PhotocraftApp, ui: &mut egui::Ui, names: &[String], table: &[Vec<Color32>]) {
    let body_h = ui.available_height().max(32.0);
    let t = Tokens::get(ui.ctx());
    let order = app.ui.presets_ui.display_order(PANEL, names);
    let mut open_now: Option<String> = None;
    let mut delete: Option<String> = None;
    let picking = crate::color_picker_ui::top(app).is_some();
    // Folder rows drag to reorder, like the other preset panels' folder headers (one stored
    // order, `PresetUi::move_group`).
    let mut rows: Vec<(usize, Rect, String)> = Vec::new();
    let mut drag: Option<(usize, egui::Pos2)> = None;
    let mut released: Option<(usize, egui::Pos2)> = None;
    egui::ScrollArea::vertical().id_salt("hr-swatch-folders").max_height(body_h).min_scrolled_height(body_h).auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
        if names.is_empty() {
            ui.add_space(12.0);
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new(tl!("No swatches yet")).color(t.text).size(12.5));
                ui.label(egui::RichText::new(tl!("Add colors with the Swatch Picker tool (I) or the + button.")).color(t.text_dim).size(11.0));
            });
        }
        for gi in order {
            let (Some(name), Some(colors)) = (names.get(gi), table.get(gi)) else { continue };
            let w = ui.available_width();
            let (r, resp) = ui.allocate_exact_size(vec2(w, ROW_H), Sense::click_and_drag());
            let row = r.shrink2(vec2(4.0, 0.0));
            rows.push((gi, r, name.clone()));
            if resp.dragged() {
                drag = ui.ctx().pointer_interact_pos().map(|p| (gi, p));
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            }
            if resp.drag_stopped() {
                released = ui.ctx().pointer_interact_pos().map(|p| (gi, p));
            }
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
            // fork(colour): folders open while the Color Picker is open too, to pick a swatch from them.
            let hovered = resp.hovered() || picker_hover(ui, r, picking);
            if picker_click(ui, r, picking) {
                open_now = Some(name.clone());
            }
            if hovered {
                ui.painter().rect_filled(row, t.radius, t.hover);
            }
            let p = ui.painter();
            let x0 = row.left() + 10.0;
            let count = crate::i18n::fmt(
                &crate::i18n::trn(crate::i18n::current(), colors.len() as u64, "{n} color", "{n} colors"),
                &[("n", &colors.len().to_string())],
            );
            // Name and count on the left; the strip uses the room left between them and the chevron.
            let chev = Rect::from_center_size(pos2(row.right() - 14.0, row.center().y), vec2(16.0, 16.0));
            let strip_right = chev.left() - 8.0;
            let chip = 14.0;
            let fits = (((strip_right - (x0 + 110.0)) + 3.0) / (chip + 3.0)).floor().max(0.0) as usize;
            let shown = colors.len().min(PREVIEW).min(fits);
            let text_right = if shown > 0 { strip_right - shown as f32 * (chip + 3.0) - 8.0 } else { strip_right };
            let clip = Rect::from_min_max(pos2(x0, row.top()), pos2(text_right, row.bottom()));
            let pc = p.with_clip_rect(clip.intersect(ui.clip_rect()));
            pc.text(pos2(x0, row.center().y - 7.0), Align2::LEFT_CENTER, name, crate::theme::semibold(12.5), t.text);
            pc.text(pos2(x0, row.center().y + 8.0), Align2::LEFT_CENTER, count, FontId::proportional(11.0), t.text_dim);
            for (i, c) in colors.iter().take(shown).enumerate() {
                let cr = Rect::from_min_size(pos2(strip_right - (shown - i) as f32 * (chip + 3.0) + 3.0, row.center().y - chip / 2.0), vec2(chip, chip));
                let rr = swatch_cell::radius(chip);
                p.rect_filled(cr, rr, *c);
                p.rect_stroke(cr, rr, Stroke::new(1.0, crate::hr_tokens::swatch::edge()), StrokeKind::Inside);
            }
            crate::icons::paint(ui, chev, "chevron-right", 14.0, if hovered { t.text } else { t.text_faint });
            let resp = resp.on_hover_text(tl!("Open folder"));
            if resp.clicked() {
                open_now = Some(name.clone());
            }
            resp.context_menu(|ui| {
                if ui.button(tl!("Open")).clicked() {
                    open_now = Some(name.clone());
                    ui.close();
                }
                if ui.button(tl!("Rename Folder…")).clicked() {
                    app.ui.presets_ui.renaming = Some((PANEL.into(), format!("group:{name}"), name.clone()));
                    ui.close();
                }
                ui.separator();
                if ui.button(tl!("Delete Folder")).clicked() {
                    delete = Some(name.clone());
                    ui.close();
                }
            });
        }
        // Insertion line while a folder is dragged.
        if let Some((from, p)) = drag {
            let before = crate::preset_panels::group_drop_before(&rows, from, p.y);
            let anchor = match before {
                Some(i) => rows.iter().find(|(x, _, _)| *x == i).map(|(_, r, _)| *r),
                None => rows.last().map(|(_, r, _)| *r),
            };
            if let Some(r) = anchor {
                let y = if before.is_some() { r.top() - 1.0 } else { r.bottom() + 1.0 };
                ui.painter().line_segment([pos2(r.left() + 4.0, y), pos2(r.right() - 4.0, y)], Stroke::new(2.0, t.accent));
            }
        }
    });
    // Apply the drop now every row rect is known; the next frame draws the new order.
    if let Some((from, p)) = released {
        let before = crate::preset_panels::group_drop_before(&rows, from, p.y);
        let before_name = before.and_then(|i| names.get(i).cloned());
        if let Some(from_name) = names.get(from) {
            app.ui.presets_ui.move_group(PANEL, names, from_name, before_name.as_deref());
        }
    }
    if let Some(n) = open_now {
        app.ui.presets_ui.hr_swatch_open = n;
    }
    if let Some(g) = delete {
        // fork(colour): asks first with a card (a whole client folder, and swatches have no undo).
        crate::hr_swatch_pick::open_delete_folder(app, &g);
    }
}

/// An open folder: the back row, then its colours as a grid that fills the width.
fn folder(app: &mut PhotocraftApp, ui: &mut egui::Ui, gi: usize, names: &[String], table: &[Vec<Color32>], ev: &mut Vec<Ev>) {
    let t = Tokens::get(ui.ctx());
    let Some(name) = names.get(gi).cloned() else { return };
    let colors = table.get(gi).cloned().unwrap_or_default();
    let items: Vec<String> = app.session.presets.swatches.get(gi).map(|g| g.items.iter().map(|s| s.name.clone()).collect()).unwrap_or_default();
    // Back row.
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    let back_text = tl!("Folders");
    let back_w = 22.0 + ui.painter().layout_no_wrap(back_text.to_string(), FontId::proportional(11.5), t.text).size().x + 8.0;
    let back = Rect::from_min_size(pos2(r.left() + 4.0, r.top() + 3.0), vec2(back_w, 24.0));
    let br = ui.interact(back, ui.scope_id().with("hr-swatch-back"), Sense::click());
    br.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, back_text));
    // fork(colour): while the Color Picker is open a swatch click sets its new colour (see [`picker_click`]).
    let picking = crate::color_picker_ui::top(app).is_some();
    let back_hovered = br.hovered() || picker_hover(ui, back, picking);
    if picker_click(ui, back, picking) {
        app.ui.presets_ui.hr_swatch_open.clear();
    }
    if back_hovered {
        ui.painter().rect_filled(back, t.radius_sm, t.hover);
    }
    let tint = if back_hovered { t.text } else { t.text_dim };
    crate::icons::paint(ui, Rect::from_center_size(pos2(back.left() + 11.0, back.center().y), vec2(14.0, 14.0)), "chevron-left", 13.0, tint);
    ui.painter().text(pos2(back.left() + 22.0, back.center().y), Align2::LEFT_CENTER, back_text, FontId::proportional(11.5), tint);
    if br.on_hover_text(tl!("Back to all folders")).clicked() {
        app.ui.presets_ui.hr_swatch_open.clear();
    }
    let count = colors.len().to_string();
    let right = r.right() - INSET;
    ui.painter().text(pos2(right, r.center().y), Align2::RIGHT_CENTER, &count, FontId::proportional(11.0), t.text_faint);
    let title = Rect::from_min_max(pos2(back.right() + 8.0, r.top()), pos2(right - 24.0, r.bottom()));
    ui.painter().with_clip_rect(title.intersect(ui.clip_rect())).text(
        pos2(title.left(), r.center().y),
        Align2::LEFT_CENTER,
        &name,
        crate::theme::semibold(12.5),
        t.text,
    );
    ui.painter().hline(r.left() + INSET..=r.right() - INSET, r.bottom(), Stroke::new(1.0, t.separator));
    ui.add_space(6.0);

    let size = tile_size(app);
    let named = size >= SIZES[2].0;
    let selected = app.ui.presets_ui.selected.get(PANEL).cloned();
    let others: Vec<&String> = names.iter().filter(|n| **n != name).collect();
    let body_h = ui.available_height().max(32.0);
    let mut edit: Option<String> = None;
    let mut picked: Option<String> = None;
    egui::ScrollArea::vertical().id_salt(("hr-swatch-grid", &name)).max_height(body_h).min_scrolled_height(body_h).auto_shrink([false, false]).show(ui, |ui| {
        if items.is_empty() {
            ui.add_space(12.0);
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new(tl!("This folder is empty")).color(t.text).size(12.5));
                ui.label(egui::RichText::new(tl!("Pick colors with the Swatch Picker tool (I).")).color(t.text_dim).size(11.0));
            });
            return;
        }
        let w = (ui.available_width() - 2.0 * INSET).max(size);
        // As many columns as fit, then the tiles stretch so the row ends flush with the panel.
        let cols = ((w + GAP) / (size + GAP)).floor().max(1.0) as usize;
        let side = (w - GAP * (cols as f32 - 1.0)) / cols as f32;
        let label_h = if named { 18.0 } else { 0.0 };
        let rows = items.len().div_ceil(cols);
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), rows as f32 * (side + label_h + GAP) + 4.0), Sense::hover());
        let radius = swatch_cell::radius(side);
        for (ii, key) in items.iter().enumerate() {
            let c = colors.get(ii).copied().unwrap_or(Color32::GRAY);
            let (cx, cy) = ((ii % cols) as f32, (ii / cols) as f32);
            let tile = Rect::from_min_size(area.min + vec2(INSET + cx * (side + GAP), 2.0 + cy * (side + label_h + GAP)), vec2(side, side));
            let hit = Rect::from_min_size(tile.min, vec2(side, side + label_h));
            let is_sel = selected.as_deref() == Some(key.as_str());
            let id = ui.scope_id().with(("hr-swatch", gi, ii));
            let resp = swatch_cell::cell(ui, id, tile, hit, c, key, radius, is_sel, picker_hover(ui, hit, picking));
            let p = ui.painter();
            if named {
                let lr = Rect::from_min_size(pos2(tile.left(), tile.bottom() + 2.0), vec2(side, 14.0));
                p.with_clip_rect(lr.intersect(ui.clip_rect())).text(
                    pos2(lr.left(), lr.center().y),
                    Align2::LEFT_CENTER,
                    key,
                    FontId::proportional(10.5),
                    if is_sel { t.text } else { t.text_dim },
                );
            }
            let code = hex(c);
            let resp = swatch_cell::tip(resp, key, &code);
            if resp.double_clicked() {
                edit = Some(key.clone());
            } else if resp.clicked() {
                ev.push(Ev::Select(key.clone()));
            } else if picker_click(ui, hit, picking) {
                picked = Some(key.clone());
            }
            resp.context_menu(|ui| {
                if ui.button(tl!("Edit…")).clicked() {
                    edit = Some(key.clone());
                    ui.close();
                }
                if ui.button(tl!("Rename…")).clicked() {
                    app.ui.presets_ui.renaming = Some((PANEL.into(), key.clone(), key.clone()));
                    ui.close();
                }
                if ui.button(tl!("Copy Hex")).clicked() {
                    ui.ctx().copy_text(code.clone());
                    ui.close();
                }
                if !others.is_empty() {
                    ui.menu_button(tl!("Move to"), |ui| {
                        for g in &others {
                            if ui.button(g.as_str()).clicked() {
                                ev.push(Ev::Move(key.clone(), (*g).clone()));
                                ui.close();
                            }
                        }
                    });
                }
                ui.separator();
                if ui.button(tl!("Delete")).clicked() {
                    ev.push(Ev::Delete(key.clone()));
                    ui.close();
                }
            });
        }
    });
    if let Some(k) = edit {
        crate::hr_swatch_pick::open_edit(app, &k);
    }
    if let Some(k) = picked {
        app.ui.presets_ui.selected.insert(PANEL.into(), k.clone());
        super::use_swatch_in_picker(app, &k);
    }
}

/// Tile size (in an open folder) on the left; New Folder, New Swatch and Delete on the right,
/// all centred in the footer's fixed height.
fn footer(app: &mut PhotocraftApp, ui: &mut egui::Ui, rect: Rect, open: Option<String>, ev: &mut Vec<Ev>) {
    let t = Tokens::get(ui.ctx());
    ui.painter().hline(rect.left()..=rect.right(), rect.top() + 0.5, Stroke::new(1.0, t.separator));
    let size = crate::icons::FOOTER_SIZE;
    ui.spacing_mut().item_spacing.x = 2.0;
    ui.add_space(INSET);
    if open.is_some() {
        size_switch(app, ui);
    }
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.add_space(4.0);
        let selected = app.ui.presets_ui.selected.get(PANEL).cloned();
        let can_delete = open.is_some()
            && selected
                .as_ref()
                .is_some_and(|k| app.session.presets.swatches.iter().any(|g| Some(&g.name) == open.as_ref() && g.items.iter().any(|s| &s.name == k)));
        if ui.add_enabled_ui(can_delete, |ui| crate::icons::button(ui, crate::icons::FOOTER_DELETE, size, false, tl!("Delete swatch"))).inner.clicked()
            && let Some(k) = selected
        {
            ev.push(Ev::Delete(k));
        }
        if crate::icons::button(ui, "plus", size, false, tl!("Add the foreground color")).clicked() {
            new_swatch(app, open.as_deref());
        }
        if crate::icons::button(ui, "folder-plus", size, false, tl!("New folder")).clicked() {
            new_folder(app);
        }
    });
}

/// The tile size as one segmented control: three cells with drawn grid glyphs (nine, four and one
/// square), so they read as one even set.
fn size_switch(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let t = Tokens::get(ui.ctx());
    let current = tile_size(app);
    let cell = vec2(26.0, 22.0);
    let (whole, _) = ui.allocate_exact_size(vec2(cell.x * SIZES.len() as f32 + 4.0, cell.y + 4.0), Sense::hover());
    ui.painter().rect(whole, t.radius_sm, t.field, Stroke::new(1.0, t.field_border), StrokeKind::Inside);
    for (i, (s, _, tip)) in SIZES.iter().enumerate() {
        let r = Rect::from_min_size(whole.min + vec2(2.0 + i as f32 * cell.x, 2.0), cell);
        let resp = ui.interact(r, ui.scope_id().with(("hr-swatch-size", i)), Sense::click());
        let on = (current - s).abs() < 0.5;
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, tl!(tip)));
        let ink = if on {
            ui.painter().rect_filled(r, (t.radius_sm - 2.0).max(2.0), t.accent_soft);
            t.accent_text
        } else if resp.hovered() {
            ui.painter().rect_filled(r, (t.radius_sm - 2.0).max(2.0), t.hover);
            t.text
        } else {
            t.icon
        };
        glyph(ui.painter(), r.center(), i, ink);
        if resp.on_hover_text(tl!(tip)).clicked() {
            app.ui.presets_ui.sizes.insert(PANEL.to_string(), *s);
        }
    }
}

/// A 12-point grid of `3 - kind` by `3 - kind` filled squares (kind 2: one square).
fn glyph(p: &egui::Painter, centre: egui::Pos2, kind: usize, ink: Color32) {
    let n = 3usize.saturating_sub(kind).max(1);
    let gap = 1.5;
    let side = 12.0;
    let cell = (side - gap * (n as f32 - 1.0)) / n as f32;
    let origin = centre - vec2(side / 2.0, side / 2.0);
    for y in 0..n {
        for x in 0..n {
            let r = Rect::from_min_size(origin + vec2(x as f32 * (cell + gap), y as f32 * (cell + gap)), vec2(cell, cell));
            p.rect_filled(r, if n == 1 { 2.5 } else { 1.0 }, ink);
        }
    }
}

/// New Swatch: the foreground colour into the open folder (else the first), then renamed in place.
fn new_swatch(app: &mut PhotocraftApp, open: Option<&str>) {
    let p = open.map_or_else(|| json!({}), |g| json!({"group": g}));
    if let Some(r) = run(app, "swatches.add", p) {
        let name = r["name"].as_str().unwrap_or_default().to_string();
        if let Some(g) = r["group"].as_str() {
            app.ui.presets_ui.hr_swatch_open = g.to_string();
        }
        app.ui.presets_ui.selected.insert(PANEL.into(), name.clone());
        app.ui.presets_ui.renaming = Some((PANEL.into(), name.clone(), name));
    }
}

/// New Folder: created, opened and named in place (a client's new colour set).
fn new_folder(app: &mut PhotocraftApp) {
    if let Some(r) = run(app, "swatches.newGroup", json!({"name": "Folder"})) {
        let g = r["group"].as_str().unwrap_or_default().to_string();
        app.ui.presets_ui.hr_swatch_open = g.clone();
        app.ui.presets_ui.renaming = Some((PANEL.into(), format!("group:{g}"), g));
    }
}
