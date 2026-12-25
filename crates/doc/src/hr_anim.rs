//! fork(animation): Animation mode keyframes (UPSTREAM.md › Animation mode). A track animates one property of
//! one layer over the document timeline's frames; each key holds a value and After Effects-style
//! easing (a cubic Bézier per segment: the key's outgoing handle and the next key's incoming one,
//! or a hold). Stored with the [`crate::Timeline`], so the native format saves it with the timeline.

use serde::{Deserialize, Serialize};

use crate::{Document, Layer, LayerId};

/// An animatable layer property.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HrProp {
    /// Layer opacity, 0..=1 (shown as 0–100 %).
    Opacity,
    /// Where the layer's pivot (the centre of its pixels) is, in document pixels.
    X,
    Y,
    /// Size, in % of the original pixels.
    Scale,
    /// Turn, in degrees (clockwise on screen).
    Rotation,
    /// fork(pixel-effects, animation): one value of a live effect (UPSTREAM.md › Lens Flare): the effect is the layer's
    /// Effects stage with id `stage` (its `"__hrId"`), the value is `slot` (see [`fx_value`]).
    Fx {
        stage: u64,
        slot: u16,
    },
}

impl HrProp {
    pub const ALL: [HrProp; 5] = [HrProp::Opacity, HrProp::X, HrProp::Y, HrProp::Scale, HrProp::Rotation];

    /// Position, scale and rotation: the engine re-renders the layer for these (see [`pose`]).
    pub fn is_pose(self) -> bool {
        matches!(self, HrProp::X | HrProp::Y | HrProp::Scale | HrProp::Rotation)
    }

    /// The id used by commands and the control channel.
    pub fn id(self) -> String {
        match self {
            HrProp::Opacity => "opacity".into(),
            HrProp::X => "x".into(),
            HrProp::Y => "y".into(),
            HrProp::Scale => "scale".into(),
            HrProp::Rotation => "rotation".into(),
            HrProp::Fx { stage, slot } => format!("fx:{stage}:{slot}"),
        }
    }

    pub fn from_id(id: &str) -> Option<HrProp> {
        if let Some(rest) = id.strip_prefix("fx:") {
            let (stage, slot) = rest.split_once(':')?;
            return Some(HrProp::Fx { stage: stage.parse().ok()?, slot: slot.parse().ok()? });
        }
        HrProp::ALL.into_iter().find(|p| p.id() == id)
    }

    /// The English label shown in the timeline.
    pub fn label(self) -> String {
        match self {
            HrProp::Opacity => "Opacity".into(),
            HrProp::X => "Position X".into(),
            HrProp::Y => "Position Y".into(),
            HrProp::Scale => "Scale".into(),
            HrProp::Rotation => "Rotation".into(),
            HrProp::Fx { slot, .. } => fx_label(slot),
        }
    }

    /// The layer's current value of this property.
    pub fn read(self, layer: &Layer) -> f64 {
        match self {
            HrProp::Opacity => f64::from(layer.opacity),
            HrProp::X => pose(layer)[0],
            HrProp::Y => pose(layer)[1],
            HrProp::Scale => pose(layer)[2],
            HrProp::Rotation => pose(layer)[3],
            HrProp::Fx { stage, slot } => fx_value(layer, stage, slot).unwrap_or(0.0),
        }
    }

    /// Set the layer's value of this property (clamped to its valid range).
    pub fn write(self, layer: &mut Layer, v: f64) {
        match self {
            HrProp::Opacity => layer.opacity = if v.is_finite() { v.clamp(0.0, 1.0) as f32 } else { layer.opacity },
            // Moving pixels takes a re-render, which the engine does (`hr_anim_cmds::apply`).
            HrProp::X | HrProp::Y | HrProp::Scale | HrProp::Rotation => {}
            // The engine re-renders the effect (`hr_anim_cmds::apply`).
            HrProp::Fx { stage, slot } => {
                set_fx_value(layer, stage, slot, v);
            }
        }
    }

    /// Two values closer than this count as equal (the UI shows opacity to 0.1 %).
    pub fn epsilon(self) -> f64 {
        match self {
            HrProp::Opacity => 5e-4,
            HrProp::X | HrProp::Y | HrProp::Scale | HrProp::Rotation => 5e-3,
            // fork(animation): a colour channel steps by 1/255.
            HrProp::Fx { slot, .. } if crate::hr_anim_params::is_param_slot(slot) => 1e-3,
            HrProp::Fx { slot, .. } => fx_field(slot).map_or(5e-3, |f| f.epsilon),
        }
    }

    /// How the value reads in a field: opacity and scale in %, position in px, rotation in °.
    pub fn format(self, v: f64) -> String {
        match self {
            HrProp::Opacity => format!("{:.0}%", v * 100.0),
            HrProp::Scale => format!("{v:.1}%"),
            HrProp::X | HrProp::Y => format!("{v:.0}"),
            HrProp::Rotation => format!("{v:.1}°"),
            HrProp::Fx { slot, .. } => match fx_field(slot) {
                Some(f) if f.percent_of_one => format!("{:.1}%", v * 100.0),
                Some(f) => format!("{v:.1}{}", f.unit),
                None => format!("{v:.2}"),
            },
        }
    }
}

// ---------------------------------------------------------------------------------------------
// fork(pixel-effects, animation): animated effect values (UPSTREAM.md › Lens Flare). A slot names one number in an Effects
// stage's params: Lens Flare's flare `slot / 16`, field `slot % 16` (more fields from [`FX_MORE`],
// stage-level Light from Image values from [`FX_IMAGE`]), or the optical centre
// ([`FX_OPTICAL_X`], [`FX_OPTICAL_Y`]).

/// One animatable number of a flare: its key in the flare's params, label, unit, and whether it
/// is a 0–1 fraction shown in %.
pub struct FxField {
    pub key: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    pub percent_of_one: bool,
    pub epsilon: f64,
}

const fn field(key: &'static str, label: &'static str, unit: &'static str, percent_of_one: bool, epsilon: f64) -> FxField {
    FxField { key, label, unit, percent_of_one, epsilon }
}

