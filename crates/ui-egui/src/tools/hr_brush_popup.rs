//! fork(brushes): Magnus's additions to the Brush Preset picker (UPSTREAM.md › Brush shortcuts and popup).
//!
//! - An active brush row under Size and Hardness: the current brush's tip and stroke previews
//!   and its preset name, drawn from the live settings (so they follow Size and Hardness). A
//!   click unfolds the library with the current preset's group open.
//! - fork(colour): no Colors row (Magnus 2026-12-12): the wheel beside the picker
//!   (`hr_brush_wheel.rs`) edits the foreground and has Switch Colors and Default Colors under it
//!   ([`ColorPick`], [`apply`]).
//! - The preset library (search, gear, groups) starts folded each time the picker opens, so the
//!   picker is small: just Size, Hardness and the active brush. A click on the "Brushes" row unfolds
//!   it, with every group and folder closed.
//!
//! - A Flow row under Hardness, for the tools that paint with flow (Magnus 2026-12-19), the value
//!   Ctrl+right-drag changes ([`flow_row`]).
//!
//! Everything here is drawn by [`crate::brush_picker::body`] and runs as [`Pick`]s through
//! [`crate::brush_picker::apply`], so each change is a journaled command (Rule 1).

use egui::{Color32, Rect, Sense, pos2, vec2};
use photocraft_engine::paint::BrushPreset;

use crate::brush_panel::{BrushesPanelState, full_uv};
use crate::theme::Tokens;
use crate::{brush_preview, brushes_tab, icons};

/// The colour buttons under the brush wheel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorPick {
    /// Switch Foreground and Background Colors (X).
    Swap,
    /// Default Foreground and Background Colors (D).
    Defaults,
}

/// About the folded picker's height with its frame, for placing it on screen.
pub const FOLDED_H: f32 = 310.0;

/// The folded picker's content width: compact and about square with [`FOLDED_H`], whatever size
/// the unfolded library was dragged to.
pub const FOLDED_W: f32 = 290.0;

fn library_id() -> egui::Id {
    crate::brush_picker::picker_id().with("hr-library-open")
}

/// Is the preset library unfolded? Folded each time the picker opens ([`reset`]).
pub fn library_open(ctx: &egui::Context) -> bool {
    !active() || ctx.data(|d| d.get_temp::<bool>(library_id())).unwrap_or(false)
}

#[cfg(test)]
thread_local! {
    /// Upstream's picker tests expect upstream's picker (no Colors row, the library on show);
    /// only our tests turn these additions on.
    pub(crate) static ON_IN_TESTS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Are these additions on? Always in the app; in unit tests only where a test asks
/// ([`ON_IN_TESTS`]), so upstream's picker tests keep testing upstream's picker.
pub fn active() -> bool {
    #[cfg(test)]
    {
        ON_IN_TESTS.with(std::cell::Cell::get)
    }
    #[cfg(not(test))]
    {
        true
    }
}

/// Does the picker show at its full (dragged) size? With the library unfolded, and always for the
/// Background Eraser, whose own popup has no library to fold.
pub fn library_shown(ctx: &egui::Context, tool: crate::state::Tool) -> bool {
    library_open(ctx) || tool == crate::state::Tool::BackgroundEraser
}

/// Fold or unfold the preset library (tests and the control channel's view of it).
pub fn set_library_open(ctx: &egui::Context, open: bool) {
    ctx.data_mut(|d| d.insert_temp(library_id(), open));
}

/// A new opening of the picker starts with the library folded.
pub fn reset(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove_temp::<bool>(library_id()));
}

fn flow_id() -> egui::Id {
    crate::brush_picker::picker_id().with("hr-flow-row")
}

/// Show a Flow row under Hardness? The canvas sets it each frame for the tool the picker is open
/// for ([`crate::brush_resize::has_flow`]), so it shows only where Ctrl+right-drag changes flow.
pub fn set_flow_row(ctx: &egui::Context, shown: bool) {
    ctx.data_mut(|d| d.insert_temp(flow_id(), shown));
}

