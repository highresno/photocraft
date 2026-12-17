//! fork(pixel-effects): what Light Leak, Bokeh and Dust share (UPSTREAM.md › Light Leak, Bokeh and Dust):
//! a small soft copy of the picture under the effect (its colours tint the light, its bright parts
//! can place the light), the area a cloud of bokeh or dust gathers in, the light marks themselves
//! (discs with any number of blades, hairs) and how the light is screened over the picture.
//!
//! Everything is placed once per run in `prepare` (positions from the seed, so a seed always gives
//! the same picture, and the drift value moves every mark along its own path for animation); the
//! tiles then only draw the marks that reach them.

use std::sync::Arc;

use photocraft_geom::Rect;
use photocraft_raster::Surface;

use super::{clampf, guide};
use crate::Ctx;
use crate::fxutil::{rgba, set_rgba, smoothstep};
use crate::image::Image;
use crate::noise::hash01;

/// The scene's longer side, in samples.
const SIDE: usize = 160;
/// Most marks one effect draws.
pub(crate) const MAX_MARKS: usize = 6000;

/// Data worked out once per run and carried in the params (not saved, not compared).
#[derive(Clone)]
pub struct Prepared<T>(pub Option<Arc<T>>);

impl<T> Default for Prepared<T> {
    fn default() -> Self {
        Prepared(None)
    }
}

impl<T> PartialEq for Prepared<T> {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl<T> std::fmt::Debug for Prepared<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_some() { "Prepared(..)" } else { "Prepared(None)" })
    }
}

/// The picture under the effect, small and softened: premultiplied r, g, b, alpha and luma planes.
pub(crate) struct Scene {
    rect: Rect,
    step: f32,
    w: usize,
    h: usize,
    planes: Vec<Vec<f32>>,
}

pub(crate) fn scene(surface: &Surface, bounds: Rect) -> Scene {
    let (px, w, h, step) = guide::read(surface, bounds, SIDE);
    let n = w * h;
    if n == 0 || px.len() < n {
        return Scene { rect: bounds, step: 1.0, w: 0, h: 0, planes: Vec::new() };
    }
    let plane = |f: &dyn Fn(&[f32; 4]) -> f32| guide::blur(&px.iter().take(n).map(f).collect::<Vec<_>>(), w, h, 1.5);
    let planes = vec![
        plane(&|p| p[0] * p[3]),
        plane(&|p| p[1] * p[3]),
        plane(&|p| p[2] * p[3]),
        plane(&|p| p[3]),
        // Luma unsoftened: bright points stay points.
        px.iter().take(n).map(|p| (0.299 * p[0] + 0.587 * p[1] + 0.114 * p[2]) * p[3]).collect(),
    ];
    Scene { rect: bounds, step: step as f32, w, h, planes }
}

impl Scene {
    fn at(&self, plane: usize, x: f32, y: f32) -> f32 {
        let Some(p) = self.planes.get(plane) else { return 0.0 };
        guide::sample_plane(p, self.w, self.h, (x - self.rect.x0 as f32) / self.step - 0.5, (y - self.rect.y0 as f32) / self.step - 0.5)
    }

    /// The picture's colour at document point `(x, y)` as a light colour (soft, never black);
    /// `None` where the picture is empty.
    fn hue(&self, x: f32, y: f32) -> Option<[f32; 3]> {
        let a = self.at(3, x, y);
        if a < 0.05 {
            return None;
        }
        let c = [self.at(0, x, y) / a, self.at(1, x, y) / a, self.at(2, x, y) / a];
        let m = c.iter().copied().fold(0.0f32, f32::max);
        if m <= 1e-4 {
            return Some([1.0; 3]);
        }
        Some(c.map(|v| 0.35 + 0.65 * (v / m).clamp(0.0, 1.0)))
    }

    /// The colour a light at `(x, y)` takes: `tint` mixed toward the picture's colour by `image`
    /// (0–1).
    pub(crate) fn light_color(&self, x: f32, y: f32, tint: [f32; 3], image: f32) -> [f32; 3] {
        let tint = tint.map(|v| clampf(v, 0.0, 1.0, 1.0));
        let Some(h) = self.hue(x, y) else { return tint };
        let k = image.clamp(0.0, 1.0);
        std::array::from_fn(|i| tint[i] * (1.0 - k) + h[i] * tint[i].max(0.35) * k)
    }
}

/// Where a cloud of marks gathers: a circle round a centre (fractions of the bounds) whose radius
/// is `spread` % of half the diagonal; 100 % = everywhere.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Area {
    pub center_x: f32,
    pub center_y: f32,
    pub spread: f32,
}