/// A flare's animatable values, by `slot % 16`.
pub const FLARE_FIELDS: [FxField; 13] = [
    field("x", "Position X", "", true, 1e-5),
    field("y", "Position Y", "", true, 1e-5),
    field("size", "Size", "%", false, 5e-3),
    field("intensity", "Intensity", "%", false, 5e-3),
    field("angle", "Angle", "°", false, 5e-3),
    field("glow", "Glow", "", false, 5e-3),
    field("rays", "Rays", "", false, 5e-3),
    field("ghosts", "Ghosts", "", false, 5e-3),
    field("streak", "Streak", "", false, 5e-3),
    field("halo", "Halo", "", false, 5e-3),
    field("chroma", "Chromatic Aberration", "", false, 5e-3),
    field("softness", "Softness", "", false, 5e-3),
    field("stretch", "Stretch", "%", false, 5e-3),
];
/// More of a flare's animatable values (the realism settings), by `(slot - FX_MORE) % 16`. They
/// have their own slot block so slots keyed before they existed keep their meaning.
pub const FLARE_MORE: [FxField; 11] = [
    field("roundness", "Blade Roundness", "", false, 5e-3),
    field("starburst", "Starburst", "", false, 5e-3),
    field("starSize", "Starburst Size", "%", false, 5e-3),
    field("irregular", "Irregularity", "", false, 5e-3),
    field("ghostSize", "Ghost Size", "%", false, 5e-3),
    field("coatingShift", "Coating Shift", "", false, 5e-3),
    field("dirt", "Lens Dirt", "", false, 5e-3),
    field("dirtScale", "Dirt Scale", "%", false, 5e-3),
    field("dirtSpread", "Dirt Spread", "", false, 5e-3),
    field("core", "Core Brightness", "%", false, 5e-3),
    field("coreSize", "Core Size", "%", false, 5e-3),
];
/// First slot of [`FLARE_MORE`]'s block (flare `(slot - FX_MORE) / 16`).
pub const FX_MORE: u16 = 0x8000;
/// Lens Flare's Light from Image values, stage-level keys, from this slot on.
pub const FX_IMAGE: u16 = 0xFFE0;
pub const IMAGE_FIELDS: [FxField; 6] = [
    field("imageThreshold", "Light Threshold", "", false, 5e-3),
    field("imageAmount", "Light Amount", "", false, 5e-3),
    field("imageBloom", "Light Bloom", "", false, 5e-3),
    field("imageGhosts", "Light Ghosts", "", false, 5e-3),
    field("imageStreak", "Light Streak", "", false, 5e-3),
    field("imageSoftness", "Light Softness", "", false, 5e-3),
];
pub const FX_OPTICAL_X: u16 = 0xFFF0;
pub const FX_OPTICAL_Y: u16 = 0xFFF1;
const OPTICAL_X: FxField = field("opticalX", "Optical Center X", "", true, 1e-5);
const OPTICAL_Y: FxField = field("opticalY", "Optical Center Y", "", true, 1e-5);

/// fork(vector-effects): a vector effect's animatable numbers (UPSTREAM.md › More live vector effects): stage-level
/// keys, slot `FX_VECTOR + index` here. Only the keys a stage's params hold as numbers count.
pub const FX_VECTOR: u16 = 0x6000;
pub const VECTOR_FIELDS: [FxField; 18] = [
    field("start", "Start", "%", false, 5e-3),
    field("end", "End", "%", false, 5e-3),
    field("offset", "Offset", "%", false, 5e-3),
    field("size", "Size", "px", false, 5e-3),
    field("detail", "Detail", "", false, 5e-3),
    field("radius", "Radius", "px", false, 5e-3),
    field("amount", "Amount", "%", false, 5e-3),
    field("angle", "Angle", "°", false, 5e-3),
    field("spacing", "Spacing", "px", false, 5e-3),
    field("min", "Smallest", "%", false, 5e-3),
    field("max", "Largest", "%", false, 5e-3),
    field("rampAngle", "Ramp Angle", "°", false, 5e-3),
    field("wave", "Wave", "px", false, 5e-3),
    field("wavelength", "Wavelength", "px", false, 5e-3),
    field("width", "Width", "px", false, 5e-3),
    field("variation", "Variation", "%", false, 5e-3),
    field("overshoot", "Overshoot", "px", false, 5e-3),
    field("distance", "Distance", "px", false, 5e-3),
];
/// Lattice Warp's points: slot `FX_LATTICE + 2 · point + axis` (axis 0 = x), how far the point
/// moved (its `points` entry).
pub const FX_LATTICE: u16 = 0x6800;
const LATTICE_X: FxField = field("points", "X", "px", false, 5e-3);
const LATTICE_Y: FxField = field("points", "Y", "px", false, 5e-3);

/// The slot of a vector effect's stage-level `key`.
pub fn vector_slot(key: &str) -> Option<u16> {
    VECTOR_FIELDS.iter().position(|f| f.key == key).and_then(|i| u16::try_from(i).ok()).map(|i| FX_VECTOR + i)
}

/// The slot of Lattice Warp point `point`'s `axis` (0 = x, 1 = y).
pub fn lattice_slot(point: usize, axis: usize) -> Option<u16> {
    u16::try_from(point.checked_mul(2)?.checked_add(axis.min(1))?).ok().and_then(|k| FX_LATTICE.checked_add(k)).filter(|s| *s < FX_MORE)
}

/// The slot of flare `flare`'s field `key` (either table), or of a stage-level `key`.
pub fn flare_slot(flare: usize, key: &str) -> Option<u16> {
    if let Some(f) = FLARE_FIELDS.iter().position(|f| f.key == key) {
        return u16::try_from(flare.checked_mul(16)?.checked_add(f)?).ok().filter(|s| *s < FX_MORE);
    }
    let f = FLARE_MORE.iter().position(|f| f.key == key)?;
    u16::try_from(flare.checked_mul(16)?.checked_add(f)?.checked_add(usize::from(FX_MORE))?).ok().filter(|s| *s < FX_IMAGE)
}

