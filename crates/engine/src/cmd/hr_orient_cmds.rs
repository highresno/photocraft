//! fork(transform): Reset Transform and the turned box for transformed layers (UPSTREAM.md › Reset Transform
//! and turned box).
//!
//! A pixel layer with a kept original ([`crate::hr_xform`]) and a smart object both know where
//! their original lands in the document: [`of`] reads it. The UI uses it to open Free Transform
//! and the Move tool's box along the layer's own edges, and the Properties panel shows the size and
//! angle relative to the original. Commands:
//!
//! - `layer.smartObjects.resetTransform` (Reset Transform): back to 100 %, unturned and unskewed,
//!   centred where the layer is now. Smart objects keep upstream's own reset; pixel layers render
//!   afresh from their original, so nothing is lost.
//! - `layer.hrSetTransform`: the Properties fields: set W, H (% of the original) and the angle,
//!   about the layer's centre.

use std::sync::Mutex;

use photocraft_algo::transform::{Homography, Interp};
use photocraft_doc::{Document, Layer, LayerContent, LayerId, SmartObject, SmartSource};
use photocraft_geom::Affine;
use serde_json::{Value, json};

use crate::commands::{CommandSpec, explicit_layer};
use crate::{EngineError, Result, Session};

pub const SET_ID: &str = "layer.hrSetTransform";

/// Where a layer's original lands: `rect` is the original's frame in its own pixels, `map` takes
/// those pixels to the document (row-major 3×3).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orientation {
    pub rect: [f64; 4],
    pub map: [f64; 9],
}

/// The map read as the Properties panel shows it: the original scaled (W, H), sheared, then
/// turned. `angle` is in degrees, clockwise on screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Parts {
    /// Fraction of the original's width (1 = 100 %).
    pub scale_x: f64,
    /// Fraction of the original's height; negative when mirrored.
    pub scale_y: f64,
    pub angle: f64,
    /// Horizontal shear, as a fraction of the height.
    pub shear: f64,
    /// Distort or Perspective bent it: the parts are those at its centre.
    pub projective: bool,
}

impl Orientation {
    fn h(&self) -> Homography {
        Homography(self.map)
    }

    /// The original's corners in the document, clockwise from its top-left.
    pub fn quad(&self) -> [[f64; 2]; 4] {
        let [x0, y0, x1, y1] = self.rect;
        [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|(u, v)| {
            let (x, y) = self.h().apply(u, v);
            [x, y]
        })
    }

    /// The centre the layer keeps through Reset and the Properties fields: the average of its
    /// four corners, as upstream's smart object reset uses.
    pub fn centre(&self) -> [f64; 2] {
        let q = self.quad();
        [q.iter().map(|p| p[0]).sum::<f64>() / 4.0, q.iter().map(|p| p[1]).sum::<f64>() / 4.0]
    }

    /// Whether it is turned, skewed, mirrored or bent (the box isn't the plain upright one).
    pub fn turned(&self) -> bool {
        let p = self.parts();
        p.projective || p.angle.abs() > 1e-6 || p.shear.abs() > 1e-9 || p.scale_y < 0.0
    }

    /// Whether anything but a move happened to it (what Reset Transform would undo).
    pub fn transformed(&self) -> bool {
        let p = self.parts();
        self.turned() || (p.scale_x - 1.0).abs() > 1e-6 || (p.scale_y - 1.0).abs() > 1e-6
    }

    pub fn parts(&self) -> Parts {
        let m = &self.map;
        let projective = m[6].abs() > 1e-12 || m[7].abs() > 1e-12;
        let [cu, cv] = [(self.rect[0] + self.rect[2]) / 2.0, (self.rect[1] + self.rect[3]) / 2.0];
        let h = self.h();
        let (o, x, y) = (h.apply(cu, cv), h.apply(cu + 1.0, cv), h.apply(cu, cv + 1.0));
        let (a, b, c, d) = (x.0 - o.0, x.1 - o.1, y.0 - o.0, y.1 - o.1);
        let sx = a.hypot(b);
        if !sx.is_finite() || sx < 1e-12 {
            return Parts { scale_x: 0.0, scale_y: 0.0, angle: 0.0, shear: 0.0, projective };
        }
        let sy = (a * d - b * c) / sx;
        let k = (a * c + b * d) / sx;
        let shear = if sy.abs() > 1e-12 { k / sy } else { 0.0 };
        Parts { scale_x: sx, scale_y: sy, angle: b.atan2(a).to_degrees(), shear, projective }
    }

    /// The document → document map that gives the layer `parts`, keeping its centre.
    fn towards(&self, p: &Parts) -> Option<Homography> {
        let (s, c) = p.angle.to_radians().sin_cos();
        let (sx, sy) = (p.scale_x, p.scale_y);
        let k = p.shear * sy;
        // R(θ) · [[sx, k], [0, sy]]
        let (a, cc, b, d) = (c * sx, c * k - s * sy, s * sx, s * k + c * sy);
        let [cu, cv] = [(self.rect[0] + self.rect[2]) / 2.0, (self.rect[1] + self.rect[3]) / 2.0];
        let [ox, oy] = self.centre();
        let to = Homography([a, cc, ox - a * cu - cc * cv, b, d, oy - b * cu - d * cv, 0.0, 0.0, 1.0]);
        let rel = to.mul(&self.h().inverse()?);
        rel.0.iter().all(|v| v.is_finite()).then_some(rel)
    }
}

