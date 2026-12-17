//! fork(pixel-effects): Text Art: the picture drawn in characters on a grid. ASCII picks denser characters
//! for brighter cells; Code Rain draws falling green streams of digits and half-width kana whose
//! brightness follows the picture; Blocks uses shade blocks; Custom uses your own characters.
//! The characters come from a real font as a glyph atlas the engine renders ([`Atlas`]); without
//! one, our own 5 × 7 bitmaps stand in.

use std::sync::Arc;

use photocraft_geom::Rect;
use serde::{Deserialize, Serialize};

use super::clampf;
use super::kit::{lum, seed_at};
use crate::Ctx;
use crate::fxutil::set_rgba;
use crate::image::Image;
use crate::noise::hash01;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    #[default]
    Ascii,
    CodeRain,
    Blocks,
    Custom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Colors {
    #[default]
    Original,
    OneColor,
    Green,
}

/// Glyph bitmaps, sparse to dense by ink: `w × h` coverage bytes each.
#[derive(Debug, Default)]
pub struct GlyphSet {
    pub w: usize,
    pub h: usize,
    pub glyphs: Vec<Vec<u8>>,
}

/// The run's glyphs, carried in the params (not saved, not compared).
#[derive(Clone, Default)]
pub struct Atlas(pub Option<Arc<GlyphSet>>);

impl PartialEq for Atlas {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for Atlas {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_some() { "Atlas(..)" } else { "Atlas(None)" })
    }
}

/// The characters of each kind, before they are sorted by ink. Code Rain's kana need a font
/// that has them; the engine drops what the font lacks.
pub const ASCII: &str = " .'`^\",:;Il!i><~+_-?][}{1)(|\\/tfjrxnuvczXYUJCLQ0OZmwqpdbkhao*#MW&8%B@$";
pub const CODE_RAIN: &str = "0123456789:.=*+-<>|ｦｧｨｩｪｫｬｭｮｯｱｲｳｴｵｶｷｸｹｺｻｼｽｾｿﾀﾁﾂﾃﾄﾅﾆﾇﾈﾉﾊﾋﾌﾍﾎﾏﾐﾑﾒﾓﾔﾕﾖﾗﾘﾙﾚﾛﾜﾝ";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub kind: Kind,
    /// Row height, pixels; a character is 0.6 of it wide.
    pub cell_size: f32,
    pub colors: Colors,
    pub color: [f32; 3],
    pub background: [f32; 3],
    pub brightness: f32,
    pub contrast: f32,
    pub invert: bool,
    /// Code Rain: how much the falling streams decide what shows, 0–100.
    pub trails: f32,
    pub seed: f32,
    pub time: f32,
    #[serde(skip)]
    pub atlas: Atlas,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            kind: Kind::Ascii,
            cell_size: 12.0,
            colors: Colors::Original,
            color: [1.0; 3],
            background: [0.0; 3],
            brightness: 0.0,
            contrast: 0.0,
            invert: false,
            trails: 60.0,
            seed: 1.0,
            time: 0.0,
            atlas: Atlas::default(),
        }
    }
}

impl Settings {
    /// Row height and character width, pixels.
    pub fn cell(&self) -> (i32, i32) {
        let h = clampf(self.cell_size, 4.0, 256.0, 12.0).round() as i32;
        (((h as f32) * 0.6).round().max(3.0) as i32, h)
    }

    pub(crate) fn reach(&self) -> f32 {
        let (w, h) = self.cell();
        w.max(h) as f32 + 1.0
    }

    fn tone(&self, v: f32) -> f32 {
        let c = clampf(self.contrast, -100.0, 100.0, 0.0) / 100.0;
        let k = if c >= 0.0 { 1.0 / (1.0 - c * 0.95) } else { 1.0 + c };
        let v = ((v - 0.5) * k + 0.5 + clampf(self.brightness, -100.0, 100.0, 0.0) / 200.0).clamp(0.0, 1.0);
        if self.invert { 1.0 - v } else { v }
    }
}

