//! fork(pixel-effects): Progressive Blur: sharp at one side of the picture, growing to a full blur at the other.
//! The direction is a document angle (counter-clockwise from three o'clock); `start` and `end`
//! (0–100 % along it) are where the blur begins and where it reaches `radius`. With `points` (the
//! on-image Start and End, fractions of the bounds; Magnus 2026-12-19) the blur starts at Start and
//! is full at End instead, wherever they are, and `angle`/`start`/`end` are not used.

use photocraft_geom::Rect;
use serde::{Deserialize, Serialize};

use super::clampf;
use crate::Ctx;
use crate::fxutil::{premul_window, smoothstep, unpremul_px};
use crate::image::Image;

pub const MAX_RADIUS: f32 = 1000.0; // every Blur type goes to 1000 px (UPSTREAM.md › One Blur effect)

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Degrees: the direction the blur grows toward (-90 = down).
    pub angle: f32,
    pub start: f32,
    pub end: f32,
    pub radius: f32,
    /// Start and End as fractions of the bounds: `[sx, sy, ex, ey]`.
    pub points: Option<[f32; 4]>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { angle: -90.0, start: 30.0, end: 100.0, radius: 30.0, points: None }
    }
}

impl Settings {
    pub(crate) fn radius_px(&self) -> f32 {
        clampf(self.radius, 0.0, MAX_RADIUS, 30.0)
    }
}

/// Summed-area table of an interleaved `w × h × n` buffer, `(w + 1) × (h + 1) × n`.
fn integral(v: &[f32], w: usize, h: usize, n: usize) -> Vec<f64> {
    let stride = (w + 1) * n;
    let mut s = vec![0.0f64; stride * (h + 1)];
    for y in 0..h {
        let mut row = [0.0f64; crate::fxutil::MAXC];
        for x in 0..w {
            for (c, acc) in row.iter_mut().enumerate().take(n) {
                *acc += f64::from(v.get((y * w + x) * n + c).copied().unwrap_or(0.0));
                let above = s.get(y * stride + (x + 1) * n + c).copied().unwrap_or(0.0);
                if let Some(o) = s.get_mut((y + 1) * stride + (x + 1) * n + c) {
                    *o = above + *acc;
                }
            }
        }
    }
    s
}

