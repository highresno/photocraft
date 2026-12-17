//! fork(toolbar): the tool list (UPSTREAM.md › Tool list). Its key (Q by default, Edit › Keyboard
//! Shortcuts › Tool List) opens every tool of both modes in one popover centred on the canvas,
//! grouped as the toolbars group them (`hr_vector_toolbar::every_tool`): icon, name and key, in
//! as few balanced columns as fit. Click a tool, or type to find one and pick with the arrows and
//! Enter. Holding the key, pointing at a tool and letting go picks it too. Esc, the key again or
//! a click outside closes it.

use egui::{Align2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2, pos2, vec2};

use crate::PhotocraftApp;
use crate::state::Tool;
use crate::theme::Tokens;

/// The command whose key opens the list.
pub const COMMAND: &str = "tools.hrToolList";
/// Its default key, also in `shell_commands.rs`.
const DEFAULT_KEY: &str = "Q";

const ROW: f32 = 22.0;
const HEAD: f32 = 20.0;
/// Space a group's dividing line takes above it.
const GROUP_GAP: f32 = 5.0;
const COL_GAP: f32 = 15.0;
const ICON: f32 = 16.0;
const MAX_COLS: usize = 6;
const FIELD_H: f32 = 26.0;
/// A key held longer than this, then let go over a tool, picks it; a shorter tap leaves the list open.
const TAP_SECONDS: f64 = 0.25;

#[derive(Clone, Debug, Default)]
struct List {
    opened_at: f64,
    /// The key that opened it is still down.
    held: bool,
    query: String,
    /// The row picked by the arrows or by typing: an index into the tools in list order.
    sel: Option<usize>,
    /// The field has been given the keyboard.
    focused: bool,
}

fn id() -> egui::Id {
    egui::Id::unique("hr-tool-list")
}

fn get(ctx: &egui::Context) -> Option<List> {
    ctx.data(|d| d.get_temp::<Option<List>>(id())).flatten()
}

fn put(ctx: &egui::Context, l: Option<List>) {
    ctx.data_mut(|d| d.insert_temp(id(), l));
}

fn key(app: &PhotocraftApp) -> Option<egui::KeyboardShortcut> {
    crate::shortcuts::parse(app.session.prefs().shortcut(COMMAND, Some(DEFAULT_KEY))?)
}

/// The command: the key went down. Opens the list, or closes an open one.
pub fn invoke(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let _ = app;
    if let Some(l) = get(ctx) {
        // Auto-repeat of the held key keeps it open.
        if !l.held {
            put(ctx, None);
        }
        return;
    }
    let now = ctx.input(|i| i.time);
    put(ctx, Some(List { opened_at: now, held: true, ..Default::default() }));
}

/// A tool's name in the list: the toolbar's name without the word "Tool" (every row is one).
fn short_name(tool: Tool) -> String {
    let full = tl!(tool.label());
    full.strip_suffix(" Tool").unwrap_or(full).to_string()
}

fn matches(query: &str, name: &str, key: Option<&str>) -> bool {
    let q = query.trim().to_lowercase();
    q.is_empty() || name.to_lowercase().contains(&q) || key.is_some_and(|k| k.to_lowercase() == q)
}

/// One tool's place in the list.
struct Row {
    tool: Tool,
    name: String,
    key: Option<String>,
    rect: Rect,
    hit: bool,
}

