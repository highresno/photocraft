//! fork: every tool's own toolbar icon is its pointer, the way the Pen and Eyedropper already are
//! (UPSTREAM.md › Tool icon cursors). Each icon's natural point (the arrow's tip, the wand's tip,
//! the crop marks' corner, a lasso's rope end) is its point. On every tool's pointer (the Pen's
//! and the Eyedropper's too) a ring with a dot in the accent colour sits just off that point, away
//! from the icon, and the click lands in the middle of the dot (Preferences › Cursors › Show Click
//! Point Dot on Tool Pointers; off, the icon's point is the click point and no dot shows).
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
/// The click point mark at size 5, in points: an accent ring (`RING_IN`..`RING_OUT`) around an
/// accent dot (`CORE`), each edged with a thin white and a thin dark line so it reads on any image.
const RING_OUT: f32 = 3.6;
const RING_IN: f32 = 2.6;
const CORE: f32 = 1.1;
const EDGE_WHITE: f32 = 0.6;
const EDGE_DARK: f32 = 0.5;

static DOT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
static DOT_SIZE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(5);

/// Preferences › Cursors › Show Click Point Dot on Tool Pointers and Click Point Dot Size (1 to
/// 10), set by the app every frame.
pub(crate) fn set_dot(on: bool, size: u32) {
    DOT.store(on, std::sync::atomic::Ordering::Relaxed);
    DOT_SIZE.store(size.clamp(1, 10), std::sync::atomic::Ordering::Relaxed);
}

fn dot_on() -> bool {
    DOT.load(std::sync::atomic::Ordering::Relaxed)
}

/// The mark's radii in points at the current size: ring outer and inner edge, core, and how far
/// its centre sits from the icon's point. Size 5 is the base; each step is 12% of it. The thin
/// white and dark edges keep their width.
#[derive(Clone, Copy)]
struct Mark {
    ring_out: f32,
    ring_in: f32,
    core: f32,
    gap: f32,
    level: u32,
}

fn mark() -> Mark {
    let level = DOT_SIZE.load(std::sync::atomic::Ordering::Relaxed).clamp(1, 10);
    let k = 1.0 + (level as f32 - 5.0) * 0.12;
    let ring_out = RING_OUT * k;
    Mark { ring_out, ring_in: RING_IN * k, core: CORE * k, gap: ring_out + EDGE_WHITE + EDGE_DARK + 1.2, level }
}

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
    paint_icon_with_dot(ctx, spec.name, at, spec.hot);
    CursorIcon::None
}

/// Paint `name` as the pointer with the click point mark on `at` and the icon's point `hot` (in
/// its 24-unit box) just off it, away from the icon; with the mark off, the icon's point on `at`.
pub(crate) fn paint_icon_with_dot(ctx: &egui::Context, name: &str, at: Pos2, hot: Vec2) {
    if !dot_on() {
        crate::icons::cursor(ctx, name, at, hot / 24.0, LOGICAL_SIZE);
        return;
    }
    let away = hot - Vec2::splat(12.0);
    let shift = if away.length() > 2.0 { away.normalized() * mark().gap } else { Vec2::ZERO };
    crate::icons::cursor(ctx, name, at - shift, hot / 24.0, LOGICAL_SIZE);
    paint_dot(ctx, at);
}

/// The click point mark painted above everything at `at` (where cursor bitmaps can't be uploaded).
pub(crate) fn paint_dot(ctx: &egui::Context, at: Pos2) {
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("hr-cursor-dot")));
    let m = mark();
    let (mid, half) = ((m.ring_out + m.ring_in) / 2.0, (m.ring_out - m.ring_in) / 2.0);
    let dark = Color32::from_black_alpha(200);
    painter.circle_stroke(at, mid, egui::Stroke::new(2.0 * (half + EDGE_WHITE + EDGE_DARK), dark));
    painter.circle_stroke(at, mid, egui::Stroke::new(2.0 * (half + EDGE_WHITE), Color32::WHITE));
    painter.circle_stroke(at, mid, egui::Stroke::new(2.0 * half, accent(ctx)));
    painter.circle_filled(at, m.core + EDGE_WHITE + EDGE_DARK, dark);
    painter.circle_filled(at, m.core + EDGE_WHITE, Color32::WHITE);
    painter.circle_filled(at, m.core, accent(ctx));
}

fn accent(ctx: &egui::Context) -> Color32 {
    crate::theme::Tokens::get(ctx).accent.to_opaque()
}

#[derive(Clone, Default)]
struct DotCache(Vec<(usize, Color32, u64, CustomCursorImage)>);

