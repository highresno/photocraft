//! fork: Lens Flare with any number of flares, each placed, sized, turned and tuned on its own
//! (UPSTREAM.md › Lens Flare). Upstream's single-flare Photoshop match is `lens_flare.rs`.
//!
//! Each flare is drawn from procedural elements:
//!
//! - a hot **core** and a soft **glow** around it, tinted;
//! - **rays**: a star of thin rays of uneven length, turned by the flare's angle;
//! - a **streak**: a long thin line through the centre along the angle (Anamorphic: blue);
//! - a **halo**: a thin ring around the centre, split into colours by chromatic aberration;
//! - **ghosts**: the lens's internal reflections, discs (or the aperture's polygon) along the
//!   axis from the flare through the optical centre and beyond, as in a real lens.
//!
//! Sizes scale with the shorter side of the bounds, so the preview proxy and the full render
//! match. The light is screened onto the pixels; on transparent pixels it becomes the layer's
//! content (its alpha is the light's strength), so a flare works on an empty layer too.

use photocraft_geom::Rect;
use serde::{Deserialize, Serialize};

use crate::Ctx;
use crate::fxutil::{rgba, set_rgba};
use crate::image::Image;

/// The lens a flare imitates: its ghosts' layout, shape and colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum HrFlareLens {
    /// Zoom lens: many small round ghosts.
    #[default]
    Zoom,
    /// 35 mm prime: hexagonal ghosts (six aperture blades).
    Prime35,
    /// 105 mm prime: few large octagonal ghosts, a strong glow.
    Prime105,
    /// Anamorphic: oval ghosts and a long blue streak.
    Anamorphic,
}

impl HrFlareLens {
    pub const ALL: [HrFlareLens; 4] = [HrFlareLens::Zoom, HrFlareLens::Prime35, HrFlareLens::Prime105, HrFlareLens::Anamorphic];

    pub fn id(self) -> &'static str {
        match self {
            HrFlareLens::Zoom => "zoom",
            HrFlareLens::Prime35 => "prime35",
            HrFlareLens::Prime105 => "prime105",
            HrFlareLens::Anamorphic => "anamorphic",
        }
    }

    pub fn from_id(id: &str) -> Option<HrFlareLens> {
        HrFlareLens::ALL.into_iter().find(|l| l.id() == id)
    }

    /// The English name shown in the UI.
    pub fn label(self) -> &'static str {
        match self {
            HrFlareLens::Zoom => "Zoom",
            HrFlareLens::Prime35 => "35mm Prime",
            HrFlareLens::Prime105 => "105mm Prime",
            HrFlareLens::Anamorphic => "Anamorphic",
        }
    }

    /// Aperture polygon sides of the ghosts (0 = round).
    fn sides(self) -> u32 {
        match self {
            HrFlareLens::Zoom | HrFlareLens::Anamorphic => 0,
            HrFlareLens::Prime35 => 6,
            HrFlareLens::Prime105 => 8,
        }
    }

    /// Ghosts: (position along the axis, radius in flare units, strength, colour).
    fn ghosts(self) -> &'static [(f32, f32, f32, [f32; 3])] {
        match self {
            HrFlareLens::Zoom => &[
                (-0.25, 0.05, 0.45, [1.0, 0.85, 0.4]),
                (0.3, 0.07, 0.5, [0.45, 1.0, 0.55]),
                (0.5, 0.14, 0.3, [1.0, 0.55, 0.25]),
                (0.72, 0.04, 0.6, [0.4, 0.6, 1.0]),
                (0.95, 0.22, 0.2, [0.7, 0.45, 1.0]),
                (1.2, 0.09, 0.4, [0.3, 0.9, 0.9]),
                (1.45, 0.32, 0.14, [1.0, 0.7, 0.3]),
                (1.7, 0.06, 0.45, [1.0, 0.35, 0.3]),
                (1.95, 0.16, 0.22, [0.5, 0.8, 1.0]),
            ],
            HrFlareLens::Prime35 => &[
                (0.25, 0.1, 0.35, [0.5, 1.0, 0.6]),
                (0.6, 0.06, 0.55, [1.0, 0.6, 0.3]),
                (0.85, 0.18, 0.25, [0.55, 0.6, 1.0]),
                (1.3, 0.12, 0.35, [0.4, 1.0, 0.85]),
                (1.6, 0.26, 0.18, [1.0, 0.8, 0.35]),
                (1.9, 0.08, 0.4, [1.0, 0.4, 0.5]),
            ],
            HrFlareLens::Prime105 => &[
                (0.4, 0.2, 0.22, [1.0, 0.75, 0.4]),
                (1.1, 0.35, 0.15, [0.55, 0.7, 1.0]),
                (1.5, 0.12, 0.3, [0.6, 1.0, 0.6]),
                (1.8, 0.45, 0.1, [1.0, 0.6, 0.35]),
            ],
            HrFlareLens::Anamorphic => &[
                (0.35, 0.08, 0.35, [0.45, 0.65, 1.0]),
                (0.7, 0.14, 0.25, [0.6, 0.5, 1.0]),
                (1.2, 0.1, 0.35, [0.35, 0.8, 1.0]),
                (1.55, 0.24, 0.15, [0.5, 0.6, 1.0]),
                (1.85, 0.06, 0.4, [0.7, 0.85, 1.0]),
            ],
        }
    }

    /// The streak's colour, or `None` for the flare's tint.
    fn streak_colour(self) -> Option<[f32; 3]> {
        (self == HrFlareLens::Anamorphic).then_some([0.3, 0.55, 1.0])
    }
}

