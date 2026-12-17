//! fork(pixel-effects): Volumetric Light: a light placed in the picture, its beams through the air and the haze
//! it lights. The haze thickens with distance (Depth Anything when it is downloaded, else a guess
//! that the top of the picture is farther), and the subject can stay clear of it. Beams come from
//! the bright, open parts of the picture streaming away from the light.

use photocraft_geom::Rect;
use photocraft_raster::{Interrupt, Surface};
use serde::{Deserialize, Serialize};

use super::guide::{self, sample_plane};
use super::{Guide, GuideData, clampf};
use crate::Ctx;
use crate::fxutil::{rgba, set_rgba, smoothstep};
use crate::image::Image;
use crate::noise::hash01;

/// The guide's longer side.
const SIDE: usize = 768;
/// Samples per beam march.
const MARCH: usize = 40;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// The light, as fractions of the bounds.
    pub center_x: f32,
    pub center_y: f32,
    pub color: [f32; 3],
    /// 0–100 each.
    pub intensity: f32,
    pub length: f32,
    pub haze: f32,
    pub size: f32,
    pub shafts: f32,
    /// How far into the scene the haze begins.
    pub distance: f32,
    pub depth_contrast: f32,
    pub keep_subject_clear: bool,
    #[serde(skip)]
    pub guide: Guide,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            center_x: 0.5,
            center_y: 0.2,
            color: [1.0, 0.86, 0.68],
            intensity: 30.0,
            length: 40.0,
            haze: 60.0,
            size: 20.0,
            shafts: 0.0,
            distance: 30.0,
            depth_contrast: 0.0,
            keep_subject_clear: true,
            guide: Guide::default(),
        }
    }
}

/// Far-ness `0..=1` (1 = farthest) per guide pixel: the depth model, else a top-is-far guess.
fn farness(px: &[[f32; 4]], w: usize, h: usize) -> Vec<f32> {
    model_farness(px, w, h).unwrap_or_else(|| (0..w * h).map(|i| 1.0 - (i / w.max(1)) as f32 / h.max(1) as f32).collect())
}

