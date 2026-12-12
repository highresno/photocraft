//! fork(pixel-effects): Smart Glow (UPSTREAM.md › Smart Glow): a glow that behaves like light from an emissive
//! surface in a 3D renderer's compositor. Two styles:
//!
//! - **Bloom**: a bright pass (threshold with a soft knee), then a blur pyramid: the light is
//!   halved in size level by level and added back up, each level as strong as the others, so the
//!   glow is hot and tight near the source and fades out wide and smooth.
//! - **Fog Glow**: the same pyramid with the wide levels weighted up, a very wide, foggy haze with
//!   a soft falloff.
//!
//! The light is the source's own colour (mixed toward **Color** by **Tint**), worked in linear
//! light and added, never screened, so it carries energy like real light. Where the sum runs past
//! white it runs to white, keeping the hue on the way (a red neon tube is white in the middle and
//! red round it). The pyramid is energy conserving: the levels share the source's light, and
//! **Strength** scales it all (like an emission strength above 1).
//!
//! The finest level is blurred per tile from the real pixels (sharp at any size); the others are
//! built once per run on a copy of at most 1024 px ([`prepare`]).

use photocraft_geom::Rect;
use photocraft_raster::{Interrupt, Surface};
use serde::{Deserialize, Serialize};

use super::guide;
use super::{Guide, GuideData, clampf};
use crate::Ctx;
use crate::fxutil::{rgba, set_rgba};
use crate::image::Image;

/// The guide's longer side: the wide levels are soft, so this is plenty.
const SIDE: usize = 1024;
/// Most pyramid levels below the finest.
const MAX_LEVELS: usize = 12;

/// What gives off the light.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    /// The layer's shape: every covered pixel glows in its own colour.
    #[default]
    Shape,
    /// Only the parts brighter than the threshold (a photo, a lit line on a dark layer).
    Bright,
}

/// How the light spreads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Style {
    /// Hot and tight near the source, fading wide and smooth.
    #[default]
    Bloom,
    /// A very wide, foggy haze.
    FogGlow,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub style: Style,
    pub source: Source,
    /// 0–100: how bright a pixel must be to glow (Glow From bright areas).
    pub threshold: f32,
    /// 0–100: the soft knee round the threshold.
    pub softness: f32,
    /// How far the light reaches, pixels.
    pub size: f32,
    /// 0–2000 %: the light's strength (above 100 the source acts brighter than white).
    pub strength: f32,
    pub color: [f32; 3],
    /// 0–100: the light's colour from the source's own (0) to `color` (100).
    pub tint: f32,
    /// The light lies over the shape too; off, it glows only round it, behind the shape.
    pub over_shape: bool,
    #[serde(skip)]
    pub guide: Guide,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            style: Style::Bloom,
            source: Source::Shape,
            threshold: 80.0,
            softness: 50.0,
            size: 80.0,
            strength: 600.0,
            color: [1.0, 0.72, 0.45],
            tint: 0.0,
            over_shape: true,
            guide: Guide::default(),
        }
    }
}

impl Settings {
    fn size_px(&self) -> f32 {
        clampf(self.size, 1.0, 1000.0, 80.0) * if self.style == Style::FogGlow { 2.0 } else { 1.0 }
    }

    /// The finest level's blur (sigma, document pixels) on a guide of `step`.
    fn fine_sigma(step: f32) -> f32 {
        (step * 0.6).clamp(1.0, 8.0)
    }

    /// How far a tile reads past its edge for the finest level.
    pub(crate) fn reach(&self) -> f32 {
        // The guide's step is not known here: the largest it can be for the finest level's cap.
        Self::fine_sigma(f32::MAX) * 3.0
    }

    /// The pyramid's levels below the finest on a `w × h` guide of `step`, and each level's
    /// weight, the finest (per tile) first; the weights sum to 1.
    fn weights(&self, step: f32, w: usize, h: usize) -> Vec<f32> {
        let reach = (self.size_px() / step.max(1.0)).max(1.0);
        let mut levels = reach.log2().round().max(1.0) as usize;
        // Each level halves the guide; stop while it is still a few pixels across.
        let mut side = w.min(h);
        let mut fit = 0;
        while side >= 4 && fit < MAX_LEVELS {
            side = side.div_ceil(2);
            fit += 1;
        }
        levels = levels.min(fit.max(1));
        let grow: f32 = if self.style == Style::FogGlow { 1.3 } else { 1.0 };
        let mut ws: Vec<f32> = (0..=levels).map(|i| grow.powi(i as i32)).collect();
        let sum: f32 = ws.iter().sum();
        if sum > 0.0 {
            ws.iter_mut().for_each(|v| *v /= sum);
        }
        ws
    }
}

