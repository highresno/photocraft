//! fork(pixel-effects): Lens Flare with any number of flares, each placed, sized, turned and tuned on its own
//! (UPSTREAM.md › Lens Flare). Upstream's single-flare Photoshop match is `lens_flare.rs`.
//!
//! Each flare is drawn from procedural elements:
//!
//! - a hot **core** and a soft **glow** around it, tinted;
//! - **rays**: a star of thin rays of uneven length, turned by the flare's angle;
//! - a **streak**: a long thin line through the centre along the angle (Anamorphic: blue);
//! - a **halo**: a thin ring around the centre, split into colours by chromatic aberration;
//! - **ghosts**: the lens's internal reflections, traced from lens data (`lens.rs`): the
//!   aperture's shape along the axis from the flare through the optical centre and beyond, sized
//!   and coloured by the lens and its coatings, textured and uneven;
//! - a **starburst**: the aperture's diffraction pattern (`star.rs`), spectral at the edges;
//! - **lens dirt** lit by the flare (`dirt.rs`);
//! - optionally **light from the image**: its own highlights bloom, ghost and streak (`image.rs`).
//!
//! Sizes scale with the shorter side of the bounds, so the preview proxy and the full render
//! match. The light is screened onto the pixels; on transparent pixels it becomes the layer's
//! content (its alpha is the light's strength), so a flare works on an empty layer too.

use photocraft_geom::Rect;
use serde::{Deserialize, Serialize};

pub(crate) mod dirt; // fork(pixel-effects): its noise also makes Light Leak's film burns
mod gpu; // fork(pixel-effects): UPSTREAM.md › Light and retro effects › Light effects on the GPU
mod image;
mod lens;
mod star;

pub(crate) use gpu::gpu_job;
pub use image::HrImageLight;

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

    /// The streak's colour, or `None` for the flare's tint.
    fn streak_colour(self) -> Option<[f32; 3]> {
        (self == HrFlareLens::Anamorphic).then_some([0.3, 0.55, 1.0])
    }
}

/// The anti-reflection coating of the lens: the colour of its ghosts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum HrCoating {
    /// Bare glass: bright, colourless ghosts.
    Uncoated,
    /// One quarter-wave layer: magenta and green ghosts.
    Single,
    /// Modern multi-coating: faint ghosts in many colours.
    #[default]
    Multi,
    /// An old thin coating: amber and blue ghosts.
    Vintage,
}

impl HrCoating {
    pub const ALL: [HrCoating; 4] = [HrCoating::Uncoated, HrCoating::Single, HrCoating::Multi, HrCoating::Vintage];

    pub fn label(self) -> &'static str {
        match self {
            HrCoating::Uncoated => "Uncoated",
            HrCoating::Single => "Single Coated",
            HrCoating::Multi => "Multi-Coated",
            HrCoating::Vintage => "Vintage",
        }
    }
}

/// The kind of dirt on the lens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum HrDirt {
    #[default]
    Dust,
    Smudges,
    Scratches,
    Mixed,
}

impl HrDirt {
    pub const ALL: [HrDirt; 4] = [HrDirt::Dust, HrDirt::Smudges, HrDirt::Scratches, HrDirt::Mixed];

    pub fn label(self) -> &'static str {
        match self {
            HrDirt::Dust => "Dust",
            HrDirt::Smudges => "Smudges",
            HrDirt::Scratches => "Scratches",
            HrDirt::Mixed => "Mixed",
        }
    }
}