/// The slot of a stage-level Light from Image value.
pub fn image_slot(key: &str) -> Option<u16> {
    IMAGE_FIELDS.iter().position(|f| f.key == key).and_then(|i| u16::try_from(i).ok()).map(|i| FX_IMAGE + i)
}

/// Where a slot's number lives.
enum Loc {
    /// The stage's own params.
    Stage(&'static FxField),
    /// Flare `i`'s params.
    Flare(usize, &'static FxField),
    /// fork(vector-effects): Lattice Warp point `i`'s axis (UPSTREAM.md › More live vector effects).
    Point(usize, usize, &'static FxField),
}

impl Loc {
    fn field(&self) -> &'static FxField {
        match self {
            Loc::Stage(f) | Loc::Flare(_, f) | Loc::Point(_, _, f) => f,
        }
    }
}

fn locate(slot: u16) -> Option<Loc> {
    match slot {
        s if crate::hr_anim_params::is_param_slot(s) => None,
        FX_OPTICAL_X => Some(Loc::Stage(&OPTICAL_X)),
        FX_OPTICAL_Y => Some(Loc::Stage(&OPTICAL_Y)),
        s if s >= FX_IMAGE => IMAGE_FIELDS.get(usize::from(s - FX_IMAGE)).map(Loc::Stage),
        s if s >= FX_MORE => FLARE_MORE.get(usize::from((s - FX_MORE) % 16)).map(|f| Loc::Flare(usize::from((s - FX_MORE) / 16), f)),
        s if s >= FX_LATTICE => {
            let k = usize::from(s - FX_LATTICE);
            Some(Loc::Point(k / 2, k % 2, if k % 2 == 0 { &LATTICE_X } else { &LATTICE_Y }))
        }
        s if s >= FX_VECTOR => VECTOR_FIELDS.get(usize::from(s - FX_VECTOR)).map(Loc::Stage),
        s => FLARE_FIELDS.get(usize::from(s % 16)).map(|f| Loc::Flare(usize::from(s / 16), f)),
    }
}

fn fx_field(slot: u16) -> Option<&'static FxField> {
    locate(slot).map(|l| l.field())
}

fn fx_label(slot: u16) -> String {
    // fork(animation): any other Effect's value, named from its params path (hr_anim_params).
    if crate::hr_anim_params::is_param_slot(slot) {
        return param_label(slot);
    }
    match locate(slot) {
        Some(Loc::Stage(f)) if f.key.starts_with("optical") => format!("Flare {}", f.label),
        Some(Loc::Stage(f)) => f.label.to_string(),
        Some(Loc::Flare(i, f)) => format!("Flare {} {}", i + 1, f.label),
        Some(Loc::Point(i, _, f)) => format!("Point {} {}", i + 1, f.label),
        None => "Effect".into(),
    }
}

/// Every animatable effect value of `layer`: (stage id, slot) of each Lens Flare stage's flares
/// and optical centre.
pub fn fx_slots(layer: &Layer) -> Vec<(u64, u16)> {
    let Some(sm) = layer.filter_stack() else { return Vec::new() };
    let mut out = Vec::new();
    for f in sm.smart_filters.iter().filter(|f| f.command == "filter.render.hrLensFlare") {
        let Some(stage) = f.params.get("__hrId").and_then(serde_json::Value::as_u64) else { continue };
        let n = f.params.get("flares").and_then(serde_json::Value::as_array).map_or(0, Vec::len).min(64);
        for i in 0..n {
            out.extend(FLARE_FIELDS.iter().chain(FLARE_MORE.iter()).filter_map(|fd| flare_slot(i, fd.key)).map(|s| (stage, s)));
        }
        out.extend([(stage, FX_OPTICAL_X), (stage, FX_OPTICAL_Y)]);
        out.extend(IMAGE_FIELDS.iter().filter_map(|fd| image_slot(fd.key)).map(|s| (stage, s)));
    }
    // fork(vector-effects): vector effects' numbers and Lattice Warp's points (UPSTREAM.md › More live vector effects).
    for f in sm.smart_filters.iter().filter(|f| crate::is_vector_stage(&f.command)) {
        let Some(stage) = f.params.get("__hrId").and_then(serde_json::Value::as_u64) else { continue };
        out.extend(
            VECTOR_FIELDS
                .iter()
                .filter(|fd| f.params.get(fd.key).is_some_and(serde_json::Value::is_number))
                .filter_map(|fd| vector_slot(fd.key))
                .map(|s| (stage, s)),
        );
        let n = f.params.get("points").and_then(serde_json::Value::as_array).map_or(0, Vec::len).min(1024);
        out.extend((0..n).flat_map(|i| [lattice_slot(i, 0), lattice_slot(i, 1)]).flatten().map(|s| (stage, s)));
    }
    // fork(animation, live-effects): every other stage's numbers and colours (hr_anim_params).
    for f in sm.smart_filters.iter().filter(|f| f.command != "filter.render.hrLensFlare" && !crate::is_vector_stage(&f.command)) {
        let Some(stage) = f.params.get("__hrId").and_then(serde_json::Value::as_u64) else { continue };
        for path in crate::hr_anim_params::paths(&f.params) {
            let slot = crate::hr_anim_params::slot_of(&path);
            remember_label(slot, &path);
            out.push((stage, slot));
        }
    }
    out
}

/// fork(animation): names of params slots seen (a slot's name needs its stage's params, which
/// [`HrProp::label`] doesn't have): filled by [`fx_slots`] and [`fx_value`].
static PARAM_LABELS: std::sync::Mutex<Vec<(u16, String)>> = std::sync::Mutex::new(Vec::new());

fn remember_label(slot: u16, path: &str) {
    let mut l = PARAM_LABELS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if !l.iter().any(|(s, _)| *s == slot) && l.len() < 4096 {
        l.push((slot, crate::hr_anim_params::label(path)));
    }
}

fn param_label(slot: u16) -> String {
    let l = PARAM_LABELS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    l.iter().find(|(s, _)| *s == slot).map_or_else(|| "Effect".into(), |(_, n)| n.clone())
}

/// The params of stage `stage` in `layer`'s Effects list.
fn stage_params(layer: &Layer, stage: u64) -> Option<&serde_json::Value> {
    layer.filter_stack()?.smart_filters.iter().map(|f| &f.params).find(|p| p.get("__hrId").and_then(serde_json::Value::as_u64) == Some(stage))
}

fn stage_params_mut(layer: &mut Layer, stage: u64) -> Option<&mut serde_json::Value> {
    layer.filter_stack_mut()?.smart_filters.iter_mut().map(|f| &mut f.params).find(|p| p.get("__hrId").and_then(serde_json::Value::as_u64) == Some(stage))
}

/// The number at `slot` in the stage's params.
pub fn fx_value(layer: &Layer, stage: u64, slot: u16) -> Option<f64> {
    let p = stage_params(layer, stage)?;
    if crate::hr_anim_params::is_param_slot(slot) {
        let path = crate::hr_anim_params::path_of(p, slot)?;
        remember_label(slot, &path);
        return crate::hr_anim_params::read(p, &path);
    }
    let loc = locate(slot)?;
    let f = loc.field();
    let v = match loc {
        Loc::Stage(_) => p.get(f.key),
        Loc::Flare(i, _) => p.get("flares")?.get(i)?.get(f.key),
        Loc::Point(i, axis, _) => p.get("points")?.get(i)?.get(axis),
    };
    v.and_then(serde_json::Value::as_f64).filter(|v| v.is_finite()).or(match f.key {
        "opticalX" | "opticalY" => Some(0.5),
        _ => None,
    })
}

/// Set the number at `slot`; `true` when it changed.
pub fn set_fx_value(layer: &mut Layer, stage: u64, slot: u16, v: f64) -> bool {
    if !v.is_finite() {
        return false;
    }
    // fork(animation): any other Effect's value (hr_anim_params).
    if crate::hr_anim_params::is_param_slot(slot) {
        let Some(p) = stage_params_mut(layer, stage) else { return false };
        let Some(path) = crate::hr_anim_params::path_of(p, slot) else { return false };
        return crate::hr_anim_params::write(p, &path, v);
    }
    let Some(loc) = locate(slot) else { return false };
    let f = loc.field();
    if fx_value(layer, stage, slot).is_some_and(|now| (now - v).abs() < f.epsilon * 0.01) {
        return false;
    }
    let Some(p) = stage_params_mut(layer, stage) else { return false };
    let target = match loc {
        Loc::Stage(_) => p.as_object_mut(),
        Loc::Flare(i, _) => p.get_mut("flares").and_then(|a| a.get_mut(i)).and_then(serde_json::Value::as_object_mut),
        Loc::Point(i, axis, _) => {
            let Some(slot) = p.get_mut("points").and_then(|a| a.get_mut(i)).and_then(|q| q.get_mut(axis)) else { return false };
            *slot = serde_json::json!(v);
            return true;
        }
    };
    let Some(o) = target else { return false };
    o.insert(f.key.into(), serde_json::json!(v));
    true
}

const PIVOT_ATTR: &str = "hrphoto:pivot=\"";

/// A pixel layer's pivot in its original pixels, once position, scale or rotation was keyed.
pub fn pivot(layer: &Layer) -> Option<[f64; 2]> {
    let x = layer.xmp.as_deref()?;
    let rest = x.get(x.find(PIVOT_ATTR)? + PIVOT_ATTR.len()..)?;
    let v = rest.get(..rest.find('"')?)?;
    let (a, b) = v.split_once(',')?;
    let p = [a.trim().parse().ok()?, b.trim().parse().ok()?];
    p.iter().all(|v: &f64| v.is_finite()).then_some(p)
}

/// Set an attribute of ours in the layer's XMP, keeping whatever else the packet holds.
fn set_attr(layer: &mut Layer, name: &str, value: &str) {
    let key = format!("{name}=\"");
    let attr = format!("{key}{value}\"");
    let next = match layer.xmp.as_deref() {
        Some(x) if x.contains(&key) => {
            let at = x.find(&key).unwrap_or(0);
            let end = x.get(at + key.len()..).and_then(|r| r.find('"')).map_or(x.len(), |e| at + key.len() + e + 1);
            format!("{}{attr}{}", x.get(..at).unwrap_or(""), x.get(end..).unwrap_or(""))
        }
        Some(x) if x.contains("<rdf:Description ") => {
            let ns =
                if x.contains("xmlns:hrphoto=") { String::new() } else { "xmlns:hrphoto=\"https://github.com/highresno/photocraft/ns/1.0/\" ".to_string() };
            x.replacen("<rdf:Description ", &format!("<rdf:Description {ns}{attr} "), 1)
        }
        _ => packet(&attr).to_string(),
    };
    layer.xmp = Some(std::sync::Arc::from(next));
}

fn get_nums<const N: usize>(layer: &Layer, name: &str) -> Option<[f64; N]> {
    let key = format!("{name}=\"");
    let x = layer.xmp.as_deref()?;
    let rest = x.get(x.find(&key)? + key.len()..)?;
    let v = rest.get(..rest.find('"')?)?;
    let mut out = [0.0; N];
    let mut parts = v.split(',');
    for o in out.iter_mut() {
        *o = parts.next()?.trim().parse().ok().filter(|f: &f64| f.is_finite())?;
    }
    Some(out)
}

/// Set the pivot (kept in the layer's XMP, which a pixel layer of ours otherwise leaves empty).
pub fn set_pivot(layer: &mut Layer, p: [f64; 2]) {
    set_attr(layer, "hrphoto:pivot", &format!("{:.3},{:.3}", p[0], p[1]));
}

/// The pose last given to a layer that is not pixels (shapes, text, smart objects, groups):
/// those are moved by transforming them, so their pose is remembered rather than read back.
pub fn stored_pose(layer: &Layer) -> Option<[f64; 4]> {
    get_nums::<4>(layer, "hrphoto:pose")
}

pub fn set_stored_pose(layer: &mut Layer, p: [f64; 4]) {
    // fork(transform): a uniform scale (the timeline, Free Transform) keeps the height's own share.
    if let (Some(old), Some(mut sh)) = (stored_pose(layer), stored_shape(layer))
        && old[2].abs() > 1e-9
        && p[2].is_finite()
    {
        sh[0] *= p[2] / old[2];
        set_stored_shape(layer, sh);
    }
    set_attr(layer, "hrphoto:pose", &format!("{:.4},{:.4},{:.5},{:.5}", p[0], p[1], p[2], p[3]));
}

/// fork(transform): what a posed object (not pixels) adds to its pose for the Transform panel
/// (UPSTREAM.md › Transform panel): its height scale in % (the pose's scale is the width's) and
/// its width and height at 100 %.
pub fn stored_shape(layer: &Layer) -> Option<[f64; 3]> {
    get_nums::<3>(layer, "hrphoto:poseShape")
}

pub fn set_stored_shape(layer: &mut Layer, s: [f64; 3]) {
    set_attr(layer, "hrphoto:poseShape", &format!("{:.5},{:.4},{:.4}", s[0], s[1], s[2]));
}

/// Where a layer's content is (groups: their children's), for its centre.
pub fn content_box(l: &Layer) -> photocraft_geom::Rect {
    fn rec(l: &Layer, depth: usize) -> photocraft_geom::Rect {
        match l.children() {
            Some(ch) if depth < 32 && l.frame.is_none() => {
                ch.iter().filter(|c| c.visible || is_frames(l)).map(|c| rec(c, depth + 1)).fold(photocraft_geom::Rect::EMPTY, |a, b| {
                    if a.is_empty() {
                        b
                    } else if b.is_empty() {
                        a
                    } else {
                        a.union(&b)
                    }
                })
            }
            _ => crate::comps::position_bounds(l),
        }
    }
    rec(l, 0)
}

/// Position x, y (document px), scale (%) and rotation (°) of a layer, read from its
/// non-destructive transform and pivot. A layer never set up for it reads as unmoved, centred on
/// its pixels' tiles.
pub fn pose(layer: &Layer) -> [f64; 4] {
    if let (Some(x), Some(p)) = (layer.hr_xform.as_deref(), pivot(layer)) {
        let m = &x.map;
        let w = m[6] * p[0] + m[7] * p[1] + m[8];
        let w = if w.abs() > 1e-12 { w } else { 1.0 };
        let px = (m[0] * p[0] + m[1] * p[1] + m[2]) / w;
        let py = (m[3] * p[0] + m[4] * p[1] + m[5]) / w;
        let scale = (m[0] * m[4] - m[1] * m[3]).abs().sqrt() * 100.0;
        let rot = m[3].atan2(m[0]).to_degrees();
        return [px, py, scale, rot];
    }
    if !matches!(layer.content, crate::LayerContent::Raster(_))
        && let Some(p) = stored_pose(layer)
    {
        return p;
    }
    let b = match &layer.content {
        crate::LayerContent::Raster(s) => s.tile_bounds(),
        _ => content_box(layer),
    };
    let c = if b.is_empty() { [0.0, 0.0] } else { [f64::from(b.x0 + b.x1) / 2.0, f64::from(b.y0 + b.y1) / 2.0] };
    [c[0], c[1], 100.0, 0.0]
}

/// The map a pose gives: original pixels around `pivot` scaled, turned, then put at x, y.
pub fn pose_map(pivot: [f64; 2], pose: [f64; 4]) -> [f64; 9] {
    let s = if pose[2].is_finite() { (pose[2] / 100.0).clamp(1e-4, 1e4) } else { 1.0 };
    let r = if pose[3].is_finite() { pose[3].to_radians() } else { 0.0 };
    let (c, n) = (r.cos() * s, r.sin() * s);
    let tx = pose[0] - (c * pivot[0] - n * pivot[1]);
    let ty = pose[1] - (n * pivot[0] + c * pivot[1]);
    [c, -n, tx, n, c, ty, 0.0, 0.0, 1.0]
}

/// Each layer's animated pose at the current frame: missing parts keep the layer's own.
pub fn pose_targets(doc: &Document) -> Vec<(LayerId, [f64; 4])> {
    let Some(t) = &doc.timeline else { return Vec::new() };
    let frame = t.current as f64;
    let mut out: Vec<(LayerId, [f64; 4])> = Vec::new();
    for tr in t.hr_tracks.iter().filter(|tr| tr.prop.is_pose()) {
        let Some(v) = tr.eval(frame) else { continue };
        let i = match tr.prop {
            HrProp::X => 0,
            HrProp::Y => 1,
            HrProp::Scale => 2,
            _ => 3,
        };
        let pos = match out.iter().position(|(id, _)| *id == tr.layer) {
            Some(p) => p,
            None => {
                let Some(l) = doc.layer(tr.layer) else { continue };
                out.push((tr.layer, pose(l)));
                out.len() - 1
            }
        };
        if let Some(e) = out.get_mut(pos) {
            e.1[i] = v;
        }
    }
    out
}

/// Easy Ease handles (After Effects' 33 % influence, zero speed).
pub const EASE_OUT: [f32; 2] = [0.33, 0.0];
pub const EASE_IN: [f32; 2] = [0.67, 1.0];
/// Linear handles (on the diagonal).
pub const LINEAR_OUT: [f32; 2] = [0.0, 0.0];
pub const LINEAR_IN: [f32; 2] = [1.0, 1.0];

/// One keyframe.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HrKey {
    pub frame: u32,
    pub value: f64,
    /// Outgoing Bézier handle of the segment to the next key, in that segment's unit square.
    #[serde(default = "ease_out")]
    pub out: [f32; 2],
    /// Incoming Bézier handle of the segment from the previous key.
    #[serde(default = "ease_in", rename = "in")]
    pub inn: [f32; 2],
    /// Hold: the value stays until the next key.
    #[serde(default)]
    pub hold: bool,
}

