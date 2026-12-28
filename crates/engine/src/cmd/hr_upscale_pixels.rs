//! fork(ai-upscale): one picture or mask enlarged by an AI model for AI Upscale (`hr_upscale_layers.rs`
//! decides which ones): the model sees plain 0–1 colours without holes, and transparency is
//! enlarged as a picture of its own, so a cut-out's edge gets as sharp as what it cuts out.

use photocraft_color::convert::{linear_to_srgb, srgb_to_linear};
use photocraft_color::{ColorMode, PixelFormat, SampleType};
use photocraft_geom::Rect;
use photocraft_ml::Image;
use photocraft_raster::Surface;

use crate::jobs::JobCtx;
use crate::{EngineError, Result};

/// Enlarges `image` by `scale`: `(image, scale, skip, tick, sink)`, as `photocraft_ml::upscaler_run`.
pub(crate) type Enlarge =
    dyn Fn(Image<'_>, usize, &dyn Fn(usize, usize, usize) -> bool, &dyn Fn(f32) -> bool, &mut dyn FnMut(usize, &[[f32; 3]])) -> Result<()>;

/// What does the enlarging, and how far it is.
pub(crate) struct Tools<'a> {
    pub colour: &'a Enlarge,
    /// For transparency and masks; `None` enlarges those plainly.
    pub plane: Option<&'a Enlarge>,
    pub ctx: &'a JobCtx,
    /// Pixels to enlarge in all, and those done.
    pub total: f64,
    pub done: std::cell::Cell<f64>,
}

impl Tools<'_> {
    fn run(
        &self,
        by: &Enlarge,
        img: Image<'_>,
        scale: usize,
        skip: &dyn Fn(usize, usize, usize) -> bool,
        sink: &mut dyn FnMut(usize, &[[f32; 3]]),
    ) -> Result<()> {
        let size = img.w as f64 * img.h as f64;
        let before = self.done.get();
        let tick = |share: f32| {
            self.ctx.progress((0.98 * (before + size * f64::from(share)) / self.total.max(1.0)).min(0.98) as f32, "");
            !self.ctx.cancelled()
        };
        by(img, scale, skip, &tick, sink)?;
        self.done.set(before + size);
        self.ctx.check()
    }
}

/// Empty pixels read around a cut-out, so its edge isn't at the picture's edge.
const MARGIN: i32 = 8;
/// A pixel this transparent has no colour worth showing the model.
const CLEAR: f32 = 0.02;

/// Whether the models can work on pixels like these.
pub(crate) fn supported(f: &PixelFormat) -> bool {
    matches!((f.mode, f.mode.color_channels()), (ColorMode::Rgb, 3) | (ColorMode::Grayscale, 1))
}

/// `surf`'s content and some pixels around it, but nothing past a canvas edge it touches (a picture
/// that fills the canvas stays solid to the border).
fn area(surf: &Surface, canvas: Rect) -> Rect {
    let b = surf.content_bounds();
    let side = |at: i32, edge: i32, step: i32| if at == edge { at } else { at.saturating_add(step) };
    if b.is_empty() {
        return b;
    }
    Rect::new(side(b.x0, canvas.x0, -MARGIN), side(b.y0, canvas.y0, -MARGIN), side(b.x1, canvas.x1, MARGIN), side(b.y1, canvas.y1, MARGIN))
}

/// How many pixels, at most, [`picture`] or [`mask`] has to enlarge for `surf`.
pub(crate) fn work(surf: &Surface) -> f64 {
    let b = surf.content_bounds();
    let runs = if surf.format().alpha { 2.0 } else { 1.0 };
    let side = |n: u32| f64::from(n) + if n == 0 { 0.0 } else { 2.0 * f64::from(MARGIN) };
    side(b.width()) * side(b.height()) * runs
}

fn scaled(r: Rect, scale: usize) -> Rect {
    let k = |v: i32| v.saturating_mul(scale as i32);
    Rect::new(k(r.x0), k(r.y0), k(r.x1), k(r.y1))
}

fn band(at: Rect, first: usize, rows: usize) -> Rect {
    let y = at.y0.saturating_add(first as i32);
    Rect::new(at.x0, y, at.x1, y.saturating_add(rows as i32))
}

fn wrote(r: std::result::Result<(), photocraft_raster::AllocationError>, kept: &mut Result<()>) {
    if let (Err(e), Ok(())) = (r, &kept) {
        *kept = Err(EngineError::Other(format!("not enough memory for the enlarged picture: {e}")));
    }
}

