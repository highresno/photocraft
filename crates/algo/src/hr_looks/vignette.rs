//! fork(pixel-effects): Vignette: the picture's edges darker (or lighter) inside an ellipse you place. Natural
//! works like a lens: it changes the exposure in linear light, so colours keep their hue and
//! highlights can be spared; Color paints the edges with a colour.

use photocraft_geom::Rect;
use serde::{Deserialize, Serialize};

use super::clampf;
use super::kit::{each, lum, to_linear, to_srgb};
use crate::Ctx;
use crate::fxutil::smoothstep;
use crate::image::Image;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Style {
    #[default]
    Natural,
    Color,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub style: Style,
    /// -100 (dark edges) to 100 (light edges).
    pub amount: f32,
    /// Where the fall-off is half way, 0–100 (100 = only the corners).
    pub size: f32,
    /// -100 (rounded rectangle) through 0 (the picture's shape) to 100 (a circle).
    pub roundness: f32,
    pub feather: f32,
    pub center_x: f32,
    pub center_y: f32,
    pub color: [f32; 3],
    /// Natural: how much bright parts are spared, 0–100.
    pub highlights: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            style: Style::Natural,
            amount: -50.0,
            size: 50.0,
            roundness: 0.0,
            feather: 50.0,
            center_x: 0.5,
            center_y: 0.5,
            color: [0.0; 3],
            highlights: 0.0,
        }
    }
}

/// The ellipse's half-axes (before `size`) for `bounds` and `roundness`, and its exponent.
pub fn axes(bounds: Rect, roundness: f32) -> (f32, f32, f32) {
    let (hw, hh) = ((bounds.width() as f32 / 2.0).max(1.0), (bounds.height() as f32 / 2.0).max(1.0));
    let t = clampf(roundness, -100.0, 100.0, 0.0) / 100.0;
    if t >= 0.0 {
        let r = (hw * hh).sqrt();
        (hw + (r - hw) * t, hh + (r - hh) * t, 2.0)
    } else {
        (hw, hh, 2.0 + 4.0 * -t)
    }
}

/// Where the fall-off is half way, as a multiple of the half-axes.
pub fn middle(size: f32) -> f32 {
    0.3 + clampf(size, 0.0, 100.0, 50.0) / 100.0 * 0.9
}

/// `size` back from a half-way multiple.
pub fn size_of(middle: f32) -> f32 {
    ((middle - 0.3) / 0.9 * 100.0).clamp(0.0, 100.0)
}

pub(crate) fn kernel(s: &Settings, src: &Image, out: Rect, ctx: &Ctx) -> Vec<f32> {
    let amount = clampf(s.amount, -100.0, 100.0, -50.0) / 100.0;
    if amount == 0.0 {
        return super::copy_out(src, out);
    }
    let b = ctx.bounds;
    let (rx, ry, p) = axes(b, s.roundness);
    let (cx, cy) = (b.x0 as f32 + clampf(s.center_x, -4.0, 5.0, 0.5) * b.width() as f32, b.y0 as f32 + clampf(s.center_y, -4.0, 5.0, 0.5) * b.height() as f32);
    let mid = middle(s.size);
    let feather = 0.05 + clampf(s.feather, 0.0, 100.0, 50.0) / 100.0 * 0.9;
    let spare = clampf(s.highlights, 0.0, 100.0, 0.0) / 100.0;
    let colour = s.color.map(|v| clampf(v, 0.0, 1.0, 0.0));
    each(src, out, ctx, |x, y, c| {
        let (dx, dy) = (((x as f32 + 0.5 - cx) / rx).abs(), ((y as f32 + 0.5 - cy) / ry).abs());
        let d = (dx.powf(p) + dy.powf(p)).powf(1.0 / p);
        let mut m = smoothstep(mid - feather / 2.0, mid + feather / 2.0, d);
        if m <= 0.0 {
            return c;
        }
        match s.style {
            Style::Natural => {
                m *= 1.0 - spare * smoothstep(0.55, 1.0, lum(c));
                let gain = (amount * m * 2.0).exp2();
                [to_srgb(to_linear(c[0]) * gain), to_srgb(to_linear(c[1]) * gain), to_srgb(to_linear(c[2]) * gain), c[3]]
            }
            Style::Color => {
                let k = m * amount.abs();
                [c[0] + (colour[0] - c[0]) * k, c[1] + (colour[1] - c[1]) * k, c[2] + (colour[2] - c[2]) * k, c[3]]
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_color::ColorMode;

    #[test]
    fn corners_darken_and_the_middle_stays() {
        let b = Rect::new(0, 0, 64, 40);
        let mut src = Image::new(b, 3);
        src.data.fill(0.6);
        let ctx = Ctx { bounds: b, mode: ColorMode::Rgb, alpha: false };
        let o = kernel(&Settings::default(), &src, b, &ctx);
        let at = |x: usize, y: usize| o[(y * 64 + x) * 3];
        assert!((at(32, 20) - 0.6).abs() < 0.01, "middle {}", at(32, 20));
        assert!(at(0, 0) < 0.45, "corner {}", at(0, 0));
    }
}
