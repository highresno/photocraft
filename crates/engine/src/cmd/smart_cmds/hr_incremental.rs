//! fork(live-effects): partial re-renders of a long Effects list (UPSTREAM.md › Live Effects › Fast
//! edits under Effects).
//!
//! The stage cache ([`super::stack_cache`]) keys every stage by everything below it, so a brush
//! dab on a layer with 20 Effects gives every stage a new key and the whole list runs again over
//! the whole layer. Here each list remembers its last render: the pixels it started from and the
//! result after every stage. The next render compares its starting pixels with them, finds the
//! rectangle that changed, and per stage re-runs only that rectangle grown by how far the stage
//! reads around a pixel (a blur's radius, a shadow's distance and size), pasting the new tiles
//! into the stage's previous result. The changed rectangle grows stage by stage by the same
//! reach, so a dab touches a few tiles of each stage instead of the whole layer.
//!
//! A stage that reads the whole picture (a centred distortion, a gradient overlay over the
//! layer's bounds, Rim Light's guide, Shadows/Highlights…), mixes with a blend mode other than
//! Normal, or whose starting edges moved, ends the partial run: the usual render takes over from
//! that stage on, exactly as before.
//!
//! When only an Effect's settings change, the same memory gives back the stages below it, even
//! after the stage cache let them go.

use std::sync::{Mutex, PoisonError};

use photocraft_algo::Halo;
use photocraft_doc::{Effect, Layer, LayerContent, SmartContentsId};
use photocraft_geom::TileCoord;

use super::stack_cache::{self, Stage, StageKey};
use super::{BlendMode, Document, Rect, Result, SmartFilter, SmartObject, Surface, Value};
use crate::jobs::JobCtx;

struct Memo {
    contents: SmartContentsId,
    placed_key: StageKey,
    placed: Stage,
    /// Each stage's key from a fixed start: equal keys mean the same Effect with the same settings
    /// on whatever it starts from.
    rel: Vec<StageKey>,
    /// The result after each stage (a prefix of the list when memory ran short).
    outs: Vec<Stage>,
    bytes: usize,
}

static MEMOS: Mutex<Vec<Memo>> = Mutex::new(Vec::new());
const LISTS: usize = 16; // fork(live-effects): one per Adjustment Layer in a stack too

/// What a render of one Effects list knows: what the stages need besides their input.
pub(super) struct Run<'a> {
    pub doc: &'a Document,
    pub sm: &'a SmartObject,
    pub filters: &'a [&'a SmartFilter],
    pub rel: &'a [StageKey],
    pub placed_key: StageKey,
    pub board: Rect,
    pub canvas: Rect,
    pub lock_alpha: bool,
    pub ctx: &'a JobCtx,
}

/// The stages that can be taken from the list's last render, patched where its starting pixels
/// changed: `(count, results)`, `None` when nothing can be reused. `placed` is the new start.
pub(super) fn resume(run: &Run, placed: &dyn Fn() -> Result<Stage>) -> Result<Option<(usize, Vec<Stage>)>> {
    let (old_placed, old_rel, old_outs, same_start) = {
        let memos = MEMOS.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(m) = memos.iter().find(|m| m.contents == run.sm.contents_id) else { return Ok(None) };
        (m.placed.clone(), m.rel.clone(), m.outs.clone(), m.placed_key == run.placed_key)
    };
    let common = run.rel.iter().zip(&old_rel).take_while(|(a, b)| a == b).count().min(old_outs.len());
    if common == 0 {
        return Ok(None);
    }
    if same_start {
        return Ok(Some((common, old_outs.into_iter().take(common).collect())));
    }
    let start = placed()?;
    if start.extent != old_placed.extent {
        return Ok(None);
    }
    // A move: the stages that move with their layer are moved too, not rendered again.
    if let Some((dx, dy)) = moved(&old_placed.surface, &start.surface) {
        let mut reach = 0i32;
        let n = run
            .filters
            .iter()
            .take(common)
            .map_while(|f| {
                reach = reach.saturating_add(moves_with_layer(run, f)?);
                Some(())
            })
            .count();
        let inside = |s: &Surface| run.board.inflate(-reach).contains_rect(&s.content_bounds());
        if n == 0 || start.extent != run.board || !inside(&old_placed.surface) || !inside(&start.surface) {
            return Ok(None);
        }
        let outs = old_outs
            .iter()
            .take(n)
            .map(|st| Stage { surface: st.surface.translated(dx, dy, st.surface.content_bounds()), extent: st.extent })
            .collect();
        return Ok(Some((n, outs)));
    }
    let Some(mut damage) = diff(&old_placed.surface, &start.surface) else { return Ok(None) };
    // Most of the layer changed: the whole render is as quick.
    if damage.size().area().saturating_mul(3) > start.extent.size().area() {
        return Ok(None);
    }
    let mut cur = start;
    let mut outs = Vec::with_capacity(common);
    for (i, f) in run.filters.iter().enumerate().take(common) {
        run.ctx.check()?;
        let Some(old) = old_outs.get(i) else { break };
        let next = if damage.is_empty() {
            Some((old.clone(), Rect::EMPTY))
        } else {
            patch(run, f, &cur, old, damage)?
        };
        let Some((stage, grown)) = next else { break };
        damage = grown;
        cur = stage.clone();
        outs.push(stage);
    }
    Ok(if outs.is_empty() { None } else { Some((outs.len(), outs)) })
}

