//! fork(vector-effects): Copy Shape, a vector effect that draws a live copy of another shape layer in place of
//! each shape it gets (UPSTREAM.md › Vector Effects test notes). The picked shape is read with
//! its own and its Vector layer's vector effects ("effects") or as drawn ("original"); Sample
//! takes its fill, its stroke or both. Copies of copies are not followed (no loops).

use std::collections::HashMap;

use photocraft_doc::{Document, Fill, LayerContent, LayerId, ShapeStroke};
use vectorcraft_geom::PathData;

use super::{Ctx, Op, geometry, more, ops_of, shape, source_of};

/// A picked shape's pieces: outline, fill, stroke.
pub(crate) type Pieces = Vec<(PathData, Option<Fill>, Option<ShapeStroke>)>;
/// Every picked shape a refresh needs, by (layer id, with its effects).
pub(crate) type CopyMap = HashMap<(u64, bool), Pieces>;

/// The Copy Shape stages among `ops`: (picked layer, with its effects).
fn wanted(ops: &[Op]) -> impl Iterator<Item = (u64, bool)> + '_ {
    ops.iter().filter_map(|op| match op {
        Op::More(more::Fx::Copy(c)) if c.source != 0 => Some((c.source, c.appearance == "effects")),
        _ => None,
    })
}

/// Shape layer `id` of `doc` as Copy Shape draws it.
fn resolve(doc: &Document, id: u64, effects: bool) -> Pieces {
    let id = source_of(doc, LayerId(id)).unwrap_or(LayerId(id));
    let Some(l) = doc.layer(id) else { return Vec::new() };
    let LayerContent::Shape(sh) = &l.content else { return Vec::new() };
    let ops: Vec<Op> = if effects {
        let layer_ops = crate::hr_vector_layer::owner(doc, id).and_then(|v| doc.layer(v)).map(ops_of).unwrap_or_default();
        shape::own_ops(l)
            .into_iter()
            .chain(layer_ops)
            .filter(|op| !matches!(op, Op::More(more::Fx::Copy(_) | more::Fx::Blend(_))) && !matches!(op, Op::More(fx) if more::along_path(fx).is_some()))
            .collect()
    } else {
        Vec::new()
    };
    let (geoms, looks) = geometry(sh, &ops, Ctx::default());
    geoms
        .into_iter()
        .zip(looks)
        .map(|(g, look)| {
            let (f, s) = look.unwrap_or_else(|| (sh.fill.clone(), sh.stroke.clone()));
            (g, f, s)
        })
        .collect()
}

/// The picked shapes the Copy Shape stages of `ops` (and of `sources`' own lists) need.
pub(crate) fn map_for(doc: &Document, ops: &[Op], sources: &[&photocraft_doc::Layer]) -> CopyMap {
    let mut out = CopyMap::new();
    let own: Vec<Vec<Op>> = sources.iter().map(|l| shape::own_ops(l)).collect();
    for key in wanted(ops).chain(own.iter().flat_map(|o| wanted(o).collect::<Vec<_>>())) {
        if !out.contains_key(&key) {
            out.insert(key, resolve(doc, key.0, key.1));
        }
    }
    out
}

fn bounds_of<'a>(pds: impl Iterator<Item = &'a PathData>) -> Option<[f64; 4]> {
    pds.filter_map(|g| g.bounds()).filter(|r| [r.x0, r.y0, r.x1, r.y1].iter().all(|v| v.is_finite())).fold(None, |b: Option<[f64; 4]>, r| {
        Some(match b {
            Some(a) => [a[0].min(r.x0), a[1].min(r.y0), a[2].max(r.x1), a[3].max(r.y1)],
            None => [r.x0, r.y0, r.x1, r.y1],
        })
    })
}

/// What Copy Shape `c` makes of `geoms`: the picked shape's pieces in place of each one.
pub(crate) fn apply(c: &more::CopyShape, geoms: &[PathData], picked: &Pieces) -> (Vec<PathData>, Vec<Option<super::Look>>) {
    let (mut g2, mut l2) = (Vec::new(), Vec::new());
    let Some(sb) = bounds_of(picked.iter().map(|(g, _, _)| g)) else { return (g2, l2) };
    let sc = [(sb[0] + sb[2]) / 2.0, (sb[1] + sb[3]) / 2.0];
    for g in geoms {
        let d = match (c.position.as_str(), bounds_of(std::iter::once(g))) {
            ("source", _) => [0.0, 0.0],
            (_, Some(b)) => [(b[0] + b[2]) / 2.0 - sc[0], (b[1] + b[3]) / 2.0 - sc[1]],
            (_, None) => continue,
        };
        for (pd, f, s) in picked {
            g2.push(super::transformed(pd, &[1.0, 0.0, 0.0, 1.0, d[0], d[1]]));
            l2.push(Some((f.clone().filter(|_| c.sample != "stroke"), s.clone().filter(|_| c.sample != "fill"))));
        }
        if c.position == "source" {
            break;
        }
    }
    (g2, l2)
}
