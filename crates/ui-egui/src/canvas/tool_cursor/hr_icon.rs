//! fork(toolbar): on the canvas every tool shows a small modern arrow, or a crosshair (Preferences ›
//! Cursors › Crosshair Pointer with Tool Icon), with the tool's toolbar icon in a white box below
//! and to the right of it (UPSTREAM.md › Tool icon cursors). The click lands on the arrow's tip
//! (the crosshair's centre), whatever the tool. Picked by Magnus in the cursor lab
//! (https://claude.ai/artifact/66kDWhyLmTi6qFqsR5kvWC): light arrow, box 28, distance 6, no shadow.
//! The arrow (or crosshair) is an OS cursor bitmap, so it tracks the hardware pointer and stays
//! sharp at any display scaling. The icon box (and the pickers' colour chip) is painted by the app
//! beside it, so it can fade out while a mouse button is held (a pen drag, a marquee, a move) and
//! fade back in on release. Where bitmaps can't be uploaded the arrow is painted too.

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
/// fork(colour): the Eyedropper's and Swatch Picker's colour chip, right of the icon box and centred on
/// it: side, corner radius, gap to the box, and the white mat between its edge and the colour.
const CHIP: f32 = 20.0;
const CHIP_RADIUS: f32 = 5.0;
const CHIP_GAP: f32 = 4.0;
const CHIP_MAT: f32 = 2.5;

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

/// The colour chip's top-left corner for a box at `corner`.
fn chip_corner(corner: Vec2) -> Vec2 {
    corner + vec2(BOX + CHIP_GAP, (BOX - CHIP) / 2.0)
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
            | Tool::StylePicker // fork(colour): Style Picker tool
            | Tool::ShapeBuilder // fork(vector-tools): Shape Builder tool
            | Tool::Scissors // fork(vector-tools): Scissors tool
            | Tool::Width // fork(vector-tools): Width tool
            | Tool::VectorPencil // fork(vector-tools): Illustrator-style vector tools
            | Tool::Smooth
            | Tool::Knife
            | Tool::Rotate
            | Tool::Reflect
            | Tool::Scale
            | Tool::Shear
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
    show_with(ctx, tool, at, None)
}

/// fork(colour): the Eyedropper's and Swatch Picker's pointer: the arrow and icon box, with a chip of
/// `color` (what a click would pick) beside the box; no chip where there is nothing to pick.
pub(crate) fn picker(ctx: &egui::Context, tool: Tool, at: Pos2, color: Option<Color32>) -> Option<CursorIcon> {
    if !matches!(tool, Tool::Eyedropper | Tool::SwatchPicker) {
        return None;
    }
    show_with(ctx, tool, at, color)
}

fn show_with(ctx: &egui::Context, tool: Tool, at: Pos2, chip: Option<Color32>) -> Option<CursorIcon> {
    let name = crate::icons::tool_icon(tool);
    if !crate::icons::exists(name) {
        return None;
    }
    let cross = crosshair();
    let os = super::native(ctx) && {
        match cached(ctx, cross, super::native_scale(ctx)) {
            Some(image) => {
                ctx.set_cursor_image(Some(image));
                true
            }
            None => false,
        }
    };
    paint(ctx, name, cross, at, chip, !os);
    Some(CursorIcon::None)
}

/// How long the icon box takes to fade out on a press and back in on release, in seconds.
const FADE: f32 = 0.12;

