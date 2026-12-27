use super::filters::smart;
use super::source::{
    SourceImage, cache_get, cache_key, cache_put, convert_svg_source, linear_light, source_bytes, source_image, source_image_in, source_surface_from_buffer, svg_source_image_in, vector_scale,
};
use super::{
    Affine, Arc, BlendMode, Document, EngineError, Homography, JobCtx, Layer, LayerContent, LayerId, PixelFormat, Rect, Result, SmartFilter, SmartObject,
    SmartSource, Stage, StageKey, Surface, Value, affine_homography, decode_source, other, placement, stack_cache,
};
use std::sync::Mutex;

/// Layer › Smart Objects › Stack Mode: the source's layers (or, when it holds a single group, the
/// group's layers) combined per pixel with `mode`. Cached like [`source_image`], keyed by mode.
pub fn stack_image(file_name: &str, bytes: &[u8], fmt: PixelFormat, mode: photocraft_doc::StackMode, linear: bool) -> Result<SourceImage> {
    use photocraft_algo::stack::Stat;
    let mut key = cache_key(bytes, fmt);
    key.0 = *blake3::hash(&[&key.0[..], b"stack:", mode.id().as_bytes(), if linear { b"linear" } else { b"" }].concat()).as_bytes();
    if let Some(img) = cache_get(&key) {
        return Ok(img);
    }
    let doc = decode_source(file_name, bytes)?;
    let layers: &[Layer] = match doc.layers.as_slice() {
        [only] if only.is_group() => only.children().unwrap_or_default(),
        all => all,
    };
    let bounds = doc.bounds();
    // An SVG opens with one layer per shape, and every visible one gets its own float frame:
    // they may take 1 GiB together, the SVG import's own budget, before any is rendered.
    if photocraft_io::svg::is_svg(bytes) {
        let visible = u64::try_from(layers.iter().filter(|l| l.visible).count()).unwrap_or(u64::MAX);
        let frame_bytes = doc.size.area().saturating_mul(16);
        if visible.saturating_mul(frame_bytes) > 1 << 30 {
            return Err(EngineError::Other("the SVG has too many shapes for Stack Mode at this size".into()));
        }
    }
    let frames: Vec<Vec<[f32; 4]>> = layers
        .iter()
        .filter(|l| l.visible)
        .map(|l| {
            let mut one = l.clone();
            one.blend = BlendMode::Normal;
            one.clipped = false;
            photocraft_compose::render_layer(&one, bounds).into_px()
        })
        .collect();
    if frames.is_empty() {
        return Err(EngineError::Other("the smart object's contents have no visible layers".into()));
    }
    let stat = match mode {
        photocraft_doc::StackMode::Entropy => Stat::Entropy,
        photocraft_doc::StackMode::Kurtosis => Stat::Kurtosis,
        photocraft_doc::StackMode::Maximum => Stat::Maximum,
        photocraft_doc::StackMode::Mean => Stat::Mean,
        photocraft_doc::StackMode::Median => Stat::Median,
        photocraft_doc::StackMode::Minimum => Stat::Minimum,
        photocraft_doc::StackMode::Range => Stat::Range,
        photocraft_doc::StackMode::Skewness => Stat::Skewness,
        photocraft_doc::StackMode::StandardDeviation => Stat::StandardDeviation,
        photocraft_doc::StackMode::Summation => Stat::Summation,
        photocraft_doc::StackMode::Variance => Stat::Variance,
    };
    let buf = photocraft_compose::Buffer { rect: bounds, px: photocraft_algo::stack::combine(&frames, stat) };
    let img = SourceImage { surface: Arc::new(source_surface_from_buffer(&doc, &buf, fmt, linear)?), bounds };
    cache_put(key, img.clone());
    Ok(img)
}

// ---------- rendering ----------

/// Mix a filter's result with its input, without stacking the same pixel coverage twice.
pub(super) fn blend_surfaces(base: &Surface, top: &Surface, mode: BlendMode, opacity: f32) -> Surface {
    if opacity <= 0.0 {
        return base.clone();
    }
    let fmt = base.format();
    let area = base.content_bounds().union(&top.content_bounds());
    let mut out = base.clone();
    if area.is_empty() {
        return out;
    }
    let n = fmt.channels();
    let (b, t) = (base.read_region(area), top.read_region(area));
    // Alpha-preserving filters edit the same coverage. A non-Normal filter that
    // changes coverage (e.g. blur) must also retain input-only pixels and admit
    // filtered-only pixels, as Photoshop's Smart Filter blend oracles require.
    // Classify the whole result so unchanged pixels do not switch blend rules
    // independently at the edge of a blur.
    let composite_coverage = mode != BlendMode::Normal && fmt.alpha && b.chunks_exact(n).zip(t.chunks_exact(n)).any(|(bp, tp)| bp.last() != tp.last());
    let mut o = vec![0.0f32; b.len()];
    for ((bp, tp), op) in b.chunks_exact(n).zip(t.chunks_exact(n)).zip(o.chunks_exact_mut(n)) {
        let b = photocraft_raster::to_rgba(&fmt, bp);
        let t = photocraft_raster::to_rgba(&fmt, tp);
        if composite_coverage {
            let rgba = photocraft_color::blend::composite(mode, b, t, opacity);
            photocraft_raster::from_rgba_into(&fmt, rgba, op);
            continue;
        }
        let cb = [b[0], b[1], b[2]];
        let ct = [t[0], t[1], t[2]];
        let color = if fmt.sample == photocraft_color::SampleType::F32 {
            photocraft_color::blend::blend_rgb_hdr(mode, cb, ct)
        } else {
            photocraft_color::blend::blend_rgb(mode, cb, ct)
        };
        // A filter edits this surface, rather than adding a second source-over layer. Mix
        // premultiplied results so alpha-preserving filters keep coverage at every opacity,
        // while Normal-mode filters that change coverage interpolate it too.
        let a = b[3] + (t[3] - b[3]) * opacity;
        let mut rgba = [0.0, 0.0, 0.0, a];
        if a > 0.0 {
            for c in 0..3 {
                rgba[c] = (cb[c] * b[3] * (1.0 - opacity) + color[c] * t[3] * opacity) / a;
            }
        }
        photocraft_raster::from_rgba_into(&fmt, rgba, op);
    }
    out.write_region(area, &o);
    out.prune();
    out
}