impl Area {
    fn everywhere(&self) -> bool {
        clampf(self.spread, 0.0, 100.0, 100.0) >= 99.5
    }

    fn center(&self, b: Rect) -> (f32, f32) {
        (b.x0 as f32 + clampf(self.center_x, -4.0, 5.0, 0.5) * b.width() as f32, b.y0 as f32 + clampf(self.center_y, -4.0, 5.0, 0.5) * b.height() as f32)
    }

    fn radius(&self, b: Rect) -> f32 {
        let diag = ((b.width() as f32).powi(2) + (b.height() as f32).powi(2)).sqrt();
        (clampf(self.spread, 0.0, 100.0, 100.0) / 100.0 * diag * 0.5).max(1.0)
    }

    /// How strongly the area holds point `(x, y)`: 1 inside, fading out at its rim.
    pub(crate) fn weight(&self, b: Rect, x: f32, y: f32) -> f32 {
        if self.everywhere() {
            return 1.0;
        }
        let (cx, cy) = self.center(b);
        let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() / self.radius(b);
        1.0 - smoothstep(0.55, 1.0, d)
    }

    /// A random point of the area from two random numbers 0–1.
    fn place(&self, b: Rect, u: f32, v: f32) -> (f32, f32) {
        if self.everywhere() {
            return (b.x0 as f32 + u * b.width() as f32, b.y0 as f32 + v * b.height() as f32);
        }
        let (cx, cy) = self.center(b);
        let (r, a) = (self.radius(b) * u.sqrt(), v * std::f32::consts::TAU);
        (cx + r * a.cos(), cy + r * a.sin())
    }
}

/// Where marks come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    /// Spread at random over the area.
    #[default]
    Scatter,
    /// Where the picture is bright (above the threshold), like real out-of-focus light.
    BrightAreas,
}

/// One place for a mark: where, how strongly the area and the picture hold it (0–1), and the
/// picture's brightness there.
pub(crate) struct Spot {
    pub x: f32,
    pub y: f32,
    pub weight: f32,
}

/// Random number 0–1 for mark `i`, stream `k`.
pub(crate) fn rnd(seed: u32, i: usize, k: u32) -> f32 {
    hash01(i as i32, (i >> 31) as i32, k, seed)
}

/// `count` spots for marks: scattered over `area`, or picked where the picture is brighter than
/// `threshold` (0–100), brighter places more often. `drift` (any number; keyed for animation)
/// moves each spot along its own slow path; a scatter over the whole picture wraps round.
#[allow(clippy::too_many_arguments)]
pub(crate) fn spots(scene: &Scene, b: Rect, seed: u32, count: usize, source: Source, threshold: f32, area: Area, drift: f32) -> Vec<Spot> {
    let count = count.min(MAX_MARKS);
    let mut out = Vec::with_capacity(count);
    let diag = ((b.width() as f32).powi(2) + (b.height() as f32).powi(2)).sqrt();
    let drift = clampf(drift, -1.0e5, 1.0e5, 0.0);
    let moved = |i: usize, x: f32, y: f32| {
        if drift == 0.0 {
            return (x, y);
        }
        let a = rnd(seed, i, 11) * std::f32::consts::TAU;
        let speed = 0.4 + rnd(seed, i, 12) * 1.2;
        let d = drift / 100.0 * 0.06 * diag * speed;
        let wob = (drift * 0.08 + rnd(seed, i, 13) * 6.3).sin() * 0.004 * diag;
        (x + a.cos() * d - a.sin() * wob, y + a.sin() * d + a.cos() * wob)
    };
    match source {
        Source::Scatter => {
            let wrap = area.everywhere();
            for i in 0..count {
                let (x, y) = area.place(b, rnd(seed, i, 1), rnd(seed, i, 2));
                let (mut x, mut y) = moved(i, x, y);
                if wrap && b.width() > 0 && b.height() > 0 {
                    x = b.x0 as f32 + (x - b.x0 as f32).rem_euclid(b.width() as f32);
                    y = b.y0 as f32 + (y - b.y0 as f32).rem_euclid(b.height() as f32);
                }
                let weight = if wrap { 1.0 } else { area.weight(b, x, y) };
                out.push(Spot { x, y, weight });
            }
        }
        Source::BrightAreas => {
            let th = clampf(threshold, 0.0, 100.0, 70.0) / 100.0;
            let (w, h) = (scene.w, scene.h);
            let Some(luma) = scene.planes.get(4) else { return out };
            // Brighter places are picked more often (a running sum to search).
            let mut cdf = Vec::with_capacity(w * h);
            let mut sum = 0.0f32;
            for j in 0..h {
                for i in 0..w {
                    let l = luma.get(j * w + i).copied().unwrap_or(0.0);
                    let (x, y) = (b.x0 as f32 + (i as f32 + 0.5) * scene.step, b.y0 as f32 + (j as f32 + 0.5) * scene.step);
                    sum += ((l - th) / (1.0 - th).max(0.02)).max(0.0) * area.weight(b, x, y);
                    cdf.push(sum);
                }
            }
            if sum <= 1e-6 || w == 0 {
                return out;
            }
            for i in 0..count {
                let u = rnd(seed, i, 1) * sum;
                let k = cdf.partition_point(|c| *c < u).min(cdf.len() - 1);
                let (cx, cy) = ((k % w) as f32, (k / w) as f32);
                let x = b.x0 as f32 + (cx + rnd(seed, i, 2)) * scene.step;
                let y = b.y0 as f32 + (cy + rnd(seed, i, 3)) * scene.step;
                let lit = ((scene.at(4, x, y) - th) / (1.0 - th).max(0.02)).clamp(0.0, 1.0);
                let (x, y) = moved(i, x, y);
                out.push(Spot { x, y, weight: 0.35 + 0.65 * lit });
            }
        }
    }
    out
}

