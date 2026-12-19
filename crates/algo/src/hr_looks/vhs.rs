//! fork(pixel-effects): VHS: the picture as an old video tape plays it (UPSTREAM.md › Camera and retro
//! effects › VHS). Learned from how tape actually fails (and how the VHS tools in video apps
//! model it), worked one picture row at a time like the tape's scan lines:
//!
//! - Signal: brightness smeared sideways with the tape's over-sharpened halo at edges; colour
//!   kept at far lower resolution, lagging to the right (Color Delay) and drifting per line
//!   (Color Noise); faded, lifted blacks.
//! - Tape: snow as short white streaks with a tail, dropouts (longer white lines where the tape
//!   lost its coating), rows wavering, the whole frame hopping (Jitter), interlaced fields.
//! - Tracking: up to five bands of torn rows and snow, each in its own place (Seed places them,
//!   the first one goes where its handle is); the picture bends sideways into each band.
//!   Animated they roll through the frame, flicker, come and go.
//! - Head switching: the bottom rows skewed sideways in a ragged, noisy strip, as on every tape.
//! - Mode: Pause gives the shaking noise bars of a paused tape, Fast Forward many thin rolling
//!   bands. Tape Quality (SP, LP, EP) makes everything softer and noisier.
//! - On-screen text (`vhs_osd`): the player's status, counter, clock and date.

use photocraft_geom::Rect;
use serde::{Deserialize, Serialize};

use super::clampf;
use super::kit::{at, seed_at};
use super::vhs_osd::{Lines, Osd};
use crate::Ctx;
use crate::fxutil::set_rgba;
use crate::image::Image;
use crate::noise::hash01;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    #[default]
    Play,
    Pause,
    FastForward,
}

/// The tape speed it was recorded at: slower speeds keep less picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Quality {
    #[default]
    Sp,
    Lp,
    Ep,
}

impl Quality {
    fn wear(self) -> f32 {
        match self {
            Quality::Sp => 1.0,
            Quality::Lp => 1.5,
            Quality::Ep => 2.1,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Quality::Sp => "SP",
            Quality::Lp => "LP",
            Quality::Ep => "EP",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub mode: Mode,
    pub quality: Quality,
    /// Signal, each 0–100.
    pub bleed: f32,
    pub color_delay: f32,
    pub softness: f32,
    pub sharpen: f32,
    pub color_noise: f32,
    pub fade: f32,
    /// Tape, each 0–100.
    pub noise: f32,
    pub dropouts: f32,
    pub wobble: f32,
    pub jitter: f32,
    pub interlace: bool,
    /// Tracking: strength 0–100, 0–5 bands, their height 0–100, the first band's place (0–1 of
    /// the height).
    pub tracking: f32,
    pub bands: f32,
    pub band_height: f32,
    pub band_position: f32,
    /// Head switching strength and height, 0–100.
    pub head_switching: f32,
    pub switch_height: f32,
    /// On-screen text.
    pub on_screen_text: bool,
    pub show_counter: bool,
    pub show_date: bool,
    pub date: String,
    pub clock: String,
    pub text_size: f32,
    pub seed: f32,
    pub time: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            mode: Mode::Play,
            quality: Quality::Sp,
            bleed: 40.0,
            color_delay: 30.0,
            softness: 40.0,
            sharpen: 40.0,
            color_noise: 20.0,
            fade: 30.0,
            noise: 25.0,
            dropouts: 15.0,
            wobble: 20.0,
            jitter: 10.0,
            interlace: false,
            tracking: 40.0,
            bands: 1.0,
            band_height: 30.0,
            band_position: 0.8,
            head_switching: 50.0,
            switch_height: 30.0,
            on_screen_text: false,
            show_counter: true,
            show_date: true,
            date: String::new(),
            clock: String::new(),
            text_size: 40.0,
            seed: 1.0,
            time: 0.0,
        }
    }
}

/// The camcorder date and clock shown when their fields are empty.
pub const DEFAULT_DATE: &str = "JAN. 01 1996";
pub const DEFAULT_CLOCK: &str = "AM 12:00";

