//! fork(animation): keyframes follow the document (UPSTREAM.md › Fixes from the full app test).
//! Image Size, Canvas Size, Crop and Image Rotation map every key and remembered pose the way they
//! map the layers, so a path keeps its shape on the new canvas ([`follow`]); a copied layer brings
//! its keys ([`copy_tracks`]), and a layer turned into a Smart Object hands them over
//! ([`hand_over`]).

use std::collections::HashSet;

use photocraft_doc::hr_anim::{self, HrKey, HrProp, HrTrack};
use photocraft_doc::{Document, Layer, LayerContent, LayerId};
use photocraft_geom::{Affine, Point};

const FLAT: f64 = 1e-9;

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

/// The same turn between −180° and 180°, for a difference of two rotations.
pub(crate) fn turn_between(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(360.0);
    if d > 180.0 { d - 360.0 } else { d }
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

fn index(prop: HrProp) -> Option<usize> {
    match prop {
        HrProp::X => Some(0),
        HrProp::Y => Some(1),
        HrProp::Scale => Some(2),
        HrProp::Rotation => Some(3),
        _ => None,
    }
}

/// Every key and remembered pose follows `a` (document → document): all layers, or only `ids`.
/// Call it once the layers themselves have moved.
pub(crate) fn follow(doc: &mut Document, a: &Affine, ids: Option<&HashSet<LayerId>>) {
    let Some(map) = Map::new(a) else { return };
    fn poses(layers: &mut [Layer], map: &Map, ids: Option<&HashSet<LayerId>>) {
        for l in layers {
            if ids.is_none_or(|s| s.contains(&l.id))
                && !matches!(l.content, LayerContent::Raster(_))
                && let Some(p) = hr_anim::stored_pose(l)
            {
                let p = map.pose(p);
                if p.iter().all(|v| v.is_finite()) {
                    hr_anim::set_stored_pose(l, p);
                }
            }
            if let Some(ch) = l.children_mut() {
                poses(ch, map, ids);
            }
        }
    }
    poses(&mut doc.layers, &map, ids);
    let Some(t) = doc.timeline.as_ref() else { return };
    let mut layers: Vec<LayerId> = Vec::new();
    for tr in t.hr_tracks.iter().filter(|tr| tr.prop.is_pose() && ids.is_none_or(|s| s.contains(&tr.layer))) {
        if !layers.contains(&tr.layer) {
            layers.push(tr.layer);
        }
    }
    let back = a.inverse();
    // Where a layer without keys on one axis stood before the map.
    let stood: Vec<(LayerId, [f64; 2])> = layers
        .iter()
        .filter_map(|id| {
            let p = hr_anim::pose(doc.layer(*id)?);
            let b = back?.apply(Point::new(p[0], p[1]));
            Some((*id, [b.x, b.y]))
        })
        .collect();
    let Some(t) = doc.timeline.as_mut() else { return };
    for (id, at) in stood {
        let mut take = |prop: HrProp| {
            let i = t.hr_tracks.iter().position(|tr| tr.layer == id && tr.prop == prop && !tr.keys.is_empty())?;
            Some(t.hr_tracks.remove(i))
        };
        let (x, y) = map_position(&map.a, id, take(HrProp::X), take(HrProp::Y), at);
        t.hr_tracks.extend(x.into_iter().chain(y));
        for tr in t.hr_tracks.iter_mut().filter(|tr| tr.layer == id) {
            for k in &mut tr.keys {
                match tr.prop {
                    HrProp::Scale => k.value *= map.scale,
                    HrProp::Rotation => k.value = map.turn + map.sign * k.value,
                    _ => {}
                }
            }
        }
    }
}

/// The X and Y keys mapped by `a`. A map along the axes keeps every key and its easing; any other
/// angle needs both values wherever either has a key.
fn map_position(a: &Affine, id: LayerId, x: Option<HrTrack>, y: Option<HrTrack>, at: [f64; 2]) -> (Option<HrTrack>, Option<HrTrack>) {
    let m = a.m;
    let along = |tr: Option<HrTrack>, prop: HrProp, k: f64, d: f64| {
        tr.map(|mut tr| {
            tr.prop = prop;
            tr.keys.iter_mut().for_each(|key| key.value = key.value * k + d);
            tr
        })
    };
    if m[1].abs() < FLAT && m[2].abs() < FLAT {
        return (along(x, HrProp::X, m[0], m[4]), along(y, HrProp::Y, m[3], m[5]));
    }
    if m[0].abs() < FLAT && m[3].abs() < FLAT {
        return (along(y, HrProp::X, m[2], m[4]), along(x, HrProp::Y, m[1], m[5]));
    }
    if x.is_none() && y.is_none() {
        return (None, None);
    }
    let mut frames: Vec<HrKey> = x.iter().chain(&y).flat_map(|tr| tr.keys.iter().cloned()).collect();
    frames.sort_by_key(|k| k.frame);
    frames.dedup_by_key(|k| k.frame);
    let value = |tr: &Option<HrTrack>, f: u32, or: f64| tr.as_ref().and_then(|t| t.eval(f64::from(f))).unwrap_or(or);
    let (mut nx, mut ny) = (Vec::with_capacity(frames.len()), Vec::with_capacity(frames.len()));
    for k in frames {
        let p = a.apply(Point::new(value(&x, k.frame, at[0]), value(&y, k.frame, at[1])));
        nx.push(HrKey { value: p.x, ..k.clone() });
        ny.push(HrKey { value: p.y, ..k });
    }
    (Some(HrTrack { layer: id, prop: HrProp::X, keys: nx }), Some(HrTrack { layer: id, prop: HrProp::Y, keys: ny }))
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

/// The keys of `source` (in `from`, or in `doc` itself), for its fresh copy `copy` already in
/// `doc`: every layer inside too. A copy placed elsewhere moves along its path from there. A
/// document without a timeline keeps its still copy.
pub(crate) fn copy_tracks(doc: &mut Document, from: Option<&Document>, source: LayerId, copy: LayerId) {
    fn pair(a: &Layer, b: &Layer, out: &mut Vec<(LayerId, LayerId, Option<[f64; 2]>)>) {
        let (ab, bb) = (hr_anim::content_box(a), hr_anim::content_box(b));
        let same = !ab.is_empty() && ab.width() == bb.width() && ab.height() == bb.height();
        out.push((a.id, b.id, same.then(|| [f64::from(bb.x0) - f64::from(ab.x0), f64::from(bb.y0) - f64::from(ab.y0)])));
        for (x, y) in a.children().unwrap_or_default().iter().zip(b.children().unwrap_or_default()) {
            pair(x, y, out);
        }
    }
    if doc.timeline.is_none() {
        return;
    }
    let src = from.unwrap_or(doc);
    let Some(tracks) = src.timeline.as_ref().map(|t| &t.hr_tracks).filter(|t| !t.is_empty()) else { return };
    let mut pairs = Vec::new();
    if let (Some(a), Some(b)) = (src.layer(source), doc.layer(copy)) {
        pair(a, b, &mut pairs);
    }
    let mut new = Vec::new();
    let mut moved = Vec::new();
    for (a, b, by) in pairs {
        let by = by.unwrap_or([0.0, 0.0]);
        let before = new.len();
        for tr in tracks.iter().filter(|tr| tr.layer == a) {
            let mut tr = tr.clone();
            tr.layer = b;
            let d = match tr.prop {
                HrProp::X => by[0],
                HrProp::Y => by[1],
                _ => 0.0,
            };
            tr.keys.iter_mut().for_each(|k| k.value += d);
            new.push(tr);
        }
        if new.len() > before && by != [0.0, 0.0] {
            moved.push((b, by));
        }
    }
    for (id, by) in moved {
        if let Some(l) = doc.layer_mut(id)
            && !matches!(l.content, LayerContent::Raster(_))
            && let Some(p) = hr_anim::stored_pose(l)
        {
            hr_anim::set_stored_pose(l, [p[0] + by[0], p[1] + by[1], p[2], p[3]]);
        }
    }
    if let Some(t) = doc.timeline.as_mut() {
        let room = super::hr_anim_cmds::MAX_TRACKS.saturating_sub(t.hr_tracks.len());
        t.hr_tracks.extend(new.into_iter().take(room));
    }
}

/// `from` became the Smart Object `to`: its position, scale, rotation and opacity keys go on on
/// the Smart Object (and its effects' keys, when those moved out with it).
pub(crate) fn hand_over(doc: &mut Document, from: &Layer, to: LayerId) {
    let keyed = |doc: &Document| doc.timeline.as_ref().is_some_and(|t| t.hr_tracks.iter().any(|tr| tr.layer == from.id));
    if !keyed(doc) {
        return;
    }
    let posed = doc.timeline.as_ref().is_some_and(|t| t.hr_tracks.iter().any(|tr| tr.layer == from.id && tr.prop.is_pose()));
    let Some(l) = doc.layer_mut(to) else { return };
    if posed {
        hr_anim::set_stored_pose(l, hr_anim::pose(from));
    }
    let slots = hr_anim::fx_slots(l);
    let Some(t) = doc.timeline.as_mut() else { return };
    t.hr_tracks.retain(|tr| tr.layer != from.id || index(tr.prop).is_some() || tr.prop == HrProp::Opacity || matches!(tr.prop, HrProp::Fx { stage, slot } if slots.contains(&(stage, slot))));
    t.hr_tracks.iter_mut().filter(|tr| tr.layer == from.id).for_each(|tr| tr.layer = to);
}

/// Image Size scaled the effects of every layer by `k`: their keys too, by whatever that does to
/// each value (a radius grows, an angle or an amount does not).
pub(crate) fn scale_effect_keys(doc: &mut Document, k: f32) {
    let Some(t) = doc.timeline.as_ref() else { return };
    let mut factors = Vec::new();
    for (i, tr) in t.hr_tracks.iter().enumerate() {
        let HrProp::Fx { stage, slot } = tr.prop else { continue };
        let Some(mut l) = doc.layer(tr.layer).cloned() else { continue };
        let Some(biggest) = tr.keys.iter().map(|k| k.value).max_by(|a, b| a.abs().total_cmp(&b.abs())).filter(|v| *v != 0.0) else { continue };
        if !hr_anim::set_fx_value(&mut l, stage, slot, biggest) {
            continue;
        }
        crate::fx_layer_cmds::scale_live_effects(&mut l, k);
        if let Some(f) = hr_anim::fx_value(&l, stage, slot).map(|v| v / biggest).filter(|f| f.is_finite() && (*f - 1.0).abs() > 1e-9) {
            factors.push((i, f));
        }
    }
    let Some(t) = doc.timeline.as_mut() else { return };
    for (i, f) in factors {
        if let Some(tr) = t.hr_tracks.get_mut(i) {
            tr.keys.iter_mut().for_each(|k| k.value *= f);
        }
    }
}

#[cfg(test)]
mod tests;