/// Our own 5 × 7 glyphs for " .:-=+*#%@", sparse to dense; bit 4 is the left column. Used when
/// no font could be read.
const FALLBACK: [[u8; 7]; 10] = [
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

/// Coverage 0–1 of glyph `g` (of `count`) at `(lx, ly)` inside a `cw × ch` cell.
fn ink(s: &Settings, g: usize, lx: i32, ly: i32, cw: i32, ch: i32) -> f32 {
    if s.kind == Kind::Blocks {
        // Shade blocks: empty, light, medium, dark, full, as dot screens of the cell.
        let unit = (ch / 8).max(1);
        let (ux, uy) = (lx / unit, ly / unit);
        return match g {
            0 => 0.0,
            1 => f32::from(u8::from(ux % 2 == 0 && uy % 2 == 0)),
            2 => f32::from(u8::from((ux + uy) % 2 == 0)),
            3 => f32::from(u8::from(!(ux % 2 == 1 && uy % 2 == 1))),
            _ => 1.0,
        };
    }
    if let Some(a) = s.atlas.0.as_deref().filter(|a| a.w > 0 && a.h > 0 && !a.glyphs.is_empty()) {
        let gx = (lx as usize * a.w) / cw.max(1) as usize;
        let gy = (ly as usize * a.h) / ch.max(1) as usize;
        return a.glyphs.get(g).and_then(|b| b.get(gy * a.w + gx)).map_or(0.0, |v| f32::from(*v) / 255.0);
    }
    let (fx, fy) = ((lx * 6 / cw.max(1)) as usize, (ly * 8 / ch.max(1)) as usize);
    let on = fx < 5 && fy < 7 && FALLBACK.get(g % FALLBACK.len()).and_then(|gl| gl.get(fy)).is_some_and(|row| row & (0x10 >> fx) != 0);
    f32::from(u8::from(on))
}

/// How many glyphs the kind has to choose from.
fn count(s: &Settings) -> usize {
    if s.kind == Kind::Blocks {
        return 5;
    }
    s.atlas.0.as_deref().map(|a| a.glyphs.len()).filter(|n| *n > 0).unwrap_or(FALLBACK.len())
}

/// Average straight RGBA of `cell` (clipped to the source window).
fn average(src: &Image, ctx: &Ctx, cell: Rect) -> [f32; 4] {
    let r = cell.intersect(&src.rect);
    if r.is_empty() {
        return [0.0; 4];
    }
    // At most 8 × 8 samples per cell keeps big cells cheap.
    let (sx, sy) = ((r.width() / 8).max(1) as i32, (r.height() / 8).max(1) as i32);
    let mut acc = [0.0f32; 4];
    let mut n = 0.0f32;
    let mut y = r.y0;
    while y < r.y1 {
        let mut x = r.x0;
        while x < r.x1 {
            let c = super::kit::at(src, ctx, x, y);
            for k in 0..4 {
                acc[k] += c[k];
            }
            n += 1.0;
            x += sx;
        }
        y += sy;
    }
    acc.map(|v| v / n.max(1.0))
}

pub(crate) fn kernel(s: &Settings, src: &Image, out: Rect, ctx: &Ctx) -> Vec<f32> {
    let n = src.ch;
    let (ow, oh) = (out.width().max(0) as usize, out.height().max(0) as usize);
    let mut data = super::copy_out(src, out);
    if n == 0 || data.len() < ow * oh * n {
        return data;
    }
    let b = ctx.bounds;
    let (cw, ch) = s.cell();
    let glyphs = count(s);
    let seed = seed_at(s.seed, 0.0);
    let t = clampf(s.time, 0.0, 1e7, 0.0);
    let rows = (b.height() as f32 / ch.max(1) as f32).ceil().max(1.0);
    let trails = clampf(s.trails, 0.0, 100.0, 60.0) / 100.0;
    let green = [0.2, 1.0, 0.35];
    let bg = s.background.map(|v| clampf(v, 0.0, 1.0, 0.0));
    let one = s.color.map(|v| clampf(v, 0.0, 1.0, 1.0));
    let gx0 = (out.x0 - b.x0).div_euclid(cw);
    let gy0 = (out.y0 - b.y0).div_euclid(ch);
    let gx1 = (out.x1 - 1 - b.x0).div_euclid(cw);
    let gy1 = (out.y1 - 1 - b.y0).div_euclid(ch);
    for gy in gy0..=gy1 {
        for gx in gx0..=gx1 {
            let cell = Rect::new(b.x0 + gx * cw, b.y0 + gy * ch, b.x0 + (gx + 1) * cw, b.y0 + (gy + 1) * ch);
            let avg = average(src, ctx, cell);
            let v = s.tone(lum(avg));
            // Which glyph, how bright, and whether it is a stream's head.
            let (g, bright, head) = if s.kind == Kind::CodeRain {
                let speed = 0.25 + hash01(gx, 0, 50, seed) * 0.6;
                let len = 4.0 + trails * rows * (0.3 + hash01(gx, 1, 51, seed) * 0.7);
                let span = rows + len;
                let headrow = (hash01(gx, 2, 52, seed) * span + t * speed).rem_euclid(span);
                let d = headrow - gy as f32;
                let rain = if (0.0..len).contains(&d) { 1.0 - d / len } else { 0.0 };
                let flick = (t * (0.2 + hash01(gx, gy, 53, seed) * 0.6) + hash01(gx, gy, 54, seed) * 8.0).floor() as i32;
                let g = 1 + (hash01(gx, gy.wrapping_add(flick.wrapping_mul(977)), 55, seed) * (glyphs.saturating_sub(1)) as f32) as usize;
                (g.min(glyphs.saturating_sub(1)), v * (1.0 - trails + trails * rain), (0.0..1.0).contains(&d) && trails > 0.0)
            } else {
                (((v * (glyphs.saturating_sub(1)) as f32).round() as usize).min(glyphs.saturating_sub(1)), 1.0, false)
            };
            let base = match s.colors {
                Colors::Green => green,
                Colors::OneColor => one,
                Colors::Original => [avg[0], avg[1], avg[2]],
            };
            // A stream's head glows nearly white.
            let ink_colour = if head { base.map(|c| c + (1.0 - c) * 0.75) } else { base };
            let r = cell.intersect(&out);
            for y in r.y0..r.y1 {
                for x in r.x0..r.x1 {
                    let cover = ink(s, g, x - cell.x0, y - cell.y0, cw, ch) * bright.clamp(0.0, 1.0);
                    let c: [f32; 3] = std::array::from_fn(|k| bg[k] + (ink_colour[k] - bg[k]) * cover);
                    let i = ((y - out.y0) as usize * ow + (x - out.x0) as usize) * n;
                    if let Some(px) = data.get_mut(i..i + n) {
                        let a = if ctx.alpha { px.last().copied().unwrap_or(1.0) } else { 1.0 };
                        set_rgba(ctx, px, [c[0], c[1], c[2], a]);
                    }
                }
            }
        }
    }
    data
}

/// The glyphs of `chars` sorted sparse to dense by how much ink each has, duplicates and
/// empty ones (but the first space) dropped. `render` gives a character's coverage bytes.
pub fn sort_by_ink(glyphs: Vec<(char, Vec<u8>)>) -> Vec<Vec<u8>> {
    let mut v: Vec<(u64, Vec<u8>)> = glyphs.into_iter().map(|(_, b)| (b.iter().map(|x| u64::from(*x)).sum(), b)).collect();
    v.sort_by_key(|(ink, _)| *ink);
    v.dedup_by(|a, b| a.0 == b.0 && a.1 == b.1);
    v.into_iter().map(|(_, b)| b).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_color::ColorMode;

    #[test]
    fn bright_cells_get_more_ink_than_dark_ones() {
        let b = Rect::new(0, 0, 48, 24);
        let mut src = Image::new(b, 3);
        for y in 0..24 {
            for x in 24..48 {
                let i = (y * 48 + x) * 3;
                src.data[i..i + 3].fill(1.0);
            }
        }
        let ctx = Ctx { bounds: b, mode: ColorMode::Rgb, alpha: false };
        for kind in [Kind::Ascii, Kind::Blocks] {
            let o = kernel(&Settings { kind, ..Settings::default() }, &src, b, &ctx);
            let sum = |x0: usize, x1: usize| -> f32 { (0..24).flat_map(|y| (x0..x1).map(move |x| (y, x))).map(|(y, x)| o[(y * 48 + x) * 3]).sum() };
            assert!(sum(24, 48) > sum(0, 24) + 10.0, "{kind:?}");
        }
    }
}