/// Runs the smart filter stack on the placed (unfiltered) content. A filter the session's
/// authority denies surfaces its error (the trusted compositor path has no gate installed, so
/// this reads ambiently only when the caller established one and it refuses).
pub fn apply_smart_filters(placed: &Surface, sm: &SmartObject, canvas: Rect) -> Result<Surface> {
    if !sm.filters_enabled || !sm.smart_filters.iter().any(|f| f.visible) {
        return Ok(placed.clone());
    }
    let mut cur = placed.clone();
    // Edge pixels repeat at the canvas ∪ placed-content edge, as for layer filters.
    let extent = canvas.union(&placed.content_bounds());
    for f in sm.smart_filters.iter().filter(|f| f.visible) {
        cur = apply_smart_filter(f, sm, &cur, filter_bounds(f, placed, canvas), extent, &JobCtx::new())?;
    }
    Ok(match sm.filter_mask.as_ref().filter(|m| m.enabled) {
        Some(m) => photocraft_compose::filter_mask::mix(placed, &cur, m),
        None => cur,
    })
}

/// The reference bounds of smart filter `f`. Render filters work within the smart object, as
/// Photoshop's do: Lens Flare's centre is a fraction of the object, and Clouds and Fibers fill it
/// and size their pattern by it. The object is its placed content's bounds (which leaves out
/// fully transparent edges of the source); the other filters use the canvas, as on a layer.
fn filter_bounds(f: &SmartFilter, placed: &Surface, canvas: Rect) -> Rect {
    match placed.content_bounds() {
        b if renders_in_object(f) && !b.is_empty() => b,
        _ => canvas,
    }
}

fn renders_in_object(f: &SmartFilter) -> bool {
    matches!(f.command.as_str(), "filter.render.clouds" | "filter.render.differenceClouds" | "filter.render.fibers" | "filter.render.lensFlare")
}

/// One visible smart filter over `cur`, blended with its blend mode and opacity. `Err` when the
/// requesting session's authority denies the filter's params: callers surface the error instead of
/// rendering (and caching) unfiltered pixels.
fn apply_smart_filter(f: &SmartFilter, sm: &SmartObject, cur: &Surface, canvas: Rect, extent: Rect, ctx: &JobCtx) -> Result<Surface> {
    let own = crate::fx_layer_cmds::run_params(&f.params); // fork(live-effects): live stage ids
    let params = crate::distort_cmds::placed_puppet_params(&f.command, &own, sm);
    let out = match crate::filters::apply_filter_to_surface_in(&f.command, &params, cur, canvas, None, extent, ctx)? {
        // Unknown ids (e.g. Photoshop filters we don't implement) leave the pixels alone.
        Some(out) => out,
        None => cur.clone(),
    };
    if f.blend == BlendMode::Normal && f.opacity >= 1.0 { Ok(out) } else { Ok(blend_surfaces(cur, &out, f.blend, f.opacity.clamp(0.0, 1.0))) }
}