/// `image` (a pointer bitmap with its hotspot on the icon's point) with the click point mark
/// added just off that point, away from the icon, and the hotspot moved to the mark's centre.
/// Unchanged when the mark is switched off. Cached per source bitmap, colour and density, so it
/// is drawn once, not every frame.
pub(crate) fn with_dot(ctx: &egui::Context, image: CustomCursorImage) -> CustomCursorImage {
    if !dot_on() {
        return image;
    }
    let color = accent(ctx);
    let scale = super::native_scale(ctx);
    let src = Arc::as_ptr(&image.rgba).cast::<u8>() as usize;
    let id = egui::Id::unique("hr-cursor-dot-cache");
    let m = mark();
    let key = (u64::from(scale.to_bits()) << 8) | u64::from(m.level);
    if let Some(hit) = ctx.data_mut(|d| d.get_temp_mut_or_default::<DotCache>(id).0.iter().find(|(p, c, k, _)| *p == src && *c == color && *k == key).map(|e| e.3.clone())) {
        return hit;
    }
    let Some(dotted) = dot(&image, color, scale, m) else { return image };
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

/// Straight-alpha RGBA with the mark `m` composited its gap from the hotspot, away from the
/// glyph's ink centre (on the hotspot when that is the icon's middle), on a canvas grown to fit.
fn dot(image: &CustomCursorImage, color: Color32, scale: f32, m: Mark) -> Option<CustomCursorImage> {
    if !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    let [w, h] = [usize::from(image.size[0]), usize::from(image.size[1])];
    let src = image.rgba.as_ref();
    if src.len() != w.checked_mul(h)?.checked_mul(4)? {
        return None;
    }
    let hot = vec2(f32::from(image.hotspot[0]) + 0.5, f32::from(image.hotspot[1]) + 0.5);
    // The ink's centre: the mark goes on the far side of the point from it.
    let (mut sum, mut sx, mut sy) = (0.0f32, 0.0f32, 0.0f32);
    for (i, px) in src.chunks_exact(4).enumerate() {
        let a = f32::from(px[3]) / 255.0;
        sum += a;
        sx += a * ((i % w) as f32 + 0.5);
        sy += a * ((i / w) as f32 + 0.5);
    }
    let away = if sum > 0.0 { hot - vec2(sx / sum, sy / sum) } else { Vec2::ZERO };
    let shift = if away.length() > 3.0 * scale { away.normalized() * m.gap * scale } else { Vec2::ZERO };
    let centre = hot + shift;
    let reach = (m.ring_out + EDGE_WHITE + EDGE_DARK + 1.0) * scale;
    // Grow the canvas so both the glyph and the mark fit; `ox`/`oy` move the glyph into it.
    let ox = (reach - centre.x).ceil().max(0.0) as usize;
    let oy = (reach - centre.y).ceil().max(0.0) as usize;
    let nw = w.max((centre.x + reach).ceil().max(0.0) as usize) + ox;
    let nh = h.max((centre.y + reach).ceil().max(0.0) as usize) + oy;
    if nw > usize::from(super::MAX_SIDE) || nh > usize::from(super::MAX_SIDE) {
        return None;
    }
    let mut rgba = vec![0u8; nw.checked_mul(nh)?.checked_mul(4)?];
    for y in 0..h {
        let from = y.checked_mul(w)?.checked_mul(4)?;
        let to = (y + oy).checked_mul(nw)?.checked_add(ox)?.checked_mul(4)?;
        rgba.get_mut(to..to + w * 4)?.copy_from_slice(src.get(from..from + w * 4)?);
    }
    // The hotspot pixel holds the mark's centre.
    let hx = (centre.x + ox as f32).floor().clamp(0.0, (nw - 1) as f32);
    let hy = (centre.y + oy as f32).floor().clamp(0.0, (nh - 1) as f32);
    let (cx, cy) = (hx + 0.5, hy + 0.5);
    let over = |px: &mut [u8], c: [f32; 3], a: f32| {
        if a <= 0.0 {
            return;
        }
        let da = f32::from(px[3]) / 255.0;
        let oa = a + da * (1.0 - a);
        for i in 0..3 {
            let d = f32::from(px[i]) / 255.0;
            px[i] = (((c[i] * a + d * da * (1.0 - a)) / oa) * 255.0).round().clamp(0.0, 255.0) as u8;
        }
        px[3] = (oa * 255.0).round().clamp(0.0, 255.0) as u8;
    };
    let accent = [f32::from(color.r()) / 255.0, f32::from(color.g()) / 255.0, f32::from(color.b()) / 255.0];
    let r = reach.ceil() as i64;
    for y in (cy as i64 - r).max(0)..(cy as i64 + r + 1).min(nh as i64) {
        for x in (cx as i64 - r).max(0)..(cx as i64 + r + 1).min(nw as i64) {
            let d = vec2(x as f32 + 0.5 - cx, y as f32 + 0.5 - cy).length() / scale;
            let disc = |r: f32| ((r - d) * scale + 0.5).clamp(0.0, 1.0);
            let ring = |a: f32, b: f32| (disc(b) - disc(a)).max(0.0);
            let i = (y as usize * nw + x as usize) * 4;
            let Some(px) = rgba.get_mut(i..i + 4) else { continue };
            let (e1, e2) = (EDGE_WHITE, EDGE_WHITE + EDGE_DARK);
            over(px, [0.0; 3], ring(m.ring_in - e2, m.ring_out + e2).max(disc(m.core + e2)) * OUTLINE_ALPHA);
            over(px, [1.0; 3], ring(m.ring_in - e1, m.ring_out + e1).max(disc(m.core + e1)));
            over(px, accent, ring(m.ring_in, m.ring_out).max(disc(m.core)));
        }
    }
    Some(CustomCursorImage { rgba: Arc::from(rgba), size: [nw as u16, nh as u16], hotspot: [hx as u16, hy as u16] })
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
/// on the icon's point (the click point mark is added by [`with_dot`]).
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
    // Room for the outline (the click point mark grows the bitmap itself, in [`with_dot`]).
    let pad = scale.ceil() as usize + offset;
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