fn ease_out() -> [f32; 2] {
    EASE_OUT
}
fn ease_in() -> [f32; 2] {
    EASE_IN
}

impl HrKey {
    /// A new key with Easy Ease on both sides.
    pub fn new(frame: u32, value: f64) -> Self {
        HrKey { frame, value, out: EASE_OUT, inn: EASE_IN, hold: false }
    }

    pub fn out_linear(&self) -> bool {
        (self.out[0] - self.out[1]).abs() < 0.02
    }

    pub fn in_linear(&self) -> bool {
        (self.inn[0] - self.inn[1]).abs() < 0.02
    }
}

/// The keys of one property of one layer, sorted by frame, at most one per frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HrTrack {
    pub layer: LayerId,
    pub prop: HrProp,
    pub keys: Vec<HrKey>,
}

impl HrTrack {
    /// The value at `frame` (a fractional frame is fine). `None` without keys.
    pub fn eval(&self, frame: f64) -> Option<f64> {
        let first = self.keys.first()?;
        if frame <= f64::from(first.frame) {
            return Some(first.value);
        }
        for pair in self.keys.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            let (fa, fb) = (f64::from(a.frame), f64::from(b.frame));
            if frame < fb {
                if a.hold || fb <= fa {
                    return Some(a.value);
                }
                let t = (frame - fa) / (fb - fa);
                let e = bezier(a.out, b.inn, t);
                return Some(a.value + (b.value - a.value) * e);
            }
        }
        self.keys.last().map(|k| k.value)
    }

    /// The key at `frame`, if any.
    pub fn key_at(&self, frame: u32) -> Option<&HrKey> {
        self.keys.iter().find(|k| k.frame == frame)
    }

    /// Add a key at `frame`, or set the value of the one there (keeping its easing).
    pub fn set(&mut self, frame: u32, value: f64) {
        if let Some(k) = self.keys.iter_mut().find(|k| k.frame == frame) {
            k.value = value;
        } else {
            self.keys.push(HrKey::new(frame, value));
            self.sort();
        }
    }

    /// Sort by frame and keep one key per frame (the last one given wins).
    pub fn sort(&mut self) {
        self.keys.sort_by_key(|k| k.frame);
        let mut out: Vec<HrKey> = Vec::with_capacity(self.keys.len());
        for k in self.keys.drain(..) {
            if out.last().is_some_and(|l| l.frame == k.frame) {
                out.pop();
            }
            out.push(k);
        }
        self.keys = out;
    }
}

