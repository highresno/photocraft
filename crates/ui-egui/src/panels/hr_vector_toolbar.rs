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
        &[Tool::VectorBrush], // fork: Vector Brush tool
        &[Tool::VectorPencil, Tool::Smooth, Tool::FreeformPen], // fork: Illustrator-style vector tools
        &[Tool::Type, Tool::VerticalType],
    ],
    &[
        &[Tool::Rectangle, Tool::EllipseShape, Tool::Triangle, Tool::Polygon, Tool::Star, Tool::CustomShape],
        &[Tool::Line],
        &[Tool::ShapeBuilder],
        &[Tool::VectorEraser, Tool::Scissors, Tool::Knife],
        &[Tool::Rotate, Tool::Reflect],
        &[Tool::Scale, Tool::Shear],
    ],
    &[&[Tool::Eyedropper, Tool::SwatchPicker, Tool::StylePicker, Tool::Ruler]],
    &[&[Tool::Artboard, Tool::Slice, Tool::SliceSelect], &[Tool::Hand, Tool::RotateView], &[Tool::Zoom]],
];

/// Headings of [`VECTOR_SECTIONS`] in Edit › Toolbar.
pub(crate) const VECTOR_SECTION_NAMES: [&str; 5] = ["Select", "Draw and Type", "Shapes and Paths", "Sample and Measure", "Navigate"];

/// Slot indexes of tools added to the Vector toolbar start here, after the Vector set's own.
const EXTRA_INDEX: usize = 1000;

/// Whether `tool` is one of the Vector toolbar's own tools.
pub(crate) fn in_vector_set(tool: Tool) -> bool {
    contains(VECTOR_SECTIONS, tool)
}

/// The Pixel toolbar's slots holding tools added to the Vector toolbar in Edit › Toolbar, each
/// with only those tools, as one more section at the end (`extra` holds tool names).
pub(crate) fn extra_slots(extra: &[String]) -> Vec<(usize, Vec<Tool>)> {
    let extra: Vec<Tool> = extra.iter().filter_map(|n| Tool::from_name(n)).filter(|t| !in_vector_set(*t)).collect();
    super::toolbar::TOOL_SECTIONS
        .iter()
        .flat_map(|s| s.iter())
        .enumerate()
        .map(|(i, slot)| (EXTRA_INDEX + i, slot.iter().copied().filter(|t| extra.contains(t)).collect::<Vec<_>>()))
        .filter(|(_, tools)| !tools.is_empty())
        .collect()
}

/// The toolbar as shown now: sections of (slot index, visible tools). Pixel mode hides what
/// `prefs.toolbar.hidden` names; Vector mode has its own hidden list and added tools.
pub(crate) fn visible(app: &PhotocraftApp) -> Vec<Vec<(usize, Vec<Tool>)>> {
    let o = &app.ui.tool_options;
    if !o.hr_vector_toolbar {
        return super::toolbar::visible_sections_in(super::toolbar::TOOL_SECTIONS, &app.session.prefs().toolbar.hidden);
    }
    let mut sections = super::toolbar::visible_sections_in(VECTOR_SECTIONS, &o.hr_vector_hidden);
    let extra = extra_slots(&o.hr_vector_extra);
    if !extra.is_empty() {
        sections.push(extra);
    }
    sections
}

/// The visible tools of the toolbar slot holding `tool`, or none when it isn't shown.
pub(crate) fn visible_slot(app: &PhotocraftApp, tool: Tool) -> Option<Vec<Tool>> {
    visible(app).into_iter().flatten().map(|(_, slot)| slot).find(|slot| slot.contains(&tool))
}

/// The Pixel toolbar slot holding `tool`, without the tools hidden there (fallback: the whole
/// slot), whichever toolbar is showing. For cycling tools the Vector toolbar leaves out.
pub(crate) fn pixel_slot(app: &PhotocraftApp, tool: Tool) -> Option<Vec<Tool>> {
    let shown = super::toolbar::visible_sections_in(super::toolbar::TOOL_SECTIONS, &app.session.prefs().toolbar.hidden);
    shown.into_iter().flatten().map(|(_, slot)| slot).find(|slot| slot.contains(&tool)).or_else(|| {
        super::toolbar::TOOL_SECTIONS.iter().flat_map(|s| s.iter()).find(|slot| slot.contains(&tool)).map(|slot| slot.to_vec())
    })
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
    // The side being left keeps the Pen and shape modes chosen on it.
    let chosen = Some((o.vector_mode.clone(), o.shape_mode.clone()));
    if o.hr_vector_toolbar {
        o.hr_vector_modes = chosen;
    } else {
        o.hr_pixel_modes = chosen;
    }
    o.hr_vector_toolbar = vector;
    follow_mode(o);
    let (sections, remembered) = if vector { (VECTOR_SECTIONS, o.hr_vector_tool) } else { (super::toolbar::TOOL_SECTIONS, o.hr_pixel_tool) };
    let added = |t: Tool| vector && o.hr_vector_extra.iter().any(|n| Tool::from_name(n) == Some(t));
    let next = match remembered {
        Some(t) if contains(sections, t) || added(t) => t,
        _ if contains(sections, current) || added(current) => current,
        _ => first_tool(sections),
    };
    crate::tool_memory::select(app, next);
    app.ui.remember_group_tool(next);
}

