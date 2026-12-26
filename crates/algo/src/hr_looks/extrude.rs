//! fork(pixel-effects): Extrude: the layer's shape pulled back into depth, so flat art looks solid
//! (UPSTREAM.md › Extrude). The front stays as it is; behind it lie the sides, either straight back
//! along an angle or shrinking toward a vanishing point. Every pixel looks back along the depth for
//! the edge its side starts at; that edge's direction shades it and its colour (or the settings')
//! paints it.
//!
//! The geometry ([`Sweep`]) is shared with the vector version (`engine/src/cmd/hr_vector_extrude.rs`),
//! so both draw the same block.

use photocraft_geom::Rect;
use photocraft_raster::{Interrupt, Surface};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use super::sprites::Prepared;
use super::{clampf, fractal_noise};
use crate::Ctx;
use crate::fxutil::{rgba, set_rgba};
use crate::image::Image;

/// Largest straight depth, pixels.
pub const MAX_DEPTH: f32 = 2000.0;
/// Distance between two looks along a ray, pixels.
const STEP: f32 = 0.75;
/// Alpha from which a pixel counts as the shape.
const SOLID: f32 = 0.5;
/// How far inside the edge From Front takes its colour, pixels.
const INSIDE: f32 = 1.5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    #[default]
    Straight,
    VanishingPoint,
}

impl Kind {
    pub fn from_name(s: &str) -> Self {
        if s == "vanishingPoint" { Kind::VanishingPoint } else { Kind::Straight }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SideColor {
    #[default]
    FromFront,
    Color,
    Gradient,
}

impl SideColor {
    pub fn from_name(s: &str) -> Self {
        match s {
            "color" => SideColor::Color,
            "gradient" => SideColor::Gradient,
            _ => SideColor::FromFront,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub kind: Kind,
    /// Straight: where the depth goes, degrees counter-clockwise from three o'clock.
    pub angle: f32,
    /// Straight: how deep, pixels.
    pub depth: f32,
    /// Vanishing point: how far toward the point the back lies, 0–100 %.
    pub point_depth: f32,
    /// The vanishing point, fractions of the bounds.
    pub point: [f32; 2],
    /// The vanishing point in document pixels, instead of `point` (the sharp zoomed-in view, whose
    /// bounds are only the part in view).
    pub point_px: Option<[f32; 2]>,
    pub side: SideColor,
    /// From Front: how much darker the sides are, 0–100 %.
    pub darken: f32,
    pub color: [f32; 3],
    /// Gradient: `(position, sRGB colour)` from the front (0) to the back (1).
    pub stops: Vec<(f32, [f32; 3])>,
    pub reverse: bool,
    /// How transparent the sides are at the back, 0–100 % (100: a long shadow that fades out).
    pub fade: f32,
    /// Where the light comes from, degrees counter-clockwise from three o'clock.
    pub light: f32,
    /// How much the light shows on the sides, 0–100 % (0: flat colour).
    pub shading: f32,
    #[serde(skip)]
    pub front: Prepared<Front>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            kind: Kind::Straight,
            angle: -45.0,
            depth: 60.0,
            point_depth: 30.0,
            point: [0.5, 1.0],
            point_px: None,
            side: SideColor::FromFront,
            darken: 38.0,
            color: [0.13, 0.15, 0.2],
            stops: Vec::new(),
            reverse: false,
            fade: 0.0,
            light: 90.0,
            shading: 100.0,
            front: Prepared(None),
        }
    }
}

/// How the front moves to the back: every point of it travels in a straight line, `t` = 0 at the
/// front and 1 at the back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sweep {
    /// By one offset, document pixels (y down).
    Along([f64; 2]),
    /// Toward `point`, by the fraction `by` (0..1) of the way.
    Toward { point: [f64; 2], by: f64 },
}

impl Sweep {
    /// Point `p` of the front, moved to depth `t`.
    pub fn at(&self, p: [f64; 2], t: f64) -> [f64; 2] {
        match self {
            Sweep::Along(d) => [p[0] + d[0] * t, p[1] + d[1] * t],
            Sweep::Toward { point, by } => [p[0] + (point[0] - p[0]) * by * t, p[1] + (point[1] - p[1]) * by * t],
        }
    }

