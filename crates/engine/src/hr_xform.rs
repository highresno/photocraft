//! fork(transform): non-destructive pixel layer transforms (UPSTREAM.md › Non-destructive layer transforms).
//!
//! Replaces "Keep Quality When Transforming" turning a layer into a smart object. A pixel layer
//! that is scaled, rotated, skewed or distorted keeps its original pixels and the map to the
//! document ([`PixelXform`]); its content is what it shows. Here:
//!
//! - [`transform`]: a transform renders the content afresh from the original through the combined
//!   map, so scaling down and back up, or turning several times, never blurs it.
//! - [`reconcile`]: after any other change to the content (a brush or pencil stroke, the eraser, a
//!   filter, a fill, a move), the change is written back into the original. A whole-pixel move only
//!   moves the map. Painted pixels land in the original at the original's own size, sampled from
//!   what was painted.
//! - [`Session::hr_xform_sync`]: runs `reconcile` on the active document before and after every
//!   command (jobs land between commands), so the original never falls behind.
//! - [`geometry`]: Image Size, Canvas Size, Crop and canvas turns move the map with the document.
//!
//! The layer stays an ordinary pixel layer everywhere else: compositing, tools, PSD export (which
//! writes what it shows) and selections never see the original.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use photocraft_algo::transform::{Homography, Interp, warp_surface_with};
use photocraft_doc::hr_xform::PixelXform;
use photocraft_doc::{Layer, LayerContent};
use photocraft_geom::{Affine, Rect, TILE_SIZE, TileCoord};
use photocraft_raster::{Interrupt, Surface};

use crate::{EngineError, Result, Session};

/// Preferences › General › Keep Quality When Transforming: new layers keep their original.
static ENABLED: AtomicBool = AtomicBool::new(true);

/// Most original pixels one write-back may touch; past it the layer keeps only what it shows.
const WRITE_BACK_BUDGET: u64 = 160_000_000;

/// A layer that just lost its original, said once in the status bar ([`take_notice`]).
static NOTICE: Mutex<Option<String>> = Mutex::new(None);

/// The last "layer no longer keeps its original" message, once. The app shows it in the status
/// bar, so a later blurry scale-up has a reason.
pub fn take_notice() -> Option<String> {
    NOTICE.lock().unwrap_or_else(PoisonError::into_inner).take()
}

fn lose_original(l: &mut Layer, why: &str) {
    if l.hr_xform.take().is_some() {
        let msg = format!("\"{}\" no longer keeps its original pixels ({why}); scaling it up again will be softer", l.name);
        *NOTICE.lock().unwrap_or_else(PoisonError::into_inner) = Some(msg);
    }
}

pub(crate) fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Whether `h` only moves by whole pixels (no resampling worth keeping an original for).
fn whole_pixel_move(h: &Homography) -> bool {
    let m = &h.0;
    let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
    near(m[8], 1.0)
        && near(m[0], 1.0)
        && near(m[1], 0.0)
        && near(m[3], 0.0)
        && near(m[4], 1.0)
        && near(m[6], 0.0)
        && near(m[7], 0.0)
        && near(m[2], m[2].round())
        && near(m[5], m[5].round())
}

/// The layer's original and map, when it has a usable one for its pixel content.
pub fn original(l: &Layer) -> Option<(&Surface, [f64; 9])> {
    let x = l.hr_xform.as_deref()?;
    matches!(l.content, LayerContent::Raster(_)).then_some((&x.source, x.map))
}

/// Free Transform (and every transform built on it) of a whole pixel layer: render the content
/// from the original through `h` · the layer's map. `Ok(false)` leaves the transform to the
/// ordinary pixel warp: the layer isn't pixels, a whole-pixel move of a layer without an original,
/// or the preference is off for a layer without one.
pub(crate) fn transform(l: &mut Layer, h: &Homography, interp: Interp, ctl: &Interrupt) -> Result<bool> {
    let LayerContent::Raster(content) = &l.content else {
        l.hr_xform = None;
        return Ok(false);
    };
    if l.hr_xform.is_none() {
        if !enabled() || whole_pixel_move(h) || content.content_bounds().is_empty() {
            return Ok(false);
        }
        l.hr_xform = Some(Box::new(PixelXform { source: content.clone(), map: PixelXform::IDENTITY, rendered: content.clone() }));
    } else {
        reconcile(l);
    }
    let Some(x) = l.hr_xform.as_deref() else { return Ok(false) };
    let map = h.mul(&Homography(x.map));
    let next = PixelXform { source: x.source.clone(), map: map.0, rendered: x.rendered.clone() };
    if !next.valid() || map.inverse().is_none() {
        return Err(EngineError::Other("the transform collapses the layer".into()));
    }
    let src = x.source.content_bounds();
    crate::transform_cmds::check_budget(src, &map, "layer", x.source.format())?;
    let shown = warp_surface_with(&x.source, src, &map, interp, ctl)?.ok_or(EngineError::Cancelled)?;
    if let LayerContent::Raster(s) = &mut l.content {
        *s = shown.clone();
    }
    l.hr_xform = Some(Box::new(PixelXform { rendered: shown, ..next }));
    let m = h.0;
    unmirror(l, &[m[0], m[3], m[1], m[4], m[2], m[5]]);
    Ok(true)
}

