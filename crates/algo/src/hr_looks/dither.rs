//! fork(pixel-effects): Dither: the picture in a few tones of chunky pixels, as old computers and 1-bit games drew
//! it. Error diffusion (Atkinson, Floyd–Steinberg), ordered Bayer matrices, halftone screens, 8 × 8
//! fill patterns and ASCII characters. The patterns and the character bitmaps are our own.

use photocraft_geom::Rect;
use photocraft_raster::{Interrupt, Surface};
use serde::{Deserialize, Serialize};

use super::{Guide, GuideData, clampf};
use crate::Ctx;
use crate::fxutil::{rgba, set_rgba};
use crate::image::Image;
use crate::segment::{Sampler, SurfaceSampler};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Style {
    #[default]
    Atkinson,
    FloydSteinberg,
    Bayer2,
    Bayer4,
    Bayer8,
    HalftoneDots,
    HalftoneLines,
    HalftoneDiamonds,
    Patterns,
    Ascii,
}

impl Style {
    pub fn diffuses(self) -> bool {
        matches!(self, Style::Atkinson | Style::FloydSteinberg)
    }

    fn halftone(self) -> bool {
        matches!(self, Style::HalftoneDots | Style::HalftoneLines | Style::HalftoneDiamonds)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Colors {
    #[default]
    BlackWhite,
    TwoColors,
    Original,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Shape {
    #[default]
    Square,
    Dot,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub style: Style,
    /// Each dithered pixel covers this many layer pixels on a side.
    pub pixel_size: f32,
    pub pixel_shape: Shape,
    /// Halftone screen cells in dithered pixels; ASCII's line height in layer pixels.
    pub cell_size: f32,
    /// Tones per channel (2 = pure 1-bit).
    pub levels: f32,
    pub colors: Colors,
    pub dark: [f32; 3],
    pub light: [f32; 3],
    /// −100…100, applied before dithering.
    pub brightness: f32,
    pub contrast: f32,
    /// Halftone screen angle, degrees.
    pub angle: f32,
    #[serde(skip)]
    pub guide: Guide,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            style: Style::Atkinson,
            pixel_size: 2.0,
            pixel_shape: Shape::Square,
            cell_size: 8.0,
            levels: 2.0,
            colors: Colors::BlackWhite,
            dark: [0.0; 3],
            light: [1.0; 3],
            brightness: 0.0,
            contrast: 0.0,
            angle: 45.0,
            guide: Guide::default(),
        }
    }
}

impl Settings {
    fn ps(&self) -> i32 {
        clampf(self.pixel_size, 1.0, 32.0, 2.0).round() as i32
    }

    fn levels(&self) -> u32 {
        clampf(self.levels, 2.0, 8.0, 2.0).round() as u32
    }

    /// ASCII line height in layer pixels.
    fn text_px(&self) -> i32 {
        clampf(self.cell_size, 6.0, 64.0, 8.0).round() as i32
    }

    pub(crate) fn reach(&self) -> f32 {
        if self.style == Style::Ascii { self.text_px() as f32 + 1.0 } else { self.ps() as f32 + 1.0 }
    }

    /// Brightness and contrast before the tones are picked.
    fn tone(&self, v: f32) -> f32 {
        let c = clampf(self.contrast, -100.0, 100.0, 0.0) / 100.0;
        let k = if c >= 0.0 { 1.0 / (1.0 - c * 0.95) } else { 1.0 + c };
        ((v - 0.5) * k + 0.5 + clampf(self.brightness, -100.0, 100.0, 0.0) / 200.0).clamp(0.0, 1.0)
    }

    fn channels(&self) -> usize {
        if self.colors == Colors::Original { 3 } else { 1 }
    }
}

fn lum(c: [f32; 4]) -> f32 {
    0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]
}

/// Grids larger than this many cells skip error diffusion (ordered dither instead).
const MAX_DIFFUSE_CELLS: usize = 64 << 20;