/// The source placed in document pixels, before any smart filter.
pub(super) fn place(name: &str, bytes: &[u8], doc: &Document, sm: &SmartObject) -> Result<Surface> {
    let fmt = doc.pixel_format();
    // A vector source is rendered at the placement's scale, and the placement is divided by
    // that scale so the rendered pixels land where the source units would.
    if sm.stack_mode.is_none() && sm.warp.is_none() && photocraft_io::svg::is_svg(bytes) {
        let k = vector_scale(sm);
        let img = svg_source_image_in(bytes, doc, k)?;
        return Ok(match &sm.perspective {
            Some(p) => {
                let [h0, h1, h2, h3, h4, h5, h6, h7, h8] = *p;
                let h = Homography([h0 / k, h1 / k, h2, h3 / k, h4 / k, h5, h6 / k, h7 / k, h8]);
                crate::transform_cmds::check_budget(img.bounds, &h, "smart object", fmt)?;
                photocraft_algo::warp::place_source_projective(&img.surface, img.bounds, &h, None)?
            }
            None => {
                let [a, b, c, d, e, f] = sm.transform.m;
                let t = Affine { m: [a / k, b / k, c / k, d / k, e, f] };
                crate::transform_cmds::check_budget(img.bounds, &affine_homography(&t), "smart object", fmt)?;
                photocraft_algo::warp::place_source(&img.surface, img.bounds, &t, None)?
            }
        });
    }
    // fork(smart-objects-io): scaled up, contents with type or shapes are drawn at the new size
    // (hr_sharp_contents), and the placement divided by that factor, as for an SVG above.
    if sm.stack_mode.is_none()
        && sm.warp.is_none()
        && !photocraft_io::svg::is_svg(bytes)
        && let Some((img, kx, ky)) = super::hr_sharp_contents::scaled(name, bytes, fmt, vector_scale(sm), linear_light(doc))
    {
        return Ok(match &sm.perspective {
            Some(p) => {
                let [h0, h1, h2, h3, h4, h5, h6, h7, h8] = *p;
                let h = Homography([h0 / kx, h1 / ky, h2, h3 / kx, h4 / ky, h5, h6 / kx, h7 / ky, h8]);
                crate::transform_cmds::check_budget(img.bounds, &h, "smart object", fmt)?;
                photocraft_algo::warp::place_source_projective(&img.surface, img.bounds, &h, None)?
            }
            None => {
                let [a, b, c, d, e, f] = sm.transform.m;
                let t = Affine { m: [a / kx, b / kx, c / ky, d / ky, e, f] };
                crate::transform_cmds::check_budget(img.bounds, &affine_homography(&t), "smart object", fmt)?;
                photocraft_algo::warp::place_source(&img.surface, img.bounds, &t, None)?
            }
        });
    }
    let img = match sm.stack_mode {
        Some(mode) if photocraft_io::svg::is_svg(bytes) => convert_svg_source(stack_image(name, bytes, PixelFormat::RGBA32F, mode, false)?, doc)?,
        None if photocraft_io::svg::is_svg(bytes) => svg_source_image_in(bytes, doc, 1.0)?,
        Some(mode) => stack_image(name, bytes, fmt, mode, linear_light(doc))?,
        None => source_image_in(name, bytes, fmt, linear_light(doc))?,
    };
    // The placed stage is unclipped: a large enough placement (an image scaled to fill a huge
    // frame) would otherwise fill memory before any allocation could fail.
    let h = placement(sm);
    crate::transform_cmds::check_budget(img.bounds, &h, "smart object", fmt)?;
    // Through the warp (source space) and the transform in one pass; whole-pixel moves are exact.
    Ok(match &sm.perspective {
        Some(_) => photocraft_algo::warp::place_source_projective(&img.surface, img.bounds, &h, sm.warp.as_ref())?,
        None => photocraft_algo::warp::place_source(&img.surface, img.bounds, &sm.transform, sm.warp.as_ref())?,
    })
}

#[cfg(test)]
thread_local! { pub(crate) static DISPLAY_NATIVE_HASH_BYTES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }

/// BLAKE3 digests of native vector sources, remembered per source allocation so explicit
/// refreshes and warp source frames of shared contents hash a (up to 16 MiB) source once.
///
/// Entries hold a [`Weak`](std::sync::Weak), never a strong reference: the source buffer is freed
/// as soon as the document drops it, and only the small `Arc` header stays allocated until the
/// entry is pruned. That header pinning is what makes the address a sound identity: no other
/// `Arc` can be allocated there while the entry exists, and an `Arc` with a live `Weak` cannot be
/// mutated in place (`Arc::get_mut` fails, `Arc::make_mut` moves to a new allocation), so a
/// remembered digest always describes the bytes at that address. At most [`Self::CAPACITY`]
/// entries are kept, least recently used first out, and dead entries are pruned on every lookup.
pub(super) struct NativeDigests {
    pub(super) entries: Vec<(std::sync::Weak<Vec<u8>>, [u8; 32])>,
    capacity: usize,
}

impl NativeDigests {
    const CAPACITY: usize = 32;

    /// An empty cache holding at most `capacity` digests.
    pub(super) const fn new(capacity: usize) -> Self {
        Self { entries: Vec::new(), capacity }
    }

    /// The remembered digest of exactly this allocation, refreshing its recency.
    pub(super) fn get(&mut self, bytes: &Arc<Vec<u8>>) -> Option<[u8; 32]> {
        self.entries.retain(|(weak, _)| weak.strong_count() > 0);
        let index = self.entries.iter().position(|(weak, _)| std::ptr::eq(weak.as_ptr(), Arc::as_ptr(bytes)))?;
        let entry = self.entries.remove(index);
        let digest = entry.1;
        self.entries.push(entry);
        Some(digest)
    }

    /// Remember `digest` (computed from `bytes`), evicting the least recently used entry.
    pub(super) fn insert(&mut self, bytes: &Arc<Vec<u8>>, digest: [u8; 32]) {
        if self.get(bytes).is_some() || self.capacity == 0 {
            return;
        }
        if self.entries.len() >= self.capacity {
            self.entries.remove(0);
        }
        self.entries.push((Arc::downgrade(bytes), digest));
    }
}

static NATIVE_DIGESTS: Mutex<NativeDigests> = Mutex::new(NativeDigests::new(NativeDigests::CAPACITY));

/// The BLAKE3 digest of a native source, hashed only the first time this allocation is seen.
/// The lock is not held while hashing, so other renders never wait on a 16 MiB hash.
fn native_digest(bytes: &Arc<Vec<u8>>) -> [u8; 32] {
    let lock = || NATIVE_DIGESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(digest) = lock().get(bytes) {
        return digest;
    }
    #[cfg(test)]
    DISPLAY_NATIVE_HASH_BYTES.with(|count| count.set(count.get().saturating_add(bytes.len())));
    let digest = *blake3::hash(bytes).as_bytes();
    lock().insert(bytes, digest);
    digest
}

