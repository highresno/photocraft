//! fork(toolbar): Tool letters follow the toolbar (UPSTREAM.md › Tool letters follow the toolbar).
//!
//! A tool letter (or Mouse 4 / 5) steps only through tools the toolbar shows now, and the toolbar
//! slot it lands on flashes briefly, so what the pointer has is what the toolbar shows
//! (Magnus, 2026-12-10). No badge by the pointer: that was removed on 2026-12-09.

use egui::{Rect, Stroke};

use crate::PhotocraftApp;
use crate::state::Tool;
use crate::theme::Tokens;

/// How long the flash lasts, in seconds.
const FLASH_SECONDS: f64 = 0.6;

fn key() -> egui::Id {
    egui::Id::unique("hr-tool-flash")
}

/// The tools of `group` the toolbar's own slots show now (not the passing slot for an active
/// tool it leaves out), in the same order.
pub(crate) fn shown_of(app: &PhotocraftApp, group: &[Tool]) -> Vec<Tool> {
    let own = crate::panels::hr_vector_toolbar::visible_own(app);
    group.iter().copied().filter(|t| own.iter().flatten().any(|(_, slot)| slot.contains(t))).collect()
}

/// A key just switched to `tool`: flash its toolbar slot.
pub(crate) fn note(ctx: &egui::Context, tool: Tool) {
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp(key(), (tool, now)));
    ctx.request_repaint();
}

/// Paint the flash over toolbar slot `rect` when it holds the tool a key just picked.
pub(crate) fn paint(ui: &egui::Ui, rect: Rect, slot: &[Tool]) {
    let Some((tool, at)) = ui.data(|d| d.get_temp::<(Tool, f64)>(key())) else { return };
    if !slot.contains(&tool) {
        return;
    }
    let age = ui.input(|i| i.time) - at;
    if !(0.0..FLASH_SECONDS).contains(&age) {
        return;
    }
    let t = Tokens::get(ui.ctx());
    let fade = (1.0 - age / FLASH_SECONDS) as f32;
    let p = ui.painter();
    p.rect_filled(rect, t.radius_sm, t.accent.gamma_multiply(0.45 * fade));
    p.rect_stroke(rect, t.radius_sm, Stroke::new(1.0, t.accent.gamma_multiply(fade)), egui::StrokeKind::Inside);
    ui.ctx().request_repaint();
}
