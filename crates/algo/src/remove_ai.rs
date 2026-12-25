//! fork(generative-fill): LaMa (a local AI inpainting model) in front of the Remove tool's classical fill.
//!
//! The classical fill ([`crate::remove::remove_with`]) copies patches from around the hole, so it
//! can't continue a structure that isn't repeated nearby (a fence line, a window frame, a horizon
//! behind a person). LaMa can. It works at 512 × 512, so:
//!
//! * a square crop around the hole (twice its size, at least 512 px where the window allows) is
//!   stretched to the model's input, and the result is stretched back;
//! * a small colour shift the model leaves is measured on a ring just outside the hole and taken
//!   out;
//! * when the crop is much larger than 512 px the stretched-back result is soft, so the classical
//!   fill's fine grain is added on top (the AI gives the structure, the patches the texture).
//!
//! [`ai_fill`] answers `None` whenever it can't help (models off or not downloaded, not RGB, a
//! layer with transparency around the hole, the model failing) and the caller runs the classical
//! fill as before.

use photocraft_ml as ml;
use photocraft_raster::{Cancelled, Interrupt};

/// LaMa's input side.
const SIDE: usize = 512;
/// Above this crop/input ratio the classical fill's grain is added to the soft AI result.
const DETAIL_RATIO: f32 = 1.5;
/// Width of the ring outside the hole where the colour shift is measured, in crop pixels.
const RING: usize = 4;

/// Whether [`ai_fill`] can run now (the model is on and downloaded).
pub fn ready() -> bool {
    ml::inpaint_ready()
}

/// Context the model wants around a hole, in pixels: callers widen their window to at least this.
pub const CONTEXT: i32 = 192;

/// The hole in `img` (interleaved `w × h × ch`, `0..=1`) filled by LaMa, the full buffer back
/// (unchanged outside the hole). Call it only on RGB pixels; a fourth channel is alpha.
/// `None` when the model can't be used here; `Err` only when cancelled.
pub fn ai_fill(w: usize, h: usize, ch: usize, img: &[f32], hole: &[bool], seed: u64, ctl: &Interrupt) -> Result<Option<Vec<f32>>, Cancelled> {
    Ok(fill_with((w, h, ch), img, hole, seed, ctl, Model::Local)?.ok())
}

/// fork(generative-fill): [`ai_fill`] with a cloud model (the Remove tool's Cloud AI; the user's own API key).
/// The inner error says why it can't run or what the model answered: the user picked the cloud, so
/// a quiet fall back to another fill would look like the cloud's result.
pub fn cloud_fill(w: usize, h: usize, ch: usize, img: &[f32], hole: &[bool], seed: u64, ctl: &Interrupt) -> Result<Result<Vec<f32>, String>, Cancelled> {
    fill_with((w, h, ch), img, hole, seed, ctl, Model::Cloud)
}

/// Whether the Remove tool's Cloud AI can run (AI on, a cloud model with a key).
pub fn cloud_ready() -> bool {
    ml::cloud_inpaint_ready()
}

#[derive(Clone, Copy, PartialEq)]
enum Model {
    Local,
    Cloud,
}

