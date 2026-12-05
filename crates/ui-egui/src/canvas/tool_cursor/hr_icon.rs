//! fork: on the canvas every tool shows a small modern arrow, or a crosshair (Preferences ›
//! Cursors › Crosshair Pointer with Tool Icon), with the tool's toolbar icon in a white box below
//! and to the right of it (UPSTREAM.md › Tool icon cursors). The click lands on the arrow's tip
//! (the crosshair's centre), whatever the tool. Picked by Magnus in the cursor lab
//! (https://claude.ai/artifact/66kDWhyLmTi6qFqsR5kvWC): light arrow, box 28, distance 6, no shadow.
//! Drawn as an OS cursor bitmap so it tracks the hardware pointer and stays sharp at any display
//! scaling; painted where bitmaps can't be uploaded.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use egui::{Color32, CursorIcon, CustomCursorImage, Pos2, Rect, Stroke, Vec2, pos2, vec2};

use crate::state::Tool;

/// The lead pointer, in points: a rounded arrowhead (no tail) with its tip at `ARROW_TIP`, or a
/// crosshair centred on `CROSS_CENTRE`.
const ARROW: &str =
    "M3.1 2.3C2.5 2 1.9 2.6 2.2 3.2L8.3 17.6C8.6 18.3 9.6 18.2 9.8 17.5L11.4 11.9C11.5 11.5 11.8 11.2 12.2 11.1L17.8 9.5C18.5 9.3 18.6 8.3 17.9 8Z";
const ARROW_TIP: Vec2 = vec2(2.4, 2.4);
const CROSS: &str = "M7 0.8V5M7 9V13.2M0.8 7H5M9 7H13.2";
const CROSS_CENTRE: Vec2 = vec2(7.0, 7.0);
/// The icon box: side, corner radius, the icon inside it, and how far it sits from the pointer.
const BOX: f32 = 28.0;
const BOX_RADIUS: f32 = 6.0;
const BOX_ICON: f32 = 19.0;
const BOX_DISTANCE: f32 = 6.0;
const INK: &str = "#111111";

static CROSSHAIR: AtomicBool = AtomicBool::new(false);

/// Preferences › Cursors › Crosshair Pointer with Tool Icon, set by the app every frame.
pub(crate) fn set_crosshair(on: bool) {
    CROSSHAIR.store(on, Ordering::Relaxed);
}

fn crosshair() -> bool {
    CROSSHAIR.load(Ordering::Relaxed)
}

/// The click point and the box's top-left corner, in points from the bitmap's origin.
fn layout(cross: bool) -> (Vec2, Vec2) {
    if cross { (CROSS_CENTRE, CROSS_CENTRE + Vec2::splat(8.0 + BOX_DISTANCE)) } else { (ARROW_TIP, ARROW_TIP + vec2(10.0, 12.0) + Vec2::splat(BOX_DISTANCE)) }
}

/// The tools that get the arrow and icon box (the pens too, through [`pen`]). Tools with their
/// own pointer keep it: brush outlines, eyedropper, sampler, bucket, hand, zoom, rotate, count,
/// type I-beam, red eye.
pub(crate) fn has_box(tool: Tool) -> bool {
    matches!(
        tool,
        Tool::PathSelection
            | Tool::DirectSelection
            | Tool::SliceSelect
            | Tool::Move
            | Tool::ContentAwareMove
            | Tool::RectMarquee
            | Tool::ObjectSelection
            | Tool::Frame
            | Tool::Rectangle
            | Tool::Artboard
            | Tool::Crop
            | Tool::PerspectiveCrop
            | Tool::Ruler
            | Tool::EllipseMarquee
            | Tool::EllipseShape
            | Tool::Triangle
            | Tool::Polygon
            | Tool::Star
            | Tool::CustomShape
            | Tool::Line
            | Tool::SingleRowMarquee
            | Tool::SingleColumnMarquee
            | Tool::Lasso
            | Tool::Patch
            | Tool::MagneticLasso
            | Tool::PolygonLasso
            | Tool::MagicWand
            | Tool::Slice
            | Tool::MagicEraser
            | Tool::Gradient
            | Tool::Note
            | Tool::SwatchPicker
    ) || is_pen(tool)
}

fn is_pen(tool: Tool) -> bool {
    matches!(tool, Tool::Pen | Tool::FreeformPen | Tool::CurvaturePen | Tool::AddAnchorPoint | Tool::DeleteAnchorPoint | Tool::ConvertPoint)
}