/// The results of the first `upto` stages remembered for this list, when it started from the
/// same pixels with the same stages (fewer when fewer are known).
pub(super) fn known(sm: &SmartObject, placed_key: StageKey, rel: &[StageKey], upto: usize) -> Vec<Stage> {
    let memos = MEMOS.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(m) = memos.iter().find(|m| m.contents == sm.contents_id && m.placed_key == placed_key) else { return Vec::new() };
    let same = rel.iter().zip(&m.rel).take_while(|(a, b)| a == b).count();
    m.outs.iter().take(upto.min(same)).cloned().collect()
}

/// Remember the list's render: its start (`None`: not found this time, the remembered one if it is
/// the same) and the result after each stage (`outs`, from the first stage on). Kept for the most
/// recently rendered lists, within a memory budget.
pub(super) fn remember(sm: &SmartObject, placed_key: StageKey, placed: Option<Stage>, rel: &[StageKey], outs: Vec<Stage>) {
    let mut memos = MEMOS.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(i) = memos.iter().position(|m| m.contents == sm.contents_id) else {
        if let Some(m) = memo(sm, placed_key, placed.or_else(|| stack_cache::get(&placed_key)), rel, outs) {
            memos.push(m);
        }
        trim(&mut memos);
        return;
    };
    let old = memos.remove(i);
    // What the remembered render still knows of this one: the same start and the same stages.
    let still = if old.placed_key == placed_key { rel.iter().zip(&old.rel).take_while(|(a, b)| a == b).count().min(old.outs.len()) } else { 0 };
    let placed = placed.or_else(|| (old.placed_key == placed_key).then(|| old.placed.clone())).or_else(|| stack_cache::get(&placed_key));
    let keep_old = outs.len() < still || placed.is_none() || outs.is_empty();
    match keep_old {
        true => memos.push(old),
        false => {
            if let Some(m) = memo(sm, placed_key, placed, rel, outs) {
                memos.push(m);
            }
        }
    }
    trim(&mut memos);
}

fn memo(sm: &SmartObject, placed_key: StageKey, placed: Option<Stage>, rel: &[StageKey], outs: Vec<Stage>) -> Option<Memo> {
    let placed = placed?;
    let mut bytes = stack_cache::surface_bytes(&placed.surface);
    let mut kept = Vec::with_capacity(outs.len());
    for st in outs {
        let b = stack_cache::surface_bytes(&st.surface);
        if bytes.saturating_add(b) > super::hr_budget::incremental() {
            break;
        }
        bytes += b;
        kept.push(st);
    }
    if kept.is_empty() {
        return None;
    }
    Some(Memo { contents: sm.contents_id, placed_key, placed, rel: rel.to_vec(), outs: kept, bytes })
}

fn trim(memos: &mut Vec<Memo>) {
    while memos.len() > LISTS || memos.iter().map(|m| m.bytes).sum::<usize>() > super::hr_budget::incremental() {
        memos.remove(0);
    }
}

/// Forget every remembered list (Edit › Purge). Returns the bytes released.
pub(super) fn purge() -> usize {
    let mut memos = MEMOS.lock().unwrap_or_else(PoisonError::into_inner);
    let freed = memos.iter().map(|m| m.bytes).sum();
    memos.clear();
    freed
}