    /// The way front point `p` travels (not normalised).
    pub fn direction(&self, p: [f64; 2]) -> [f64; 2] {
        match self {
            Sweep::Along(d) => *d,
            Sweep::Toward { point, .. } => [point[0] - p[0], point[1] - p[1]],
        }
    }

    /// Whether the back lies where the front is.
    pub fn is_flat(&self) -> bool {
        match self {
            Sweep::Along(d) => d[0].hypot(d[1]) < 0.05,
            Sweep::Toward { by, .. } => *by < 1e-4,
        }
    }
}

impl Settings {
    /// The sweep on a picture with these `bounds`.
    pub fn sweep(&self, bounds: Rect) -> Sweep {
        match self.kind {
            Kind::Straight => {
                let a = f64::from(clampf(self.angle, -3600.0, 3600.0, -45.0)).to_radians();
                let d = f64::from(clampf(self.depth, 0.0, MAX_DEPTH * 16.0, 60.0));
                Sweep::Along([a.cos() * d, -a.sin() * d])
            }
            Kind::VanishingPoint => {
                let f = |v: f32, d: f32| f64::from(clampf(v, -50.0, 50.0, d));
                let point = match self.point_px {
                    Some([x, y]) if x.is_finite() && y.is_finite() => [f64::from(x), f64::from(y)],
                    _ => [
                        f64::from(bounds.x0) + f(self.point[0], 0.5) * f64::from(bounds.width()),
                        f64::from(bounds.y0) + f(self.point[1], 1.0) * f64::from(bounds.height()),
                    ],
                };
                Sweep::Toward { point, by: (f64::from(clampf(self.point_depth, 0.0, 100.0, 30.0)) / 100.0).min(0.99) }
            }
        }
    }

    /// What the light leaves of a side whose outward normal is `n` (unit, y down): 1 when Shading
    /// is 0.
    pub fn lit(&self, n: [f32; 2]) -> f32 {
        let k = clampf(self.shading, 0.0, 100.0, 100.0) / 100.0;
        let a = clampf(self.light, -3600.0, 3600.0, 90.0).to_radians();
        let l = 0.5 + 0.5 * (n[0] * a.cos() - n[1] * a.sin());
        1.0 + k * (0.45 + 0.75 * l.clamp(0.0, 1.0) - 1.0)
    }

    /// The side colour at depth `t` where the front's edge is `front`, before the light.
    pub fn paint(&self, front: [f32; 3], t: f32) -> [f32; 3] {
        match self.side {
            SideColor::FromFront => {
                let k = 1.0 - clampf(self.darken, 0.0, 100.0, 38.0) / 100.0;
                front.map(|v| v * k)
            }
            SideColor::Color => self.color.map(|v| clampf(v, 0.0, 1.0, 0.0)),
            SideColor::Gradient if self.stops.is_empty() => {
                let v = t.clamp(0.0, 1.0);
                [if self.reverse { 1.0 - v } else { v }; 3]
            }
            SideColor::Gradient => fractal_noise::gradient(&self.stops, if self.reverse { 1.0 - t } else { t }).map(|v| clampf(v, 0.0, 1.0, 0.0)),
        }
    }

