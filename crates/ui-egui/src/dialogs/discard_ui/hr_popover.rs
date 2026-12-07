//! fork: the unsaved-changes prompt as a small menu (UPSTREAM.md › Save prompt as a menu).
//!
//! Magnus picked version "A · Menu" from the prototype: the file's thumbnail and the question on
//! top, then the answers as menu rows with their key on the right (Save lit, Save All when several
//! files are left, Don't Save, a divider, Cancel). Opened from a tab's × or the window's ×, it
//! hangs right under the pointer with a notch pointing at it; otherwise it is centred.

use egui::{Color32, CornerRadius, Id, Key, Modifiers, Pos2, Rect, Sense, Stroke, Vec2, pos2, vec2};

use crate::theme::Tokens;

/// The answer picked in the popover.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Pick {
    Save,
    SaveAll,
    Discard,
    Cancel,
}

/// What the popover shows.
pub(super) struct View {
    /// "Save “Untitled-1”?" (or the Revert question).
    pub title: String,
    pub subtitle: String,
    pub reverts: bool,
    /// More than one document is left to ask about: Save All is offered.
    pub offer_all: bool,
    /// Documents left to ask about, this one included.
    pub remaining: usize,
    /// Put keyboard focus on the default answer (each question's first frame).
    pub focus: bool,
    /// Hang under this point (the × that was clicked) instead of centring.
    pub at: Option<Pos2>,
    /// The document's thumbnail and its size in pixels.
    pub thumb: Option<(egui::TextureId, Vec2)>,
}

const WIDTH: f32 = 264.0;
const PAD: f32 = 6.0;
const ROW_H: f32 = 30.0;
const HEAD_H: f32 = 42.0;
const NOTCH: f32 = 6.0;

#[derive(Clone, Copy, PartialEq)]
enum Look {
    /// The default answer: filled with the accent (red for Revert).
    Primary {
        danger: bool,
    },
    /// Loses work: red on hover.
    Danger,
    Plain,
}

