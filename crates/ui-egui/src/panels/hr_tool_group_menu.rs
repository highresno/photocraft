//! fork: the options bar's tool icon names the active tool and opens a menu of the other tools in
//! its toolbar group (UPSTREAM.md › Toolbar shows each group's standard icon). The toolbar itself
//! always shows each group's standard icon, so this is where a variant (Healing Brush under Spot
//! Healing, Pencil under Brush) is seen and switched.

use egui::{Align2, Rect, Sense, Ui, pos2, vec2};

use crate::PhotocraftApp;
use crate::state::Tool;
use crate::theme::Tokens;

const MENU_W: f32 = 240.0;
const ROW_H: f32 = 28.0;

/// The visible tools of the toolbar group holding `tool` (Edit › Toolbar hides some), or an empty
/// list when the tool is in no group.
#[cfg(test)]
pub(crate) fn group_of(tool: Tool, hidden: &[String]) -> Vec<Tool> {
    group_in(super::toolbar::TOOL_SECTIONS, tool, hidden)
}

/// [`group_of`] in the Pixel or Vector toolbar (`hr_vector_toolbar.rs`).
#[cfg(test)]
pub(crate) fn group_in(all: &[&[&[Tool]]], tool: Tool, hidden: &[String]) -> Vec<Tool> {
    super::toolbar::visible_sections_in(all, hidden).into_iter().flatten().map(|(_, slot)| slot).find(|slot| slot.contains(&tool)).unwrap_or_default()
}

/// Width of the chevron beside the tool icon.
pub(crate) const CHEVRON_W: f32 = 14.0;

/// Draws the chevron after the tool icon and runs the group menu. A click on the icon or the
/// chevron opens it; picking a row selects that tool. Groups of one tool keep the space, so the bar
/// doesn't shift between tools, but draw nothing.
#[allow(dead_code)] // fork: unused since the options bar dropped the tool icon
pub(crate) fn chevron_and_menu(app: &mut PhotocraftApp, ui: &mut Ui, icon: &egui::Response, enabled: bool) {
    let t = Tokens::get(ui.ctx());
    let group = super::hr_vector_toolbar::visible_slot(app, app.ui.tool).unwrap_or_default();
    let many = group.len() > 1 && enabled;
    let (r, chev) = ui.allocate_exact_size(vec2(CHEVRON_W, crate::widgets::bar::CONTROL_H), if many { Sense::click() } else { Sense::hover() });
    if !many {
        return;
    }
    let anchor = icon.union(chev.clone());
    let popup_id = ui.make_persistent_id("hr-tool-group-menu");
    let open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    let hot = anchor.hovered() || open;
    crate::icons::paint(ui, r, if open { "chevron-up" } else { "chevron-down" }, 10.0, if hot { t.text } else { t.text_faint });
    chev.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tl!("Other Tools in This Group")));
    let mut picked = None;
    egui::Popup::menu(&anchor)
        .id(popup_id)
        .align(egui::RectAlign::BOTTOM_START)
        .gap(4.0)
        .width(MENU_W)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
        .show(|ui| {
            ui.set_min_width(MENU_W);
            ui.spacing_mut().item_spacing.y = 2.0;
            for &item in &group {
                if row(app, ui, &t, item, item == app.ui.tool).clicked() {
                    picked = Some(item);
                }
            }
        });
    if let Some(tool) = picked {
        crate::tool_memory::select(app, tool);
    }
}

fn row(app: &PhotocraftApp, ui: &mut Ui, t: &Tokens, tool: Tool, active: bool) -> egui::Response {
    let label = tl!(tool.label());
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, active, label));
    if active {
        ui.painter().rect_filled(rect, t.radius_sm, t.accent_soft);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, t.radius_sm, t.hover);
    }
    let (icon, text) = if active { (t.accent_text, t.text) } else { (t.icon, t.text) };
    let ir = Rect::from_center_size(pos2(rect.left() + 8.0 + 9.0, rect.center().y), vec2(18.0, 18.0));
    crate::icons::paint_tool(ui, ir, crate::icons::tool_icon(tool), 16.0, icon);
    ui.painter().text(pos2(ir.right() + 10.0, rect.center().y), Align2::LEFT_CENTER, label, egui::FontId::proportional(13.0), text);
    if let Some(sc) = crate::tool_shortcuts::shortcut(app, tool) {
        ui.painter().text(
            pos2(rect.right() - 8.0, rect.center().y),
            Align2::RIGHT_CENTER,
            crate::shortcuts::pretty(&sc),
            egui::FontId::proportional(12.0),
            t.text_dim,
        );
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_variant_finds_its_whole_group() {
        let g = group_of(Tool::Healing, &[]);
        assert!(g.contains(&Tool::SpotHealing) && g.contains(&Tool::Patch));
    }

    #[test]
    fn hidden_tools_leave_the_menu() {
        let g = group_of(Tool::Healing, &["Patch".to_string()]);
        assert!(g.contains(&Tool::Healing) && !g.contains(&Tool::Patch));
    }
}
