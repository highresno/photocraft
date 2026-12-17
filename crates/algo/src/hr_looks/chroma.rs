//! fork(pixel-effects): Chromatic Aberration: the colour fringes of a real lens (Lens: the colours drift apart
//! more and more away from the optical centre) or a straight RGB split (Straight: one shift in one
//! direction, the music video look). Spectrum spreads a rainbow instead of two hard copies.

use photocraft_geom::Rect;
use serde::{Deserialize, Serialize};

use super::clampf;
use super::kit::{bilinear, each};
use crate::Ctx;
use crate::image::Image;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    #[default]
    Lens,
    Straight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Fringe {
    #[default]
    RedCyan,
    BlueYellow,
    GreenMagenta,
    Spectrum,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub kind: Kind,
    pub fringe: Fringe,
    /// How far the colours move apart, in pixels (at the corners for Lens).
    pub distance: f32,
    /// Straight's direction, degrees.
    pub angle: f32,
    /// Lens's optical centre, fractions of the bounds.
    pub center_x: f32,
    pub center_y: f32,
    /// Lens: 0 = the shift grows evenly from the centre, 100 = only the far edges fringe.
    pub falloff: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { kind: Kind::Lens, fringe: Fringe::RedCyan, distance: 8.0, angle: 0.0, center_x: 0.5, center_y: 0.5, falloff: 50.0 }
    }
}

impl Settings {
    fn dist(&self) -> f32 {
        clampf(self.distance, 0.0, 200.0, 8.0)
    }

    pub(crate) fn reach(&self) -> f32 {
        self.dist() * 1.6 + 2.0
    }
}

/// Per-channel weight of a spectrum sample at `t` (-1..1): red at +1, green at 0, blue at -1.
fn spectrum(t: f32) -> [f32; 3] {
    let bump = |c: f32| (1.0 - ((t - c) / 1.0).abs()).max(0.0);
    [bump(1.0), bump(0.0), bump(-1.0)]
}

pub(crate) fn kernel(s: &Settings, src: &Image, out: Rect, ctx: &Ctx) -> Vec<f32> {
    let dist = s.dist();
    if dist <= 0.0 {
        return super::copy_out(src, out);
    }
    let b = ctx.bounds;
    let (cx, cy) = (b.x0 as f32 + clampf(s.center_x, -4.0, 5.0, 0.5) * b.width() as f32, b.y0 as f32 + clampf(s.center_y, -4.0, 5.0, 0.5) * b.height() as f32);
    let half_diag = ((b.width() as f32).hypot(b.height() as f32) / 2.0).max(1.0);
    let power = 1.0 + clampf(s.falloff, 0.0, 100.0, 50.0) / 100.0 * 2.0;
    let (sa, ca) = clampf(s.angle, -360.0, 360.0, 0.0).to_radians().sin_cos();
    // The colours' offsets as multiples of the shift (red, green, blue).
    let offsets: [f32; 3] = match s.fringe {
        Fringe::RedCyan | Fringe::Spectrum => [1.0, -0.5, -0.5],
        Fringe::BlueYellow => [-0.5, -0.5, 1.0],
        Fringe::GreenMagenta => [-0.5, 1.0, -0.5],
    };
    each(src, out, ctx, |x, y, c0| {
        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
        let (dx, dy) = match s.kind {
            Kind::Straight => (ca * dist, -sa * dist),
            Kind::Lens => {
                let (vx, vy) = (px - cx, py - cy);
                let r = (vx.hypot(vy) / half_diag).min(1.5);
                let k = r.powf(power) * dist / (r * half_diag).max(1e-3);
                (vx * k, vy * k)
            }
        };
        if dx.abs() < 1e-3 && dy.abs() < 1e-3 {
            return c0;
        }
        let mut acc = [0.0f32; 3];
        let mut alpha = 0.0f32;
        if s.fringe == Fringe::Spectrum {
            const STEPS: usize = 9;
            let mut wsum = [0.0f32; 3];
            for i in 0..STEPS {
                let t = i as f32 / (STEPS - 1) as f32 * 2.0 - 1.0;
                let c = bilinear(src, ctx, px + dx * t, py + dy * t);
                let w = spectrum(t);
                for k in 0..3 {
                    acc[k] += c[k] * c[3] * w[k];
                    wsum[k] += w[k];
                }
                alpha = alpha.max(c[3]);
            }
            for k in 0..3 {
                acc[k] /= wsum[k].max(1e-6);
            }
        } else {
            for k in 0..3 {
                let c = bilinear(src, ctx, px + dx * offsets[k], py + dy * offsets[k]);
                acc[k] = c[k] * c[3];
                alpha = alpha.max(c[3]);
            }
        }
        if alpha <= 1e-6 {
            return [0.0; 4];
        }
        [acc[0] / alpha, acc[1] / alpha, acc[2] / alpha, alpha]
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_color::ColorMode;

    #[test]
    fn a_white_bar_gets_coloured_edges_and_keeps_its_middle() {
        let b = Rect::new(0, 0, 40, 8);
        let mut src = Image::new(b, 3);
        for y in 0..8 {
            for x in 15..25 {
                let i = (y * 40 + x) * 3;
                src.data[i..i + 3].fill(1.0);
            }
        }
        let ctx = Ctx { bounds: b, mode: ColorMode::Rgb, alpha: false };
        let s = Settings { kind: Kind::Straight, distance: 3.0, ..Settings::default() };
        let o = kernel(&s, &src, b, &ctx);
        let px = |x: usize| [o[(4 * 40 + x) * 3], o[(4 * 40 + x) * 3 + 1], o[(4 * 40 + x) * 3 + 2]];
        assert!(px(20).iter().all(|v| *v > 0.99), "middle stays white: {:?}", px(20));
        let fringed = (10..30).any(|x| {
            let p = px(x);
            (p[0] - p[1]).abs() > 0.5
        });
        assert!(fringed, "the edges split into colours");
    }
}
