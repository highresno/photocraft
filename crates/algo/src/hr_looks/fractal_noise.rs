//! fork(pixel-effects): Fractal Noise (UPSTREAM.md › Fractal Noise): After Effects-style fractal
//! noise, learned from its behaviour, not its code. Octaves ("Complexity") of lattice noise, each
//! scaled, turned and moved by the Sub Settings, summed the way the Fractal Type says, then
//! Contrast, Brightness and Overflow, and mapped through a gradient (as Gradient Map's).
//!
//! Evolution is a third noise axis (two lattice steps per revolution), so turning it morphs the
//! pattern; Cycle Evolution wraps that axis so the morph loops after whole revolutions. Every
//! value is a pure function of the document position, so tiles and partial renders agree.

use std::f32::consts::{PI, TAU};

use photocraft_geom::Rect;
use serde::{Deserialize, Serialize};

use super::{clampf, kit};
use crate::Ctx;
use crate::image::Image;

/// Most octaves (Complexity 20, After Effects' limit).
pub const MAX_COMPLEXITY: f32 = 20.0;
/// Lattice steps along the evolution axis per revolution (360°).
const STEPS_PER_REVOLUTION: f32 = 2.0;
/// Degrees each octave's lattice turns more than the one before, on top of Sub Rotation, so the
/// octaves' lattice lines don't stack into a visible grid (the creases of the turbulent types).
const LATTICE_TURN: f32 = 37.0;

/// How the octaves add up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FractalType {
    #[default]
    Basic,
    TurbulentBasic,
    TurbulentSmooth,
    TurbulentSharp,
    Dynamic,
    DynamicTwist,
    Max,
    Rocky,
    Strings,
    Smeary,
    Swirly,
    Cloudy,
}

impl FractalType {
    pub fn from_name(s: &str) -> Self {
        match s {
            "turbulentBasic" => Self::TurbulentBasic,
            "turbulentSmooth" => Self::TurbulentSmooth,
            "turbulentSharp" => Self::TurbulentSharp,
            "dynamic" => Self::Dynamic,
            "dynamicTwist" => Self::DynamicTwist,
            "max" => Self::Max,
            "rocky" => Self::Rocky,
            "strings" => Self::Strings,
            "smeary" => Self::Smeary,
            "swirly" => Self::Swirly,
            "cloudy" => Self::Cloudy,
            _ => Self::Basic,
        }
    }
}

/// How one octave is drawn between its lattice points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NoiseType {
    /// Flat cells.
    Block,
    /// Straight ramps between lattice values.
    Linear,
    /// Eased ramps (smoothstep).
    #[default]
    SoftLinear,
    /// Smooth gradient noise (quintic ease).
    Spline,
}

impl NoiseType {
    pub fn from_name(s: &str) -> Self {
        match s {
            "block" => Self::Block,
            "linear" => Self::Linear,
            "spline" => Self::Spline,
            _ => Self::SoftLinear,
        }
    }
}

/// What happens to values past black and white after Contrast and Brightness.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Overflow {
    Clip,
    #[default]
    SoftClamp,
    WrapBack,
}

