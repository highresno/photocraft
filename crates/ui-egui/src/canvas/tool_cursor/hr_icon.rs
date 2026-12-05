//! fork: every tool's own toolbar icon is its pointer, the way the Pen and Eyedropper already are
//! (UPSTREAM.md › Tool icon cursors). Each icon's natural point (the arrow's tip, the wand's tip,
//! the crop marks' corner, a lasso's rope end) is the hotspot, and on every tool's pointer (the
//! Pen's and the Eyedropper's too) a small purple dot in the accent colour sits exactly on the
//! hotspot, so the click point is always the dot.
//! Drawn as an OS cursor bitmap (white glyph, dark outline) so it tracks the hardware pointer and
//! stays sharp at any display scaling; painted where bitmaps can't be uploaded.

use std::sync::Arc;

use egui::{Color32, CursorIcon, CustomCursorImage, Pos2, Vec2, vec2};

use crate::state::Tool;

/// Icon side in points, as the Pen's cursor.
const LOGICAL_SIZE: f32 = 22.0;
/// Dark outline alpha, as the Pen's cursor.
const OUTLINE_ALPHA: f32 = 200.0 / 255.0;
const OUTLINE_OFFSETS: [(i32, i32); 8] = [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, 1), (-1, 1), (1, -1)];
/// The hotspot dot: accent-coloured radius, then a thin white ring and a thin dark ring, in points.
const DOT_RADIUS: f32 = 1.5;
const DOT_WHITE: f32 = 0.7;
const DOT_DARK: f32 = 0.8;

/// A tool's icon cursor: its icon name and the hotspot in the icon's 24-unit box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spec {
    pub name: &'static str,
    pub hot: Vec2,
}

const fn s(name: &'static str, x: f32, y: f32) -> Spec {
    Spec { name, hot: Vec2 { x, y } }
}

/// The icon cursor for `tool`, or `None` for tools that keep their own pointer (brush outlines,
/// pens, eyedropper, sampler, bucket, hand, zoom, rotate, count, type I-beam, red eye).
pub(crate) fn spec(tool: Tool) -> Option<Spec> {
    let name = crate::icons::tool_icon(tool);
    // fork: points measured on the Hugeicons glyphs (UPSTREAM.md › Hugeicons) by eye and by
    // their ink's extreme in the tool's direction.
    Some(match tool {
        // The arrows: their tips.
        Tool::PathSelection => s(name, 5.9, 2.6),
        Tool::DirectSelection => s(name, 3.3, 3.3),
        Tool::SliceSelect => s(name, 3.9, 21.1),
        // The Move cross and the swap arrows: their centre.
        Tool::Move | Tool::ContentAwareMove => s(name, 12.0, 12.0),
        // Tools that drag out a box from a corner: the icon's top-left corner.
        Tool::RectMarquee => s(name, 1.6, 1.7),
        Tool::ObjectSelection => s(name, 1.1, 1.2),
        Tool::Frame => s(name, 2.1, 2.1),
        Tool::Rectangle => s(name, 1.1, 3.2),
        Tool::Artboard => s(name, 8.0, 8.0),
        Tool::Crop => s(name, 4.0, 4.0),
        // The Perspective Crop's cross: its centre.
        Tool::PerspectiveCrop => s(name, 12.0, 12.0),
        Tool::Ruler => s(name, 1.8, 14.9),
        // Round or pointed shapes have nothing at their bounding corner: the dot goes there.
        Tool::EllipseMarquee => s(name, 1.5, 1.2),
        Tool::EllipseShape => s(name, 1.1, 1.2),
        Tool::Triangle => s(name, 1.1, 2.1),
        Tool::Polygon => s(name, 1.2, 1.2),
        Tool::Star => s(name, 1.1, 1.7),
        Tool::CustomShape => s(name, 1.1, 3.2),
        Tool::Line => s(name, 3.9, 20.1),
        // Single row / column: where the dashed line crosses the middle.
        Tool::SingleRowMarquee | Tool::SingleColumnMarquee => s(name, 12.0, 12.0),
        // The lassos: the end of the rope (the Polygonal Lasso's top corner).
        Tool::Lasso => s(name, 5.7, 20.8),
        Tool::Patch => s(name, 5.9, 19.4),
        Tool::MagneticLasso => s(name, 6.9, 22.1),
        Tool::PolygonLasso => s(name, 12.0, 1.8),
        // Pointed tools: their tip.
        Tool::MagicWand => s(name, 19.4, 5.6),
        Tool::Slice => s(name, 3.1, 20.2),
        Tool::MagicEraser => s(name, 4.3, 20.6),
        Tool::Gradient => s(name, 3.0, 12.0),
        Tool::Note => s(name, 8.7, 21.7),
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
        ctx.set_cursor_image(Some(with_dot(ctx, image)));
        return CursorIcon::None;
    }
    // Where bitmaps can't be uploaded: the same icon painted at the pointer.
    if !crate::icons::exists(spec.name) {
        return icon;
    }
    crate::icons::cursor(ctx, spec.name, at, spec.hot / 24.0, LOGICAL_SIZE);
    paint_dot(ctx, at);
    CursorIcon::None
}

/// The hotspot dot painted above everything at `at` (where cursor bitmaps can't be uploaded).
pub(crate) fn paint_dot(ctx: &egui::Context, at: Pos2) {
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("hr-cursor-dot")));
    painter.circle_filled(at, DOT_RADIUS + DOT_WHITE + DOT_DARK, Color32::from_black_alpha(200));
    painter.circle_filled(at, DOT_RADIUS + DOT_WHITE, Color32::WHITE);
    painter.circle_filled(at, DOT_RADIUS, accent(ctx));
}