/// fork(transform, animation): an animated pixel layer (one with a pivot) has a position, scale
/// and rotation, which cannot say "mirrored", so a flip goes into its original: `by`, the map that
/// just mirrored it, decides which way. What shows does not change.
pub(crate) fn unmirror(l: &mut Layer, by: &[f64; 6]) {
    use photocraft_doc::hr_anim;
    let Some(p) = hr_anim::pivot(l) else { return };
    let Some(x) = l.hr_xform.as_deref_mut() else { return };
    let m = x.map;
    let Some((across, _)) = crate::cmd::hr_anim_map::mirror(by).or_else(|| crate::cmd::hr_anim_map::mirror(&[m[0], m[3], m[1], m[4], m[2], m[5]])) else { return };
    if m[0] * m[4] - m[1] * m[3] >= 0.0 {
        return;
    }
    // Mirrored about a whole or half pixel, so every pixel lands on a pixel.
    let k = (2.0 * p[usize::from(!across)]).round().clamp(-1e9, 1e9);
    let ki = k as i32;
    x.source = crate::pixels::remap_surface(&x.source, |sx, sy| if across { (ki.saturating_sub(1).saturating_sub(sx), sy) } else { (sx, ki.saturating_sub(1).saturating_sub(sy)) });
    let f = if across { [-1.0, 0.0, k, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0, 0.0, -1.0, k, 0.0, 0.0, 1.0] };
    x.map = Homography(m).mul(&Homography(f)).0;
    let at = if across { [k - p[0], p[1]] } else { [p[0], k - p[1]] };
    hr_anim::set_pivot(l, at);
}

/// Image Size, Canvas Size, Crop and canvas turns mapped every layer by `a` (document →
/// document) and have already mapped its pixels: the original stays, its map follows.
pub(crate) fn geometry(l: &mut Layer, a: &Affine) {
    let LayerContent::Raster(content) = &l.content else {
        l.hr_xform = None;
        return;
    };
    let Some(x) = l.hr_xform.as_deref_mut() else { return };
    let h = Homography([a.m[0], a.m[2], a.m[4], a.m[1], a.m[3], a.m[5], 0.0, 0.0, 1.0]);
    x.map = h.mul(&Homography(x.map)).0;
    x.rendered = content.clone();
    if !x.valid() {
        l.hr_xform = None;
        return;
    }
    unmirror(l, &a.m);
}

/// Whether the layer's content changed since its original last matched it.
fn behind(l: &Layer) -> bool {
    match (&l.content, l.hr_xform.as_deref()) {
        (_, None) => false,
        (LayerContent::Raster(c), Some(x)) => x.rendered.changed_rect(c).is_none_or(|r| !r.is_empty()),
        (_, Some(_)) => true,
    }
}

/// Write the changes made to the layer's content since the original last matched it back into
/// the original. A whole-pixel move moves the map; anything else is sampled back pixel by pixel.
/// A change the original can't follow (another colour mode, a write-back past the budget) leaves
/// the layer with only what it shows.
pub(crate) fn reconcile(l: &mut Layer) {
    if !behind(l) {
        return;
    }
    let LayerContent::Raster(content) = &l.content else {
        l.hr_xform = None;
        return;
    };
    let Some(x) = l.hr_xform.as_deref_mut() else { return };
    if x.source.format() != content.format() {
        lose_original(l, "the colour mode changed");
        return;
    }
    if x.rendered.changed_rect(content).is_none() || !x.valid() {
        lose_original(l, "the change can't be mapped back");
        return;
    }
    if let Some((dx, dy)) = moved_by(&x.rendered, content) {
        x.map = Homography([1.0, 0.0, f64::from(dx), 0.0, 1.0, f64::from(dy), 0.0, 0.0, 1.0]).mul(&Homography(x.map)).0;
        x.rendered = content.clone();
        return;
    }
    match write_back(x, content) {
        Some(()) => x.rendered = content.clone(),
        None => lose_original(l, "the change is too large to write back"),
    }
}

