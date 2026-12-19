//! fork(pixel-effects): the diffraction starburst (UPSTREAM.md › Lens Flare). A bright light seen through a lens
//! spreads into the far-field diffraction pattern of the aperture: the squared magnitude of its
//! Fourier transform. Straight blade edges give the spikes (two per blade for an odd count),
//! rounded blades soften them, dust and nicks on the blades break them into fine uneven rays.
//! Each wavelength scales the pattern by its length, which fringes the rays with colour; summing a
//! few wavelengths gives the spectral smear. The pattern is built once per aperture and cached.

use std::sync::{Arc, Mutex, PoisonError};

use rustfft::{FftPlanner, num_complex::Complex};

/// fork(pixel-effects): the grid sizes of the transform and the stored pattern: the smallest for the preview,
/// the largest for a huge starburst (one pattern pixel per one to two image pixels up to there,
/// so the spikes stay sharp instead of a small pattern stretched).
const MIN_N: usize = 256;
const MAX_N: usize = 2048;

/// The grid size for a starburst `reach` pixels in radius: a power of two, MIN_N to MAX_N.
pub(crate) fn grid_for(reach: f32) -> usize {
    let want = if reach.is_finite() { (reach * 2.0).max(1.0) as usize } else { MIN_N };
    want.next_power_of_two().clamp(MIN_N, MAX_N)
}

pub(crate) struct Star {
    /// Grid size.
    pub n: usize,
    /// RGB pattern, `n × n`, centred, peak (away from the core) about 1.
    /// fork(pixel-effects): shared with the GPU job without a copy.
    pub rgb: Arc<Vec<[f32; 3]>>,
}

impl Star {
    /// The pattern at (x, y) in pattern pixels from the centre, bilinear, fading out at the edge.
    pub fn sample(&self, x: f32, y: f32) -> [f32; 3] {
        let n = self.n;
        let half = (n / 2) as f32;
        let r = x.hypot(y) / half;
        if r >= 1.0 || !r.is_finite() {
            return [0.0; 3];
        }
        let fade = (1.0 - r) * (1.0 - r);
        let (fx, fy) = (x + half, y + half);
        let (x0, y0) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - x0, fy - y0);
        let at = |xi: f32, yi: f32| {
            let (xi, yi) = (xi as isize, yi as isize);
            if xi < 0 || yi < 0 || xi >= n as isize || yi >= n as isize {
                return [0.0; 3];
            }
            self.rgb.get(yi as usize * n + xi as usize).copied().unwrap_or([0.0; 3])
        };
        let (a, b, c, d) = (at(x0, y0), at(x0 + 1.0, y0), at(x0, y0 + 1.0), at(x0 + 1.0, y0 + 1.0));
        [0, 1, 2].map(|k| ((a[k] * (1.0 - tx) + b[k] * tx) * (1.0 - ty) + (c[k] * (1.0 - tx) + d[k] * tx) * ty) * fade)
    }
}

type Key = (u32, u32, u32, u32, usize);

type Cache = Mutex<Vec<(Key, Arc<Star>)>>;

fn cache() -> &'static Cache {
    static C: std::sync::OnceLock<Cache> = std::sync::OnceLock::new();
    C.get_or_init(|| Mutex::new(Vec::new()))
}

/// The starburst of an aperture with `blades` blades (0 or < 3 = round), `roundness` 0–100,
/// `irregular` 0–100 (dust and nicks), varied by `seed`, on an `n × n` grid ([`grid_for`]).
pub(crate) fn star(blades: u32, roundness: f32, irregular: f32, seed: u32, n: usize) -> Arc<Star> {
    let n = n.next_power_of_two().clamp(MIN_N, MAX_N);
    let key = (blades.min(16), roundness.clamp(0.0, 100.0).round() as u32, irregular.clamp(0.0, 100.0).round() as u32, seed % 1000, n);
    if let Some(s) = cache().lock().unwrap_or_else(PoisonError::into_inner).iter().find(|(k, _)| *k == key).map(|(_, s)| s.clone()) {
        return s;
    }
    let s = Arc::new(build(key.0, key.1 as f32, key.2 as f32, key.3, n));
    let mut c = cache().lock().unwrap_or_else(PoisonError::into_inner);
    c.push((key, s.clone()));
    // Keep at most 8 patterns and about 3 of the largest size (48 MB each) in memory.
    while c.len() > 8 || c.iter().map(|(k, _)| k.4 * k.4).sum::<usize>() > 3 * MAX_N * MAX_N {
        c.remove(0);
    }
    s
}