/// Stage `f` again over `damage` (pixels of its input that changed) and what it reaches: the new
/// result and the pixels of it that may have changed. `None` when the stage can't be re-run in part.
fn patch(run: &Run, f: &SmartFilter, cur: &Stage, old: &Stage, damage: Rect) -> Result<Option<(Stage, Rect)>> {
    if f.blend != BlendMode::Normal || !f.opacity.is_finite() {
        return Ok(None);
    }
    let doc = run.doc;
    let style = crate::fx_layer_cmds::stage_effect(f);
    let (raw, reach) = match &style {
        Some(fx) => {
            let mut alone = Layer::new("live effect", LayerContent::Raster(cur.surface.clone()));
            alone.effects.items = vec![fx.clone()];
            if !local_style(fx) || (fx.enabled() && !photocraft_compose::effects::maps_are_local(&alone)) {
                return Ok(None);
            }
            let margin = photocraft_compose::effects::margin(&alone).max(0);
            let reach = damage.inflate(margin);
            let raw = if fx.enabled() {
                let full = cur.surface.content_bounds().inflate(margin);
                photocraft_compose::hr_with_local_effects(|| crate::fx_layer_cmds::render_scratch(doc, vec![alone], full.intersect(&reach)))?
            } else {
                cur.surface.clone()
            };
            (raw, reach)
        }
        None => match f.command.strip_prefix("image.adjustments.") {
            Some(kind) => {
                if !per_pixel_adjustment(kind) {
                    return Ok(None);
                }
                let input = crop(&cur.surface, damage);
                let params = crate::fx_layer_cmds::run_params(&f.params);
                let raw = crate::adjust_cmds::adjust_as_filter(kind, &params, &input)?.unwrap_or(input);
                (raw, damage)
            }
            None => {
                let Some(found) = filter_patch(run, f, cur, damage)? else { return Ok(None) };
                found
            }
        },
    };
    let input = crop(&cur.surface, reach);
    let mut out = crop(&raw, reach);
    if style.is_none() && !f.command.starts_with("image.adjustments.") {
        // As the full render's filter step: Lock Transparency and colour channels.
        if run.lock_alpha {
            crate::filters::keep_alpha(&input, &mut out, &|| run.ctx.cancelled())?;
        }
        if let Some(bits) = f.params.get(crate::fx_layer_cmds::STAGE_CHANNELS).and_then(Value::as_u64) {
            let extent = run.board.union(&cur.surface.content_bounds());
            crate::color_channels::restrict_surface_in(&input, &mut out, crate::color_channels::ColorChannels::from_bits(bits), extent)?;
        }
    }
    if f.opacity < 1.0 {
        out = super::rendering::blend_surfaces(&input, &out, BlendMode::Normal, f.opacity.clamp(0.0, 1.0));
    }
    if let Some(m) = crate::fx_layer_cmds::stage_mask(doc, run.sm, f) {
        out = photocraft_compose::filter_mask::mix(&input, &out, &crate::fx_layer_cmds::effective_stage_mask(m, run.canvas));
    }
    if out.default_bytes() != old.surface.default_bytes() || out.format() != old.surface.format() {
        return Ok(None);
    }
    let mut next = old.surface.clone();
    next.write_region(reach, &out.read_region(reach));
    let extent = if style.is_some() { cur.extent.union(&next.content_bounds()) } else { cur.extent };
    Ok(Some((Stage { surface: next, extent }, reach)))
}

