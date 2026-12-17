//! fork(transform): the Transform panel's numbers (UPSTREAM.md › Transform panel): a layer's own
//! Position, Rotation, Scale and Pivot, Blender-style. They describe the layer's transform, not the
//! box around its pixels, so painting, filters and point edits leave them alone.
//!
//! - Pixel layers read them from their kept original ([`crate::hr_xform`]) and pivot
//!   (`hr_anim::pivot`, in the original's pixels), the same numbers Animation mode keys.
//! - Shapes, type, smart objects, groups and Vector layers remember them in their XMP
//!   (`hr_anim::stored_pose` plus `stored_shape` for the height's scale and the size at 100 %),
//!   as Animation mode does, and move by the difference ([`transform_cmds::transform_by`]).
//!
//! [`read`] gives the numbers; `layer.hrPlace` sets any of them on the active (or given) layer
//! in one undo step. A pixel layer without an original gets one on its first change.
//!
//! [`transform_cmds::transform_by`]: crate::cmd::transform_cmds::transform_by

use photocraft_algo::transform::{Homography, Interp};
use photocraft_doc::{Document, Layer, LayerContent, LayerId, hr_anim};
use photocraft_geom::{Affine, Point};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, explicit_layer};
use crate::{EngineError, Result, Session};

pub const PLACE_ID: &str = "layer.hrPlace";

/// A layer's transform as the panel shows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// Where the pivot is, in document pixels.
    pub pos: [f64; 2],
    /// Degrees, clockwise on screen.
    pub rotation: f64,
    /// Width and height as fractions of the original (1 = 100 %); the height is negative when
    /// mirrored.
    pub scale: [f64; 2],
    /// The original's width and height in pixels (at 100 %).
    pub base: [f64; 2],
    /// The pivot's offset from the original's centre, in the original's pixels.
    pub pivot: [f64; 2],
    /// A pixel layer that remembers its original (Reset Transform can bring it back).
    pub has_original: bool,
}

impl Placement {
    /// The shown size, in document pixels.
    pub fn size(&self) -> [f64; 2] {
        [self.base[0] * self.scale[0].abs(), self.base[1] * self.scale[1].abs()]
    }
}

/// Whether the panel can move this layer (adjustment and fill layers fill the canvas).
pub fn movable(l: &Layer) -> bool {
    !matches!(l.content, LayerContent::Adjustment(_) | LayerContent::Fill(_)) && l.artboard().is_none() && l.frame.is_none()
}

/// The layer's Position, Rotation, Scale and Pivot; `None` for an empty or unmovable layer.
pub fn read(doc: &Document, l: &Layer) -> Option<Placement> {
    if !movable(l) {
        return None;
    }
    match &l.content {
        LayerContent::Raster(s) => match crate::cmd::hr_orient_cmds::of(doc, l) {
            Some(o) => {
                let p = o.parts();
                let c = [(o.rect[0] + o.rect[2]) / 2.0, (o.rect[1] + o.rect[3]) / 2.0];
                let piv = hr_anim::pivot(l).unwrap_or(c);
                let (x, y) = Homography(o.map).apply(piv[0], piv[1]);
                Some(Placement {
                    pos: [x, y],
                    rotation: p.angle,
                    scale: [p.scale_x, p.scale_y],
                    base: [o.rect[2] - o.rect[0], o.rect[3] - o.rect[1]],
                    pivot: [piv[0] - c[0], piv[1] - c[1]],
                    has_original: true,
                })
            }
            None => {
                let b = s.content_bounds();
                if b.is_empty() {
                    return None;
                }
                Some(Placement {
                    pos: [f64::from(b.x0 + b.x1) / 2.0, f64::from(b.y0 + b.y1) / 2.0],
                    rotation: 0.0,
                    scale: [1.0, 1.0],
                    base: [f64::from(b.width()), f64::from(b.height())],
                    pivot: [0.0, 0.0],
                    has_original: false,
                })
            }
        },
        _ => object(doc, l),
    }
}