fn hash(i: u32) -> f32 {
    super::hash(i)
}

/// The aperture: 1 inside, 0 outside, antialiased.
fn aperture(blades: u32, roundness: f32, irregular: f32, seed: u32, n: usize) -> Vec<f32> {
    let c = n as f32 / 2.0;
    let r0 = n as f32 / 8.0;
    // Specks keep their size relative to the aperture on any grid.
    let k = n as f32 / MIN_N as f32;
    let round = roundness / 100.0;
    let irr = irregular / 100.0;
    // Dust specks on the blades/glass: (x, y, radius).
    let specks: Vec<(f32, f32, f32)> = (0..(irr * 40.0) as u32)
        .map(|i| {
            let a = hash(seed * 977 + i * 3) * std::f32::consts::TAU;
            let d = hash(seed * 977 + i * 3 + 1).sqrt() * r0;
            (c + a.cos() * d, c + a.sin() * d, (0.4 + 1.2 * hash(seed * 977 + i * 3 + 2)) * k)
        })
        .collect();
    let mut m = vec![0.0f32; n * n];
    crate::par::chunks_mut(&mut m, n, true, |y, row| {
        for (x, p) in row.iter_mut().enumerate() {
            let (dx, dy) = (x as f32 + 0.5 - c, y as f32 + 0.5 - c);
            let r = dx.hypot(dy);
            let phi = dy.atan2(dx);
            let poly = if blades >= 3 {
                let seg = std::f32::consts::TAU / blades as f32;
                let a = phi.rem_euclid(seg) - seg * 0.5;
                r * a.cos() / (seg * 0.5).cos()
            } else {
                r
            };
            let mut d = poly + (r - poly) * round;
            // Nicked, uneven edges.
            if irr > 0.0 {
                let w = (phi * 7.0 + seed as f32).sin() * 0.5 + (phi * 23.0 + seed as f32 * 1.7).sin() * 0.3;
                d *= 1.0 + irr * 0.04 * w;
            }
            let mut v = (r0 - d + 0.5).clamp(0.0, 1.0);
            for &(sx, sy, sr) in &specks {
                let e = (x as f32 + 0.5 - sx).hypot(y as f32 + 0.5 - sy);
                if e < sr + 1.0 {
                    v *= (e - sr).clamp(0.0, 1.0);
                }
            }
            *p = v;
        }
    });
    m
}

/// A wavelength (nm) as a rough linear RGB weight.
fn spectrum(lambda: f32) -> [f32; 3] {
    let g = |mu: f32, s: f32| (-((lambda - mu) / s).powi(2)).exp();
    [g(600.0, 45.0) + 0.3 * g(430.0, 25.0), g(545.0, 45.0), g(450.0, 35.0)]
}