/// `surf` (a layer's pixels) enlarged by `scale` about the document's origin.
pub(crate) fn picture(surf: &Surface, canvas: Rect, scale: usize, tools: &Tools<'_>) -> Result<Surface> {
    let fmt = surf.format();
    if !supported(&fmt) {
        return Err(EngineError::Other("AI Upscale works on RGB and Grayscale pictures".into()));
    }
    let mut out = Surface::new(fmt);
    let n = fmt.channels();
    let colours = fmt.mode.color_channels();
    let solid = |px: &[f32]| !fmt.alpha || px.chunks_exact(n).all(|p| p.last().is_none_or(|a| *a >= 1.0));
    let mut from = surf.content_bounds();
    if from.is_empty() {
        return Ok(out);
    }
    let bytes = [from.width() as u64, from.height() as u64, (scale * scale) as u64, fmt.bytes_per_pixel() as u64].into_iter().fold(1u64, u64::saturating_mul);
    if bytes > crate::image_cmds::MAX_RESAMPLE_BYTES {
        return Err(EngineError::Other(format!("a picture of {} x {} px is too large to enlarge {scale} times", from.width(), from.height())));
    }
    let mut px = surf.read_region(from);
    let opaque = solid(&px);
    if !opaque {
        from = area(surf, canvas);
        px = surf.read_region(from);
    }
    let (w, h) = (from.width() as usize, from.height() as usize);
    // 32-bit pictures hold light, not screen values, and highlights past white.
    let linear = fmt.sample == SampleType::F32;
    let encode = |v: f32| if linear { linear_to_srgb(v.clamp(0.0, 1.0)) } else { v.clamp(0.0, 1.0) };
    let grey = colours == 1;
    let rgb = |p: &[f32]| if grey { [p.first().copied().unwrap_or(0.0); 3] } else { [0, 1, 2].map(|c| p.get(c).copied().unwrap_or(0.0)) };
    let mut image: Vec<[f32; 3]> = px.chunks_exact(n).map(|p| rgb(p).map(encode)).collect();
    let alpha: Vec<f32> = if opaque { Vec::new() } else { px.chunks_exact(n).map(|p| p.last().copied().unwrap_or(1.0)).collect() };
    let glow: Vec<[f32; 3]> = if linear && px.chunks_exact(n).any(|p| rgb(p).iter().any(|v| *v > 1.0)) {
        px.chunks_exact(n).map(|p| rgb(p).map(|v| if v.is_finite() { (v - 1.0).max(0.0) } else { 0.0 })).collect()
    } else {
        Vec::new()
    };
    drop(px);
    if !opaque {
        // What is see-through continues the colours around it instead of reading as black.
        let clear: Vec<bool> = alpha.iter().map(|a| *a < CLEAR).collect();
        super::hr_genfill_prep::fill_unknown(&mut image, &clear, w, h);
    }
    let to = scaled(from, scale);
    let nothing = |x: usize, y: usize, side: usize| !opaque && all(&alpha, w, h, x, y, side, |a| a <= 0.0);
    let mut kept = Ok(());
    let mut row = Vec::new();
    tools.run(tools.colour, Image { w, h, px: &image }, scale, &nothing, &mut |first, rows| {
        row.clear();
        for (i, p) in rows.iter().enumerate() {
            let p = if linear { p.map(srgb_to_linear) } else { *p };
            let g = if glow.is_empty() { [0.0; 3] } else { smooth(&glow, w, h, i % (w * scale), first + i / (w * scale), scale) };
            let p = [p[0] + g[0], p[1] + g[1], p[2] + g[2]];
            if grey {
                row.push((p[0] + p[1] + p[2]) / 3.0);
            } else {
                row.extend_from_slice(&p);
            }
            if fmt.alpha {
                row.push(1.0);
            }
        }
        wrote(out.try_write_region(band(to, first, rows.len() / (w * scale).max(1)), &row), &mut kept);
    })?;
    kept?;
    if !opaque {
        drop(image);
        let mut kept = Ok(());
        plane(&alpha, w, h, scale, tools, &mut |first, values| {
            let at = band(to, first, values.len() / (w * scale).max(1));
            let mut px = out.read_region(at);
            for (p, a) in px.chunks_exact_mut(n).zip(values) {
                if *a <= 0.0 {
                    p.fill(0.0);
                } else if let Some(last) = p.last_mut() {
                    *last = *a;
                }
            }
            wrote(out.try_write_region(at, &px), &mut kept);
        })?;
        kept?;
        out.prune();
    }
    Ok(out)
}

