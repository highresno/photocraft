//! fork(toolbar): the Pixel / Vector toolbars (UPSTREAM.md › Pixel / Vector toolbar switch); the
//! switch itself is drawn by `hr_anim::switch` (title bar). Vector swaps the
//! whole toolbar for a fixed, vector-focused set of tools; nothing else changes (panels,
//! workspace and layout stay as they are). Each side remembers the tool it had, so switching
//! back picks it up again. The choice is kept with the tool options
//! (`ToolOptions::hr_vector_toolbar`), so it survives a restart.

use crate::PhotocraftApp;
use crate::state::Tool;

/// The Vector toolbar: sections of flyout slots, like [`super::toolbar::TOOL_SECTIONS`] (the Pixel
/// toolbar). Selection, drawing, shapes, sampling, then the view tools.
pub(crate) const VECTOR_SECTIONS: &[&[&[Tool]]] = &[
    &[&[Tool::Move], &[Tool::DirectSelection, Tool::PathSelection]],
    &[
        &[Tool::Pen, Tool::CurvaturePen, Tool::AddAnchorPoint, Tool::DeleteAnchorPoint, Tool::ConvertPoint],
        &[Tool::VectorPencil, Tool::Smooth, Tool::FreeformPen], // fork(vector-tools): Illustrator-style vector tools
        &[Tool::Type, Tool::VerticalType],
    ],
    &[
        &[Tool::Rectangle, Tool::EllipseShape, Tool::Triangle, Tool::Polygon, Tool::Star, Tool::CustomShape],
        &[Tool::Line],
        &[Tool::Width], // fork(vector-tools): Width tool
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

/// Headings of the Pixel toolbar's sections ([`super::toolbar::TOOL_SECTIONS`]), for Edit ›
/// Toolbar and the tool list.
pub(crate) const PIXEL_SECTION_NAMES: [&str; 5] = ["Move", "Select and Crop", "Retouch and Paint", "Draw and Type", "Navigate"];

/// Every tool of both modes, grouped as the toolbars group them: the Pixel sections, then one
/// "Vector" section with the Vector toolbar's slots of tools the Pixel toolbar has not (the tool
/// list, `tools/hr_tool_list.rs`).
pub(crate) fn every_tool() -> Vec<(&'static str, Vec<Vec<Tool>>)> {
    let pixel = super::toolbar::TOOL_SECTIONS;
    let mut out: Vec<(&'static str, Vec<Vec<Tool>>)> =
        pixel.iter().enumerate().map(|(i, s)| (PIXEL_SECTION_NAMES.get(i).copied().unwrap_or("Tools"), s.iter().map(|slot| slot.to_vec()).collect())).collect();
    let vector_only: Vec<Vec<Tool>> = VECTOR_SECTIONS
        .iter()
        .flat_map(|s| s.iter())
        .map(|slot| slot.iter().copied().filter(|t| !contains(pixel, *t)).collect::<Vec<_>>())
        .filter(|slot| !slot.is_empty())
        .collect();
    if !vector_only.is_empty() {
        out.push(("Vector", vector_only));
    }
    out
}

/// Preferences › Tools › Show Toolbar (on by default, saved as `showEdgeToolbar`). Unit tests
/// always see the toolbar: they drive its buttons (the Hand tool's double-click, flyouts).
pub(crate) fn show_toolbar(app: &PhotocraftApp) -> bool {
    cfg!(test) || app.session.prefs().tools.show_toolbar
}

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

/// Slot index of the passing slot [`visible`] adds for an active tool the toolbar leaves out.
const PASSING_INDEX: usize = 3000;

/// The toolbar as shown now: [`visible_own`], plus, in Vector mode, one passing slot at the end
/// for an active tool the Vector toolbar leaves out (Brush picked with B), so the toolbar always
/// shows the tool the pointer has (Magnus, 2026-12-10).
pub(crate) fn visible(app: &PhotocraftApp) -> Vec<Vec<(usize, Vec<Tool>)>> {
    let mut sections = visible_own(app);
    let tool = app.ui.tool;
    if app.ui.tool_options.hr_vector_toolbar && !sections.iter().flatten().any(|(_, slot)| slot.contains(&tool)) {
        let slot = pixel_slot(app, tool).filter(|s| s.contains(&tool)).unwrap_or_else(|| vec![tool]);
        sections.push(vec![(PASSING_INDEX, slot)]);
    }
    sections
}

/// The toolbar's own slots as shown now: sections of (slot index, visible tools). Pixel mode
/// hides what `prefs.toolbar.hidden` names; Vector mode has its own hidden list and added tools.
pub(crate) fn visible_own(app: &PhotocraftApp) -> Vec<Vec<(usize, Vec<Tool>)>> {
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
    shown
        .into_iter()
        .flatten()
        .map(|(_, slot)| slot)
        .find(|slot| slot.contains(&tool))
        .or_else(|| super::toolbar::TOOL_SECTIONS.iter().flat_map(|s| s.iter()).find(|slot| slot.contains(&tool)).map(|slot| slot.to_vec()))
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

// fork(toolbar, animation): the switch itself moved to `hr_anim::switch` (Pixel | Vector | Animation).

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
