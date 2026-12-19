//! fork(pixel-effects): light from the image (UPSTREAM.md › Lens Flare). With it on, the image's own highlights
//! flare too, as the screen-space technique John Chapman describes: the parts brighter than the
//! threshold are bloomed, mirrored through the optical centre as ghosts (each the lens's ghost
//! magnification, blurred by its size and tinted by its coating), and smeared sideways into a
//! streak. Worked out at a reduced size and cached, so every output tile reuses it.

use std::sync::{Arc, Mutex, PoisonError};

use photocraft_geom::Rect;
use serde::{Deserialize, Serialize};

use super::{HrCoating, HrFlareLens, lens};
use crate::Ctx;
use crate::fxutil::rgba;
use crate::image::Image;

/// The image-light settings (amounts 0–100).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HrImageLight {
    pub on: bool,
    /// How bright a pixel must be to flare.
    pub threshold: f32,
    pub amount: f32,
    pub bloom: f32,
    pub ghosts: f32,
    pub streak: f32,
    pub lens: HrFlareLens,
    pub coating: HrCoating,
    pub softness: f32,
}

impl Default for HrImageLight {
    fn default() -> Self {
        HrImageLight { on: false, threshold: 80.0, amount: 60.0, bloom: 50.0, ghosts: 50.0, streak: 20.0, lens: HrFlareLens::Zoom, coating: HrCoating::Multi, softness: 50.0 }
    }
}

impl HrImageLight {
    pub fn clean(&self) -> Self {
        let f = |v: f32, d: f32| if v.is_finite() { v.clamp(0.0, 100.0) } else { d };
        let d = HrImageLight::default();
        HrImageLight {
            on: self.on,
            threshold: f(self.threshold, d.threshold),
            amount: f(self.amount, d.amount),
            bloom: f(self.bloom, d.bloom),
            ghosts: f(self.ghosts, d.ghosts),
            streak: f(self.streak, d.streak),
            lens: self.lens,
            coating: self.coating,
            softness: f(self.softness, d.softness),
        }
    }
}

/// The light, at reduced size over the bounds.
pub(crate) struct Light {
    w: usize,
    h: usize,
    /// Document pixels per light pixel.
    k: f32,
    origin: (f32, f32),
    data: Vec<[f32; 3]>,
}

impl Light {
    /// fork(pixel-effects): size, document pixels per light pixel, origin and data, for the GPU job.
    pub(crate) fn parts(&self) -> (usize, usize, f32, (f32, f32), &[[f32; 3]]) {
        (self.w, self.h, self.k, self.origin, &self.data)
    }

    /// The light at document point (x, y), bilinear.
    pub fn at(&self, x: f32, y: f32) -> [f32; 3] {
        let fx = (x - self.origin.0) / self.k - 0.5;
        let fy = (y - self.origin.1) / self.k - 0.5;
        if !fx.is_finite() || !fy.is_finite() {
            return [0.0; 3];
        }
        let (x0, y0) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - x0, fy - y0);
        let get = |xi: f32, yi: f32| {
            let xi = (xi as isize).clamp(0, self.w as isize - 1) as usize;
            let yi = (yi as isize).clamp(0, self.h as isize - 1) as usize;
            self.data.get(yi * self.w + xi).copied().unwrap_or([0.0; 3])
        };
        let (a, b, c, d) = (get(x0, y0), get(x0 + 1.0, y0), get(x0, y0 + 1.0), get(x0 + 1.0, y0 + 1.0));
        [0, 1, 2].map(|i| (a[i] * (1.0 - tx) + b[i] * tx) * (1.0 - ty) + (c[i] * (1.0 - tx) + d[i] * tx) * ty)
    }
}

type Key = (Rect, Rect, u64, String);
type Cache = Mutex<Option<(Key, Arc<Light>)>>;

fn cache() -> &'static Cache {
    static C: std::sync::OnceLock<Cache> = std::sync::OnceLock::new();
    C.get_or_init(|| Mutex::new(None))
}