/// A pixel filter re-run over `damage` and its reach: (result, changed pixels).
fn filter_patch(run: &Run, f: &SmartFilter, cur: &Stage, damage: Rect) -> Result<Option<(Surface, Rect)>> {
    let id = f.command.as_str();
    let own_code = [
        crate::distort_cmds::LIQUIFY,
        crate::distort_cmds::PUPPET,
        crate::distort_cmds::PUPPET_SMART,
        crate::lens_cmds::LENS,
        crate::lens_cmds::WIDE,
        crate::lens_cmds::RAW,
        crate::plugin_cmds::RUN,
        "filter.render.flame",
        "filter.render.tree",
        "filter.render.pictureFrame",
        "filter.render.clouds",
        "filter.render.differenceClouds",
        "filter.render.fibers",
        "filter.render.lensFlare",
    ];
    if own_code.contains(&id) || id.contains("lensBlur") {
        return Ok(None);
    }
    let params = crate::fx_layer_cmds::run_params(&f.params);
    let Some(mut fp) = crate::filters::params_for(id, &params) else { return Ok(None) };
    if let photocraft_algo::FilterParams::HrLook(look) = &fp
        && photocraft_algo::hr_looks::reads_whole_picture(look)
    {
        return Ok(None);
    }
    let cancelled = || run.ctx.cancelled();
    let ctl = photocraft_raster::Interrupt::cancel_only(&cancelled);
    if crate::filters_ext::resolve_map_path(&mut fp, &params, &ctl).is_err() {
        return Ok(None);
    }
    let bounds = crate::cmd::hr_fx_centre::bounds_for(f, run.board);
    let r = match fp.halo_for(bounds) {
        Halo::Radius(r) if !fp.renders_from_nothing() && !fp.sizes_by_canvas() => r.max(0),
        _ => return Ok(None),
    };
    let content = cur.surface.content_bounds();
    let extent = cur.extent.union(&content);
    let reach = damage.inflate(r).intersect(&extent);
    let area = photocraft_algo::output_area(&fp, content, bounds, None).intersect(&reach);
    let _working = photocraft_raster::memory::try_reserve_operation(photocraft_algo::working_bytes(&fp, area, bounds, cur.surface.format().channels()))
        .map_err(crate::EngineError::Other)?;
    let out = photocraft_algo::try_apply_in_with(&cur.surface, &fp, area, bounds, None, extent, &ctl).map_err(|e| {
        if e.is_cancelled() { crate::EngineError::Cancelled } else { crate::EngineError::Other(e.to_string()) }
    })?;
    Ok(Some((out, reach)))
}

/// How far stage `f` reads around a pixel, when its result moves with its layer (the same
/// Effect on moved pixels gives moved pixels): `None` for one tied to the canvas (noise, mosaic
/// cells, a centre, a pattern), with a mask of its own, or another blend mode.
fn moves_with_layer(run: &Run, f: &SmartFilter) -> Option<i32> {
    use photocraft_algo::FilterParams as F;
    if f.blend != BlendMode::Normal || crate::fx_layer_cmds::stage_mask(run.doc, run.sm, f).is_some() {
        return None;
    }
    if let Some(fx) = crate::fx_layer_cmds::stage_effect(f) {
        let mut alone = Layer::new("live effect", LayerContent::Raster(Surface::new(photocraft_doc::PixelFormat::RGBA8)));
        alone.effects.items = vec![fx.clone()];
        let local = local_style(&fx) && photocraft_compose::effects::maps_are_local(&alone);
        return local.then(|| photocraft_compose::effects::margin(&alone).max(0));
    }
    if let Some(kind) = f.command.strip_prefix("image.adjustments.") {
        return per_pixel_adjustment(kind).then_some(0);
    }
    let fp = crate::filters::params_for(&f.command, &crate::fx_layer_cmds::run_params(&f.params))?;
    let local = matches!(
        &fp,
        F::GaussianBlur { .. }
            | F::BoxBlur { .. }
            | F::MotionBlur { .. }
            | F::SurfaceBlur { .. }
            | F::UnsharpMask { .. }
            | F::SmartSharpen { .. }
            | F::HighPass { .. }
            | F::Median { .. }
            | F::DustAndScratches { .. }
            | F::Minimum { .. }
            | F::Maximum { .. }
            | F::FindEdges
            | F::Emboss { .. }
            | F::Solarize
            | F::Invert
            | F::Desaturate
            | F::Custom { .. }
    ) || matches!(
        &fp,
        // fork(pixel-effects): UPSTREAM.md › Camera and retro effects
        F::HrLook(
            photocraft_algo::hr_looks::Look::TonalContrast(_)
                | photocraft_algo::hr_looks::Look::Vignette(_)
                | photocraft_algo::hr_looks::Look::FilmGrain(_)
                | photocraft_algo::hr_looks::Look::ChromaticAberration(_)
        )
    );
    match fp.halo() {
        Halo::Radius(r) if local => Some(r.max(0)),
        _ => None,
    }
}