    /// How much of a side shows at depth `t`.
    pub fn cover(&self, t: f32) -> f32 {
        1.0 - clampf(self.fade, 0.0, 100.0, 0.0) / 100.0 * t.clamp(0.0, 1.0)
    }
}

/// The front, read once per run: its colour and alpha, and how far each empty pixel is from it.
#[derive(Clone)]
pub struct Front {
    rect: Rect,
    w: usize,
    h: usize,
    /// Straight sRGB and alpha, 8 bits each.
    px: Vec<[u8; 4]>,
    /// Chebyshev distance to the nearest pixel with any alpha, at most 255.
    gap: Vec<u8>,
    sweep: Sweep,
    /// Everything the front and its sides can touch.
    reach: Rect,
}

pub(crate) fn prepare(s: &Settings, surface: &Surface, bounds: Rect, ctl: &Interrupt) -> Prepared<Front> {
    let rect = surface.content_bounds();
    let sweep = s.sweep(bounds);
    let fmt = surface.format();
    if rect.is_empty() || !fmt.alpha || sweep.is_flat() {
        return Prepared(None);
    }
    let (w, h, n) = (rect.width() as usize, rect.height() as usize, fmt.channels());
    let Some(len) = w.checked_mul(h) else { return Prepared(None) };
    let mut px = vec![[0u8; 4]; len];
    const ROWS: usize = 64;
    px.par_chunks_mut(w * ROWS).enumerate().for_each(|(i, out)| {
        if ctl.cancelled() {
            return;
        }
        let y = rect.y0 + (i * ROWS) as i32;
        let data = surface.read_region(Rect::new(rect.x0, y, rect.x1, y + (out.len() / w) as i32));
        for (o, p) in out.iter_mut().zip(data.chunks_exact(n)) {
            *o = photocraft_raster::to_rgba(&fmt, p).map(|v| (clampf(v, 0.0, 1.0, 0.0) * 255.0 + 0.5) as u8);
        }
    });
    if ctl.cancelled() {
        return Prepared(None);
    }
    let gap = gaps(&px, w, h);
    Prepared(super::arc(Front { rect, w, h, px, gap, reach: reach(&sweep, rect), sweep }))
}

/// The box of `rect` and its copy at the back.
fn reach(sweep: &Sweep, rect: Rect) -> Rect {
    let mut b = [f64::from(rect.x0), f64::from(rect.y0), f64::from(rect.x1), f64::from(rect.y1)];
    for (x, y) in [(rect.x0, rect.y0), (rect.x1, rect.y0), (rect.x0, rect.y1), (rect.x1, rect.y1)] {
        let q = sweep.at([f64::from(x), f64::from(y)], 1.0);
        b = [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])];
    }
    let i = |v: f64| v.clamp(-1e9, 1e9) as i32;
    Rect::new(i(b[0].floor() - 1.0), i(b[1].floor() - 1.0), i(b[2].ceil() + 1.0), i(b[3].ceil() + 1.0))
}

/// Chebyshev distance of every pixel to the nearest one with alpha (two passes, exact).
fn gaps(px: &[[u8; 4]], w: usize, h: usize) -> Vec<u8> {
    let mut g: Vec<u8> = px.iter().map(|p| if p[3] > 0 { 0 } else { 255 }).collect();
    let near = |g: &[u8], i: usize, list: &[Option<usize>]| -> u8 {
        let own = g.get(i).copied().unwrap_or(0);
        list.iter().flatten().filter_map(|j| g.get(*j)).fold(own, |m, v| m.min(v.saturating_add(1)))
    };
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if g.get(i).copied().unwrap_or(0) == 0 {
                continue;
            }
            let (up, left, right) = (y > 0, x > 0, x + 1 < w);
            let v = near(&g, i, &[left.then(|| i - 1), up.then(|| i - w), (up && left).then(|| i - w - 1), (up && right).then(|| i + 1 - w)]);
            if let Some(o) = g.get_mut(i) {
                *o = v;
            }
        }
    }
    for y in (0..h).rev() {
        for x in (0..w).rev() {
            let i = y * w + x;
            if g.get(i).copied().unwrap_or(0) == 0 {
                continue;
            }
            let (down, left, right) = (y + 1 < h, x > 0, x + 1 < w);
            let v = near(&g, i, &[right.then_some(i + 1), down.then_some(i + w), (down && right).then_some(i + w + 1), (down && left).then(|| i + w - 1)]);
            if let Some(o) = g.get_mut(i) {
                *o = v;
            }
        }
    }
    g
}

/// The side seen at one point: its colour, how much of the point it covers (the front included)
/// and how much of it shows there (Fade).
#[derive(Clone, Copy, Debug, Default)]
struct Side {
    c: [f32; 3],
    cover: f32,
    shows: f32,
}

impl Front {
    fn px(&self, x: i64, y: i64) -> [u8; 4] {
        if x < 0 || y < 0 || x >= self.w as i64 || y >= self.h as i64 {
            return [0; 4];
        }
        self.px.get(y as usize * self.w + x as usize).copied().unwrap_or([0; 4])
    }

    /// The four pixels round document point `p` with their weights.
    fn around(&self, p: [f32; 2]) -> [([u8; 4], f32); 4] {
        let (x, y) = (p[0] - self.rect.x0 as f32 - 0.5, p[1] - self.rect.y0 as f32 - 0.5);
        let (fx, fy) = (x.floor(), y.floor());
        let (tx, ty) = (x - fx, y - fy);
        let (ix, iy) = (fx as i64, fy as i64);
        [
            (self.px(ix, iy), (1.0 - tx) * (1.0 - ty)),
            (self.px(ix + 1, iy), tx * (1.0 - ty)),
            (self.px(ix, iy + 1), (1.0 - tx) * ty),
            (self.px(ix + 1, iy + 1), tx * ty),
        ]
    }