/// The Flow row under Hardness, the same slider row (1–100 %, as the options bar's Flow field),
/// when [`set_flow_row`] asked for it. Returns its response so the picker treats it like Hardness.
pub fn flow_row(ui: &mut egui::Ui, b: &mut photocraft_engine::BrushSettings) -> Option<egui::Response> {
    if !active() || !ui.ctx().data(|d| d.get_temp::<bool>(flow_id())).unwrap_or(false) {
        return None;
    }
    let mut flow = b.flow * 100.0;
    let row = crate::widgets::slider_row(ui, "Flow", &mut flow, 1.0..=100.0, "%", None);
    if row.changed() {
        b.flow = (flow / 100.0).clamp(0.01, 1.0);
    }
    Some(row)
}

/// Every group and nested folder key of the preset list, as `BrushesPanelState::collapsed` names
/// them, so unfolding the library shows every group closed.
fn all_folder_keys(presets: &[BrushPreset]) -> Vec<String> {
    let mut keys = Vec::new();
    for (label, items) in crate::brush_panel::grouped_presets(presets) {
        if !keys.contains(&label) {
            keys.push(label.clone());
        }
        for p in items.iter().filter_map(|&i| presets.get(i)) {
            for depth in 1..=p.folder.len() {
                let key = brushes_tab::folder_view_key(&label, p.folder.get(..depth).unwrap_or_default());
                if !keys.contains(&key) {
                    keys.push(key);
                }
            }
        }
    }
    keys
}

/// The "Brushes" row that folds and unfolds the library. Returns whether the library is unfolded
/// (after this frame's click). Unfolding closes every group and folder.
pub fn library_toggle(ui: &mut egui::Ui, presets: &[BrushPreset], st: &mut BrushesPanelState) -> bool {
    if !active() {
        return true;
    }
    let t = Tokens::get(ui.ctx());
    let mut open = library_open(ui.ctx());
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r, t.radius_sm, t.hover);
    }
    icons::paint(
        ui,
        Rect::from_min_size(pos2(r.left() + 4.0, r.center().y - 7.0), vec2(14.0, 14.0)),
        if open { "chevron-down" } else { "chevron-right" },
        12.0,
        t.text_dim,
    );
    ui.painter().text(pos2(r.left() + 22.0, r.center().y), egui::Align2::LEFT_CENTER, tl!("Brushes"), egui::FontId::proportional(12.0), t.text);
    if !open {
        ui.painter().text(
            pos2(r.right() - 8.0, r.center().y),
            egui::Align2::RIGHT_CENTER,
            presets.len().to_string(),
            egui::FontId::proportional(11.0),
            t.text_faint,
        );
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::DisclosureTriangle, true, tl!("Brushes")));
    if resp.clicked() {
        open = !open;
        if open {
            st.collapsed = all_folder_keys(presets);
        }
        set_library_open(ui.ctx(), open);
    }
    open
}

/// Height of the active brush row.
const ACTIVE_H: f32 = 40.0;

/// The group and folder keys that lead to the preset named `current`: the ones to leave open
/// when the active brush row unfolds the library.
fn path_keys(presets: &[BrushPreset], current: Option<&str>) -> Vec<String> {
    let Some(name) = current else { return Vec::new() };
    for (label, items) in crate::brush_panel::grouped_presets(presets) {
        if let Some(p) = items.iter().filter_map(|&i| presets.get(i)).find(|p| p.name == name) {
            let mut keys = vec![label.clone()];
            for depth in 1..=p.folder.len() {
                keys.push(brushes_tab::folder_view_key(&label, p.folder.get(..depth).unwrap_or_default()));
            }
            return keys;
        }
    }
    Vec::new()
}