/// The smart objects' source boxes, by source: reading one decodes the source, and the canvas and
/// Properties ask every frame.
static BOXES: Mutex<Vec<(String, [f64; 4])>> = Mutex::new(Vec::new());

fn smart_box(doc: &Document, sm: &SmartObject) -> Option<[f64; 4]> {
    let src = match &sm.source {
        SmartSource::Embedded { bytes, .. } => format!("e{:p}:{}", std::sync::Arc::as_ptr(bytes), bytes.len()),
        SmartSource::Linked { path } => format!("l{path}"),
    };
    let key = format!("{src}:{:?}:{}", sm.stack_mode, sm.vector_preview.is_some());
    let mut boxes = BOXES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((_, b)) = boxes.iter().find(|(k, _)| *k == key) {
        return Some(*b);
    }
    let b = crate::smart_cmds::source_box(doc, sm)?;
    if boxes.len() >= 32 {
        boxes.remove(0);
    }
    boxes.push((key, b));
    Some(b)
}

/// Where `l`'s original lands, for a pixel layer with a kept original or an unwarped smart
/// object; `None` for anything else.
pub fn of(doc: &Document, l: &Layer) -> Option<Orientation> {
    match &l.content {
        LayerContent::Raster(_) => of_pixels(l),
        LayerContent::Smart(sm) if sm.warp.as_ref().is_none_or(|w| w.is_identity()) => {
            let rect = smart_box(doc, sm)?;
            usable(Orientation { rect, map: crate::smart_cmds::placement(sm).0 })
        }
        _ => None,
    }
}

/// [`of`] for a pixel layer with a kept original (needs no document).
fn of_pixels(l: &Layer) -> Option<Orientation> {
    let (src, map) = crate::hr_xform::original(l)?;
    let r = src.content_bounds();
    usable(Orientation { rect: [r.x0, r.y0, r.x1, r.y1].map(f64::from), map })
}

/// `o` when its frame has an area and its map is finite and invertible.
fn usable(o: Orientation) -> Option<Orientation> {
    let ok = o.rect[2] > o.rect[0] && o.rect[3] > o.rect[1] && o.map.iter().all(|v| v.is_finite()) && o.h().inverse().is_some();
    ok.then_some(o)
}

/// Whether Reset Transform would change this pixel layer: it remembers its original and is
/// scaled, turned, skewed or bent (only moved, or already reset, it has nothing to undo). The
/// layer menu and Reset Transform's `enabled` both ask this.
pub fn pixels_resettable(l: &Layer) -> bool {
    of_pixels(l).is_some_and(|o| o.transformed())
}

fn target(s: &Session, p: &Value) -> Result<LayerId> {
    let st = s.active().ok_or(EngineError::NoDocument)?;
    explicit_layer(s, p)?.or(st.active_layer).ok_or_else(|| EngineError::Other("no active layer".into()))
}

/// Reset Transform's `enabled`: a smart object, or a pixel layer [`pixels_resettable`].
pub(crate) fn can_reset(s: &Session) -> std::result::Result<(), String> {
    let st = s.active().ok_or("no document open")?;
    let l = st.active_layer.and_then(|id| st.doc.layer(id)).ok_or("no active layer")?;
    match &l.content {
        LayerContent::Smart(_) => Ok(()),
        LayerContent::Raster(_) if pixels_resettable(l) => Ok(()),
        LayerContent::Raster(_) if crate::hr_xform::original(l).is_some() => Err("the image is already at its original size and angle".into()),
        _ => Err("the layer is not a smart object or a transformed image".into()),
    }
}

fn can_set(s: &Session) -> std::result::Result<(), String> {
    let st = s.active().ok_or("no document open")?;
    let l = st.active_layer.and_then(|id| st.doc.layer(id)).ok_or("no active layer")?;
    of(&st.doc, l).map(|_| ()).ok_or_else(|| "the layer doesn't remember its original".into())
}

/// Reset Transform: smart objects take upstream's reset; a pixel layer renders afresh from its
/// original at 100 %, unturned, centred where it is.
pub(crate) fn reset(s: &mut Session, p: &Value) -> Result<Value> {
    let id = target(s, p)?;
    let st = s.active().ok_or(EngineError::NoDocument)?;
    let l = st.doc.layer(id).ok_or(EngineError::NoLayer(id))?;
    if matches!(l.content, LayerContent::Smart(_)) {
        return crate::smart_cmds::reset_smart_transform(s, p);
    }
    let o = of(&st.doc, l).ok_or_else(|| EngineError::Other("the layer doesn't remember its original size".into()))?;
    apply(s, id, &o, &Parts { scale_x: 1.0, scale_y: 1.0, angle: 0.0, shear: 0.0, projective: false }, "Reset Transform")
}