/// `after` is `before` moved by whole pixels (and not by nothing): the move.
fn moved_by(before: &Surface, after: &Surface) -> Option<(i32, i32)> {
    let (b, a) = (before.content_bounds(), after.content_bounds());
    if b.is_empty() || a.is_empty() || b.width() != a.width() || b.height() != a.height() {
        return None;
    }
    let (dx, dy) = (a.x0 - b.x0, a.y0 - b.y0);
    if (dx, dy) == (0, 0) {
        return None;
    }
    // Strip by strip, so a large layer never needs a whole copy in memory.
    let mut y = b.y0;
    while y < b.y1 {
        let y1 = (y + TILE_SIZE).min(b.y1);
        let rb = Rect::new(b.x0, y, b.x1, y1);
        if before.read_region(rb) != after.read_region(rb.translate(dx, dy)) {
            return None;
        }
        y = y1;
    }
    Some((dx, dy))
}

/// Sample every changed pixel of `content` back into `x.source`. `None` past the budget, or when
/// the map can't be inverted.
fn write_back(x: &mut PixelXform, content: &Surface) -> Option<()> {
    let h = Homography(x.map);
    let inv = h.inverse()?;
    let n = content.channels();
    let format = content.format();
    let alpha = format.alpha.then(|| n.saturating_sub(1));
    let mut tiles: Vec<TileCoord> = Vec::new();
    for (c, t) in content.tiles() {
        if x.rendered.tile(*c).is_none_or(|o| !Arc::ptr_eq(t, o)) {
            tiles.push(*c);
        }
    }
    for (c, _) in x.rendered.tiles() {
        if content.tile(*c).is_none() {
            tiles.push(*c);
        }
    }
    let mut spent: u64 = 0;
    for c in tiles {
        let r = c.rect();
        let (w, ht) = (r.width() as usize, r.height() as usize);
        let old = x.rendered.read_region(r);
        let new_px = content.read_region(r);
        let changed: Vec<bool> = (0..w * ht).map(|i| old.get(i * n..(i + 1) * n) != new_px.get(i * n..(i + 1) * n)).collect();
        if !changed.iter().any(|c| *c) {
            continue;
        }
        // The content around the tile, one pixel wider, for bilinear samples at its edge.
        let around = Rect::new(r.x0 - 1, r.y0 - 1, r.x1 + 1, r.y1 + 1);
        let buf = content.read_region(around);
        let aw = around.width() as usize;
        // The original pixels that land in this tile.
        let corners = [(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)].map(|(px, py)| inv.apply(f64::from(px), f64::from(py)));
        if corners.iter().any(|(u, v)| !u.is_finite() || !v.is_finite()) {
            return None;
        }
        let fold = |f: fn(f64, f64) -> f64, init: f64, pick: fn(&(f64, f64)) -> f64| corners.iter().map(pick).fold(init, f);
        let sx0 = fold(f64::min, f64::MAX, |p| p.0).floor() - 1.0;
        let sy0 = fold(f64::min, f64::MAX, |p| p.1).floor() - 1.0;
        let sx1 = fold(f64::max, f64::MIN, |p| p.0).ceil() + 1.0;
        let sy1 = fold(f64::max, f64::MIN, |p| p.1).ceil() + 1.0;
        let reach = f64::from(photocraft_algo::transform::WARP_REACH);
        if [sx0, sy0, sx1, sy1].iter().any(|v| v.abs() > reach) {
            return None;
        }
        let sr = Rect::new(sx0 as i32, sy0 as i32, sx1 as i32, sy1 as i32);
        spent = spent.saturating_add(sr.width() as u64 * sr.height() as u64);
        if spent > WRITE_BACK_BUDGET {
            return None;
        }
        let sw = sr.width() as usize;
        let mut src = x.source.read_region(sr);
        let mut px = vec![0.0f32; n];
        let mut wrote = false;
        for sy in sr.y0..sr.y1 {
            for sx in sr.x0..sr.x1 {
                let (qx, qy) = h.apply(f64::from(sx) + 0.5, f64::from(sy) + 0.5);
                if !qx.is_finite() || !qy.is_finite() {
                    continue;
                }
                let (dxp, dyp) = (qx.floor(), qy.floor());
                if dxp < f64::from(r.x0) || dyp < f64::from(r.y0) || dxp >= f64::from(r.x1) || dyp >= f64::from(r.y1) {
                    continue;
                }
                let li = (dyp as i32 - r.y0) as usize * w + (dxp as i32 - r.x0) as usize;
                if !changed.get(li).copied().unwrap_or(false) {
                    continue;
                }
                bilinear(&buf, aw, n, alpha, qx - 0.5 - f64::from(around.x0), qy - 0.5 - f64::from(around.y0), &mut px);
                let si = (sy - sr.y0) as usize * sw + (sx - sr.x0) as usize;
                if let Some(dst) = src.get_mut(si * n..(si + 1) * n) {
                    dst.copy_from_slice(&px);
                    wrote = true;
                }
            }
        }
        if wrote {
            x.source.try_write_region(sr, &src).ok()?;
        }
    }
    x.source.prune();
    Some(())
}