/// How a mark looks.
#[derive(Clone, Copy, Debug)]
pub enum Mark {
    /// A disc of radius `r`: round, or a polygon with `blades` sides (3 or more) turned by `rot`
    /// (radians); `edge` 0–1 brightens its rim, `soft` 0–1 blurs its edge.
    Disc { r: f32, blades: u8, rot: f32, edge: f32, soft: f32 },
    /// A thin curved hair from the mark's place through `bend` to `to` (document points).
    Hair { bend: [f32; 2], to: [f32; 2], width: f32 },
}

/// One light mark (fields private to the effects): its place, how far it reaches, its light (colour × strength) and look.
#[derive(Clone, Copy, Debug)]
pub struct Sprite {
    pub x: f32,
    pub y: f32,
    pub reach: f32,
    pub light: [f32; 3],
    pub mark: Mark,
}

impl Sprite {
    pub(crate) fn new(x: f32, y: f32, light: [f32; 3], mark: Mark) -> Self {
        let reach = match mark {
            Mark::Disc { r, .. } => r + 2.0,
            Mark::Hair { bend, to, width } => {
                let d = |p: [f32; 2]| ((p[0] - x).powi(2) + (p[1] - y).powi(2)).sqrt();
                d(bend).max(d(to)) + width * 3.0 + 2.0
            }
        };
        Sprite { x, y, reach: if reach.is_finite() { reach.min(1.0e5) } else { 0.0 }, light, mark }
    }

    /// The mark's coverage 0–1 (more at a bright rim) at document point `(px, py)`.
    fn value(&self, px: f32, py: f32) -> f32 {
        let (dx, dy) = (px - self.x, py - self.y);
        match self.mark {
            Mark::Disc { r, blades, rot, edge, soft } => {
                let d = (dx * dx + dy * dy).sqrt();
                if d > r + 1.5 {
                    return 0.0;
                }
                // A polygon's rim comes in to its apothem between the corners.
                let k = if blades >= 3 {
                    let n = f32::from(blades);
                    let seg = std::f32::consts::TAU / n;
                    let t = (dy.atan2(dx) - rot).rem_euclid(seg) - seg * 0.5;
                    (std::f32::consts::PI / n).cos() / t.cos().max(0.2)
                } else {
                    1.0
                };
                let dn = d / (r * k).max(0.3);
                let aa = (1.2 / r.max(0.3)).max(soft.clamp(0.0, 1.0) * 0.9).min(1.0);
                let cover = 1.0 - smoothstep(1.0 - aa, 1.0, dn);
                let rim = edge.clamp(0.0, 1.0) * smoothstep(0.55, 0.97, dn) * cover;
                cover * (1.0 - edge.clamp(0.0, 1.0) * 0.45) + rim * 0.9
            }
            Mark::Hair { bend, to, width } => {
                let w = width.max(0.3);
                let at = |t: f32| {
                    let u = 1.0 - t;
                    [u * u * self.x + 2.0 * u * t * bend[0] + t * t * to[0], u * u * self.y + 2.0 * u * t * bend[1] + t * t * to[1]]
                };
                let mut best = f32::MAX;
                let mut a = at(0.0);
                for s in 1..=12 {
                    let c = at(s as f32 / 12.0);
                    best = best.min(segment_distance([px, py], a, c));
                    a = c;
                }
                (-(best / w).powi(2)).exp()
            }
        }
    }
}

