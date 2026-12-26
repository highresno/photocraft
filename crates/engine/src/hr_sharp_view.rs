//! fork(vector-layers): sharp type and shapes when zoomed in (UPSTREAM.md › Sharp type and shapes when zoomed in).
//!
//! The canvas shows the document's own pixels, so past 100 % type and shape edges are drawn as
//! magnified pixels. [`sharp_view`] builds a copy of one region of the document scaled up by a
//! whole factor, as Image Size does it (pixel layers with Nearest Neighbor, so they look exactly
//! as they do on the canvas, and type, shapes, smart objects and layer styles re-rendered from
//! their vector data at the new size), and composites it. The canvas draws the result over the
//! region. The document itself is never changed, and exports are unaffected.

use photocraft_algo::resample::{Resample, crop_surface};
use photocraft_doc::{Document, Layer, LayerContent, Size};
use photocraft_geom::Rect;
use photocraft_raster::Surface;

use crate::image_cmds::{crop_doc, for_each_layer, for_each_surface, resample_doc};

#[path = "hr_sharp_fx.rs"]
mod hr_sharp_fx;

/// Most pixels the scaled region may have (the composite holds 16 bytes per pixel).
pub const MAX_PIXELS: u64 = 6_000_000;
/// Most pixels the vector layers in the region may cover once scaled (type is rendered whole,
/// not only the part in view).
const MAX_VECTOR_PIXELS: u64 = 48_000_000;
/// Largest scale.
pub const MAX_SCALE: u32 = 16;
/// Layers this far (in document pixels) outside the region still count: their styles (a drop
/// shadow, an outer glow) can reach into it.
const REACH: i32 = 512;

/// Whether `l` draws from vector data that a re-render at a larger size makes sharper.
fn is_vector(l: &Layer) -> bool {
    l.vector_mask.is_some() || matches!(l.content, LayerContent::Text(_) | LayerContent::Shape(_))
}

/// The document area `l` draws in, before styles.
fn bounds(l: &Layer, canvas: Rect) -> Rect {
    photocraft_compose::layer_bounds(l, canvas)
}

/// Whether the region `r` of `doc` shows vector content that [`sharp_view`] would sharpen at
/// `scale`, and nothing near it that it can't scale faithfully. Effect layers, smart filters and
/// live effects are fine when every filter in their stack is a colour change or a blur whose size
/// scales with the view (`hr_sharp_fx`); any other filter keeps its sizes in pixels and would look
/// different scaled up, so a stack holding one turns the sharp view off where it reaches.
pub fn worth_it(doc: &Document, r: Rect, scale: u32) -> bool {
    fn walk(layers: &[Layer], canvas: Rect, r: Rect, scale: u32, found: &mut bool, depth: usize) -> bool {
        if depth > 64 {
            return false;
        }
        for l in layers {
            if !l.visible {
                continue;
            }
            let near = !bounds(l, canvas).intersect(&r.inflate(REACH)).is_empty();
            // fork(vector-layers): only a stack that reaches the region and can't scale turns it off.
            if near && !hr_sharp_fx::layer_scales(l, scale) {
                return false;
            }
            if is_vector(l) && !bounds(l, canvas).intersect(&r).is_empty() {
                *found = true;
            }
            if let Some(ch) = l.children()
                && !walk(ch, canvas, r, scale, found, depth + 1)
            {
                return false;
            }
        }
        true
    }
    let mut found = false;
    walk(&doc.layers, doc.bounds(), r, scale, &mut found, 0) && found
}

/// The scale [`sharp_view`] would use for region `r` at `zoom` (screen pixels per document
/// pixel), or `None` when it would not be sharper than the canvas.
pub fn scale_for(doc: &Document, r: Rect, zoom: f32) -> Option<u32> {
    if !zoom.is_finite() || zoom <= 1.0 || r.is_empty() {
        return None;
    }
    let area = u64::from(r.width()) * u64::from(r.height());
    let mut vector = 0u64;
    for_each_layer_ref(&doc.layers, &mut |l| {
        if l.visible && is_vector(l) {
            let b = bounds(l, doc.bounds());
            if !b.intersect(&r.inflate(REACH)).is_empty() {
                vector = vector.saturating_add(u64::from(b.width()) * u64::from(b.height()));
            }
        }
    });
    let mut s = (zoom.ceil() as u32).clamp(1, MAX_SCALE);
    while s >= 2 {
        let k = u64::from(s) * u64::from(s);
        if area.saturating_mul(k) <= MAX_PIXELS && vector.saturating_mul(k) <= MAX_VECTOR_PIXELS {
            return Some(s);
        }
        s -= 1;
    }
    None
}