/// The active brush row: tip and stroke previews of the live settings and the preset name. A
/// click unfolds the library with every group closed except the current preset's.
pub fn active_row(ui: &mut egui::Ui, b: &photocraft_engine::BrushSettings, presets: &[BrushPreset], current: Option<&str>, st: &mut BrushesPanelState) {
    if !active() {
        return;
    }
    ui.add_space(6.0);
    let t = Tokens::get(ui.ctx());
    let name = current.unwrap_or(tl!("Current Brush"));
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ACTIVE_H), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r, t.radius_sm, t.hover);
    }
    // The tip, scaled by size like the preset cards, in a square cell at the left.
    let cell = Rect::from_min_size(r.left_top() + vec2(4.0, 2.0), vec2(ACTIVE_H - 4.0, ACTIVE_H - 4.0));
    let tip = brush_preview::tip_texture(ui.ctx(), "hr-active-tip", &b.tip, (b.hardness, b.angle, b.roundness), 36, t.text);
    let tr = Rect::from_center_size(cell.center(), cell.size() * crate::brush_sections::thumb_scale(b.size));
    ui.painter().image(tip.id(), tr, full_uv(), Color32::WHITE);
    // The stroke, then the name in what is left.
    let w = ((r.width() - cell.width() - 140.0).clamp(40.0, 100.0)).round();
    // One slot: its signature holds the width, so a new width re-renders it in place.
    let stroke = brush_preview::stroke_texture(ui.ctx(), "hr-active-stroke", b, w as u32, 32, t.text);
    let sr = Rect::from_min_size(pos2(cell.right() + 8.0, r.center().y - 16.0), vec2(w, 32.0));
    ui.painter().image(stroke.id(), sr, full_uv(), Color32::WHITE);
    crate::layer_row_ui::label(ui.painter(), sr.right() + 10.0, r.center().y, r.right() - 6.0, name, egui::FontId::proportional(12.0), t.text);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{} {name}", tl!("Active brush:"))));
    if resp.clicked() {
        let open = path_keys(presets, current);
        st.collapsed = all_folder_keys(presets).into_iter().filter(|k| !open.contains(k)).collect();
        set_library_open(ui.ctx(), true);
    }
}

/// fork(colour): Switch or Default under the brush wheel (X and D, then a type selection takes the
/// new foreground, as from the toolbar chips).
pub fn apply(app: &mut crate::PhotocraftApp, pick: ColorPick) {
    let id = match pick {
        ColorPick::Swap => "tools.swapColors",
        ColorPick::Defaults => "tools.defaultColors",
    };
    match app.run(id, serde_json::json!({})) {
        Ok(_) => crate::type_tool::foreground_changed(app),
        Err(e) => {
            app.ui.status = e;
            app.ui.status_error = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unfolding_closes_every_group_and_nested_folder() {
        let preset = |name: &str, group: &str, folder: &[&str]| BrushPreset {
            name: name.into(),
            brush: photocraft_engine::BrushSettings::default(),
            builtin: false,
            group: group.into(),
            folder: folder.iter().map(|f| f.to_string()).collect(),
            captures: Default::default(),
        };
        let a = preset("a", "General", &["Inks", "Fine"]);
        let b = preset("b", "Wet", &[]);
        let keys = all_folder_keys(&[a, b]);
        for want in ["General", "General/Inks", "General/Inks/Fine", "Wet"] {
            assert!(keys.iter().any(|k| k == want), "{want} missing from {keys:?}");
        }
    }

    #[test]
    fn the_active_brush_keeps_its_own_group_and_folders_open() {
        let preset = |name: &str, group: &str, folder: &[&str]| BrushPreset {
            name: name.into(),
            brush: photocraft_engine::BrushSettings::default(),
            builtin: false,
            group: group.into(),
            folder: folder.iter().map(|f| f.to_string()).collect(),
            captures: Default::default(),
        };
        let presets = [preset("a", "General", &["Inks"]), preset("b", "Wet", &[])];
        let keys = path_keys(&presets, Some("a"));
        assert!(keys.iter().any(|k| k == "General") && keys.iter().any(|k| k == "General/Inks"));
        assert!(!keys.iter().any(|k| k == "Wet"));
        assert!(path_keys(&presets, Some("missing")).is_empty());
    }
}
