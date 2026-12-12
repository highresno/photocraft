//! fork(pixel-effects): lens dirt (UPSTREAM.md › Lens Flare). Dust, smudges and scratches on the front glass are
//! invisible until a bright light falls on them; then they glow with its colour. The textures are
//! procedural (our own), in image coordinates, so the dirt stays put on the "glass" while the flare
//! moves over it, like on a real lens.

use super::{HrDirt, hash};

fn h2(x: i32, y: i32, seed: u32, k: u32) -> f32 {
    hash((x as u32).wrapping_mul(73_856_093) ^ (y as u32).wrapping_mul(19_349_663) ^ seed.wrapping_mul(83_492_791) ^ k.wrapping_mul(2_654_435_761))
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Value noise 0..1 at (x, y).
pub(crate) fn noise(x: f32, y: f32, seed: u32) -> f32 {
    let (xi, yi) = (x.floor(), y.floor());
    let (tx, ty) = (smooth(x - xi), smooth(y - yi));
    let (xi, yi) = (xi as i32, yi as i32);
    let a = h2(xi, yi, seed, 1);
    let b = h2(xi + 1, yi, seed, 1);
    let c = h2(xi, yi + 1, seed, 1);
    let d = h2(xi + 1, yi + 1, seed, 1);
    (a * (1.0 - tx) + b * tx) * (1.0 - ty) + (c * (1.0 - tx) + d * tx) * ty
}

/// Fractal noise 0..1.
pub(crate) fn fbm(x: f32, y: f32, seed: u32, octaves: u32) -> f32 {
    let (mut sum, mut amp, mut f, mut norm) = (0.0, 0.5, 1.0, 0.0);
    for o in 0..octaves {
        sum += amp * noise(x * f, y * f, seed.wrapping_add(o * 31));
        norm += amp;
        amp *= 0.5;
        f *= 2.03;
    }
    sum / norm.max(1e-6)
}

/// Dust specks: soft discs with a brighter rim, of many sizes.
fn dust(x: f32, y: f32, cell: f32, seed: u32) -> f32 {
    let mut v = 0.0f32;
    for (oct, (size, weight)) in [(cell, 1.0f32), (cell * 0.38, 0.6)].into_iter().enumerate() {
        let (gx, gy) = (x / size, y / size);
        let (cx, cy) = (gx.floor() as i32, gy.floor() as i32);
        for j in -1..=1 {
            for i in -1..=1 {
                let (ix, iy) = (cx + i, cy + j);
                let k = oct as u32 * 7;
                if h2(ix, iy, seed, k) > 0.3 {
                    continue;
                }
                let px = ix as f32 + h2(ix, iy, seed, k + 1);
                let py = iy as f32 + h2(ix, iy, seed, k + 2);
                let r = 0.06 + 0.32 * h2(ix, iy, seed, k + 3).powi(2);
                let t = (gx - px).hypot(gy - py) / r;
                if t < 1.2 {
                    let disc = 1.0 - smooth((t - 0.75) / 0.45);
                    let rim = (-((t - 0.85) / 0.12).powi(2)).exp() * 0.6;
                    v += (0.45 * disc + rim) * (0.3 + 0.7 * h2(ix, iy, seed, k + 4)) * weight;
                }
            }
        }
    }
    v
}

/// fork(pixel-effects): how many octaves of fractal noise with a base period of `period` pixels it takes to
/// reach fine detail of about two pixels, so the noise stays sharp on large images (at least
/// `min`, at most 12).
pub(crate) fn octaves(period: f32, min: u32) -> u32 {
    let n = if period.is_finite() && period > 2.0 { 1.0 + (period / 2.0).log(2.03).ceil() } else { 1.0 };
    (n as u32).clamp(min, 12)
}

/// Smudges: large soft blotches, like a wiped fingerprint. `px` is one pixel in image units.
fn smudges(x: f32, y: f32, cell: f32, seed: u32, px: f32) -> f32 {
    let s = 0.35 / cell.max(1e-4);
    // About four blotches across the image's shorter side at 100 %.
    let n = fbm(x * s * 0.5, y * s * 0.5, seed + 11, octaves(1.0 / (s * 0.5 * px.max(1e-6)), 5));
    let streaks = fbm(x * s * 0.2, y * s * 1.6, seed + 17, octaves(1.0 / (s * 1.6 * px.max(1e-6)), 3));
    smooth((n - 0.42) / 0.25) * (0.35 + 0.35 * streaks)
}

/// Scratches: thin straight lines of random length and angle.
fn scratches(x: f32, y: f32, cell: f32, seed: u32) -> f32 {
    let size = cell * 4.0;
    let (gx, gy) = (x / size, y / size);
    let (cx, cy) = (gx.floor() as i32, gy.floor() as i32);
    let mut v = 0.0f32;
    for j in -1..=1 {
        for i in -1..=1 {
            let (ix, iy) = (cx + i, cy + j);
            if h2(ix, iy, seed, 40) > 0.45 {
                continue;
            }
            let (px, py) = (ix as f32 + h2(ix, iy, seed, 41), iy as f32 + h2(ix, iy, seed, 42));
            let a = h2(ix, iy, seed, 43) * std::f32::consts::PI;
            let half = 0.2 + 0.8 * h2(ix, iy, seed, 44);
            let (dx, dy) = (a.cos(), a.sin());
            let (qx, qy) = (gx - px, gy - py);
            let along = (qx * dx + qy * dy).clamp(-half, half);
            let d = (qx - along * dx).hypot(qy - along * dy) * size;
            let w = cell * 0.025 * (0.5 + h2(ix, iy, seed, 45));
            v += (-(d / w.max(1e-6)).powi(2)).exp() * (0.4 + 0.6 * h2(ix, iy, seed, 46));
        }
    }
    v
}

/// The dirt at image point (x, y), in units of the image's shorter side; `scale` 25–400 %; `px`
/// is one pixel in those units (finer noise on bigger images).
pub(crate) fn dirt(kind: HrDirt, x: f32, y: f32, scale: f32, seed: u32, px: f32) -> f32 {
    let cell = 0.045 * scale / 100.0;
    let v = match kind {
        HrDirt::Dust => dust(x, y, cell, seed),
        HrDirt::Smudges => smudges(x, y, cell, seed, px),
        HrDirt::Scratches => scratches(x, y, cell, seed),
        HrDirt::Mixed => 0.7 * dust(x, y, cell, seed) + 0.4 * smudges(x, y, cell, seed, px) + 0.5 * scratches(x, y, cell, seed),
    };
    v.clamp(0.0, 1.5)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dirt_is_finite_and_uneven() {
        for kind in HrDirt::ALL {
            let vals: Vec<f32> = (0..400).map(|i| dirt(kind, (i % 20) as f32 * 0.031, (i / 20) as f32 * 0.029, 100.0, 3, 0.001)).collect();
            assert!(vals.iter().all(|v| v.is_finite() && *v >= 0.0));
            let (lo, hi) = vals.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
            assert!(hi > lo + 0.05, "{kind:?} is flat");
        }
    }
}