/// Error diffusion over the whole picture, once per run: level indices per chunky pixel.
pub(crate) fn prepare(s: &Settings, surface: &Surface, bounds: Rect, ctl: &Interrupt) -> Guide {
    let ps = s.ps() as usize;
    let (w, h) = ((bounds.width() as usize).div_ceil(ps), (bounds.height() as usize).div_ceil(ps));
    let Some(cells) = w.checked_mul(h).filter(|n| *n > 0 && *n <= MAX_DIFFUSE_CELLS) else { return Guide::default() };
    let px = SurfaceSampler(surface).rgba_scaled(bounds, ps);
    if px.len() < cells || ctl.cancelled() {
        return Guide::default();
    }
    let ch = s.channels();
    let q = (s.levels() - 1) as f32;
    let mut bytes = vec![0u8; cells * ch];
    for c in 0..ch {
        let mut v: Vec<f32> = px.iter().map(|p| s.tone(if ch == 1 { lum(*p) } else { p[c] })).collect();
        let spread = |x: isize, y: usize, e: f32, v: &mut Vec<f32>| {
            if x >= 0
                && (x as usize) < w
                && y < h
                && let Some(t) = v.get_mut(y * w + x as usize)
            {
                *t += e;
            }
        };
        for y in 0..h {
            if ctl.cancelled() {
                return Guide::default();
            }
            for x in 0..w {
                let i = y * w + x;
                let old = v.get(i).copied().unwrap_or(0.0);
                let k = (old.clamp(0.0, 1.0) * q).round();
                if let Some(b) = bytes.get_mut(i * ch + c) {
                    *b = k as u8;
                }
                let err = old - k / q;
                let xi = x as isize;
                match s.style {
                    Style::FloydSteinberg => {
                        spread(xi + 1, y, err * 7.0 / 16.0, &mut v);
                        spread(xi - 1, y + 1, err * 3.0 / 16.0, &mut v);
                        spread(xi, y + 1, err * 5.0 / 16.0, &mut v);
                        spread(xi + 1, y + 1, err / 16.0, &mut v);
                    }
                    _ => {
                        let e = err / 8.0;
                        spread(xi + 1, y, e, &mut v);
                        spread(xi + 2, y, e, &mut v);
                        spread(xi - 1, y + 1, e, &mut v);
                        spread(xi, y + 1, e, &mut v);
                        spread(xi + 1, y + 1, e, &mut v);
                        spread(xi, y + 2, e, &mut v);
                    }
                }
            }
        }
    }
    Guide(super::arc(GuideData { rect: bounds, step: ps as f32, w, h, planes: Vec::new(), bytes }))
}

/// Bayer threshold (0..1) for cell `(x, y)` of an `n × n` matrix (n = 2, 4, 8): the finest bits
/// of the position weigh most, so neighbouring thresholds are far apart.
fn bayer(n: u32, x: i32, y: i32) -> f32 {
    let m = n.max(2).trailing_zeros().min(4);
    let (xx, yy) = (x.rem_euclid(1 << m) as u32, y.rem_euclid(1 << m) as u32);
    let mut v = 0u32;
    for i in 0..m {
        // The 2 × 2 seed [[0, 2], [3, 1]].
        let s = match ((xx >> i) & 1, (yy >> i) & 1) {
            (0, 0) => 0,
            (1, 0) => 2,
            (0, _) => 3,
            _ => 1,
        };
        v += s * 4u32.pow(m - 1 - i);
    }
    (v as f32 + 0.5) / 4u32.pow(m) as f32
}

/// Our own 8 × 8 fill patterns from no ink (0) to solid (8); a set bit is ink.
const PATTERNS: [[u8; 8]; 9] = [
    [0x00; 8],
    [0x80, 0x00, 0x00, 0x00, 0x08, 0x00, 0x00, 0x00],
    [0x88, 0x00, 0x22, 0x00, 0x88, 0x00, 0x22, 0x00],
    [0xAA, 0x00, 0x55, 0x00, 0xAA, 0x00, 0x55, 0x00],
    [0xAA, 0x55, 0xAA, 0x55, 0xAA, 0x55, 0xAA, 0x55],
    [0xEE, 0x55, 0xBB, 0x55, 0xEE, 0x55, 0xBB, 0x55],
    [0xFF, 0x55, 0xFF, 0xAA, 0xFF, 0x55, 0xFF, 0xAA],
    [0x7F, 0xFF, 0xF7, 0xFF, 0x7F, 0xFF, 0xF7, 0xFF],
    [0xFF; 8],
];

/// Our own 5 × 7 glyphs for " .:-=+*#%@", sparse to dense; bit 4 is the left column.
const GLYPHS: [[u8; 7]; 10] = [
    [0, 0, 0, 0, 0, 0, 0],
    [0, 0, 0, 0, 0, 0b01100, 0b01100],
    [0, 0b01100, 0b01100, 0, 0b01100, 0b01100, 0],
    [0, 0, 0, 0b01110, 0, 0, 0],
    [0, 0, 0b11111, 0, 0b11111, 0, 0],
    [0, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0],
    [0, 0b10101, 0b01110, 0b11111, 0b01110, 0b10101, 0],
    [0b01010, 0b01010, 0b11111, 0b01010, 0b11111, 0b01010, 0b01010],
    [0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011],
    [0b01110, 0b10001, 0b10111, 0b10101, 0b10111, 0b10000, 0b01111],
];