fn for_each_layer_ref(layers: &[Layer], f: &mut dyn FnMut(&Layer)) {
    for l in layers {
        f(l);
        if let Some(ch) = l.children() {
            for_each_layer_ref(ch, f);
        }
    }
}

/// Region `r` of `doc` composited at `scale` times its size: the result covers
/// `r.width() · scale` × `r.height() · scale` pixels, from (0, 0).
pub fn sharp_view(doc: &Document, r: Rect, scale: u32) -> Result<photocraft_compose::Buffer, String> {
    let r = r.intersect(&doc.bounds());
    if r.is_empty() || !(2..=MAX_SCALE).contains(&scale) {
        return Err("nothing to sharpen".into());
    }
    let (nw, nh) = (r.width().saturating_mul(scale), r.height().saturating_mul(scale));
    if u64::from(nw) * u64::from(nh) > MAX_PIXELS {
        return Err("region too large".into());
    }
    let mut d = doc.clone();
    // Nothing outside the composite is needed: alpha channels, the selection, the quick mask.
    d.channels.clear();
    d.quick_mask = None;
    d.selection = None;
    // Live filters' render stands in for its layer, scaled up like pixels (UPSTREAM.md › Live
    // Effects); its vectors would otherwise show unfiltered.
    // fork(vector-layers): stacks that scale are rendered again after the resample, at the view's scale,
    // with their blur sizes scaled (`hr_sharp_fx`); the rest stand in with their render as before.
    let mut rerender = Vec::new();
    for_each_layer(&mut d.layers, &mut |l| {
        if hr_sharp_fx::rerenders(l, scale) {
            hr_sharp_fx::scale_stack(l, scale);
            crate::hr_extrude_cmds::place_in_view(doc, l, r, scale); // fork(pixel-effects): UPSTREAM.md › Extrude
            rerender.push(l.id);
            return;
        }
        if let Some(shown) = l.live_view().cloned() {
            // fork(live-effects): the render already shows the layer at its Fill (hr_fill_split).
            if l.fill_in_stack() {
                l.fill_opacity = 1.0;
            }
            l.content = LayerContent::Raster(shown);
        }
        l.effects.live = None;
    });
    // Vector layers that can't reach the region are left out (an empty pixel layer keeps the
    // layer order, clipping and groups as they were), so they aren't re-rendered at the scale.
    let keep = r.inflate(REACH);
    let canvas = d.bounds();
    for_each_layer(&mut d.layers, &mut |l| {
        if is_vector(l) && l.children().is_none() && bounds(l, canvas).intersect(&keep).is_empty() {
            l.content = LayerContent::Raster(Surface::new(doc_format(doc)));
            l.vector_mask = None;
        }
    });
    // Cut every stored surface to the region (with a margin for styles and filters that read
    // around a pixel), so scaling costs what the region holds, not what the layers do.
    let clip = r.inflate(REACH).intersect(&canvas.inflate(REACH));
    for_each_surface(&mut d.layers, true, &mut |s, _| *s = crop_surface(s, clip));
    for_each_layer(&mut d.layers, &mut |l| {
        if let Some(m) = &mut l.mask {
            m.surface = crop_surface(&m.surface, clip);
        }
        if let Some(fc) = &mut l.fill_cache {
            fc.surface = crop_surface(&fc.surface, clip);
        }
        l.video = None;
    });
    crop_doc(&mut d, "sharp view", r, true, [0.0, 0.0, 0.0, 0.0]).map_err(|e| e.to_string())?;
    resample_doc(&mut d, "sharp view", nw, nh, Resample::Nearest).map_err(|e| e.to_string())?;
    if d.size != Size::new(nw, nh) {
        return Err("unexpected size".into());
    }
    hr_sharp_fx::render_stacks(&mut d, &rerender)?;
    Ok(photocraft_compose::render(&d, d.bounds()))
}

/// The pixel format of `doc`'s layers (an empty layer of it composites as nothing).
fn doc_format(doc: &Document) -> photocraft_color::PixelFormat {
    doc.pixel_format()
}