fn to_lin(v: f32) -> f32 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

fn to_srgb(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}

fn maxc(c: [f32; 3]) -> f32 {
    c[0].max(c[1]).max(c[2])
}

/// The light straight sRGB RGBA `c` gives off, linear and premultiplied, before Strength.
fn emission(s: &Settings, c: [f32; 4]) -> [f32; 3] {
    let a = c[3].clamp(0.0, 1.0);
    let lin = [to_lin(c[0].clamp(0.0, 1.0)), to_lin(c[1].clamp(0.0, 1.0)), to_lin(c[2].clamp(0.0, 1.0))];
    let tint = clampf(s.tint, 0.0, 100.0, 0.0) / 100.0;
    let col = s.color.map(|v| to_lin(clampf(v, 0.0, 1.0, 1.0)));
    match s.source {
        Source::Shape => std::array::from_fn(|k| a * (lin[k] * (1.0 - tint) + col[k] * tint)),
        Source::Bright => {
            // Bright pass with a soft knee: full above threshold + knee, a quadratic ramp in it.
            let t = to_lin(clampf(s.threshold, 0.0, 100.0, 80.0) / 100.0);
            let knee = (t * clampf(s.softness, 0.0, 100.0, 50.0) / 100.0).max(1e-4);
            let br = maxc(lin);
            let soft = (br - t + knee).clamp(0.0, 2.0 * knee);
            let soft = soft * soft / (4.0 * knee);
            let k = soft.max(br - t) / br.max(1e-4);
            let bp = lin.map(|v| v * k.max(0.0));
            let m = maxc(bp);
            std::array::from_fn(|i| a * (bp[i] * (1.0 - tint) + m * col[i] * tint))
        }
    }
}

/// Clamped read of a `w × h` 3-channel plane.
fn at(p: &[f32], w: usize, h: usize, x: isize, y: isize, k: usize) -> f32 {
    let x = x.clamp(0, w as isize - 1) as usize;
    let y = y.clamp(0, h as isize - 1) as usize;
    p.get((y * w + x) * 3 + k).copied().unwrap_or(0.0)
}

/// Half size, with a 4 × 4 [1 3 3 1] filter so nothing aliases.
fn down(p: &[f32], w: usize, h: usize) -> (Vec<f32>, usize, usize) {
    let (w2, h2) = (w.div_ceil(2), h.div_ceil(2));
    let f = [1.0f32, 3.0, 3.0, 1.0];
    let mut o = vec![0.0f32; w2 * h2 * 3];
    for y in 0..h2 {
        for x in 0..w2 {
            for k in 0..3 {
                let mut acc = 0.0;
                for (j, fy) in f.iter().enumerate() {
                    for (i, fx) in f.iter().enumerate() {
                        acc += fx * fy * at(p, w, h, (2 * x + i) as isize - 1, (2 * y + j) as isize - 1, k);
                    }
                }
                o[(y * w2 + x) * 3 + k] = acc / 64.0;
            }
        }
    }
    (o, w2, h2)
}

/// `p` (`w2 × h2`) doubled to `w × h`: bilinear, then a [1 2 1] tent so the steps don't show.
fn up(p: &[f32], w2: usize, h2: usize, w: usize, h: usize) -> Vec<f32> {
    let mut o = vec![0.0f32; w * h * 3];
    for y in 0..h {
        let fy = (y as f32 + 0.5) / 2.0 - 0.5;
        let y0 = fy.floor();
        let ty = fy - y0;
        for x in 0..w {
            let fx = (x as f32 + 0.5) / 2.0 - 0.5;
            let x0 = fx.floor();
            let tx = fx - x0;
            let (x0, y0) = (x0 as isize, y0 as isize);
            for k in 0..3 {
                let t = at(p, w2, h2, x0, y0, k) * (1.0 - tx) + at(p, w2, h2, x0 + 1, y0, k) * tx;
                let b = at(p, w2, h2, x0, y0 + 1, k) * (1.0 - tx) + at(p, w2, h2, x0 + 1, y0 + 1, k) * tx;
                o[(y * w + x) * 3 + k] = t * (1.0 - ty) + b * ty;
            }
        }
    }
    tent(&o, w, h)
}

fn tent(p: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut a = vec![0.0f32; p.len()];
    for y in 0..h {
        for x in 0..w {
            for k in 0..3 {
                let (xi, yi) = (x as isize, y as isize);
                a[(y * w + x) * 3 + k] = (at(p, w, h, xi - 1, yi, k) + 2.0 * at(p, w, h, xi, yi, k) + at(p, w, h, xi + 1, yi, k)) / 4.0;
            }
        }
    }
    let mut o = vec![0.0f32; p.len()];
    for y in 0..h {
        for x in 0..w {
            for k in 0..3 {
                let (xi, yi) = (x as isize, y as isize);
                o[(y * w + x) * 3 + k] = (at(&a, w, h, xi, yi - 1, k) + 2.0 * at(&a, w, h, xi, yi, k) + at(&a, w, h, xi, yi + 1, k)) / 4.0;
            }
        }
    }
    o
}