/// One column's contents: section headings (text, rect) and group lines (y) beside the rows.
#[derive(Default)]
struct Layout {
    rows: Vec<Row>,
    heads: Vec<(&'static str, Rect)>,
    lines: Vec<(f32, f32, f32)>,
    size: Vec2,
}

/// Lays every tool out in `origin`-relative columns: groups in order, split into columns so the
/// tallest is as short as possible, a group never split.
fn layout(app: &PhotocraftApp, ui: &egui::Ui, query: &str, max_w: f32) -> Layout {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let mut blocks: Vec<(Option<&'static str>, Vec<(Tool, String, Option<String>)>)> = Vec::new();
    let mut name_w: f32 = 0.0;
    for (section, groups) in crate::panels::hr_vector_toolbar::every_tool() {
        for (gi, group) in groups.into_iter().enumerate() {
            let tools: Vec<(Tool, String, Option<String>)> = group
                .into_iter()
                .map(|tool| {
                    let name = short_name(tool);
                    name_w = name_w.max(ui.painter().layout_no_wrap(name.clone(), font.clone(), Color32::WHITE).size().x);
                    let key = crate::tool_shortcuts::shortcut(app, tool).map(|k| crate::shortcuts::pretty(&k));
                    (tool, name, key)
                })
                .collect();
            blocks.push(((gi == 0).then_some(section), tools));
        }
    }
    let col_w = 4.0 + ICON + 6.0 + name_w + 10.0 + 22.0 + 4.0;
    let height = |b: &(Option<&str>, Vec<(Tool, String, Option<String>)>)| b.1.len() as f32 * ROW + if b.0.is_some() { HEAD } else { GROUP_GAP };
    let fit = (((max_w + COL_GAP) / (col_w + COL_GAP)).floor() as usize).clamp(1, MAX_COLS);
    // The shortest column height that holds every block in `fit` columns.
    let fits = |cap: f32| {
        let (mut cols, mut acc) = (1usize, 0.0f32);
        for b in &blocks {
            let h = height(b);
            if acc > 0.0 && acc + h > cap {
                cols += 1;
                acc = 0.0;
            }
            acc += h;
        }
        cols <= fit
    };
    let mut lo = blocks.iter().map(height).fold(0.0f32, f32::max);
    let mut hi = blocks.iter().map(height).sum::<f32>().max(lo);
    while hi - lo > 1.0 {
        let mid = (lo + hi) / 2.0;
        if fits(mid) { hi = mid } else { lo = mid }
    }
    let mut out = Layout::default();
    let (mut col, mut y, mut tallest) = (0usize, 0.0f32, 0.0f32);
    for b in &blocks {
        let h = height(b);
        if y > 0.0 && y + h > hi + 0.5 {
            col += 1;
            y = 0.0;
        }
        let x = col as f32 * (col_w + COL_GAP);
        match b.0 {
            Some(head) => {
                let top = if y > 0.0 { y + 4.0 } else { y };
                out.heads.push((head, Rect::from_min_size(pos2(x + 4.0, top), vec2(col_w - 4.0, HEAD - 4.0))));
                y += HEAD;
            }
            None => {
                out.lines.push((x, x + col_w, y + GROUP_GAP / 2.0));
                y += GROUP_GAP;
            }
        }
        for (tool, name, key) in &b.1 {
            let hit = matches(query, name, key.as_deref());
            out.rows.push(Row { tool: *tool, name: name.clone(), key: key.clone(), rect: Rect::from_min_size(pos2(x, y), vec2(col_w, ROW)), hit });
            y += ROW;
        }
        tallest = tallest.max(y);
    }
    out.size = vec2((col + 1) as f32 * col_w + col as f32 * COL_GAP, tallest);
    out
}

/// The nearest matching row from `from` in the arrow's direction.
fn step(rows: &[Row], from: usize, dx: f32, dy: f32) -> Option<usize> {
    let me = rows.get(from)?.rect.center();
    rows.iter()
        .enumerate()
        .filter(|(i, r)| *i != from && r.hit)
        .filter_map(|(i, r)| {
            let d = r.rect.center() - me;
            let ahead = if dx != 0.0 { d.x * dx > 20.0 } else { d.y * dy > 4.0 };
            let cost = if dx != 0.0 { d.x.abs() + d.y.abs() * 3.0 } else { d.y.abs() + d.x.abs() * 3.0 };
            ahead.then_some((i, cost))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// Removes this frame's presses of the list's own key (and the letter they type), so the field
/// never types it; returns whether there was a fresh press.
fn take_key(ctx: &egui::Context, sc: Option<egui::KeyboardShortcut>) -> bool {
    let Some(sc) = sc else { return false };
    let letter = sc.logical_key.name().to_lowercase();
    ctx.input_mut(|i| {
        let mut fresh = false;
        i.events.retain(|e| match e {
            egui::Event::Key { key, pressed, repeat, modifiers, .. } if *key == sc.logical_key && modifiers.matches_logically(sc.modifiers) => {
                fresh |= *pressed && !*repeat;
                false
            }
            egui::Event::Text(t) => t.to_lowercase() != letter,
            _ => true,
        });
        fresh
    })
}

/// Run every frame: show the list when open.
pub fn show(app: &mut PhotocraftApp, ctx: &egui::Context) {
    // The toolbar's chips keep the Fill and Stroke chips in step; without the toolbar, do it here.
    if !crate::panels::hr_vector_toolbar::show_toolbar(app) || app.ui.panels.hr_focus {
        crate::hr_shape_paint::sync(app, ctx);
    }
    let Some(mut l) = get(ctx) else { return };
    let now = ctx.input(|i| i.time);
    let sc = key(app);
    let key_down = sc.is_some_and(|sc| ctx.input(|i| i.key_down(sc.logical_key)));
    // While the key is held, or with nothing typed yet, the key belongs to the list, not the field.
    let pressed_again = if l.held || l.query.is_empty() { take_key(ctx, sc) } else { false };
    if pressed_again && !l.held {
        put(ctx, None);
        return;
    }
    if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        put(ctx, None);
        return;
    }
    let t = Tokens::get(ctx);
    let screen = ctx.content_rect();
    let canvas = Some(app.last_canvas_rect).filter(|r| r.width() > 200.0 && r.height() > 150.0 && screen.intersects(*r)).unwrap_or(screen);
    let pad = crate::dialogs::hr_menu_prompt::PAD;
    let mut pick: Option<Tool> = None;
    let mut close = false;
    egui::Area::new(id().with("area")).order(egui::Order::Foreground).fixed_pos(screen.min).interactable(true).show(ctx, |ui| {
        // Covers the window: a click outside the list closes it and reaches nothing else. The
        // list's own widgets come later in the same layer, so they win over it.
        let cover = ui.interact(screen, id().with("cover"), Sense::click());
        let lay = layout(app, ui, &l.query, (canvas.width() - 40.0).max(200.0));
        let width = lay.size.x + 2.0 * pad;
        let height = FIELD_H + 8.0 + lay.size.y + 2.0 * pad;
        let mut origin = canvas.center() - vec2(width, height) / 2.0;
        origin.x = origin.x.clamp(screen.left() + 8.0, (screen.right() - width - 8.0).max(screen.left() + 8.0));
        origin.y = origin.y.clamp(screen.top() + 8.0, (screen.bottom() - height - 8.0).max(screen.top() + 8.0));
        let body = origin + vec2(pad, pad + FIELD_H + 8.0);
        // Arrows and Enter.
        let (left, right, up, down, enter) = ctx.input_mut(|i| {
            let mut k = |key| i.consume_key(egui::Modifiers::NONE, key);
            (k(egui::Key::ArrowLeft), k(egui::Key::ArrowRight), k(egui::Key::ArrowUp), k(egui::Key::ArrowDown), k(egui::Key::Enter))
        });
        let current = lay.rows.iter().position(|r| r.tool == app.ui.tool);
        for (go, dx, dy) in [(left, -1.0, 0.0), (right, 1.0, 0.0), (up, 0.0, -1.0), (down, 0.0, 1.0)] {
            if go {
                let from = l.sel.or(current).or_else(|| lay.rows.iter().position(|r| r.hit)).unwrap_or(0);
                l.sel = step(&lay.rows, from, dx, dy).or(Some(from));
            }
        }
        if enter {
            pick = l
                .sel
                .filter(|i| lay.rows.get(*i).is_some_and(|r| r.hit))
                .or_else(|| lay.rows.iter().position(|r| r.hit))
                .and_then(|i| lay.rows.get(i))
                .map(|r| r.tool);
        }
        let frame_rect = Rect::from_min_size(origin, vec2(width, height));
        ui.scope_builder(egui::UiBuilder::new().max_rect(frame_rect), |ui| {
            crate::dialogs::hr_menu_prompt::frame(&t).inner_margin(pad).show(ui, |ui| {
                ui.set_width(lay.size.x);
                ui.set_height(FIELD_H + 8.0 + lay.size.y);
                // The search field across the top, focused on opening.
                let field_rect = Rect::from_min_size(origin + vec2(pad, pad), vec2(lay.size.x, FIELD_H));
                let before = l.query.clone();
                let field = ui.put(
                    field_rect,
                    egui::TextEdit::singleline(&mut l.query).id(id().with("field")).hint_text(tl!("Type to find a tool")).align(egui::Align2::LEFT_CENTER),
                );
                if !l.focused {
                    field.request_focus();
                    l.focused = true;
                }
                if l.query != before {
                    l.sel = layout_first_hit(&lay.rows, &l.query);
                }
                let p = ui.painter().clone();
                for (head, r) in &lay.heads {
                    p.text(r.left_center() + (body - Pos2::ZERO), Align2::LEFT_CENTER, tl!(head), crate::theme::semibold(11.0), t.accent_text);
                }
                for &(x1, x2, y) in &lay.lines {
                    p.hline((body.x + x1 + 4.0)..=(body.x + x2 - 4.0), body.y + y, Stroke::new(1.0, t.separator));
                }
                let font = egui::TextStyle::Body.resolve(ui.style());
                let mut hovered = None;
                for (i, row) in lay.rows.iter().enumerate() {
                    let r = row.rect.translate(body - Pos2::ZERO);
                    let resp = ui.interact(r, id().with(("row", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                    let on = row.tool == app.ui.tool;
                    if resp.hovered() {
                        hovered = Some(row.tool);
                    }
                    if on {
                        p.rect(r, t.radius_sm, t.accent_soft, Stroke::new(1.0, t.accent_border), StrokeKind::Inside);
                    } else if resp.hovered() {
                        p.rect_filled(r, t.radius_sm, t.hover);
                    }
                    if l.sel == Some(i) && !on {
                        p.rect_stroke(r, t.radius_sm, Stroke::new(1.0, t.text_faint), StrokeKind::Inside);
                    }
                    let fade = |c: Color32| if row.hit { c } else { c.gamma_multiply(0.3) };
                    let icon = Rect::from_center_size(pos2(r.left() + 4.0 + ICON / 2.0, r.center().y), Vec2::splat(ICON + 2.0));
                    crate::icons::paint_tool(ui, icon, crate::icons::tool_icon(row.tool), ICON, fade(if on { t.text } else { t.icon }));
                    let name_end = if let Some(k) = &row.key {
                        let g = p.layout_no_wrap(k.clone(), egui::FontId::proportional(10.5), fade(t.text_dim));
                        let cap = Rect::from_min_max(
                            pos2(r.right() - 4.0 - (g.size().x + 8.0).max(17.0), r.center().y - 8.5),
                            pos2(r.right() - 4.0, r.center().y + 8.5),
                        );
                        p.rect_stroke(cap, t.radius_sm, Stroke::new(1.0, fade(t.field_border)), StrokeKind::Inside);
                        p.galley(cap.center() - g.size() / 2.0, g, t.text_dim);
                        cap.left() - 4.0
                    } else {
                        r.right() - 4.0
                    };
                    let name = p.layout_no_wrap(row.name.clone(), font.clone(), fade(if on { t.accent_text } else { t.text }));
                    let clip = p.with_clip_rect(Rect::from_min_max(r.min, pos2(name_end, r.max.y)));
                    clip.galley(pos2(icon.right() + 6.0, r.center().y - name.size().y / 2.0), name, t.text);
                    let label = row.name.clone();
                    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &label));
                    let resp = resp.on_hover_text(tl!(row.tool.label()));
                    if resp.clicked() {
                        pick = Some(row.tool);
                    }
                }
                // The key came up after a hold: pick the tool under the pointer.
                if l.held && !key_down {
                    l.held = false;
                    if now - l.opened_at >= TAP_SECONDS && hovered.is_some() {
                        pick = hovered;
                    }
                }
            });
        });
        let outside = ctx.input(|i| i.pointer.interact_pos()).is_none_or(|p| !frame_rect.contains(p));
        if (cover.clicked() || cover.secondary_clicked()) && outside {
            close = true;
        }
        cover.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Dialog, true, tl!("Tool List")));
    });
    if let Some(tool) = pick {
        crate::tool_memory::select(app, tool);
        close = true;
    }
    put(ctx, if close { None } else { Some(l) });
}

/// The first matching row for a new search, none when nothing is typed.
fn layout_first_hit(rows: &[Row], query: &str) -> Option<usize> {
    if query.trim().is_empty() {
        return None;
    }
    rows.iter().position(|r| matches(query, &r.name, r.key.as_deref()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_by_name_part_or_key() {
        assert!(matches("bru", "Brush", Some("B")));
        assert!(matches("b", "Pencil", Some("B")));
        assert!(!matches("lasso", "Brush", Some("B")));
        assert!(matches("  ", "Brush", None));
    }

    #[test]
    fn every_tool_is_listed_once() {
        let all: Vec<Tool> = crate::panels::hr_vector_toolbar::every_tool().into_iter().flat_map(|(_, g)| g.into_iter().flatten()).collect();
        for tool in &all {
            assert_eq!(all.iter().filter(|t| *t == tool).count(), 1, "{tool:?}");
        }
        for sections in [crate::panels::toolbar::TOOL_SECTIONS, crate::panels::hr_vector_toolbar::VECTOR_SECTIONS] {
            for tool in sections.iter().flat_map(|s| s.iter()).flat_map(|g| g.iter()) {
                assert!(all.contains(tool), "{tool:?} missing");
            }
        }
    }
}