/// Turn a plain pointer (`icon`: arrow, crosshair or move; the copy arrow keeps its meaning) for
/// `tool` into the arrow with its icon box. Any other pointer, or a tool without a box, is
/// returned unchanged.
pub(crate) fn apply(painter: &egui::Painter, tool: Tool, at: Pos2, icon: CursorIcon) -> CursorIcon {
    if !matches!(icon, CursorIcon::Default | CursorIcon::Crosshair | CursorIcon::Move) || !has_box(tool) {
        return icon;
    }
    show(painter.ctx(), tool, at).unwrap_or(icon)
}

/// The Pen tools' pointer: the same arrow and icon box (`None` for other tools).
pub(crate) fn pen(ctx: &egui::Context, tool: Tool, at: Pos2) -> Option<CursorIcon> {
    if !is_pen(tool) {
        return None;
    }
    show(ctx, tool, at)
}

fn show(ctx: &egui::Context, tool: Tool, at: Pos2) -> Option<CursorIcon> {
    let name = crate::icons::tool_icon(tool);
    if !crate::icons::exists(name) {
        return None;
    }
    let cross = crosshair();
    if super::native(ctx)
        && let Some(image) = cached(ctx, name, cross, super::native_scale(ctx))
    {
        ctx.set_cursor_image(Some(image));
        return Some(CursorIcon::None);
    }
    // Where bitmaps can't be uploaded: the same pointer painted at `at`.
    paint(ctx, name, cross, at);
    Some(CursorIcon::None)
}

/// The arrow (or crosshair) and icon box painted above everything with the click point on `at`.
fn paint(ctx: &egui::Context, name: &str, cross: bool, at: Pos2) {
    let (hot, corner) = layout(cross);
    let origin = at - hot;
    let area = egui::Area::new(egui::Id::unique("hr-tool-pointer")).order(egui::Order::Tooltip).fixed_pos(origin).constrain(false).interactable(false);
    area.show(ctx, |ui| {
        let painter = ui.painter();
        let ink = Color32::from_rgb(0x11, 0x11, 0x11);
        if cross {
            let c = origin + CROSS_CENTRE;
            for (a, b) in
                [(vec2(0.0, -6.2), vec2(0.0, -2.0)), (vec2(0.0, 2.0), vec2(0.0, 6.2)), (vec2(-6.2, 0.0), vec2(-2.0, 0.0)), (vec2(2.0, 0.0), vec2(6.2, 0.0))]
            {
                painter.line_segment([c + a, c + b], Stroke::new(3.0, Color32::WHITE));
                painter.line_segment([c + a, c + b], Stroke::new(1.2, ink));
            }
        } else {
            let pts = [pos2(2.4, 2.4), pos2(9.0, 18.0), pos2(11.6, 11.6), pos2(18.2, 8.8)].map(|p| origin + p.to_vec2());
            painter.add(egui::Shape::convex_polygon(pts.to_vec(), Color32::WHITE, Stroke::new(1.5, ink)));
        }
        let r = Rect::from_min_size(origin + corner, Vec2::splat(BOX));
        painter.rect(r, BOX_RADIUS, Color32::WHITE, Stroke::new(1.0, Color32::from_black_alpha(140)), egui::StrokeKind::Inside);
        crate::icons::image(name, BOX_ICON, ink).paint_at(ui, Rect::from_center_size(r.center(), Vec2::splat(BOX_ICON)));
    });
}

