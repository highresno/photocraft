//! fork(masks): a mask's Expand (Properties › Density, Feather, Expand): grows (positive) or shrinks
//! (negative) the mask's shape by a number of pixels with a round edge, before its feather. Its
//! soft parts stay as they are; only the edge moves (UPSTREAM.md › Mask Expand).

/// The largest Expand in either direction, in px.
pub const MAX_EXPAND: f32 = 100.0;

/// `px` as the compositor uses it: finite and within ±[`MAX_EXPAND`].
pub fn expand_px(px: f32) -> f32 {
    if px.is_finite() { px.clamp(-MAX_EXPAND, MAX_EXPAND) } else { 0.0 }
}

/// How far an expanded mask can reach past its shape, in whole pixels.
pub fn margin(px: f32) -> i32 {
    expand_px(px).abs().ceil() as i32 + 2
}

/// Grow (`px > 0`) or shrink (`px < 0`) the shape of the `w`×`h` mask `v` (values 0..1) by `px`
/// pixels, anti-aliased. Values beyond `v` count as their nearest edge never reaches: callers
/// pass an area that already includes [`margin`].
pub fn expand(v: &mut [f32], w: usize, h: usize, px: f32) {
    let px = expand_px(px);
    if px == 0.0 || w == 0 || h == 0 || v.len() != w.saturating_mul(h) {
        return;
    }
    let grow = px > 0.0;
    // Squared distance from each pixel to the nearest pixel on the other side of the edge:
    // inside pixels when growing, outside pixels when shrinking.
    let mut d: Vec<f32> = v.iter().map(|&x| if (x >= 0.5) == grow { 0.0 } else { INF }).collect();
    distance_transform(&mut d, w, h);
    let amount = px.abs();
    for (x, d2) in v.iter_mut().zip(d) {
        let dist = d2.sqrt();
        if grow {
            // Coverage of a pixel whose centre is `dist` from the nearest inside centre, after
            // the edge (half a pixel past that centre) moved out by `amount`.
            *x = x.max((amount - dist + 1.0).clamp(0.0, 1.0));
        } else {
            *x = x.min((dist - amount).clamp(0.0, 1.0));
        }
    }
}

const INF: f32 = 1e20;

/// Exact squared Euclidean distance transform in place (Felzenszwalb & Huttenlocher, "Distance
/// Transforms of Sampled Functions", 2012): `d` holds 0 at seeds and [`INF`] elsewhere.
fn distance_transform(d: &mut [f32], w: usize, h: usize) {
    let n = w.max(h);
    let mut f = vec![0.0f32; n];
    let mut out = vec![0.0f32; n];
    let mut z = vec![0.0f32; n + 1];
    let mut idx = vec![0usize; n];
    for x in 0..w {
        for (y, v) in f.iter_mut().take(h).enumerate() {
            *v = d.get(y * w + x).copied().unwrap_or(INF);
        }
        dt_1d(&f[..h], &mut out[..h], &mut idx, &mut z);
        for (y, &v) in out.iter().take(h).enumerate() {
            if let Some(c) = d.get_mut(y * w + x) {
                *c = v;
            }
        }
    }
    for row in d.chunks_mut(w) {
        f[..w].copy_from_slice(row);
        dt_1d(&f[..w], &mut out[..w], &mut idx, &mut z);
        row.copy_from_slice(&out[..w]);
    }
}

/// One row of [`distance_transform`]: the lower envelope of parabolas rooted at `f`.
fn dt_1d(f: &[f32], out: &mut [f32], v: &mut [usize], z: &mut [f32]) {
    let n = f.len();
    if n == 0 || v.len() < n || z.len() < n + 1 || out.len() < n {
        return;
    }
    // Rows without a seed stay unreachable.
    if f.iter().all(|&x| x >= INF) {
        out.copy_from_slice(f);
        return;
    }
    let mut k = 0usize;
    // Start at the first finite sample so INF parabolas never enter the envelope.
    let first = f.iter().position(|&x| x < INF).unwrap_or(0);
    v[0] = first;
    z[0] = f32::NEG_INFINITY;
    z[1] = f32::INFINITY;
    for q in first + 1..n {
        if f[q] >= INF {
            continue;
        }
        let qf = q as f32;
        loop {
            let p = v[k];
            let pf = p as f32;
            let s = ((f[q] + qf * qf) - (f[p] + pf * pf)) / (2.0 * (qf - pf));
            if s <= z[k] && k > 0 {
                k -= 1;
                continue;
            }
            k += 1;
            v[k] = q;
            z[k] = s;
            z[k + 1] = f32::INFINITY;
            break;
        }
    }
    let mut k = 0usize;
    for (q, o) in out.iter_mut().enumerate().take(n) {
        let qf = q as f32;
        while z[k + 1] < qf {
            k += 1;
        }
        let p = v[k];
        let dp = qf - p as f32;
        *o = dp * dp + f[p];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(w: usize, x0: usize, x1: usize) -> Vec<f32> {
        (0..w * w).map(|i| if (x0..x1).contains(&(i % w)) && (x0..x1).contains(&(i / w)) { 1.0 } else { 0.0 }).collect()
    }

    fn covered(v: &[f32]) -> f32 {
        v.iter().sum()
    }

    #[test]
    fn expand_grows_and_contract_shrinks_the_shape() {
        let base = square(40, 15, 25);
        let mut grown = base.clone();
        expand(&mut grown, 40, 40, 5.0);
        let mut shrunk = base.clone();
        expand(&mut shrunk, 40, 40, -3.0);
        assert!(covered(&grown) > covered(&base) + 100.0);
        assert!(covered(&shrunk) < covered(&base) - 30.0);
        assert!(covered(&shrunk) > 0.0);
        // Growing keeps what was there; shrinking never adds.
        assert!(grown.iter().zip(&base).all(|(g, b)| g >= b));
        assert!(shrunk.iter().zip(&base).all(|(s, b)| s <= b));
    }

    #[test]
    fn hostile_amounts_and_sizes_do_not_panic() {
        let mut v = square(8, 2, 6);
        for px in [f32::NAN, f32::INFINITY, -1e9, 1e9, 0.0] {
            expand(&mut v, 8, 8, px);
        }
        expand(&mut v, 7, 8, 3.0);
        expand(&mut [], 0, 0, 3.0);
        let mut empty = vec![0.0; 16];
        expand(&mut empty, 4, 4, 2.0);
        assert!(empty.iter().all(|&x| x == 0.0));
    }
}
