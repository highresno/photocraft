//! fork(pixel-effects): the Fractal Noise command (UPSTREAM.md › Fractal Noise), After Effects-style
//! noise with its settings, coloured by a gradient like Gradient Map. It runs through
//! [`crate::filters::run_filter`] like every filter, so it is a live Effect on every kind of layer.

use photocraft_algo::FilterParams;
use photocraft_algo::hr_looks::fractal_noise::{FractalType, NoiseType, Overflow, Settings};
use photocraft_algo::hr_looks::Look;
use serde_json::Value;

use crate::commands::CommandSpec;

pub const FRACTAL_NOISE: &str = "filter.render.hrFractalNoise";

pub(crate) fn f(p: &Value, k: &str, d: f32) -> f32 {
    p.get(k).and_then(Value::as_f64).filter(|v| v.is_finite()).map_or(d, |v| v as f32)
}

pub(crate) fn s<'a>(p: &'a Value, k: &str, d: &'a str) -> &'a str {
    p.get(k).and_then(Value::as_str).unwrap_or(d)
}

pub(crate) fn b(p: &Value, k: &str, d: bool) -> bool {
    p.get(k).and_then(Value::as_bool).unwrap_or(d)
}

/// `[r, g, b]` (0–1) or `#rrggbb`.
pub(crate) fn colour(v: &Value) -> Option<[f32; 3]> {
    match v {
        Value::Array(a) if a.len() >= 3 => {
            let c = |j: usize| a.get(j).and_then(Value::as_f64).map(|v| v as f32);
            Some([c(0)?, c(1)?, c(2)?])
        }
        Value::String(h) if h.len() == 7 && h.starts_with('#') => {
            let ch = |j: usize| h.get(j..j + 2).and_then(|s| u8::from_str_radix(s, 16).ok()).map(|v| f32::from(v) / 255.0);
            Some([ch(1)?, ch(3)?, ch(5)?])
        }
        _ => None,
    }
}

/// The gradient's stops (`gradient.stops`, as Gradient Map's: `[[location, colour], …]`); at most
/// 64, unreadable ones left out.
pub(crate) fn stops(g: &Value) -> Vec<(f32, [f32; 3])> {
    let Some(a) = g.get("stops").and_then(Value::as_array) else { return Vec::new() };
    a.iter()
        .take(64)
        .filter_map(|s| {
            let p = s.as_array()?;
            let t = p.first()?.as_f64().filter(|t| t.is_finite())? as f32;
            Some((t.clamp(0.0, 1.0), colour(p.get(1)?)?))
        })
        .collect()
}