/// The Pen and shape tools draw what the switch says (Magnus, 2026-12-05): paths in Pixel mode,
/// vector shapes in Vector mode; the options bar still changes it, and Path to Vector / Vector
/// to Path convert afterwards. Applied on each switch and when the app starts; a choice made in
/// the options bar on a side is kept for that side (2026-12-06 audit).
pub(crate) fn follow_mode(o: &mut crate::state::ToolOptions) {
    let kept = if o.hr_vector_toolbar { o.hr_vector_modes.clone() } else { o.hr_pixel_modes.clone() };
    let mode = if o.hr_vector_toolbar { "shape" } else { "path" };
    let (pen, shape) = kept.unwrap_or_else(|| (mode.into(), mode.into()));
    o.vector_mode = pen;
    o.shape_mode = shape;
}

/// The most the switch can be wide, for the title bar to leave room for it.
pub(crate) const W: f32 = 156.0;

/// Inner padding of each half, the icon, and the gap between icon and label.
const PAD: f32 = 10.0;
const ICON: f32 = 15.0;
const GAP: f32 = 6.0;
/// The active pill's inset from the track's edge.
const INSET: f32 = 2.0;

/// The two-part switch (Pixel | Vector): 26 pt tall like the layout switcher and the update
/// button, a quiet track with one accent pill that slides to the active side. Each half is as wide
/// as its icon and label, so both read evenly padded.
pub(crate) fn switch(app: &mut PhotocraftApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let h = super::hr_layout_switcher::H;
    let vector = app.ui.tool_options.hr_vector_toolbar;
    let font = crate::theme::medium(12.5);
    let parts = [("Pixel", "image", false), ("Vector", "spline", true)];
    let galleys = parts.map(|(label, _, _)| ui.painter().layout_no_wrap(label.to_string(), font.clone(), t.text));
    // Sized by the label's ink, not its advance box, so the padding looks even on both sides.
    let widths = galleys.clone().map(|g| (PAD + ICON + GAP + ink_w(&g) + PAD).round());
    let total = (widths[0] + widths[1] + 2.0 * INSET).min(W);
    let (rect, _) = ui.allocate_exact_size(vec2(total, h), Sense::hover());
    let outer = CornerRadius::same(t.radius_sm as u8);
    let inner = CornerRadius::same((t.radius_sm - INSET).max(0.0) as u8);
    ui.painter().rect(rect, outer, t.field, Stroke::new(1.0, t.field_border), StrokeKind::Inside);

    let halves = [
        Rect::from_min_size(pos2(rect.left() + INSET, rect.top() + INSET), vec2(widths[0], h - 2.0 * INSET)),
        Rect::from_min_size(pos2(rect.left() + INSET + widths[0], rect.top() + INSET), vec2(widths[1], h - 2.0 * INSET)),
    ];
    // The pill slides between the halves (and changes width with them).
    let on_i = usize::from(vector);
    let anim = |key: &str, v: f32| ui.ctx().animate_value_with_time(egui::Id::unique(("hr-vector-toolbar-pill", key)), v, 0.12);
    let (pl, pr) = (anim("l", halves[on_i].left()), anim("r", halves[on_i].right()));
    let pill = Rect::from_min_max(pos2(pl, halves[0].top()), pos2(pr.max(pl), halves[0].bottom()));

    let mut hovered_off = None;
    let mut resps = Vec::with_capacity(2);
    for (i, (label, _, is_vector)) in parts.into_iter().enumerate() {
        let resp = ui.interact(halves[i], egui::Id::unique(("hr-vector-toolbar", i)), Sense::click());
        let on = vector == is_vector;
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, label));
        let resp = resp.on_hover_text(if is_vector { "Vector tools in the toolbar" } else { "Pixel tools in the toolbar" });
        if !on && resp.hovered() {
            hovered_off = Some(i);
        }
        resps.push(resp);
    }
    if let Some(i) = hovered_off {
        ui.painter().rect_filled(halves[i], inner, t.hover);
    }
    ui.painter().rect_filled(pill, inner, t.accent);

    for (i, (_, icon, is_vector)) in parts.into_iter().enumerate() {
        let on = vector == is_vector;
        let ink = if on {
            egui::Color32::WHITE
        } else if hovered_off == Some(i) {
            t.text
        } else {
            t.text_dim
        };
        let half = halves[i];
        let g = &galleys[i];
        // Icon and label as one group, centred in the half by their ink.
        let group = ICON + GAP + ink_w(g);
        let x = (half.center().x - group / 2.0).round();
        let cy = half.center().y;
        crate::icons::paint(ui, Rect::from_center_size(pos2(x + ICON / 2.0, cy), vec2(ICON, ICON)), icon, ICON, ink);
        let gx = (x + ICON + GAP - if g.mesh_bounds.is_positive() { g.mesh_bounds.left() } else { 0.0 }).round();
        let gy = cap_centred_y(ui.painter(), font.clone(), cy);
        ui.painter().galley_with_override_text_color(pos2(gx, gy), g.clone(), ink);
        if resps[i].has_focus() {
            ui.painter().rect_stroke(half, inner, Stroke::new(1.0, t.accent_border), StrokeKind::Inside);
        }
        if resps[i].clicked() && !on {
            set_mode(app, is_vector);
        }
    }
}

/// The width of a one-line label's glyphs (its ink), without the side bearings.
fn ink_w(g: &egui::Galley) -> f32 {
    if g.mesh_bounds.is_positive() { g.mesh_bounds.width() } else { g.size().x }
}

/// The y at which to paint a one-line galley in `font` so its capitals are centred on `cy`.
/// Centring the line box instead puts the text low, because the box holds descender room; using
/// a capital as reference keeps every label on one baseline whatever letters it has.
pub(crate) fn cap_centred_y(painter: &egui::Painter, font: egui::FontId, cy: f32) -> f32 {
    let h = painter.layout_no_wrap("H".to_string(), font, egui::Color32::WHITE);
    let b = h.mesh_bounds;
    if b.is_positive() { (cy - b.center().y).round() } else { (cy - h.size().y / 2.0).round() }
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