fn apply(s: &mut Session, id: LayerId, o: &Orientation, to: &Parts, step: &str) -> Result<Value> {
    let rel = o.towards(to).ok_or_else(|| EngineError::Other("the layer's transform can't be inverted".into()))?;
    if rel.is_identity() {
        return Ok(json!({"changed": false}));
    }
    let m = rel.0;
    let affine =
        (m[6].abs() < 1e-12 && m[7].abs() < 1e-12).then(|| Affine { m: [m[0] / m[8], m[3] / m[8], m[1] / m[8], m[4] / m[8], m[2] / m[8], m[5] / m[8]] });
    s.edit(step, |doc, _| crate::transform_cmds::transform_by_map(doc, id, &rel, affine, Interp::Bicubic))?;
    Ok(json!({"changed": true}))
}

fn number(p: &Value, key: &str) -> Result<Option<f64>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_f64()
            .filter(|v| v.is_finite())
            .map(Some)
            .ok_or_else(|| EngineError::BadParams { cmd: SET_ID.into(), msg: format!("`{key}` must be a number") }),
    }
}

/// The Properties fields: W and H in % of the original, the angle in degrees; a field left out
/// keeps its value. Mirroring is kept.
fn set(s: &mut Session, p: &Value) -> Result<Value> {
    let id = target(s, p)?;
    let st = s.active().ok_or(EngineError::NoDocument)?;
    let l = st.doc.layer(id).ok_or(EngineError::NoLayer(id))?;
    let o = of(&st.doc, l).ok_or_else(|| EngineError::Other("the layer doesn't remember its original size".into()))?;
    let now = o.parts();
    let pct = |v: Option<f64>, key: &str| -> Result<Option<f64>> {
        match v {
            Some(v) if !(0.1..=100_000.0).contains(&v.abs()) => {
                Err(EngineError::BadParams { cmd: SET_ID.into(), msg: format!("`{key}` must be between 0.1 and 100000 %") })
            }
            v => Ok(v.map(|v| v.abs() / 100.0)),
        }
    };
    let w = pct(number(p, "scaleX")?, "scaleX")?;
    let h = pct(number(p, "scaleY")?, "scaleY")?;
    let angle = number(p, "angle")?;
    let to = Parts { scale_x: w.unwrap_or(now.scale_x), scale_y: h.map_or(now.scale_y, |h| h.copysign(now.scale_y)), angle: angle.unwrap_or(now.angle), ..now };
    apply(s, id, &o, &to, "Transform")
}

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: SET_ID,
        label: "Set Transform",
        menu: &[],
        shortcut: None,
        params: r##"{"layer":id?,"scaleX":%? (of the original's width),"scaleY":%? (of its height),"angle":deg? (clockwise)} (a pixel layer that remembers its original, or a smart object: sets its size and angle relative to the original, about its centre; one undo step)"##,
        enabled: can_set,
        journal: true,
        run: set,
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turned(deg: f64, s: f64) -> Orientation {
        let (sn, c) = deg.to_radians().sin_cos();
        Orientation { rect: [0.0, 0.0, 100.0, 50.0], map: [c * s, -sn * s, 30.0, sn * s, c * s, 20.0, 0.0, 0.0, 1.0] }
    }

    #[test]
    fn parts_read_back_the_turn_and_size() {
        let p = turned(30.0, 0.5).parts();
        assert!((p.angle - 30.0).abs() < 1e-9 && (p.scale_x - 0.5).abs() < 1e-9 && (p.scale_y - 0.5).abs() < 1e-9, "{p:?}");
        assert!(turned(30.0, 0.5).turned() && !turned(0.0, 0.5).turned() && turned(0.0, 0.5).transformed());
    }

    #[test]
    fn reset_is_offered_only_while_a_pixel_layer_is_scaled_or_turned() {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 120, "height": 120})).unwrap();
        s.execute("layer.new.layer", json!({})).unwrap();
        s.execute("paint.stroke", json!({"points": [[20, 60], [100, 60]], "size": 8, "hardness": 1.0})).unwrap();
        assert!(!s.is_enabled("layer.smartObjects.resetTransform"), "no original yet");
        s.execute("edit.transform", json!({"scaleX": 50, "scaleY": 50})).unwrap();
        assert!(s.is_enabled("layer.smartObjects.resetTransform"), "scaled: Reset has something to undo");
        s.execute("layer.smartObjects.resetTransform", json!({})).unwrap();
        assert!(!s.is_enabled("layer.smartObjects.resetTransform"), "back at its original: nothing to reset");
    }

    #[test]
    fn reset_parts_keep_the_centre() {
        let o = turned(40.0, 0.3);
        let rel = o.towards(&Parts { scale_x: 1.0, scale_y: 1.0, angle: 0.0, shear: 0.0, projective: false }).unwrap();
        let after = Orientation { map: rel.mul(&o.h()).0, ..o };
        let (a, b) = (o.centre(), after.centre());
        assert!((a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6);
        assert!(!after.transformed(), "{:?}", after.parts());
    }
}