/// The filter params for Fractal Noise, `None` for any other id.
pub(crate) fn params_for(id: &str, p: &Value) -> Option<FilterParams> {
    if id != FRACTAL_NOISE {
        return None;
    }
    let d = Settings::default();
    let uniform = b(p, "uniformScaling", true);
    let scale = f(p, "scale", d.scale_x);
    let gradient = p.get("gradient").cloned().unwrap_or(Value::Null);
    Some(FilterParams::HrLook(Look::FractalNoise(Settings {
        fractal: FractalType::from_name(s(p, "fractalType", "basic")),
        noise: NoiseType::from_name(s(p, "noiseType", "softLinear")),
        invert: b(p, "invert", d.invert),
        contrast: f(p, "contrast", d.contrast),
        brightness: f(p, "brightness", d.brightness),
        overflow: Overflow::from_name(s(p, "overflow", "softClamp")),
        rotation: f(p, "rotation", d.rotation),
        scale_x: if uniform { scale } else { f(p, "scaleWidth", d.scale_x) },
        scale_y: if uniform { scale } else { f(p, "scaleHeight", d.scale_y) },
        offset_x: f(p, "offsetX", d.offset_x),
        offset_y: f(p, "offsetY", d.offset_y),
        complexity: f(p, "complexity", d.complexity),
        sub_influence: f(p, "subInfluence", d.sub_influence),
        sub_scaling: f(p, "subScaling", d.sub_scaling),
        sub_rotation: f(p, "subRotation", d.sub_rotation),
        sub_offset_x: f(p, "subOffsetX", d.sub_offset_x),
        sub_offset_y: f(p, "subOffsetY", d.sub_offset_y),
        center_subscale: b(p, "centerSubscale", d.center_subscale),
        evolution: f(p, "evolution", d.evolution),
        cycle: b(p, "cycleEvolution", d.cycle),
        cycle_revolutions: f(p, "cycle", d.cycle_revolutions),
        seed: p.get("seed").and_then(Value::as_f64).filter(|v| v.is_finite()).map_or(0, |v| v.clamp(0.0, f64::from(u32::MAX)) as u32),
        stops: stops(&gradient),
        reverse: b(&gradient, "reverse", false),
        dither: b(&gradient, "dither", false),
    })))
}

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: FRACTAL_NOISE,
        label: "Fractal Noise…",
        menu: &["Filter", "Render"],
        shortcut: None,
        params: r##"{"fractalType":"basic|turbulentBasic|turbulentSmooth|turbulentSharp|dynamic|dynamicTwist|max|rocky|strings|smeary|swirly|cloudy"="basic","noiseType":"block|linear|softLinear|spline"="softLinear","invert":bool=false,"contrast":0..1000=100,"brightness":-200..200=0,"overflow":"clip|softClamp|wrapBack"="softClamp","complexity":1..20=6,"gradient":json,"rotation":-180..180=0,"uniformScaling":bool=true,"scale":10..1000=100,"scaleWidth":10..1000=100,"scaleHeight":10..1000=100,"offsetX":0..1=0.5,"offsetY":0..1=0.5,"subInfluence":0..100=70,"subScaling":10..100=56,"subRotation":-180..180=0,"subOffsetX":-1000..1000=0,"subOffsetY":-1000..1000=0,"centerSubscale":bool=false,"evolution":-3600..3600=0,"cycleEvolution":bool=false,"cycle":1..50=1,"seed":u32=0} (After Effects-style fractal noise filling the layer, coloured by a gradient. fractalType: how the octaves add up (turbulent = folded at mid-grey, dynamic/smeary/swirly = warped by the octaves before, max = brightest octave, strings = thin lines). noiseType: block = flat cells, linear, softLinear = eased, spline = smooth. complexity: octaves (a fraction fades the last in). overflow: what happens past black and white after contrast and brightness. gradient: {"stops": [[location 0..1, "#rrggbb"], …], "reverse": bool, "dither": bool}, as Gradient Map's; black to white without it. rotation degrees; scale % (a base cell is a sixth of the canvas's longer side), scaleWidth/scaleHeight when uniformScaling is off; offsetX/offsetY: the noise's origin, fractions of the canvas. Sub settings: each octave's strength (subInfluence %) and size (subScaling %) against the one before, its extra turn (subRotation °) and move (subOffsetX/Y, % of a cell); centerSubscale scales octaves about the origin, not the corner. evolution: degrees, morphs the pattern; cycleEvolution loops it every `cycle` revolutions; seed: another pattern)"##,
        enabled: crate::filters::has_filterable_layer,
        run: |s, p| crate::filters::run_filter(s, FRACTAL_NOISE, p),
        journal: true,
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn settings(p: Value) -> Settings {
        match params_for(FRACTAL_NOISE, &p) {
            Some(FilterParams::HrLook(Look::FractalNoise(s))) => s,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn builds_from_empty_and_hostile_params() {
        assert!(params_for(FRACTAL_NOISE, &Value::Null).is_some());
        let hostile = json!({"fractalType": 3, "contrast": "x", "scale": -1e30, "gradient": {"stops": [[f64::NAN, "#zz"], "a", [0.5]]}, "seed": -4, "evolution": f64::MAX});
        let s = settings(hostile);
        assert!(s.stops.is_empty());
        assert!(params_for("filter.render.clouds", &Value::Null).is_none());
    }

    #[test]
    fn uniform_scaling_uses_one_scale() {
        let s = settings(json!({"scale": 200, "scaleWidth": 50}));
        assert_eq!((s.scale_x, s.scale_y), (200.0, 200.0));
        let s = settings(json!({"uniformScaling": false, "scale": 200, "scaleWidth": 50, "scaleHeight": 300}));
        assert_eq!((s.scale_x, s.scale_y), (50.0, 300.0));
    }

    #[test]
    fn the_gradient_reads_like_gradient_maps() {
        let s = settings(json!({"gradient": {"stops": [[0, "#ff0000"], [1, [0, 0, 1]]], "reverse": true}}));
        assert_eq!(s.stops, vec![(0.0, [1.0, 0.0, 0.0]), (1.0, [0.0, 0.0, 1.0])]);
        assert!(s.reverse && !s.dither);
    }
}