impl Overflow {
    pub fn from_name(s: &str) -> Self {
        match s {
            "clip" => Self::Clip,
            "wrapBack" => Self::WrapBack,
            _ => Self::SoftClamp,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub fractal: FractalType,
    pub noise: NoiseType,
    pub invert: bool,
    /// 0–1000 %: 100 leaves the octave sum's spread as it is.
    pub contrast: f32,
    /// −200–200: added to the value, in % of black-to-white.
    pub brightness: f32,
    pub overflow: Overflow,
    /// Degrees.
    pub rotation: f32,
    /// 10–1000 %, across and down (one value when Uniform Scaling is on; the engine copies it).
    pub scale_x: f32,
    pub scale_y: f32,
    /// The noise's origin, in fractions of the reference area (0.5 = its centre).
    pub offset_x: f32,
    pub offset_y: f32,
    /// Pixels the origin has drifted (Animate's Drift).
    pub drift_px: [f32; 2],
    /// 1–20 octaves; a fraction fades the last one in.
    pub complexity: f32,
    /// 0–100 %: each octave's strength against the one before.
    pub sub_influence: f32,
    /// 10–100 %: each octave's size against the one before.
    pub sub_scaling: f32,
    /// Degrees each octave turns more than the one before.
    pub sub_rotation: f32,
    /// % of a base cell each octave moves more than the one before.
    pub sub_offset_x: f32,
    pub sub_offset_y: f32,
    /// Octaves scale about the noise's origin (on) or the area's top-left corner (off).
    pub center_subscale: bool,
    /// Degrees (any number of revolutions).
    pub evolution: f32,
    /// Loop the evolution after `cycle_revolutions` revolutions.
    pub cycle: bool,
    pub cycle_revolutions: f32,
    pub seed: u32,
    /// Gradient stops `(location 0–1, straight RGB)`, sorted; fewer than two = black to white.
    pub stops: Vec<(f32, [f32; 3])>,
    pub reverse: bool,
    pub dither: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            fractal: FractalType::Basic,
            noise: NoiseType::SoftLinear,
            invert: false,
            contrast: 100.0,
            brightness: 0.0,
            overflow: Overflow::SoftClamp,
            rotation: 0.0,
            scale_x: 100.0,
            scale_y: 100.0,
            offset_x: 0.5,
            offset_y: 0.5,
            drift_px: [0.0, 0.0],
            complexity: 6.0,
            sub_influence: 70.0,
            sub_scaling: 56.0,
            sub_rotation: 0.0,
            sub_offset_x: 0.0,
            sub_offset_y: 0.0,
            center_subscale: false,
            evolution: 0.0,
            cycle: false,
            cycle_revolutions: 1.0,
            seed: 0,
            stops: Vec::new(),
            reverse: false,
            dither: false,
        }
    }
}

/// One octave's fixed transform: noise position = `m · (p − origin) + shift`.
#[derive(Clone, Copy)]
struct Octave {
    m: [f32; 4],
    shift: [f32; 2],
    weight: f32,
    seed: u32,
}

/// Everything per run that doesn't change per pixel.
struct Plan {
    octaves: Vec<Octave>,
    origin: [f32; 2],
    /// A base cell in pixels at the chosen scale (Swirly's reach).
    cell: f32,
    z: f32,
    period: i32,
    fractal: FractalType,
    noise: NoiseType,
    norm: f32,
    gain: f32,
    lift: f32,
    invert: bool,
    overflow: Overflow,
    stops: Vec<(f32, [f32; 3])>,
    reverse: bool,
    dither: bool,
}

/// A base cell's size in pixels at Scale 100: a sixth of the area's longer side (like Clouds,
/// sized by the area, so a preview proxy draws the same pattern smaller).
fn base_cell(bounds: Rect) -> f32 {
    (bounds.width().max(bounds.height()) as f32 / 6.0).clamp(4.0, 8192.0)
}

fn rot(deg: f32) -> (f32, f32) {
    let a = clampf(deg, -1e6, 1e6, 0.0).to_radians();
    (a.cos(), a.sin())
}

