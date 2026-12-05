//! fork: every tool's own toolbar icon is its pointer, the way the Pen and Eyedropper already are
//! (UPSTREAM.md › Tool icon cursors). Each icon's natural point (the arrow's tip, the wand's tip,
//! the crop marks' corner, a lasso's rope end) is the hotspot. Where an icon has no point of its
//! own there (a circle's bounding corner, the Move cross's empty centre), a small dot marks it.
//! Drawn as an OS cursor bitmap (white glyph, dark outline) so it tracks the hardware pointer and
//! stays sharp at any display scaling; painted where bitmaps can't be uploaded.

use std::sync::Arc;

use egui::{CursorIcon, CustomCursorImage, Pos2, Vec2, vec2};

use crate::state::Tool;

/// Icon side in points, as the Pen's cursor.
const LOGICAL_SIZE: f32 = 22.0;
/// Dark outline alpha, as the Pen's cursor.
const OUTLINE_ALPHA: f32 = 200.0 / 255.0;
const OUTLINE_OFFSETS: [(i32, i32); 8] = [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, 1), (-1, 1), (1, -1)];
/// The hotspot dot: white radius and dark ring width, in points.
const DOT_RADIUS: f32 = 1.6;
const DOT_RING: f32 = 1.2;

/// A tool's icon cursor: its icon name, the hotspot in the icon's 24-unit box, and whether a dot
/// marks the hotspot (when the icon draws nothing there).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spec {
    pub name: &'static str,
    pub hot: Vec2,
    pub dot: bool,
}

const fn s(name: &'static str, x: f32, y: f32, dot: bool) -> Spec {
    Spec { name, hot: Vec2 { x, y }, dot }
}

/// The icon cursor for `tool`, or `None` for tools that keep their own pointer (brush outlines,
/// pens, eyedropper, sampler, bucket, hand, zoom, rotate, count, type I-beam, red eye).
pub(crate) fn spec(tool: Tool) -> Option<Spec> {
    let name = crate::icons::tool_icon(tool);
    Some(match tool {
        // The arrows: their tips.
        Tool::PathSelection => s(name, 4.4, 4.4, false),
        Tool::DirectSelection => s(name, 3.6, 3.6, false),
        Tool::SliceSelect => s(name, 4.0, 12.0, false),
        // The Move cross: its centre, which the arrows leave empty.
        Tool::Move => s(name, 12.0, 12.0, true),
        Tool::ContentAwareMove => s(name, 12.0, 14.0, false),
        // Tools that drag out a box from a corner: the icon's top-left corner.
        Tool::RectMarquee => s(name, 3.6, 3.6, false),
        Tool::ObjectSelection => s(name, 4.3, 4.3, false),
        Tool::Frame => s(name, 3.6, 3.6, false),
        Tool::Rectangle => s(name, 3.6, 5.6, false),
        Tool::Artboard => s(name, 8.3, 8.3, false),
        Tool::Crop => s(name, 8.0, 8.0, false),
        Tool::PerspectiveCrop => s(name, 5.3, 4.3, false),
        Tool::Ruler => s(name, 4.3, 4.3, false),
        // Round or pointed shapes have nothing at their bounding corner: a dot there.
        Tool::EllipseMarquee | Tool::EllipseShape => s(name, 3.0, 3.0, true),
        Tool::Triangle => s(name, 2.0, 3.0, true),
        Tool::Polygon => s(name, 2.0, 2.0, true),
        Tool::Star => s(name, 2.0, 2.0, true),
        Tool::CustomShape => s(name, 2.0, 5.0, true),
        Tool::Line => s(name, 7.0, 19.0, false),
        // Single row / column: where the dashed line crosses the middle.
        Tool::SingleRowMarquee | Tool::SingleColumnMarquee => s(name, 12.0, 12.0, true),
        // The lassos: the end of the rope (the Polygonal Lasso's top corner).
        Tool::Lasso => s(name, 6.0, 21.0, false),
        Tool::Patch => s(name, 7.0, 22.0, false),
        Tool::MagneticLasso => s(name, 7.7, 21.7, false),
        Tool::PolygonLasso => s(name, 12.0, 2.4, false),
        // Pointed tools: their tip.
        Tool::MagicWand => s(name, 19.5, 4.5, false),
        Tool::Slice => s(name, 4.0, 20.0, false),
        Tool::MagicEraser => s(name, 3.5, 14.5, false),
        Tool::Gradient => s(name, 3.0, 12.0, true),
        Tool::Note => s(name, 8.0, 21.0, false),
        _ => return None,
    })
}

/// Turn a plain pointer (`icon`: arrow, crosshair or move; the copy arrow keeps its meaning) for `tool` into its icon cursor.
/// Any other pointer, or a tool without one, is returned unchanged.
pub(crate) fn apply(painter: &egui::Painter, tool: Tool, at: Pos2, icon: CursorIcon) -> CursorIcon {
    if !matches!(icon, CursorIcon::Default | CursorIcon::Crosshair | CursorIcon::Move) {
        return icon;
    }
    let Some(spec) = spec(tool) else { return icon };
    let ctx = painter.ctx();
    if super::native(ctx)
        && let Some(image) = cached(ctx, spec, super::native_scale(ctx))
    {
        ctx.set_cursor_image(Some(image));
        return CursorIcon::None;
    }
    // Where bitmaps can't be uploaded: the same icon painted at the pointer.
    if !crate::icons::exists(spec.name) {
        return icon;
    }
    crate::icons::cursor(ctx, spec.name, at, spec.hot / 24.0, LOGICAL_SIZE);
    if spec.dot {
        painter.circle_filled(at, DOT_RADIUS + DOT_RING, egui::Color32::from_black_alpha(200));
        painter.circle_filled(at, DOT_RADIUS, egui::Color32::WHITE);
    }
    CursorIcon::None
}

