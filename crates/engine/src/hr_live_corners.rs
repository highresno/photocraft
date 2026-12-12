//! fork(vector-tools): Live Corners that last, as in Vector / Illustrator (UPSTREAM.md › Live corners on paths).
//!
//! A shape layer with rounded corners keeps its sharp path and each corner's radius in its own
//! XMP packet (`hrphoto:liveCorners`), next to the rounded path it draws (`ShapeLayer::path`,
//! which PSD and every other reader see, so Photoshop opens the rounded shape). The path edit
//! commands edit the sharp path and round it again, so moving other anchors, handles or the whole
//! shape keeps the corners. A change made elsewhere (Free Transform, a move) is matched back onto
//! the sharp path: a move, scale or turn of the whole shape keeps every corner (scaled with it);
//! a corner whose two arc ends were pulled apart, or a change in the number of anchors, gives up
//! only what it must. A corner goes when its own anchor is deleted or made smooth, or its radius
//! is set to 0.

use std::cell::RefCell;
use std::sync::Arc;

use photocraft_doc::{Layer, LayerContent, Path, ShapeLayer};
use photocraft_geom::Point;
use serde::{Deserialize, Serialize};

const ATTR: &str = "hrphoto:liveCorners=\"";

/// Corner radii by `[subpath, knot]` of the sharp path.
pub type Radii = Vec<([usize; 2], f64)>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Live {
    sharp: Path,
    radii: Radii,
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;")
}

fn unescape(s: &str) -> String {
    s.replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

fn read(xmp: &str) -> Option<Live> {
    let start = xmp.find(ATTR)? + ATTR.len();
    let rest = xmp.get(start..)?;
    let end = rest.find('"')?;
    serde_json::from_str(&unescape(rest.get(..end)?)).ok()
}

/// Whether `xmp` is one of our packets (safe to replace or drop).
fn ours(xmp: &str) -> bool {
    xmp.contains(ATTR) && !xmp.contains("hrphoto:layerType")
}

fn write(layer: &mut Layer, live: Option<&Live>) {
    if layer.xmp.as_deref().is_some_and(|x| !ours(x)) {
        // Someone else's XMP: leave it; the corners stay baked into the path.
        return;
    }
    layer.xmp = live.and_then(|l| serde_json::to_string(l).ok()).map(|json| {
        Arc::from(format!(
            "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\" xmlns:hrphoto=\"https://github.com/highresno/photocraft/ns/1.0/\" {ATTR}{}\"/></rdf:RDF></x:xmpmeta>",
            escape(&json)
        ))
    });
}

/// The rounded path for `sharp` with `radii`, and where each sharp knot went.
#[allow(clippy::type_complexity)]
fn rounded(sharp: &Path, radii: &Radii) -> Option<(Path, Vec<Vec<Vec<usize>>>)> {
    photocraft_vector::hr_round::round_each(sharp, radii).ok()
}

fn same_shape(a: &Path, b: &Path) -> bool {
    a.subpaths.len() == b.subpaths.len() && a.subpaths.iter().zip(&b.subpaths).all(|(x, y)| x.knots.len() == y.knots.len())
}

fn knot_points(p: &Path) -> Vec<[f64; 2]> {
    p.subpaths.iter().flat_map(|s| s.knots.iter()).flat_map(|k| [k.anchor, k.in_ctrl, k.out_ctrl]).map(|q| [q.x, q.y]).collect()
}

/// The affine map `[a, b, c, d, e, f]` (x' = a·x + c·y + e, y' = b·x + d·y + f) taking `from` to
/// `to` exactly enough, if there is one.
fn affine(from: &[[f64; 2]], to: &[[f64; 2]], tol: f64) -> Option<[f64; 6]> {
    if from.len() != to.len() || from.len() < 3 {
        return None;
    }
    // Least squares over all points: solve the 3×3 normal equations for x' and y' apart.
    let mut m = [[0.0f64; 3]; 3];
    let (mut bx, mut by) = ([0.0f64; 3], [0.0f64; 3]);
    for (p, q) in from.iter().zip(to) {
        let r = [p[0], p[1], 1.0];
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] += r[i] * r[j];
            }
            bx[i] += r[i] * q[0];
            by[i] += r[i] * q[1];
        }
    }
    let det3 = |m: &[[f64; 3]; 3]| {
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    };
    let d = det3(&m);
    if !d.is_finite() || d.abs() < 1e-12 {
        return None;
    }
    let solve = |b: [f64; 3]| {
        let mut out = [0.0; 3];
        for (c, o) in out.iter_mut().enumerate() {
            let mut mc = m;
            for (row, bv) in mc.iter_mut().zip(b) {
                row[c] = bv;
            }
            *o = det3(&mc) / d;
        }
        out
    };
    let [a, c, e] = solve(bx);
    let [b, dd, f] = solve(by);
    let t = [a, b, c, dd, e, f];
    let fits = from.iter().zip(to).all(|(p, q)| (a * p[0] + c * p[1] + e - q[0]).hypot(b * p[0] + dd * p[1] + f - q[1]) <= tol);
    (fits && t.iter().all(|v| v.is_finite())).then_some(t)
}

