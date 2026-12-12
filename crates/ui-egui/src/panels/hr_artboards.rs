//! fork(artboards): the Artboards panel, and a Layers panel that shows one artboard at a time
//! (UPSTREAM.md › Artboards panel).
//!
//! In a document with artboards, the Layers panel lists only the layers of the *active artboard*
//! (or, as "Outside Artboards", the top-level layers that are on none), unless its All button is
//! on. The active artboard follows the work: it becomes the artboard of the active layer whenever
//! the active layer changes (a click on the canvas, a new layer, ⌥[ / ⌥], undo, automation), a
//! press with a tool inside another artboard selects that artboard's top layer first, and a click
//! in the Artboards panel picks one. Zooming and panning never change it. Nothing is stored in the
//! document: the active artboard is per-document view state, so PSD files stay as they were.

use egui::{Color32, Rect, Sense, Stroke, pos2, vec2};
use photocraft_doc::{Document, Layer, LayerContent, LayerId};
use serde_json::{Value, json};

use crate::state::Tool;
use crate::theme::Tokens;
use crate::{PhotocraftApp, icons};

/// What the Layers panel shows in a document with artboards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scope {
    /// The layers inside this artboard.
    Board(LayerId),
    /// The top-level layers that are on no artboard.
    Outside,
}

/// The active layer the scope last followed: (engine active-layer change count, layer, the board
/// it was on). The board is part of it so a layer moved onto another board takes the scope along.
#[derive(Clone, Copy, PartialEq)]
struct Seen(u64, Option<LayerId>, Option<LayerId>);

fn scope_id(doc: u64) -> egui::Id {
    egui::Id::unique(("hr-artboard-scope", doc))
}

fn seen_id(doc: u64) -> egui::Id {
    egui::Id::unique(("hr-artboard-scope-seen", doc))
}

fn rename_id() -> egui::Id {
    egui::Id::unique("hr-artboard-rename")
}

/// The scope a layer belongs to: its artboard, or Outside.
fn scope_of(doc: &Document, id: LayerId) -> Scope {
    doc.artboard_of(id).map_or(Scope::Outside, Scope::Board)
}

/// Whether some top-level layer is on no artboard.
fn has_outside(doc: &Document) -> bool {
    doc.layers.iter().any(|l| l.artboard().is_none())
}

fn valid(doc: &Document, s: Scope) -> bool {
    match s {
        Scope::Board(id) => doc.layer(id).and_then(Layer::artboard).is_some() && doc.layers.iter().any(|l| l.id == id),
        Scope::Outside => has_outside(doc),
    }
}

/// The active artboard of the active document, following the active layer. None when the
/// document has no artboards (the Layers panel then works as before).
pub(crate) fn scope(app: &PhotocraftApp, ctx: &egui::Context) -> Option<Scope> {
    let st = app.session.active()?;
    let doc = &st.doc;
    if !doc.has_artboards() {
        return None;
    }
    let key = doc.id.0;
    let now = Seen(app.session.active_layer_changes(), st.active_layer, st.active_layer.and_then(|a| doc.artboard_of(a)));
    let before = ctx.data(|d| d.get_temp::<Seen>(seen_id(key)));
    let mut s = ctx.data(|d| d.get_temp::<Scope>(scope_id(key)));
    if before != Some(now) {
        if let Some(a) = st.active_layer.filter(|a| doc.layer(*a).is_some()) {
            s = Some(scope_of(doc, a));
        }
        ctx.data_mut(|d| d.insert_temp(seen_id(key), now));
    }
    let s = s.filter(|s| valid(doc, *s)).or_else(|| doc.artboards().last().map(|b| Scope::Board(b.0)))?;
    ctx.data_mut(|d| d.insert_temp(scope_id(key), s));
    Some(s)
}

/// What the Layers panel shows: [`scope`], or None with the All button on.
pub(crate) fn layers_scope(app: &PhotocraftApp, ctx: &egui::Context) -> Option<Scope> {
    if app.ui.layers_panel_options.hr_all_artboards {
        return None;
    }
    scope(app, ctx)
}