/// The y of the unit cubic Bézier (0,0) `p1` `p2` (1,1) at x = `t`, solved by bisection, so any
/// handles (including y outside 0..1 for overshoot) give a finite answer.
pub fn bezier(p1: [f32; 2], p2: [f32; 2], t: f64) -> f64 {
    let t = if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 };
    let (x1, y1) = (f64::from(p1[0]).clamp(0.0, 1.0), f64::from(p1[1]));
    let (x2, y2) = (f64::from(p2[0]).clamp(0.0, 1.0), f64::from(p2[1]));
    let b = |a: f64, c: f64, s: f64| 3.0 * (1.0 - s) * (1.0 - s) * s * a + 3.0 * (1.0 - s) * s * s * c + s * s * s;
    let (mut lo, mut hi, mut s) = (0.0, 1.0, t);
    for _ in 0..32 {
        s = (lo + hi) / 2.0;
        if b(x1, x2, s) < t {
            lo = s;
        } else {
            hi = s;
        }
    }
    let y = b(y1, y2, s);
    if y.is_finite() { y } else { t }
}

/// Write every track's value at the timeline's current frame into its layer. Tracks of layers
/// that no longer exist are left alone (undoing the delete brings the layer back).
pub fn apply(doc: &mut Document) {
    apply_with(doc, false);
}

