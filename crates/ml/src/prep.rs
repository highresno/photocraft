//! fork: image preparation shared by both models.

use crate::{INPUT, Image};

/// ImageNet mean and standard deviation (both models were trained with them).
const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const STD: [f32; 3] = [0.229, 0.224, 0.225];

/// `img` stretched bilinearly to `INPUT × INPUT`, normalised, planar (NCHW without N).
pub fn tensor(img: Image<'_>) -> Vec<f32> {
    let n = INPUT * INPUT;
    let mut out = vec![0.0f32; 3 * n];
    if img.w == 0 || img.h == 0 || img.px.len() < img.w * img.h {
        return out;
    }
    let at = |x: usize, y: usize| img.px.get(y * img.w + x).copied().unwrap_or([0.0; 3]);
    let (sx, sy) = (img.w as f32 / INPUT as f32, img.h as f32 / INPUT as f32);
    for oy in 0..INPUT {
        let fy = ((oy as f32 + 0.5) * sy - 0.5).clamp(0.0, (img.h - 1) as f32);
        let y0 = fy as usize;
        let y1 = (y0 + 1).min(img.h - 1);
        let ty = fy - y0 as f32;
        for ox in 0..INPUT {
            let fx = ((ox as f32 + 0.5) * sx - 0.5).clamp(0.0, (img.w - 1) as f32);
            let x0 = fx as usize;
            let x1 = (x0 + 1).min(img.w - 1);
            let tx = fx - x0 as f32;
            let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
            for ch in 0..3 {
                let top = a[ch] * (1.0 - tx) + b[ch] * tx;
                let bottom = c[ch] * (1.0 - tx) + d[ch] * tx;
                let v = (top * (1.0 - ty) + bottom * ty).clamp(0.0, 1.0);
                if let Some(o) = out.get_mut(ch * n + oy * INPUT + ox) {
                    *o = (v - MEAN[ch]) / STD[ch];
                }
            }
        }
    }
    out
}

/// FNV-1a over the image's size and 8-bit pixels: the key of SAM's image-embedding cache.
pub fn hash(img: Image<'_>) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |b: u8| {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    };
    for b in (img.w as u64).to_le_bytes().into_iter().chain((img.h as u64).to_le_bytes()) {
        eat(b);
    }
    for p in img.px {
        for c in p {
            eat((c.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tensor_normalises_and_survives_bad_input() {
        let px = vec![[1.0f32, 0.0, 0.5]; 6];
        let t = tensor(Image { w: 3, h: 2, px: &px });
        assert_eq!(t.len(), 3 * INPUT * INPUT);
        assert!((t[0] - (1.0 - MEAN[0]) / STD[0]).abs() < 1e-5);
        let short = tensor(Image { w: 10, h: 10, px: &px });
        assert!(short.iter().all(|v| *v == 0.0));
    }

    #[test]
    fn hash_sees_pixels_and_size() {
        let a = vec![[0.0f32; 3]; 4];
        let mut b = a.clone();
        b[3] = [1.0, 1.0, 1.0];
        assert_ne!(hash(Image { w: 2, h: 2, px: &a }), hash(Image { w: 2, h: 2, px: &b }));
        assert_ne!(hash(Image { w: 2, h: 2, px: &a }), hash(Image { w: 4, h: 1, px: &a }));
    }
}
