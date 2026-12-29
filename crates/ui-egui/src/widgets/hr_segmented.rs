//! fork(live-effects): segmented buttons, the one control for a choice of two or three (Magnus,
//! 2026-12-19: on/off is a checkbox, 2–3 choices are segmented buttons, 4 or more a dropdown).
//! One row of equal buttons that fills the width it is given; the chosen one is filled with the
//! accent. Used by every effect's settings (Color Balance's Tone, Selective Color's Method, Photo
//! Filter, and the schema form's short choices in `dialogs/filter_dialog.rs`).

use egui::{Align2, CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui, vec2};

use crate::theme::{self, Tokens};

/// Choices up to this many show as segmented buttons; more go in a dropdown.
pub const MAX_SEGMENTS: usize = 3;

/// A row of segmented buttons for `options` (value, label), `name` its accessible group name.
/// Fills the available width, or `width` when given. Returns true when the choice changed.
pub fn segmented<T: PartialEq + Clone>(ui: &mut Ui, id: &str, name: &str, current: &mut T, options: &[(T, &str)], width: Option<f32>) -> bool {
    let w = width.unwrap_or_else(|| ui.available_width()).max(40.0 * options.len().max(1) as f32);
    segmented_sized(ui, id, name, current, options, vec2(w, super::bar::CONTROL_H))
}

/// [`segmented`] of an exact `size` (the canvas info pill, whose controls are lower than a panel's).
pub fn segmented_sized<T: PartialEq + Clone>(ui: &mut Ui, id: &str, name: &str, current: &mut T, options: &[(T, &str)], size: egui::Vec2) -> bool {
    let t = Tokens::get(ui.ctx());
    let n = options.len().max(1);
    let (w, h) = (size.x, size.y);
    let (outer, group) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    group.widget_info(|| egui::WidgetInfo::labeled(egui::Role::RadioGroup, true, name));
    let radius = t.radius_sm;
    let p = ui.painter();
    p.rect_filled(outer, radius, t.field);
    p.rect_stroke(outer, radius, Stroke::new(1.0, t.field_border), StrokeKind::Inside);
    let gap = super::bar::SEGMENT_GAP;
    let inner = outer.shrink(gap);
    let seg_w = (inner.width() - gap * (n as f32 - 1.0)) / n as f32;
    let mut changed = false;
    let font = theme::medium(12.0);
    for (i, (value, label)) in options.iter().enumerate() {
        let x = inner.left() + i as f32 * (seg_w + gap);
        let r = Rect::from_min_size(egui::pos2(x, inner.top()), vec2(seg_w, inner.height()));
        let resp = ui.interact(r, ui.scope_id().with(id).with(i), Sense::click());
        let on = *current == *value;
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, *label));
        if resp.clicked() && !on {
            *current = value.clone();
            changed = true;
        }
        let inner_r = CornerRadius::same((radius - gap).max(0.0).round().clamp(0.0, 255.0) as u8);
        let p = ui.painter();
        if on {
            p.rect_filled(r, inner_r, t.accent_soft);
            p.rect_stroke(r, inner_r, Stroke::new(1.0, t.accent_border), StrokeKind::Inside);
        } else if resp.hovered() {
            p.rect_filled(r, inner_r, t.hover);
        }
        let ink = if on { t.text } else { t.text_dim };
        let text = egui::WidgetText::from(*label).into_galley(ui, Some(egui::TextWrapMode::Truncate), r.width() - 6.0, font.clone());
        let pos = Align2::CENTER_CENTER.align_size_within_rect(text.size(), r).min;
        ui.painter().galley(pos, text, ink);
        if resp.hovered() && !label.is_empty() {
            resp.on_hover_text(*label);
        }
    }
    changed
}

/// [`segmented`] with its label before it, on one row (the form rows of the effect pages).
pub fn segmented_row<T: PartialEq + Clone>(ui: &mut Ui, id: &str, label: &str, current: &mut T, options: &[(T, &str)]) -> bool {
    let t = Tokens::get(ui.ctx());
    ui.horizontal(|ui| {
        if !label.is_empty() {
            ui.label(egui::RichText::new(label).color(t.text_dim));
        }
        segmented(ui, id, label, current, options, None)
    })
    .inner
}