/// The wide levels, built once on a small copy and summed: planes 0–2 (linear R, G, B, weighted,
/// before Strength).
pub(crate) fn prepare(s: &Settings, surface: &Surface, bounds: Rect, ctl: &Interrupt) -> Guide {
    let (px, w, h, step) = guide::read(surface, bounds, SIDE);
    if ctl.cancelled() || w == 0 || h == 0 {
        return Guide::default();
    }
    let ws = s.weights(step as f32, w, h);
    let mut e = Vec::with_capacity(w * h * 3);
    for p in &px {
        e.extend_from_slice(&emission(s, *p));
    }
    // The pyramid: level i is the light at 1 / 2^i size.
    let mut lv = vec![(e, w, h)];
    for _ in 1..ws.len() {
        if ctl.cancelled() {
            return Guide::default();
        }
        let Some((p, pw, ph)) = lv.last() else { break };
        let next = down(p, *pw, *ph);
        lv.push(next);
    }
    // Up again from the widest, adding each level at its weight; the finest (level 0) is the
    // tiles' own.
    let Some((top, mut cw, mut ch)) = lv.last().cloned() else { return Guide::default() };
    let wl = ws.last().copied().unwrap_or(0.0);
    let mut acc: Vec<f32> = top.iter().map(|v| v * wl).collect();
    for i in (0..lv.len().saturating_sub(1)).rev() {
        if ctl.cancelled() {
            return Guide::default();
        }
        let Some((p, pw, ph)) = lv.get(i) else { break };
        acc = up(&acc, cw, ch, *pw, *ph);
        (cw, ch) = (*pw, *ph);
        if i > 0 {
            let wi = ws.get(i).copied().unwrap_or(0.0);
            acc.iter_mut().zip(p).for_each(|(a, v)| *a += v * wi);
        }
    }
    let planes = (0..3).map(|k| acc.iter().skip(k).step_by(3).copied().collect()).collect();
    Guide(super::arc(GuideData { rect: bounds, step: step as f32, w, h, planes, bytes: Vec::new() }))
}

/// Linear light past white runs to white, keeping its hue on the way.
fn whiten(c: [f32; 3]) -> [f32; 3] {
    let m = maxc(c);
    if m <= 1.0 {
        return c;
    }
    let t = 1.0 - (-(m - 1.0) * 0.8).exp();
    c.map(|v| v / m * (1.0 - t) + t)
}

/// Straight sRGB RGBA `c` lit by linear `light`, the light over it (`over`) or behind it.
fn light_up(c: [f32; 4], light: [f32; 3], over: bool) -> [f32; 4] {
    let a = c[3].clamp(0.0, 1.0);
    let base = [to_lin(c[0].clamp(0.0, 1.0)), to_lin(c[1].clamp(0.0, 1.0)), to_lin(c[2].clamp(0.0, 1.0))];
    let (rgb, alpha) = if over {
        let p: [f32; 3] = std::array::from_fn(|k| base[k] * a + light[k]);
        let alpha = a.max(maxc(p).min(1.0));
        if alpha <= 1e-6 {
            return c;
        }
        (whiten(p.map(|v| v / alpha)), alpha)
    } else {
        let la = maxc(light).min(1.0);
        let out = a + la * (1.0 - a);
        if out <= 1e-6 {
            return c;
        }
        let lc = if la > 1e-6 { whiten(light.map(|v| v / la)) } else { [0.0; 3] };
        (std::array::from_fn(|k| (base[k] * a + lc[k] * la * (1.0 - a)) / out), out)
    };
    [to_srgb(rgb[0]), to_srgb(rgb[1]), to_srgb(rgb[2]), alpha]
}

