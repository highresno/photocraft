//! fork(pixel-effects): Light Leak: stray light on the picture (UPSTREAM.md › Light Leak, Bokeh and Dust).
//! Up to sixteen leaks, each placed on the image by hand with its own size, angle and look
//! (Magnus 2026-12-19: every point has its own settings):
//!
//! - **Blob**: light bouncing inside a lens or a prism: a wide soft glow round a bright crescent
//!   whose edges split into a rainbow (the Prism settings: the spectrum's strength, width and
//!   direction).
//! - **Edge**: the classic film leak: warm light burning in from the frame's edge, uneven like
//!   light through a gap in a camera back (the noise of Lens Flare's lens dirt).
//!
//! Each leak takes the picture's colour under it mixed with the tint; strong light runs to white.

use photocraft_geom::Rect;
use photocraft_raster::{Interrupt, Surface};
use serde::{Deserialize, Serialize};

use super::clampf;
use super::sprites::{self, Prepared};
use crate::Ctx;
use crate::fxutil::smoothstep;
use crate::image::Image;
use crate::noise::hash01;

/// Most leaks.
pub const MAX_LEAKS: usize = 16;

/// A leak's look.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    #[default]
    Blob,
    Edge,
}

/// One leak: its centre (fractions of the bounds), size (% of the shorter side), angle (°) and
/// its own look.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Leak {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub angle: f32,
    pub kind: Kind,
    /// 0–200.
    pub intensity: f32,
    /// 0–100: how soft the bright crescent's edges are.
    pub softness: f32,
    pub tint: [f32; 3],
    /// 0–100: how much of the picture's colour the leak takes.
    pub image_color: f32,
    pub prism: bool,
    /// 0–100 each; angle in degrees (the spectrum's direction, from the leak's own angle).
    pub prism_strength: f32,
    pub prism_width: f32,
    pub prism_angle: f32,
}

impl Default for Leak {
    fn default() -> Self {
        Leak {
            x: 0.5,
            y: 0.5,
            size: 30.0,
            angle: 0.0,
            kind: Kind::Blob,
            intensity: 100.0,
            softness: 30.0,
            tint: [1.0, 0.9, 0.78],
            image_color: 40.0,
            prism: true,
            prism_strength: 70.0,
            prism_width: 40.0,
            prism_angle: 0.0,
        }
    }
}

/// The leaks seed `seed` places where the params name no place (the default effect's three):
/// blobs spread over the picture, now and then a film burn from an edge.
pub fn layout(seed: u32) -> [Leak; MAX_LEAKS] {
    std::array::from_fn(|i| {
        let r = |k: u32| hash01(i as i32, 0, k, seed);
        // The first leak is always a blob, so the default look is the prism one.
        let kind = if i > 0 && r(5) < 0.3 { Kind::Edge } else { Kind::Blob };
        let (mut x, mut y) = (0.12 + 0.76 * r(1), 0.12 + 0.76 * r(2));
        let mut angle = r(4) * 360.0 - 180.0;
        if kind == Kind::Edge {
            // On the nearest side, shining in.
            let sides = [(x, 0.0), (1.0 - x, 180.0), (y, 90.0), (1.0 - y, -90.0)];
            let (_, a) = sides.iter().copied().fold((f32::MAX, 0.0), |m, s| if s.0 < m.0 { s } else { m });
            match a as i32 {
                0 => x = 0.0,
                180 => x = 1.0,
                90 => y = 0.0,
                _ => y = 1.0,
            }
            angle = a;
        }
        let round = |v: f32| (v * 1000.0).round() / 1000.0;
        Leak { x: round(x), y: round(y), size: (18.0 + 32.0 * r(3)).round(), angle: angle.round(), kind, ..Leak::default() }
    })
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub leaks: Vec<Leak>,
    /// Varies the film burns' unevenness.
    pub seed: u32,
    /// The leaks' colours, from the picture under them.
    #[serde(skip)]
    pub colors: Prepared<Vec<[f32; 3]>>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { leaks: layout(0).iter().take(3).copied().collect(), seed: 0, colors: Prepared::default() }
    }
}

fn center(b: Rect, l: &Leak) -> (f32, f32) {
    (b.x0 as f32 + clampf(l.x, -4.0, 5.0, 0.5) * b.width() as f32, b.y0 as f32 + clampf(l.y, -4.0, 5.0, 0.5) * b.height() as f32)
}

fn radius(b: Rect, l: &Leak) -> f32 {
    clampf(l.size, 1.0, 200.0, 30.0) / 100.0 * b.width().min(b.height()).max(1) as f32
}

pub(crate) fn prepare(s: &Settings, surface: &Surface, bounds: Rect, ctl: &Interrupt) -> Prepared<Vec<[f32; 3]>> {
    if bounds.is_empty() || ctl.cancelled() {
        return Prepared::default();
    }
    let scene = sprites::scene(surface, bounds);
    let colors = s
        .leaks
        .iter()
        .take(MAX_LEAKS)
        .map(|l| {
            let (x, y) = center(bounds, l);
            scene.light_color(x, y, l.tint, clampf(l.image_color, 0.0, 100.0, 40.0) / 100.0)
        })
        .collect();
    Prepared(Some(std::sync::Arc::new(colors)))
}

