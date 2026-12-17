//! fork(pixel-effects): Film Grain: the grain of real film. Soft clumps of a set size (two scales, Roughness
//! mixes the finer one in), strongest in the midtones as on film, mono or in colour, and new grain
//! every frame when it animates. The grain sits on document pixels, so tiles join seamlessly.

use photocraft_geom::Rect;
use serde::{Deserialize, Serialize};

use super::clampf;
use super::kit::{each, lum, seed_at};
use crate::Ctx;
use crate::image::Image;
use crate::noise::hash01;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// 0–100.
    pub amount: f32,
    /// Grain size, 0–100 (about 0.5 to 6 pixels).
    pub size: f32,
    pub roughness: f32,
    /// 0 = mono grain, 100 = each colour its own grain.
    pub color: f32,
    /// How much grain the shadows and the highlights get (the midtones get it all), 0–100.
    pub shadows: f32,
    pub highlights: f32,
    pub seed: f32,
    /// The frame clock ([`super::kit::clock`]).
    pub time: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { amount: 25.0, size: 25.0, roughness: 50.0, color: 0.0, shadows: 60.0, highlights: 30.0, seed: 1.0, time: 0.0 }
    }
}

/// Smooth value noise in `-1..1` at document position `(x, y)` with cells of `cell` pixels.
fn value(x: f32, y: f32, cell: f32, c: u32, seed: u32) -> f32 {
    let (u, v) = (x / cell, y / cell);
    let (fx, fy) = (u.floor(), v.floor());
    let (tx, ty) = (u - fx, v - fy);
    let (sx, sy) = (tx * tx * (3.0 - 2.0 * tx), ty * ty * (3.0 - 2.0 * ty));
    let (ix, iy) = (fx.clamp(-1e8, 1e8) as i32, fy.clamp(-1e8, 1e8) as i32);
    let h = |dx: i32, dy: i32| hash01(ix.wrapping_add(dx), iy.wrapping_add(dy), c, seed) * 2.0 - 1.0;
    let top = h(0, 0) + (h(1, 0) - h(0, 0)) * sx;
    let bottom = h(0, 1) + (h(1, 1) - h(0, 1)) * sx;
    top + (bottom - top) * sy
}

/// One grain value: the main clumps plus the finer ones by `rough`.
fn grain(x: i32, y: i32, cell: f32, rough: f32, c: u32, seed: u32) -> f32 {
    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
    let main = if cell <= 1.0 { hash01(x, y, c, seed) * 2.0 - 1.0 } else { value(px, py, cell, c, seed) * 1.6 };
    let fine = hash01(x, y, c.wrapping_add(17), seed) * 2.0 - 1.0;
    main * (1.0 - rough * 0.6) + fine * rough * 0.8
}

pub(crate) fn kernel(s: &Settings, src: &Image, out: Rect, ctx: &Ctx) -> Vec<f32> {
    let amount = clampf(s.amount, 0.0, 100.0, 25.0) / 100.0 * 0.3;
    if amount <= 0.0 {
        return super::copy_out(src, out);
    }
    let cell = 0.5 + clampf(s.size, 0.0, 100.0, 25.0) / 100.0 * 5.5;
    let rough = clampf(s.roughness, 0.0, 100.0, 50.0) / 100.0;
    let colour = clampf(s.color, 0.0, 100.0, 0.0) / 100.0;
    let (sh, hi) = (clampf(s.shadows, 0.0, 100.0, 60.0) / 100.0, clampf(s.highlights, 0.0, 100.0, 30.0) / 100.0);
    let seed = seed_at(s.seed, s.time);
    each(src, out, ctx, |x, y, c| {
        let l = lum(c);
        let response = if l < 0.5 { sh + (1.0 - sh) * (l * 2.0) } else { 1.0 + (hi - 1.0) * ((l - 0.5) * 2.0) };
        let mono = grain(x, y, cell, rough, 0, seed);
        let mut o = c;
        for k in 0..3 {
            let g = if colour > 0.0 { mono + (grain(x, y, cell, rough, 1 + k as u32, seed) - mono) * colour } else { mono };
            o[k] = c[k] + g * amount * response;
        }
        o
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_color::ColorMode;

    #[test]
    fn grain_changes_grey_and_a_new_frame_gives_new_grain() {
        let b = Rect::new(0, 0, 32, 32);
        let mut src = Image::new(b, 3);
        src.data.fill(0.5);
        let ctx = Ctx { bounds: b, mode: ColorMode::Rgb, alpha: false };
        let a = kernel(&Settings::default(), &src, b, &ctx);
        assert!(a.iter().any(|v| (*v - 0.5).abs() > 0.02), "grain shows");
        let later = kernel(&Settings { time: 1.0, ..Settings::default() }, &src, b, &ctx);
        assert_ne!(a, later, "a new frame has new grain");
    }
}
