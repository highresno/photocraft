//! fork(pixel-effects): Depth Fog: haze that thickens with distance. How far each pixel is comes from the depth
//! model (Depth Anything, as Volumetric Light uses) or, without it or by choice, from a gradient
//! you drag on the picture (near end to far end). The fog's colour can come from the far parts of
//! the picture itself, so it matches the sky.

use photocraft_geom::Rect;
use photocraft_raster::{Interrupt, Surface};
use serde::{Deserialize, Serialize};

use super::guide;
use super::{Guide, GuideData, clampf};
use crate::Ctx;
use crate::fxutil::{rgba, set_rgba, smoothstep};
use crate::image::Image;

/// The guide's longer side.
const SIDE: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    #[default]
    DepthModel,
    Gradient,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub source: Source,
    /// Fog at the far end, 0–100.
    pub density: f32,
    /// Where along the distance the fog starts and is full, 0–100.
    pub start: f32,
    pub end: f32,
    pub depth_contrast: f32,
    pub color: [f32; 3],
    /// The colour from the farthest parts of the picture instead of `color`.
    pub auto_color: bool,
    /// The gradient: near end and far end, fractions of the bounds.
    pub start_x: f32,
    pub start_y: f32,
    pub end_x: f32,
    pub end_y: f32,
    #[serde(skip)]
    pub guide: Guide,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            source: Source::DepthModel,
            density: 60.0,
            start: 20.0,
            end: 100.0,
            depth_contrast: 0.0,
            color: [0.8, 0.84, 0.88],
            auto_color: true,
            start_x: 0.5,
            start_y: 1.0,
            end_x: 0.5,
            end_y: 0.3,
            guide: Guide::default(),
        }
    }
}

/// Far-ness along the gradient for each guide pixel.
fn gradient(s: &Settings, w: usize, h: usize) -> Vec<f32> {
    let p = |v: f32, d: f32| clampf(v, -4.0, 5.0, d);
    let (ax, ay, bx, by) = (p(s.start_x, 0.5), p(s.start_y, 1.0), p(s.end_x, 0.5), p(s.end_y, 0.3));
    let (dx, dy) = (bx - ax, by - ay);
    let len2 = (dx * dx + dy * dy).max(1e-6);
    let mut v = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = ((x as f32 + 0.5) / w.max(1) as f32, (y as f32 + 0.5) / h.max(1) as f32);
            v.push((((fx - ax) * dx + (fy - ay) * dy) / len2).clamp(0.0, 1.0));
        }
    }
    v
}

pub(crate) fn prepare(s: &Settings, surface: &Surface, bounds: Rect, ctl: &Interrupt) -> Guide {
    let (px, w, h, step) = guide::read(surface, bounds, SIDE);
    let n = w * h;
    if n == 0 || px.len() < n || ctl.cancelled() {
        return Guide::default();
    }
    let mut far = match s.source {
        Source::DepthModel => super::volumetric::model_farness(&px, w, h).unwrap_or_else(|| gradient(s, w, h)),
        Source::Gradient => gradient(s, w, h),
    };
    if ctl.cancelled() {
        return Guide::default();
    }
    super::volumetric::equalize(&mut far, clampf(s.depth_contrast, 0.0, 100.0, 0.0) / 100.0);
    let density = clampf(s.density, 0.0, 100.0, 60.0) / 100.0;
    let (a, b) = (clampf(s.start, 0.0, 100.0, 20.0) / 100.0, clampf(s.end, 0.0, 100.0, 100.0) / 100.0);
    let (a, b) = if b > a + 0.01 { (a, b) } else { (a, (a + 0.01).min(1.01)) };
    let k = 3.0f32;
    let norm = 1.0 - (-k).exp();
    let amount: Vec<f32> = far.iter().map(|f| density * (1.0 - (-k * smoothstep(a, b, *f)).exp()) / norm).collect();
    // The fog's colour: the mean of the farthest tenth of the picture, a little lighter.
    let colour = if s.auto_color {
        let mut sorted = far.clone();
        sorted.sort_by(f32::total_cmp);
        let cut = sorted.get((sorted.len().saturating_sub(1) as f32 * 0.9) as usize).copied().unwrap_or(1.0);
        let mut acc = [0.0f32; 4];
        for (p, f) in px.iter().zip(&far) {
            if *f >= cut {
                for c in 0..3 {
                    acc[c] += p[c] * p[3];
                }
                acc[3] += p[3];
            }
        }
        if acc[3] > 0.0 { [0, 1, 2].map(|c| acc[c] / acc[3] * 0.85 + 0.15) } else { s.color }
    } else {
        s.color
    };
    let planes = vec![amount, colour.map(|v| clampf(v, 0.0, 1.0, 0.8)).to_vec()];
    Guide(super::arc(GuideData { rect: bounds, step: step as f32, w, h, planes, bytes: Vec::new() }))
}

pub(crate) fn kernel(s: &Settings, src: &Image, out: Rect, ctx: &Ctx) -> Vec<f32> {
    let n = src.ch;
    let (ow, oh) = (out.width().max(0) as usize, out.height().max(0) as usize);
    let mut data = super::copy_out(src, out);
    let Some(g) = s.guide.0.as_deref() else { return data };
    if n == 0 || data.len() < ow * oh * n {
        return data;
    }
    let col = g.planes.get(1).filter(|c| c.len() == 3).map_or(s.color, |c| [c[0], c[1], c[2]]);
    for y in out.y0..out.y1 {
        for x in out.x0..out.x1 {
            let fog = g.sample(0, x as f32 + 0.5, y as f32 + 0.5).clamp(0.0, 1.0);
            let i = ((y - out.y0) as usize * ow + (x - out.x0) as usize) * n;
            if let Some(px) = data.get_mut(i..i + n) {
                let mut c = rgba(ctx, px);
                if !ctx.alpha {
                    c[3] = 1.0;
                }
                for k in 0..3 {
                    c[k] += (col[k] - c[k]) * fog;
                }
                set_rgba(ctx, px, c);
            }
        }
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_color::{ColorMode, PixelFormat, SampleType};

    #[test]
    fn the_far_end_of_the_gradient_is_foggier() {
        let b = Rect::new(0, 0, 40, 40);
        let fmt = PixelFormat::new(ColorMode::Rgb, SampleType::F32, false);
        let mut surf = Surface::new(fmt);
        surf.write_region(b, &vec![0.1f32; 40 * 40 * 3]);
        let s = Settings { source: Source::Gradient, auto_color: false, color: [1.0; 3], ..Settings::default() };
        let s = Settings { guide: prepare(&s, &surf, b, &Interrupt::NONE), ..s };
        let src = Image::read(&surf, b);
        let ctx = Ctx { bounds: b, mode: ColorMode::Rgb, alpha: false };
        let o = kernel(&s, &src, b, &ctx);
        let at = |y: usize| o[(y * 40 + 20) * 3];
        assert!(at(5) > at(38) + 0.2, "top (far) {} bottom (near) {}", at(5), at(38));
    }
}
