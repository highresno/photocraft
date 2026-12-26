//! fork(pixel-effects): effects learned from Compositor's list (UPSTREAM.md › Light and retro effects):
//! Progressive Blur, Tonal Contrast, Dither, Scanlines, Rim Light and Volumetric Light; and
//! Glow (UPSTREAM.md › Smart Glow); Light Leak, Bokeh and Dust (UPSTREAM.md › Light Leak, Bokeh and Dust);
//! Chromatic Aberration, Vignette, Film Grain, Glitch, VHS, Text Art and Depth Fog (UPSTREAM.md ›
//! Camera and retro effects); Fractal Noise (UPSTREAM.md › Fractal Noise); Extrude (UPSTREAM.md › Extrude).
//!
//! All six are ordinary tiled filter kernels, so they work as live Effects, on Adjustment Layers
//! and as destructive filters alike. Those that need to see the whole picture first (error
//! diffusion, the subject, depth, the light's beams) compute a small [`Guide`] once per run in
//! [`prepare`]; the tiles then only read it.

use std::sync::Arc;

use photocraft_geom::Rect;
use photocraft_raster::{Interrupt, Surface};
use serde::{Deserialize, Serialize};

use crate::image::Image;
use crate::{Ctx, Halo};

pub mod bokeh;
pub mod chroma;
pub mod dither;
pub mod dust;
pub mod extrude; // fork(pixel-effects): UPSTREAM.md › Extrude
pub mod fog;
pub mod fractal_noise; // fork(pixel-effects): UPSTREAM.md › Fractal Noise
pub mod glitch;
pub mod glow;
pub mod gpu;
mod gpu_jobs;
pub mod grain;
mod guide;
pub mod kit;
pub mod light_leak;
pub mod progressive;
pub mod rim;
pub mod scanlines;
mod sprites;
pub mod text_art;
pub mod tonal;
pub mod vhs;
mod vhs_osd;
pub mod vignette;
pub mod volumetric;

pub use guide::{Guide, GuideData, without_models};
pub use sprites::{Prepared, Source};

/// One of the effects, with its settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "look", rename_all = "camelCase")]
pub enum Look {
    ProgressiveBlur(progressive::Settings),
    TonalContrast(tonal::Settings),
    Dither(dither::Settings),
    Scanlines(scanlines::Settings),
    RimLight(rim::Settings),
    VolumetricLight(volumetric::Settings),
    SmartGlow(glow::Settings),
    // fork(pixel-effects): UPSTREAM.md › Light Leak, Bokeh and Dust
    LightLeak(light_leak::Settings),
    Bokeh(bokeh::Settings),
    Dust(dust::Settings),
    // fork(pixel-effects): UPSTREAM.md › Camera and retro effects
    ChromaticAberration(chroma::Settings),
    Vignette(vignette::Settings),
    FilmGrain(grain::Settings),
    Glitch(glitch::Settings),
    Vhs(vhs::Settings),
    TextArt(text_art::Settings),
    DepthFog(fog::Settings),
    // fork(pixel-effects): UPSTREAM.md › Fractal Noise
    FractalNoise(fractal_noise::Settings),
    // fork(pixel-effects): UPSTREAM.md › Extrude
    Extrude(extrude::Settings),
}

impl Look {
    pub fn label(&self) -> &'static str {
        match self {
            Look::ProgressiveBlur(_) => "Progressive Blur",
            Look::TonalContrast(_) => "Tonal Contrast",
            Look::Dither(_) => "Dither",
            Look::Scanlines(_) => "Scanlines",
            Look::RimLight(_) => "Rim Light",
            Look::VolumetricLight(_) => "Volumetric Light",
            Look::SmartGlow(_) => "Glow",
            Look::LightLeak(_) => "Light Leak",
            Look::Bokeh(_) => "Bokeh",
            Look::Dust(_) => "Dust",
            Look::ChromaticAberration(_) => "Chromatic Aberration",
            Look::Vignette(_) => "Vignette",
            Look::FilmGrain(_) => "Film Grain",
            Look::Glitch(_) => "Glitch",
            Look::Vhs(_) => "VHS",
            Look::TextArt(_) => "Text Art",
            Look::DepthFog(_) => "Depth Fog",
            Look::FractalNoise(_) => "Fractal Noise",
            Look::Extrude(_) => "Extrude",
        }
    }

    pub fn halo(&self) -> Halo {
        let r = |v: f32| Halo::Radius(if v.is_finite() { (v.max(0.0).ceil() as i32).saturating_add(2).min(4096) } else { 2 });
        match self {
            Look::ProgressiveBlur(s) => r(s.radius_px()),
            Look::TonalContrast(s) => r(s.reach()),
            Look::Dither(s) => r(s.reach()),
            Look::Scanlines(s) => r(s.reach()),
            Look::SmartGlow(s) => r(s.reach()),
            Look::ChromaticAberration(s) => r(s.reach()),
            Look::Glitch(s) => r(s.reach()),
            Look::Vhs(s) => r(s.reach()),
            Look::TextArt(s) => r(s.reach()),
            Look::RimLight(_)
            | Look::VolumetricLight(_)
            | Look::LightLeak(_)
            | Look::Bokeh(_)
            | Look::Dust(_)
            | Look::Vignette(_)
            | Look::FilmGrain(_)
            | Look::DepthFog(_)
            | Look::FractalNoise(_)
            | Look::Extrude(_) => Halo::Radius(0),
        }
    }

    /// Rim Light and Volumetric Light light empty pixels too (glow past a cut-out's edge).
    pub fn renders_from_nothing(&self) -> bool {
        matches!(
            self,
            Look::RimLight(_)
                | Look::VolumetricLight(_)
                | Look::SmartGlow(_)
                | Look::LightLeak(_)
                | Look::Bokeh(_)
                | Look::Dust(_)
                | Look::ChromaticAberration(_)
                | Look::Glitch(_)
                | Look::FractalNoise(_)
                | Look::Extrude(_)
        )
    }
}