/// Preview data is untrusted after reload. Keep it on the bounded SVG path and
/// never reuse it after a source replacement, even if a command retained the field.
pub(crate) fn display_source(sm: &SmartObject, bytes: &Arc<Vec<u8>>) -> Arc<Vec<u8>> {
    sm.vector_preview
        .as_ref()
        .filter(|preview| {
            if bytes.len() > 16 * 1024 * 1024 || !photocraft_io::vector_preview::is_native_source(bytes) {
                return false;
            }
            preview.source_hash == native_digest(bytes)
                && !preview.svg.is_empty()
                && preview.svg.len() <= 16 * 1024 * 1024
                && photocraft_io::svg::is_svg(&preview.svg)
        })
        .map_or_else(|| bytes.clone(), |preview| preview.svg.clone())
}

/// The box of a smart object's source in source pixels (what its warp's `us`/`vs` span), or `None`
/// when the source can't be read.
///
/// An SVG (or a native source's SVG preview) without Stack Mode is rendered by the bounded
/// whole-drawing path, so its box only needs the canvas bounds: no editable layer caches are
/// built, and a drawing whose layer caches exceed the budget still gets a warp frame. Stack Mode
/// keeps the strict layered import it renders with.
pub(crate) fn source_box(doc: &Document, sm: &SmartObject) -> Option<[f64; 4]> {
    let (name, bytes) = source_bytes(&doc.metadata, &sm.source)?;
    let bytes = display_source(sm, &bytes);
    let fmt = doc.pixel_format();
    let r = match sm.stack_mode {
        None if photocraft_io::svg::is_svg(&bytes) => photocraft_io::svg::bounded_canvas_bounds(&bytes, 24_000_000).ok()?,
        Some(mode) => stack_image(&name, &bytes, fmt, mode, linear_light(doc)).ok()?.bounds,
        None => source_image(&name, &bytes, fmt).ok()?.bounds,
    };
    Some([f64::from(r.x0), f64::from(r.y0), f64::from(r.x1), f64::from(r.y1)])
}

/// Renders a smart object from its source. `Ok(None)` when the source is unavailable (a missing
/// linked file, or a PSD placed layer without embedded data): callers keep the existing cache.
pub fn render(doc: &Document, sm: &SmartObject) -> Result<Option<Surface>> {
    render_in(doc, sm, &JobCtx::new())
}

/// fork(live-effects): a Look with its own opacity or blend: (first effect, last effect, blend,
/// opacity) in the running list (UPSTREAM.md › Looks).
type LookMix = (usize, usize, BlendMode, f32);

/// fork(live-effects): a Look's opacity and blend are part of its last effect's result.
fn look_key(key: &mut StageKey, mixes: &[LookMix], i: usize) {
    if let Some((_, _, m, o)) = mixes.iter().find(|(_, last, _, _)| *last == i) {
        let mut h = blake3::Hasher::new();
        h.update(key);
        h.update(format!("look|{m:?}|{}", o.to_bits()).as_bytes());
        *key = *h.finalize().as_bytes();
    }
}

/// fork(live-effects): resuming at `done` inside a faded Look needs the pixels before it: where to
/// start instead (the Look's first effect, or the beginning when those pixels are gone).
fn look_resume(mixes: &[LookMix], done: usize, keys: &[StageKey], placed: &impl Fn() -> Result<Stage>) -> Result<Option<(usize, Stage)>> {
    let Some(&(first, _, _, _)) = mixes.iter().find(|(first, last, _, _)| *first < done && done <= *last) else { return Ok(None) };
    let before = if first == 0 { None } else { keys.get(first - 1).and_then(stack_cache::get) };
    Ok(Some(match before {
        Some(stage) => (first, stage),
        None => (0, placed()?),
    }))
}

/// fork(live-effects): a faded Look's last effect mixes the Look's whole result over `before`.
fn look_mix(mixes: &[LookMix], i: usize, before: Option<&Surface>, out: Surface) -> Surface {
    match (mixes.iter().find(|(_, last, _, _)| *last == i), before) {
        (Some((_, _, m, o)), Some(before)) => blend_surfaces(before, &out, *m, *o),
        _ => out,
    }
}

/// Documents whose stacks fail to render, for tests of what shows then.
#[cfg(test)]
static FAILING: std::sync::Mutex<Vec<photocraft_doc::DocId>> = std::sync::Mutex::new(Vec::new());
#[cfg(test)]
pub(crate) fn test_fail(doc: photocraft_doc::DocId, on: bool) {
    let mut failing = FAILING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    failing.retain(|d| *d != doc);
    if on {
        failing.push(doc);
    }
}