fn map_point(t: &[f64; 6], p: Point) -> Point {
    Point::new(t[0] * p.x + t[2] * p.y + t[4], t[1] * p.x + t[3] * p.y + t[5])
}

/// `live` matched to `current`, a path someone changed without going through the sharp path.
fn reconcile(live: &Live, current: &Path) -> Option<Live> {
    let (p0, map) = rounded(&live.sharp, &live.radii)?;
    if p0 == *current {
        return Some(live.clone());
    }
    if !same_shape(&p0, current) {
        return None;
    }
    let size = knot_points(&p0).iter().fold(0.0f64, |m, p| m.max(p[0].abs()).max(p[1].abs()));
    let tol = 0.05 + size * 1e-7;
    // The whole shape moved, scaled or turned: the same to the sharp path, radii scaled along.
    if let Some(t) = affine(&knot_points(&p0), &knot_points(current), tol) {
        let mut sharp = live.sharp.clone();
        for k in sharp.subpaths.iter_mut().flat_map(|s| s.knots.iter_mut()) {
            k.anchor = map_point(&t, k.anchor);
            k.in_ctrl = map_point(&t, k.in_ctrl);
            k.out_ctrl = map_point(&t, k.out_ctrl);
        }
        let scale = (t[0] * t[3] - t[1] * t[2]).abs().sqrt();
        let radii = live.radii.iter().map(|(a, r)| (*a, if scale.is_finite() { r * scale } else { *r })).collect();
        return Some(Live { sharp, radii });
    }
    // Knot by knot: a knot moved with its handles moves the sharp one; a corner whose two arc ends
    // moved apart becomes those two knots, as drawn, and loses its radius.
    let delta = |a: Point, b: Point| Point::new(b.x - a.x, b.y - a.y);
    let plus = |a: Point, d: Point| Point::new(a.x + d.x, a.y + d.y);
    let mut sharp = live.sharp.clone();
    let mut radii: Radii = Vec::new();
    for (s, sp) in live.sharp.subpaths.iter().enumerate() {
        let (Some(was), Some(now), Some(m)) = (p0.subpaths.get(s), current.subpaths.get(s), map.get(s)) else { return None };
        let mut knots = Vec::with_capacity(sp.knots.len());
        for (k, kn) in sp.knots.iter().enumerate() {
            let to = m.get(k)?;
            match to.as_slice() {
                [i] => {
                    let (w, n) = (was.knots.get(*i)?, now.knots.get(*i)?);
                    let mut out = *kn;
                    out.anchor = plus(kn.anchor, delta(w.anchor, n.anchor));
                    out.in_ctrl = plus(kn.in_ctrl, delta(w.in_ctrl, n.in_ctrl));
                    out.out_ctrl = plus(kn.out_ctrl, delta(w.out_ctrl, n.out_ctrl));
                    knots.push(out);
                }
                [i, j] => {
                    let (wa, na, wb, nb) = (was.knots.get(*i)?, now.knots.get(*i)?, was.knots.get(*j)?, now.knots.get(*j)?);
                    let (da, db) = (delta(wa.anchor, na.anchor), delta(wb.anchor, nb.anchor));
                    if (da.x - db.x).hypot(da.y - db.y) <= tol {
                        let mut out = *kn;
                        out.anchor = plus(kn.anchor, da);
                        out.in_ctrl = plus(kn.in_ctrl, da);
                        out.out_ctrl = plus(kn.out_ctrl, da);
                        if let Some((_, r)) = live.radii.iter().find(|(a, _)| *a == [s, k]) {
                            radii.push(([s, knots.len()], *r));
                        }
                        knots.push(out);
                    } else {
                        knots.push(*na);
                        knots.push(*nb);
                    }
                }
                _ => return None,
            }
        }
        if let Some(t) = sharp.subpaths.get_mut(s) {
            t.knots = knots;
        }
    }
    Some(Live { sharp, radii })
}

