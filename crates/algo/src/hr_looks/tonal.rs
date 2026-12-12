//! fork(pixel-effects): Tonal Contrast: local contrast raised (or lowered) separately in the shadows, midtones and
//! highlights. Detail is the difference from a blur of `radius`; each pixel's tone (from the blur)
//! picks how much of the three amounts it gets. Colours shift together, so hues stay.

use photocraft_geom::Rect;
use serde::{Deserialize, Serialize};

use super::clampf;
use crate::Ctx;
use crate::fxutil::{gauss_blur_n, luma, rgba, set_rgba, smoothstep};
use crate::image::Image;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// −100…100 each.
    pub shadows: f32,
    pub midtones: f32,
    pub highlights: f32,
    /// Size of the detail, in pixels.
    pub radius: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { shadows: 40.0, midtones: 30.0, highlights: 20.0, radius: 20.0 }
    }
}

impl Settings {
    fn sigma(&self) -> f32 {
        clampf(self.radius, 1.0, 200.0, 20.0)
    }

    pub(crate) fn reach(&self) -> f32 {
        self.sigma() * 3.0 + 2.0
    }
}

pub(crate) fn kernel(s: &Settings, src: &Image, out: Rect, ctx: &Ctx) -> Vec<f32> {
    let win = src.rect;
    let (w, h) = (win.width() as usize, win.height() as usize);
    let n = src.ch;
    if n == 0 || w == 0 || h == 0 {
        return super::copy_out(src, out);
    }
    let mut lum: Vec<f32> = Vec::with_capacity(w * h);
    for y in win.y0..win.y1 {
        for x in win.x0..win.x1 {
            lum.push(luma(ctx, src.px(x, y)));
        }
    }
    let sharp = lum.clone();
    gauss_blur_n(&mut lum, w, h, 1, s.sigma());
    let k = |v: f32| clampf(v, -100.0, 100.0, 0.0) / 100.0 * 2.5;
    let (ks, km, kh) = (k(s.shadows), k(s.midtones), k(s.highlights));
    let mut data = Vec::with_capacity(out.width() as usize * out.height() as usize * n);
    for y in out.y0..out.y1 {
        for x in out.x0..out.x1 {
            let i = (y - win.y0) as usize * w + (x - win.x0) as usize;
            let (l, base) = (sharp.get(i).copied().unwrap_or(0.0), lum.get(i).copied().unwrap_or(0.0));
            let ws = 1.0 - smoothstep(0.0, 0.45, base);
            let wh = smoothstep(0.55, 1.0, base);
            let wm = (1.0 - ws - wh).max(0.0);
            let gain = ws * ks + wm * km + wh * kh;
            let delta = (l - base) * gain;
            let p = src.px(x, y);
            let mut c = rgba(ctx, p);
            if delta.is_finite() && delta != 0.0 {
                for v in c.iter_mut().take(3) {
                    *v = (*v + delta).clamp(0.0, 1.0);
                }
            }
            let mut o = [0.0f32; crate::fxutil::MAXC];
            o[..n].copy_from_slice(p);
            set_rgba(ctx, &mut o[..n], c);
            data.extend_from_slice(&o[..n]);
        }
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_color::ColorMode;

    #[test]
    fn raises_local_contrast() {
        let b = Rect::new(0, 0, 40, 40);
        let mut src = Image::new(b, 1);
        for (i, v) in src.data.iter_mut().enumerate() {
            *v = if (i % 40) / 4 % 2 == 0 { 0.45 } else { 0.55 };
        }
        let ctx = Ctx { bounds: b, mode: ColorMode::Grayscale, alpha: false };
        let o = kernel(&Settings { shadows: 80.0, midtones: 80.0, highlights: 80.0, radius: 6.0 }, &src, b, &ctx);
        let spread = |v: &[f32]| v.iter().copied().fold(f32::MIN, f32::max) - v.iter().copied().fold(f32::MAX, f32::min);
        assert!(spread(&o[800..840]) > spread(&src.data[800..840]) * 1.3);
    }
}
