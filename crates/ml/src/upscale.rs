//! fork(image-trace): Real-ESRGAN (general x4v3) upscaling for Image Trace's AI clean-up, run in tiles.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use ort::session::{Session, SessionInputValue};

use crate::native::{UPSCALE_DIR, f32_input, fail, lock, open, run};
use crate::{Error, Image};

pub(crate) const FILE: &str = "realesr-general-x4v3.onnx";

/// Tile side (input px) and the margin each tile reads around itself, so tile seams don't show.
const TILE: usize = 160;
const MARGIN: usize = 12;
/// Inputs larger than this many pixels are refused (the output is 16 times as many).
const MAX_INPUT: usize = 4_200_000;

static MODEL: Mutex<Option<Session>> = Mutex::new(None);

pub(crate) fn file(dir: &Path) -> Option<PathBuf> {
    let p = dir.join(UPSCALE_DIR).join(FILE);
    p.is_file().then_some(p)
}

/// The crop `x0..x1 × y0..y1` of `img` as a planar `1 × 3 × h × w` tensor.
fn crop(img: Image<'_>, x0: usize, y0: usize, x1: usize, y1: usize) -> Vec<f32> {
    let (w, h) = (x1 - x0, y1 - y0);
    let mut t = vec![0.0f32; 3 * w * h];
    for y in 0..h {
        for x in 0..w {
            let p = img.px.get((y0 + y) * img.w + x0 + x).copied().unwrap_or([0.0; 3]);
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
            let (x0, y0) = (tx.saturating_sub(MARGIN), ty.saturating_sub(MARGIN));
            let (x1, y1) = ((tx1 + MARGIN).min(img.w), (ty1 + MARGIN).min(img.h));
            let (cw, ch) = (x1 - x0, y1 - y0);
            let x = f32_input(vec![1, 3, ch as i64, cw as i64], crop(img, x0, y0, x1, y1))?;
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
                    let (lx, ly) = (x - x0 * scale, y - y0 * scale);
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