pub(crate) fn kernel(s: &Settings, src: &Image, out: Rect, ctx: &Ctx) -> Vec<f32> {
    let radius = s.radius_px();
    let n = src.ch;
    if radius < 0.5 || n == 0 || n > crate::fxutil::MAXC {
        return super::copy_out(src, out);
    }
    let win = src.rect;
    let (w, h) = (win.width() as usize, win.height() as usize);
    let sat = integral(&premul_window(src, win, ctx.alpha), w, h, n);
    let stride = (w + 1) * n;
    // Position along the direction, 0 at the bounds' first corner, 1 at the last.
    let a = clampf(s.angle, -360.0, 360.0, -90.0).to_radians();
    let (dx, dy) = (a.cos(), -a.sin());
    let b = ctx.bounds;
    let corners = [(b.x0, b.y0), (b.x1, b.y0), (b.x0, b.y1), (b.x1, b.y1)].map(|(x, y)| x as f32 * dx + y as f32 * dy);
    let lo = corners.iter().copied().fold(f32::MAX, f32::min);
    let hi = corners.iter().copied().fold(f32::MIN, f32::max);
    let span = (hi - lo).max(1.0);
    let (mut start, mut end) = (clampf(s.start, 0.0, 100.0, 30.0) / 100.0, clampf(s.end, 0.0, 100.0, 100.0) / 100.0);
    // Free Start and End: measure along Start → End, 0 at Start and 1 at End.
    let (mut dx, mut dy, mut lo, mut span) = (dx, dy, lo, span);
    if let Some(p) = s.points.filter(|p| p.iter().all(|v| v.is_finite())) {
        let (bw, bh) = (b.width() as f32, b.height() as f32);
        let (sx, sy) = (b.x0 as f32 + p[0] * bw, b.y0 as f32 + p[1] * bh);
        let (ex, ey) = (b.x0 as f32 + p[2] * bw, b.y0 as f32 + p[3] * bh);
        let len = (ex - sx).hypot(ey - sy).max(1.0);
        (dx, dy) = ((ex - sx) / len, (ey - sy) / len);
        (lo, span, start, end) = (sx * dx + sy * dy, len, 0.0, 1.0);
    }
    let box_sum = |x0: usize, y0: usize, x1: usize, y1: usize, c: usize| -> f64 {
        let at = |x: usize, y: usize| sat.get(y * stride + x * n + c).copied().unwrap_or(0.0);
        at(x1, y1) - at(x0, y1) - at(x1, y0) + at(x0, y0)
    };
    let mut data = Vec::with_capacity(out.width() as usize * out.height() as usize * n);
    let mut px = [0.0f32; crate::fxutil::MAXC];
    for y in out.y0..out.y1 {
        for x in out.x0..out.x1 {
            let t = ((x as f32 + 0.5) * dx + (y as f32 + 0.5) * dy - lo) / span;
            let r = radius * smoothstep(start, end.max(start + 1e-3), t);
            if r < 0.5 {
                data.extend_from_slice(src.px(x, y));
                continue;
            }
            // Three nested boxes average to a soft, round-looking blur.
            px.iter_mut().for_each(|v| *v = 0.0);
            let (lx, ly) = ((x - win.x0) as usize, (y - win.y0) as usize);
            for k in [1.0f32, 0.66, 0.33] {
                let rr = (r * k).round().max(0.0) as usize;
                let (x0, y0) = (lx.saturating_sub(rr), ly.saturating_sub(rr));
                let (x1, y1) = ((lx + rr + 1).min(w), (ly + rr + 1).min(h));
                let area = ((x1 - x0) * (y1 - y0)).max(1) as f64;
                for (c, v) in px.iter_mut().enumerate().take(n) {
                    *v += (box_sum(x0, y0, x1, y1, c) / area) as f32 / 3.0;
                }
            }
            unpremul_px(&mut px[..n], ctx.alpha);
            data.extend_from_slice(&px[..n]);
        }
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_color::ColorMode;

    #[test]
    fn sharp_at_the_start_blurred_at_the_end() {
        let b = Rect::new(0, 0, 64, 64);
        let mut src = Image::new(b, 1);
        for y in 0..64 {
            for x in 0..64 {
                src.data[(y * 64 + x) as usize] = if (x / 2) % 2 == 0 { 1.0 } else { 0.0 };
            }
        }
        let ctx = Ctx { bounds: b, mode: ColorMode::Grayscale, alpha: false };
        let s = Settings { angle: -90.0, start: 20.0, end: 80.0, radius: 6.0, points: None };
        let o = kernel(&s, &src, b, &ctx);
        let row_range = |y: usize| {
            let r = &o[y * 64..y * 64 + 64];
            r.iter().copied().fold(f32::MIN, f32::max) - r.iter().copied().fold(f32::MAX, f32::min)
        };
        assert!(row_range(2) > 0.9, "top row untouched");
        assert!(row_range(62) < row_range(2) * 0.5, "bottom row blurred");
    }

    /// Free Start and End: the side by Start stays sharp, the side by End blurs, whatever `angle` says.
    #[test]
    fn free_points_set_where_the_blur_starts_and_ends() {
        let b = Rect::new(0, 0, 64, 64);
        let mut src = Image::new(b, 1);
        for y in 0..64 {
            for x in 0..64 {
                src.data[(y * 64 + x) as usize] = if (x / 2) % 2 == 0 { 1.0 } else { 0.0 };
            }
        }
        let ctx = Ctx { bounds: b, mode: ColorMode::Grayscale, alpha: false };
        // Start at the bottom, End at the top: the opposite of `angle` -90 (down).
        let s = Settings { angle: -90.0, start: 0.0, end: 100.0, radius: 6.0, points: Some([0.5, 0.9, 0.5, 0.1]) };
        let o = kernel(&s, &src, b, &ctx);
        let row_range = |y: usize| {
            let r = &o[y * 64..y * 64 + 64];
            r.iter().copied().fold(f32::MIN, f32::max) - r.iter().copied().fold(f32::MAX, f32::min)
        };
        assert!(row_range(62) > 0.9, "the Start side is untouched");
        assert!(row_range(2) < row_range(62) * 0.5, "the End side is blurred");
    }
}