/// fork(pixel-effects): far-ness from the depth model alone, `None` when it isn't downloaded or fails (Depth
/// Fog then uses its gradient).
pub(super) fn model_farness(px: &[[f32; 4]], w: usize, h: usize) -> Option<Vec<f32>> {
    let n = w * h;
    let rgb: Vec<[f32; 3]> = px.iter().take(n).map(|p| [p[0] * p[3], p[1] * p[3], p[2] * p[3]]).collect();
    // fork(pixel-effects): the depth model's answer is kept like the subject's (guide::thumb).
    static DEPTH: super::guide::Answers = super::guide::Answers::new();
    let key = super::guide::thumb(w, h, &rgb);
    if let Some(v) = DEPTH.get(&key).filter(|v| v.len() == n) {
        return Some(v.as_ref().clone());
    }
    let m = photocraft_ml::depth(photocraft_ml::Image { w, h, px: &rgb }).ok()?;
    let mut v = Vec::with_capacity(n);
    for y in 0..h {
        for x in 0..w {
            v.push(1.0 - m.sample((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32));
        }
    }
    DEPTH.put(key, std::sync::Arc::new(v.clone()));
    Some(v)
}

/// Each value replaced by its rank (`0..=1`) mixed in by `k`: depths bunched together spread out.
pub(super) fn equalize(v: &mut [f32], k: f32) {
    if k <= 0.0 || v.is_empty() {
        return;
    }
    let mut sorted: Vec<f32> = v.to_vec();
    sorted.sort_by(f32::total_cmp);
    let last = (sorted.len() - 1).max(1) as f32;
    for x in v.iter_mut() {
        let r = sorted.partition_point(|s| *s < *x) as f32 / last;
        *x += (r - *x) * k;
    }
}

pub(crate) fn prepare(s: &Settings, surface: &Surface, bounds: Rect, ctl: &Interrupt) -> Guide {
    let (px, w, h, step) = guide::read(surface, bounds, SIDE);
    let n = w * h;
    if n == 0 || px.len() < n || ctl.cancelled() {
        return Guide::default();
    }
    let pct = |v: f32, d: f32| clampf(v, 0.0, 100.0, d) / 100.0;
    let (intensity, length, haze, size, shafts) = (pct(s.intensity, 0.3), pct(s.length, 0.4), pct(s.haze, 0.6), pct(s.size, 0.2), pct(s.shafts, 0.0));
    let mut far = farness(&px, w, h);
    if ctl.cancelled() {
        return Guide::default();
    }
    equalize(&mut far, pct(s.depth_contrast, 0.0));
    let mut sorted = far.clone();
    sorted.sort_by(f32::total_cmp);
    let start = sorted.get(((sorted.len() - 1) as f32 * pct(s.distance, 0.3)) as usize).copied().unwrap_or(0.3);
    let subject = if s.keep_subject_clear { guide::subject(&px, w, h) } else { None };
    let luma: Vec<f32> = px.iter().map(|p| (0.299 * p[0] + 0.587 * p[1] + 0.114 * p[2]) * p[3]).collect();
    let open: Vec<f32> =
        luma.iter().enumerate().map(|(i, l)| smoothstep(0.35, 0.9, *l) * (1.0 - subject.as_ref().and_then(|m| m.get(i)).copied().unwrap_or(0.0))).collect();
    let (lx, ly) = (clampf(s.center_x, -4.0, 5.0, 0.5) * w as f32, clampf(s.center_y, -4.0, 5.0, 0.2) * h as f32);
    let diag = ((w * w + h * h) as f32).sqrt();
    let core_r = (size * 0.25 + 0.01) * diag;
    let scatter_r = core_r * (1.5 + length * 8.0);
    // The picture's own highlights, bloomed, glow into the haze.
    let bloom = guide::blur(&luma.iter().map(|l| ((l - 0.8) * 5.0).max(0.0)).collect::<Vec<_>>(), w, h, diag * 0.02);
    let col = s.color.map(|v| clampf(v, 0.0, 1.0, 1.0));
    let mut planes = vec![vec![0.0f32; n]; 7];
    for y in 0..h {
        if ctl.cancelled() {
            return Guide::default();
        }
        for x in 0..w {
            let i = y * w + x;
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let (ddx, ddy) = (fx - lx, fy - ly);
            let r = (ddx * ddx + ddy * ddy).sqrt();
            let core = (-(r / core_r).powi(2)).exp();
            let scatter = 1.0 / (1.0 + (r / scatter_r).powi(2));
            let mut fog = haze * smoothstep(start, start + 0.35 * (1.0 - start) + 0.05, far.get(i).copied().unwrap_or(0.0));
            if let Some(m) = &subject {
                fog *= 1.0 - m.get(i).copied().unwrap_or(0.0);
            }
            // Beams: open, bright parts between here and the light, marched toward it.
            let mut beam = 0.0f32;
            if length > 0.0 && intensity > 0.0 {
                let reach = length.min(1.0);
                let mut wsum = 0.0f32;
                for k in 0..MARCH {
                    let t = (k as f32 + 0.5) / MARCH as f32 * reach;
                    let decay = 1.0 - t * 0.6;
                    let (sx, sy) = (fx - ddx * t, fy - ddy * t);
                    beam += sample_plane(&open, w, h, sx - 0.5, sy - 0.5) * decay;
                    wsum += decay;
                }
                beam /= wsum.max(1e-3);
                if shafts > 0.0 {
                    let a = ddy.atan2(ddx) / std::f32::consts::TAU * 96.0;
                    let (a0, t) = (a.floor(), a.fract());
                    let nz = hash01(a0 as i32, 0, 7, 3) * (1.0 - t) + hash01(a0 as i32 + 1, 0, 7, 3) * t;
                    beam *= 1.0 - shafts + shafts * nz * nz * 2.0;
                }
                beam *= scatter.sqrt();
            }
            let wash = fog * 0.7;
            let fog_light = 0.25 + 0.75 * scatter * (intensity + 0.3);
            let light = intensity * 2.0 * (core * 0.9 + fog * scatter * 1.1 + beam * (0.4 + fog)) + bloom.get(i).copied().unwrap_or(0.0) * fog * 0.5;
            if let Some(p) = planes.get_mut(0).and_then(|p| p.get_mut(i)) {
                *p = wash;
            }
            for (c, k) in col.iter().enumerate() {
                if let Some(p) = planes.get_mut(1 + c).and_then(|p| p.get_mut(i)) {
                    *p = k * fog_light * wash;
                }
                if let Some(p) = planes.get_mut(4 + c).and_then(|p| p.get_mut(i)) {
                    *p = k * light;
                }
            }
        }
    }
    Guide(super::arc(GuideData { rect: bounds, step: step as f32, w, h, planes, bytes: Vec::new() }))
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
            let wash = g.sample(0, fx, fy).clamp(0.0, 1.0);
            let fog = [g.sample(1, fx, fy), g.sample(2, fx, fy), g.sample(3, fx, fy)];
            let light = [g.sample(4, fx, fy), g.sample(5, fx, fy), g.sample(6, fx, fy)];
            let i = ((y - out.y0) as usize * ow + (x - out.x0) as usize) * n;
            if let Some(px) = data.get_mut(i..i + n) {
                let mut c = rgba(ctx, px);
                if !ctx.alpha {
                    c[3] = 1.0;
                }
                for k in 0..3 {
                    c[k] = c[k] * (1.0 - wash) + fog[k];
                }
                set_rgba(ctx, px, super::rim::screen(c, light));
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
    fn brightest_near_the_light() {
        let b = Rect::new(0, 0, 80, 60);
        let fmt = PixelFormat::new(ColorMode::Rgb, SampleType::F32, false);
        let mut surf = Surface::new(fmt);
        surf.write_region(b, &vec![0.2f32; 80 * 60 * 3]);
        let s = Settings { center_x: 0.25, center_y: 0.25, ..Settings::default() };
        let s = Settings { guide: prepare(&s, &surf, b, &Interrupt::NONE), ..s };
        let src = Image::read(&surf, b);
        let ctx = Ctx { bounds: b, mode: ColorMode::Rgb, alpha: false };
        let o = kernel(&s, &src, b, &ctx);
        let at = |x: usize, y: usize| o[(y * 80 + x) * 3 + 1];
        assert!(at(20, 15) > at(75, 55) + 0.05);
        assert!(at(20, 15) > 0.25);
    }
}