type Cached = (Arc<str>, Path, Option<(Path, Radii)>);

thread_local! {
    static CACHE: RefCell<Vec<(photocraft_doc::LayerId, Cached)>> = const { RefCell::new(Vec::new()) };
}

/// The sharp path and corner radii behind shape layer `layer`, matched to its current path, when
/// it has Live Corners. Cached per layer while its path and packet are unchanged (the canvas asks
/// every frame).
pub fn source(layer: &Layer) -> Option<(Path, Radii)> {
    let LayerContent::Shape(sh) = &layer.content else { return None };
    source_of(sh, layer)
}

fn source_of(sh: &ShapeLayer, layer: &Layer) -> Option<(Path, Radii)> {
    let xmp = layer.xmp.as_ref().filter(|x| x.contains(ATTR))?;
    let hit =
        CACHE.with(|c| c.borrow().iter().find(|(id, (x, p, _))| *id == layer.id && Arc::ptr_eq(x, xmp) && *p == sh.path).map(|(_, (_, _, out))| out.clone()));
    if let Some(out) = hit {
        return out;
    }
    let out = read(xmp).and_then(|live| reconcile(&live, &sh.path)).filter(|l| !l.radii.is_empty()).map(|l| (l.sharp, l.radii));
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        c.retain(|(id, _)| *id != layer.id);
        if c.len() >= 256 {
            c.remove(0);
        }
        c.push((layer.id, (xmp.clone(), sh.path.clone(), out.clone())));
    });
    out
}

/// `path` rounded as layer `layer`'s Live Corners round its sharp path (for previews of an edit
/// of that sharp path); `None` without Live Corners or when the anchors no longer match.
pub fn rounded_like(layer: &Layer, path: &Path) -> Option<Path> {
    let (sharp, radii) = source(layer)?;
    same_shape(&sharp, path).then(|| rounded(path, &radii).map(|(p, _)| p)).flatten()
}

/// Radii carried from `before` to `after` (the sharp path edited): by index when the anchors are
/// the same count, else to the knot at the same place. A smooth knot loses its radius.
fn carry(before: &Path, after: &Path, radii: &Radii) -> Radii {
    let same = same_shape(before, after);
    radii
        .iter()
        .filter_map(|([s, k], r)| {
            let at = if same {
                [*s, *k]
            } else {
                let p = before.subpaths.get(*s)?.knots.get(*k)?.anchor;
                let n = after.subpaths.get(*s)?.knots.iter().position(|q| (q.anchor.x - p.x).hypot(q.anchor.y - p.y) < 1e-9)?;
                [*s, n]
            };
            let kn = after.subpaths.get(at[0])?.knots.get(at[1])?;
            (!kn.smooth && *r > 0.0 && r.is_finite()).then_some((at, *r))
        })
        .collect()
}

/// Store `sharp` with `radii` on the shape: its drawn path becomes the rounded one. No radii left:
/// the sharp path is the path and the packet goes.
fn store(sh: &mut ShapeLayer, layer: &mut Layer, sharp: Path, radii: Radii) {
    match rounded(&sharp, &radii).filter(|_| !radii.is_empty()) {
        Some((path, _)) => {
            sh.path = path;
            write(layer, Some(&Live { sharp, radii }));
        }
        None => {
            sh.path = sharp;
            write(layer, None);
        }
    }
}

/// A path edit of shape `sh` (its layer `layer`, content taken out): with Live Corners `f` edits
/// the sharp path and the corners are rounded again; without, `f` edits the path itself. Returns
/// the path `f` edited (the sharp one with Live Corners), for the command's answer.
pub(crate) fn edit(sh: &mut ShapeLayer, layer: &mut Layer, f: impl FnOnce(&mut Path) -> std::result::Result<(), String>) -> std::result::Result<Path, String> {
    match source_of(sh, layer) {
        Some((before, radii)) => {
            let mut sharp = before.clone();
            f(&mut sharp)?;
            let radii = carry(&before, &sharp, &radii);
            store(sh, layer, sharp.clone(), radii);
            Ok(sharp)
        }
        None => {
            if layer.xmp.as_deref().is_some_and(|x| x.contains(ATTR)) {
                write(layer, None);
            }
            f(&mut sh.path)?;
            Ok(sh.path.clone())
        }
    }
}

