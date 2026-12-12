//! fork(ai-selection): AI models in front of the classical Object Selection and Select Subject.
//!
//! [`photocraft_ml`] runs SAM 2.1 (clicks and boxes) and BiRefNet (the main subject) locally.
//! Each function here answers `None` when the models are off or not downloaded yet, and the
//! caller then runs its classical algorithm as before. `Some(None)` means the model ran and
//! found nothing.
//!
//! SAM's mask is coarse (256 × 256 over the image), so its edge is re-cut: confident pixels are
//! fixed as foreground or background, the uncertain band around the edge is left to GrabCut,
//! and [`super::finish_region`] re-cuts the boundary at full resolution with the colour models.

use photocraft_geom::Rect;
use photocraft_ml as ml;

use super::grabcut::{BG, FG, PR_BG, PR_FG, grabcut};
use super::{Region, RgbImage, Sampler, finish_region, scale_for, trim_region};

/// Pixels of the image handed to a model (it is stretched to 1024 × 1024).
const MODEL_PX: usize = 1024 * 1024;
/// Working resolution of the edge re-cut.
const WORK_PX: usize = 250_000;
/// SAM logits beyond this are certain: GrabCut may not change them.
const SURE: f32 = 4.0;
/// A click whose object covers more than this share of the canvas hit the background.
const BACKGROUND_SHARE: f32 = 0.85;

/// The model's view of `window`, and the size (document pixels) its width and height cover.
fn model_image(sampler: &dyn Sampler, window: Rect) -> (RgbImage, f32, f32) {
    let step = scale_for(window, MODEL_PX);
    let img = sampler.rgb_scaled(window, step);
    let (cw, ch) = ((img.w * step).max(1) as f32, (img.h * step).max(1) as f32);
    (img, cw, ch)
}

/// SAM over `window` with `prompt` (built from a document → model coordinate mapping).
fn sam_region(sampler: &dyn Sampler, window: Rect, prompt: impl FnOnce(&dyn Fn(f32, f32) -> (f32, f32)) -> ml::Prompt) -> Option<Option<Region>> {
    if !ml::enabled() || window.width() < 4 || window.height() < 4 {
        return None;
    }
    let (mimg, cw, ch) = model_image(sampler, window);
    let to_uv = |x: f32, y: f32| ((x - window.x0 as f32) / cw, (y - window.y0 as f32) / ch);
    let prompt = prompt(&to_uv);
    let mask = ml::segment(ml::Image { w: mimg.w, h: mimg.h, px: &mimg.px }, &prompt).ok()?;

    let step = scale_for(window, WORK_PX);
    let img = sampler.rgb_scaled(window, step);
    let (lw, lh) = (img.w, img.h);
    let mut trimap = vec![BG; lw * lh];
    let mut logits = vec![0.0f32; lw * lh];
    for y in 0..lh {
        for x in 0..lw {
            let (cx, cy) = ((window.x0 as f32) + ((x * step) as f32) + step as f32 / 2.0, (window.y0 as f32) + ((y * step) as f32) + step as f32 / 2.0);
            let (u, v) = to_uv(cx, cy);
            let l = mask.sample(u, v);
            let i = y * lw + x;
            if let (Some(t), Some(o)) = (trimap.get_mut(i), logits.get_mut(i)) {
                *o = l;
                *t = if l > SURE {
                    FG
                } else if l < -SURE {
                    BG
                } else if l > 0.0 {
                    PR_FG
                } else {
                    PR_BG
                };
            }
        }
    }
    if !logits.iter().any(|l| *l > 0.0) {
        return Some(None);
    }
    let models = grabcut(&img, &mut trimap, 3);
    let low: Vec<bool> = match &models {
        Some(_) => trimap.iter().map(|t| *t == FG || *t == PR_FG).collect(),
        None => logits.iter().map(|l| *l > 0.0).collect(),
    };
    Some(finish_region(sampler, window, step, &low, lw, lh, models.as_ref().map(|(f, b)| (f, b))))
}

/// Object Selection, rectangle mode: SAM with the box, on a crop around it so small objects
/// keep their detail.
pub fn object_in_rect(sampler: &dyn Sampler, canvas: Rect, rect: Rect) -> Option<Option<Region>> {
    let rect = rect.intersect(&canvas);
    if rect.width() < 2 || rect.height() < 2 {
        return None;
    }
    let margin = ((rect.width().max(rect.height()) as f32 * 0.25).ceil() as i32).max(16);
    let window = rect.inflate(margin).intersect(&canvas);
    sam_region(sampler, window, |uv| {
        let (u0, v0) = uv(rect.x0 as f32, rect.y0 as f32);
        let (u1, v1) = uv(rect.x1 as f32, rect.y1 as f32);
        ml::Prompt { points: Vec::new(), rect: Some([u0, v0, u1, v1]) }
    })
}