/// One flare. Amounts are 0–100 unless noted.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HrFlare {
    /// Centre, as fractions of the bounds.
    pub x: f32,
    pub y: f32,
    /// Size in %, 100 = a quarter of the bounds' shorter side (10–400).
    pub size: f32,
    /// Brightness in % (0–300).
    pub intensity: f32,
    /// Turn of the rays, streak and ghost shapes, in degrees.
    pub angle: f32,
    pub lens: HrFlareLens,
    /// Light colour, straight sRGB 0–1.
    pub tint: [f32; 3],
    pub glow: f32,
    /// Number of rays (0–48).
    pub rays: f32,
    pub ghosts: f32,
    /// Streak length.
    pub streak: f32,
    pub halo: f32,
    /// Chromatic aberration: colour fringes on the halo and ghosts.
    pub chroma: f32,
    /// Softness of ghost and halo edges, rays and streak.
    pub softness: f32,
}

impl Default for HrFlare {
    fn default() -> Self {
        HrFlare::preset(HrFlareLens::Zoom, 0.5, 0.5)
    }
}

impl HrFlare {
    /// A flare at (x, y) with the lens's look.
    pub fn preset(lens: HrFlareLens, x: f32, y: f32) -> Self {
        let base = HrFlare {
            x,
            y,
            size: 100.0,
            intensity: 100.0,
            angle: 0.0,
            lens,
            tint: [1.0, 0.94, 0.84],
            glow: 50.0,
            rays: 12.0,
            ghosts: 60.0,
            streak: 0.0,
            halo: 30.0,
            chroma: 30.0,
            softness: 50.0,
        };
        match lens {
            HrFlareLens::Zoom => base,
            HrFlareLens::Prime35 => {
                HrFlare { tint: [1.0, 0.9, 0.75], glow: 40.0, rays: 6.0, ghosts: 70.0, streak: 10.0, halo: 20.0, chroma: 40.0, softness: 30.0, ..base }
            }
            HrFlareLens::Prime105 => {
                HrFlare { tint: [1.0, 0.97, 0.9], glow: 70.0, rays: 16.0, ghosts: 35.0, streak: 20.0, halo: 50.0, chroma: 20.0, softness: 60.0, ..base }
            }
            HrFlareLens::Anamorphic => {
                HrFlare { tint: [0.78, 0.87, 1.0], glow: 45.0, rays: 0.0, ghosts: 45.0, streak: 80.0, halo: 15.0, chroma: 25.0, softness: 50.0, ..base }
            }
        }
    }

