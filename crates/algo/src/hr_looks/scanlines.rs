//! fork(pixel-effects): Scanlines: the picture drawn as a CRT draws it, in horizontal lines of light on a dark
//! screen. Brighter parts draw thicker lines; lines can break into dots in the dark, waver
//! sideways, rise with the brightness (each line hiding the ones behind it), stop below a
//! threshold, glow, and split their red and blue apart.

use photocraft_geom::Rect;
use serde::{Deserialize, Serialize};

use super::clampf;
use super::dither::Colors;
use crate::Ctx;
use crate::fxutil::{gauss_blur_n, rgba, set_rgba, smoothstep};
use crate::image::Image;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub line_spacing: f32,
    pub thickness: f32,
    pub glow: f32,
    pub dots: f32,
    pub wobble: f32,
    pub displace: f32,
    pub smoothness: f32,
    pub threshold: f32,
    pub split: f32,
    pub density: f32,
    pub contrast: f32,
    pub black_level: f32,
    pub colors: Colors,
    pub dark: [f32; 3],
    pub light: [f32; 3],
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            line_spacing: 4.0,
            thickness: 70.0,
            glow: 0.0,
            dots: 0.0,
            wobble: 0.0,
            displace: 0.0,
            smoothness: 50.0,
            threshold: 0.0,
            split: 0.0,
            density: 0.0,
            contrast: 0.0,
            black_level: 0.0,
            colors: Colors::Original,
            dark: [0.0; 3],
            light: [1.0; 3],
        }
    }
}

struct P {
    sp: f32,
    thick: f32,
    glow: f32,
    dots: f32,
    wobble: f32,
    displace: f32,
    smooth: f32,
    threshold: f32,
    split: f32,
    density: f32,
    contrast: f32,
    black: f32,
}

impl Settings {
    fn p(&self) -> P {
        P {
            sp: clampf(self.line_spacing, 2.0, 32.0, 4.0).round(),
            thick: clampf(self.thickness, 5.0, 100.0, 70.0) / 100.0,
            glow: clampf(self.glow, 0.0, 100.0, 0.0) / 100.0,
            dots: clampf(self.dots, 0.0, 100.0, 0.0) / 100.0,
            wobble: clampf(self.wobble, 0.0, 64.0, 0.0),
            displace: clampf(self.displace, -100.0, 100.0, 0.0),
            smooth: clampf(self.smoothness, 0.0, 100.0, 50.0) / 100.0,
            threshold: clampf(self.threshold, 0.0, 100.0, 0.0) / 100.0,
            split: clampf(self.split, 0.0, 16.0, 0.0).round(),
            density: clampf(self.density, -100.0, 100.0, 0.0) / 100.0,
            contrast: clampf(self.contrast, -100.0, 100.0, 0.0) / 100.0,
            black: clampf(self.black_level, 0.0, 100.0, 0.0) / 100.0,
        }
    }

    pub(crate) fn reach(&self) -> f32 {
        let p = self.p();
        p.displace.abs() + p.wobble + p.sp * 2.0 + p.smooth * p.sp * 6.0 + p.split + 2.0
    }
}