/// Object Finder / click: SAM with one click on the whole canvas (the image is encoded once and
/// cached, so hovering only runs the small decoder).
pub fn object_at_point(sampler: &dyn Sampler, canvas: Rect, x: f32, y: f32) -> Option<Option<Region>> {
    if !x.is_finite() || !y.is_finite() || !canvas.contains(x.floor() as i32, y.floor() as i32) {
        return None;
    }
    let found = sam_region(sampler, canvas, |uv| {
        let (u, v) = uv(x, y);
        ml::Prompt { points: vec![(u, v, true)], rect: None }
    })?;
    let area = (canvas.width() as f32) * (canvas.height() as f32);
    Some(found.filter(|r| {
        let covered = r.mask.iter().filter(|m| **m >= 128).count() as f32;
        covered < area * BACKGROUND_SHARE
    }))
}

/// fork(ai-selection): Object Selection refined with more clicks (Magnus 2026-12-12, feature review Q14): SAM
/// with every click so far (`(x, y, positive)`, document pixels; negative = "not this part") and the
/// first box, if the object started from one. `None` when the model can't run (the caller keeps the
/// classical whole-object add/subtract).
pub fn object_with_prompt(sampler: &dyn Sampler, canvas: Rect, points: &[(f32, f32, bool)], rect: Option<Rect>) -> Option<Option<Region>> {
    if points.is_empty() && rect.is_none() || points.iter().any(|(x, y, _)| !x.is_finite() || !y.is_finite()) {
        return None;
    }
    sam_region(sampler, canvas, |uv| ml::Prompt {
        points: points
            .iter()
            .map(|&(x, y, pos)| {
                let (u, v) = uv(x, y);
                (u, v, pos)
            })
            .collect(),
        rect: rect.map(|r| {
            let (u0, v0) = uv(r.x0 as f32, r.y0 as f32);
            let (u1, v1) = uv(r.x1 as f32, r.y1 as f32);
            [u0, v0, u1, v1]
        }),
    })
}

/// Select Subject: BiRefNet's soft mask over the canvas (soft edges keep hair and fur).
pub fn subject(sampler: &dyn Sampler, canvas: Rect) -> Option<Option<Region>> {
    if !ml::enabled() || canvas.width() < 4 || canvas.height() < 4 {
        return None;
    }
    let (mimg, cw, ch) = model_image(sampler, canvas);
    let mask = ml::subject(ml::Image { w: mimg.w, h: mimg.h, px: &mimg.px }).ok()?;
    let (w, h) = (canvas.width() as usize, canvas.height() as usize);
    let mut out = vec![0u8; w.checked_mul(h)?];
    let row = |y: usize, r: &mut [u8]| {
        let v = (y as f32 + 0.5) / ch;
        for (x, o) in r.iter_mut().enumerate() {
            let p = mask.sample((x as f32 + 0.5) / cw, v);
            *o = if p < 0.02 {
                0
            } else if p > 0.98 {
                255
            } else {
                (p * 255.0).round() as u8
            };
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    {
        use rayon::prelude::*;
        out.par_chunks_mut(w).enumerate().for_each(|(y, r)| row(y, r));
    }
    #[cfg(target_arch = "wasm32")]
    out.chunks_mut(w).enumerate().for_each(|(y, r)| row(y, r));
    if !out.iter().any(|m| *m >= 128) {
        return Some(None);
    }
    Some(trim_region(Region { bbox: canvas, mask: out }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::segment::ImageSampler;

    /// Without `photocraft_ml::enable` (tests, CLI, web) every entry point steps aside.
    #[test]
    fn models_off_means_classical() {
        let img = RgbImage::new(32, 32);
        let s = ImageSampler { img: &img, origin: (0, 0) };
        let canvas = Rect::new(0, 0, 32, 32);
        assert!(subject(&s, canvas).is_none());
        assert!(object_at_point(&s, canvas, 5.0, 5.0).is_none());
        assert!(object_at_point(&s, canvas, f32::NAN, 5.0).is_none());
        assert!(object_in_rect(&s, canvas, Rect::new(4, 4, 20, 20)).is_none());
        assert!(object_in_rect(&s, canvas, Rect::new(40, 40, 50, 50)).is_none());
    }
}
