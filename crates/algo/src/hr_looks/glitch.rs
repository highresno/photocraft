//! fork(pixel-effects): Glitch: a broken digital picture. Slices (bands of rows pushed sideways), RGB Split,
//! Blocks (squares copied from elsewhere with their colours gone wrong) and Jitter (every row
//! shaking a little). Each part is off at 0. Seed picks another glitch; animated, it changes every
//! frame.

use photocraft_geom::Rect;
use serde::{Deserialize, Serialize};

use super::clampf;
use super::kit::{at, each, seed_at};
use crate::Ctx;
use crate::image::Image;
use crate::noise::hash01;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Share of bands that move, 0–100.
    pub slices: f32,
    /// Average band height, pixels.
    pub slice_height: f32,
    /// Most a band moves, pixels.
    pub shift: f32,
    /// Red and blue apart, pixels.
    pub rgb_split: f32,
    /// Share of broken blocks, 0–100.
    pub blocks: f32,
    pub block_size: f32,
    /// Row shake, 0–100 (up to 20 pixels).
    pub jitter: f32,
    pub seed: f32,
    pub time: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { slices: 40.0, slice_height: 24.0, shift: 40.0, rgb_split: 6.0, blocks: 20.0, block_size: 32.0, jitter: 0.0, seed: 1.0, time: 0.0 }
    }
}

struct P {
    slices: f32,
    band: f32,
    shift: f32,
    split: f32,
    blocks: f32,
    block: i32,
    jitter: f32,
}

impl Settings {
    fn p(&self) -> P {
        P {
            slices: clampf(self.slices, 0.0, 100.0, 40.0) / 100.0,
            band: clampf(self.slice_height, 1.0, 400.0, 24.0),
            shift: clampf(self.shift, 0.0, 1000.0, 40.0),
            split: clampf(self.rgb_split, 0.0, 200.0, 6.0),
            blocks: clampf(self.blocks, 0.0, 100.0, 20.0) / 100.0,
            block: clampf(self.block_size, 4.0, 512.0, 32.0).round() as i32,
            jitter: clampf(self.jitter, 0.0, 100.0, 0.0) / 100.0 * 20.0,
        }
    }

    pub(crate) fn reach(&self) -> f32 {
        let p = self.p();
        p.shift + p.split + p.jitter + p.block as f32 * 2.0 + 2.0
    }
}

pub(crate) fn kernel(s: &Settings, src: &Image, out: Rect, ctx: &Ctx) -> Vec<f32> {
    let p = s.p();
    let seed = seed_at(s.seed, s.time);
    let b = ctx.bounds;
    // The sideways move of row `y`: its band's, a finer band's inside it, and the row's shake.
    let row_shift = |y: i32| -> f32 {
        let ry = y - b.y0;
        let mut dx = 0.0;
        if p.slices > 0.0 && p.shift > 0.0 {
            // Bands of uneven height: the row grid is cut at a random offset per coarse band.
            let k = ry.div_euclid(p.band as i32 * 3 + 1);
            let cut = (hash01(k, 0, 3, seed) * p.band * 2.0) as i32;
            let band = (ry + cut).div_euclid((p.band as i32).max(1));
            if hash01(band, 1, 4, seed) < p.slices {
                dx += (hash01(band, 2, 5, seed) * 2.0 - 1.0) * p.shift;
                // A thin sliver inside some bands moves further.
                let sliver = (ry + cut).div_euclid(((p.band / 4.0) as i32).max(1));
                if hash01(sliver, 3, 6, seed) < 0.15 {
                    dx += (hash01(sliver, 4, 7, seed) * 2.0 - 1.0) * p.shift * 0.5;
                }
            }
        }
        if p.jitter > 0.0 {
            dx += (hash01(ry, 5, 8, seed) * 2.0 - 1.0) * p.jitter;
        }
        dx
    };
    let bs = p.block;
    each(src, out, ctx, |x, y, _| {
        let mut sx = x as f32 + row_shift(y);
        let mut sy = y as f32;
        let mut broken: Option<u32> = None;
        if p.blocks > 0.0 {
            // A broken block shows pixels from a block nearby, with its colours wrong.
            let (gx, gy) = ((x - b.x0).div_euclid(bs), (y - b.y0).div_euclid(bs));
            let wide = hash01(gy, 6, 9, seed) < 0.3;
            let key = if wide { gx.div_euclid(4) } else { gx };
            if hash01(key, gy, 10, seed) < p.blocks * 0.35 {
                sx += ((hash01(key, gy, 11, seed) * 2.0 - 1.0) * bs as f32 * 2.0).round();
                sy += ((hash01(key, gy, 12, seed) * 2.0 - 1.0) * bs as f32 * 0.5).round();
                broken = Some((hash01(key, gy, 13, seed) * 4.0) as u32);
            }
        }
        let si = p.split.round() as i32;
        let (ix, iy) = (sx.round().clamp(-1e8, 1e8) as i32, sy.round().clamp(-1e8, 1e8) as i32);
        let mid = at(src, ctx, ix, iy);
        let r = if si != 0 { at(src, ctx, ix.saturating_add(si), iy) } else { mid };
        let bl = if si != 0 { at(src, ctx, ix.saturating_sub(si), iy) } else { mid };
        let mut c = [r[0], mid[1], bl[2], mid[3].max(r[3]).max(bl[3])];
        match broken {
            Some(0) => c = [c[2], c[0], c[1], c[3]],
            Some(1) => c = [1.0 - c[0], c[1], 1.0 - c[2], c[3]],
            Some(2) => {
                let q = |v: f32| (v * 3.0).round() / 3.0;
                c = [q(c[0]), q(c[1]), q(c[2]), c[3]];
            }
            _ => {}
        }
        c
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_color::ColorMode;

    #[test]
    fn glitch_moves_pixels_and_the_seed_changes_it() {
        let b = Rect::new(0, 0, 64, 64);
        let mut src = Image::new(b, 3);
        for (i, v) in src.data.iter_mut().enumerate() {
            *v = ((i / 3) % 64) as f32 / 63.0;
        }
        let ctx = Ctx { bounds: b, mode: ColorMode::Rgb, alpha: false };
        let a = kernel(&Settings { slices: 100.0, ..Settings::default() }, &src, b, &ctx);
        assert_ne!(a, src.data, "something moved");
        let other = kernel(&Settings { slices: 100.0, seed: 2.0, ..Settings::default() }, &src, b, &ctx);
        assert_ne!(a, other, "another seed, another glitch");
    }
}
