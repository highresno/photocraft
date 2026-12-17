//! fork(pixel-effects): Bokeh: out-of-focus discs of light over the picture (UPSTREAM.md › Light Leak, Bokeh
//! and Dust). Each disc is round or a polygon (the lens's aperture blades, an octagon by default)
//! with a brighter rim; they take the picture's colour where they sit, mixed with a tint, and are
//! scattered at random over an area or placed where the picture is bright.

use photocraft_geom::Rect;
use photocraft_raster::{Interrupt, Surface};
use serde::{Deserialize, Serialize};

use super::clampf;
use super::sprites::{self, Area, Mark, Prepared, Source, Sprite, rnd};
use crate::Ctx;
use crate::image::Image;

/// Most discs (Amount 100).
const MOST: f32 = 400.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub seed: u32,
    pub source: Source,
    /// Bright Areas: how bright a place must be, 0–100.
    pub threshold: f32,
    /// 0–100: how many discs.
    pub amount: f32,
    /// 1–100: the discs' size (100 = a fifth of the shorter side across).
    pub size: f32,
    /// 0–100: how much sizes differ.
    pub size_variation: f32,
    /// Aperture blades: under 3 = round.
    pub blades: f32,
    /// Degrees.
    pub rotation: f32,
    /// 0–100: the bright rim.
    pub edge: f32,
    /// 0–100: soft edges.
    pub softness: f32,
    /// 0–200.
    pub brightness: f32,
    pub tint: [f32; 3],
    /// 0–100: how much of the picture's colour the discs take.
    pub image_color: f32,
    /// The area (fractions of the bounds; spread 100 = everywhere).
    pub center_x: f32,
    pub center_y: f32,
    pub spread: f32,
    /// Moves every disc along its own path (key it for animation).
    pub drift: f32,
    #[serde(skip)]
    pub sprites: Prepared<Vec<Sprite>>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            seed: 0,
            source: Source::Scatter,
            threshold: 70.0,
            amount: 35.0,
            size: 50.0,
            size_variation: 60.0,
            blades: 8.0,
            rotation: 0.0,
            edge: 40.0,
            softness: 15.0,
            brightness: 60.0,
            tint: [1.0, 1.0, 1.0],
            image_color: 80.0,
            center_x: 0.5,
            center_y: 0.5,
            spread: 100.0,
            drift: 0.0,
            sprites: Prepared::default(),
        }
    }
}

pub(crate) fn prepare(s: &Settings, surface: &Surface, bounds: Rect, ctl: &Interrupt) -> Prepared<Vec<Sprite>> {
    if bounds.is_empty() || ctl.cancelled() {
        return Prepared::default();
    }
    let scene = sprites::scene(surface, bounds);
    let pct = |v: f32, d: f32| clampf(v, 0.0, 100.0, d) / 100.0;
    let count = (pct(s.amount, 0.35).powf(1.5) * MOST).round() as usize;
    let area = Area { center_x: s.center_x, center_y: s.center_y, spread: s.spread };
    let spots = sprites::spots(&scene, bounds, s.seed, count, s.source, s.threshold, area, s.drift);
    let short = bounds.width().min(bounds.height()).max(1) as f32;
    let base = clampf(s.size, 1.0, 100.0, 50.0) / 100.0 * 0.1 * short;
    let var = pct(s.size_variation, 0.6);
    let blades = clampf(s.blades, 0.0, 16.0, 8.0).round() as u8;
    let rot = clampf(s.rotation, -360.0, 360.0, 0.0).to_radians();
    let (edge, soft) = (pct(s.edge, 0.4), pct(s.softness, 0.15));
    let bright = clampf(s.brightness, 0.0, 200.0, 60.0) / 100.0;
    let image = pct(s.image_color, 0.8);
    let mut out = Vec::with_capacity(spots.len());
    for (i, p) in spots.iter().enumerate() {
        if ctl.cancelled() {
            return Prepared::default();
        }
        // Many small discs, a few big ones; the big ones are fainter (further out of focus).
        let k = rnd(s.seed, i, 4);
        let r = (base * (1.0 + var * (k * k * 2.2 - 0.6))).max(1.0);
        let strength = bright * p.weight * (0.35 + 0.65 * rnd(s.seed, i, 5)) * (1.0 - var * 0.4 * k);
        let color = scene.light_color(p.x, p.y, s.tint, image);
        let soft = (soft + rnd(s.seed, i, 6) * 0.08).min(1.0);
        out.push(Sprite::new(p.x, p.y, color.map(|c| c * strength), Mark::Disc { r, blades, rot, edge, soft }));
    }
    Prepared(Some(std::sync::Arc::new(out)))
}

pub(crate) fn kernel(s: &Settings, src: &Image, out: Rect, ctx: &Ctx) -> Vec<f32> {
    let Some(marks) = s.sprites.0.as_deref() else { return super::copy_out(src, out) };
    let light = sprites::draw(marks, out);
    sprites::screen_over(src, out, ctx, &light)
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_color::{ColorMode, PixelFormat, SampleType};

    #[test]
    fn discs_brighten_the_picture_and_light_an_empty_layer() {
        let b = Rect::new(0, 0, 120, 90);
        for alpha in [false, true] {
            let fmt = PixelFormat::new(ColorMode::Rgb, SampleType::F32, alpha);
            let mut surf = Surface::new(fmt);
            let ch = if alpha { 4 } else { 3 };
            surf.write_region(b, &vec![if alpha { 0.0 } else { 0.1 }; 120 * 90 * ch]);
            let s = Settings { amount: 60.0, ..Settings::default() };
            let s = Settings { sprites: prepare(&s, &surf, b, &Interrupt::NONE), ..s };
            let src = Image::read(&surf, b);
            let ctx = Ctx { bounds: b, mode: ColorMode::Rgb, alpha };
            let o = kernel(&s, &src, b, &ctx);
            let before = src.crop(b);
            let lit = o.iter().zip(&before).filter(|(a, c)| *a > *c).count();
            assert!(lit > 100, "alpha {alpha}: {lit}");
        }
    }
}
