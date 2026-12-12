//! fork(live-effects): "Ignore Artboard Edges" (UPSTREAM.md › Effects ignore artboard edges).
//!
//! A layer cut off by the canvas (Magnus's artboard) has no real edge there, so an effect that
//! asks for it (Bevel & Emboss, [`photocraft_doc::Effect::ignores_canvas_edges`]) gets a shape that carries on
//! past the canvas: every pixel outside takes the value of the nearest canvas pixel. Only edges
//! that show on the canvas are bevelled, shaded or glowed. The CPU compositor, the live Effects
//! stack and the GPU compositor (through `layer_shape`) all read the shape here.

use photocraft_doc::Layer;
use photocraft_geom::Rect;

/// Whether `layer`'s effect shape carries on past the canvas.
pub fn ignores_canvas_edges(layer: &Layer) -> bool {
    layer.effects.items.iter().any(|e| e.enabled() && e.ignores_canvas_edges())
}

/// `shape(r)` over `rect`, with every pixel outside `canvas` taking the value of the nearest
/// canvas pixel (`shape` is asked only for pixels inside the canvas). Unchanged when `rect` lies
/// inside the canvas or the canvas is empty.
pub(crate) fn extend_past(rect: Rect, canvas: Rect, shape: impl FnOnce(Rect) -> Vec<f32>) -> Vec<f32> {
    if rect.is_empty() || canvas.is_empty() || canvas.contains_rect(&rect) {
        return shape(rect);
    }
    let cx = |x: i32| x.clamp(canvas.x0, canvas.x1 - 1);
    let cy = |y: i32| y.clamp(canvas.y0, canvas.y1 - 1);
    let inner = Rect::new(cx(rect.x0), cy(rect.y0), cx(rect.x1 - 1) + 1, cy(rect.y1 - 1) + 1);
    let base = shape(inner);
    let iw = inner.width() as usize;
    let mut out = Vec::with_capacity(rect.width() as usize * rect.height() as usize);
    for y in rect.y0..rect.y1 {
        let row = (cy(y) - inner.y0) as usize * iw;
        for x in rect.x0..rect.x1 {
            out.push(base.get(row + (cx(x) - inner.x0) as usize).copied().unwrap_or(0.0));
        }
    }
    out
}

/// Shape damage `damage` grown to what it changes past the canvas: a changed pixel on the
/// canvas edge is copied outward to the end of `region`.
pub fn grow_damage(damage: Rect, canvas: Rect, region: Rect) -> Rect {
    if damage.is_empty() || canvas.is_empty() {
        return damage;
    }
    let mut d = damage;
    if d.x0 <= canvas.x0 {
        d.x0 = d.x0.min(region.x0);
    }
    if d.y0 <= canvas.y0 {
        d.y0 = d.y0.min(region.y0);
    }
    if d.x1 >= canvas.x1 {
        d.x1 = d.x1.max(region.x1);
    }
    if d.y1 >= canvas.y1 {
        d.y1 = d.y1.max(region.y1);
    }
    d.intersect(&region)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixels_past_the_canvas_copy_the_nearest_edge_pixel() {
        let canvas = Rect::new(0, 0, 4, 4);
        // Shape = x coordinate + 10 × y, asked only inside the canvas.
        let shape = |r: Rect| {
            assert!(canvas.contains_rect(&r));
            (r.y0..r.y1).flat_map(|y| (r.x0..r.x1).map(move |x| (x + 10 * y) as f32)).collect()
        };
        let out = extend_past(Rect::new(-2, 2, 6, 3), canvas, shape);
        assert_eq!(out, vec![20.0, 20.0, 20.0, 21.0, 22.0, 23.0, 23.0, 23.0]);
        let corner = extend_past(Rect::new(5, 5, 6, 6), canvas, shape);
        assert_eq!(corner, vec![33.0]);
    }

    #[test]
    fn damage_on_the_canvas_edge_reaches_the_region_edge() {
        let canvas = Rect::new(0, 0, 100, 100);
        let region = Rect::new(-10, -10, 110, 110);
        assert_eq!(grow_damage(Rect::new(90, 20, 100, 30), canvas, region), Rect::new(90, 20, 110, 30));
        assert_eq!(grow_damage(Rect::new(20, 20, 30, 30), canvas, region), Rect::new(20, 20, 30, 30));
    }
}