/// Settings turned into pixels and strengths.
struct P {
    bleed_r: i32,
    delay: i32,
    soft_r: i32,
    ring: i32,
    sharpen: f32,
    color_noise: f32,
    fade: f32,
    noise: f32,
    dropouts: f32,
    wobble: f32,
    jitter: f32,
    tracking: f32,
    bands: usize,
    band_h: f32,
    head: f32,
    switch_h: f32,
}

/// The most a band tears a row sideways, in pixels at full tracking.
const TEAR: f32 = 70.0;
/// The most head switching pushes the bottom row sideways.
const SKEW: f32 = 36.0;

impl Settings {
    fn p(&self) -> P {
        let pct = |v: f32, d: f32| clampf(v, 0.0, 100.0, d) / 100.0;
        let q = self.quality.wear();
        let soft_r = (pct(self.softness, 0.4) * 3.0 * q).round() as i32;
        P {
            bleed_r: (pct(self.bleed, 0.4) * 16.0 * q).round() as i32,
            delay: (pct(self.color_delay, 0.3) * 8.0 * q).round() as i32,
            soft_r,
            ring: soft_r + 2,
            sharpen: pct(self.sharpen, 0.4) * 1.5,
            color_noise: pct(self.color_noise, 0.2) * q.sqrt(),
            fade: pct(self.fade, 0.3),
            noise: (pct(self.noise, 0.25) * (1.0 + (q - 1.0) * 0.8)).min(1.5),
            dropouts: pct(self.dropouts, 0.15) * q,
            wobble: pct(self.wobble, 0.2) * 4.0 * q,
            jitter: pct(self.jitter, 0.1),
            tracking: pct(self.tracking, 0.4),
            bands: clampf(self.bands, 0.0, 5.0, 1.0).round() as usize,
            band_h: 0.012 + pct(self.band_height, 0.3) * 0.09,
            head: pct(self.head_switching, 0.5),
            switch_h: 0.01 + pct(self.switch_height, 0.3) * 0.06,
        }
    }

    pub(crate) fn reach(&self) -> f32 {
        let p = self.p();
        let modes = if self.mode == Mode::Play { 0.0 } else { TEAR };
        (p.bleed_r + p.delay + p.soft_r + p.ring) as f32 + p.wobble + 4.0 + TEAR * p.tracking + SKEW * p.head * 1.3 + p.jitter * 12.0 + modes + 8.0
    }

    fn osd(&self, b: Rect, time: f32) -> Option<Osd> {
        if !self.on_screen_text {
            return None;
        }
        let pick = |v: &str, d: &str| if v.trim().is_empty() { d.to_string() } else { v.to_string() };
        let secs = (time / 30.0).max(0.0) as u32;
        let lines = Lines {
            status: Some(
                match self.mode {
                    Mode::Play => "PLAY >",
                    Mode::Pause => "PAUSE |",
                    Mode::FastForward => "FF >>",
                }
                .into(),
            ),
            speed: Some(self.quality.label().into()),
            counter: self.show_counter.then(|| format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)),
            clock: self.show_date.then(|| pick(&self.clock, DEFAULT_CLOCK)),
            date: self.show_date.then(|| pick(&self.date, DEFAULT_DATE)),
        };
        let o = Osd::new(b, clampf(self.text_size, 1.0, 100.0, 40.0), lines);
        (!o.is_empty()).then_some(o)
    }
}

/// One tracking band (or a paused tape's noise bar): its middle row, half its height, strength
/// and how much snow it carries.
#[derive(Clone, Copy)]
struct Band {
    y: f32,
    half: f32,
    strength: f32,
    snow: f32,
}

/// Smooth noise along x on row `y`: `scale` pixels between random values.
fn wave(x: f32, y: i32, c: u32, seed: u32) -> f32 {
    let (i, f) = (x.floor(), x - x.floor());
    let i = i.clamp(-1e8, 1e8) as i32;
    let f = f * f * (3.0 - 2.0 * f);
    hash01(i, y, c, seed) * (1.0 - f) + hash01(i.saturating_add(1), y, c, seed) * f
}

