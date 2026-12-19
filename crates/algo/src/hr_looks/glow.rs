//! fork(pixel-effects): Glow, shown as "Glow" (was Smart Glow; UPSTREAM.md › Smart Glow): a glow
//! that behaves like light from an emissive surface in a 3D renderer's compositor. Styles:
//!
//! - **Bloom**: a bright pass (threshold with a soft knee), then a blur pyramid: the light is
//!   halved in size level by level and added back up, each level as strong as the others, so the
//!   glow is hot and tight near the source and fades out wide and smooth.
//! - **Fog Glow**: the same pyramid with the wide levels weighted up, a wide, foggy haze with a
//!   soft falloff.
//! - **Streaks**: rays of light out of every bright point (2 rays = one anamorphic line, 4 = a
//!   cross, 6 or 8 = a star), turned by **Angle**. Each ray is a one-sided exponential streak
//!   built in a few doubling passes (shift by 1, 2, 4… guide pixels, weighted by the decay to that
//!   distance), so a long streak costs only log2(length) passes.
//! - **Diffusion**: a soft, dreamy mist (like a diffusion filter on a lens): the pyramid's light is
//!   screened over the picture instead of added, so it softens without burning to white.
//! - **Film Halo** (halation): light from the source's brightness, tinted the red-orange of film
//!   halation (Tint moves it toward Color), spread round bright edges.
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
    /// The whole layer: every covered pixel glows in its own colour (neon type, a lit shape).
    Shape,
    /// Only the parts brighter than the threshold (a photo's highlights). The default: on an
    /// ordinary photo a whole-layer glow washes everything to white.
    #[default]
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
    /// Rays out of every bright point.
    Streaks,
    /// A soft mist screened over the picture.
    Diffusion,
    /// Film halation: a red-orange halo round bright parts.
    Halo,
}

/// Film halation's own colour (the red layer of colour film), before Tint.
const HALO_RED: [f32; 3] = [1.0, 0.27, 0.08];
/// The streaks' tight core, as a share of the light (the rest goes into the rays).
const STREAK_CORE: f32 = 0.3;
/// Gains at Strength 100 % (see [`Settings::base_gain`]).
const GAIN_BRIGHT: f32 = 1.5;
const GAIN_LAYER: f32 = 6.0;
const GAIN_HALO: f32 = 3.0;
const DIFFUSE: f32 = 1.2;
/// Streaks are drawn on a larger guide than the soft styles, so the rays stay thin.
const STREAK_SIDE: usize = 1536;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub style: Style,
    pub source: Source,
    /// 0–100: how bright a pixel must be to glow (Glow From bright areas).
    pub threshold: f32,
    /// 0–100: the soft knee round the threshold.
    pub softness: f32,
    /// How far the light reaches, pixels (1–500).
    pub size: f32,
    /// 0–400 %: how strong the light is. 100 is a natural glow for the chosen Glow From; past
    /// that the light's core runs to white.
    pub strength: f32,
    pub color: [f32; 3],
    /// 0–100: the light's colour from the source's own (0) to `color` (100).
    pub tint: f32,
    /// The light lies over the shape too; off, it glows only round it, behind the shape.
    pub over_shape: bool,
    /// Streaks: how many rays (2–16).
    pub rays: f32,
    /// Streaks: the first ray's direction, degrees counter-clockwise from the right.
    pub angle: f32,
    #[serde(skip)]
    pub guide: Guide,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            style: Style::Bloom,
            source: Source::Bright,
            threshold: 85.0,
            softness: 50.0,
            size: 60.0,
            strength: 100.0,
            color: [1.0, 0.72, 0.45],
            tint: 0.0,
            over_shape: true,
            rays: 4.0,
            angle: 45.0,
            guide: Guide::default(),
        }
    }
}