    fn alpha(&self, p: [f32; 2]) -> f32 {
        self.around(p).iter().map(|(c, w)| f32::from(c[3]) * w).sum::<f32>() / 255.0
    }

    /// The colour at `p`, whatever its alpha; `None` where there is nothing.
    fn colour(&self, p: [f32; 2]) -> Option<[f32; 3]> {
        let (mut c, mut a) = ([0.0f32; 3], 0.0f32);
        for (q, w) in self.around(p) {
            let k = f32::from(q[3]) * w;
            a += k;
            for (o, v) in c.iter_mut().zip(q) {
                *o += f32::from(v) * k;
            }
        }
        (a > 1.0).then(|| c.map(|v| v / (a * 255.0)))
    }

    /// How far a ray at `p` can go before it can meet the shape.
    fn skip(&self, p: [f32; 2]) -> f32 {
        let (x, y) = ((p[0] - self.rect.x0 as f32).floor(), (p[1] - self.rect.y0 as f32).floor());
        if x < 0.0 || y < 0.0 || x >= self.w as f32 || y >= self.h as f32 {
            return 0.0;
        }
        // Two pixels of slack: one for the point's place in its pixel, one for the blend with the next.
        f32::from(self.gap.get(y as usize * self.w + x as usize).copied().unwrap_or(0)) - 2.0
    }

    /// The edge's outward direction at `p` (unit), from the alpha round it.
    fn normal(&self, p: [f32; 2]) -> Option<[f32; 2]> {
        let mut n = [0.0f32; 2];
        for r in [1.25f32, 2.5] {
            for (dx, dy) in [(1.0, 0.0), (0.0, 1.0), (0.7071, 0.7071), (0.7071, -0.7071f32)] {
                let d = self.alpha([p[0] - dx * r, p[1] - dy * r]) - self.alpha([p[0] + dx * r, p[1] + dy * r]);
                n[0] += d * dx;
                n[1] += d * dy;
            }
        }
        let len = n[0].hypot(n[1]);
        (len > 1e-3).then(|| [n[0] / len, n[1] / len])
    }

    /// Looks back from document point `p` along the depth for the front it is a side of.
    fn look(&self, s: &Settings, p: [f32; 2]) -> Option<Side> {
        // The ray: `u` away from the back, `len` as far as a point here can have come, `t(d)` the
        // depth of a point that came `d` pixels.
        let (u, len, reach) = match self.sweep {
            Sweep::Along(d) => {
                let l = d[0].hypot(d[1]) as f32;
                ([-(d[0] as f32) / l, -(d[1] as f32) / l], l, 0.0f32)
            }
            Sweep::Toward { point, by } => {
                let v = [p[0] - point[0] as f32, p[1] - point[1] as f32];
                let r = v[0].hypot(v[1]);
                if r < 1e-3 {
                    return None;
                }
                ([v[0] / r, v[1] / r], r * (1.0 / (1.0 - by as f32) - 1.0), r)
            }
        };
        let depth_of = |d: f32| match self.sweep {
            Sweep::Along(_) => (d / len).clamp(0.0, 1.0),
            Sweep::Toward { by, .. } => (d / (reach + d) / by as f32).clamp(0.0, 1.0),
        };
        // Only where the ray is over the front's box.
        let (mut from, mut to) = (0.0f32, len);
        for (o, d, lo, hi) in [(p[0], u[0], self.rect.x0, self.rect.x1), (p[1], u[1], self.rect.y0, self.rect.y1)] {
            let (lo, hi) = (lo as f32 - 0.5, hi as f32 + 0.5);
            if d.abs() < 1e-6 {
                if o < lo || o > hi {
                    return None;
                }
                continue;
            }
            let (a, b) = ((lo - o) / d, (hi - o) / d);
            from = from.max(a.min(b));
            to = to.min(a.max(b));
        }
        if !(from <= to) {
            return None;
        }
        let at = |d: f32| [p[0] + u[0] * d, p[1] + u[1] * d];
        let (mut d, mut most, mut most_at) = (from, 0.0f32, from);
        let mut first: Option<f32> = None;
        let mut before = 0.0f32;
        loop {
            let q = at(d);
            let a = self.alpha(q);
            if a > most {
                (most, most_at) = (a, d);
            }
            if first.is_none() && a >= SOLID {
                // Where the alpha passes the threshold between the last look and this one.
                let back = if a > before && before < SOLID && d > from { (a - SOLID) / (a - before) * STEP } else { 0.0 };
                first = Some((d - back).max(from));
            }
            before = a;
            if most >= 0.996 || d >= to {
                break;
            }
            // The last look is exactly at the end, so the back's edge is smooth.
            d = (d + self.skip(q).max(STEP)).min(to);
        }
        if most <= 0.002 {
            return None;
        }
        let hit = first.unwrap_or(most_at);
        let q = at(hit);
        // The visible sides face the depth.
        let n = self.normal(q).unwrap_or([-u[0], -u[1]]);
        let front = if s.side == SideColor::FromFront {
            self.colour([q[0] - n[0] * INSIDE, q[1] - n[1] * INSIDE]).or_else(|| self.colour(q)).or_else(|| self.colour(at(most_at))).unwrap_or([0.0; 3])
        } else {
            [0.0; 3]
        };
        let t = depth_of(hit);
        let k = s.lit(n);
        Some(Side { c: s.paint(front, t).map(|v| (v * k).clamp(0.0, 1.0)), cover: most.min(1.0), shows: s.cover(t) })
    }
}