/// How the layer's pixels moved: `Some((dx, dy))` when `b` is `a` moved by whole pixels (checked
/// on rows spread over the picture), `None` when they differ otherwise or didn't move.
fn moved(a: &Surface, b: &Surface) -> Option<(i32, i32)> {
    let (ra, rb) = (a.content_bounds(), b.content_bounds());
    if ra.is_empty() || ra.width() != rb.width() || ra.height() != rb.height() || a.format() != b.format() || a.default_bytes() != b.default_bytes() {
        return None;
    }
    let (dx, dy) = (rb.x0 - ra.x0, rb.y0 - ra.y0);
    if (dx, dy) == (0, 0) {
        return None;
    }
    let h = ra.height() as i32;
    let rows = 24.min(h);
    for k in 0..rows {
        let y = ra.y0 + (i64::from(k) * i64::from(h - 1) / i64::from((rows - 1).max(1))) as i32;
        let row = Rect::new(ra.x0, y, ra.x1, y + 1);
        if a.read_region(row) != b.read_region(row.translate(dx, dy)) {
            return None;
        }
    }
    Some((dx, dy))
}

/// Layer effects that only read near each pixel. A gradient or pattern laid over the layer's
/// bounds (or the canvas) changes everywhere when the layer's edges move.
fn local_style(fx: &Effect) -> bool {
    match fx {
        Effect::GradientOverlay { .. } | Effect::PatternOverlay { .. } => false,
        Effect::Stroke(s) => matches!(s.paint, photocraft_doc::FxPaint::Color(_)),
        _ => true,
    }
}

/// Adjustments that change each pixel on its own (not Shadows/Highlights, which looks around, or
/// the ones that measure the whole picture first).
fn per_pixel_adjustment(kind: &str) -> bool {
    !matches!(kind, "shadowsHighlights" | "equalize" | "autoTone" | "autoContrast" | "autoColor" | "hdrToning" | "matchColor" | "replaceColor")
}

/// The pixels of `s` within `r` (the rest reads as `s`'s empty pixel).
fn crop(s: &Surface, r: Rect) -> Surface {
    let mut out = Surface::with_default(s.format(), &s.default_pixel());
    if !r.is_empty() {
        out.write_region(r, &s.read_region(r));
    }
    out
}

/// The bounds of the pixels that differ between `a` and `b`; `None` when every pixel may differ
/// (another format or empty pixel).
fn diff(a: &Surface, b: &Surface) -> Option<Rect> {
    if a.format() != b.format() || a.default_bytes() != b.default_bytes() {
        return None;
    }
    let bpp = a.format().bytes_per_pixel();
    let mut coords: Vec<TileCoord> = a.tiles().map(|(c, _)| *c).chain(b.tiles().map(|(c, _)| *c)).collect();
    coords.sort_unstable();
    coords.dedup();
    let size = photocraft_geom::TILE_SIZE as usize;
    let blank = a.default_bytes().repeat(size * size);
    let mut out = Rect::EMPTY;
    for c in coords {
        let (ta, tb) = (a.tile(c), b.tile(c));
        if let (Some(x), Some(y)) = (ta, tb)
            && std::sync::Arc::ptr_eq(x, y)
        {
            continue;
        }
        let read = |t: Option<&std::sync::Arc<photocraft_raster::Tile>>| t.map(|t| t.bytes().to_vec());
        let (pa, pb) = (read(ta), read(tb));
        let (pa, pb) = (pa.as_deref().unwrap_or(&blank), pb.as_deref().unwrap_or(&blank));
        if let Some(r) = differing(pa, pb, bpp, size) {
            out = out.union(&r.translate(c.rect().x0, c.rect().y0));
        }
    }
    Some(out)
}

/// Tile-local bounds of the pixels that differ between two tiles' bytes.
fn differing(a: &[u8], b: &[u8], bpp: usize, size: usize) -> Option<Rect> {
    if a.len() != b.len() || bpp == 0 {
        return Some(Rect::new(0, 0, size as i32, size as i32));
    }
    let row = size * bpp;
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
    for (y, (ra, rb)) in a.chunks_exact(row).zip(b.chunks_exact(row)).enumerate() {
        if ra == rb {
            continue;
        }
        let first = ra.chunks_exact(bpp).zip(rb.chunks_exact(bpp)).position(|(p, q)| p != q).unwrap_or(0);
        let last = ra.chunks_exact(bpp).zip(rb.chunks_exact(bpp)).rposition(|(p, q)| p != q).unwrap_or(size - 1);
        (x0, x1, y0, y1) = (x0.min(first), x1.max(last + 1), y0.min(y), y + 1);
    }
    (x0 != usize::MAX).then(|| Rect::new(x0 as i32, y0 as i32, x1 as i32, y1 as i32))
}