/// Bilinear sample of the `n`-channel buffer `buf` (`w` wide) at (`u`, `v`) in pixel-centre
/// coordinates, alpha-weighted so erased neighbours don't bleed their colour.
fn bilinear(buf: &[f32], w: usize, n: usize, alpha: Option<usize>, u: f64, v: f64, out: &mut [f32]) {
    let h = buf.len() / (w * n).max(1);
    let clamp = |i: f64, hi: usize| (i.max(0.0) as usize).min(hi.saturating_sub(1));
    let (x0, y0) = (u.floor(), v.floor());
    let (fx, fy) = ((u - x0) as f32, (v - y0) as f32);
    let xs = [clamp(x0, w), clamp(x0 + 1.0, w)];
    let ys = [clamp(y0, h), clamp(y0 + 1.0, h)];
    let weights = [(1.0 - fx) * (1.0 - fy), fx * (1.0 - fy), (1.0 - fx) * fy, fx * fy];
    let taps = [(xs[0], ys[0]), (xs[1], ys[0]), (xs[0], ys[1]), (xs[1], ys[1])];
    out.iter_mut().for_each(|o| *o = 0.0);
    let mut a_sum = 0.0f32;
    for (&(tx, ty), &wt) in taps.iter().zip(&weights) {
        let i = (ty * w + tx) * n;
        let Some(p) = buf.get(i..i + n) else { continue };
        let a = alpha.and_then(|ai| p.get(ai).copied()).unwrap_or(1.0);
        a_sum += a * wt;
        for (c, (o, s)) in out.iter_mut().zip(p).enumerate() {
            if Some(c) == alpha {
                *o += s * wt;
            } else {
                *o += s * a * wt;
            }
        }
    }
    for (c, o) in out.iter_mut().enumerate() {
        if Some(c) != alpha {
            *o = if a_sum > 1e-6 { *o / a_sum } else { 0.0 };
        }
    }
}

/// Whether any layer of `layers` (groups included) has edits its original hasn't taken yet.
fn any_behind(layers: &[Layer]) -> bool {
    layers.iter().any(|l| behind(l) || l.children().is_some_and(any_behind))
}

fn reconcile_all(layers: &mut [Layer]) {
    for l in layers {
        reconcile(l);
        if let Some(ch) = l.children_mut() {
            reconcile_all(ch);
        }
    }
}