/// Whether two neighbouring sides differ enough to need a closer look between them.
fn differs(a: &Option<Side>, b: &Option<Side>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.c.iter().zip(&b.c).any(|(x, y)| (x - y).abs() > 0.05),
        _ => false,
    }
}

pub(crate) fn kernel(s: &Settings, src: &Image, out: Rect, ctx: &Ctx) -> Vec<f32> {
    let n = src.ch;
    let mut data = super::copy_out(src, out);
    let Some(g) = s.front.0.as_deref() else { return data };
    let area = out.intersect(&g.reach);
    if n == 0 || !ctx.alpha || area.is_empty() {
        return data;
    }
    let ow = out.width() as usize;
    // One look per pixel first, with a border so the closer looks join up between tiles.
    let grown = area.inflate(1);
    let (gw, gh) = (grown.width() as usize, grown.height() as usize);
    let solid = |x: i32, y: i32| g.px(i64::from(x - g.rect.x0), i64::from(y - g.rect.y0))[3] == 255;
    let mut sides: Vec<Option<Side>> = Vec::with_capacity(gw * gh);
    for y in grown.y0..grown.y1 {
        for x in grown.x0..grown.x1 {
            sides.push(if solid(x, y) { None } else { g.look(s, [x as f32 + 0.5, y as f32 + 0.5]) });
        }
    }
    for y in area.y0..area.y1 {
        for x in area.x0..area.x1 {
            let i = (y - grown.y0) as usize * gw + (x - grown.x0) as usize;
            let Some(here) = sides.get(i).copied().flatten() else { continue };
            let next = |j: Option<usize>| j.and_then(|j| sides.get(j)).copied().flatten();
            let around = [next(i.checked_sub(1)), next(Some(i + 1)), next(i.checked_sub(gw)), next(Some(i + gw))];
            let side = if around.iter().any(|o| differs(&Some(here), o)) { closer(g, s, x, y) } else { here };
            let at = ((y - out.y0) as usize * ow + (x - out.x0) as usize) * n;
            let Some(px) = data.get_mut(at..at + n) else { continue };
            let c = rgba(ctx, px);
            let a = c[3].clamp(0.0, 1.0);
            // The side fills what the front leaves of the area both cover.
            let w = (side.cover - a).max(0.0) * side.shows;
            let sum = a + w;
            if w <= 0.0 || sum <= 1e-5 {
                continue;
            }
            let mut o = [0.0f32; 4];
            for (k, v) in o.iter_mut().take(3).enumerate() {
                *v = (c[k] * a + side.c[k] * w) / sum;
            }
            o[3] = sum.min(1.0);
            set_rgba(ctx, px, o);
        }
    }
    data
}

