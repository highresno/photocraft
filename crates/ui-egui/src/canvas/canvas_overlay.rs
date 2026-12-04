//! fork: floating canvas info and Fit, in place of the full-width status bar (Magnus, 2026-12-04).
//!
//! The status bar's contents (zoom field, colour mode and depth, size, layer count, status
//! messages, background jobs) float in a small pill at the canvas's bottom-left corner, and it
//! collapses to a single info icon. Fit is a single icon at the bottom-right corner. Neither takes
//! a row away from the canvas. Window › Status Bar still shows or hides them.

use egui::{Align2, Color32, CornerRadius, Id, Margin, Rect, RichText, Stroke, vec2};

use crate::PhotocraftApp;
use crate::theme::Tokens;
use crate::{icons, widgets};

/// Gap between the floating controls and the canvas edges, in points.
const INSET: f32 = 8.0;
const CONTROL_H: f32 = 20.0;

fn collapsed_id() -> Id {
    Id::unique("fork-canvas-info-collapsed")
}

fn frame(t: &Tokens) -> egui::Frame {
    egui::Frame::NONE
        .fill(Color32::from_rgba_unmultiplied(t.chrome.r(), t.chrome.g(), t.chrome.b(), 235))
        .stroke(Stroke::new(1.0, t.separator))
        .corner_radius(CornerRadius::same(7))
        .inner_margin(Margin::symmetric(4, 3))
}

/// Draw the floating info pill and Fit button over the canvas area `rect`.
pub fn show(app: &mut PhotocraftApp, ui: &egui::Ui, rect: Rect) {
    if app.ui.view.hides_chrome() || !app.ui.panels.status_bar || app.home_screen_up() || !rect.is_positive() {
        return;
    }
    let ctx = ui.ctx().clone();
    let t = Tokens::get(&ctx);
    let mut collapsed = ctx.data_mut(|d| *d.get_persisted_mut_or(collapsed_id(), false));
    let active = app.session.active_index().filter(|&i| i < app.ui.views.len());
    let before = collapsed;

    egui::Area::new(Id::unique("fork-canvas-info"))
        .pivot(Align2::LEFT_BOTTOM)
        .fixed_pos(rect.left_bottom() + vec2(INSET, -INSET))
        .constrain_to(rect)
        .show(&ctx, |ui| {
            frame(&t).show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if collapsed {
                        if icons::button(ui, "info", CONTROL_H, false, "Show document info").clicked() {
                            collapsed = false;
                        }
                        // Background work stays visible while collapsed.
                        if app.session.has_jobs() {
                            crate::jobs_ui::status_progress(app, ui);
                        }
                        return;
                    }
                    if icons::button(ui, "chevron-left", CONTROL_H, false, "Hide document info").clicked() {
                        collapsed = true;
                    }
                    if let Some(i) = active
                        && let Some(st) = app.session.active()
                    {
                        let (w, h, mode, bits, layers) =
                            (st.doc.size.width, st.doc.size.height, crate::canvas::mode_label(&st.doc), st.doc.depth.bits(), st.doc.layer_count());
                        let mut pct = app.ui.views[i].zoom * 100.0;
                        let field = widgets::compact_wrapping_value_field(
                            ui,
                            &mut pct,
                            crate::zoom_levels::percent_range(&app.ui.views[i]),
                            "%",
                            vec2(64.0, CONTROL_H),
                        )
                        .accessible_name(tl!("Zoom"));
                        if field.changed() {
                            let animated = app.session.prefs().general.animated_zoom;
                            crate::zoom_levels::set_from_field(&mut app.ui.views[i], field.dragged() || field.drag_started(), pct, animated);
                        }
                        let dim = |s: String| RichText::new(s).color(t.text_dim).size(12.0);
                        widgets::vline(ui, 14.0);
                        ui.label(dim(format!("{mode} · {bits} bit")));
                        widgets::vline(ui, 14.0);
                        ui.label(dim(format!("{w} × {h} px")));
                        widgets::vline(ui, 14.0);
                        ui.label(dim(crate::i18n::trn(crate::i18n::current(), layers as u64, "{n} layer", "{n} layers")));
                    }
                    if !app.ui.status.is_empty() {
                        widgets::vline(ui, 14.0);
                        let is_err = app.ui.status_error || app.ui.status.starts_with("Couldn");
                        ui.label(RichText::new(&app.ui.status).color(if is_err { t.warning } else { t.text_dim }).size(12.0));
                    }
                    if app.session.has_jobs() {
                        crate::jobs_ui::status_progress(app, ui);
                    }
                    crate::background_redraw::status(app, ui);
                    crate::chrome_ui::render_path_status(app, ui);
                });
            });
        });
    if collapsed != before {
        ctx.data_mut(|d| d.insert_persisted(collapsed_id(), collapsed));
    }

    let Some(i) = active else { return };
    egui::Area::new(Id::unique("fork-canvas-fit"))
        .pivot(Align2::RIGHT_BOTTOM)
        .fixed_pos(rect.right_bottom() + vec2(-INSET, -INSET))
        .constrain_to(rect)
        .show(&ctx, |ui| {
            frame(&t).show(ui, |ui| {
                if icons::button(ui, "scan", CONTROL_H, false, "Fit on Screen (Ctrl+0)").clicked() {
                    app.ui.views[i].fit_pending = true;
                }
            });
        });
}