#[derive(Clone, Default)]
struct Cache(Vec<(&'static str, bool, u32, Option<CustomCursorImage>)>);

/// One bitmap per icon, style and density, failures included so a broken SVG isn't retried every frame.
fn cached(ctx: &egui::Context, name: &'static str, cross: bool, scale: f32) -> Option<CustomCursorImage> {
    let id = egui::Id::unique("hr-tool-pointer-cache");
    let key = scale.to_bits();
    if let Some(hit) =
        ctx.data_mut(|d| d.get_temp_mut_or_default::<Cache>(id).0.iter().find(|(n, c, k, _)| *n == name && *c == cross && *k == key).map(|(.., i)| i.clone()))
    {
        return hit;
    }
    let image = rasterize(name, cross, scale);
    ctx.data_mut(|d| {
        let cache = d.get_temp_mut_or_default::<Cache>(id);
        if cache.0.len() >= 128 {
            cache.0.clear();
        }
        cache.0.push((name, cross, key, image.clone()));
    });
    image
}

/// The tool icon's SVG as a nested, positioned element: black strokes at the app's 1.75 weight.
fn nested_icon(name: &str, x: f32, y: f32, side: f32) -> Option<String> {
    let svg = std::str::from_utf8(crate::icons::raw_svg(name)?).ok()?;
    let start = svg.find("<svg")?;
    let svg = svg.get(start..)?;
    let end = svg.find('>')?;
    let (root, rest) = svg.split_at(end);
    // The root's own size goes; ours places it.
    let mut root = root.to_string();
    for attr in ["width=\"24\"", "height=\"24\""] {
        root = root.replacen(attr, "", 1);
    }
    let root = root.replacen("<svg", &format!("<svg x=\"{x:.3}\" y=\"{y:.3}\" width=\"{side:.3}\" height=\"{side:.3}\""), 1);
    Some(format!("{root}{rest}").replace("currentColor", INK).replace("stroke-width=\"2\"", "stroke-width=\"1.75\""))
}

/// The pointer as a cursor bitmap at `scale` pixels per point, hotspot on the click point.
pub(crate) fn rasterize(name: &str, cross: bool, scale: f32) -> Option<CustomCursorImage> {
    if !scale.is_finite() || scale <= 0.0 || scale > 16.0 {
        return None;
    }
    let (hot, corner) = layout(cross);
    let (w_pt, h_pt) = (corner.x + BOX + 2.0, corner.y + BOX + 2.0);
    let (w, h) = ((w_pt * scale).ceil(), (h_pt * scale).ceil());
    if w < 1.0 || h < 1.0 || w > f32::from(super::MAX_SIDE) || h > f32::from(super::MAX_SIDE) {
        return None;
    }
    let inset = (BOX - BOX_ICON) / 2.0;
    let icon = nested_icon(name, corner.x + inset, corner.y + inset, BOX_ICON)?;
    let lead = if cross {
        format!(
            "<path d=\"{CROSS}\" stroke=\"#ffffff\" stroke-width=\"3\" stroke-linecap=\"round\" fill=\"none\"/><path d=\"{CROSS}\" stroke=\"{INK}\" stroke-width=\"1.2\" stroke-linecap=\"round\" fill=\"none\"/><circle cx=\"7\" cy=\"7\" r=\"0.9\" fill=\"{INK}\"/>"
        )
    } else {
        format!("<path d=\"{ARROW}\" fill=\"#ffffff\" stroke=\"{INK}\" stroke-width=\"1.5\" stroke-linejoin=\"round\"/>")
    };
    let (bx, by) = (corner.x, corner.y);
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w_pt:.3} {h_pt:.3}\">{lead}\
         <rect x=\"{:.3}\" y=\"{:.3}\" width=\"{:.3}\" height=\"{:.3}\" rx=\"{:.3}\" fill=\"none\" stroke=\"#ffffff\" stroke-opacity=\"0.6\" stroke-width=\"1\"/>\
         <rect x=\"{:.3}\" y=\"{:.3}\" width=\"{:.3}\" height=\"{:.3}\" rx=\"{:.3}\" fill=\"#ffffff\" stroke=\"#000000\" stroke-opacity=\"0.55\" stroke-width=\"1\"/>{icon}</svg>",
        bx - 0.5,
        by - 0.5,
        BOX + 1.0,
        BOX + 1.0,
        BOX_RADIUS + 0.5,
        bx + 0.5,
        by + 0.5,
        BOX - 1.0,
        BOX - 1.0,
        BOX_RADIUS - 0.5,
    );
    let (wp, hp) = (w as u32, h as u32);
    let image = egui_extras::image::load_svg_bytes_with_size(
        svg.as_bytes(),
        egui::load::SizeHint::Size { width: wp, height: hp, maintain_aspect_ratio: false },
        &Default::default(),
    )
    .ok()?;
    let [iw, ih] = image.size;
    let rgba: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_srgba_unmultiplied()).collect();
    let hotspot = [((hot.x * scale).round() as u16).min(iw as u16 - 1), ((hot.y * scale).round() as u16).min(ih as u16 - 1)];
    Some(CustomCursorImage { rgba: Arc::from(rgba), size: [iw as u16, ih as u16], hotspot })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_boxed_tool_pointer_rasterizes_with_its_hotspot_on_the_pointer() {
        for tool in Tool::ALL {
            if !has_box(tool) {
                continue;
            }
            let name = crate::icons::tool_icon(tool);
            for cross in [false, true] {
                for scale in [1.0, 1.5, 2.0] {
                    let img = rasterize(name, cross, scale).unwrap_or_else(|| panic!("{tool:?} at {scale}"));
                    let [hx, hy] = img.hotspot;
                    assert!(hx < img.size[0] && hy < img.size[1], "{tool:?}");
                    // The click point is near the top-left, away from the box.
                    assert!(hx < img.size[0] / 3 && hy < img.size[1] / 3, "{tool:?}");
                }
            }
        }
    }
}