/// [`apply`], with the onion skin of Drawing layers on or off.
pub fn apply_with(doc: &mut Document, onion: bool) {
    let Some(t) = &doc.timeline else { return };
    let current = u32::try_from(t.current).unwrap_or(u32::MAX);
    let empty = t.hr_tracks.is_empty();
    // Drawing layers show the drawing whose cell covers the frame.
    apply_frames(&mut doc.layers, current, onion, 0);
    // Layers with Mask per Frame show the mask of the frame.
    crate::hr_mask_frames::apply(&mut doc.layers, current, 0);
    let Some(t) = &doc.timeline else { return };
    if empty {
        return;
    }
    let frame = t.current as f64;
    // Auto Key once keyed the onion skin itself: those keys would leave drawings faint for good.
    let drawings = drawing_ids(doc);
    let keyed = |tr: &&HrTrack| !(tr.prop == HrProp::Opacity && drawings.contains(&tr.layer));
    let values: Vec<(LayerId, HrProp, f64)> = t.hr_tracks.iter().filter(keyed).filter_map(|tr| tr.eval(frame).map(|v| (tr.layer, tr.prop, v))).collect();
    for (id, prop, v) in values {
        if let Some(layer) = doc.layer_mut(id) {
            prop.write(layer, v);
        }
    }
}