/// A soft-edged disc: 1 inside radius `r` of `(u, v)`, 0 outside, over `e` either side.
fn disc(u: f32, v: f32, r: f32, e: f32) -> f32 {
    1.0 - smoothstep(r - e, r + e, (u * u + v * v).sqrt())
}

/// The bright crescent of a blob of radius `r`, in its own frame (`u` along its angle).
fn crescent(u: f32, v: f32, r: f32, e: f32) -> f32 {
    disc(u - 0.1 * r, v, 0.42 * r, e) * (1.0 - 0.92 * disc(u - 0.34 * r, v + 0.06 * r, 0.42 * r, e * 1.2))
}

/// Seven samples across the visible spectrum, red to violet (each column sums to about 1).
const SPECTRUM: [[f32; 3]; 7] =
    [[0.36, 0.0, 0.0], [0.3, 0.1, 0.0], [0.2, 0.22, 0.0], [0.0, 0.3, 0.04], [0.0, 0.22, 0.24], [0.04, 0.1, 0.4], [0.1, 0.0, 0.32]];

/// A leak's look as the kernel uses it (0–1 amounts, radians).
struct Look {
    intensity: f32,
    soft: f32,
    prism: f32,
    width: f32,
    turn: f32,
    seed: u32,
}

/// The light (r, g, b) of `leak` at document point `(px, py)`.
fn light(leak: &Leak, c: (f32, f32), r: f32, col: [f32; 3], k: &Look, index: usize, (px, py): (f32, f32)) -> [f32; 3] {
    let a = leak.angle.to_radians();
    let (dx, dy) = (px - c.0, py - c.1);
    let (u, v) = (dx * a.cos() + dy * a.sin(), -dx * a.sin() + dy * a.cos());
    match leak.kind {
        Kind::Blob => {
            let glow = (-((u / (1.5 * r)).powi(2) + (v / r).powi(2)) * 1.6).exp() * 0.24;
            let wash = disc(u, v, 0.7 * r, 0.35 * r) * 0.12;
            let e = (0.012 + k.soft * 0.2) * r;
            let core = crescent(u, v, r, e);
            let mut white = [core; 3];
            if k.prism > 0.0 {
                // The crescent seen through a prism: each colour shifted a little along the
                // spectrum's direction, so its edges split into a rainbow.
                let (du, dv) = (k.turn.cos(), k.turn.sin());
                let mut rainbow = [0.0f32; 3];
                for (j, sp) in SPECTRUM.iter().enumerate() {
                    let o = (j as f32 / 6.0 - 0.5) * k.width * 0.5 * r;
                    let s = crescent(u - du * o, v - dv * o, r, e);
                    for ch in 0..3 {
                        rainbow[ch] += sp[ch] * s;
                    }
                }
                // Columns of SPECTRUM sum to about 1, so the middle stays white.
                white = std::array::from_fn(|ch| white[ch] * (1.0 - k.prism) + rainbow[ch] * k.prism * 1.4);
            }
            std::array::from_fn(|ch| (col[ch] * (glow + wash) + white[ch] * (0.7 + 0.3 * col[ch])) * k.intensity)
        }
        Kind::Edge => {
            let n = crate::hr_flare::dirt::fbm(u / r * 1.2 + index as f32 * 7.3, v / r * 1.2, k.seed.wrapping_add(index as u32), 3);
            let shape = (-((u / (2.0 * r)).powi(2) + (v / (0.9 * r)).powi(2)) * 1.4).exp() * (0.45 + 1.1 * n);
            std::array::from_fn(|ch| col[ch] * shape * 1.3 * k.intensity)
        }
    }
}

fn look(l: &Leak, seed: u32) -> Look {
    let pct = |v: f32, d: f32| clampf(v, 0.0, 100.0, d * 100.0) / 100.0;
    Look {
        intensity: clampf(l.intensity, 0.0, 200.0, 100.0) / 100.0,
        soft: pct(l.softness, 0.3),
        prism: if l.prism { pct(l.prism_strength, 0.7) } else { 0.0 },
        width: pct(l.prism_width, 0.4),
        turn: clampf(l.prism_angle, -360.0, 360.0, 0.0).to_radians(),
        seed,
    }
}

/// Leak `i`'s colour: from the picture under it (prepared), else its tint.
fn color(s: &Settings, i: usize) -> [f32; 3] {
    let tint = s.leaks.get(i).map_or(Leak::default().tint, |l| l.tint);
    s.colors.0.as_deref().and_then(|v| v.get(i)).copied().unwrap_or(tint).map(|v| clampf(v, 0.0, 1.0, 1.0))
}

