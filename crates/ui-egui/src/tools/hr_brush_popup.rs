//! fork(brushes): Magnus's additions to the Brush Preset picker (UPSTREAM.md › Brush shortcuts and popup).
//!
//! - An active brush row under Size and Hardness: the current brush's tip and stroke previews
//!   and its preset name, drawn from the live settings (so they follow Size and Hardness). A
//!   click unfolds the library with the current preset's group open.
//! - A Colors row under that: the foreground and background chips (a click opens the
//!   Color Picker for that colour, as the toolbar chips do), Switch Colors and Default Colors.
//! - The preset library (search, gear, groups) starts folded each time the picker opens, so the
//!   picker is small: just Size, Hardness and the colours. A click on the "Brushes" row unfolds
//!   it, with every group and folder closed.
//!
//! Everything here is drawn by [`crate::brush_picker::body`] and runs as [`Pick`]s through
//! [`crate::brush_picker::apply`], so each change is a journaled command (Rule 1).

use egui::{Color32, Rect, RichText, Sense, Stroke, StrokeKind, pos2, vec2};
use photocraft_engine::paint::BrushPreset;

use crate::brush_panel::{BrushesPanelState, full_uv};
use crate::brush_picker::Pick;
use crate::theme::Tokens;
use crate::{brush_preview, brushes_tab, icons};

/// What the Colors row asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorPick {
    /// Open the Color Picker for the foreground colour.
    Foreground,
    /// Open the Color Picker for the background colour.
    Background,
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

/// Side of a colour chip.
const CHIP: f32 = 22.0;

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

fn c32(c: [f32; 4]) -> Color32 {
    let u = |v: f32| (if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 } * 255.0).round() as u8;
    Color32::from_rgb(u(c[0]), u(c[1]), u(c[2]))
}

/// One colour chip: a filled square with a thin frame. Clicked: true.
fn chip(ui: &mut egui::Ui, color: [f32; 4], name: &str) -> bool {
    let t = Tokens::get(ui.ctx());
    let (r, resp) = ui.allocate_exact_size(vec2(CHIP, CHIP), Sense::click());
    let p = ui.painter();
    p.rect_filled(r, t.radius_sm, c32(color));
    let edge = if resp.hovered() { t.accent } else { t.text_faint };
    p.rect_stroke(r, t.radius_sm, Stroke::new(1.0, edge), StrokeKind::Inside);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    resp.on_hover_text(name).clicked()
}

/// The Colors row: label, foreground and background chips, Switch and Default buttons.
pub fn colors_row(ui: &mut egui::Ui, fg: [f32; 4], bg: [f32; 4], picks: &mut Vec<Pick>) {
    if !active() {
        return;
    }
    ui.add_space(6.0);
    let t = Tokens::get(ui.ctx());
    ui.horizontal(|ui| {
        ui.label(RichText::new(tl!("Colors")).color(t.text_dim));
        ui.add_space(8.0);
        if chip(ui, fg, tl!("Set foreground color")) {
            picks.push(Pick::Color(ColorPick::Foreground));
        }
        if chip(ui, bg, tl!("Set background color")) {
            picks.push(Pick::Color(ColorPick::Background));
        }
        ui.add_space(4.0);
        let swap = crate::brush_picker::named(
            icons::button(ui, "arrow-left-right", 24.0, false, tl!("Switch Foreground and Background Colors (X)")),
            tl!("Switch Foreground and Background Colors"),
        );
        if swap.clicked() {
            picks.push(Pick::Color(ColorPick::Swap));
        }
        let defaults = crate::brush_picker::named(
            icons::button(ui, "rotate-ccw", 24.0, false, tl!("Default Foreground and Background Colors (D)")),
            tl!("Default Foreground and Background Colors"),
        );
        if defaults.clicked() {
            picks.push(Pick::Color(ColorPick::Defaults));
        }
    });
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

/// fork(colour): the Color Picker opened from the brush picker's chips lies centred over where the brush
/// picker was (UPSTREAM.md › Compact color picker; `dialogs.rs` reads `__hrOverBrush`).
fn over_picker(app: &mut crate::PhotocraftApp, dialog: u64) {
    if let Some(d) = app.ui.dialog_mut(dialog) {
        d.fields.insert("__hrOverBrush".into(), serde_json::json!(true));
    }
}

/// The brush picker's rect on screen, kept each frame it shows (for [`over_picker`]).
pub fn picker_rect_id() -> egui::Id {
    egui::Id::unique("hr-brush-picker-rect")
}

/// Run a Colors row pick. Opening the Color Picker closes the brush picker, as any other dialog
/// it opens does.
pub fn apply(app: &mut crate::PhotocraftApp, pick: ColorPick) {
    let swap = |app: &mut crate::PhotocraftApp, id: &str| {
        if app.run(id, serde_json::json!({})).is_ok() {
            crate::type_tool::foreground_changed(app);
        }
    };
    match pick {
        ColorPick::Foreground => {
            crate::brush_picker::close(&mut app.ui);
            let id = crate::color_picker_ui::open(app, "foreground");
            over_picker(app, id);
        }
        ColorPick::Background => {
            crate::brush_picker::close(&mut app.ui);
            let id = crate::color_picker_ui::open(app, "background");
            over_picker(app, id);
        }
        ColorPick::Swap => swap(app, "tools.swapColors"),
        ColorPick::Defaults => swap(app, "tools.defaultColors"),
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

    #[test]
    fn chip_colours_survive_odd_values() {
        assert_eq!(c32([f32::NAN, 2.0, -1.0, 1.0]), Color32::from_rgb(0, 255, 0));
    }
}
