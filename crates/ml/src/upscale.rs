//! fork(image-trace): Real-ESRGAN (general x4v3) upscaling for Image Trace's AI clean-up, run in tiles.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use ort::session::{Session, SessionInputValue};

use crate::native::{UPSCALE_DIR, f32_input, fail, lock, open, run};
use crate::{Error, Image};

pub(crate) const FILE: &str = "real_esrgan_general_x4v3.onnx";
/// fork(ai-models): the old third-party mirror's folder, removed once the official model is in.
pub(crate) const OLD_DIR: &str = "realesr-general-x4v3";

/// The model's fixed input side: every tile is fed as a `SIDE × SIDE` window (edges repeated past
/// the image), which also suits a model that takes any size. `MARGIN` is what each tile reads
/// around its own part, so tile seams don't show; the tile's own part is `TILE` wide.
const SIDE: usize = 128;
const MARGIN: usize = 12;
const TILE: usize = SIDE - 2 * MARGIN;
/// Inputs larger than this many pixels are refused (the output is 16 times as many).
const MAX_INPUT: usize = 4_200_000;

pub(crate) static MODEL: Mutex<Option<Session>> = Mutex::new(None);

/// fork(generative-fill): frees the model's graphics card memory (see `native::release_gpu`).
pub(crate) fn release() {
    *crate::native::lock(&MODEL) = None;
}

pub(crate) fn file(dir: &Path) -> Option<PathBuf> {
    let p = dir.join(UPSCALE_DIR).join(FILE);
    p.is_file().then_some(p)
}

/// The `SIDE × SIDE` window of `img` starting at (`x0`, `y0`) (may be negative) as a planar
/// `1 × 3 × SIDE × SIDE` tensor; pixels outside the image repeat its nearest edge.
fn crop(img: Image<'_>, x0: isize, y0: isize) -> Vec<f32> {
    let (w, h) = (SIDE, SIDE);
    let mut t = vec![0.0f32; 3 * w * h];
    let clampi = |v: isize, n: usize| v.clamp(0, n.saturating_sub(1) as isize) as usize;
    for y in 0..h {
        for x in 0..w {
            let (sx, sy) = (clampi(x0 + x as isize, img.w), clampi(y0 + y as isize, img.h));
            let p = img.px.get(sy * img.w + sx).copied().unwrap_or([0.0; 3]);
            for (c, v) in p.iter().enumerate() {
                if let Some(slot) = t.get_mut(c * w * h + y * w + x) {
                    *slot = v.clamp(0.0, 1.0);
                }
            }
        }
    }
    t
}

/// `tick(done)` gets the share of tiles done (`0..=1`) after each tile; once it answers `false`
/// the upscale stops with `Failed("cancelled")` (as Generative Fill's cancel) (Image Trace's Cancel).
pub(crate) fn upscale(img: Image<'_>, tick: &dyn Fn(f32) -> bool) -> Result<(usize, usize, Vec<[f32; 3]>), Error> {
    let dir = crate::native::wanted(3)?;
    let n = img.w.checked_mul(img.h).ok_or_else(|| fail("image too large"))?;
    if n == 0 || img.px.len() < n {
        return Err(fail("empty image"));
    }
    if n > MAX_INPUT {
        return Err(fail("image too large to upscale"));
    }
    let mut guard = lock(&MODEL);
    if guard.is_none() {
        let path = file(&dir).ok_or(Error::NotReady)?;
        *guard = Some(open(&path)?);
    }
    let session = guard.as_mut().ok_or(Error::NotReady)?;
    let input = session.inputs().first().map(|i| i.name().to_string()).ok_or_else(|| fail("model has no input"))?;
    let scale = 4usize;
    let (ow, oh) = (img.w * scale, img.h * scale);
    let mut out = vec![[0.0f32; 3]; ow.checked_mul(oh).ok_or_else(|| fail("image too large"))?];
    let tiles = (img.w.div_ceil(TILE) * img.h.div_ceil(TILE)).max(1);
    let mut done = 0usize;
    let mut ty = 0;
    while ty < img.h {
        let mut tx = 0;
        while tx < img.w {
            let (tx1, ty1) = ((tx + TILE).min(img.w), (ty + TILE).min(img.h));
            // The window starts MARGIN before the tile (outside the image at its left/top edge).
            let (x0, y0) = (tx as isize - MARGIN as isize, ty as isize - MARGIN as isize);
            let (cw, ch) = (SIDE, SIDE);
            let x = f32_input(vec![1, 3, ch as i64, cw as i64], crop(img, x0, y0))?;
            let inputs: Vec<(String, SessionInputValue<'static>)> = vec![(input.clone(), x)];
            let outs = run(session, inputs)?;
            let (_, shape, data) = outs.into_iter().find(|(_, s, _)| s.len() == 4 && s.get(1) == Some(&3)).ok_or_else(|| fail("no image output"))?;
            let (sh, sw) = (usize::try_from(*shape.get(2).unwrap_or(&0)).unwrap_or(0), usize::try_from(*shape.get(3).unwrap_or(&0)).unwrap_or(0));
            if sw != cw * scale || sh != ch * scale || data.len() < 3 * sw * sh {
                return Err(fail(format!("unexpected output size {sw}×{sh} for {cw}×{ch}")));
            }
            let plane = sw * sh;
            // Copy the tile's own part (not its margin) into place.
            for y in (ty * scale)..(ty1 * scale) {
                for x in (tx * scale)..(tx1 * scale) {
                    let (lx, ly) = (x - tx * scale + MARGIN * scale, y - ty * scale + MARGIN * scale);
                    let i = ly * sw + lx;
                    let c = |k: usize| data.get(k * plane + i).copied().unwrap_or(0.0).clamp(0.0, 1.0);
                    if let Some(o) = out.get_mut(y * ow + x) {
                        *o = [c(0), c(1), c(2)];
                    }
                }
            }
            tx = tx1;
            done += 1;
            if !tick(done as f32 / tiles as f32) {
                return Err(fail("cancelled"));
            }
        }
        ty = (ty + TILE).min(img.h);
    }
    Ok((ow, oh, out))
}