impl Session {
    /// Write every pending change of the active document's transformed layers back into their
    /// originals. Leaves the document (and its history) untouched when none is pending: a few
    /// pointer comparisons per transformed layer.
    pub(crate) fn hr_xform_sync(&mut self) {
        let Some(st) = self.active_mut() else { return };
        if !any_behind(&st.doc.layers) {
            return;
        }
        let doc = Arc::make_mut(&mut st.doc);
        reconcile_all(&mut doc.layers);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_color::PixelFormat;

    fn square() -> Layer {
        let mut s = Surface::new(PixelFormat::RGBA8);
        s.fill_rect(Rect::new(0, 0, 64, 64), &[1.0, 0.0, 0.0, 1.0]);
        Layer::new("L", LayerContent::Raster(s))
    }

    fn content(l: &Layer) -> &Surface {
        match &l.content {
            LayerContent::Raster(s) => s,
            _ => panic!("pixels"),
        }
    }

    #[test]
    fn scaling_down_and_up_keeps_the_original() {
        let mut l = square();
        let half = Homography([0.5, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 1.0]);
        let double = Homography([2.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 1.0]);
        assert!(transform(&mut l, &half, Interp::Bicubic, &Interrupt::NONE).unwrap());
        assert!(content(&l).content_bounds().width() <= 33);
        assert!(transform(&mut l, &double, Interp::Bicubic, &Interrupt::NONE).unwrap());
        let (src, map) = original(&l).unwrap();
        assert_eq!(src.content_bounds(), Rect::new(0, 0, 64, 64));
        assert!(Homography(map).is_identity());
        // Inside stays the original colour exactly.
        assert_eq!(content(&l).pixel(32, 32), vec![1.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn commands_keep_the_original_through_transform_paint_and_move() {
        use serde_json::json;
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 200, "height": 200})).unwrap();
        s.execute("layer.new.layer", json!({})).unwrap();
        s.execute("paint.stroke", json!({"points": [[40, 40], [160, 40]], "size": 6, "hardness": 1.0})).unwrap();
        let id = s.active().unwrap().active_layer.unwrap();
        let original_bounds = original_of(&s, id).map(|_| ()).is_none();
        assert!(original_bounds, "no original before a transform");
        s.execute("edit.transform", json!({"scaleX": 25, "scaleY": 25})).unwrap();
        // The stroke in the original keeps its full length.
        let (w, _) = original_of(&s, id).unwrap();
        assert!(w >= 100, "original keeps its width: {w}");
        // Painting on the small layer reaches the original, and so does a move.
        s.execute("paint.stroke", json!({"points": [[100, 100]], "size": 4, "hardness": 1.0})).unwrap();
        s.execute("layer.translate", json!({"dx": 7, "dy": 0})).unwrap();
        s.execute("edit.transform", json!({"scaleX": 400, "scaleY": 400})).unwrap();
        let st = s.active().unwrap();
        let l = st.doc.layer(id).unwrap();
        let (_, map) = original(l).unwrap();
        assert!((map[0] - 1.0).abs() < 1e-6, "back at full size: {map:?}");
        let shown = match &l.content {
            LayerContent::Raster(c) => c.content_bounds(),
            _ => panic!("pixels"),
        };
        assert!(shown.width() >= 100, "shown at full size: {shown:?}");
    }

    fn original_of(s: &Session, id: photocraft_doc::LayerId) -> Option<(i32, i32)> {
        let l = s.active()?.doc.layer(id)?;
        let (src, _) = original(l)?;
        let b = src.content_bounds();
        Some((b.width() as i32, b.height() as i32))
    }

    #[test]
    fn painting_lands_in_the_original_and_moves_move_the_map() {
        let mut l = square();
        let half = Homography([0.5, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 1.0]);
        transform(&mut l, &half, Interp::Bilinear, &Interrupt::NONE).unwrap();
        if let LayerContent::Raster(s) = &mut l.content {
            s.fill_rect(Rect::new(8, 8, 16, 16), &[0.0, 0.0, 1.0, 1.0]);
        }
        reconcile(&mut l);
        let (src, _) = original(&l).unwrap();
        // The painted square, at twice its size in the original.
        assert_eq!(src.pixel(24, 24), vec![0.0, 0.0, 1.0, 1.0]);
        assert_eq!(src.pixel(4, 4), vec![1.0, 0.0, 0.0, 1.0]);
        let moved = content(&l).translated(5, 3, content(&l).content_bounds());
        l.content = LayerContent::Raster(moved);
        reconcile(&mut l);
        let (_, map) = original(&l).unwrap();
        assert_eq!((map[2], map[5]), (5.0, 3.0));
    }

    #[test]
    fn losing_the_original_on_a_colour_mode_change_says_so() {
        use serde_json::json;
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 200, "height": 200})).unwrap();
        s.execute("layer.new.layer", json!({})).unwrap();
        s.execute("paint.stroke", json!({"points": [[40, 40], [160, 40]], "size": 6, "hardness": 1.0})).unwrap();
        let id = s.active().unwrap().active_layer.unwrap();
        s.execute("edit.transform", json!({"scaleX": 25, "scaleY": 25})).unwrap();
        assert!(original_of(&s, id).is_some());
        let _ = take_notice();
        s.execute("image.mode.grayscale", json!({})).unwrap();
        assert!(original_of(&s, id).is_none(), "another colour mode drops the original");
        assert!(take_notice().is_some_and(|m| m.contains("colour mode")), "and says so");
    }
}