/// The layer to make active when `s` becomes the active artboard: its top layer, else the
/// artboard itself (Outside: the top layer on no artboard).
fn top_layer(doc: &Document, s: Scope) -> Option<LayerId> {
    match s {
        Scope::Board(id) => match &doc.layer(id)?.content {
            LayerContent::Group(g) => Some(g.children.last().map_or(id, |c| c.id)),
            _ => Some(id),
        },
        Scope::Outside => doc.layers.iter().rev().find(|l| l.artboard().is_none()).map(|l| l.id),
    }
}

/// Make `s` the active artboard and select its top layer.
fn activate(app: &mut PhotocraftApp, ctx: &egui::Context, s: Scope) {
    let Some(st) = app.session.active() else { return };
    let key = st.doc.id.0;
    let already = st.active_layer.is_some_and(|a| scope_of(&st.doc, a) == s);
    let target = top_layer(&st.doc, s);
    ctx.data_mut(|d| d.insert_temp(scope_id(key), s));
    if !already
        && let Some(id) = target
        && let Err(e) = app.run("layer.select", json!({"layer": id.0}))
    {
        app.ui.status = e;
        app.ui.status_error = true;
    }
}

/// Before the Layers panel lists its rows: an active artboard whose group is closed is opened,
/// since its contents are the whole list.
pub(crate) fn prepare_layers(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let Some(Scope::Board(id)) = layers_scope(app, ctx) else { return };
    let closed = app.session.active().and_then(|st| st.doc.layer(id)).is_some_and(|l| matches!(&l.content, LayerContent::Group(g) if !g.expanded));
    if closed {
        // A view change (no history step); a failure just leaves the group closed.
        let _ = app.session.execute("layer.setExpanded", json!({"layer": id.0, "expanded": true}));
    }
}

/// The Layers panel's rows for the active artboard: the contents of the board one level up (the
/// board's own row is the header above them), or the top-level layers on no board.
pub(crate) fn scope_rows<'a>(app: &PhotocraftApp, ctx: &egui::Context, rows: Vec<(usize, &'a Layer)>) -> Vec<(usize, &'a Layer)> {
    let Some(s) = layers_scope(app, ctx) else { return rows };
    let mut top: Option<&Layer> = None;
    rows.into_iter()
        .filter_map(|(depth, l)| {
            if depth == 0 {
                top = Some(l);
            }
            let board = top.and_then(|t| t.artboard().map(|_| t.id));
            match s {
                Scope::Board(id) => (board == Some(id) && depth > 0).then(|| (depth - 1, l)),
                Scope::Outside => board.is_none().then_some((depth, l)),
            }
        })
        .collect()
}

fn scope_name(doc: &Document, s: Scope) -> String {
    match s {
        Scope::Board(id) => doc.layer(id).map(|l| l.name.clone()).unwrap_or_default(),
        Scope::Outside => tl!("Outside Artboards").to_owned(),
    }
}