/// The bands of this frame, placed over `b`.
fn bands(s: &Settings, p: &P, b: Rect, t: f32) -> Vec<Band> {
    let h = b.height().max(1) as f32;
    let base = clampf(s.seed, 0.0, 1e6, 1.0) as u32;
    let moving = t > 0.0;
    let mut out = Vec::new();
    let wrap = |v: f32| b.y0 as f32 + v.rem_euclid(1.0) * h;
    if p.tracking > 0.0 {
        let count = if s.mode == Mode::FastForward { p.bands.max(1) + 7 } else { p.bands };
        for k in 0..count {
            let kk = k as i32;
            let fast = s.mode == Mode::FastForward;
            // The first band stays where its handle put it; the others are the seed's.
            let start = if k == 0 { clampf(s.band_position, 0.0, 1.0, 0.8) } else { hash01(kk, 0, 60, base) };
            let roll = (0.004 + hash01(kk, 1, 61, base) * 0.008) * if fast { 6.0 } else { 1.0 };
            let y = wrap(start - t * roll);
            let height = if fast { 0.4 + hash01(kk, 2, 62, base) * 0.5 } else { 0.6 + hash01(kk, 2, 62, base) * 0.8 } * if k == 0 { 1.0 } else { 0.8 };
            let mut strength = p.tracking * if k == 0 { 1.0 } else { 0.55 + hash01(kk, 3, 63, base) * 0.45 };
            if moving {
                // Flicker, and the extra bands come and go.
                strength *= 0.65 + 0.35 * hash01(kk, (t / 3.0).floor() as i32, 64, base);
                if k > 0 && !fast && hash01(kk, (t / 40.0).floor() as i32 + kk * 7, 65, base) < 0.35 {
                    continue;
                }
            }
            out.push(Band { y, half: (p.band_h * height * h * 0.5).max(1.5), strength, snow: strength });
        }
    }
    if s.mode == Mode::Pause {
        // Two thick bars of noise, shaking a little when it plays.
        for k in 0..2 {
            let shake = if moving { (hash01(k, t.floor() as i32, 66, base) - 0.5) * 0.01 } else { 0.0 };
            let y = b.y0 as f32 + (0.28 + 0.42 * k as f32 + (hash01(k, 0, 67, base) - 0.5) * 0.12 + shake) * h;
            out.push(Band { y, half: h * (0.025 + hash01(k, 1, 68, base) * 0.015), strength: 0.8, snow: 1.6 });
        }
    }
    out
}

/// What happens to one picture row: where it reads from, how far it is pushed sideways, and the
/// snow, band and head-switching strength on it.
struct Row {
    src_y: i32,
    dx: f32,
    band: f32,
    snow: f32,
    head: f32,
    dim: f32,
}

#[allow(clippy::too_many_arguments)]
fn row(s: &Settings, p: &P, b: Rect, bands: &[Band], y: i32, t: f32, seed: u32, frame_dy: i32) -> Row {
    let yf = y as f32;
    let mut dx = p.wobble * ((yf * 0.045 + t * 0.9).sin() * 0.6 + (yf * 0.31 + t * 2.3).sin() * 0.25 + (hash01(y, 1, 41, seed) - 0.5) * 0.3);
    dx += (hash01(y, 2, 46, seed) - 0.5) * p.jitter * 1.5;
    let (mut band, mut snow) = (0.0f32, 0.0f32);
    for (k, bd) in bands.iter().enumerate() {
        let d = (yf - bd.y) / bd.half;
        if d.abs() < 1.0 {
            let profile = 1.0 - d * d;
            // Rows tear in small groups, by different amounts.
            let group = y.div_euclid(2 + (hash01(y.div_euclid(3), k as i32, 47, seed) * 3.0) as i32);
            dx += (hash01(group, k as i32, 42, seed) - 0.3) * TEAR * profile * bd.strength;
            band = band.max(profile * bd.strength);
            snow = snow.max(profile * bd.snow);
        } else if d > -4.0 && d < -1.0 {
            // The picture bends sideways into the band.
            let r = (d + 4.0) / 3.0;
            dx += bd.strength * 14.0 * r * r;
        }
    }
    let h = b.height().max(1) as f32;
    let rows = (p.switch_h * h).max(2.0);
    let from = b.y1 as f32 - rows;
    let mut head = 0.0;
    if p.head > 0.0 && yf >= from {
        let f = ((yf - from) / rows).clamp(0.0, 1.0);
        head = p.head * (0.4 + 0.6 * f);
        dx += p.head * SKEW * f.powf(1.5) * (0.8 + 0.4 * hash01(y, 3, 48, seed));
    }
    let mut src_y = y + frame_dy;
    // A paused tape shows one field twice.
    if s.mode == Mode::Pause {
        src_y = src_y.div_euclid(2) * 2;
    }
    let mut dim = 1.0;
    if s.interlace && y.rem_euclid(2) == 1 {
        dx += 1.5 * s.quality.wear();
        dim = 0.94;
    }
    Row { src_y, dx, band, snow, head, dim }
}