impl Settings {
    fn size_px(&self) -> f32 {
        clampf(self.size, 1.0, 500.0, 60.0)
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

    /// The light's gain at Strength 100 %: tuned so 100 % is a natural glow on an ordinary photo
    /// (bright areas) and a hot, white-cored neon on a lit shape (whole layer). Diffusion's light is
    /// screened, not added, so it needs less.
    fn base_gain(&self) -> f32 {
        match (self.style, self.source) {
            (Style::Diffusion, _) => DIFFUSE,
            (Style::Halo, _) => GAIN_HALO,
            (_, Source::Bright) => GAIN_BRIGHT,
            (_, Source::Shape) => GAIN_LAYER,
        }
    }

    /// The finest level's share of the light on a `w × h` guide of `step`.
    fn fine_weight(&self, step: f32, w: usize, h: usize) -> f32 {
        if self.style == Style::Streaks { STREAK_CORE } else { self.weights(step, w, h).first().copied().unwrap_or(1.0) }
    }

    /// The rays' unit directions (y down).
    fn ray_dirs(&self) -> Vec<(f32, f32)> {
        let n = clampf(self.rays, 2.0, 16.0, 4.0).round() as usize;
        let a0 = clampf(self.angle, -360.0, 360.0, 45.0).to_radians();
        (0..n)
            .map(|i| {
                let a = a0 + std::f32::consts::TAU * i as f32 / n as f32;
                (a.cos(), -a.sin())
            })
            .collect()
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
    // Film Halo exposes the film's red layer from the light's brightness, whatever its hue: the
    // source's light is taken untinted here and recoloured below.
    let halo = s.style == Style::Halo;
    let t = if halo { 0.0 } else { tint };
    if s.style == Style::Diffusion {
        // A mist filter softens the whole picture, its brighter parts most: every pixel gives
        // light in proportion to its own brightness, tinted like the others.
        let lum = 0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2];
        return std::array::from_fn(|k| a * lum * (lin[k] * (1.0 - tint) + col[k] * tint));
    }
    // Halation comes from the highlights only, whatever Glow From says (a dark layer gives none).
    let source = if halo { Source::Bright } else { s.source };
    let e: [f32; 3] = match source {
        Source::Shape => std::array::from_fn(|k| a * (lin[k] * (1.0 - t) + col[k] * t)),
        Source::Bright => {
            // Bright pass with a soft knee: full above threshold + knee, a quadratic ramp in it.
            let th = to_lin(clampf(s.threshold, 0.0, 100.0, 80.0) / 100.0);
            let knee = (th * clampf(s.softness, 0.0, 100.0, 50.0) / 100.0).max(1e-4);
            let br = maxc(lin);
            let soft = (br - th + knee).clamp(0.0, 2.0 * knee);
            let soft = soft * soft / (4.0 * knee);
            let k = soft.max(br - th) / br.max(1e-4);
            let bp = lin.map(|v| v * k.max(0.0));
            let m = maxc(bp);
            std::array::from_fn(|i| a * (bp[i] * (1.0 - t) + m * col[i] * t))
        }
    };
    if !halo {
        return e;
    }
    let lum = 0.2126 * e[0] + 0.7152 * e[1] + 0.0722 * e[2];
    let red = HALO_RED.map(to_lin);
    std::array::from_fn(|k| lum * (red[k] * (1.0 - tint) + col[k] * tint))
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
    let side = if s.style == Style::Streaks { STREAK_SIDE } else { SIDE };
    let (px, w, h, step) = guide::read(surface, bounds, side);
    if ctl.cancelled() || w == 0 || h == 0 {
        return Guide::default();
    }
    let ws = s.weights(step as f32, w, h);
    let mut e = Vec::with_capacity(w * h * 3);
    for p in &px {
        e.extend_from_slice(&emission(s, *p));
    }
    if s.style == Style::Streaks {
        let Some(acc) = streaks(s, &e, w, h, step as f32, ctl) else { return Guide::default() };
        let planes = (0..3).map(|k| acc.iter().skip(k).step_by(3).copied().collect()).collect();
        return Guide(super::arc(GuideData { rect: bounds, step: step as f32, w, h, planes, bytes: Vec::new() }));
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

/// Bilinear read of a `w × h` 3-channel plane at `(fx, fy)` (pixel centres on whole numbers).
fn bilinear(p: &[f32], w: usize, h: usize, fx: f32, fy: f32, k: usize) -> f32 {
    let (x0, y0) = (fx.floor(), fy.floor());
    let (tx, ty) = (fx - x0, fy - y0);
    let (x0, y0) = (x0 as isize, y0 as isize);
    let t = at(p, w, h, x0, y0, k) * (1.0 - tx) + at(p, w, h, x0 + 1, y0, k) * tx;
    let b = at(p, w, h, x0, y0 + 1, k) * (1.0 - tx) + at(p, w, h, x0 + 1, y0 + 1, k) * tx;
    t * (1.0 - ty) + b * ty
}

/// The rays (Streaks) out of the light `e` on a `w × h` guide of `step`, weighted to share
/// `1 - STREAK_CORE` of it: each ray is a one-sided streak fading to 2 % at Size, built by
/// doubling (pass j adds the streak so far shifted 2^j guide pixels, weighted by the decay over
/// that distance). `None` when cancelled.
fn streaks(s: &Settings, e: &[f32], w: usize, h: usize, step: f32, ctl: &Interrupt) -> Option<Vec<f32>> {
    let len = (s.size_px() / step.max(1.0)).clamp(1.0, 4096.0);
    let passes = (len + 1.0).log2().ceil().clamp(1.0, 12.0) as u32;
    let decay = 0.02f32.powf(1.0 / len);
    let taps = 1u32 << passes;
    // The ray's weight past its own pixel: sum of decay^k for k in 1..taps.
    let tail: f32 = (1..taps).map(|k| decay.powi(k as i32)).sum::<f32>().max(1e-6);
    let dirs = s.ray_dirs();
    let share = (1.0 - STREAK_CORE) / (dirs.len() as f32 * tail);
    let mut acc = vec![0.0f32; e.len()];
    for (dx, dy) in dirs {
        let mut o = e.to_vec();
        for j in 0..passes {
            if ctl.cancelled() {
                return None;
            }
            let d = (1u32 << j) as f32;
            let wgt = decay.powf(d);
            let mut next = o.clone();
            for y in 0..h {
                for x in 0..w {
                    let (fx, fy) = (x as f32 - dx * d, y as f32 - dy * d);
                    // Past the edge there is no light to streak in.
                    if fx < -0.5 || fy < -0.5 || fx > w as f32 - 0.5 || fy > h as f32 - 0.5 {
                        continue;
                    }
                    let i = (y * w + x) * 3;
                    for k in 0..3 {
                        if let Some(v) = next.get_mut(i + k) {
                            *v += wgt * bilinear(&o, w, h, fx, fy, k);
                        }
                    }
                }
            }
            o = next;
        }
        // The ray without the source pixel itself (the core carries that).
        acc.iter_mut().zip(o.iter().zip(e)).for_each(|(a, (v, src))| *a += (v - src) * share);
    }
    Some(acc)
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

/// Straight sRGB RGBA `c` with linear `light` screened over it (Diffusion): it brightens and
/// softens but never runs past white.
fn mist(c: [f32; 4], light: [f32; 3]) -> [f32; 4] {
    let a = c[3].clamp(0.0, 1.0);
    let base = [to_lin(c[0].clamp(0.0, 1.0)), to_lin(c[1].clamp(0.0, 1.0)), to_lin(c[2].clamp(0.0, 1.0))];
    let l = light.map(|v| v.clamp(0.0, 1.0));
    let la = maxc(l);
    let alpha = a + la * (1.0 - a);
    if alpha <= 1e-6 {
        return c;
    }
    // Premultiplied screen: the picture's own colour, lifted by the light.
    let rgb: [f32; 3] = std::array::from_fn(|k| {
        let p = base[k] * a;
        (p + l[k] - p * l[k]) / alpha
    });
    [to_srgb(rgb[0]), to_srgb(rgb[1]), to_srgb(rgb[2]), alpha]
}

/// fork(pixel-effects): Glow as the graphics card draws it (UPSTREAM.md › Light and retro effects ›
/// Light effects on the GPU): `s` is prepared (its guide built); `emission`, the finest blur,
/// `light_up` and `mist` are mirrored in `hr_light_fx.wgsl`.
pub(crate) fn gpu_job(s: &Settings, extent: Option<Rect>) -> super::gpu::GlowJob {
    let g = s.guide.0.clone();
    let (step, w_fine) = match g.as_deref() {
        Some(g) => (g.step, s.fine_weight(g.step, g.w, g.h)),
        None => (1.0, 1.0),
    };
    let tint = clampf(s.tint, 0.0, 100.0, 0.0) / 100.0;
    let halo_style = s.style == Style::Halo;
    let th = to_lin(clampf(s.threshold, 0.0, 100.0, 80.0) / 100.0);
    let source = match (s.style, if halo_style { Source::Bright } else { s.source }) {
        (Style::Diffusion, _) => 0,
        (_, Source::Shape) => 1,
        (_, Source::Bright) => 2,
    };
    super::gpu::GlowJob {
        guide: g,
        radii: crate::fxutil::gauss_box_radii(Settings::fine_sigma(step)).map(|r| r as u32),
        halo: s.reach().ceil() as i32 + 2,
        extent,
        w_fine,
        gain: clampf(s.strength, 0.0, 400.0, 100.0) / 100.0 * s.base_gain(),
        source,
        halo_style,
        diffuse: s.style == Style::Diffusion,
        over: s.over_shape,
        tint,
        t: if halo_style { 0.0 } else { tint },
        color: s.color.map(|v| to_lin(clampf(v, 0.0, 1.0, 1.0))),
        red: HALO_RED.map(to_lin),
        threshold: th,
        knee: (th * clampf(s.softness, 0.0, 100.0, 50.0) / 100.0).max(1e-4),
    }
}

pub(crate) fn kernel(s: &Settings, src: &Image, out: Rect, ctx: &Ctx) -> Vec<f32> {
    let n = src.ch;
    let (ow, oh) = (out.width() as usize, out.height() as usize);
    let mut data = super::copy_out(src, out);
    if n == 0 || data.len() < ow * oh * n {
        return data;
    }
    let g = s.guide.0.as_deref();
    let (step, w_fine) = match g {
        Some(g) => (g.step, s.fine_weight(g.step, g.w, g.h)),
        None => (1.0, 1.0),
    };
    // The finest level: the light blurred over the tile and its halo, from the real pixels.
    let (sw, sh) = (src.rect.width() as usize, src.rect.height() as usize);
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
    let diffuse = s.style == Style::Diffusion;
    let gain = clampf(s.strength, 0.0, 400.0, 100.0) / 100.0 * s.base_gain();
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
                let lit = if diffuse { mist(c, light) } else { light_up(c, light, s.over_shape) };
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

    /// A lit shape: the whole layer glows (the tests' bar is on a transparent layer).
    fn lit() -> Settings {
        Settings { source: Source::Shape, ..Settings::default() }
    }

    const MID: usize = 64;
    fn px(o: &[f32], y: usize) -> [f32; 4] {
        let i = (y * 128 + MID) * 4;
        [o[i], o[i + 1], o[i + 2], o[i + 3]]
    }

    #[test]
    fn light_fades_with_distance_keeps_its_hue_and_runs_white_in_the_core() {
        let o = glow(Settings { size: 30.0, ..lit() });
        assert!(px(&o, 52)[3] > px(&o, 62)[3] && px(&o, 62)[3] > 0.0, "glow past the bar fades outward");
        let halo = px(&o, 58);
        assert!(halo[0] > halo[1] * 2.0, "the halo keeps the bar's red");
        // Strong light runs to white in the bar itself; weak light doesn't.
        let hot = px(&o, 48)[1];
        let weak = glow(Settings { size: 30.0, strength: 20.0, ..lit() });
        assert!(hot > px(&weak, 48)[1] + 0.2);
    }

    #[test]
    fn fog_glow_reaches_further_than_bloom() {
        let bloom = glow(Settings { size: 30.0, ..lit() });
        let fog = glow(Settings { size: 30.0, style: Style::FogGlow, ..lit() });
        assert!(px(&fog, 85)[3] > px(&bloom, 85)[3]);
    }

    #[test]
    fn behind_the_shape_keeps_its_own_colour() {
        let o = glow(Settings { size: 30.0, over_shape: false, ..lit() });
        let c = px(&o, 48);
        assert!((c[0] - 1.0).abs() < 1e-3 && (c[1] - 0.1).abs() < 1e-3 && (c[3] - 1.0).abs() < 1e-3);
        assert!(px(&o, 56)[3] > 0.0, "still glows round it");
    }

    #[test]
    fn streaks_reach_along_their_rays_further_than_across() {
        // One horizontal line of rays (2 rays at 0°): light far along the bar's axis past its end
        // (x = 120), little straight above it.
        let o = glow(Settings { style: Style::Streaks, rays: 2.0, angle: 90.0, size: 40.0, ..lit() });
        let above = |y: usize| o[(y * 128 + MID) * 4 + 3];
        let side = glow(Settings { style: Style::Streaks, rays: 2.0, angle: 0.0, size: 40.0, ..lit() });
        let side_above = |y: usize| side[(y * 128 + MID) * 4 + 3];
        assert!(above(30) > side_above(30) + 0.01, "vertical rays reach above the bar");
    }

    #[test]
    fn diffusion_never_burns_past_the_light() {
        let o = glow(Settings { style: Style::Diffusion, strength: 400.0, size: 30.0, ..lit() });
        let c = px(&o, 48);
        assert!(c[1] < 0.9, "the red bar stays red, not white");
        assert!(px(&o, 56)[3] > 0.0, "a mist round it");
    }

    #[test]
    fn film_halo_is_red_whatever_the_source_colour() {
        let s = Settings { style: Style::Halo, ..Settings::default() };
        let e = emission(&s, [0.2, 0.4, 1.0, 1.0]);
        assert!(e[0] > e[2] * 3.0, "a blue light gives a red halo");
    }

    #[test]
    fn dark_pixels_under_the_threshold_give_no_light() {
        let s = Settings { source: Source::Bright, threshold: 80.0, softness: 0.0, ..Settings::default() };
        assert_eq!(emission(&s, [0.5, 0.5, 0.5, 1.0]), [0.0; 3]);
        assert!(maxc(emission(&s, [1.0, 1.0, 1.0, 1.0])) > 0.0);
    }
}
