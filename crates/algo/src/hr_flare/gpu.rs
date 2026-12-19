//! fork(pixel-effects): Lens Flare's flares as the graphics card draws them (UPSTREAM.md › Light and
//! retro effects › Light effects on the GPU). The CPU still prepares each flare (`prep`), its
//! ghosts and its starburst pattern; `shade` and the screen in `render` are mirrored in
//! `crates/gpu/src/hr_light_fx.wgsl`.

use photocraft_geom::Rect;
use photocraft_raster::Surface;

use super::{HrDirt, HrFlare, HrImageLight, MAX_FLARES, image, prep};
use crate::Ctx;
use crate::hr_looks::gpu::{FlareJob, FlaresJob, GhostJob, ImageLightJob, StarPattern};

pub(crate) fn gpu_job(surface: &Surface, area: Rect, ctx: &Ctx, flares: &[HrFlare], optical: (f32, f32), light: &HrImageLight) -> FlaresJob {
    let mut job = FlaresJob::default();
    for p in flares.iter().take(MAX_FLARES).filter_map(|f| prep(f, ctx.bounds, optical)) {
        let ghost_first = job.ghosts.len() as u32;
        job.ghosts.extend(p.ghosts.iter().map(|g| GhostJob { pos: [g.pos.0, g.pos.1], r: g.r, rgb: g.rgb, seed: g.seed, oct: g.oct }));
        let star = p.star.as_ref().map(|(st, amount, reach)| {
            // One pattern per distinct starburst (flares of one look share it).
            let at = job.stars.iter().position(|s| std::sync::Arc::ptr_eq(&s.rgb, &st.rgb)).unwrap_or_else(|| {
                job.stars.push(StarPattern { n: st.n as u32, rgb: st.rgb.clone() });
                job.stars.len() - 1
            });
            (at as u32, *amount, *reach)
        });
        let dirt = p.dirt.map(|(kind, amount, scale, spread, seed)| {
            let k = match kind {
                HrDirt::Dust => 0,
                HrDirt::Smudges => 1,
                HrDirt::Scratches => 2,
                HrDirt::Mixed => 3,
            };
            (k, amount, scale, spread, seed)
        });
        job.flares.push(FlareJob {
            c: [p.c.0, p.c.1],
            u: p.u,
            gain: p.gain,
            cos: p.cos,
            sin: p.sin,
            tint: p.tint,
            glow: p.glow,
            core: p.core,
            core_r: p.core_r,
            stretch: p.stretch,
            rays: p.rays,
            ray_sharp: p.ray_sharp,
            streak: p.streak,
            streak_rgb: p.streak_rgb,
            soft: p.soft,
            halo: p.halo,
            chroma: p.chroma,
            sides: p.sides,
            roundness: p.roundness,
            aspect: p.aspect,
            reach: p.reach,
            short: p.short,
            origin: [p.origin.0, p.origin.1],
            ghost_first,
            ghost_count: job.ghosts.len() as u32 - ghost_first,
            star,
            dirt,
        });
    }
    let light = light.clean();
    if light.on && light.amount > 0.0 {
        // The same source the CPU reads (the whole bounds), so the cached light is shared.
        let src = crate::image::Image::read(surface, ctx.bounds.union(&area));
        let l = image::light(&src, ctx, &light, optical);
        let (w, h, step, origin, rgb) = l.parts();
        job.image = Some(ImageLightJob { origin: [origin.0, origin.1], step, w: w as u32, h: h as u32, rgb: rgb.to_vec() });
    }
    job
}
