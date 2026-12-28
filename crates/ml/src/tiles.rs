//! fork(ai-upscale): an image enlarged in tiles, shared by AI Upscale's models (`vosr.rs`, `kandinsky.rs`):
//! cutting the tiles, fading them into each other, resizing, and the colour correction.

use crate::native::fail;
use crate::{Error, Image};

pub(crate) type Px = [f32; 3];

/// A square of RGB pixels.
pub(crate) struct Tile {
    pub side: usize,
    pub px: Vec<Px>,
}

/// How an image is cut: tiles of `side` enlarged pixels that share `overlap` with their neighbours,
/// from an image enlarged `factor` times (`side` is a multiple of `factor`).
#[derive(Clone, Copy)]
pub(crate) struct Grid {
    pub side: usize,
    pub overlap: usize,
    pub factor: usize,
}

/// One tile's place: enlarged pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Place {
    pub x: usize,
    pub y: usize,
}

impl Grid {
    /// `side` in original pixels.
    pub fn small(&self) -> usize {
        self.side / self.factor.max(1)
    }

    /// Every tile of `img`, row by row.
    pub fn places(&self, img: Image<'_>) -> Vec<Place> {
        let xs = self.starts(img.w.saturating_mul(self.factor));
        self.starts(img.h.saturating_mul(self.factor)).into_iter().flat_map(|y| xs.iter().map(move |x| Place { x: *x, y })).collect()
    }

    /// Tile positions along a side of `n` enlarged pixels: the last one ends at the edge.
    fn starts(&self, n: usize) -> Vec<usize> {
        if n <= self.side {
            return vec![0];
        }
        let last = n - self.side;
        let stride = (self.side - self.overlap.min(self.side - 1)).max(1);
        let mut v: Vec<usize> = (0..).map(|i| i * stride).take_while(|s| *s < last).collect();
        v.push(last);
        v
    }

    /// A tile's weight along one side: fades in and out over the overlap.
    fn ramp(&self, i: usize) -> f32 {
        let over = self.overlap.max(1);
        (i + 1).min(self.side.saturating_sub(i)).min(over) as f32 / over as f32
    }

    /// The tile's original pixels.
    pub fn original(&self, img: Image<'_>, at: Place) -> Tile {
        window(img, (at.x / self.factor) as isize, (at.y / self.factor) as isize, self.small())
    }

    /// The tile enlarged plainly.
    pub fn enlarged(&self, img: Image<'_>, at: Place) -> Tile {
        let (sx, sy, small) = (at.x / self.factor, at.y / self.factor, self.small());
        let around = window(img, sx as isize - MARGIN as isize, sy as isize - MARGIN as isize, small + 2 * MARGIN);
        let big = cubic(&around, (small + 2 * MARGIN) * self.factor);
        let mut px = Vec::with_capacity(self.side * self.side);
        for y in 0..self.side {
            px.extend(big.px.iter().skip((y + MARGIN * self.factor) * big.side + MARGIN * self.factor).take(self.side));
        }
        Tile { side: self.side, px }
    }

    /// Puts the tiles `make` gives together, fading them into each other, and hands the finished rows to
    /// `sink(first row, rows)` from the top. `half` hands them on at half size.
    pub fn stitch(
        &self,
        img: Image<'_>,
        half: bool,
        make: &mut dyn FnMut(Place) -> Result<Tile, Error>,
        sink: &mut dyn FnMut(usize, &[Px]),
    ) -> Result<(), Error> {
        let side = self.side;
        let (Some(w), Some(h)) = (img.w.checked_mul(self.factor), img.h.checked_mul(self.factor)) else { return Err(fail("image too large")) };
        let (xs, ys) = (self.starts(w), self.starts(h));
        // The rows the current tiles reach, as weighted sums; finished rows leave from the top.
        let wide = w.max(side);
        let mut acc = vec![[0.0f32; 4]; wide.checked_mul(side).ok_or_else(|| fail("image too large"))?];
        for (row, &y0) in ys.iter().enumerate() {
            for &x0 in &xs {
                let tile = make(Place { x: x0, y: y0 })?;
                for (y, line) in tile.px.chunks(side.max(1)).enumerate().take(side) {
                    let wy = self.ramp(y);
                    for (x, (a, p)) in acc.iter_mut().skip(y * wide + x0).zip(line).enumerate() {
                        let k = wy * self.ramp(x);
                        for c in 0..3 {
                            a[c] += p[c] * k;
                        }
                        a[3] += k;
                    }
                }
            }
            let next = ys.get(row + 1).copied().unwrap_or(y0 + side);
            let rows = next.saturating_sub(y0).min(side);
            // Past the image (one smaller than a tile) there is nothing to hand on.
            let real = rows.min(h.saturating_sub(y0));
            let mut out = Vec::with_capacity(w * real);
            for y in 0..real {
                out.extend(acc.iter().skip(y * wide).take(w).map(|a| [0, 1, 2].map(|c| if a[3] > 0.0 { a[c] / a[3] } else { 0.0 })));
            }
            if half {
                sink(y0 / 2, &halved(&out, w, real));
            } else {
                sink(y0, &out);
            }
            acc.drain(..rows * wide);
            acc.resize(wide * side, [0.0; 4]);
        }
        Ok(())
    }
}