    /// Finite and in range. Positions may lie off the bounds (a light just outside the frame).
    pub fn clean(&self) -> Self {
        let f = |v: f32, d: f32, lo: f32, hi: f32| if v.is_finite() { v.clamp(lo, hi) } else { d };
        let d = HrFlare::preset(self.lens, 0.5, 0.5);
        HrFlare {
            x: f(self.x, 0.5, -4.0, 5.0),
            y: f(self.y, 0.5, -4.0, 5.0),
            size: f(self.size, d.size, 10.0, 400.0),
            intensity: f(self.intensity, d.intensity, 0.0, 300.0),
            angle: if self.angle.is_finite() { (self.angle + 180.0).rem_euclid(360.0) - 180.0 } else { 0.0 },
            lens: self.lens,
            tint: [f(self.tint[0], 1.0, 0.0, 1.0), f(self.tint[1], 1.0, 0.0, 1.0), f(self.tint[2], 1.0, 0.0, 1.0)],
            glow: f(self.glow, d.glow, 0.0, 100.0),
            rays: f(self.rays, d.rays, 0.0, 48.0).round(),
            ghosts: f(self.ghosts, d.ghosts, 0.0, 100.0),
            streak: f(self.streak, d.streak, 0.0, 100.0),
            halo: f(self.halo, d.halo, 0.0, 100.0),
            chroma: f(self.chroma, d.chroma, 0.0, 100.0),
            softness: f(self.softness, d.softness, 0.0, 100.0),
        }
    }
}

/// More flares than anyone places by hand; bounds the per-pixel loop.
pub const MAX_FLARES: usize = 32;

struct Ghost {
    pos: (f32, f32),
    r: f32,
    rgb: [f32; 3],
}

/// A flare in pixel units, ready to shade.
struct Prep {
    c: (f32, f32),
    u: f32,
    gain: f32,
    cos: f32,
    sin: f32,
    tint: [f32; 3],
    glow: f32,
    rays: f32,
    ray_sharp: f32,
    streak: f32,
    streak_rgb: [f32; 3],
    soft: f32,
    halo: f32,
    chroma: f32,
    sides: u32,
    aspect: f32,
    ghosts: Vec<Ghost>,
    /// Beyond this distance from the centre only the ghosts and the streak add light.
    reach: f32,
}

fn prep(fl: &HrFlare, b: Rect, optical: (f32, f32)) -> Option<Prep> {
    let fl = fl.clean();
    let (bw, bh) = (b.width() as f32, b.height() as f32);
    let c = (b.x0 as f32 + fl.x * bw, b.y0 as f32 + fl.y * bh);
    let o = (b.x0 as f32 + optical.0.clamp(-4.0, 5.0) * bw, b.y0 as f32 + optical.1.clamp(-4.0, 5.0) * bh);
    let u = bw.min(bh).max(1.0) * 0.25 * fl.size / 100.0;
    let gain = fl.intensity / 100.0;
    if gain <= 0.0 || ![c.0, c.1, o.0, o.1, u].iter().all(|v| v.is_finite()) {
        return None;
    }
    let (sin, cos) = fl.angle.to_radians().sin_cos();
    let soft = fl.softness / 100.0;
    let ghost_amount = fl.ghosts / 100.0;
    let ghosts = if ghost_amount > 0.0 {
        fl.lens
            .ghosts()
            .iter()
            .map(|&(t, r, s, rgb)| Ghost {
                pos: (c.0 + t * (o.0 - c.0), c.1 + t * (o.1 - c.1)),
                r: (r * u).max(0.5),
                // Ghosts take a little of the flare's tint, as the light they reflect.
                rgb: [0, 1, 2].map(|k| rgb[k] * (0.6 + 0.4 * fl.tint[k]) * s * ghost_amount),
            })
            .collect()
    } else {
        Vec::new()
    };
    let glow = fl.glow / 100.0;
    let rays = fl.rays;
    let halo = fl.halo / 100.0;
    let reach = u * (0.6f32).max(if rays > 0.0 { 3.2 } else { 0.0 }).max(if halo > 0.0 { 1.6 } else { 0.0 });
    Some(Prep {
        c,
        u,
        gain,
        cos,
        sin,
        tint: fl.tint,
        glow,
        rays,
        ray_sharp: 220.0 - 190.0 * soft,
        streak: fl.streak / 100.0,
        streak_rgb: fl.lens.streak_colour().unwrap_or(fl.tint),
        soft,
        halo,
        chroma: fl.chroma / 100.0,
        sides: fl.lens.sides(),
        aspect: if fl.lens == HrFlareLens::Anamorphic { 1.8 } else { 1.0 },
        ghosts,
        reach,
    })
}