/// [`render`], reporting progress per smart filter to `ctx` and stopping between filters once it
/// is cancelled. Gives the same pixels as [`apply_smart_filters`] on the placed source, but
/// starts from the deepest stage of the stack already rendered (see [`stack_cache`]).
pub(super) fn render_in(doc: &Document, sm: &SmartObject, ctx: &JobCtx) -> Result<Option<Surface>> {
    // Stored filters can come from a file or another layer. Check before looking up cached
    // stages too: a trusted UI render may have populated this process-wide cache earlier.
    for filter in sm.smart_filters.iter().filter(|f| sm.filters_enabled && f.visible) {
        crate::jobs::authorize_render_command(&filter.command, &filter.params)?;
    }
    #[cfg(test)]
    if FAILING.lock().unwrap_or_else(std::sync::PoisonError::into_inner).contains(&doc.id) {
        return Err(other("not enough working memory"));
    }
    let Some((name, bytes)) = source_bytes(&doc.metadata, &sm.source) else { return Ok(None) };
    let bytes = display_source(sm, &bytes);
    let (fmt, canvas) = (doc.pixel_format(), doc.bounds());
    // fork(live-effects): an effect layer starts from the composite of the layers below it (fx_layer_cmds).
    let fx = crate::fx_layer_cmds::source(doc, sm);
    let mut placed_key = fx.as_ref().map_or_else(|| stack_cache::placed_key(&bytes, fmt, sm, canvas), |f| f.key);
    // fork(live-effects): a smart object whose stack holds a layer effect starts from its masked pixels, as live
    // effects do (UPSTREAM.md › Live Effects).
    let mask_owner = if fx.is_none() { crate::fx_layer_cmds::stack_owner(&doc.layers, sm).filter(|l| l.masks_in_stack()) } else { None };
    if let Some(l) = mask_owner {
        let mut h = blake3::Hasher::new();
        h.update(&placed_key);
        h.update(&crate::fx_layer_cmds::masks_fingerprint(Some(l)));
        placed_key = *h.finalize().as_bytes();
    }
    // fork(live-effects): centred and canvas-sized filters (Lens Flare, Radial Blur, Clouds…) use the layer's
    // artboard as the canvas, so they stay put when other boards change the hidden canvas
    // (UPSTREAM.md › The active artboard is the canvas).
    // fork(live-effects, artboards): the stack's edges are its artboard's too (UPSTREAM.md › Layers render only inside their artboard).
    let board = crate::fx_layer_cmds::stack_owner(&doc.layers, sm).map_or(canvas, |l| crate::artboard_cmds::hr_canvas::layer_rect(doc, l.id));
    if board != canvas {
        let mut h = blake3::Hasher::new();
        h.update(&placed_key);
        h.update(format!("board:{board:?}").as_bytes());
        placed_key = *h.finalize().as_bytes();
    }
    if photocraft_io::svg::is_svg(&bytes) {
        let mut h = blake3::Hasher::new();
        h.update(&placed_key);
        h.update(&crate::color_cmds::document_profile(doc).to_bytes());
        placed_key = *h.finalize().as_bytes();
    }
    // fork(live-effects): found once per render; the partial re-render keeps it (hr_incremental).
    let placed_once: std::cell::OnceCell<Stage> = std::cell::OnceCell::new();
    let placed = || -> Result<Stage> {
        if let Some(stage) = placed_once.get() {
            return Ok(stage.clone());
        }
        if let Some(stage) = stack_cache::get(&placed_key) {
            let _ = placed_once.set(stage.clone());
            return Ok(stage);
        }
        let surface = match &fx {
            Some(f) => f.render(doc), // fork(live-effects): effect layers
            None => match mask_owner {
                Some(l) => crate::fx_layer_cmds::masked_source(doc, l, place(&name, &bytes, doc, sm)?),
                None => place(&name, &bytes, doc, sm)?,
            },
        };
        // Edge pixels repeat at the canvas ∪ placed-content edge, as for layer filters.
        let stage = Stage { extent: board.union(&surface.content_bounds()), surface }; // fork(live-effects, artboards): board edge
        stack_cache::put(placed_key, &stage);
        let _ = placed_once.set(stage.clone());
        Ok(stage)
    };
    // fork(live-effects): vector effects change the Vector layer's shapes, not pixels (hr_vector_fx).
    let filters: Vec<&SmartFilter> = sm.smart_filters.iter().filter(|f| sm.filters_enabled && f.visible && !photocraft_doc::is_vector_filter(f)).collect();
    if filters.is_empty() {
        return Ok(Some(placed()?.surface));
    }
    // fork(live-effects): Looks that mix their effects' result over the pixels before them (UPSTREAM.md › Looks).
    let look_mixes = crate::fx_layer_cmds::hr_look_group::mixes(sm, &filters);
    // fork(live-effects): `unmasked[i]` keys stage i's own output before its mask, so painting the mask only
    // mixes again (UPSTREAM.md › Live Effects).
    // fork(live-effects): the chain of stage keys from `seed`: from the placed stage (`keys`), and from a fixed
    // start (`rel`, what the partial re-render compares; hr_incremental).
    let chain = |seed: StageKey| -> (Vec<StageKey>, Vec<StageKey>) {
    let mut unmasked: Vec<StageKey> = Vec::with_capacity(filters.len());
    let keys: Vec<StageKey> = filters
        .iter()
        .enumerate()
        .scan(seed, |key, (i, f)| {
            *key = stack_cache::filter_key(key, f);
            look_key(key, &look_mixes, i); // fork(live-effects): UPSTREAM.md › Looks
            // fork(live-effects): a Lens Blur's depth channel or mask is part of its result (hr_live_depth).
            if let Some(d) = crate::cmd::hr_live_depth::filter_depth_key(doc, crate::fx_layer_cmds::stack_owner(&doc.layers, sm), f) {
                *key = crate::cmd::hr_live_depth::mix(*key, d);
            }
            // fork(live-effects): a layer effect stage draws with the document's global light, so a
            // change of it alone renders the stage again (UPSTREAM.md › Live Effects › Free order).
            if f.command == crate::fx_layer_cmds::STYLE_STAGE || crate::hr_extrude_cmds::follows_global_light(f) {
                let mut h = blake3::Hasher::new();
                h.update(key);
                h.update(format!("{:?}", doc.global_light).as_bytes());
                *key = *h.finalize().as_bytes();
            }
            // fork(live-effects): a live stage's own mask is part of its result (UPSTREAM.md › Live Effects).
            if let Some(m) = crate::fx_layer_cmds::stage_mask(doc, sm, f) {
                let mut h = blake3::Hasher::new();
                h.update(key);
                h.update(b"unmasked");
                unmasked.push(*h.finalize().as_bytes());
                let mut h = blake3::Hasher::new();
                h.update(key);
                h.update(&crate::fx_layer_cmds::mask_fingerprint(m));
                *key = *h.finalize().as_bytes();
            } else {
                unmasked.push(*key);
            }
            Some(*key)
        })
        .collect();
    (keys, unmasked)
    };
    let (keys, unmasked) = chain(placed_key);
    // fork(live-effects): a pixel layer with Lock Transparency: its live filters leave alpha alone.
    let lock_alpha = sm.is_live()
        && crate::fx_layer_cmds::stack_owner(&doc.layers, sm).is_some_and(|l| l.locks.transparency && matches!(l.content, LayerContent::Raster(_)));
    let rel = chain(*blake3::hash(format!("hr-rel|{board:?}|{canvas:?}|{fmt:?}|{lock_alpha}").as_bytes()).as_bytes()).0;
    // fork(live-effects): Fill hides the layer, not its Effects: the shown track (fx_layer_cmds::hr_fill_split).
    let owner = crate::fx_layer_cmds::stack_owner(&doc.layers, sm).filter(|l| l.fill_in_stack());
    let fill = owner.map_or(1.0, |l| if l.fill_opacity.is_finite() { l.fill_opacity.clamp(0.0, 1.0) } else { 1.0 });
    let blend_interior = owner.is_some_and(|l| l.advanced.blend_interior);
    let split = fill < 1.0;
    let first_split = if split { filters.iter().position(|f| photocraft_doc::hr_fill::keeps_fill(f)) } else { None };
    let shown_keys: Vec<StageKey> = keys
        .iter()
        .map(|k| {
            let mut h = blake3::Hasher::new();
            h.update(k);
            h.update(format!("shown|{}|{blend_interior}", fill.to_bits()).as_bytes());
            *h.finalize().as_bytes()
        })
        .collect();
    // fork(live-effects): the shown track at stage `i` (0-based, after it), when it is split there.
    let split_at = |i: usize| first_split.is_some_and(|s| s <= i);
    let deepest = keys.iter().enumerate().rev().find_map(|(i, key)| {
        let stage = stack_cache::get(key)?;
        let shown = if split_at(i) { Some(stack_cache::get(shown_keys.get(i)?)?) } else { None };
        Some((i + 1, stage, shown))
    });
    let (done, mut cur, mut shown) = match deepest {
        Some(hit) => hit,
        None => (0, placed()?, None),
    };
    // fork(live-effects): the stages the list's last render still gives, patched where its start changed
    // (hr_incremental); `outs` collects every stage's result for the next render.
    let mut done = done;
    let incremental = first_split.is_none() && !(owner.is_some() && fill < 1.0) && look_mixes.is_empty(); // fork(live-effects): Looks
    let mut outs: Vec<Stage> = Vec::new();
    if incremental && done < filters.len() {
        let run = super::hr_incremental::Run { doc, sm, filters: &filters, rel: &rel, placed_key, board, canvas, lock_alpha, ctx };
        if let Some((k, got)) = super::hr_incremental::resume(&run, &placed)?
            && k > done
            && let Some(last) = got.last()
        {
            cur = last.clone();
            done = k;
            outs = got;
        }
    }
    if incremental && outs.len() < done {
        outs = super::hr_incremental::known(sm, placed_key, &rel, done);
    }
    if incremental && outs.len() < done {
        outs = keys.iter().take(done).map_while(stack_cache::get).collect();
    }
    // fork(live-effects): resuming inside a faded Look needs the pixels before it: start at the Look instead
    // (UPSTREAM.md › Looks).
    let mut look_before: Option<Surface> = None;
    if let Some((at, stage)) = look_resume(&look_mixes, done, &keys, &placed)? {
        (done, cur, shown) = (at, stage, None);
    }
    let n = filters.len() as f32;
    // The object's bounds, found once: the placed stage may have been evicted from the cache, and
    // placing it again for every render filter would decode the source each time.
    let mut object_bounds: Option<Rect> = None;
    for (i, (f, key)) in filters.iter().zip(&keys).enumerate().skip(done) {
        ctx.check()?;
        if look_mixes.iter().any(|(first, _, _, _)| *first == i) {
            look_before = Some(cur.surface.clone()); // fork(live-effects): Looks
        }
        ctx.progress(i as f32 / n, "");
        let bounds = match object_bounds {
            // fork(live-effects, artboards, pixel-effects): the layer's artboard; a centred distortion's own ellipse (hr_fx_centre)
            _ if !renders_in_object(f) => crate::cmd::hr_fx_centre::bounds_for(f, board),
            Some(b) => b,
            None => *object_bounds.insert(filter_bounds(f, &placed()?.surface, canvas)),
        };
        // A pixel filter on `input`.
        let run_filter = |input: &Surface, extent: Rect| -> Result<Surface> {
            // fork(live-effects, pixel-effects): a live Lens Blur's depth channel or mask (hr_live_depth).
            let _depth = crate::cmd::hr_live_depth::scope(crate::cmd::hr_live_depth::depth_for(doc, crate::fx_layer_cmds::stack_owner(&doc.layers, sm), f));
            let f = &*crate::hr_extrude_cmds::lit(doc, f); // fork(pixel-effects): Extrude's Global Light (UPSTREAM.md › Extrude)
            let mut out = apply_smart_filter(f, sm, input, bounds, extent, ctx)?;
            // fork(live-effects): Lock Transparency keeps a live filter's alpha, as for a destructive filter.
            if lock_alpha {
                crate::filters::keep_alpha(input, &mut out, &|| ctx.cancelled())?;
            }
            // fork(live-effects): a filter run on some colour channels leaves the others as they were.
            if let Some(bits) = f.params.get(crate::fx_layer_cmds::STAGE_CHANNELS).and_then(Value::as_u64) {
                let extent = board.union(&input.content_bounds()); // fork(live-effects, artboards): board edge
                crate::color_channels::restrict_surface_in(input, &mut out, crate::color_channels::ColorChannels::from_bits(bits), extent)?;
            }
            Ok(out)
        };
        // fork(live-effects): a layer effect stage in a live stack (UPSTREAM.md › Live Effects).
        let mask = crate::fx_layer_cmds::stage_mask(doc, sm, f);
        let raw_key = unmasked.get(i).copied().filter(|_| mask.is_some());
        let cached = raw_key.and_then(|k| stack_cache::get(&k));
        let hit = cached.is_some();
        let style = crate::fx_layer_cmds::stage_effect(f).is_some();
        let (out, extent) = match cached {
            Some(st) => (st.surface, st.extent),
            None if style => match crate::fx_layer_cmds::style_stage_in(doc, f, &cur.surface)? {
                Some(out) => {
                    let out = if f.blend == BlendMode::Normal && f.opacity >= 1.0 {
                        out
                    } else {
                        blend_surfaces(&cur.surface, &out, f.blend, f.opacity.clamp(0.0, 1.0))
                    };
                    let extent = cur.extent.union(&out.content_bounds());
                    (out, extent)
                }
                None => (cur.surface.clone(), cur.extent),
            },
            None => (run_filter(&cur.surface, cur.extent)?, cur.extent),
        };
        // fork(live-effects): the shown track (hr_fill_split): split at the first effect that keeps its
        // strength, then follows every stage.
        let shown_out = if split_at(i) {
            let base = shown.as_ref().map(|st| st.surface.clone());
            let faded = || crate::fx_layer_cmds::hr_fill_split::fade(&cur.surface, fill);
            let raw = if style {
                let drawn = crate::fx_layer_cmds::hr_fill_split::style_stage_shown(doc, f, &cur.surface, base.as_ref(), fill, blend_interior)?;
                let prev = base.clone().unwrap_or_else(faded);
                match drawn {
                    Some(o) if f.blend == BlendMode::Normal && f.opacity >= 1.0 => o,
                    Some(o) => blend_surfaces(&prev, &o, f.blend, f.opacity.clamp(0.0, 1.0)),
                    None => prev,
                }
            } else if photocraft_doc::hr_fill::keeps_fill(f) {
                crate::fx_layer_cmds::hr_fill_split::add_light(&base.clone().unwrap_or_else(faded), &cur.surface, &out)
            } else {
                match &base {
                    Some(b) => run_filter(b, cur.extent)?,
                    None => faded(),
                }
            };
            let prev = base.unwrap_or_else(faded);
            let mixed = match mask {
                Some(m) => photocraft_compose::filter_mask::mix(&prev, &raw, &crate::fx_layer_cmds::effective_stage_mask(m, canvas)),
                None => raw,
            };
            Some(mixed)
        } else {
            None
        };
        let out = match mask {
            Some(m) => {
                if let Some(k) = raw_key.filter(|_| !hit) {
                    stack_cache::put(k, &Stage { surface: out.clone(), extent });
                }
                photocraft_compose::filter_mask::mix(&cur.surface, &out, &crate::fx_layer_cmds::effective_stage_mask(m, canvas))
            }
            None => out,
        };
        // fork(live-effects): a faded Look's last effect mixes the Look's whole result (UPSTREAM.md › Looks).
        let out = look_mix(&look_mixes, i, look_before.as_ref(), out);
        let extent = if style { cur.extent.union(&out.content_bounds()).union(&extent) } else { cur.extent };
        cur = Stage { surface: out, extent };
        stack_cache::put(*key, &cur);
        if incremental && outs.len() == i {
            outs.push(cur.clone()); // fork(live-effects): hr_incremental
        }
        if let (Some(surface), Some(k)) = (shown_out, shown_keys.get(i)) {
            let st = Stage { surface, extent: cur.extent };
            stack_cache::put(*k, &st);
            shown = Some(st);
        }
    }
    ctx.progress(1.0, "");
    if incremental {
        super::hr_incremental::remember(sm, placed_key, placed_once.get().cloned(), &rel, outs); // fork(live-effects)
    }
    // fork(live-effects): what the layer shows at its Fill (hr_fill_split); the compositor draws it at 100 %.
    let (result, start) = match (owner.is_some() && fill < 1.0, shown) {
        (true, Some(st)) => (st.surface, crate::fx_layer_cmds::hr_fill_split::fade(&placed()?.surface, fill)),
        (true, None) => (crate::fx_layer_cmds::hr_fill_split::fade(&cur.surface, fill), crate::fx_layer_cmds::hr_fill_split::fade(&placed()?.surface, fill)),
        (false, _) => (cur.surface, placed()?.surface),
    };
    let mut out = match crate::fx_layer_cmds::effects_mask(sm) {
        // fork(live-effects, masks): Feather and Expand of the Effects mask too (UPSTREAM.md › One mask system).
        Some(m) => photocraft_compose::filter_mask::mix(&start, &result, &crate::fx_layer_cmds::effective_stage_mask(m, canvas)),
        None => result,
    };
    // fork(live-effects, artboards): an Adjustment Layer is a picture of its board: an effect that spreads (a shadow, a
    // glow) stops at the board's edge (UPSTREAM.md › Layers render only inside their artboard).
    if !sm.is_live() && crate::fx_layer_cmds::is_effect(sm) {
        crate::layer_multi_cmds::clip_to_rect(&mut out, board);
        // An Adjustment Layer without a single tile counts as not rendered yet (the layers below
        // show); a render that came out empty keeps one clear tile.
        if out.tile_count() == 0 {
            let clear = out.solid_tile(&out.default_pixel());
            out.put_tiles([(photocraft_geom::TileCoord { tx: 0, ty: 0 }, clear)]);
        }
    }
    Ok(Some(out))
}