/// YIQ from straight RGB, and back.
fn yiq(c: [f32; 4]) -> [f32; 3] {
    [0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2], 0.596 * c[0] - 0.274 * c[1] - 0.322 * c[2], 0.211 * c[0] - 0.523 * c[1] + 0.312 * c[2]]
}

fn rgb(q: [f32; 3]) -> [f32; 3] {
    [q[0] + 0.956 * q[1] + 0.621 * q[2], q[0] - 0.272 * q[1] - 0.647 * q[2], q[0] - 1.106 * q[1] + 1.703 * q[2]]
}

/// Running sums of `v`, for box averages of any width in constant time.
fn sums(v: &[f32]) -> Vec<f32> {
    let mut out = Vec::with_capacity(v.len() + 1);
    let mut acc = 0.0f32;
    out.push(0.0);
    for x in v {
        acc += x;
        out.push(acc);
    }
    out
}

/// The average of `v[c - r ..= c + r]`, clamped to the row, from its running sums.
fn boxed(sum: &[f32], c: i32, r: i32) -> f32 {
    let n = sum.len() as i32 - 1;
    if n <= 0 {
        return 0.0;
    }
    let lo = (c - r).clamp(0, n - 1);
    let hi = (c + r).clamp(0, n - 1);
    let (a, z) = (sum.get(lo as usize).copied().unwrap_or(0.0), sum.get(hi as usize + 1).copied().unwrap_or(0.0));
    (z - a) / (hi - lo + 1) as f32
}

/// A white (or, rarely, black) streak with a tail to the right, on row `y` at `x`: snow when
/// `len` is short, a dropout when long. `chance` is per `cell` pixels.
fn streak(x: i32, y: i32, cell: i32, chance: f32, len: f32, c: u32, seed: u32) -> f32 {
    let mut v = 0.0f32;
    // A streak can start in this cell or the one before.
    for k in [0, -1] {
        let cx = x.div_euclid(cell) + k;
        if hash01(cx, y, c, seed) >= chance {
            continue;
        }
        let start = cx * cell + (hash01(cx, y, c + 1, seed) * cell as f32) as i32;
        let l = (len * (0.3 + hash01(cx, y, c + 2, seed))).max(2.0);
        let pos = (x - start) as f32;
        if pos >= 0.0 && pos < l {
            let sign = if hash01(cx, y, c + 3, seed) < 0.15 { -1.0 } else { 1.0 };
            let val = (1.0 - pos / l).powf(0.7);
            if val > v.abs() {
                v = val * sign;
            }
        }
    }
    v
}

