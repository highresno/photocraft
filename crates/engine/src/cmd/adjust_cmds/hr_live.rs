//! fork(live-effects): HDR Toning, Match Color, Replace Color and Equalize as live effects
//! (Magnus, 2026-12-19; UPSTREAM.md › Adjustments cleanup). Before, they edited the pixels
//! (HDR Toning even flattened the whole image, as Photoshop does); now each command puts a live
//! stage on the layer like every other adjustment (`adjust_as_smart_filter`), and [`render`]
//! draws that stage from its params whenever the layer renders. `"destructive": true` keeps the
//! old pixel edit.
//!
//! Match Color's source is another document or layer, which a stage can't reach while it
//! renders: the command stores the source's colour statistics in the params
//! ([`SOURCE_STATS`]), and the UI refreshes them when the Source changes ([`source_stats_for`]).

use photocraft_algo::tone::{self, HdrToning, LabStats, MatchColor};
use serde_json::{Value, json};

use super::{bad, num, stats_pixels};
use crate::{Result, Session};

/// The params key that holds Match Color's source statistics (`{"mean": [L, a, b], "std": [..]}`).
pub const SOURCE_STATS: &str = "sourceStats";

/// Whether [`render`] draws `kind`.
pub(super) fn handles(kind: &str) -> bool {
    matches!(kind, "hdrToning" | "matchColor" | "replaceColor" | "equalize")
}

/// Draw stage `kind` with `p` on `px` (`w` × `h` pixels, straight RGBA).
pub(super) fn render(kind: &str, p: &Value, px: &mut [[f32; 4]], w: usize, h: usize) {
    match kind {
        "hdrToning" => tone::hdr_toning(px, w, h, &hdr_params(p)),
        "matchColor" => {
            if let Some(target) = tone::lab_stats(px, None) {
                tone::match_color(px, &target, source_stats(p).as_ref(), &match_params(p));
            }
        }
        "replaceColor" => {
            let c = p.get("color").and_then(Value::as_array).map(|a| {
                let ch = |i: usize| a.get(i).and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(0.0).clamp(0.0, 1.0) as f32;
                [ch(0), ch(1), ch(2)]
            });
            let Some(c) = c else { return };
            let fuzz = num(p, "fuzziness", 40.0).clamp(0.0, 200.0);
            let (hue, sat, l) = (num(p, "hue", 0.0).clamp(-180.0, 180.0), num(p, "saturation", 0.0).clamp(-100.0, 100.0), num(p, "lightness", 0.0).clamp(-100.0, 100.0));
            tone::replace_color(px, c, fuzz, hue, sat, l);
        }
        "equalize" => {
            let cover = vec![1.0; px.len()];
            equalize_pixels(px, &cover);
        }
        _ => {}
    }
}

/// HDR Toning's settings from its params.
pub(super) fn hdr_params(p: &Value) -> HdrToning {
    let d = HdrToning::default();
    let curve: Vec<(f32, f32)> = p
        .get("curve")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|v| Some((v.get(0)?.as_f64()? as f32 / 255.0, v.get(1)?.as_f64()? as f32 / 255.0))).collect())
        .unwrap_or_default();
    HdrToning {
        radius: num(p, "radius", d.radius).clamp(1.0, 500.0),
        strength: num(p, "strength", d.strength).clamp(0.1, 4.0),
        gamma: num(p, "gamma", d.gamma).clamp(0.1, 2.0),
        exposure: num(p, "exposure", d.exposure).clamp(-5.0, 5.0),
        detail: num(p, "detail", d.detail).clamp(-100.0, 300.0),
        shadow: num(p, "shadow", d.shadow).clamp(-100.0, 100.0),
        highlight: num(p, "highlight", d.highlight).clamp(-100.0, 100.0),
        vibrance: num(p, "vibrance", d.vibrance).clamp(-100.0, 100.0),
        saturation: num(p, "saturation", d.saturation).clamp(-100.0, 100.0),
        curve,
    }
}

/// Match Color's options from its params.
pub(super) fn match_params(p: &Value) -> MatchColor {
    MatchColor {
        luminance: num(p, "luminance", 100.0).clamp(1.0, 200.0),
        intensity: num(p, "intensity", 100.0).clamp(1.0, 200.0),
        fade: num(p, "fade", 0.0).clamp(0.0, 100.0),
        neutralize: p.get("neutralize").and_then(Value::as_bool).unwrap_or(false),
    }
}

