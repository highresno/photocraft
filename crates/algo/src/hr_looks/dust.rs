//! fork(pixel-effects): Dust: specks and thin hairs floating in the light in front of the picture (UPSTREAM.md ›
//! Light Leak, Bokeh and Dust). Depth makes some specks near the lens: big, soft and faint, the
//! rest small and sharp. Scattered over an area or gathered where the picture is bright (dust
//! shows where light falls on it).

use photocraft_geom::Rect;
use photocraft_raster::{Interrupt, Surface};
use serde::{Deserialize, Serialize};

use super::clampf;
use super::sprites::{self, Area, Mark, Prepared, Source, Sprite, rnd};
use crate::Ctx;
use crate::image::Image;

/// Most specks (Amount 100) and hairs (Hairs 100).
const MOST_SPECKS: f32 = 4000.0;
const MOST_HAIRS: f32 = 60.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub seed: u32,
    pub source: Source,
    pub threshold: f32,
    /// 0–100: how many specks.
    pub amount: f32,
    /// 1–100: speck and hair size (20 = about 1 px a speck per 1000 px of the shorter side).
    pub size: f32,
    /// 0–100: how many hairs.
    pub hairs: f32,
    /// 0–100: how many specks are near the lens (big, soft, faint).
    pub depth: f32,
    /// 0–200.
    pub brightness: f32,
    pub tint: [f32; 3],
    pub image_color: f32,
    pub center_x: f32,
    pub center_y: f32,
    pub spread: f32,
    pub drift: f32,
    #[serde(skip)]
    pub sprites: Prepared<Vec<Sprite>>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            seed: 0,
            source: Source::Scatter,
            threshold: 60.0,
            amount: 40.0,
            size: 20.0,
            hairs: 20.0,
            depth: 40.0,
            brightness: 80.0,
            tint: [1.0, 1.0, 1.0],
            image_color: 20.0,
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
    let area = Area { center_x: s.center_x, center_y: s.center_y, spread: s.spread };
    let short = bounds.width().min(bounds.height()).max(1) as f32;
    // One speck's radius at Size 20: about a pixel per thousand pixels of the shorter side.
    let unit = (short / 1000.0).max(0.6) * clampf(s.size, 1.0, 100.0, 20.0) / 20.0;
    let bright = clampf(s.brightness, 0.0, 200.0, 80.0) / 100.0;
    let image = pct(s.image_color, 0.2);
    let depth = pct(s.depth, 0.4);
    let specks = (pct(s.amount, 0.4).powf(1.5) * MOST_SPECKS).round() as usize;
    let hairs = (pct(s.hairs, 0.2) * MOST_HAIRS).round() as usize;
    let mut out = Vec::with_capacity(specks + hairs);
    for (i, p) in sprites::spots(&scene, bounds, s.seed, specks, s.source, s.threshold, area, s.drift).iter().enumerate() {
        if ctl.cancelled() {
            return Prepared::default();
        }
        let color = scene.light_color(p.x, p.y, s.tint, image);
        // Most specks are faint, a few catch the light.
        let k = rnd(s.seed, i, 4);
        let near = rnd(s.seed, i, 7) < depth * 0.45;
        let (r, soft, strength) = if near {
            (unit * (4.0 + 10.0 * rnd(s.seed, i, 8)), 1.0, 0.12 + 0.2 * k)
        } else {
            (unit * (0.5 + 1.6 * k * k), 0.7, 0.25 + 0.75 * k.powi(3))
        };
        let strength = strength * bright * p.weight;
        out.push(Sprite::new(p.x, p.y, color.map(|c| c * strength), Mark::Disc { r, blades: 0, rot: 0.0, edge: 0.0, soft }));
    }
    // Hairs follow their own seed stream so changing Amount keeps them in place.
    let hair_seed = s.seed.wrapping_add(0x5bd1);
    for (i, p) in sprites::spots(&scene, bounds, hair_seed, hairs, s.source, s.threshold, area, s.drift).iter().enumerate() {
        let len = unit * (12.0 + 40.0 * rnd(hair_seed, i, 4));
        let a = rnd(hair_seed, i, 5) * std::f32::consts::TAU;
        let bend = (rnd(hair_seed, i, 6) - 0.5) * 0.8 * len;
        let to = [p.x + a.cos() * len, p.y + a.sin() * len];
        let mid = [p.x + a.cos() * len * 0.5 - a.sin() * bend, p.y + a.sin() * len * 0.5 + a.cos() * bend];
        let color = scene.light_color(p.x, p.y, s.tint, image);
        let strength = bright * p.weight * (0.25 + 0.35 * rnd(hair_seed, i, 7));
        out.push(Sprite::new(p.x, p.y, color.map(|c| c * strength), Mark::Hair { bend: mid, to, width: (unit * 0.45).max(0.35) }));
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

    fn lit(s: Settings) -> usize {
        let b = Rect::new(0, 0, 200, 150);
        let fmt = PixelFormat::new(ColorMode::Rgb, SampleType::F32, false);
        let mut surf = Surface::new(fmt);
        surf.write_region(b, &vec![0.05f32; 200 * 150 * 3]);
        let s = Settings { sprites: prepare(&s, &surf, b, &Interrupt::NONE), ..s };
        let src = Image::read(&surf, b);
        let ctx = Ctx { bounds: b, mode: ColorMode::Rgb, alpha: false };
        let o = kernel(&s, &src, b, &ctx);
        o.iter().zip(src.crop(b)).filter(|(a, c)| **a > *c + 0.01).count()
    }

    #[test]
    fn more_dust_lights_more_of_the_picture() {
        let few = lit(Settings { amount: 10.0, hairs: 0.0, ..Settings::default() });
        let many = lit(Settings { amount: 80.0, hairs: 0.0, ..Settings::default() });
        assert!(few > 0);
        assert!(many > few * 2, "{few} → {many}");
    }

    #[test]
    fn drift_moves_the_specks() {
        let b = Rect::new(0, 0, 200, 150);
        let fmt = PixelFormat::new(ColorMode::Rgb, SampleType::F32, false);
        let surf = Surface::new(fmt);
        let place = |drift: f32| {
            let s = Settings { drift, ..Settings::default() };
            prepare(&s, &surf, b, &Interrupt::NONE).0.map(|v| v.iter().map(|m| (m.x, m.y)).collect::<Vec<_>>()).unwrap_or_default()
        };
        assert_ne!(place(0.0), place(30.0));
    }
}