/// Set the radius of the corners `anchors` (of the sharp path) to `r` (0 makes them sharp again),
/// keeping the other corners' radii. Returns the sharp path.
pub(crate) fn set_radius(sh: &mut ShapeLayer, layer: &mut Layer, anchors: &[[usize; 2]], r: f64) -> std::result::Result<Path, String> {
    if !r.is_finite() || !(0.0..=1_000_000.0).contains(&r) {
        return Err("the radius must be a number from 0 to 1000000".into());
    }
    let (sharp, mut radii) = source_of(sh, layer).unwrap_or_else(|| (sh.path.clone(), Vec::new()));
    for &[s, k] in anchors {
        if sharp.subpaths.get(s).is_none_or(|sp| k >= sp.knots.len()) {
            return Err(format!("there is no anchor [{s}, {k}]"));
        }
    }
    radii.retain(|(a, _)| !anchors.contains(a));
    if r > 0.0 {
        radii.extend(anchors.iter().filter(|a| photocraft_vector::hr_round::corner(&sharp, **a, anchors).is_some()).map(|a| (*a, r)));
    }
    store(sh, layer, sharp.clone(), radii);
    Ok(sharp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_doc::Subpath;

    fn square() -> Path {
        Path { subpaths: vec![Subpath::polygon(&[(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)])], ..Default::default() }
    }

    fn shape_layer() -> Layer {
        Layer::new("S", LayerContent::Shape(ShapeLayer { path: square(), ..Default::default() }))
    }

    fn with(layer: &mut Layer, f: impl FnOnce(&mut ShapeLayer, &mut Layer)) {
        let LayerContent::Shape(mut sh) = std::mem::replace(&mut layer.content, LayerContent::Shape(ShapeLayer::default())) else { panic!() };
        f(&mut sh, layer);
        layer.content = LayerContent::Shape(sh);
    }

    #[test]
    fn corners_survive_moving_another_anchor_and_a_whole_shape_move() {
        let mut l = shape_layer();
        with(&mut l, |sh, l| {
            set_radius(sh, l, &[[0, 0]], 20.0).unwrap();
        });
        let (sharp, radii) = source(&l).expect("live");
        assert_eq!(sharp, square(), "the sharp path is kept");
        assert_eq!(radii, vec![([0, 0], 20.0)]);
        // Another anchor moves through the path commands: the corner stays.
        with(&mut l, |sh, l| {
            edit(sh, l, |p| photocraft_vector::edit::move_anchors(p, &[[0, 2]], [10.0, 10.0])).unwrap();
        });
        assert_eq!(source(&l).map(|(_, r)| r), Some(vec![([0, 0], 20.0)]));
        // A move of the whole drawn path (as Free Transform does) is matched back.
        if let LayerContent::Shape(sh) = &mut l.content {
            for k in sh.path.subpaths.iter_mut().flat_map(|s| s.knots.iter_mut()) {
                k.anchor.x += 5.0;
                k.in_ctrl.x += 5.0;
                k.out_ctrl.x += 5.0;
            }
        }
        let (sharp, radii) = source(&l).expect("still live");
        assert!((sharp.subpaths[0].knots[0].anchor.x - 5.0).abs() < 1e-6);
        assert!((radii[0].1 - 20.0).abs() < 1e-6);
    }

    #[test]
    fn a_doubled_shape_doubles_its_radius() {
        let mut l = shape_layer();
        with(&mut l, |sh, l| {
            set_radius(sh, l, &[[0, 1]], 10.0).unwrap();
        });
        if let LayerContent::Shape(sh) = &mut l.content {
            for k in sh.path.subpaths.iter_mut().flat_map(|s| s.knots.iter_mut()) {
                for p in [&mut k.anchor, &mut k.in_ctrl, &mut k.out_ctrl] {
                    p.x *= 2.0;
                    p.y *= 2.0;
                }
            }
        }
        let (_, radii) = source(&l).expect("live");
        assert!((radii[0].1 - 20.0).abs() < 1e-6);
    }
}