/// fork(pixel-effects): the leaks as the graphics card draws them (UPSTREAM.md › Light and retro
/// effects › Light effects on the GPU); `light` in `hr_light_fx.wgsl` mirrors [`light`].
pub(crate) fn gpu_job(s: &Settings, b: Rect) -> (Vec<super::gpu::LeakJob>, super::gpu::LeakLook) {
    let leaks = s
        .leaks
        .iter()
        .take(MAX_LEAKS)
        .enumerate()
        .map(|(i, leak)| {
            let c = center(b, leak);
            let k = look(leak, s.seed);
            super::gpu::LeakJob {
                center: [c.0, c.1],
                radius: radius(b, leak),
                angle: leak.angle.to_radians(),
                edge: leak.kind == Kind::Edge,
                color: color(s, i),
                intensity: k.intensity,
                soft: k.soft,
                prism: k.prism,
                width: k.width,
                turn: k.turn,
            }
        })
        .collect();
    (leaks, super::gpu::LeakLook { seed: s.seed })
}

pub(crate) fn kernel(s: &Settings, src: &Image, out: Rect, ctx: &Ctx) -> Vec<f32> {
    let b = ctx.bounds;
    let (w, h) = (out.width().max(0) as usize, out.height().max(0) as usize);
    let mut buf = vec![0.0f32; w * h * 3];
    for (i, leak) in s.leaks.iter().take(MAX_LEAKS).enumerate() {
        let look = look(leak, s.seed);
        let c = center(b, leak);
        let r = radius(b, leak);
        let col = color(s, i);
        let reach = r * if leak.kind == Kind::Edge { 3.6 } else { 3.0 };
        let (x0, x1) = (((c.0 - reach).floor() as i32).max(out.x0), ((c.0 + reach).ceil() as i32).min(out.x1));
        let (y0, y1) = (((c.1 - reach).floor() as i32).max(out.y0), ((c.1 + reach).ceil() as i32).min(out.y1));
        for y in y0..y1 {
            for x in x0..x1 {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                // Faded to nothing before the edge of the box it is drawn in (no seams).
                let fade = 1.0 - smoothstep(0.65 * reach, reach, ((px - c.0).powi(2) + (py - c.1).powi(2)).sqrt());
                if fade <= 0.0 {
                    continue;
                }
                let l = light(leak, c, r, col, &look, i, (px, py)).map(|v| v * fade);
                let at = ((y - out.y0) as usize * w + (x - out.x0) as usize) * 3;
                if let Some(px) = buf.get_mut(at..at + 3) {
                    for (p, v) in px.iter_mut().zip(l) {
                        *p += v.max(0.0);
                    }
                }
            }
        }
    }
    sprites::screen_over(src, out, ctx, &buf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_color::{ColorMode, PixelFormat, SampleType};

    fn render(s: &Settings) -> (Vec<f32>, Vec<f32>) {
        let b = Rect::new(0, 0, 160, 120);
        let fmt = PixelFormat::new(ColorMode::Rgb, SampleType::F32, false);
        let mut surf = Surface::new(fmt);
        surf.write_region(b, &vec![0.08f32; 160 * 120 * 3]);
        let s = Settings { colors: prepare(s, &surf, b, &Interrupt::NONE), ..s.clone() };
        let src = Image::read(&surf, b);
        let ctx = Ctx { bounds: b, mode: ColorMode::Rgb, alpha: false };
        (kernel(&s, &src, b, &ctx), src.crop(b))
    }

    #[test]
    fn a_leak_is_brightest_round_its_centre() {
        let s = Settings { leaks: vec![Leak { x: 0.3, y: 0.4, size: 25.0, ..Leak::default() }], ..Settings::default() };
        let (o, _) = render(&s);
        let at = |x: usize, y: usize| o[(y * 160 + x) * 3 + 1];
        assert!(at(50, 48) > at(150, 110) + 0.2);
    }

    #[test]
    fn the_prism_colours_the_crescent_edges() {
        let spread = |prism: bool| {
            let leak = Leak { size: 40.0, prism, tint: [1.0; 3], image_color: 0.0, ..Leak::default() };
            let s = Settings { leaks: vec![leak], ..Settings::default() };
            let (o, _) = render(&s);
            o.chunks(3).map(|p| p[0].max(p[1]).max(p[2]) - p[0].min(p[1]).min(p[2])).fold(0.0f32, f32::max)
        };
        assert!(spread(true) > spread(false) + 0.15);
    }

    /// Each leak has its own look: a strong leak beside a faint one.
    #[test]
    fn each_leak_has_its_own_intensity() {
        let strong = Leak { x: 0.25, y: 0.5, size: 20.0, intensity: 200.0, prism: false, ..Leak::default() };
        let faint = Leak { x: 0.75, intensity: 10.0, ..strong };
        let (o, _) = render(&Settings { leaks: vec![strong, faint], ..Settings::default() });
        let at = |x: usize, y: usize| o[(y * 160 + x) * 3 + 1];
        assert!(at(40, 60) > at(120, 60) + 0.2, "{} {}", at(40, 60), at(120, 60));
    }

    #[test]
    fn every_layout_puts_edge_leaks_on_an_edge() {
        for seed in 0..50 {
            for l in layout(seed) {
                if l.kind == Kind::Edge {
                    assert!(l.x == 0.0 || l.x == 1.0 || l.y == 0.0 || l.y == 1.0, "{seed}: {l:?}");
                }
            }
        }
    }
}