/// `surf` (a mask) enlarged by `scale`; `None` when masks are enlarged plainly.
pub(crate) fn mask(surf: &Surface, canvas: Rect, scale: usize, tools: &Tools<'_>) -> Result<Option<Surface>> {
    let from = area(surf, canvas);
    if tools.plane.is_none() || from.is_empty() || surf.channels() != 1 {
        return Ok(None);
    }
    let (w, h) = (from.width() as usize, from.height() as usize);
    let values = surf.read_region(from);
    let to = scaled(from, scale);
    let mut out = Surface::with_default(surf.format(), &surf.default_pixel());
    let mut kept = Ok(());
    plane(&values, w, h, scale, tools, &mut |first, v| wrote(out.try_write_region(band(to, first, v.len() / (w * scale).max(1)), v), &mut kept))?;
    kept?;
    out.prune();
    Ok(Some(out))
}

/// `values` (0–1) enlarged as a picture; where they are flat they stay exactly what they are.
fn plane(values: &[f32], w: usize, h: usize, scale: usize, tools: &Tools<'_>, sink: &mut dyn FnMut(usize, &[f32])) -> Result<()> {
    let wide = (w * scale).max(1);
    let Some(by) = tools.plane else {
        let mut row = Vec::with_capacity(wide);
        for y in 0..h * scale {
            row.clear();
            row.extend((0..wide).map(|x| smooth(values, w, h, x, y, scale)));
            sink(y, &row);
        }
        return tools.ctx.check();
    };
    let flat = |x: usize, y: usize, side: usize| {
        let v = values.get(y * w + x).copied().unwrap_or(0.0);
        all(values, w, h, x, y, side, |o| o == v)
    };
    let image: Vec<[f32; 3]> = values.iter().map(|v| [*v; 3]).collect();
    // Source rows are asked for once per `scale` rows: which of their pixels lie in a flat area.
    let mut calm: (usize, Vec<Option<f32>>) = (usize::MAX, Vec::new());
    let mut out = Vec::new();
    tools.run(by, Image { w, h, px: &image }, scale, &flat, &mut |first, rows| {
        out.clear();
        for (i, p) in rows.iter().enumerate() {
            let (x, y) = (i % wide / scale, (first + i / wide) / scale);
            if calm.0 != y {
                calm = (y, (0..w).map(|x| calm_at(values, w, h, x, y)).collect());
            }
            out.push(calm.1.get(x).copied().flatten().unwrap_or_else(|| ((p[0] + p[1] + p[2]) / 3.0).clamp(0.0, 1.0)));
        }
        sink(first, &out);
    })
}

/// The value at a pixel when it is the same two pixels around.
fn calm_at(values: &[f32], w: usize, h: usize, x: usize, y: usize) -> Option<f32> {
    let v = values.get(y * w + x).copied()?;
    let (x0, y0) = (x.saturating_sub(2), y.saturating_sub(2));
    (y0..(y + 3).min(h)).all(|y| values.get(y * w + x0..y * w + (x + 3).min(w)).is_some_and(|r| r.iter().all(|o| *o == v))).then_some(v)
}

/// Whether `ok` holds for the square of `side` at (`x`, `y`), as far as it lies in the picture.
fn all(values: &[f32], w: usize, h: usize, x: usize, y: usize, side: usize, ok: impl Fn(f32) -> bool) -> bool {
    let x1 = x.saturating_add(side).min(w);
    (y..y.saturating_add(side).min(h)).all(|y| values.get(y * w + x.min(x1)..y * w + x1).is_none_or(|r| r.iter().all(|v| ok(*v))))
}

/// A value that can be blended: a number, or a colour.
trait Mix: Copy + Default {
    fn add(self, o: Self, k: f32) -> Self;
}
impl Mix for f32 {
    fn add(self, o: Self, k: f32) -> Self {
        self + o * k
    }
}
impl Mix for [f32; 3] {
    fn add(self, o: Self, k: f32) -> Self {
        [self[0] + o[0] * k, self[1] + o[1] * k, self[2] + o[2] * k]
    }
}

/// The enlarged pixel (`x`, `y`) between its four neighbours in `v`.
fn smooth<T: Mix>(v: &[T], w: usize, h: usize, x: usize, y: usize, scale: usize) -> T {
    let split = |at: usize, n: usize| {
        let p = ((at as f32 + 0.5) / scale.max(1) as f32 - 0.5).max(0.0);
        let i = (p as usize).min(n.saturating_sub(1));
        (i, (i + 1).min(n.saturating_sub(1)), p - i as f32)
    };
    let ((x0, x1, fx), (y0, y1, fy)) = (split(x, w), split(y, h));
    let at = |x: usize, y: usize| v.get(y * w + x).copied().unwrap_or_default();
    T::default().add(at(x0, y0), (1.0 - fx) * (1.0 - fy)).add(at(x1, y0), fx * (1.0 - fy)).add(at(x0, y1), (1.0 - fx) * fy).add(at(x1, y1), fx * fy)
}