/// A cheap fingerprint of the source's pixels.
fn fingerprint(src: &Image) -> u64 {
    let n = src.data.len();
    let step = (n / 4096).max(1);
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for i in (0..n).step_by(step) {
        h ^= u64::from(src.data.get(i).copied().unwrap_or(0.0).to_bits());
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h ^ n as u64
}

pub(crate) fn light(src: &Image, ctx: &Ctx, p: &HrImageLight, optical: (f32, f32)) -> Arc<Light> {
    let key: Key = (src.rect, ctx.bounds, fingerprint(src), format!("{p:?}{optical:?}"));
    if let Some((k, l)) = cache().lock().unwrap_or_else(PoisonError::into_inner).as_ref()
        && *k == key
    {
        return l.clone();
    }
    let l = Arc::new(build(src, ctx, p, optical));
    *cache().lock().unwrap_or_else(PoisonError::into_inner) = Some((key, l.clone()));
    l
}

/// Three box blurs (close to a Gaussian) of radius `r` light pixels, in place.
fn blur(data: &mut [[f32; 3]], w: usize, h: usize, r: usize) {
    if r == 0 || w == 0 || h == 0 {
        return;
    }
    let mut tmp = vec![[0.0f32; 3]; w.max(h)];
    for _ in 0..3 {
        for y in 0..h {
            line(data, y * w, 1, w, r, &mut tmp);
        }
        for x in 0..w {
            line(data, x, w, h, r, &mut tmp);
        }
    }
}

/// A running box average of radius `r` along `n` samples starting at `start`, `stride` apart.
fn line(data: &mut [[f32; 3]], start: usize, stride: usize, n: usize, r: usize, tmp: &mut [[f32; 3]]) {
    let get = |data: &[[f32; 3]], i: isize| data.get(start + (i.clamp(0, n as isize - 1) as usize) * stride).copied().unwrap_or([0.0; 3]);
    let mut acc = [0.0f32; 3];
    let ri = r as isize;
    for i in -ri..=ri {
        let v = get(data, i);
        for k in 0..3 {
            acc[k] += v[k];
        }
    }
    let norm = 1.0 / (2 * r + 1) as f32;
    for i in 0..n as isize {
        if let Some(t) = tmp.get_mut(i as usize) {
            *t = acc.map(|a| a * norm);
        }
        let (add, sub) = (get(data, i + ri + 1), get(data, i - ri));
        for k in 0..3 {
            acc[k] += add[k] - sub[k];
        }
    }
    for i in 0..n {
        if let (Some(d), Some(t)) = (data.get_mut(start + i * stride), tmp.get(i)) {
            *d = *t;
        }
    }
}

/// The highlights above the threshold, downsampled by `k`: (pixels, width, height, k).
fn highlights(src: &Image, ctx: &Ctx, p: &HrImageLight) -> (Vec<[f32; 3]>, usize, usize, f32) {
    let b = ctx.bounds;
    let (bw, bh) = (b.width().max(1) as usize, b.height().max(1) as usize);
    let k = ((bw.max(bh) as f32) / 384.0).ceil().max(1.0);
    let ki = k as usize;
    let (w, h) = (bw.div_ceil(ki).max(1), bh.div_ceil(ki).max(1));
    let thr = (p.threshold / 100.0).clamp(0.0, 0.99);
    let n = src.ch;
    let mut hi = vec![[0.0f32; 3]; w * h];
    let mut px = vec![0.0f32; n];
    for ly in 0..h {
        for lx in 0..w {
            let mut acc = [0.0f32; 3];
            let mut cnt = 0.0f32;
            for sy in 0..ki {
                for sx in 0..ki {
                    let (x, y) = (b.x0 + (lx * ki + sx) as i32, b.y0 + (ly * ki + sy) as i32);
                    if !src.rect.contains(x, y) {
                        continue;
                    }
                    for (c, v) in px.iter_mut().enumerate() {
                        *v = src.get(x, y, c);
                    }
                    let c = rgba(ctx, &px);
                    let a = if ctx.alpha { c[3].clamp(0.0, 1.0) } else { 1.0 };
                    let luma = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
                    let over = ((luma - thr) / (1.0 - thr)).max(0.0) * a;
                    if over > 0.0 && luma.is_finite() {
                        let s = over / luma.max(1e-4);
                        for k in 0..3 {
                            acc[k] += c[k].max(0.0) * s;
                        }
                    }
                    cnt += 1.0;
                }
            }
            if let Some(o) = hi.get_mut(ly * w + lx) {
                *o = acc.map(|v| v / cnt.max(1.0));
            }
        }
    }
    (hi, w, h, k)
}

/// Ghosts: the highlights mirrored through the optical centre at each ghost's magnification.
#[allow(clippy::too_many_arguments)]
fn mirror_ghosts(out: &mut [[f32; 3]], hi: &[[f32; 3]], (w, h): (usize, usize), side: f32, soft: f32, p: &HrImageLight, optical: (f32, f32), (bw, bh): (usize, usize), k: f32) {
    let mut soft_hi = hi.to_vec();
    blur(&mut soft_hi, w, h, (side * (0.006 + 0.02 * soft)).round().max(1.0) as usize);
    let mut softer = soft_hi.clone();
    blur(&mut softer, w, h, (side * (0.03 + 0.05 * soft)).round().max(2.0) as usize);
    let o = ((optical.0 * bw as f32) / k, (optical.1 * bh as f32) / k);
    let a = p.ghosts / 100.0;
    for g in lens::ghosts(p.lens, p.coating, 0.0, 8) {
        // A highlight at q has its ghost at o + m (q − o), m = 1 − t.
        let m = 1.0 - g.t;
        if m.abs() < 0.05 {
            continue;
        }
        let pick = if g.r > 0.08 { &softer } else { &soft_hi };
        for ly in 0..h {
            for lx in 0..w {
                let qx = o.0 + (lx as f32 + 0.5 - o.0) / m - 0.5;
                let qy = o.1 + (ly as f32 + 0.5 - o.1) / m - 0.5;
                if qx < 0.0 || qy < 0.0 || qx >= (w - 1) as f32 || qy >= (h - 1) as f32 {
                    continue;
                }
                let (x0, y0) = (qx as usize, qy as usize);
                let (tx, ty) = (qx - x0 as f32, qy - y0 as f32);
                let at = |x: usize, y: usize| pick.get(y * w + x).copied().unwrap_or([0.0; 3]);
                let (c00, c10, c01, c11) = (at(x0, y0), at(x0 + 1, y0), at(x0, y0 + 1), at(x0 + 1, y0 + 1));
                if let Some(dst) = out.get_mut(ly * w + lx) {
                    for k in 0..3 {
                        let v = (c00[k] * (1.0 - tx) + c10[k] * tx) * (1.0 - ty) + (c01[k] * (1.0 - tx) + c11[k] * tx) * ty;
                        dst[k] += v * g.rgb[k] * g.strength * a * 0.6;
                    }
                }
            }
        }
    }
}

fn build(src: &Image, ctx: &Ctx, p: &HrImageLight, optical: (f32, f32)) -> Light {
    let b = ctx.bounds;
    let (bw, bh) = (b.width().max(1) as usize, b.height().max(1) as usize);
    let (hi, w, h, k) = highlights(src, ctx, p);
    let side = w.min(h) as f32;
    let soft = p.softness / 100.0;
    let mut out = vec![[0.0f32; 3]; w * h];
    // Bloom: a wide soft glow around the highlights.
    if p.bloom > 0.0 {
        let mut bl = hi.clone();
        blur(&mut bl, w, h, (side * (0.01 + 0.04 * soft)).round().max(1.0) as usize);
        let mut wide = bl.clone();
        blur(&mut wide, w, h, (side * (0.04 + 0.1 * soft)).round().max(2.0) as usize);
        let a = p.bloom / 100.0;
        for ((o, n), f) in out.iter_mut().zip(&bl).zip(&wide) {
            for k in 0..3 {
                o[k] += (n[k] * 1.2 + f[k] * 0.8) * a;
            }
        }
    }
    if p.ghosts > 0.0 {
        mirror_ghosts(&mut out, &hi, (w, h), side, soft, p, optical, (bw, bh), k);
    }
    // Streak: a horizontal smear (two-sided exponential), blue for an anamorphic lens.
    if p.streak > 0.0 {
        let len = (w as f32 * (0.02 + 0.3 * p.streak / 100.0)).max(1.0);
        let decay = (-1.0 / len).exp();
        let tint = if p.lens == HrFlareLens::Anamorphic { [0.4, 0.6, 1.0] } else { [1.0, 0.95, 0.9] };
        let a = p.streak / 100.0 * 0.5;
        for y in 0..h {
            let row = y * w;
            let mut fwd = [0.0f32; 3];
            let mut tmp = vec![[0.0f32; 3]; w];
            for x in 0..w {
                let v = hi.get(row + x).copied().unwrap_or([0.0; 3]);
                let l = (v[0] + v[1] + v[2]) / 3.0;
                for k in 0..3 {
                    fwd[k] = fwd[k] * decay + l * tint[k];
                }
                if let Some(t) = tmp.get_mut(x) {
                    *t = fwd;
                }
            }
            let mut back = [0.0f32; 3];
            for x in (0..w).rev() {
                let v = hi.get(row + x).copied().unwrap_or([0.0; 3]);
                let l = (v[0] + v[1] + v[2]) / 3.0;
                for k in 0..3 {
                    back[k] = back[k] * decay + l * tint[k];
                }
                if let (Some(d), Some(t)) = (out.get_mut(row + x), tmp.get(x)) {
                    for k in 0..3 {
                        d[k] += (t[k] + back[k]) * (1.0 - decay) * a * 3.0;
                    }
                }
            }
        }
    }
    let amount = p.amount / 100.0 * 1.5;
    for o in &mut out {
        *o = o.map(|v| if v.is_finite() { v * amount } else { 0.0 });
    }
    Light { w, h, k, origin: (b.x0 as f32, b.y0 as f32), data: out }
}
