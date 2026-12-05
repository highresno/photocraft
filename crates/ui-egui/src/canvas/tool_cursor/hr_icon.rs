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
/// fork: the Eyedropper's and Swatch Picker's colour chip, right of the icon box and centred on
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

/// fork: the Eyedropper's and Swatch Picker's pointer: the arrow and icon box, with a chip of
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
    if super::native(ctx) {
        let scale = super::native_scale(ctx);
        let image = match chip {
            None => cached(ctx, name, cross, false, scale),
            Some(color) => cached(ctx, name, cross, true, scale).map(|base| with_chip(ctx, &base, cross, scale, color)),
        };
        if let Some(image) = image {
            ctx.set_cursor_image(Some(image));
            return Some(CursorIcon::None);
        }
    }
    // Where bitmaps can't be uploaded: the same pointer painted at `at`.
    paint(ctx, name, cross, at, chip);
    Some(CursorIcon::None)
}

/// The base bitmap with its empty chip filled with `color`, antialiased on the chip's rounded
/// corners. The last result is kept so a still pointer over one colour reuses the same image.
fn with_chip(ctx: &egui::Context, base: &CustomCursorImage, cross: bool, scale: f32, color: Color32) -> CustomCursorImage {
    #[derive(Clone)]
    struct Last(CustomCursorImage, Color32, CustomCursorImage);
    let id = egui::Id::unique("hr-tool-pointer-chip");
    if let Some(Last(b, c, image)) = ctx.data(|d| d.get_temp::<Last>(id))
        && c == color
        && b.rgba.as_ptr() == base.rgba.as_ptr()
    {
        return image;
    }
    let (_, corner) = layout(cross);
    let inner = Rect::from_min_size((chip_corner(corner) + Vec2::splat(CHIP_MAT)).to_pos2(), Vec2::splat(CHIP - 2.0 * CHIP_MAT));
    let radius = (CHIP_RADIUS - CHIP_MAT).max(1.0);
    let [w, h] = [usize::from(base.size[0]), usize::from(base.size[1])];
    let mut rgba = base.rgba.to_vec();
    let (x0, y0) = ((inner.min.x * scale).floor().max(0.0) as usize, (inner.min.y * scale).floor().max(0.0) as usize);
    let (x1, y1) = (((inner.max.x * scale).ceil() as usize).min(w), ((inner.max.y * scale).ceil() as usize).min(h));
    let half = inner.size() / 2.0 - Vec2::splat(radius);
    for py in y0..y1 {
        for px in x0..x1 {
            // Signed distance to the rounded square, in points, at the pixel's centre.
            let q = (pos2((px as f32 + 0.5) / scale, (py as f32 + 0.5) / scale) - inner.center()).abs() - half;
            let d = q.max(Vec2::ZERO).length() + q.x.max(q.y).min(0.0) - radius;
            let cover = (0.5 - d * scale).clamp(0.0, 1.0);
            if cover <= 0.0 {
                continue;
            }
            let Some(px) = rgba.get_mut((py * w + px) * 4..(py * w + px) * 4 + 4) else { continue };
            let mix = |a: u8, b: u8| (f32::from(a) * (1.0 - cover) + f32::from(b) * cover).round() as u8;
            px[0] = mix(px[0], color.r());
            px[1] = mix(px[1], color.g());
            px[2] = mix(px[2], color.b());
            px[3] = px[3].max((cover * 255.0).round() as u8);
        }
    }
    let image = CustomCursorImage { rgba: Arc::from(rgba), size: base.size, hotspot: base.hotspot };
    ctx.data_mut(|d| d.insert_temp(id, Last(base.clone(), color, image.clone())));
    image
}

/// The arrow (or crosshair) and icon box painted above everything with the click point on `at`,
/// and the colour chip when `chip` has a colour.
fn paint(ctx: &egui::Context, name: &str, cross: bool, at: Pos2, chip: Option<Color32>) {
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
        if let Some(color) = chip {
            let c = Rect::from_min_size(origin + chip_corner(corner), Vec2::splat(CHIP));
            painter.rect(c, CHIP_RADIUS, Color32::WHITE, Stroke::new(1.0, Color32::from_black_alpha(140)), egui::StrokeKind::Inside);
            painter.rect_filled(c.shrink(CHIP_MAT), CHIP_RADIUS - CHIP_MAT, color);
        }
    });
}