/// fork(pixel-effects): a group of a flare's settings that its section header's check box turns off as a whole,
/// keeping the values for when it is turned back on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HrFlarePart {
    /// Glow and halo.
    Glow,
    /// The hot round centre.
    Core,
    /// Starburst and rays.
    Starburst,
    Ghosts,
    Streak,
    /// Off = a round aperture (no blades).
    Aperture,
    Dirt,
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
    /// fork(pixel-effects): width along the angle against the height, in % (25–400, 100 = round): squashes the
    /// whole flare, its ghosts included, into an oval turned with the angle.
    pub stretch: f32,
    /// Brightness in % (0–300).
    pub intensity: f32,
    /// Turn of the starburst, rays, streak and ghost shapes, in degrees.
    pub angle: f32,
    pub lens: HrFlareLens,
    /// Light colour, straight sRGB 0–1.
    pub tint: [f32; 3],
    pub glow: f32,
    /// The hot centre: brightness (0–300 %) and size (10–400 %).
    pub core: f32,
    pub core_size: f32,
    /// Stylised star rays (count 0–48), on top of the starburst.
    pub rays: f32,
    pub ghosts: f32,
    /// Streak length.
    pub streak: f32,
    pub halo: f32,
    /// Chromatic aberration: colour fringes on the halo and ghosts.
    pub chroma: f32,
    /// Softness of ghost and halo edges, rays and streak.
    pub softness: f32,
    /// Aperture blades (0 = round, 3–16): the shape of the ghosts and the starburst's spikes.
    pub blades: f32,
    /// Rounded blades (0–100): softer spikes, rounder ghosts.
    pub roundness: f32,
    /// Diffraction starburst strength, its size (10–400 %) and how uneven its rays are.
    pub starburst: f32,
    pub star_size: f32,
    pub irregular: f32,
    /// How many ghosts the lens shows (1–32) and their size (25–400 %).
    pub ghost_count: f32,
    pub ghost_size: f32,
    pub coating: HrCoating,
    /// Shifts the coating's colour (−100…100 nm).
    pub coating_shift: f32,
    /// Lens dirt lit by the flare: amount, kind, size (25–400 %), how far the flare lights it.
    pub dirt: f32,
    pub dirt_type: HrDirt,
    pub dirt_scale: f32,
    pub dirt_spread: f32,
    /// Varies the dirt and the starburst's dust (0–999).
    pub seed: f32,
    /// Groups turned off (their values stay; rendering skips them).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub off: Vec<HrFlarePart>,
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
            stretch: 100.0,
            intensity: 100.0,
            angle: 0.0,
            lens,
            tint: [1.0, 0.94, 0.84],
            glow: 45.0,
            core: 100.0,
            core_size: 100.0,
            rays: 0.0,
            ghosts: 60.0,
            streak: 0.0,
            halo: 25.0,
            chroma: 30.0,
            softness: 45.0,
            blades: 9.0,
            roundness: 40.0,
            starburst: 55.0,
            star_size: 100.0,
            irregular: 20.0,
            ghost_count: 14.0,
            ghost_size: 100.0,
            coating: HrCoating::Multi,
            coating_shift: 0.0,
            dirt: 20.0,
            dirt_type: HrDirt::Dust,
            dirt_scale: 100.0,
            dirt_spread: 40.0,
            seed: 0.0,
            off: Vec::new(),
        };
        match lens {
            HrFlareLens::Zoom => base,
            HrFlareLens::Prime35 => HrFlare {
                tint: [1.0, 0.9, 0.75],
                glow: 40.0,
                ghosts: 70.0,
                streak: 8.0,
                halo: 15.0,
                chroma: 35.0,
                softness: 30.0,
                blades: 6.0,
                roundness: 0.0,
                starburst: 70.0,
                irregular: 15.0,
                ghost_count: 10.0,
                coating: HrCoating::Single,
                dirt: 25.0,
                dirt_type: HrDirt::Mixed,
                ..base
            },
            HrFlareLens::Prime105 => HrFlare {
                tint: [1.0, 0.97, 0.9],
                glow: 65.0,
                ghosts: 40.0,
                streak: 15.0,
                halo: 45.0,
                chroma: 20.0,
                softness: 55.0,
                blades: 8.0,
                roundness: 60.0,
                starburst: 45.0,
                ghost_count: 8.0,
                coating_shift: 40.0,
                dirt: 15.0,
                dirt_type: HrDirt::Smudges,
                ..base
            },
            HrFlareLens::Anamorphic => HrFlare {
                tint: [0.78, 0.87, 1.0],
                glow: 45.0,
                ghosts: 50.0,
                streak: 85.0,
                halo: 10.0,
                chroma: 25.0,
                softness: 50.0,
                blades: 0.0,
                starburst: 25.0,
                ghost_count: 10.0,
                coating: HrCoating::Single,
                coating_shift: -60.0,
                dirt: 30.0,
                dirt_type: HrDirt::Scratches,
                ..base
            },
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
            stretch: f(self.stretch, d.stretch, 25.0, 400.0),
            intensity: f(self.intensity, d.intensity, 0.0, 300.0),
            angle: if self.angle.is_finite() { (self.angle + 180.0).rem_euclid(360.0) - 180.0 } else { 0.0 },
            lens: self.lens,
            tint: [f(self.tint[0], 1.0, 0.0, 1.0), f(self.tint[1], 1.0, 0.0, 1.0), f(self.tint[2], 1.0, 0.0, 1.0)],
            glow: f(self.glow, d.glow, 0.0, 100.0),
            core: f(self.core, d.core, 0.0, 300.0),
            core_size: f(self.core_size, d.core_size, 10.0, 400.0),
            rays: f(self.rays, d.rays, 0.0, 48.0).round(),
            ghosts: f(self.ghosts, d.ghosts, 0.0, 100.0),
            streak: f(self.streak, d.streak, 0.0, 100.0),
            halo: f(self.halo, d.halo, 0.0, 100.0),
            chroma: f(self.chroma, d.chroma, 0.0, 100.0),
            softness: f(self.softness, d.softness, 0.0, 100.0),
            blades: {
                let b = f(self.blades, d.blades, 0.0, 16.0).round();
                if b < 3.0 { 0.0 } else { b }
            },
            roundness: f(self.roundness, d.roundness, 0.0, 100.0),
            starburst: f(self.starburst, d.starburst, 0.0, 100.0),
            star_size: f(self.star_size, d.star_size, 10.0, 400.0),
            irregular: f(self.irregular, d.irregular, 0.0, 100.0),
            ghost_count: f(self.ghost_count, d.ghost_count, 1.0, 32.0).round(),
            ghost_size: f(self.ghost_size, d.ghost_size, 25.0, 400.0),
            coating: self.coating,
            coating_shift: f(self.coating_shift, 0.0, -100.0, 100.0),
            dirt: f(self.dirt, d.dirt, 0.0, 100.0),
            dirt_type: self.dirt_type,
            dirt_scale: f(self.dirt_scale, d.dirt_scale, 25.0, 400.0),
            dirt_spread: f(self.dirt_spread, d.dirt_spread, 0.0, 100.0),
            seed: f(self.seed, 0.0, 0.0, 999.0).round(),
            off: self.off.iter().take(8).copied().collect(),
        }
    }

    /// Whether a group's check box is on.
    pub fn is_on(&self, part: HrFlarePart) -> bool {
        !self.off.contains(&part)
    }

    /// Turns a group on or off.
    pub fn set_on(&mut self, part: HrFlarePart, on: bool) {
        self.off.retain(|p| *p != part);
        if !on {
            self.off.push(part);
        }
    }

    /// The flare as it renders: groups that are off contribute nothing.
    fn lit(mut self) -> Self {
        for part in std::mem::take(&mut self.off) {
            match part {
                HrFlarePart::Glow => {
                    self.glow = 0.0;
                    self.halo = 0.0;
                }
                HrFlarePart::Core => self.core = 0.0,
                HrFlarePart::Starburst => {
                    self.starburst = 0.0;
                    self.rays = 0.0;
                }
                HrFlarePart::Ghosts => self.ghosts = 0.0,
                HrFlarePart::Streak => self.streak = 0.0,
                HrFlarePart::Aperture => self.blades = 0.0,
                HrFlarePart::Dirt => self.dirt = 0.0,
            }
        }
        self
    }
}

