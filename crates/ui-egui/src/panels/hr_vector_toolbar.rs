//! fork: the Pixel / Vector switch at the right of the title bar (UPSTREAM.md › Pixel / Vector
//! toolbar switch). Vector swaps the whole toolbar for a fixed, vector-focused set of tools;
//! nothing else changes (panels, workspace and layout stay as they are). Each side remembers the
//! tool it had, so switching back picks it up again. The choice is kept with the tool options
//! (`ToolOptions::hr_vector_toolbar`), so it survives a restart.

use egui::{CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::PhotocraftApp;
use crate::state::Tool;
use crate::theme::Tokens;

/// The Vector toolbar: sections of flyout slots, like [`super::toolbar::TOOL_SECTIONS`] (the Pixel
/// toolbar). Selection, drawing, shapes, sampling, then the view tools.
pub(crate) const VECTOR_SECTIONS: &[&[&[Tool]]] = &[
    &[&[Tool::Move], &[Tool::DirectSelection, Tool::PathSelection]],
    &[
        &[Tool::Pen, Tool::CurvaturePen, Tool::AddAnchorPoint, Tool::DeleteAnchorPoint, Tool::ConvertPoint],
        &[Tool::FreeformPen],
        &[Tool::Type, Tool::VerticalType],
    ],
    &[
        &[Tool::Rectangle, Tool::EllipseShape, Tool::Triangle, Tool::Polygon, Tool::Star, Tool::CustomShape],
        &[Tool::Line],
        &[Tool::ShapeBuilder],
        &[Tool::Scissors],
    ],
    &[&[Tool::Eyedropper, Tool::SwatchPicker, Tool::Ruler]],
    &[&[Tool::Artboard, Tool::Slice, Tool::SliceSelect], &[Tool::Hand, Tool::RotateView], &[Tool::Zoom]],
];

/// The sections the toolbar shows now: the Vector set or the Pixel set.
pub(crate) fn sections(app: &PhotocraftApp) -> &'static [&'static [&'static [Tool]]] {
    if app.ui.tool_options.hr_vector_toolbar { VECTOR_SECTIONS } else { super::toolbar::TOOL_SECTIONS }
}

fn first_tool(sections: &[&[&[Tool]]]) -> Tool {
    sections.iter().flat_map(|s| s.iter()).flat_map(|slot| slot.iter()).copied().next().unwrap_or(Tool::Move)
}

fn contains(sections: &[&[&[Tool]]], tool: Tool) -> bool {
    sections.iter().flat_map(|s| s.iter()).any(|slot| slot.contains(&tool))
}

/// Switch to the Vector toolbar (`true`) or the Pixel one, keeping each side's last tool.
pub(crate) fn set_mode(app: &mut PhotocraftApp, vector: bool) {
    let o = &mut app.ui.tool_options;
    if o.hr_vector_toolbar == vector {
        return;
    }
    let current = crate::tool_memory::selected(app);
    let o = &mut app.ui.tool_options;
    if o.hr_vector_toolbar {
        o.hr_vector_tool = Some(current);
    } else {
        o.hr_pixel_tool = Some(current);
    }
    o.hr_vector_toolbar = vector;
    let (sections, remembered) = if vector { (VECTOR_SECTIONS, o.hr_vector_tool) } else { (super::toolbar::TOOL_SECTIONS, o.hr_pixel_tool) };
    let next = match remembered {
        Some(t) if contains(sections, t) => t,
        _ if contains(sections, current) => current,
        _ => first_tool(sections),
    };
    crate::tool_memory::select(app, next);
    app.ui.remember_group_tool(next);
}

/// Width of the switch, for the title bar to leave room for it.
pub(crate) const W: f32 = 140.0;

/// The two-part switch (Pixel | Vector), 26 pt like the other title-bar controls.
pub(crate) fn switch(app: &mut PhotocraftApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let h = super::hr_layout_switcher::H;
    let (rect, _) = ui.allocate_exact_size(vec2(W, h), Sense::hover());
    let vector = app.ui.tool_options.hr_vector_toolbar;
    let r = CornerRadius::same(t.radius_sm as u8);
    ui.painter().rect(rect, r, t.field, Stroke::new(1.0, t.field_border), StrokeKind::Inside);
    let half = W / 2.0;
    for (i, (label, icon, is_vector)) in [("Pixel", "image", false), ("Vector", "spline", true)].into_iter().enumerate() {
        let part = Rect::from_min_size(pos2(rect.left() + half * i as f32, rect.top()), vec2(half, h));
        let resp = ui.interact(part, egui::Id::unique(("hr-vector-toolbar", i)), Sense::click());
        let on = vector == is_vector;
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, label));
        let resp = resp.on_hover_text(if is_vector { "Vector tools in the toolbar" } else { "Pixel tools in the toolbar" });
        let inner = part.shrink(2.0);
        if on {
            ui.painter().rect_filled(inner, CornerRadius::same((t.radius_sm - 2.0).max(0.0) as u8), t.accent);
        } else if resp.hovered() {
            ui.painter().rect_filled(inner, CornerRadius::same((t.radius_sm - 2.0).max(0.0) as u8), t.hover);
        }
        let ink = if on { egui::Color32::WHITE } else { t.text_dim };
        let font = crate::theme::medium(12.5);
        let galley = ui.painter().layout_no_wrap(label.to_string(), font, ink);
        let content = 14.0 + 5.0 + galley.size().x;
        let x = part.center().x - content / 2.0;
        crate::icons::paint(ui, Rect::from_center_size(pos2(x + 7.0, part.center().y), vec2(14.0, 14.0)), icon, 14.0, ink);
        ui.painter().galley(pos2(x + 19.0, part.center().y - galley.size().y / 2.0), galley, ink);
        if resp.clicked() && !on {
            set_mode(app, is_vector);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_vector_tool_is_a_real_toolbar_tool_once() {
        let tools: Vec<Tool> = VECTOR_SECTIONS.iter().flat_map(|s| s.iter()).flat_map(|slot| slot.iter()).copied().collect();
        for (i, t) in tools.iter().enumerate() {
            assert!(!tools[..i].contains(t), "{t:?} twice");
            assert!(Tool::ALL.contains(t));
        }
        assert!(!tools.contains(&Tool::Brush), "no pixel painting in the Vector toolbar");
    }

    #[test]
    fn switching_keeps_each_sides_tool() {
        let mut app = crate::PhotocraftApp::new(photocraft_engine::Session::new(), crate::Services::default());
        crate::tool_memory::select(&mut app, Tool::Brush);
        set_mode(&mut app, true);
        assert!(contains(VECTOR_SECTIONS, app.ui.tool), "a vector tool: {:?}", app.ui.tool);
        crate::tool_memory::select(&mut app, Tool::Star);
        set_mode(&mut app, false);
        assert_eq!(app.ui.tool, Tool::Brush);
        set_mode(&mut app, true);
        assert_eq!(app.ui.tool, Tool::Star);
        set_mode(&mut app, false);
    }
}