fn fill_with((w, h, ch): (usize, usize, usize), img: &[f32], hole: &[bool], seed: u64, ctl: &Interrupt, model: Model) -> Result<Result<Vec<f32>, String>, Cancelled> {
    let n = w.saturating_mul(h);
    if !ml::enabled() {
        return Ok(Err("AI models are off".into()));
    }
    if !(ch == 3 || ch == 4) || hole.len() != n || img.len() != n.saturating_mul(ch) || n == 0 {
        return Ok(Err("it works on RGB pixels only".into()));
    }
    // A layer that is transparent next to the hole: the model has no idea what alpha to make.
    if ch == 4 && img.chunks_exact(4).zip(hole).any(|(p, m)| !*m && p.get(3).is_some_and(|a| *a < 0.999)) {
        return Ok(Err("the layer is transparent next to the stroke".into()));
    }
    let Some((bx0, by0, bx1, by1)) = bbox(w, h, hole) else { return Ok(Err("the stroke covers nothing".into())) };
    let (cx0, cy0, cw, chh) = crop(w, h, (bx0, by0, bx1, by1));
    ctl.check()?;

    let px: Vec<[f32; 3]> = (cy0..cy0 + chh)
        .flat_map(|y| (cx0..cx0 + cw).map(move |x| (y * w + x) * ch))
        .map(|i| [0, 1, 2].map(|k| img.get(i + k).copied().unwrap_or(0.0).clamp(0.0, 1.0)))
        .collect();
    let sub_hole: Vec<bool> = (cy0..cy0 + chh).flat_map(|y| (cx0..cx0 + cw).map(move |x| hole.get(y * w + x).copied().unwrap_or(false))).collect();
    ctl.progress(0.1);
    let made = match model {
        Model::Local => ml::inpaint(ml::Image { w: cw, h: chh, px: &px }, &sub_hole),
        Model::Cloud => ml::cloud_inpaint(ml::Image { w: cw, h: chh, px: &px }, &sub_hole),
    };
    let mut fill = match made {
        Ok(fill) => fill,
        Err(ml::Error::Failed(why)) => return Ok(Err(why)),
        Err(_) => return Ok(Err("the model is not set up: add an API key or download it first".into())),
    };
    if fill.len() != cw * chh {
        return Ok(Err("the model's picture has the wrong size".into()));
    }
    ctl.check()?;
    ctl.progress(0.5);

    correct_shift(cw, chh, &px, &sub_hole, &mut fill);

    // The AI result was made at 512 px: on a much larger crop add the classical fill's grain.
    let side = if model == Model::Cloud { 1024 } else { SIDE };
    if cw.max(chh) as f32 > DETAIL_RATIO * side as f32 {
        let flat: Vec<f32> = px.iter().flatten().copied().collect();
        let cancel = || ctl.cancelled();
        let progress = |f: f32| ctl.progress(0.5 + 0.5 * f);
        let classic = crate::remove::remove_with(cw, chh, 3, &flat, &sub_hole, seed, &Interrupt::new(&cancel, &progress))?;
        let classic: Vec<[f32; 3]> = classic.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
        let low = lowpass(&classic, cw, chh);
        for (((f, c), l), m) in fill.iter_mut().zip(&classic).zip(&low).zip(&sub_hole) {
            if *m {
                for k in 0..3 {
                    f[k] = (f[k] + c[k] - l[k]).clamp(0.0, 1.0);
                }
            }
        }
    }

    let mut out = img.to_vec();
    for y in 0..chh {
        for x in 0..cw {
            let j = y * cw + x;
            if !sub_hole.get(j).copied().unwrap_or(false) {
                continue;
            }
            let i = ((cy0 + y) * w + cx0 + x) * ch;
            let (Some(dst), Some(src)) = (out.get_mut(i..i + ch), fill.get(j)) else { continue };
            for (d, s) in dst.iter_mut().zip(src) {
                *d = *s;
            }
            if ch == 4
                && let Some(a) = dst.get_mut(3)
            {
                *a = 1.0;
            }
        }
    }
    ctl.progress(1.0);
    Ok(Ok(out))
}

/// The hole's bounding box `(x0, y0, x1, y1)`, exclusive ends; `None` without a hole pixel.
fn bbox(w: usize, h: usize, hole: &[bool]) -> Option<(usize, usize, usize, usize)> {
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for (i, _) in hole.iter().enumerate().filter(|(_, m)| **m) {
        let (x, y) = (i % w.max(1), i / w.max(1));
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
    }
    (x1 > x0 && y1 > y0).then_some((x0, y0, x1, y1))
}

/// A square crop around the hole, twice its larger side and at least [`SIDE`], centred on it and
/// slid inside the `w × h` window (cut where the window is smaller): `(x0, y0, width, height)`.
fn crop(w: usize, h: usize, (bx0, by0, bx1, by1): (usize, usize, usize, usize)) -> (usize, usize, usize, usize) {
    let side = ((bx1 - bx0).max(by1 - by0).saturating_mul(2)).max(SIDE);
    let place = |lo: usize, hi: usize, len: usize| {
        let size = side.min(len);
        let centre = (lo + hi) / 2;
        let start = centre.saturating_sub(size / 2).min(len - size);
        (start, size)
    };
    let (x0, cw) = place(bx0, bx1, w);
    let (y0, ch) = place(by0, by1, h);
    (x0, y0, cw, ch)
}

/// Takes out the mean colour difference between the model's result and the original on a ring
/// just outside the hole (the model's output drifts slightly, which shows as a faint patch).
fn correct_shift(w: usize, h: usize, orig: &[[f32; 3]], hole: &[bool], fill: &mut [[f32; 3]]) {
    let ring = crate::remove::dilate(w, h, hole, RING);
    let (mut sum, mut count) = ([0.0f64; 3], 0usize);
    for (((r, m), o), f) in ring.iter().zip(hole).zip(orig).zip(fill.iter()) {
        if *r && !*m {
            for k in 0..3 {
                sum[k] += f64::from(o[k] - f[k]);
            }
            count += 1;
        }
    }
    if count == 0 {
        return;
    }
    let shift = sum.map(|s| (s / count as f64) as f32);
    for (f, m) in fill.iter_mut().zip(hole) {
        if *m {
            for k in 0..3 {
                f[k] = (f[k] + shift[k]).clamp(0.0, 1.0);
            }
        }
    }
}