/// More flares than anyone places by hand; bounds the per-pixel loop.
pub const MAX_FLARES: usize = 32;

struct Ghost {
    pos: (f32, f32),
    r: f32,
    rgb: [f32; 3],
    /// Varies each ghost's texture.
    seed: u32,
    /// Octaves of its texture: fine detail down to the pixel on big ghosts.
    oct: u32,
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
    /// Core brightness and radius (px).
    core: f32,
    core_r: f32,
    /// Width along the angle over the height (1 = round).
    stretch: f32,
    rays: f32,
    ray_sharp: f32,
    streak: f32,
    streak_rgb: [f32; 3],
    soft: f32,
    halo: f32,
    chroma: f32,
    sides: u32,
    roundness: f32,
    aspect: f32,
    ghosts: Vec<Ghost>,
    star: Option<(std::sync::Arc<star::Star>, f32, f32)>,
    dirt: Option<(HrDirt, f32, f32, f32, u32)>,
    /// Pixels per unit of the bounds' shorter side, and the bounds' origin (for the dirt).
    short: f32,
    origin: (f32, f32),
    /// Beyond this distance from the centre only the ghosts, streak and glow add light.
    reach: f32,
}

fn prep(fl: &HrFlare, b: Rect, optical: (f32, f32)) -> Option<Prep> {
    let fl = fl.clean().lit();
    let (bw, bh) = (b.width() as f32, b.height() as f32);
    let c = (b.x0 as f32 + fl.x * bw, b.y0 as f32 + fl.y * bh);
    let o = (b.x0 as f32 + optical.0.clamp(-4.0, 5.0) * bw, b.y0 as f32 + optical.1.clamp(-4.0, 5.0) * bh);
    let short = bw.min(bh).max(1.0);
    let u = short * 0.25 * fl.size / 100.0;
    let gain = fl.intensity / 100.0;
    if gain <= 0.0 || ![c.0, c.1, o.0, o.1, u].iter().all(|v| v.is_finite()) {
        return None;
    }
    let (sin, cos) = fl.angle.to_radians().sin_cos();
    let soft = fl.softness / 100.0;
    let ghost_amount = fl.ghosts / 100.0;
    let seed = fl.seed as u32;
    let ghosts = if ghost_amount > 0.0 {
        lens::ghosts(fl.lens, fl.coating, fl.coating_shift, fl.ghost_count as usize)
            .iter()
            .enumerate()
            .map(|(i, g)| Ghost {
                pos: (c.0 + g.t * (o.0 - c.0), c.1 + g.t * (o.1 - c.1)),
                // Ghost sizes follow the lens, scaled with the flare less than linearly.
                r: (g.r * short * 0.5 * fl.ghost_size / 100.0 * (fl.size / 100.0).sqrt()).max(0.75),
                // Ghosts take a little of the flare's tint, as the light they reflect.
                rgb: [0, 1, 2].map(|k| g.rgb[k] * (0.6 + 0.4 * fl.tint[k]) * g.strength * ghost_amount),
                seed: seed.wrapping_mul(31).wrapping_add(i as u32 * 7 + 1),
                oct: 0,
            })
            .map(|g| Ghost { oct: dirt::octaves(g.r / 1.7, 3), ..g })
            .collect()
    } else {
        Vec::new()
    };
    let glow = fl.glow / 100.0;
    let rays = fl.rays;
    let halo = fl.halo / 100.0;
    let starburst = fl.starburst / 100.0;
    let star_reach = u * 2.6 * fl.star_size / 100.0;
    let star = (starburst > 0.0).then(|| {
        (star::star(fl.blades as u32, fl.roundness, fl.irregular, seed, star::grid_for(star_reach * fl.stretch.max(100.0) / 100.0)), starburst, star_reach)
    });
    let dirt = (fl.dirt > 0.0).then(|| (fl.dirt_type, fl.dirt / 100.0, fl.dirt_scale, u * (0.5 + 3.0 * fl.dirt_spread / 100.0), seed));
    let reach =
        u * (0.6f32).max(if rays > 0.0 { 3.2 } else { 0.0 }).max(if halo > 0.0 { 1.6 } else { 0.0 }).max(if star.is_some() { star_reach / u } else { 0.0 });
    Some(Prep {
        c,
        u,
        gain,
        cos,
        sin,
        tint: fl.tint,
        glow,
        core: fl.core / 100.0,
        core_r: 0.05 * u * fl.core_size / 100.0,
        stretch: fl.stretch / 100.0,
        rays,
        ray_sharp: 220.0 - 190.0 * soft,
        streak: fl.streak / 100.0,
        streak_rgb: fl.lens.streak_colour().unwrap_or(fl.tint),
        soft,
        halo,
        chroma: fl.chroma / 100.0,
        sides: fl.blades as u32,
        roundness: fl.roundness / 100.0,
        aspect: if fl.lens == HrFlareLens::Anamorphic { 1.8 } else { 1.0 } * fl.stretch / 100.0,
        ghosts,
        star,
        dirt,
        short,
        origin: (b.x0 as f32, b.y0 as f32),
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
    // Stretch: measure in the flare's unsquashed space (along the angle divided by the stretch).
    let (dx, dy) = if (p.stretch - 1.0).abs() > 1e-4 {
        let along = (dx * p.cos + dy * p.sin) / p.stretch;
        let perp = -dx * p.sin + dy * p.cos;
        (along * p.cos - perp * p.sin, along * p.sin + perp * p.cos)
    } else {
        (dx, dy)
    };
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
    // Lens dirt, lit by the flare: brightest near it, fading out.
    if let Some((kind, amount, scale, spread, seed)) = p.dirt {
        // Lit by the light falling on the glass: strong in the flare's glow, gone further out.
        let lit = (-(d / spread).powi(2)).exp() * 0.8 + (-d / (spread * 0.35)).exp() * 0.4;
        if lit > 2e-3 {
            let v = dirt::dirt(kind, (x - p.origin.0) / p.short, (y - p.origin.1) / p.short, scale, seed, 1.0 / p.short);
            add(acc, p.tint, v * lit * amount * 0.7);
        }
    }
    if d < p.reach {
        // Core: a hot white centre fading into the tint.
        if p.core > 0.0 {
            let core = (-(d / p.core_r.max(1e-3)).powi(2)).exp();
            if core > 1e-4 {
                add(acc, [1.0, 1.0, 1.0], 3.0 * core * p.core);
            }
        }
        // Diffraction starburst, turned with the flare.
        if let Some((st, amount, reach)) = &p.star {
            let (lx, ly) = (dx * p.cos + dy * p.sin, -dx * p.sin + dy * p.cos);
            let k = (st.n / 2) as f32 / reach.max(1e-3);
            let v = st.sample(lx * k, ly * k);
            for c in 0..3 {
                acc[c] += v[c] * (0.5 + 0.5 * p.tint[c]) * amount * 1.6 * p.gain;
            }
        }
        if p.rays > 0.0 && d > 1e-3 {
            let theta = dy.atan2(dx) - p.sin.atan2(p.cos);
            let n = p.rays;
            let star = (theta * n * 0.5).cos().abs().powf(p.ray_sharp);
            // Each ray its own length.
            let idx = ((theta.rem_euclid(std::f32::consts::TAU)) * n / std::f32::consts::TAU + 0.5).floor() as u32 % (n as u32).max(1);
            let len = u * (0.2 + 0.9 * hash(idx + 7) * hash(idx + 31));
            let fade = (-(d / len).powf(1.4)).exp();
            // Wider near the core: the star is sharper further out.
            let near = (-(d / (0.12 * u))).exp();
            let wide = (theta * n * 0.5).cos().abs().powf(p.ray_sharp * 0.15) * near;
            add(acc, p.tint, 0.7 * star * fade + 0.25 * wide);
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
        // The aperture's shape: a polygon with rounded blades.
        let shape = if p.sides >= 3 {
            let seg = std::f32::consts::TAU / p.sides as f32;
            let a = ly.atan2(lx).rem_euclid(seg) - seg * 0.5;
            let poly = (seg * 0.5).cos() / a.cos();
            poly + (1.0 - poly) * p.roundness
        } else {
            1.0
        };
        // Uneven inside, like light through real glass: a soft noise and a falloff to the rim.
        let tex = 0.7 + 0.6 * dirt::fbm(lx / g.r * 1.7 + g.seed as f32 * 3.1, ly / g.r * 1.7, g.seed, g.oct);
        for (k, (a, rgb)) in acc.iter_mut().zip(g.rgb).enumerate() {
            let s = 1.0 + p.chroma * 0.08 * (k as f32 - 1.0);
            let t = r / (g.r * s * shape);
            let body = (1.0 - smooth((t - (1.0 - edge)) / edge.max(1e-3))) * (0.55 + 0.45 * t * t);
            let rim = (-((t - 1.0) / (0.05 + edge * 0.5)).powi(2)).exp() * 0.5;
            *a += rgb * (0.8 * body * tex + rim) * p.gain;
        }
    }
}

/// 0 below 0, 1 above 1, smooth between.
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub(crate) fn render(src: &Image, out: Rect, ctx: &Ctx, flares: &[HrFlare], optical: (f32, f32), image: &HrImageLight) -> Vec<f32> {
    let n = src.ch;
    let mut res = src.crop(out);
    let preps: Vec<Prep> = flares.iter().take(MAX_FLARES).filter_map(|f| prep(f, ctx.bounds, optical)).collect();
    let image = image.clean();
    let from_image = (image.on && image.amount > 0.0).then(|| image::light(src, ctx, &image, optical));
    let w = out.width() as usize;
    if (preps.is_empty() && from_image.is_none()) || w == 0 || n == 0 {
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
            if let Some(l) = &from_image {
                let v = l.at(x, y);
                for k in 0..3 {
                    light[k] += v[k];
                }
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

    #[test]
    fn the_core_can_go_and_a_stretched_flare_reaches_further_along_its_angle() {
        let b = Rect::new(0, 0, 400, 400);
        let mut f = HrFlare::preset(HrFlareLens::Zoom, 0.5, 0.5);
        for part in [HrFlarePart::Glow, HrFlarePart::Starburst, HrFlarePart::Ghosts, HrFlarePart::Dirt] {
            f.set_on(part, false);
        }
        let at = |f: &HrFlare, x: f32, y: f32| {
            let p = prep(f, b, (0.5, 0.5)).unwrap();
            let mut a = [0.0; 3];
            shade(&p, x, y, &mut a);
            a[1]
        };
        assert!(at(&f, 200.5, 200.5) > 0.5);
        let mut no_core = f.clone();
        no_core.set_on(HrFlarePart::Core, false);
        assert!(at(&no_core, 200.5, 200.5) < 1e-3, "nothing left at the centre");
        // Stretched along the angle (0°: horizontal), the core reaches further sideways than up.
        f.stretch = 300.0;
        assert!(at(&f, 212.0, 200.0) > at(&f, 200.0, 212.0) * 2.0);
    }

    #[test]
    fn a_group_turned_off_renders_nothing_and_keeps_its_values() {
        let b = Rect::new(0, 0, 400, 300);
        let mut f = HrFlare::preset(HrFlareLens::Zoom, 0.2, 0.3);
        f.set_on(HrFlarePart::Ghosts, false);
        f.set_on(HrFlarePart::Dirt, false);
        let p = prep(&f, b, (0.5, 0.5)).unwrap();
        assert!(p.ghosts.is_empty() && p.dirt.is_none() && p.star.is_some());
        assert!(f.ghosts > 0.0 && f.dirt > 0.0);
        f.streak = 50.0;
        f.set_on(HrFlarePart::Streak, false);
        assert!(prep(&f, b, (0.5, 0.5)).unwrap().streak == 0.0 && f.streak > 0.0);
        f.set_on(HrFlarePart::Ghosts, true);
        assert!(!prep(&f, b, (0.5, 0.5)).unwrap().ghosts.is_empty());
    }
}
