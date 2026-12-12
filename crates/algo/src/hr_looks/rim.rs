//! fork(pixel-effects): Rim Light: up to three coloured lights behind the subject, lighting its edges on their
//! side, with a glow that wraps past the edge. The subject is a cut-out layer's own shape, else the
//! Select Subject model's answer; without either the pixels stay as they are.

use photocraft_geom::Rect;
use photocraft_raster::{Interrupt, Surface};
use serde::{Deserialize, Serialize};

use super::guide::{self, sample_plane};
use super::{Guide, GuideData, clampf};
use crate::Ctx;
use crate::fxutil::{rgba, set_rgba};
use crate::image::Image;

/// The guide's longer side (the subject model works at 1024).
const SIDE: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Lamp {
    /// Where the light comes from, degrees counter-clockwise from three o'clock.
    pub angle: f32,
    pub color: [f32; 3],
    /// 0–200 %; 0 is off.
    pub intensity: f32,
}

impl Default for Lamp {
    fn default() -> Self {
        Lamp { angle: 135.0, color: [1.0, 0.85, 0.6], intensity: 100.0 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub lamps: Vec<Lamp>,
    /// How far into the subject the rim reaches, pixels.
    pub width: f32,
    /// 0–100: light spilling past the edge.
    pub glow: f32,
    /// 0–100: how soft the rim's inner edge is.
    pub softness: f32,
    #[serde(skip)]
    pub guide: Guide,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { lamps: vec![Lamp::default()], width: 12.0, glow: 40.0, softness: 30.0, guide: Guide::default() }
    }
}

pub(crate) fn prepare(s: &Settings, surface: &Surface, bounds: Rect, ctl: &Interrupt) -> Guide {
    let (px, w, h, step) = guide::read(surface, bounds, SIDE);
    if ctl.cancelled() {
        return Guide::default();
    }
    let Some(m) = guide::subject(&px, w, h) else { return Guide::default() };
    let n = w * h;
    let wpx = (clampf(s.width, 1.0, 400.0, 12.0) / step as f32).max(0.75);
    let glow = clampf(s.glow, 0.0, 100.0, 40.0) / 100.0;
    let soft = clampf(s.softness, 0.0, 100.0, 30.0) / 100.0;
    let edge = guide::blur(&m, w, h, wpx * 0.35 + 0.5);
    let spill = guide::blur(&m, w, h, wpx * (1.0 + glow * 3.0));
    let mut planes = vec![vec![0.0f32; n]; 3];
    for lamp in s.lamps.iter().take(3) {
        let k = clampf(lamp.intensity, 0.0, 200.0, 100.0) / 100.0;
        if k <= 0.0 {
            continue;
        }
        let a = clampf(lamp.angle, -360.0, 360.0, 135.0).to_radians();
        let (dx, dy) = (a.cos() * wpx, -a.sin() * wpx);
        let mut rim = vec![0.0f32; n];
        let mut out_glow = vec![0.0f32; n];
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                let inside = m.get(i).copied().unwrap_or(0.0);
                let (fx, fy) = (x as f32, y as f32);
                if let Some(r) = rim.get_mut(i) {
                    *r = inside * (1.0 - sample_plane(&edge, w, h, fx + dx, fy + dy)).clamp(0.0, 1.0);
                }
                if let Some(g) = out_glow.get_mut(i) {
                    *g = (1.0 - inside) * sample_plane(&spill, w, h, fx - dx, fy - dy) * glow;
                }
            }
        }
        let rim = guide::blur(&rim, w, h, 0.5 + soft * wpx);
        let c = lamp.color.map(|v| clampf(v, 0.0, 1.0, 1.0));
        for (ch, plane) in planes.iter_mut().enumerate() {
            for (i, v) in plane.iter_mut().enumerate() {
                let l = rim.get(i).copied().unwrap_or(0.0) * 1.4 + out_glow.get(i).copied().unwrap_or(0.0) * 1.2;
                *v += c[ch] * k * l;
            }
        }
    }
    Guide(super::arc(GuideData { rect: bounds, step: step as f32, w, h, planes, bytes: Vec::new() }))
}

/// Light `l` screened onto straight RGBA `c`; on transparent pixels the light becomes coverage.
pub(crate) fn screen(c: [f32; 4], l: [f32; 3]) -> [f32; 4] {
    let a = c[3];
    let lmax = l.iter().copied().fold(0.0f32, f32::max).clamp(0.0, 1.0);
    let na = a + (1.0 - a) * lmax;
    if na <= 1e-6 {
        return c;
    }
    let mut o = [0.0f32; 4];
    for k in 0..3 {
        let lk = l[k].clamp(0.0, 1.0);
        let lit = 1.0 - (1.0 - c[k]) * (1.0 - lk);
        // Premultiplied: the old pixel lit, plus the light alone where it was transparent.
        let pm = lit * a + if lmax > 0.0 { lk / lmax } else { 0.0 } * (na - a);
        o[k] = (pm / na).clamp(0.0, 1.0);
    }
    o[3] = na;
    o
}

pub(crate) fn kernel(s: &Settings, src: &Image, out: Rect, ctx: &Ctx) -> Vec<f32> {
    let n = src.ch;
    let (ow, oh) = (out.width() as usize, out.height() as usize);
    let mut data = super::copy_out(src, out);
    let Some(g) = s.guide.0.as_deref() else { return data };
    if n == 0 || data.len() < ow * oh * n {
        return data;
    }
    for y in out.y0..out.y1 {
        for x in out.x0..out.x1 {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let l = [g.sample(0, fx, fy), g.sample(1, fx, fy), g.sample(2, fx, fy)];
            if l.iter().all(|v| *v < 1e-4) {
                continue;
            }
            let i = ((y - out.y0) as usize * ow + (x - out.x0) as usize) * n;
            if let Some(px) = data.get_mut(i..i + n) {
                let mut c = rgba(ctx, px);
                if !ctx.alpha {
                    c[3] = 1.0;
                }
                set_rgba(ctx, px, screen(c, l));
            }
        }
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_color::{ColorMode, PixelFormat, SampleType};

    #[test]
    fn lights_the_edge_facing_the_lamp() {
        // A grey square on a transparent layer, lit from the right.
        let b = Rect::new(0, 0, 64, 64);
        let fmt = PixelFormat::new(ColorMode::Rgb, SampleType::F32, true);
        let mut surf = Surface::new(fmt);
        let mut px = vec![0.0f32; 64 * 64 * 4];
        for y in 16..48 {
            for x in 16..48 {
                let i = (y * 64 + x) * 4;
                px[i..i + 4].copy_from_slice(&[0.3, 0.3, 0.3, 1.0]);
            }
        }
        surf.write_region(b, &px);
        let s = Settings { lamps: vec![Lamp { angle: 0.0, color: [1.0; 3], intensity: 100.0 }], width: 4.0, ..Settings::default() };
        let s = Settings { guide: prepare(&s, &surf, b, &Interrupt::NONE), ..s };
        let src = Image::read(&surf, b);
        let ctx = Ctx { bounds: b, mode: ColorMode::Rgb, alpha: true };
        let o = kernel(&s, &src, b, &ctx);
        let at = |x: usize, y: usize| o[(y * 64 + x) * 4];
        assert!(at(46, 32) > at(17, 32) + 0.1, "right edge lit more than the left");
        assert!(o[(32 * 64 + 50) * 4 + 3] > 0.0, "glow past the right edge");
    }
}
