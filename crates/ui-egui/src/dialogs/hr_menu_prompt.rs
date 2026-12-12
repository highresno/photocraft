//! fork(menus-prompts): the look shared by the app's small menu-style prompts (UPSTREAM.md › Save
//! prompt as a menu): the save prompt, the card prompts (`hr_card_prompt`) and Convert to Smart
//! Object's "Where should the effects go?" (`hr_smart_fx_prompt`).
//!
//! A card with a header (a thumbnail or icon, a title and one quiet line), then the answers as
//! menu rows with an icon and their key in a chip at the right end; the default row is filled
//! with the accent. Opened from something under the pointer, the card hangs below it with a
//! notch pointing up at it.

use egui::{Color32, CornerRadius, Id, Pos2, Rect, Sense, Stroke, Vec2, pos2, vec2};

use crate::theme::Tokens;

pub(crate) const PAD: f32 = 6.0;
pub(crate) const ROW_H: f32 = 30.0;
pub(crate) const HEAD_H: f32 = 42.0;
pub(crate) const NOTCH: f32 = 6.0;

/// A row's key, drawn in a chip at its right end.
#[derive(Clone, Copy)]
pub(crate) enum Hint {
    Enter,
    Text(&'static str),
}

/// How a row is filled.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Look {
    /// The default answer: filled with the accent (red when it loses work).
    Primary {
        danger: bool,
    },
    /// Loses work: red on hover.
    Danger,
    Plain,
}

/// The card's frame.
pub(crate) fn frame(t: &Tokens) -> egui::Frame {
    egui::Frame::new()
        .fill(t.card)
        .stroke(Stroke::new(1.0, t.card_border))
        .corner_radius(CornerRadius::same(t.radius_lg.clamp(0.0, 255.0) as u8))
        .inner_margin(PAD)
        .shadow(egui::Shadow { offset: [0, 8], blur: 28, spread: 0, color: Color32::from_black_alpha(110) })
}

/// Where a card `width` wide hangs under `at` (the thing that was clicked), kept on screen.
pub(crate) fn hang_pos(ctx: &egui::Context, at: Pos2, width: f32) -> Pos2 {
    let content = ctx.content_rect();
    let left = (at.x - 24.0).clamp(content.left() + 8.0, (content.right() - width - 8.0).max(content.left() + 8.0));
    pos2(left, at.y + NOTCH + 4.0)
}

/// The notch on top of the card whose content is `inner`, pointing up at `x`.
pub(crate) fn paint_notch(ctx: &egui::Context, layer: egui::LayerId, inner: Rect, x: f32, t: &Tokens) {
    let r = inner.expand(PAD + 1.0);
    let x = x.clamp(r.left() + 16.0, r.right() - 16.0);
    let top = r.top() + 0.5;
    let painter = ctx.layer_painter(layer);
    let stroke = Stroke::new(1.0, t.card_border);
    painter.add(egui::Shape::convex_polygon(vec![pos2(x - NOTCH, top + 0.5), pos2(x, top - NOTCH), pos2(x + NOTCH, top + 0.5)], t.card, Stroke::NONE));
    painter.line_segment([pos2(x - NOTCH, top - 0.5), pos2(x, top - NOTCH - 1.0)], stroke);
    painter.line_segment([pos2(x, top - NOTCH - 1.0), pos2(x + NOTCH, top - 0.5)], stroke);
}