/// A cheap hash of `i` to 0..1.
fn hash(i: u32) -> f32 {
    let mut h = i.wrapping_mul(0x9E37_79B1) ^ 0x85EB_CA6B;
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 0xFFFF) as f32 / 65535.0
}

/// The light (linear-ish RGB, unbounded) of flare `p` at pixel centre (x, y), added to `acc`.
fn shade(p: &Prep, x: f32, y: f32, acc: &mut [f32; 3]) {
    let (dx, dy) = (x - p.c.0, y - p.c.1);
    let d = dx.hypot(dy);
    let u = p.u;
    let add = |acc: &mut [f32; 3], rgb: [f32; 3], v: f32| {
        for k in 0..3 {
            acc[k] += rgb[k] * v * p.gain;
        }
    };
    // Glow: a bright bloom and a wide faint veil; smooth all the way out, so no edge shows.
    if p.glow > 0.0 {
        let g = (-d / (u * (0.05 + 0.18 * p.glow))).exp() * 1.4 * p.glow + (-(d / (u * (0.5 + 1.0 * p.glow))).powi(2)).exp() * 0.1 * p.glow;
        add(acc, p.tint, g);
    }
    if d < p.reach {
        // Core: a hot white centre fading into the tint.
        let core = (-(d / (0.05 * u)).powi(2)).exp();
        if core > 1e-4 {
            add(acc, [1.0, 1.0, 1.0], 3.0 * core);
        }
        if p.rays > 0.0 && d > 1e-3 {
            let theta = dy.atan2(dx) - p.sin.atan2(p.cos);
            let n = p.rays;
            let star = (theta * n * 0.5).cos().abs().powf(p.ray_sharp);
            {
                // Each ray its own length.
                let idx = ((theta.rem_euclid(std::f32::consts::TAU)) * n / std::f32::consts::TAU + 0.5).floor() as u32 % (n as u32).max(1);
                let len = u * (0.2 + 0.9 * hash(idx + 7) * hash(idx + 31));
                let fade = (-(d / len).powf(1.4)).exp();
                // Wider near the core: the star is sharper further out.
                let near = (-(d / (0.12 * u))).exp();
                let wide = (theta * n * 0.5).cos().abs().powf(p.ray_sharp * 0.15) * near;
                add(acc, p.tint, 0.7 * star * fade + 0.25 * wide);
            }
        }
        if p.halo > 0.0 {
            let r = 1.15 * u;
            let w = u * (0.025 + 0.12 * p.soft);
            let mut ring = [0.0f32; 3];
            for (k, v) in ring.iter_mut().enumerate() {
                let rk = r * (1.0 + p.chroma * 0.09 * (k as f32 - 1.0));
                *v = (-((d - rk) / w).powi(2)).exp() * 0.32 * p.halo;
            }
            for k in 0..3 {
                acc[k] += ring[k] * (0.55 + 0.45 * p.tint[k]) * p.gain;
            }
        }
    }
    if p.streak > 0.0 {
        let along = dx * p.cos + dy * p.sin;
        let perp = -dx * p.sin + dy * p.cos;
        let w = u * (0.006 + 0.02 * p.soft);
        if perp.abs() < w * 30.0 {
            let len = u * (0.3 + 7.0 * p.streak);
            let thin = (-(perp / w).powi(2)).exp() * (-along.abs() / len).exp();
            let wide = (-(perp / (w * 8.0)).powi(2)).exp() * (-along.abs() / (len * 0.45)).exp() * 0.18;
            let hot = (-(perp / (w * 0.4)).powi(2)).exp() * (-along.abs() / (len * 0.25)).exp() * 0.8;
            add(acc, p.streak_rgb, (thin + wide + hot) * 1.1 * p.streak.sqrt());
        }
    }
    if p.ghosts.is_empty() {
        return;
    }
    let edge = 0.04 + 0.5 * p.soft;
    for g in &p.ghosts {
        let (qx, qy) = (x - g.pos.0, y - g.pos.1);
        // In the ghost's own frame: turned by the angle, an anamorphic ghost stretched along it.
        let (lx, ly) = ((qx * p.cos + qy * p.sin) / p.aspect, -qx * p.sin + qy * p.cos);
        let r = lx.hypot(ly);
        if r > g.r * (1.6 + p.chroma * 0.2) {
            continue;
        }
        let shape = if p.sides >= 3 {
            let seg = std::f32::consts::TAU / p.sides as f32;
            let a = ly.atan2(lx).rem_euclid(seg) - seg * 0.5;
            (seg * 0.5).cos() / a.cos()
        } else {
            1.0
        };
        for k in 0..3 {
            let s = 1.0 + p.chroma * 0.08 * (k as f32 - 1.0);
            let t = r / (g.r * s * shape);
            let body = 1.0 - smooth((t - (1.0 - edge)) / edge.max(1e-3));
            let rim = (-((t - 1.0) / (0.05 + edge * 0.5)).powi(2)).exp() * 0.6;
            acc[k] += g.rgb[k] * (0.8 * body + rim) * p.gain;
        }
    }
}