pub(crate) fn kernel(s: &Settings, src: &Image, out: Rect, ctx: &Ctx) -> Vec<f32> {
    let p = s.p();
    let n = src.ch;
    let win = src.rect;
    let (w, h) = (win.width() as usize, win.height() as usize);
    let (ow, oh) = (out.width() as usize, out.height() as usize);
    let mut data = super::copy_out(src, out);
    if n == 0 || w == 0 || h == 0 || data.len() < ow * oh * n {
        return data;
    }
    // Brightness after density and contrast, and its smoothed copy for displacement.
    let ck = if p.contrast >= 0.0 { 1.0 / (1.0 - p.contrast * 0.95) } else { 1.0 + p.contrast };
    let mut col: Vec<[f32; 3]> = Vec::with_capacity(w * h);
    let mut bright: Vec<f32> = Vec::with_capacity(w * h);
    for y in win.y0..win.y1 {
        for x in win.x0..win.x1 {
            let c = rgba(ctx, src.px(x, y));
            let a = if ctx.alpha { c[3] } else { 1.0 };
            col.push([c[0], c[1], c[2]]);
            let l = (0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]) * a;
            bright.push((((l - 0.5) * ck + 0.5) + p.density * 0.5).clamp(0.0, 1.0));
        }
    }
    let mut smooth = bright.clone();
    if p.displace != 0.0 && p.smooth > 0.0 {
        gauss_blur_n(&mut smooth, w, h, 1, p.smooth * p.sp * 2.0);
    }
    let at = |v: &[f32], x: i32, y: i32| -> f32 {
        let (cx, cy) = (x.clamp(win.x0, win.x1 - 1), y.clamp(win.y0, win.y1 - 1));
        v.get((cy - win.y0) as usize * w + (cx - win.x0) as usize).copied().unwrap_or(0.0)
    };
    let colour_at = |x: i32, y: i32| -> [f32; 3] {
        let (cx, cy) = (x.clamp(win.x0, win.x1 - 1), y.clamp(win.y0, win.y1 - 1));
        col.get((cy - win.y0) as usize * w + (cx - win.x0) as usize).copied().unwrap_or([0.0; 3])
    };
    let b = ctx.bounds;
    let reach_lines = ((p.displace.abs() + p.sp) / p.sp).ceil() as i32 + 1;
    // Coverage and glow of the line nearest in front at `(x, y)`, and the line's row.
    let line = |x: i32, y: i32| -> (f32, f32, i32) {
        let yc = y as f32 + 0.5 - b.y0 as f32;
        let k0 = (yc / p.sp).floor() as i32;
        let (lo, hi) = (k0 - 1 - if p.displace < 0.0 { reach_lines } else { 0 }, k0 + 1 + if p.displace > 0.0 { reach_lines } else { 0 });
        for k in (lo..=hi).rev() {
            let base = b.y0 as f32 + (k as f32 + 0.5) * p.sp;
            let row = base.floor() as i32;
            let wob = if p.wobble > 0.0 { p.wobble * (k as f32 * 0.7 + (row as f32 / (p.sp * 9.0)).sin() * 2.0).sin() } else { 0.0 };
            let sx = (x as f32 - wob).round() as i32;
            let bv = at(&bright, sx, row);
            let lit = p.black + (1.0 - p.black) * bv;
            let centre = base - p.displace * at(&smooth, sx, row);
            let dy = (y as f32 + 0.5 - centre).abs();
            let mut half = 0.5 * p.sp * p.thick * lit.powf(0.7);
            if p.dots > 0.0 && bv < p.dots {
                let f = ((sx - b.x0) as f32 / p.sp).fract() - 0.5;
                let along = (1.0 - (2.0 * f).abs() * (1.0 - bv / p.dots)).clamp(0.0, 1.0);
                half *= along;
            }
            let on = bv >= p.threshold;
            let cover = if on { 1.0 - smoothstep(half - 0.6, half + 0.6, dy) } else { 0.0 };
            if cover > 0.0 {
                return (cover, 0.0, row);
            }
            // A raised line in front hides the lines behind it, down to its own base.
            if p.displace > 0.0 && y as f32 + 0.5 > centre && (y as f32 + 0.5) < base + half {
                return (0.0, 0.0, row);
            }
            if p.glow > 0.0 && on && dy < half + p.sp {
                let g = (-((dy - half).max(0.0) / (p.sp * 0.5)).powi(2)).exp() * p.glow * lit;
                if g > 0.02 {
                    return (0.0, g, row);
                }
            }
        }
        (0.0, 0.0, y)
    };
    let (dark, light) = match s.colors {
        Colors::BlackWhite => ([0.0; 3], [1.0; 3]),
        _ => (s.dark.map(|v| clampf(v, 0.0, 1.0, 0.0)), s.light.map(|v| clampf(v, 0.0, 1.0, 1.0))),
    };
    let si = p.split as i32;
    for y in out.y0..out.y1 {
        for x in out.x0..out.x1 {
            let mut c = [0.0f32; 3];
            for (ch, dx) in [(0usize, si), (1, 0), (2, -si)] {
                let (cover, glow, row) = if si == 0 && ch > 0 { line(x, y) } else { line(x + dx, y) };
                let ink = if s.colors == Colors::Original { colour_at(x + dx, row)[ch] } else { light[ch] };
                c[ch] = (dark[ch] + (ink - dark[ch]) * cover + ink * glow).clamp(0.0, 1.0);
            }
            let i = ((y - out.y0) as usize * ow + (x - out.x0) as usize) * n;
            if let Some(px) = data.get_mut(i..i + n) {
                let a = if ctx.alpha { px.last().copied().unwrap_or(1.0) } else { 1.0 };
                set_rgba(ctx, px, [c[0], c[1], c[2], a]);
            }
        }
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_color::ColorMode;

    #[test]
    fn white_draws_lines_with_dark_gaps() {
        let b = Rect::new(0, 0, 16, 32);
        let mut src = Image::new(b, 3);
        src.data.fill(1.0);
        let ctx = Ctx { bounds: b, mode: ColorMode::Rgb, alpha: false };
        let s = Settings { line_spacing: 8.0, thickness: 50.0, ..Settings::default() };
        let o = kernel(&s, &src, b, &ctx);
        let column: Vec<f32> = (0..32).map(|y| o[(y * 16 + 4) * 3]).collect();
        assert!(column.iter().any(|v| *v > 0.9) && column.iter().any(|v| *v < 0.1), "{column:?}");
    }
}