/// The icon box, and the colour chip when `chip` has a colour, painted above everything beside
/// the click point `at`; also the arrow (or crosshair) when `lead` (no OS bitmap). The box fades
/// out while any mouse button is down.
fn paint(ctx: &egui::Context, name: &str, cross: bool, at: Pos2, chip: Option<Color32>, lead: bool) {
    let shown = ctx.animate_bool_with_time(egui::Id::unique("hr-tool-pointer-box"), !ctx.input(|i| i.pointer.any_down()), FADE);
    if shown <= 0.0 && !lead {
        return;
    }
    let (hot, corner) = layout(cross);
    let origin = at - hot;
    let area = egui::Area::new(egui::Id::unique("hr-tool-pointer")).order(egui::Order::Tooltip).fixed_pos(origin).constrain(false).interactable(false);
    area.show(ctx, |ui| {
        let ink = Color32::from_rgb(0x11, 0x11, 0x11);
        if lead {
            let painter = ui.painter();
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
        }
        if shown <= 0.0 {
            return;
        }
        ui.multiply_opacity(shown);
        let painter = ui.painter();
        let tile = |r: Rect, radius: f32| {
            painter.rect_stroke(r.expand(0.5), radius + 0.5, Stroke::new(1.0, Color32::from_white_alpha(150)), egui::StrokeKind::Outside);
            painter.rect(r, radius, Color32::WHITE, Stroke::new(1.0, Color32::from_black_alpha(140)), egui::StrokeKind::Inside);
        };
        let r = Rect::from_min_size(origin + corner, Vec2::splat(BOX));
        tile(r, BOX_RADIUS);
        crate::icons::image(name, BOX_ICON, ink).paint_at(ui, Rect::from_center_size(r.center(), Vec2::splat(BOX_ICON)));
        if let Some(color) = chip {
            let c = Rect::from_min_size(origin + chip_corner(corner), Vec2::splat(CHIP));
            tile(c, CHIP_RADIUS);
            painter.rect_filled(c.shrink(CHIP_MAT), CHIP_RADIUS - CHIP_MAT, color);
        }
    });
}

#[derive(Clone, Default)]
struct Cache(Vec<(bool, u32, Option<CustomCursorImage>)>);

/// One arrow (or crosshair) bitmap per style and density, failures included so a broken SVG
/// isn't retried every frame.
fn cached(ctx: &egui::Context, cross: bool, scale: f32) -> Option<CustomCursorImage> {
    let id = egui::Id::unique("hr-tool-pointer-cache");
    let key = scale.to_bits();
    if let Some(hit) = ctx.data_mut(|d| d.get_temp_mut_or_default::<Cache>(id).0.iter().find(|(c, k, _)| *c == cross && *k == key).map(|(.., i)| i.clone())) {
        return hit;
    }
    let image = rasterize(cross, scale);
    ctx.data_mut(|d| {
        let cache = d.get_temp_mut_or_default::<Cache>(id);
        if cache.0.len() >= 16 {
            cache.0.clear();
        }
        cache.0.push((cross, key, image.clone()));
    });
    image
}

/// The arrow (or crosshair) as a cursor bitmap at `scale` pixels per point, hotspot on its tip
/// (centre).
fn rasterize(cross: bool, scale: f32) -> Option<CustomCursorImage> {
    if !scale.is_finite() || scale <= 0.0 || scale > 16.0 {
        return None;
    }
    let (hot, _) = layout(cross);
    let side_pt = if cross { 14.0 } else { 20.0 };
    let side = (side_pt * scale).ceil();
    if side < 1.0 || side > f32::from(super::MAX_SIDE) {
        return None;
    }
    let lead = if cross {
        format!(
            "<path d=\"{CROSS}\" stroke=\"#ffffff\" stroke-width=\"3\" stroke-linecap=\"round\" fill=\"none\"/><path d=\"{CROSS}\" stroke=\"{INK}\" stroke-width=\"1.2\" stroke-linecap=\"round\" fill=\"none\"/><circle cx=\"7\" cy=\"7\" r=\"0.9\" fill=\"{INK}\"/>"
        )
    } else {
        format!("<path d=\"{ARROW}\" fill=\"#ffffff\" stroke=\"{INK}\" stroke-width=\"1.5\" stroke-linejoin=\"round\"/>")
    };
    let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{side}\" height=\"{side}\" viewBox=\"0 0 {side_pt} {side_pt}\">{lead}</svg>");
    let px = side as u32;
    let image = egui_extras::image::load_svg_bytes_with_size(
        svg.as_bytes(),
        egui::load::SizeHint::Size { width: px, height: px, maintain_aspect_ratio: false },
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
    fn arrow_and_crosshair_bitmaps_put_the_hotspot_on_the_pointer() {
        for cross in [false, true] {
            for scale in [1.0, 1.5, 2.0] {
                let img = rasterize(cross, scale).unwrap_or_else(|| panic!("cross {cross} at {scale}"));
                let [hx, hy] = img.hotspot;
                let i = (usize::from(hy) * usize::from(img.size[0]) + usize::from(hx)) * 4;
                assert!(hx < img.size[0] && hy < img.size[1]);
                // The tip (centre) is drawn: ink or its white edge right at the hotspot.
                assert!(img.rgba.get(i + 3).is_some_and(|a| *a > 0), "cross {cross} at {scale}");
            }
        }
    }
}
