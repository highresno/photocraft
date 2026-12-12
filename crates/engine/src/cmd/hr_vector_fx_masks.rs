//! fork(masks, vector-effects): effect masks for what a Vector layer draws as vectors (UPSTREAM.md › Effect masks on
//! Vector layers).
//!
//! Every effect has its own mask, found through the same lookups the pixel effects use
//! (`fx_layer_cmds::layer_stage_mask` and `fx_layer_cmds::effects_mask`), so a mask works the same
//! on every layer kind. Vector results are shapes, not pixels, so a masked vector effect (Symmetry,
//! Offset Path, the other vector effects, a Color Overlay drawn as vectors) is a *switch*: each
//! shape is drawn once per on/off combination of the masked effects, masked to where exactly that
//! combination shows (the effect's mask where it is on, its inverse where it is off), times the
//! overall Effects mask. Where the overall mask hides the effects, the plain shape shows. A vector
//! Stroke takes its own mask times the overall one. Painting one effect's mask therefore hides
//! only that effect, as in the pixel stack.

use std::collections::HashMap;

use photocraft_color::PixelFormat;
use photocraft_doc::{Layer, LayerMask, SmartFilter};
use photocraft_geom::Rect;
use photocraft_raster::Surface;

/// Masked effects past this many show everywhere: each one doubles the drawings of a shape.
pub(super) const MAX_SWITCHES: usize = 5;

/// One factor of a drawing's mask: a mask, and whether it counts inverted.
pub(super) type Factor<'a> = (&'a LayerMask, bool);

/// Where a drawing shows.
pub(super) enum Shown {
    Everywhere,
    Nowhere,
    Masked(LayerMask),
}

impl Shown {
    /// The mask the drawing's layer gets (`None`: no mask).
    pub(super) fn mask(&self) -> Option<LayerMask> {
        match self {
            Shown::Masked(m) => Some(m.clone()),
            _ => None,
        }
    }

    pub(super) fn nowhere(&self) -> bool {
        matches!(self, Shown::Nowhere)
    }
}

/// The area a mask surface holds pixels in (its tiles).
fn tile_area(s: &Surface) -> Rect {
    s.tiles().fold(Rect::EMPTY, |r, (c, _)| if r.is_empty() { c.rect() } else { r.union(&c.rect()) })
}

/// A mask value `v` at density `d`, inverted or not.
fn value(v: f32, d: f32, invert: bool) -> f32 {
    let v = 1.0 - d * (1.0 - v.clamp(0.0, 1.0));
    if invert { 1.0 - v } else { v }
}

/// Products of effect masks for one Vector layer: each mask baked once (Feather, Expand), each
/// product made once.
pub(super) struct Masks<'a> {
    canvas: Rect,
    seen: Vec<&'a LayerMask>,
    /// (density, the mask with Feather and Expand baked in), by index in `seen`.
    baked: Vec<(f32, LayerMask)>,
    products: HashMap<Vec<(usize, bool)>, Option<LayerMask>>,
}

impl<'a> Masks<'a> {
    pub(super) fn new(canvas: Rect) -> Self {
        Masks { canvas, seen: Vec::new(), baked: Vec::new(), products: HashMap::new() }
    }

    fn index(&mut self, m: &'a LayerMask) -> usize {
        if let Some(i) = self.seen.iter().position(|s| std::ptr::eq(*s, m)) {
            return i;
        }
        let eff = crate::fx_layer_cmds::effective_stage_mask(m, self.canvas).into_owned();
        self.seen.push(m);
        self.baked.push((eff.density.clamp(0.0, 1.0), eff));
        self.seen.len() - 1
    }