/// What the image looks like at the model's resolution: down to [`SIDE`] and back (box filter
/// down, bilinear up).
fn lowpass(px: &[[f32; 3]], w: usize, h: usize) -> Vec<[f32; 3]> {
    let (sw, sh) = (w.clamp(1, SIDE), h.clamp(1, SIDE));
    let mut small = vec![[0.0f32; 3]; sw * sh];
    let mut cnt = vec![0u32; sw * sh];
    for y in 0..h {
        for x in 0..w {
            let j = (y * sh / h.max(1)).min(sh - 1) * sw + (x * sw / w.max(1)).min(sw - 1);
            if let (Some(s), Some(c), Some(p)) = (small.get_mut(j), cnt.get_mut(j), px.get(y * w + x)) {
                for k in 0..3 {
                    s[k] += p[k];
                }
                *c += 1;
            }
        }
    }
    for (s, c) in small.iter_mut().zip(&cnt) {
        if *c > 0 {
            for v in s.iter_mut() {
                *v /= *c as f32;
            }
        }
    }
    let at = |x: usize, y: usize| small.get(y * sw + x).copied().unwrap_or([0.0; 3]);
    let (fx_scale, fy_scale) = (sw as f32 / w.max(1) as f32, sh as f32 / h.max(1) as f32);
    let mut out = vec![[0.0f32; 3]; w * h];
    for y in 0..h {
        let fy = ((y as f32 + 0.5) * fy_scale - 0.5).clamp(0.0, (sh - 1) as f32);
        let (y0, ty) = (fy as usize, fy.fract());
        let y1 = (y0 + 1).min(sh - 1);
        for x in 0..w {
            let fx = ((x as f32 + 0.5) * fx_scale - 0.5).clamp(0.0, (sw - 1) as f32);
            let (x0, tx) = (fx as usize, fx.fract());
            let x1 = (x0 + 1).min(sw - 1);
            let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
            if let Some(o) = out.get_mut(y * w + x) {
                for k in 0..3 {
                    o[k] = (a[k] * (1.0 - tx) + b[k] * tx) * (1.0 - ty) + (c[k] * (1.0 - tx) + d[k] * tx) * ty;
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_aside_without_the_model() {
        let img = vec![0.5f32; 8 * 8 * 3];
        let hole = vec![true; 64];
        assert_eq!(ai_fill(8, 8, 3, &img, &hole, 1, &Interrupt::NONE).unwrap(), None);
        assert_eq!(ai_fill(8, 8, 3, &img, &hole[..10], 1, &Interrupt::NONE).unwrap(), None);
    }

    #[test]
    fn crop_is_square_around_the_hole_and_inside_the_window() {
        // Small hole in a big window: 512 square around it.
        let (x0, y0, w, h) = crop(2000, 1500, (1000, 700, 1040, 740));
        assert_eq!((w, h), (512, 512));
        assert!(x0 <= 1000 && x0 + w >= 1040 && y0 <= 700 && y0 + h >= 740);
        // Near the edge it slides inwards.
        let (x0, _, w, _) = crop(2000, 1500, (1990, 10, 2000, 20));
        assert_eq!(x0 + w, 2000);
        // A window smaller than 512 is used whole.
        assert_eq!(crop(300, 200, (100, 50, 120, 70)), (0, 0, 300, 200));
        // A big hole gets twice its size.
        let (_, _, w, _) = crop(5000, 5000, (1000, 1000, 1600, 1300));
        assert_eq!(w, 1200);
    }

    #[test]
    fn colour_shift_is_measured_outside_and_removed_inside() {
        let (w, h) = (20, 20);
        let orig = vec![[0.5f32; 3]; w * h];
        let hole: Vec<bool> = (0..w * h).map(|i| (8..12).contains(&(i % w)) && (8..12).contains(&(i / w))).collect();
        let mut fill = vec![[0.6f32; 3]; w * h];
        correct_shift(w, h, &orig, &hole, &mut fill);
        assert!((fill[10 * w + 10][0] - 0.5).abs() < 1e-5, "the drift is gone inside the hole");
    }

    #[test]
    fn lowpass_keeps_flat_colour() {
        let px = vec![[0.3f32, 0.6, 0.9]; 1100 * 700];
        let low = lowpass(&px, 1100, 700);
        assert!(low.iter().all(|p| (p[2] - 0.9).abs() < 1e-5));
    }
}
