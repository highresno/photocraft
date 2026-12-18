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

/// fork(pixel-effects): what the subject and depth answers are kept under: the guide's size and a
/// 32 × 32 thumbnail. A brush dab or a small edit below the effect barely changes the thumbnail,
/// so the answer is reused instead of running the model again (seconds); a real change of the
/// picture doesn't match (UPSTREAM.md › Effect fixes from the 2026-12-15 rating).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Thumb {
    w: usize,
    h: usize,
    cells: Vec<[f32; 3]>,
}

const CELLS: usize = 32;

pub(crate) fn thumb(w: usize, h: usize, px: &[[f32; 3]]) -> Thumb {
    let mut cells = Vec::with_capacity(CELLS * CELLS);
    if w > 0 && h > 0 {
        for j in 0..CELLS {
            for i in 0..CELLS {
                let (x0, x1) = (i * w / CELLS, ((i + 1) * w / CELLS).max(i * w / CELLS + 1).min(w));
                let (y0, y1) = (j * h / CELLS, ((j + 1) * h / CELLS).max(j * h / CELLS + 1).min(h));
                let mut acc = [0.0f32; 3];
                let mut n = 0.0f32;
                for y in y0..y1 {
                    for x in x0..x1 {
                        if let Some(p) = px.get(y * w + x) {
                            for c in 0..3 {
                                acc[c] += p[c];
                            }
                            n += 1.0;
                        }
                    }
                }
                cells.push(acc.map(|v| v / n.max(1.0)));
            }
        }
    }
    Thumb { w, h, cells }
}

impl Thumb {
    /// Close enough that the model would answer the same: on average within 1 %, and no cell
    /// more than a fifth of the range away. fork(pixel-effects): the same picture at another size
    /// (a rough preview while dragging reads a reduced copy) matches too when its shape is the
    /// same; [`Answers::get`] then stretches the answer to the size asked for.
    fn matches(&self, o: &Thumb) -> bool {
        if self.cells.len() != o.cells.len() || self.cells.is_empty() || self.w == 0 || self.h == 0 || o.w == 0 || o.h == 0 {
            return false;
        }
        let (a, b) = (self.w as f32 / self.h as f32, o.w as f32 / o.h as f32);
        if (a / b - 1.0).abs() > 0.02 {
            return false;
        }
        let mut sum = 0.0f32;
        for (a, b) in self.cells.iter().zip(&o.cells) {
            for c in 0..3 {
                let d = (a[c] - b[c]).abs();
                if d > 0.2 {
                    return false;
                }
                sum += d;
            }
        }
        sum / (self.cells.len() * 3) as f32 <= 0.01
    }
}

/// Answers kept, newest last.
const KEEP: usize = 8;

/// A small most-recently-used store of model answers.
pub(crate) struct Answers(Mutex<Vec<(Thumb, Arc<Vec<f32>>)>>);

impl Answers {
    pub(crate) const fn new() -> Self {
        Answers(Mutex::new(Vec::new()))
    }

    /// The kept answer for `key`'s picture, at `key`'s size.
    pub(crate) fn get(&self, key: &Thumb) -> Option<Arc<Vec<f32>>> {
        let mut v = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let i = v.iter().rposition(|(k, _)| k.matches(key))?;
        let e = v.remove(i);
        let (from, m) = (e.0.clone(), e.1.clone());
        v.push(e);
        drop(v);
        if (from.w, from.h) == (key.w, key.h) {
            return Some(m);
        }
        let n = key.w.checked_mul(key.h)?;
        let (sx, sy) = (from.w as f32 / key.w as f32, from.h as f32 / key.h as f32);
        let out = (0..n).map(|i| sample_plane(&m, from.w, from.h, ((i % key.w) as f32 + 0.5) * sx - 0.5, ((i / key.w) as f32 + 0.5) * sy - 0.5)).collect();
        Some(Arc::new(out))
    }

    pub(crate) fn put(&self, key: Thumb, m: Arc<Vec<f32>>) {
        let mut v = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if v.len() >= KEEP {
            v.remove(0);
        }
        v.push((key, m));
    }
}

static SUBJECT: Answers = Answers::new();

thread_local! {
    /// fork(pixel-effects): false while a rough preview renders on the app's own thread: the AI models
    /// are not run there (seconds), only their kept answers are used.
    static MODELS: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

/// Runs `f` with the AI models switched off on this thread: the looks use the answers kept from
/// earlier runs, else their guess without a model (UPSTREAM.md › Light and retro effects).
pub fn without_models<R>(f: impl FnOnce() -> R) -> R {
    let before = MODELS.with(|m| m.replace(false));
    let r = f();
    MODELS.with(|m| m.set(before));
    r
}

/// Whether the AI models may run on this thread now ([`without_models`]).
pub(crate) fn models_allowed() -> bool {
    MODELS.with(std::cell::Cell::get)
}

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
    let key = thumb(w, h, &rgb);
    if let Some(m) = SUBJECT.get(&key) {
        return Some(m);
    }
    if !models_allowed() {
        return None;
    }
    let mask = photocraft_ml::subject(photocraft_ml::Image { w, h, px: &rgb }).ok()?;
    let mut v = Vec::with_capacity(n);
    for y in 0..h {
        for x in 0..w {
            v.push(mask.sample((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32).clamp(0.0, 1.0));
        }
    }
    let m = Arc::new(v);
    SUBJECT.put(key, m.clone());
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

#[cfg(test)]
mod hr_key_tests {
    use super::*;

    #[test]
    fn a_small_edit_matches_and_a_new_picture_does_not() {
        let (w, h) = (256, 192);
        let base: Vec<[f32; 3]> = (0..w * h).map(|i| [(i % w) as f32 / w as f32, (i / w) as f32 / h as f32, 0.3]).collect();
        let mut dab = base.clone();
        for y in 50..53 {
            for x in 60..63 {
                dab[y * w + x] = [1.0, 0.0, 0.0];
            }
        }
        let other: Vec<[f32; 3]> = base.iter().map(|p| [p[1], p[0], 0.8]).collect();
        assert!(thumb(w, h, &base).matches(&thumb(w, h, &dab)));
        // The same picture at half size (a rough preview) finds the answer, stretched to its size.
        let small: Vec<[f32; 3]> = (0..w / 2 * (h / 2)).map(|i| base[(i / (w / 2)) * 2 * w + (i % (w / 2)) * 2]).collect();
        let kept = Answers::new();
        kept.put(thumb(w, h, &base), Arc::new(vec![0.5; w * h]));
        assert_eq!(kept.get(&thumb(w / 2, h / 2, &small)).map(|v| v.len()), Some(w / 2 * (h / 2)));
        assert!(kept.get(&thumb(w, h, &other)).is_none());
        assert!(!thumb(w, h, &base).matches(&thumb(w, h, &other)));
    }
}
