//! fork(pixel-effects): Depth Anything V2 (small, Apache-2.0; ONNX export by onnx-community): relative depth for
//! Volumetric Light's haze. Its output is inverse depth (larger = nearer), per image only, so it is
//! stretched here to `0..=1` (1 = nearest).

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use ort::session::{Session, SessionInputValue};

use crate::native::{f32_input, fail, lock, open, run};
use crate::{Error, Image, Mask};

pub(crate) const URL: &str = "https://huggingface.co/onnx-community/depth-anything-v2-small/resolve/main/onnx/model.onnx";
/// fork(ai-models): the SHA-256 the download must have.
pub(crate) const SHA256: &str = "afb6a5c28f3b6bf1618c6e43f02073ef9dfdc70e937502d51603e57b0a1df10c";
pub(crate) const DIR: &str = "depth-anything-v2-small";
pub(crate) const FILE: &str = "model.onnx";

/// The model's patch size; both input sides must be multiples of it.
const PATCH: usize = 14;
/// The longer input side (the model was trained at 518).
const LONG: usize = 518;

pub(crate) static MODEL: Mutex<Option<Session>> = Mutex::new(None);
/// The last image's hash and its answer: re-rendering a live effect asks again for the same image.
static CACHE: Mutex<Option<(u64, Mask)>> = Mutex::new(None);

/// fork(generative-fill): frees the model's graphics card memory (see `native::release_gpu`).
pub(crate) fn release() {
    *crate::native::lock(&MODEL) = None;
}

pub(crate) fn file(dir: &Path) -> Option<PathBuf> {
    let p = dir.join(DIR).join(FILE);
    p.is_file().then_some(p)
}

/// Input sides for `img`: the longer one 518, the other in proportion, both multiples of 14.
fn input_size(img: Image<'_>) -> (usize, usize) {
    let (w, h) = (img.w.max(1) as f32, img.h.max(1) as f32);
    let r = |v: f32| (((v / PATCH as f32).round() as usize).max(4)) * PATCH;
    if w >= h { (LONG, r(LONG as f32 * h / w)) } else { (r(LONG as f32 * w / h), LONG) }
}

/// `img` stretched to `w × h`, ImageNet-normalised, planar.
fn tensor(img: Image<'_>, w: usize, h: usize) -> Vec<f32> {
    const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
    const STD: [f32; 3] = [0.229, 0.224, 0.225];
    let rgb = crate::prep::resize_rgb(img.px, img.w, img.h, w, h);
    let n = w * h;
    let mut out = vec![0.0f32; 3 * n];
    for (i, p) in rgb.iter().enumerate() {
        for ch in 0..3 {
            if let Some(o) = out.get_mut(ch * n + i) {
                *o = (p[ch].clamp(0.0, 1.0) - MEAN[ch]) / STD[ch];
            }
        }
    }
    out
}

pub(crate) fn depth(img: Image<'_>) -> Result<Mask, Error> {
    let dir = crate::native::wanted(4)?;
    let n = img.w.checked_mul(img.h).ok_or_else(|| fail("image too large"))?;
    if n == 0 || img.px.len() < n {
        return Err(fail("empty image"));
    }
    let key = crate::prep::hash(img);
    if let Some((k, m)) = lock(&CACHE).as_ref()
        && *k == key
    {
        return Ok(m.clone());
    }
    let mut guard = lock(&MODEL);
    if guard.is_none() {
        let path = file(&dir).ok_or(Error::NotReady)?;
        *guard = Some(open(&path)?);
    }
    let session = guard.as_mut().ok_or(Error::NotReady)?;
    let input = session.inputs().first().map(|i| i.name().to_string()).ok_or_else(|| fail("model has no input"))?;
    // In proportion first; an export with a fixed input size takes the square one.
    let (w, h) = input_size(img);
    let mut tries = vec![(w, h)];
    if (w, h) != (LONG, LONG) {
        tries.push((LONG, LONG));
    }
    let mut last = fail("no depth output");
    for (w, h) in tries {
        let x = f32_input(vec![1, 3, h as i64, w as i64], tensor(img, w, h))?;
        let inputs: Vec<(String, SessionInputValue<'static>)> = vec![(input.clone(), x)];
        let outs = match run(session, inputs) {
            Ok(o) => o,
            Err(e) => {
                last = e;
                continue;
            }
        };
        let Some((_, shape, data)) = outs.into_iter().max_by_key(|(_, _, d)| d.len()) else { continue };
        let k = shape.len();
        let (oh, ow) = match (k.checked_sub(2).and_then(|i| shape.get(i)), shape.last()) {
            (Some(&oh), Some(&ow)) => (usize::try_from(oh).unwrap_or(0), usize::try_from(ow).unwrap_or(0)),
            _ => continue,
        };
        if ow == 0 || oh == 0 || data.len() < ow * oh {
            continue;
        }
        let v = &data[..ow * oh];
        let (lo, hi) = v.iter().filter(|x| x.is_finite()).fold((f32::MAX, f32::MIN), |(a, b), &x| (a.min(x), b.max(x)));
        let span = hi - lo;
        let v: Vec<f32> = if span.is_finite() && span > 1e-6 {
            v.iter().map(|x| if x.is_finite() { ((x - lo) / span).clamp(0.0, 1.0) } else { 0.0 }).collect()
        } else {
            vec![0.5; ow * oh]
        };
        let m = Mask { w: ow, h: oh, v };
        *lock(&CACHE) = Some((key, m.clone()));
        return Ok(m);
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_keeps_proportion_in_patches() {
        let px = vec![[0.0f32; 3]; 400 * 100];
        let (w, h) = input_size(Image { w: 400, h: 100, px: &px });
        assert_eq!(w, LONG);
        assert!(h % PATCH == 0 && h < w);
        let (w, h) = input_size(Image { w: 100, h: 400, px: &px });
        assert!(w < h && w % PATCH == 0);
    }
}