/// Average straight RGBA of `cell` (clipped to the source window).
fn average(src: &Image, ctx: &Ctx, cell: Rect) -> [f32; 4] {
    let r = cell.intersect(&src.rect);
    if r.is_empty() {
        return [0.0; 4];
    }
    let mut acc = [0.0f32; 4];
    let mut n = 0.0f32;
    for y in r.y0..r.y1 {
        for x in r.x0..r.x1 {
            let c = rgba(ctx, src.px(x, y));
            for k in 0..4 {
                acc[k] += c[k];
            }
            n += 1.0;
        }
    }
    acc.map(|v| v / n.max(1.0))
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

pub(crate) fn kernel(s: &Settings, src: &Image, out: Rect, ctx: &Ctx) -> Vec<f32> {
    let n = src.ch;
    let (ow, oh) = (out.width() as usize, out.height() as usize);
    let mut data = super::copy_out(src, out);
    if n == 0 || data.len() < ow * oh * n {
        return data;
    }
    let b = ctx.bounds;
    let (dark, light) = match s.colors {
        Colors::BlackWhite => ([0.0; 3], [1.0; 3]),
        _ => (s.dark.map(|v| clampf(v, 0.0, 1.0, 0.0)), s.light.map(|v| clampf(v, 0.0, 1.0, 1.0))),
    };
    let (cw, chh) = if s.style == Style::Ascii {
        let th = s.text_px();
        (((th as f32) * 0.6).round().max(3.0) as i32, th)
    } else {
        (s.ps(), s.ps())
    };
    let q = (s.levels() - 1) as f32;
    let ps = s.ps();
    let halftone_px = clampf(s.cell_size, 4.0, 64.0, 8.0) * ps as f32;
    let (sa, ca) = clampf(s.angle, -360.0, 360.0, 45.0).to_radians().sin_cos();
    let guide = s.guide.0.as_deref();
    let gx0 = (out.x0 - b.x0).div_euclid(cw);
    let gy0 = (out.y0 - b.y0).div_euclid(chh);
    let gx1 = (out.x1 - 1 - b.x0).div_euclid(cw);
    let gy1 = (out.y1 - 1 - b.y0).div_euclid(chh);
    for gy in gy0..=gy1 {
        for gx in gx0..=gx1 {
            let cell = Rect::new(b.x0 + gx * cw, b.y0 + gy * chh, b.x0 + (gx + 1) * cw, b.y0 + (gy + 1) * chh);
            let avg = average(src, ctx, cell);
            let orig = [avg[0], avg[1], avg[2]];
            let v = s.tone(lum(avg));
            // The cell's colour where every pixel of it is the same (diffusion, ordered).
            let flat: Option<[f32; 3]> = match s.style {
                Style::Atkinson | Style::FloydSteinberg if guide.is_some_and(|g| g.w > 0) => guide.map(|g| {
                    let (ux, uy) = (gx.max(0) as usize, gy.max(0) as usize);
                    let at =
                        |c: usize| g.bytes.get(((uy.min(g.h.saturating_sub(1))) * g.w + ux.min(g.w - 1)) * s.channels() + c).copied().unwrap_or(0) as f32 / q;
                    if s.channels() == 3 { [at(0), at(1), at(2)] } else { mix(dark, light, at(0)) }
                }),
                Style::Atkinson | Style::FloydSteinberg | Style::Bayer2 | Style::Bayer4 | Style::Bayer8 => {
                    let m = match s.style {
                        Style::Bayer2 => 2,
                        Style::Bayer4 => 4,
                        _ => 8,
                    };
                    let t = bayer(m, gx, gy);
                    let quant = |v: f32| ((v * q).floor() + if (v * q).fract() > t { 1.0 } else { 0.0 }) / q;
                    Some(if s.colors == Colors::Original { orig.map(|c| quant(s.tone(c))) } else { mix(dark, light, quant(v)) })
                }
                _ => None,
            };
            let ink_on_paper = |ink: bool| -> [f32; 3] {
                match s.colors {
                    Colors::Original => {
                        if ink {
                            dark
                        } else {
                            orig
                        }
                    }
                    _ => {
                        if ink {
                            dark
                        } else {
                            light
                        }
                    }
                }
            };
            let r = cell.intersect(&out);
            for y in r.y0..r.y1 {
                for x in r.x0..r.x1 {
                    let colour = if let Some(c) = flat {
                        c
                    } else if s.style.halftone() {
                        let (cx, cy) = (cell.x0 as f32 + cw as f32 / 2.0 - b.x0 as f32, cell.y0 as f32 + chh as f32 / 2.0 - b.y0 as f32);
                        let (u, w) = ((cx * ca + cy * sa) / halftone_px, (-cx * sa + cy * ca) / halftone_px);
                        let (fu, fw) = (u - u.round(), w - w.round());
                        let cover = 1.0 - v;
                        let ink = match s.style {
                            Style::HalftoneLines => fw.abs() < cover / 2.0,
                            Style::HalftoneDiamonds => fu.abs() + fw.abs() < (cover / 2.0).sqrt(),
                            _ => (fu * fu + fw * fw).sqrt() < (cover / std::f32::consts::PI).sqrt(),
                        };
                        ink_on_paper(ink)
                    } else if s.style == Style::Patterns {
                        let level = ((1.0 - v) * 8.0).round().clamp(0.0, 8.0) as usize;
                        let row = PATTERNS.get(level).and_then(|p| p.get(gy.rem_euclid(8) as usize)).copied().unwrap_or(0);
                        ink_on_paper(row & (0x80 >> gx.rem_euclid(8)) != 0)
                    } else {
                        // ASCII: brighter cells get denser characters, drawn in the light colour.
                        let g = ((v * 9.0).round().clamp(0.0, 9.0)) as usize;
                        let (lx, ly) = (((x - cell.x0) * 6 / cw.max(1)) as usize, ((y - cell.y0) * 8 / chh.max(1)) as usize);
                        let on = lx < 5 && ly < 7 && GLYPHS.get(g).and_then(|gl| gl.get(ly)).is_some_and(|row| row & (0x10 >> lx) != 0);
                        if s.colors == Colors::Original {
                            if on { orig } else { dark }
                        } else if on {
                            light
                        } else {
                            dark
                        }
                    };
                    let colour = if s.pixel_shape == Shape::Dot && ps >= 3 && s.style != Style::Ascii {
                        let (dx, dy) = (x as f32 + 0.5 - (cell.x0 as f32 + cw as f32 / 2.0), y as f32 + 0.5 - (cell.y0 as f32 + chh as f32 / 2.0));
                        if (dx * dx + dy * dy).sqrt() > ps as f32 * 0.45 { dark } else { colour }
                    } else {
                        colour
                    };
                    let i = ((y - out.y0) as usize * ow + (x - out.x0) as usize) * n;
                    if let Some(px) = data.get_mut(i..i + n) {
                        let a = if ctx.alpha { px.last().copied().unwrap_or(1.0) } else { 1.0 };
                        set_rgba(ctx, px, [colour[0], colour[1], colour[2], a]);
                    }
                }
            }
        }
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_color::ColorMode;

    fn ramp() -> (Image, Ctx) {
        let b = Rect::new(0, 0, 32, 32);
        let mut src = Image::new(b, 3);
        for y in 0..32 {
            for x in 0..32 {
                let i = (y * 32 + x) * 3;
                src.data[i..i + 3].fill(x as f32 / 31.0);
            }
        }
        (src, Ctx { bounds: b, mode: ColorMode::Rgb, alpha: false })
    }

    #[test]
    fn every_style_draws_only_its_two_colours() {
        let (src, ctx) = ramp();
        for style in [Style::Bayer4, Style::HalftoneDots, Style::Patterns, Style::Ascii, Style::Atkinson] {
            let s = Settings { style, pixel_size: 1.0, ..Settings::default() };
            let o = kernel(&s, &src, src.rect, &ctx);
            assert!(o.iter().all(|v| *v < 0.01 || *v > 0.99), "{style:?} draws only black and white");
            assert!(o.iter().any(|v| *v > 0.99) && o.iter().any(|v| *v < 0.01), "{style:?} draws both");
        }
    }

    #[test]
    fn bayer_thresholds_cover_the_range() {
        let mut t: Vec<f32> = (0..16).map(|i| bayer(4, i % 4, i / 4)).collect();
        t.sort_by(f32::total_cmp);
        t.dedup();
        assert_eq!(t.len(), 16);
    }
}