#[derive(Clone, Default)]
struct Cache(Vec<(&'static str, u32, Option<CustomCursorImage>)>);

/// One bitmap per icon and density, failures included so a broken SVG isn't retried every frame.
fn cached(ctx: &egui::Context, spec: Spec, scale: f32) -> Option<CustomCursorImage> {
    let id = egui::Id::unique("hr-icon-cursor-cache");
    let key = scale.to_bits();
    if let Some(hit) = ctx.data_mut(|d| d.get_temp_mut_or_default::<Cache>(id).0.iter().find(|(n, k, _)| *n == spec.name && *k == key).map(|(.., i)| i.clone())) {
        return hit;
    }
    let image = rasterize(spec, scale);
    ctx.data_mut(|d| {
        let cache = d.get_temp_mut_or_default::<Cache>(id);
        if cache.0.len() >= 96 {
            cache.0.clear();
        }
        cache.0.push((spec.name, key, image.clone()));
    });
    image
}

/// The icon as a cursor bitmap at `scale` pixels per point: white glyph, dark outline, the
/// hotspot dot if asked, hotspot on the icon's point.
pub(crate) fn rasterize(spec: Spec, scale: f32) -> Option<CustomCursorImage> {
    if !scale.is_finite() || scale <= 0.0 || scale > 16.0 {
        return None;
    }
    let icon_px = (LOGICAL_SIZE * scale).round();
    if !(1.0..=512.0).contains(&icon_px) {
        return None;
    }
    let icon_px = icon_px as u32;
    let icon = crate::icons::rasterize_svg(spec.name, icon_px, icon_px)?;
    let [iw, ih] = icon.size;
    if iw == 0 || ih == 0 {
        return None;
    }
    let offset = scale.round().max(1.0) as usize;
    // Room for the outline, and for the dot around a hotspot on the icon's edge.
    let pad = ((DOT_RADIUS + DOT_RING + 1.0) * scale).ceil() as usize + offset;
    let width = iw.checked_add(pad.checked_mul(2)?)?;
    let height = ih.checked_add(pad.checked_mul(2)?)?;
    if width > usize::from(super::MAX_SIDE) || height > usize::from(super::MAX_SIDE) {
        return None;
    }
    let hot_x = pad as f32 + spec.hot.x / 24.0 * iw as f32;
    let hot_y = pad as f32 + spec.hot.y / 24.0 * ih as f32;
    let fg_at = |x: usize, y: usize| -> f32 {
        let (Some(fx), Some(fy)) = (x.checked_sub(pad), y.checked_sub(pad)) else { return 0.0 };
        if fx >= iw || fy >= ih {
            return 0.0;
        }
        icon.pixels.get(fy * iw + fx).map_or(0.0, |p| f32::from(p.a()) / 255.0)
    };
    let mut rgba = vec![0u8; width.checked_mul(height)?.checked_mul(4)?];
    for y in 0..height {
        for x in 0..width {
            // Dark outline: the glyph shifted by one point in eight directions, over-blended.
            let mut dark = 0.0f32;
            for (dx, dy) in OUTLINE_OFFSETS {
                let sx = x as i64 - dx as i64 * offset as i64;
                let sy = y as i64 - dy as i64 * offset as i64;
                if sx < 0 || sy < 0 {
                    continue;
                }
                let a = fg_at(sx as usize, sy as usize) * OUTLINE_ALPHA;
                dark = a + dark * (1.0 - a);
            }
            let mut fg = fg_at(x, y);
            if spec.dot {
                // Distance from the pixel centre to the hotspot, in points.
                let d = vec2(x as f32 + 0.5 - hot_x, y as f32 + 0.5 - hot_y).length() / scale;
                let ring = (DOT_RADIUS + DOT_RING + 0.5 - d).clamp(0.0, 1.0) * OUTLINE_ALPHA;
                dark = ring + dark * (1.0 - ring);
                let dot = (DOT_RADIUS + 0.5 - d).clamp(0.0, 1.0);
                fg = dot + fg * (1.0 - dot);
            }
            let a = fg + dark * (1.0 - fg);
            if a > 0.0 {
                let white = ((fg / a) * 255.0).round().clamp(0.0, 255.0) as u8;
                let i = (y * width + x) * 4;
                if let Some(px) = rgba.get_mut(i..i + 4) {
                    px.copy_from_slice(&[white, white, white, (a * 255.0).round().clamp(0.0, 255.0) as u8]);
                }
            }
        }
    }
    let hotspot = [(hot_x.round() as u16).min(width as u16 - 1), (hot_y.round() as u16).min(height as u16 - 1)];
    Some(CustomCursorImage { rgba: Arc::from(rgba), size: [width as u16, height as u16], hotspot })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_cursor_rasterizes_with_its_hotspot_inside() {
        for tool in Tool::ALL {
            let Some(spec) = spec(tool) else { continue };
            assert!(crate::icons::exists(spec.name), "{tool:?}");
            for scale in [1.0, 1.5, 2.0] {
                let img = rasterize(spec, scale).unwrap_or_else(|| panic!("{tool:?} at {scale}"));
                assert!(img.hotspot[0] < img.size[0] && img.hotspot[1] < img.size[1], "{tool:?}");
            }
        }
    }
}
