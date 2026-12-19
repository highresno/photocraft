//! fork(pixel-effects): what Lens Flare, Light Leak, Bokeh, Dust and Glow hand the graphics card
//! (UPSTREAM.md › Light and retro effects › Light effects on the GPU). The CPU still places
//! everything (marks, leaks, flares and their ghosts, the starburst pattern, Glow's wide levels);
//! the card only draws the per-pixel part. Each job mirrors its CPU kernel's inputs exactly, so
//! the shader (`crates/gpu/src/hr_light_fx.wgsl`) can mirror the kernel's formulas.

use std::sync::Arc;

use super::GuideData;
use super::sprites::{Mark, Sprite};

/// Light Leak's settings shared by every leak.
#[derive(Clone, Debug)]
pub struct LeakLook {
    pub seed: u32,
}

/// One leak placed in document pixels, with its own look as its kernel uses it (0–1 amounts,
/// radians).
#[derive(Clone, Copy, Debug)]
pub struct LeakJob {
    pub center: [f32; 2],
    pub radius: f32,
    /// Radians.
    pub angle: f32,
    pub edge: bool,
    pub color: [f32; 3],
    pub intensity: f32,
    pub soft: f32,
    pub prism: f32,
    pub width: f32,
    pub turn: f32,
}

/// Glow, ready for the card: the light each pixel gives off, its finest blur and the wide
/// levels' guide.
#[derive(Clone, Debug)]
pub struct GlowJob {
    /// The wide levels (planes 0–2: linear light), `None` when there are none.
    pub guide: Option<Arc<GuideData>>,
    /// The three box radii of the finest level's blur.
    pub radii: [u32; 3],
    /// How far each pixel reads round it (document pixels), and where reads stop (the nearest
    /// pixel inside repeats), as on the CPU.
    pub halo: i32,
    pub extent: Option<photocraft_geom::Rect>,
    pub w_fine: f32,
    pub gain: f32,
    /// 0 Diffusion, 1 the whole shape, 2 bright areas; Film Halo sets `halo_style`.
    pub source: u32,
    pub halo_style: bool,
    pub diffuse: bool,
    pub over: bool,
    /// Tint 0–1, and the tint as applied to the source (0 for Film Halo).
    pub tint: f32,
    pub t: f32,
    /// Linear colours.
    pub color: [f32; 3],
    pub red: [f32; 3],
    /// Linear threshold and knee of the bright pass.
    pub threshold: f32,
    pub knee: f32,
}

/// One flare of Lens Flare in pixel units (`Prep` on the CPU).
#[derive(Clone, Debug)]
pub struct FlareJob {
    pub c: [f32; 2],
    pub u: f32,
    pub gain: f32,
    pub cos: f32,
    pub sin: f32,
    pub tint: [f32; 3],
    pub glow: f32,
    pub core: f32,
    pub core_r: f32,
    pub stretch: f32,
    pub rays: f32,
    pub ray_sharp: f32,
    pub streak: f32,
    pub streak_rgb: [f32; 3],
    pub soft: f32,
    pub halo: f32,
    pub chroma: f32,
    pub sides: u32,
    pub roundness: f32,
    pub aspect: f32,
    pub reach: f32,
    pub short: f32,
    pub origin: [f32; 2],
    /// Ghosts `ghosts[first..first + count]` of the job's list.
    pub ghost_first: u32,
    pub ghost_count: u32,
    /// The starburst: index into the job's patterns, strength and reach; `None` without one.
    pub star: Option<(u32, f32, f32)>,
    /// Lens dirt: kind (0 Dust, 1 Smudges, 2 Scratches, 3 Mixed), amount, scale, spread, seed.
    pub dirt: Option<(u32, f32, f32, f32, u32)>,
}

/// One ghost of a flare.
#[derive(Clone, Copy, Debug)]
pub struct GhostJob {
    pub pos: [f32; 2],
    pub r: f32,
    pub rgb: [f32; 3],
    pub seed: u32,
    pub oct: u32,
}

/// A starburst pattern: `n × n` RGB, centred.
#[derive(Clone, Debug)]
pub struct StarPattern {
    pub n: u32,
    pub rgb: Arc<Vec<[f32; 3]>>,
}

/// Lens Flare's light from the picture's own highlights, at reduced size over the bounds.
#[derive(Clone, Debug)]
pub struct ImageLightJob {
    pub origin: [f32; 2],
    /// Document pixels per light pixel.
    pub step: f32,
    pub w: u32,
    pub h: u32,
    pub rgb: Vec<[f32; 3]>,
}

/// Every flare of a Lens Flare effect.
#[derive(Clone, Debug, Default)]
pub struct FlaresJob {
    pub flares: Vec<FlareJob>,
    pub ghosts: Vec<GhostJob>,
    pub stars: Vec<StarPattern>,
    pub image: Option<ImageLightJob>,
}

/// A mark (Bokeh, Dust) as the card draws it: 3 rows of 4 numbers (see the shader's `Mark`).
pub fn mark_rows(s: &Sprite) -> [[f32; 4]; 3] {
    match s.mark {
        Mark::Disc { r, blades, rot, edge, soft } => [[s.x, s.y, s.reach, 0.0], [s.light[0], s.light[1], s.light[2], r], [f32::from(blades), rot, edge, soft]],
        Mark::Hair { bend, to, width } => [[s.x, s.y, s.reach, 1.0], [s.light[0], s.light[1], s.light[2], width], [bend[0], bend[1], to[0], to[1]]],
    }
}