fn segment_distance(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (vx, vy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = vx * vx + vy * vy;
    let t = if len2 > 1e-9 { (((p[0] - a[0]) * vx + (p[1] - a[1]) * vy) / len2).clamp(0.0, 1.0) } else { 0.0 };
    ((p[0] - a[0] - vx * t).powi(2) + (p[1] - a[1] - vy * t).powi(2)).sqrt()
}

/// The light of `sprites` over tile `out`: `w × h × 3`, added up.
pub(crate) fn draw(sprites: &[Sprite], out: Rect) -> Vec<f32> {
    let (w, h) = (out.width().max(0) as usize, out.height().max(0) as usize);
    let mut buf = vec![0.0f32; w * h * 3];
    for s in sprites {
        let (x0, x1) = (((s.x - s.reach).floor() as i32).max(out.x0), ((s.x + s.reach).ceil() as i32 + 1).min(out.x1));
        let (y0, y1) = (((s.y - s.reach).floor() as i32).max(out.y0), ((s.y + s.reach).ceil() as i32 + 1).min(out.y1));
        for y in y0..y1 {
            for x in x0..x1 {
                let v = s.value(x as f32 + 0.5, y as f32 + 0.5);
                if v <= 1e-4 {
                    continue;
                }
                let i = ((y - out.y0) as usize * w + (x - out.x0) as usize) * 3;
                if let Some(px) = buf.get_mut(i..i + 3) {
                    for (p, l) in px.iter_mut().zip(s.light) {
                        *p += l * v;
                    }
                }
            }
        }
    }
    buf
}

/// `out`'s pixels from `src` with `light` (`w × h × 3`) screened over them; on empty pixels the
/// light alone shows (so it works on an empty layer above a picture).
pub(crate) fn screen_over(src: &Image, out: Rect, ctx: &Ctx, light: &[f32]) -> Vec<f32> {
    let n = src.ch;
    let mut data = super::copy_out(src, out);
    let (w, h) = (out.width().max(0) as usize, out.height().max(0) as usize);
    if n == 0 || data.len() < w * h * n || light.len() < w * h * 3 {
        return data;
    }
    for i in 0..w * h {
        let l = [light[i * 3], light[i * 3 + 1], light[i * 3 + 2]];
        if l.iter().all(|v| *v <= 1e-5) {
            continue;
        }
        if let Some(px) = data.get_mut(i * n..i * n + n) {
            let mut c = rgba(ctx, px);
            if !ctx.alpha {
                c[3] = 1.0;
            }
            // Hot light runs to white, as on film.
            let hot = l.iter().copied().fold(0.0f32, f32::max);
            let burn = smoothstep(1.0, 2.2, hot);
            let l = l.map(|v| (v + (hot - v) * burn).clamp(0.0, 1.0));
            set_rgba(ctx, px, super::rim::screen(c, l));
        }
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_octagon_is_narrower_between_its_corners_than_a_circle() {
        let oct = Sprite::new(0.0, 0.0, [1.0; 3], Mark::Disc { r: 50.0, blades: 8, rot: 0.0, edge: 0.0, soft: 0.0 });
        let disc = Sprite::new(0.0, 0.0, [1.0; 3], Mark::Disc { r: 50.0, blades: 0, rot: 0.0, edge: 0.0, soft: 0.0 });
        // Between two corners (22.5° off a corner) just inside the circle.
        let a = (22.5f32).to_radians();
        let (x, y) = (48.5 * a.cos(), 48.5 * a.sin());
        assert!(disc.value(x, y) > 0.5);
        assert!(oct.value(x, y) < 0.1);
    }

    #[test]
    fn a_small_area_keeps_its_spots_near_its_centre() {
        let b = Rect::new(0, 0, 400, 300);
        let scene = Scene { rect: b, step: 1.0, w: 0, h: 0, planes: Vec::new() };
        let area = Area { center_x: 0.25, center_y: 0.5, spread: 20.0 };
        let s = spots(&scene, b, 3, 200, Source::Scatter, 0.0, area, 0.0);
        assert_eq!(s.len(), 200);
        assert!(s.iter().all(|p| p.x < 200.0));
    }
}