/// Original pixels read around a tile, so its enlarged edges match its neighbours'.
const MARGIN: usize = 4;

/// `side × side` pixels of `img` from (`x0`, `y0`); past the image its edge repeats.
fn window(img: Image<'_>, x0: isize, y0: isize, side: usize) -> Tile {
    let clamp = |v: isize, n: usize| v.clamp(0, n.saturating_sub(1) as isize) as usize;
    let mut px = Vec::with_capacity(side * side);
    for y in 0..side {
        let sy = clamp(y0 + y as isize, img.h) * img.w;
        px.extend((0..side).map(|x| img.px.get(sy + clamp(x0 + x as isize, img.w)).map_or([0.0; 3], |p| p.map(|v| v.clamp(0.0, 1.0)))));
    }
    Tile { side, px }
}

/// Bicubic resize of a square (Catmull-Rom; widened when it shrinks, so nothing aliases).
pub(crate) fn cubic(t: &Tile, side: usize) -> Tile {
    let ratio = t.side as f32 / side.max(1) as f32;
    let wide = ratio.max(1.0);
    let taps: Vec<(usize, Vec<f32>)> = (0..side)
        .map(|i| {
            let at = (i as f32 + 0.5) * ratio;
            let lo = (at - 2.0 * wide).floor().max(0.0) as usize;
            let hi = ((at + 2.0 * wide).ceil() as usize).min(t.side);
            let mut k: Vec<f32> = (lo..hi).map(|j| keys((j as f32 + 0.5 - at) / wide)).collect();
            let sum: f32 = k.iter().sum();
            if sum.abs() > 1e-6 {
                k.iter_mut().for_each(|v| *v /= sum);
            }
            (lo, k)
        })
        .collect();
    let mix = |src: &mut dyn Iterator<Item = &Px>, k: &[f32]| {
        let mut s = [0.0f32; 3];
        for (p, k) in src.zip(k) {
            for c in 0..3 {
                s[c] += p[c] * k;
            }
        }
        s
    };
    let mut mid = Vec::with_capacity(side * t.side);
    for row in t.px.chunks(t.side.max(1)) {
        mid.extend(taps.iter().map(|(lo, k)| mix(&mut row.iter().skip(*lo), k)));
    }
    let mut px = vec![[0.0f32; 3]; side * side];
    for ((lo, k), out) in taps.iter().zip(px.chunks_mut(side.max(1))) {
        for (j, k) in k.iter().enumerate() {
            for (o, p) in out.iter_mut().zip(mid.iter().skip((lo + j) * side)) {
                for c in 0..3 {
                    o[c] += p[c] * k;
                }
            }
        }
    }
    Tile { side, px }
}

fn keys(x: f32) -> f32 {
    let x = x.abs();
    if x < 1.0 {
        (1.5 * x - 2.5) * x * x + 1.0
    } else if x < 2.0 {
        ((-0.5 * x + 2.5) * x - 4.0) * x + 2.0
    } else {
        0.0
    }
}

/// Rows of `w` pixels at half size (each pixel the mean of four).
fn halved(px: &[Px], w: usize, h: usize) -> Vec<Px> {
    let (ow, oh) = (w / 2, h / 2);
    let mut out = Vec::with_capacity(ow * oh);
    for y in 0..oh {
        for x in 0..ow {
            let at = |dx: usize, dy: usize| px.get((2 * y + dy) * w + 2 * x + dx).copied().unwrap_or([0.0; 3]);
            let (a, b, c, d) = (at(0, 0), at(1, 0), at(0, 1), at(1, 1));
            out.push([0, 1, 2].map(|k| (a[k] + b[k] + c[k] + d[k]) / 4.0));
        }
    }
    out
}

/// `a − b`, pixel by pixel.
pub(crate) fn minus(a: &Tile, b: &Tile) -> Tile {
    Tile { side: a.side, px: a.px.iter().zip(&b.px).map(|(a, b)| [a[0] - b[0], a[1] - b[1], a[2] - b[2]]).collect() }
}

pub(crate) fn add(t: &mut Tile, d: &Tile, k: f32) {
    for (o, d) in t.px.iter_mut().zip(&d.px) {
        for c in 0..3 {
            o[c] += d[c] * k;
        }
    }
}

/// Radius (sigma) of the colour correction, in enlarged pixels.
const COLOUR: f32 = 5.0;