/// The line above the Layers panel's rows naming the active artboard. A click on it selects the
/// artboard itself (its size and background are in Properties).
pub(crate) fn layers_header(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let Some(s) = layers_scope(app, ui.ctx()) else { return };
    let Some(st) = app.session.active() else { return };
    let t = Tokens::get(ui.ctx());
    let name = scope_name(&st.doc, s);
    // Never selected by a click (it only got highlighted by mistake); a double-click opens
    // Artboard Size for this board.
    let board = match s {
        Scope::Board(id) => st.doc.layer(id).cloned(),
        Scope::Outside => None,
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
    let bg = if resp.hovered() && board.is_some() { t.hover } else { Color32::TRANSPARENT };
    ui.painter().rect_filled(rect, t.radius_sm, bg);
    let icon = Rect::from_center_size(pos2(rect.left() + 14.0, rect.center().y), vec2(14.0, 14.0));
    icons::image(if s == Scope::Outside { "layers" } else { "artboard" }, 14.0, t.accent_text).paint_at(ui, icon);
    ui.painter().text(pos2(rect.left() + 28.0, rect.center().y), egui::Align2::LEFT_CENTER, &name, crate::theme::semibold(12.0), t.text);
    let tip = match s {
        Scope::Board(_) => tl!("Layers shows only this artboard. Double-click to change its size; turn on All to see every artboard."),
        Scope::Outside => tl!("Layers shows the layers that are on no artboard. Turn on All to see every artboard."),
    };
    let resp = resp.on_hover_text(tip);
    if resp.double_clicked()
        && let Some(board) = board
    {
        let ctx = ui.ctx().clone();
        for (id, p) in size_dialog_actions(&board) {
            let r = if p.is_null() { crate::menus::invoke(app, &ctx, &id, json!({})) } else { app.run(&id, p) };
            if let Err(e) = r {
                app.ui.status = e;
                app.ui.status_error = true;
                break;
            }
        }
    }
    ui.add_space(2.0);
}

/// Commands that open Image › Artboard Size for `board`: make it the active artboard (by selecting
/// its top layer, so the board row itself doesn't get selected), then open the dialog (`Null`
/// params = the menu item, which shows the dialog).
pub(crate) fn size_dialog_actions(board: &Layer) -> Vec<(String, Value)> {
    let target = board.children().and_then(|c| c.last()).map_or(board.id, |c| c.id);
    vec![("layer.select".into(), json!({"layer": target.0})), ("image.canvasSize".into(), Value::Null)]
}

/// Width the All button takes beside Opacity and Fill (0 when the document has no artboards).
pub(crate) fn all_button_width(app: &PhotocraftApp) -> f32 {
    if app.session.active().is_some_and(|st| st.doc.has_artboards()) { 30.0 } else { 0.0 }
}

/// The All button in the Layers header line, beside the view button: every artboard's layers instead of the active one's.
pub(crate) fn all_button(app: &mut PhotocraftApp, ui: &mut egui::Ui, side: f32) {
    // fork(artboards): drawn like the Finder's fold button above it, same size and box (UPSTREAM.md › Layers header grid).
    let t = crate::theme::Tokens::get(ui.ctx());
    let on = app.ui.layers_panel_options.hr_all_artboards;
    let tip = tl!("All Artboards: show the layers of every artboard");
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::click());
    if on {
        ui.painter().rect_filled(rect, t.radius_sm, t.accent_soft);
        ui.painter().rect_stroke(rect, t.radius_sm, egui::Stroke::new(1.0, t.accent_border), egui::StrokeKind::Inside);
    } else {
        super::hr_layers_finder::field_box(ui, &t, rect, resp.hovered());
    }
    let tint = if on { t.accent_text } else if resp.hovered() { t.text } else { t.text_dim };
    icons::paint(ui, rect, "grid-2x2", (side * 0.52).round(), tint);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), on, tip));
    if resp.on_hover_text(tip).clicked() {
        app.ui.layers_panel_options.hr_all_artboards = !on;
    }
}

/// A press with a tool inside an artboard other than the active layer's selects that artboard's
/// top layer before the tool acts, so the work goes there and Layers shows it. The Move and
/// Artboard tools pick their own layer; the view and sampling tools never change it.
pub(crate) fn canvas_press(app: &mut PhotocraftApp, ctx: &egui::Context, response: &egui::Response, xf: &crate::canvas::ViewXform, rect: Rect, tool: Tool) {
    if matches!(
        tool,
        Tool::Move
            | Tool::Artboard
            | Tool::Hand
            | Tool::Zoom
            | Tool::RotateView
            | Tool::Eyedropper
            | Tool::ColorSampler
            | Tool::SwatchPicker
            | Tool::StylePicker
            | Tool::Ruler
    ) {
        return;
    }
    if !response.is_pointer_button_down_on() || !ctx.input(|i| i.pointer.primary_pressed()) {
        return;
    }
    let Some(p) = ctx.input(|i| i.pointer.press_origin()).filter(|p| rect.contains(*p)) else { return };
    let Some(st) = app.session.active() else { return };
    let doc = &st.doc;
    if !doc.has_artboards() {
        return;
    }
    let [x, y] = xf.to_doc(p);
    if !x.is_finite() || !y.is_finite() {
        return;
    }
    let (x, y) = (x.floor() as i32, y.floor() as i32);
    let Some(board) = doc.artboards().into_iter().rev().find(|b| b.2.rect.contains(x, y)).map(|b| b.0) else { return };
    if st.active_layer.is_some_and(|a| scope_of(doc, a) == Scope::Board(board)) {
        return;
    }
    activate(app, ctx, Scope::Board(board));
}

