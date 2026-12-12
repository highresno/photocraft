//! fork(vector-layers): Layers panel thumbnails for Vector layers and their shapes (UPSTREAM.md › Vector layer
//! thumbnails). Like the Vector app: a square that fits the whole shape, letterboxed over a
//! checkerboard. A shape layer shows its own shape; a Vector layer shows all its visible shapes
//! together.

use photocraft_doc::{Layer, LayerContent};

use super::{PhotocraftApp, mask_thumbs_ui, thumbs::surface_fingerprint};

const SIDE: usize = 64;

/// Whether `layer` gets a fitted vector thumbnail: a shape layer, or a Vector layer.
pub(crate) fn wants(layer: &Layer) -> bool {
    photocraft_engine::hr_vector_layer::is_vector_kind(layer)
}

/// The rasterised shapes `layer` shows, bottom first: itself, or a Vector layer's visible shapes
/// (nested groups included, to a bounded depth), each with the opacity it is drawn at inside the
/// layer (a shape's Opacity and Fill, its groups' Opacity). The layer's own Opacity is left out,
/// as on every other thumbnail.
fn shapes(layer: &Layer) -> Vec<(&photocraft_raster::Surface, f32)> {
    fn walk<'a>(l: &'a Layer, alpha: f32, depth: usize, out: &mut Vec<(&'a photocraft_raster::Surface, f32)>) {
        if let LayerContent::Shape(s) = &l.content {
            if let Some(c) = &s.cache {
                let own = if depth == 0 { 1.0 } else { l.opacity.clamp(0.0, 1.0) * l.fill_opacity.clamp(0.0, 1.0) };
                out.push((c, alpha * own));
            }
        } else if depth < 16
            && let Some(children) = l.children()
        {
            let alpha = if depth == 0 { alpha } else { alpha * l.opacity.clamp(0.0, 1.0) };
            for c in children.iter().filter(|c| c.visible) {
                walk(c, alpha, depth + 1, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(layer, 1.0, 0, &mut out);
    out
}

impl PhotocraftApp {
    /// The cached fitted thumbnail of a shape or Vector layer (see the module docs); `None` when
    /// it has nothing drawn, so the caller shows its icon.
    pub(crate) fn hr_vector_thumb(&mut self, ctx: &egui::Context, layer: &Layer) -> Option<egui::TextureId> {
        let surfaces = shapes(layer);
        if surfaces.is_empty() {
            return None;
        }
        let mut rev: u64 = 0x5ec7_0a11 ^ (1 << 61);
        for (s, a) in &surfaces {
            rev = (rev ^ surface_fingerprint(s) ^ u64::from(a.to_bits())).wrapping_mul(0x100_0000_01b3);
        }
        let key = (layer.id, mask_thumbs_ui::THUMB_LAYER);
        if let Some((r, tex)) = self.thumbs.get(&key)
            && *r == rev
        {
            return Some(tex.id());
        }
        let mut bounds = photocraft_geom::Rect::EMPTY;
        for (s, _) in &surfaces {
            let b = photocraft_compose::bounds::content_bounds(s);
            if !b.is_empty() {
                bounds = if bounds.is_empty() { b } else { bounds.union(&b) };
            }
        }
        if bounds.is_empty() {
            return None;
        }
        let img = fitted(bounds, |x, y| {
            let mut acc = [0.0f32; 4];
            let mut px = [0.0f32; 8];
            for (s, a) in &surfaces {
                let n = s.channels().min(px.len());
                s.read_pixel(x, y, &mut px[..n]);
                let mut c = photocraft_raster::to_rgba(&s.format(), &px[..n]);
                c[3] *= a;
                acc = over(c, acc);
            }
            acc
        });
        Some(self.store_thumb(ctx, key, rev, img))
    }
}

/// Straight-alpha `top` over `under`.
fn over(top: [f32; 4], under: [f32; 4]) -> [f32; 4] {
    let a = top[3] + under[3] * (1.0 - top[3]);
    if a <= 0.0 {
        return [0.0; 4];
    }
    let mix = |t: f32, u: f32| (t * top[3] + u * under[3] * (1.0 - top[3])) / a;
    [mix(top[0], under[0]), mix(top[1], under[1]), mix(top[2], under[2]), a]
}

/// A `SIDE`-pixel square showing all of `frame` (with a small margin), centred, transparent
/// around it; each pixel averages a 2×2 grid of samples so thin strokes stay visible.
fn fitted(frame: photocraft_geom::Rect, mut f: impl FnMut(i32, i32) -> [f32; 4]) -> egui::ColorImage {
    let (w, h) = (frame.width().max(1) as f32, frame.height().max(1) as f32);
    let inner = SIDE as f32 * 0.84;
    let scale = w.max(h) / inner;
    let (ox, oy) = ((SIDE as f32 - w / scale) / 2.0, (SIDE as f32 - h / scale) / 2.0);
    let mut px = vec![egui::Color32::TRANSPARENT; SIDE * SIDE];
    for ty in 0..SIDE {
        for tx in 0..SIDE {
            let mut sum = [0.0f32; 4];
            for (sx, sy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let dx = (tx as f32 - ox + sx) * scale;
                let dy = (ty as f32 - oy + sy) * scale;
                if dx < 0.0 || dy < 0.0 || dx >= w || dy >= h {
                    continue;
                }
                let c = f(frame.x0.saturating_add(dx as i32), frame.y0.saturating_add(dy as i32));
                // Premultiply while averaging, so transparent samples don't darken edges.
                sum[0] += c[0] * c[3];
                sum[1] += c[1] * c[3];
                sum[2] += c[2] * c[3];
                sum[3] += c[3];
            }
            if sum[3] <= 0.0 {
                continue;
            }
            let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            let a = sum[3] / 4.0;
            if let Some(out) = px.get_mut(ty * SIDE + tx) {
                *out = egui::Color32::from_rgba_unmultiplied(q(sum[0] / sum[3]), q(sum[1] / sum[3]), q(sum[2] / sum[3]), q(a));
            }
        }
    }
    egui::ColorImage::new([SIDE, SIDE], px)
}