/// The header: `thumb` (a texture and its size in pixels) or `icon` in a small tile, the title
/// and one quiet line under it. Both texts are labels, so they are in the accessibility tree.
pub(crate) fn header(ui: &mut egui::Ui, w: f32, thumb: Option<(egui::TextureId, Vec2)>, icon: Option<&str>, title: &str, subtitle: &str, t: &Tokens) {
    let (head, _) = ui.allocate_exact_size(vec2(w, HEAD_H), Sense::hover());
    let tile = Rect::from_min_size(pos2(head.left() + 8.0, head.center().y - 10.0), vec2(30.0, 20.0));
    let painter = ui.painter().clone();
    painter.rect_filled(tile, CornerRadius::same(3), t.field);
    if let Some((tex, size)) = thumb {
        let s = (tile.width() / size.x.max(1.0)).min(tile.height() / size.y.max(1.0));
        let r = Rect::from_center_size(tile.center(), size * s);
        crate::widgets::checker(&painter, r, 3.0);
        painter.image(tex, r, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
    } else if let Some(icon) = icon {
        crate::icons::paint(ui, tile, icon, 15.0, t.icon);
    }
    let left = tile.right() + 10.0;
    let title_rect = Rect::from_min_max(pos2(left, head.top() + 5.0), pos2(head.right() - 6.0, head.top() + 22.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(title_rect), |ui| {
        ui.add(egui::Label::new(egui::RichText::new(title).font(crate::theme::semibold(13.0)).color(t.text)).truncate().selectable(false));
    });
    let sub_rect = Rect::from_min_max(pos2(left, head.top() + 22.0), pos2(head.right() - 6.0, head.bottom() - 4.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(sub_rect), |ui| {
        ui.add(egui::Label::new(egui::RichText::new(subtitle).size(11.5).color(t.text_faint)).truncate().selectable(false));
    });
}

/// A divider between groups of rows.
pub(crate) fn divider(ui: &mut egui::Ui, w: f32, t: &Tokens) {
    let (r, _) = ui.allocate_exact_size(vec2(w, 9.0), Sense::hover());
    ui.painter().hline(r.x_range().shrink(2.0), r.center().y, Stroke::new(1.0, t.separator));
}

/// A checkbox line between the rows ("Don't show again", "Don't ask again"), indented like the
/// rows' labels' left edge. Returns the checkbox's response.
pub(crate) fn check_row(ui: &mut egui::Ui, value: &mut bool, label: &str) -> egui::Response {
    ui.horizontal(|ui| {
        ui.set_min_height(28.0);
        ui.add_space(10.0);
        ui.spacing_mut().item_spacing.x = 6.0;
        crate::widgets::checkbox(ui, value, label)
    })
    .inner
}

/// One answer row: `icon`, `label` (and an optional quieter `detail` line under it, which makes
/// the row taller), and `hint` on the right. `quiet` dims a primary row while another row has the
/// keyboard focus, so Enter's target stays clear.
#[allow(clippy::too_many_arguments)]
pub(crate) fn row(
    ui: &mut egui::Ui,
    id: Id,
    w: f32,
    icon: &str,
    label: &str,
    detail: Option<&str>,
    hint: Hint,
    look: Look,
    quiet: bool,
    t: &Tokens,
) -> egui::Response {
    let h = if detail.is_some() { 44.0 } else { ROW_H };
    let (r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let resp = ui.interact(r, id, Sense::click());
    let name = match detail {
        Some(d) => format!("{label}. {d}"),
        None => label.to_string(),
    };
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
    let hot = resp.hovered() || resp.has_focus();
    let (fill, ink, sub, chip, chip_ink) = match look {
        Look::Primary { danger } => {
            let base = if danger { t.danger } else { t.accent };
            let fill = if quiet && !resp.hovered() {
                base.gamma_multiply(0.45)
            } else if resp.hovered() {
                base.lerp_to_gamma(Color32::WHITE, 0.1)
            } else {
                base
            };
            (fill, Color32::WHITE, Color32::from_white_alpha(200), Color32::from_white_alpha(46), Color32::WHITE)
        }
        Look::Danger if hot => (t.danger.gamma_multiply(0.12), t.danger, t.text_dim, Color32::from_white_alpha(20), t.text_dim),
        _ if hot => (t.hover, t.text, t.text_dim, Color32::from_white_alpha(20), t.text_dim),
        _ => (Color32::TRANSPARENT, t.text, t.text_dim, Color32::from_white_alpha(20), t.text_dim),
    };
    let painter = ui.painter();
    painter.rect_filled(r, CornerRadius::same(t.radius_sm.clamp(0.0, 255.0) as u8), fill);
    let icon_y = if detail.is_some() { r.top() + 15.0 } else { r.center().y };
    crate::icons::paint(ui, Rect::from_center_size(pos2(r.left() + 16.0, icon_y), Vec2::splat(16.0)), icon, 15.0, ink);
    match detail {
        Some(d) => {
            painter.text(pos2(r.left() + 32.0, r.top() + 15.0), egui::Align2::LEFT_CENTER, label, crate::theme::medium(13.0), ink);
            painter.text(pos2(r.left() + 32.0, r.top() + 31.0), egui::Align2::LEFT_CENTER, d, egui::FontId::proportional(11.5), sub);
        }
        None => {
            painter.text(pos2(r.left() + 32.0, r.center().y), egui::Align2::LEFT_CENTER, label, crate::theme::medium(13.0), ink);
        }
    }
    let chip_row = if detail.is_some() { Rect::from_min_max(r.min, pos2(r.right(), r.top() + 30.0)) } else { r };
    keycap(painter, chip_row, hint, chip, chip_ink);
    resp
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
