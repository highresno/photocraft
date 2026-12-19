//! fork(pixel-effects): what the centred distortions pull in from past the layer's edge (Magnus,
//! 2026-12-19; UPSTREAM.md › Distort effects).
//!
//! Twirl, Pinch, Spherize, Pond Ripple and Polar Coordinates work inside an ellipse that can
//! reach past the layer's pixels; where they pull from there, they showed transparency. Their
//! `edges` setting chooses: `transparent` (as before), `repeatEdges` (the layer's edge pixels
//! stretch outwards) or `mirrorEdges` (the layer is reflected at its edge). For the last two the
//! filter runs on a copy of the layer extended that way over its ellipse, and the result is cut
//! back to the layer's box, so the layer never grows.
//!
//! Puppet Warp and Perspective Warp have the same setting (Magnus, 2026-12-19; UPSTREAM.md ›
//! Puppet and Perspective Warp effects): where a pin or corner pulls the picture in from its
//! edge, the gap is transparent, the edge pixels stretched, or the picture mirrored.

use photocraft_geom::Rect;
use photocraft_raster::Surface;
use serde_json::Value;

/// The setting's key.
pub const EDGES: &str = "edges";
/// Its choices, the first the default.
pub const CHOICES: &str = "transparent|repeatEdges|mirrorEdges";
/// Largest area (pixels) extended; past it the filter runs as `transparent`.
const MAX_PIXELS: u64 = 400_000_000;

/// Whether `key` of `command` is the edges setting (the form shows it as a dropdown, as Magnus
/// asked, though it has three choices).
pub fn is_edges(command: &str, key: &str) -> bool {
    key == EDGES && takes_edges(command)
}

/// Whether `command` has the edges setting: the centred distortions and the two warps.
pub fn takes_edges(command: &str) -> bool {
    crate::cmd::hr_fx_centre::is_centred(command) || command == crate::cmd::hr_warp_fx::PUPPET || command == crate::cmd::hr_warp_fx::PERSPECTIVE
}

/// `Some(mirror)` when `command` with `params` extends the layer past its edge.
fn mode(command: &str, params: &Value) -> Option<bool> {
    if !takes_edges(command) {
        return None;
    }
    // Polar Coordinates reads its whole bounds as the source picture: by default it repeats the
    // layer's edge there, so no transparent wedge opens at 12 o'clock.
    let default = if command == "filter.distort.polarCoordinates" { "repeatEdges" } else { "transparent" };
    match params.get(EDGES).and_then(Value::as_str).unwrap_or(default) {
        "repeatEdges" => Some(false),
        "mirrorEdges" => Some(true),
        _ => None,
    }
}

/// Where coordinate `v` lands inside `lo..hi`: clamped, or reflected (edge pixel not repeated).
fn fold(v: i32, lo: i32, hi: i32, mirror: bool) -> i32 {
    let n = hi - lo;
    if n <= 1 {
        return lo;
    }
    if !mirror {
        return v.clamp(lo, hi - 1);
    }
    let period = 2 * (n - 1);
    let t = (v - lo).rem_euclid(period);
    lo + if t < n { t } else { period - t }
}

/// Run `apply` on `surf` as the `edges` setting of `command`'s `params` asks. `bounds` is the
/// filter's ellipse box (for the warps, the layer's box grown by how far they pull). Without an extending setting it is just `apply(surf)`.
pub(crate) fn run<E>(
    command: &str,
    params: &Value,
    surf: &Surface,
    bounds: Rect,
    apply: impl FnOnce(&Surface) -> std::result::Result<Surface, E>,
) -> std::result::Result<Surface, E> {
    let content = surf.content_bounds();
    let Some(mirror) = mode(command, params) else { return apply(surf) };
    let reach = bounds.union(&content);
    let big = u64::from(reach.width()) * u64::from(reach.height()) > MAX_PIXELS;
    if content.is_empty() || big || content.contains_rect(&reach) {
        return apply(surf);
    }
    let ch = surf.format().channels();
    let src = surf.read_region(content);
    let (cw, w) = (content.width() as usize, reach.width() as usize);
    let mut data = vec![0.0f32; w * reach.height() as usize * ch];
    let cols: Vec<usize> = (reach.x0..reach.x1).map(|x| (fold(x, content.x0, content.x1, mirror) - content.x0) as usize).collect();
    for (row, y) in data.chunks_exact_mut((w * ch).max(1)).zip(reach.y0..reach.y1) {
        let sy = (fold(y, content.y0, content.y1, mirror) - content.y0) as usize;
        let Some(line) = src.get(sy * cw * ch..(sy + 1) * cw * ch) else { continue };
        for (px, sx) in row.chunks_exact_mut(ch.max(1)).zip(&cols) {
            if let Some(from) = line.get(sx * ch..(sx + 1) * ch) {
                px.copy_from_slice(from);
            }
        }
    }
    let mut extended = surf.clone();
    extended.write_region(reach, &data);
    let mut out = apply(&extended)?;
    // Cut back to the layer's box: nothing outside it.
    let shown = out.content_bounds();
    if !content.contains_rect(&shown) {
        let mut px = out.read_region(shown);
        let n = shown.width() as usize * ch;
        for (row, y) in px.chunks_exact_mut(n.max(1)).zip(shown.y0..shown.y1) {
            for (i, x) in (shown.x0..shown.x1).enumerate() {
                if !content.contains(x, y) {
                    row[i * ch..(i + 1) * ch].fill(0.0);
                }
            }
        }
        out.write_region(shown, &px);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::fold;

    #[test]
    fn mirror_reflects_and_repeat_clamps() {
        assert_eq!((-3..8).map(|v| fold(v, 0, 4, true)).collect::<Vec<_>>(), vec![3, 2, 1, 0, 1, 2, 3, 2, 1, 0, 1]);
        assert_eq!(fold(-5, 0, 4, false), 0);
        assert_eq!(fold(9, 0, 4, false), 3);
    }
}
