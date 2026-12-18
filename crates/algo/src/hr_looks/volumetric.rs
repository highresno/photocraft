//! fork(pixel-effects): Volumetric Light: a light placed in the picture, its beams through the air and the haze
//! it lights. The haze thickens with distance (Depth Anything when it is downloaded, else a guess
//! that the top of the picture is farther), and the subject can stay clear of it. Beams come from
//! the bright, open parts of the picture streaming away from the light.

use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, PoisonError};

use photocraft_geom::Rect;
use photocraft_raster::{Interrupt, Surface};
use serde::{Deserialize, Serialize};

use super::guide::{self, sample_plane};
use super::{Guide, GuideData, clampf};
use crate::Ctx;
use crate::fxutil::{rgba, set_rgba, smoothstep};
use crate::image::Image;
use crate::noise::hash01;

/// The guide's longer side.
const SIDE: usize = 768;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// The light, as fractions of the bounds.
    pub center_x: f32,
    pub center_y: f32,
    pub color: [f32; 3],
    /// 0–100 each.
    pub intensity: f32,
    pub length: f32,
    pub haze: f32,
    pub size: f32,
    pub shafts: f32,
    /// How far into the scene the haze begins.
    pub distance: f32,
    pub depth_contrast: f32,
    pub keep_subject_clear: bool,
    #[serde(skip)]
    pub guide: Guide,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            center_x: 0.5,
            center_y: 0.2,
            color: [1.0, 0.86, 0.68],
            intensity: 30.0,
            length: 40.0,
            haze: 60.0,
            size: 20.0,
            shafts: 0.0,
            distance: 30.0,
            depth_contrast: 0.0,
            keep_subject_clear: true,
            guide: Guide::default(),
        }
    }
}

/// Far-ness `0..=1` (1 = farthest) per guide pixel: the depth model, else a top-is-far guess.
fn farness(px: &[[f32; 4]], w: usize, h: usize) -> Vec<f32> {
    model_farness(px, w, h).unwrap_or_else(|| (0..w * h).map(|i| 1.0 - (i / w.max(1)) as f32 / h.max(1) as f32).collect())
}