/// 0 below 0, 1 above 1, smooth between.
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub(crate) fn render(src: &Image, out: Rect, ctx: &Ctx, flares: &[HrFlare], optical: (f32, f32)) -> Vec<f32> {
    let n = src.ch;
    let mut res = src.crop(out);
    let preps: Vec<Prep> = flares.iter().take(MAX_FLARES).filter_map(|f| prep(f, ctx.bounds, optical)).collect();
    let w = out.width() as usize;
    if preps.is_empty() || w == 0 || n == 0 {
        return res;
    }
    crate::par::chunks_mut(&mut res, w * n, true, |row, px_row| {
        let y = out.y0 as f32 + row as f32 + 0.5;
        for (i, px) in px_row.chunks_exact_mut(n).enumerate() {
            let x = out.x0 as f32 + i as f32 + 0.5;
            let mut light = [0.0f32; 3];
            for p in &preps {
                shade(p, x, y, &mut light);
            }
            // Soft clip: strong light reaches white without a hard edge.
            let a = light.map(|v| if v.is_finite() && v > 0.0 { 1.0 - (-v).exp() } else { 0.0 });
            let la = a[0].max(a[1]).max(a[2]);
            if la <= 1e-5 {
                continue;
            }
            let mut c = rgba(ctx, px);
            let alpha = if ctx.alpha { c[3].clamp(0.0, 1.0) } else { 1.0 };
            let out_a = alpha + la * (1.0 - alpha);
            for k in 0..3 {
                // Screen onto what is there; where it is transparent, the light is the colour.
                let screened = c[k] + a[k] * (1.0 - c[k]).max(0.0);
                let own = a[k] / la;
                c[k] = if out_a > 1e-6 { (screened * alpha + own * la * (1.0 - alpha)) / out_a } else { c[k] };
            }
            if ctx.alpha {
                c[3] = out_a;
            }
            set_rgba(ctx, px, c);
        }
    });
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hostile_values_clean_to_finite_ranges() {
        let f = HrFlare { x: f32::NAN, size: 1e9, intensity: -5.0, angle: f32::INFINITY, rays: 1e6, ..HrFlare::default() }.clean();
        assert!(f.x.is_finite() && f.size <= 400.0 && f.intensity >= 0.0 && f.angle.is_finite() && f.rays <= 48.0);
    }

    #[test]
    fn light_is_brightest_at_the_centre_and_ghosts_lie_on_the_axis() {
        let b = Rect::new(0, 0, 400, 300);
        let p = prep(&HrFlare::preset(HrFlareLens::Zoom, 0.2, 0.3), b, (0.5, 0.5)).unwrap();
        let at = |x: f32, y: f32| {
            let mut a = [0.0; 3];
            shade(&p, x, y, &mut a);
            a[0] + a[1] + a[2]
        };
        assert!(at(80.0, 90.0) > at(160.0, 200.0));
        // A ghost at t = 1 sits on the optical centre's side of the flare, on the line.
        let g = p.ghosts.iter().find(|g| (g.pos.0 - 80.0).abs() > 1.0).unwrap();
        let cross = (g.pos.0 - 80.0) * (150.0 - 90.0) - (g.pos.1 - 90.0) * (200.0 - 80.0);
        assert!(cross.abs() < 1e-2);
    }
}