fn accent(ctx: &egui::Context) -> Color32 {
    crate::theme::Tokens::get(ctx).accent.to_opaque()
}

#[derive(Clone, Default)]
struct DotCache(Vec<(usize, Color32, u32, CustomCursorImage)>);

/// `image` (a pointer bitmap) with the purple hotspot dot composited on its hotspot. Cached per
/// source bitmap, colour and density, so it is drawn once, not every frame.
pub(crate) fn with_dot(ctx: &egui::Context, image: CustomCursorImage) -> CustomCursorImage {
    let color = accent(ctx);
    let scale = super::native_scale(ctx);
    let src = Arc::as_ptr(&image.rgba).cast::<u8>() as usize;
    let id = egui::Id::unique("hr-cursor-dot-cache");
    let key = scale.to_bits();
    if let Some(hit) = ctx.data_mut(|d| d.get_temp_mut_or_default::<DotCache>(id).0.iter().find(|(p, c, k, _)| *p == src && *c == color && *k == key).map(|e| e.3.clone())) {
        return hit;
    }
    let Some(dotted) = dot(&image, color, scale) else { return image };
    ctx.data_mut(|d| {
        let cache = d.get_temp_mut_or_default::<DotCache>(id);
        if cache.0.len() >= 32 {
            cache.0.clear();
        }
        // Keeps the source alive with its entry, so its address can't be reused by another bitmap.
        cache.0.push((src, color, key, dotted.clone()));
        cache.0.push((0, Color32::TRANSPARENT, 0, image));
    });
    dotted
}

/// Composite the dot onto straight-alpha RGBA, centred on the hotspot pixel.
fn dot(image: &CustomCursorImage, color: Color32, scale: f32) -> Option<CustomCursorImage> {
    if !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    let [w, h] = [usize::from(image.size[0]), usize::from(image.size[1])];
    let mut rgba = image.rgba.to_vec();
    if rgba.len() != w.checked_mul(h)?.checked_mul(4)? {
        return None;
    }
    let (cx, cy) = (f32::from(image.hotspot[0]) + 0.5, f32::from(image.hotspot[1]) + 0.5);
    let reach = ((DOT_RADIUS + DOT_WHITE + DOT_DARK + 1.0) * scale).ceil() as i64;
    let over = |px: &mut [u8], c: [f32; 3], a: f32| {
        let da = f32::from(px[3]) / 255.0;
        let oa = a + da * (1.0 - a);
        if oa <= 0.0 {
            return;
        }
        for i in 0..3 {
            let d = f32::from(px[i]) / 255.0;
            px[i] = (((c[i] * a + d * da * (1.0 - a)) / oa) * 255.0).round().clamp(0.0, 255.0) as u8;
        }
        px[3] = (oa * 255.0).round().clamp(0.0, 255.0) as u8;
    };
    let accent = [f32::from(color.r()) / 255.0, f32::from(color.g()) / 255.0, f32::from(color.b()) / 255.0];
    for y in (cy as i64 - reach).max(0)..(cy as i64 + reach + 1).min(h as i64) {
        for x in (cx as i64 - reach).max(0)..(cx as i64 + reach + 1).min(w as i64) {
            let d = vec2(x as f32 + 0.5 - cx, y as f32 + 0.5 - cy).length() / scale;
            let cover = |r: f32| ((r - d) * scale + 0.5).clamp(0.0, 1.0);
            let i = (y as usize * w + x as usize) * 4;
            let Some(px) = rgba.get_mut(i..i + 4) else { continue };
            over(px, [0.0; 3], cover(DOT_RADIUS + DOT_WHITE + DOT_DARK) * OUTLINE_ALPHA);
            over(px, [1.0; 3], cover(DOT_RADIUS + DOT_WHITE));
            over(px, accent, cover(DOT_RADIUS));
        }
    }
    Some(CustomCursorImage { rgba: Arc::from(rgba), size: image.size, hotspot: image.hotspot })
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

/// The icon as a cursor bitmap at `scale` pixels per point: white glyph, dark outline, hotspot
/// on the icon's point (the dot is added by [`with_dot`]).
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
    let pad = ((DOT_RADIUS + DOT_WHITE + DOT_DARK + 1.0) * scale).ceil() as usize + offset;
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
            let fg = fg_at(x, y);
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