/// fork(pixel-effects): far-ness from the depth model alone, `None` when it isn't downloaded or fails (Depth
/// Fog then uses its gradient), or when models may not run on this thread and no answer is kept.
pub(super) fn model_farness(px: &[[f32; 4]], w: usize, h: usize) -> Option<Vec<f32>> {
    let n = w * h;
    let rgb: Vec<[f32; 3]> = px.iter().take(n).map(|p| [p[0] * p[3], p[1] * p[3], p[2] * p[3]]).collect();
    // fork(pixel-effects): the depth model's answer is kept like the subject's (guide::thumb).
    static DEPTH: super::guide::Answers = super::guide::Answers::new();
    let key = super::guide::thumb(w, h, &rgb);
    if let Some(v) = DEPTH.get(&key).filter(|v| v.len() == n) {
        return Some(v.as_ref().clone());
    }
    if !super::guide::models_allowed() {
        return None;
    }
    let m = photocraft_ml::depth(photocraft_ml::Image { w, h, px: &rgb }).ok()?;
    let mut v = Vec::with_capacity(n);
    for y in 0..h {
        for x in 0..w {
            v.push(1.0 - m.sample((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32));
        }
    }
    DEPTH.put(key, std::sync::Arc::new(v.clone()));
    Some(v)
}

/// Each value replaced by its rank (`0..=1`) mixed in by `k`: depths bunched together spread out.
pub(super) fn equalize(v: &mut [f32], k: f32) {
    if k <= 0.0 || v.is_empty() {
        return;
    }
    let mut sorted: Vec<f32> = v.to_vec();
    sorted.sort_by(f32::total_cmp);
    let last = (sorted.len() - 1).max(1) as f32;
    for x in v.iter_mut() {
        let r = sorted.partition_point(|s| *s < *x) as f32 / last;
        *x += (r - *x) * k;
    }
}

/// fork(pixel-effects): what the picture itself gives, kept between runs: changing the light, its
/// colour or the haze reads the picture again but no longer finds depth, subject and highlights
/// anew (UPSTREAM.md › Light and retro effects › Volumetric Light speed).
struct Analysis {
    /// Unique per analysis (the beams kept say which one they were made from).
    id: u64,
    /// Far-ness before Depth Contrast.
    far: Vec<f32>,
    subject: Option<Arc<Vec<f32>>>,
    luma: Vec<f32>,
    /// The picture's highlights, bloomed.
    bloom: Vec<f32>,
}

/// The beams for one light: kept so a colour or haze change doesn't march again.
struct Beams {
    analysis: u64,
    light: (u32, u32),
    length: u32,
    plane: Arc<Vec<f32>>,
}

/// Analyses kept, newest last, by the guide pixels' hash.
const KEEP: usize = 4;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The guide's hash: its size, every sample, the subject switch and whether models could run.
fn key_of(px: &[[f32; 4]], w: usize, h: usize, subject: bool) -> u64 {
    let mut hs = std::collections::hash_map::DefaultHasher::new();
    (w, h, subject, guide::models_allowed()).hash(&mut hs);
    for p in px {
        p.map(f32::to_bits).hash(&mut hs);
    }
    hs.finish()
}

fn analyse(px: &[[f32; 4]], w: usize, h: usize, keep_subject_clear: bool, ctl: &Interrupt) -> Option<Arc<Analysis>> {
    static KEPT: Mutex<Vec<(u64, Arc<Analysis>)>> = Mutex::new(Vec::new());
    let key = key_of(px, w, h, keep_subject_clear);
    {
        let mut kept = lock(&KEPT);
        if let Some(i) = kept.iter().position(|(k, _)| *k == key) {
            let e = kept.remove(i);
            let a = e.1.clone();
            kept.push(e);
            return Some(a);
        }
    }
    let far = farness(px, w, h);
    if ctl.cancelled() {
        return None;
    }
    let subject = if keep_subject_clear { guide::subject(px, w, h) } else { None };
    if ctl.cancelled() {
        return None;
    }
    let luma: Vec<f32> = px.iter().map(|p| (0.299 * p[0] + 0.587 * p[1] + 0.114 * p[2]) * p[3]).collect();
    let diag = ((w * w + h * h) as f32).sqrt();
    let bloom = guide::blur(&luma.iter().map(|l| ((l - 0.8) * 5.0).max(0.0)).collect::<Vec<_>>(), w, h, diag * 0.02);
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let a = Arc::new(Analysis { id, far, subject, luma, bloom });
    let mut kept = lock(&KEPT);
    if kept.len() >= KEEP {
        kept.remove(0);
    }
    kept.push((key, a.clone()));
    Some(a)
}

/// Taps per pass of the beam blur.
const TAPS: usize = 8;

/// One pass of a radial blur toward the light at `(lx, ly)`: every pixel averages `TAPS` samples of
/// `src` on its way toward the light over `span` of that way, weighted by `decay` from the pixel
/// outward. Rows run in parallel.
#[allow(clippy::too_many_arguments)]
fn radial_pass(src: &[f32], w: usize, h: usize, lx: f32, ly: f32, span: f32, decay: f32, ctl: &Interrupt) -> Option<Vec<f32>> {
    let mut out = vec![0.0f32; w * h];
    let row = |(y, line): (usize, &mut [f32])| {
        if ctl.cancelled() {
            return;
        }
        let fy = y as f32 + 0.5;
        for (x, o) in line.iter_mut().enumerate() {
            let fx = x as f32 + 0.5;
            let (ddx, ddy) = (fx - lx, fy - ly);
            let (mut acc, mut wsum) = (0.0f32, 0.0f32);
            for k in 0..TAPS {
                let t = (k as f32 + 0.5) / TAPS as f32 * span;
                let wk = 1.0 - t * decay;
                acc += sample_plane(src, w, h, fx - ddx * t - 0.5, fy - ddy * t - 0.5) * wk;
                wsum += wk;
            }
            *o = acc / wsum.max(1e-3);
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    {
        use rayon::prelude::*;
        out.par_chunks_mut(w.max(1)).enumerate().for_each(row);
    }
    #[cfg(target_arch = "wasm32")]
    out.chunks_mut(w.max(1)).enumerate().for_each(row);
    (!ctl.cancelled()).then_some(out)
}

/// fork(pixel-effects): the beams: open, bright parts between each pixel and the light, blurred toward the light in
/// three passes of [`TAPS`] samples, the first over the whole reach and each next over an
/// eighth of the last: as smooth as one march of 512 samples (no steps in long beams) for 24
/// (UPSTREAM.md › Light and retro effects › Volumetric Light speed).
fn beams(open: &[f32], w: usize, h: usize, lx: f32, ly: f32, reach: f32, ctl: &Interrupt) -> Option<Vec<f32>> {
    let a = radial_pass(open, w, h, lx, ly, reach, 0.6, ctl)?;
    let b = radial_pass(&a, w, h, lx, ly, reach / TAPS as f32, 0.0, ctl)?;
    radial_pass(&b, w, h, lx, ly, reach / (TAPS * TAPS) as f32, 0.0, ctl)
}

fn beams_for(a: &Arc<Analysis>, open: &[f32], w: usize, h: usize, light: (f32, f32), length: f32, ctl: &Interrupt) -> Option<Arc<Vec<f32>>> {
    static KEPT: Mutex<Vec<Beams>> = Mutex::new(Vec::new());
    let id = a.id;
    let (lk, len) = ((light.0.to_bits(), light.1.to_bits()), length.to_bits());
    if let Some(b) = lock(&KEPT).iter().find(|b| b.analysis == id && b.light == lk && b.length == len) {
        return Some(b.plane.clone());
    }
    let plane = Arc::new(beams(open, w, h, light.0, light.1, length.min(1.0), ctl)?);
    let mut kept = lock(&KEPT);
    if kept.len() >= 2 {
        kept.remove(0);
    }
    kept.push(Beams { analysis: id, light: lk, length: len, plane: plane.clone() });
    Some(plane)
}

/// Guide planes: 0 wash, 1–3 haze colour, 4–6 light, 7 the picture's luma (for the edge-aware
/// enlargement in [`kernel`]).
const PLANES: usize = 8;

/// The settings as numbers, for a guide `w × h` (`0..=1` amounts; the light and radii in guide
/// pixels). fork(pixel-effects): one place for the CPU guide and the GPU pass (UPSTREAM.md ›
/// Light and retro effects › Light effects on the GPU).
struct Light {
    intensity: f32,
    length: f32,
    haze: f32,
    shafts: f32,
    lx: f32,
    ly: f32,
    core_r: f32,
    scatter_r: f32,
    col: [f32; 3],
}

impl Light {
    fn new(s: &Settings, w: usize, h: usize) -> Self {
        let pct = |v: f32, d: f32| clampf(v, 0.0, 100.0, d) / 100.0;
        let (intensity, length, haze, size, shafts) = (pct(s.intensity, 0.3), pct(s.length, 0.4), pct(s.haze, 0.6), pct(s.size, 0.2), pct(s.shafts, 0.0));
        let diag = ((w * w + h * h) as f32).sqrt();
        let core_r = (size * 0.25 + 0.01) * diag;
        Light {
            intensity,
            length,
            haze,
            shafts,
            lx: clampf(s.center_x, -4.0, 5.0, 0.5) * w as f32,
            ly: clampf(s.center_y, -4.0, 5.0, 0.2) * h as f32,
            core_r,
            scatter_r: core_r * (1.5 + length * 8.0),
            col: s.color.map(|v| clampf(v, 0.0, 1.0, 1.0)),
        }
    }

    /// Beams are drawn at all.
    fn beams(&self) -> bool {
        self.length > 0.0 && self.intensity > 0.0
    }
}

/// The haze per guide pixel: thicker with distance past Distance, none on the subject.
fn fog_plane(s: &Settings, a: &Analysis, haze: f32) -> Vec<f32> {
    let pct = |v: f32, d: f32| clampf(v, 0.0, 100.0, d) / 100.0;
    let mut far = a.far.clone();
    equalize(&mut far, pct(s.depth_contrast, 0.0));
    let mut sorted = far.clone();
    sorted.sort_by(f32::total_cmp);
    let start = sorted.get(((sorted.len().max(1) - 1) as f32 * pct(s.distance, 0.3)) as usize).copied().unwrap_or(0.3);
    drop(sorted);
    let fog_end = start + 0.35 * (1.0 - start) + 0.05;
    let subject = a.subject.as_deref();
    far.iter().enumerate().map(|(i, f)| haze * smoothstep(start, fog_end, *f) * (1.0 - subject.and_then(|m| m.get(i)).copied().unwrap_or(0.0))).collect()
}

/// The open, bright parts the beams come from, per guide pixel (`subject` at the same size).
fn open_plane(luma: &[f32], subject: Option<&[f32]>) -> Vec<f32> {
    luma.iter().enumerate().map(|(i, l)| smoothstep(0.35, 0.9, *l) * (1.0 - subject.and_then(|m| m.get(i)).copied().unwrap_or(0.0))).collect()
}

/// The shafts' streaks for a pixel at `(dx, dy)` from the light: 96 sectors of noise. Mirrored by
/// `shafts()` in the GPU pass.
fn shaft_noise(dx: f32, dy: f32, shafts: f32) -> f32 {
    let ang = dy.atan2(dx) / std::f32::consts::TAU * 96.0;
    let (a0, t) = (ang.floor(), ang.fract());
    let nz = hash01(a0 as i32, 0, 7, 3) * (1.0 - t) + hash01(a0 as i32 + 1, 0, 7, 3) * t;
    1.0 - shafts + shafts * nz * nz * 2.0
}

pub(crate) fn prepare(s: &Settings, surface: &Surface, bounds: Rect, ctl: &Interrupt) -> Guide {
    let (px, w, h, step) = guide::read(surface, bounds, SIDE);
    let n = w * h;
    if n == 0 || px.len() < n || ctl.cancelled() {
        return Guide::default();
    }
    let Some(a) = analyse(&px, w, h, s.keep_subject_clear, ctl) else { return Guide::default() };
    drop(px);
    let l = Light::new(s, w, h);
    let far = fog_plane(s, &a, l.haze);
    let subject = a.subject.as_deref();
    let beam_plane = if l.beams() {
        let open = open_plane(&a.luma, subject.map(Vec::as_slice));
        match beams_for(&a, &open, w, h, (l.lx, l.ly), l.length, ctl) {
            Some(b) => Some(b),
            None => return Guide::default(),
        }
    } else {
        None
    };
    let at = |i: usize| -> [f32; PLANES] {
        let (x, y) = (i % w, i / w);
        let (ddx, ddy) = (x as f32 + 0.5 - l.lx, y as f32 + 0.5 - l.ly);
        let r = (ddx * ddx + ddy * ddy).sqrt();
        let core = (-(r / l.core_r).powi(2)).exp();
        let scatter = 1.0 / (1.0 + (r / l.scatter_r).powi(2));
        let fog = far.get(i).copied().unwrap_or(0.0);
        let mut beam = beam_plane.as_ref().and_then(|b| b.get(i)).copied().unwrap_or(0.0);
        if l.shafts > 0.0 {
            beam *= shaft_noise(ddx, ddy, l.shafts);
        }
        beam *= scatter.sqrt();
        let wash = fog * 0.7;
        let fog_light = 0.25 + 0.75 * scatter * (l.intensity + 0.3);
        let light = l.intensity * 2.0 * (core * 0.9 + fog * scatter * 1.1 + beam * (0.4 + fog)) + a.bloom.get(i).copied().unwrap_or(0.0) * fog * 0.5;
        let lu = a.luma.get(i).copied().unwrap_or(0.0);
        let col = l.col;
        [wash, col[0] * fog_light * wash, col[1] * fog_light * wash, col[2] * fog_light * wash, col[0] * light, col[1] * light, col[2] * light, lu]
    };
    #[cfg(not(target_arch = "wasm32"))]
    let values: Vec<[f32; PLANES]> = {
        use rayon::prelude::*;
        (0..n).into_par_iter().map(at).collect()
    };
    #[cfg(target_arch = "wasm32")]
    let values: Vec<[f32; PLANES]> = (0..n).map(at).collect();
    if ctl.cancelled() {
        return Guide::default();
    }
    let planes: Vec<Vec<f32>> = (0..PLANES).map(|k| values.iter().map(|v| v[k]).collect()).collect();
    Guide(super::arc(GuideData { rect: bounds, step: step as f32, w, h, planes, bytes: Vec::new() }))
}

/// fork(pixel-effects): what the GPU pass needs (UPSTREAM.md › Light and retro effects ›
/// Volumetric Light on the GPU): the picture read once at twice the guide's size, halved for the
/// analysis (kept as on the CPU), the haze, luma and highlights at that size, and the open, bright
/// parts at the larger size for the beams, which the GPU blurs itself. The light's shape is worked
/// out per pixel there. `None` when cancelled or the picture is empty.
pub(crate) fn prepare_gpu(s: &Settings, surface: &Surface, bounds: Rect, ctl: &Interrupt) -> Option<super::gpu::Volumetric> {
    let (fine, fw, fh, fstep) = guide::read(surface, bounds, SIDE * 2);
    if fw * fh == 0 || fine.len() < fw * fh || ctl.cancelled() {
        return None;
    }
    let (px, w, h) = halve(&fine, fw, fh);
    let step = fstep * 2;
    let a = analyse(&px, w, h, s.keep_subject_clear, ctl)?;
    drop(px);
    let l = Light::new(s, w, h);
    let fog = fog_plane(s, &a, l.haze);
    let coarse = GuideData { rect: bounds, step: step as f32, w, h, planes: vec![fog, a.luma.clone(), a.bloom.clone()], bytes: Vec::new() };
    let open = if l.beams() {
        let subject = a.subject.as_deref();
        let at = |i: usize| -> f32 {
            let p = fine.get(i).copied().unwrap_or_default();
            let lu = (0.299 * p[0] + 0.587 * p[1] + 0.114 * p[2]) * p[3];
            let m = subject.map_or(0.0, |m| sample_plane(m, w, h, ((i % fw) as f32 + 0.5) / 2.0 - 0.5, ((i / fw) as f32 + 0.5) / 2.0 - 0.5));
            smoothstep(0.35, 0.9, lu) * (1.0 - m)
        };
        #[cfg(not(target_arch = "wasm32"))]
        let plane: Vec<f32> = {
            use rayon::prelude::*;
            (0..fw * fh).into_par_iter().map(at).collect()
        };
        #[cfg(target_arch = "wasm32")]
        let plane: Vec<f32> = (0..fw * fh).map(at).collect();
        Some(std::sync::Arc::new(GuideData { rect: bounds, step: fstep as f32, w: fw, h: fh, planes: vec![plane], bytes: Vec::new() }))
    } else {
        None
    };
    if ctl.cancelled() {
        return None;
    }
    let k = step as f32;
    let doc = |v: f32, o: i32| o as f32 + v * k;
    Some(super::gpu::Volumetric {
        coarse: std::sync::Arc::new(coarse),
        open,
        light: [doc(l.lx, bounds.x0), doc(l.ly, bounds.y0)],
        core_r: l.core_r * k,
        scatter_r: l.scatter_r * k,
        intensity: l.intensity,
        shafts: l.shafts,
        reach: l.length.min(1.0),
        color: l.col,
    })
}

/// Box-halves `w × h` pixels.
fn halve(px: &[[f32; 4]], w: usize, h: usize) -> (Vec<[f32; 4]>, usize, usize) {
    let (ow, oh) = (w.div_ceil(2), h.div_ceil(2));
    let mut out = Vec::with_capacity(ow * oh);
    for oy in 0..oh {
        for ox in 0..ow {
            let mut acc = [0.0f32; 4];
            let mut n = 0.0f32;
            for y in oy * 2..(oy * 2 + 2).min(h) {
                for x in ox * 2..(ox * 2 + 2).min(w) {
                    if let Some(p) = px.get(y * w + x) {
                        for c in 0..4 {
                            acc[c] += p[c];
                        }
                        n += 1.0;
                    }
                }
            }
            out.push(acc.map(|v| v / n.max(1.0)));
        }
    }
    (out, ow, oh)
}

/// How far apart two lumas may be and still count as the same surface when the guide is
/// enlarged.
const EDGE: f32 = 0.08;

/// fork(pixel-effects): the guide's four nearest samples around document position `(x, y)` and their weights:
/// bilinear, each times how close its luma is to `luma` (joint bilateral enlargement), so the
/// haze and light stop at the picture's own edges instead of blurring 8× across them.
fn taps(g: &GuideData, x: f32, y: f32, luma: f32) -> [(usize, f32); 4] {
    let (w, h) = (g.w, g.h);
    if w == 0 || h == 0 {
        return [(0, 0.0); 4];
    }
    let fx = ((x - g.rect.x0 as f32) / g.step - 0.5).clamp(0.0, (w - 1) as f32);
    let fy = ((y - g.rect.y0 as f32) / g.step - 0.5).clamp(0.0, (h - 1) as f32);
    let fx = if fx.is_finite() { fx } else { 0.0 };
    let fy = if fy.is_finite() { fy } else { 0.0 };
    let (x0, y0) = (fx as usize, fy as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
    let lp = g.planes.get(7);
    let mut t = [(y0 * w + x0, (1.0 - tx) * (1.0 - ty)), (y0 * w + x1, tx * (1.0 - ty)), (y1 * w + x0, (1.0 - tx) * ty), (y1 * w + x1, tx * ty)];
    let mut sum = 0.0f32;
    for (i, wt) in t.iter_mut() {
        let d = lp.and_then(|p| p.get(*i)).map_or(0.0, |l| (l - luma) / EDGE);
        *wt *= 0.02 + (-d * d).exp();
        sum += *wt;
    }
    if sum > 0.0 {
        for (_, wt) in t.iter_mut() {
            *wt /= sum;
        }
    }
    t
}

pub(crate) fn kernel(s: &Settings, src: &Image, out: Rect, ctx: &Ctx) -> Vec<f32> {
    let n = src.ch;
    let (ow, oh) = (out.width() as usize, out.height() as usize);
    let mut data = super::copy_out(src, out);
    let Some(g) = s.guide.0.as_deref() else { return data };
    if n == 0 || data.len() < ow * oh * n || g.planes.len() < PLANES {
        return data;
    }
    let plane = |k: usize, t: &[(usize, f32); 4]| g.planes.get(k).map_or(0.0, |p| t.iter().map(|(i, wt)| p.get(*i).copied().unwrap_or(0.0) * wt).sum());
    for y in out.y0..out.y1 {
        for x in out.x0..out.x1 {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let i = ((y - out.y0) as usize * ow + (x - out.x0) as usize) * n;
            if let Some(px) = data.get_mut(i..i + n) {
                let mut c = rgba(ctx, px);
                if !ctx.alpha {
                    c[3] = 1.0;
                }
                let t = taps(g, fx, fy, (0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]) * c[3]);
                let wash = plane(0, &t).clamp(0.0, 1.0);
                let fog = [plane(1, &t), plane(2, &t), plane(3, &t)];
                let light = [plane(4, &t), plane(5, &t), plane(6, &t)];
                for k in 0..3 {
                    c[k] = c[k] * (1.0 - wash) + fog[k];
                }
                set_rgba(ctx, px, super::rim::screen(c, light));
            }
        }
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_color::{ColorMode, PixelFormat, SampleType};

    #[test]
    fn brightest_near_the_light() {
        let b = Rect::new(0, 0, 80, 60);
        let fmt = PixelFormat::new(ColorMode::Rgb, SampleType::F32, false);
        let mut surf = Surface::new(fmt);
        surf.write_region(b, &vec![0.2f32; 80 * 60 * 3]);
        let s = Settings { center_x: 0.25, center_y: 0.25, ..Settings::default() };
        let s = Settings { guide: prepare(&s, &surf, b, &Interrupt::NONE), ..s };
        let src = Image::read(&surf, b);
        let ctx = Ctx { bounds: b, mode: ColorMode::Rgb, alpha: false };
        let o = kernel(&s, &src, b, &ctx);
        let at = |x: usize, y: usize| o[(y * 80 + x) * 3 + 1];
        assert!(at(20, 15) > at(75, 55) + 0.05);
        assert!(at(20, 15) > 0.25);
    }

    #[test]
    fn haze_stops_at_the_subjects_edge() {
        // A white cut-out on the left (the subject, from its alpha), empty on the right. The guide
        // is 8× smaller than the picture; the haze around the subject must not creep onto it.
        let (w, h) = (6144, 64);
        let b = Rect::new(0, 0, w, h);
        let fmt = PixelFormat::new(ColorMode::Rgb, SampleType::F32, true);
        let mut surf = Surface::new(fmt);
        let edge = (w / 2 + 3) as usize;
        let px: Vec<f32> = (0..(w * h) as usize).flat_map(|i| if (i % w as usize) < edge { [1.0f32; 4] } else { [0.0; 4] }).collect();
        surf.write_region(b, &px);
        let s = Settings { intensity: 0.0, length: 0.0, haze: 100.0, distance: 0.0, keep_subject_clear: true, ..Settings::default() };
        let s = Settings { guide: prepare(&s, &surf, b, &Interrupt::NONE), ..s };
        let src = Image::read(&surf, b);
        let ctx = Ctx { bounds: b, mode: ColorMode::Rgb, alpha: true };
        let o = kernel(&s, &src, b, &ctx);
        let at = |x: usize| o[(10 * w as usize + x) * 4];
        assert!((at(edge - 1) - at(edge - 300)).abs() < 0.05, "{} vs {}", at(edge - 1), at(edge - 300));
    }
}