/// Whether `look` reads the whole picture before its tiles ([`prepare`] gives it a guide), so a
/// change anywhere can change it everywhere. fork(live-effects): partial re-renders skip these.
pub fn reads_whole_picture(look: &Look) -> bool {
    matches!(look, Look::Dither(s) if s.style.diffuses())
        || matches!(
            look,
            Look::RimLight(_) | Look::VolumetricLight(_) | Look::SmartGlow(_) | Look::LightLeak(_) | Look::Bokeh(_) | Look::Dust(_) | Look::DepthFog(_) | Look::Extrude(_)
        )
}

/// The run's [`Guide`] filled in, for the looks that need one. `None`: use the params as they are.
pub fn prepare(look: &Look, surface: &Surface, bounds: Rect, ctl: &Interrupt) -> Option<Look> {
    if bounds.is_empty() || ctl.cancelled() {
        return None;
    }
    match look {
        Look::Dither(s) if s.style.diffuses() => {
            let mut s = s.clone();
            s.guide = dither::prepare(&s, surface, bounds, ctl);
            Some(Look::Dither(s))
        }
        Look::RimLight(s) => {
            let mut s = s.clone();
            s.guide = rim::prepare(&s, surface, bounds, ctl);
            Some(Look::RimLight(s))
        }
        Look::VolumetricLight(s) => {
            let mut s = s.clone();
            s.guide = volumetric::prepare(&s, surface, bounds, ctl);
            Some(Look::VolumetricLight(s))
        }
        Look::SmartGlow(s) => {
            let mut s = s.clone();
            s.guide = glow::prepare(&s, surface, bounds, ctl);
            Some(Look::SmartGlow(s))
        }
        Look::LightLeak(s) => Some(Look::LightLeak(light_leak::Settings { colors: light_leak::prepare(s, surface, bounds, ctl), ..s.clone() })),
        Look::Bokeh(s) => Some(Look::Bokeh(bokeh::Settings { sprites: bokeh::prepare(s, surface, bounds, ctl), ..s.clone() })),
        Look::Dust(s) => Some(Look::Dust(dust::Settings { sprites: dust::prepare(s, surface, bounds, ctl), ..s.clone() })),
        Look::DepthFog(s) => {
            let mut s = s.clone();
            s.guide = fog::prepare(&s, surface, bounds, ctl);
            Some(Look::DepthFog(s))
        }
        Look::Extrude(s) => Some(Look::Extrude(extrude::Settings { front: extrude::prepare(s, surface, bounds, ctl), ..s.clone() })),
        _ => None,
    }
}

/// The tile kernel: `out`'s interleaved samples from `src` (which covers `out` grown by the halo).
pub fn kernel(look: &Look, src: &Image, out: Rect, ctx: &Ctx) -> Vec<f32> {
    match look {
        Look::ProgressiveBlur(s) => progressive::kernel(s, src, out, ctx),
        Look::TonalContrast(s) => tonal::kernel(s, src, out, ctx),
        Look::Dither(s) => dither::kernel(s, src, out, ctx),
        Look::Scanlines(s) => scanlines::kernel(s, src, out, ctx),
        Look::RimLight(s) => rim::kernel(s, src, out, ctx),
        Look::VolumetricLight(s) => volumetric::kernel(s, src, out, ctx),
        Look::SmartGlow(s) => glow::kernel(s, src, out, ctx),
        Look::LightLeak(s) => light_leak::kernel(s, src, out, ctx),
        Look::Bokeh(s) => bokeh::kernel(s, src, out, ctx),
        Look::Dust(s) => dust::kernel(s, src, out, ctx),
        Look::ChromaticAberration(s) => chroma::kernel(s, src, out, ctx),
        Look::Vignette(s) => vignette::kernel(s, src, out, ctx),
        Look::FilmGrain(s) => grain::kernel(s, src, out, ctx),
        Look::Glitch(s) => glitch::kernel(s, src, out, ctx),
        Look::Vhs(s) => vhs::kernel(s, src, out, ctx),
        Look::TextArt(s) => text_art::kernel(s, src, out, ctx),
        Look::DepthFog(s) => fog::kernel(s, src, out, ctx),
        Look::FractalNoise(s) => fractal_noise::kernel(s, src, out, ctx),
        Look::Extrude(s) => extrude::kernel(s, src, out, ctx),
    }
}

/// A finite value clamped to `lo..=hi`, else `d`.
pub(crate) fn clampf(v: f32, lo: f32, hi: f32, d: f32) -> f32 {
    if v.is_finite() { v.clamp(lo, hi) } else { d }
}

/// `src` cropped to `out` (unchanged pixels).
pub(crate) fn copy_out(src: &Image, out: Rect) -> Vec<f32> {
    src.crop(out)
}

/// Shared handle so cloned params don't copy guide data.
pub(crate) fn arc<T>(v: T) -> Option<Arc<T>> {
    Some(Arc::new(v))
}