/// Gives `tile` the colours of `up`, the same tile enlarged plainly: everything wider than a few
/// pixels comes from the original.
pub(crate) fn match_colours(tile: &mut Tile, up: &Tile) {
    let drift = minus(up, tile);
    add(tile, &blurred(&drift, COLOUR), 1.0);
}

/// Gaussian blur, mirrored at the edges.
fn blurred(t: &Tile, sigma: f32) -> Tile {
    let r = (sigma * 4.0).ceil() as usize;
    let mut k: Vec<f32> = (0..=2 * r).map(|i| (-0.5 * ((i as f32 - r as f32) / sigma).powi(2)).exp()).collect();
    let sum: f32 = k.iter().sum();
    k.iter_mut().for_each(|v| *v /= sum);
    let s = t.side;
    let mirror = |v: isize| -> usize {
        let last = s.saturating_sub(1) as isize;
        let v = if v < 0 { -v } else { v };
        (if v > last { 2 * last - v } else { v }).clamp(0, last) as usize
    };
    let mut mid = Vec::with_capacity(s * s);
    let mut line = Vec::with_capacity(s + 2 * r);
    for row in t.px.chunks(s.max(1)) {
        line.clear();
        line.extend((0..s + 2 * r).map(|i| row.get(mirror(i as isize - r as isize)).copied().unwrap_or([0.0; 3])));
        mid.extend(line.windows(2 * r + 1).map(|w| {
            let mut o = [0.0f32; 3];
            for (p, k) in w.iter().zip(&k) {
                for c in 0..3 {
                    o[c] += p[c] * k;
                }
            }
            o
        }));
    }
    let mut px = vec![[0.0f32; 3]; s * s];
    for (y, out) in px.chunks_mut(s.max(1)).enumerate() {
        for (i, k) in k.iter().enumerate() {
            let from = mirror(y as isize + i as isize - r as isize) * s;
            for (o, p) in out.iter_mut().zip(mid.iter().skip(from)) {
                for c in 0..3 {
                    o[c] += p[c] * k;
                }
            }
        }
    }
    Tile { side: s, px }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GRID: Grid = Grid { side: 64, overlap: 16, factor: 4 };

    fn picture(w: usize, h: usize) -> Vec<Px> {
        (0..w * h).map(|i| [(i % w) as f32 / w as f32, (i / w) as f32 / h as f32, 0.5 + 0.3 * ((i % w) as f32 * 0.7).sin()]).collect()
    }

    /// Tiles that are only enlarged plainly must give the whole image enlarged plainly: no seams,
    /// no gaps, no shifted rows, at any size.
    #[test]
    fn tiles_join_into_the_whole_image() {
        for (w, h) in [(5, 7), (16, 16), (17, 40), (61, 33)] {
            let px = picture(w, h);
            let img = Image { w, h, px: &px };
            let mut out: Vec<Px> = Vec::new();
            GRID.stitch(img, false, &mut |at| Ok(GRID.enlarged(img, at)), &mut |y, rows| {
                assert_eq!(y * w * 4, out.len(), "bands follow each other");
                out.extend_from_slice(rows);
            })
            .unwrap();
            assert_eq!(out.len(), w * h * 16, "{w} x {h}");
            // The same picture in one tile.
            let side = w.max(h) + 3;
            let one = Grid { side: side * 4, overlap: 0, factor: 4 };
            let whole = one.enlarged(img, Place { x: 0, y: 0 });
            for y in 0..h * 4 {
                for x in 0..w * 4 {
                    let (a, b) = (out[y * w * 4 + x], whole.px[y * whole.side + x]);
                    assert!((0..3).all(|c| (a[c] - b[c]).abs() < 1e-4), "{w} x {h} at {x}, {y}: {a:?} {b:?}");
                }
            }
        }
    }

    #[test]
    fn half_size_has_every_row() {
        let px = picture(61, 33);
        let img = Image { w: 61, h: 33, px: &px };
        let mut rows = 0;
        GRID.stitch(img, true, &mut |at| Ok(GRID.enlarged(img, at)), &mut |y, r| {
            assert_eq!(y, rows);
            rows += r.len() / 122;
        })
        .unwrap();
        assert_eq!(rows, 66);
    }

    #[test]
    fn colours_come_from_the_original() {
        let up = Tile { side: 64, px: vec![[0.5, 0.4, 0.3]; 64 * 64] };
        let mut t = Tile { side: 64, px: (0..64 * 64).map(|i| if i % 2 == 0 { [0.8, 0.8, 0.8] } else { [0.6, 0.6, 0.6] }).collect() };
        match_colours(&mut t, &up);
        let mean = |c: usize| t.px.iter().map(|p| p[c]).sum::<f32>() / 4096.0;
        assert!((mean(0) - 0.5).abs() < 0.01 && (mean(2) - 0.3).abs() < 0.01);
        assert!((t.px[2080][0] - t.px[2081][0]).abs() > 0.15, "detail stays");
    }
}