#[derive(Clone, Copy)]
enum Hint {
    Enter,
    Text(&'static str),
}

struct Row {
    pick: Pick,
    label: String,
    icon: &'static str,
    hint: Hint,
    look: Look,
    /// A divider is drawn above this row.
    divider: bool,
}

fn rows(v: &View) -> Vec<Row> {
    let row = |pick, label: String, icon, hint, look, divider| Row { pick, label, icon, hint, look, divider };
    if v.reverts {
        return vec![
            row(Pick::Discard, tl!("Revert").to_string(), "rotate-ccw", Hint::Text("R"), Look::Primary { danger: true }, false),
            row(Pick::Cancel, tl!("Cancel").to_string(), "x", Hint::Text("Esc"), Look::Plain, true),
        ];
    }
    let mut v2 = vec![row(Pick::Save, tl!("Save").to_string(), "save", Hint::Enter, Look::Primary { danger: false }, false)];
    if v.offer_all {
        let label = crate::i18n::fmt(tl!("Save All ({n})"), &[("n", &v.remaining.to_string())]);
        v2.push(row(Pick::SaveAll, label, "save-all", Hint::Text("A"), Look::Plain, false));
    }
    v2.push(row(Pick::Discard, tl!("Don't Save").to_string(), "trash", Hint::Text("D"), Look::Danger, false));
    v2.push(row(Pick::Cancel, tl!("Cancel").to_string(), "x", Hint::Text("Esc"), Look::Plain, true));
    v2
}

/// The letter keys, answered bare: S (and Y) Save, D (and N) Don't Save, A Save All, C Cancel;
/// R for Revert. macOS also takes ⌘D for Don't Save, as Photoshop's prompt does (#11282).
/// Enter and Esc are handled by the caller and the modal.
pub(super) fn keys(ctx: &egui::Context, v: &View, mac: bool) -> Option<Pick> {
    let none = Modifiers::NONE;
    ctx.input_mut(|i| {
        if v.reverts {
            if i.consume_key(none, Key::R) {
                return Some(Pick::Discard);
            }
            return i.consume_key(none, Key::C).then_some(Pick::Cancel);
        }
        if i.consume_key(none, Key::S) || i.consume_key(none, Key::Y) {
            Some(Pick::Save)
        } else if i.consume_key(none, Key::D) || i.consume_key(none, Key::N) || (mac && i.consume_key(Modifiers::COMMAND, Key::D)) {
            Some(Pick::Discard)
        } else if v.offer_all && i.consume_key(none, Key::A) {
            Some(Pick::SaveAll)
        } else if i.consume_key(none, Key::C) {
            Some(Pick::Cancel)
        } else {
            None
        }
    })
}

/// Draws the popover. Returns the row clicked (or pressed with Enter/Space while focused) and
/// whether the modal asks to close (Esc or a click outside it: Cancel).
pub(super) fn show(ctx: &egui::Context, v: &View) -> (Option<Pick>, bool) {
    let t = Tokens::get(ctx);
    let id = Id::unique("discard-prompt");
    let content = ctx.content_rect();
    let area = match v.at {
        Some(p) => {
            let left = (p.x - 24.0).clamp(content.left() + 8.0, (content.right() - WIDTH - 8.0).max(content.left() + 8.0));
            egui::Area::new(id)
                .kind(egui::UiKind::Modal)
                .sense(Sense::hover())
                .order(egui::Order::Foreground)
                .interactable(true)
                .fixed_pos(pos2(left, p.y + NOTCH + 4.0))
                .constrain(true)
        }
        None => egui::Modal::default_area(id),
    };
    let frame = egui::Frame::new()
        .fill(t.card)
        .stroke(Stroke::new(1.0, t.card_border))
        .corner_radius(CornerRadius::same(t.radius_lg.clamp(0.0, 255.0) as u8))
        .inner_margin(PAD)
        .shadow(egui::Shadow { offset: [0, 8], blur: 28, spread: 0, color: Color32::from_black_alpha(110) });
    // Hanging under the × it reads as a menu: nothing behind it dims. Centred it dims a little.
    let backdrop = if v.at.is_some() { Color32::TRANSPARENT } else { Color32::from_black_alpha(60) };
    let modal = egui::Modal::new(id).area(area).frame(frame).backdrop_color(backdrop).show(ctx, |ui| body(ui, v, &t));
    let (pick, inner) = modal.inner;
    if let Some(x) = v.at.map(|p| p.x) {
        let r = inner.expand(PAD + 1.0);
        let x = x.clamp(r.left() + 16.0, r.right() - 16.0);
        let top = r.top() + 0.5;
        let tri = vec![pos2(x - NOTCH, top + 0.5), pos2(x, top - NOTCH), pos2(x + NOTCH, top + 0.5)];
        let painter = ctx.layer_painter(modal.response.layer_id);
        let stroke = Stroke::new(1.0, t.card_border);
        painter.line_segment([tri[0], tri[1]], stroke);
        painter.line_segment([tri[1], tri[2]], stroke);
        painter.add(egui::Shape::convex_polygon(tri, t.card, Stroke::NONE));
        painter.line_segment([pos2(x - NOTCH, top - 0.5), pos2(x, top - NOTCH - 1.0)], stroke);
        painter.line_segment([pos2(x, top - NOTCH - 1.0), pos2(x + NOTCH, top - 0.5)], stroke);
    }
    (pick, modal.should_close())
}

/// The header and rows; returns the row picked and the content's rect.
fn body(ui: &mut egui::Ui, v: &View, t: &Tokens) -> (Option<Pick>, Rect) {
    let w = WIDTH - 2.0 * PAD;
    ui.set_width(w);
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    // Header: thumbnail, question, and how many are left.
    let (head, _) = ui.allocate_exact_size(vec2(w, HEAD_H), Sense::hover());
    let thumb = Rect::from_min_size(pos2(head.left() + 8.0, head.center().y - 10.0), vec2(30.0, 20.0));
    let painter = ui.painter().clone();
    painter.rect_filled(thumb, CornerRadius::same(3), t.field);
    if let Some((tex, size)) = v.thumb {
        let s = (thumb.width() / size.x.max(1.0)).min(thumb.height() / size.y.max(1.0));
        let r = Rect::from_center_size(thumb.center(), size * s);
        crate::widgets::checker(&painter, r, 3.0);
        painter.image(tex, r, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
    }
    let text_left = thumb.right() + 10.0;
    let title_rect = Rect::from_min_max(pos2(text_left, head.top() + 5.0), pos2(head.right() - 6.0, head.top() + 22.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(title_rect), |ui| {
        ui.add(egui::Label::new(egui::RichText::new(&v.title).font(crate::theme::semibold(13.0)).color(t.text)).truncate().selectable(false));
    });
    let sub_rect = Rect::from_min_max(pos2(text_left, head.top() + 22.0), pos2(head.right() - 6.0, head.bottom() - 4.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(sub_rect), |ui| {
        ui.add(egui::Label::new(egui::RichText::new(&v.subtitle).size(11.5).color(t.text_faint)).truncate().selectable(false));
    });
    // Rows. Explicit ids, so the default row can tell whether another row has the focus.
    let rows = rows(v);
    let ids: Vec<Id> = (0..rows.len()).map(|i| Id::unique(("discard-prompt-row", i))).collect();
    let focused = ui.memory(|m| m.focused());
    let other_focused = focused.is_some_and(|f| ids.iter().skip(1).any(|&id| id == f));
    let mut pick = None;
    for (row, &id) in rows.iter().zip(&ids) {
        if row.divider {
            let (r, _) = ui.allocate_exact_size(vec2(w, 9.0), Sense::hover());
            painter.hline(r.x_range().shrink(2.0), r.center().y, Stroke::new(1.0, t.separator));
        }
        let (r, _) = ui.allocate_exact_size(vec2(w, ROW_H), Sense::hover());
        let resp = ui.interact(r, id, Sense::click());
        let label = row.label.clone();
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
        if v.focus && matches!(row.look, Look::Primary { .. }) {
            resp.request_focus();
        }
        let hot = resp.hovered() || resp.has_focus();
        let radius = CornerRadius::same(t.radius_sm.clamp(0.0, 255.0) as u8);
        let (fill, ink, chip, chip_ink) = match row.look {
            Look::Primary { danger } => {
                let base = if danger { t.danger } else { t.accent };
                // Quieter while the arrow keys have moved to another row, so Enter's target is clear.
                let fill = if other_focused && !resp.hovered() {
                    base.gamma_multiply(0.45)
                } else if resp.hovered() {
                    base.lerp_to_gamma(Color32::WHITE, 0.1)
                } else {
                    base
                };
                (fill, Color32::WHITE, Color32::from_white_alpha(46), Color32::WHITE)
            }
            Look::Danger if hot => (t.danger.gamma_multiply(0.12), t.danger, Color32::from_white_alpha(20), t.text_dim),
            _ if hot => (t.hover, t.text, Color32::from_white_alpha(20), t.text_dim),
            _ => (Color32::TRANSPARENT, t.text, Color32::from_white_alpha(20), t.text_dim),
        };
        painter.rect_filled(r, radius, fill);
        crate::icons::paint(ui, Rect::from_center_size(pos2(r.left() + 16.0, r.center().y), Vec2::splat(16.0)), row.icon, 15.0, ink);
        painter.text(pos2(r.left() + 32.0, r.center().y), egui::Align2::LEFT_CENTER, &row.label, crate::theme::medium(13.0), ink);
        keycap(&painter, r, row.hint, chip, chip_ink);
        if resp.clicked() {
            pick = Some(row.pick);
        }
    }
    (pick, ui.min_rect())
}

/// The row's key, in a small rounded chip at its right end.
fn keycap(painter: &egui::Painter, row: Rect, hint: Hint, fill: Color32, ink: Color32) {
    let h = 17.0;
    match hint {
        Hint::Text(s) => {
            let galley = painter.layout_no_wrap(s.to_string(), crate::theme::mono(10.5), ink);
            let w = galley.size().x + 10.0;
            let r = Rect::from_min_size(pos2(row.right() - 6.0 - w, row.center().y - h / 2.0), vec2(w, h));
            painter.rect_filled(r, CornerRadius::same(4), fill);
            painter.galley(r.center() - galley.size() / 2.0, galley, ink);
        }
        Hint::Enter => {
            let r = Rect::from_min_size(pos2(row.right() - 6.0 - 22.0, row.center().y - h / 2.0), vec2(22.0, h));
            painter.rect_filled(r, CornerRadius::same(4), fill);
            // ↵ drawn, so it never depends on a font having the glyph.
            let c = r.center();
            let s = Stroke::new(1.2, ink);
            painter.line(vec![pos2(c.x + 4.0, c.y - 4.0), pos2(c.x + 4.0, c.y + 1.5), pos2(c.x - 4.0, c.y + 1.5)], s);
            painter.line(vec![pos2(c.x - 1.5, c.y - 1.0), pos2(c.x - 4.0, c.y + 1.5), pos2(c.x - 1.5, c.y + 4.0)], s);
        }
    }
}