    /// Where a drawing masked by all of `factors` shows.
    pub(super) fn product(&mut self, factors: &[Factor<'a>]) -> Shown {
        let mut key: Vec<(usize, bool)> = factors.iter().map(|(m, inv)| (self.index(m), *inv)).collect();
        key.sort_unstable();
        key.dedup();
        if key.is_empty() {
            return Shown::Everywhere;
        }
        if !self.products.contains_key(&key) {
            let made = self.make(&key);
            self.products.insert(key.clone(), made);
        }
        match self.products.get(&key) {
            Some(Some(m)) => Shown::Masked(m.clone()),
            _ => Shown::Nowhere,
        }
    }

    /// The product of the masks in `key`, or `None` when it hides everything.
    fn make(&self, key: &[(usize, bool)]) -> Option<LayerMask> {
        let parts: Vec<(f32, &LayerMask, bool)> = key.iter().filter_map(|(i, inv)| self.baked.get(*i).map(|(d, m)| (*d, m, *inv))).collect();
        let area = parts.iter().map(|(_, m, _)| tile_area(&m.surface)).fold(Rect::EMPTY, |r, a| {
            if r.is_empty() {
                a
            } else if a.is_empty() {
                r
            } else {
                r.union(&a)
            }
        });
        let default: f32 = parts.iter().map(|(d, m, inv)| value(m.surface.default_pixel().first().copied().unwrap_or(1.0), *d, *inv)).product();
        let mut surface = Surface::with_default(PixelFormat::GRAY8, &[default]);
        if !area.is_empty() && crate::allocation::check_dense(area, 8, "the effect mask").is_ok() {
            let n = (area.width() as usize).saturating_mul(area.height() as usize);
            let mut vals = vec![1.0f32; n];
            for (d, m, inv) in &parts {
                let ch = m.surface.channels().max(1);
                let read = m.surface.read_region(area);
                for (v, px) in vals.iter_mut().zip(read.chunks_exact(ch)) {
                    *v *= value(px.first().copied().unwrap_or(1.0), *d, *inv);
                }
            }
            surface.write_region(area, &vals);
        }
        surface.prune();
        if surface.tile_count() == 0 && default <= 0.0 {
            return None;
        }
        Some(LayerMask { surface, enabled: true, linked: true, density: 1.0, feather: 0.0, expand: 0.0 })
    }
}

/// The masked ones of `stages` in layer `l`'s Effects list: (stage, its mask), at most `room`.
pub(super) fn switches<'a>(l: &'a Layer, stages: impl Iterator<Item = &'a SmartFilter>, room: usize) -> Vec<(&'a SmartFilter, &'a LayerMask)> {
    stages.filter_map(|f| crate::fx_layer_cmds::layer_stage_mask(l, f).map(|m| (f, m))).take(room).collect()
}

/// Whether stage `f` is switched off in combination `bits` of `sw` (bit `i` set: switch `i` on).
/// A stage that is not a switch is always on.
pub(super) fn off(sw: &[(&SmartFilter, &LayerMask)], bits: u32, f: &SmartFilter) -> bool {
    sw.iter().position(|(g, _)| std::ptr::eq(*g, f)).is_some_and(|i| bits & (1 << i) == 0)
}

/// The mask factors of combination `bits` of `sw`.
pub(super) fn factors<'a, 'b>(sw: &'b [(&'a SmartFilter, &'a LayerMask)], bits: u32) -> impl Iterator<Item = Factor<'a>> + 'b {
    sw.iter().enumerate().map(move |(i, (_, m))| (*m, bits & (1 << i) == 0))
}

/// Fingerprint of every effect mask that changes what Vector layer `v` and its shapes `srcs` draw
/// as vectors, for the regeneration key.
pub(super) fn key(v: &Layer, srcs: &[&Layer]) -> Vec<[u8; 32]> {
    let mut out = Vec::new();
    for l in std::iter::once(v).chain(srcs.iter().copied()) {
        let Some(sm) = l.effects.live.as_deref() else { continue };
        let masks = sm
            .smart_filters
            .iter()
            .filter(|f| f.visible && photocraft_doc::is_vector_filter(f))
            .filter_map(|f| crate::fx_layer_cmds::layer_stage_mask(l, f))
            .chain(crate::fx_layer_cmds::effects_mask(sm).filter(|_| std::ptr::eq(l, v)));
        for m in masks {
            let mut h = blake3::Hasher::new();
            h.update(&l.id.0.to_le_bytes());
            h.update(&crate::fx_layer_cmds::mask_fingerprint(m));
            h.update(&m.density.to_le_bytes());
            h.update(&m.feather.to_le_bytes());
            h.update(&m.expand.to_le_bytes());
            out.push(*h.finalize().as_bytes());
        }
    }
    out
}