/// An object's placement: remembered, or as it is now (smart objects: relative to their source).
fn object(doc: &Document, l: &Layer) -> Option<Placement> {
    let b = hr_anim::content_box(l);
    if b.is_empty() {
        return None;
    }
    let Some(p) = hr_anim::stored_pose(l) else { return Some(fresh(doc, l)) };
    let sx = p[2] / 100.0;
    let sh = hr_anim::stored_shape(l);
    let sy = sh.map_or(sx, |s| s[0] / 100.0);
    let m = matrix([p[0], p[1]], p[3], [sx, sy]);
    // The content's centre in the object's own pixels (the pivot is their origin).
    let centre = [f64::from(b.x0 + b.x1) / 2.0, f64::from(b.y0 + b.y1) / 2.0];
    let local = m.inverse().map_or(Point::new(0.0, 0.0), |inv| inv.apply(Point::new(centre[0], centre[1])));
    let base = sh.map_or_else(|| [f64::from(b.width()) / sx.abs().max(1e-6), f64::from(b.height()) / sy.abs().max(1e-6)], |s| [s[1], s[2]]);
    Some(Placement { pos: [p[0], p[1]], rotation: p[3], scale: [sx, sy], base, pivot: [-local.x, -local.y], has_original: false })
}

/// An object never placed before: centred on its content, at 100 % and unturned, except a smart
/// object, which reads its size and turn relative to its source.
fn fresh(doc: &Document, l: &Layer) -> Placement {
    if let Some(o) = crate::cmd::hr_orient_cmds::of(doc, l) {
        let p = o.parts();
        return Placement {
            pos: o.centre(),
            rotation: p.angle,
            scale: [p.scale_x, p.scale_y],
            base: [o.rect[2] - o.rect[0], o.rect[3] - o.rect[1]],
            pivot: [0.0, 0.0],
            has_original: false,
        };
    }
    let b = hr_anim::content_box(l);
    Placement {
        pos: [f64::from(b.x0 + b.x1) / 2.0, f64::from(b.y0 + b.y1) / 2.0],
        rotation: 0.0,
        scale: [1.0, 1.0],
        base: [f64::from(b.width()), f64::from(b.height())],
        pivot: [0.0, 0.0],
        has_original: false,
    }
}

/// Own pixels → document: scale, turn, then put the origin (the pivot) at `pos`.
fn matrix(pos: [f64; 2], rotation: f64, scale: [f64; 2]) -> Affine {
    Affine { m: [scale[0], 0.0, 0.0, scale[1], 0.0, 0.0] }.then(&Affine::rotate(rotation.to_radians())).then(&Affine::translate(pos[0], pos[1]))
}

/// What `layer.hrPlace` changes; `None` keeps the value.
#[derive(Clone, Copy, Debug, Default)]
pub struct Change {
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub rotation: Option<f64>,
    pub scale_x: Option<f64>,
    pub scale_y: Option<f64>,
    pub pivot_x: Option<f64>,
    pub pivot_y: Option<f64>,
}

/// Apply `c` to layer `id` (inside an edit). The pivot moves first, without moving the layer.
pub(crate) fn place(doc: &mut Document, id: LayerId, c: &Change) -> Result<()> {
    let l = doc.layer(id).ok_or(EngineError::NoLayer(id))?;
    let now = read(doc, l).ok_or_else(|| EngineError::Other("this layer has no position to set".into()))?;
    if matches!(l.content, LayerContent::Raster(_)) { place_pixels(doc, id, now, c) } else { place_object(doc, id, now, c) }
}

fn place_pixels(doc: &mut Document, id: LayerId, now: Placement, c: &Change) -> Result<()> {
    let l = doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
    if !crate::cmd::hr_anim_cmds::ensure_pivot(l) {
        return Err(EngineError::Other("the layer is empty".into()));
    }
    crate::hr_xform::reconcile(l);
    let (src, map) = crate::hr_xform::original(l).ok_or_else(|| EngineError::Other("the layer can't keep its original".into()))?;
    let r = src.content_bounds();
    let centre = [f64::from(r.x0 + r.x1) / 2.0, f64::from(r.y0 + r.y1) / 2.0];
    let piv = [centre[0] + c.pivot_x.unwrap_or(now.pivot[0]), centre[1] + c.pivot_y.unwrap_or(now.pivot[1])];
    hr_anim::set_pivot(l, piv);
    let o = crate::cmd::hr_orient_cmds::Orientation { rect: [r.x0, r.y0, r.x1, r.y1].map(f64::from), map };
    let parts = o.parts();
    let (px, py) = Homography(map).apply(piv[0], piv[1]);
    let pos = [c.x.unwrap_or(px), c.y.unwrap_or(py)];
    let (sx, sy) = (c.scale_x.unwrap_or(parts.scale_x), c.scale_y.map_or(parts.scale_y, |v| v.copysign(parts.scale_y)));
    let ang = c.rotation.unwrap_or(parts.angle);
    // R(θ) · [[sx, k], [0, sy]], as `Orientation::parts` reads it, with the shear kept.
    let k = parts.shear * sy;
    let (sn, cs) = ang.to_radians().sin_cos();
    let (a, cc, b, d) = (cs * sx, cs * k - sn * sy, sn * sx, sn * k + cs * sy);
    let target = Homography([a, cc, pos[0] - a * piv[0] - cc * piv[1], b, d, pos[1] - b * piv[0] - d * piv[1], 0.0, 0.0, 1.0]);
    let inv = Homography(map).inverse().ok_or_else(|| EngineError::Other("the layer's transform can't be inverted".into()))?;
    let delta = target.mul(&inv);
    if !delta.0.iter().all(|v| v.is_finite()) {
        return Err(EngineError::Other("that transform can't be applied".into()));
    }
    if delta.is_identity() {
        return Ok(());
    }
    let m = delta.0;
    let affine =
        (m[6].abs() < 1e-12 && m[7].abs() < 1e-12).then(|| Affine { m: [m[0] / m[8], m[3] / m[8], m[1] / m[8], m[4] / m[8], m[2] / m[8], m[5] / m[8]] });
    crate::cmd::transform_cmds::transform_by_map(doc, id, &delta, affine, Interp::Bicubic)
}