/// Bytes held by rendered smart filter stages.
pub fn stack_cache_bytes() -> usize {
    stack_cache::bytes()
}

/// Drop every rendered smart filter stage (Edit › Purge › All). Returns the bytes released.
pub fn purge_stack_cache() -> usize {
    crate::fx_layer_cmds::purge_below(); // fork(live-effects)
    stack_cache::purge() + super::hr_incremental::purge() // fork(live-effects)
}

/// The smart object's pixels below smart filter `index` (the input that filter edits): the placed
/// source and the filters under it, without the filter mask. `Ok(None)` when the source is
/// unavailable.
pub fn render_below_filter(doc: &Document, sm: &SmartObject, index: usize) -> Result<Option<Surface>> {
    let mut below = sm.clone();
    below.smart_filters.truncate(index);
    below.filter_mask = None;
    render(doc, &below)
}

/// Re-renders smart layer `l` (which lives in `doc`) in place. Returns false if its source is
/// unavailable or a visible filter can't be applied (the cache is then left alone).
pub fn refresh_layer(doc: &Document, l: &mut Layer) -> Result<bool> {
    if matches!(&l.content, LayerContent::Smart(sm) if !unapplied_filters(sm).is_empty()) {
        return Ok(false);
    }
    refresh_layer_in(doc, l, &JobCtx::new())
}