/// Fit artboard `id` in the canvas (View › Fit Artboard on Screen, for any artboard).
fn fit(app: &mut PhotocraftApp, id: LayerId) {
    let Some(i) = app.session.active_index() else { return };
    let Some(st) = app.session.active() else { return };
    let Some(b) = st.doc.layer(id).and_then(Layer::artboard).map(|a| a.rect) else { return };
    let size = [st.doc.size.width, st.doc.size.height];
    let area = app.last_canvas_rect.size();
    let area = if area.x > 50.0 { area } else { vec2(1200.0, 800.0) };
    let ppp = app.canvas_ppp();
    let animated = app.session.prefs().general.animated_zoom;
    let Some(v) = app.ui.views.get_mut(i) else { return };
    v.zoom = ((area.x - 60.0) / b.width().max(1) as f32).min((area.y - 80.0) / b.height().max(1) as f32) * ppp;
    v.zoom = crate::zoom_levels::clamp(v.zoom, size);
    v.center = [((f64::from(b.x0) + f64::from(b.x1)) / 2.0) as f32, ((f64::from(b.y0) + f64::from(b.y1)) / 2.0) as f32];
    v.fit_pending = false;
    v.request_zoom_animation(animated);
    v.zoom_anchor = None;
}

fn report(app: &mut PhotocraftApp, r: Result<Value, String>) {
    if let Err(e) = r {
        app.ui.status = e;
        app.ui.status_error = true;
    }
}

/// One row of the Artboards panel.
struct Row {
    scope: Scope,
    name: String,
    size: String,
    layers: usize,
    background: Option<Color32>,
    aspect: f32,
}