/// fork(animation): the layers whose effect values the tracks set at the current frame differ from what the
/// layer holds (they need [`apply`] and a re-render of their Effects).
pub fn fx_layers_due(doc: &Document) -> Vec<LayerId> {
    let Some(t) = &doc.timeline else { return Vec::new() };
    let frame = t.current as f64;
    let mut out: Vec<LayerId> = Vec::new();
    for tr in t.hr_tracks.iter().filter(|tr| matches!(tr.prop, HrProp::Fx { .. })) {
        let (Some(v), Some(l)) = (tr.eval(frame), doc.layer(tr.layer)) else { continue };
        if (tr.prop.read(l) - v).abs() > tr.prop.epsilon() * 0.01 && !out.contains(&tr.layer) {
            out.push(tr.layer);
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Drawing layers: frame-by-frame drawings. A Drawing layer is a group marked in its XMP; each child
// is one drawing, shown from its cell's start frame for its length (also in its XMP), so PSD,
// PSB and `.pcraft` keep the timing and Photoshop sees an ordinary group.

const FRAMES_MARK: &str = "hrphoto:layerType=\"frames\"";
const CELL_ATTR: &str = "hrphoto:cell=\"";

fn packet(attrs: &str) -> std::sync::Arc<str> {
    std::sync::Arc::from(format!(
        "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\" xmlns:hrphoto=\"https://github.com/highresno/photocraft/ns/1.0/\" {attrs}/></rdf:RDF></x:xmpmeta>"
    ))
}

/// Mark `group` as a Drawing layer.
pub fn mark_frames(group: &mut Layer) {
    group.xmp = Some(packet(FRAMES_MARK));
}

const COPY_MARK: &str = "hrphoto:newDrawing=\"copy\"";

/// Mark `group` as a Drawing layer whose new drawings start as a copy of the drawing they follow
/// (a layer made from a picture: you draw changes onto it frame by frame).
pub fn mark_frames_copying(group: &mut Layer) {
    group.xmp = Some(packet(&format!("{FRAMES_MARK} {COPY_MARK}")));
}

/// Whether new drawings of this Drawing layer start as a copy of the one before.
pub fn copies_drawings(group: &Layer) -> bool {
    group.xmp.as_deref().is_some_and(|x| x.contains(COPY_MARK))
}

/// Whether `layer` is a Drawing layer.
pub fn is_frames(layer: &Layer) -> bool {
    layer.is_group() && layer.xmp.as_deref().is_some_and(|x| x.contains(FRAMES_MARK))
}

/// A drawing's cell: first frame and length (at least 1).
pub fn cell(layer: &Layer) -> Option<(u32, u32)> {
    let x = layer.xmp.as_deref()?;
    let rest = x.get(x.find(CELL_ATTR)? + CELL_ATTR.len()..)?;
    let v = rest.get(..rest.find('"')?)?;
    let (a, b) = v.split_once(',')?;
    Some((a.trim().parse().ok()?, b.trim().parse::<u32>().ok()?.max(1)))
}

/// Set a drawing's cell.
pub fn set_cell(layer: &mut Layer, start: u32, len: u32) {
    layer.xmp = Some(packet(&format!("{CELL_ATTR}{start},{}\"", len.max(1))));
}

/// Whether frame `f` is inside a cell.
pub fn cell_covers((start, len): (u32, u32), f: u32) -> bool {
    f >= start && f - start < len
}

/// Onion skin: how strongly the drawings just before and after show.
const ONION: f32 = 0.25;

fn apply_frames(layers: &mut [Layer], frame: u32, onion: bool, depth: usize) {
    for l in layers {
        let frames = is_frames(l);
        let mut mirror = None;
        if let Some(ch) = l.children_mut() {
            if frames {
                // Each drawing keeps its own mask (switched off, so it doesn't apply twice); the
                // layer shows the one of the drawing at the playhead, where it is painted.
                mirror = Some(ch.iter().find(|d| cell(d).is_some_and(|c| cell_covers(c, frame))).and_then(|d| d.mask.clone()));
                let cells: Vec<Option<(u32, u32)>> = ch.iter().map(cell).collect();
                let now = cells.iter().flatten().find(|c| cell_covers(**c, frame)).map(|c| c.0);
                // The drawings that end just before the playhead's and start right after it.
                let prev = cells.iter().flatten().filter(|c| c.0.saturating_add(c.1) <= now.unwrap_or(frame) && Some(c.0) != now).map(|c| c.0).max();
                let next = cells.iter().flatten().filter(|c| c.0 > frame).map(|c| c.0).min();
                for (d, c) in ch.iter_mut().zip(cells) {
                    let Some(c) = c else { continue };
                    let on = cell_covers(c, frame);
                    let ghost = onion && !on && (Some(c.0) == prev || Some(c.0) == next);
                    d.visible = on || ghost;
                    d.opacity = if ghost { ONION } else { 1.0 };
                }
            } else if depth < 64 {
                apply_frames(ch, frame, onion, depth + 1);
            }
        }
        if let Some(m) = mirror {
            let enabled = l.mask.as_ref().is_none_or(|m| m.enabled);
            l.mask = m.map(|mut m| {
                m.enabled = enabled;
                m
            });
        }
    }
}

/// fork(animation): whether a drawing somewhere in `layers` is one that `f` holds for.
fn any_drawing(layers: &[Layer], depth: usize, f: &dyn Fn(&Layer) -> bool) -> bool {
    layers.iter().any(|l| {
        let Some(ch) = l.children() else { return false };
        if is_frames(l) { ch.iter().any(|d| cell(d).is_some() && f(d)) } else { depth < 64 && any_drawing(ch, depth + 1, f) }
    })
}

/// fork(animation): whether `doc` moves: a property has keyframes, or a Drawing layer has more
/// than one drawing.
pub fn is_animated(doc: &Document) -> bool {
    doc.timeline.as_ref().is_some_and(|t| t.hr_tracks.iter().any(|t| !t.keys.is_empty())) || drawing_ids(doc).len() > 1
}

/// fork(animation): the drawings of every Drawing layer: the timeline owns their opacity and visibility.
pub fn drawing_ids(doc: &Document) -> std::collections::HashSet<LayerId> {
    fn rec(layers: &[Layer], depth: usize, out: &mut std::collections::HashSet<LayerId>) {
        for l in layers {
            let Some(ch) = l.children() else { continue };
            if is_frames(l) {
                out.extend(ch.iter().filter(|d| cell(d).is_some()).map(|d| d.id));
            } else if depth < 64 {
                rec(ch, depth + 1, out);
            }
        }
    }
    let mut out = std::collections::HashSet::new();
    rec(&doc.layers, 0, &mut out);
    out
}

/// fork(animation): `doc` without the onion skin: only the drawing at the playhead shows, at full
/// strength. `None` when no onion skin shows. The onion skin is a view: edits, saved files and
/// exports work on this (UPSTREAM.md › Animation mode).
pub fn without_onion(doc: &Document) -> Option<Document> {
    if doc.timeline.is_none() || !any_drawing(&doc.layers, 0, &|d| d.opacity != 1.0) {
        return None;
    }
    let mut out = doc.clone();
    hide_onion(&mut out);
    Some(out)
}

/// fork(animation): [`without_onion`] in place. `true` when an onion skin was showing.
pub fn hide_onion(doc: &mut Document) -> bool {
    let Some(t) = &doc.timeline else { return false };
    let shown = any_drawing(&doc.layers, 0, &|d| d.visible && d.opacity == ONION);
    if any_drawing(&doc.layers, 0, &|d| d.opacity != 1.0) {
        let frame = u32::try_from(t.current).unwrap_or(u32::MAX);
        apply_frames(&mut doc.layers, frame, false, 0);
    }
    shown
}

/// fork(animation): show the drawings before and after the playhead's faintly again.
pub fn show_onion(doc: &mut Document) {
    if let Some(t) = &doc.timeline {
        let frame = u32::try_from(t.current).unwrap_or(u32::MAX);
        apply_frames(&mut doc.layers, frame, true, 0);
    }
}

pub(crate) fn same_mask(a: Option<&crate::LayerMask>, b: Option<&crate::LayerMask>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            a.surface.changed_rect(&b.surface).is_some_and(|r| r.is_empty())
                && a.density == b.density
                && a.feather == b.feather
                && a.expand == b.expand
                && a.linked == b.linked
        }
        _ => false,
    }
}

/// Keep a mask painted, added or deleted on a layer drawn per frame: it belongs to the drawing at
/// the playhead. Call after every edit, before the playhead moves.
pub fn store_frame_masks(doc: &mut Document) {
    let frame = doc.timeline.as_ref().map_or(0, |t| u32::try_from(t.current).unwrap_or(u32::MAX));
    store_masks(&mut doc.layers, frame, 0);
    crate::hr_mask_frames::store(&mut doc.layers, frame, 0);
}

fn store_masks(layers: &mut [Layer], frame: u32, depth: usize) {
    for l in layers {
        let frames = is_frames(l);
        let shown = l.mask.clone();
        let Some(ch) = l.children_mut() else { continue };
        if frames {
            if let Some(d) = ch.iter_mut().find(|d| cell(d).is_some_and(|c| cell_covers(c, frame)))
                && !same_mask(shown.as_ref(), d.mask.as_ref())
            {
                d.mask = shown.map(|mut m| {
                    m.enabled = false;
                    m
                });
            }
        } else if depth < 64 {
            store_masks(ch, frame, depth + 1);
        }
    }
}

/// The track of `prop` on `layer`, if any.
pub fn track(doc: &Document, layer: LayerId, prop: HrProp) -> Option<&HrTrack> {
    doc.timeline.as_ref()?.hr_tracks.iter().find(|t| t.layer == layer && t.prop == prop && !t.keys.is_empty())
}

/// How a property field shows in Animation mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HrFieldState {
    /// Not animated.
    Static,
    /// On a keyframe (yellow).
    OnKey,
    /// Animated, between keyframes (green).
    Animated,
    /// Changed but not keyed yet (orange).
    Changed,
}

