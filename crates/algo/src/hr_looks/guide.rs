//! fork(pixel-effects): a small whole-picture analysis shared by every tile of one run (UPSTREAM.md › Light and
//! retro effects), and the subject finder Rim Light and Volumetric Light use.

use std::sync::{Arc, Mutex, PoisonError};

use photocraft_geom::Rect;
use photocraft_raster::Surface;

use crate::segment::{Sampler, SurfaceSampler};

/// Planes over `rect`, one value per `step × step` document pixels.
#[derive(Debug, Default)]
pub struct GuideData {
    pub rect: Rect,
    pub step: f32,
    pub w: usize,
    pub h: usize,
    pub planes: Vec<Vec<f32>>,
    /// Byte planes (Dither's result), interleaved, `w × h × channels`.
    pub bytes: Vec<u8>,
}

impl GuideData {
    /// Bilinear sample of `plane` at document position `(x, y)` (pixel centres at `.5`).
    pub fn sample(&self, plane: usize, x: f32, y: f32) -> f32 {
        let Some(p) = self.planes.get(plane) else { return 0.0 };
        sample_plane(p, self.w, self.h, (x - self.rect.x0 as f32) / self.step - 0.5, (y - self.rect.y0 as f32) / self.step - 0.5)
    }
}

/// Bilinear sample of a `w × h` plane at plane position `(fx, fy)`, edges clamped.
pub(crate) fn sample_plane(p: &[f32], w: usize, h: usize, fx: f32, fy: f32) -> f32 {
    if w == 0 || h == 0 || p.len() < w * h {
        return 0.0;
    }
    let fx = if fx.is_finite() { fx.clamp(0.0, (w - 1) as f32) } else { 0.0 };
    let fy = if fy.is_finite() { fy.clamp(0.0, (h - 1) as f32) } else { 0.0 };
    let (x0, y0) = (fx as usize, fy as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
    let at = |x: usize, y: usize| p.get(y * w + x).copied().unwrap_or(0.0);
    let top = at(x0, y0) * (1.0 - tx) + at(x1, y0) * tx;
    let bottom = at(x0, y1) * (1.0 - tx) + at(x1, y1) * tx;
    top * (1.0 - ty) + bottom * ty
}

/// The run's analysis, carried in the params (not saved, not compared).
#[derive(Clone, Default)]
pub struct Guide(pub Option<Arc<GuideData>>);

impl PartialEq for Guide {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for Guide {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_some() { "Guide(..)" } else { "Guide(None)" })
    }
}

/// Straight RGBA over `rect`, box-downsampled so the longer side is at most `max_side`:
/// `(pixels, w, h, step)`.
pub(crate) fn read(surface: &Surface, rect: Rect, max_side: usize) -> (Vec<[f32; 4]>, usize, usize, usize) {
    let long = rect.width().max(rect.height()) as usize;
    let step = long.div_ceil(max_side.max(1)).max(1);
    let px = SurfaceSampler(surface).rgba_scaled(rect, step);
    let (w, h) = ((rect.width() as usize).div_ceil(step), (rect.height() as usize).div_ceil(step));
    (px, w, h, step)
}

/// FNV-1a over size and 8-bit pixels: the subject cache's key.
fn hash(w: usize, h: usize, px: &[[f32; 3]]) -> u64 {
    let mut k: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |b: u8| {
        k ^= u64::from(b);
        k = k.wrapping_mul(0x0000_0100_0000_01b3);
    };
    for b in (w as u64).to_le_bytes().into_iter().chain((h as u64).to_le_bytes()) {
        eat(b);
    }
    for p in px {
        for c in p {
            eat((c.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
    }
    k
}

static SUBJECT: Mutex<Option<(u64, Arc<Vec<f32>>)>> = Mutex::new(None);

/// How much each guide pixel belongs to the main subject, `0..=1`: a cut-out layer's own alpha
/// when it has one (no AI needed), else the Select Subject model. `None` when neither is there.
pub(crate) fn subject(px: &[[f32; 4]], w: usize, h: usize) -> Option<Arc<Vec<f32>>> {
    let n = w.checked_mul(h)?;
    if n == 0 || px.len() < n {
        return None;
    }
    let clear = px.iter().filter(|p| p[3] < 0.05).count();
    let solid = px.iter().filter(|p| p[3] > 0.95).count();
    if clear * 50 > n && solid * 50 > n {
        return Some(Arc::new(px.iter().map(|p| p[3]).collect()));
    }
    let rgb: Vec<[f32; 3]> = px.iter().take(n).map(|p| [p[0] * p[3], p[1] * p[3], p[2] * p[3]]).collect();
    let key = hash(w, h, &rgb);
    if let Some((k, m)) = SUBJECT.lock().unwrap_or_else(PoisonError::into_inner).as_ref()
        && *k == key
    {
        return Some(m.clone());
    }
    let mask = photocraft_ml::subject(photocraft_ml::Image { w, h, px: &rgb }).ok()?;
    let mut v = Vec::with_capacity(n);
    for y in 0..h {
        for x in 0..w {
            v.push(mask.sample((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32).clamp(0.0, 1.0));
        }
    }
    let m = Arc::new(v);
    *SUBJECT.lock().unwrap_or_else(PoisonError::into_inner) = Some((key, m.clone()));
    Some(m)
}

/// Gaussian blur of a single plane (three box passes).
pub(crate) fn blur(p: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
    let mut v = p.to_vec();
    if v.len() >= w * h && sigma.is_finite() {
        crate::fxutil::gauss_blur_n(&mut v, w, h, 1, sigma.min(4096.0));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cut_out_alpha_is_the_subject_without_ai() {
        let (w, h) = (10, 10);
        let px: Vec<[f32; 4]> = (0..w * h).map(|i| if i % w < 5 { [1.0, 1.0, 1.0, 1.0] } else { [0.0; 4] }).collect();
        let s = subject(&px, w, h).expect("alpha subject");
        assert!(s[0] > 0.9 && s[9] < 0.1);
    }

    #[test]
    fn sample_stays_inside_the_plane() {
        let p = [0.0, 1.0, 0.0, 1.0];
        let v = sample_plane(&p, 2, 2, 0.5, f32::NAN);
        assert!((0.0..=1.0).contains(&v));
        assert_eq!(sample_plane(&p, 3, 3, 0.0, 0.0), 0.0);
    }
}