fn plan(s: &Settings, bounds: Rect) -> Plan {
    let cell = base_cell(bounds);
    let sx = cell * clampf(s.scale_x, 10.0, 1000.0, 100.0) / 100.0;
    let sy = cell * clampf(s.scale_y, 10.0, 1000.0, 100.0) / 100.0;
    let origin = [
        bounds.x0 as f32 + clampf(s.offset_x, -100.0, 100.0, 0.5) * bounds.width() as f32 + clampf(s.drift_px[0], -1e7, 1e7, 0.0),
        bounds.y0 as f32 + clampf(s.offset_y, -100.0, 100.0, 0.5) * bounds.height() as f32 + clampf(s.drift_px[1], -1e7, 1e7, 0.0),
    ];
    // The area's top-left corner, from the origin.
    let corner = [bounds.x0 as f32 - origin[0], bounds.y0 as f32 - origin[1]];
    let complexity = clampf(s.complexity, 1.0, MAX_COMPLEXITY, 6.0);
    let count = complexity.ceil() as usize;
    let influence = clampf(s.sub_influence, 0.0, 100.0, 70.0) / 100.0;
    let scaling = clampf(s.sub_scaling, 10.0, 100.0, 56.0) / 100.0;
    let mut octaves = Vec::with_capacity(count);
    let (mut amp, mut zoom, mut norm) = (1.0f32, 1.0f32, 0.0f32);
    for i in 0..count {
        let k = i as f32;
        // The last octave fades in with Complexity's fraction.
        let fade = (complexity - k).clamp(0.0, 1.0);
        let weight = amp * fade;
        // Turn p − origin back by the octave's angle, then divide by its scale.
        // Block keeps its square cells upright.
        let turn = if s.noise == NoiseType::Block { 0.0 } else { LATTICE_TURN };
        let (c, sn) = rot(s.rotation + k * (clampf(s.sub_rotation, -1e5, 1e5, 0.0) + turn));
        let unit = [c / sx, sn / sx, -sn / sy, c / sy];
        let inv = 1.0 / zoom;
        let m = unit.map(|v| v * inv);
        let mut shift = [k * clampf(s.sub_offset_x, -1e5, 1e5, 0.0) / 100.0, k * clampf(s.sub_offset_y, -1e5, 1e5, 0.0) / 100.0];
        if !s.center_subscale {
            // Grow from the corner: the corner keeps its noise position in every octave.
            let at = [unit[0] * corner[0] + unit[1] * corner[1], unit[2] * corner[0] + unit[3] * corner[1]];
            shift[0] += at[0] * (1.0 - inv);
            shift[1] += at[1] * (1.0 - inv);
        }
        // Each octave its own pattern, and off the lattice so octaves don't line up.
        shift[0] += k * 17.31;
        shift[1] += k * 29.77;
        octaves.push(Octave { m, shift, weight, seed: s.seed.wrapping_add((i as u32).wrapping_mul(0x9e37_79b9)) });
        norm += weight;
        amp *= influence;
        zoom *= scaling;
    }
    let z = clampf(s.evolution, -1e7, 1e7, 0.0) / 360.0 * STEPS_PER_REVOLUTION;
    let period = if s.cycle { (clampf(s.cycle_revolutions, 1.0, 100.0, 1.0).round() * STEPS_PER_REVOLUTION) as i32 } else { 0 };
    let mut stops: Vec<(f32, [f32; 3])> = s.stops.iter().filter(|(t, c)| t.is_finite() && c.iter().all(|v| v.is_finite())).copied().collect();
    stops.sort_by(|a, b| a.0.total_cmp(&b.0));
    if stops.len() < 2 {
        stops = vec![(0.0, [0.0; 3]), (1.0, [1.0; 3])];
    }
    Plan {
        octaves,
        origin,
        cell: (sx * sy).sqrt(),
        z,
        period,
        fractal: s.fractal,
        noise: s.noise,
        norm: norm.max(1e-6),
        gain: clampf(s.contrast, 0.0, 1000.0, 100.0) / 100.0,
        lift: clampf(s.brightness, -200.0, 200.0, 0.0) / 100.0,
        invert: s.invert,
        overflow: s.overflow,
        stops,
        reverse: s.reverse,
        dither: s.dither,
    }
}

fn hash(x: i32, y: i32, z: i32, seed: u32) -> u32 {
    let mut h =
        (x as u32).wrapping_mul(0x8da6_b343) ^ (y as u32).wrapping_mul(0xd816_3841) ^ (z as u32).wrapping_mul(0xcb1a_b31f) ^ seed.wrapping_mul(0x9e37_79b9);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^= h >> 15;
    h
}

/// A lattice value in −1..1.
fn lattice(x: i32, y: i32, z: i32, seed: u32) -> f32 {
    (hash(x, y, z, seed) >> 8) as f32 / (1u32 << 23) as f32 - 1.0
}