/// The field state of `prop` on `layer` at the current frame.
pub fn field_state(doc: &Document, layer: LayerId, prop: HrProp) -> HrFieldState {
    let (Some(t), Some(tr), Some(l)) = (doc.timeline.as_ref(), track(doc, layer, prop), doc.layer(layer)) else { return HrFieldState::Static };
    let frame = u32::try_from(t.current).unwrap_or(u32::MAX);
    let now = prop.read(l);
    if tr.eval(t.current as f64).is_some_and(|v| (v - now).abs() > prop.epsilon()) {
        HrFieldState::Changed
    } else if tr.key_at(frame).is_some() {
        HrFieldState::OnKey
    } else {
        HrFieldState::Animated
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_survives_its_xmp_and_shows_only_on_its_frames() {
        let mut l = Layer::raster("d", crate::PixelFormat::RGBA8);
        set_cell(&mut l, 12, 3);
        assert_eq!(cell(&l), Some((12, 3)));
        assert!(cell_covers((12, 3), 14) && !cell_covers((12, 3), 15) && !cell_covers((12, 3), 11));
        let mut g = Layer::group("f", vec![l]);
        mark_frames(&mut g);
        assert!(is_frames(&g));
    }

    fn track(keys: &[(u32, f64)]) -> HrTrack {
        HrTrack { layer: LayerId(1), prop: HrProp::Opacity, keys: keys.iter().map(|&(f, v)| HrKey::new(f, v)).collect() }
    }

    #[test]
    fn holds_before_first_and_after_last_key() {
        let t = track(&[(10, 0.2), (20, 0.8)]);
        assert_eq!(t.eval(0.0), Some(0.2));
        assert_eq!(t.eval(99.0), Some(0.8));
        let mid = t.eval(15.0).unwrap();
        assert!(mid > 0.2 && mid < 0.8);
        assert_eq!(HrTrack { keys: vec![], ..t }.eval(3.0), None);
    }

    #[test]
    fn linear_is_proportional_and_ease_is_slower_at_the_ends() {
        let mut t = track(&[(0, 0.0), (10, 1.0)]);
        let eased = t.eval(1.0).unwrap();
        t.keys[0].out = LINEAR_OUT;
        t.keys[1].inn = LINEAR_IN;
        let linear = t.eval(1.0).unwrap();
        assert!((linear - 0.1).abs() < 1e-3, "{linear}");
        assert!(eased < linear, "ease starts slower: {eased} vs {linear}");
    }

    #[test]
    fn hold_keeps_the_value_until_the_next_key() {
        let mut t = track(&[(0, 0.0), (10, 1.0)]);
        t.keys[0].hold = true;
        assert_eq!(t.eval(9.9), Some(0.0));
        assert_eq!(t.eval(10.0), Some(1.0));
    }

    #[test]
    fn hostile_handles_and_frames_stay_finite() {
        for (p1, p2) in [([f32::NAN, f32::INFINITY], [-5.0, 9.0]), ([2.0, -3.0], [f32::NEG_INFINITY, 0.5])] {
            for t in [f64::NAN, -1.0, 0.5, 2.0] {
                assert!(bezier(p1, p2, t).is_finite());
            }
        }
        let t = track(&[(5, 0.5), (5, 0.7)]);
        assert!(t.eval(5.0).unwrap().is_finite());
    }

    #[test]
    fn set_replaces_the_key_on_its_frame() {
        let mut t = track(&[(0, 0.0), (10, 1.0)]);
        t.set(10, 0.5);
        t.set(5, 0.3);
        assert_eq!(t.keys.iter().map(|k| k.frame).collect::<Vec<_>>(), [0, 5, 10]);
        assert_eq!(t.key_at(10).map(|k| k.value), Some(0.5));
    }
}