pub(crate) fn kernel(s: &Settings, src: &Image, out: Rect, ctx: &Ctx) -> Vec<f32> {
    let n = src.ch;
    let (ow, oh) = (out.width() as usize, out.height() as usize);
    let mut data = super::copy_out(src, out);
    if n == 0 || data.len() < ow * oh * n {
        return data;
    }
    let g = s.guide.0.as_deref();
    let (step, ws) = match g {
        Some(g) => (g.step, s.weights(g.step, g.w, g.h)),
        None => (1.0, vec![1.0]),
    };
    let w_fine = ws.first().copied().unwrap_or(1.0);
    // The finest level: the light blurred over the tile and its halo, from the real pixels.
    let (sw, sh) = (src.rect.width().max(0) as usize, src.rect.height().max(0) as usize);
    let mut fine = Vec::with_capacity(sw * sh * 3);
    for y in src.rect.y0..src.rect.y1 {
        for x in src.rect.x0..src.rect.x1 {
            let mut c = rgba(ctx, src.px(x, y));
            if !ctx.alpha {
                c[3] = 1.0;
            }
            fine.extend_from_slice(&emission(s, c));
        }
    }
    crate::fxutil::gauss_blur_n(&mut fine, sw, sh, 3, Settings::fine_sigma(step));
    let gain = clampf(s.strength, 0.0, 2000.0, 600.0) / 100.0;
    for y in out.y0..out.y1 {
        for x in out.x0..out.x1 {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let ci = ((y - src.rect.y0) as usize * sw + (x - src.rect.x0) as usize) * 3;
            let light: [f32; 3] = std::array::from_fn(|k| {
                let wide = g.map_or(0.0, |g| g.sample(k, fx, fy));
                gain * (w_fine * fine.get(ci + k).copied().unwrap_or(0.0) + wide)
            });
            if maxc(light) < 1e-5 {
                continue;
            }
            let i = ((y - out.y0) as usize * ow + (x - out.x0) as usize) * n;
            if let Some(px) = data.get_mut(i..i + n) {
                let mut c = rgba(ctx, px);
                if !ctx.alpha {
                    c[3] = 1.0;
                }
                set_rgba(ctx, px, light_up(c, light, s.over_shape));
            }
        }
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_color::{ColorMode, PixelFormat, SampleType};

    /// A thin red bar across a transparent 128 × 96 layer, glowed.
    fn glow(s: Settings) -> Vec<f32> {
        let b = Rect::new(0, 0, 128, 96);
        let fmt = PixelFormat::new(ColorMode::Rgb, SampleType::F32, true);
        let mut surf = Surface::new(fmt);
        let mut px = vec![0.0f32; 128 * 96 * 4];
        for y in 46..50 {
            for x in 16..112 {
                let i = (y * 128 + x) * 4;
                px[i..i + 4].copy_from_slice(&[1.0, 0.1, 0.05, 1.0]);
            }
        }
        surf.write_region(b, &px);
        let s = Settings { guide: prepare(&s, &surf, b, &Interrupt::NONE), ..s };
        let halo = s.reach().ceil() as i32 + 2;
        let src = Image::read(&surf, b.inflate(halo));
        kernel(&s, &src, b, &Ctx { bounds: b, mode: ColorMode::Rgb, alpha: true })
    }

    const MID: usize = 64;
    fn px(o: &[f32], y: usize) -> [f32; 4] {
        let i = (y * 128 + MID) * 4;
        [o[i], o[i + 1], o[i + 2], o[i + 3]]
    }

    #[test]
    fn light_fades_with_distance_keeps_its_hue_and_runs_white_in_the_core() {
        let o = glow(Settings { size: 30.0, ..Settings::default() });
        assert!(px(&o, 52)[3] > px(&o, 62)[3] && px(&o, 62)[3] > 0.0, "glow past the bar fades outward");
        let halo = px(&o, 58);
        assert!(halo[0] > halo[1] * 2.0, "the halo keeps the bar's red");
        // Strong light runs to white in the bar itself; weak light doesn't.
        let hot = px(&o, 48)[1];
        let weak = glow(Settings { size: 30.0, strength: 20.0, ..Settings::default() });
        assert!(hot > px(&weak, 48)[1] + 0.2);
    }

    #[test]
    fn fog_glow_reaches_further_than_bloom() {
        let bloom = glow(Settings { size: 30.0, ..Settings::default() });
        let fog = glow(Settings { size: 30.0, style: Style::FogGlow, ..Settings::default() });
        assert!(px(&fog, 85)[3] > px(&bloom, 85)[3]);
    }

    #[test]
    fn behind_the_shape_keeps_its_own_colour() {
        let o = glow(Settings { size: 30.0, over_shape: false, ..Settings::default() });
        let c = px(&o, 48);
        assert!((c[0] - 1.0).abs() < 1e-3 && (c[1] - 0.1).abs() < 1e-3 && (c[3] - 1.0).abs() < 1e-3);
        assert!(px(&o, 56)[3] > 0.0, "still glows round it");
    }

    #[test]
    fn dark_pixels_under_the_threshold_give_no_light() {
        let s = Settings { source: Source::Bright, threshold: 80.0, softness: 0.0, ..Settings::default() };
        assert_eq!(emission(&s, [0.5, 0.5, 0.5, 1.0]), [0.0; 3]);
        assert!(maxc(emission(&s, [1.0, 1.0, 1.0, 1.0])) > 0.0);
    }
}