fn place_object(doc: &mut Document, id: LayerId, now: Placement, c: &Change) -> Result<()> {
    let cur = matrix(now.pos, now.rotation, now.scale);
    // A new pivot, in the object's own pixels relative to the old one: the object stays put.
    let shift = [c.pivot_x.map_or(0.0, |v| v - now.pivot[0]), c.pivot_y.map_or(0.0, |v| v - now.pivot[1])];
    let moved = cur.apply(Point::new(shift[0], shift[1]));
    let cur = matrix([moved.x, moved.y], now.rotation, now.scale);
    let pos = [c.x.unwrap_or(moved.x), c.y.unwrap_or(moved.y)];
    let rotation = c.rotation.unwrap_or(now.rotation);
    let scale = [c.scale_x.unwrap_or(now.scale[0]), c.scale_y.map_or(now.scale[1], |v| v.copysign(now.scale[1]))];
    let next = matrix(pos, rotation, scale);
    let delta = cur.inverse().map(|inv| next.mul(&inv)).ok_or_else(|| EngineError::Other("the layer's transform can't be inverted".into()))?;
    if !delta.m.iter().all(|v| v.is_finite()) {
        return Err(EngineError::Other("that transform can't be applied".into()));
    }
    let still = delta.m.iter().zip(Affine::IDENTITY.m.iter()).all(|(a, b)| (a - b).abs() < 1e-9);
    if !still {
        crate::cmd::transform_cmds::transform_by(doc, id, delta, Interp::Bicubic)?;
    }
    let l = doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
    // Pose first: its setter scales a stored height along with the width, which is set exactly
    // after it.
    hr_anim::set_stored_pose(l, [pos[0], pos[1], scale[0] * 100.0, rotation]);
    hr_anim::set_stored_shape(l, [scale[1] * 100.0, now.base[0], now.base[1]]);
    Ok(())
}

fn number(p: &Value, key: &str) -> Result<Option<f64>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_f64()
            .filter(|v| v.is_finite() && v.abs() < 1e7)
            .map(Some)
            .ok_or_else(|| EngineError::BadParams { cmd: PLACE_ID.into(), msg: format!("`{key}` must be a number") }),
    }
}

fn pct(p: &Value, key: &str) -> Result<Option<f64>> {
    match number(p, key)? {
        Some(v) if !(0.1..=100_000.0).contains(&v.abs()) => {
            Err(EngineError::BadParams { cmd: PLACE_ID.into(), msg: format!("`{key}` must be between 0.1 and 100000 %") })
        }
        v => Ok(v.map(|v| v.abs() / 100.0)),
    }
}

