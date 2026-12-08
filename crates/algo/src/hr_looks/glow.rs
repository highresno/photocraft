//! fork: Smart Glow (UPSTREAM.md › Smart Glow): a modern layered glow for any layer, pixels or
//! vectors. Three layers of light from the same source: a tight hot **core**, a medium halo and a
//! wide soft **bloom**, all as one colour that runs to white where the light is strongest
//! (**heat**). The source is the layer's shape (its alpha) or its bright areas. The light lies over
//! the shape too (a lit tube), or only round it, behind the shape.
//!
//! The core is blurred per tile from the real pixels (sharp at any size); the medium and wide
//! layers are blurred once per run on a small copy ([`prepare`]), since they are soft anyway.

use photocraft_geom::Rect;
use photocraft_raster::{Interrupt, Surface};
use serde::{Deserialize, Serialize};

use super::guide;
use super::rim::screen;
use super::{Guide, GuideData, clampf};
use crate::Ctx;
use crate::fxutil::{rgba, set_rgba};
use crate::image::Image;

/// The guide's longer side: the medium and wide layers are soft, so this is plenty.
const SIDE: usize = 1024;

/// What gives off the light.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    /// The layer's shape: every covered pixel glows.
    #[default]
    Shape,
    /// Only the bright parts (a photo, a lit line on a dark layer).
    Bright,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub color: [f32; 3],
    /// How far the light reaches, pixels (the bloom's size; the core and halo scale with it).
    pub spread: f32,
    /// 0–100: the tight hot glow right at the shape.
    pub core: f32,
    /// 0–100: the wide soft light.
    pub bloom: f32,
    /// 0–100: how far the strongest light runs to white.
    pub heat: f32,
    /// 0–200 %: all the light.
    pub intensity: f32,
    pub source: Source,
    /// The light lies over the shape too; off, it glows only round it, behind the shape.
    pub over_shape: bool,
    #[serde(skip)]
    pub guide: Guide,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            color: [1.0, 0.72, 0.45],
            spread: 40.0,
            core: 60.0,
            bloom: 50.0,
            heat: 50.0,
            intensity: 100.0,
            source: Source::Shape,
            over_shape: true,
            guide: Guide::default(),
        }
    }
}

impl Settings {
    fn spread_px(&self) -> f32 {
        clampf(self.spread, 1.0, 400.0, 40.0)
    }

    /// The core's blur (sigma, pixels).
    fn core_sigma(&self) -> f32 {
        (self.spread_px() * 0.06).clamp(0.5, 24.0)
    }

    /// How far a tile reads past its edge for the core.
    pub(crate) fn reach(&self) -> f32 {
        self.core_sigma() * 3.0
    }
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How much straight RGBA `c` gives off light.
fn emission(source: Source, c: [f32; 4]) -> f32 {
    let a = c[3].clamp(0.0, 1.0);
    match source {
        Source::Shape => a,
        Source::Bright => a * smoothstep(0.55, 1.0, 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]),
    }
}

/// The medium and wide layers, blurred once on a small copy: planes 0 (halo) and 1 (bloom).
pub(crate) fn prepare(s: &Settings, surface: &Surface, bounds: Rect, ctl: &Interrupt) -> Guide {
    let (px, w, h, step) = guide::read(surface, bounds, SIDE);
    if ctl.cancelled() || w == 0 || h == 0 {
        return Guide::default();
    }
    let e: Vec<f32> = px.iter().map(|p| emission(s.source, *p)).collect();
    let spread = s.spread_px() / step as f32;
    let halo = guide::blur(&e, w, h, spread * 0.3);
    if ctl.cancelled() {
        return Guide::default();
    }
    let bloom = guide::blur(&e, w, h, spread);
    Guide(super::arc(GuideData { rect: bounds, step: step as f32, w, h, planes: vec![halo, bloom], bytes: Vec::new() }))
}

/// Straight RGBA `top` over `bottom`.
fn over(top: [f32; 4], bottom: [f32; 4]) -> [f32; 4] {
    let a = top[3] + bottom[3] * (1.0 - top[3]);
    if a <= 1e-6 {
        return [0.0; 4];
    }
    let mut o = [0.0f32; 4];
    for k in 0..3 {
        o[k] = ((top[k] * top[3] + bottom[k] * bottom[3] * (1.0 - top[3])) / a).clamp(0.0, 1.0);
    }
    o[3] = a;
    o
}

