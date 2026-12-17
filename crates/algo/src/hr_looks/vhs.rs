//! fork(pixel-effects): VHS: the picture as an old video tape plays it. The colour bleeds sideways past the
//! picture (tape keeps far less colour than brightness), the picture is soft, rows waver, a
//! tracking band of torn rows and white streaks rolls through, tape noise sits on top, and the
//! colours fade toward washed-out blacks. Animated, the noise, band and wobble move every frame.

use photocraft_geom::Rect;
use serde::{Deserialize, Serialize};

use super::clampf;
use super::kit::{at, each, seed_at};
use crate::Ctx;
use crate::image::Image;
use crate::noise::hash01;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Colour bleed, 0–100.
    pub bleed: f32,
    pub softness: f32,
    pub noise: f32,
    pub tracking: f32,
    pub wobble: f32,
    pub fade: f32,
    pub seed: f32,
    pub time: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { bleed: 40.0, softness: 40.0, noise: 25.0, tracking: 30.0, wobble: 20.0, fade: 30.0, seed: 1.0, time: 0.0 }
    }
}

struct P {
    bleed_r: i32,
    bleed_shift: f32,
    soft_r: i32,
    noise: f32,
    tracking: f32,
    wobble: f32,
    fade: f32,
}

impl Settings {
    fn p(&self) -> P {
        let pct = |v: f32, d: f32| clampf(v, 0.0, 100.0, d) / 100.0;
        let bleed = pct(self.bleed, 0.4);
        P {
            bleed_r: (bleed * 14.0).round() as i32,
            bleed_shift: bleed * 5.0,
            soft_r: (pct(self.softness, 0.4) * 3.0).round() as i32,
            noise: pct(self.noise, 0.25),
            tracking: pct(self.tracking, 0.3),
            wobble: pct(self.wobble, 0.2) * 4.0,
            fade: pct(self.fade, 0.3),
        }
    }

    pub(crate) fn reach(&self) -> f32 {
        let p = self.p();
        p.bleed_r as f32 + p.bleed_shift + p.soft_r as f32 + p.wobble + p.tracking * 40.0 + 4.0
    }
}

/// YIQ from straight RGB, and back.
fn yiq(c: [f32; 4]) -> [f32; 3] {
    [0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2], 0.596 * c[0] - 0.274 * c[1] - 0.322 * c[2], 0.211 * c[0] - 0.523 * c[1] + 0.312 * c[2]]
}

fn rgb(q: [f32; 3]) -> [f32; 3] {
    [q[0] + 0.956 * q[1] + 0.621 * q[2], q[0] - 0.272 * q[1] - 0.647 * q[2], q[0] - 1.106 * q[1] + 1.703 * q[2]]
}

pub(crate) fn kernel(s: &Settings, src: &Image, out: Rect, ctx: &Ctx) -> Vec<f32> {
    let p = s.p();
    let seed = seed_at(s.seed, s.time);
    let t = clampf(s.time, 0.0, 1e7, 0.0);
    let b = ctx.bounds;
    let h = b.height().max(1) as f32;
    // The tracking band rolls up the picture; static pictures keep it low.
    let band_h = (h * 0.06).max(4.0);
    let band_y = b.y0 as f32 + h * (0.82 - (t * 0.013 + hash01(0, 0, 40, s.seed as u32) * 0.1).fract() * if t > 0.0 { 1.0 } else { 0.0 });
    let row = |y: i32| -> (f32, f32) {
        let yf = y as f32;
        let mut dx = p.wobble * ((yf * 0.045 + t * 0.9).sin() * 0.6 + (yf * 0.31 + t * 2.3).sin() * 0.25 + (hash01(y, 1, 41, seed) - 0.5) * 0.3);
        // Inside the band: rows torn sideways, more toward its middle.
        let inside = 1.0 - ((yf - band_y) / band_h).abs();
        let mut band = 0.0;
        if p.tracking > 0.0 && inside > 0.0 {
            band = inside * p.tracking;
            dx += (hash01(y, 2, 42, seed) - 0.3) * 40.0 * band;
        }
        (dx, band)
    };
    let (br, sr) = (p.bleed_r, p.soft_r);
    each(src, out, ctx, |x, y, c0| {
        let (dx, band) = row(y);
        let sx = x as f32 + dx;
        let ix = sx.round().clamp(-1e8, 1e8) as i32;
        // Brightness: a short sideways blur.
        let mut luma = 0.0;
        for k in -sr..=sr {
            luma += yiq(at(src, ctx, ix + k, y))[0];
        }
        luma /= (2 * sr + 1) as f32;
        // Colour: a long sideways blur, pulled to the right.
        let cx = (sx - p.bleed_shift).round().clamp(-1e8, 1e8) as i32;
        let (mut i, mut q) = (0.0, 0.0);
        let step = (br / 4).max(1);
        let mut n = 0.0;
        let mut k = -br;
        while k <= br {
            let v = yiq(at(src, ctx, cx + k, y));
            i += v[1];
            q += v[2];
            n += 1.0;
            k += step;
        }
        let (mut i, mut q) = (i / n, q / n);
        // Fade: less colour, lifted blacks, a slight warm-magenta cast.
        luma = luma * (1.0 - p.fade * 0.18) + p.fade * 0.07;
        i = i * (1.0 - p.fade * 0.35) + p.fade * 0.015;
        q = q * (1.0 - p.fade * 0.35) + p.fade * 0.01;
        // Tape noise: fine grain, and white streaks along a few rows.
        if p.noise > 0.0 {
            luma += (hash01(x, y, 43, seed) - 0.5) * p.noise * 0.25;
            let streak = hash01(y, (x - b.x0).div_euclid(23), 44, seed);
            if streak > 1.0 - p.noise * 0.004 {
                luma += 0.6 * p.noise;
            }
        }
        if band > 0.0 {
            luma += (hash01(x.div_euclid(3), y, 45, seed) - 0.4) * band * 0.9;
        }
        let o = rgb([luma, i, q]);
        [o[0], o[1], o[2], c0[3]]
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_color::ColorMode;

    #[test]
    fn a_red_edge_bleeds_sideways() {
        let b = Rect::new(0, 0, 64, 16);
        let mut src = Image::new(b, 3);
        for y in 0..16 {
            for x in 0..32 {
                src.data[(y * 64 + x) * 3] = 1.0;
            }
        }
        let ctx = Ctx { bounds: b, mode: ColorMode::Rgb, alpha: false };
        let s = Settings { noise: 0.0, tracking: 0.0, wobble: 0.0, fade: 0.0, ..Settings::default() };
        let o = kernel(&s, &src, b, &ctx);
        let red = |x: usize| o[(8 * 64 + x) * 3] - o[(8 * 64 + x) * 3 + 1];
        assert!(red(36) > 0.05, "colour reaches past the edge: {}", red(36));
    }
}