fn target(s: &Session, p: &Value) -> Result<LayerId> {
    let st = s.active().ok_or(EngineError::NoDocument)?;
    explicit_layer(s, p)?.or(st.active_layer).ok_or_else(|| EngineError::Other("no active layer".into()))
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let id = target(s, p)?;
    let mut c = Change {
        x: number(p, "x")?,
        y: number(p, "y")?,
        rotation: number(p, "rotation")?,
        scale_x: pct(p, "scaleX")?,
        scale_y: pct(p, "scaleY")?,
        pivot_x: number(p, "pivotX")?,
        pivot_y: number(p, "pivotY")?,
    };
    if p.get("centerPivot").and_then(Value::as_bool) == Some(true) {
        c.pivot_x = Some(0.0);
        c.pivot_y = Some(0.0);
    }
    s.edit("Transform", |doc, _| place(doc, id, &c))?;
    let st = s.active().ok_or(EngineError::NoDocument)?;
    let now = st.doc.layer(id).and_then(|l| read(&st.doc, l));
    Ok(now.map_or(json!({}), |n| {
        json!({"x": n.pos[0], "y": n.pos[1], "rotation": n.rotation, "scaleX": n.scale[0] * 100.0, "scaleY": n.scale[1].abs() * 100.0, "pivotX": n.pivot[0], "pivotY": n.pivot[1]})
    }))
}

fn enabled(s: &Session) -> std::result::Result<(), String> {
    let st = s.active().ok_or("no document open")?;
    let l = st.active_layer.and_then(|id| st.doc.layer(id)).ok_or("no active layer")?;
    read(&st.doc, l).map(|_| ()).ok_or_else(|| "this layer has no position to set".into())
}

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: PLACE_ID,
        label: "Set Position, Rotation and Scale",
        menu: &[],
        shortcut: None,
        params: r##"{"layer":id?,"x":px?,"y":px? (where the pivot goes, document px),"rotation":deg? (clockwise),"scaleX":%?,"scaleY":%? (of the original),"pivotX":px?,"pivotY":px? (pivot's offset from the original's centre, in its pixels; the layer stays put),"centerPivot":bool?} → the new values (one undo step)"##,
        enabled,
        journal: true,
        run,
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn painted() -> (Session, LayerId) {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 200, "height": 200})).unwrap();
        s.execute("layer.new.layer", json!({})).unwrap();
        s.execute("paint.stroke", json!({"points": [[40, 100], [160, 100]], "size": 10, "hardness": 1.0})).unwrap();
        let id = s.active().unwrap().active_layer.unwrap();
        (s, id)
    }

    fn now(s: &Session, id: LayerId) -> Placement {
        let st = s.active().unwrap();
        read(&st.doc, st.doc.layer(id).unwrap()).unwrap()
    }

    #[test]
    fn painting_does_not_change_a_pixel_layers_numbers() {
        let (mut s, id) = painted();
        s.execute(PLACE_ID, json!({"rotation": 30, "scaleX": 50, "scaleY": 50})).unwrap();
        let before = now(&s, id);
        s.execute("paint.stroke", json!({"points": [[100, 40], [100, 60]], "size": 6, "hardness": 1.0})).unwrap();
        let after = now(&s, id);
        assert!((before.rotation - after.rotation).abs() < 1e-6 && (before.scale[0] - after.scale[0]).abs() < 1e-6, "{before:?} → {after:?}");
    }

    #[test]
    fn moving_the_pivot_keeps_the_layer_still() {
        let (mut s, id) = painted();
        s.execute(PLACE_ID, json!({"rotation": 20})).unwrap();
        let before = now(&s, id);
        let pixels = s.active().unwrap().doc.layer(id).unwrap().surface().unwrap().content_bounds();
        s.execute(PLACE_ID, json!({"pivotX": 30, "pivotY": 0})).unwrap();
        let after = now(&s, id);
        assert!((after.pivot[0] - 30.0).abs() < 1e-6, "{after:?}");
        assert!((after.pos[0] - before.pos[0]).abs() > 1.0, "the pivot's position moved with it");
        assert_eq!(pixels, s.active().unwrap().doc.layer(id).unwrap().surface().unwrap().content_bounds(), "the pixels stayed");
    }

    #[test]
    fn rotation_turns_around_the_pivot() {
        let (mut s, id) = painted();
        s.execute(PLACE_ID, json!({"pivotX": -60, "pivotY": 0})).unwrap();
        let before = now(&s, id);
        s.execute(PLACE_ID, json!({"rotation": 90})).unwrap();
        let after = now(&s, id);
        assert!((after.pos[0] - before.pos[0]).abs() < 0.5 && (after.pos[1] - before.pos[1]).abs() < 0.5, "{before:?} → {after:?}");
        assert!((after.rotation - 90.0).abs() < 1e-6);
    }

    #[test]
    fn bad_values_are_refused() {
        let (mut s, _) = painted();
        for p in [json!({"scaleX": 0}), json!({"x": "a"}), json!({"rotation": f64::MAX})] {
            assert!(s.execute(PLACE_ID, p).is_err());
        }
    }
}