pub(crate) fn kernel(s: &Settings, src: &Image, out: Rect, ctx: &Ctx) -> Vec<f32> {
    let p = s.p();
    let seed = seed_at(s.seed, s.time);
    let t = clampf(s.time, 0.0, 1e7, 0.0);
    let b = ctx.bounds;
    let n = src.ch;
    let mut data = super::copy_out(src, out);
    let (ow, oh) = (out.width().max(0) as usize, out.height().max(0) as usize);
    if n == 0 || ow == 0 || data.len() < ow * oh * n {
        return data;
    }
    let bands = bands(s, &p, b, t);
    let osd = s.osd(b, t);
    // The whole frame hops when it plays (more when paused).
    let frame_dy = if t > 0.0 {
        let hop = p.jitter * 6.0 + if s.mode == Mode::Pause { 3.0 } else { 0.0 };
        ((hash01(t.floor() as i32, 0, 49, s.seed as u32) - 0.5) * 2.0 * hop).round() as i32
    } else {
        0
    };
    // The source with the on-screen text drawn in, as the tape recorded it.
    let px = |x: i32, y: i32| -> [f32; 4] {
        let c = at(src, ctx, x, y);
        let Some(o) = &osd else { return c };
        let sp = o.pixel();
        if o.ink(x, y) {
            [1.0, 1.0, 1.0, 1.0]
        } else if o.ink(x - sp, y - sp) {
            [c[0] * 0.2, c[1] * 0.2, c[2] * 0.2, c[3].max(0.8)]
        } else {
            c
        }
    };
    let m = p.bleed_r + p.delay + p.soft_r + p.ring + 2;
    let len = ow + 2 * m as usize;
    let (mut ys, mut is, mut qs) = (vec![0.0f32; len], vec![0.0f32; len], vec![0.0f32; len]);
    let fast = s.mode == Mode::FastForward;
    for y in out.y0..out.y1 {
        let r = row(s, &p, b, &bands, y, t, seed, frame_dy);
        let x_start = out.x0 - m;
        let fx = r.dx.floor();
        let frac = r.dx - fx;
        let shift = fx.clamp(-1e6, 1e6) as i32;
        for i in 0..len {
            let sx = x_start + i as i32 + shift;
            let (a, c) = (px(sx, r.src_y), px(sx + 1, r.src_y));
            let mix = |k: usize| a[k] * (1.0 - frac) + c[k] * frac;
            let v = yiq([mix(0), mix(1), mix(2), 1.0]);
            ys[i] = v[0];
            is[i] = v[1];
            qs[i] = v[2];
        }
        let (sy, si, sq) = (sums(&ys), sums(&is), sums(&qs));
        let oy = (y - out.y0) as usize;
        for x in out.x0..out.x1 {
            let ci = x - x_start;
            // Brightness: smeared, then the tape's over-sharpened halo.
            let mut luma = boxed(&sy, ci, p.soft_r);
            if p.sharpen > 0.0 {
                let around = 0.5 * (boxed(&sy, ci - p.ring, p.soft_r) + boxed(&sy, ci + p.ring, p.soft_r));
                luma += p.sharpen * (luma - around);
            }
            // Colour: blurred wide and lagging to the right.
            let cc = ci - p.delay;
            let (mut i, mut q) = (boxed(&si, cc, p.bleed_r), boxed(&sq, cc, p.bleed_r));
            if p.color_noise > 0.0 {
                let xf = x as f32 / 24.0;
                i += (wave(xf, y, 70, seed) - 0.5 + (hash01(y, 4, 71, seed) - 0.5) * 0.6) * p.color_noise * 0.16;
                q += (wave(xf, y, 72, seed) - 0.5 + (hash01(y, 5, 73, seed) - 0.5) * 0.6) * p.color_noise * 0.16;
            }
            // Fade: less colour, lifted blacks, a slight warm-magenta cast.
            luma = luma * (1.0 - p.fade * 0.18) + p.fade * 0.07;
            let keep = (1.0 - p.fade * 0.35) * if fast { 0.6 } else { 1.0 };
            i = i * keep + p.fade * 0.015;
            q = q * keep + p.fade * 0.01;
            // Head switching: colour loses its lock in the bottom strip.
            if r.head > 0.0 {
                let turn = r.head * 1.4 * (hash01(y, 6, 74, seed) - 0.5);
                let (sn, cs) = turn.sin_cos();
                (i, q) = ((i * cs - q * sn) * (1.0 - 0.5 * r.head), (i * sn + q * cs) * (1.0 - 0.5 * r.head));
                luma += (wave(x as f32 / 3.0, y, 75, seed) - 0.5) * r.head * 0.8;
            }
            // Tape noise: fine grain stretched along the line, and snow streaks.
            if p.noise > 0.0 {
                luma += (wave(x as f32 / 2.5, y, 43, seed) - 0.5) * p.noise * 0.2;
            }
            let snow_chance = p.noise * 0.012 + r.snow * 0.3;
            if snow_chance > 0.0 {
                let v = streak(x, y, 40, snow_chance, 12.0 + 30.0 * r.snow, 80, seed);
                luma += v * 0.75;
                if v > 0.0 {
                    (i, q) = (i * (1.0 - v), q * (1.0 - v));
                }
            }
            if p.dropouts > 0.0 {
                let v = streak(x, y, 160, p.dropouts * 0.012, 140.0, 90, seed).abs();
                luma = luma * (1.0 - v) + v * 0.95;
                (i, q) = (i * (1.0 - v), q * (1.0 - v));
            }
            // Inside a band: the picture breaks up into noise.
            if r.band > 0.0 {
                let grey = hash01(x.div_euclid(3), y, 45, seed);
                let w = (r.band * 0.7).min(0.85);
                luma = luma * (1.0 - w) + grey * w;
                (i, q) = (i * (1.0 - w), q * (1.0 - w));
            }
            luma *= r.dim;
            let o = rgb([luma, i, q]);
            let a = px(x, y)[3];
            let c = [o[0], o[1], o[2], a].map(|v| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 });
            let k = (oy * ow + (x - out.x0) as usize) * n;
            if let Some(dst) = data.get_mut(k..k + n) {
                set_rgba(ctx, dst, c);
            }
        }
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_color::ColorMode;

    fn flat(b: Rect, v: f32) -> Image {
        let mut src = Image::new(b, 3);
        src.data.iter_mut().for_each(|p| *p = v);
        src
    }

    fn calm() -> Settings {
        Settings { noise: 0.0, dropouts: 0.0, tracking: 0.0, wobble: 0.0, jitter: 0.0, fade: 0.0, head_switching: 0.0, color_noise: 0.0, ..Settings::default() }
    }

    /// How much row `y` of `o` differs from mid grey.
    fn rough(o: &[f32], w: usize, y: usize) -> f32 {
        (0..w).map(|x| (o.get((y * w + x) * 3).copied().unwrap_or(0.0) - 0.5).abs()).sum::<f32>() / w as f32
    }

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
        let o = kernel(&calm(), &src, b, &ctx);
        let red = |x: usize| o[(8 * 64 + x) * 3] - o[(8 * 64 + x) * 3 + 1];
        assert!(red(36) > 0.05, "colour reaches past the edge: {}", red(36));
    }

    #[test]
    fn the_first_band_sits_where_its_position_says() {
        let b = Rect::new(0, 0, 64, 200);
        let src = flat(b, 0.5);
        let ctx = Ctx { bounds: b, mode: ColorMode::Rgb, alpha: false };
        for pos in [0.2f32, 0.7] {
            let s = Settings { tracking: 100.0, band_position: pos, ..calm() };
            let o = kernel(&s, &src, b, &ctx);
            let at_band = rough(&o, 64, (pos * 200.0) as usize);
            let away = rough(&o, 64, ((pos + 0.3) % 1.0 * 200.0) as usize);
            assert!(at_band > away + 0.05, "band at {pos}: {at_band} vs {away}");
        }
    }

    #[test]
    fn head_switching_breaks_up_the_bottom_rows_only() {
        let b = Rect::new(0, 0, 64, 200);
        let mut src = flat(b, 0.5);
        // Vertical stripes, so a sideways push shows.
        for y in 0..200 {
            for x in (0..64).step_by(8) {
                src.data[(y * 64 + x) * 3] = 1.0;
            }
        }
        let ctx = Ctx { bounds: b, mode: ColorMode::Rgb, alpha: false };
        let on = kernel(&Settings { head_switching: 100.0, ..calm() }, &src, b, &ctx);
        let off = kernel(&calm(), &src, b, &ctx);
        let differs = |y: usize| (0..64).any(|x| (on[(y * 64 + x) * 3] - off[(y * 64 + x) * 3]).abs() > 0.05);
        assert!(differs(199), "bottom row changes");
        assert!(!differs(100), "middle stays");
    }

    #[test]
    fn moving_bands_roll_between_frames() {
        let b = Rect::new(0, 0, 32, 400);
        let s = Settings { tracking: 100.0, bands: 1.0, ..calm() };
        let p = s.p();
        let a = bands(&s, &p, b, 0.0);
        let c = bands(&s, &p, b, 30.0);
        assert!((a[0].y - c[0].y).abs() > 2.0, "{} vs {}", a[0].y, c[0].y);
    }
}

