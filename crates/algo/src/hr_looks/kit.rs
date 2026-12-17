//! fork(pixel-effects): small shared steps of the camera and retro effects (UPSTREAM.md › Camera and retro
//! effects): clamped and bilinear reads of the source window, the per-pixel write loop, and the
//! frame clock that animated effects run on.

use photocraft_geom::Rect;

use crate::Ctx;
use crate::fxutil::{rgba, set_rgba};
use crate::image::Image;

/// Straight RGBA of the source pixel at `(x, y)`, clamped into the source window.
pub(crate) fn at(src: &Image, ctx: &Ctx, x: i32, y: i32) -> [f32; 4] {
    let r = src.rect;
    if r.is_empty() || src.ch == 0 {
        return [0.0; 4];
    }
    let (x, y) = (x.clamp(r.x0, r.x1 - 1), y.clamp(r.y0, r.y1 - 1));
    let c = rgba(ctx, src.px(x, y));
    if ctx.alpha { c } else { [c[0], c[1], c[2], 1.0] }
}

/// Bilinear straight RGBA at document position `(x, y)` (pixel centres at `.5`), mixed
/// premultiplied so transparent neighbours don't darken the edge.
pub(crate) fn bilinear(src: &Image, ctx: &Ctx, x: f32, y: f32) -> [f32; 4] {
    let (x, y) = (if x.is_finite() { x } else { 0.0 } - 0.5, if y.is_finite() { y } else { 0.0 } - 0.5);
    let (fx, fy) = (x.floor(), y.floor());
    let (tx, ty) = (x - fx, y - fy);
    let (ix, iy) = (fx.clamp(-1e8, 1e8) as i32, fy.clamp(-1e8, 1e8) as i32);
    let mut acc = [0.0f32; 4];
    for (dx, dy, w) in [(0, 0, (1.0 - tx) * (1.0 - ty)), (1, 0, tx * (1.0 - ty)), (0, 1, (1.0 - tx) * ty), (1, 1, tx * ty)] {
        if w <= 0.0 {
            continue;
        }
        let c = at(src, ctx, ix.saturating_add(dx), iy.saturating_add(dy));
        for k in 0..3 {
            acc[k] += c[k] * c[3] * w;
        }
        acc[3] += c[3] * w;
    }
    unpremul(acc)
}

/// Straight colour of a premultiplied sum.
pub(crate) fn unpremul(c: [f32; 4]) -> [f32; 4] {
    if c[3] <= 1e-6 {
        return [0.0; 4];
    }
    [c[0] / c[3], c[1] / c[3], c[2] / c[3], c[3].min(1.0)]
}

/// Rec. 601 luma of straight RGB.
pub(crate) fn lum(c: [f32; 4]) -> f32 {
    0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]
}

/// `out`'s samples, each pixel's straight RGBA from `f(x, y, source colour)`.
pub(crate) fn each(src: &Image, out: Rect, ctx: &Ctx, mut f: impl FnMut(i32, i32, [f32; 4]) -> [f32; 4]) -> Vec<f32> {
    let n = src.ch;
    let mut data = super::copy_out(src, out);
    let (ow, oh) = (out.width().max(0) as usize, out.height().max(0) as usize);
    if n == 0 || data.len() < ow * oh * n {
        return data;
    }
    for y in out.y0..out.y1 {
        for x in out.x0..out.x1 {
            let c = f(x, y, at(src, ctx, x, y));
            let i = ((y - out.y0) as usize * ow + (x - out.x0) as usize) * n;
            if let Some(px) = data.get_mut(i..i + n) {
                let c = c.map(|v| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 });
                set_rgba(ctx, px, c);
            }
        }
    }
    data
}

/// The clock of an animated effect: the frame it is drawn for (`__hrFrame`, set by the timeline)
/// times its speed (0–100 % of one step per frame), or 0 when it doesn't animate.
pub fn clock(animate: bool, frame: f32, speed: f32) -> f32 {
    if !animate || !frame.is_finite() {
        return 0.0;
    }
    frame.clamp(0.0, 1e7) * super::clampf(speed, 0.0, 100.0, 100.0) / 100.0
}

/// A seed that changes with each whole step of `time`.
pub(crate) fn seed_at(seed: f32, time: f32) -> u32 {
    let s = super::clampf(seed, 0.0, 1e6, 1.0) as u32;
    s.wrapping_add((time.max(0.0).floor() as u32).wrapping_mul(7919))
}

/// Linear light of an sRGB value, and back.
pub(crate) fn to_linear(v: f32) -> f32 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

pub(crate) fn to_srgb(v: f32) -> f32 {
    let v = v.max(0.0);
    if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}