fn build(blades: u32, roundness: f32, irregular: f32, seed: u32, n: usize) -> Star {
    let mask = aperture(blades, roundness, irregular, seed, n);
    let mut planner = FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(n);
    let mut data: Vec<Complex<f32>> = mask.iter().map(|&v| Complex::new(v, 0.0)).collect();
    for row in data.chunks_exact_mut(n) {
        fft.process(row);
    }
    let mut col = vec![Complex::new(0.0f32, 0.0); n];
    for x in 0..n {
        for (y, c) in col.iter_mut().enumerate() {
            *c = data.get(y * n + x).copied().unwrap_or_default();
        }
        fft.process(&mut col);
        for (y, c) in col.iter().enumerate() {
            if let Some(d) = data.get_mut(y * n + x) {
                *d = *c;
            }
        }
    }
    // Power, shifted so the centre is in the middle.
    let mut power = vec![0.0f32; n * n];
    let h = n / 2;
    for y in 0..n {
        for x in 0..n {
            let v = data.get(y * n + x).map_or(0.0, |c| c.norm_sqr());
            if let Some(p) = power.get_mut(((y + h) % n) * n + (x + h) % n) {
                *p = v;
            }
        }
    }
    // Soften the fine fringes along each spike (a real sensor and the light's spread blur them).
    let peak = power.get(h * n + h).copied().unwrap_or(1.0).max(1e-12);
    for _ in 0..2 {
        let src = power.clone();
        crate::par::chunks_mut(&mut power, n, true, |y, row| {
            for (x, p) in row.iter_mut().enumerate() {
                let mut a = 0.0;
                for (ox, oy) in [(-2i32, 0i32), (-1, 0), (0, 0), (1, 0), (2, 0), (0, -2), (0, -1), (0, 1), (0, 2)] {
                    let (xi, yi) = ((x as i32 + ox).clamp(0, n as i32 - 1) as usize, (y as i32 + oy).clamp(0, n as i32 - 1) as usize);
                    a += src.get(yi * n + xi).copied().unwrap_or(0.0);
                }
                *p = a / 9.0;
            }
        });
    }

    let sample = |x: f32, y: f32| -> f32 {
        let (fx, fy) = (x + h as f32, y + h as f32);
        let (x0, y0) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - x0, fy - y0);
        let at = |xi: f32, yi: f32| {
            let (xi, yi) = (xi as isize, yi as isize);
            if xi < 0 || yi < 0 || xi >= n as isize || yi >= n as isize { 0.0 } else { power.get(yi as usize * n + xi as usize).copied().unwrap_or(0.0) }
        };
        (at(x0, y0) * (1.0 - tx) + at(x0 + 1.0, y0) * tx) * (1.0 - ty) + (at(x0, y0 + 1.0) * (1.0 - tx) + at(x0 + 1.0, y0 + 1.0) * tx) * ty
    };
    // Several wavelengths, each scaling the pattern by its length.
    let lambdas = [420.0f32, 460.0, 500.0, 540.0, 580.0, 620.0, 660.0];
    let weights: Vec<[f32; 3]> = lambdas.iter().map(|&l| spectrum(l)).collect();
    let norm: [f32; 3] = [0, 1, 2].map(|k| weights.iter().map(|w| w[k]).sum::<f32>().max(1e-6));
    let mut rgb = vec![[0.0f32; 3]; n * n];
    crate::par::chunks_mut(&mut rgb, n, true, |y, row| {
        for (x, o) in row.iter_mut().enumerate() {
            let (dx, dy) = (x as f32 - h as f32, y as f32 - h as f32);
            let mut acc = [0.0f32; 3];
            for (l, w) in lambdas.iter().zip(&weights) {
                let s = 550.0 / l;
                let p = sample(dx * s, dy * s) / peak;
                for k in 0..3 {
                    acc[k] += p * w[k] / norm[k];
                }
            }
            // Compress the huge range (the spikes fall off as a power of the distance), and leave
            // the very centre to the flare's core.
            let r = dx.hypot(dy);
            let core = ((r - 1.5) / 3.0).clamp(0.0, 1.0);
            let taper = (1.0 - r / h as f32).max(0.0).powf(1.5);
            *o = acc.map(|v| v.max(0.0).powf(0.25) * core * taper);
        }
    });
    // Take away most of the round haze at each radius (the glow draws that), so the spikes stand out.
    let mut sum = vec![0.0f32; n];
    let mut cnt = vec![0.0f32; n];
    let ring = |i: usize| ((i % n) as f32 - h as f32).hypot((i / n) as f32 - h as f32) as usize;
    for (i, c) in rgb.iter().enumerate() {
        if let (Some(s), Some(n)) = (sum.get_mut(ring(i)), cnt.get_mut(ring(i))) {
            *s += c[1];
            *n += 1.0;
        }
    }
    for (i, c) in rgb.iter_mut().enumerate() {
        let r = ring(i);
        let mean = sum.get(r).copied().unwrap_or(0.0) / cnt.get(r).copied().unwrap_or(1.0).max(1.0);
        *c = c.map(|v| (v - 0.75 * mean).max(0.0));
    }
    let top = rgb.iter().enumerate().filter(|(i, _)| ring(*i) > 8).map(|(_, c)| c[1]).fold(1e-6f32, f32::max);
    for c in &mut rgb {
        *c = c.map(|v| v / top);
    }
    Star { n, rgb: Arc::new(rgb) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn straight_blades_make_spikes_round_ones_do_not() {
        // Along a spike of a hexagon (perpendicular to an edge) the light reaches further than
        // between spikes; a round aperture is the same all round.
        let hex = build(6, 0.0, 0.0, 0, MIN_N);
        // Edge normals (the spikes) are at 30°, 90°…; 0° points at a corner.
        let along = hex.sample(60.0 * (std::f32::consts::PI / 6.0).cos(), 60.0 * (std::f32::consts::PI / 6.0).sin())[1];
        let between = hex.sample(60.0, 0.0)[1];
        assert!(along > between * 1.5, "{along} vs {between}");
        let round = build(0, 0.0, 0.0, 0, MIN_N);
        let (a, b) = (round.sample(60.0, 0.0)[1], round.sample(0.0, 60.0)[1]);
        assert!((a - b).abs() < 0.05 * a.max(b).max(1e-3));
    }
}