fn rows(doc: &Document) -> Vec<Row> {
    let mut out: Vec<Row> = doc
        .artboards()
        .into_iter()
        .rev()
        .map(|(id, name, a)| {
            let layers = match doc.layer(id).map(|l| &l.content) {
                Some(LayerContent::Group(g)) => g.children.len(),
                _ => 0,
            };
            let background = a
                .background
                .rgba()
                .map(|[r, g, b, al]| Color32::from_rgba_unmultiplied((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8, (al * 255.0) as u8));
            Row {
                scope: Scope::Board(id),
                name: name.to_owned(),
                size: format!("{} × {}", a.rect.width(), a.rect.height()),
                layers,
                background,
                aspect: a.rect.width().max(1) as f32 / a.rect.height().max(1) as f32,
            }
        })
        .collect();
    if has_outside(doc) {
        let layers = doc.layers.iter().filter(|l| l.artboard().is_none()).count();
        out.push(Row { scope: Scope::Outside, name: tl!("Outside Artboards").to_owned(), size: String::new(), layers, background: None, aspect: 0.0 });
    }
    out
}

/// Window › Artboards.
pub(crate) fn panel(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let t = Tokens::get(ui.ctx());
    let ctx = ui.ctx().clone();
    let Some(st) = app.session.active() else {
        ui.label(egui::RichText::new(tl!("No document")).color(t.text_dim));
        return;
    };
    if !st.doc.has_artboards() {
        ui.add_space(6.0);
        ui.label(egui::RichText::new(tl!("This document has no artboards.")).color(t.text_dim));
        ui.add_space(6.0);
        if ui.button(tl!("New Artboard…")).clicked() {
            let r = crate::menus::invoke(app, &ctx, "layer.new.artboard", json!({}));
            report(app, r);
        }
        return;
    }
    let rows = rows(&st.doc);
    let current = scope(app, &ctx);
    let mut renaming = ctx.data(|d| d.get_temp::<(u64, String)>(rename_id()));
    let footer = crate::widgets::footer_height(ui) + ui.spacing().item_spacing.y;
    let list_h = (ui.available_height() - footer).max(60.0);
    let mut clicked: Option<Scope> = None;
    let mut zoom: Option<LayerId> = None;
    let mut command: Option<(&'static str, Value)> = None;
    // fork(artboards): the list fills the panel so + and trash sit at its bottom.
    egui::ScrollArea::vertical()
        .id_salt("hr-artboards")
        .max_height(list_h)
        .min_scrolled_height(list_h)
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
        .show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for r in &rows {
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
            let on = current == Some(r.scope);
            let bg = if on {
                t.accent_soft
            } else if resp.hovered() {
                t.hover
            } else {
                Color32::TRANSPARENT
            };
            ui.painter().rect_filled(rect, 0.0, bg);
            if on {
                ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(3.0, rect.height())), 0.0, t.accent);
            }
            ui.painter().line_segment([pos2(rect.left(), rect.bottom() - 0.5), pos2(rect.right(), rect.bottom() - 0.5)], Stroke::new(1.0, t.separator));
            // Thumbnail: the board's shape in its background colour.
            let tb = Rect::from_center_size(pos2(rect.left() + 24.0, rect.center().y), vec2(28.0, 28.0));
            if r.aspect > 0.0 {
                let (w, h) = if r.aspect >= 1.0 { (26.0, 26.0 / r.aspect) } else { (26.0 * r.aspect, 26.0) };
                let b = Rect::from_center_size(tb.center(), vec2(w.max(3.0), h.max(3.0)));
                ui.painter().rect_filled(b, 1.0, r.background.unwrap_or(t.field));
                ui.painter().rect_stroke(b, 1.0, Stroke::new(1.0, t.field_border), egui::StrokeKind::Outside);
            } else {
                icons::image("layers", 16.0, t.icon).paint_at(ui, Rect::from_center_size(tb.center(), vec2(16.0, 16.0)));
            }
            let x = rect.left() + 46.0;
            let editing = match (r.scope, renaming.as_mut()) {
                (Scope::Board(id), Some((rid, text))) if *rid == id.0 => Some((id, text)),
                _ => None,
            };
            if let Some((id, text)) = editing {
                let er = Rect::from_min_max(pos2(x, rect.top() + 8.0), pos2(rect.right() - 8.0, rect.bottom() - 8.0));
                let edit = ui.put(er, egui::TextEdit::singleline(text).id(egui::Id::unique(("hr-artboard-rename-field", id.0))));
                if !edit.has_focus() && !edit.lost_focus() {
                    edit.request_focus();
                }
                if edit.lost_focus() {
                    if !ui.input(|i| i.key_pressed(egui::Key::Escape)) && !text.trim().is_empty() {
                        command = Some(("layer.renameLayer", json!({"layer": id.0, "name": text.trim()})));
                    }
                    ctx.data_mut(|d| d.remove::<(u64, String)>(rename_id()));
                } else {
                    // fork(artboards): keep what was typed for the next frame (it was lost before, so a
                    // rename never stuck).
                    let typed = (id.0, text.clone());
                    ctx.data_mut(|d| d.insert_temp(rename_id(), typed));
                }
            } else {
                let name_y = if r.size.is_empty() { rect.center().y } else { rect.center().y - 7.0 };
                ui.painter().text(pos2(x, name_y), egui::Align2::LEFT_CENTER, &r.name, crate::theme::semibold(12.0), t.text);
                if !r.size.is_empty() {
                    ui.painter().text(pos2(x, rect.center().y + 8.0), egui::Align2::LEFT_CENTER, &r.size, egui::FontId::proportional(11.0), t.text_dim);
                }
                let count = format!("{}", r.layers);
                ui.painter().text(pos2(rect.right() - 10.0, rect.center().y), egui::Align2::RIGHT_CENTER, count, egui::FontId::proportional(11.0), t.text_dim);
            }
            let resp = resp.on_hover_text(tl!("Click to show its layers. Double-click to zoom to it."));
            if resp.double_clicked()
                && let Scope::Board(id) = r.scope
            {
                zoom = Some(id);
            } else if resp.clicked() {
                clicked = Some(r.scope);
            }
            // fork(artboards): a middle-click deletes the board with its layers, as a middle-click deletes a
            // layer in Layers (UPSTREAM.md › The active artboard is the canvas). The last stays.
            if let Scope::Board(id) = r.scope
                && crate::input::hr_layers_delete::middle_clicked(&resp)
                && app.session.active().is_some_and(|st| st.doc.artboards().len() > 1)
            {
                command = Some(("layer.artboard.delete", json!({"layer": id.0})));
            }
            if let Scope::Board(id) = r.scope {
                resp.context_menu(|ui| {
                    if ui.button(tl!("Zoom to Artboard")).clicked() {
                        zoom = Some(id);
                        ui.close();
                    }
                    if ui.button(tl!("Rename")).clicked() {
                        ctx.data_mut(|d| d.insert_temp(rename_id(), (id.0, r.name.clone())));
                        ui.close();
                    }
                    if ui.button(tl!("Duplicate")).clicked() {
                        command = Some(("layer.artboard.addBeside", json!({"layer": id.0, "duplicate": true})));
                        ui.close();
                    }
                    if ui.button(tl!("Add Artboard Beside")).clicked() {
                        command = Some(("layer.artboard.addBeside", crate::tools::artboard_tool::bar::with_background(app, json!({"layer": id.0}))));
                        ui.close();
                    }
                    ui.separator();
                    if ui.button(tl!("Delete")).clicked() {
                        command = Some(("layer.artboard.delete", json!({"layer": id.0})));
                        ui.close();
                    }
                });
            }
        }
    });
    if let Some(s) = clicked {
        activate(app, &ctx, s);
    }
    if let Some(id) = zoom {
        activate(app, &ctx, Scope::Board(id));
        fit(app, id);
    }
    if let Some((id, p)) = command {
        let r = app.run(id, p);
        report(app, r);
    }
    footer_row(app, ui, current);
}