#[derive(Clone, Default)]
struct Cache(Vec<(&'static str, bool, bool, u32, Option<CustomCursorImage>)>);

/// One bitmap per icon, style and density, failures included so a broken SVG isn't retried every frame.
fn cached(ctx: &egui::Context, name: &'static str, cross: bool, chip: bool, scale: f32) -> Option<CustomCursorImage> {
    let id = egui::Id::unique("hr-tool-pointer-cache");
    let key = scale.to_bits();
    if let Some(hit) = ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Cache>(id).0.iter().find(|(n, c, ch, k, _)| *n == name && *c == cross && *ch == chip && *k == key).map(|(.., i)| i.clone())
    }) {
        return hit;
    }
    let image = rasterize_with(name, cross, chip, scale);
    ctx.data_mut(|d| {
        let cache = d.get_temp_mut_or_default::<Cache>(id);
        if cache.0.len() >= 128 {
            cache.0.clear();
        }
        cache.0.push((name, cross, chip, key, image.clone()));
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
#[cfg(test)]
fn rasterize(name: &str, cross: bool, scale: f32) -> Option<CustomCursorImage> {
    rasterize_with(name, cross, false, scale)
}

/// The pointer bitmap, with an empty colour chip (white mat, dark edge) beside the box when `chip`.
fn rasterize_with(name: &str, cross: bool, chip: bool, scale: f32) -> Option<CustomCursorImage> {
    if !scale.is_finite() || scale <= 0.0 || scale > 16.0 {
        return None;
    }
    let (hot, corner) = layout(cross);
    let chip_at = chip_corner(corner);
    let w_extra = if chip { CHIP_GAP + CHIP } else { 0.0 };
    let (w_pt, h_pt) = (corner.x + BOX + w_extra + 2.0, corner.y + BOX + 2.0);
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
    let chip_svg = if chip {
        let (cx, cy) = (chip_at.x, chip_at.y);
        format!(
            "<rect x=\"{:.3}\" y=\"{:.3}\" width=\"{:.3}\" height=\"{:.3}\" rx=\"{:.3}\" fill=\"none\" stroke=\"#ffffff\" stroke-opacity=\"0.6\" stroke-width=\"1\"/>\
             <rect x=\"{:.3}\" y=\"{:.3}\" width=\"{:.3}\" height=\"{:.3}\" rx=\"{:.3}\" fill=\"#ffffff\" stroke=\"#000000\" stroke-opacity=\"0.55\" stroke-width=\"1\"/>",
            cx - 0.5,
            cy - 0.5,
            CHIP + 1.0,
            CHIP + 1.0,
            CHIP_RADIUS + 0.5,
            cx + 0.5,
            cy + 0.5,
            CHIP - 1.0,
            CHIP - 1.0,
            CHIP_RADIUS - 0.5,
        )
    } else {
        String::new()
    };
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w_pt:.3} {h_pt:.3}\">{lead}\
         <rect x=\"{:.3}\" y=\"{:.3}\" width=\"{:.3}\" height=\"{:.3}\" rx=\"{:.3}\" fill=\"none\" stroke=\"#ffffff\" stroke-opacity=\"0.6\" stroke-width=\"1\"/>\
         <rect x=\"{:.3}\" y=\"{:.3}\" width=\"{:.3}\" height=\"{:.3}\" rx=\"{:.3}\" fill=\"#ffffff\" stroke=\"#000000\" stroke-opacity=\"0.55\" stroke-width=\"1\"/>{icon}{chip_svg}</svg>",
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

    #[test]
    fn picker_chip_shows_the_colour_beside_the_box_and_keeps_the_hotspot() {
        let ctx = egui::Context::default();
        let name = crate::icons::tool_icon(Tool::Eyedropper);
        for scale in [1.0, 2.0] {
            let plain = rasterize(name, false, scale).expect("plain");
            let base = rasterize_with(name, false, true, scale).expect("with chip");
            assert!(base.size[0] > plain.size[0], "the chip widens the pointer");
            assert_eq!(base.hotspot, plain.hotspot, "the click point does not move");
            let red = with_chip(&ctx, &base, false, scale, Color32::RED);
            let (_, corner) = layout(false);
            let c = chip_corner(corner) + Vec2::splat(CHIP / 2.0);
            let i = (((c.y * scale) as usize) * usize::from(red.size[0]) + (c.x * scale) as usize) * 4;
            assert_eq!(red.rgba.get(i..i + 4), Some(&[255, 0, 0, 255][..]), "chip centre at {scale}");
        }
    }
}