pub(super) fn unapplied_filters(sm: &SmartObject) -> Vec<String> {
    sm.smart_filters
        .iter()
        .filter(|f| sm.filters_enabled && f.visible && crate::commands::find(&f.command).is_none())
        .map(|f| f.params.get("name").and_then(Value::as_str).unwrap_or(&f.command).to_string())
        .collect()
}

fn refresh_layer_in(doc: &Document, l: &mut Layer, ctx: &JobCtx) -> Result<bool> {
    let LayerContent::Smart(sm) = &mut l.content else { return Ok(false) };
    match render_in(doc, sm, ctx)? {
        Some(px) => {
            sm.cache = Some(px);
            Ok(true)
        }
        None => Ok(false),
    }
}

/// Re-renders the smart object `id` of `doc`.
pub fn refresh(doc: &mut Document, id: LayerId) -> Result<bool> {
    refresh_in(doc, id, &JobCtx::new())
}

fn refresh_in(doc: &mut Document, id: LayerId, ctx: &JobCtx) -> Result<bool> {
    let mut l = doc.layer(id).cloned().ok_or(EngineError::NoLayer(id))?;
    // fork(live-effects): a light effect that may load an AI model never renders on the app's own thread;
    // the next poll finds the stack stale and renders it in the background (hr_live_async).
    let stack = match &l.content {
        LayerContent::Smart(sm) => Some(sm).filter(|sm| crate::fx_layer_cmds::is_effect(sm)),
        _ => l.effects.live.as_deref(),
    };
    if stack.is_some_and(crate::cmd::hr_live_async::defer_first) {
        return Ok(true);
    }
    // fork(live-effects): a layer's live filters re-render from its own pixels (UPSTREAM.md › Live Effects).
    if !matches!(l.content, LayerContent::Smart(_)) && l.effects.live.is_some() {
        return crate::fx_layer_cmds::refresh_live_layer_in(doc, id, ctx);
    }
    if !matches!(l.content, LayerContent::Smart(_)) {
        return Err(other("the layer is not a smart object"));
    }
    let ok = refresh_layer_in(doc, &mut l, ctx)?;
    if ok && let Some(dst) = doc.layer_mut(id) {
        dst.content = l.content;
        crate::fx_layer_cmds::hr_effect_shown::note(doc, id); // fork(live-effects): an Adjustment Layer shows this now
    }
    Ok(ok)
}

pub(super) fn refresh_or_fail(doc: &mut Document, id: LayerId) -> Result<()> {
    refresh_or_fail_in(doc, id, &JobCtx::new())
}

pub(super) fn refresh_or_fail_in(doc: &mut Document, id: LayerId, ctx: &JobCtx) -> Result<()> {
    if refresh_in(doc, id, ctx)? {
        return Ok(());
    }
    if let SmartSource::Linked { path } = &smart(doc, id)?.source
        && let Err(why @ crate::doc_path::NotFollowed::Refused(_)) = crate::doc_path::resolve(path)
    {
        return Err(crate::doc_path::refusal("the linked file", path, why));
    }
    Err(other("the smart object's contents are unavailable (missing linked file?), so it can't be re-rendered"))
}