fn source_stats(p: &Value) -> Option<LabStats> {
    let s = p.get(SOURCE_STATS)?;
    let three = |key: &str| -> Option<[f32; 3]> {
        let a = s.get(key)?.as_array()?;
        let v = |i: usize| a.get(i).and_then(Value::as_f64).filter(|v| v.is_finite()).map(|v| v as f32);
        Some([v(0)?, v(1)?, v(2)?])
    };
    Some(LabStats { mean: three("mean")?, std: three("std")? })
}

/// The statistics of Match Color's Source (`source` document, `sourceLayer`, Use Selection In
/// Source) as stored in [`SOURCE_STATS`]; `Null` for Source None.
pub fn source_stats_for(s: &Session, p: &Value) -> Result<Value> {
    const CMD: &str = "image.adjustments.matchColor";
    let Some(i) = p.get("source").and_then(Value::as_i64).filter(|i| *i >= 0) else { return Ok(Value::Null) };
    let d = s.documents().get(i as usize).ok_or_else(|| bad(CMD, format!("no document {i}")))?;
    let layer = p.get("sourceLayer").and_then(Value::as_u64);
    let (px, mask) = stats_pixels(&d.doc, layer, p.get("useSelectionInSource").and_then(Value::as_bool).unwrap_or(false))?;
    let st = tone::lab_stats(&px, mask.as_deref()).ok_or_else(|| bad(CMD, "the source has no opaque pixels"))?;
    Ok(json!({"mean": st.mean, "std": st.std}))
}

/// Match Color's params for a live stage: the source's statistics added.
pub(super) fn match_color_params(s: &Session, p: &Value) -> Result<Value> {
    let mut q = p.clone();
    let stats = source_stats_for(s, p)?;
    if let Value::Object(m) = &mut q {
        m.insert(SOURCE_STATS.into(), stats);
    }
    Ok(q)
}

/// Replace Color's params for a live stage, or `None` when its settings need the document
/// (several samples, a subtraction, localized clusters or Lab bounds): those stay a pixel edit.
pub(super) fn replace_color_params(s: &Session, p: &Value) -> Result<Option<Value>> {
    const CMD: &str = "image.adjustments.replaceColor";
    let many = p.get("points").and_then(Value::as_array).is_some_and(|a| a.len() > 1);
    let subtract = p.get("subtractPoints").and_then(Value::as_array).is_some_and(|a| !a.is_empty());
    let localized = p.get("localized").and_then(Value::as_bool).unwrap_or(false);
    if many || subtract || localized || p.get("labMinimum").is_some() || p.get("labMaximum").is_some() {
        return Ok(None);
    }
    let c = crate::commands::color_param(CMD, p, "color", s.tools.foreground)?;
    let mut q = p.clone();
    if let Value::Object(m) = &mut q {
        m.insert("color".into(), json!([c[0], c[1], c[2]]));
    }
    Ok(Some(q))
}

/// Equalize: one CDF over the R, G and B values of the covered pixels (`cover` > 0), applied to
/// every channel, as Photoshop does. Shared by the command and the live stage.
pub(crate) fn equalize_pixels(px: &mut [[f32; 4]], cover: &[f32]) {
    let mut hist = [0f64; 256];
    for (p, &k) in px.iter().zip(cover) {
        if k > 0.0 && p[3] > 0.0 {
            for &v in &p[..3] {
                if let Some(slot) = hist.get_mut((v.clamp(0.0, 1.0) * 255.0).round() as usize) {
                    *slot += 1.0;
                }
            }
        }
    }
    let total: f64 = hist.iter().sum();
    if total == 0.0 {
        return;
    }
    let first = hist.iter().copied().find(|v| *v > 0.0).unwrap_or(0.0);
    let mut lut = [0f32; 256];
    let mut acc = 0.0;
    for (i, h) in hist.iter().enumerate() {
        acc += h;
        if let Some(slot) = lut.get_mut(i) {
            *slot = if total > first { ((acc - first) / (total - first)).clamp(0.0, 1.0) as f32 } else { i as f32 / 255.0 };
        }
    }
    // Same 256 bins as the histogram, at every depth (like Photoshop).
    let map = |v: f32| lut.get((v.clamp(0.0, 1.0) * 255.0).round() as usize).copied().unwrap_or(v);
    for p in px.iter_mut() {
        for v in &mut p[..3] {
            *v = map(*v);
        }
    }
}
