//! fork(transform): the numbers of the Transform panel follow the picture (UPSTREAM.md › Transform
//! panel). Image Size, Canvas Size, Crop, Image Rotation and Free Transform carry the position,
//! scale and turn a layer remembers (`photocraft_doc::hr_pose`) the way they carry the layer.

use std::collections::HashSet;

use photocraft_doc::hr_pose::{pivot, set_pivot, set_stored_pose, stored_pose};
use photocraft_doc::{Document, Layer, LayerContent, LayerId};
use photocraft_geom::{Affine, Point};

/// How a mirroring map reads as a mirror along one axis followed by a turn: whether it mirrors
/// left-right (else top-bottom), and the turn in degrees, whichever turn is smaller. `None` for a
/// map that does not mirror.
pub(crate) fn mirror(m: &[f64; 6]) -> Option<(bool, f64)> {
    if m[0] * m[3] - m[1] * m[2] >= 0.0 {
        return None;
    }
    // Left-right: the x axis points the other way before the turn. Top-bottom: the x axis stays.
    let across = (-m[1]).atan2(-m[0]).to_degrees();
    let down = m[1].atan2(m[0]).to_degrees();
    Some(if across.abs() <= down.abs() { (true, across) } else { (false, down) })
}

struct Map {
    a: Affine,
    scale: f64,
    /// Rotation `r` becomes `turn + sign * r`.
    turn: f64,
    sign: f64,
}

impl Map {
    fn new(a: &Affine) -> Option<Map> {
        let det = a.determinant();
        if !a.m.iter().all(|v| v.is_finite()) || det.abs() < 1e-12 {
            return None;
        }
        let (turn, sign) = match mirror(&a.m) {
            Some((_, turn)) => (turn, -1.0),
            None => (a.m[1].atan2(a.m[0]).to_degrees(), 1.0),
        };
        Some(Map { a: *a, scale: det.abs().sqrt(), turn, sign })
    }

    fn pose(&self, p: [f64; 4]) -> [f64; 4] {
        let c = self.a.apply(Point::new(p[0], p[1]));
        [c.x, c.y, p[2] * self.scale, self.turn + self.sign * p[3]]
    }
}

/// Every remembered pose follows `a` (document → document): all layers, or only `ids`. Call it
/// once the layers themselves have moved.
pub(crate) fn follow(doc: &mut Document, a: &Affine, ids: Option<&HashSet<LayerId>>) {
    fn poses(layers: &mut [Layer], map: &Map, ids: Option<&HashSet<LayerId>>) {
        for l in layers {
            if ids.is_none_or(|s| s.contains(&l.id))
                && !matches!(l.content, LayerContent::Raster(_))
                && let Some(p) = stored_pose(l)
            {
                let p = map.pose(p);
                if p.iter().all(|v| v.is_finite()) {
                    set_stored_pose(l, p);
                }
            }
            if let Some(ch) = l.children_mut() {
                poses(ch, map, ids);
            }
        }
    }
    if let Some(map) = Map::new(a) {
        poses(&mut doc.layers, &map, ids);
    }
}

/// Everything inside `id`, itself included.
pub(crate) fn inside(doc: &Document, id: LayerId) -> HashSet<LayerId> {
    fn rec(l: &Layer, out: &mut HashSet<LayerId>) {
        out.insert(l.id);
        l.children().unwrap_or_default().iter().for_each(|c| rec(c, out));
    }
    let mut out = HashSet::new();
    if let Some(l) = doc.layer(id) {
        rec(l, &mut out);
    }
    out
}

/// Free Transform of shapes, text, smart objects and groups moves their remembered pose with them
/// (position through the box's map, scale by its area, rotation by its turn). Pixel layers read
/// their pose from their original's map and need nothing here. Only layers that already have a
/// pose change; a non-affine box (Distort, Perspective) keeps the pose it had.
pub(crate) fn after_transform(doc: &mut Document, ids: &[LayerId], affine: Option<Affine>) {
    let Some(a) = affine else { return };
    let [ma, mb, _, _, _, _] = a.m;
    let det = a.determinant();
    if !det.is_finite() || det.abs() < 1e-12 {
        return;
    }
    let ds = det.abs().sqrt();
    let dr = mb.atan2(ma).to_degrees();
    for &id in ids {
        let Some(l) = doc.layer_mut(id) else { continue };
        if matches!(l.content, LayerContent::Raster(_)) {
            continue;
        }
        let Some(p) = stored_pose(l) else { continue };
        let c = a.apply(Point::new(p[0], p[1]));
        let pose = [c.x, c.y, p[2] * ds, p[3] + dr];
        if pose.iter().all(|v| v.is_finite()) {
            set_stored_pose(l, pose);
        }
    }
}

/// Give a pixel layer an original to re-render from and a pivot at the centre of its pixels, so
/// its pose can be read and set. `false` for other layers and empty ones.
pub(crate) fn ensure_pivot(l: &mut Layer) -> bool {
    use photocraft_doc::hr_xform::PixelXform;
    let LayerContent::Raster(content) = &l.content else { return false };
    if l.hr_xform.is_none() {
        if content.content_bounds().is_empty() {
            return false;
        }
        l.hr_xform = Some(Box::new(PixelXform { source: content.clone(), map: PixelXform::IDENTITY, rendered: content.clone() }));
    }
    if pivot(l).is_some() {
        return true;
    }
    let Some(x) = l.hr_xform.as_deref() else { return false };
    let b = x.source.content_bounds();
    if b.is_empty() {
        return false;
    }
    set_pivot(l, [f64::from(b.x0 + b.x1) / 2.0, f64::from(b.y0 + b.y1) / 2.0]);
    // A pose has no mirror: a flipped layer keeps its flip in the original.
    if let Some(m) = l.hr_xform.as_deref().map(|x| x.map) {
        crate::hr_xform::unmirror(l, &[m[0], m[3], m[1], m[4], m[2], m[5]]);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirrors_read_as_one_flip_and_the_smaller_turn() {
        assert_eq!(mirror(&[-1.0, 0.0, 0.0, 1.0, 9.0, 9.0]), Some((true, 0.0)));
        assert_eq!(mirror(&[1.0, 0.0, 0.0, -1.0, 0.0, 0.0]), Some((false, 0.0)));
        assert_eq!(mirror(&[0.0, 1.0, -1.0, 0.0, 0.0, 0.0]), None);
    }
}