/// The mean of four looks inside pixel (`x`, `y`): smooth lines where two sides meet.
fn closer(g: &Front, s: &Settings, x: i32, y: i32) -> Side {
    let (mut c, mut cover, mut shows) = ([0.0f32; 3], 0.0f32, 0.0f32);
    for (dx, dy) in [(0.125, 0.375), (0.625, 0.125), (0.375, 0.875), (0.875, 0.625f32)] {
        if let Some(q) = g.look(s, [x as f32 + dx, y as f32 + dy]) {
            for (o, v) in c.iter_mut().zip(q.c) {
                *o += v * q.cover;
            }
            cover += q.cover;
            shows += q.shows * q.cover;
        }
    }
    if cover <= 1e-5 {
        return Side::default();
    }
    Side { c: c.map(|v| v / cover), cover: cover / 4.0, shows: shows / cover }
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_color::{ColorMode, PixelFormat, SampleType};

    const B: Rect = Rect { x0: 0, y0: 0, x1: 128, y1: 128 };

    /// A 32 px mid-grey square at (24, 24) on a transparent layer, extruded.
    fn run(s: &Settings) -> Vec<f32> {
        let mut surf = Surface::new(PixelFormat::new(ColorMode::Rgb, SampleType::F32, true));
        let mut px = vec![0.0f32; 128 * 128 * 4];
        for y in 24..56 {
            for x in 24..56 {
                let i = (y * 128 + x) * 4;
                px[i..i + 4].copy_from_slice(&[0.6, 0.6, 0.6, 1.0]);
            }
        }
        surf.write_region(B, &px);
        let s = Settings { front: prepare(s, &surf, B, &Interrupt::NONE), ..s.clone() };
        kernel(&s, &Image::read(&surf, B), B, &Ctx { bounds: B, mode: ColorMode::Rgb, alpha: true })
    }

    fn at(o: &[f32], x: usize, y: usize) -> [f32; 4] {
        let i = (y * 128 + x) * 4;
        [o[i], o[i + 1], o[i + 2], o[i + 3]]
    }

    #[test]
    fn a_straight_block_keeps_its_front_and_darkens_its_sides() {
        let o = run(&Settings { depth: 40.0, light: 90.0, ..Settings::default() });
        assert_eq!(at(&o, 40, 40), [0.6, 0.6, 0.6, 1.0], "front untouched");
        let (right, below) = (at(&o, 64, 52), at(&o, 52, 64));
        assert!(right[3] > 0.99 && below[3] > 0.99, "{right:?} {below:?}");
        assert!(below[0] < right[0] && right[0] < 0.6, "lit from above: the underside is darkest");
        assert_eq!(at(&o, 20, 20)[3], 0.0, "nothing on the other side");
        assert_eq!(at(&o, 95, 95)[3], 0.0, "nothing past the depth");
    }

    #[test]
    fn flat_shading_gives_every_side_one_colour() {
        let o = run(&Settings { depth: 40.0, shading: 0.0, side: SideColor::Color, color: [1.0, 0.0, 0.0], ..Settings::default() });
        assert_eq!(at(&o, 64, 52), [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(at(&o, 52, 64), [1.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn the_sides_shrink_toward_the_vanishing_point() {
        let s = Settings { kind: Kind::VanishingPoint, point: [1.0, 0.3125], point_depth: 50.0, ..Settings::default() };
        let o = run(&s);
        // The back's right edge is halfway from x = 56 to 128, and only half as tall.
        assert!(at(&o, 88, 40)[3] > 0.99);
        assert_eq!(at(&o, 95, 40)[3], 0.0);
        assert_eq!(at(&o, 88, 27)[3], 0.0, "narrower at the back");
    }

    #[test]
    fn fade_makes_the_back_transparent() {
        let o = run(&Settings { angle: 0.0, depth: 60.0, fade: 100.0, ..Settings::default() });
        let (near, far) = (at(&o, 60, 40)[3], at(&o, 110, 40)[3]);
        assert!(near > 0.85 && far < 0.2, "{near} {far}");
    }

    #[test]
    fn hostile_settings_never_panic() {
        for v in [f32::NAN, f32::INFINITY, -1e30, 1e30, 0.0] {
            for kind in [Kind::Straight, Kind::VanishingPoint] {
                let s = Settings { kind, angle: v, depth: v, point_depth: v, point: [v, v], point_px: Some([v, -v]), stops: vec![(v, [v; 3])], side: SideColor::Gradient, light: v, shading: v, fade: v, darken: v, ..Settings::default() };
                assert!(run(&s).iter().all(|p| p.is_finite()));
            }
        }
    }
}