pub(crate) fn kernel(s: &Settings, src: &Image, out: Rect, ctx: &Ctx) -> Vec<f32> {
    let n = src.ch;
    let (ow, oh) = (out.width() as usize, out.height() as usize);
    let mut data = super::copy_out(src, out);
    if n == 0 || data.len() < ow * oh * n {
        return data;
    }
    // The core: the source blurred over the tile and its halo, from the real pixels.
    let (sw, sh) = (src.rect.width().max(0) as usize, src.rect.height().max(0) as usize);
    let mut core = Vec::with_capacity(sw * sh);
    for y in src.rect.y0..src.rect.y1 {
        for x in src.rect.x0..src.rect.x1 {
            let mut c = rgba(ctx, src.px(x, y));
            if !ctx.alpha {
                c[3] = 1.0;
            }
            core.push(emission(s.source, c));
        }
    }
    crate::fxutil::gauss_blur_n(&mut core, sw, sh, 1, s.core_sigma());
    let g = s.guide.0.as_deref();
    let k_core = clampf(s.core, 0.0, 100.0, 60.0) / 100.0 * 1.5;
    let k_bloom = clampf(s.bloom, 0.0, 100.0, 50.0) / 100.0;
    let gain = clampf(s.intensity, 0.0, 200.0, 100.0) / 100.0;
    let heat = clampf(s.heat, 0.0, 100.0, 50.0) / 100.0;
    let col = s.color.map(|v| clampf(v, 0.0, 1.0, 1.0));
    for y in out.y0..out.y1 {
        for x in out.x0..out.x1 {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let ci = (y - src.rect.y0) as usize * sw + (x - src.rect.x0) as usize;
            let c_core = core.get(ci).copied().unwrap_or(0.0);
            let (halo, bloom) = g.map_or((0.0, 0.0), |g| (g.sample(0, fx, fy), g.sample(1, fx, fy)));
            let raw = gain * (k_core * c_core + k_bloom * (0.7 * halo + 0.6 * bloom));
            if raw < 1e-4 {
                continue;
            }
            // Soft roll-off, so strong light saturates instead of clipping.
            let l = 1.0 - (-raw * 1.6).exp();
            let t = heat * smoothstep(0.3, 1.0, l);
            let light = col.map(|v| (v * (1.0 - t) + t) * l);
            let i = ((y - out.y0) as usize * ow + (x - out.x0) as usize) * n;
            if let Some(px) = data.get_mut(i..i + n) {
                let mut c = rgba(ctx, px);
                if !ctx.alpha {
                    c[3] = 1.0;
                }
                let lit = if s.over_shape { screen(c, light) } else { over(c, screen([0.0; 4], light)) };
                set_rgba(ctx, px, lit);
            }
        }
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_color::{ColorMode, PixelFormat, SampleType};

    /// A thin grey bar across a transparent 96 × 64 layer, glowed.
    fn glow(s: Settings) -> Vec<f32> {
        let b = Rect::new(0, 0, 96, 64);
        let fmt = PixelFormat::new(ColorMode::Rgb, SampleType::F32, true);
        let mut surf = Surface::new(fmt);
        let mut px = vec![0.0f32; 96 * 64 * 4];
        for y in 30..34 {
            for x in 8..88 {
                let i = (y * 96 + x) * 4;
                px[i..i + 4].copy_from_slice(&[0.4, 0.4, 0.4, 1.0]);
            }
        }
        surf.write_region(b, &px);
        let s = Settings { guide: prepare(&s, &surf, b, &Interrupt::NONE), ..s };
        let halo = s.reach().ceil() as i32 + 2;
        let src = Image::read(&surf, b.inflate(halo));
        kernel(&s, &src, b, &Ctx { bounds: b, mode: ColorMode::Rgb, alpha: true })
    }

    #[test]
    fn light_fades_with_distance_and_the_core_runs_hot() {
        let o = glow(Settings { spread: 12.0, ..Settings::default() });
        let alpha = |y: usize| o[(y * 96 + 48) * 4 + 3];
        assert!(alpha(36) > alpha(44) && alpha(44) > 0.0, "glow past the bar fades outward");
        // Heat: the bar itself is lit toward white (blue rises though the colour is warm).
        assert!(o[(32 * 96 + 48) * 4 + 2] > 0.6);
        let cold = glow(Settings { spread: 12.0, heat: 0.0, ..Settings::default() });
        assert!(o[(32 * 96 + 48) * 4 + 2] > cold[(32 * 96 + 48) * 4 + 2]);
    }

    #[test]
    fn behind_the_shape_keeps_its_own_colour() {
        let o = glow(Settings { spread: 12.0, over_shape: false, ..Settings::default() });
        let at = (32 * 96 + 48) * 4;
        assert!((o[at] - 0.4).abs() < 1e-3 && (o[at + 3] - 1.0).abs() < 1e-3);
        assert!(o[(40 * 96 + 48) * 4 + 3] > 0.0, "still glows round it");
    }
}