/// The gradient dot product at a lattice corner (12 edge directions of a cube).
fn grad(x: i32, y: i32, z: i32, seed: u32, dx: f32, dy: f32, dz: f32) -> f32 {
    match hash(x, y, z, seed) % 12 {
        0 => dx + dy,
        1 => -dx + dy,
        2 => dx - dy,
        3 => -dx - dy,
        4 => dx + dz,
        5 => -dx + dz,
        6 => dx - dz,
        7 => -dx - dz,
        8 => dy + dz,
        9 => -dy + dz,
        10 => dy - dz,
        _ => -dy - dz,
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn wrap(i: i32, period: i32) -> i32 {
    if period > 0 { i.rem_euclid(period) } else { i }
}

/// One octave of noise at `(x, y, z)`, in about −1..1.
fn noise(kind: NoiseType, x: f32, y: f32, z: f32, period: i32, seed: u32) -> f32 {
    let (fx, fy, fz) = (x.floor(), y.floor(), z.floor());
    let (ix, iy) = (fx.clamp(-1e8, 1e8) as i32, fy.clamp(-1e8, 1e8) as i32);
    let iz = fz.clamp(-1e8, 1e8) as i32;
    let (tx, ty, tz) = (x - fx, y - fy, z - fz);
    let (z0, z1) = (wrap(iz, period), wrap(iz.wrapping_add(1), period));
    let soft = |t: f32| t * t * (3.0 - 2.0 * t);
    match kind {
        NoiseType::Block => lerp(lattice(ix, iy, z0, seed), lattice(ix, iy, z1, seed), soft(tz)),
        NoiseType::Linear | NoiseType::SoftLinear => {
            let e = |t: f32| if kind == NoiseType::Linear { t } else { soft(t) };
            let (sx, sy, sz) = (e(tx), e(ty), soft(tz));
            let layer = |zi: i32| {
                let top = lerp(lattice(ix, iy, zi, seed), lattice(ix + 1, iy, zi, seed), sx);
                let bot = lerp(lattice(ix, iy + 1, zi, seed), lattice(ix + 1, iy + 1, zi, seed), sx);
                lerp(top, bot, sy)
            };
            lerp(layer(z0), layer(z1), sz)
        }
        NoiseType::Spline => {
            let q = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
            let (sx, sy, sz) = (q(tx), q(ty), q(tz));
            let layer = |zi: i32, dz: f32| {
                let top = lerp(grad(ix, iy, zi, seed, tx, ty, dz), grad(ix + 1, iy, zi, seed, tx - 1.0, ty, dz), sx);
                let bot = lerp(grad(ix, iy + 1, zi, seed, tx, ty - 1.0, dz), grad(ix + 1, iy + 1, zi, seed, tx - 1.0, ty - 1.0, dz), sx);
                lerp(top, bot, sy)
            };
            // Gradient noise stays within about ±1; scaled to use it like the value noises.
            (lerp(layer(z0, tz), layer(z1, tz - 1.0), sz) * 1.4).clamp(-1.0, 1.0)
        }
    }
}

/// S-curve that reaches 0 and 1 only far out (Soft Clamp, Cloudy).
fn soft_clamp(v: f32) -> f32 {
    let d = (v - 0.5) * 2.0;
    0.5 + 0.5 * d / (1.0 + d * d).sqrt() * std::f32::consts::SQRT_2
}

/// The fractal's value at document position `(x, y)`, before Contrast (about 0..1).
fn fractal(p: &Plan, x: f32, y: f32) -> f32 {
    let (dx, dy) = (x - p.origin[0], y - p.origin[1]);
    let mut sum = 0.0f32;
    let mut most = 0.0f32;
    // Swirly: every point is pushed along a slowly turning direction of its own.
    let (mut dx, mut dy) = (dx, dy);
    if p.fractal == FractalType::Swirly
        && let Some(o) = p.octaves.first()
    {
        let (u, v) = (o.m[0] * dx + o.m[1] * dy, o.m[2] * dx + o.m[3] * dy);
        let a = noise(NoiseType::Spline, u * 0.5 + 3.1, v * 0.5 - 7.3, p.z * 0.5, p.period, o.seed ^ 0x5bd1_e995) * PI * 2.0;
        let r = noise(NoiseType::Spline, u * 0.5 - 11.7, v * 0.5 + 5.9, p.z * 0.5, p.period, o.seed ^ 0x27d4_eb2f).abs() + 0.3;
        dx += a.cos() * r * p.cell;
        dy += a.sin() * r * p.cell;
    }
    let first = p.octaves.first().map_or(1.0, |o| o.weight.max(1e-6));
    for o in &p.octaves {
        if o.weight <= 0.0 {
            continue;
        }
        let mut u = o.m[0] * dx + o.m[1] * dy + o.shift[0];
        let mut v = o.m[2] * dx + o.m[3] * dy + o.shift[1];
        let so_far = sum / p.norm;
        match p.fractal {
            FractalType::Dynamic => {
                u += so_far * 3.0;
                v -= so_far * 2.2;
            }
            FractalType::DynamicTwist => {
                // Pushed one cell along a direction the octaves so far turn.
                let a = so_far * TAU;
                u += a.cos();
                v += a.sin();
            }
            FractalType::Smeary => u += so_far * 4.0,
            _ => {}
        }
        let n = noise(p.noise, u, v, p.z, p.period, o.seed);
        let w = o.weight;
        match p.fractal {
            FractalType::TurbulentBasic => sum += n.abs() * w,
            FractalType::TurbulentSmooth => sum += n * n * w,
            FractalType::TurbulentSharp => sum += n.abs().sqrt() * w,
            FractalType::Max => most = most.max((0.5 + 0.5 * n) * (w / first).sqrt()),
            FractalType::Rocky => sum += n.signum() * n.abs().sqrt() * w,
            FractalType::Strings => sum += (1.0 - n.abs()).powi(6) * w,
            _ => sum += n * w,
        }
    }
    let m = sum / p.norm;
    match p.fractal {
        FractalType::TurbulentBasic => m * 1.7,
        FractalType::TurbulentSmooth => m * 2.6,
        FractalType::TurbulentSharp => (m - 0.25) * 1.6,
        FractalType::Max => most,
        FractalType::Rocky => 0.5 + 0.5 * m * 1.5,
        FractalType::Strings => m * 2.5,
        FractalType::Cloudy => soft_clamp(0.5 + 0.5 * m * 2.4),
        _ => 0.5 + 0.5 * m * 1.8,
    }
}

/// Invert, Contrast, Brightness and Overflow: the gradient position 0..1.
fn tone(p: &Plan, v: f32) -> f32 {
    let v = if p.invert { 1.0 - v } else { v };
    let v = (v - 0.5) * p.gain + 0.5 + p.lift;
    let v = match p.overflow {
        Overflow::Clip => v,
        Overflow::SoftClamp => soft_clamp(v),
        Overflow::WrapBack => {
            // Fold back and forth: 1.2 → 0.8, −0.2 → 0.2.
            let m = v.rem_euclid(2.0);
            if m > 1.0 { 2.0 - m } else { m }
        }
    };
    if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 }
}

/// The gradient's colour at `t` (straight ramps between stops, as Gradient Map's; the algo layer
/// can't reach the compositor's copy).
pub(crate) fn gradient(stops: &[(f32, [f32; 3])], t: f32) -> [f32; 3] {
    let Some(first) = stops.first() else { return [t; 3] };
    if t <= first.0 {
        return first.1;
    }
    for w in stops.windows(2) {
        if t <= w[1].0 {
            let k = if w[1].0 > w[0].0 { (t - w[0].0) / (w[1].0 - w[0].0) } else { 0.0 };
            return std::array::from_fn(|i| lerp(w[0].1[i], w[1].1[i], k));
        }
    }
    stops.last().map_or([t; 3], |l| l.1)
}

/// Ordered-dither offset in −0.5..0.5 (4×4 Bayer), as Gradient Map's Dither.
fn bayer4(x: i32, y: i32) -> f32 {
    const M: [f32; 16] = [0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0];
    M.get(((y & 3) * 4 + (x & 3)) as usize).map_or(0.0, |m| (m + 0.5) / 16.0 - 0.5)
}

/// The tile kernel: every pixel of `out` becomes the noise's colour, opaque.
pub(crate) fn kernel(s: &Settings, src: &Image, out: Rect, ctx: &Ctx) -> Vec<f32> {
    let p = plan(s, ctx.bounds);
    kit::each(src, out, ctx, |x, y, _| {
        let v = tone(&p, fractal(&p, x as f32 + 0.5, y as f32 + 0.5));
        let t = if p.reverse { 1.0 - v } else { v };
        let mut c = gradient(&p.stops, t);
        if p.dither {
            let d = bayer4(x, y) / 255.0;
            c = c.map(|v| v + d);
        }
        [c[0], c[1], c[2], 1.0]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(s: &Settings) -> Vec<f32> {
        let b = Rect::new(0, 0, 300, 200);
        let p = plan(s, b);
        (0..200).step_by(7).flat_map(|y| (0..300).step_by(7).map(move |x| (x, y))).map(|(x, y)| tone(&p, fractal(&p, x as f32, y as f32))).collect()
    }

    #[test]
    fn every_type_spreads_over_the_levels_and_stays_in_range() {
        for name in
            ["basic", "turbulentBasic", "turbulentSmooth", "turbulentSharp", "dynamic", "dynamicTwist", "max", "rocky", "strings", "smeary", "swirly", "cloudy"]
        {
            for noise in ["block", "linear", "softLinear", "spline"] {
                let s = Settings { fractal: FractalType::from_name(name), noise: NoiseType::from_name(noise), ..Default::default() };
                let v = values(&s);
                assert!(v.iter().all(|v| (0.0..=1.0).contains(v)), "{name} {noise}");
                let (lo, hi) = v.iter().fold((1.0f32, 0.0f32), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
                assert!(hi - lo > 0.2, "{name} {noise}: {lo}..{hi}");
            }
        }
    }

    #[test]
    fn a_cycle_comes_back_to_where_it_started() {
        let at = |evolution: f32| values(&Settings { evolution, cycle: true, cycle_revolutions: 2.0, ..Default::default() });
        assert_eq!(at(0.0), at(720.0));
        assert_ne!(at(0.0), at(90.0));
        // Without Cycle it keeps changing.
        let free = |evolution: f32| values(&Settings { evolution, ..Default::default() });
        assert_ne!(free(0.0), free(720.0));
    }

    #[test]
    fn hostile_settings_draw_without_panicking() {
        let s = Settings {
            contrast: f32::NAN,
            scale_x: f32::INFINITY,
            scale_y: -1.0,
            offset_x: f32::MAX,
            complexity: 1e9,
            sub_scaling: 0.0,
            evolution: f32::MIN,
            cycle: true,
            cycle_revolutions: f32::NAN,
            stops: vec![(f32::NAN, [0.0; 3])],
            ..Default::default()
        };
        assert!(values(&s).iter().all(|v| v.is_finite()));
        let s = Settings { overflow: Overflow::WrapBack, contrast: 1000.0, ..Default::default() };
        assert!(values(&s).iter().all(|v| (0.0..=1.0).contains(v)));
    }

    #[test]
    fn the_gradient_colours_the_noise() {
        let stops = vec![(0.0, [1.0, 0.0, 0.0]), (1.0, [0.0, 0.0, 1.0])];
        assert_eq!(gradient(&stops, 0.0), [1.0, 0.0, 0.0]);
        assert_eq!(gradient(&stops, 0.5), [0.5, 0.0, 0.5]);
        assert_eq!(gradient(&stops, 1.0), [0.0, 0.0, 1.0]);
    }
}