fn footer_row(app: &mut PhotocraftApp, ui: &mut egui::Ui, current: Option<Scope>) {
    let board = match current {
        Some(Scope::Board(id)) => Some(id),
        _ => None,
    };
    // fork(artboards): the same footer bar as Layers, so it sits fully at the panel's bottom.
    crate::widgets::panel_footer(ui, |ui| {
        // fork(artboards): the last artboard stays (UPSTREAM.md › Illustrator-style artboards).
        let can_delete = board.is_some() && app.session.active().is_some_and(|st| st.doc.artboards().len() > 1);
        if ui.add_enabled_ui(can_delete, |ui| icons::button(ui, "trash", 24.0, false, tl!("Delete Artboard"))).inner.clicked()
            && let Some(id) = board
        {
            let r = app.run("layer.artboard.delete", json!({"layer": id.0}));
            report(app, r);
        }
        if icons::button(ui, "plus", 24.0, false, tl!("New Artboard beside the active one")).clicked() {
            let r = match board {
                Some(id) => app.run("layer.artboard.addBeside", crate::tools::artboard_tool::bar::with_background(app, json!({"layer": id.0}))),
                None => {
                    let ctx = ui.ctx().clone();
                    crate::menus::invoke(app, &ctx, "layer.new.artboard", json!({}))
                }
            };
            report(app, r);
        }
        // fork(artboards): UPSTREAM.md › Edit Artboards toggle
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| crate::tools::hr_edit_artboards::footer_button(app, ui));
    });
}

/// How many Smart Object layers in `doc` share `sm`'s contents (editing one changes them all).
pub(crate) fn linked_count(doc: &Document, sm: &photocraft_doc::SmartObject) -> usize {
    doc.walk().into_iter().filter(|(_, _, l)| matches!(&l.content, LayerContent::Smart(o) if o.contents_id == sm.contents_id)).count()
}

/// The layer menu's Duplicate to Artboard submenu: a copy of the layer (or the selected layers)
/// in another artboard, at the same place on that board. Smart Object copies stay linked.
pub(crate) fn duplicate_to_menu(ui: &mut egui::Ui, doc: &Document, l: &Layer, on_set: bool, actions: &mut Vec<(String, Value)>) {
    let boards = doc.artboards();
    if boards.len() < 2 || l.artboard().is_some() {
        return;
    }
    let from = doc.artboard_of(l.id);
    let origin = from.and_then(|id| doc.layer(id)).and_then(Layer::artboard).map(|a| (a.rect.x0, a.rect.y0));
    ui.separator();
    ui.menu_button(tl!("Duplicate to Artboard"), |ui| {
        for (id, name, a) in boards.iter().rev() {
            if Some(*id) == from {
                continue;
            }
            if ui.button(*name).clicked() {
                let mut p = if on_set { json!({}) } else { json!({"layer": l.id.0}) };
                p["target"] = json!(id.0);
                p["position"] = json!("into");
                p["copy"] = json!(true);
                actions.push(("layer.moveTo".into(), p));
                // The copies are the selection now: move them onto the new board's same spot.
                if let Some((x0, y0)) = origin {
                    let dx = i64::from(a.rect.x0) - i64::from(x0);
                    let dy = i64::from(a.rect.y0) - i64::from(y0);
                    if (dx != 0 || dy != 0) && i32::try_from(dx).is_ok() && i32::try_from(dy).is_ok() {
                        actions.push(("layer.translate".into(), json!({"dx": dx, "dy": dy})));
                    }
                }
                ui.close();
            }
        }
    });
}
